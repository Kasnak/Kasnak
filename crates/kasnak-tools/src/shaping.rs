//! `shape_objects`: the shaping commands of the app's Shape menu (docs/ui.md §14; AR-09…AR-16,
//! IN-14…IN-16, FS-16) on `kasnak_engine::shaping` (D-46), each one undo step.
//!
//! Same rules as the UI (`packages/ui/src/arrange/shaping.ts`): merging commands (weld,
//! intersect, combine) keep the **top** object — the last in sewing order — with its id, place,
//! group and stitch settings, and remove the others; results are mapped back into each object's
//! own frame (its transform, stitch angle and angle lines stay valid); locked objects and
//! objects a command does not apply to are skipped and reported.

use crate::exec::{Ctx, Outcome, error_text};
use crate::params::{PKind, boolean, coerce, number, parse_hex_color, point_arg};
use crate::summary::{label, object_bounds, short_id, truncate};
use kasnak_core::{
    Command, Design, FillParams, NodeKind, Object, ObjectId, OpenPattern, Path, PathNode, Point, Rect, Rgb,
    RunParams, SatinParams, Shape, StitchKind, SubPath,
};
use kasnak_engine::shaping::{self, BoolOp, JoinStyle};
use serde_json::{Map, Value, json};

/// Operations of `shape_objects`.
pub(crate) const SHAPE_OPS: &[&str] = &[
    "weld",
    "subtract",
    "subtract_back",
    "intersect",
    "divide",
    "combine",
    "break_apart",
    "outline",
    "simplify",
    "close_path",
    "remove_holes",
    "fill_holes",
    "knife",
    "knockdown",
    "reverse",
    "text_to_objects",
    "split_at",
    "batch_applique",
    "stamp",
    "break_into_columns",
    "stitches_to_objects",
];

/// The app's default fabric colour ("natural"), used when no `fabric_color` is given.
const NATURAL_FABRIC: Rgb = Rgb { r: 0xf4, g: 0xf1, b: 0xea };
/// Knockdown distance around the design (mm), as in the app.
const KNOCKDOWN_MARGIN: f64 = 2.0;

fn is_empty_path(p: &Path) -> bool {
    !p.subpaths.iter().any(|sp| sp.nodes.len() >= if sp.closed { 3 } else { 2 })
}

fn node_count(p: &Path) -> usize {
    p.subpaths.iter().map(|s| s.nodes.len()).sum()
}

/// Closed paths and satin columns take booleans (text waits for "convert to objects", K4).
fn shape_object(o: &Object) -> Result<(), String> {
    match &o.shape {
        Shape::Column { .. } => Ok(()),
        Shape::Path { path } if path.is_closed() => Ok(()),
        Shape::Path { .. } => Err("an open line (close it first with op close_path)".into()),
        Shape::Text(_) => Err("text: convert it first (op text_to_objects)".into()),
        Shape::Points { .. } | Shape::Stitches { .. } => {
            Err("manual / imported stitches have no outline".into())
        }
    }
}

fn path_object(o: &Object) -> Result<(), String> {
    match &o.shape {
        Shape::Path { .. } => Ok(()),
        Shape::Text(_) => Err("text: convert it first (op text_to_objects)".into()),
        Shape::Column { .. } => Err("a satin column (two rails), not a path".into()),
        _ => Err("manual / imported stitches have no path".into()),
    }
}

/// Uniform scale of a transform (for tolerances in the object's own frame).
fn scale_of(o: &Object) -> f64 {
    let s = o.transform.determinant().abs().sqrt();
    if s.is_finite() && s > 1e-9 { s } else { 1.0 }
}

/// `o` with a new shape given in design coordinates, mapped into its own frame (transform kept).
fn with_world_shape(o: &Object, world: Path) -> Object {
    let mut out = o.clone();
    match o.transform.inverse() {
        Some(inv) if !o.transform.is_identity() => out.shape = Shape::Path { path: world.transform(&inv) },
        Some(_) => out.shape = Shape::Path { path: world },
        None => {
            out.transform = kasnak_core::Affine::IDENTITY;
            out.shape = Shape::Path { path: world };
        }
    }
    out
}

/// One subpath flattened to points (0.1 mm).
fn flat_ring(sp: &SubPath) -> Vec<Point> {
    Path { subpaths: vec![sp.clone()] }.flatten(0.1).into_iter().next().map(|p| p.points).unwrap_or_default()
}

fn point_in_polygon(p: Point, ring: &[Point]) -> bool {
    let mut inside = false;
    let n = ring.len();
    let mut j = n.wrapping_sub(1);
    for i in 0..n {
        let (a, b) = (ring[i], ring[j]);
        if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x {
            inside = !inside;
        }
        j = i;
    }
    inside
}

/// Nesting depth of every closed subpath (index in `path.subpaths` → depth); even = outline,
/// odd = hole, as the app computes it.
fn ring_depths(path: &Path) -> Vec<(usize, usize)> {
    let rings: Vec<(usize, Vec<Point>)> =
        path.subpaths.iter().enumerate().filter(|(_, s)| s.closed).map(|(i, s)| (i, flat_ring(s))).collect();
    rings
        .iter()
        .map(|(i, r)| {
            if r.len() < 2 {
                return (*i, 0);
            }
            let probe = Point::new((r[0].x + r[1].x) / 2.0, (r[0].y + r[1].y) / 2.0);
            let depth =
                rings.iter().filter(|(j, o)| j != i && o.len() >= 3 && point_in_polygon(probe, o)).count();
            (*i, depth)
        })
        .collect()
}

fn hole_indices(path: &Path) -> Vec<usize> {
    ring_depths(path).into_iter().filter(|(_, d)| d % 2 == 1).map(|(i, _)| i).collect()
}

/// A path object with more than one island or line.
fn multi_part(o: &Object) -> Result<(), String> {
    path_object(o)?;
    let Shape::Path { path } = &o.shape else { return Err("not a path".into()) };
    if path.subpaths.len() < 2 {
        return Err("only one part".into());
    }
    if path.subpaths.iter().any(|s| !s.closed) {
        return Ok(());
    }
    if ring_depths(path).iter().filter(|(_, d)| d % 2 == 0).count() > 1 {
        Ok(())
    } else {
        Err("only one outline (its holes stay with it)".into())
    }
}

fn has_holes(o: &Object) -> Result<(), String> {
    path_object(o)?;
    match &o.shape {
        Shape::Path { path } if !hole_indices(path).is_empty() => Ok(()),
        _ => Err("no holes".into()),
    }
}

fn has_open(o: &Object) -> Result<(), String> {
    path_object(o)?;
    match &o.shape {
        Shape::Path { path } if path.subpaths.iter().any(|s| !s.closed && s.nodes.len() >= 3) => Ok(()),
        Shape::Path { path } if path.is_closed() => Err("already closed".into()),
        _ => Err("an open line needs at least 3 points to close".into()),
    }
}

