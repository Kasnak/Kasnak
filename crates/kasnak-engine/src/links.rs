//! Linked copies (AR-18 mirror, AR-19 wreath / kaleidoscope, AR-20 array; D-59).
//!
//! A [`Link`] ties copy objects to a source object. Copies are ordinary objects with their own
//! id, name, visibility, lock, connector and sewing position; everything else is rewritten from
//! the source by [`sync_links`], which [`crate::apply_command`] runs after **every** command
//! (inside the same undo step, so an edit of the source and the update of its copies are one
//! step, and previews show the copies following a dragged source):
//!
//! - **shape**: the source's shape with the transform `source.transform` then the copy's
//!   placement (below); entry / exit points and function pins are moved with it;
//! - **stitch settings**: stitch type and parameters, underlay, locks, angle lines, overlap
//!   removal, envelope, guide flag; stitch directions (fill, open fill, motif fill, texture and
//!   fixed satin angles) turn and mirror with the copy, so a mirror copy is a true mirror image;
//! - **thread**: the source's palette slot when `sync_thread` (the default).
//!
//! Placements (copy `k` of `Link::copies`):
//!
//! | kind | copies |
//! |---|---|
//! | `mirror` horizontal / vertical | one: mirrored left–right (x around `centre.x`) / top–bottom |
//! | `mirror` both | three: left–right, top–bottom, both (= 180° turn around `centre`) |
//! | `wreath` | `count − 1`: copy k turned by `k · 360° / count` around `centre`; with `kaleidoscope` every odd copy is also mirrored across the line from `centre` through the source (wedges mirror each other) |
//! | `array` | `rows · cols − 1`, row by row: copy at row r, column c is moved by `(c · dx, r · dy)` (the source is row 0, column 0) |
//!
//! **Pruning.** A link whose source was deleted is removed (its copies stay as independent
//! objects). A deleted copy leaves its place empty: its id in `copies` becomes the nil UUID, so
//! the other copies keep their positions; a link left without copies is removed. A copy that is
//! edited directly is overwritten by the next sync — the UI unlinks first (removes the link or
//! the copy's id from it in the same batch). Links are synced in list order (a copy that is the
//! source of a later link propagates further in the same pass).
//!
//! Designs without links are untouched (D-45).

use kasnak_core::fmath::KMath as _;
use kasnak_core::{
    Affine, Design, FunctionPin, LinkKind, MirrorAxis, Object, ObjectId, Point, Shape, StitchKind,
};
use std::collections::HashSet;

/// Most copies a link produces (larger counts are cut off).
pub const MAX_LINK_COPIES: usize = 1000;

/// Mirror across the line through `c` with unit direction `u`.
fn reflect(c: Point, u: Point) -> Affine {
    let (a, b, d) = (2.0 * u.x * u.x - 1.0, 2.0 * u.x * u.y, 2.0 * u.y * u.y - 1.0);
    // p' = M (p - c) + c
    Affine([a, b, b, d, c.x - (a * c.x + b * c.y), c.y - (b * c.x + d * c.y)])
}

/// Where the source sits (design mm): the centre of its shape's points (nodes, rail nodes,
/// stitches) after its transform; text uses its origin.
pub fn source_anchor(o: &Object) -> Point {
    let mut r = kasnak_core::Rect::EMPTY;
    let mut add = |p: Point| {
        if p.is_finite() {
            r.include(p)
        }
    };
    match &o.shape {
        Shape::Path { path } => path.subpaths.iter().flat_map(|s| &s.nodes).for_each(|n| add(n.p)),
        Shape::Column { rail_a, rail_b, .. } => {
            rail_a.subpaths.iter().chain(&rail_b.subpaths).flat_map(|s| &s.nodes).for_each(|n| add(n.p))
        }
        Shape::Points { points } => points.iter().for_each(|p| add(*p)),
        Shape::Stitches { stitches } => stitches.iter().for_each(|c| add(c.pos())),
        Shape::Text(_) => add(Point::ZERO),
    }
    let c = if r.is_empty() { Point::ZERO } else { r.center() };
    o.transform.apply(c)
}

