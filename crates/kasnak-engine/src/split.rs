//! Split an object at a point (SM-04): `Engine::split_object_at`.
//!
//! The object keeps its id, name and place and becomes the **first** part; the second part is a
//! new object (same settings, name + " (2)") inserted right after it, in the same group and
//! branch unit. One undo step ("Split object"). The point is taken in design coordinates and
//! the cut happens in the object's own shape coordinates, so its transform, stitch angles and
//! settings are unchanged.
//!
//! | shape / stitch | cut |
//! |---|---|
//! | paths sewn along the line (runs, motif runs, satin centre lines / border loops, open paths of any kind) | at the point of the path nearest to the given point (Bézier segments are split exactly, de Casteljau); a closed line is opened at its first node, so part 1 runs from there to the point and part 2 from the point back round |
//! | satin columns (`Shape::Column`) | both rails at their points nearest to the given point; rungs go to the part they lie in |
//! | areas (fill, contour, appliqué, stipple, cross, open fill, motif fill, automatic satin of a closed path) | `shaping::knife` along a straight line through the point: **across** the stitch direction for fills and fill-like kinds (fill rows: `angle_deg` without angle lines, else the stitches at the point), **along** the stitch at the point for satins and appliqués (which cuts the column across). Pieces on one side of the line form part 1 (the side where the object starts sewing), the others part 2 |
//! | manual points | at the nearest point (shared by both parts) |
//! | imported stitches | at the nearest needle drop (shared by both parts) |
//! | text | not supported (convert the text to objects first) |
//!
//! Pins, entry and exit points go to the part they lie on (nearest).

use crate::{Engine, shaping};
use kasnak_core::fmath::KMath as _;
use kasnak_core::{
    Affine, Command, Design, Error, Object, ObjectId, Path, PathNode, Point, Result, Shape, StitchCmd,
    StitchKind, SubPath,
};

/// Samples per Bézier segment for the nearest-point search (refined afterwards).
const SAMPLES: usize = 48;

fn cubic(p0: Point, c1: Point, c2: Point, p3: Point, t: f64) -> Point {
    let u = 1.0 - t;
    let a = u * u * u;
    let b = 3.0 * u * u * t;
    let c = 3.0 * u * t * t;
    let d = t * t * t;
    Point::new(a * p0.x + b * c1.x + c * c2.x + d * p3.x, a * p0.y + b * c1.y + c * c2.y + d * p3.y)
}

/// The segments of a subpath as `(start node, end node)` indices (closed: the closing one too).
fn segments(sp: &SubPath) -> Vec<(usize, usize)> {
    let n = sp.nodes.len();
    let count = if sp.closed && n > 1 { n } else { n.saturating_sub(1) };
    (0..count).map(|i| (i, (i + 1) % n)).collect()
}

fn controls(sp: &SubPath, seg: (usize, usize)) -> (Point, Point, Point, Point) {
    let (a, b) = (&sp.nodes[seg.0], &sp.nodes[seg.1]);
    (a.p, a.h_out.unwrap_or(a.p), b.h_in.unwrap_or(b.p), b.p)
}

/// The point of `path` nearest to `p`: `(subpath, segment, t, point, distance)`.
fn nearest_on_path(path: &Path, p: Point) -> Option<(usize, usize, f64, Point, f64)> {
    let mut best: Option<(usize, usize, f64, Point, f64)> = None;
    for (si, sp) in path.subpaths.iter().enumerate() {
        for (k, seg) in segments(sp).into_iter().enumerate() {
            let (p0, c1, c2, p3) = controls(sp, seg);
            let mut bt = 0.0;
            let mut bd = f64::INFINITY;
            for s in 0..=SAMPLES {
                let t = s as f64 / SAMPLES as f64;
                let d = cubic(p0, c1, c2, p3, t).dist(p);
                if d < bd {
                    bd = d;
                    bt = t;
                }
            }
            // Golden-section refinement around the best sample.
            let (mut lo, mut hi) =
                ((bt - 1.0 / SAMPLES as f64).max(0.0), (bt + 1.0 / SAMPLES as f64).min(1.0));
            for _ in 0..40 {
                let m1 = lo + (hi - lo) * 0.382;
                let m2 = lo + (hi - lo) * 0.618;
                if cubic(p0, c1, c2, p3, m1).dist(p) < cubic(p0, c1, c2, p3, m2).dist(p) {
                    hi = m2;
                } else {
                    lo = m1;
                }
            }
            let t = 0.5 * (lo + hi);
            let q = cubic(p0, c1, c2, p3, t);
            let d = q.dist(p);
            if best.is_none_or(|b| d < b.4) {
                best = Some((si, k, t, q, d));
            }
        }
        if sp.nodes.len() == 1 {
            let d = sp.nodes[0].p.dist(p);
            if best.is_none_or(|b| d < b.4) {
                best = Some((si, 0, 0.0, sp.nodes[0].p, d));
            }
        }
    }
    best
}

