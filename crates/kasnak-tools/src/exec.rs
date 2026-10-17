//! Tool execution on an [`Engine`].
//!
//! Every tool validates its arguments first; problems come back as `Err(String)` (turned into
//! `Error::Invalid` by [`crate::call`]) and nothing is applied. A mutating tool applies
//! exactly one command with [`Engine::apply`] (one undo step) and records it in
//! [`Ctx::applied`] together with human-readable change lines.

use crate::ToolOptions;
use crate::defs::{definitions, files_enabled};
use crate::diff::diff_commands;
use crate::params::{PKind, apply_params, boolean, coerce, new_stitch_kind, number, parse_hex_color};
use crate::summary::{
    bounds_json, fmt_num, id_prefix_len, label, object_bounds, object_record, resolve_object, round1,
    short_id, stitch_name, truncate,
};
use kasnak_core::{
    Affine, Baseline, Command, Design, Error, FillParams, FontRef, GlyphStitch, Object, ObjectId, Path,
    Point, Rect, RunParams, SatinParams, Shape, StitchKind, TextAlign, TextSpec, Thread, Underlay,
};
use kasnak_engine::{Engine, Format, RenderOptions, SvgImportOptions};
use serde_json::{Map, Value, json};

/// Thread chosen by `palette_index` / `color`: index, optional `SetPalette`, change line.
type ThreadChoice = (usize, Option<Command>, Option<String>);

/// Tool result: JSON for the model plus an optional PNG image.
pub(crate) type Outcome = Result<(Value, Option<Vec<u8>>), String>;

/// Largest design JSON `get_design` returns (characters).
const MAX_DESIGN_JSON: usize = 1_000_000;
/// Largest file `open_file` reads / SVG text `import_svg` accepts (bytes).
const MAX_FILE_BYTES: u64 = 64 * 1024 * 1024;

/// Model-friendly text of an engine error.
pub(crate) fn error_text(e: &Error) -> String {
    match e {
        Error::Invalid(m) | Error::Other(m) => m.clone(),
        other => other.to_string(),
    }
}

/// Undo label for one tool call: the single change line, or "<Tool> (n changes)".
fn step_label(tool: &str, changes: &[String]) -> String {
    if changes.len() == 1 {
        return truncate(&changes[0], 80);
    }
    let mut title = tool.replace('_', " ");
    if let Some(first) = title.get_mut(0..1) {
        first.make_ascii_uppercase();
    }
    if changes.is_empty() { title } else { format!("{title} ({} changes)", changes.len()) }
}

/// One tool call in progress.
pub(crate) struct Ctx<'a> {
    engine: &'a mut Engine,
    selection: Vec<ObjectId>,
    options: ToolOptions,
    tool: String,
    /// The command this call applied (at most one).
    pub applied: Option<Command>,
    /// Change lines of this call.
    pub changes: Vec<String>,
}

impl<'a> Ctx<'a> {
    pub fn new(engine: &'a mut Engine, selection: &[ObjectId], options: ToolOptions, tool: &str) -> Self {
        let selection =
            selection.iter().copied().filter(|id| engine.design().object(*id).is_some()).collect();
        Ctx { engine, selection, options, tool: tool.to_string(), applied: None, changes: Vec::new() }
    }

    fn design(&self) -> &Design {
        self.engine.design()
    }

    /// Run the tool named at construction with `args`.
    pub fn dispatch(&mut self, args: &Value) -> Outcome {
        let parsed;
        let empty = Map::new();
        let args = match args {
            Value::Object(m) => m,
            Value::Null => &empty,
            // Some models double-encode the arguments.
            Value::String(s) => match serde_json::from_str::<Value>(s) {
                Ok(Value::Object(m)) => {
                    parsed = m;
                    &parsed
                }
                _ => {
                    return Err(format!(
                        "arguments must be a JSON object; could not parse: {}",
                        truncate(s, 120)
                    ));
                }
            },
            _ => return Err("arguments must be a JSON object".into()),
        };
        let files = files_enabled(&self.options);
        match self.tool.clone().as_str() {
            "list_objects" => self.list_objects(args),
            "get_object" => self.get_object(args),
            "get_design" => self.get_design(args),
            "set_stitch_type" => self.set_stitch_type(args),
            "set_params" => self.set_params(args),
            "set_thread" => self.set_thread(args),
            "reorder" => self.reorder(args),
            "add_text" => self.add_text(args),
            "add_shape" => self.add_shape(args),
            "transform" => self.transform(args),
            "delete_objects" => self.delete_objects(args),
            "auto_sequence" => self.auto_sequence(),
            "set_design_settings" => self.set_design_settings(args),
            "list_catalog" => self.list_catalog(args),
            "import_svg" => self.import_svg(args),
            "apply_command" => self.apply_raw_command(args),
            "new_design" => self.new_design(args),
            "undo" => self.undo(),
            "redo" => self.redo(),
            "run_validation" => self.run_validation(),
            "get_stats" => self.get_stats(),
            "export_design" => self.export_design(args),
            "render_preview" if self.options.vision => self.render_preview(args),
            "open_file" if files => self.open_file(args),
            "save_design" if files => self.save_design(args),
            other => {
                let names: Vec<String> = definitions(&self.options).into_iter().map(|t| t.name).collect();
                Err(format!("unknown tool '{other}'. Available tools: {}", names.join(", ")))
            }
        }
    }

    // ----- helpers ----------------------------------------------------------------------

    /// Apply `cmds` to the engine as ONE command (a labelled batch = one undo step).
    fn commit(&mut self, cmds: Vec<Command>, changes: Vec<String>) -> Result<(), String> {
        if cmds.is_empty() {
            return Ok(());
        }
        let label = step_label(&self.tool, &changes);
        let cmd = Command::Batch { commands: cmds, label };
        self.engine.apply(cmd.clone()).map_err(|e| error_text(&e))?;
        self.applied = Some(cmd);
        self.changes.extend(changes);
        Ok(())
    }

    fn id_len(&self) -> usize {
        id_prefix_len(self.design())
    }

    fn sid(&self, id: ObjectId) -> String {
        short_id(id, self.id_len())
    }

    /// Object ids from `ids` (array or single value) or `id`; default = selection.
    /// Strings are ids / id prefixes / names; numbers are sewing positions (`n`, 1 = first).
    fn ids_arg(&self, args: &Map<String, Value>) -> Result<Vec<ObjectId>, String> {
        let raw = args.get("ids").or_else(|| args.get("id")).or_else(|| args.get("object_ids"));
        let items: Vec<Value> = match raw {
            None | Some(Value::Null) => Vec::new(),
            Some(Value::Array(a)) => a.clone(),
            Some(v @ (Value::String(_) | Value::Number(_))) => vec![v.clone()],
            Some(_) => return Err("ids must be a list of object ids".into()),
        };
        let objects = &self.design().objects;
        let refs: Vec<String> = items
            .iter()
            .map(|v| match v {
                Value::String(s) => Ok(s.clone()),
                Value::Number(n) => match n.as_u64().map(|n| n as usize) {
                    Some(n) if (1..=objects.len()).contains(&n) => Ok(objects[n - 1].id.to_string()),
                    _ => Err(format!("there is no object at sewing position {n}")),
                },
                _ => Err("ids must be object id strings".to_string()),
            })
            .collect::<Result<_, _>>()?;
        let use_selection = refs.is_empty()
            || refs
                .iter()
                .all(|r| matches!(r.trim().to_ascii_lowercase().as_str(), "selection" | "selected"));
        if use_selection {
            if self.selection.is_empty() {
                return Err("no object ids given and nothing is selected; pass ids from list_objects".into());
            }
            return Ok(self
                .selection
                .iter()
                .copied()
                .filter(|id| self.design().object(*id).is_some())
                .collect());
        }
        let mut out = Vec::new();
        for r in refs {
            let id = resolve_object(self.design(), &r)?;
            if !out.contains(&id) {
                out.push(id);
            }
        }
        Ok(out)
    }

