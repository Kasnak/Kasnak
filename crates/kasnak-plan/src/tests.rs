//! Planner and sequencer tests.

use super::*;
use kasnak_core::defaults::{builtin_fabrics, builtin_machines};
use kasnak_core::{
    CmdKind, FillParams, LockSettings, LockStyle, Object, Path, Point, RunParams, Shape, StitchCmd,
    StitchKind,
};

fn machine() -> MachineProfile {
    builtin_machines().remove(0)
}

fn fabric() -> FabricProfile {
    builtin_fabrics().remove(0)
}

/// The lock settings these tests were written for: the defaults before D-48 (back-and-forth,
/// 0.7 mm × 3, the same tie-off), as stored in every object saved before wave K2.
fn legacy_locks() -> LockSettings {
    LockSettings {
        tie_in: true,
        tie_off: true,
        style: LockStyle::BackAndForth,
        length: 0.7,
        count: 3,
        tie_off_style: None,
        tie_off_length: None,
        tie_off_count: None,
    }
}

fn no_locks() -> LockSettings {
    LockSettings { tie_in: false, tie_off: false, style: LockStyle::None, ..Default::default() }
}

fn obj(thread: usize, kind: StitchKind) -> Object {
    let mut o = Object::new(Shape::Path { path: Path::rect(0.0, 0.0, 1.0, 1.0) }, kind, thread);
    o.locks = no_locks();
    o
}

fn fill(thread: usize) -> Object {
    obj(thread, StitchKind::Fill(FillParams::default()))
}

fn run(thread: usize) -> Object {
    obj(thread, StitchKind::Run(RunParams::default()))
}

/// Straight line of stitches from `a` to `b`, spaced at most `step`.
fn line(a: Point, b: Point, step: f64) -> Vec<StitchCmd> {
    let n = (a.dist(b) / step).ceil().max(1.0) as usize;
    (0..=n).map(|k| StitchCmd::stitch(a.lerp(b, k as f64 / n as f64))).collect()
}

