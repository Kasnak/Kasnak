//! # kasnak-mcp
//!
//! Model Context Protocol (MCP) server for Kasnak (owned by the **mcp team**, PLAN.md D-32).
//! External AI apps — Claude Desktop, Claude Code, Cursor, any MCP client — use Kasnak through
//! the shared tool set of [`kasnak_tools`]:
//!
//! - **Live desktop document:** the desktop app runs [`start_http`] (Streamable HTTP on
//!   `127.0.0.1`, bearer token) on its engine through an [`EngineAccess`] implementation. Every
//!   mutating tool call is one undo step; [`EngineAccess::changed`] tells the UI to refresh.
//!   Stdio-only clients reach it through the `kasnak-mcp --app` bridge
//!   ([`bridge_stdio_to_app`]), which finds the app via [`connection_file`].
//! - **Headless:** `kasnak-mcp` serves its own engine over stdio ([`serve_stdio`]) with file
//!   tools, no app needed.
//!
//! See `docs/mcp.md` for the user guide and security model.
//!
//! ## Design
//! - The MCP protocol (JSON-RPC 2.0, spec revisions 2024-11-05 … 2025-11-25) is implemented
//!   directly on `hyper`/`tokio` (no SDK): the surface is small (initialize, ping, tools,
//!   resources), the `--app` bridge needs raw message forwarding, and the HTTP security rules
//!   (loopback only, bearer token, Origin/Host checks, body limits, no CORS) are enforced in
//!   one place ([`http`]).
//! - Engine work (tool calls, resource reads) runs on tokio's blocking pool inside
//!   [`EngineAccess::with_engine`]; panics in tools are caught there so a host mutex is never
//!   poisoned. [`EngineAccess::changed`] is called **after** `with_engine` returned (never while
//!   the engine is held), on a blocking-pool thread.
//! - Tool failures are MCP tool results with `isError: true` (the model can correct itself);
//!   unknown tools and malformed requests are JSON-RPC errors.
//! - No resource subscriptions or list-change notifications (documented gap).
//!
//! ## Frozen public API (do not change signatures; additions are fine)
//! [`EngineAccess`], [`SharedEngine`], [`Activity`], [`HttpOptions`], [`HttpServer`],
//! [`start_http`], [`StdioOptions`], [`serve_stdio`], [`bridge_stdio_to_http`],
//! [`generate_token`], [`connection_file`], [`client_snippets`].

#![warn(missing_docs)]

mod bridge;
mod config;
pub mod http;
mod protocol;
mod stdio;
mod time;

#[cfg(test)]
mod tests;

use kasnak_core::ObjectId;
use kasnak_engine::Engine;
use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex};

pub use bridge::{bridge_stdio_to_app, bridge_stdio_to_http};
pub use config::{
    ConnectionInfo, client_snippets, connection_file, generate_token, read_connection_file,
    remove_connection_file, write_connection_file,
};
pub use http::{HttpOptions, HttpServer, start_http};
pub use kasnak_core::{Error, Result};
pub use protocol::{LATEST_PROTOCOL_VERSION, SUPPORTED_PROTOCOL_VERSIONS};
pub use stdio::{StdioOptions, serve_stdio};

/// Name of the environment variable that overrides [`connection_file`] (tests, portable
/// setups).
pub const CONNECTION_FILE_ENV: &str = "KASNAK_MCP_CONNECTION_FILE";

/// Maximum number of entries kept in the activity log.
pub const ACTIVITY_CAPACITY: usize = 50;

/// How the MCP server reaches the engine it serves.
///
/// The desktop app implements this on its live document; [`SharedEngine`] is the headless
/// implementation.
pub trait EngineAccess: Send + Sync + 'static {
    /// Run `f` with exclusive access to the live engine. Called on a blocking-pool thread;
    /// may block (e.g. waiting for a mutex).
    fn with_engine(&self, f: &mut dyn FnMut(&mut Engine));

    /// Objects selected in the UI (context for "this object"); default empty. Called before
    /// [`EngineAccess::with_engine`], never while the engine is held.
    fn selection(&self) -> Vec<ObjectId> {
        Vec::new()
    }

    /// A tool changed the document: new engine revision, undo label of the applied command
    /// and the tool name. Use it to refresh the UI. Called after `with_engine` returned (the
    /// engine is not held), on a blocking-pool thread.
    fn changed(&self, revision: u64, label: Option<&str>, tool: &str);
}

/// Callback type of [`SharedEngine::on_change`].
type ChangeHook = Box<dyn Fn(u64, Option<&str>, &str) + Send + Sync>;

/// Headless [`EngineAccess`]: an engine behind an `Arc<Mutex<_>>`.
pub struct SharedEngine {
    engine: Arc<Mutex<Engine>>,
    selection: Mutex<Vec<ObjectId>>,
    hook: Option<ChangeHook>,
}

impl SharedEngine {
    /// Serve `engine`.
    pub fn new(engine: Engine) -> Self {
        SharedEngine::from_shared(Arc::new(Mutex::new(engine)))
    }

    /// Serve an engine that is shared with other code.
    pub fn from_shared(engine: Arc<Mutex<Engine>>) -> Self {
        SharedEngine { engine, selection: Mutex::new(Vec::new()), hook: None }
    }

    /// The shared engine.
    pub fn engine(&self) -> Arc<Mutex<Engine>> {
        self.engine.clone()
    }

    /// Set the selection reported to tools.
    pub fn set_selection(&self, ids: Vec<ObjectId>) {
        *self.selection.lock().unwrap_or_else(|e| e.into_inner()) = ids;
    }

    /// Call `hook(revision, label, tool)` whenever a tool changed the document.
    pub fn on_change(mut self, hook: impl Fn(u64, Option<&str>, &str) + Send + Sync + 'static) -> Self {
        self.hook = Some(Box::new(hook));
        self
    }
}

impl Default for SharedEngine {
    fn default() -> Self {
        SharedEngine::new(Engine::new())
    }
}

impl EngineAccess for SharedEngine {
    fn with_engine(&self, f: &mut dyn FnMut(&mut Engine)) {
        let mut engine = self.engine.lock().unwrap_or_else(|e| e.into_inner());
        f(&mut engine);
    }

    fn selection(&self) -> Vec<ObjectId> {
        self.selection.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn changed(&self, revision: u64, label: Option<&str>, tool: &str) {
        if let Some(hook) = &self.hook {
            hook(revision, label, tool);
        }
    }
}

/// One tool call made by an MCP client (the desktop app shows these; same JSON shape as
/// `McpActivity` in `packages/engine-api`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Activity {
    /// RFC 3339 time (UTC).
    pub at: String,
    /// Tool name.
    pub tool: String,
    /// The tool succeeded.
    pub ok: bool,
    /// Undo label of the change, if the tool changed the design.
    pub change: Option<String>,
}

/// Ring buffer of recent tool calls (newest first), shared by a server and its transports.
#[derive(Debug, Default)]
pub(crate) struct ActivityLog {
    entries: Mutex<std::collections::VecDeque<Activity>>,
}

impl ActivityLog {
    pub(crate) fn push(&self, activity: Activity) {
        let mut entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        entries.push_front(activity);
        entries.truncate(ACTIVITY_CAPACITY);
    }

    /// Entries, newest first.
    pub(crate) fn snapshot(&self) -> Vec<Activity> {
        self.entries.lock().unwrap_or_else(|e| e.into_inner()).iter().cloned().collect()
    }
}
