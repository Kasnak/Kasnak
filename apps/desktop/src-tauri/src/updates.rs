//! In-app updates (PLAN.md D-68, `HostApi.updates`).
//!
//! `update_check` asks the feed in `tauri.conf.json` (`plugins.updater.endpoints`, a
//! `latest.json` written by `scripts/updater-feed.mjs`) for a newer version and keeps the answer;
//! `update_install` downloads it and refuses it unless it carries Kasnak's update signature
//! (`plugins.updater.pubkey`). The UI refuses to update while a document has unsaved changes.
//!
//! - **Windows:** the feed entry `windows-x86_64-files`, a zip of the program files only. They are
//!   swapped in while Kasnak runs (as administrator for an install for everyone: one UAC prompt),
//!   then Kasnak starts the new version and exits cleanly. No setup window. See [`file_update`].
//! - **macOS / Linux:** the plugin installs the bundle, then the app restarts.
//!
//! [`file_update`]: crate::file_update

use std::sync::Mutex;

use serde::Serialize;
use tauri::{AppHandle, State, ipc::Channel};
use tauri_plugin_updater::{Update, UpdaterExt};

use crate::session::CmdResult;

/// The update found by the last check (managed state).
#[derive(Default)]
pub struct PendingUpdate(Mutex<Option<Update>>);

/// `UpdateInfo` of the TypeScript contract.
#[derive(Serialize)]
pub struct UpdateInfo {
    version: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    notes: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    date: Option<String>,
}

/// Bytes downloaded so far and the total when the server sends one.
#[derive(Clone, Serialize)]
pub struct Progress {
    done: u64,
    total: Option<u64>,
}

#[tauri::command]
pub async fn update_check(
    app: AppHandle,
    pending: State<'_, PendingUpdate>,
) -> CmdResult<Option<UpdateInfo>> {
    let builder = app.updater_builder();
    #[cfg(windows)]
    let builder = builder.target(crate::file_update::TARGET);
    let update = builder.build().map_err(|e| e.to_string())?.check().await.map_err(|e| e.to_string())?;
    let info = update.as_ref().map(|u| UpdateInfo {
        version: u.version.clone(),
        notes: u.body.clone().filter(|b| !b.trim().is_empty()),
        date: u.date.map(|d| d.to_string()),
    });
    *pending.0.lock().unwrap_or_else(|e| e.into_inner()) = update;
    Ok(info)
}

#[tauri::command]
pub async fn update_install(
    app: AppHandle,
    pending: State<'_, PendingUpdate>,
    progress: Channel<Progress>,
) -> CmdResult<()> {
    let update = pending
        .0
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
        .ok_or("no update to install: check first")?;
    let mut done = 0u64;
    let on_chunk = |chunk: usize, total: Option<u64>| {
        done += chunk as u64;
        let _ = progress.send(Progress { done, total });
    };
    #[cfg(windows)]
    {
        use crate::file_update;
        use tauri::Manager;
        // The path of the running exe, taken before the swap renames it: the new one lands there.
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let staging = app.path().app_local_data_dir().map_err(|e| e.to_string())?.join(file_update::STAGING);
        let product = app.package_info().name.clone();
        let hwnd = app
            .get_webview_window(crate::window::MAIN)
            .and_then(|w| w.hwnd().ok())
            .map_or(0, |h| h.0 as isize);
        let zip = update.download(on_chunk, || {}).await.map_err(|e| e.to_string())?;
        let version = update.version.clone();
        let new_exe = exe.clone();
        crate::session::blocking("update_install", move || {
            file_update::apply_zip(&zip, &exe, &staging, &product, &version, hwnd)
        })
        .await?;
        // A clean exit follows; the marker only covers being killed before it (MA-15).
        crate::crash::expect_exit(&app, true);
        file_update::restart(&new_exe).map_err(|e| {
            crate::crash::expect_exit(&app, false);
            format!(
                "Kasnak {} is installed but did not start again ({e}): please start it yourself",
                update.version
            )
        })?;
        app.exit(0);
        Ok(())
    }
    #[cfg(not(windows))]
    {
        update.download_and_install(on_chunk, || crate::crash::expect_exit(&app, true)).await.map_err(
            |e| {
                crate::crash::expect_exit(&app, false);
                e.to_string()
            },
        )?;
        // The new files are in place.
        app.restart()
    }
}
