//! Tool execution on an [`Engine`].
//!
//! Every tool validates its arguments first; problems come back as `Err(String)` (turned into
//! `Error::Invalid` by [`crate::call`]) and nothing is applied. A mutating tool applies
//! exactly one command with [`Engine::apply`] (one undo step) and records it in
//! [`Ctx::applied`] together with human-readable change lines.

use crate::ToolOptions;
use crate::defs::{check_args, definitions, files_enabled};
use crate::diff::diff_commands;
use crate::params::{
    PKind, apply_params, boolean, check_shape, coerce, connector_name, line_arg, new_stitch_kind, number,
    parse_hex_color, point_arg, stitch_kind_for, unlocks,
};
use crate::summary::{
    bounds_json, current_custom_fabric, fmt_num, group_chain, group_label, group_objects, groups_json,
    hoop_text, id_prefix_len, label, object_bounds, object_record, resolve_object, round1, short_id,
    stitch_name, truncate,
};
use kasnak_core::{
    Affine, Baseline, Command, Design, Error, FillParams, FontRef, GlyphStitch, GroupId, Object, ObjectId,
    Path, PathNode, Point, Rect, RunParams, SatinParams, Shape, StitchKind, SubPath, TextAlign, TextSpec,
    Thread, Underlay,
};
use kasnak_engine::{Engine, Format, RenderOptions, SvgImportOptions};
use serde_json::{Map, Value, json};

/// Thread chosen by `palette_index` / `color`: index, optional `SetPalette`, change line.
pub(crate) type ThreadChoice = (usize, Option<Command>, Option<String>);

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

/// One validation problem for the model; `hidden` (wave Z) = the user left it on purpose.
pub(crate) fn issue_json(w: &kasnak_engine::Warning, id_len: usize) -> Value {
    let mut v = json!({"severity": w.severity, "code": w.code, "message": w.message});
    if let Some(id) = w.object {
        v["object"] = json!(short_id(id, id_len));
    }
    if let Some(p) = w.position {
        v["position"] = json!([round1(p.x), round1(p.y)]);
    }
    if w.hidden {
        v["hidden"] = json!(true);
    }
    if let Some(id) = w.object {
        let id = short_id(id, id_len);
        let fix = match w.code.as_str() {
            "text_below_font_range" => Some(format!(
                "use Kasnak Small for this size: set_params ids [\"{id}\"] font \"{}\"",
                kasnak_core::SMALL_TEXT_FONT
            )),
            // The engine's message ends "Turn … to N°."
            "fills_same_direction" => w
                .message
                .rsplit_once(" to ")
                .and_then(|(_, a)| a.strip_suffix("°."))
                .map(|a| format!("turn the upper fill: set_params ids [\"{id}\"] angle_deg {a}")),
            _ => None,
        };
        if let Some(f) = fix {
            v["fix"] = json!(f);
        }
    }
    v
}

