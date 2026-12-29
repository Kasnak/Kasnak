//! # kasnak-desktop
//!
//! The Kasnak desktop shell (owned by the **desktop team**): a Tauri 2 app that hosts the
//! shared React UI (`@kasnak/ui`) and exposes the Rust engine to it.
//!
//! - [`engine_cmds`]: every `EngineApi` method as a Tauri command, per document (tabs, PLAN.md
//!   D-39): [`session::Documents`] holds one `Mutex<Session>` per open document; calls run on
//!   blocking worker threads and lock only their document.
//! - [`host`]: `HostApi` services: file I/O by path, settings, per-document autosave + crash
//!   recovery, files opened while the app runs, external links.
//! - [`ai`]: `AiApi`: provider configs (JSON, no keys), OS keychain, assistant turns on the
//!   active document.
//! - [`engine_k3`]: wave K3 engine calls (reports, vector files, user thread charts, import
//!   report, "Update to current defaults").
//! - [`engine_k45`]: waves K4 / K5 engine calls (fonts, text to objects, letter layout, roster
//!   and hooping exports, multi-hooping, split, appliqué batching, motifs).
//! - [`library`]: the design library, removable drives, revealing files and picking folders
//!   (`HostApi.library`, `removableDrives`, `revealPath`, `pickFolder`; D-52).
//! - [`framing`]: the binary frame used for stitch buffers and other bytes-plus-metadata
//!   results (documented in `docs/desktop.md`).
//! - [`window`]: main window creation, title mirroring (`document.title`), close confirmation.
//! - [`mcp`]: local MCP server for external AI apps (off by default) on the active document.
//! - [`crash`]: crash logs (panic hook, UI errors) and the crash notice for "Report a problem".
//! - [`updates`], [`file_update`] (Windows): signed in-app updates; on Windows only the program
//!   files are swapped in, then the app restarts.
//! - [`mobile`] (Android, iOS): files by address and sharing with other apps. Phones and tablets
//!   run the same engine without `ai`, `mcp`, `library` and `updates` (PLAN.md D-121).
//!
//! Window chrome: the title shows the design name and a dirty marker; closing with
//! unsaved changes asks for confirmation; window size/position are remembered
//! (`tauri-plugin-window-state`). A file passed on the command line — which is how OS file
//! associations launch the app on Windows and Linux — is handed to the UI once through
//! `HostApi.startupFile`. Later launches forward their file arguments to the running instance
//! (`tauri-plugin-single-instance`), which queues them for `HostApi.onOpenFiles`; macOS
//! open-document events take the same path.

#[cfg(desktop)]
pub mod ai;
pub mod crash;
pub mod engine_cmds;
pub mod engine_k3;
pub mod engine_k45;
pub mod engine_z;
#[cfg(windows)]
pub mod file_update;
pub mod framing;
pub mod host;
#[cfg(desktop)]
pub mod library;
#[cfg(desktop)]
pub mod mcp;
#[cfg(mobile)]
pub mod mobile;
pub mod session;
#[cfg(desktop)]
pub mod updates;
pub mod window;

use session::Documents;
use tauri::{Manager, RunEvent};

/// Set to run several independent Kasnak processes (QA, development).
#[cfg(desktop)]
pub const MULTI_INSTANCE_ENV: &str = "KASNAK_MULTI_INSTANCE";

