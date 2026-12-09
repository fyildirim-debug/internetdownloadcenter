//! Programın kendini güncellemesi: GitHub Sürümler sayfasındaki son sürümü denetler, kurulum
//! biçimine uygun dosyayı indirir, GitHub'ın verdiği SHA-256 değeriyle doğrular, kurar ve
//! programı yeniden açar. Kurulum anında süren indirmeler yeni sürümde kaldığı yerden sürer.

use std::path::{Path, PathBuf};
use std::time::Duration;

use parking_lot::Mutex;
use serde::Serialize;
use tauri::{AppHandle, Emitter};

const RELEASES_API: &str = "https://api.github.com/repos/fyildirim-debug/internetdownloadcenter/releases/latest";
pub const RELEASES_PAGE: &str = "https://github.com/fyildirim-debug/internetdownloadcenter/releases/latest";
const RESUME_FILE: &str = "resume-after-update.json";

/// Programın nasıl kurulduğu; hangi dosyanın indirileceğini ve nasıl kurulacağını belirler.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum InstallKind {
    /// Windows NSIS kurulumu.
    Setup,
    /// Windows taşınabilir zip.
    Portable,
    AppImage,
    Deb,
    Rpm,
    /// Geliştirme derlemesi ya da tanınmayan kurulum: kendiliğinden güncellenmez.
    Unknown,
}

impl InstallKind {
    fn asset_suffix(self) -> Option<&'static str> {
        Some(match self {
            InstallKind::Setup => "_x64_setup.exe",
            InstallKind::Portable => "_x64_portable.zip",
            InstallKind::AppImage => ".AppImage",
            InstallKind::Deb => "_amd64.deb",
            InstallKind::Rpm => ".x86_64.rpm",
            InstallKind::Unknown => return None,
        })
    }
    /// Kullanıcıya sormadan kurulabilir mi (deb/rpm yönetici parolası ister).
    pub fn silent(self) -> bool {
        matches!(self, InstallKind::Setup | InstallKind::Portable | InstallKind::AppImage)
    }
}

pub fn install_kind() -> InstallKind {
    let exe = std::env::current_exe().unwrap_or_default();
    let dir = exe.parent().map(|p| p.to_path_buf()).unwrap_or_default();
    if cfg!(windows) {
        if dir.join("portable.txt").exists() {
            return InstallKind::Portable;
        }
        // NSIS kurulumu programın yanına kaldırma programı koyar.
        if dir.join("uninstall.exe").exists() {
            return InstallKind::Setup;
        }
        return InstallKind::Unknown;
    }
    if std::env::var_os("APPIMAGE").is_some() {
        return InstallKind::AppImage;
    }
    if exe.starts_with("/usr") {
        if Path::new("/var/lib/dpkg/info/internet-download-center.list").exists() {
            return InstallKind::Deb;
        }
        let rpm = std::process::Command::new("rpm").args(["-q", "internet-download-center"]).output();
        if rpm.map(|o| o.status.success()).unwrap_or(false) {
            return InstallKind::Rpm;
        }
    }
    InstallKind::Unknown
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub current: String,
    pub latest: String,
    pub url: String,
    pub newer: bool,
    pub kind: InstallKind,
    /// `idle`, `downloading`, `ready`, `installing`, `error`.
    pub state: String,
    /// İndirme ilerlemesi (0–1).
    pub progress: Option<f64>,
    pub error: Option<String>,
    #[serde(skip)]
    asset: Option<Asset>,
    #[serde(skip)]
    file: Option<PathBuf>,
}

#[derive(Debug, Clone)]
struct Asset {
    name: String,
    url: String,
    size: u64,
    sha256: Option<String>,
}

static LATEST: Mutex<Option<UpdateInfo>> = Mutex::new(None);
static BUSY: Mutex<bool> = Mutex::new(false);