/// The open node list of a subpath (a closed one opened at its first node: the first node is
/// repeated at the end, with the closing segment's handles).
fn opened(sp: &SubPath) -> Vec<PathNode> {
    let mut nodes = sp.nodes.clone();
    if sp.closed && !nodes.is_empty() {
        let mut first = nodes[0];
        first.h_out = None;
        nodes[0].h_in = None;
        nodes.push(first);
    }
    nodes
}

/// Split an open node list at segment `seg`, parameter `t`: `(before, after)`, sharing the cut
/// point.
fn split_nodes(nodes: &[PathNode], seg: usize, t: f64) -> (Vec<PathNode>, Vec<PathNode>) {
    let (a, b) = (nodes[seg], nodes[seg + 1]);
    let line = a.h_out.is_none() && b.h_in.is_none();
    let (p0, c1, c2, p3) = (a.p, a.h_out.unwrap_or(a.p), b.h_in.unwrap_or(b.p), b.p);
    let mut first: Vec<PathNode> = nodes[..=seg].to_vec();
    let mut second: Vec<PathNode> = Vec::with_capacity(nodes.len() - seg);
    if line {
        // Same parameter as the search (a straight segment as a cubic with handles on its ends).
        let m = cubic(p0, c1, c2, p3, t);
        first.push(PathNode::corner(m));
        second.push(PathNode::corner(m));
        second.extend_from_slice(&nodes[seg + 1..]);
    } else {
        // de Casteljau.
        let p01 = p0.lerp(c1, t);
        let p12 = c1.lerp(c2, t);
        let p23 = c2.lerp(p3, t);
        let p012 = p01.lerp(p12, t);
        let p123 = p12.lerp(p23, t);
        let m = p012.lerp(p123, t);
        if let Some(last) = first.last_mut() {
            last.h_out = Some(p01);
        }
        first.push(PathNode { p: m, h_in: Some(p012), h_out: None, kind: kasnak_core::NodeKind::Corner });
        second.push(PathNode { p: m, h_in: None, h_out: Some(p123), kind: kasnak_core::NodeKind::Corner });
        let mut rest = nodes[seg + 1..].to_vec();
        rest[0].h_in = Some(p23);
        second.extend(rest);
    }
    (first, second)
}

/// Split `path` (shape coordinates) at its point nearest to `p` along the line.
fn split_path_line(path: &Path, p: Point) -> Result<(Path, Path)> {
    let (si, seg, t, _, _) =
        nearest_on_path(path, p).ok_or_else(|| Error::Invalid("the object has no path to split".into()))?;
    let nodes = opened(&path.subpaths[si]);
    if nodes.len() < 2 {
        return Err(Error::Invalid("the path is too short to split".into()));
    }
    let (a, b) = split_nodes(&nodes, seg, t);
    let len = |v: &[PathNode]| v.windows(2).map(|w| w[0].p.dist(w[1].p)).sum::<f64>();
    if len(&a) < 1e-6 || len(&b) < 1e-6 {
        return Err(Error::Invalid("the point is at an end of the line; nothing to split".into()));
    }
    let mut first = Path { subpaths: path.subpaths[..si].to_vec() };
    first.subpaths.push(SubPath { nodes: a, closed: false });
    let mut second = Path { subpaths: vec![SubPath { nodes: b, closed: false }] };
    second.subpaths.extend(path.subpaths[si + 1..].iter().cloned());
    Ok((first, second))
}

