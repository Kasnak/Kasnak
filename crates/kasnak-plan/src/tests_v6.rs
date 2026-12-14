//! Defaults v6: a connection shows only when it is short. At most 1.25 × the travel threshold of
//! hidden travel may show, travel hides under narrow satins too, and it may run along run lines
//! still to be sewn. Older designs plan as before.

use super::*;
use kasnak_core::defaults::{builtin_fabrics, builtin_machines};
use kasnak_core::{CmdKind, FillParams, Object, Path, Point, RunParams, Shape, StitchCmd, StitchKind};

fn p(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

fn line(pts: &[Point], step: f64) -> Vec<StitchCmd> {
    let mut out = vec![StitchCmd::stitch(pts[0])];
    for w in pts.windows(2) {
        let n = (w[0].dist(w[1]) / step).ceil().max(1.0) as usize;
        out.extend((1..=n).map(|k| StitchCmd::stitch(w[0].lerp(w[1], k as f64 / n as f64))));
    }
    out
}

/// Rows every 0.4 mm over a `w` × `h` rectangle, ending at its top-left corner.
fn rows(x: f64, y: f64, w: f64, h: f64) -> Vec<StitchCmd> {
    let mut cmds = Vec::new();
    for r in 0..=(h / 0.4) as usize {
        let yy = y + h - r as f64 * 0.4;
        let (a, b) = if r % 2 == 0 { (p(x + w, yy), p(x, yy)) } else { (p(x, yy), p(x + w, yy)) };
        cmds.extend(line(&[a, b], 2.5));
    }
    cmds
}

fn object(stitch: StitchKind, thread: usize) -> Object {
    Object::new(Shape::Path { path: Path::rect(0.0, 0.0, 1.0, 1.0) }, stitch, thread)
}

fn fill(thread: usize) -> Object {
    object(StitchKind::Fill(FillParams::default()), thread)
}

fn run(thread: usize) -> Object {
    object(StitchKind::Run(RunParams::default()), thread)
}

/// A (a 20 × 8 mm area), then B (x 2–6) and C (from `c0`) on it, B's exit and C's entry facing
/// each other across A.
fn facing(a: &Object, b: &Object, c: &Object, c0: f64) -> Vec<ObjectStitches> {
    let mut bs = rows(2.0, 2.0, 4.0, 4.0);
    bs.push(StitchCmd::stitch(p(5.8, 4.0)));
    let mut cs = vec![StitchCmd::stitch(p(c0 + 0.2, 4.0))];
    cs.extend(rows(c0, 2.0, 4.0, 4.0));
    vec![
        ObjectStitches::new(a.id, rows(0.0, 0.0, 20.0, 8.0)),
        ObjectStitches::new(b.id, bs),
        ObjectStitches::new(c.id, cs),
    ]
}

fn plan_v(objects: &[&Object], list: &[ObjectStitches], version: u32) -> StitchPattern {
    let mut d = Design::new();
    d.objects = objects.iter().map(|o| (*o).clone()).collect();
    d.settings.defaults_version = version;
    let m = builtin_machines().remove(0);
    let f = builtin_fabrics().remove(0);
    let refs: Vec<&ObjectStitches> = list.iter().collect();
    let options = PlanOptions { reorder_within_blocks: false, ..PlanOptions::default() };
    plan_with(&d, &refs, &PlanContext { machine: &m, fabric: &f }, &options).unwrap()
}

fn no_jump_uncut(pat: &StitchPattern) {
    let mut cut = true;
    for c in &pat.commands {
        match c.kind {
            CmdKind::Trim | CmdKind::ColorChange | CmdKind::Stop => cut = true,
            CmdKind::Stitch => cut = false,
            CmdKind::Jump => assert!(cut, "uncut jump to {:?}", c.pos()),
            CmdKind::End => {}
        }
    }
}

#[test]
fn version_6_is_released() {
    // Defaults v7 (D-103) changed fills only; the v6 planner rules stay as they are.
    assert_eq!(crate::planner::HIDDEN_TRAVEL_VERSION, 6);
    const { assert!(kasnak_core::defaults::DEFAULTS_VERSION >= 6) };
}

#[test]
fn hidden_travel_shows_at_most_one_and_a_quarter_thresholds() {
    // A (thread 1) is sewn first; B and C (thread 0) lie on it. B → C runs over A for about
    // 3.7 mm: v5 travelled (up to 2 × 2 mm may show), v6 cuts (up to 2.5 mm).
    let (a, b, c) = (fill(1), fill(0), fill(0));
    let s = facing(&a, &b, &c, 9.5);
    let old = plan_v(&[&a, &b, &c], &s, 5);
    let new = plan_v(&[&a, &b, &c], &s, 6);
    no_jump_uncut(&new);
    assert_eq!(new.trim_count(), old.trim_count() + 1, "B → C cut instead of travelled over A");
    // About 2 mm over A: short enough to show in both.
    let s = facing(&a, &b, &c, 7.8);
    let old = plan_v(&[&a, &b, &c], &s, 5);
    let new = plan_v(&[&a, &b, &c], &s, 6);
    no_jump_uncut(&new);
    assert_eq!(new.trim_count(), old.trim_count(), "travelled");
}

#[test]
fn travel_hides_under_a_narrow_satin_sewn_later() {
    // B → C (thread 0, 6 mm apart) and then D (thread 1): a 0.8 mm wide column over the gap.
    // The coarse v5 grid finds no inner cells in so narrow a band; v6 travels under it.
    let (b, c, d) = (fill(0), fill(0), fill(1));
    let mut column = Vec::new();
    for k in 0..=40 {
        let x = 3.0 + k as f64 * 0.25;
        column.push(StitchCmd::stitch(p(x, if k % 2 == 0 { 1.6 } else { 2.4 })));
    }
    let s = vec![
        ObjectStitches::new(b.id, {
            let mut r = rows(0.0, 0.0, 4.0, 4.0);
            r.push(StitchCmd::stitch(p(3.5, 2.0)));
            r
        }),
        ObjectStitches::new(c.id, {
            let mut r = vec![StitchCmd::stitch(p(9.5, 2.0))];
            r.extend(rows(9.0, 0.0, 4.0, 4.0));
            r
        }),
        ObjectStitches::new(d.id, column),
    ];
    let old = plan_v(&[&b, &c, &d], &s, 5);
    let new = plan_v(&[&b, &c, &d], &s, 6);
    no_jump_uncut(&new);
    assert_eq!(new.trim_count() + 1, old.trim_count(), "hidden under the column: one cut fewer");
}

#[test]
fn travel_runs_along_a_line_sewn_later() {
    // Runs A and B (thread 0) 4 mm apart; a later run L (thread 1) bends from A's end to B's
    // start. v6 travels along L (it is sewn on top); v5 cuts.
    let (a, mut b, l) = (run(0), run(0), run(1));
    b.entry = Some(p(9.0, 0.0)); // keeps B's direction (no turning round)
    let bend = [p(5.0, 0.0), p(7.0, 2.0), p(9.0, 0.0)];
    let s = vec![
        ObjectStitches::new(a.id, line(&[p(0.0, 0.0), p(5.0, 0.0)], 2.0)),
        ObjectStitches::new(b.id, line(&[p(9.0, 0.0), p(14.0, 0.0)], 2.0)),
        ObjectStitches::new(l.id, line(&bend, 1.0)),
    ];
    let old = plan_v(&[&a, &b, &l], &s, 5);
    let new = plan_v(&[&a, &b, &l], &s, 6);
    no_jump_uncut(&new);
    assert_eq!(new.trim_count() + 1, old.trim_count());
    // Every needle drop between A and B lies on L.
    let pts: Vec<Point> =
        new.commands.iter().filter(|c| c.kind == CmdKind::Stitch).map(|c| c.pos()).collect();
    let (i, j) = (
        pts.iter().position(|q| q.dist(p(5.0, 0.0)) < 1e-9).unwrap(),
        pts.iter().position(|q| q.dist(p(9.0, 0.0)) < 1e-9).unwrap(),
    );
    let on_l = |q: Point| (q.x - 7.0).abs() + q.y <= 2.0 + 1e-6 && q.y >= -1e-6;
    let away: Vec<&Point> = pts[i..=j].iter().filter(|q| !on_l(**q) && q.dist(p(5.0, 0.0)) > 1.2).collect();
    assert!(away.is_empty(), "off the line: {away:?}");
}