fn p(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

fn run_plan(design: &Design, stitches: &[ObjectStitches], m: &MachineProfile) -> StitchPattern {
    let f = fabric();
    let refs: Vec<&ObjectStitches> = stitches.iter().collect();
    plan(design, &refs, &PlanContext { machine: m, fabric: &f }).unwrap()
}

fn kinds(pattern: &StitchPattern, k: CmdKind) -> usize {
    pattern.commands.iter().filter(|c| c.kind == k).count()
}

/// Invariants every plan must satisfy.
fn check_invariants(pattern: &StitchPattern) {
    assert!(pattern.commands.iter().all(|c| c.x.is_finite() && c.y.is_finite()), "non-finite command");
    if pattern.commands.is_empty() {
        assert!(pattern.threads.is_empty());
        return;
    }
    assert_eq!(pattern.commands.last().unwrap().kind, CmdKind::End);
    assert_eq!(kinds(pattern, CmdKind::End), 1);
    assert_eq!(pattern.threads.len(), pattern.color_change_count() + 1);
    let mut pos = Point::ZERO;
    let mut last: Option<CmdKind> = None;
    for c in &pattern.commands {
        match c.kind {
            CmdKind::Stitch => {
                if last == Some(CmdKind::Stitch) {
                    assert!(pos.dist(c.pos()) >= 0.01, "zero-length stitch at {:?}", c.pos());
                }
                pos = c.pos();
            }
            CmdKind::Jump => {
                assert!(pos.dist(c.pos()) >= 0.01, "zero-length jump at {:?}", c.pos());
                pos = c.pos();
            }
            _ => assert!(c.pos().dist(pos) < 1e-9, "non-move command not at current position"),
        }
        last = Some(c.kind);
    }
}

fn two_objects(
    a: Object,
    sa: Vec<StitchCmd>,
    b: Object,
    sb: Vec<StitchCmd>,
) -> (Design, Vec<ObjectStitches>) {
    let mut d = Design::new();
    let stitches = vec![ObjectStitches::new(a.id, sa), ObjectStitches::new(b.id, sb)];
    d.objects = vec![a, b];
    (d, stitches)
}

#[test]
fn empty_input_gives_empty_pattern() {
    let d = Design::new();
    let pat = run_plan(&d, &[], &machine());
    assert!(pat.commands.is_empty());
    assert!(pat.threads.is_empty());
    // Objects without stitches are ignored too.
    let o = fill(0);
    let pat = run_plan(&d, &[ObjectStitches::new(o.id, vec![])], &machine());
    assert!(pat.commands.is_empty());
}

#[test]
fn direct_stitch_for_small_gap() {
    let (d, s) = two_objects(
        fill(0),
        line(p(0.0, 0.0), p(5.0, 0.0), 2.5),
        fill(0),
        line(p(5.6, 0.0), p(10.0, 0.0), 2.5),
    );
    let pat = run_plan(&d, &s, &machine());
    check_invariants(&pat);
    assert_eq!(pat.jump_count(), 0);
    assert_eq!(pat.trim_count(), 1, "only the final trim");
    assert!(pat.commands.iter().any(|c| c.kind == CmdKind::Stitch && c.pos().dist(p(5.6, 0.0)) < 1e-9));
    assert_eq!(pat.stitch_count(), s[0].stitch_count() + s[1].stitch_count());
}

#[test]
fn travel_run_within_threshold() {
    let (mut d, s) = two_objects(
        fill(0),
        line(p(0.0, 0.0), p(5.0, 0.0), 2.5),
        fill(0),
        line(p(13.0, 0.0), p(20.0, 0.0), 2.5),
    );
    d.settings.travel_threshold = 10.0;
    let pat = run_plan(&d, &s, &machine());
    check_invariants(&pat);
    assert_eq!(pat.jump_count(), 0);
    assert_eq!(pat.trim_count(), 1);
    // Every stitch (including the travel) is at most 3 mm.
    let st: Vec<Point> = pat.commands.iter().filter(|c| c.kind == CmdKind::Stitch).map(|c| c.pos()).collect();
    assert!(st.windows(2).all(|w| w[0].dist(w[1]) <= TRAVEL_STITCH_MAX + 1e-9));
    assert!(pat.stitch_count() > s[0].stitch_count() + s[1].stitch_count(), "travel stitches added");
}

#[test]
fn jump_and_trim_beyond_threshold() {
    let mut a = fill(0);
    a.locks = legacy_locks();
    let mut b = fill(0);
    b.locks = legacy_locks();
    let (d, s) =
        two_objects(a, line(p(0.0, 0.0), p(5.0, 0.0), 2.5), b, line(p(10.0, 0.0), p(20.0, 0.0), 2.5));
    let pat = run_plan(&d, &s, &machine());
    check_invariants(&pat);
    assert_eq!(pat.jump_count(), 1);
    assert_eq!(pat.trim_count(), 2);
    let ji = pat.commands.iter().position(|c| c.kind == CmdKind::Jump).unwrap();
    assert_eq!(pat.commands[ji - 1].kind, CmdKind::Trim);
    // Tie-off before the trim: back and forth near the exit (5, 0).
    let before: Vec<Point> = pat.commands[ji - 4..ji - 1].iter().map(|c| c.pos()).collect();
    assert!(before.iter().all(|q| q.dist(p(5.0, 0.0)) <= 0.7 + 1e-9 && q.x <= 5.0 + 1e-9), "{before:?}");
    // Tie-in after the jump: needle drop at (10, 0) then locks along the first segment.
    let after: Vec<Point> = pat.commands[ji + 1..ji + 5].iter().map(|c| c.pos()).collect();
    assert_eq!(after, vec![p(10.0, 0.0), p(10.7, 0.0), p(10.0, 0.0), p(10.7, 0.0)]);
}

#[test]
fn trim_threshold_setting_overrides_machine() {
    let (mut d, s) = two_objects(
        fill(0),
        line(p(0.0, 0.0), p(5.0, 0.0), 2.5),
        fill(0),
        line(p(10.0, 0.0), p(20.0, 0.0), 2.5),
    );
    d.settings.defaults_version = 4; // v5 sews jumps it does not cut (D-67, tests_v5.rs)
    d.settings.trim_threshold = Some(10.0);
    let pat = run_plan(&d, &s, &machine());
    check_invariants(&pat);
    assert_eq!(pat.jump_count(), 1);
    assert_eq!(pat.trim_count(), 1, "5 mm jump below the 10 mm design threshold: no trim");
    d.settings.trim_threshold = Some(4.0);
    let pat = run_plan(&d, &s, &machine());
    assert_eq!(pat.trim_count(), 2);
}

#[test]
fn no_trims_without_trimmer_but_locks_remain() {
    let mut a = fill(0);
    a.locks = legacy_locks();
    let mut b = fill(1);
    b.locks = legacy_locks();
    let (d, s) =
        two_objects(a, line(p(0.0, 0.0), p(5.0, 0.0), 2.5), b, line(p(30.0, 0.0), p(40.0, 0.0), 2.5));
    let mut m = machine();
    m.trimmer = false;
    let pat = run_plan(&d, &s, &m);
    check_invariants(&pat);
    assert_eq!(pat.trim_count(), 0);
    assert_eq!(pat.color_change_count(), 1);
    // Tie-in (3) at the start, tie-off (3) before the color change, tie-in (3) after it and
    // tie-off (3) at the end.
    assert_eq!(pat.stitch_count(), s[0].stitch_count() + s[1].stitch_count() + 12);
}

#[test]
fn color_blocks_and_threads() {
    let mut d = Design::new();
    d.settings.sew_as_listed = Some(true); // blocks as listed (colour grouping: below)
    let threads = [0usize, 0, 2, 2, 0];
    let mut stitches = Vec::new();
    for (k, t) in threads.iter().enumerate() {
        let o = fill(*t);
        let x = k as f64 * 20.0;
        stitches.push(ObjectStitches::new(o.id, line(p(x, 0.0), p(x + 10.0, 0.0), 2.5)));
        d.objects.push(o);
    }
    let pat = run_plan(&d, &stitches, &machine());
    check_invariants(&pat);
    assert_eq!(pat.threads.len(), 3);
    assert_eq!(pat.threads[0], d.palette[0]);
    assert_eq!(pat.threads[1], d.palette[2]);
    assert_eq!(pat.threads[2], d.palette[0]);
    assert_eq!(pat.color_change_count(), 2);
    assert_eq!(pat.stop_count(), 0, "thread changes never use Stop");
    assert_eq!(pat.color_blocks().len(), 3);
    for (i, c) in pat.commands.iter().enumerate() {
        if c.kind == CmdKind::ColorChange {
            assert_eq!(pat.commands[i - 1].kind, CmdKind::Trim, "trim before color change");
        }
    }
}

#[test]
fn color_blocks_match_the_plan() {
    let mut d = Design::new();
    d.settings.sew_as_listed = Some(true);
    d.palette.push(d.palette[0].clone()); // index 10 = same thread as index 0
    let threads = [0usize, 10, 2, 2, 0, 3];
    let mut stitches = Vec::new();
    for (k, t) in threads.iter().enumerate() {
        let o = fill(*t);
        let x = k as f64 * 20.0;
        // Object 3 has no needle drop: it is in no block.
        let s =
            if k == 3 { vec![StitchCmd::jump(p(x, 0.0))] } else { line(p(x, 0.0), p(x + 10.0, 0.0), 2.5) };
        stitches.push(ObjectStitches::new(o.id, s));
        d.objects.push(o);
    }
    let refs: Vec<&ObjectStitches> = stitches.iter().collect();
    let blocks = color_blocks(&d, &refs);
    assert_eq!(blocks, vec![vec![0, 1], vec![2], vec![4], vec![5]]);
    let pat = run_plan(&d, &stitches, &machine());
    assert_eq!(pat.threads.len(), blocks.len());
    // Grouped (defaults 6): object 4 joins the first block.
    d.settings.sew_as_listed = None;
    let blocks = color_blocks(&d, &refs);
    assert_eq!(blocks, vec![vec![0, 1, 4], vec![2], vec![5]]);
    assert_eq!(run_plan(&d, &stitches, &machine()).threads.len(), blocks.len());
    assert!(color_blocks(&d, &[]).is_empty());
}

#[test]
fn identical_threads_share_a_block() {
    let mut d = Design::new();
    d.palette.push(d.palette[0].clone()); // index 10 = same thread as index 0
    let a = fill(0);
    let b = fill(10);
    let s = vec![
        ObjectStitches::new(a.id, line(p(0.0, 0.0), p(5.0, 0.0), 2.5)),
        ObjectStitches::new(b.id, line(p(20.0, 0.0), p(25.0, 0.0), 2.5)),
    ];
    d.objects = vec![a, b];
    let pat = run_plan(&d, &s, &machine());
    assert_eq!(pat.threads.len(), 1);
    assert_eq!(pat.color_change_count(), 0);
}

#[test]
fn locks_at_start_and_end() {
    let mut d = Design::new();
    let mut o = fill(0);
    o.locks = legacy_locks();
    let s = vec![ObjectStitches::new(o.id, line(p(0.0, 0.0), p(10.0, 0.0), 2.5))];
    d.objects = vec![o];
    let pat = run_plan(&d, &s, &machine());
    check_invariants(&pat);
    let pts: Vec<Point> = pat.commands.iter().map(|c| c.pos()).collect();
    // Starts at the origin (= entry): no jump, needle drop + 3 lock stitches.
    assert_eq!(&pts[..5], &[p(0.0, 0.0), p(0.7, 0.0), p(0.0, 0.0), p(0.7, 0.0), p(2.5, 0.0)]);
    let n = pts.len();
    // ... last stitch (10,0), tie-off back along the last segment, trim, end.
    assert_eq!(&pts[n - 6..n - 2], &[p(10.0, 0.0), p(9.3, 0.0), p(10.0, 0.0), p(9.3, 0.0)]);
    assert_eq!(pat.commands[n - 2].kind, CmdKind::Trim);
    assert_eq!(pat.stitch_count(), 5 + 6);
    // Lock stitches never leave the object's stitch area.
    let b = s[0].bounds().inflate(1e-9);
    assert!(pat.commands.iter().filter(|c| c.kind == CmdKind::Stitch).all(|c| b.contains(c.pos())));
}

#[test]
fn lock_count_length_and_none() {
    let mut d = Design::new();
    let mut o = fill(0);
    o.locks = LockSettings {
        tie_in: true,
        tie_off: false,
        style: LockStyle::BackAndForth,
        length: 1.0,
        count: 2,
        tie_off_style: None,
        tie_off_length: None,
        tie_off_count: None,
    };
    let s = vec![ObjectStitches::new(o.id, line(p(1.0, 1.0), p(11.0, 1.0), 2.5))];
    d.objects = vec![o.clone()];
    let pat = run_plan(&d, &s, &machine());
    let pts: Vec<Point> = pat.commands.iter().map(|c| c.pos()).collect();
    assert_eq!(pat.commands[0].kind, CmdKind::Jump);
    assert_eq!(&pts[1..4], &[p(1.0, 1.0), p(2.0, 1.0), p(1.0, 1.0)]);
    assert_eq!(pat.stitch_count(), s[0].stitch_count() + 2);

    o.locks.style = LockStyle::None;
    o.locks.tie_off = true;
    d.objects = vec![o];
    let pat = run_plan(&d, &s, &machine());
    assert_eq!(pat.stitch_count(), s[0].stitch_count());
}

#[test]
fn triangle_locks_stay_inside() {
    let mut d = Design::new();
    let mut o = obj(0, StitchKind::Satin(Default::default()));
    o.locks = LockSettings { style: LockStyle::Triangle, ..legacy_locks() };
    // Zig-zag column 3 mm wide.
    let mut cmds = Vec::new();
    for k in 0..20 {
        let x = k as f64 * 0.4;
        cmds.push(StitchCmd::stitch(p(x, if k % 2 == 0 { 0.0 } else { 3.0 })));
    }
    let s = vec![ObjectStitches::new(o.id, cmds)];
    d.objects = vec![o];
    let pat = run_plan(&d, &s, &machine());
    check_invariants(&pat);
    assert_eq!(pat.stitch_count(), s[0].stitch_count() + 6);
    let b = s[0].bounds().inflate(1e-6);
    assert!(pat.commands.iter().filter(|c| c.kind == CmdKind::Stitch).all(|c| b.contains(c.pos())));
}

#[test]
fn stops_are_kept_with_locks_and_trims() {
    let mut d = Design::new();
    let mut o = obj(0, StitchKind::Applique(Default::default()));
    o.locks = legacy_locks();
    let mut cmds = line(p(0.0, 0.0), p(10.0, 0.0), 2.5);
    cmds.push(StitchCmd::new(10.0, 0.0, CmdKind::Stop));
    cmds.extend(line(p(10.0, 0.0), p(10.0, 10.0), 2.5));
    let s = vec![ObjectStitches::new(o.id, cmds)];
    d.objects = vec![o];
    let pat = run_plan(&d, &s, &machine());
    check_invariants(&pat);
    assert_eq!(pat.stop_count(), 1);
    assert_eq!(pat.color_change_count(), 0);
    let si = pat.commands.iter().position(|c| c.kind == CmdKind::Stop).unwrap();
    assert_eq!(pat.commands[si - 1].kind, CmdKind::Trim);
    // Tie-off before the trim.
    assert!(pat.commands[si - 4..si - 1].iter().all(|c| c.kind == CmdKind::Stitch));
    // Back to the stop position (the tie-off ended inside the last segment), needle drop and
    // tie-in after the stop.
    assert_eq!(pat.commands[si + 1].kind, CmdKind::Jump);
    let after: Vec<Point> = pat.commands[si + 2..si + 6].iter().map(|c| c.pos()).collect();
    assert_eq!(after, vec![p(10.0, 0.0), p(10.0, 0.7), p(10.0, 0.0), p(10.0, 0.7)]);
}

#[test]
fn junk_is_removed() {
    let mut d = Design::new();
    let o = fill(0);
    let cmds = vec![
        StitchCmd::stitch(p(1.0, 1.0)),
        StitchCmd::stitch(p(1.0, 1.0)),
        StitchCmd::new(f64::NAN, 1.0, CmdKind::Stitch),
        StitchCmd::new(2.0, f64::INFINITY, CmdKind::Jump),
        StitchCmd::stitch(p(3.0, 1.0)),
        StitchCmd::new(3.0, 1.0, CmdKind::Jump),
        StitchCmd::new(3.0, 1.0, CmdKind::ColorChange),
        StitchCmd::new(3.0, 1.0, CmdKind::End),
        StitchCmd::stitch(p(5.0, 1.0)),
    ];
    let s = vec![ObjectStitches::new(o.id, cmds)];
    d.objects = vec![o];
    let pat = run_plan(&d, &s, &machine());
    check_invariants(&pat);
    assert_eq!(pat.stitch_count(), 3);
    assert_eq!(pat.color_change_count(), 0);
}

#[test]
fn runs_are_reversed_when_shorter() {
    let a = fill(0);
    let b = run(0);
    let sa = line(p(0.0, 0.0), p(10.0, 0.0), 2.5);
    let sb = line(p(30.0, 0.0), p(10.8, 0.0), 2.5);
    let (d, s) = two_objects(a.clone(), sa.clone(), b.clone(), sb.clone());
    let pat = run_plan(&d, &s, &machine());
    check_invariants(&pat);
    assert_eq!(pat.jump_count(), 0, "reversed run connects directly");
    assert_eq!(pat.stitch_count(), s[0].stitch_count() + s[1].stitch_count());

    // A pinned entry keeps the direction.
    let mut b2 = b.clone();
    b2.entry = Some(p(30.0, 0.0));
    let (d, s) = two_objects(a.clone(), sa.clone(), b2, sb.clone());
    let pat = run_plan(&d, &s, &machine());
    assert_eq!(pat.jump_count(), 1);

    // Fills are never reversed.
    let (d, s) = two_objects(a, sa, fill(0), sb);
    let pat = run_plan(&d, &s, &machine());
    assert_eq!(pat.jump_count(), 1);
}

#[test]
fn internal_long_jumps_get_trims_except_imported() {
    let mut cmds = line(p(0.0, 0.0), p(5.0, 0.0), 2.5);
    cmds.push(StitchCmd::jump(p(20.0, 0.0)));
    cmds.extend(line(p(20.0, 0.0), p(25.0, 0.0), 2.5));
    let mut d = Design::new();
    let o = fill(0);
    let s = vec![ObjectStitches::new(o.id, cmds.clone())];
    d.objects = vec![o];
    let pat = run_plan(&d, &s, &machine());
    check_invariants(&pat);
    assert_eq!(pat.trim_count(), 2);

    let mut d = Design::new();
    let o = obj(0, StitchKind::Imported);
    let s = vec![ObjectStitches::new(o.id, cmds)];
    d.objects = vec![o];
    let pat = run_plan(&d, &s, &machine());
    check_invariants(&pat);
    assert_eq!(pat.trim_count(), 1, "imported stitches are sewn as-is");
    assert_eq!(pat.jump_count(), 1);
}

#[test]
fn unknown_objects_are_still_planned() {
    let d = Design::new();
    let s = vec![ObjectStitches::new(uuid_like(), line(p(0.0, 0.0), p(5.0, 0.0), 2.5))];
    let pat = run_plan(&d, &s, &machine());
    check_invariants(&pat);
    assert_eq!(pat.threads, vec![d.palette[0].clone()]);
}

fn uuid_like() -> ObjectId {
    Object::new(Shape::Points { points: vec![] }, StitchKind::Manual, 0).id
}

// ----- auto-sequence -----------------------------------------------------------------------

fn square(o: &Object, x: f64, y: f64, size: f64) -> ObjectStitches {
    let mut cmds = Vec::new();
    let rows = (size / 0.5) as usize;
    for r in 0..=rows {
        let yy = y + r as f64 * 0.5;
        if r % 2 == 0 {
            cmds.extend(line(p(x, yy), p(x + size, yy), 2.5));
        } else {
            cmds.extend(line(p(x + size, yy), p(x, yy), 2.5));
        }
    }
    ObjectStitches::new(o.id, cmds)
}

fn color_changes(d: &Design, order: &[ObjectId]) -> usize {
    let t: Vec<usize> = order.iter().map(|id| d.object(*id).unwrap().thread).collect();
    t.windows(2).filter(|w| w[0] != w[1]).count()
}

#[test]
fn auto_sequence_groups_colors_without_overlap() {
    let mut d = Design::new();
    let mut s = Vec::new();
    for (k, t) in [2usize, 3, 2, 3, 2, 3].iter().enumerate() {
        let o = fill(*t);
        s.push(square(&o, k as f64 * 20.0, 0.0, 10.0));
        d.objects.push(o);
    }
    let refs: Vec<&ObjectStitches> = s.iter().collect();
    let order = auto_sequence(&d, &refs);
    assert_eq!(order.len(), 6);
    assert_eq!(color_changes(&d, &order), 1);
    let mut sorted = order.clone();
    sorted.sort();
    let mut ids: Vec<ObjectId> = d.objects.iter().map(|o| o.id).collect();
    ids.sort();
    assert_eq!(sorted, ids);
}

#[test]
fn auto_sequence_respects_layering() {
    let mut d = Design::new();
    let big_red = fill(2);
    let blue_on_top = fill(3);
    let small_red = fill(2);
    let s = [
        square(&big_red, 0.0, 0.0, 20.0),
        square(&blue_on_top, 5.0, 5.0, 10.0),
        square(&small_red, 40.0, 0.0, 5.0),
    ];
    d.objects = vec![big_red.clone(), blue_on_top.clone(), small_red.clone()];
    let refs: Vec<&ObjectStitches> = s.iter().collect();
    let order = auto_sequence(&d, &refs);
    let pos = |id: ObjectId| order.iter().position(|x| *x == id).unwrap();
    assert!(pos(blue_on_top.id) > pos(big_red.id));
    assert_eq!(color_changes(&d, &order), 1);

    // A chain red → blue → red stacked on each other cannot be regrouped.
    let mut d = Design::new();
    let a = fill(2);
    let b = fill(3);
    let c = fill(2);
    let s = [square(&a, 0.0, 0.0, 20.0), square(&b, 2.0, 2.0, 16.0), square(&c, 4.0, 4.0, 12.0)];
    d.objects = vec![a.clone(), b.clone(), c.clone()];
    let refs: Vec<&ObjectStitches> = s.iter().collect();
    assert_eq!(auto_sequence(&d, &refs), vec![a.id, b.id, c.id]);
}

#[test]
fn auto_sequence_keeps_same_color_layering() {
    // A same-colored border on top of its fill must stay after the fill.
    let mut d = Design::new();
    let border = run(2);
    let fill_obj = fill(2);
    let far = fill(2);
    let s = [
        square(&fill_obj, 0.0, 0.0, 10.0),
        ObjectStitches::new(border.id, line(p(0.0, 0.0), p(10.0, 0.0), 2.5)),
        square(&far, 50.0, 50.0, 5.0),
    ];
    d.objects = vec![fill_obj.clone(), border.clone(), far.clone()];
    let refs: Vec<&ObjectStitches> = s.iter().collect();
    let order = auto_sequence(&d, &refs);
    let pos = |id: ObjectId| order.iter().position(|x| *x == id).unwrap();
    assert!(pos(border.id) > pos(fill_obj.id));
}

#[test]
fn auto_sequence_keeps_invisible_and_unstitched_slots() {
    let mut d = Design::new();
    let mut s = Vec::new();
    for (k, t) in [2usize, 3, 2, 3].iter().enumerate() {
        let o = fill(*t);
        s.push(square(&o, k as f64 * 20.0, 0.0, 10.0));
        d.objects.push(o);
    }
    let mut hidden = fill(5);
    hidden.visible = false;
    d.objects.insert(1, hidden.clone());
    let failed = fill(6); // no stitches (e.g. generation failed)
    d.objects.insert(3, failed.clone());
    let refs: Vec<&ObjectStitches> = s.iter().collect();
    let order = auto_sequence(&d, &refs);
    assert_eq!(order.len(), 6);
    assert_eq!(order[1], hidden.id);
    assert_eq!(order[3], failed.id);
    let visible: Vec<ObjectId> =
        order.iter().copied().filter(|id| *id != hidden.id && *id != failed.id).collect();
    assert_eq!(color_changes(&d, &visible), 1);
}

#[test]
fn auto_sequence_reduces_travel_within_a_color() {
    let mut d = Design::new();
    let mut s = Vec::new();
    // Same color, zig-zagging far apart in the original order.
    for x in [0.0, 80.0, 10.0, 70.0, 20.0, 60.0, 30.0, 50.0, 40.0] {
        let o = fill(2);
        s.push(square(&o, x, 0.0, 4.0));
        d.objects.push(o);
    }
    let refs: Vec<&ObjectStitches> = s.iter().collect();
    let order = auto_sequence(&d, &refs);
    let travel = |order: &[ObjectId]| -> f64 {
        let mut total = 0.0;
        for w in order.windows(2) {
            let a = s.iter().find(|x| x.object == w[0]).unwrap().exit().unwrap();
            let b = s.iter().find(|x| x.object == w[1]).unwrap().entry().unwrap();
            total += a.dist(b);
        }
        total
    };
    let original: Vec<ObjectId> = d.objects.iter().map(|o| o.id).collect();
    assert!(travel(&order) < travel(&original) * 0.5, "{} vs {}", travel(&order), travel(&original));
}

#[test]
fn auto_sequence_small_inputs() {
    let d = Design::new();
    assert!(auto_sequence(&d, &[]).is_empty());
    let mut d = Design::new();
    let o = fill(0);
    d.objects.push(o.clone());
    assert_eq!(auto_sequence(&d, &[]), vec![o.id]);
}

/// The badge of the Zigzag head-to-head: navy fill, gold rim on its edge, white star on the
/// fill, gold text on the fill beside the star (touching neither the rim nor the star).
fn badge() -> (Design, Vec<ObjectStitches>) {
    let mut d = Design::new();
    let (navy, rim, star, text) = (fill(3), run(5), fill(1), fill(5));
    let s = vec![
        square(&navy, 0.0, 0.0, 40.0),
        ObjectStitches::new(rim.id, line(p(0.0, 0.0), p(40.0, 0.0), 2.0)),
        square(&star, 15.0, 15.0, 10.0),
        square(&text, 5.0, 30.0, 6.0),
    ];
    d.objects = vec![navy, rim, star, text];
    (d, s)
}

#[test]
fn planning_groups_colors_where_layering_allows() {
    let (mut d, s) = badge();
    let m = machine();
    let grouped = run_plan(&d, &s, &m);
    check_invariants(&grouped);
    // navy → gold (rim + text) → white: one colour change fewer than listed.
    assert_eq!(grouped.color_change_count(), 2, "{:?}", grouped.threads);
    assert_eq!(grouped.threads[1], d.palette[5]);
    let refs: Vec<&ObjectStitches> = s.iter().collect();
    assert_eq!(color_blocks(&d, &refs), vec![vec![0], vec![1, 3], vec![2]]);

    // "Sew exactly as listed", and designs from before defaults 6, keep the listed order.
    d.settings.sew_as_listed = Some(true);
    assert_eq!(run_plan(&d, &s, &m).color_change_count(), 3);
    assert_eq!(color_blocks(&d, &refs).len(), 4);
    d.settings.sew_as_listed = None;
    d.settings.defaults_version = 5;
    assert_eq!(run_plan(&d, &s, &m).color_change_count(), 3);
    d.settings.sew_as_listed = Some(false);
    assert_eq!(run_plan(&d, &s, &m).color_change_count(), 2);
}

#[test]
fn planning_groups_colors_only_without_overlap() {
    // The gold text now lies on the white star: it must stay after it.
    let (d, mut s) = badge();
    s[3] = square(&d.objects[3], 18.0, 18.0, 4.0);
    assert_eq!(run_plan(&d, &s, &machine()).color_change_count(), 3);

    // An explicit connector keeps its object and the next one in place.
    let (mut d, s) = badge();
    d.objects[2].connector = kasnak_core::Connector::Stop;
    assert_eq!(run_plan(&d, &s, &machine()).color_change_count(), 3);
}

/// 100k stitches across 200 objects must plan well under a second (release build).
/// Run with `cargo test -p kasnak-plan --release -- --ignored`.
#[test]
#[ignore]
fn plan_100k_stitches_fast() {
    let mut d = Design::new();
    let mut s = Vec::new();
    for k in 0..200 {
        let mut o = fill(k % 7);
        o.locks = legacy_locks();
        let x = (k % 20) as f64 * 12.0;
        let y = (k / 20) as f64 * 12.0;
        let mut cmds = Vec::with_capacity(500);
        for i in 0..500 {
            let row = i / 25;
            let col = i % 25;
            let cx = if row % 2 == 0 { col } else { 24 - col };
            cmds.push(StitchCmd::stitch(p(x + cx as f64 * 0.4, y + row as f64 * 0.4)));
        }
        s.push(ObjectStitches::new(o.id, cmds));
        d.objects.push(o);
    }
    let t = std::time::Instant::now();
    let pat = run_plan(&d, &s, &machine());
    let el = t.elapsed();
    check_invariants(&pat);
    assert!(pat.stitch_count() >= 100_000);
    assert!(el.as_millis() < 250, "plan took {el:?}");
    let refs: Vec<&ObjectStitches> = s.iter().collect();
    let t = std::time::Instant::now();
    let order = auto_sequence(&d, &refs);
    let el = t.elapsed();
    assert_eq!(order.len(), 200);
    assert!(el.as_millis() < 1000, "auto_sequence took {el:?}");
}

#[test]
fn generator_trims_get_locks_on_both_sides() {
    // As kasnak-stitch emits it: stitches, Trim, Jump, stitches inside one object.
    let mut cmds = line(p(0.0, 0.0), p(10.0, 0.0), 2.5);
    cmds.push(StitchCmd::new(10.0, 0.0, CmdKind::Trim));
    cmds.push(StitchCmd::jump(p(10.0, 20.0)));
    cmds.extend(line(p(10.0, 20.0), p(20.0, 20.0), 2.5));
    let mut d = Design::new();
    let mut o = fill(0);
    o.locks = legacy_locks();
    let s = vec![ObjectStitches::new(o.id, cmds)];
    d.objects = vec![o];
    let pat = run_plan(&d, &s, &machine());
    check_invariants(&pat);
    let ti = pat.commands.iter().position(|c| c.kind == CmdKind::Trim).unwrap();
    // Tie-off right before the trim, back along the last segment.
    let before: Vec<Point> = pat.commands[ti - 4..ti].iter().map(|c| c.pos()).collect();
    assert_eq!(before, vec![p(10.0, 0.0), p(9.3, 0.0), p(10.0, 0.0), p(9.3, 0.0)]);
    // Jump, needle drop and tie-in after it.
    assert_eq!(pat.commands[ti + 1].kind, CmdKind::Jump);
    let after: Vec<Point> = pat.commands[ti + 2..ti + 6].iter().map(|c| c.pos()).collect();
    assert_eq!(after, vec![p(10.0, 20.0), p(10.7, 20.0), p(10.0, 20.0), p(10.7, 20.0)]);
    assert_eq!(pat.trim_count(), 2, "internal trim + final trim");
    // Two applique stops inside one object both survive.
    let mut cmds = line(p(0.0, 0.0), p(10.0, 0.0), 2.5);
    cmds.push(StitchCmd::new(10.0, 0.0, CmdKind::Stop));
    cmds.extend(line(p(10.0, 0.0), p(0.0, 0.0), 2.5));
    cmds.push(StitchCmd::new(0.0, 0.0, CmdKind::Stop));
    cmds.extend(line(p(0.0, 0.0), p(10.0, 0.0), 2.5));
    let s = vec![ObjectStitches::new(d.objects[0].id, cmds)];
    let pat = run_plan(&d, &s, &machine());
    check_invariants(&pat);
    assert_eq!(pat.stop_count(), 2);
    assert_eq!(pat.color_change_count(), 0);
}

/// Shortest thread segment between consecutive needle drops.
fn shortest_stitch(cmds: &[StitchCmd]) -> f64 {
    let mut best = f64::INFINITY;
    for w in cmds.windows(2) {
        if w[0].kind == CmdKind::Stitch && w[1].kind == CmdKind::Stitch {
            best = best.min(w[0].pos().dist(w[1].pos()));
        }
    }
    best
}

#[test]
fn locks_respect_min_stitch() {
    // QA B8: a first segment shorter than the lock, then a turn.
    let b8 = vec![
        StitchCmd::stitch(p(10.0, -0.4)),
        StitchCmd::stitch(p(10.0, 0.2)),
        StitchCmd::stitch(p(7.5, 0.2)),
        StitchCmd::stitch(p(7.5, 2.7)),
    ];
    let m = machine();
    let mut paths = vec![b8];
    // Zig-zags whose segment lengths sweep around the lock length, plus folded paths.
    for k in 0..30 {
        let first = 0.3 + k as f64 * 0.05;
        let mut v = vec![StitchCmd::stitch(p(0.0, 0.0)), StitchCmd::stitch(p(first, 0.0))];
        for i in 0..8 {
            let y = if i % 2 == 0 { 0.4 + 0.1 * (k % 4) as f64 } else { 0.0 };
            v.push(StitchCmd::stitch(p(first - 0.35 * (i + 1) as f64, y)));
        }
        paths.push(v);
    }
    for style in [LockStyle::BackAndForth, LockStyle::Triangle] {
        for count in 1..=5u8 {
            for length in [0.3, 0.5, 0.7, 1.0, 1.5] {
                for cmds in &paths {
                    assert!(shortest_stitch(cmds) >= m.min_stitch - 1e-9);
                    let mut d = Design::new();
                    let mut o = fill(0);
                    o.locks =
                        LockSettings { tie_in: true, tie_off: true, style, length, count, ..legacy_locks() };
                    let s = vec![ObjectStitches::new(o.id, cmds.clone())];
                    d.objects = vec![o];
                    let pat = run_plan(&d, &s, &m);
                    check_invariants(&pat);
                    let short = shortest_stitch(&pat.commands);
                    assert!(
                        short >= m.min_stitch - 1e-9,
                        "{style:?} count {count} length {length}: {short} mm stitch in {:?}",
                        pat.commands.iter().map(|c| (c.x, c.y)).collect::<Vec<_>>()
                    );
                }
            }
        }
    }
}

#[test]
fn text_glyphs_join_without_jumps_when_close() {
    let text_obj = |gap: f64| {
        let mut o = Object::new(
            Shape::Text(kasnak_core::TextSpec { text: "A".into(), ..Default::default() }),
            StitchKind::Satin(Default::default()),
            0,
        );
        o.locks = legacy_locks();
        let mut cmds = line(p(0.0, 0.0), p(10.0, 0.0), 2.5);
        cmds.push(StitchCmd::jump(p(10.0 + gap, 0.0)));
        cmds.extend(line(p(10.0 + gap, 0.0), p(10.0 + gap, 10.0), 2.5));
        (o, cmds)
    };
    // 1.8 mm (≤ travel threshold): one direct stitch, no jump, no trim inside the letter.
    let (o, cmds) = text_obj(1.8);
    let mut d = Design::new();
    let s = vec![ObjectStitches::new(o.id, cmds)];
    d.objects = vec![o];
    let pat = run_plan(&d, &s, &machine());
    check_invariants(&pat);
    assert_eq!(pat.jump_count(), 0);
    assert_eq!(pat.trim_count(), 1, "only the final trim");
    // A larger travel threshold gives a travel run (stitches ≤ 3 mm) instead of a trim.
    let (o, cmds) = text_obj(5.0);
    let mut d = Design::new();
    d.settings.travel_threshold = 6.0;
    let s = vec![ObjectStitches::new(o.id, cmds)];
    d.objects = vec![o];
    let pat = run_plan(&d, &s, &machine());
    check_invariants(&pat);
    assert_eq!(pat.jump_count(), 0);
    assert_eq!(pat.trim_count(), 1);
    // Between letters (gap above the threshold): jump + trim as before.
    d.settings.travel_threshold = 2.0;
    let pat = run_plan(&d, &s, &machine());
    assert_eq!(pat.jump_count(), 1);
    assert_eq!(pat.trim_count(), 2);
    // Other objects keep generator jumps (before defaults v5, D-67).
    let mut d = Design::new();
    d.settings.defaults_version = 4;
    let o = fill(0);
    let (_, cmds) = text_obj(1.8);
    let s = vec![ObjectStitches::new(o.id, cmds)];
    d.objects = vec![o];
    assert_eq!(run_plan(&d, &s, &machine()).jump_count(), 1);
}

// ----- hidden travel routing and reordering within color blocks ------------------------------

fn trims_of(order: &[(&Object, ObjectStitches)], opts: &PlanOptions) -> StitchPattern {
    let mut d = Design::new();
    d.objects = order.iter().map(|(o, _)| (*o).clone()).collect();
    let refs: Vec<&ObjectStitches> = order.iter().map(|(_, s)| s).collect();
    let m = machine();
    let f = fabric();
    plan_with(&d, &refs, &PlanContext { machine: &m, fabric: &f }, opts).unwrap()
}

#[test]
fn hidden_travel_under_a_later_fill() {
    let a = fill(0);
    let b = fill(0);
    let c = fill(2);
    let sa = square(&a, 0.0, 0.0, 6.0);
    let sb = square(&b, 16.0, 0.0, 6.0);
    let sc = square(&c, -2.0, -2.0, 28.0); // covers both squares and the gap
    let on = PlanOptions::default();
    // A, B, then the large fill: the 10+ mm hop from A to B is hidden under C.
    let p = trims_of(&[(&a, sa.clone()), (&b, sb.clone()), (&c, sc.clone())], &on);
    check_invariants(&p);
    assert_eq!(p.trim_count(), 2, "only the color change and the end");
    let first_cc = p.commands.iter().position(|c| c.kind == CmdKind::ColorChange).unwrap();
    assert!(
        p.commands[1..first_cc].iter().all(|c| c.kind != CmdKind::Jump),
        "A → B is sewn (travel), no jump"
    );
    // Every stitch of the travel is between the minimum and 2.5 mm.
    assert!(shortest_stitch(&p.commands[..first_cc]) >= machine().min_stitch - 1e-9);
    assert!(
        p.commands[..first_cc]
            .windows(2)
            .filter(|w| w[0].kind == CmdKind::Stitch && w[1].kind == CmdKind::Stitch)
            .all(|w| w[0].pos().dist(w[1].pos()) <= 3.5 + 1e-9)
    );
    // The large fill sewn first: nothing hides the hop any more → jump + trim.
    let p = trims_of(&[(&c, sc.clone()), (&a, sa.clone()), (&b, sb.clone())], &on);
    check_invariants(&p);
    assert_eq!(p.trim_count(), 3);
    // No cover at all → trim.
    let p = trims_of(&[(&a, sa.clone()), (&b, sb.clone())], &on);
    assert_eq!(p.trim_count(), 2);
    // Routing off: the old behaviour.
    let off = PlanOptions { route_travel: false, ..on };
    let p = trims_of(&[(&a, sa), (&b, sb), (&c, sc)], &off);
    assert_eq!(p.trim_count(), 3);
}

#[test]
fn internal_trims_are_routed_when_hidden() {
    // One fill made of two squares joined by a trim (as kasnak-stitch emits it), then a large
    // fill of another thread over both.
    let a = fill(0);
    let mut cmds = square(&a, 0.0, 0.0, 6.0).stitches;
    cmds.push(StitchCmd::new(6.0, 6.0, CmdKind::Trim));
    cmds.push(StitchCmd::jump(p(16.0, 0.0)));
    cmds.extend(square(&a, 16.0, 0.0, 6.0).stitches);
    let sa = ObjectStitches::new(a.id, cmds);
    let c = fill(2);
    let sc = square(&c, -2.0, -2.0, 28.0);
    let p = trims_of(&[(&a, sa.clone()), (&c, sc)], &PlanOptions::default());
    check_invariants(&p);
    assert_eq!(p.trim_count(), 2, "internal trim replaced by a hidden travel run");
    let p = trims_of(&[(&a, sa)], &PlanOptions::default());
    assert_eq!(p.trim_count(), 2, "nothing hides it: the trim stays");
}

#[test]
fn objects_are_reordered_within_a_color_block() {
    // Same-thread squares listed far-near-far: the planner chains them by distance.
    let objs: Vec<Object> = (0..5).map(|_| fill(0)).collect();
    let xs = [0.0, 80.0, 20.0, 60.0, 40.0];
    let order: Vec<(&Object, ObjectStitches)> =
        objs.iter().zip(xs).map(|(o, x)| (o, square(o, x, 0.0, 4.0))).collect();
    let jump_len = |p: &StitchPattern| -> f64 {
        let mut pos = Point::ZERO;
        let mut total = 0.0;
        for c in &p.commands {
            if c.kind == CmdKind::Jump {
                total += pos.dist(c.pos());
            }
            if c.is_move() {
                pos = c.pos();
            }
        }
        total
    };
    let off = PlanOptions { route_travel: false, reorder_within_blocks: false };
    let on = PlanOptions { route_travel: false, reorder_within_blocks: true };
    let (a, b) = (trims_of(&order, &off), trims_of(&order, &on));
    check_invariants(&b);
    assert_eq!(a.stitch_count(), b.stitch_count());
    assert!(jump_len(&b) < jump_len(&a) * 0.6, "{} vs {}", jump_len(&b), jump_len(&a));
    // Overlapping same-thread objects keep their order (border stays on top of its fill).
    let f0 = fill(0);
    let border = run(0);
    let far = fill(0);
    let sf = square(&f0, 0.0, 0.0, 10.0);
    let sbo = ObjectStitches::new(border.id, line(p(10.0, 10.0), p(0.0, 10.0), 2.5));
    let sfar = square(&far, 50.0, 0.0, 4.0);
    let pat = trims_of(&[(&far, sfar), (&f0, sf), (&border, sbo)], &on);
    let border_at =
        pat.commands.iter().position(|c| c.pos() == p(0.0, 10.0) || c.pos() == p(10.0, 10.0)).unwrap();
    let fill_last = pat
        .commands
        .iter()
        .rposition(|c| c.kind == CmdKind::Stitch && c.pos().y < 9.9 && c.pos().x <= 10.0)
        .unwrap();
    assert!(border_at > fill_last, "the border is sewn after its fill");
    // Caps keep the user's order.
    let mut cap = Design::new();
    cap.settings.fabric = "cap".into();
    assert!(!PlanOptions::for_design(&cap).reorder_within_blocks);
    assert!(PlanOptions::for_design(&Design::new()).reorder_within_blocks);
}
