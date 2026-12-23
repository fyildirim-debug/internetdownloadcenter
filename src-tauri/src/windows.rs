//! Pencerelerin açılması. Her pencere aynı arayüz paketinin bir rotasıdır.

use std::collections::HashMap;

use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};

struct Spec {
    width: f64,
    height: f64,
    min: Option<(f64, f64)>,
    resizable: bool,
    /// Kimliğe göre ayrı pencere (her indirme için bir ilerleme penceresi gibi).
    per: Option<&'static str>,
}

fn spec(kind: &str) -> Spec {
    let s = |w, h, min, r, per| Spec { width: w, height: h, min, resizable: r, per };
    match kind {
        "main" => s(1040.0, 640.0, Some((760.0, 420.0)), true, None),
        "progress" => s(470.0, 300.0, None, true, Some("id")),
        "fileinfo" => s(580.0, 260.0, None, true, Some("token")),
        "complete" => s(480.0, 240.0, None, false, Some("id")),
        "addurl" => s(540.0, 200.0, None, true, None),
        "options" => s(780.0, 580.0, Some((640.0, 460.0)), true, None),
        "scheduler" => s(780.0, 540.0, Some((640.0, 420.0)), true, None),
        "batch" => s(600.0, 500.0, None, true, None),
        "grabber" => s(800.0, 580.0, Some((600.0, 420.0)), true, None),
        "media" => s(640.0, 600.0, Some((520.0, 420.0)), true, Some("token")),
        "about" => s(460.0, 340.0, None, false, None),
        "wizard" => s(760.0, 560.0, Some((640.0, 480.0)), true, None),
        "properties" => s(580.0, 520.0, None, true, Some("id")),
        "links" => s(800.0, 580.0, Some((600.0, 400.0)), true, Some("token")),
        _ => s(600.0, 400.0, None, true, None),
    }
}

fn encode(v: &str) -> String {
    url::form_urlencoded::byte_serialize(v.as_bytes()).collect()
}

pub fn label_for(kind: &str, params: &HashMap<String, String>) -> String {
    let sp = spec(kind);
    match sp.per.and_then(|k| params.get(k)) {
        Some(v) => format!("{}-{}", kind, v.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>()),
        None => kind.to_string(),
    }
}

/// İndirmeyle ilgili, açıldığında kesinlikle öne gelmesi gereken pencereler.
fn is_download_window(kind: &str) -> bool {
    matches!(kind, "fileinfo" | "progress" | "complete" | "media" | "links" | "addurl")
}

/// Pencereyi diğer programların (ör. tarayıcının) önüne getirir.
///
/// Windows, arka plandaki bir programın odağı almasına izin vermez; tarayıcıda bir bağlantıya
/// tıklanınca açılan pencere bu yüzden tarayıcının arkasında kalır. "Her zaman üstte" bayrağı bu
/// engele takılmaz. Ayar açıksa bayrak kalır, kapalıysa pencere öne geldikten sonra kaldırılır.
fn bring_to_front(app: &AppHandle, w: &tauri::WebviewWindow) {
    let pin = app.state::<crate::state::AppState>().engine.settings().downloads.windows_on_top;
    let _ = w.unminimize();
    let _ = w.show();
    let _ = w.set_always_on_top(true);
    let _ = w.set_focus();
    if !pin {
        let w = w.clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(1200));
            let _ = w.set_always_on_top(false);
        });
    }
}

/// Oluşturulmakta olan pencereler (aynı pencere iki kez açılmasın).
static CREATING: parking_lot::Mutex<Vec<String>> = parking_lot::Mutex::new(Vec::new());

