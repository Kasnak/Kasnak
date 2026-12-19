//! Machine-file import options (IO-07): clean up bought or downloaded files while opening them.
//!
//! [`read_with_options`] reads a file (optionally **lenient**: recovering from truncated or
//! slightly malformed data and listing what was skipped) and then applies, in this order:
//!
//! 1. **`thread_chart`** — every thread is replaced by the nearest thread (CIEDE2000) of the
//!    chart the caller resolved for the id (built-in or user chart, D-51);
//! 2. **`merge_same_color`** — a colour change between two blocks of the **same colour** is
//!    removed, and so is a stop (VP3, PES and JEF express a pause as a change to the same
//!    thread, so a redundant colour change and a stop look the same in those files; leave the
//!    option off for appliqué designs whose stops matter). Where the removed change separated
//!    two pieces with travel of at least [`MERGE_TRIM_MIN_MM`] between them and no trim was
//!    there, a `Trim` takes its place so the thread is still cut;
//! 3. **`min_stitch`** — stitches shorter than `min_stitch` (measured from the last kept needle
//!    drop) are removed. The first stitch of every run (after a jump, trim, colour change, stop
//!    or the start) and the last one are always kept, so runs keep their end points and every
//!    jump still lands where it did; when the last stitch of a run is short, it replaces the
//!    previous kept stitch instead (the shape moves by less than `min_stitch`). Jumps and other
//!    commands are never touched.
//!
//! With default options the result is exactly what [`crate::read`] returns.

use crate::Format;
use crate::common::ReadCtx;
use kasnak_core::fmath::KMath as _;
use kasnak_core::{CmdKind, Result, StitchCmd, StitchPattern, Thread};
use kasnak_threads::ThreadChart;
use serde::{Deserialize, Serialize};

/// Travel (mm) from the end of one merged block to the next stitch from which a removed colour
/// change is replaced by a trim (when no trim is there already).
pub const MERGE_TRIM_MIN_MM: f64 = 2.0;

/// Options for opening machine files (IO-07). Every field defaults to "keep the file as it is";
/// the JSON shape matches `MachineImportOptions` in `@kasnak/engine-api`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MachineImportOptions {
    /// Drop stitches shorter than this (mm); 0 (or not finite) = keep all.
    pub min_stitch: f64,
    /// Merge consecutive colour blocks of the same colour (and stops).
    pub merge_same_color: bool,
    /// Map the file's colours to this thread chart id; `None` = keep. The caller resolves the
    /// id and passes the chart to [`read_with_options`].
    pub thread_chart: Option<String>,
    /// Read past recoverable errors (truncated or odd files) instead of failing.
    pub lenient: bool,
}

/// What the import options changed and what was skipped.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ImportReport {
    /// Stitches removed by `min_stitch`.
    pub removed_stitches: usize,
    /// Colour changes and stops removed by `merge_same_color`.
    pub merged_blocks: usize,
    /// Threads replaced by a thread of `thread_chart`.
    pub mapped_threads: usize,
    /// Largest colour difference (CIEDE2000) of those replacements; 0 when none.
    pub max_delta_e: f64,
    /// Damage that was skipped (lenient reading) and other notes, in reading order. Empty for a
    /// clean file.
    pub warnings: Vec<String>,
}

/// A machine file read with options.
#[derive(Debug, Clone, PartialEq)]
pub struct MachineImport {
    pub format: Format,
    pub pattern: StitchPattern,
    pub report: ImportReport,
}

/// Read a machine file and apply the import options (see the module docs). `chart` is the
/// chart the caller resolved for `options.thread_chart` (`None` with an id set: colours are
/// kept and a warning is added).
pub fn read_with_options(
    format: Format,
    bytes: &[u8],
    options: &MachineImportOptions,
    chart: Option<&ThreadChart>,
) -> Result<MachineImport> {
    let mut ctx = if options.lenient { ReadCtx::lenient() } else { ReadCtx::strict() };
    let pattern = crate::read_ctx(format, bytes, &mut ctx)?;
    let mut report = ImportReport { warnings: ctx.warnings, ..Default::default() };
    let pattern = apply_import_options(pattern, options, chart, &mut report);
    Ok(MachineImport { format, pattern, report })
}

/// [`crate::detect`] the format, then [`read_with_options`].
pub fn read_any_with_options(
    bytes: &[u8],
    file_name: Option<&str>,
    options: &MachineImportOptions,
    chart: Option<&ThreadChart>,
) -> Result<MachineImport> {
    let format = crate::detect(bytes, file_name)
        .ok_or_else(|| kasnak_core::Error::Unsupported("unrecognised embroidery file format".into()))?;
    read_with_options(format, bytes, options, chart)
}

