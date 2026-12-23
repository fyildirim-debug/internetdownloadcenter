//! Yardımcı araçların (yt-dlp, ffmpeg, deno) bulunması, indirilmesi ve güncellenmesi.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use parking_lot::Mutex;

/// Kurulum paketiyle gelen araçların klasörü (uygulama açılışta bildirir).
static BUNDLED_DIR: once_cell::sync::OnceCell<PathBuf> = once_cell::sync::OnceCell::new();

/// Paketle gelen araçların yerini kaydeder (ör. Tauri kaynak klasöründeki `tools`).
pub fn set_bundled_dir(dir: PathBuf) {
    let _ = BUNDLED_DIR.set(dir);
}

use crate::system::{ToolInfo, ToolsStatus};

#[derive(Clone)]
pub struct Tools {
    busy: Arc<Mutex<bool>>,
    message: Arc<Mutex<Option<String>>>,
    progress: Arc<Mutex<Option<(String, u64, u64)>>>,
}

fn exe(name: &str) -> String {
    if cfg!(windows) { format!("{name}.exe") } else { name.to_string() }
}

/// PATH içinde ara.
fn which(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path) {
        let p = dir.join(exe(name));
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

fn version_of(path: &Path, arg: &str) -> Option<String> {
    let mut c = std::process::Command::new(path);
    c.arg(arg);
    hide_window(&mut c);
    let out = c.output().ok()?;
    let s = String::from_utf8_lossy(&out.stdout).to_string();
    let line = s.lines().next()?.trim().to_string();
    if line.is_empty() { None } else { Some(line.chars().take(80).collect()) }
}

/// Windows'ta konsol penceresi açılmasın.
pub fn hide_window(c: &mut std::process::Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    let _ = c;
}

impl Default for Tools {
    fn default() -> Self {
        Self::new()
    }
}

impl Tools {
    pub fn new() -> Self {
        Self { busy: Arc::new(Mutex::new(false)), message: Arc::new(Mutex::new(None)), progress: Arc::new(Mutex::new(None)) }
    }

    pub fn dir(&self) -> PathBuf {
        crate::paths::tools_dir()
    }

    fn managed(&self, name: &str) -> PathBuf {
        self.dir().join(exe(name))
    }

    /// Önce IDC'nin indirdiği, yoksa sistemdeki araç.
    pub fn path(&self, name: &str) -> Option<PathBuf> {
        let m = self.managed(name);
        if m.is_file() {
            return Some(m);
        }
        // Kurulum paketinin kaynak klasöründeki araçlar.
        if let Some(d) = BUNDLED_DIR.get() {
            let cand = d.join(exe(name));
            if cand.is_file() {
                return Some(cand);
            }
        }
        // Paketle gelen araçlar (çalıştırılabilir dosyanın yanında).
        if let Some(dir) = std::env::current_exe().ok().and_then(|p| p.parent().map(|p| p.to_path_buf())) {
            for cand in [dir.join(exe(name)), dir.join("tools").join(exe(name))] {
                if cand.is_file() {
                    return Some(cand);
                }
            }
        }
        which(name)
    }

    pub fn ytdlp(&self) -> Option<PathBuf> {
        self.path("yt-dlp")
    }
    pub fn ffmpeg(&self) -> Option<PathBuf> {
        self.path("ffmpeg")
    }
    pub fn deno(&self) -> Option<PathBuf> {
        self.path("deno")
    }

    fn info(&self, name: &str, arg: &str) -> ToolInfo {
        match self.path(name) {
            Some(p) => ToolInfo {
                installed: true,
                version: version_of(&p, arg).map(|v| {
                    let v = v.trim_start_matches("ffmpeg version ").trim_start_matches("deno ");
                    v.split(' ').next().unwrap_or("").to_string()
                }),
                source: if p.starts_with(self.dir()) {
                    "managed".into()
                } else if BUNDLED_DIR.get().map(|d| p.starts_with(d)).unwrap_or(false) {
                    "bundled".into()
                } else {
                    "system".into()
                },
                path: Some(p.to_string_lossy().into()),
            },
            None => ToolInfo { installed: false, version: None, path: None, source: "none".into() },
        }
    }

    pub fn status(&self) -> ToolsStatus {
        let msg = self.message.lock().clone();
        let prog = self.progress.lock().clone();
        ToolsStatus {
            ytdlp: self.info("yt-dlp", "--version"),
            ffmpeg: self.info("ffmpeg", "-version"),
            deno: self.info("deno", "--version"),
            busy: *self.busy.lock(),
            message: match (prog, msg) {
                (Some((n, d, t)), _) if t > 0 => Some(format!("{n}: {}%", d * 100 / t)),
                (_, m) => m,
            },
        }
    }

    /// Son başarılı güncellemeden bu yana geçen süre (hiç yapılmadıysa `None`).
    pub fn since_last_update(&self) -> Option<std::time::Duration> {
        std::fs::metadata(self.dir().join(".last-update")).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok())
    }

    fn mark_updated(&self) {
        let _ = std::fs::create_dir_all(self.dir());
        let _ = std::fs::write(self.dir().join(".last-update"), chrono::Utc::now().to_rfc3339());
    }

    /// Sistemdeki yt-dlp kullanılıyorsa güncellemeyi dağıtımın paket yöneticisine bırak.
    fn updatable(&self) -> bool {
        self.ytdlp().is_some() && self.status().ytdlp.source != "system"
    }

    /// Son güncelleme `older_than`'dan eskiyse yt-dlp'yi (ve gerekirse deno'yu) günceller.
    pub async fn auto_update(&self, older_than: std::time::Duration) -> bool {
        if !self.updatable() || self.is_busy() {
            return false;
        }
        if self.since_last_update().map(|d| d < older_than).unwrap_or(false) {
            return false;
        }
        match self.ensure(true).await {
            Ok(_) => {
                self.mark_updated();
                true
            }
            Err(e) => {
                tracing::warn!("araç güncellemesi başarısız: {e}");
                false
            }
        }
    }

    /// yt-dlp bir siteden bilgi alamadığında çağrılır: site değişmiş olabilir, son 6 saatte
    /// güncellenmediyse hemen günceller. Güncelleme yapıldıysa `true` (işlem yeniden denenmeli).
    pub async fn heal(&self) -> bool {
        self.auto_update(std::time::Duration::from_secs(6 * 3600)).await
    }

    pub fn is_busy(&self) -> bool {
        *self.busy.lock()
    }

    /// Süren araç indirmesi: ad, inen ve toplam bayt.
    pub fn download_progress(&self) -> Option<(String, u64, u64)> {
        self.progress.lock().clone()
    }

    /// ffmpeg yoksa kurar; başka bir kurulum sürüyorsa bitmesini bekler.
    ///
    /// Çoğu site (Instagram, YouTube, X) görüntüyle sesi ayrı dosyalarda verir. ffmpeg yokken
    /// yt-dlp bunları birleştirmez ama hata da vermez; klasörde iki yarım dosya kalır.
    pub async fn need_ffmpeg(&self) -> anyhow::Result<()> {
        loop {
            if self.ffmpeg().is_some() {
                return Ok(());
            }
            if self.is_busy() {
                tokio::time::sleep(std::time::Duration::from_millis(300)).await;
                continue;
            }
            match self.ensure(false).await {
                Ok(_) => anyhow::ensure!(self.ffmpeg().is_some(), "ffmpeg bu sistem için indirilemiyor"),
                // Araya başka bir kurulum girdiyse onu bekle.
                Err(_) if self.ffmpeg().is_some() || self.is_busy() => {}
                Err(e) => return Err(e),
            }
        }
    }

    /// IDC'nin indirdiği ama çalışmayan ffmpeg'i siler; sonraki kullanımda yeniden iner.
    pub fn discard_ffmpeg(&self) -> bool {
        let p = self.managed("ffmpeg");
        p.is_file() && std::fs::remove_file(p).is_ok()
    }

    /// Eksik araçları indirir; `update` ise yt-dlp'yi de günceller.
    pub async fn ensure(&self, update: bool) -> anyhow::Result<ToolsStatus> {
        {
            let mut b = self.busy.lock();
            if *b {
                anyhow::bail!("araç kurulumu zaten sürüyor");
            }
            *b = true;
        }
        let r = self.ensure_inner(update).await;
        *self.busy.lock() = false;
        *self.progress.lock() = None;
        match &r {
            Ok(_) => *self.message.lock() = None,
            Err(e) => *self.message.lock() = Some(e.to_string()),
        }
        r.map(|_| self.status())
    }

    async fn ensure_inner(&self, update: bool) -> anyhow::Result<()> {
        let dir = self.dir();
        tokio::fs::create_dir_all(&dir).await?;
        cleanup_old(&dir);
        let client = reqwest::Client::builder().user_agent("InternetDownloadCenter").build()?;

        // Biri inmezse diğerleri yine kurulsun; ilk hata sonda bildirilir.
        let yt = self.ensure_ytdlp(&client, update).await;
        let ff = self.ensure_ffmpeg(&client, &dir).await;
        let deno = self.ensure_deno(&client, update).await;
        yt.and(ff).and(deno)
    }

    /// yt-dlp: resmi tek dosya sürümü (ejs ve curl_cffi dahil).
    async fn ensure_ytdlp(&self, client: &reqwest::Client, update: bool) -> anyhow::Result<()> {
        let yt = self.managed("yt-dlp");
        // Paketle gelen sürüm varsa yalnız güncellemede indir; güncel sürüm veri klasörüne yazılır ve önceliklidir.
        if update || self.ytdlp().is_none() {
            let asset = ytdlp_asset();
            let url = format!("https://github.com/yt-dlp/yt-dlp/releases/latest/download/{asset}");
            self.fetch(client, "yt-dlp", &url, &yt).await?;
            make_executable(&yt);
        }
        Ok(())
    }

    /// deno: YouTube imza çözümü için.
    async fn ensure_deno(&self, client: &reqwest::Client, update: bool) -> anyhow::Result<()> {
        let deno = self.managed("deno");
        // IDC'nin indirdiği deno ayda bir yenilenir (YouTube imza çözümü yeni sürüm isteyebilir).
        let deno_old = deno.is_file()
            && std::fs::metadata(&deno).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).map(|e| e > std::time::Duration::from_secs(30 * 86400)).unwrap_or(false);
        if (!deno.is_file() && which("deno").is_none()) || (update && deno_old) {
            if let Some(asset) = deno_asset() {
                let url = format!("https://github.com/denoland/deno/releases/latest/download/{asset}");
                let zip = crate::paths::temp_dir().join(asset);
                self.fetch(client, "deno", &url, &zip).await?;
                let target = deno.clone();
                tokio::task::spawn_blocking(move || extract_zip_member(&zip, &exe("deno"), &target)).await??;
                make_executable(&deno);
            }
        }
        Ok(())
    }

    /// ffmpeg: sistemde yoksa yt-dlp'nin ffmpeg derlemeleri.
    async fn ensure_ffmpeg(&self, client: &reqwest::Client, dir: &Path) -> anyhow::Result<()> {
        if self.ffmpeg().is_none() {
            if let Some((asset, is_zip)) = ffmpeg_asset() {
                let url = format!("https://github.com/yt-dlp/FFmpeg-Builds/releases/download/latest/{asset}");
                let arc = crate::paths::temp_dir().join(asset);
                self.fetch(client, "ffmpeg", &url, &arc).await?;
                let d2 = dir.to_path_buf();
                tokio::task::spawn_blocking(move || -> anyhow::Result<()> {
                    // ffmpeg en son: göründüğü anda ikisi de hazır demektir.
                    for name in ["ffprobe", "ffmpeg"] {
                        let target = d2.join(exe(name));
                        if is_zip {
                            extract_zip_member(&arc, &exe(name), &target)?;
                        } else {
                            extract_tar_xz_member(&arc, name, &target)?;
                        }
                        make_executable(&target);
                    }
                    let _ = std::fs::remove_file(&arc);
                    Ok(())
                })
                .await??;
            }
        }
        Ok(())
    }

    async fn fetch(&self, client: &reqwest::Client, label: &str, url: &str, to: &Path) -> anyhow::Result<()> {
        use futures_util::StreamExt;
        use tokio::io::AsyncWriteExt;
        tracing::info!("{label} indiriliyor: {url}");
        let resp = client.get(url).send().await?.error_for_status()?;
        let total = resp.content_length().unwrap_or(0);
        let tmp = to.with_extension("download");
        let mut f = tokio::fs::File::create(&tmp).await?;
        let mut done = 0u64;
        let mut s = resp.bytes_stream();
        while let Some(chunk) = s.next().await {
            let chunk = chunk?;
            f.write_all(&chunk).await?;
            done += chunk.len() as u64;
            *self.progress.lock() = Some((label.to_string(), done, total));
        }
        f.flush().await?;
        drop(f);
        let (t, d) = (tmp.clone(), to.to_path_buf());
        tokio::task::spawn_blocking(move || replace_exe(&t, &d)).await??;
        Ok(())
    }
}

