//! Files on phones and tablets (PLAN.md D-121).
//!
//! The system pickers and "Open with" hand out an address (`content://…` on Android, `file://…`
//! on iOS) instead of a path; plugin-fs opens both kinds. Sharing hands copies in the app's cache
//! to another app. A small Kotlin plugin writes and shares on Android (`FilesPlugin.kt`); iOS shares
//! with `navigator.share`.

use crate::host::MAX_READ_BYTES;
use crate::session::CmdResult;
use std::io::Read;
use tauri::{AppHandle, Manager};
use tauri_plugin_fs::{FilePath, FsExt, OpenOptions};

fn open(app: &AppHandle, address: &str, options: OpenOptions) -> CmdResult<std::fs::File> {
    let Ok(path) = address.parse::<FilePath>();
    app.fs().open(path, options).map_err(|e| format!("cannot open the file: {e}"))
}

/// The whole file behind `address`, with the size limit of `read_file`.
pub fn read(app: &AppHandle, address: &str) -> CmdResult<Vec<u8>> {
    let file = open(app, address, OpenOptions::new().read(true).clone())?;
    let mut bytes = Vec::new();
    file.take(MAX_READ_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("cannot read the file: {e}"))?;
    if bytes.len() as u64 > MAX_READ_BYTES {
        return Err("the file is too large".into());
    }
    Ok(bytes)
}

/// Replace the content of the file the save dialog made.
#[cfg(not(target_os = "android"))]
pub fn write(app: &AppHandle, address: &str, bytes: &[u8]) -> CmdResult<()> {
    use std::io::Write;
    let options = OpenOptions::new().write(true).truncate(true).create(true).clone();
    let mut file = open(app, address, options)?;
    file.write_all(bytes).and_then(|()| file.sync_all()).map_err(|e| format!("cannot save the file: {e}"))
}

#[cfg(target_os = "android")]
pub use android::write;

/// The name people see for a picked file (an Android address does not contain it).
#[tauri::command]
pub async fn file_name(app: AppHandle, path: String) -> CmdResult<String> {
    crate::session::blocking("file_name", move || {
        // iOS gives file addresses, with %20 for a space.
        #[cfg(target_os = "ios")]
        let path = tauri::Url::parse(&path)
            .ok()
            .and_then(|url| url.to_file_path().ok())
            .map_or(path, |file| file.to_string_lossy().into_owned());
        app.path().file_name(&path).ok_or_else(|| "the file has no name".into())
    })
    .await
}

/// Is a real keyboard connected? The page hears of changes through its `kasnak-keyboard` event.
#[tauri::command]
pub async fn keyboard_connected(app: AppHandle) -> bool {
    #[cfg(target_os = "android")]
    return android::keyboard_connected(&app);
    #[cfg(target_os = "ios")]
    return ios::keyboard_connected(&app);
}

#[cfg(target_os = "ios")]
pub mod ios {
    use block2::RcBlock;
    use objc2::rc::Retained;
    use objc2::runtime::{AnyClass, AnyObject, Imp, Sel};
    use objc2::{class, msg_send, sel};
    use objc2_foundation::{NSArray, NSNotification, NSNotificationCenter, NSString};
    use std::path::PathBuf;
    use std::ptr::NonNull;
    use std::sync::{Mutex, Once, OnceLock, PoisonError};
    use tauri::{AppHandle, Manager};

    // The Xcode project links it into the app (gen/apple/project.yml), this line into the library cargo builds.
    #[link(name = "GameController", kind = "framework")]
    unsafe extern "C" {
        static GCKeyboardDidConnectNotification: &'static NSString;
        static GCKeyboardDidDisconnectNotification: &'static NSString;
    }

    type Connect = extern "C-unwind" fn(&AnyObject, Sel, *mut AnyObject, *mut AnyObject, *mut AnyObject);
    static TAO_CONNECT: OnceLock<Connect> = OnceLock::new();
    static START_FILES: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

    /// A design that starts the app comes with the scene that connects (`UIApplicationSceneManifest`), and tao drops
    /// it there. Call this between building the app and running it; then `start_files` has it.
    /// shortcut: reads along in tao's scene delegate, until Tauri uses tao 0.38 (tauri-apps/tao#1376).
    pub fn watch_start() {
        let name = sel!(scene:willConnectToSession:options:);
        // SAFETY: tao made this class with its event loop, and the method has this signature.
        unsafe {
            if let Some(method) = AnyClass::get(c"TaoSceneDelegate").and_then(|c| c.instance_method(name)) {
                let tao = method.set_implementation(std::mem::transmute::<Connect, Imp>(connect));
                let _ = TAO_CONNECT.set(std::mem::transmute::<Imp, Connect>(tao));
            }
        }
    }

    extern "C-unwind" fn connect(
        this: &AnyObject,
        name: Sel,
        scene: *mut AnyObject,
        session: *mut AnyObject,
        options: *mut AnyObject,
    ) {
        // SAFETY: `options` are UISceneConnectionOptions; an ordinary start has no URLContexts.
        unsafe {
            let contexts: *mut AnyObject =
                if options.is_null() { options } else { msg_send![options, URLContexts] };
            if !contexts.is_null() {
                let all: Retained<AnyObject> = msg_send![contexts, allObjects];
                let path = NSString::from_str("URL.absoluteString");
                let urls: Retained<NSArray<NSString>> = msg_send![&*all, valueForKeyPath: &*path];
                let files = urls.iter().map(|u| u.to_string()).filter(|u| u.starts_with("file:"));
                START_FILES.lock().unwrap_or_else(PoisonError::into_inner).extend(files.map(PathBuf::from));
            }
        }
        TAO_CONNECT.get().expect("set together with this function")(this, name, scene, session, options);
    }

