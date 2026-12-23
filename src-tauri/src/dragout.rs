//! İnen dosyayı pencereden dışarı sürükleme (IDM'deki gibi masaüstüne, klasöre ya da başka
//! bir programa bırakma).
//!
//! Dosyayı biz taşımayız: işletim sisteminin sürükle bırak protokolüyle yalnız dosyanın yolunu
//! veririz, taşımayı ya da kopyalamayı bırakılan yer (Gezgin, Dolphin, Nautilus, WhatsApp…)
//! yapar. Bıraktıktan sonra dosyanın yeni yerini bulup indirme kaydını güncelleriz ki "Aç" ve
//! "Klasörü aç" çalışmaya devam etsin.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use idc_core::model::Status;
use idc_core::Engine;
use serde::Serialize;
use tauri::{AppHandle, Emitter};

/// `idc://moved` olayı: dosya bırakıldığı yere taşındı. `path` yeni yeri; başka diske
/// taşındıysa ya da çöpe atıldıysa bilinemez ve boş kalır.
#[derive(Clone, Serialize)]
pub struct Moved {
    pub id: String,
    pub path: Option<String>,
}

/// Dosyayı adından bağımsız tanıyan işaret: aynı disk içinde taşınınca yeni yolunu verir.
pub struct Tracker {
    #[cfg(unix)]
    file: Option<std::fs::File>,
    #[cfg(windows)]
    id: Option<(std::fs::File, i64)>,
}

impl Tracker {
    #[cfg(unix)]
    pub fn new(path: &Path) -> Self {
        Self { file: std::fs::File::open(path).ok() }
    }

    #[cfg(unix)]
    pub fn locate(&self) -> Option<PathBuf> {
        use std::os::fd::AsRawFd;
        use std::os::unix::fs::MetadataExt;
        let f = self.file.as_ref()?;
        let p = std::fs::read_link(format!("/proc/self/fd/{}", f.as_raw_fd())).ok()?;
        let (a, b) = (f.metadata().ok()?, std::fs::metadata(&p).ok()?);
        (a.ino() == b.ino() && a.dev() == b.dev() && !in_trash(&p)).then_some(p)
    }

    /// Dosyanın kendisi açık tutulmaz (Gezgin'in taşımasını engelleyebilir): disk kimliği ile
    /// klasörün tutamacı saklanır.
    #[cfg(windows)]
    pub fn new(path: &Path) -> Self {
        use std::os::windows::io::AsRawHandle;
        use ::windows::Win32::Foundation::HANDLE;
        use ::windows::Win32::Storage::FileSystem::{GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION};
        let id = (|| {
            let dir = open_shared(path.parent()?)?;
            let f = open_shared(path)?;
            let mut i = BY_HANDLE_FILE_INFORMATION::default();
            unsafe { GetFileInformationByHandle(HANDLE(f.as_raw_handle()), &mut i) }.ok()?;
            Some((dir, ((i.nFileIndexHigh as i64) << 32) | i.nFileIndexLow as i64))
        })();
        Self { id }
    }

