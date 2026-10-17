//! Agent tools ([`kasnak_tools`]) for WebMCP: definitions and calls with web semantics.
//!
//! - `files` is always off on the web (export tools return base64 instead of writing files).
//! - **Mutating tools are one undo step and respect the web lite limits:** the tool first runs on
//!   a scratch copy; the command it reports must pass the limit check (`LimitError`, nothing
//!   applied). Then it runs on the live engine, where it applies exactly that one command (or,
//!   for undo/redo, moves through history). Read-only tools run once, on the live engine.
//! - `changed` = the revision moved (covers undo/redo, which report no command); `label` is the
//!   command's undo label, else the tool title.
//! - PNG images (e.g. `render_preview`) are returned as base64 for MCP `image` content.

use crate::core::{EngineCore, WebError, WebResult, parse_id, to_json};
use kasnak_core::{Command, ObjectId, Result as CoreResult};
use kasnak_engine::Engine;
use kasnak_tools::{ToolOptions, ToolOutput};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Tool options from JSON `{ "vision": bool }` (partial / empty = defaults). `files` is ignored
/// and always `false` on the web.
pub fn parse_tool_options(json: &str) -> WebResult<ToolOptions> {
    let t = json.trim();
    let v: Value = if t.is_empty() || t == "null" {
        Value::Null
    } else {
        serde_json::from_str(t).map_err(|e| WebError::parse("tool options", e))?
    };
    Ok(ToolOptions { vision: v.get("vision").and_then(Value::as_bool).unwrap_or(false), files: false })
}

fn parse_args(json: &str) -> WebResult<Value> {
    let t = json.trim();
    if t.is_empty() || t == "null" {
        return Ok(Value::Object(Default::default()));
    }
    serde_json::from_str(t).map_err(|e| WebError::parse("tool arguments", e))
}

fn parse_selection(json: &str) -> WebResult<Vec<ObjectId>> {
    let t = json.trim();
    if t.is_empty() || t == "null" {
        return Ok(Vec::new());
    }
    let ids: Vec<String> = serde_json::from_str(t).map_err(|e| WebError::parse("selection", e))?;
    ids.iter().map(|s| parse_id(s)).collect()
}

/// Result of a tool call as sent to JS.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WebToolOutput {
    /// Result for the model.
    pub text: String,
    /// PNG image as base64 (MCP `image` content), if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image_png_base64: Option<String>,
    /// The command applied (mutating tools).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<Command>,
    /// Human-readable change lines.
    #[serde(default)]
    pub changes: Vec<String>,
    /// The document changed (one undo step was added).
    pub changed: bool,
    /// Undo label of the change (null when unchanged).
    pub label: Option<String>,
    /// Document revision after the call.
    pub revision: u64,
}

/// Standard base64 with padding (RFC 4648).
pub fn base64_encode(bytes: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        out.push(A[(n >> 18) as usize & 63] as char);
        out.push(A[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 { A[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if chunk.len() > 2 { A[n as usize & 63] as char } else { '=' });
    }
    out
}

impl EngineCore {
    /// `ToolDef[]` JSON for `options` (`{ "vision": bool }`).
    pub fn tool_definitions_json(&self, options: &str) -> WebResult<String> {
        to_json(&kasnak_tools::definitions(&parse_tool_options(options)?))
    }

    /// Guide for agents (MCP server instructions).
    pub fn tool_instructions() -> String {
        kasnak_tools::instructions()
    }

    /// Run tool `name` with `args` (JSON object) and `selection` (JSON array of object ids);
    /// returns [`WebToolOutput`] JSON. Tool errors (bad arguments, limits) are `Err` with a
    /// message written for the model; nothing is applied then.
    pub fn call_tool_json(
        &mut self,
        name: &str,
        args: &str,
        selection: &str,
        options: &str,
    ) -> WebResult<String> {
        let opts = parse_tool_options(options)?;
        let args = parse_args(args)?;
        let selection = parse_selection(selection)?;
        let defs = kasnak_tools::definitions(&opts);
        let Some(def) = defs.iter().find(|d| d.name == name) else {
            let names: Vec<&str> = defs.iter().map(|d| d.name.as_str()).collect();
            return Err(WebError::new(
                "InvalidInputError",
                format!(
                    "unknown tool `{name}`; available tools: {}",
                    if names.is_empty() { "none".into() } else { names.join(", ") }
                ),
            ));
        };
        let call = |engine: &mut Engine| kasnak_tools::call(engine, &selection, name, &args, &opts);
        let before = self.engine.revision();
        let out = if def.read_only { call(&mut self.engine)? } else { self.run_mutating(call)? };
        // undo/redo tools change the revision without a command: "changed" = revision moved.
        let changed = self.engine.revision() != before;
        let label = changed.then(|| out.command.as_ref().map_or_else(|| def.title.clone(), Command::label));
        to_json(&WebToolOutput {
            text: out.text,
            image_png_base64: out.image_png.as_deref().map(base64_encode),
            command: out.command,
            changes: out.changes,
            changed,
            label,
            revision: self.engine.revision(),
        })
    }

    /// Run a mutating tool on the live engine (one `Engine::apply` = one undo step, or an
    /// undo/redo), after checking the web limits: when limits are set, the tool first runs on a
    /// scratch copy, and the command it reports must pass [`EngineCore::check_limits`]. Tools
    /// that report no command (undo/redo) or fail on the copy go straight to the live engine,
    /// which reports their own errors.
    pub(crate) fn run_mutating(
        &mut self,
        tool: impl Fn(&mut Engine) -> CoreResult<ToolOutput>,
    ) -> WebResult<ToolOutput> {
        if self.limits.max_objects.is_some() || self.limits.max_stitches.is_some() {
            let mut scratch = Engine::with_design(self.engine.design().clone());
            if let Ok(ToolOutput { command: Some(cmd), .. }) = tool(&mut scratch) {
                self.check_limits(&cmd)?;
            }
        }
        Ok(tool(&mut self.engine)?)
    }
}