/// Close an open subpath: straight, or smooth (automatic handles at the joint), as the app.
fn close_subpath(sp: &SubPath, smooth: bool) -> SubPath {
    if sp.closed || sp.nodes.len() < 3 {
        return sp.clone();
    }
    let mut nodes = sp.nodes.clone();
    if smooth {
        let n = nodes.len();
        let tangent = |prev: Point, next: Point| Point::new((next.x - prev.x) / 6.0, (next.y - prev.y) / 6.0);
        let (first, last) = (nodes[0].p, nodes[n - 1].p);
        let tl = tangent(nodes[n - 2].p, first);
        let tf = tangent(last, nodes[1].p);
        nodes[n - 1] = PathNode {
            p: last,
            h_in: Some(Point::new(last.x - tl.x, last.y - tl.y)),
            h_out: Some(Point::new(last.x + tl.x, last.y + tl.y)),
            kind: NodeKind::Smooth,
        };
        nodes[0] = PathNode {
            p: first,
            h_in: Some(Point::new(first.x - tf.x, first.y - tf.y)),
            h_out: Some(Point::new(first.x + tf.x, first.y + tf.y)),
            kind: NodeKind::Smooth,
        };
    }
    SubPath { nodes, closed: true }
}

/// Groups after adding `new_ids` to the group that holds `like` (break apart, fill holes …).
fn join_group(
    groups: &mut [kasnak_core::Group],
    design: &Design,
    like: ObjectId,
    new_ids: &[ObjectId],
) -> bool {
    let Some(gid) = design.group_of(like).map(|g| g.id) else { return false };
    let Some(g) = groups.iter_mut().find(|g| g.id == gid) else { return false };
    g.members.extend(new_ids.iter().copied());
    !new_ids.is_empty()
}

/// "'A', 'B' and 2 more".
fn names(design: &Design, objs: &[Object]) -> String {
    let mut v: Vec<String> = objs.iter().take(3).map(|o| label(design, o)).collect();
    if objs.len() > 3 {
        v.push(format!("{} more", objs.len() - 3));
    }
    match v.len() {
        0 => String::new(),
        1 => v.remove(0),
        _ => {
            let last = v.pop().unwrap_or_default();
            format!("{} and {last}", v.join(", "))
        }
    }
}

fn plural(n: usize, what: &str) -> String {
    format!("{n} {what}{}", if n == 1 { "" } else { "s" })
}

/// CIEDE2000 distance of two colours.
fn delta_e(a: Rgb, b: Rgb) -> f64 {
    kasnak_threads::ciede2000(a, b)
}

