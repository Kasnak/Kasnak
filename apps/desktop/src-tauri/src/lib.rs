//! # kasnak-desktop
//!
//! The Kasnak desktop shell (owned by the **desktop team**): a Tauri 2 app that hosts the
//! shared React UI (`@kasnak/ui`) and exposes the Rust engine to it.
//!
//! - [`engine_cmds`]: every `EngineApi` method as a Tauri command. The engine sits in a
//!   `Mutex` ([`session::DocHandle`]); calls run on blocking worker threads.
//! - [`host`]: `HostApi` services: file I/O by path, settings, autosave + crash recovery,
//!   external links.
//! - [`ai`]: `AiApi`: provider configs (JSON, no keys), OS keychain, assistant turns.
//! - [`framing`]: the binary frame used for stitch buffers and other bytes-plus-metadata
//!   results (documented in `docs/desktop.md`).
//! - [`window`]: main window creation, title mirroring (`document.title`), close confirmation.
//!
//! Window chrome: the title shows the design name and a dirty marker; closing with
//! unsaved changes asks for confirmation; window size/position are remembered
//! (`tauri-plugin-window-state`). A `.kas` (or `.svg`/machine file) passed on the command
//! line — which is how OS file associations launch the app on Windows and Linux — is opened
//! before the UI loads.

pub mod ai;
pub mod engine_cmds;
pub mod framing;
pub mod host;
pub mod session;
pub mod window;

use kasnak_engine::Engine;
use session::{DocHandle, Session, refresh_chrome};
use std::path::PathBuf;
use std::sync::PoisonError;
use tauri::{AppHandle, Manager, RunEvent};
use tauri_plugin_dialog::{DialogExt, MessageDialogKind};
use tauri_plugin_window_state::StateFlags;

/// First command-line argument that names an existing file (file associations pass the
/// document path as an argument on Windows and Linux).
fn startup_file() -> Option<PathBuf> {
    std::env::args_os()
        .skip(1)
        .map(PathBuf::from)
        .find(|p| p.is_file() && !p.to_string_lossy().starts_with('-'))
}

/// Load the startup file into the engine before the UI asks for the document.
fn open_startup_file(app: &AppHandle) {
    let Some(path) = startup_file() else { return };
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let handle = app.state::<DocHandle>();
    let mut s = handle.session.lock().unwrap_or_else(PoisonError::into_inner);
    let result = std::fs::read(&path)
        .map_err(|e| e.to_string())
        .and_then(|bytes| engine_cmds::open_bytes(&mut s, &name, &bytes));
    if let Err(e) = result {
        eprintln!("kasnak: cannot open {}: {e}", path.display());
        app.dialog()
            .message(format!("Kasnak could not open “{name}”:\n{e}"))
            .title("Kasnak")
            .kind(MessageDialogKind::Error)
            .show(|_| {});
    }
    refresh_chrome(app, &s);
}

/// Start the desktop app.
pub fn run() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(
            tauri_plugin_window_state::Builder::new()
                .with_state_flags(StateFlags::SIZE | StateFlags::POSITION | StateFlags::MAXIMIZED)
                .build(),
        )
        .manage(DocHandle::new(Session::new(Engine::new())))
        .manage(window::CloseState::default())
        .setup(|app| {
            let host = host::HostState::init(app.handle())?;
            app.manage(host);
            window::create_main_window(app.handle())?;
            open_startup_file(app.handle());
            // Warm the font list (system font enumeration can take a moment).
            std::thread::spawn(|| {
                let _ = engine_cmds::font_list();
            });
            Ok(())
        })
        .on_window_event(window::on_window_event)
        .invoke_handler(tauri::generate_handler![
            engine_cmds::state,
            engine_cmds::design,
            engine_cmds::new_design,
            engine_cmds::apply,
            engine_cmds::undo,
            engine_cmds::redo,
            engine_cmds::auto_sequence,
            engine_cmds::mark_saved,
            engine_cmds::pattern,
            engine_cmds::preview_pattern,
            engine_cmds::object_stitches,
            engine_cmds::object_outlines,
            engine_cmds::object_bounds,
            engine_cmds::hit_test,
            engine_cmds::objects_in_rect,
            engine_cmds::stats,
            engine_cmds::validate,
            engine_cmds::machines,
            engine_cmds::fabrics,
            engine_cmds::thread_charts,
            engine_cmds::fonts,
            engine_cmds::open_file,
            engine_cmds::save_kas,
            engine_cmds::export_machine,
            engine_cmds::render_png,
            engine_cmds::import_svg,
            engine_cmds::auto_digitize,
            engine_cmds::analyze_image,
            host::read_file,
            host::write_file,
            host::load_setting,
            host::save_setting,
            host::autosave,
            host::take_recovery,
            host::clear_recovery,
            host::open_url,
            ai::ai_presets,
            ai::ai_providers,
            ai::ai_save_provider,
            ai::ai_remove_provider,
            ai::ai_test_provider,
            ai::ai_list_models,
            ai::ai_chat,
            window::close_probe_reply,
        ])
        .build(tauri::generate_context!())
        .expect("error while starting Kasnak");

    app.run(|app, event| {
        if let RunEvent::Exit = event
            && let Some(host) = app.try_state::<host::HostState>()
        {
            host.clean_exit();
        }
    });
}