/// The placement of every copy position of `kind` (design mm, applied after the source's own
/// transform), in the order of `Link::copies`.
pub fn link_placements(kind: &LinkKind, source: &Object) -> Vec<Affine> {
    match kind {
        LinkKind::Mirror { axis, centre } => {
            let c = if centre.is_finite() { *centre } else { Point::ZERO };
            let h = reflect(c, Point::new(0.0, 1.0));
            let v = reflect(c, Point::new(1.0, 0.0));
            match axis {
                MirrorAxis::Horizontal => vec![h],
                MirrorAxis::Vertical => vec![v],
                MirrorAxis::Both => vec![h, v, h.then(&v)],
            }
        }
        LinkKind::Wreath { count, centre, kaleidoscope } => {
            let n = (*count as usize).clamp(1, MAX_LINK_COPIES + 1);
            let c = if centre.is_finite() { *centre } else { Point::ZERO };
            let radial = {
                let d = source_anchor(source) - c;
                if d.length() > 1e-9 { d.normalized() } else { Point::new(0.0, -1.0) }
            };
            let mirror = reflect(c, radial);
            (1..n)
                .map(|k| {
                    let turn = Affine::rotate_about(std::f64::consts::TAU * k as f64 / n as f64, c);
                    if *kaleidoscope && k % 2 == 1 { mirror.then(&turn) } else { turn }
                })
                .collect()
        }
        LinkKind::Array { rows, cols, dx, dy } => {
            let (dx, dy) = (if dx.is_finite() { *dx } else { 0.0 }, if dy.is_finite() { *dy } else { 0.0 });
            let mut out = Vec::new();
            'grid: for r in 0..*rows as usize {
                for c in 0..*cols as usize {
                    if r == 0 && c == 0 {
                        continue;
                    }
                    if out.len() >= MAX_LINK_COPIES {
                        break 'grid;
                    }
                    out.push(Affine::translate(c as f64 * dx, r as f64 * dy));
                }
            }
            out
        }
    }
}

/// A stitch direction (degrees, clockwise on screen) seen through the linear part of `t`.
fn turn_angle(deg: f64, t: &Affine) -> f64 {
    if !deg.is_finite() {
        return deg;
    }
    let a = deg.to_radians();
    let d = t.apply_vector(Point::new(a.k_cos(), a.k_sin()));
    if d.length() < 1e-12 { deg } else { d.y.k_atan2(d.x).to_degrees() }
}

/// Turn / mirror the stitch directions of `stitch` with the placement `t`.
fn turn_stitch(stitch: &mut StitchKind, t: &Affine) {
    let [a, b, c, d, _, _] = t.0;
    if a == 1.0 && b == 0.0 && c == 0.0 && d == 1.0 {
        return; // a pure move (arrays)
    }
    match stitch {
        StitchKind::Fill(p) => {
            p.angle_deg = turn_angle(p.angle_deg, t);
            if let Some(tex) = &mut p.texture {
                tex.angle_deg = turn_angle(tex.angle_deg, t);
            }
        }
        StitchKind::Satin(p) => p.angle_deg = p.angle_deg.map(|x| turn_angle(x, t)),
        StitchKind::OpenFill(p) => p.angle_deg = turn_angle(p.angle_deg, t),
        StitchKind::MotifFill(p) => p.angle_deg = turn_angle(p.angle_deg, t),
        StitchKind::Tartan(p) => p.angle_deg = turn_angle(p.angle_deg, t),
        _ => {}
    }
}

/// The copy object `copy` rewritten from `source` with placement `t`.
pub fn copy_from(source: &Object, t: &Affine, copy: &Object, sync_thread: bool) -> Object {
    let mut o = source.clone();
    o.id = copy.id;
    o.name = copy.name.clone();
    o.visible = copy.visible;
    o.locked = copy.locked;
    o.connector = copy.connector;
    if !sync_thread {
        o.thread = copy.thread;
    }
    o.transform = source.transform.then(t);
    o.entry = source.entry.map(|p| t.apply(p));
    o.exit = source.exit.map(|p| t.apply(p));
    o.pins = source.pins.iter().map(|p| FunctionPin { at: t.apply(p.at), kind: p.kind }).collect();
    turn_stitch(&mut o.stitch, t);
    o
}

/// Prune links of deleted objects and rewrite every copy from its source (see the module
/// docs). Does nothing when the design has no links.
pub fn sync_links(design: &mut Design) {
    let _maths = kasnak_core::fmath::Scope::for_version(design.settings.defaults_version);
    if design.links.is_empty() {
        return;
    }
    let ids: HashSet<ObjectId> = design.objects.iter().map(|o| o.id).collect();
    let mut links = std::mem::take(&mut design.links);
    links.retain_mut(|l| {
        if !ids.contains(&l.source) {
            return false;
        }
        for c in &mut l.copies {
            if !c.is_nil() && (*c == l.source || !ids.contains(c)) {
                *c = ObjectId::nil();
            }
        }
        l.copies.iter().any(|c| !c.is_nil())
    });
    for l in &links {
        let Some(source) = design.object(l.source).cloned() else { continue };
        let placements = link_placements(&l.kind, &source);
        for (id, t) in l.copies.iter().zip(&placements) {
            if id.is_nil() {
                continue;
            }
            let Some(slot) = design.object_mut(*id) else { continue };
            let updated = copy_from(&source, t, slot, l.sync_thread);
            if *slot != updated {
                *slot = updated;
            }
        }
    }
    design.links = links;
}