/// Apply the post-reading options (chart mapping, merging, short-stitch removal) to a pattern
/// that is already in memory. Findings are added to `report`.
pub fn apply_import_options(
    mut pattern: StitchPattern,
    options: &MachineImportOptions,
    chart: Option<&ThreadChart>,
    report: &mut ImportReport,
) -> StitchPattern {
    if let Some(id) = options.thread_chart.as_deref() {
        match chart {
            Some(c) if !c.threads.is_empty() => map_to_chart(&mut pattern, c, report),
            Some(c) => report.warnings.push(format!("thread chart {:?} is empty: colours kept", c.id)),
            None => report.warnings.push(format!("thread chart {id:?} was not found: colours kept")),
        }
    }
    if options.merge_same_color {
        pattern = merge_same_color(pattern, report);
    }
    if options.min_stitch.is_finite() && options.min_stitch > 0.0 {
        pattern = drop_short_stitches(pattern, options.min_stitch, report);
    }
    pattern
}

fn map_to_chart(pattern: &mut StitchPattern, chart: &ThreadChart, report: &mut ImportReport) {
    for t in &mut pattern.threads {
        if let Some((i, d)) = kasnak_threads::nearest_thread_with_distance(t.color, &chart.threads) {
            *t = chart.threads[i].clone();
            report.mapped_threads += 1;
            report.max_delta_e = report.max_delta_e.max((d * 100.0).round() / 100.0);
        }
    }
}

/// Remove colour changes between blocks of the same colour and stops (see the module docs).
fn merge_same_color(pattern: StitchPattern, report: &mut ImportReport) -> StitchPattern {
    let StitchPattern { commands, threads, name } = pattern;
    if threads.is_empty() {
        return StitchPattern { commands, threads, name };
    }
    let mut out: Vec<StitchCmd> = Vec::with_capacity(commands.len());
    let mut new_threads: Vec<Thread> = vec![threads[0].clone()];
    let mut block = 0usize; // index into `threads` of the block being read
    // Whether a trim happened since the last stitch.
    let mut trimmed = false;
    let mut stitched_before = false;
    for (i, c) in commands.iter().enumerate() {
        let merge = match c.kind {
            CmdKind::Stop => true,
            CmdKind::ColorChange => {
                let next = threads.get(block + 1);
                block += 1;
                match (next, new_threads.last()) {
                    (Some(n), Some(cur)) if n.color == cur.color => true,
                    (Some(n), _) => {
                        new_threads.push(n.clone());
                        false
                    }
                    // Missing thread entry (hostile file): keep the change as it is.
                    (None, _) => false,
                }
            }
            _ => false,
        };
        if !merge {
            match c.kind {
                CmdKind::Stitch => {
                    trimmed = false;
                    stitched_before = true;
                }
                CmdKind::Trim => trimmed = true,
                _ => {}
            }
            out.push(*c);
            continue;
        }
        report.merged_blocks += 1;
        // Keep the cut: a trim unless one was made already or follows before the next stitch,
        // or the next stitch is close.
        let rest = &commands[i + 1..];
        let next_stitch = rest.iter().position(|n| n.kind == CmdKind::Stitch);
        let trim_follows = next_stitch.is_some_and(|k| rest[..k].iter().any(|n| n.kind == CmdKind::Trim));
        let far =
            next_stitch.is_some_and(|k| (rest[k].x - c.x).k_hypot(rest[k].y - c.y) >= MERGE_TRIM_MIN_MM);
        if far && !trimmed && !trim_follows && stitched_before {
            out.push(StitchCmd::new(c.x, c.y, CmdKind::Trim));
            trimmed = true;
        }
    }
    StitchPattern { commands: out, threads: new_threads, name }
}