/// Path parameter `(subpath, segment, t)` for ordering points along a rail.
fn rail_param(path: &Path, p: Point) -> (usize, usize, f64) {
    nearest_on_path(path, p).map(|(s, k, t, _, _)| (s, k, t)).unwrap_or((0, 0, 0.0))
}

fn lex_less(a: (usize, usize, f64), b: (usize, usize, f64)) -> bool {
    (a.0, a.1) < (b.0, b.1) || ((a.0, a.1) == (b.0, b.1) && a.2 < b.2)
}

/// Is the stitch kind sewn along its path (a line) rather than over an area?
fn is_line(o: &Object) -> bool {
    match &o.stitch {
        StitchKind::Run(_) | StitchKind::MotifRun(_) | StitchKind::Manual | StitchKind::Imported => true,
        StitchKind::Satin(s) => {
            s.centre_line || !matches!(&o.shape, Shape::Path { path } if path.is_closed())
        }
        _ => !matches!(&o.shape, Shape::Path { path } if path.is_closed()),
    }
}

/// Stitch direction (unit vector, design mm) of the object's stitch nearest to `p`.
fn stitch_direction(stitches: &[StitchCmd], p: Point) -> Option<Point> {
    let mut best: Option<(f64, Point)> = None;
    for w in stitches.windows(2) {
        if w[0].kind != kasnak_core::CmdKind::Stitch || w[1].kind != kasnak_core::CmdKind::Stitch {
            continue;
        }
        let (a, b) = (w[0].pos(), w[1].pos());
        let len = a.dist(b);
        if len < 0.3 {
            continue;
        }
        let d = crate::geometry::dist_to_segment(p, a, b);
        if best.is_none_or(|x| d < x.0) {
            best = Some((d, (b - a).normalized()));
        }
    }
    best.map(|b| b.1)
}