/// Yeni dosyayı hedefin yerine koyar. Windows'ta çalışan ya da antivirüsün o an taradığı bir
/// `.exe`'nin üzerine yazılamaz ("Erişim engellendi", os error 5); çalışan dosyanın adı ise
/// değiştirilebilir. Bu yüzden önce doğrudan değiştirmeyi dener, olmazsa eskisini `.old` adıyla
/// kenara alır ve kısa aralıklarla yeniden dener. Kenara alınanlar sonraki açılışta silinir.
pub fn replace_exe(new: &Path, target: &Path) -> anyhow::Result<()> {
    let mut last: Option<std::io::Error> = None;
    for i in 0..40u32 {
        match std::fs::rename(new, target) {
            Ok(()) => return Ok(()),
            Err(e) => last = Some(e),
        }
        if target.exists() {
            let old = target.with_extension(format!("old{}", i));
            let _ = std::fs::remove_file(&old);
            if std::fs::rename(target, &old).is_ok() {
                continue;
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
    let e = last.map(|e| e.to_string()).unwrap_or_default();
    anyhow::bail!("{} yenilenemedi: {e}. Dosya başka bir program (ör. antivirüs) tarafından kullanılıyor olabilir.", target.display())
}

/// Önceki güncellemelerden kalan `.old*` dosyalarını siler (artık kullanılmıyorlarsa).
pub fn cleanup_old(dir: &Path) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if name.rsplit('.').next().map(|x| x.starts_with("old")).unwrap_or(false) || name.ends_with(".download") {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

fn make_executable(p: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o755));
    }
    let _ = p;
}

fn ytdlp_asset() -> &'static str {
    if cfg!(windows) {
        if cfg!(target_arch = "aarch64") { "yt-dlp_arm64.exe" } else { "yt-dlp.exe" }
    } else if cfg!(target_arch = "aarch64") {
        "yt-dlp_linux_aarch64"
    } else {
        "yt-dlp_linux"
    }
}

