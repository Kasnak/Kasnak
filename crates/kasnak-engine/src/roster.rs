//! Roster export (LT-22, D-56): one machine file per personalisation row, or one combined file.
//!
//! A text object is a **placeholder** when `TextSpec::placeholder` names a roster column; its
//! text is the preview value. For every row of `Design::roster`, a copy of the design gets each
//! placeholder's text replaced by the row's cell of that column (a cell missing from the row —
//! or a column the roster does not have — keeps the preview text; an empty cell sews nothing),
//! and the copy is planned exactly as the document would be (sewing view, D-45 rules) and
//! written.
//!
//! - **Separate files** (`combined = false`): one file per row, named after the row's first
//!   cell (sanitised for every file system, unique, `row-001` when empty), e.g. `Ece.dst`.
//! - **Combined** (`combined = true`): one file sewing the rows one after another at the same
//!   position, with a machine **stop** between rows (the operator changes the garment), plus a
//!   colour change when the next row starts in another thread. Named `<design>-roster.<ext>`.
//!
//! Speed: objects that do not depend on the row come from the stitch cache; the placeholder
//! texts of all rows (and objects whose overlap cut they change) are generated in one parallel
//! batch, then each row is planned.

use crate::generation::GenEnv;
use crate::sewing::{self, Resolved};
use crate::{CachedError, Engine, Format, current_timestamp};
use kasnak_core::{
    CmdKind, Design, Error, Object, Point, Result, Roster, Shape, StitchCmd, StitchPattern, Thread,
};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// One output file of a multi-file export (roster rows, hoopings).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct NamedFile {
    /// File name with extension, safe on every file system.
    pub name: String,
    pub bytes: Vec<u8>,
}

/// Longest file name stem (characters) of a roster file.
const MAX_STEM: usize = 60;

/// Windows device names that cannot be file names.
const RESERVED: [&str; 22] = [
    "con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8", "com9",
    "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9",
];

/// A file name stem from free text: letters and digits of any script, `-`, `_`, `.` and
/// spaces (runs collapsed); everything else becomes `_`. Leading / trailing spaces and dots
/// are dropped, Windows device names get a `_`. Empty when nothing usable is left.
pub fn sanitize_file_stem(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        let c = if c.is_alphanumeric() || matches!(c, '-' | '_' | '.') {
            c
        } else if c.is_whitespace() {
            ' '
        } else {
            '_'
        };
        if c == ' ' && out.ends_with(' ') {
            continue;
        }
        out.push(c);
        if out.chars().count() >= MAX_STEM {
            break;
        }
    }
    let trimmed = out.trim_matches(|c: char| c == ' ' || c == '.').to_string();
    if RESERVED.contains(&trimmed.to_lowercase().as_str()) { format!("{trimmed}_") } else { trimmed }
}

/// Make `stem` unique among `taken` (case-insensitive): `Ece`, `Ece (2)`, `Ece (3)` …
fn unique(stem: String, taken: &mut HashSet<String>) -> String {
    let mut name = stem.clone();
    let mut k = 2;
    while !taken.insert(name.to_lowercase()) {
        name = format!("{stem} ({k})");
        k += 1;
    }
    name
}

/// A placeholder text object: its index in `Design::objects` and the roster column it reads.
struct Placeholder {
    index: usize,
    column: Option<usize>,
}