    fn object(&self, id: ObjectId) -> Result<Object, String> {
        self.design().object(id).cloned().ok_or_else(|| format!("no object {}", self.sid(id)))
    }

    fn editable(&self, id: ObjectId) -> Result<Object, String> {
        let o = self.object(id)?;
        if o.locked {
            return Err(format!("{} is locked; ask the user to unlock it first", label(self.design(), &o)));
        }
        Ok(o)
    }

    /// Thread index from `palette_index` / `color` (+ `name`); may append a palette entry
    /// (returned as a `SetPalette` command, already reflected in the returned index).
    fn thread_arg(&self, args: &Map<String, Value>) -> Result<Option<ThreadChoice>, String> {
        let palette = &self.design().palette;
        if let Some(v) = args.get("palette_index").filter(|v| !v.is_null()) {
            let i = number(v).ok_or("palette_index must be an integer")?;
            if i < 0.0 || i.fract() != 0.0 || i as usize >= palette.len() {
                return Err(format!("palette_index must be 0–{}", palette.len().saturating_sub(1)));
            }
            return Ok(Some((i as usize, None, None)));
        }
        let Some(color) = args.get("color").filter(|v| !v.is_null()) else { return Ok(None) };
        let s = color.as_str().ok_or("color must be a string like #ff0000")?;
        let rgb = match parse_hex_color(s) {
            Some(c) => c,
            None => {
                // Allow a palette thread name ("Red").
                if let Some(i) = palette.iter().position(|t| t.name.eq_ignore_ascii_case(s.trim())) {
                    return Ok(Some((i, None, None)));
                }
                return Err(format!("color must be #rrggbb (got '{}')", truncate(s, 20)));
            }
        };
        if let Some(i) = palette.iter().position(|t| t.color == rgb) {
            return Ok(Some((i, None, None)));
        }
        let name = args
            .get("name")
            .and_then(Value::as_str)
            .map(|n| truncate(n.trim(), 40))
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| rgb.to_hex());
        let mut new_palette = palette.clone();
        new_palette.push(Thread::new(rgb, name.clone()));
        let index = new_palette.len() - 1;
        let change = format!("Added thread {name} ({}) to the palette", rgb.to_hex());
        Ok(Some((index, Some(Command::SetPalette { palette: new_palette }), Some(change))))
    }

    fn thread_text(&self, design: &Design, index: usize) -> String {
        let t = design.palette.get(index).cloned().unwrap_or_default();
        format!("{} ({})", t.name, t.color.to_hex())
    }

    // ----- read-only tools --------------------------------------------------------------

    fn list_objects(&mut self, args: &Map<String, Value>) -> Outcome {
        let d = self.design();
        let offset = args.get("offset").and_then(number).unwrap_or(0.0).max(0.0) as usize;
        let limit = args.get("limit").and_then(number).unwrap_or(100.0).clamp(1.0, 300.0) as usize;
        let len = self.id_len();
        let objects: Vec<Value> = d
            .objects
            .iter()
            .enumerate()
            .skip(offset)
            .take(limit)
            .map(|(i, o)| object_record(d, o, i, len))
            .collect();
        let selection: Vec<String> = self.selection.iter().map(|id| short_id(*id, len)).collect();
        Ok((
            json!({"total": d.objects.len(), "offset": offset, "objects": objects, "selection": selection}),
            None,
        ))
    }

    fn get_object(&mut self, args: &Map<String, Value>) -> Outcome {
        let ids = self.ids_arg(args)?;
        let id = *ids.first().ok_or("give an object id")?;
        let d = self.design();
        let o = self.object(id)?;
        let thread = d.thread_of(&o);
        let b = object_bounds(&o);
        let shape = match &o.shape {
            Shape::Path { path } => json!({
                "type": "path", "closed": path.is_closed(), "subpaths": path.subpaths.len(),
                "nodes": path.subpaths.iter().map(|s| s.nodes.len()).sum::<usize>(),
            }),
            Shape::Column { rungs, .. } => json!({"type": "column", "rungs": rungs.len()}),
            Shape::Points { points } => json!({"type": "points", "count": points.len()}),
            Shape::Stitches { stitches } => json!({"type": "stitches", "count": stitches.len()}),
            Shape::Text(t) => json!({"type": "text", "spec": t}),
        };
        let underlay = match &o.underlay {
            Underlay::Auto => json!("auto"),
            Underlay::None => json!("none"),
            Underlay::Manual { layers } => json!(format!("manual ({} layers)", layers.len())),
        };
        let mut v = json!({
            "id": self.sid(id),
            "name": o.name,
            "n": d.object_index(id).map(|i| i + 1),
            "stitch_type": stitch_name(&o),
            "stitch": o.stitch,
            "underlay": underlay,
            "thread": {"index": o.thread, "name": thread.name, "color": thread.color.to_hex()},
            "shape": shape,
            "bounds": bounds_json(&b),
            "visible": o.visible,
            "locked": o.locked,
        });
        if !b.is_empty() {
            v["size"] = json!([round1(b.width()), round1(b.height())]);
        }
        if !o.transform.is_identity() {
            v["transform"] = json!(o.transform.0.map(|x| (x * 1000.0).round() / 1000.0));
        }
        Ok((v, None))
    }

    fn auto_sequence(&mut self) -> Outcome {
        let before: Vec<ObjectId> = self.design().objects.iter().map(|o| o.id).collect();
        self.engine.auto_sequence().map_err(|e| format!("auto-sequence failed: {e}"))?;
        let after: Vec<ObjectId> = self.design().objects.iter().map(|o| o.id).collect();
        if before == after {
            return Ok((json!({"changed": false, "message": "the sewing order is already good"}), None));
        }
        self.applied = Some(Command::Reorder { ids: after.clone() });
        self.changes.push("Optimised the sewing order (auto-sequence)".into());
        let len = self.id_len();
        let order: Vec<String> = after.iter().map(|id| short_id(*id, len)).collect();
        Ok((json!({"changed": true, "order": order}), None))
    }

    fn run_validation(&mut self) -> Outcome {
        let warnings = self.engine.validate().map_err(|e| format!("validation failed: {e}"))?;
        let len = self.id_len();
        let list: Vec<Value> = warnings
            .iter()
            .take(50)
            .map(|w| {
                let mut v = json!({"severity": w.severity, "code": w.code, "message": w.message});
                if let Some(id) = w.object {
                    v["object"] = json!(short_id(id, len));
                }
                v
            })
            .collect();
        Ok((json!({"count": warnings.len(), "warnings": list}), None))
    }

    fn get_stats(&mut self) -> Outcome {
        let s = self.engine.stats().map_err(|e| format!("could not compute statistics: {e}"))?;
        Ok((
            json!({
                "objects": s.object_count,
                "stitches": s.stitch_count,
                "jumps": s.jump_count,
                "trims": s.trim_count,
                "color_changes": s.color_changes,
                "stops": s.stops,
                "threads": s.thread_count,
                "width_mm": round1(s.width_mm),
                "height_mm": round1(s.height_mm),
                "estimated_minutes": round1(s.estimated_seconds / 60.0),
            }),
            None,
        ))
    }

    fn render_preview(&mut self, args: &Map<String, Value>) -> Outcome {
        let size = args.get("size_px").and_then(number).unwrap_or(768.0).clamp(256.0, 1024.0) as u32;
        let options = RenderOptions { width_px: size, height_px: size, ..Default::default() };
        let png =
            self.engine.render_png(&options).map_err(|e| format!("could not render the design: {e}"))?;
        Ok((json!({"image": "attached", "size_px": size}), Some(png)))
    }

    // ----- editing tools ----------------------------------------------------------------

    fn set_stitch_type(&mut self, args: &Map<String, Value>) -> Outcome {
        let ids = self.ids_arg(args)?;
        let type_name = args
            .get("type")
            .or_else(|| args.get("stitch"))
            .or_else(|| args.get("stitch_type"))
            .and_then(Value::as_str)
            .ok_or("type is required (run, bean, satin, fill, contour or applique)")?;
        let params = match args.get("params") {
            Some(Value::Object(m)) => Some(m.clone()),
            None | Some(Value::Null) => None,
            Some(_) => return Err("params must be an object".into()),
        };
        let mut cmds = Vec::new();
        let mut changes = Vec::new();
        let mut notes = Vec::new();
        let mut unchanged = Vec::new();
        for id in &ids {
            let mut o = self.editable(*id)?;
            let lbl = label(self.design(), &o);
            let old_name = stitch_name(&o);
            let kind = new_stitch_kind(type_name, &o.shape).map_err(|e| format!("{lbl}: {e}"))?;
            let same = kind.name() == o.stitch.name()
                && match (&kind, &o.stitch) {
                    (StitchKind::Run(a), StitchKind::Run(b)) => (a.repeats >= 3) == (b.repeats >= 3),
                    _ => true,
                };
            if !same {
                if let Shape::Text(t) = &mut o.shape {
                    t.glyph_stitch = match kind {
                        StitchKind::Satin(_) => GlyphStitch::Satin,
                        StitchKind::Fill(_) => GlyphStitch::Fill,
                        _ => GlyphStitch::Run,
                    };
                }
                o.stitch = kind;
            }
            let mut diffs = Vec::new();
            if let Some(p) = &params {
                diffs = apply_params(&mut o, p, &mut notes).map_err(|e| format!("{lbl}: {e}"))?;
            }
            let new_name = stitch_name(&o);
            if same && diffs.is_empty() {
                unchanged.push(lbl);
                continue;
            }
            let mut line = if same { format!("{lbl}:") } else { format!("{lbl}: {old_name} → {new_name}") };
            if !diffs.is_empty() {
                line.push_str(&format!(" ({})", diffs.join(", ")));
            }
            changes.push(line);
            cmds.push(Command::UpdateObject { object: o });
        }
        let changed = changes.clone();
        self.commit(cmds, changes)?;
        Ok((json!({"ok": true, "changed": changed, "already": unchanged, "notes": notes}), None))
    }

    fn set_params(&mut self, args: &Map<String, Value>) -> Outcome {
        let ids = self.ids_arg(args)?;
        // Accept params either nested in `params` or flat next to `ids`.
        let params: Map<String, Value> = match args.get("params") {
            Some(Value::Object(m)) => m.clone(),
            Some(Value::String(s)) => match serde_json::from_str::<Value>(s) {
                Ok(Value::Object(m)) => m,
                _ => return Err("params must be an object".into()),
            },
            Some(Value::Null) | None => args
                .iter()
                .filter(|(k, _)| !matches!(k.as_str(), "ids" | "id" | "object_ids" | "params"))
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect(),
            Some(_) => return Err("params must be an object".into()),
        };
        if params.is_empty() {
            return Err("give at least one parameter in params".into());
        }
        let mut cmds = Vec::new();
        let mut changes = Vec::new();
        let mut notes = Vec::new();
        for id in &ids {
            let mut o = self.editable(*id)?;
            let lbl = label(self.design(), &o);
            let diffs = apply_params(&mut o, &params, &mut notes).map_err(|e| format!("{lbl}: {e}"))?;
            if diffs.is_empty() {
                continue;
            }
            changes.push(format!("{lbl}: {} {}", stitch_name(&o), diffs.join(", ")));
            cmds.push(Command::UpdateObject { object: o });
        }
        let changed = changes.clone();
        self.commit(cmds, changes)?;
        if changed.is_empty() {
            return Ok((
                json!({"ok": true, "changed": [], "message": "values were already set", "notes": notes}),
                None,
            ));
        }
        Ok((json!({"ok": true, "changed": changed, "notes": notes}), None))
    }

    fn set_thread(&mut self, args: &Map<String, Value>) -> Outcome {
        let ids = self.ids_arg(args)?;
        let (index, palette_cmd, palette_change) =
            self.thread_arg(args)?.ok_or("give palette_index or color (#rrggbb)")?;
        let mut preview = self.design().clone();
        if let Some(Command::SetPalette { palette }) = &palette_cmd {
            preview.palette = palette.clone();
        }
        let mut cmds: Vec<Command> = palette_cmd.into_iter().collect();
        let mut changes: Vec<String> = palette_change.into_iter().collect();
        let mut changed_objects = 0;
        for id in &ids {
            let mut o = self.editable(*id)?;
            if o.thread == index {
                continue;
            }
            let lbl = label(self.design(), &o);
            let old = self.thread_text(&preview, o.thread);
            o.thread = index;
            changes.push(format!("{lbl}: thread {old} → {}", self.thread_text(&preview, index)));
            cmds.push(Command::UpdateObject { object: o });
            changed_objects += 1;
        }
        if changed_objects == 0 {
            return Ok((json!({"ok": true, "message": "the objects already use this thread"}), None));
        }
        let changed = changes.clone();
        self.commit(cmds, changes)?;
        Ok((json!({"ok": true, "palette_index": index, "changed": changed}), None))
    }

    fn reorder(&mut self, args: &Map<String, Value>) -> Outcome {
        let d = self.design();
        let current: Vec<ObjectId> = d.objects.iter().map(|o| o.id).collect();
        let new_order: Vec<ObjectId> = if let Some(order) = args.get("order").filter(|v| !v.is_null()) {
            let list = order.as_array().ok_or("order must be a list of object ids")?;
            let mut ids = Vec::new();
            for v in list {
                let s = v.as_str().ok_or("order must contain object ids")?;
                let id = resolve_object(d, s)?;
                if ids.contains(&id) {
                    return Err(format!("{s} appears twice in order"));
                }
                ids.push(id);
            }
            if ids.len() != current.len() {
                return Err(format!(
                    "order must list all {} objects (got {}); to move one object use id + position",
                    current.len(),
                    ids.len()
                ));
            }
            ids
        } else {
            let s = args.get("id").and_then(Value::as_str).ok_or("give order, or id + position")?;
            let id = resolve_object(d, s)?;
            let pos = args.get("position").and_then(number).ok_or("position is required (1 = sewn first)")?;
            let mut ids = current.clone();
            ids.retain(|x| *x != id);
            let index = (pos.round() as i64 - 1).clamp(0, ids.len() as i64) as usize;
            ids.insert(index, id);
            ids
        };
        if new_order == current {
            return Ok((json!({"ok": true, "message": "the order did not change"}), None));
        }
        let len = self.id_len();
        let moved: Vec<String> = new_order
            .iter()
            .enumerate()
            .filter(|(i, id)| current.get(*i) != Some(*id))
            .filter_map(|(i, id)| d.object(*id).map(|o| format!("{} → {}", label(d, o), i + 1)))
            .take(6)
            .collect();
        let change = format!("Sewing order changed: {}", moved.join(", "));
        let order: Vec<String> = new_order.iter().map(|id| short_id(*id, len)).collect();
        self.commit(vec![Command::Reorder { ids: new_order }], vec![change])?;
        Ok((json!({"ok": true, "order": order}), None))
    }

    fn delete_objects(&mut self, args: &Map<String, Value>) -> Outcome {
        let ids = self.ids_arg(args)?;
        let mut changes = Vec::new();
        for id in &ids {
            let o = self.editable(*id)?;
            changes.push(format!("Deleted {}", label(self.design(), &o)));
        }
        self.selection.retain(|s| !ids.contains(s));
        let count = ids.len();
        self.commit(vec![Command::RemoveObjects { ids }], changes)?;
        Ok((json!({"ok": true, "deleted": count}), None))
    }

    fn transform(&mut self, args: &Map<String, Value>) -> Outcome {
        let ids = self.ids_arg(args)?;
        let get = |k: &str| -> Result<Option<f64>, String> {
            match args.get(k) {
                None | Some(Value::Null) => Ok(None),
                Some(v) => number(v).map(Some).ok_or_else(|| format!("{k} must be a number")),
            }
        };
        let dx = get("dx")?.unwrap_or(0.0);
        let dy = get("dy")?.unwrap_or(0.0);
        let s = get("scale")?;
        let mut sx = get("scale_x")?.or(s).unwrap_or(1.0);
        let mut sy = get("scale_y")?.or(s).unwrap_or(1.0);
        let rot = get("rotate_deg")?.unwrap_or(0.0);
        for (name, v) in [("scale_x", sx), ("scale_y", sy)] {
            if !(0.05..=20.0).contains(&v) {
                return Err(format!("{name} must be between 0.05 and 20"));
            }
        }
        if dx.abs() > 2000.0 || dy.abs() > 2000.0 {
            return Err("moves are limited to ±2000 mm".into());
        }
        let mut mirror_text = None;
        match args.get("mirror").and_then(Value::as_str).map(|m| m.trim().to_ascii_lowercase()) {
            None => {}
            Some(m) if m == "horizontal" || m == "x" => {
                sx = -sx;
                mirror_text = Some("mirrored horizontally");
            }
            Some(m) if m == "vertical" || m == "y" => {
                sy = -sy;
                mirror_text = Some("mirrored vertically");
            }
            Some(m) => return Err(format!("mirror must be horizontal or vertical (got {m})")),
        }
        let group = matches!(args.get("pivot").and_then(Value::as_str), Some("group" | "selection"));
        let is_noop = dx == 0.0 && dy == 0.0 && sx == 1.0 && sy == 1.0 && rot.rem_euclid(360.0) == 0.0;
        if is_noop {
            return Err("nothing to do: give dx/dy, scale, rotate_deg or mirror".into());
        }
        let objects: Vec<Object> = ids.iter().map(|id| self.editable(*id)).collect::<Result<_, _>>()?;
        let group_center = objects.iter().fold(Rect::EMPTY, |r, o| r.union(&object_bounds(o))).center();
        let mut what = Vec::new();
        if dx != 0.0 || dy != 0.0 {
            what.push(format!("moved by ({}, {}) mm", fmt_num(dx), fmt_num(dy)));
        }
        if sx.abs() != 1.0 || sy.abs() != 1.0 {
            if (sx.abs() - sy.abs()).abs() < 1e-9 {
                what.push(format!("scaled to {}%", fmt_num(sx.abs() * 100.0)));
            } else {
                what.push(format!(
                    "scaled to {}% × {}%",
                    fmt_num(sx.abs() * 100.0),
                    fmt_num(sy.abs() * 100.0)
                ));
            }
        }
        if rot.rem_euclid(360.0) != 0.0 {
            what.push(format!("rotated {}°", fmt_num(rot)));
        }
        if let Some(m) = mirror_text {
            what.push(m.to_string());
        }
        let mut cmds = Vec::new();
        let mut changes = Vec::new();
        for mut o in objects {
            let b = object_bounds(&o);
            if b.is_empty() && !group {
                return Err(format!("{} has no geometry to transform", label(self.design(), &o)));
            }
            let c = if group { group_center } else { b.center() };
            let t = Affine::translate(-c.x, -c.y)
                .then(&Affine::scale(sx, sy))
                .then(&Affine::rotate(rot.to_radians()))
                .then(&Affine::translate(c.x + dx, c.y + dy));
            o.transform = o.transform.then(&t);
            if o.transform.0.iter().any(|x| !x.is_finite()) || o.transform.determinant().abs() < 1e-9 {
                return Err("the transform would make the object degenerate".into());
            }
            if let Some(p) = o.entry.as_mut() {
                *p = t.apply(*p);
            }
            if let Some(p) = o.exit.as_mut() {
                *p = t.apply(*p);
            }
            changes.push(format!("{}: {}", label(self.design(), &o), what.join(", ")));
            cmds.push(Command::UpdateObject { object: o });
        }
        let changed = changes.clone();
        self.commit(cmds, changes)?;
        Ok((json!({"ok": true, "changed": changed}), None))
    }

    fn add_text(&mut self, args: &Map<String, Value>) -> Outcome {
        let mut notes = Vec::new();
        let text = args.get("text").ok_or("text is required")?;
        let text =
            coerce("text", PKind::Str(500), text, &mut notes)?.as_str().unwrap_or_default().to_string();
        let f = |k: &str, kind: PKind, default: f64, notes: &mut Vec<String>| -> Result<f64, String> {
            match args.get(k) {
                None | Some(Value::Null) => Ok(default),
                Some(v) => Ok(coerce(k, kind, v, notes)?.as_f64().unwrap_or(default)),
            }
        };
        let height = f("height_mm", PKind::F(2.0, 300.0), 10.0, &mut notes)?;
        let weight = f("weight", PKind::F(0.5, 3.0), 1.0, &mut notes)?;
        let letter_spacing = f("letter_spacing", PKind::F(-5.0, 20.0), 0.0, &mut notes)?;
        let x = f("x", PKind::F(-2000.0, 2000.0), 0.0, &mut notes)?;
        let y = f("y", PKind::F(-2000.0, 2000.0), 0.0, &mut notes)?;
        let glyph = match args.get("glyph_stitch").or_else(|| args.get("stitch")).filter(|v| !v.is_null()) {
            None => GlyphStitch::Auto,
            Some(v) => {
                match coerce("glyph_stitch", PKind::Enum(&["auto", "satin", "fill", "run"]), v, &mut notes)?
                    .as_str()
                {
                    Some("satin") => GlyphStitch::Satin,
                    Some("fill") => GlyphStitch::Fill,
                    Some("run") => GlyphStitch::Run,
                    _ => GlyphStitch::Auto,
                }
            }
        };
        let align = match args.get("align").and_then(Value::as_str).map(|s| s.to_ascii_lowercase()) {
            Some(a) if a == "left" => TextAlign::Left,
            Some(a) if a == "right" => TextAlign::Right,
            _ => TextAlign::Center,
        };
        let radius = f("radius", PKind::F(5.0, 1000.0), (height * 4.0).max(30.0), &mut notes)?;
        let baseline = match args.get("baseline").and_then(Value::as_str).map(|s| s.to_ascii_lowercase()) {
            Some(b) if b == "arc" => Baseline::Arc { radius, clockwise: true },
            Some(b) if b == "circle" => Baseline::Circle { radius },
            _ => Baseline::Straight,
        };
        let font = match args.get("font").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()) {
            None => FontRef::default(),
            Some(name) => {
                let fonts = Engine::fonts();
                if let Some(b) = fonts.builtin.iter().find(|b| b.eq_ignore_ascii_case(name)) {
                    FontRef::Builtin { name: b.clone() }
                } else if let Some(s) = fonts.system.iter().find(|s| s.eq_ignore_ascii_case(name)) {
                    FontRef::System { family: s.clone(), bold: false, italic: false }
                } else {
                    return Err(format!(
                        "unknown font '{name}'. Built-in fonts: {}",
                        fonts.builtin.join(", ")
                    ));
                }
            }
        };
        let angle_deg = match args.get("angle_deg").or_else(|| args.get("angle")) {
            None => None,
            Some(v) => coerce("angle_deg", PKind::OptAngle180, v, &mut notes)?.as_f64(),
        };
        let thread = self.thread_arg(args)?;
        let spec = TextSpec {
            text: text.clone(),
            font,
            height_mm: height,
            letter_spacing,
            baseline,
            align,
            glyph_stitch: glyph,
            weight,
            angle_deg,
            ..Default::default()
        };
        let stitch = match glyph {
            GlyphStitch::Fill => StitchKind::Fill(FillParams::default()),
            GlyphStitch::Run => StitchKind::Run(RunParams::default()),
            _ => StitchKind::Satin(SatinParams::default()),
        };
        let mut cmds = Vec::new();
        let mut changes = Vec::new();
        let thread_index = match thread {
            Some((i, cmd, change)) => {
                cmds.extend(cmd);
                changes.extend(change);
                i
            }
            None => {
                self.selection.first().and_then(|id| self.design().object(*id)).map(|o| o.thread).unwrap_or(0)
            }
        };
        let mut o = Object::new(Shape::Text(spec), stitch, thread_index);
        o.transform = Affine::translate(x, y);
        o.name = args
            .get("name")
            .and_then(Value::as_str)
            .map(|n| truncate(n.trim(), 60))
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| format!("Text {}", truncate(&text.replace('\n', " "), 24)));
        let id = o.id;
        changes.push(format!(
            "Added text '{}' ({} mm high{}) at ({}, {})",
            truncate(&text.replace('\n', " "), 40),
            fmt_num(height),
            angle_deg.map(|a| format!(", stitch angle {}°", fmt_num(a))).unwrap_or_default(),
            fmt_num(x),
            fmt_num(y)
        ));
        cmds.push(Command::AddObject { object: o, index: None });
        self.commit(cmds, changes)?;
        Ok((json!({"ok": true, "id": self.sid(id), "notes": notes}), None))
    }

    fn add_shape(&mut self, args: &Map<String, Value>) -> Outcome {
        let mut notes = Vec::new();
        let shape_name = args
            .get("shape")
            .or_else(|| args.get("type"))
            .and_then(Value::as_str)
            .map(|s| s.trim().to_ascii_lowercase())
            .ok_or("shape is required: rect, ellipse, polygon, star or line")?;
        let f = |k: &str, kind: PKind, default: f64, notes: &mut Vec<String>| -> Result<f64, String> {
            match args.get(k) {
                None | Some(Value::Null) => Ok(default),
                Some(v) => Ok(coerce(k, kind, v, notes)?.as_f64().unwrap_or(default)),
            }
        };
        let w = f("width", PKind::F(0.5, 1000.0), 30.0, &mut notes)?;
        let h = f("height", PKind::F(0.5, 1000.0), w, &mut notes)?;
        let cx = f("x", PKind::F(-2000.0, 2000.0), 0.0, &mut notes)?;
        let cy = f("y", PKind::F(-2000.0, 2000.0), 0.0, &mut notes)?;
        let rot = f("rotation_deg", PKind::F(-3600.0, 3600.0), 0.0, &mut notes)?;
        let custom: Option<Vec<Point>> = match args.get("points").filter(|v| !v.is_null()) {
            None => None,
            Some(v) => {
                let list = v.as_array().ok_or("points must be a list of [x, y] pairs")?;
                let mut pts = Vec::with_capacity(list.len());
                for p in list.iter().take(2000) {
                    let (x, y) = match p {
                        Value::Array(a) if a.len() == 2 => {
                            (a.first().and_then(number), a.get(1).and_then(number))
                        }
                        Value::Object(o) => (o.get("x").and_then(number), o.get("y").and_then(number)),
                        _ => (None, None),
                    };
                    match (x, y) {
                        (Some(x), Some(y)) if x.abs() <= 2000.0 && y.abs() <= 2000.0 => {
                            pts.push(Point::new(x, y))
                        }
                        _ => return Err("each point must be [x, y] in mm (within ±2000)".into()),
                    }
                }
                Some(pts)
            }
        };
        let regular = |n: usize, start: f64| -> Vec<Point> {
            (0..n)
                .map(|i| {
                    let a = start + i as f64 * std::f64::consts::TAU / n as f64;
                    Point::new(cx + w / 2.0 * a.cos(), cy + h / 2.0 * a.sin())
                })
                .collect()
        };
        let top = -std::f64::consts::FRAC_PI_2;
        let (path, closed, default_name) = match shape_name.as_str() {
            "rect" | "rectangle" | "square" => {
                (Path::rect(cx - w / 2.0, cy - h / 2.0, w, h), true, "Rectangle")
            }
            "ellipse" | "circle" | "oval" => (Path::ellipse(cx, cy, w / 2.0, h / 2.0), true, "Ellipse"),
            "polygon" => match custom {
                Some(pts) if pts.len() >= 3 => (Path::polyline(&pts, true), true, "Polygon"),
                Some(_) => return Err("a polygon needs at least 3 points".into()),
                None => {
                    let n = f("sides", PKind::I(3, 64), 6.0, &mut notes)? as usize;
                    (Path::polyline(&regular(n, top), true), true, "Polygon")
                }
            },
            "star" => {
                let n = f("star_points", PKind::I(3, 50), 5.0, &mut notes)? as usize;
                let ratio = f("inner_ratio", PKind::F(0.1, 0.95), 0.5, &mut notes)?;
                let pts: Vec<Point> = (0..2 * n)
                    .map(|i| {
                        let a = top + i as f64 * std::f64::consts::PI / n as f64;
                        let r = if i % 2 == 0 { 1.0 } else { ratio };
                        Point::new(cx + w / 2.0 * r * a.cos(), cy + h / 2.0 * r * a.sin())
                    })
                    .collect();
                (Path::polyline(&pts, true), true, "Star")
            }
            "line" | "polyline" => match custom {
                Some(pts) if pts.len() >= 2 => (Path::polyline(&pts, false), false, "Line"),
                Some(_) => return Err("a line needs at least 2 points".into()),
                None => (
                    Path::polyline(&[Point::new(cx - w / 2.0, cy), Point::new(cx + w / 2.0, cy)], false),
                    false,
                    "Line",
                ),
            },
            other => {
                return Err(format!("unknown shape '{other}'. Use rect, ellipse, polygon, star or line"));
            }
        };
        let path = if rot != 0.0 {
            path.transform(&Affine::rotate_about(rot.to_radians(), Point::new(cx, cy)))
        } else {
            path
        };
        let shape = Shape::Path { path };
        let stitch_name_arg =
            args.get("stitch").and_then(Value::as_str).unwrap_or(if closed { "fill" } else { "run" });
        let stitch = new_stitch_kind(stitch_name_arg, &shape)?;
        let thread = self.thread_arg(args)?;
        let mut cmds = Vec::new();
        let mut changes = Vec::new();
        let thread_index = match thread {
            Some((i, cmd, change)) => {
                cmds.extend(cmd);
                changes.extend(change);
                i
            }
            None => 0,
        };
        let mut o = Object::new(shape, stitch, thread_index);
        if let Some(p) = args.get("params") {
            let p = p.as_object().ok_or("params must be an object")?;
            apply_params(&mut o, p, &mut notes)?;
        }
        o.name = args
            .get("name")
            .and_then(Value::as_str)
            .map(|n| truncate(n.trim(), 60))
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| default_name.to_string());
        let id = o.id;
        let b = object_bounds(&o);
        changes.push(format!(
            "Added {} '{}' ({} × {} mm, {}) at ({}, {})",
            default_name.to_ascii_lowercase(),
            o.name,
            fmt_num(b.width()),
            fmt_num(b.height()),
            stitch_name(&o),
            fmt_num(cx),
            fmt_num(cy)
        ));
        cmds.push(Command::AddObject { object: o, index: None });
        self.commit(cmds, changes)?;
        Ok((json!({"ok": true, "id": self.sid(id), "notes": notes}), None))
    }
}