fn deno_asset() -> Option<&'static str> {
    if cfg!(windows) {
        Some("deno-x86_64-pc-windows-msvc.zip")
    } else if cfg!(target_arch = "aarch64") {
        Some("deno-aarch64-unknown-linux-gnu.zip")
    } else if cfg!(target_arch = "x86_64") {
        Some("deno-x86_64-unknown-linux-gnu.zip")
    } else {
        None
    }
}

fn ffmpeg_asset() -> Option<(&'static str, bool)> {
    if cfg!(windows) {
        Some(("ffmpeg-master-latest-win64-gpl.zip", true))
    } else if cfg!(target_arch = "aarch64") {
        Some(("ffmpeg-master-latest-linuxarm64-gpl.tar.xz", false))
    } else if cfg!(target_arch = "x86_64") {
        Some(("ffmpeg-master-latest-linux64-gpl.tar.xz", false))
    } else {
        None
    }
}

/// Zip içinden dosya adı `member` ile biten ilk girdiyi çıkarır.
fn extract_zip_member(zip: &Path, member: &str, to: &Path) -> anyhow::Result<()> {
    let f = std::fs::File::open(zip)?;
    let mut a = zip::ZipArchive::new(f)?;
    for i in 0..a.len() {
        let mut e = a.by_index(i)?;
        let name = e.name().replace('\\', "/");
        if name.rsplit('/').next() == Some(member) && !e.is_dir() {
            let tmp = to.with_extension("download");
            let mut out = std::fs::File::create(&tmp)?;
            std::io::copy(&mut e, &mut out)?;
            drop(out);
            return replace_exe(&tmp, to);
        }
    }
    anyhow::bail!("{member} arşivde yok")
}