/// Rows sewn one after another: a stop between rows (and a colour change when the thread
/// differs), each row starting with a move to its first stitch.
pub(crate) fn combine(patterns: &[StitchPattern], name: &str) -> StitchPattern {
    let mut out = StitchPattern { commands: Vec::new(), threads: Vec::new(), name: name.to_string() };
    let mut pos = Point::ZERO;
    for p in patterns {
        let mut cmds: &[StitchCmd] = &p.commands;
        while let Some(last) = cmds.last()
            && last.kind == CmdKind::End
        {
            cmds = &cmds[..cmds.len() - 1];
        }
        if !cmds.iter().any(|c| c.kind == CmdKind::Stitch) {
            continue;
        }
        if out.commands.is_empty() {
            out.threads.extend(p.threads.iter().cloned());
        } else {
            out.commands.push(StitchCmd::new(pos.x, pos.y, CmdKind::Stop));
            let first: Option<&Thread> = p.threads.first();
            let mut rest = p.threads.iter().skip(1);
            if let Some(t) = first
                && out.threads.last() != Some(t)
            {
                out.commands.push(StitchCmd::new(pos.x, pos.y, CmdKind::ColorChange));
                out.threads.push(t.clone());
            }
            out.threads.extend(rest.by_ref().cloned());
            if let Some(start) = cmds.iter().find(|c| c.is_move())
                && start.kind != CmdKind::Jump
                && start.pos().dist(pos) > 1e-9
            {
                out.commands.push(StitchCmd::jump(start.pos()));
            }
        }
        out.commands.extend_from_slice(cmds);
        if let Some(last) = out.commands.iter().rev().find(|c| c.is_move()) {
            pos = last.pos();
        }
    }
    if !out.commands.is_empty() {
        out.commands.push(StitchCmd::new(pos.x, pos.y, CmdKind::End));
    }
    out
}

/// One planned roster row.
pub(crate) struct RosterRow {
    /// File name stem (sanitised, unique).
    pub stem: String,
    pub pattern: StitchPattern,
    /// Needle of every colour block (CO-14).
    pub needles: Vec<u8>,
}

impl Engine {
    /// The design's roster with every cell filled (LT-22, D-56): a cell missing from a row gets
    /// the preview text of the first visible placeholder of that column (empty when no text
    /// uses the column). `None` when the design has no roster. For worksheets and previews.
    pub fn resolved_roster(&self) -> Option<Roster> {
        let _maths = self.maths();
        let roster = self.design.roster.as_ref()?;
        let preview: Vec<String> = roster
            .columns
            .iter()
            .map(|col| {
                self.design
                    .objects
                    .iter()
                    .filter(|o| o.visible && !o.guide)
                    .find_map(|o| match &o.shape {
                        Shape::Text(spec) if spec.placeholder.as_deref() == Some(col.as_str()) => {
                            Some(spec.text.clone())
                        }
                        _ => None,
                    })
                    .unwrap_or_default()
            })
            .collect();
        let width = roster.columns.len();
        let rows = roster
            .rows
            .iter()
            .map(|row| {
                let mut r = row.clone();
                for p in preview.iter().skip(r.len().min(width)) {
                    r.push(p.clone());
                }
                r
            })
            .collect();
        Some(Roster { columns: roster.columns.clone(), rows })
    }

    /// Roster export (LT-22, D-56; see the module docs): one machine file per roster row
    /// (`combined = false`) or one file with a stop between the rows (`combined = true`), in the
    /// threads of `colorway` (`None` = the main palette).
    ///
    /// Errors: the design has no roster rows, no visible text object is a placeholder of one
    /// of its columns, an unknown colorway, a format Kasnak cannot write, or a writer error
    /// (e.g. too many stitches for the format).
    pub fn export_roster(
        &mut self,
        format: Format,
        combined: bool,
        colorway: Option<usize>,
    ) -> Result<Vec<NamedFile>> {
        let _maths = kasnak_core::fmath::Scope::for_version(self.design.settings.defaults_version);
        self.check_colorway(colorway)?;
        if !format.can_write() {
            return Err(Error::Unsupported(format!("Kasnak cannot write {} files", format.extension())));
        }
        let rows = self.roster_rows(colorway)?;
        let machine = self.machine();
        let ext = format.extension();
        if combined {
            let name = self.design.meta.name.clone();
            let title = match sanitize_file_stem(&name) {
                s if s.is_empty() => "design".to_string(),
                s => s,
            };
            let patterns: Vec<StitchPattern> = rows.into_iter().map(|r| r.pattern).collect();
            let pattern = combine(&patterns, &name);
            if pattern.stitch_count() == 0 {
                return Err(Error::Invalid("the roster rows have no stitches".into()));
            }
            let write = kasnak_formats::WriteOptions {
                name: Some(name).filter(|n| !n.trim().is_empty()),
                timestamp: current_timestamp(),
            };
            let bytes = kasnak_formats::write_with_needles(format, &pattern, &machine, &write, &[])?;
            return Ok(vec![NamedFile { name: format!("{title}-roster.{ext}"), bytes }]);
        }
        let mut files = Vec::with_capacity(rows.len());
        for row in rows {
            let write =
                kasnak_formats::WriteOptions { name: Some(row.stem.clone()), timestamp: current_timestamp() };
            let bytes =
                kasnak_formats::write_with_needles(format, &row.pattern, &machine, &write, &row.needles)?;
            files.push(NamedFile { name: format!("{}.{ext}", row.stem), bytes });
        }
        Ok(files)
    }