/// Start the app.
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    #[cfg(windows)]
    {
        // Before anything else: the elevated update swap never starts the app, and a restart
        // after an update waits for the old process before the single-instance check.
        let args: Vec<std::ffi::OsString> = std::env::args_os().collect();
        if let Some(code) = file_update::apply_from_args(&args) {
            std::process::exit(code);
        }
        file_update::wait_for_old(&args);
    }
    let builder = tauri::Builder::default();
    #[cfg(desktop)]
    let builder = desktop_plugins(builder);
    #[cfg(mobile)]
    let builder = builder.plugin(tauri_plugin_fs::init());
    #[cfg(target_os = "android")]
    let builder = builder.plugin(mobile::android::files_plugin());
    let app = builder
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .manage(Documents::new())
        .manage(window::CloseState::default())
        .setup(|app| {
            // MA-15: crash logs and the panic hook first, so a failing start is logged too.
            let crashes = crash::install(app.handle())?;
            let host = host::HostState::init(app.handle())?;
            // Phones close apps in the background: no crash, and the autosave is offered as usual.
            crashes.set_last_exit(cfg!(desktop) && host.unclean_exit);
            app.manage(crashes);
            app.manage(host);
            #[cfg(windows)]
            file_update::cleanup(app.handle());
            window::create_main_window(app.handle())?;
            #[cfg(desktop)]
            mcp::autostart(app.handle());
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
            engine_cmds::top_pattern,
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
            engine_cmds::document_list,
            engine_cmds::create_document,
            engine_cmds::activate_document,
            engine_cmds::close_document,
            engine_cmds::read_emb,
            engine_cmds::put_asset,
            engine_cmds::get_asset,
            engine_cmds::digitize_backdrop_region,
            engine_cmds::geometry_outline,
            engine_cmds::geometry_boolean,
            engine_cmds::geometry_offset,
            engine_cmds::geometry_simplify,
            engine_cmds::geometry_break_apart,
            engine_cmds::geometry_divide,
            engine_cmds::geometry_knife,
            engine_cmds::density_grid,
            engine_cmds::preview_colors,
            engine_k3::report,
            engine_k3::export_vector,
            engine_k3::import_vector,
            engine_k3::set_user_charts,
            engine_k3::parse_thread_chart,
            engine_k3::conversion_table,
            engine_k3::last_import_report,
            engine_k3::upgrade_defaults,
            engine_k3::reduce_thread_stacks,
            engine_k45::font_info,
            engine_k45::convert_font,
            engine_k45::text_to_objects,
            engine_k45::break_into_columns,
            engine_k45::glyph_layout,
            engine_k45::export_roster,
            engine_k45::export_hoopings,
            engine_k45::hooping_plan,
            engine_k45::hooping_pattern,
            engine_k45::split_object_at,
            engine_k45::batch_applique,
            engine_k45::builtin_motifs,
            engine_k45::motif_from_object,
            engine_z::simplify_design,
            engine_z::convert_stitches,
            engine_z::make_swatches,
            engine_z::measure,
            engine_z::cuts,
            #[cfg(desktop)]
            library::library_folders,
            #[cfg(desktop)]
            library::library_add_folder,
            #[cfg(desktop)]
            library::library_remove_folder,
            #[cfg(desktop)]
            library::library_recent,
            #[cfg(desktop)]
            library::library_add_recent_folder,
            #[cfg(desktop)]
            library::library_scan,
            #[cfg(desktop)]
            library::library_thumbnail,
            #[cfg(desktop)]
            library::library_open,
            #[cfg(desktop)]
            library::library_convert,
            #[cfg(desktop)]
            library::library_contact_sheet,
            #[cfg(desktop)]
            library::reveal_path,
            #[cfg(desktop)]
            library::pick_folder,
            #[cfg(desktop)]
            library::removable_drives,
            host::read_file,
            host::write_file,
            #[cfg(desktop)]
            host::write_new_file,
            host::load_setting,
            host::save_setting,
            host::autosave,
            host::take_recovery,
            host::take_recoveries,
            host::clear_recovery,
            host::startup_file,
            host::take_open_files,
            host::open_url,
            #[cfg(mobile)]
            mobile::file_name,
            #[cfg(mobile)]
            mobile::keyboard_connected,
            #[cfg(target_os = "android")]
            mobile::android::share_files,
            crash::crash_report_write,
            crash::crash_status,
            #[cfg(desktop)]
            ai::ai_presets,
            #[cfg(desktop)]
            ai::ai_providers,
            #[cfg(desktop)]
            ai::ai_save_provider,
            #[cfg(desktop)]
            ai::ai_remove_provider,
            #[cfg(desktop)]
            ai::ai_test_provider,
            #[cfg(desktop)]
            ai::ai_list_models,
            #[cfg(desktop)]
            ai::ai_chat,
            #[cfg(desktop)]
            ai::ai_suggest_regions,
            window::close_probe_reply,
            #[cfg(desktop)]
            mcp::mcp_status,
            #[cfg(desktop)]
            mcp::mcp_set_enabled,
            #[cfg(desktop)]
            mcp::mcp_regenerate_token,
            #[cfg(desktop)]
            mcp::mcp_set_selection,
            #[cfg(desktop)]
            updates::update_check,
            #[cfg(desktop)]
            updates::update_install,
        ])
        .build(tauri::generate_context!())
        .expect("error while starting Kasnak");

    #[cfg(target_os = "ios")]
    mobile::ios::watch_start();
    app.run(|app, event| match event {
        #[cfg(target_os = "ios")]
        RunEvent::Ready => host::queue_open_files(app, mobile::ios::start_files()),
        RunEvent::Exit => {
            #[cfg(desktop)]
            mcp::on_exit(app);
            // Phones close the app without asking: unsaved changes stay for the next start.
            if (cfg!(desktop) || !app.state::<Documents>().any_dirty())
                && let Some(host) = app.try_state::<host::HostState>()
            {
                host.clean_exit();
            }
        }
        // Finder "Open With" / double-click while running (and at launch) on macOS.
        #[cfg(target_os = "macos")]
        RunEvent::Opened { urls } => {
            let files: Vec<std::path::PathBuf> =
                urls.into_iter().filter_map(|u| u.to_file_path().ok()).filter(|p| p.is_file()).collect();
            host::queue_open_files(app, files);
        }
        // "Open with Kasnak" and "Share" in other apps. The queue carries Android addresses as they are.
        #[cfg(mobile)]
        RunEvent::Opened { urls } => {
            let scheme = if cfg!(target_os = "android") { "content" } else { "file" };
            let files = urls.into_iter().filter(|u| u.scheme() == scheme);
            host::queue_open_files(app, files.map(|u| u.to_string().into()).collect());
        }
        _ => {}
    });
}

/// Plugins and state that phones and tablets do without (D-121).
#[cfg(desktop)]
fn desktop_plugins(mut builder: tauri::Builder<tauri::Wry>) -> tauri::Builder<tauri::Wry> {
    use tauri_plugin_window_state::StateFlags;
    if std::env::var_os(MULTI_INSTANCE_ENV).is_none() {
        // Must be the first plugin: a second launch hands its arguments to the running app
        // and exits.
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, argv, cwd| {
            let files =
                host::file_args(argv.into_iter().skip(1).map(Into::into), Some(std::path::Path::new(&cwd)));
            if files.is_empty() {
                if let Some(w) = app.get_webview_window(window::MAIN) {
                    let _ = w.unminimize();
                    let _ = w.set_focus();
                }
            } else {
                host::queue_open_files(app, files);
            }
        }));
    }
    builder
        // D-68: in-app updates (feed and public key in tauri.conf.json).
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(
            tauri_plugin_window_state::Builder::new()
                .with_state_flags(StateFlags::SIZE | StateFlags::POSITION | StateFlags::MAXIMIZED)
                .build(),
        )
        .manage(mcp::McpState::default())
        .manage(updates::PendingUpdate::default())
}