    pub fn start_files() -> Vec<PathBuf> {
        std::mem::take(&mut *START_FILES.lock().unwrap_or_else(PoisonError::into_inner))
    }

    fn connected() -> bool {
        // SAFETY: a class property without arguments; nil without a keyboard.
        let keyboard: *mut AnyObject = unsafe { msg_send![class!(GCKeyboard), coalescedKeyboard] };
        !keyboard.is_null()
    }

    /// The first call also starts to watch for keyboards that come and go.
    pub fn keyboard_connected(app: &AppHandle) -> bool {
        static WATCH: Once = Once::new();
        WATCH.call_once(|| {
            // SAFETY: both names are constants of the GameController framework.
            for name in unsafe { [GCKeyboardDidConnectNotification, GCKeyboardDidDisconnectNotification] } {
                let app = app.clone();
                let changed = RcBlock::new(move |_: NonNull<NSNotification>| {
                    if let Some(page) = app.webview_windows().values().next() {
                        let event =
                            format!("new CustomEvent('kasnak-keyboard', {{ detail: {} }})", connected());
                        let _ = page.eval(format!("window.dispatchEvent({event})"));
                    }
                });
                // SAFETY: the block only touches thread-safe handles; the observer lives as long as the app.
                let observer = unsafe {
                    NSNotificationCenter::defaultCenter().addObserverForName_object_queue_usingBlock(
                        Some(name),
                        None,
                        None,
                        &changed,
                    )
                };
                std::mem::forget(observer);
            }
        });
        connected()
    }
}

#[cfg(target_os = "android")]
pub mod android {
    use crate::framing::{base_name, split_frame};
    use crate::host::raw_body;
    use crate::session::{CmdResult, blocking};
    use serde::Deserialize;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use tauri::plugin::{Builder, PluginHandle, TauriPlugin};
    use tauri::{AppHandle, Manager, Wry, ipc::Request};

    /// `FilesPlugin.kt` in the Android project.
    struct Files(PluginHandle<Wry>);

    pub fn files_plugin() -> TauriPlugin<Wry> {
        Builder::new("kasnak-files")
            .setup(|app, api| {
                app.manage(Files(api.register_android_plugin("org.kasnak.app", "FilesPlugin")?));
                Ok(())
            })
            .build()
    }

    /// Not through plugin-fs: it detaches the file descriptor, so Android notes the size before the
    /// bytes are there and other apps see an empty file. The bytes go by a copy in the cache, because a message
    /// to Kotlin ends at 20 million characters.
    pub fn write(app: &AppHandle, address: &str, bytes: &[u8]) -> CmdResult<()> {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let dir = app.path().app_cache_dir().map_err(|e| e.to_string())?;
        let copy = dir.join(format!("save-{}", NEXT.fetch_add(1, Ordering::Relaxed)));
        let saved = std::fs::write(&copy, bytes).map_err(|e| e.to_string()).and_then(|()| {
            app.state::<Files>()
                .0
                .run_mobile_plugin::<()>("write", serde_json::json!({ "address": address, "file": copy }))
                .map_err(|e| e.to_string())
        });
        let _ = std::fs::remove_file(&copy);
        saved.map_err(|e| format!("cannot save the file: {e}"))
    }

    pub fn keyboard_connected(app: &AppHandle) -> bool {
        #[derive(Deserialize)]
        struct Keyboard {
            connected: bool,
        }
        let answer = app.state::<Files>().0.run_mobile_plugin::<Keyboard>("keyboard", ());
        answer.is_ok_and(|k| k.connected)
    }

    #[derive(Deserialize)]
    struct SharedFile {
        name: String,
        length: usize,
    }

    /// Offer files to other apps (`HostApi.shareFiles`): a frame `[{name, length}]` + the bytes.
    #[tauri::command]
    pub async fn share_files(app: AppHandle, request: Request<'_>) -> CmdResult<()> {
        let body = raw_body(&request)?;
        blocking("share_files", move || {
            let (header, mut rest) = split_frame(&body).ok_or("invalid share request")?;
            let files: Vec<SharedFile> = serde_json::from_str(header).map_err(|e| e.to_string())?;
            // The app reading the last share may still be busy with it, so the copies stay until
            // the next one; the system empties the cache when it needs the space.
            let dir = app.path().app_cache_dir().map_err(|e| e.to_string())?.join("share");
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).map_err(|e| format!("cannot share: {e}"))?;
            let mut paths = Vec::new();
            for f in files {
                let (bytes, tail) = rest.split_at_checked(f.length).ok_or("invalid share request")?;
                rest = tail;
                let path = dir.join(base_name(&f.name));
                std::fs::write(&path, bytes).map_err(|e| format!("cannot share {}: {e}", f.name))?;
                paths.push(path);
            }
            app.state::<Files>()
                .0
                .run_mobile_plugin::<()>("share", serde_json::json!({ "files": paths }))
                .map_err(|e| e.to_string())
        })
        .await
    }
}