/// Bulunan yeni sürüm (tepsi menüsü ve Hakkında penceresi için).
pub fn available() -> Option<UpdateInfo> {
    LATEST.lock().clone().filter(|u| u.newer)
}

pub fn status() -> Option<UpdateInfo> {
    LATEST.lock().clone()
}

fn set_state(app: &AppHandle, f: impl FnOnce(&mut UpdateInfo)) {
    let snapshot = {
        let mut l = LATEST.lock();
        let Some(u) = l.as_mut() else { return };
        f(u);
        u.clone()
    };
    let _ = app.emit("idc://update", &snapshot);
}

fn parse(v: &str) -> Vec<u64> {
    v.trim_start_matches('v').split(['.', '-']).take(3).map(|p| p.parse().unwrap_or(0)).collect()
}

pub fn is_newer(latest: &str, current: &str) -> bool {
    parse(latest) > parse(current)
}

fn client() -> Option<reqwest::Client> {
    reqwest::Client::builder().user_agent("InternetDownloadCenter").timeout(Duration::from_secs(600)).connect_timeout(Duration::from_secs(20)).build().ok()
}

/// Son sürümü sorar. Yeniyse bir kez bildirim gösterir; `manual` ise sonuç her durumda bildirilir.
pub async fn check(app: &AppHandle, manual: bool) -> Option<UpdateInfo> {
    let resp = client()?.get(RELEASES_API).header("Accept", "application/vnd.github+json").send().await.ok()?;
    if !resp.status().is_success() {
        tracing::info!("sürüm denetimi: HTTP {}", resp.status());
        return None;
    }
    let v: serde_json::Value = serde_json::from_slice(&resp.bytes().await.ok()?).ok()?;
    let tag = v.get("tag_name")?.as_str()?.to_string();
    let url = v.get("html_url").and_then(|u| u.as_str()).unwrap_or(RELEASES_PAGE).to_string();
    let kind = install_kind();
    let asset = kind.asset_suffix().and_then(|suf| {
        v.get("assets")?.as_array()?.iter().find_map(|a| {
            let name = a.get("name")?.as_str()?;
            if !name.ends_with(suf) {
                return None;
            }
            Some(Asset {
                name: name.to_string(),
                url: a.get("browser_download_url")?.as_str()?.to_string(),
                size: a.get("size").and_then(|s| s.as_u64()).unwrap_or(0),
                sha256: a.get("digest").and_then(|d| d.as_str()).and_then(|d| d.strip_prefix("sha256:")).map(|d| d.to_lowercase()),
            })
        })
    });
    let current = env!("CARGO_PKG_VERSION").to_string();
    let latest = tag.trim_start_matches('v').to_string();
    let newer = is_newer(&tag, &current);
    {
        let mut l = LATEST.lock();
        // Aynı sürüm için süren ya da biten indirme durumunu koru.
        let keep = l.as_ref().filter(|u| u.latest == latest && u.state != "idle" && u.state != "error").cloned();
        *l = Some(keep.unwrap_or(UpdateInfo { current: current.clone(), latest: latest.clone(), url, newer, kind, state: "idle".into(), progress: None, error: None, asset, file: None }));
    }
    let info = status()?;
    let _ = app.emit("idc://update", &info);
    crate::tray::refresh(app);
    if info.newer {
        let stamp = idc_core::paths::config_dir().join("update-notified.txt");
        let seen = std::fs::read_to_string(&stamp).unwrap_or_default();
        if manual || seen.trim() != info.latest {
            crate::notify(app, if kind == InstallKind::Unknown { "update" } else { "update_auto" }, &info.latest);
            let _ = std::fs::write(stamp, &info.latest);
        }
    } else if manual {
        crate::notify(app, "uptodate", &info.current);
    }
    Some(info)
}

fn updates_dir() -> PathBuf {
    let d = idc_core::paths::config_dir().join("updates");
    let _ = std::fs::create_dir_all(&d);
    d
}