/// The two objects of a split (part 1 keeps the id).
fn split_object(object: &Object, at: Point, stitches: Option<&[StitchCmd]>) -> Result<(Object, Object)> {
    if !at.is_finite() {
        return Err(Error::Invalid("the split point is not a finite point".into()));
    }
    let to_shape = object.transform.inverse();
    let local = to_shape.map(|t| t.apply(at)).unwrap_or(at);
    let mut first = object.clone();
    let mut second = object.clone();
    second.id = ObjectId::new_v4();
    second.name = if object.name.is_empty() { String::new() } else { format!("{} (2)", object.name) };
    // Pins, entry and exit go to the nearer part (decided below by `nearer_second`).
    #[allow(clippy::needless_late_init)] // set by every shape arm below
    let nearer_second: Box<dyn Fn(Point) -> bool>;
    match &object.shape {
        Shape::Text(_) => {
            return Err(Error::Unsupported("convert the text to objects before splitting it".into()));
        }
        Shape::Points { points } => {
            let k = nearest_index(points.iter().copied(), local).ok_or_else(empty)?;
            if k == 0 || k + 1 >= points.len() {
                return Err(Error::Invalid(
                    "the point is at an end of the stitching; nothing to split".into(),
                ));
            }
            first.shape = Shape::Points { points: points[..=k].to_vec() };
            second.shape = Shape::Points { points: points[k..].to_vec() };
            let (a, b) = (points[..=k].to_vec(), points[k..].to_vec());
            nearer_second = Box::new(move |q| dist_points(&b, q) < dist_points(&a, q));
        }
        Shape::Stitches { stitches: cmds } => {
            let k = nearest_index(
                cmds.iter().map(|c| {
                    if c.kind == kasnak_core::CmdKind::Stitch {
                        c.pos()
                    } else {
                        Point::new(f64::INFINITY, 0.0)
                    }
                }),
                local,
            )
            .ok_or_else(empty)?;
            let before = cmds[..k].iter().filter(|c| c.kind == kasnak_core::CmdKind::Stitch).count();
            let after = cmds[k + 1..].iter().filter(|c| c.kind == kasnak_core::CmdKind::Stitch).count();
            if before == 0 || after == 0 {
                return Err(Error::Invalid(
                    "the point is at an end of the stitching; nothing to split".into(),
                ));
            }
            first.shape = Shape::Stitches { stitches: cmds[..=k].to_vec() };
            second.shape = Shape::Stitches { stitches: cmds[k..].to_vec() };
            let a: Vec<Point> = cmds[..=k].iter().map(|c| c.pos()).collect();
            let b: Vec<Point> = cmds[k..].iter().map(|c| c.pos()).collect();
            nearer_second = Box::new(move |q| dist_points(&b, q) < dist_points(&a, q));
        }
        Shape::Column { rail_a, rail_b, rungs } => {
            let (a1, a2) = split_path_line(rail_a, local)?;
            let (b1, b2) = split_path_line(rail_b, local)?;
            let cut = rail_param(rail_a, local);
            let (mut r1, mut r2) = (Vec::new(), Vec::new());
            for r in rungs {
                if lex_less(rail_param(rail_a, r[0]), cut) { r1.push(*r) } else { r2.push(*r) }
            }
            first.shape = Shape::Column { rail_a: a1, rail_b: b1, rungs: r1 };
            second.shape = Shape::Column { rail_a: a2, rail_b: b2, rungs: r2 };
            let t = object.transform;
            let rail = rail_a.clone();
            nearer_second = Box::new(move |q| {
                let q = t.inverse().map(|i| i.apply(q)).unwrap_or(q);
                !lex_less(rail_param(&rail, q), cut)
            });
        }
        Shape::Path { path } if is_line(object) => {
            let (a, b) = split_path_line(path, local)?;
            first.shape = Shape::Path { path: a.clone() };
            second.shape = Shape::Path { path: b.clone() };
            let t = object.transform;
            nearer_second = Box::new(move |q| {
                let q = t.inverse().map(|i| i.apply(q)).unwrap_or(q);
                let da = nearest_on_path(&a, q).map(|x| x.4).unwrap_or(f64::INFINITY);
                let db = nearest_on_path(&b, q).map(|x| x.4).unwrap_or(f64::INFINITY);
                db < da
            });
        }
        Shape::Path { path } => {
            // An area: knife along a line through the point, in design coordinates.
            let design_path = path.transform(&object.transform);
            let fill_angle = match &object.stitch {
                StitchKind::Fill(f) if object.angle_lines.is_empty() && f.radial_centre.is_none() => {
                    let a = f.angle_deg.to_radians();
                    Some(Point::new(a.k_cos(), a.k_sin()))
                }
                _ => None,
            };
            let along = matches!(object.stitch, StitchKind::Satin(_) | StitchKind::Applique(_));
            let dir = fill_angle
                .or_else(|| stitches.and_then(|s| stitch_direction(s, at)))
                .unwrap_or(Point::new(1.0, 0.0));
            let cut_dir = if along { dir } else { dir.perp() };
            let b = design_path.bounds();
            let reach = b.width().k_hypot(b.height()) + 10.0 + b.center().dist(at);
            let line = [at - cut_dir * reach, at + cut_dir * reach];
            let pieces = shaping::knife(&design_path, &line, 0.0)?;
            let side = move |q: Point| cut_dir.cross(q - at) > 0.0;
            let start = stitches
                .and_then(|s| s.iter().find(|c| c.kind == kasnak_core::CmdKind::Stitch))
                .map(|c| c.pos())
                .unwrap_or(b.min);
            let first_side = side(start);
            let (mut one, mut two) = (Path::new(), Path::new());
            for piece in pieces {
                // The point farthest from the cut tells the side: the middle of a cut-off corner's box
                // lies on the cut itself.
                let off = |q: &Point| cut_dir.cross(*q - at).abs();
                let far = piece
                    .flatten(0.1)
                    .into_iter()
                    .flat_map(|l| l.points)
                    .max_by(|p, q| off(p).total_cmp(&off(q)))
                    .unwrap_or(at);
                if side(far) == first_side {
                    one.subpaths.extend(piece.subpaths);
                } else {
                    two.subpaths.extend(piece.subpaths);
                }
            }
            if one.is_empty() || two.is_empty() {
                return Err(Error::Invalid("the cut through this point does not split the object".into()));
            }
            let back = |p: Path| match to_shape {
                Some(inv) => p.transform(&inv),
                None => p,
            };
            if to_shape.is_none() {
                first.transform = Affine::IDENTITY;
                second.transform = Affine::IDENTITY;
            }
            first.shape = Shape::Path { path: back(one) };
            second.shape = Shape::Path { path: back(two) };
            nearer_second = Box::new(move |q| side(q) != first_side);
        }
    }
    first.pins.retain(|p| !nearer_second(p.at));
    second.pins.retain(|p| nearer_second(p.at));
    match object.entry {
        Some(q) if nearer_second(q) => first.entry = None,
        _ => second.entry = None,
    }
    match object.exit {
        Some(q) if !nearer_second(q) => second.exit = None,
        _ => first.exit = None,
    }
    Ok((first, second))
}