#[cfg(test)]
mod tests {
    use super::*;
    use kasnak_core::{FillParams, Link, Path};

    fn obj() -> Object {
        let mut o = Object::new(
            Shape::Path { path: Path::rect(10.0, -2.0, 6.0, 4.0) },
            StitchKind::Fill(FillParams { angle_deg: 30.0, ..Default::default() }),
            1,
        );
        o.pins.push(FunctionPin { at: Point::new(12.0, 0.0), kind: kasnak_core::PinKind::Trim });
        o
    }

    fn close(a: Point, b: Point) -> bool {
        a.dist(b) < 1e-9
    }

    #[test]
    fn mirror_and_wreath_placements() {
        let s = obj();
        let h = link_placements(&LinkKind::Mirror { axis: MirrorAxis::Horizontal, centre: Point::ZERO }, &s);
        assert_eq!(h.len(), 1);
        assert!(close(h[0].apply(Point::new(13.0, 1.0)), Point::new(-13.0, 1.0)));
        let both =
            link_placements(&LinkKind::Mirror { axis: MirrorAxis::Both, centre: Point::new(1.0, 1.0) }, &s);
        assert_eq!(both.len(), 3);
        assert!(close(both[2].apply(Point::new(3.0, 4.0)), Point::new(-1.0, -2.0)));
        let w = link_placements(&LinkKind::Wreath { count: 4, centre: Point::ZERO, kaleidoscope: false }, &s);
        assert_eq!(w.len(), 3);
        // Quarter turn clockwise on screen (Y down): +x goes to +y.
        assert!(close(w[0].apply(Point::new(13.0, 0.0)), Point::new(0.0, 13.0)));
        let k = link_placements(&LinkKind::Wreath { count: 4, centre: Point::ZERO, kaleidoscope: true }, &s);
        // The odd copy is mirrored across the source's radial line (the x axis) first.
        assert!(close(k[0].apply(Point::new(13.0, 1.0)), Point::new(1.0, 13.0)));
        assert!(k[0].determinant() < 0.0 && k[1].determinant() > 0.0);
        let a = link_placements(&LinkKind::Array { rows: 2, cols: 3, dx: 10.0, dy: 5.0 }, &s);
        assert_eq!(a.len(), 5);
        assert!(close(a[4].apply(Point::ZERO), Point::new(20.0, 5.0)));
    }

    #[test]
    fn sync_rewrites_copies_and_prunes() {
        let s = obj();
        let mut c1 = Object::new(Shape::Points { points: vec![] }, StitchKind::Manual, 3).with_name("copy");
        c1.connector = kasnak_core::Connector::Trim;
        let c2 = Object::new(Shape::Points { points: vec![] }, StitchKind::Manual, 3);
        let mut d = Design::new();
        d.objects = vec![s.clone(), c1.clone(), c2.clone()];
        d.links.push(Link {
            id: kasnak_core::GroupId::new_v4(),
            source: s.id,
            copies: vec![c1.id, c2.id],
            kind: LinkKind::Mirror { axis: MirrorAxis::Both, centre: Point::ZERO },
            sync_thread: true,
        });
        sync_links(&mut d);
        let a = d.object(c1.id).unwrap();
        assert_eq!(a.name, "copy");
        assert_eq!(a.connector, kasnak_core::Connector::Trim);
        assert_eq!(a.thread, 1);
        assert_eq!(a.shape, s.shape);
        assert!(close(a.transform.apply(Point::new(13.0, 0.0)), Point::new(-13.0, 0.0)));
        assert!(close(a.pins[0].at, Point::new(-12.0, 0.0)));
        // Mirrored left–right: 30° rows become 150° (= -30° mod 180).
        let StitchKind::Fill(p) = &a.stitch else { panic!() };
        assert!(
            ((p.angle_deg - 150.0).abs() < 1e-9) || ((p.angle_deg + 210.0).abs() < 1e-9),
            "{}",
            p.angle_deg
        );
        // Syncing again changes nothing.
        let before = d.clone();
        sync_links(&mut d);
        assert_eq!(d, before);
        // Delete copy 1: its place is kept empty; copy 2 stays at its position.
        d.objects.retain(|o| o.id != c1.id);
        sync_links(&mut d);
        assert_eq!(d.links[0].copies, vec![ObjectId::nil(), c2.id]);
        // Delete the source: the link goes, the copy stays.
        d.objects.retain(|o| o.id != s.id);
        sync_links(&mut d);
        assert!(d.links.is_empty());
        assert!(d.object(c2.id).is_some());
    }
}
