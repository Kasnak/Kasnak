//! MCP hosting (PLAN.md D-32): lets external AI apps (Claude Desktop, Claude Code, Cursor, …)
//! use Kasnak through `kasnak-mcp`'s local Streamable-HTTP server.
//!
//! - Off by default. "Let AI apps use Kasnak (MCP)" in Settings calls `mcp_set_enabled`; the
//!   choice, the bearer token and the last port are persisted in `settings.json`
//!   (`mcp.enabled`, `mcp.token`, `mcp.port`), so the server comes back on the next start.
//! - The server listens on 127.0.0.1 only and acts on the **active document** (tab): every tool
//!   call locks that document's session ([`AppAccess::with_engine`]); a change emits
//!   `kasnak://document-changed` (`{doc, revision, source: "mcp", label}`) so the page refreshes
//!   (`EngineApi.onDocumentChanged`).
//! - While running, the connection file (`kasnak_mcp::connection_file`) tells the stdio bridge
//!   `kasnak-mcp --app` where to connect; it is removed when the server stops or the app exits.
//! - Selection context: the page reports its selection with `mcp_set_selection` (per document).

use crate::host::{set_setting, setting};
use crate::session::{CmdResult, Documents, refresh_chrome};
use kasnak_core::ObjectId;
use kasnak_engine::Engine;
use kasnak_mcp::{
    ConnectionInfo, EngineAccess, HttpOptions, HttpServer, client_snippets, generate_token,
    read_connection_file, remove_connection_file, start_http, write_connection_file,
};
use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use tauri::async_runtime::Mutex as AsyncMutex;
use tauri::{AppHandle, Emitter, Manager};

/// Event telling the page that a document changed outside its own commands.
pub const DOCUMENT_CHANGED_EVENT: &str = "kasnak://document-changed";

const KEY_ENABLED: &str = "mcp.enabled";
const KEY_TOKEN: &str = "mcp.token";
const KEY_PORT: &str = "mcp.port";

/// Managed state: the running server (if any) and the UI selection per document.
#[derive(Default)]
pub struct McpState {
    server: AsyncMutex<Option<HttpServer>>,
    selection: Mutex<HashMap<String, Vec<ObjectId>>>,
}

/// `DocumentChangedEvent` plus the document it concerns.
#[derive(Debug, Clone, Serialize)]
pub struct DocumentChanged {
    pub doc: String,
    pub revision: u64,
    pub source: &'static str,
    pub label: Option<String>,
}

/// `McpStatus` in `@kasnak/engine-api`.
#[derive(Debug, Clone, Serialize)]
pub struct McpStatus {
    pub transport: &'static str,
    pub enabled: bool,
    pub available: bool,
    pub url: Option<String>,
    pub token: Option<String>,
    pub snippets: Vec<Snippet>,
    pub activity: Vec<kasnak_mcp::Activity>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Snippet {
    pub client: String,
    pub text: String,
}

/// [`EngineAccess`] over the app's active document.
struct AppAccess {
    app: AppHandle,
    /// Document the last tool call worked on (target of [`EngineAccess::changed`]).
    last_doc: Mutex<String>,
}

impl EngineAccess for AppAccess {
    fn with_engine(&self, f: &mut dyn FnMut(&mut Engine)) {
        let doc = self.app.state::<Documents>().active();
        *self.last_doc.lock().unwrap_or_else(PoisonError::into_inner) = doc.id.clone();
        let mut session = doc.session.lock().unwrap_or_else(PoisonError::into_inner);
        f(&mut session.engine);
        refresh_chrome(&self.app, &doc, &session);
    }

    fn selection(&self) -> Vec<ObjectId> {
        let active = self.app.state::<Documents>().active_id();
        let state = self.app.state::<McpState>();
        let selection = state.selection.lock().unwrap_or_else(PoisonError::into_inner);
        selection.get(&active).cloned().unwrap_or_default()
    }

    fn changed(&self, revision: u64, label: Option<&str>, tool: &str) {
        let doc = self.last_doc.lock().unwrap_or_else(PoisonError::into_inner).clone();
        let label = label.map(str::to_owned).or_else(|| Some(tool.to_owned()));
        let _ =
            self.app.emit(DOCUMENT_CHANGED_EVENT, DocumentChanged { doc, revision, source: "mcp", label });
    }
}

/// The `kasnak-mcp` executable shipped next to the app (stdio bridge for clients such as
/// Claude Desktop), if present.
pub fn sidecar_path() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let path = exe.parent()?.join(format!("kasnak-mcp{}", std::env::consts::EXE_SUFFIX));
    path.is_file().then_some(path)
}

fn status_of(server: Option<&HttpServer>) -> McpStatus {
    match server {
        Some(s) => {
            let url = s.url().to_string();
            let token = s.token();
            let snippets = client_snippets(&url, &token, sidecar_path().as_deref())
                .into_iter()
                .map(|(client, text)| Snippet { client, text })
                .collect();
            McpStatus {
                transport: "http",
                enabled: true,
                available: true,
                url: Some(url),
                token: Some(token),
                snippets,
                activity: s.activity(),
            }
        }
        None => McpStatus {
            transport: "http",
            enabled: false,
            available: true,
            url: None,
            token: None,
            snippets: Vec::new(),
            activity: Vec::new(),
        },
    }
}