fn extract_tar_xz_member(arc: &Path, member: &str, to: &Path) -> anyhow::Result<()> {
    let f = std::fs::File::open(arc)?;
    let dec = xz2::read::XzDecoder::new(f);
    let mut t = tar::Archive::new(dec);
    for e in t.entries()? {
        let mut e = e?;
        let p = e.path()?.to_string_lossy().to_string();
        if p.ends_with(&format!("/bin/{member}")) {
            let tmp = to.with_extension("download");
            let mut out = std::fs::File::create(&tmp)?;
            std::io::copy(&mut e, &mut out)?;
            drop(out);
            return replace_exe(&tmp, to);
        }
    }
    anyhow::bail!("{member} arşivde yok")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replace_and_cleanup() {
        let d = tempfile::tempdir().unwrap();
        let target = d.path().join("yt-dlp.exe");
        std::fs::write(&target, b"eski").unwrap();
        let new = d.path().join("yt-dlp.download");
        std::fs::write(&new, b"yeni").unwrap();
        replace_exe(&new, &target).unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), b"yeni");
        std::fs::write(d.path().join("yt-dlp.old3"), b"x").unwrap();
        cleanup_old(d.path());
        assert!(!d.path().join("yt-dlp.old3").exists());
        assert!(target.exists());
    }
}