/// Kurulum dosyasını indirir ve doğrular. Zaten indirilmişse yeniden indirmez.
pub async fn download(app: &AppHandle) -> anyhow::Result<PathBuf> {
    let info = available().ok_or_else(|| anyhow::anyhow!("yeni sürüm yok"))?;
    if let Some(f) = info.file.clone().filter(|f| f.exists()) {
        return Ok(f);
    }
    let asset = info.asset.clone().ok_or_else(|| anyhow::anyhow!("bu kurulum için güncelleme dosyası yok"))?;
    let target = updates_dir().join(&asset.name);
    // Önceki sürümlerin kalıntılarını temizle.
    if let Ok(rd) = std::fs::read_dir(updates_dir()) {
        for e in rd.flatten() {
            if e.path() != target {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
    set_state(app, |u| {
        u.state = "downloading".into();
        u.progress = Some(0.0);
        u.error = None;
    });
    let app2 = app.clone();
    download_to(&asset.url, asset.sha256.as_deref(), asset.size, &target, move |p| set_state(&app2, |u| u.progress = Some(p))).await?;
    let t2 = target.clone();
    set_state(app, |u| {
        u.state = "ready".into();
        u.progress = Some(1.0);
        u.file = Some(t2);
    });
    Ok(target)
}

/// Dosyayı indirir ve verilen SHA-256 değeriyle doğrular; uyuşmazsa dosyayı siler.
async fn download_to(url: &str, sha256: Option<&str>, size: u64, target: &Path, progress: impl Fn(f64)) -> anyhow::Result<()> {
    use futures_util::StreamExt;
    use sha2::Digest;
    use tokio::io::AsyncWriteExt;
    let resp = client().ok_or_else(|| anyhow::anyhow!("istemci"))?.get(url).send().await?.error_for_status()?;
    let total = resp.content_length().unwrap_or(size).max(1);
    let tmp = target.with_extension("part");
    let mut f = tokio::fs::File::create(&tmp).await?;
    let mut hasher = sha2::Sha256::new();
    let mut done = 0u64;
    let mut last = std::time::Instant::now();
    let mut stream = resp.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk?;
        hasher.update(&chunk);
        f.write_all(&chunk).await?;
        done += chunk.len() as u64;
        if last.elapsed() > Duration::from_millis(500) {
            last = std::time::Instant::now();
            progress((done as f64 / total as f64).min(1.0));
        }
    }
    f.flush().await?;
    drop(f);
    let got = hex::encode(hasher.finalize());
    if let Some(want) = sha256 {
        if !want.eq_ignore_ascii_case(&got) {
            let _ = std::fs::remove_file(&tmp);
            anyhow::bail!("indirilen dosya doğrulanamadı (SHA-256 uyuşmuyor)");
        }
    }
    std::fs::rename(&tmp, target)?;
    progress(1.0);
    Ok(())
}

/// Süren indirmeleri yeni sürümde sürdürmek için kaydeder.
fn remember_active(app: &AppHandle) {
    let ids: Vec<String> = crate::flows::state(app).engine.list().into_iter().filter(|v| v.status.is_active()).map(|v| v.id).collect();
    let _ = idc_core::store::write_json(&idc_core::paths::config_dir().join(RESUME_FILE), &ids);
}

/// Güncellemeden sonra ilk açılışta, kurulum anında süren indirmeleri yeniden başlatır.
pub fn resume_after_update(app: &AppHandle) {
    let path = idc_core::paths::config_dir().join(RESUME_FILE);
    if let Some(ids) = idc_core::store::read_json::<Vec<String>>(&path) {
        let _ = std::fs::remove_file(&path);
        if !ids.is_empty() {
            crate::flows::state(app).engine.start(&ids);
        }
    }
    // Kurulmuş güncelleme dosyalarını sil.
    if let Ok(rd) = std::fs::read_dir(idc_core::paths::config_dir().join("updates")) {
        for e in rd.flatten() {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

fn spawn_detached(cmd: &mut std::process::Command) -> std::io::Result<()> {
    cmd.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP | CREATE_NO_WINDOW
        cmd.creation_flags(0x0000_0008 | 0x0000_0200 | 0x0800_0000);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        unsafe {
            cmd.pre_exec(|| {
                libc::setsid();
                Ok(())
            });
        }
    }
    cmd.spawn().map(|_| ())
}

/// İndirilmiş güncellemeyi kurar ve programı kapatır; kurulumdan sonra yeni sürüm açılır.
pub async fn install(app: &AppHandle) -> anyhow::Result<()> {
    {
        let mut b = BUSY.lock();
        if *b {
            anyhow::bail!("güncelleme zaten kuruluyor");
        }
        *b = true;
    }
    let r = install_inner(app).await;
    if let Err(e) = &r {
        *BUSY.lock() = false;
        let msg = e.to_string();
        set_state(app, |u| {
            u.state = "error".into();
            u.error = Some(msg);
        });
    }
    r
}

async fn install_inner(app: &AppHandle) -> anyhow::Result<()> {
    let file = download(app).await?;
    let kind = install_kind();
    let exe = std::env::current_exe()?;
    set_state(app, |u| u.state = "installing".into());
    crate::notify(app, "update_installing", &available().map(|u| u.latest).unwrap_or_default());
    let pid = std::process::id();
    match kind {
        InstallKind::Setup => {
            // Kurulum, çalışan programı kendisi kapatır (NSIS kancası). Sessiz kurulumdan sonra yeniden aç.
            let script = format!(
                "@echo off\r\n:w\r\ntasklist /FI \"PID eq {pid}\" | find \"{pid}\" >nul && (timeout /t 1 /nobreak >nul & goto w)\r\n\"{}\" /S\r\nstart \"\" \"{}\"\r\n",
                file.display(),
                exe.display()
            );
            let bat = updates_dir().join("idc-update.cmd");
            std::fs::write(&bat, script)?;
            spawn_detached(std::process::Command::new("cmd").arg("/C").arg(&bat))?;
        }
        InstallKind::Portable => {
            let dir = exe.parent().ok_or_else(|| anyhow::anyhow!("program klasörü yok"))?;
            let tmp = updates_dir().join("portable");
            let script = format!(
                "$ErrorActionPreference='Stop'\r\nwhile (Get-Process -Id {pid} -ErrorAction SilentlyContinue) {{ Start-Sleep -Milliseconds 500 }}\r\nRemove-Item -Recurse -Force '{tmp}' -ErrorAction SilentlyContinue\r\nExpand-Archive -Force -Path '{zip}' -DestinationPath '{tmp}'\r\n$src = Join-Path '{tmp}' 'InternetDownloadCenter'\r\nCopy-Item -Recurse -Force (Join-Path $src '*') '{dir}'\r\nStart-Process '{exe}'\r\n",
                tmp = tmp.display(),
                zip = file.display(),
                dir = dir.display(),
                exe = exe.display()
            );
            let ps1 = updates_dir().join("idc-update.ps1");
            std::fs::write(&ps1, script)?;
            spawn_detached(std::process::Command::new("powershell").args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-WindowStyle", "Hidden", "-File"]).arg(&ps1))?;
        }
        InstallKind::AppImage => {
            let appimage = PathBuf::from(std::env::var("APPIMAGE")?);
            let staged = appimage.with_extension("AppImage.new");
            std::fs::copy(&file, &staged)?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(&staged, std::fs::Permissions::from_mode(0o755))?;
            }
            // Çalışan AppImage'ın yerine yenisi konabilir (Linux açık dosyayı silmez).
            std::fs::rename(&staged, &appimage)?;
            let script = format!("while kill -0 {pid} 2>/dev/null; do sleep 0.5; done; exec '{}'", appimage.display());
            spawn_detached(std::process::Command::new("sh").arg("-c").arg(script))?;
        }
        InstallKind::Deb | InstallKind::Rpm => {
            // Yönetici parolası sistemin kendi penceresiyle (polkit) sorulur; vazgeçilirse eski sürüm açılır.
            let install = if kind == InstallKind::Deb { format!("pkexec dpkg -i '{}'", file.display()) } else { format!("pkexec rpm -U --force '{}'", file.display()) };
            let script = format!("while kill -0 {pid} 2>/dev/null; do sleep 0.5; done; {install}; exec /usr/bin/internet-download-center");
            spawn_detached(std::process::Command::new("sh").arg("-c").arg(script))?;
        }
        InstallKind::Unknown => anyhow::bail!("bu kurulum kendiliğinden güncellenemez; yeni sürümü sürüm sayfasından indirin"),
    }
    remember_active(app);
    crate::quit(app).await;
    Ok(())
}

/// Arka plan denetimi: yeni sürüm varsa indirir; sessiz kurulabiliyorsa ve hiçbir indirme
/// sürmüyorsa kurar. deb/rpm'de parola istendiği için yalnız bildirir, kurulum tepsiden yapılır.
pub async fn auto(app: &AppHandle) {
    let st = crate::flows::state(app);
    let s = st.engine.settings();
    if !s.general.check_updates {
        return;
    }
    let Some(info) = check(app, false).await else { return };
    if !info.newer || info.kind == InstallKind::Unknown || !s.general.auto_install_updates {
        return;
    }
    if let Err(e) = download(app).await {
        tracing::warn!("güncelleme indirilemedi: {e}");
        let msg = e.to_string();
        set_state(app, |u| {
            u.state = "error".into();
            u.error = Some(msg);
        });
        return;
    }
    if !info.kind.silent() {
        crate::notify(app, "update_ready", &info.latest);
        return;
    }
    // Süren ya da kuyrukta bekleyen indirme varsa boşta olunca kur (en çok 6 saat bekle).
    for _ in 0..360 {
        let busy = st.engine.list().iter().any(|v| v.status.is_active() || v.status == idc_core::model::Status::Queued);
        if !busy {
            if let Err(e) = install(app).await {
                tracing::warn!("güncelleme kurulamadı: {e}");
            }
            return;
        }
        tokio::time::sleep(Duration::from_secs(60)).await;
    }
    crate::notify(app, "update_ready", &info.latest);
}

#[cfg(test)]
mod tests {
    /// Gerçek GitHub sürüm dosyasını indirip GitHub'ın verdiği SHA-256 ile doğrular (ağ gerekir):
    /// `cargo test -p internet-download-center -- --ignored release_download`
    #[tokio::test]
    #[ignore]
    async fn release_download() {
        let url = "https://github.com/fyildirim-debug/internetdownloadcenter/releases/download/v1.0.0/idc-chromium.zip";
        let good = "ddeca55c0f684fc900e4246b56d2e82b4f32903c4a8d15e0945193a0a8c6cbb5";
        let d = tempfile::tempdir().unwrap();
        let t = d.path().join("a.zip");
        super::download_to(url, Some(good), 0, &t, |_| {}).await.unwrap();
        assert!(t.exists());
        let t2 = d.path().join("b.zip");
        let bad = super::download_to(url, Some(&"0".repeat(64)), 0, &t2, |_| {}).await;
        assert!(bad.is_err() && !t2.exists() && !t2.with_extension("part").exists());
    }

    #[test]
    fn versions() {
        assert!(super::is_newer("v1.0.1", "1.0.0"));
        assert!(super::is_newer("v1.10.0", "1.9.9"));
        assert!(!super::is_newer("v1.0.0", "1.0.0"));
        assert!(!super::is_newer("0.9.0", "1.0.0"));
    }
}
