//! Wave K4 lettering and wave K5 object operations that are not plain parameters:
//! - `edit_roster`: the personalisation list (LT-22, D-56) — columns are placeholder names of
//!   text objects (`set_params placeholder`), one row per variant; exported per name or combined
//!   by `export_design roster`;
//! - font facts for `list_catalog fonts` with `font` (LT-02, LT-15, LT-16: size range, characters,
//!   licence), so sizes stay in a font's range;
//! - `shape_objects` ops on engine operations: `text_to_objects` (LT-12), `split_at` (SM-04),
//!   `batch_applique` (AP-06), `break_into_columns` (MA-16) — applied by the engine as one undo
//!   step and returned as the exact difference — and `stamp` (FS-08: shapes pressed into a fill
//!   as stamps).

use crate::diff::diff_commands;
use crate::exec::{Ctx, Outcome, error_text};
use crate::params::{boolean, number, point_arg};
use crate::summary::{label, round1, short_id, truncate};
use kasnak_core::{Command, Design, FontRef, ObjectId, Path, Roster, Shape, StitchKind, SubPath};
use kasnak_engine::Engine;
use serde_json::{Map, Value, json};

/// Operations of `edit_roster`.
pub(crate) const ROSTER_OPS: &[&str] = &["set", "add_rows", "remove_rows", "clear"];
const MAX_ROWS: usize = 2000;
const MAX_COLUMNS: usize = 20;
const MAX_CELL: usize = 200;

/// Placeholder columns of the design's text objects, in sewing order (unique, case-insensitive).
fn placeholder_columns(d: &Design) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for o in &d.objects {
        if let Shape::Text(t) = &o.shape
            && let Some(p) = t.placeholder.as_deref().map(str::trim).filter(|p| !p.is_empty())
            && !out.iter().any(|c| c.eq_ignore_ascii_case(p))
        {
            out.push(p.to_string());
        }
    }
    out
}

/// The roster's columns, then placeholder columns it does not have yet (`rosterColumns`).
fn roster_columns(d: &Design) -> Vec<String> {
    let mut cols = d.roster.as_ref().map(|r| r.columns.clone()).unwrap_or_default();
    for p in placeholder_columns(d) {
        if !cols.iter().any(|c| c.eq_ignore_ascii_case(&p)) {
            cols.push(p);
        }
    }
    cols
}