    #[cfg(windows)]
    pub fn locate(&self) -> Option<PathBuf> {
        use std::os::windows::ffi::OsStringExt;
        use std::os::windows::io::{AsRawHandle, FromRawHandle};
        use ::windows::Win32::Foundation::HANDLE;
        use ::windows::Win32::Storage::FileSystem::*;
        let (dir, id) = self.id.as_ref()?;
        let desc = FILE_ID_DESCRIPTOR { dwSize: std::mem::size_of::<FILE_ID_DESCRIPTOR>() as u32, Type: FileIdType, Anonymous: FILE_ID_DESCRIPTOR_0 { FileId: *id } };
        let h = unsafe { OpenFileById(HANDLE(dir.as_raw_handle()), &desc, 0, FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE, None, FILE_FLAG_BACKUP_SEMANTICS) }.ok()?;
        let f = unsafe { std::fs::File::from_raw_handle(h.0) };
        let mut buf = vec![0u16; 32768];
        let n = unsafe { GetFinalPathNameByHandleW(HANDLE(f.as_raw_handle()), &mut buf, GETFINALPATHNAMEBYHANDLE_FLAGS(0)) } as usize;
        if n == 0 || n >= buf.len() {
            return None;
        }
        let s = std::ffi::OsString::from_wide(&buf[..n]).into_string().ok()?;
        let p = PathBuf::from(match s.strip_prefix(r"\\?\UNC\") {
            Some(r) => format!(r"\\{r}"),
            None => s.trim_start_matches(r"\\?\").to_string(),
        });
        (p.is_file() && !in_trash(&p)).then_some(p)
    }
}

#[cfg(windows)]
fn open_shared(p: &Path) -> Option<std::fs::File> {
    use std::os::windows::fs::OpenOptionsExt;
    // Yalnız öznitelik erişimi + klasör açabilme (FILE_FLAG_BACKUP_SEMANTICS).
    std::fs::OpenOptions::new().access_mode(0).share_mode(7).custom_flags(0x0200_0000).open(p).ok()
}

fn in_trash(p: &Path) -> bool {
    p.components().any(|c| {
        let c = c.as_os_str().to_string_lossy();
        c.eq_ignore_ascii_case("$Recycle.Bin") || c == "Trash" || c.starts_with(".Trash-")
    })
}

/// Dosyayı sürüklemeyi başlatır; kullanıcı bırakınca (ya da vazgeçince) döner.
/// Bir yere bırakıldıysa `true`.
pub async fn drag(app: &AppHandle, window: tauri::WebviewWindow, engine: Engine, id: String) -> Result<bool, String> {
    let d = engine.get(&id).ok_or("not_found")?;
    let path = d.target_path();
    if d.status != Status::Completed || !path.is_file() {
        return Err("file_missing".into());
    }
    let tracker = Tracker::new(&path);
    let (tx, rx) = tokio::sync::oneshot::channel();
    let (w, p) = (window.clone(), path.clone());
    window.run_on_main_thread(move || native::start(&w, &p, tx)).map_err(|e| e.to_string())?;
    let dropped = rx.await.map_err(|_| "drag_failed".to_string())??;
    if dropped {
        tauri::async_runtime::spawn(follow(app.clone(), engine, id, path, tracker));
    }
    Ok(dropped)
}

/// Bırakıldıktan sonra dosyanın yerinden ayrılmasını bekler. Büyük dosyanın başka diske
/// taşınması dakikalar sürebilir; kopyalandıysa dosya yerinde kalır ve bekleme kendiliğinden biter.
async fn follow(app: AppHandle, engine: Engine, id: String, path: PathBuf, tracker: Tracker) {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(600) {
        if !path.exists() {
            // İndirme bu sırada silindiyse ya da yeniden başlatıldıysa karışma.
            let same = engine.get(&id).map(|d| d.status == Status::Completed && d.target_path() == path).unwrap_or(false);
            if same {
                let to = tracker.locate();
                if let Some(p) = &to {
                    engine.relocate(&id, p);
                }
                let _ = app.emit("idc://moved", Moved { id, path: to.map(|p| p.to_string_lossy().into()) });
            }
            return;
        }
        let ms = if start.elapsed() < Duration::from_secs(10) { 150 } else { 1000 };
        tokio::time::sleep(Duration::from_millis(ms)).await;
    }
}

type Done = tokio::sync::oneshot::Sender<Result<bool, String>>;

#[cfg(target_os = "linux")]
mod native {
    use super::*;
    use gtk::prelude::*;
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    /// GTK'nın sürüklemesini pencere üzerinden başlatır (X11 ve Wayland).
    pub fn start(window: &tauri::WebviewWindow, path: &Path, done: Done) {
        let begin = || -> Result<(gtk::ApplicationWindow, gtk::gdk::DragContext, String), String> {
            let win = window.gtk_window().map_err(|e| e.to_string())?;
            let uri = gtk::glib::filename_to_uri(path, None).map_err(|e| e.to_string())?.to_string();
            let targets = gtk::TargetList::new(&[gtk::TargetEntry::new("text/uri-list", gtk::TargetFlags::empty(), 0)]);
            // Taşıma da kopyalama da önerilir: dosya yöneticisi aynı diskte taşır, sohbet ya da
            // tarayıcı gibi yalnız kopya kabul eden programlara da bırakılabilir.
            let ctx = win
                .drag_begin_with_coordinates(&targets, gtk::gdk::DragAction::MOVE | gtk::gdk::DragAction::COPY, 1, None, -1, -1)
                .ok_or("drag_failed")?;
            Ok((win, ctx, uri))
        };
        let (win, ctx, uri) = match begin() {
            Ok(x) => x,
            Err(e) => {
                let _ = done.send(Err(e));
                return;
            }
        };
        let (kind, _) = gtk::gio::content_type_guess(Some(path), &[]);
        ctx.drag_set_icon_gicon(&gtk::gio::content_type_get_icon(&kind), 0, 0);

        let dropped = Rc::new(Cell::new(false));
        let d2 = dropped.clone();
        ctx.connect_drop_performed(move |_, _| d2.set(true));
        let handlers: Rc<RefCell<Vec<gtk::glib::SignalHandlerId>>> = Default::default();
        let data = win.connect_drag_data_get(move |_, _, sel, _, _| {
            sel.set_uris(&[&uri]);
        });
        let d3 = dropped.clone();
        let failed = win.connect_drag_failed(move |_, _, _| {
            d3.set(false);
            gtk::glib::Propagation::Proceed
        });
        let done = Cell::new(Some(done));
        let h2 = handlers.clone();
        // Veri aktarımı bittikten sonra gelir.
        let end = win.connect_drag_end(move |w, _| {
            for h in h2.borrow_mut().drain(..) {
                w.disconnect(h);
            }
            if let Some(tx) = done.take() {
                let _ = tx.send(Ok(dropped.get()));
            }
        });
        handlers.borrow_mut().extend([data, failed, end]);
    }
}

#[cfg(windows)]
mod native {
    use super::*;
    use std::cell::Cell;
    use std::os::windows::ffi::OsStrExt;
    use std::rc::Rc;

