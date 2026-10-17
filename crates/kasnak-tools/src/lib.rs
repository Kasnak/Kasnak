//! # kasnak-tools
//!
//! The one Kasnak tool set for AI agents (owned by the **AI team**). The same tools are used by:
//! - the in-app assistant (`kasnak-ai`, which runs them on a scratch copy and proposes one
//!   batch command per turn),
//! - the MCP server (`kasnak-mcp`: Claude Desktop, Claude Code and other MCP clients drive the
//!   live desktop document or a headless engine),
//! - WebMCP in the browser (`kasnak-wasm` → `navigator.modelContext`).
//!
//! Must compile for `wasm32-unknown-unknown`: file-system tools exist only on native targets
//! and only when [`ToolOptions::files`] is true.
//!
//! ## Semantics
//! - Every **mutating** tool applies exactly **one** command to the engine (`Engine::apply`),
//!   i.e. one undo step, and returns that command in [`ToolOutput::command`].
//! - Invalid arguments return `Err(Error::Invalid(msg))` with a message written for the model
//!   (what was wrong and what is accepted). Nothing is applied on error.
//! - Coordinates are millimetres, Y down, origin = hoop centre (PLAN.md D-11, D-20).
//!
//! ## Frozen public API (do not change signatures without the PM; additions are fine)
//! [`ToolDef`], [`ToolOptions`], [`ToolOutput`], [`definitions`], [`call`], [`instructions`],
//! [`design_context`].

use kasnak_core::{Command, Design, Error, ObjectId, Result};
use kasnak_engine::Engine;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// One tool, described for MCP / function calling.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolDef {
    /// Stable snake_case name, e.g. `set_stitch_type`.
    pub name: String,
    /// Short human title ("Set stitch type").
    pub title: String,
    /// What the tool does, for the model.
    pub description: String,
    /// JSON Schema (draft 2020-12 subset accepted by MCP, OpenAI, Anthropic and Gemini).
    pub input_schema: Value,
    /// Never changes the document (MCP `readOnlyHint`).
    pub read_only: bool,
    /// May remove user content (MCP `destructiveHint`), e.g. `delete_objects`, `new_design`.
    pub destructive: bool,
}

/// Which tools are offered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ToolOptions {
    /// Offer `render_preview` (the caller can pass images to the model).
    pub vision: bool,
    /// Offer file-system tools (open/save/export by path). Native only; ignored on wasm.
    pub files: bool,
}

/// Result of one tool call.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ToolOutput {
    /// Result for the model: compact JSON or a short sentence.
    pub text: String,
    /// PNG image (e.g. `render_preview`), if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image_png: Option<Vec<u8>>,
    /// The command applied to the engine (mutating tools), one undo step.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<Command>,
    /// Human-readable change lines ("'Leaf 1': fill → satin").
    #[serde(default)]
    pub changes: Vec<String>,
}

/// All tools available with `options`.
pub fn definitions(options: &ToolOptions) -> Vec<ToolDef> {
    let _ = options;
    Vec::new()
}

/// Run tool `name` with JSON `args` on `engine`. `selection` = ids selected in the UI (context
/// for "this object"); may be empty.
pub fn call(
    engine: &mut Engine,
    selection: &[ObjectId],
    name: &str,
    args: &Value,
    options: &ToolOptions,
) -> Result<ToolOutput> {
    let _ = (engine, selection, name, args, options);
    Err(Error::NotImplemented("kasnak-tools::call"))
}

/// Guide for agents: what Kasnak is, units, coordinates, stitch types and safe parameter
/// ranges, how to use the tools. Used as MCP server instructions and in the assistant prompt.
pub fn instructions() -> String {
    String::new()
}

/// Compact description of the design (objects, threads, settings, selection) for the model.
pub fn design_context(design: &Design, selection: &[ObjectId]) -> String {
    let _ = (design, selection);
    String::new()
}