// ----- document-level tools (MCP) -----------------------------------------------------------

/// Validate a design produced by a raw command: thread indices, unique ids, finite numbers.
fn check_design(d: &Design) -> Result<(), String> {
    let mut seen = std::collections::HashSet::new();
    let finite = |p: &Point| p.x.is_finite() && p.y.is_finite();
    let path_ok = |p: &Path| {
        p.subpaths.iter().flat_map(|s| s.nodes.iter()).all(|n| {
            finite(&n.p) && n.h_in.as_ref().is_none_or(finite) && n.h_out.as_ref().is_none_or(finite)
        })
    };
    for (i, o) in d.objects.iter().enumerate() {
        let what = format!("object #{} ({})", i + 1, if o.name.is_empty() { "unnamed" } else { &o.name });
        if !seen.insert(o.id) {
            return Err(format!("{what}: duplicate object id {}", o.id));
        }
        if o.thread >= d.palette.len() {
            return Err(format!(
                "{what}: thread {} does not exist (palette has {} threads)",
                o.thread,
                d.palette.len()
            ));
        }
        if o.transform.0.iter().any(|x| !x.is_finite()) {
            return Err(format!("{what}: transform contains non-finite numbers"));
        }
        let ok = match &o.shape {
            Shape::Path { path } => path_ok(path),
            Shape::Column { rail_a, rail_b, rungs } => {
                path_ok(rail_a) && path_ok(rail_b) && rungs.iter().flatten().all(finite)
            }
            Shape::Points { points } => points.iter().all(finite),
            Shape::Stitches { stitches } => stitches.iter().all(|s| s.x.is_finite() && s.y.is_finite()),
            Shape::Text(t) => t.height_mm.is_finite() && t.height_mm > 0.0,
        };
        if !ok {
            return Err(format!("{what}: geometry contains invalid numbers"));
        }
    }
    Ok(())
}