    use ::windows::core::{implement, BOOL, HRESULT, PCWSTR};
    use ::windows::Win32::Foundation::{DRAGDROP_S_CANCEL, DRAGDROP_S_DROP, DRAGDROP_S_USEDEFAULTCURSORS, S_OK};
    use ::windows::Win32::System::Com::{IDataObject, DVASPECT_CONTENT, FORMATETC, STGMEDIUM, STGMEDIUM_0, TYMED_HGLOBAL};
    use ::windows::Win32::System::DataExchange::RegisterClipboardFormatW;
    use ::windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
    use ::windows::Win32::System::Ole::{IDropSource, IDropSource_Impl, OleInitialize, DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_LINK, DROPEFFECT_MOVE};
    use ::windows::Win32::System::SystemServices::{MK_LBUTTON, MODIFIERKEYS_FLAGS};
    use ::windows::Win32::UI::Shell::{BHID_DataObject, IShellItem, SHCreateItemFromParsingName, SHDoDragDrop, CFSTR_PREFERREDDROPEFFECT};

    #[implement(IDropSource)]
    struct Source(Rc<Cell<bool>>);

    #[allow(non_snake_case)]
    impl IDropSource_Impl for Source_Impl {
        fn QueryContinueDrag(&self, esc: BOOL, keys: MODIFIERKEYS_FLAGS) -> HRESULT {
            if esc.as_bool() {
                DRAGDROP_S_CANCEL
            } else if (keys & MK_LBUTTON).0 == 0 {
                self.0.set(true);
                DRAGDROP_S_DROP
            } else {
                S_OK
            }
        }
        fn GiveFeedback(&self, _: DROPEFFECT) -> HRESULT {
            DRAGDROP_S_USEDEFAULTCURSORS
        }
    }