/// Pencereyi açar; zaten açıksa öne getirir.
///
/// Windows'ta (WebView2) pencere, senkron bir komutun ya da olay işleyicisinin (menü, tepsi,
/// tek örnek) içinden oluşturulursa kilitlenir ve içi beyaz kalır. Bu yüzden pencere her zaman
/// ayrı bir iş parçacığında oluşturulur; oluşturma ana iş parçacığına oradan aktarılır.
/// `minimized=1` parametresi pencereyi simge durumunda açar.
pub fn open(app: &AppHandle, kind: &str, params: HashMap<String, String>) -> tauri::Result<()> {
    let label = label_for(kind, &params);
    if let Some(w) = app.get_webview_window(&label) {
        if is_download_window(kind) {
            bring_to_front(app, &w);
        } else {
            let _ = w.unminimize();
            let _ = w.show();
            let _ = w.set_focus();
        }
        return Ok(());
    }
    {
        let mut c = CREATING.lock();
        if c.contains(&label) {
            return Ok(());
        }
        c.push(label.clone());
    }
    let (app, kind) = (app.clone(), kind.to_string());
    std::thread::spawn(move || {
        if let Err(e) = build(&app, &kind, &label, params) {
            tracing::error!("{kind} penceresi açılamadı: {e}");
        }
        CREATING.lock().retain(|l| l != &label);
    });
    Ok(())
}

#[cfg(windows)]
pub fn native_theme(theme: &str) -> Option<tauri::Theme> {
    match theme {
        "light" => Some(tauri::Theme::Light),
        "dark" => Some(tauri::Theme::Dark),
        _ => None,
    }
}

fn build(app: &AppHandle, kind: &str, label: &str, mut params: HashMap<String, String>) -> tauri::Result<()> {
    let minimized = params.remove("minimized").as_deref() == Some("1");
    let sp = spec(kind);
    let query: Vec<String> = params.iter().map(|(k, v)| format!("{}={}", encode(k), encode(v))).collect();
    let url = format!("index.html#/{}{}{}", kind, if query.is_empty() { "" } else { "?" }, query.join("&"));
    // WebView2 ilk kareyi çizerken kayıtlı temayı kullan.
    let settings = app.state::<crate::state::AppState>().engine.settings();
    let theme = match settings.theme.as_str() {
        "dark" => "dark",
        "light" => "light",
        _ => "system",
    };
    let mut b = WebviewWindowBuilder::new(app, label, WebviewUrl::App(url.into()))
        .title("Internet Download Center")
        .inner_size(sp.width, sp.height)
        .resizable(sp.resizable)
        .center()
        .focused(true)
        .initialization_script(format!(
            "window.__IDC_SYS_LANG__ = '{}'; window.__IDC_THEME__ = '{theme}';",
            crate::sys_lang()
        ));
    if theme == "dark" {
        b = b.background_color(tauri::window::Color(35, 38, 43, 255));
    } else if theme == "light" {
        b = b.background_color(tauri::window::Color(240, 240, 240, 255));
    }
    #[cfg(windows)]
    {
        b = b.theme(native_theme(theme));
    }
    if let Some((w, h)) = sp.min {
        b = b.min_inner_size(w, h);
    }
    if kind == "main" {
        b = b.visible(true);
    }
    let front = is_download_window(kind) && !minimized;
    if front {
        b = b.always_on_top(true);
    }
    let w = b.build()?;
    if minimized {
        let _ = w.minimize();
    } else if front {
        bring_to_front(app, &w);
    }
    if kind == "main" {
        // Kapatınca tepsiye küçül (ayar açıksa).
        let app2 = app.clone();
        w.on_window_event(move |e| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = e {
                let st = app2.state::<crate::state::AppState>();
                let to_tray = st.engine.settings().general.close_to_tray && st.tray_ok.load(std::sync::atomic::Ordering::Relaxed);
                if to_tray && !st.quitting.load(std::sync::atomic::Ordering::Relaxed) {
                    api.prevent_close();
                    if let Some(w) = app2.get_webview_window("main") {
                        let _ = w.hide();
                    }
                }
            }
        });
    }
    Ok(())
}

pub fn open1(app: &AppHandle, kind: &str, key: &str, value: &str) {
    let mut p = HashMap::new();
    p.insert(key.to_string(), value.to_string());
    if let Err(e) = open(app, kind, p) {
        tracing::error!("{kind} penceresi açılamadı: {e}");
    }
}

pub fn show_main(app: &AppHandle) {
    if let Err(e) = open(app, "main", HashMap::new()) {
        tracing::error!("ana pencere açılamadı: {e}");
    }
}

pub fn close(app: &AppHandle, label: &str) {
    if let Some(w) = app.get_webview_window(label) {
        let _ = w.close();
    }
}