/// "2 objects added, 1 changed, palette changed" for a raw command.
fn describe_diff(before: &Design, after: &Design) -> String {
    let added = after.objects.iter().filter(|o| before.object(o.id).is_none()).count();
    let removed = before.objects.iter().filter(|o| after.object(o.id).is_none()).count();
    let changed = after.objects.iter().filter(|o| before.object(o.id).is_some_and(|b| b != *o)).count();
    let mut parts = Vec::new();
    let mut count = |n: usize, what: &str| {
        if n > 0 {
            parts.push(format!("{n} object{} {what}", if n == 1 { "" } else { "s" }));
        }
    };
    count(added, "added");
    count(removed, "removed");
    count(changed, "changed");
    let before_order: Vec<ObjectId> =
        before.objects.iter().map(|o| o.id).filter(|id| after.object(*id).is_some()).collect();
    let after_order: Vec<ObjectId> =
        after.objects.iter().map(|o| o.id).filter(|id| before.object(*id).is_some()).collect();
    if before_order != after_order {
        parts.push("sewing order changed".into());
    }
    if before.palette != after.palette {
        parts.push("palette changed".into());
    }
    if before.settings != after.settings {
        parts.push("settings changed".into());
    }
    if before.meta != after.meta {
        parts.push("design info changed".into());
    }
    if before.backdrop != after.backdrop {
        parts.push("backdrop changed".into());
    }
    parts.join(", ")
}