impl Ctx<'_> {
    pub(crate) fn shape_objects(&mut self, args: &Map<String, Value>) -> Outcome {
        let op = args
            .get("op")
            .or_else(|| args.get("operation"))
            .and_then(Value::as_str)
            .map(|s| s.trim().to_ascii_lowercase().replace([' ', '-'], "_"))
            .ok_or_else(|| format!("op is required: {}", SHAPE_OPS.join(", ")))?;
        match op.as_str() {
            "weld" | "union" | "join" | "merge" => self.shape_merge(args, BoolOp::Union),
            "intersect" | "intersection" | "keep_overlap" => self.shape_merge(args, BoolOp::Intersect),
            "subtract" | "subtract_front" | "trim" | "cut_out_top" | "difference" => {
                self.shape_subtract(args, false)
            }
            "subtract_back" | "cut_out_lower" | "subtract_lower" => self.shape_subtract(args, true),
            "divide" | "divide_overlaps" | "flatten" => self.shape_divide(args),
            "combine" => self.shape_combine(args),
            "break_apart" | "break" | "separate" => self.shape_break_apart(args),
            "outline" | "offset" | "border" => self.shape_outline(args),
            "simplify" | "smooth" => self.shape_simplify(args),
            "close_path" | "close" => self.shape_close(args),
            "remove_holes" => self.shape_remove_holes(args),
            "fill_holes" | "fill_hole" => self.shape_fill_holes(args),
            "knife" | "cut" | "split" => self.shape_knife(args),
            "knockdown" => self.shape_knockdown(args),
            "reverse" | "reverse_direction" => self.shape_reverse(args),
            "text_to_objects" | "convert_text" | "convert_to_objects" | "text_to_shapes" => {
                self.shape_text_to_objects(args)
            }
            "split_at" | "split_here" | "split_object" => self.shape_split_at(args),
            "batch_applique" | "batch_appliques" => self.shape_batch_applique(args),
            "stamp" | "emboss" => self.shape_stamp(args),
            "break_into_columns" | "into_columns" | "break_columns" | "to_columns" => {
                self.shape_break_into_columns(args)
            }
            "stitches_to_objects" | "convert_stitches" => self.shape_stitches_to_objects(args),
            other => Err(format!("unknown op '{other}'. Use one of: {}", SHAPE_OPS.join(", "))),
        }
    }

    /// The given objects in sewing order that pass `ok` (unlocked), and the skipped ones.
    fn shape_targets(
        &self,
        ids: &[ObjectId],
        ok: impl Fn(&Object) -> Result<(), String>,
    ) -> (Vec<Object>, Vec<String>) {
        let d = self.design();
        let mut found: Vec<(usize, &Object)> =
            ids.iter().filter_map(|id| d.object_index(*id).map(|i| (i, &d.objects[i]))).collect();
        found.sort_by_key(|x| x.0);
        found.dedup_by_key(|x| x.0);
        let mut out = Vec::new();
        let mut skipped = Vec::new();
        for (_, o) in found {
            if o.locked {
                skipped.push(format!("{} is locked", label(d, o)));
            } else if let Err(why) = ok(o) {
                skipped.push(format!("{}: {why}", label(d, o)));
            } else {
                out.push(o.clone());
            }
        }
        (out, skipped)
    }

    /// An error saying what was needed and why the given objects did not qualify.
    fn need(&self, what: &str, skipped: &[String]) -> String {
        if skipped.is_empty() {
            what.to_string()
        } else {
            format!("{what} (skipped: {})", truncate(&skipped.join("; "), 400))
        }
    }

    /// An object's shape in design coordinates (paths exactly; columns via the engine outline).
    fn world_shape(&mut self, o: &Object) -> Result<Path, String> {
        match &o.shape {
            Shape::Path { path } => Ok(path.transform(&o.transform)),
            _ => self.engine.outline_of(&[o.id]).map_err(|e| error_text(&e)),
        }
    }

    fn overlap_arg(
        &self,
        args: &Map<String, Value>,
        default: f64,
        notes: &mut Vec<String>,
    ) -> Result<f64, String> {
        match args.get("overlap").filter(|v| !v.is_null()) {
            None => Ok(default),
            Some(v) => Ok(coerce("overlap", PKind::F(0.0, 3.0), v, notes)?.as_f64().unwrap_or(default)),
        }
    }

    fn fabric_color(&self, args: &Map<String, Value>) -> Result<Rgb, String> {
        match args.get("fabric_color").filter(|v| !v.is_null()) {
            None => Ok(NATURAL_FABRIC),
            Some(v) => {
                v.as_str().and_then(parse_hex_color).ok_or_else(|| "fabric_color must be #rrggbb".into())
            }
        }
    }

    /// AR-09 weld / AR-11 intersect: one outline on the top object; the others are removed.
    fn shape_merge(&mut self, args: &Map<String, Value>, op: BoolOp) -> Outcome {
        let ids = self.ids_arg(args)?;
        let (objs, skipped) = self.shape_targets(&ids, shape_object);
        let verb = if op == BoolOp::Union { "Weld" } else { "Intersect" };
        if objs.len() < 2 {
            return Err(
                self.need(&format!("{verb} needs at least two closed shapes or satin columns"), &skipped)
            );
        }
        let mut acc = self.world_shape(&objs[0])?;
        for o in &objs[1..] {
            let p = self.world_shape(o)?;
            acc = shaping::boolean(op, &acc, &p).map_err(|e| error_text(&e))?;
        }
        if is_empty_path(&acc) {
            return Err(if op == BoolOp::Union {
                "the welded shape is empty".into()
            } else {
                "the shapes do not overlap: there is nothing to keep".into()
            });
        }
        let d = self.design();
        let top = objs[objs.len() - 1].clone();
        let others: Vec<ObjectId> = objs[..objs.len() - 1].iter().map(|o| o.id).collect();
        let change = format!(
            "{} {} into {}",
            if op == BoolOp::Union { "Welded" } else { "Kept the overlap of" },
            names(d, &objs),
            label(d, &top)
        );
        let removed: Vec<String> = others.iter().map(|id| self.sid(*id)).collect();
        let nodes = node_count(&acc);
        let cmds = vec![
            Command::UpdateObject { object: with_world_shape(&top, acc) },
            Command::RemoveObjects { ids: others.clone() },
        ];
        self.selection.retain(|s| !others.contains(s));
        self.commit_labeled(cmds, vec![change.clone()], format!("{verb} {}", plural(objs.len(), "shape")))?;
        Ok((
            json!({"ok": true, "changed": [change], "kept": self.sid(top.id), "removed": removed, "nodes": nodes, "skipped": skipped}),
            None,
        ))
    }

    /// AR-10: the top shape is cut out of the lower ones (`back` = false, it stays), or the lower
    /// shapes are cut out of the top one (`back` = true). Shapes cut away entirely are removed.
    fn shape_subtract(&mut self, args: &Map<String, Value>, back: bool) -> Outcome {
        let ids = self.ids_arg(args)?;
        let (objs, skipped) = self.shape_targets(&ids, shape_object);
        if objs.len() < 2 {
            return Err(self.need(
                "subtract needs at least two closed shapes or satin columns (the top one is the last sewn)",
                &skipped,
            ));
        }
        let top = objs[objs.len() - 1].clone();
        let below = &objs[..objs.len() - 1];
        let top_path = self.world_shape(&top)?;
        let mut results: Vec<(Object, Path)> = Vec::new();
        if back {
            let mut cutter = self.world_shape(&below[0])?;
            for o in &below[1..] {
                let p = self.world_shape(o)?;
                cutter = shaping::boolean(BoolOp::Union, &cutter, &p).map_err(|e| error_text(&e))?;
            }
            if !bounds_overlap(&top_path.bounds(), &cutter.bounds()) {
                return Err("the lower shapes do not overlap the top shape".into());
            }
            results.push((
                top.clone(),
                shaping::boolean(BoolOp::Subtract, &top_path, &cutter).map_err(|e| error_text(&e))?,
            ));
        } else {
            for o in below {
                let p = self.world_shape(o)?;
                if !bounds_overlap(&p.bounds(), &top_path.bounds()) {
                    continue;
                }
                results.push((
                    o.clone(),
                    shaping::boolean(BoolOp::Subtract, &p, &top_path).map_err(|e| error_text(&e))?,
                ));
            }
            if results.is_empty() {
                return Err("the top shape does not overlap the shapes below it".into());
            }
        }
        let d = self.design();
        let mut cmds = Vec::new();
        let mut gone = Vec::new();
        let mut changes = Vec::new();
        for (o, p) in results {
            if is_empty_path(&p) {
                changes.push(format!("{} was cut away completely (removed)", label(d, &o)));
                gone.push(o.id);
            } else {
                changes.push(format!(
                    "{}: {} cut out",
                    label(d, &o),
                    if back { "the lower shapes".to_string() } else { label(d, &top) }
                ));
                cmds.push(Command::UpdateObject { object: with_world_shape(&o, p) });
            }
        }
        let label_text = if back {
            format!("Cut {} out of {}", plural(below.len(), "lower shape"), label(d, &top))
        } else {
            format!("Cut {} out of {}", label(d, &top), plural(changes.len(), "shape"))
        };
        let removed: Vec<String> = gone.iter().map(|id| self.sid(*id)).collect();
        if !gone.is_empty() {
            self.selection.retain(|s| !gone.contains(s));
            cmds.push(Command::RemoveObjects { ids: gone });
        }
        let changed = changes.clone();
        self.commit_labeled(cmds, changes, label_text)?;
        Ok((json!({"ok": true, "changed": changed, "removed": removed, "skipped": skipped}), None))
    }

    /// AR-12: overlapping shapes become adjoining pieces (front on top), each tucking `overlap`
    /// mm under the shapes in front of it.
    fn shape_divide(&mut self, args: &Map<String, Value>) -> Outcome {
        let ids = self.ids_arg(args)?;
        let mut notes = Vec::new();
        let overlap = self.overlap_arg(args, 0.3, &mut notes)?;
        let (objs, skipped) = self.shape_targets(&ids, shape_object);
        if objs.len() < 2 {
            return Err(self.need("divide needs at least two closed shapes or satin columns", &skipped));
        }
        let mut paths = Vec::with_capacity(objs.len());
        for o in &objs {
            paths.push(self.world_shape(o)?);
        }
        let pieces = shaping::divide(&paths, overlap).map_err(|e| error_text(&e))?;
        let d = self.design();
        let mut cmds = Vec::new();
        let mut gone = Vec::new();
        for (o, p) in objs.iter().zip(pieces) {
            if is_empty_path(&p) {
                gone.push(o.id);
            } else {
                cmds.push(Command::UpdateObject { object: with_world_shape(o, p) });
            }
        }
        let mut change = format!(
            "Divided {} into adjoining pieces ({} mm overlap)",
            names(d, &objs),
            crate::summary::fmt_num(overlap)
        );
        if !gone.is_empty() {
            change.push_str(&format!("; {} fully covered and removed", plural(gone.len(), "shape")));
        }
        let removed: Vec<String> = gone.iter().map(|id| self.sid(*id)).collect();
        if !gone.is_empty() {
            self.selection.retain(|s| !gone.contains(s));
            cmds.push(Command::RemoveObjects { ids: gone });
        }
        self.commit_labeled(
            cmds,
            vec![change.clone()],
            format!("Divide overlaps ({})", plural(objs.len(), "shape")),
        )?;
        Ok((
            json!({"ok": true, "changed": [change], "removed": removed, "skipped": skipped, "notes": notes}),
            None,
        ))
    }

    /// AR-13: all outlines and holes of the closed shapes in the top object (even-odd).
    fn shape_combine(&mut self, args: &Map<String, Value>) -> Outcome {
        let ids = self.ids_arg(args)?;
        let closed_path = |o: &Object| match &o.shape {
            Shape::Path { path } if path.is_closed() => Ok(()),
            _ => path_object(o).and(Err("not a closed shape".to_string())),
        };
        let (objs, skipped) = self.shape_targets(&ids, closed_path);
        if objs.len() < 2 {
            return Err(self.need("combine needs at least two closed shapes (paths)", &skipped));
        }
        let mut world = Path::new();
        for o in &objs {
            if let Shape::Path { path } = &o.shape {
                world.subpaths.extend(path.transform(&o.transform).subpaths);
            }
        }
        let d = self.design();
        let top = objs[objs.len() - 1].clone();
        let others: Vec<ObjectId> = objs[..objs.len() - 1].iter().map(|o| o.id).collect();
        let change = format!("Combined {} into {}", names(d, &objs), label(d, &top));
        let removed: Vec<String> = others.iter().map(|id| self.sid(*id)).collect();
        let cmds = vec![
            Command::UpdateObject { object: with_world_shape(&top, world) },
            Command::RemoveObjects { ids: others.clone() },
        ];
        self.selection.retain(|s| !others.contains(s));
        self.commit_labeled(cmds, vec![change.clone()], format!("Combine {}", plural(objs.len(), "shape")))?;
        Ok((
            json!({"ok": true, "changed": [change], "kept": self.sid(top.id), "removed": removed, "skipped": skipped}),
            None,
        ))
    }

    /// AR-14: every island (with its own holes) / line becomes an object right after the
    /// original, with the same settings and in the same group.
    fn shape_break_apart(&mut self, args: &Map<String, Value>) -> Outcome {
        let ids = self.ids_arg(args)?;
        let (objs, skipped) = self.shape_targets(&ids, multi_part);
        if objs.is_empty() {
            return Err(self.need("break apart needs a path object with several separate parts", &skipped));
        }
        let mut parts: Vec<(usize, Object, Vec<Path>)> = Vec::new();
        for o in &objs {
            let Shape::Path { path } = &o.shape else { continue };
            let pieces = shaping::break_apart(path).map_err(|e| error_text(&e))?;
            if pieces.len() > 1 {
                let index = self.design().object_index(o.id).unwrap_or(0);
                parts.push((index, o.clone(), pieces));
            }
        }
        if parts.is_empty() {
            return Err("nothing to break apart".into());
        }
        // From the end of the sewing order, so insert positions stay valid.
        parts.sort_by_key(|a| std::cmp::Reverse(a.0));
        let d = self.design().clone();
        let mut groups = d.groups.clone();
        let mut groups_changed = false;
        let mut cmds = Vec::new();
        let mut changes = Vec::new();
        let mut added = Vec::new();
        for (index, o, pieces) in &parts {
            let mut first = o.clone();
            first.shape = Shape::Path { path: pieces[0].clone() };
            cmds.push(Command::UpdateObject { object: first });
            let base_name =
                if o.name.trim().is_empty() { capitalised(o.stitch.name()) } else { o.name.clone() };
            let mut new_ids = Vec::new();
            for (k, p) in pieces.iter().enumerate().skip(1) {
                let mut piece = o.clone();
                piece.id = ObjectId::new_v4();
                piece.name = format!("{base_name} {}", k + 1);
                piece.shape = Shape::Path { path: p.clone() };
                piece.entry = None;
                piece.exit = None;
                if !p.is_closed() && !matches!(piece.stitch, StitchKind::Run(_) | StitchKind::Satin(_)) {
                    piece.stitch = StitchKind::Run(RunParams::default());
                }
                new_ids.push(piece.id);
                cmds.push(Command::AddObject { object: piece, index: Some(index + k) });
            }
            groups_changed |= join_group(&mut groups, &d, o.id, &new_ids);
            changes.push(format!("{}: broken apart into {}", label(&d, o), plural(pieces.len(), "object")));
            added.extend(new_ids);
        }
        if groups_changed {
            cmds.push(Command::SetGroups { groups });
        }
        let total: usize = parts.iter().map(|p| p.2.len()).sum();
        let label_text = format!("Break apart {} into {total} objects", plural(parts.len(), "object"));
        let changed = changes.clone();
        self.commit_labeled(cmds, changes, label_text)?;
        let len = self.id_len();
        let added: Vec<String> = added.iter().map(|id| short_id(*id, len)).collect();
        Ok((json!({"ok": true, "changed": changed, "added": added, "skipped": skipped}), None))
    }

    /// AR-16: an outline around the objects' joined area, `distance` mm away, as a run / bean /
    /// satin line or a filled ring `width` wide, sewn after the last of them in a contrasting
    /// thread (or the given one).
    fn shape_outline(&mut self, args: &Map<String, Value>) -> Outcome {
        let ids = self.ids_arg(args)?;
        let mut notes = Vec::new();
        let distance = match args.get("distance").filter(|v| !v.is_null()) {
            None => 2.0,
            Some(v) => coerce("distance", PKind::F(-10.0, 20.0), v, &mut notes)?.as_f64().unwrap_or(2.0),
        };
        let width = match args.get("width").filter(|v| !v.is_null()) {
            None => 2.0,
            Some(v) => coerce("width", PKind::F(0.3, 12.0), v, &mut notes)?.as_f64().unwrap_or(2.0),
        };
        let style = args
            .get("style")
            .and_then(Value::as_str)
            .map(|s| s.trim().to_ascii_lowercase())
            .unwrap_or_else(|| "run".into());
        let style = match style.as_str() {
            "run" | "running" | "line" => "run",
            "bean" | "triple" | "triple_run" => "bean",
            "satin" | "satin_line" | "satin_border" => "satin",
            "ring" | "fill" | "filled_ring" | "band" => "ring",
            other => return Err(format!("style must be run, bean, satin or ring (got {other})")),
        };
        let d = self.design();
        let mut known: Vec<(usize, ObjectId)> =
            ids.iter().filter_map(|id| d.object_index(*id).map(|i| (i, *id))).collect();
        known.sort_by_key(|x| x.0);
        let Some(&(last_index, last_id)) = known.last() else {
            return Err("give the objects to outline".into());
        };
        let last_thread = d.objects[last_index].thread;
        let base = self.engine.outline_of(&ids).map_err(|e| error_text(&e))?;
        if is_empty_path(&base) {
            return Err("the objects have no area to outline".into());
        }
        let off =
            |p: &Path, dist: f64| shaping::offset(p, dist, JoinStyle::Round).map_err(|e| error_text(&e));
        let path = if style == "ring" {
            let outer = off(&base, distance + width.max(0.3))?;
            let inner = if distance != 0.0 { off(&base, distance)? } else { base.clone() };
            if is_empty_path(&inner) {
                outer
            } else {
                shaping::boolean(BoolOp::Subtract, &outer, &inner).map_err(|e| error_text(&e))?
            }
        } else if distance != 0.0 {
            off(&base, distance)?
        } else {
            base
        };
        if is_empty_path(&path) {
            return Err(
                "the outline is empty (an inward distance removed everything); use a smaller distance".into(),
            );
        }
        let stitch = match style {
            "run" => StitchKind::Run(RunParams { repeats: 1, ..Default::default() }),
            "bean" => StitchKind::Run(RunParams { repeats: 3, ..Default::default() }),
            "satin" => StitchKind::Satin(SatinParams {
                centre_line: true,
                width: width.max(0.5),
                ..Default::default()
            }),
            _ => StitchKind::Fill(FillParams::default()),
        };
        let mut cmds = Vec::new();
        let mut changes = Vec::new();
        let thread = match self.thread_arg(args)? {
            Some((i, cmd, change)) => {
                cmds.extend(cmd);
                changes.extend(change);
                i
            }
            None => border_thread(&self.design().palette, last_thread, self.fabric_color(args)?),
        };
        let mut o = Object::new(Shape::Path { path }, stitch, thread);
        o.name = args
            .get("name")
            .and_then(Value::as_str)
            .map(|n| truncate(n.trim(), 60))
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| "Outline".into());
        let id = o.id;
        let what = format!(
            "{style}{}, {} mm {}",
            if matches!(style, "satin" | "ring") {
                format!(" {} mm wide", crate::summary::fmt_num(width))
            } else {
                String::new()
            },
            crate::summary::fmt_num(distance.abs()),
            if distance < 0.0 { "inside" } else { "outside" }
        );
        let d = self.design();
        changes.push(format!(
            "Added outline around {} ({what}) after {}",
            plural(known.len(), "object"),
            d.object(last_id).map(|x| label(d, x)).unwrap_or_default()
        ));
        cmds.push(Command::AddObject { object: o, index: Some(last_index + 1) });
        let label_text = format!("Outline around {} ({what})", plural(known.len(), "object"));
        let changed = changes.clone();
        self.commit_labeled(cmds, changes, label_text)?;
        Ok((json!({"ok": true, "changed": changed, "id": self.sid(id), "notes": notes}), None))
    }

    /// IN-15: fewer nodes within `tolerance` mm (curves fitted where they need fewer nodes).
    fn shape_simplify(&mut self, args: &Map<String, Value>) -> Outcome {
        let ids = self.ids_arg(args)?;
        let mut notes = Vec::new();
        let tol = match args.get("tolerance").filter(|v| !v.is_null()) {
            None => 0.2,
            Some(v) => coerce("tolerance", PKind::F(0.02, 3.0), v, &mut notes)?.as_f64().unwrap_or(0.2),
        };
        let (objs, skipped) = self.shape_targets(&ids, path_object);
        if objs.is_empty() {
            return Err(self.need("simplify needs path objects", &skipped));
        }
        let mut cmds = Vec::new();
        let mut changes = Vec::new();
        let mut already = Vec::new();
        for o in &objs {
            let Shape::Path { path } = &o.shape else { continue };
            let simple = shaping::simplify(path, tol.max(0.01) / scale_of(o)).map_err(|e| error_text(&e))?;
            let (before, after) = (node_count(path), node_count(&simple));
            if is_empty_path(&simple) || after >= before {
                already.push(label(self.design(), o));
                continue;
            }
            let mut out = o.clone();
            out.shape = Shape::Path { path: simple };
            changes.push(format!("{}: simplified ({before} → {after} nodes)", label(self.design(), o)));
            cmds.push(Command::UpdateObject { object: out });
        }
        if cmds.is_empty() {
            return Ok((
                json!({"ok": true, "changed": [], "message": "already as simple as this tolerance allows", "skipped": skipped}),
                None,
            ));
        }
        let label_text = if changes.len() == 1 {
            format!("Simplify {}", changes[0].replace(": simplified", ""))
        } else {
            format!("Simplify {}", plural(changes.len(), "object"))
        };
        let changed = changes.clone();
        self.commit_labeled(cmds, changes, label_text)?;
        Ok((
            json!({"ok": true, "changed": changed, "already": already, "skipped": skipped, "notes": notes}),
            None,
        ))
    }

    /// IN-14: close open lines (straight or smooth); a satin line keeps its border look.
    fn shape_close(&mut self, args: &Map<String, Value>) -> Outcome {
        let ids = self.ids_arg(args)?;
        let smooth = match args.get("smooth") {
            None | Some(Value::Null) => false,
            Some(v) => boolean(v).ok_or("smooth must be true or false")?,
        };
        let (objs, skipped) = self.shape_targets(&ids, has_open);
        if objs.is_empty() {
            return Err(self.need("close_path needs open lines with at least 3 points", &skipped));
        }
        let mut cmds = Vec::new();
        let mut changes = Vec::new();
        for o in &objs {
            let Shape::Path { path } = &o.shape else { continue };
            let closed =
                Path { subpaths: path.subpaths.iter().map(|sp| close_subpath(sp, smooth)).collect() };
            let mut out = o.clone();
            if let StitchKind::Satin(p) = &mut out.stitch
                && closed.is_closed()
            {
                p.centre_line = true;
            }
            out.shape = Shape::Path { path: closed };
            changes.push(format!(
                "{}: path closed{}",
                label(self.design(), o),
                if smooth { " (smooth)" } else { "" }
            ));
            cmds.push(Command::UpdateObject { object: out });
        }
        let label_text =
            format!("Close path{} ({})", if smooth { " (smooth)" } else { "" }, plural(cmds.len(), "object"));
        let changed = changes.clone();
        self.commit_labeled(cmds, changes, label_text)?;
        Ok((
            json!({"ok": true, "changed": changed, "skipped": skipped,
                "hint": "the shapes are closed now; set_stitch_type fill turns them into filled areas"}),
            None,
        ))
    }

    /// IN-16: remove the holes (and islands inside them) of shapes.
    fn shape_remove_holes(&mut self, args: &Map<String, Value>) -> Outcome {
        let ids = self.ids_arg(args)?;
        let (objs, skipped) = self.shape_targets(&ids, has_holes);
        if objs.is_empty() {
            return Err(self.need("remove_holes needs shapes with holes", &skipped));
        }
        let mut cmds = Vec::new();
        let mut changes = Vec::new();
        for o in &objs {
            let Shape::Path { path } = &o.shape else { continue };
            let outer: std::collections::HashSet<usize> =
                ring_depths(path).into_iter().filter(|(_, d)| *d == 0).map(|(i, _)| i).collect();
            let removed =
                path.subpaths.iter().enumerate().filter(|(i, s)| s.closed && !outer.contains(i)).count();
            let kept = Path {
                subpaths: path
                    .subpaths
                    .iter()
                    .enumerate()
                    .filter(|(i, s)| !s.closed || outer.contains(i))
                    .map(|(_, s)| s.clone())
                    .collect(),
            };
            let mut out = o.clone();
            out.shape = Shape::Path { path: kept };
            changes.push(format!("{}: {} removed", label(self.design(), o), plural(removed, "hole")));
            cmds.push(Command::UpdateObject { object: out });
        }
        let changed = changes.clone();
        self.commit_labeled(cmds, changes, format!("Remove holes ({})", plural(objs.len(), "object")))?;
        Ok((json!({"ok": true, "changed": changed, "skipped": skipped}), None))
    }

    /// IN-16: every hole becomes a new object (the shape keeps its hole), exactly the hole or
    /// `overlap` mm larger so it tucks under the edge; sewn right after the shape, in the given
    /// thread (default: the shape's), with the shape's area stitch (else a fill).
    fn shape_fill_holes(&mut self, args: &Map<String, Value>) -> Outcome {
        let ids = self.ids_arg(args)?;
        let mut notes = Vec::new();
        let overlap = self.overlap_arg(args, 0.0, &mut notes)?;
        let (objs, skipped) = self.shape_targets(&ids, has_holes);
        if objs.is_empty() {
            return Err(self.need("fill_holes needs shapes with holes", &skipped));
        }
        let mut cmds = Vec::new();
        let mut changes = Vec::new();
        let thread = match self.thread_arg(args)? {
            Some((i, cmd, change)) => {
                cmds.extend(cmd);
                changes.extend(change);
                Some(i)
            }
            None => None,
        };
        let d = self.design().clone();
        let mut items: Vec<(usize, Object)> =
            objs.into_iter().filter_map(|o| d.object_index(o.id).map(|i| (i, o))).collect();
        items.sort_by_key(|a| std::cmp::Reverse(a.0));
        let mut groups = d.groups.clone();
        let mut groups_changed = false;
        let mut added = Vec::new();
        for (index, o) in &items {
            let Shape::Path { path } = &o.shape else { continue };
            let holes: Vec<SubPath> =
                hole_indices(path).into_iter().map(|i| path.subpaths[i].clone()).collect();
            let stitch = match &o.stitch {
                s @ (StitchKind::Fill(_)
                | StitchKind::Contour(_)
                | StitchKind::Stipple(_)
                | StitchKind::Cross(_)
                | StitchKind::Ripple(_)
                | StitchKind::OpenFill(_)) => s.clone(),
                _ => StitchKind::Fill(FillParams::default()),
            };
            let mut new_ids = Vec::new();
            for hole in holes {
                let mut p = Path { subpaths: vec![SubPath { closed: true, ..hole }] };
                let mut transform = o.transform;
                if overlap > 0.0 {
                    p = shaping::offset(&p.transform(&o.transform), overlap, JoinStyle::Round)
                        .map_err(|e| error_text(&e))?;
                    transform = kasnak_core::Affine::IDENTITY;
                }
                if is_empty_path(&p) {
                    continue;
                }
                let mut obj =
                    Object::new(Shape::Path { path: p }, stitch.clone(), thread.unwrap_or(o.thread));
                obj.name = "Hole fill".into();
                obj.transform = transform;
                new_ids.push(obj.id);
                cmds.push(Command::AddObject { object: obj, index: Some(index + new_ids.len()) });
            }
            if !new_ids.is_empty() {
                changes.push(format!("{}: {} filled", label(&d, o), plural(new_ids.len(), "hole")));
            }
            groups_changed |= join_group(&mut groups, &d, o.id, &new_ids);
            added.extend(new_ids);
        }
        if added.is_empty() {
            return Err("no hole could be filled".into());
        }
        if groups_changed {
            cmds.push(Command::SetGroups { groups });
        }
        let changed = changes.clone();
        self.commit_labeled(cmds, changes, format!("Fill {}", plural(added.len(), "hole")))?;
        let len = self.id_len();
        let added: Vec<String> = added.iter().map(|id| short_id(*id, len)).collect();
        Ok((
            json!({"ok": true, "changed": changed, "added": added, "skipped": skipped, "notes": notes}),
            None,
        ))
    }

    /// AR-15: cut path objects along a polyline (design mm). Every piece becomes an object with
    /// the original's settings at its place in the sewing order (and in its group). Without ids
    /// (and no selection) every visible, unlocked path object the line's box touches is tried.
    fn shape_knife(&mut self, args: &Map<String, Value>) -> Outcome {
        let mut notes = Vec::new();
        let overlap = self.overlap_arg(args, 0.0, &mut notes)?;
        let raw = args
            .get("line")
            .or_else(|| args.get("points"))
            .ok_or("line is required: [[x1, y1], [x2, y2], …] in mm")?;
        let list = raw.as_array().ok_or("line must be a list of points [[x, y], …]")?;
        let line: Vec<Point> = if list.iter().all(Value::is_number) {
            let n: Vec<f64> = list.iter().filter_map(number).collect();
            if !n.len().is_multiple_of(2) {
                return Err("line as flat numbers needs pairs: [x1, y1, x2, y2, …]".into());
            }
            n.chunks(2).map(|c| Point::new(c[0], c[1])).collect()
        } else {
            list.iter()
                .map(point_arg)
                .collect::<Option<Vec<_>>>()
                .ok_or("each line point must be [x, y] in mm")?
        };
        if line.len() < 2 || line.iter().any(|p| p.x.abs() > 2000.0 || p.y.abs() > 2000.0) {
            return Err("the knife line needs at least two points within ±2000 mm".into());
        }
        let line_box = Rect::from_points(line.iter().copied());
        let (objs, skipped) = match self.ids_or_none(args)? {
            Some(ids) => self.shape_targets(&ids, path_object),
            None => {
                let ids: Vec<ObjectId> = self
                    .design()
                    .objects
                    .iter()
                    .filter(|o| o.visible && matches!(o.shape, Shape::Path { .. }))
                    .filter(|o| bounds_overlap(&object_bounds(o), &line_box))
                    .map(|o| o.id)
                    .collect();
                let (objs, _) = self.shape_targets(&ids, path_object);
                (objs, Vec::new())
            }
        };
        let d = self.design().clone();
        let mut pieces: Vec<(usize, Object, Vec<Path>)> = Vec::new();
        for o in objs.iter().filter(|o| o.visible) {
            let Shape::Path { path } = &o.shape else { continue };
            if let Ok(ps) = shaping::knife(&path.transform(&o.transform), &line, overlap)
                && ps.len() >= 2
                && let Some(i) = d.object_index(o.id)
            {
                pieces.push((i, o.clone(), ps));
            }
        }
        if pieces.is_empty() {
            return Err(self.need(
                "the knife line does not cut any object (it must cross a shape completely)",
                &skipped,
            ));
        }
        pieces.sort_by_key(|a| std::cmp::Reverse(a.0));
        let mut groups = d.groups.clone();
        let mut groups_changed = false;
        let mut cmds = Vec::new();
        let mut changes = Vec::new();
        let mut added = Vec::new();
        let mut removed = Vec::new();
        for (index, o, ps) in &pieces {
            let mut new_ids = Vec::new();
            for (k, p) in ps.iter().enumerate() {
                let mut piece = o.clone();
                piece.id = ObjectId::new_v4();
                piece.name = format!("{} {}", o.name, k + 1).trim().to_string();
                piece.shape = Shape::Path { path: p.clone() };
                piece.transform = kasnak_core::Affine::IDENTITY;
                piece.entry = None;
                piece.exit = None;
                piece.angle_lines.clear();
                if !p.is_closed() && !matches!(piece.stitch, StitchKind::Run(_) | StitchKind::Satin(_)) {
                    piece.stitch = StitchKind::Run(RunParams::default());
                }
                new_ids.push(piece.id);
                cmds.push(Command::AddObject { object: piece, index: Some(index + k) });
            }
            cmds.push(Command::RemoveObjects { ids: vec![o.id] });
            removed.push(o.id);
            groups_changed |= join_group(&mut groups, &d, o.id, &new_ids);
            changes.push(format!("{}: cut into {}", label(&d, o), plural(ps.len(), "piece")));
            added.extend(new_ids);
        }
        if groups_changed {
            cmds.push(Command::SetGroups { groups });
        }
        self.selection.retain(|s| !removed.contains(s));
        let label_text = format!("Knife: {} cut into {} pieces", plural(pieces.len(), "object"), added.len());
        let changed = changes.clone();
        self.commit_labeled(cmds, changes, label_text)?;
        let len = self.id_len();
        let added: Vec<String> = added.iter().map(|id| short_id(*id, len)).collect();
        Ok((
            json!({"ok": true, "changed": changed, "added": added, "skipped": skipped, "notes": notes}),
            None,
        ))
    }

    /// FS-16: a knockdown base under the objects (default: the whole design) — their joined
    /// outline grown by 2 mm as an open grid fill (`defaults::knockdown_params`), sewn first, in
    /// the thread closest to the fabric colour (or the given thread).
    fn shape_knockdown(&mut self, args: &Map<String, Value>) -> Outcome {
        let d = self.design();
        let wanted: Option<Vec<ObjectId>> = self.ids_or_none(args)?;
        let is_knockdown =
            |o: &Object| matches!(&o.stitch, StitchKind::OpenFill(p) if p.pattern == OpenPattern::Grid);
        let targets: Vec<(usize, ObjectId)> = d
            .objects
            .iter()
            .enumerate()
            .filter(|(_, o)| o.visible && !is_knockdown(o))
            .filter(|(_, o)| wanted.as_ref().is_none_or(|w| w.contains(&o.id)))
            .map(|(i, o)| (i, o.id))
            .collect();
        if targets.is_empty() {
            return Err("nothing to put a knockdown under (no visible objects)".into());
        }
        let first = targets.iter().map(|t| t.0).min().unwrap_or(0);
        let target_ids: Vec<ObjectId> = targets.iter().map(|t| t.1).collect();
        let outline = self.engine.outline_of(&target_ids).map_err(|e| error_text(&e))?;
        let path =
            shaping::offset(&outline, KNOCKDOWN_MARGIN, JoinStyle::Round).map_err(|e| error_text(&e))?;
        if is_empty_path(&path) {
            return Err("the objects have no area for a knockdown".into());
        }
        let mut cmds = Vec::new();
        let mut changes = Vec::new();
        let thread = match self.thread_arg(args)? {
            Some((i, cmd, change)) => {
                cmds.extend(cmd);
                changes.extend(change);
                i
            }
            None => {
                let fabric = self.fabric_color(args)?;
                self.design()
                    .palette
                    .iter()
                    .enumerate()
                    .map(|(i, t)| (i, delta_e(t.color, fabric)))
                    .min_by(|a, b| a.1.total_cmp(&b.1))
                    .map(|x| x.0)
                    .unwrap_or(0)
            }
        };
        let mut o = Object::new(
            Shape::Path { path },
            StitchKind::OpenFill(kasnak_core::defaults::knockdown_params()),
            thread,
        );
        o.name = "Knockdown".into();
        let id = o.id;
        let t = self
            .design()
            .palette
            .get(thread)
            .map(|t| format!("{} {}", t.name, t.color.to_hex()))
            .unwrap_or_default();
        changes.push(format!(
            "Added a knockdown base under {} (outline + {} mm, open grid, sewn first, thread {t})",
            plural(targets.len(), "object"),
            crate::summary::fmt_num(KNOCKDOWN_MARGIN)
        ));
        cmds.push(Command::AddObject { object: o, index: Some(first) });
        let changed = changes.clone();
        self.commit_labeled(cmds, changes, format!("Knockdown under {}", plural(targets.len(), "object")))?;
        Ok((json!({"ok": true, "changed": changed, "id": self.sid(id)}), None))
    }

    /// D-118: imported stitches become fills, satins and lines (without ids: all of them).
    fn shape_stitches_to_objects(&mut self, args: &Map<String, Value>) -> Outcome {
        let ids = self.ids_or_none(args)?.unwrap_or_default();
        let found = self.engine.convert_stitches(&ids).map_err(|e| e.to_string())?;
        if found.commands.is_empty() {
            return Err("nothing to convert: this needs imported stitches (type 'imported' in list_objects), visible \
                 and unlocked, in which fills, satins or lines can be recognised"
                .into());
        }
        let r = &found.report;
        let line = format!(
            "Converted {} into {}, {} and {}",
            plural(found.objects, "imported object"),
            plural(r.fills, "fill"),
            plural(r.satins, "satin"),
            plural(r.runs + r.triple_runs, "line")
        );
        let kept = r.kept;
        self.commit_labeled(
            found.commands,
            vec![line.clone()],
            kasnak_engine::CONVERT_STITCHES_LABEL.to_string(),
        )?;
        Ok((
            json!({"ok": true, "changed": [line], "pieces_kept_as_stitches": kept,
                "note": "the imported stitches stay in the design, hidden and not sewn"}),
            None,
        ))
    }

    /// SQ-13 reverse sewing direction (the app's `direction.ts`): lines and satin lines run the
    /// other way, satin columns reverse both rails and the rungs, areas swap entry / exit — their
    /// pins when set, else the points where their stitches start and end now become the pins
    /// the other way round. Pins always swap.
    fn shape_reverse(&mut self, args: &Map<String, Value>) -> Outcome {
        let ids = self.ids_arg(args)?;
        let reversible = |o: &Object| match reverse_kind(o) {
            Some(_) => Ok(()),
            None => Err("text and imported stitches cannot be reversed".to_string()),
        };
        let (objs, skipped) = self.shape_targets(&ids, reversible);
        if objs.is_empty() {
            return Err(self.need("reverse needs lines, satin columns or areas", &skipped));
        }
        let mut cmds = Vec::new();
        let mut changes = Vec::new();
        for o in &objs {
            let kind = reverse_kind(o);
            let ends = if kind == Some(Reverse::Area) && o.entry.is_none() && o.exit.is_none() {
                self.engine.object_stitches(o.id).ok().and_then(|s| {
                    let mut it = s.stitches.iter().filter(|c| c.kind == kasnak_core::CmdKind::Stitch);
                    let first = it.next()?.pos();
                    let last = it.next_back().map(|c| c.pos()).unwrap_or(first);
                    Some((first, last))
                })
            } else {
                None
            };
            let out = reverse_object(o, ends);
            if out != *o {
                changes.push(format!(
                    "{}: {}",
                    label(self.design(), o),
                    match kind {
                        Some(Reverse::Area) => "start and end swapped",
                        Some(Reverse::Column) => "column sewn from its other end",
                        _ => "line runs the other way",
                    }
                ));
                cmds.push(Command::UpdateObject { object: out });
            }
        }
        if cmds.is_empty() {
            return Err("nothing to reverse (the objects have no stitches yet)".into());
        }
        let changed = changes.clone();
        let n = cmds.len();
        let label_text = if n == 1 {
            "Reverse sewing direction".to_string()
        } else {
            format!("Reverse sewing direction ({n} objects)")
        };
        self.commit_labeled(cmds, changes, label_text)?;
        Ok((json!({"ok": true, "changed": changed, "skipped": skipped}), None))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Reverse {
    Line,
    Column,
    Area,
}

/// How an object can be reversed (`None`: text, imported stitches).
fn reverse_kind(o: &Object) -> Option<Reverse> {
    match &o.shape {
        Shape::Column { .. } => Some(Reverse::Column),
        Shape::Points { .. } => Some(Reverse::Line),
        Shape::Path { path } if !path.is_closed() => Some(Reverse::Line),
        Shape::Path { .. } => match &o.stitch {
            StitchKind::Run(_) => Some(Reverse::Line),
            StitchKind::Satin(p) if p.centre_line => Some(Reverse::Line),
            _ => Some(Reverse::Area),
        },
        _ => None,
    }
}

/// The same subpath walked backwards (handles swapped); a closed one keeps its first node.
fn reverse_subpath(sp: &SubPath) -> SubPath {
    if sp.nodes.len() < 2 {
        return sp.clone();
    }
    let flipped: Vec<PathNode> =
        sp.nodes.iter().map(|n| PathNode { p: n.p, h_in: n.h_out, h_out: n.h_in, kind: n.kind }).collect();
    let nodes = if sp.closed {
        let mut v = vec![flipped[0]];
        v.extend(flipped[1..].iter().rev().copied());
        v
    } else {
        flipped.into_iter().rev().collect()
    };
    SubPath { nodes, closed: sp.closed }
}

/// Every subpath reversed; open paths also sew their pieces in the opposite order.
fn reverse_path(path: &Path) -> Path {
    let mut subpaths: Vec<SubPath> = path.subpaths.iter().map(reverse_subpath).collect();
    if !path.is_closed() {
        subpaths.reverse();
    }
    Path { subpaths }
}

/// `o` sewn the other way (`ends`: where an area's stitches start and end now, used when it has
/// no pins).
fn reverse_object(o: &Object, ends: Option<(Point, Point)>) -> Object {
    let Some(kind) = reverse_kind(o) else { return o.clone() };
    let mut out = o.clone();
    if kind == Reverse::Area
        && o.entry.is_none()
        && o.exit.is_none()
        && let Some((first, last)) = ends
    {
        out.entry = Some(last);
        out.exit = Some(first);
        return out;
    }
    let had_pins = o.entry.is_some() || o.exit.is_some();
    if had_pins {
        out.entry = o.exit;
        out.exit = o.entry;
    }
    match &o.shape {
        Shape::Column { rail_a, rail_b, rungs } => {
            out.shape = Shape::Column {
                rail_a: reverse_path(rail_a),
                rail_b: reverse_path(rail_b),
                rungs: rungs.iter().rev().copied().collect(),
            };
        }
        Shape::Points { points } => {
            out.shape = Shape::Points { points: points.iter().rev().copied().collect() }
        }
        Shape::Path { path } if kind == Reverse::Line || !had_pins => {
            out.shape = Shape::Path { path: reverse_path(path) };
        }
        _ => {}
    }
    out
}

fn bounds_overlap(a: &Rect, b: &Rect) -> bool {
    !a.is_empty()
        && !b.is_empty()
        && a.min.x <= b.max.x
        && b.min.x <= a.max.x
        && a.min.y <= b.max.y
        && b.min.y <= a.max.y
}

fn capitalised(s: &str) -> String {
    let mut c = s.replace('_', " ");
    if let Some(f) = c.get_mut(0..1) {
        f.make_ascii_uppercase();
    }
    c
}

/// A thread that stands out from `thread` and the fabric (ΔE00 ≥ 15 / ≥ 20), cycling through
/// the palette after `thread` — the app's `borderThread`.
fn border_thread(palette: &[kasnak_core::Thread], thread: usize, fabric: Rgb) -> usize {
    let own = palette.get(thread).map(|t| t.color).unwrap_or(Rgb::new(0, 0, 0));
    for k in 1..palette.len() {
        let i = (thread + k) % palette.len();
        let c = palette[i].color;
        if delta_e(c, own) >= 15.0 && delta_e(c, fabric) >= 20.0 {
            return i;
        }
    }
    thread.min(palette.len().saturating_sub(1))
}
