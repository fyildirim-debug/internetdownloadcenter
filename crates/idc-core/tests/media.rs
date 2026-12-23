//! Video indirmenin birleştirme adımı: sahte yt-dlp ve ffmpeg ile (ağ gerekmez).
//!
//! `IDC_TEST_YTDLP` gerçek yt-dlp yolunu, `IDC_TEST_MEDIA` yerel bir DASH adresini gösterirse
//! `real_ytdlp_merges` aynı yolu gerçek araçlarla dener.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;

use idc_core::model::*;
use idc_core::Engine;

/// Gerçek yt-dlp gibi davranır: parçaları geçici klasöre yazar, sonucu ana klasöre koyar.
/// Adres `yok` içeriyorsa sonuç dosyası olmadan "bitti" der; `ffmpegsiz` içeriyorsa ffmpeg
/// bulunamadığındaki gerçek uyarıyı yazar.
#[cfg(unix)]
const FAKE: &str = r#"#!/bin/sh
while [ $# -gt 0 ]; do
  case "$1" in
    --version) echo 2026.01.01; exit 0;;
    -P) case "$2" in temp:*) tmp="${2#temp:}";; *) home="$2";; esac; shift;;
    -o) out="$2"; shift;;
    --) url="$2"; shift;;
  esac
  shift
done
f="$(echo "$out" | sed 's/%(ext)s/mp4/')"
mkdir -p "$home/$tmp"
printf goruntu > "$home/$tmp/$f.f1.mp4"
printf ses > "$home/$tmp/$f.f2.m4a"
case "$url" in
  *ffmpegsiz*) echo "WARNING: You have requested merging of multiple formats but ffmpeg is not installed. The formats won't be merged" >&2; exec sleep 30;;
  *yok*) ;;
  *) cat "$home/$tmp/$f.f1.mp4" "$home/$tmp/$f.f2.m4a" > "$home/$f";;
esac
echo "IDCFILE|$home/$f"
"#;

#[cfg(unix)]
fn script(p: &Path, body: &str) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::write(p, body).unwrap();
    std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// Araç klasörü süreç genelinde tektir (`IDC_DATA_DIR`).
fn tools() -> &'static PathBuf {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| {
        let root = tempfile::tempdir().unwrap().keep();
        std::env::set_var("IDC_DATA_DIR", &root);
        let t = root.join("tools");
        std::fs::create_dir_all(&t).unwrap();
        match std::env::var("IDC_TEST_YTDLP") {
            Ok(real) => {
                std::fs::copy(&real, t.join(Path::new(&real).file_name().unwrap())).unwrap();
            }
            #[cfg(not(unix))]
            Err(_) => {}
            #[cfg(unix)]
            Err(_) => {
                script(&t.join("yt-dlp"), FAKE);
                // Sistemdeki ffmpeg gibi PATH'te: IDC'nin silip yeniden indireceği kopya değil.
                let bin = root.join("bin");
                std::fs::create_dir_all(&bin).unwrap();
                script(&bin.join("ffmpeg"), "#!/bin/sh\necho ffmpeg version 7.0\n");
                std::env::set_var("PATH", format!("{}:{}", bin.display(), std::env::var("PATH").unwrap()));
            }
        }
        t
    })
}

async fn download(url: &str, secs: u64) -> (tempfile::TempDir, Download) {
    tools();
    let dir = tempfile::tempdir().unwrap();
    let engine = Engine::new(dir.path().join("cfg"));
    let dl = dir.path().join("dl");
    let id = engine
        .add(AddRequest {
            request: RequestInfo { url: url.into(), ..Default::default() },
            file_name: Some("Video by test.mp4".into()),
            save_dir: Some(dl.to_string_lossy().into()),
            media: Some(MediaSpec { page_url: url.into(), title: Some("Video by test".into()), ..Default::default() }),
            start: true,
            ..Default::default()
        })
        .unwrap();
    for _ in 0..secs * 10 {
        let d = engine.get(&id).unwrap();
        if matches!(d.status, Status::Completed | Status::Error) {
            return (dir, d);
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("zaman aşımı: {:?}", engine.get(&id));
}

fn listing(dir: &tempfile::TempDir) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(dir.path().join("dl")).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into()).filter(|n: &String| !n.starts_with(".idc-")).collect();
    v.sort();
    v
}

/// Sahte araçlar kabuk betiğidir; Windows'ta yalnız gerçek araçlarla deneme çalışır.
fn fake() -> bool {
    cfg!(unix) && std::env::var("IDC_TEST_YTDLP").is_err()
}

#[tokio::test]
async fn only_the_finished_video_is_left() {
    if !fake() {
        return;
    }
    let (dir, d) = download("https://ornek.test/video", 30).await;
    assert_eq!(d.status, Status::Completed, "{:?}", d.error);
    assert_eq!(listing(&dir), ["Video by test.mp4"]);
    assert_eq!(std::fs::read(d.target_path()).unwrap(), b"goruntuses");
    assert!(!idc_core::media::parts_dir(&d).exists());
}

#[tokio::test]
async fn missing_result_is_an_error_not_an_empty_file() {
    if !fake() {
        return;
    }
    let (dir, d) = download("https://ornek.test/yok", 30).await;
    assert_eq!(d.status, Status::Error);
    assert!(d.error.unwrap().starts_with("merge_failed|"));
    assert!(listing(&dir).is_empty());
}

#[tokio::test]
async fn unmergeable_download_stops_early() {
    if !fake() {
        return;
    }
    let url = "https://ornek.test/ffmpegsiz";
    let t = std::time::Instant::now();
    let (dir, d) = download(url, 30).await;
    assert_eq!(d.status, Status::Error);
    assert!(d.error.unwrap().starts_with("ffmpeg_missing|"));
    assert!(t.elapsed() < Duration::from_secs(25));
    assert!(listing(&dir).is_empty());
}

#[tokio::test]
async fn real_ytdlp_merges() {
    let Ok(url) = std::env::var("IDC_TEST_MEDIA") else { return };
    // ffmpeg yoksa önce o iner (~200 MB).
    let (dir, d) = download(&url, 600).await;
    assert_eq!(d.status, Status::Completed, "{:?}", d.error);
    assert_eq!(listing(&dir), ["Video by test.mp4"]);
    assert!(!idc_core::media::parts_dir(&d).exists());
    println!("{} bayt: {}", d.size.unwrap(), d.target_path().display());
    let probe = tools().join(if cfg!(windows) { "ffprobe.exe" } else { "ffprobe" });
    let probe = if probe.is_file() { probe } else { "ffprobe".into() };
    let out = std::process::Command::new(probe).args(["-v", "error", "-show_entries", "stream=codec_type", "-of", "csv=p=0"]).arg(d.target_path()).output().unwrap();
    let s = String::from_utf8_lossy(&out.stdout).to_string();
    assert!(s.contains("video") && s.contains("audio"), "{s}");
}