/// Remove stitches shorter than `min` mm (see the module docs).
fn drop_short_stitches(pattern: StitchPattern, min: f64, report: &mut ImportReport) -> StitchPattern {
    let StitchPattern { commands, threads, name } = pattern;
    let mut out: Vec<StitchCmd> = Vec::with_capacity(commands.len());
    // Last kept needle drop of the current run, and whether it is the run's first stitch.
    let mut last: Option<((f64, f64), bool)> = None;
    for (i, c) in commands.iter().enumerate() {
        if c.kind != CmdKind::Stitch {
            out.push(*c);
            last = None;
            continue;
        }
        let p = (c.x, c.y);
        let Some((at, at_is_start)) = last else {
            out.push(*c);
            last = Some((p, true));
            continue;
        };
        if (p.0 - at.0).k_hypot(p.1 - at.1) >= min {
            out.push(*c);
            last = Some((p, false));
            continue;
        }
        let run_ends = commands.get(i + 1).is_none_or(|n| n.kind != CmdKind::Stitch);
        if !run_ends {
            report.removed_stitches += 1;
        } else if at_is_start {
            // A run of two needle drops: keep both ends.
            out.push(*c);
            last = Some((p, false));
        } else {
            // Keep the run's end point exactly: it replaces the previous kept stitch.
            out.pop();
            out.push(*c);
            report.removed_stitches += 1;
            last = Some((p, false));
        }
    }
    StitchPattern { commands: out, threads, name }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kasnak_core::Rgb;

    fn pat(cmds: &[(CmdKind, f64, f64)], colors: &[(u8, u8, u8)]) -> StitchPattern {
        StitchPattern {
            commands: cmds.iter().map(|&(k, x, y)| StitchCmd::new(x, y, k)).collect(),
            threads: colors.iter().map(|&(r, g, b)| Thread::new(Rgb::new(r, g, b), "t")).collect(),
            name: String::new(),
        }
    }

    #[test]
    fn options_json_matches_the_typescript_shape() {
        let o: MachineImportOptions = serde_json::from_str("{}").unwrap();
        assert_eq!(o, MachineImportOptions::default());
        let o: MachineImportOptions = serde_json::from_str(
            r#"{"min_stitch":0.3,"merge_same_color":true,"thread_chart":"kasnak-extended","lenient":true}"#,
        )
        .unwrap();
        assert_eq!(o.min_stitch, 0.3);
        assert!(o.merge_same_color && o.lenient);
        assert_eq!(o.thread_chart.as_deref(), Some("kasnak-extended"));
        let o: MachineImportOptions = serde_json::from_str(r#"{"thread_chart":null}"#).unwrap();
        assert_eq!(o.thread_chart, None);
        let v = serde_json::to_value(MachineImportOptions::default()).unwrap();
        assert_eq!(v["min_stitch"], 0.0);
        assert_eq!(v["thread_chart"], serde_json::Value::Null);
    }

    #[test]
    fn short_stitches_are_removed_but_run_ends_kept() {
        use CmdKind::*;
        let p = pat(
            &[
                (Jump, 0.0, 0.0),
                (Stitch, 0.0, 0.0),
                (Stitch, 0.1, 0.0), // short: removed
                (Stitch, 0.2, 0.0), // short: removed
                (Stitch, 1.0, 0.0),
                (Stitch, 1.1, 0.0), // short, run end: replaces 1.0
                (Jump, 5.0, 0.0),
                (Stitch, 5.0, 0.0),
                (Stitch, 5.1, 0.0), // short, run end after the run start: kept
                (End, 5.1, 0.0),
            ],
            &[(1, 2, 3)],
        );
        let mut r = ImportReport::default();
        let out = drop_short_stitches(p, 0.5, &mut r);
        let xs: Vec<(CmdKind, f64)> = out.commands.iter().map(|c| (c.kind, c.x)).collect();
        assert_eq!(
            xs,
            vec![
                (Jump, 0.0),
                (Stitch, 0.0),
                (Stitch, 1.1),
                (Jump, 5.0),
                (Stitch, 5.0),
                (Stitch, 5.1),
                (End, 5.1)
            ]
        );
        assert_eq!(r.removed_stitches, 3);
    }

    #[test]
    fn same_colour_blocks_merge_and_keep_the_cut() {
        use CmdKind::*;
        let p = pat(
            &[
                (Stitch, 0.0, 0.0),
                (Stitch, 1.0, 0.0),
                (ColorChange, 1.0, 0.0), // same colour, far travel, no trim: becomes a trim
                (Jump, 10.0, 0.0),
                (Stitch, 10.0, 0.0),
                (Stop, 10.0, 0.0), // stop, next stitch close: just removed
                (Stitch, 10.5, 0.0),
                (Trim, 10.5, 0.0),
                (ColorChange, 10.5, 0.0), // different colour: kept
                (Jump, 20.0, 0.0),
                (Stitch, 20.0, 0.0),
                (Trim, 20.0, 0.0),
                (ColorChange, 20.0, 0.0), // same colour, already trimmed
                (Jump, 30.0, 0.0),
                (Stitch, 30.0, 0.0),
                (End, 30.0, 0.0),
            ],
            &[(10, 10, 10), (10, 10, 10), (200, 0, 0), (200, 0, 0)],
        );
        let mut r = ImportReport::default();
        let out = merge_same_color(p, &mut r);
        assert_eq!(r.merged_blocks, 3);
        assert_eq!(out.threads.len(), 2);
        assert_eq!(out.color_change_count(), 1);
        assert_eq!(out.stop_count(), 0);
        assert_eq!(out.trim_count(), 3);
        assert_eq!(out.commands[2].kind, Trim);
        assert_eq!(out.threads.len(), out.color_change_count() + 1);
    }

    #[test]
    fn chart_mapping_reports_the_largest_difference() {
        use CmdKind::*;
        let p = pat(
            &[(Stitch, 0.0, 0.0), (ColorChange, 0.0, 0.0), (Stitch, 1.0, 0.0)],
            &[(250, 5, 5), (0, 0, 0)],
        );
        let chart = kasnak_threads::chart_by_id(kasnak_threads::CHART_PEC).unwrap();
        let opts = MachineImportOptions { thread_chart: Some(chart.id.clone()), ..Default::default() };
        let mut r = ImportReport::default();
        let out = apply_import_options(p.clone(), &opts, Some(&chart), &mut r);
        assert_eq!(out.threads[0].name, "Red");
        assert_eq!(out.threads[1].name, "Black");
        assert_eq!(r.mapped_threads, 2);
        assert!(r.max_delta_e > 0.0 && r.max_delta_e < 10.0);
        // Unknown chart: kept, with a warning.
        let mut r = ImportReport::default();
        let out = apply_import_options(p.clone(), &opts, None, &mut r);
        assert_eq!(out, p);
        assert_eq!(r.warnings.len(), 1);
    }
}