fn cell(v: &Value) -> Result<String, String> {
    let s = match v {
        Value::Null => String::new(),
        Value::String(s) => s.trim().to_string(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        _ => return Err("roster cells must be text".into()),
    };
    if s.chars().count() > MAX_CELL {
        return Err(format!("a roster cell is longer than {MAX_CELL} characters"));
    }
    Ok(s)
}

/// Rows from `[[…], …]` (in column order) or `[{column: value}, …]`; unknown columns of keyed
/// rows are added to `columns`.
fn rows_arg(v: Option<&Value>, columns: &mut Vec<String>) -> Result<Vec<Vec<String>>, String> {
    let list = match v {
        None | Some(Value::Null) => return Ok(Vec::new()),
        Some(Value::Array(a)) => a,
        Some(Value::String(s)) => {
            // One name per line (a single-column roster).
            return Ok(s
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .map(|l| vec![truncate(l, MAX_CELL)])
                .collect());
        }
        Some(_) => {
            return Err(
                "rows must be a list of rows: [[\"Ada\", \"10\"], …] or [{\"name\": \"Ada\"}, …]".into()
            );
        }
    };
    let mut out = Vec::with_capacity(list.len());
    for row in list {
        match row {
            Value::Array(cells) => out.push(cells.iter().map(cell).collect::<Result<Vec<_>, _>>()?),
            Value::Object(m) => {
                let mut r = vec![String::new(); columns.len()];
                for (k, v) in m {
                    let i = match columns.iter().position(|c| c.eq_ignore_ascii_case(k.trim())) {
                        Some(i) => i,
                        None => {
                            columns.push(truncate(k.trim(), 60));
                            r.push(String::new());
                            columns.len() - 1
                        }
                    };
                    r[i] = cell(v)?;
                }
                out.push(r);
            }
            other => out.push(vec![cell(other)?]),
        }
    }
    Ok(out)
}

/// Rows padded to the columns; a row with more cells than columns is an error.
fn pad(rows: Vec<Vec<String>>, n: usize) -> Result<Vec<Vec<String>>, String> {
    if let Some(r) = rows.iter().find(|r| r.len() > n) {
        return Err(format!("a row has {} cells but there are {n} columns; give columns first", r.len()));
    }
    Ok(rows
        .into_iter()
        .map(|mut r| {
            r.resize(n, String::new());
            r
        })
        .collect())
}

/// A font by name: a built-in font, an installed family, or an embedded font asset.
pub(crate) fn font_by_name(name: &str) -> Result<FontRef, String> {
    let fonts = Engine::fonts();
    let t = name.trim();
    if let Some(b) = fonts.builtin.iter().find(|b| b.eq_ignore_ascii_case(t)) {
        Ok(FontRef::Builtin { name: b.clone() })
    } else if let Some(s) = fonts.system.iter().find(|s| s.eq_ignore_ascii_case(t)) {
        Ok(FontRef::System { family: s.clone(), bold: false, italic: false })
    } else if t.starts_with(kasnak_engine::FONT_ASSET_PREFIX) {
        Ok(FontRef::Embedded { asset: t.to_string() })
    } else {
        Err(format!("unknown font '{t}'. Built-in fonts: {}", fonts.builtin.join(", ")))
    }
}

/// Facts about a font for the model (size range, characters, licence).
pub(crate) fn font_info_json(engine: &Engine, name: &str) -> Result<Value, String> {
    let font = font_by_name(name)?;
    let info = engine.font_info(&font).map_err(|e| error_text(&e))?;
    let chars: String = info.chars.iter().collect();
    Ok(json!({
        "name": info.name,
        "kind": info.kind,
        "category": info.category,
        "license": info.license,
        "height_mm": {"min": round1(info.min_height_mm), "max": round1(info.max_height_mm)},
        "chars": truncate(&chars, 400),
        "char_count": info.chars.len(),
        "hint": "keep height_mm inside the font's range for clean sew-outs",
    }))
}

/// A font's recommended height range, if known (for notes when adding text).
pub(crate) fn font_range(engine: &Engine, font: &FontRef) -> Option<(f64, f64)> {
    engine.font_info(font).ok().map(|i| (i.min_height_mm, i.max_height_mm))
}

/// Font for new text of `height` mm when none is asked for: the default, or the small-text font
/// below the default font's range where that one sews well; Chinese, Japanese and Korean text gets a font
/// that has its characters (existing text is never changed).
pub(crate) fn font_for_new_text(engine: &Engine, text: &str, height: f64) -> FontRef {
    if let Some(name) = kasnak_text::font_for_script(text) {
        return FontRef::Builtin { name: name.into() };
    }
    let small = FontRef::Builtin { name: kasnak_core::SMALL_TEXT_FONT.into() };
    let below = font_range(engine, &FontRef::default()).is_some_and(|(lo, _)| height < lo - 1e-9);
    let fits = font_range(engine, &small).is_some_and(|(lo, hi)| height >= lo - 1e-9 && height <= hi + 1e-9);
    if below && fits { small } else { FontRef::default() }
}

impl Ctx<'_> {
    pub(crate) fn edit_roster(&mut self, args: &Map<String, Value>) -> Outcome {
        let op = crate::arrange::op_arg(args, ROSTER_OPS)?;
        let d = self.design().clone();
        let mut columns = roster_columns(&d);
        let current: Vec<Vec<String>> = {
            let src = d.roster.clone().unwrap_or_default();
            let map: Vec<Option<usize>> =
                columns.iter().map(|c| src.columns.iter().position(|x| x.eq_ignore_ascii_case(c))).collect();
            src.rows
                .iter()
                .map(|r| map.iter().map(|i| i.and_then(|i| r.get(i).cloned()).unwrap_or_default()).collect())
                .collect()
        };
        let (roster, change) = match op.as_str() {
            "set" | "replace" => {
                if let Some(c) = args.get("columns").filter(|v| !v.is_null()) {
                    let list = c.as_array().ok_or("columns must be a list of column names")?;
                    columns = list
                        .iter()
                        .map(|x| x.as_str().map(|s| truncate(s.trim(), 60)).filter(|s| !s.is_empty()))
                        .collect::<Option<Vec<_>>>()
                        .ok_or("columns must be non-empty names")?;
                }
                let rows = rows_arg(args.get("rows"), &mut columns)?;
                let n = rows.len();
                (
                    Roster { columns: columns.clone(), rows: pad(rows, columns.len())? },
                    format!("Name list set: {n} row{}", if n == 1 { "" } else { "s" }),
                )
            }
            "add_rows" | "add" => {
                let new = rows_arg(args.get("rows"), &mut columns)?;
                if new.is_empty() {
                    return Err("rows are required".into());
                }
                let n = new.len();
                let mut rows = current.clone();
                rows.extend(new);
                (
                    Roster { columns: columns.clone(), rows: pad(rows, columns.len())? },
                    format!("Added {n} name row{}", if n == 1 { "" } else { "s" }),
                )
            }
            "remove_rows" | "remove" | "delete_rows" => {
                let list = args
                    .get("indices")
                    .or_else(|| args.get("rows"))
                    .and_then(Value::as_array)
                    .ok_or("indices are required: row numbers (1 = first)")?;
                let drop: Vec<usize> = list
                    .iter()
                    .map(|v| {
                        number(v)
                            .filter(|n| *n >= 1.0 && n.fract() == 0.0 && (*n as usize) <= current.len())
                            .map(|n| n as usize - 1)
                    })
                    .collect::<Option<_>>()
                    .ok_or_else(|| format!("indices must be row numbers 1–{}", current.len()))?;
                let rows: Vec<Vec<String>> = current
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| !drop.contains(i))
                    .map(|(_, r)| r.clone())
                    .collect();
                let n = current.len() - rows.len();
                (
                    Roster { columns: columns.clone(), rows },
                    format!("Removed {n} name row{}", if n == 1 { "" } else { "s" }),
                )
            }
            "clear" => {
                if d.roster.is_none() {
                    return Ok((json!({"ok": true, "message": "the design has no roster"}), None));
                }
                self.commit_labeled(
                    vec![Command::SetRoster { roster: None }],
                    vec!["Name list removed".into()],
                    "Edit name list".into(),
                )?;
                return Ok((json!({"ok": true, "changed": ["Name list removed"]}), None));
            }
            other => return Err(format!("unknown op '{other}'. Use one of: {}", ROSTER_OPS.join(", "))),
        };
        if roster.columns.is_empty() {
            return Err("the roster needs columns: give columns, or mark text objects as fields (set_params placeholder: \"name\")".into());
        }
        if roster.columns.len() > MAX_COLUMNS {
            return Err(format!("at most {MAX_COLUMNS} columns"));
        }
        if roster.rows.len() > MAX_ROWS {
            return Err(format!("at most {MAX_ROWS} rows"));
        }
        let placeholders = placeholder_columns(&d);
        let unused: Vec<&String> = roster
            .columns
            .iter()
            .filter(|c| !placeholders.iter().any(|p| p.eq_ignore_ascii_case(c)))
            .collect();
        let mut notes = Vec::new();
        if !unused.is_empty() {
            notes.push(format!(
                "no text object is a field for column(s) {}: set_params placeholder on a text object",
                unused.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", ")
            ));
        }
        if d.roster.as_ref() == Some(&roster) {
            return Ok((json!({"ok": true, "message": "nothing changed", "notes": notes}), None));
        }
        let summary = json!({"columns": roster.columns, "rows": roster.rows.len(), "first_rows": roster.rows.iter().take(5).collect::<Vec<_>>()});
        self.commit_labeled(
            vec![Command::SetRoster { roster: Some(roster) }],
            vec![change.clone()],
            "Edit name list".into(),
        )?;
        Ok((json!({"ok": true, "changed": [change], "roster": summary, "notes": notes}), None))
    }

    /// Run an engine operation that applies one undo step itself; record the exact difference.
    fn engine_step<T>(
        &mut self,
        change: impl FnOnce(&T) -> String,
        f: impl FnOnce(&mut Engine) -> kasnak_core::Result<T>,
    ) -> Result<T, String> {
        let before = self.design().clone();
        let out = f(self.engine).map_err(|e| error_text(&e))?;
        let cmds = diff_commands(&before, self.design());
        if !cmds.is_empty() {
            let label = self.engine.undo_label().unwrap_or("Edit").to_string();
            self.applied = Some(Command::Batch { commands: cmds, label });
            self.changes.push(change(&out));
        }
        Ok(out)
    }

    pub(crate) fn shape_text_to_objects(&mut self, args: &Map<String, Value>) -> Outcome {
        let ids = self.ids_arg(args)?;
        let d = self.design().clone();
        let id = *ids.first().ok_or("give the text object")?;
        if ids.len() > 1 {
            return Err("convert one text at a time".into());
        }
        let o = self.editable(id)?;
        if !matches!(o.shape, Shape::Text(_)) {
            return Err(format!("{} is not a text object", label(&d, &o)));
        }
        let lbl = label(&d, &o);
        let new = self.engine_step(
            |ids: &Vec<ObjectId>| {
                format!("{lbl}: converted to {} objects (one per letter part, grouped)", ids.len())
            },
            |e| e.text_to_objects(id),
        )?;
        let len = self.id_len();
        Ok((
            json!({"ok": true, "changed": self.changes, "objects": new.iter().map(|i| short_id(*i, len)).collect::<Vec<_>>()}),
            None,
        ))
    }

    /// "Break into columns" (MA-16): a satin shape (or a text's satin letters) becomes the two-rail
    /// columns it is sewn as, grouped, in one engine step.
    pub(crate) fn shape_break_into_columns(&mut self, args: &Map<String, Value>) -> Outcome {
        let ids = self.ids_arg(args)?;
        let id = *ids.first().ok_or("give the satin object to break into columns")?;
        if ids.len() > 1 {
            return Err("break one object at a time".into());
        }
        let o = self.editable(id)?;
        let lbl = label(self.design(), &o);
        let new = self.engine_step(
            |ids: &Vec<ObjectId>| format!("{lbl}: broken into {} satin columns (grouped)", ids.len()),
            |e| e.break_into_columns(id),
        )?;
        let len = self.id_len();
        Ok((
            json!({"ok": true, "changed": self.changes, "objects": new.iter().map(|i| short_id(*i, len)).collect::<Vec<_>>()}),
            None,
        ))
    }

    pub(crate) fn shape_split_at(&mut self, args: &Map<String, Value>) -> Outcome {
        let ids = self.ids_arg(args)?;
        let id = *ids.first().ok_or("give the object to split")?;
        let o = self.editable(id)?;
        let at = args
            .get("point")
            .or_else(|| args.get("at"))
            .and_then(point_arg)
            .ok_or("point is required: [x, y] in mm, on the object's stitching")?;
        let lbl = label(self.design(), &o);
        let new = self.engine_step(
            |_: &ObjectId| format!("{lbl}: split in two at ({}, {})", round1(at.x), round1(at.y)),
            |e| e.split_object_at(id, at),
        )?;
        let len = self.id_len();
        Ok((json!({"ok": true, "changed": self.changes, "second_part": short_id(new, len)}), None))
    }

    pub(crate) fn shape_batch_applique(&mut self, args: &Map<String, Value>) -> Outcome {
        let ids = self.ids_arg(args)?;
        let d = self.design().clone();
        let picked: Vec<ObjectId> = ids
            .iter()
            .copied()
            .filter(|id| {
                d.object(*id).is_some_and(|o| {
                    !o.locked
                        && matches!(o.stitch, StitchKind::Applique(_))
                        && matches!(&o.shape, Shape::Path { path } if path.is_closed())
                })
            })
            .collect();
        if picked.len() < 2 {
            return Err("batch_applique needs at least two unlocked appliqués (closed shapes)".into());
        }
        let n = picked.len();
        self.engine_step(
            |_: &()| format!("Batched {n} appliqués: placement lines, one stop, tack-downs, covers"),
            |e| e.batch_applique(&picked),
        )?;
        Ok((json!({"ok": true, "changed": self.changes}), None))
    }

    /// FS-08: the other given objects become stamps of the fill (the last fill among `ids`);
    /// they are removed unless `keep`.
    pub(crate) fn shape_stamp(&mut self, args: &Map<String, Value>) -> Outcome {
        let ids = self.ids_arg(args)?;
        let d = self.design().clone();
        let mut sel: Vec<(usize, ObjectId)> =
            ids.iter().filter_map(|id| d.object_index(*id).map(|i| (i, *id))).collect();
        sel.sort_by_key(|x| x.0);
        let target = match args.get("target").and_then(Value::as_str) {
            Some(r) => crate::summary::resolve_object(&d, r)?,
            None => sel
                .iter()
                .rev()
                .map(|x| x.1)
                .find(|id| {
                    d.object(*id).is_some_and(|o| {
                        !o.locked
                            && matches!(o.stitch, StitchKind::Fill(_))
                            && matches!(&o.shape, Shape::Path { path } if path.is_closed())
                    })
                })
                .ok_or("stamp needs a fill (closed shape) among the objects, or `target`")?,
        };
        let fill = self.editable(target)?;
        if !matches!(fill.stitch, StitchKind::Fill(_))
            || !matches!(&fill.shape, Shape::Path { path } if path.is_closed())
        {
            return Err(format!("{} is not a fill on a closed shape", label(&d, &fill)));
        }
        let keep = args.get("keep").and_then(boolean).unwrap_or(false);
        let inv = fill.transform.inverse().ok_or("the fill's transform cannot be inverted")?;
        let mut next = fill.clone();
        let mut used = Vec::new();
        let mut skipped = Vec::new();
        for (_, id) in sel.iter().filter(|x| x.1 != target) {
            let o = self.object(*id)?;
            if o.locked {
                skipped.push(format!("{} is locked", label(&d, &o)));
                continue;
            }
            let world: Option<Path> = match &o.shape {
                Shape::Path { path } => Some(path.transform(&o.transform)),
                _ => self.engine.object_outlines(*id).ok().map(|polys| Path {
                    subpaths: polys
                        .into_iter()
                        .filter(|p| p.points.len() >= 2)
                        .map(|p| SubPath {
                            closed: p.closed,
                            nodes: p.points.iter().map(|q| kasnak_core::PathNode::corner(*q)).collect(),
                        })
                        .collect(),
                }),
            };
            let Some(world) = world.filter(|w| !w.subpaths.is_empty()) else {
                skipped.push(format!("{} has no outline", label(&d, &o)));
                continue;
            };
            let shape = world.transform(&inv);
            if let StitchKind::Fill(p) = &mut next.stitch {
                p.stamps.extend(shape.subpaths.into_iter().map(|sp| Path { subpaths: vec![sp] }));
            }
            used.push(*id);
        }
        if used.is_empty() {
            return Err(format!(
                "give the shapes to press into the fill together with it (skipped: {})",
                skipped.join("; ")
            ));
        }
        let mut cmds = vec![Command::UpdateObject { object: next }];
        if !keep {
            cmds.push(Command::RemoveObjects { ids: used.clone() });
        }
        let change = format!(
            "{}: {} shape{} pressed in as stamps{}",
            label(&d, &fill),
            used.len(),
            if used.len() == 1 { "" } else { "s" },
            if keep { " (shapes kept)" } else { "" }
        );
        self.commit_labeled(cmds, vec![change.clone()], "Stamp".into())?;
        Ok((json!({"ok": true, "changed": [change], "skipped": skipped}), None))
    }
}
