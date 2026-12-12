//! `kasnak check`: the pre-flight check of a design for a machine (wave Z, D-66). Prints every
//! validation finding; the exit status is 1 when an error or warning the user has not hidden
//! remains (notes and hidden issues do not count), else 0.

use super::{engine_error, find_machine, load_input, read_file};
use anyhow::{Context, Result};
use clap::Args;
use kasnak_engine::core::{Command, MachineProfile};
use kasnak_engine::{Engine, Severity};
use std::path::PathBuf;

/// Check a design or machine file for problems before sewing.
#[derive(Args, Debug)]
pub struct CheckArgs {
    /// Input file (.kas, .svg or a machine file).
    pub file: PathBuf,
    /// Check for this built-in machine (see `kasnak list machines`). Default: the design's machine.
    #[arg(long, value_name = "ID", conflicts_with = "machine_file")]
    pub machine: Option<String>,
    /// Check for a machine exported from Kasnak (.kasmachine), with its check limits.
    #[arg(long, value_name = "PATH")]
    pub machine_file: Option<PathBuf>,
}

/// A `.kasmachine` file: `{ "format": "kasnak-machine", "machine": {…} }` or a bare profile.
fn read_machine_file(path: &std::path::Path) -> Result<MachineProfile> {
    let bytes = read_file(path)?;
    let mut doc: serde_json::Value = serde_json::from_slice(&bytes)
        .with_context(|| format!("{} is not a machine file", path.display()))?;
    if doc.get("format").and_then(|f| f.as_str()) == Some("kasnak-machine") {
        doc = doc["machine"].take();
    }
    serde_json::from_value(doc).with_context(|| format!("{} is not a machine file", path.display()))
}

pub fn run(args: CheckArgs) -> Result<i32> {
    let mut engine = Engine::new();
    load_input(&mut engine, &args.file, None)?;
    let mut settings = engine.design().settings.clone();
    if let Some(id) = &args.machine {
        settings.machine = find_machine(id)?.id;
    }
    if let Some(path) = &args.machine_file {
        // The design's own copy of a user machine (D-44), as the app stores it.
        let m = read_machine_file(path)?;
        settings.machine = m.id.clone();
        settings.custom_machine = Some(m);
    }
    if settings != engine.design().settings {
        engine.apply(Command::SetSettings { settings }).map_err(engine_error)?;
    }
    let warnings = engine.validate().map_err(engine_error)?;
    let m = engine.machine();
    println!("{}: checked for {} {}", args.file.display(), m.brand, m.model);
    let mut open = 0;
    for w in &warnings {
        let tag = match w.severity {
            Severity::Error => "error",
            Severity::Warning => "warning",
            Severity::Info => "note",
        };
        let hidden = if w.hidden { " (hidden)" } else { "" };
        println!("  {tag}{hidden} [{}]: {}", w.code, w.message);
        if w.severity != Severity::Info && !w.hidden {
            open += 1;
        }
    }
    if warnings.is_empty() {
        println!("  No problems found.");
    } else {
        println!("  {} finding(s), {open} error(s) or warning(s) to fix.", warnings.len());
    }
    Ok(if open > 0 { 1 } else { 0 })
}