fn empty() -> Error {
    Error::Invalid("the object has no stitching to split".into())
}

fn nearest_index(points: impl Iterator<Item = Point>, p: Point) -> Option<usize> {
    let mut best: Option<(f64, usize)> = None;
    for (k, q) in points.enumerate() {
        let d = q.dist(p);
        if d.is_finite() && best.is_none_or(|b| d < b.0) {
            best = Some((d, k));
        }
    }
    best.map(|b| b.1)
}

fn dist_points(points: &[Point], p: Point) -> f64 {
    points.windows(2).map(|w| crate::geometry::dist_to_segment(p, w[0], w[1])).fold(f64::INFINITY, f64::min)
}

/// The commands that split `id` at `at` (see the module docs), as one batch.
pub(crate) fn split_commands(
    design: &Design,
    id: ObjectId,
    at: Point,
    stitches: Option<&[StitchCmd]>,
) -> Result<Command> {
    let object = design.object(id).ok_or_else(|| Error::Invalid(format!("no object {id}")))?;
    let index = design.object_index(id).unwrap_or(design.objects.len());
    let (first, second) = split_object(object, at, stitches)?;
    let new_id = second.id;
    let mut commands = vec![
        Command::UpdateObject { object: first },
        Command::AddObject { object: second, index: Some(index + 1) },
    ];
    if design.groups.iter().any(|g| g.members.contains(&id)) {
        let mut groups = design.groups.clone();
        for g in &mut groups {
            if let Some(k) = g.members.iter().position(|m| *m == id) {
                g.members.insert(k + 1, new_id);
            }
        }
        commands.push(Command::SetGroups { groups });
    }
    if design.branches.iter().any(|b| b.members.contains(&id)) {
        let mut branches = design.branches.clone();
        for b in &mut branches {
            if let Some(k) = b.members.iter().position(|m| *m == id) {
                b.members.insert(k + 1, new_id);
            }
        }
        commands.push(Command::SetBranches { branches });
    }
    Ok(Command::Batch { commands, label: "Split object".into() })
}

