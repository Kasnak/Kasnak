//! Defaults v5 connectors (D-67): no thread left lying, travel out of sight. Every jump that is
//! not cut is sewn — a direct stitch (≤ 1 mm), hidden travel under stitching sewn after it, or
//! a travel stitch locked on both sides when the gap is too short to cut — and hidden travel
//! never runs over stitching already sewn. Designs of earlier versions plan as before.

use super::*;
use kasnak_core::defaults::{builtin_fabrics, builtin_machines};
use kasnak_core::{
    CmdKind, FillParams, LockSettings, LockStyle, Object, Path, Point, RunParams, Shape, StitchCmd,
    StitchKind,
};

fn p(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

fn line(a: Point, b: Point, step: f64) -> Vec<StitchCmd> {
    let n = (a.dist(b) / step).ceil().max(1.0) as usize;
    (0..=n).map(|k| StitchCmd::stitch(a.lerp(b, k as f64 / n as f64))).collect()
}

/// Back-and-forth locks of 0.7 mm × 3 (easy to recognise in the stream).
fn locked(mut o: Object) -> Object {
    o.locks = LockSettings {
        tie_in: true,
        tie_off: true,
        style: LockStyle::BackAndForth,
        length: 0.7,
        count: 3,
        tie_off_style: None,
        tie_off_length: None,
        tie_off_count: None,
    };
    o
}

fn fill(thread: usize) -> Object {
    let shape = Shape::Path { path: Path::rect(0.0, 0.0, 1.0, 1.0) };
    locked(Object::new(shape, StitchKind::Fill(FillParams::default()), thread))
}

fn run(thread: usize) -> Object {
    let shape = Shape::Path { path: Path::rect(0.0, 0.0, 1.0, 1.0) };
    locked(Object::new(shape, StitchKind::Run(RunParams::default()), thread))
}

/// Rows every 0.5 mm over a `w` × `h` rectangle (a dense area).
fn rows(x: f64, y: f64, w: f64, h: f64) -> Vec<StitchCmd> {
    let mut cmds = Vec::new();
    for r in 0..=(h / 0.5) as usize {
        let yy = y + r as f64 * 0.5;
        if r % 2 == 0 {
            cmds.extend(line(p(x, yy), p(x + w, yy), 2.5));
        } else {
            cmds.extend(line(p(x + w, yy), p(x, yy), 2.5));
        }
    }
    cmds
}

fn design(objects: &[&Object], version: u32) -> Design {
    let mut d = Design::new();
    d.objects = objects.iter().map(|o| (*o).clone()).collect();
    d.settings.defaults_version = version;
    d
}

fn plan_v(d: &Design, list: &[ObjectStitches], reorder: bool) -> StitchPattern {
    let m = builtin_machines().remove(0);
    let f = builtin_fabrics().remove(0);
    let refs: Vec<&ObjectStitches> = list.iter().collect();
    let options = PlanOptions { reorder_within_blocks: reorder, ..PlanOptions::default() };
    plan_with(d, &refs, &PlanContext { machine: &m, fabric: &f }, &options).unwrap()
}

fn count(pat: &StitchPattern, k: CmdKind) -> usize {
    pat.commands.iter().filter(|c| c.kind == k).count()
}

fn stitches(pat: &StitchPattern) -> Vec<Point> {
    pat.commands.iter().filter(|c| c.kind == CmdKind::Stitch).map(|c| c.pos()).collect()
}

/// Every jump inside a colour block follows a cut: no thread is left lying on the fabric.
fn no_thread_left_lying(pat: &StitchPattern) {
    let mut cut = true; // the first move comes before any stitch
    for c in &pat.commands {
        match c.kind {
            CmdKind::Trim | CmdKind::ColorChange | CmdKind::Stop => cut = true,
            CmdKind::Stitch => cut = false,
            CmdKind::Jump => assert!(cut, "uncut jump to {:?}", c.pos()),
            CmdKind::End => {}
        }
    }
}

/// Index of the needle drop at `at`.
fn drop_at(pts: &[Point], at: Point) -> usize {
    pts.iter().position(|q| q.dist(at) < 1e-9).expect("point sewn")
}

/// Before the needle drop at `entry` (after any travel stitches) there is a tie-off (0.7 mm
/// back-and-forth) at `exit`, and the tie-in after `entry` goes 0.7 mm along `dir` and back.
fn assert_locked(pts: &[Point], exit: Point, entry: Point, dir: Point) {
    let k = drop_at(pts, entry);
    let a = entry + dir * 0.7;
    let mut j = k - 1;
    while pts[j].dist(exit) > 0.75 {
        j -= 1;
    }
    assert!(pts[j - 2..=j].iter().all(|q| q.dist(exit) <= 0.75), "tie-off: {:?}", &pts[j - 3..k]);
    assert_eq!(pts[k + 1..k + 4].to_vec(), vec![a, entry, a], "tie-in");
}

#[test]
fn version_5_is_in_the_current_defaults() {
    // New designs plan with v5 (later versions keep it: the gate is `>= 5`).
    const { assert!(kasnak_core::defaults::DEFAULTS_VERSION >= 5) };
    assert_eq!(Design::new().settings.defaults_version, kasnak_core::defaults::DEFAULTS_VERSION);
}

#[test]
fn short_jump_inside_an_object_becomes_a_direct_stitch() {
    let o = run(0);
    let mut cmds = line(p(0.0, 0.0), p(5.0, 0.0), 2.5);
    cmds.push(StitchCmd::jump(p(5.0, 0.6)));
    cmds.extend(line(p(5.0, 0.6), p(0.0, 0.6), 2.5));
    let s = vec![ObjectStitches::new(o.id, cmds)];
    let old = plan_v(&design(&[&o], 4), &s, true);
    assert_eq!(count(&old, CmdKind::Jump), 1, "v4: the 0.6 mm jump stays");
    let new = plan_v(&design(&[&o], 5), &s, true);
    no_thread_left_lying(&new);
    assert_eq!(count(&new, CmdKind::Jump), 0);
    assert_eq!(new.trim_count(), 1);
    // The two halves are joined by one 0.6 mm stitch, no locks.
    let pts = stitches(&new);
    let k = pts.iter().position(|q| q.dist(p(5.0, 0.6)) < 1e-9).unwrap();
    assert!(pts[k - 1].dist(p(5.0, 0.0)) < 1e-9);
    assert_eq!(pts.len(), stitches(&old).len());
}

#[test]
fn short_gap_without_a_hidden_way_is_a_locked_travel_stitch() {
    // Inside an object: a 1.6 mm jump over bare cloth (below the 2 mm trim threshold).
    let o = run(0);
    let mut cmds = line(p(0.0, 0.0), p(5.0, 0.0), 2.5);
    cmds.push(StitchCmd::jump(p(6.6, 0.0)));
    cmds.extend(line(p(6.6, 0.0), p(12.0, 0.0), 2.5));
    let s = vec![ObjectStitches::new(o.id, cmds)];
    let old = plan_v(&design(&[&o], 4), &s, true);
    assert_eq!(count(&old, CmdKind::Jump), 1, "v4: an uncut 1.6 mm jump");
    let new = plan_v(&design(&[&o], 5), &s, true);
    no_thread_left_lying(&new);
    assert_eq!((count(&new, CmdKind::Jump), new.trim_count()), (0, 1), "too short to cut: sewn");
    assert_locked(&stitches(&new), p(5.0, 0.0), p(6.6, 0.0), p(1.0, 0.0));

    // Between objects with travel threshold 0 (no visible travel wanted): the same.
    let (a, b) = (run(0), run(0));
    let s = vec![
        ObjectStitches::new(a.id, line(p(0.0, 0.0), p(5.0, 0.0), 2.5)),
        ObjectStitches::new(b.id, line(p(6.5, 0.0), p(12.0, 0.0), 2.5)),
    ];
    let mut d = design(&[&a, &b], 4);
    d.settings.travel_threshold = 0.0;
    let old = plan_v(&d, &s, false);
    assert_eq!(count(&old, CmdKind::Jump), 1, "v4: an uncut 1.5 mm jump between objects");
    d.settings.defaults_version = 5;
    let new = plan_v(&d, &s, false);
    no_thread_left_lying(&new);
    assert_eq!((count(&new, CmdKind::Jump), new.trim_count()), (0, 1));
    assert_locked(&stitches(&new), p(5.0, 0.0), p(6.5, 0.0), p(1.0, 0.0));
}

#[test]
fn gaps_the_machine_can_cut_are_locked_cuts() {
    // A 5 mm jump with the trim threshold raised to 10 mm: v4 leaves it lying, v5 sews it
    // (locked); at the default threshold it is cut with locks on both sides.
    let o = run(0);
    let mut cmds = line(p(0.0, 0.0), p(5.0, 0.0), 2.5);
    cmds.push(StitchCmd::jump(p(10.0, 0.0)));
    cmds.extend(line(p(10.0, 0.0), p(15.0, 0.0), 2.5));
    let s = vec![ObjectStitches::new(o.id, cmds)];
    let mut d = design(&[&o], 4);
    d.settings.trim_threshold = Some(10.0);
    assert_eq!(count(&plan_v(&d, &s, true), CmdKind::Jump), 1);
    d.settings.defaults_version = 5;
    let new = plan_v(&d, &s, true);
    no_thread_left_lying(&new);
    assert_eq!((count(&new, CmdKind::Jump), new.trim_count()), (0, 1));
    assert_locked(&stitches(&new), p(5.0, 0.0), p(10.0, 0.0), p(1.0, 0.0));
    assert!(new.commands.windows(2).all(|w| w[0].pos().dist(w[1].pos()) <= 2.5 + 1e-9), "travel ≤ 2.5 mm");

    d.settings.trim_threshold = None;
    let cut = plan_v(&d, &s, true);
    no_thread_left_lying(&cut);
    assert_eq!((count(&cut, CmdKind::Jump), cut.trim_count()), (1, 2), "cut + the final trim");
    assert_locked(&stitches(&cut), p(5.0, 0.0), p(10.0, 0.0), p(1.0, 0.0));
}

#[test]
fn travel_hides_under_stitching_sewn_later_only() {
    // Same thread: a big square A, then small squares B (left) and C (right) on top of it.
    // v4 travels B → C over A (sewn, same block); v5 does not travel over stitching already
    // sewn (it would lie on top), so it cuts.
    let (a, b, c) = (fill(0), fill(0), fill(0));
    let mut big = rows(0.0, 0.0, 30.0, 6.0);
    big.reverse(); // ends at (0, 0), next to B
    let s = vec![
        ObjectStitches::new(a.id, big),
        ObjectStitches::new(b.id, rows(1.0, 1.0, 4.0, 4.0)),
        ObjectStitches::new(c.id, rows(25.0, 1.0, 4.0, 4.0)),
    ];
    let old = plan_v(&design(&[&a, &b, &c], 4), &s, false);
    assert_eq!(old.trim_count(), 1, "v4: hidden over A");
    let new = plan_v(&design(&[&a, &b, &c], 5), &s, false);
    no_thread_left_lying(&new);
    assert_eq!(new.trim_count(), 2, "v5: nothing sewn later hides B → C");

    // Sewn B, C, then A: the hop runs under A (sewn later) in both versions.
    let s2 = vec![s[1].clone(), s[2].clone(), s[0].clone()];
    let new = plan_v(&design(&[&b, &c, &a], 5), &s2, false);
    no_thread_left_lying(&new);
    assert_eq!(new.trim_count(), 1, "hidden under A");
}

#[test]
fn travel_hides_inside_the_part_about_to_be_sewn() {
    // One fill in two parts joined by a plain 6 mm jump (as a generator emits it). The second
    // part spans the gap, so the travel runs inside it before it is sewn.
    let o = fill(0);
    let mut cmds = rows(0.0, 0.0, 4.0, 4.0);
    let exit = cmds.last().unwrap().pos();
    let mut second = rows(4.5, 0.0, 12.0, 6.0);
    second.reverse(); // starts at the far corner
    let entry = second[0].pos();
    cmds.push(StitchCmd::jump(entry));
    cmds.extend(second);
    let s = vec![ObjectStitches::new(o.id, cmds)];
    assert!(exit.dist(entry) > 2.0);
    let new = plan_v(&design(&[&o], 5), &s, true);
    no_thread_left_lying(&new);
    assert_eq!((count(&new, CmdKind::Jump), new.trim_count()), (0, 1), "hidden travel, no cut");
    let old = plan_v(&design(&[&o], 4), &s, true);
    assert_eq!(old.trim_count(), 1, "v4 routes it too (over the area)");

    // The same between objects: B's area lies between A's exit and B's entry.
    let (a, b) = (fill(0), fill(0));
    let s = vec![ObjectStitches::new(a.id, rows(0.0, 0.0, 4.0, 4.0)), {
        let mut r = rows(4.5, 0.0, 12.0, 6.0);
        r.reverse(); // starts at the far corner
        ObjectStitches::new(b.id, r)
    }];
    let new = plan_v(&design(&[&a, &b], 5), &s, false);
    no_thread_left_lying(&new);
    assert_eq!(new.trim_count(), 1);
}

#[test]
fn no_thread_left_lying_on_mixed_gaps() {
    // Runs and fills of one thread with gaps from 0.3 to 12 mm, with and without a trimmer:
    // every jump in v5 follows a cut, and every stitch is at most the travel length.
    let mut objects = Vec::new();
    let mut list = Vec::new();
    let mut x = 0.0;
    for (k, gap) in [0.3, 0.8, 1.2, 1.9, 2.0, 2.6, 4.0, 12.0].into_iter().enumerate() {
        let o = if k % 2 == 0 { run(0) } else { fill(0) };
        let mut cmds = line(p(x, 0.0), p(x + 3.0, 0.0), 2.5);
        cmds.push(StitchCmd::jump(p(x + 3.0, gap)));
        cmds.extend(line(p(x + 3.0, gap), p(x, gap), 2.5));
        list.push(ObjectStitches::new(o.id, cmds));
        objects.push(o);
        x += 3.0 + gap;
    }
    let refs: Vec<&Object> = objects.iter().collect();
    let d = design(&refs, 5);
    let pat = plan_v(&d, &list, false);
    no_thread_left_lying(&pat);
    let long: Vec<(Point, Point)> = pat
        .commands
        .windows(2)
        .filter(|w| w[0].kind == CmdKind::Stitch && w[1].kind == CmdKind::Stitch)
        .map(|w| (w[0].pos(), w[1].pos()))
        .filter(|(a, b)| a.dist(*b) > 2.5 + 1e-9)
        .collect();
    assert!(long.is_empty(), "{long:?}");
    let mut m = builtin_machines().remove(0);
    m.trimmer = false;
    let f = builtin_fabrics().remove(0);
    let refs: Vec<&ObjectStitches> = list.iter().collect();
    let pat = plan(&d, &refs, &PlanContext { machine: &m, fabric: &f }).unwrap();
    // Without a trimmer the long jumps are locked on both sides and cut by hand.
    let pts: Vec<(usize, &StitchCmd)> = pat.commands.iter().enumerate().collect();
    for (i, c) in pts.iter().skip(1) {
        if c.kind == CmdKind::Jump && pat.commands[i - 1].kind == CmdKind::Stitch {
            let before: Vec<Point> = pat.commands[i.saturating_sub(4)..*i].iter().map(|c| c.pos()).collect();
            assert!(
                before.iter().enumerate().any(|(j, q)| before[..j].iter().any(|r| r.dist(*q) < 0.15)),
                "jump to {:?} without a tie-off",
                c.pos()
            );
        }
    }
}