/// Stored token, or a new one (persisted).
fn token(app: &AppHandle) -> CmdResult<String> {
    if let Some(Value::String(t)) = setting(app, KEY_TOKEN)
        && t.len() >= 32
    {
        return Ok(t);
    }
    let t = generate_token();
    set_setting(app, KEY_TOKEN, Value::String(t.clone()))?;
    Ok(t)
}

fn write_connection(server: &HttpServer) -> CmdResult<()> {
    let info =
        ConnectionInfo { url: server.url().to_string(), token: server.token(), pid: std::process::id() };
    write_connection_file(&info).map(|_| ()).map_err(|e| format!("cannot write the MCP connection file: {e}"))
}

/// Remove the connection file if this process wrote it.
fn remove_own_connection_file() {
    if read_connection_file().is_ok_and(|info| info.pid == std::process::id()) {
        let _ = remove_connection_file();
    }
}

async fn start(app: &AppHandle, slot: &mut Option<HttpServer>) -> CmdResult<()> {
    if slot.is_some() {
        return Ok(());
    }
    let token = token(app)?;
    let port =
        setting(app, KEY_PORT).and_then(|v| v.as_u64()).and_then(|p| u16::try_from(p).ok()).unwrap_or(0);
    let access: Arc<dyn EngineAccess> =
        Arc::new(AppAccess { app: app.clone(), last_doc: Mutex::new(String::new()) });
    let options = |port| HttpOptions { port, token: token.clone(), files: false };
    let server = match start_http(access.clone(), options(port)).await {
        Ok(s) => s,
        // The remembered port is taken: any free port (clients using the bridge follow).
        Err(_) if port != 0 => start_http(access, options(0)).await.map_err(|e| e.to_string())?,
        Err(e) => return Err(format!("cannot start the MCP server: {e}")),
    };
    set_setting(app, KEY_PORT, Value::from(server.port()))?;
    write_connection(&server)?;
    *slot = Some(server);
    Ok(())
}

async fn stop(slot: &mut Option<HttpServer>) {
    if let Some(server) = slot.take() {
        server.shutdown().await;
    }
    remove_own_connection_file();
}

/// Start the server at launch when the user enabled it earlier.
pub fn autostart(app: &AppHandle) {
    if setting(app, KEY_ENABLED) != Some(Value::Bool(true)) {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let state = app.state::<McpState>();
        let mut slot = state.server.lock().await;
        if let Err(e) = start(&app, &mut slot).await {
            eprintln!("kasnak: MCP server not started: {e}");
            crate::crash::note(format!("MCP server not started: {e}"));
        }
    });
}

/// App exit: stop serving and remove the connection file.
pub fn on_exit(app: &AppHandle) {
    if let Some(state) = app.try_state::<McpState>()
        && let Ok(mut slot) = state.server.try_lock()
        && let Some(server) = slot.take()
    {
        server.stop();
    }
    remove_own_connection_file();
}

// ----- commands --------------------------------------------------------------------------

#[tauri::command]
pub async fn mcp_status(app: AppHandle) -> CmdResult<McpStatus> {
    let state = app.state::<McpState>();
    let slot = state.server.lock().await;
    Ok(status_of(slot.as_ref()))
}

/// Turn the MCP server on or off (persisted).
#[tauri::command]
pub async fn mcp_set_enabled(app: AppHandle, enabled: bool) -> CmdResult<McpStatus> {
    let state = app.state::<McpState>();
    let mut slot = state.server.lock().await;
    if enabled {
        start(&app, &mut slot).await?;
    } else {
        stop(&mut slot).await;
    }
    set_setting(&app, KEY_ENABLED, Value::Bool(enabled))?;
    Ok(status_of(slot.as_ref()))
}

/// New token: clients using the old one are disconnected at once.
#[tauri::command]
pub async fn mcp_regenerate_token(app: AppHandle) -> CmdResult<McpStatus> {
    let state = app.state::<McpState>();
    let slot = state.server.lock().await;
    let token = generate_token();
    set_setting(&app, KEY_TOKEN, Value::String(token.clone()))?;
    if let Some(server) = slot.as_ref() {
        server.set_token(token).map_err(|e| e.to_string())?;
        write_connection(server)?;
    }
    Ok(status_of(slot.as_ref()))
}

/// The page's selection in `doc` ("this object" for AI tools).
#[tauri::command]
pub async fn mcp_set_selection(app: AppHandle, doc: String, ids: Vec<ObjectId>) -> CmdResult<()> {
    let state = app.state::<McpState>();
    state.selection.lock().unwrap_or_else(PoisonError::into_inner).insert(doc, ids);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_json_matches_the_contract() {
        let v = serde_json::to_value(status_of(None)).unwrap();
        for key in ["transport", "enabled", "available", "url", "token", "snippets", "activity"] {
            assert!(v.get(key).is_some(), "{key}");
        }
        assert_eq!(v["transport"], "http");
        assert_eq!(v["enabled"], false);
    }

    #[test]
    fn document_changed_event_shape() {
        let e =
            DocumentChanged { doc: "d".into(), revision: 3, source: "mcp", label: Some("Add text".into()) };
        let v = serde_json::to_value(e).unwrap();
        assert_eq!(v["source"], "mcp");
        assert_eq!(v["revision"], 3);
        assert_eq!(v["label"], "Add text");
    }
}