/// Undo label for one tool call: the single change line, or "<Tool> (n changes)".
pub(crate) fn step_label(tool: &str, changes: &[String]) -> String {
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
    pub(crate) engine: &'a mut Engine,
    pub(crate) selection: Vec<ObjectId>,
    pub(crate) options: ToolOptions,
    pub(crate) tool: String,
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

    pub(crate) fn design(&self) -> &Design {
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
        check_args(&self.tool, args, &self.options)?;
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
            "reduce_thread_stacks" => self.reduce_thread_stacks(args),
            "set_design_settings" => self.set_design_settings(args),
            "list_catalog" => self.list_catalog(args),
            "import_svg" => self.import_svg(args),
            "shape_objects" => self.shape_objects(args),
            "edit_groups" => self.edit_groups(args),
            "edit_guides" => self.edit_guides(args),
            "edit_palette" => self.edit_palette(args),
            "edit_colorways" => self.edit_colorways(args),
            "edit_hoopings" => self.edit_hoopings(args),
            "edit_roster" => self.edit_roster(args),
            "edit_links" => self.edit_links(args),
            "edit_styles" => self.edit_styles(args),
            "edit_motifs" => self.edit_motifs(args),
            "apply_command" => self.apply_raw_command(args),
            "new_design" => self.new_design(args),
            "undo" => self.undo(),
            "redo" => self.redo(),
            "run_validation" => self.run_validation(args),
            "get_stats" => self.get_stats(args),
            "export_design" => self.export_design(args),
            "review_design" => self.review_design(),
            "measure_stitching" => self.measure_stitching(args),
            "get_cuts" => self.get_cuts(),
            "simplify_design" => self.simplify_design(args),
            "make_swatches" => self.make_swatches(args),
            "hide_issue" => self.hide_issue(args, true),
            "unhide_issue" => self.hide_issue(args, false),
            "set_check_limits" => self.set_check_limits(args),
            "list_comments" => self.list_comments(args),
            "add_comment" => self.add_comment(args),
            "resolve_comment" => self.resolve_comment(args),
            "batch" => self.batch(args),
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
    pub(crate) fn commit(&mut self, cmds: Vec<Command>, changes: Vec<String>) -> Result<(), String> {
        let label = step_label(&self.tool, &changes);
        self.commit_labeled(cmds, changes, label)
    }

    /// [`Ctx::commit`] with an explicit undo label.
    pub(crate) fn commit_labeled(
        &mut self,
        cmds: Vec<Command>,
        changes: Vec<String>,
        label: String,
    ) -> Result<(), String> {
        // D-49: colorways and the needle map follow palette structure changes (as every app command).
        let cmds = crate::followers::with_palette_followers(self.design(), cmds);
        // D-59: copies edited on their own leave their link (the app's `withLinkFollowers`).
        let (cmds, unlinked) = crate::decor::with_link_followers(self.design(), cmds);
        let mut changes = changes;
        if unlinked > 0 {
            changes.push(format!(
                "{unlinked} linked cop{} edited on {} own unlinked (now independent objects)",
                if unlinked == 1 { "y" } else { "ies" },
                if unlinked == 1 { "its" } else { "their" }
            ));
        }
        self.apply_batch(cmds, changes, label)
    }

    /// [`Ctx::commit`] without palette followers: for differences of whole designs (open a
    /// `.kas`, new design, imports), which carry their own colorways and needle map.
    pub(crate) fn commit_exact(&mut self, cmds: Vec<Command>, changes: Vec<String>) -> Result<(), String> {
        let label = step_label(&self.tool, &changes);
        self.apply_batch(cmds, changes, label)
    }

    fn apply_batch(&mut self, cmds: Vec<Command>, changes: Vec<String>, label: String) -> Result<(), String> {
        if cmds.is_empty() {
            return Ok(());
        }
        let cmd = Command::Batch { commands: cmds, label: truncate(&label, 80) };
        self.engine.apply(cmd.clone()).map_err(|e| error_text(&e))?;
        self.applied = Some(cmd);
        self.changes.extend(changes);
        Ok(())
    }

    pub(crate) fn id_len(&self) -> usize {
        id_prefix_len(self.design())
    }

    pub(crate) fn sid(&self, id: ObjectId) -> String {
        short_id(id, self.id_len())
    }

    /// Object ids from `ids` (array or single value) or `id`; default = selection.
    /// Strings are ids / id prefixes / names; numbers are sewing positions (`n`, 1 = first);
    /// `"all"` = every object.
    pub(crate) fn ids_arg(&self, args: &Map<String, Value>) -> Result<Vec<ObjectId>, String> {
        let raw = args.get("ids").or_else(|| args.get("id")).or_else(|| args.get("object_ids"));
        self.ids_from(raw)
    }

    /// Like [`Ctx::ids_arg`], but `None` when no ids are given and nothing is selected.
    pub(crate) fn ids_or_none(&self, args: &Map<String, Value>) -> Result<Option<Vec<ObjectId>>, String> {
        let raw = args.get("ids").or_else(|| args.get("id")).or_else(|| args.get("object_ids"));
        let empty = match raw {
            None | Some(Value::Null) => true,
            Some(Value::Array(a)) => a.is_empty(),
            _ => false,
        };
        if empty && self.selection.is_empty() {
            return Ok(None);
        }
        self.ids_from(raw).map(Some)
    }

    /// Object ids from a JSON value (see [`Ctx::ids_arg`]).
    pub(crate) fn ids_from(&self, raw: Option<&Value>) -> Result<Vec<ObjectId>, String> {
        let items: Vec<Value> = match raw {
            None | Some(Value::Null) => Vec::new(),
            Some(Value::Array(a)) => a.clone(),
            Some(v @ (Value::String(_) | Value::Number(_))) => vec![v.clone()],
            Some(_) => return Err("ids must be a list of object ids".into()),
        };
        if items.iter().any(|v| {
            v.as_str()
                .is_some_and(|s| matches!(s.trim().to_ascii_lowercase().as_str(), "all" | "*" | "everything"))
        }) {
            return Ok(self.design().objects.iter().map(|o| o.id).collect());
        }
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

    pub(crate) fn object(&self, id: ObjectId) -> Result<Object, String> {
        self.design().object(id).cloned().ok_or_else(|| format!("no object {}", self.sid(id)))
    }

    pub(crate) fn editable(&self, id: ObjectId) -> Result<Object, String> {
        let o = self.object(id)?;
        if o.locked {
            return Err(format!(
                "{} is locked; ask the user to unlock it first (set_params locked: false unlocks it)",
                label(self.design(), &o)
            ));
        }
        Ok(o)
    }

    /// Thread index from `palette_index` / `color` (+ `name` in set_thread); may append a palette entry
    /// (returned as a `SetPalette` command, already reflected in the returned index).
    pub(crate) fn thread_arg(&self, args: &Map<String, Value>) -> Result<Option<ThreadChoice>, String> {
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
        // (In the tools that make objects, `name` is the object's.)
        let name = args
            .get("name")
            .filter(|_| self.tool == "set_thread")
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
        if let Some(same) = args.get("same").filter(|v| !v.is_null()) {
            return self.select_same(args, same);
        }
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
        let mut v =
            json!({"total": d.objects.len(), "offset": offset, "objects": objects, "selection": selection});
        if !d.groups.is_empty() {
            v["groups"] = json!(groups_json(d, len));
        }
        Ok((v, None))
    }

    /// SE-03 "select same": visible, unlocked objects with the same thread, stitch type or a
    /// similar size (width and height within 15 %, at least 0.5 mm) as the `like` objects.
    fn select_same(&mut self, args: &Map<String, Value>, same: &Value) -> Outcome {
        let kind = same.as_str().map(|s| s.trim().to_ascii_lowercase()).unwrap_or_default();
        let kind = match kind.as_str() {
            "thread" | "color" | "colour" => "thread",
            "stitch" | "stitch_type" | "type" => "stitch",
            "size" | "similar_size" => "size",
            _ => return Err("same must be thread, stitch or size".into()),
        };
        let refs = match args.get("like").filter(|v| !v.is_null()) {
            Some(v) => self.ids_from(Some(v))?,
            None => self.ids_arg(args)?,
        };
        let d = self.design();
        let kind_of = |o: &Object| if matches!(o.shape, Shape::Text(_)) { "text" } else { o.stitch.name() };
        let ref_objs: Vec<&Object> = refs.iter().filter_map(|id| d.object(*id)).collect();
        let boxes: Vec<Rect> = ref_objs.iter().map(|o| object_bounds(o)).filter(|b| !b.is_empty()).collect();
        let similar = |a: &Rect, b: &Rect| {
            let close = |x: f64, y: f64| (x - y).abs() <= (0.15 * x.max(y)).max(0.5);
            close(a.width(), b.width()) && close(a.height(), b.height())
        };
        let found: Vec<(usize, &Object)> = d
            .objects
            .iter()
            .enumerate()
            .filter(|(_, o)| o.visible && !o.locked)
            .filter(|(_, o)| match kind {
                "thread" => ref_objs.iter().any(|r| r.thread == o.thread),
                "stitch" => ref_objs.iter().any(|r| kind_of(r) == kind_of(o)),
                _ => {
                    refs.contains(&o.id) || {
                        let b = object_bounds(o);
                        !b.is_empty() && boxes.iter().any(|r| similar(r, &b))
                    }
                }
            })
            .collect();
        let len = self.id_len();
        let ids: Vec<String> = found.iter().map(|(_, o)| short_id(o.id, len)).collect();
        let objects: Vec<Value> = found.iter().take(300).map(|(i, o)| object_record(d, o, *i, len)).collect();
        Ok((
            json!({
                "same": kind, "count": ids.len(), "ids": ids, "objects": objects,
                "note": "pass these ids to other tools (the tools cannot change the user's selection)"
            }),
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
        v["locks"] = json!(o.locks);
        v["connector"] = json!(connector_name(o.connector));
        // What will be sewn: unset values follow the design (on from defaults v6, off for shading).
        let version = d.settings.defaults_version;
        v["remove_overlaps"] = json!(o.removes_overlaps(version));
        if matches!(o.stitch, StitchKind::Fill(_)) {
            v["skip_hidden_edge_run"] = json!(o.skips_hidden_edge_run(version));
        }
        if !o.angle_lines.is_empty() {
            // Design mm, like every other coordinate the tools show.
            let lines: Vec<Value> = o
                .angle_lines
                .iter()
                .map(|[a, b]| {
                    let (a, b) = (o.transform.apply(*a), o.transform.apply(*b));
                    json!([round1(a.x), round1(a.y), round1(b.x), round1(b.y)])
                })
                .collect();
            v["angle_lines"] = json!(lines);
        }
        let chain = group_chain(d, id);
        if !chain.is_empty() {
            v["groups"] = json!(chain.iter().map(|g| group_label(g)).collect::<Vec<_>>());
        }
        // Waves K4 / K5: guide, envelope, pins, effects, link and sewing unit.
        crate::summary::k45_record(d, &o, self.id_len(), &mut v);
        if matches!(o.stitch, StitchKind::Fill(_)) && !o.transform.is_identity() {
            v["note"] = json!(
                "fill radial_centre, guide_curves, stamps and split_lines in stitch are shape coordinates (before transform)"
            );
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

    fn reduce_thread_stacks(&mut self, args: &Map<String, Value>) -> Outcome {
        let ids = self.ids_or_none(args)?.unwrap_or_default();
        let stacks =
            |e: &mut Engine| e.thread_stacks().map_err(|e| format!("could not plan the design: {e}"));
        let summary = |s: &[kasnak_engine::ThreadStack]| {
            json!({"spots": s.len(), "area_mm2": round1(s.iter().fold(0.0, |a, s| a + s.area_mm2)),
                "most_layers": s.first().map_or(0.0, |s| s.most.round())})
        };
        let before = stacks(self.engine)?;
        if before.is_empty() {
            return Ok((json!({"changed": false, "message": "no spot is over 6 thread layers"}), None));
        }
        let cmds =
            self.engine.thread_stack_fix(&ids).map_err(|e| format!("could not reduce the stacks: {e}"))?;
        if cmds.is_empty() {
            let message = "nothing left to lighten there: what stays over 6 layers is stitching on stitching \
                (crossing columns, objects kept whole); move or thin those objects by hand";
            return Ok((json!({"changed": false, "before": summary(&before), "message": message}), None));
        }
        let n = cmds.len();
        let line = format!("Reduced thread stacks ({n} object{} changed)", if n == 1 { "" } else { "s" });
        self.commit_labeled(cmds, vec![line], "Reduce thread stacks".into())?;
        let after = stacks(self.engine)?;
        Ok((
            json!({"changed": true, "objects_changed": n, "before": summary(&before), "after": summary(&after)}),
            None,
        ))
    }

    fn run_validation(&mut self, args: &Map<String, Value>) -> Outcome {
        let warnings = self.engine.validate().map_err(|e| format!("validation failed: {e}"))?;
        let len = self.id_len();
        let list: Vec<Value> = warnings
            .iter()
            .take(50)
            .map(|w| {
                let mut v = issue_json(w, len);
                if let Some(p) = w.position
                    && w.object.is_none()
                {
                    // Objects whose box holds the spot, topmost (sewn last) first.
                    let near: Vec<String> = self
                        .design()
                        .objects
                        .iter()
                        .rev()
                        .filter(|o| o.visible && !o.guide && object_bounds(o).contains(p))
                        .take(3)
                        .map(|o| short_id(o.id, len))
                        .collect();
                    if !near.is_empty() {
                        v["near_objects"] = json!(near);
                    }
                }
                if w.code.starts_with("lace_") {
                    v["fix"] = json!("give the area the lace lattice (set_stitch_type type lattice) or overlap it with neighbouring stitching");
                }
                v
            })
            .collect();
        let hidden = warnings.iter().filter(|w| w.hidden).count();
        let mut v = json!({"count": warnings.len(), "hidden": hidden, "warnings": list});
        if args.get("fixes").and_then(boolean).unwrap_or(false) {
            let (steps, left) = self.fixes(&warnings)?;
            v["note"] = json!(if hidden == warnings.len() {
                "nothing to fix"
            } else if steps.is_empty() {
                "no usual fix helps here; change the objects by hand"
            } else {
                "tried on a copy, nothing is changed yet: look at the fixes and pass those you want as steps to batch"
            });
            v["fixes"] = json!(steps);
            v["left_after_fixes"] = left.iter().take(50).map(|w| issue_json(w, len)).collect();
        }
        Ok((v, None))
    }

    fn get_stats(&mut self, args: &Map<String, Value>) -> Outcome {
        let colorway = self.colorway_arg(args.get("colorway"), false)?;
        let s = self.engine.stats().map_err(|e| format!("could not compute statistics: {e}"))?;
        // CO-13: thread per palette slot (the same in every colorway, except the rare re-planned
        // case the engine handles); names in the colorway's threads.
        let usage = match colorway {
            None => s.thread_usage.clone(),
            Some(_) => self
                .engine
                .thread_usage_for(colorway, &kasnak_engine::UsageModel::default())
                .map_err(|e| format!("could not compute thread usage: {}", error_text(&e)))?,
        };
        let d = self.design();
        let palette = d.colorway_palette(colorway);
        let needles = &d.settings.needles;
        let rows: Vec<Value> = usage
            .iter()
            .filter_map(|u| {
                let t = palette.get(u.thread)?;
                let mut v = json!({
                    "palette_index": u.thread, "name": t.name, "color": t.color.to_hex(),
                    "stitches": u.stitches, "top_m": round1(u.top_m), "bobbin_m": round1(u.bobbin_m),
                });
                if let Some(c) = &t.code {
                    v["code"] = json!(format!("{} {c}", t.brand.clone().unwrap_or_default()).trim());
                }
                if let Some(n) = needles.get(u.thread).filter(|n| **n > 0) {
                    v["needle"] = json!(n);
                }
                Some(v)
            })
            .collect();
        let top: f64 = usage.iter().map(|u| u.top_m).sum();
        let bobbin: f64 = usage.iter().map(|u| u.bobbin_m).sum();
        let mut out = json!({
            "objects": s.object_count,
            "stitches": s.stitch_count,
            "jumps": s.jump_count,
            "trims": s.trim_count,
            "color_changes": s.color_changes,
            "stops": s.stops,
            "threads": s.thread_count,
            "distinct_threads": s.distinct_threads,
            "width_mm": round1(s.width_mm),
            "height_mm": round1(s.height_mm),
            "estimated_minutes": round1(s.estimated_seconds / 60.0),
            "thread_usage": rows,
            "thread_total_m": {"top": round1(top), "bobbin": round1(bobbin)},
        });
        if let Some(i) = colorway {
            out["colorway"] = json!(d.colorways[i].name);
        }
        // CV-21 shopping list: usage × pieces × (1 + waste), grouped by thread, whole cones.
        let wants_list =
            ["quantity", "cone_m", "waste"].iter().any(|k| args.get(*k).is_some_and(|v| !v.is_null()));
        if wants_list {
            let mut notes = Vec::new();
            let get = |k: &str, kind: PKind, default: f64, notes: &mut Vec<String>| -> Result<f64, String> {
                match args.get(k).filter(|v| !v.is_null()) {
                    None => Ok(default),
                    Some(v) => Ok(coerce(k, kind, v, notes)?.as_f64().unwrap_or(default)),
                }
            };
            let quantity = get("quantity", PKind::I(1, 1_000_000), 1.0, &mut notes)?;
            let cone = get("cone_m", PKind::F(50.0, 100_000.0), 1000.0, &mut notes)?;
            let waste = get("waste", PKind::Frac(0.0, 1.0), 0.1, &mut notes)?;
            let factor = quantity * (1.0 + waste);
            let mut lines: Vec<(Thread, Vec<usize>, f64)> = Vec::new();
            for u in &usage {
                let Some(t) = palette.get(u.thread) else { continue };
                match lines.iter_mut().find(|l| crate::followers::same_thread(&l.0, t)) {
                    Some(l) => {
                        l.1.push(u.thread);
                        l.2 += u.top_m * factor;
                    }
                    None => lines.push((t.clone(), vec![u.thread], u.top_m * factor)),
                }
            }
            let list: Vec<Value> = lines
                .iter()
                .map(|(t, slots, m)| {
                    json!({
                        "name": t.name, "color": t.color.to_hex(), "brand": t.brand, "code": t.code,
                        "palette_indexes": slots, "metres": round1(*m),
                        "cones": ((m / cone) - 1e-9).ceil().max(1.0) as u64,
                    })
                })
                .collect();
            out["shopping_list"] = json!({
                "quantity": quantity, "cone_m": cone, "waste": waste, "threads": list,
                "bobbin_m": round1(bobbin * factor), "top_m": round1(top * factor), "notes": notes,
            });
        }
        Ok((out, None))
    }

    fn render_preview(&mut self, args: &Map<String, Value>) -> Outcome {
        let size = args.get("size_px").and_then(number).unwrap_or(768.0).clamp(256.0, 1024.0) as u32;
        let colorway = self.colorway_arg(args.get("colorway"), false)?;
        if let Some(h) = args.get("hooping").filter(|v| !v.is_null()) {
            // HO-07: what one hooping sews, in hoop coordinates (its file, marks and basting).
            let n = self.design().hoopings.len();
            let k = number(h).filter(|k| *k >= 1.0 && k.fract() == 0.0 && (*k as usize) <= n).ok_or_else(
                || {
                    if n == 0 {
                        "the design has no hoopings".to_string()
                    } else {
                        format!("hooping must be 1–{n}")
                    }
                },
            )? as usize;
            let pattern = self.engine.hooping_pattern(k - 1).map_err(|e| error_text(&e))?;
            let options = RenderOptions { width_px: size, height_px: size, ..Default::default() };
            let png = kasnak_render::render_png(&pattern, &options)
                .map_err(|e| format!("could not render hooping {k}: {e}"))?;
            let v = json!({"image": "attached", "size_px": size, "hooping": k, "stitches": pattern.stitch_count(),
                "note": "hoop coordinates (origin = hoop centre)"});
            return Ok((v, Some(png)));
        }
        let options = RenderOptions { width_px: size, height_px: size, colorway, ..Default::default() };
        let png =
            self.engine.render_png(&options).map_err(|e| format!("could not render the design: {e}"))?;
        Ok((json!({"image": "attached", "size_px": size}), Some(png)))
    }

    // ----- editing tools ----------------------------------------------------------------

    fn set_stitch_type(&mut self, args: &Map<String, Value>) -> Outcome {
        let ids = self.ids_arg(args)?;
        let params = match args.get("params") {
            Some(Value::Object(m)) => Some(m.clone()),
            None | Some(Value::Null) => None,
            Some(_) => return Err("params must be an object".into()),
        };
        let from = args.get("from").or_else(|| args.get("copy_from")).or_else(|| args.get("like"));
        if let Some(src) = from.filter(|v| !v.is_null()) {
            return self.copy_stitch_settings(&ids, src, params.as_ref());
        }
        let type_name = args
            .get("type")
            .or_else(|| args.get("stitch"))
            .or_else(|| args.get("stitch_type"))
            .and_then(Value::as_str)
            .ok_or(
                "type is required (run, bean, backstitch, stem, blanket, alternating, handmade, satin, open_zigzag, \
                 fill, contour, applique, stipple, cross, open_fill, knockdown), or `from` to copy another object's \
                 stitch settings",
            )?;
        let mut cmds = Vec::new();
        let mut changes = Vec::new();
        let mut notes = Vec::new();
        let mut unchanged = Vec::new();
        let unlock = params.as_ref().is_some_and(unlocks);
        for id in &ids {
            let mut o = if unlock { self.object(*id)? } else { self.editable(*id)? };
            let lbl = label(self.design(), &o);
            let old_name = stitch_name(&o);
            let (kind, preset) = stitch_kind_for(type_name, &o.shape).map_err(|e| format!("{lbl}: {e}"))?;
            let same = kind.name() == o.stitch.name()
                && match (&kind, &o.stitch) {
                    (StitchKind::Run(a), StitchKind::Run(b)) => (a.repeats >= 3) == (b.repeats >= 3),
                    _ => true,
                };
            let mut diffs = Vec::new();
            if same {
                // Same stitch kind: keep its parameters, apply what the name implies (a run
                // style, open zigzag spacing, the knockdown grid …).
                let mut preset = preset;
                if matches!(o.stitch, StitchKind::Run(_)) && !preset.contains_key("style") {
                    preset.insert("style".into(), json!("plain"));
                }
                diffs = apply_params(&mut o, &preset, &mut notes).map_err(|e| format!("{lbl}: {e}"))?;
            } else {
                if let Shape::Text(t) = &mut o.shape {
                    t.glyph_stitch = match kind {
                        StitchKind::Satin(_) => GlyphStitch::Satin,
                        StitchKind::Fill(_) => GlyphStitch::Fill,
                        _ => GlyphStitch::Run,
                    };
                }
                o.stitch = kind;
            }
            if let Some(p) = &params {
                diffs.extend(apply_params(&mut o, p, &mut notes).map_err(|e| format!("{lbl}: {e}"))?);
            }
            crate::params_k45::resolve_refs(&mut o, self.design()).map_err(|e| format!("{lbl}: {e}"))?;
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

    /// SE-13 "paste stitch settings": the source's stitch type and parameters, underlay, lock
    /// stitches, overlap removal and connector. Objects whose shape cannot take the stitch type
    /// are skipped (text only takes the same stitch type), as in the UI.
    fn copy_stitch_settings(
        &mut self,
        ids: &[ObjectId],
        src: &Value,
        params: Option<&Map<String, Value>>,
    ) -> Outcome {
        let src_ref = match src {
            Value::String(s) => s.clone(),
            Value::Number(_) => {
                self.ids_from(Some(src))?.first().map(|id| id.to_string()).unwrap_or_default()
            }
            _ => return Err("from must be an object id".into()),
        };
        let src_id = resolve_object(self.design(), &src_ref)?;
        let source = self.object(src_id)?;
        if matches!(source.stitch, StitchKind::Manual | StitchKind::Imported) {
            return Err(format!(
                "{} has manual / imported stitches; there are no stitch settings to copy",
                label(self.design(), &source)
            ));
        }
        let src_label = label(self.design(), &source);
        let unlock = params.is_some_and(unlocks);
        let mut cmds = Vec::new();
        let mut changes = Vec::new();
        let mut skipped = Vec::new();
        let mut notes = Vec::new();
        for id in ids.iter().filter(|id| **id != src_id) {
            let mut o = if unlock { self.object(*id)? } else { self.editable(*id)? };
            let lbl = label(self.design(), &o);
            let accepts = match &o.shape {
                Shape::Text(_) => o.stitch.name() == source.stitch.name(),
                shape => check_shape(&source.stitch, shape).is_ok(),
            };
            if !accepts {
                skipped.push(format!(
                    "{lbl}: a {} cannot take {} settings",
                    crate::summary::shape_kind(&o),
                    source.stitch.name()
                ));
                continue;
            }
            let before = o.clone();
            o.stitch = source.stitch.clone();
            o.underlay = source.underlay.clone();
            o.locks = source.locks.clone();
            o.remove_overlaps = source.remove_overlaps;
            o.skip_hidden_edge_run = source.skip_hidden_edge_run;
            o.connector = source.connector;
            if let Some(p) = params {
                apply_params(&mut o, p, &mut notes).map_err(|e| format!("{lbl}: {e}"))?;
            }
            crate::params_k45::resolve_refs(&mut o, self.design()).map_err(|e| format!("{lbl}: {e}"))?;
            if o == before {
                continue;
            }
            changes.push(format!("{lbl}: stitch settings of {src_label} ({})", stitch_name(&o)));
            cmds.push(Command::UpdateObject { object: o });
        }
        if cmds.is_empty() {
            return Ok((
                json!({"ok": true, "changed": [], "skipped": skipped, "message": "nothing to change"}),
                None,
            ));
        }
        let n = cmds.len();
        let label = if n == 1 {
            changes[0].clone()
        } else {
            format!("Paste stitch settings of {src_label} ({n} objects)")
        };
        let changed = changes.clone();
        self.commit_labeled(cmds, changes, label)?;
        Ok((json!({"ok": true, "changed": changed, "skipped": skipped, "notes": notes}), None))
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
        // `locked: false` unlocks (SE-10 "unlock all"); otherwise locked objects are refused.
        let unlock = unlocks(&params);
        for id in &ids {
            let mut o = if unlock { self.object(*id)? } else { self.editable(*id)? };
            let lbl = label(self.design(), &o);
            let diffs = apply_params(&mut o, &params, &mut notes).map_err(|e| format!("{lbl}: {e}"))?;
            crate::params_k45::resolve_refs(&mut o, self.design()).map_err(|e| format!("{lbl}: {e}"))?;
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
        if let Some(m) = args.get("move").filter(|v| !v.is_null()) {
            return self.reorder_move(args, m);
        }
        let d = self.design();
        let current: Vec<ObjectId> = d.objects.iter().map(|o| o.id).collect();
        let mut click_order = false;
        let new_order: Vec<ObjectId> = if let Some(order) = args.get("order").filter(|v| !v.is_null()) {
            let list = order.as_array().ok_or("order must be a list of object ids")?;
            let mut ids = Vec::new();
            for v in list {
                let id = match v {
                    Value::String(s) => resolve_object(d, s)?,
                    Value::Number(_) => {
                        *self.ids_from(Some(v))?.first().ok_or("order must contain object ids")?
                    }
                    _ => return Err("order must contain object ids".into()),
                };
                if ids.contains(&id) {
                    return Err(format!("{v} appears twice in order"));
                }
                ids.push(id);
            }
            if ids.is_empty() {
                return Err("order is empty; list object ids in the order they should be sewn".into());
            }
            if ids.len() == current.len() {
                ids
            } else {
                // SQ-03 "sew in click order": the listed objects, in this order, start where
                // the earliest of them was; the others keep their order around them.
                click_order = true;
                let set: std::collections::HashSet<ObjectId> = ids.iter().copied().collect();
                let first = current.iter().position(|id| set.contains(id)).unwrap_or(0);
                let mut next: Vec<ObjectId> =
                    current[..first].iter().copied().filter(|id| !set.contains(id)).collect();
                next.extend(ids.iter().copied());
                next.extend(current[first..].iter().copied().filter(|id| !set.contains(id)));
                next
            }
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
        let change = format!(
            "{}: {}",
            if click_order { "Sew in the given order" } else { "Sewing order changed" },
            moved.join(", ")
        );
        let order: Vec<String> = new_order.iter().map(|id| short_id(*id, len)).collect();
        self.commit(vec![Command::Reorder { ids: new_order }], vec![change])?;
        Ok((json!({"ok": true, "order": order}), None))
    }

    /// SQ-02: move objects (or, with `blocks`, the colour blocks holding them) one step later /
    /// earlier, or to the start / end of the sewing order.
    fn reorder_move(&mut self, args: &Map<String, Value>, m: &Value) -> Outcome {
        let mv =
            m.as_str().map(|s| s.trim().to_ascii_lowercase().replace([' ', '-'], "_")).unwrap_or_default();
        let (mv, what) = match mv.as_str() {
            "forward" | "later" | "next" | "down" | "one_later" | "one_step_later" | "step_later" => {
                ("forward", "one step later")
            }
            "backward" | "back" | "earlier" | "previous" | "up" | "one_earlier" | "one_step_earlier"
            | "step_earlier" => ("backward", "one step earlier"),
            "start" | "first" | "beginning" | "to_start" => ("start", "first"),
            "end" | "last" | "to_end" => ("end", "last"),
            _ => {
                return Err(
                    "move must be forward (one step later), backward (one step earlier), start or end".into(),
                );
            }
        };
        let blocks = match args.get("blocks") {
            None | Some(Value::Null) => false,
            Some(v) => boolean(v).ok_or("blocks must be true or false")?,
        };
        let ids = self.ids_arg(args)?;
        let d = self.design();
        let current: Vec<ObjectId> = d.objects.iter().map(|o| o.id).collect();
        let sel: std::collections::HashSet<ObjectId> = ids.iter().copied().collect();
        let next: Vec<ObjectId> = if blocks {
            // Colour blocks: consecutive objects with the same thread (the sewing-order film).
            let mut groups: Vec<Vec<ObjectId>> = Vec::new();
            let mut last_thread = None;
            for o in &d.objects {
                if last_thread == Some(o.thread) {
                    if let Some(b) = groups.last_mut() {
                        b.push(o.id);
                    }
                } else {
                    groups.push(vec![o.id]);
                }
                last_thread = Some(o.thread);
            }
            move_items(groups, |b| b.iter().any(|id| sel.contains(id)), mv).concat()
        } else {
            move_items(current.clone(), |id| sel.contains(id), mv)
        };
        if next == current {
            return Ok((json!({"ok": true, "message": format!("already {what}")}), None));
        }
        let n = ids.len();
        let names: Vec<String> =
            ids.iter().filter_map(|id| d.object(*id)).take(4).map(|o| label(d, o)).collect();
        let change = if blocks {
            format!("Colour block of {} sewn {what}", names.join(", "))
        } else {
            format!("{} sewn {what}", names.join(", "))
        };
        let label_text = if blocks {
            format!("Move colour block {what}")
        } else {
            format!("Sew {n} object{} {what}", if n == 1 { "" } else { "s" })
        };
        let len = self.id_len();
        let order: Vec<String> = next.iter().map(|id| short_id(*id, len)).collect();
        self.commit_labeled(vec![Command::Reorder { ids: next }], vec![change], label_text)?;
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
        if let Some(m) = args.get("match").filter(|v| !v.is_null()) {
            return self.match_size(&ids, args, m);
        }
        let get = |k: &str| -> Result<Option<f64>, String> {
            match args.get(k) {
                None | Some(Value::Null) => Ok(None),
                Some(v) => number(v).map(Some).ok_or_else(|| format!("{k} must be a number")),
            }
        };
        let mut dx = get("dx")?.unwrap_or(0.0);
        let mut dy = get("dy")?.unwrap_or(0.0);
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
                mirror_text = Some("mirrored horizontally".to_string());
            }
            Some(m) if m == "vertical" || m == "y" => {
                sy = -sy;
                mirror_text = Some("mirrored vertically".to_string());
            }
            Some(m) => return Err(format!("mirror must be horizontal or vertical (got {m})")),
        }
        // AR-06: mirror across any line (design mm).
        let reflection = match args.get("mirror_line").filter(|v| !v.is_null()) {
            None => None,
            Some(v) => {
                let [a, b] = line_arg(v).ok_or("mirror_line must be [x1, y1, x2, y2] in mm")?;
                if a.dist(b) < 1e-6 {
                    return Err("mirror_line needs two different points".into());
                }
                mirror_text = Some(format!(
                    "mirrored across the line ({}, {})–({}, {})",
                    fmt_num(a.x),
                    fmt_num(a.y),
                    fmt_num(b.x),
                    fmt_num(b.y)
                ));
                Some(reflection_across(a, b))
            }
        };
        let pivot_point = match args.get("pivot_point").filter(|v| !v.is_null()) {
            None => None,
            Some(v) => Some(point_arg(v).ok_or("pivot_point must be [x, y] in mm")?),
        };
        let group = pivot_point.is_none()
            && matches!(args.get("pivot").and_then(Value::as_str), Some("group" | "selection" | "all"));
        let copies = match args.get("copies").filter(|v| !v.is_null()) {
            None => None,
            Some(v) => {
                let n = number(v).ok_or("copies must be a number (1–200)")?.round();
                if !(1.0..=200.0).contains(&n) {
                    return Err("copies must be 1–200".into());
                }
                Some(n as usize)
            }
        };
        let center = match args.get("center").or_else(|| args.get("centre")) {
            None | Some(Value::Null) => false,
            Some(v) => boolean(v).ok_or("center must be true or false")?,
        };
        if center && copies.is_some() {
            return Err("center cannot be combined with copies; centre the design in a second call".into());
        }
        let mut is_noop = dx == 0.0
            && dy == 0.0
            && sx == 1.0
            && sy == 1.0
            && rot.rem_euclid(360.0) == 0.0
            && reflection.is_none();
        let mut notes = Vec::new();
        if is_noop && copies.is_some() {
            // Like the app's Duplicate (Ctrl+D): copies land 3 mm right and down.
            (dx, dy) = (3.0, 3.0);
            is_noop = false;
            notes.push("no offset given: the copies are moved by (3, 3) mm like Duplicate".to_string());
        }
        if is_noop && !center {
            return Err(
                "nothing to do: give dx/dy, scale, rotate_deg, mirror, mirror_line, copies, match or center"
                    .into(),
            );
        }
        // Copies may be made of locked objects (they are not edited); a transform may not.
        let objects: Vec<Object> = if copies.is_some() {
            ids.iter().map(|id| self.object(*id)).collect::<Result<_, _>>()?
        } else {
            ids.iter().map(|id| self.editable(*id)).collect::<Result<_, _>>()?
        };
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
            what.push(m);
        }
        // The transform of each object (about its own centre, the group centre or a point).
        let mut transforms = Vec::with_capacity(objects.len());
        for o in &objects {
            let b = object_bounds(o);
            if b.is_empty() && !group && pivot_point.is_none() && !is_noop {
                return Err(format!("{} has no geometry to transform", label(self.design(), o)));
            }
            let c = pivot_point.unwrap_or(if group { group_center } else { b.center() });
            let mut t = Affine::translate(-c.x, -c.y)
                .then(&Affine::scale(sx, sy))
                .then(&Affine::rotate(rot.to_radians()))
                .then(&Affine::translate(c.x + dx, c.y + dy));
            if let Some(r) = &reflection {
                t = t.then(r);
            }
            transforms.push(t);
        }
        if let Some(n) = copies {
            return self.add_copies(objects, &transforms, n, &what, notes);
        }
        let mut moved: Vec<Object> = Vec::with_capacity(objects.len());
        for (mut o, t) in objects.into_iter().zip(&transforms) {
            if !is_noop {
                apply_transform(&mut o, t)?;
            }
            moved.push(o);
        }
        if center {
            // HO-04 "rotate to fit" ends by centring the design in the hoop.
            let c = moved.iter().fold(Rect::EMPTY, |r, o| r.union(&object_bounds(o))).center();
            if c.x.is_finite() && c.y.is_finite() && (c.x.abs() > 1e-6 || c.y.abs() > 1e-6) {
                let t = Affine::translate(-c.x, -c.y);
                for o in &mut moved {
                    apply_transform(o, &t)?;
                }
                what.push("centred in the hoop".to_string());
            }
        }
        if what.is_empty() {
            return Ok((json!({"ok": true, "message": "already centred in the hoop"}), None));
        }
        let mut cmds = Vec::new();
        let mut changes = Vec::new();
        for o in moved {
            changes.push(format!("{}: {}", label(self.design(), &o), what.join(", ")));
            cmds.push(Command::UpdateObject { object: o });
        }
        let changed = changes.clone();
        let label_text = if changes.len() == 1 {
            changes[0].clone()
        } else {
            let mut w = what.join(", ");
            if let Some(first) = w.get_mut(0..1) {
                first.make_ascii_uppercase();
            }
            format!("{w} ({} objects)", changes.len())
        };
        self.commit_labeled(cmds, changes, label_text)?;
        Ok((json!({"ok": true, "changed": changed, "notes": notes}), None))
    }

    /// SE-08 duplicate / step and repeat (and AR-06 mirrored copies): `n` copies, the k-th
    /// with the transform applied k times, sewn right after the originals; groups are copied.
    fn add_copies(
        &mut self,
        objects: Vec<Object>,
        transforms: &[Affine],
        n: usize,
        what: &[String],
        notes: Vec<String>,
    ) -> Outcome {
        let d = self.design();
        // Originals in sewing order (as the app copies them).
        let mut items: Vec<(usize, Object, Affine)> = objects
            .into_iter()
            .zip(transforms.iter().copied())
            .filter_map(|(o, t)| d.object_index(o.id).map(|i| (i, o, t)))
            .collect();
        items.sort_by_key(|p| p.0);
        let Some(last) = items.iter().map(|p| p.0).max() else { return Err("no objects to copy".into()) };
        let originals: Vec<ObjectId> = items.iter().map(|p| p.1.id).collect();
        let copied_groups = clipboard_groups(d, &originals);
        let mut groups = d.groups.clone();
        let count = items.len();
        let objs = if count == 1 { label(d, &items[0].1) } else { format!("{count} objects") };
        let mut at = last + 1;
        let mut cmds = Vec::new();
        let mut added: Vec<Vec<ObjectId>> = Vec::new();
        for k in 1..=n {
            let mut ids = Vec::with_capacity(items.len());
            for (_, o, t) in &items {
                let mut c = o.clone();
                c.id = ObjectId::new_v4();
                let mut tk = Affine::IDENTITY;
                for _ in 0..k {
                    tk = tk.then(t);
                }
                apply_transform(&mut c, &tk)?;
                ids.push(c.id);
                cmds.push(Command::AddObject { object: c, index: Some(at) });
                at += 1;
            }
            if !copied_groups.is_empty() {
                let map: std::collections::HashMap<ObjectId, ObjectId> =
                    originals.iter().copied().zip(ids.iter().copied()).collect();
                groups.extend(remap_groups(&copied_groups, &map));
                cmds.push(Command::SetGroups { groups: groups.clone() });
            }
            added.push(ids);
        }
        let how = if what.is_empty() { String::new() } else { format!(" (each {})", what.join(", ")) };
        let change = if n == 1 {
            format!("Duplicated {objs}{how}")
        } else {
            format!("Step and repeat: {n} copies of {objs}{how}")
        };
        self.commit(cmds, vec![change.clone()])?;
        let len = self.id_len();
        let added_ids: Vec<Vec<String>> =
            added.iter().map(|v| v.iter().map(|id| short_id(*id, len)).collect()).collect();
        Ok((json!({"ok": true, "changed": [change], "copies": added_ids, "notes": notes}), None))
    }

    /// AR-02 make same width / height / size: every unit (a group whose objects are all given
    /// counts as one) is scaled about its own centre to the box of the reference unit.
    fn match_size(&mut self, ids: &[ObjectId], args: &Map<String, Value>, m: &Value) -> Outcome {
        let which = match m.as_str().map(|s| s.trim().to_ascii_lowercase()).as_deref() {
            Some("width" | "same_width") => "width",
            Some("height" | "same_height") => "height",
            Some("size" | "same_size" | "both") => "size",
            _ => return Err("match must be width, height or size".into()),
        };
        let reference = match args.get("reference").filter(|v| !v.is_null()) {
            Some(v) => *self.ids_from(Some(v))?.first().ok_or("reference must be an object id")?,
            None => *ids.last().ok_or("give the objects to resize and a reference")?,
        };
        let d = self.design();
        // Units: the outermost group of an object when all its objects are given, else the object.
        let mut all: Vec<ObjectId> = ids.to_vec();
        if !all.contains(&reference) {
            all.push(reference);
        }
        let mut units: Vec<Vec<ObjectId>> = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for id in &all {
            if seen.contains(id) {
                continue;
            }
            let unit: Vec<ObjectId> = match group_chain(d, *id).last() {
                Some(top) => {
                    let members = group_objects(d, top.id);
                    if members.iter().all(|m| all.contains(m)) { members } else { vec![*id] }
                }
                None => vec![*id],
            };
            seen.extend(unit.iter().copied());
            units.push(unit);
        }
        if units.len() < 2 {
            return Err(
                "give at least two objects (or groups) to match; the last one is the reference".into()
            );
        }
        let bbox = |unit: &[ObjectId]| {
            unit.iter().filter_map(|id| d.object(*id)).fold(Rect::EMPTY, |r, o| r.union(&object_bounds(o)))
        };
        let ref_unit = units.iter().find(|u| u.contains(&reference)).cloned().unwrap_or_default();
        let rb = bbox(&ref_unit);
        if rb.is_empty() {
            return Err("the reference has no size".into());
        }
        let ref_label = d.object(reference).map(|o| label(d, o)).unwrap_or_default();
        let mut cmds = Vec::new();
        let mut changes = Vec::new();
        let mut skipped = Vec::new();
        for u in units.iter().filter(|u| **u != ref_unit) {
            let b = bbox(u);
            if b.is_empty() {
                continue;
            }
            let sx = if which != "height" && b.width() > 1e-6 && rb.width() > 1e-6 {
                rb.width() / b.width()
            } else {
                1.0
            };
            let sy = if which != "width" && b.height() > 1e-6 && rb.height() > 1e-6 {
                rb.height() / b.height()
            } else {
                1.0
            };
            if (sx - 1.0).abs() < 1e-9 && (sy - 1.0).abs() < 1e-9 {
                continue;
            }
            let c = b.center();
            let t =
                Affine::translate(-c.x, -c.y).then(&Affine::scale(sx, sy)).then(&Affine::translate(c.x, c.y));
            for id in u {
                let Some(o) = d.object(*id) else { continue };
                if o.locked {
                    skipped.push(format!("{} is locked", label(d, o)));
                    continue;
                }
                let mut o = o.clone();
                apply_transform(&mut o, &t)?;
                changes.push(format!(
                    "{}: scaled to {}% × {}% (same {which} as {ref_label})",
                    label(d, &o),
                    fmt_num(sx * 100.0),
                    fmt_num(sy * 100.0),
                ));
                cmds.push(Command::UpdateObject { object: o });
            }
        }
        if cmds.is_empty() {
            return Ok((
                json!({"ok": true, "message": format!("already the same {which}"), "skipped": skipped}),
                None,
            ));
        }
        let changed = changes.clone();
        self.commit_labeled(cmds, changes, format!("Make same {which}"))?;
        Ok((json!({"ok": true, "changed": changed, "skipped": skipped}), None))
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
                match coerce(
                    "glyph_stitch",
                    PKind::Enum(&["auto", "satin", "fill", "run", "outline"]),
                    v,
                    &mut notes,
                )?
                .as_str()
                {
                    Some("satin") => GlyphStitch::Satin,
                    Some("fill") => GlyphStitch::Fill,
                    Some("run") => GlyphStitch::Run,
                    Some("outline") => GlyphStitch::Outline,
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
            None => {
                let font = crate::lettering::font_for_new_text(self.engine, &text, height);
                if let Some(name) = kasnak_text::font_for_script(&text) {
                    notes.push(format!("font {name}: it has the characters of this text"));
                } else if font != FontRef::default() {
                    notes.push(format!(
                        "font {}: {} mm is below the default font's range and this font sews small letters clearly",
                        kasnak_core::SMALL_TEXT_FONT,
                        fmt_num(height)
                    ));
                }
                font
            }
            Some(name) => crate::lettering::font_by_name(name)?,
        };
        let angle_deg = match args.get("angle_deg").or_else(|| args.get("angle")) {
            None => None,
            Some(v) => coerce("angle_deg", PKind::OptAngle180, v, &mut notes)?.as_f64(),
        };
        let thread = self.thread_arg(args)?;
        // A font chosen for the writing of the text brings the line spacing its marks need (D-117).
        let chosen =
            args.get("font").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()).is_none();
        let line_spacing = match &font {
            FontRef::Builtin { name } if chosen => kasnak_text::script_line_spacing(name),
            _ => None,
        }
        .unwrap_or(TextSpec::default().line_spacing);
        let spec = TextSpec {
            text: text.clone(),
            font,
            height_mm: height,
            letter_spacing,
            line_spacing,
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
        // LT-02: the font's recommended size range.
        if let Some((lo, hi)) = crate::lettering::font_range(self.engine, &spec.font)
            && (height < lo - 1e-9 || height > hi + 1e-9)
        {
            notes.push(format!(
                "{} mm is outside this font's recommended range {}–{} mm; letters may sew poorly",
                fmt_num(height),
                fmt_num(lo),
                fmt_num(hi)
            ));
        }
        let mut o = Object::new(Shape::Text(spec), stitch, thread_index);
        o.transform = Affine::translate(x, y);
        // Text effects, envelope, placeholder … at creation (any keys of set_params).
        if let Some(p) = args.get("params").filter(|v| !v.is_null()) {
            let p = p.as_object().ok_or("params must be an object")?;
            apply_params(&mut o, p, &mut notes)?;
            crate::params_k45::resolve_refs(&mut o, self.design())?;
        }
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
                // IN-02: rounded corners (the radius is baked into the path, as in the app).
                let r = f("corner_radius", PKind::F(0.0, w.min(h) / 2.0), 0.0, &mut notes)?;
                if r > 1e-6 {
                    (rounded_rect(cx - w / 2.0, cy - h / 2.0, w, h, r), true, "Rectangle")
                } else {
                    (Path::rect(cx - w / 2.0, cy - h / 2.0, w, h), true, "Rectangle")
                }
            }
            "ellipse" | "circle" | "oval" => (Path::ellipse(cx, cy, w / 2.0, h / 2.0), true, "Ellipse"),
            "ring" | "satin_ring" => {
                // IN-03: a satin column whose rails are the outer and inner ellipse, 8 radial rungs.
                let band = f("band", PKind::F(0.3, (w.min(h) / 2.0 - 0.2).max(0.3)), 4.0, &mut notes)?;
                return self.add_ring(args, cx, cy, w / 2.0, h / 2.0, band, rot, notes);
            }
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
                return Err(format!(
                    "unknown shape '{other}'. Use rect, ellipse, ring, polygon, star or line"
                ));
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
            crate::params_k45::resolve_refs(&mut o, self.design())?;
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

    /// IN-03 ring: a satin column with the outer and inner ellipse as closed rails (same start
    /// and direction) and 8 radial rungs, like the app's ring tool.
    #[allow(clippy::too_many_arguments)]
    fn add_ring(
        &mut self,
        args: &Map<String, Value>,
        cx: f64,
        cy: f64,
        rx: f64,
        ry: f64,
        band: f64,
        rot: f64,
        mut notes: Vec<String>,
    ) -> Outcome {
        if let Some(s) = args.get("stitch").and_then(Value::as_str)
            && !s.trim().eq_ignore_ascii_case("satin")
        {
            return Err(
                "a ring is a satin column; use stitch satin (or an ellipse for other stitches)".into()
            );
        }
        let w = band.min(rx.min(ry) - 0.2).max(0.3);
        let (irx, iry) = (rx - w, ry - w);
        let rotate = Affine::rotate_about(rot.to_radians(), Point::new(cx, cy));
        let rail_a = Path::ellipse(cx, cy, rx, ry).transform(&rotate);
        let rail_b = Path::ellipse(cx, cy, irx, iry).transform(&rotate);
        let rungs: Vec<[Point; 2]> = (0..8)
            .map(|i| {
                let a = i as f64 / 8.0 * std::f64::consts::TAU;
                [
                    rotate.apply(Point::new(cx + rx * a.cos(), cy + ry * a.sin())),
                    rotate.apply(Point::new(cx + irx * a.cos(), cy + iry * a.sin())),
                ]
            })
            .collect();
        let shape = Shape::Column { rail_a, rail_b, rungs };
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
        let mut o = Object::new(shape, StitchKind::Satin(SatinParams::default()), thread_index);
        if let Some(p) = args.get("params").filter(|v| !v.is_null()) {
            let p = p.as_object().ok_or("params must be an object")?;
            apply_params(&mut o, p, &mut notes)?;
            crate::params_k45::resolve_refs(&mut o, self.design())?;
        }
        o.name = args
            .get("name")
            .and_then(Value::as_str)
            .map(|n| truncate(n.trim(), 60))
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| "Ring".to_string());
        let id = o.id;
        changes.push(format!(
            "Added ring '{}' ({} × {} mm, band {} mm, satin) at ({}, {})",
            o.name,
            fmt_num(2.0 * rx),
            fmt_num(2.0 * ry),
            fmt_num(w),
            fmt_num(cx),
            fmt_num(cy)
        ));
        cmds.push(Command::AddObject { object: o, index: None });
        self.commit(cmds, changes)?;
        Ok((json!({"ok": true, "id": self.sid(id), "notes": notes}), None))
    }
}

// ----- geometry and arrangement helpers -------------------------------------------------------

/// Compose `t` onto the object's transform (entry / exit points move along).
pub(crate) fn apply_transform(o: &mut Object, t: &Affine) -> Result<(), String> {
    let next = o.transform.then(t);
    if next.0.iter().any(|x| !x.is_finite()) || next.determinant().abs() < 1e-9 {
        return Err("the transform would make the object degenerate".into());
    }
    o.transform = next;
    if let Some(p) = o.entry.as_mut() {
        *p = t.apply(*p);
    }
    if let Some(p) = o.exit.as_mut() {
        *p = t.apply(*p);
    }
    Ok(())
}

/// Reflection across the line through `a` and `b`.
fn reflection_across(a: Point, b: Point) -> Affine {
    let angle = (b.y - a.y).atan2(b.x - a.x);
    let (s2, c2) = (2.0 * angle).sin_cos();
    Affine::translate(-a.x, -a.y)
        .then(&Affine([c2, s2, s2, -c2, 0.0, 0.0]))
        .then(&Affine::translate(a.x, a.y))
}

/// Rectangle with rounded corners of radius `r` (clockwise, like `Path::rect`), as the app
/// builds it (`roundedRectPath`).
fn rounded_rect(x: f64, y: f64, w: f64, h: f64, r: f64) -> Path {
    const K: f64 = 0.552_284_749_830_793_4;
    let (x0, y0, x1, y1) = (x, y, x + w, y + h);
    let r = r.min(w.min(h) / 2.0);
    let node = |p: Point, h_in: Option<Point>, h_out: Option<Point>| PathNode {
        p,
        h_in,
        h_out,
        kind: kasnak_core::NodeKind::Smooth,
    };
    let nodes = vec![
        node(Point::new(x0 + r, y0), Some(Point::new(x0 + r - K * r, y0)), None),
        node(Point::new(x1 - r, y0), None, Some(Point::new(x1 - r + K * r, y0))),
        node(Point::new(x1, y0 + r), Some(Point::new(x1, y0 + r - K * r)), None),
        node(Point::new(x1, y1 - r), None, Some(Point::new(x1, y1 - r + K * r))),
        node(Point::new(x1 - r, y1), Some(Point::new(x1 - r + K * r, y1)), None),
        node(Point::new(x0 + r, y1), None, Some(Point::new(x0 + r - K * r, y1))),
        node(Point::new(x0, y1 - r), Some(Point::new(x0, y1 - r + K * r)), None),
        node(Point::new(x0, y0 + r), None, Some(Point::new(x0, y0 + r - K * r))),
    ];
    Path { subpaths: vec![SubPath { nodes, closed: true }] }
}

/// New order after moving the selected items one step later / earlier or to the start / end
/// (SQ-02; `items` are objects or colour blocks).
fn move_items<T>(mut items: Vec<T>, selected: impl Fn(&T) -> bool, mv: &str) -> Vec<T> {
    match mv {
        "forward" => {
            for i in (0..items.len().saturating_sub(1)).rev() {
                if selected(&items[i]) && !selected(&items[i + 1]) {
                    items.swap(i, i + 1);
                }
            }
            items
        }
        "backward" => {
            for i in 1..items.len() {
                if selected(&items[i]) && !selected(&items[i - 1]) {
                    items.swap(i, i - 1);
                }
            }
            items
        }
        "start" => {
            let (a, b): (Vec<T>, Vec<T>) = items.into_iter().partition(|t| selected(t));
            a.into_iter().chain(b).collect()
        }
        _ => {
            let (a, b): (Vec<T>, Vec<T>) = items.into_iter().partition(|t| selected(t));
            b.into_iter().chain(a).collect()
        }
    }
}

/// The groups holding `ids` (and their ancestors), members restricted to `ids`, parents that
/// were not copied dropped — the app's `clipboardGroups`.
pub(crate) fn clipboard_groups(d: &Design, ids: &[ObjectId]) -> Vec<kasnak_core::Group> {
    if d.groups.is_empty() {
        return Vec::new();
    }
    let keep: std::collections::HashSet<GroupId> =
        ids.iter().flat_map(|id| group_chain(d, *id).into_iter().map(|g| g.id)).collect();
    d.groups
        .iter()
        .filter(|g| keep.contains(&g.id))
        .map(|g| kasnak_core::Group {
            members: g.members.iter().copied().filter(|m| ids.contains(m)).collect(),
            parent: g.parent.filter(|p| keep.contains(p)),
            ..g.clone()
        })
        .collect()
}

/// `groups` with new group ids and members mapped through `map` (old object id → new id).
pub(crate) fn remap_groups(
    groups: &[kasnak_core::Group],
    map: &std::collections::HashMap<ObjectId, ObjectId>,
) -> Vec<kasnak_core::Group> {
    let gid: std::collections::HashMap<GroupId, GroupId> =
        groups.iter().map(|g| (g.id, GroupId::new_v4())).collect();
    let out: Vec<kasnak_core::Group> = groups
        .iter()
        .map(|g| kasnak_core::Group {
            id: gid[&g.id],
            parent: g.parent.and_then(|p| gid.get(&p).copied()),
            members: g.members.iter().filter_map(|m| map.get(m).copied()).collect(),
            ..g.clone()
        })
        .collect();
    let parents: std::collections::HashSet<GroupId> = out.iter().filter_map(|g| g.parent).collect();
    out.into_iter().filter(|g| !g.members.is_empty() || parents.contains(&g.id)).collect()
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
    if before.groups != after.groups {
        parts.push("groups changed".into());
    }
    if before.guides != after.guides {
        parts.push("guides changed".into());
    }
    if before.colorways != after.colorways {
        parts.push("colorways changed".into());
    }
    for (changed, what) in [
        (before.hoopings != after.hoopings, "hoopings"),
        (before.roster != after.roster, "roster"),
        (before.links != after.links, "linked copies"),
        (before.branches != after.branches, "branching"),
        (before.styles != after.styles, "styles"),
        (before.motifs != after.motifs, "motifs"),
    ] {
        if changed {
            parts.push(format!("{what} changed"));
        }
    }
    parts.join(", ")
}

/// Copy the members of object `extra` into object `v`.
fn merge_json(v: &mut Value, extra: Value) {
    if let (Value::Object(a), Value::Object(b)) = (v, extra) {
        a.extend(b);
    }
}

/// Number of pages of a PDF (`/Type /Page` objects, not the `/Pages` tree), at least 1.
fn pdf_pages(bytes: &[u8]) -> usize {
    let mut n = 0;
    for pat in [&b"/Type /Page"[..], &b"/Type/Page"[..]] {
        let mut i = 0;
        while i + pat.len() <= bytes.len() {
            if &bytes[i..i + pat.len()] == pat && bytes.get(i + pat.len()) != Some(&b's') {
                n += 1;
            }
            i += 1;
        }
    }
    n.max(1)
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

/// Most bytes of files returned as base64 in one call (several files: roster, hoopings).
const MAX_BASE64_FILES: usize = 8 * 1024 * 1024;

impl Ctx<'_> {
    /// Several machine files: one per roster row (`roster: per_name`), the roster in one file
    /// with a stop between names (`roster: combined`), or one file per hooping (`hoopings`).
    /// With file access, `path` is a folder they are written into; else base64 (capped).
    fn export_files(
        &mut self,
        args: &Map<String, Value>,
        wanted: &str,
        colorway: Option<usize>,
        roster: Option<&str>,
        hoopings: bool,
    ) -> Outcome {
        let format = Format::from_extension(wanted).filter(|f| f.can_write()).ok_or_else(|| {
            format!("roster / hooping exports need a machine format (dst, pes, jef, exp, vp3), not {wanted}")
        })?;
        let files = if hoopings {
            if roster.is_some() {
                return Err("give roster or hoopings, not both".into());
            }
            if self.design().hoopings.is_empty() {
                return Err("the design has no hoopings (edit_hoopings auto makes them)".into());
            }
            self.engine
                .export_hoopings(format, &kasnak_engine::ExportOptions { colorway })
                .map_err(|e| format!("could not export the hoopings: {}", error_text(&e)))?
        } else {
            let combined = match roster.unwrap_or("per_name") {
                "per_name" | "each" | "files" | "separate" | "true" => false,
                "combined" | "one_file" | "single" => true,
                other => return Err(format!("roster must be per_name or combined (got {other})")),
            };
            self.engine
                .export_roster(format, combined, colorway)
                .map_err(|e| format!("could not export the roster: {}", error_text(&e)))?
        };
        let kind = if hoopings { "hoopings" } else { "roster" };
        let path = args.get("path").and_then(Value::as_str).map(str::trim).filter(|p| !p.is_empty());
        if let (Some(dir), true) = (path, files_enabled(&self.options)) {
            let overwrite = args.get("overwrite").and_then(boolean).unwrap_or(false);
            let folder = std::path::Path::new(dir);
            if folder.exists() && !folder.is_dir() {
                return Err(format!("{dir} is a file; give a folder for the {} files", files.len()));
            }
            std::fs::create_dir_all(folder).map_err(|e| format!("could not create {dir}: {e}"))?;
            let mut written = Vec::new();
            for f in &files {
                let p = folder.join(&f.name);
                write_file(&p.to_string_lossy(), &f.bytes, overwrite)?;
                written.push(json!({"name": f.name, "size_bytes": f.bytes.len()}));
            }
            return Ok((json!({"ok": true, "kind": kind, "folder": dir, "files": written}), None));
        }
        if path.is_some() {
            return Err("writing files is not available here; omit `path` to get the files as base64".into());
        }
        use base64::Engine as _;
        let mut total = 0;
        let mut list = Vec::new();
        let mut left_out = 0;
        for f in &files {
            total += f.bytes.len();
            if total > MAX_BASE64_FILES {
                left_out += 1;
                list.push(json!({"name": f.name, "size_bytes": f.bytes.len()}));
                continue;
            }
            let data = base64::engine::general_purpose::STANDARD.encode(&f.bytes);
            list.push(json!({"name": f.name, "size_bytes": f.bytes.len(), "base64": data}));
        }
        let mut v = json!({"kind": kind, "format": format.extension(), "count": files.len(), "files": list});
        if left_out > 0 {
            v["note"] =
                json!(format!("{left_out} file(s) too large to return here; export them from the app"));
        }
        Ok((v, None))
    }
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

    fn list_catalog(&mut self, args: &Map<String, Value>) -> Outcome {
        let kind = args
            .get("kind")
            .and_then(Value::as_str)
            .map(|s| s.trim().to_ascii_lowercase())
            .unwrap_or_default();
        let settings = self.design().settings.clone();
        let machine_json = |m: &kasnak_core::MachineProfile, custom: bool| {
            let mut v = json!({
                "id": m.id,
                "name": format!("{} {}", m.brand, m.model).trim().to_string(),
                "brand": m.brand,
                "model": m.model,
                "formats": m.formats,
                "needles": m.needles,
                "trimmer": m.trimmer,
                "hoops": m.hoops.iter().map(|h| {
                    let mut x = json!({"id": h.id, "name": h.name, "width_mm": h.width, "height_mm": h.height});
                    // MA-01: comes with the machine / sold separately / older size kept for old designs.
                    if let Some(i) = h.included {
                        x["included"] = json!(i);
                    }
                    if h.legacy {
                        x["legacy"] = json!(true);
                    }
                    x
                }).collect::<Vec<_>>(),
            });
            // MA-01: the optional facts of the built-in list.
            for (k, x) in
                [("class", json!(m.class)), ("heads", json!(m.heads)), ("speed_spm", json!(m.speed))]
            {
                if !x.is_null() {
                    v[k] = x;
                }
            }
            if m.cap {
                v["cap"] = json!(true);
            }
            if m.unverified {
                v["unverified"] = json!(true);
            }
            if !m.notes.is_empty() {
                v["notes"] = json!(m.notes);
            }
            if custom {
                v["custom"] = json!(true);
                v["max_stitch"] = json!(m.max_stitch);
                v["min_stitch"] = json!(m.min_stitch);
                v["trim_threshold"] = json!(m.trim_threshold);
            }
            v
        };
        let v = match kind.as_str() {
            "machines" | "machine" => {
                // MA-01: hundreds of built-in machines. With brand / search / class: the matching
                // models (at most MAX_MODELS); without: the generic profiles, the current machine
                // and the brands with their number of models.
                const MAX_MODELS: usize = 40;
                let arg = |k: &str| {
                    args.get(k)
                        .and_then(Value::as_str)
                        .map(|s| s.trim().to_lowercase())
                        .filter(|s| !s.is_empty())
                };
                let (brand, search, class) = (arg("brand"), arg("search"), arg("class"));
                let filtered = brand.is_some() || search.is_some() || class.is_some();
                let all = Engine::machines();
                let found: Vec<&kasnak_core::MachineProfile> = all
                    .iter()
                    .filter(|m| {
                        if !filtered {
                            return m.brand == "Generic" || m.id == settings.machine;
                        }
                        let text = format!("{} {} {}", m.brand, m.model, m.id).to_lowercase();
                        brand.as_ref().is_none_or(|b| m.brand.to_lowercase() == *b)
                            && class.as_ref().is_none_or(|c| m.class.as_deref() == Some(c.as_str()))
                            && search.as_ref().is_none_or(|q| q.split_whitespace().all(|w| text.contains(w)))
                    })
                    .collect();
                let mut list: Vec<Value> =
                    found.iter().take(MAX_MODELS).map(|m| machine_json(m, false)).collect();
                if let Some(m) = &settings.custom_machine {
                    // OU-03: the design's own machine profile.
                    list.push(machine_json(m, true));
                }
                let mut current = json!({"machine": settings.machine, "hoop": settings.hoop});
                if let Some(h) = &settings.custom_hoop {
                    // D-44: the design's own hoop, usable on any machine.
                    current["custom_hoop"] = json!({
                        "id": h.id, "name": h.name, "width_mm": h.width, "height_mm": h.height,
                        "shape": h.shape, "selected": settings.hoop.as_ref() == Some(&h.id),
                        "text": hoop_text(h),
                    });
                }
                let mut out = json!({"machines": list, "current": current});
                if found.len() > MAX_MODELS {
                    out["more"] = json!(format!(
                        "{} more models match; narrow with brand, search or class",
                        found.len() - MAX_MODELS
                    ));
                }
                if !filtered {
                    let mut brands: std::collections::BTreeMap<
                        &str,
                        (usize, std::collections::BTreeSet<&str>),
                    > = Default::default();
                    for m in all.iter().filter(|m| m.brand != "Generic") {
                        let b = brands.entry(m.brand.as_str()).or_default();
                        b.0 += 1;
                        b.1.extend(m.class.as_deref());
                    }
                    out["brands"] = brands
                        .into_iter()
                        .map(|(b, (n, c))| json!({"brand": b, "models": n, "classes": c}))
                        .collect();
                    out["hint"] = json!(
                        "pass brand, search (words of the brand / model) or class (home, home-multi, commercial, industrial) to list models with their hoops"
                    );
                }
                out
            }
            "fabrics" | "fabric" => {
                let mut list: Vec<Value> = Engine::fabrics()
                    .iter()
                    .map(|f| json!({"id": f.id, "name": f.name, "notes": f.notes}))
                    .collect();
                if let Some(f) = &settings.custom_fabric {
                    list.push(json!({
                        "id": f.id, "name": f.name, "notes": f.notes, "custom": true,
                        "spacing_factor": f.spacing_factor, "pull_comp_add": f.pull_comp_add, "underlay": f.underlay,
                    }));
                }
                let current_name = current_custom_fabric(&settings).map(|f| f.name.clone());
                json!({"fabrics": list, "current": settings.fabric, "current_custom": current_name})
            }
            "fonts" | "font"
                if args.get("font").and_then(Value::as_str).is_some_and(|s| !s.trim().is_empty()) =>
            {
                let name = args.get("font").and_then(Value::as_str).unwrap_or_default();
                crate::lettering::font_info_json(self.engine, name)?
            }
            "motifs" | "motif" | "patterns" | "fill_patterns" => crate::decor::motif_catalog(self.design()),
            "styles" | "style" => crate::decor::style_catalog(self.design()),
            "envelopes" | "envelope" => json!({
                "envelopes": crate::params_k45::envelope_presets().iter().map(|e| e.0).collect::<Vec<_>>(),
                "usage": "set_params envelope: <preset> (null removes it); custom curves: {top: 4 points, bottom: 4 points} as 0–1 fractions of the box",
            }),
            "fonts" | "font" => {
                let fonts = Engine::fonts();
                let total = fonts.system.len();
                let system: Vec<&String> = fonts.system.iter().take(400).collect();
                json!({"builtin": fonts.builtin, "system": system, "system_total": total,
                    "note": "built-in fonts work everywhere; system fonts only on this computer. Size range, characters and licence of one font: list_catalog fonts with font"})
            }
            "thread_charts" | "thread_chart" | "threads" | "charts" => {
                // Built-in charts and the user's charts of this session (CO-05, D-51).
                let user: Vec<String> = self.engine.user_charts().iter().map(|c| c.id.clone()).collect();
                match args.get("chart").and_then(Value::as_str).filter(|s| !s.trim().is_empty()) {
                    Some(c) => {
                        let chart =
                            self.engine.thread_chart(c.trim()).ok_or_else(|| self.unknown_chart(c))?;
                        let threads: Vec<Value> = chart
                            .threads
                            .iter()
                            .take(1000)
                            .map(|t| json!({"name": t.name, "code": t.code, "color": t.color.to_hex()}))
                            .collect();
                        json!({"id": chart.id, "name": chart.name, "total": chart.threads.len(), "threads": threads})
                    }
                    None => {
                        let list: Vec<Value> = self
                            .engine
                            .all_thread_charts()
                            .iter()
                            .map(|c| {
                                let mut v = json!({"id": c.id, "name": c.name, "threads": c.threads.len()});
                                if user.contains(&c.id) {
                                    v["user"] = json!(true);
                                }
                                v
                            })
                            .collect();
                        json!({"thread_charts": list, "current": settings.thread_chart})
                    }
                }
            }
            "conversion" | "convert" | "conversion_table" => self.conversion_table(args)?,
            "formats" | "format" => {
                let mut list: Vec<Value> = Format::ALL
                    .iter()
                    .map(|f| json!({"id": f.extension(), "name": f.display_name(), "read": f.can_read(), "write": f.can_write()}))
                    .collect();
                list.push(json!({"id": "kas", "name": "Kasnak design (.kas)", "read": true, "write": true}));
                list.push(json!({"id": "svg", "name": "SVG (outlines / stitch lines / appliqué pieces)", "read": true, "write": true}));
                list.push(json!({"id": "dxf", "name": "DXF R12 (outlines / stitch lines / appliqué pieces)", "read": true, "write": true}));
                list.push(json!({"id": "pdf", "name": "PDF report (worksheet / approval / placement); PDF / AI artwork import", "read": true, "write": true}));
                json!({"formats": list})
            }
            _ => {
                return Err(
                    "kind must be one of: machines, fabrics, fonts, thread_charts, conversion, formats, motifs, styles, envelopes"
                        .into(),
                );
            }
        };
        Ok((v, None))
    }

    /// CO-06 conversion table: `from` a chart id or "design" (the used threads, in `colorway`
    /// when given) `to` a chart: nearest thread by CIEDE2000 and a quality word.
    fn conversion_table(&mut self, args: &Map<String, Value>) -> Result<Value, String> {
        let to_id = args
            .get("to")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or("to is required (a thread chart id)")?;
        let to = self.engine.thread_chart(to_id).ok_or_else(|| self.unknown_chart(to_id))?;
        let quality = |d: Option<f64>| match d {
            Some(d) if d < 1.0 => "exact",
            Some(d) if d < 3.0 => "close",
            Some(d) if d < 6.0 => "fair",
            Some(_) => "poor",
            None => "none",
        };
        let thread =
            |t: &Thread| json!({"name": t.name, "code": t.code, "brand": t.brand, "color": t.color.to_hex()});
        let from = args
            .get("from")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("design");
        let (from_name, rows): (String, Vec<Value>) = if from.eq_ignore_ascii_case("design") {
            let colorway = self.colorway_arg(args.get("colorway"), false)?;
            let d = self.design();
            let view = d.colorway_palette(colorway);
            let rows = crate::production::used_slots(d)
                .into_iter()
                .map(|slot| {
                    let hit = kasnak_threads::nearest_thread_with_distance(view[slot].color, &to.threads);
                    json!({
                        "palette_index": slot, "from": thread(&view[slot]),
                        "to": hit.map(|(k, _)| thread(&to.threads[k])),
                        "delta_e": hit.map(|(_, de)| round1(de)), "quality": quality(hit.map(|h| h.1)),
                    })
                })
                .collect();
            ("the design's threads".to_string(), rows)
        } else {
            let from_chart = self.engine.thread_chart(from).ok_or_else(|| self.unknown_chart(from))?;
            let rows = self
                .engine
                .conversion_table(&from_chart.id, &to.id)
                .map_err(|e| error_text(&e))?
                .iter()
                .take(1000)
                .map(|r| {
                    json!({
                        "from": thread(&r.from), "to": r.to.as_ref().map(thread),
                        "delta_e": r.delta_e.map(round1), "quality": quality(r.delta_e),
                    })
                })
                .collect();
            (from_chart.name.clone(), rows)
        };
        Ok(json!({
            "from": from_name, "to": to.name, "rows": rows,
            "hint": "edit_palette op convert replaces the threads; edit_colorways op add with chart makes a colorway",
        }))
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
        self.commit_exact(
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
        self.commit_exact(
            cmds,
            vec![format!("New design (removed {n} object{})", if n == 1 { "" } else { "s" })],
        )?;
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
            .ok_or("format is required: dst, pes, jef, exp, vp3, kas, svg, dxf or pdf")?;
        let colorway = self.colorway_arg(args.get("colorway"), false)?;
        let roster = args
            .get("roster")
            .and_then(Value::as_str)
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| !s.is_empty() && s != "none");
        let hoopings = args.get("hoopings").and_then(boolean).unwrap_or(false);
        if roster.is_some() || hoopings {
            return self.export_files(args, &wanted, colorway, roster.as_deref(), hoopings);
        }
        let mut info = json!({});
        let (bytes, ext) = match wanted.as_str() {
            "kas" => {
                (self.engine.save_kas().map_err(|e| format!("could not save: {}", error_text(&e)))?, "kas")
            }
            "svg" | "dxf" => {
                // OU-11 / AP-05: outlines, stitch lines or appliqué cut pieces, true size.
                let content = match args
                    .get("content")
                    .and_then(Value::as_str)
                    .map(|s| s.trim().to_ascii_lowercase())
                    .as_deref()
                {
                    None | Some("outlines" | "outline") => kasnak_engine::VectorContent::Outlines,
                    Some("stitches" | "stitch_lines") => kasnak_engine::VectorContent::Stitches,
                    Some("applique_pieces" | "applique" | "cut_pieces" | "cut_files") => {
                        kasnak_engine::VectorContent::AppliquePieces
                    }
                    Some(other) => {
                        return Err(format!(
                            "content must be outlines, stitches or applique_pieces (got {other})"
                        ));
                    }
                };
                let mirror = match args.get("mirror") {
                    None | Some(Value::Null) => false,
                    Some(v) => boolean(v).ok_or("mirror must be true or false")?,
                };
                let options = kasnak_engine::VectorExportOptions {
                    format: if wanted == "svg" {
                        kasnak_engine::VectorFormat::Svg
                    } else {
                        kasnak_engine::VectorFormat::Dxf
                    },
                    content,
                    mirror,
                    colorway,
                };
                info = json!({"content": options.content, "mirror": mirror});
                let bytes = self
                    .engine
                    .export_vector(&options)
                    .map_err(|e| format!("could not export: {}", error_text(&e)))?;
                (bytes, if wanted == "svg" { "svg" } else { "dxf" })
            }
            "pdf" => {
                // OU-04 / OU-05 / OU-07: worksheet, approval sheet, true-size placement print.
                let request = self.report_request(args, colorway)?;
                info = json!({"report": request.kind, "page": request.page});
                let bytes = self
                    .engine
                    .report(&request, None, None)
                    .map_err(|e| format!("could not make the PDF: {}", error_text(&e)))?;
                (bytes, "pdf")
            }
            _ => {
                let format = Format::from_extension(&wanted).ok_or_else(|| {
                    format!("unknown format '{wanted}'. Use dst, pes, jef, exp, vp3, kas, svg, dxf or pdf")
                })?;
                if !format.can_write() {
                    return Err(format!("{} files cannot be written", format.display_name()));
                }
                let options = kasnak_engine::ExportOptions { colorway };
                let bytes = self
                    .engine
                    .export_with(format, &options)
                    .map_err(|e| format!("could not export: {}", error_text(&e)))?;
                (bytes, format.extension())
            }
        };
        let d = self.design();
        let mut name = file_name(d, ext);
        if let Some(i) = colorway {
            info["colorway"] = json!(d.colorways[i].name);
            let stem = name.trim_end_matches(&format!(".{ext}")).to_string();
            name = format!(
                "{stem} {}.{ext}",
                d.colorways[i].name.replace(['/', '\\', ':', '*', '?', '"', '<', '>', '|'], "_")
            );
        }
        let path = args.get("path").and_then(Value::as_str).map(str::trim).filter(|p| !p.is_empty());
        if let (Some(path), true) = (path, files_enabled(&self.options)) {
            let overwrite = args.get("overwrite").and_then(boolean).unwrap_or(false);
            write_file(path, &bytes, overwrite)?;
            let mut v = json!({"ok": true, "path": path, "format": ext, "size_bytes": bytes.len()});
            merge_json(&mut v, info);
            return Ok((v, None));
        }
        if path.is_some() {
            return Err("writing files is not available here; omit `path` to get the file as base64".into());
        }
        if ext == "pdf" {
            // A PDF is no use to the model as base64: a short summary instead.
            let pages = pdf_pages(&bytes);
            let mut v = json!({
                "format": "pdf", "file_name": name, "size_bytes": bytes.len(), "pages": pages,
                "note": "the PDF was made but is not returned here (no file access); the user can print it from the app (File ▸ Print / PDF, Ctrl+P), or call export_design with `path` where file tools are available",
            });
            merge_json(&mut v, info);
            return Ok((v, None));
        }
        use base64::Engine as _;
        let data = base64::engine::general_purpose::STANDARD.encode(&bytes);
        let mut v = json!({"format": ext, "file_name": name, "size_bytes": bytes.len(), "base64": data});
        merge_json(&mut v, info);
        Ok((v, None))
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
        // IO-07 machine-file import options (only when they change something).
        let mut notes = Vec::new();
        let mut options = kasnak_engine::MachineImportOptions::default();
        if let Some(v) = args.get("min_stitch").filter(|v| !v.is_null()) {
            options.min_stitch =
                coerce("min_stitch", PKind::F(0.0, 3.0), v, &mut notes)?.as_f64().unwrap_or(0.0);
        }
        if let Some(v) = args.get("merge_same_color").filter(|v| !v.is_null()) {
            options.merge_same_color = boolean(v).ok_or("merge_same_color must be true or false")?;
        }
        if let Some(v) = args.get("lenient").filter(|v| !v.is_null()) {
            options.lenient = boolean(v).ok_or("lenient must be true or false")?;
        }
        if let Some(c) =
            args.get("thread_chart").and_then(Value::as_str).map(str::trim).filter(|c| !c.is_empty())
        {
            let chart = self.engine.thread_chart(c).ok_or_else(|| self.unknown_chart(c))?;
            options.thread_chart = Some(chart.id);
        }
        let before = self.design().clone();
        let mut report = None;
        let (after, mut change, added) = if name.to_ascii_lowercase().ends_with(".kas") {
            let mut scratch = Engine::new();
            scratch.load_kas(&bytes).map_err(|e| format!("cannot open {name}: {}", error_text(&e)))?;
            (scratch.design().clone(), format!("Opened {name}"), Vec::new())
        } else {
            let mut scratch = Engine::with_design(before.clone());
            scratch.set_user_charts(self.engine.user_charts().to_vec());
            let ids = scratch
                .import_file_with(&name, &bytes, &options)
                .map_err(|e| format!("cannot import {name}: {}", error_text(&e)))?;
            report = scratch.last_import_report();
            let n = ids.len();
            (
                scratch.design().clone(),
                format!("Imported {n} object{} from {name}", if n == 1 { "" } else { "s" }),
                ids,
            )
        };
        if let Some(r) = &report {
            let mut what = Vec::new();
            if r.removed_stitches > 0 {
                what.push(format!("removed {} tiny stitches", r.removed_stitches));
            }
            if r.merged_blocks > 0 {
                what.push(format!("merged {} colour blocks", r.merged_blocks));
            }
            if r.mapped_threads > 0 {
                what.push(format!(
                    "{} threads mapped to the chart (largest ΔE00 {:.1})",
                    r.mapped_threads, r.max_delta_e
                ));
            }
            if !r.warnings.is_empty() {
                what.push(format!(
                    "{} warning{}",
                    r.warnings.len(),
                    if r.warnings.len() == 1 { "" } else { "s" }
                ));
            }
            if !what.is_empty() {
                change.push_str(&format!(" ({})", what.join(", ")));
            }
        }
        let cmds = diff_commands(&before, &after);
        self.commit_exact(cmds, vec![change.clone()])?;
        let len = self.id_len();
        let added: Vec<String> = added.iter().map(|id| short_id(*id, len)).collect();
        let mut v = json!({"ok": true, "message": change, "objects": self.design().objects.len(), "added": added, "notes": notes});
        if let Some(r) = report {
            v["import_report"] = json!(r);
        }
        Ok((v, None))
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