    /// Kabuğun kendi veri nesnesiyle sürükler: Gezgin dosyayı kendi penceresinden sürüklenmiş
    /// gibi görür, simgesi de kendiliğinden gelir. Kullanıcı bırakana kadar dönmez.
    pub fn start(window: &tauri::WebviewWindow, path: &Path, done: Done) {
        let run = || -> ::windows::core::Result<bool> {
            let hwnd = window.hwnd().ok();
            // Kabuk yolu ters bölü ister ("D:/İndirilenler" gibi elle yazılmış klasörler).
            let wide: Vec<u16> = path.as_os_str().encode_wide().map(|c| if c == b'/' as u16 { b'\\' as u16 } else { c }).chain(Some(0)).collect();
            let dropped = Rc::new(Cell::new(false));
            unsafe {
                let _ = OleInitialize(None);
                let item: IShellItem = SHCreateItemFromParsingName(PCWSTR(wide.as_ptr()), None)?;
                let data: IDataObject = item.BindToHandler(None, &BHID_DataObject)?;
                prefer_move(&data);
                let src: IDropSource = Source(dropped.clone()).into();
                SHDoDragDrop(hwnd, &data, &src, DROPEFFECT_COPY | DROPEFFECT_MOVE | DROPEFFECT_LINK)?;
            }
            Ok(dropped.get())
        };
        let _ = done.send(run().map_err(|e| e.to_string()));
    }

    /// Gezgin farklı diske bırakınca normalde kopyalar; burada da taşıması istenir.
    /// (Ctrl basılıysa yine kopyalar.)
    unsafe fn prefer_move(data: &IDataObject) {
        let fmt = FORMATETC { cfFormat: RegisterClipboardFormatW(CFSTR_PREFERREDDROPEFFECT) as u16, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 };
        let Ok(mem) = GlobalAlloc(GMEM_MOVEABLE, 4) else { return };
        let p = GlobalLock(mem) as *mut u32;
        if p.is_null() {
            return;
        }
        *p = DROPEFFECT_MOVE.0;
        let _ = GlobalUnlock(mem);
        let med = STGMEDIUM { tymed: TYMED_HGLOBAL.0 as u32, u: STGMEDIUM_0 { hGlobal: mem }, pUnkForRelease: std::mem::ManuallyDrop::new(None) };
        // Başarılı olursa belleği veri nesnesi serbest bırakır.
        let _ = data.SetData(&fmt, &med, true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tracker_follows_a_moved_file() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().canonicalize().unwrap();
        let from = root.join("Türkçe dosya ğüş.bin");
        std::fs::write(&from, b"x").unwrap();
        let sub = root.join("başka klasör");
        std::fs::create_dir(&sub).unwrap();
        let t = Tracker::new(&from);
        // Gezgin aynı adlı dosya varken "ikisini de sakla" ile yeni ad verebilir.
        let to = sub.join("Türkçe dosya ğüş (2).bin");
        std::fs::rename(&from, &to).unwrap();
        assert_eq!(t.locate().unwrap().canonicalize().unwrap(), to.canonicalize().unwrap());
        std::fs::remove_file(&to).unwrap();
        assert_eq!(t.locate(), None);
    }

    #[test]
    fn trash_is_not_a_new_place() {
        assert!(in_trash(Path::new("/home/u/.local/share/Trash/files/a.zip")));
        assert!(in_trash(Path::new("/mnt/d/.Trash-1000/files/a.zip")));
        assert!(!in_trash(Path::new("/home/u/Masaüstü/a.zip")));
    }
}