impl Engine {
    /// Split object `id` in two at `point` (SM-04; see `split.rs`). One undo step; returns the
    /// id of the new second part.
    pub fn split_object_at(&mut self, id: ObjectId, point: Point) -> Result<ObjectId> {
        let _maths = self.maths();
        let stitches = self.object_stitches(id).ok();
        let design = self.design_arc();
        let cmd = split_commands(&design, id, point, stitches.as_ref().map(|s| s.stitches.as_slice()))?;
        let new_id = match &cmd {
            Command::Batch { commands, .. } => commands.iter().find_map(|c| match c {
                Command::AddObject { object, .. } => Some(object.id),
                _ => None,
            }),
            _ => None,
        };
        self.apply(cmd)?;
        new_id.ok_or_else(|| Error::Other("split produced no object".into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kasnak_core::{FillParams, RunParams};

    fn p(x: f64, y: f64) -> Point {
        Point::new(x, y)
    }

    #[test]
    fn open_and_curved_paths_split_exactly() {
        let mut o = Object::new(
            Shape::Path { path: Path::polyline(&[p(0.0, 0.0), p(10.0, 0.0), p(10.0, 10.0)], false) },
            StitchKind::Run(RunParams::default()),
            0,
        );
        o.transform = Affine::translate(5.0, 0.0);
        let (a, b) = split_object(&o, p(15.0, 4.0), None).unwrap();
        let Shape::Path { path: pa } = &a.shape else { panic!() };
        let Shape::Path { path: pb } = &b.shape else { panic!() };
        assert!(pa.subpaths[0].nodes.last().unwrap().p.dist(p(10.0, 4.0)) < 1e-6);
        assert_eq!(pb.subpaths[0].nodes[0].p, pa.subpaths[0].nodes.last().unwrap().p);
        assert_eq!(a.transform, o.transform);
        // A circle (closed, curved) run: opened at its first node, both halves curved.
        let c = Object::new(
            Shape::Path { path: Path::ellipse(0.0, 0.0, 10.0, 10.0) },
            StitchKind::Run(RunParams::default()),
            0,
        );
        let (a, b) = split_object(&c, p(-12.0, 0.0), None).unwrap();
        let (Shape::Path { path: pa }, Shape::Path { path: pb }) = (&a.shape, &b.shape) else { panic!() };
        let la: f64 = pa.flatten(0.01).iter().map(|l| l.length()).sum();
        let lb: f64 = pb.flatten(0.01).iter().map(|l| l.length()).sum();
        assert!((la - lb).abs() < 0.05, "{la} {lb}");
        assert!((la + lb - 2.0 * std::f64::consts::PI * 10.0).abs() < 0.1);
    }

    #[test]
    fn a_slanted_fill_is_cut_anywhere() {
        let o = Object::new(
            Shape::Path { path: Path::rect(0.0, 0.0, 30.0, 30.0) },
            StitchKind::Fill(FillParams { angle_deg: 45.0, ..Default::default() }),
            0,
        );
        for x in [3.0, 8.0, 14.0, 22.0, 27.0] {
            let (a, b) = split_object(&o, p(x, x), None).unwrap();
            let area = |o: &Object| {
                let Shape::Path { path } = &o.shape else { panic!() };
                path.flatten(0.01).iter().map(|l| l.signed_area().abs()).sum::<f64>()
            };
            let corner = if x < 15.0 { 2.0 * x * x } else { 2.0 * (30.0 - x) * (30.0 - x) };
            let (small, large) = (area(&a).min(area(&b)), area(&a).max(area(&b)));
            assert!(
                (small - corner).abs() < 0.1 && (small + large - 900.0).abs() < 0.1,
                "{x}: {small} {large}"
            );
        }
    }

    #[test]
    fn fills_are_cut_across_their_rows() {
        let o = Object::new(
            Shape::Path { path: Path::rect(0.0, 0.0, 20.0, 10.0) },
            StitchKind::Fill(FillParams { angle_deg: 0.0, ..Default::default() }),
            0,
        );
        let (a, b) = split_object(&o, p(8.0, 5.0), None).unwrap();
        let (Shape::Path { path: pa }, Shape::Path { path: pb }) = (&a.shape, &b.shape) else { panic!() };
        let (ba, bb) = (pa.bounds(), pb.bounds());
        // Horizontal rows → vertical cut at x = 8.
        assert!((ba.max.x - 8.0).abs() < 1e-3 || (bb.max.x - 8.0).abs() < 1e-3, "{ba:?} {bb:?}");
        assert!((ba.width() + bb.width() - 20.0).abs() < 1e-3);
        assert_ne!(a.id, b.id);
        let t = Object::new(Shape::Text(Default::default()), StitchKind::Fill(FillParams::default()), 0);
        assert!(split_object(&t, p(0.0, 0.0), None).is_err());
    }
}
