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
//!   i.e. one undo step, and returns that command in [`ToolOutput::command`]. A call that
//!   turns out to change nothing applies nothing (`command: None`). Exceptions: `undo` and
//!   `redo` move through the engine's history and return `command: None`.
//! - Operations the engine performs internally (open a `.kas`, import SVG / machine files, new
//!   design) run on a scratch engine; the difference is applied as one exact command.
//! - Invalid arguments return `Err(Error::Invalid(msg))` with a message written for the model
//!   (what was wrong and what is accepted). Nothing is applied on error. Panics inside engine
//!   code are caught and reported the same way.
//! - Coordinates are millimetres, Y down, origin = hoop centre (PLAN.md D-11, D-20).
//! - [`ToolOutput::text`] is compact JSON for the model; `render_preview` adds a PNG.
//!
//! ## Tools
//! Read-only: `list_objects` (also "select same"), `get_object`, `get_design`, `get_stats`,
//! `run_validation`, `list_catalog`, `render_preview` (vision), `export_design` (when not
//! writing files).
//! Editing: `set_stitch_type`, `set_params`, `set_thread`, `reorder`, `add_text`, `add_shape`,
//! `transform`, `delete_objects`, `auto_sequence`, `set_design_settings`, `import_svg`,
//! `digitize_image` (`picture.rs`), `shape_objects`, `edit_groups`, `edit_guides`, `edit_palette`, `edit_colorways`, `edit_hoopings`,
//! `edit_roster`, `edit_links`, `edit_styles`, `edit_motifs`, `apply_command`, `new_design`, `undo`,
//! `redo`. Files (native + `files`): `open_file`, `save_design`, and `export_design` with `path`.
//!
//! Waves K1 / K2 (D-42…D-48) are covered so an agent can do every design edit the app offers in
//! one call, with the same result: the new stitch parameters and kinds (`params.rs`), shaping
//! (`shaping.rs`, on `kasnak_engine::shaping`), groups / guides / palette (`arrange.rs`),
//! sewing-order moves, duplicate / step and repeat / same size / mirror across a line
//! (`transform`), custom hoops and fabrics, start / end points and "update to current defaults"
//! (`settings.rs`). Related operations share one tool with an `op` so the tool list stays small.
//!
//! Wave K3 (D-49…D-53): colorways (`edit_colorways`), palette tools and the needle map
//! (`production.rs`), palette followers on every commit (`followers.rs`, the app's
//! `withPaletteFollowers`), thread usage / shopping list (`get_stats`), exports in a colorway,
//! SVG / DXF and PDF reports (`export_design`; machine files are read back, `render.rs`), import options, user charts and conversion tables,
//! custom machines and reverse direction.
//!
//! Waves K4 / K5 (D-54…D-62): text effects, envelopes, pins, guides, fill options, appliqué
//! fabric and motif parameters as `set_params` keys (`params_k45.rs`); the names list and roster
//! exports, text to objects, font facts, split and appliqué batching (`lettering.rs`);
//! multi-hooping with the app's auto layout and the engine plan (`hoopings.rs`); linked copies with
//! the app's link followers on every commit, branching / redwork, styles and motifs (`decor.rs`);
//! basting / hooping / lace settings and lace warnings with positions.
//!
//! Wave Z (D-66): **strict arguments** (an argument a tool does not take is refused, with the list
//! of those it takes; [`ToolDef::read_only`] says which tools only read); **`terse: true`** on every
//! tool that changes the design (the answer is only ok, the added objects and the validation
//! problems new since before the call); **`batch`** (several calls, all or nothing, one undo step,
//! `"$0.added.0"` references to earlier results, see `batch.rs`); `review_design`,
//! `measure_stitching` (`before` = compare), `get_cuts` (kasnak-measure),
//! `simplify_design` (`dry_run`), `make_swatches`, `hide_issue` / `unhide_issue` and
//! `set_check_limits` (`review.rs`); `run_validation` with `fixes` names the calls that help (`fixes.rs`).
//!
//! Canvas comments (`comments.rs`): `list_comments`, `add_comment` (the assistant's own pin, also as a
//! reply) and `resolve_comment`; open comments are listed in the design summary.
//!
//! ## Frozen public API (do not change signatures without the PM; additions are fine)
//! [`ToolDef`], [`ToolOptions`], [`ToolOutput`], [`definitions`], [`call`], [`instructions`],
//! [`design_context`].
//!
//! Additions: the [`summary`] helpers (short ids, bounds, compact object records) used by
//! `kasnak-ai`; [`scratch_engine`] (a private copy with the document's assets) used by `kasnak-wasm`.

mod arrange;
mod batch;
mod comments;
mod decor;
mod defs;
mod diff;
mod exec;
mod fixes;
mod followers;
mod guide;
mod hoopings;
mod lettering;
mod params;
mod params_k45;
mod picture;
mod production;
mod render;
mod review;
mod settings;
mod shaping;
pub mod summary;

pub use batch::scratch_engine;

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
    defs::definitions(options)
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
    let (args, terse) = batch::take_terse(name, args, options).map_err(Error::Invalid)?;
    let snapshot = terse.then(|| batch::Snapshot::take(engine));
    let mut ctx = exec::Ctx::new(engine, selection, *options, name);
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| ctx.dispatch(&args)));
    let (command, changes) = (ctx.applied, ctx.changes);
    match outcome {
        Ok(Ok((value, image_png))) => {
            let value = match snapshot {
                Some(s) => s.terse(engine),
                None => value,
            };
            Ok(ToolOutput {
                text: serde_json::to_string(&value).unwrap_or_else(|_| "{}".into()),
                image_png,
                command,
                changes,
            })
        }
        Ok(Err(message)) => Err(Error::Invalid(message)),
        Err(_) => Err(Error::Invalid(format!("internal error while running {name}; try something else"))),
    }
}

/// Guide for agents: what Kasnak is, units, coordinates, stitch types and safe parameter
/// ranges, how to use the tools. Used as MCP server instructions and in the assistant prompt.
pub fn instructions() -> String {
    guide::INSTRUCTIONS.to_string()
}

/// Compact description of the design (objects, threads, settings, selection) for the model.
pub fn design_context(design: &Design, selection: &[ObjectId]) -> String {
    summary::design_context(design, selection)
}