    /// Every roster row planned (see the module docs), in roster order.
    pub(crate) fn roster_rows(&mut self, colorway: Option<usize>) -> Result<Vec<RosterRow>> {
        self.check_colorway(colorway)?;
        let design = self.design.clone();
        let roster = design
            .roster
            .as_ref()
            .filter(|r| !r.rows.is_empty())
            .ok_or_else(|| Error::Invalid("the design has no roster rows to export".into()))?;
        let placeholders: Vec<Placeholder> = design
            .objects
            .iter()
            .enumerate()
            .filter(|(_, o)| o.visible && !o.guide)
            .filter_map(|(index, o)| match &o.shape {
                Shape::Text(spec) => spec
                    .placeholder
                    .as_ref()
                    .map(|col| Placeholder { index, column: roster.columns.iter().position(|c| c == col) }),
                _ => None,
            })
            .collect();
        if !placeholders.iter().any(|p| p.column.is_some()) {
            return Err(Error::Invalid(
                "no text object is a placeholder for a roster column: mark a text as a roster field first"
                    .into(),
            ));
        }

        // Row designs: placeholders get the row's values.
        let palette = design.colorway_palette(colorway);
        let rows: Vec<Design> = roster
            .rows
            .iter()
            .map(|row| {
                let mut d = (*design).clone();
                for p in &placeholders {
                    let Some(value) = p.column.and_then(|c| row.get(c)) else { continue };
                    if let Shape::Text(spec) = &mut d.objects[p.index].shape {
                        spec.text = value.clone();
                    }
                }
                d.palette = palette.clone();
                d
            })
            .collect();

        // Base results (cache) and the row-dependent objects, generated in one batch.
        let machine = self.machine();
        let fabric = self.fabric();
        let visible: Vec<&Object> = design.objects.iter().filter(|o| o.visible).collect();
        let base = self.resolve_full(&design, &visible, &machine, &fabric, false);
        let visible_index: Vec<usize> =
            design.objects.iter().enumerate().filter(|(_, o)| o.visible).map(|(i, _)| i).collect();
        // Objects with overlap removal sewn before a placeholder may be cut by it (EF-20).
        let dependent: Vec<usize> = visible_index
            .iter()
            .copied()
            .filter(|&i| {
                let o = &design.objects[i];
                crate::overlaps::keyed(o, design.settings.defaults_version)
                    && placeholders.iter().any(|p| p.index > i)
            })
            .collect();
        let mut todo_index: Vec<(usize, usize)> = Vec::new(); // (row, object index)
        for (r, d) in rows.iter().enumerate() {
            for p in &placeholders {
                if d.objects[p.index] != design.objects[p.index] {
                    todo_index.push((r, p.index));
                }
            }
            for &i in &dependent {
                todo_index.push((r, i));
            }
        }
        let keys: Vec<Option<crate::overlaps::CoverKey>> = todo_index
            .iter()
            .map(|&(r, i)| {
                let o = &rows[r].objects[i];
                crate::overlaps::cover_keys(&rows[r], &[o]).pop().flatten()
            })
            .collect();
        let todo: Vec<(&Object, Option<&crate::overlaps::CoverKey>)> =
            todo_index.iter().zip(&keys).map(|(&(r, i), k)| (&rows[r].objects[i], k.as_ref())).collect();
        let env = GenEnv {
            machine: &machine,
            fabric: &fabric,
            version: design.settings.defaults_version,
            assets: Some(&self.assets),
            motifs: &design.motifs,
            hidden: None,
        };
        let generated = crate::generate_batch(&todo, &env);
        let mut fresh: Vec<Vec<(usize, Resolved)>> = vec![Vec::new(); rows.len()];
        for (&(r, i), g) in todo_index.iter().zip(generated) {
            let resolved: Resolved = match g {
                Ok(g) => (Ok(Arc::new(g.stitches)), g.runs.map(Arc::new)),
                Err(e) => (Err(CachedError::from_error(&e)), None),
            };
            fresh[r].push((i, resolved));
        }

        // Plan every row.
        let needles = design.settings.needles.clone();
        let slot_of: HashMap<usize, usize> = visible_index.iter().enumerate().map(|(k, &i)| (i, k)).collect();
        let mut taken: HashSet<String> = HashSet::new();
        let mut out: Vec<RosterRow> = Vec::with_capacity(rows.len());
        for (r, row_design) in rows.into_iter().enumerate() {
            let row_design = Arc::new(row_design);
            let objects: Vec<&Object> = row_design.objects.iter().filter(|o| o.visible).collect();
            let mut results: Vec<Resolved> = base.clone();
            for (i, res) in std::mem::take(&mut fresh[r]) {
                if let Some(&k) = slot_of.get(&i) {
                    results[k] = res;
                }
            }
            let view = sewing::view(&row_design, &objects, results);
            let pattern = crate::plan_design(&view.design, &view.stitches)?;
            let first = roster.rows[r].first().map(String::as_str).unwrap_or("");
            let stem = match sanitize_file_stem(first) {
                s if s.is_empty() => format!("row-{:03}", r + 1),
                s => s,
            };
            let stem = unique(stem, &mut taken);
            let blocks = crate::colorway::slots_of_blocks(&view.design, &view.objects());
            let row_needles: Vec<u8> = blocks
                .iter()
                .map(|b| b.first().and_then(|s| needles.get(s.0).copied()).unwrap_or(0))
                .collect();
            out.push(RosterRow { stem, pattern, needles: row_needles });
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_stems_are_safe_and_unique() {
        assert_eq!(sanitize_file_stem("Ece Yılmaz"), "Ece Yılmaz");
        assert_eq!(sanitize_file_stem("  a/b:c*?  "), "a_b_c__");
        assert_eq!(sanitize_file_stem("..."), "");
        assert_eq!(sanitize_file_stem("CON"), "CON_");
        assert_eq!(sanitize_file_stem("a   b\tc"), "a b c");
        assert_eq!(sanitize_file_stem(&"x".repeat(200)).chars().count(), MAX_STEM);
        let mut taken = HashSet::new();
        assert_eq!(unique("Ece".into(), &mut taken), "Ece");
        assert_eq!(unique("ece".into(), &mut taken), "ece (2)");
        assert_eq!(unique("Ece".into(), &mut taken), "Ece (3)");
    }

    #[test]
    fn combine_adds_stops_and_colour_changes() {
        let red = Thread::new(kasnak_core::Rgb::new(255, 0, 0), "Red");
        let blue = Thread::new(kasnak_core::Rgb::new(0, 0, 255), "Blue");
        let row = |t: &Thread, x: f64| StitchPattern {
            commands: vec![
                StitchCmd::stitch(Point::new(x, 0.0)),
                StitchCmd::stitch(Point::new(x + 2.0, 0.0)),
                StitchCmd::new(x + 2.0, 0.0, CmdKind::Trim),
                StitchCmd::new(x + 2.0, 0.0, CmdKind::End),
            ],
            threads: vec![t.clone()],
            name: String::new(),
        };
        let c = combine(&[row(&red, 0.0), row(&red, 0.0), row(&blue, 0.0)], "x");
        assert_eq!(c.threads, vec![red.clone(), blue.clone()]);
        assert_eq!(c.stop_count(), 2);
        assert_eq!(c.color_change_count(), 1);
        assert_eq!(c.stitch_count(), 6);
        assert_eq!(c.commands.iter().filter(|c| c.kind == CmdKind::End).count(), 1);
        // After each stop the next row starts with a move to its first stitch.
        let kinds: Vec<CmdKind> = c.commands.iter().map(|c| c.kind).collect();
        let stop = kinds.iter().position(|k| *k == CmdKind::Stop).unwrap();
        assert_eq!(kinds[stop + 1], CmdKind::Jump);
        assert_eq!(c.threads.len(), c.color_change_count() + 1);
    }
}