/// File name for exports: the design name without characters that are unsafe in file names.
fn file_name(design: &Design, ext: &str) -> String {
    let base: String = design
        .meta
        .name
        .trim()
        .chars()
        .map(|c| if c.is_alphanumeric() || " -_.".contains(c) { c } else { '_' })
        .collect();
    let base = base.trim().trim_matches('.');
    format!("{}.{ext}", if base.is_empty() { "design" } else { base })
}

/// Write `bytes` to `path`, refusing to replace an existing file unless `overwrite`.
fn write_file(path: &str, bytes: &[u8], overwrite: bool) -> Result<(), String> {
    let p = std::path::Path::new(path);
    if p.as_os_str().is_empty() {
        return Err("path is empty".into());
    }
    if p.exists() && !overwrite {
        return Err(format!("{path} already exists; pass overwrite: true to replace it"));
    }
    if p.is_dir() {
        return Err(format!("{path} is a folder"));
    }
    std::fs::write(p, bytes).map_err(|e| format!("could not write {path}: {e}"))
}

impl Ctx<'_> {
    fn get_design(&mut self, args: &Map<String, Value>) -> Outcome {
        if let Some(r) = args.get("id").and_then(Value::as_str).filter(|s| !s.trim().is_empty()) {
            let id = resolve_object(self.design(), r)?;
            let o = self.object(id)?;
            let n = self.design().object_index(id).map(|i| i + 1);
            return Ok((json!({"short_id": self.sid(id), "n": n, "object": o}), None));
        }
        let design = serde_json::to_value(self.design()).map_err(|e| e.to_string())?;
        let size = design.to_string().len();
        if size > MAX_DESIGN_JSON {
            return Err(format!(
                "the design JSON is {} KB, too large to return at once; ask for one object with `id` or use list_objects",
                size / 1024
            ));
        }
        Ok((json!({"design": design}), None))
    }

    fn set_design_settings(&mut self, args: &Map<String, Value>) -> Outcome {
        let before = self.design().clone();
        let mut settings = before.settings.clone();
        let mut meta = before.meta.clone();
        let mut changes = Vec::new();
        let mut notes = Vec::new();
        let given = |k: &str| args.get(k).is_some();
        let opt_str = |k: &str| -> Result<Option<String>, String> {
            match args.get(k) {
                None | Some(Value::Null) => Ok(None),
                Some(Value::String(s)) => {
                    let s = s.trim();
                    Ok(if s.is_empty() || s.eq_ignore_ascii_case("none") {
                        None
                    } else {
                        Some(s.to_string())
                    })
                }
                Some(_) => Err(format!("{k} must be a string")),
            }
        };
        if let Some(name) = opt_str("name")? {
            let name = truncate(&name, 200);
            if name != meta.name {
                changes.push(format!("Design name '{}' → '{name}'", meta.name));
                meta.name = name;
            }
        }
        let machines = Engine::machines();
        if let Some(m) = opt_str("machine")? {
            let found = machines.iter().find(|p| p.id.eq_ignore_ascii_case(&m)).ok_or_else(|| {
                let ids: Vec<&str> = machines.iter().map(|p| p.id.as_str()).collect();
                format!("unknown machine '{m}'. Available: {}", ids.join(", "))
            })?;
            if found.id != settings.machine {
                changes.push(format!("Machine {} → {}", settings.machine, found.id));
                settings.machine = found.id.clone();
                let hoop_ok = settings.hoop.as_ref().is_none_or(|h| found.hoops.iter().any(|x| &x.id == h));
                if !hoop_ok && !given("hoop") {
                    notes.push("the previous hoop does not exist on this machine; hoop cleared".to_string());
                    settings.hoop = None;
                }
            }
        }
        if given("hoop") {
            let machine = machines.iter().find(|p| p.id == settings.machine);
            let hoop = match opt_str("hoop")? {
                None => None,
                Some(h) => {
                    let hoops = machine.map(|m| m.hoops.clone()).unwrap_or_default();
                    let found = hoops
                        .iter()
                        .find(|x| x.id.eq_ignore_ascii_case(&h) || x.name.eq_ignore_ascii_case(&h));
                    match found {
                        Some(x) => Some(x.id.clone()),
                        None => {
                            let ids: Vec<String> = hoops.iter().map(|x| x.id.clone()).collect();
                            return Err(format!(
                                "unknown hoop '{h}' for machine {}. Available: {}",
                                settings.machine,
                                if ids.is_empty() { "none".to_string() } else { ids.join(", ") }
                            ));
                        }
                    }
                }
            };
            if hoop != settings.hoop {
                changes.push(format!(
                    "Hoop {} → {}",
                    settings.hoop.as_deref().unwrap_or("none"),
                    hoop.as_deref().unwrap_or("none")
                ));
                settings.hoop = hoop;
            }
        }
        if let Some(f) = opt_str("fabric")? {
            let fabrics = Engine::fabrics();
            let found = fabrics.iter().find(|p| p.id.eq_ignore_ascii_case(&f)).ok_or_else(|| {
                let ids: Vec<&str> = fabrics.iter().map(|p| p.id.as_str()).collect();
                format!("unknown fabric '{f}'. Available: {}", ids.join(", "))
            })?;
            if found.id != settings.fabric {
                changes.push(format!("Fabric {} → {}", settings.fabric, found.id));
                settings.fabric = found.id.clone();
            }
        }
        if given("thread_chart") {
            let chart = match opt_str("thread_chart")? {
                None => None,
                Some(c) => {
                    let charts = Engine::thread_charts();
                    let found = charts.iter().find(|x| x.id.eq_ignore_ascii_case(&c)).ok_or_else(|| {
                        let ids: Vec<&str> = charts.iter().map(|x| x.id.as_str()).collect();
                        format!("unknown thread chart '{c}'. Available: {}", ids.join(", "))
                    })?;
                    Some(found.id.clone())
                }
            };
            if chart != settings.thread_chart {
                changes.push(format!(
                    "Thread chart {} → {}",
                    settings.thread_chart.as_deref().unwrap_or("none"),
                    chart.as_deref().unwrap_or("none")
                ));
                settings.thread_chart = chart;
            }
        }
        if let Some(v) = args.get("travel_threshold").filter(|v| !v.is_null()) {
            let t = coerce("travel_threshold", PKind::F(0.0, 10.0), v, &mut notes)?.as_f64().unwrap_or(2.0);
            if (t - settings.travel_threshold).abs() > 1e-9 {
                changes.push(format!(
                    "Travel threshold {} → {} mm",
                    fmt_num(settings.travel_threshold),
                    fmt_num(t)
                ));
                settings.travel_threshold = t;
            }
        }
        if given("trim_threshold") {
            let t = match args.get("trim_threshold") {
                Some(Value::Null) | None => None,
                Some(v) => coerce("trim_threshold", PKind::F(0.5, 50.0), v, &mut notes)?.as_f64(),
            };
            if t != settings.trim_threshold {
                let show = |x: Option<f64>| {
                    x.map(|v| format!("{} mm", fmt_num(v))).unwrap_or("machine default".into())
                };
                changes.push(format!("Trim threshold {} → {}", show(settings.trim_threshold), show(t)));
                settings.trim_threshold = t;
            }
        }
        let mut cmds = Vec::new();
        if meta != before.meta {
            cmds.push(Command::SetMeta { meta: meta.clone() });
        }
        if settings != before.settings {
            cmds.push(Command::SetSettings { settings: settings.clone() });
        }
        if cmds.is_empty() {
            return Ok((
                json!({"ok": true, "message": "nothing changed", "settings": settings, "notes": notes}),
                None,
            ));
        }
        let changed = changes.clone();
        self.commit(cmds, changes)?;
        Ok((
            json!({"ok": true, "changed": changed, "name": meta.name, "settings": settings, "notes": notes}),
            None,
        ))
    }

    fn list_catalog(&mut self, args: &Map<String, Value>) -> Outcome {
        let kind = args
            .get("kind")
            .and_then(Value::as_str)
            .map(|s| s.trim().to_ascii_lowercase())
            .unwrap_or_default();
        let settings = &self.design().settings;
        let v = match kind.as_str() {
            "machines" | "machine" => {
                let list: Vec<Value> = Engine::machines()
                    .iter()
                    .map(|m| {
                        json!({
                            "id": m.id,
                            "name": format!("{} {}", m.brand, m.model).trim().to_string(),
                            "formats": m.formats,
                            "needles": m.needles,
                            "trimmer": m.trimmer,
                            "hoops": m.hoops.iter().map(|h| json!({
                                "id": h.id, "name": h.name, "width_mm": h.width, "height_mm": h.height
                            })).collect::<Vec<_>>(),
                        })
                    })
                    .collect();
                json!({"machines": list, "current": {"machine": settings.machine, "hoop": settings.hoop}})
            }
            "fabrics" | "fabric" => {
                let list: Vec<Value> = Engine::fabrics()
                    .iter()
                    .map(|f| json!({"id": f.id, "name": f.name, "notes": f.notes}))
                    .collect();
                json!({"fabrics": list, "current": settings.fabric})
            }
            "fonts" | "font" => {
                let fonts = Engine::fonts();
                let total = fonts.system.len();
                let system: Vec<&String> = fonts.system.iter().take(400).collect();
                json!({"builtin": fonts.builtin, "system": system, "system_total": total,
                    "note": "built-in fonts work everywhere; system fonts only on this computer"})
            }
            "thread_charts" | "thread_chart" | "threads" => {
                let charts = Engine::thread_charts();
                match args.get("chart").and_then(Value::as_str).filter(|s| !s.trim().is_empty()) {
                    Some(c) => {
                        let chart =
                            charts.iter().find(|x| x.id.eq_ignore_ascii_case(c.trim())).ok_or_else(|| {
                                let ids: Vec<&str> = charts.iter().map(|x| x.id.as_str()).collect();
                                format!("unknown thread chart '{c}'. Available: {}", ids.join(", "))
                            })?;
                        let threads: Vec<Value> = chart
                            .threads
                            .iter()
                            .take(1000)
                            .map(|t| json!({"name": t.name, "code": t.code, "color": t.color.to_hex()}))
                            .collect();
                        json!({"id": chart.id, "name": chart.name, "total": chart.threads.len(), "threads": threads})
                    }
                    None => {
                        let list: Vec<Value> = charts
                            .iter()
                            .map(|c| json!({"id": c.id, "name": c.name, "threads": c.threads.len()}))
                            .collect();
                        json!({"thread_charts": list, "current": settings.thread_chart})
                    }
                }
            }
            "formats" | "format" => {
                let mut list: Vec<Value> = Format::ALL
                    .iter()
                    .map(|f| json!({"id": f.extension(), "name": f.display_name(), "read": f.can_read(), "write": f.can_write()}))
                    .collect();
                list.push(json!({"id": "kas", "name": "Kasnak design (.kas)", "read": true, "write": true}));
                json!({"formats": list})
            }
            _ => return Err("kind must be one of: machines, fabrics, fonts, thread_charts, formats".into()),
        };
        Ok((v, None))
    }

    fn import_svg(&mut self, args: &Map<String, Value>) -> Outcome {
        let svg = args.get("svg").and_then(Value::as_str).ok_or("svg is required (the SVG document text)")?;
        if svg.len() as u64 > MAX_FILE_BYTES {
            return Err("the SVG is too large".into());
        }
        let mut notes = Vec::new();
        let width = match args.get("width_mm") {
            None | Some(Value::Null) => None,
            Some(v) => coerce("width_mm", PKind::F(5.0, 2000.0), v, &mut notes)?.as_f64(),
        };
        let center = match args.get("center") {
            None | Some(Value::Null) => true,
            Some(v) => boolean(v).ok_or("center must be true or false")?,
        };
        let before = self.design().clone();
        let mut scratch = Engine::with_design(before.clone());
        #[allow(clippy::needless_update)]
        let options = SvgImportOptions { target_width_mm: width, center, ..Default::default() };
        let ids = scratch
            .import_svg(svg, &options)
            .map_err(|e| format!("could not import the SVG: {}", error_text(&e)))?;
        if ids.is_empty() {
            return Err("the SVG contains no shapes that can be stitched".into());
        }
        let cmds = diff_commands(&before, scratch.design());
        self.commit(
            cmds,
            vec![format!("Imported SVG: {} object{}", ids.len(), if ids.len() == 1 { "" } else { "s" })],
        )?;
        let len = self.id_len();
        let added: Vec<String> = ids.iter().map(|id| short_id(*id, len)).collect();
        Ok((json!({"ok": true, "added": added, "notes": notes}), None))
    }

    fn apply_raw_command(&mut self, args: &Map<String, Value>) -> Outcome {
        let raw = args.get("command").ok_or("command is required")?;
        let value = match raw {
            Value::String(s) => {
                serde_json::from_str::<Value>(s).map_err(|e| format!("command is not valid JSON: {e}"))?
            }
            v => v.clone(),
        };
        let cmd: Command = serde_json::from_value(value).map_err(|e| {
            format!("not a valid Kasnak command ({e}); see get_design for the JSON of objects, palette and settings")
        })?;
        let before = self.design().clone();
        let mut after = before.clone();
        kasnak_engine::apply_command(&mut after, cmd.clone()).map_err(|e| error_text(&e))?;
        check_design(&after)?;
        if after == before {
            return Ok((json!({"ok": true, "message": "the command changed nothing"}), None));
        }
        let change = format!("Applied command: {}", describe_diff(&before, &after));
        // Apply exactly the given command.
        self.engine.apply(cmd.clone()).map_err(|e| error_text(&e))?;
        self.applied = Some(cmd);
        self.changes.push(change.clone());
        Ok((json!({"ok": true, "changed": [change]}), None))
    }

    fn new_design(&mut self, args: &Map<String, Value>) -> Outcome {
        let before = self.design().clone();
        let keep = match args.get("keep_settings") {
            None | Some(Value::Null) => true,
            Some(v) => boolean(v).ok_or("keep_settings must be true or false")?,
        };
        let mut fresh = Design::new();
        if keep {
            fresh.settings = before.settings.clone();
        }
        if let Some(name) = args.get("name").and_then(Value::as_str).map(str::trim).filter(|n| !n.is_empty())
        {
            fresh.meta.name = truncate(name, 200);
        }
        let cmds = diff_commands(&before, &fresh);
        if cmds.is_empty() {
            return Ok((json!({"ok": true, "message": "the design is already new and empty"}), None));
        }
        let n = before.objects.len();
        self.commit(cmds, vec![format!("New design (removed {n} object{})", if n == 1 { "" } else { "s" })])?;
        Ok((json!({"ok": true, "removed_objects": n, "settings_kept": keep}), None))
    }

    fn undo(&mut self) -> Outcome {
        let label = self.engine.undo_label().map(str::to_string);
        if !self.engine.undo() {
            return Err("nothing to undo".into());
        }
        self.changes.push(format!("Undo: {}", label.clone().unwrap_or_default()));
        Ok((
            json!({"ok": true, "undone": label, "can_undo": self.engine.can_undo(), "can_redo": self.engine.can_redo()}),
            None,
        ))
    }

    fn redo(&mut self) -> Outcome {
        let label = self.engine.redo_label().map(str::to_string);
        if !self.engine.redo() {
            return Err("nothing to redo".into());
        }
        self.changes.push(format!("Redo: {}", label.clone().unwrap_or_default()));
        Ok((
            json!({"ok": true, "redone": label, "can_undo": self.engine.can_undo(), "can_redo": self.engine.can_redo()}),
            None,
        ))
    }

    fn export_design(&mut self, args: &Map<String, Value>) -> Outcome {
        let wanted = args
            .get("format")
            .and_then(Value::as_str)
            .map(|s| s.trim().trim_start_matches('.').to_ascii_lowercase())
            .ok_or("format is required: dst, pes, jef, exp, vp3 or kas")?;
        let (bytes, ext) = if wanted == "kas" {
            (self.engine.save_kas().map_err(|e| format!("could not save: {}", error_text(&e)))?, "kas")
        } else {
            let format = Format::from_extension(&wanted)
                .ok_or_else(|| format!("unknown format '{wanted}'. Use dst, pes, jef, exp, vp3 or kas"))?;
            if !format.can_write() {
                return Err(format!("{} files cannot be written", format.display_name()));
            }
            let bytes =
                self.engine.export(format).map_err(|e| format!("could not export: {}", error_text(&e)))?;
            (bytes, format.extension())
        };
        let name = file_name(self.design(), ext);
        let path = args.get("path").and_then(Value::as_str).map(str::trim).filter(|p| !p.is_empty());
        if let (Some(path), true) = (path, files_enabled(&self.options)) {
            let overwrite = args.get("overwrite").and_then(boolean).unwrap_or(false);
            write_file(path, &bytes, overwrite)?;
            return Ok((json!({"ok": true, "path": path, "format": ext, "size_bytes": bytes.len()}), None));
        }
        if path.is_some() {
            return Err("writing files is not available here; omit `path` to get the file as base64".into());
        }
        use base64::Engine as _;
        let data = base64::engine::general_purpose::STANDARD.encode(&bytes);
        Ok((json!({"format": ext, "file_name": name, "size_bytes": bytes.len(), "base64": data}), None))
    }

    fn open_file(&mut self, args: &Map<String, Value>) -> Outcome {
        let path = args
            .get("path")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|p| !p.is_empty())
            .ok_or("path is required")?;
        let p = std::path::Path::new(path);
        let meta = std::fs::metadata(p).map_err(|e| format!("cannot open {path}: {e}"))?;
        if !meta.is_file() {
            return Err(format!("{path} is not a file"));
        }
        if meta.len() > MAX_FILE_BYTES {
            return Err(format!("{path} is too large ({} MB)", meta.len() / (1024 * 1024)));
        }
        let bytes = std::fs::read(p).map_err(|e| format!("cannot read {path}: {e}"))?;
        let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| path.to_string());
        let before = self.design().clone();
        let (after, change, added) = if name.to_ascii_lowercase().ends_with(".kas") {
            let mut scratch = Engine::new();
            scratch.load_kas(&bytes).map_err(|e| format!("cannot open {name}: {}", error_text(&e)))?;
            (scratch.design().clone(), format!("Opened {name}"), Vec::new())
        } else {
            let mut scratch = Engine::with_design(before.clone());
            let ids = scratch
                .import_file(&name, &bytes)
                .map_err(|e| format!("cannot import {name}: {}", error_text(&e)))?;
            let n = ids.len();
            (
                scratch.design().clone(),
                format!("Imported {n} object{} from {name}", if n == 1 { "" } else { "s" }),
                ids,
            )
        };
        let cmds = diff_commands(&before, &after);
        self.commit(cmds, vec![change.clone()])?;
        let len = self.id_len();
        let added: Vec<String> = added.iter().map(|id| short_id(*id, len)).collect();
        Ok((
            json!({"ok": true, "message": change, "objects": self.design().objects.len(), "added": added}),
            None,
        ))
    }

    fn save_design(&mut self, args: &Map<String, Value>) -> Outcome {
        let path = args
            .get("path")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|p| !p.is_empty())
            .ok_or("path is required")?;
        if !path.to_ascii_lowercase().ends_with(".kas") {
            return Err("path must end with .kas (use export_design for machine files)".into());
        }
        let overwrite = args.get("overwrite").and_then(boolean).unwrap_or(false);
        let bytes = self.engine.save_kas().map_err(|e| format!("could not save: {}", error_text(&e)))?;
        write_file(path, &bytes, overwrite)?;
        Ok((json!({"ok": true, "path": path, "size_bytes": bytes.len()}), None))
    }
}
