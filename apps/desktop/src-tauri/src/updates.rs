//! In-app updates (PLAN.md D-68, `HostApi.updates`).
//!
//! `update_check` asks the feed in `tauri.conf.json` (`plugins.updater.endpoints`, a
//! `latest.json` written by `scripts/updater-feed.mjs`) for a newer version and keeps the answer;
//! `update_install` downloads that installer, refuses it unless it carries Kasnak's update
//! signature (`plugins.updater.pubkey`) and runs it in passive mode (`/P /UPDATE /R`: a progress
//! bar, no wizard pages, then Kasnak opens again). On Windows the plugin exits the process as the
//! installer starts; the session marker stays behind like after a crash, and the next start
//! finds no autosaves in it because the UI refuses to update while a document has unsaved
//! changes. (Ending the session first would break autosave if the user declines the UAC prompt.)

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
    let update = app.updater().map_err(|e| e.to_string())?.check().await.map_err(|e| e.to_string())?;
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
    update
        .download_and_install(
            |chunk, total| {
                done += chunk as u64;
                let _ = progress.send(Progress { done, total });
            },
            // the installer closes Kasnak without a clean exit: not a crash (MA-15)
            || crate::crash::expect_exit(&app, true),
        )
        .await
        .map_err(|e| {
            crate::crash::expect_exit(&app, false);
            e.to_string()
        })?;
    // Windows never gets here (the plugin exits); elsewhere the new files are in place.
    app.restart()
}
