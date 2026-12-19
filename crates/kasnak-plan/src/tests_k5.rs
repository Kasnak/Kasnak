//! Wave K5 planner tests: basting (HO-10), extras for multi-hoop export (D-58), function pins
//! (SM-03), branch units and redwork (SQ-09, SQ-10), and the D-45 replay of captured plans.

use super::*;
use kasnak_core::defaults::{builtin_fabrics, builtin_machines};
use kasnak_core::fmath::KMath as _;
use kasnak_core::{
    Basting, BranchUnit, CmdKind, FillParams, FunctionPin, Hooping, LockSettings, LockStyle, Object, Path,
    PinKind, Point, Rect, RunParams, Shape, StitchCmd, StitchKind, Thread,
};

fn machine() -> MachineProfile {
    builtin_machines().remove(0)
}

fn p(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

fn line(a: Point, b: Point, step: f64) -> Vec<StitchCmd> {
    let n = (a.dist(b) / step).ceil().max(1.0) as usize;
    (0..=n).map(|k| StitchCmd::stitch(a.lerp(b, k as f64 / n as f64))).collect()
}

fn no_locks() -> LockSettings {
    LockSettings { tie_in: false, tie_off: false, style: LockStyle::None, ..Default::default() }
}

fn run(thread: usize) -> Object {
    let mut o = Object::new(
        Shape::Path { path: Path::rect(0.0, 0.0, 1.0, 1.0) },
        StitchKind::Run(RunParams::default()),
        thread,
    );
    o.locks = no_locks();
    o
}

fn fill(thread: usize) -> Object {
    let mut o = Object::new(
        Shape::Path { path: Path::rect(0.0, 0.0, 1.0, 1.0) },
        StitchKind::Fill(FillParams::default()),
        thread,
    );
    o.locks = no_locks();
    o
}

/// Rows every 0.5 mm over a `w × h` rectangle (a dense area object).
fn rows(o: &Object, x: f64, y: f64, w: f64, h: f64) -> ObjectStitches {
    let mut cmds = Vec::new();
    let n = (h / 0.5) as usize;
    for r in 0..=n {
        let yy = y + r as f64 * 0.5;
        if r % 2 == 0 {
            cmds.extend(line(p(x, yy), p(x + w, yy), 2.5));
        } else {
            cmds.extend(line(p(x + w, yy), p(x, yy), 2.5));
        }
    }
    ObjectStitches::new(o.id, cmds)
}

fn design_of(objects: &[&Object]) -> Design {
    let mut d = Design::new();
    d.objects = objects.iter().map(|o| (*o).clone()).collect();
    d
}

fn plan_list(d: &Design, list: &[ObjectStitches], m: &MachineProfile) -> StitchPattern {
    let f = builtin_fabrics().remove(0);
    let refs: Vec<&ObjectStitches> = list.iter().collect();
    plan(d, &refs, &PlanContext { machine: m, fabric: &f }).unwrap()
}

fn count(p: &StitchPattern, k: CmdKind) -> usize {
    p.commands.iter().filter(|c| c.kind == k).count()
}

fn needles(p: &StitchPattern) -> Vec<Point> {
    p.commands.iter().filter(|c| c.kind == CmdKind::Stitch).map(|c| c.pos()).collect()
}

/// Output guarantees of every plan.
fn check(pattern: &StitchPattern) {
    assert!(pattern.commands.iter().all(|c| c.x.is_finite() && c.y.is_finite()));
    if pattern.commands.is_empty() {
        return;
    }
    assert_eq!(pattern.commands.last().unwrap().kind, CmdKind::End);
    assert_eq!(count(pattern, CmdKind::End), 1);
    assert_eq!(pattern.threads.len(), pattern.color_change_count() + 1);
    let mut pos = Point::ZERO;
    let mut last = None;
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
            _ => assert!(c.pos().dist(pos) < 1e-9, "non-move command away from the current position"),
        }
        last = Some(c.kind);
    }
}

// ----- D-45: replay plans captured with the planner before wave K5 -----------------------------

#[derive(serde::Deserialize)]
struct PlanCase {
    name: String,
    design: Design,
    machine: MachineProfile,
    fabric: FabricProfile,
    objects: Vec<(ObjectId, Vec<[u64; 3]>)>,
    pattern: Vec<[u64; 3]>,
    threads: Vec<Thread>,
}

fn from_exact(cmds: &[[u64; 3]]) -> Vec<StitchCmd> {
    let kinds =
        [CmdKind::Stitch, CmdKind::Jump, CmdKind::Trim, CmdKind::ColorChange, CmdKind::Stop, CmdKind::End];
    cmds.iter()
        .map(|c| {
            let kind = kinds.iter().copied().find(|k| *k as u64 == c[2]).expect("known kind");
            StitchCmd::new(f64::from_bits(c[0]), f64::from_bits(c[1]), kind)
        })
        .collect()
}

/// Re-plan every case captured by `kasnak-engine`'s `capture_plan_baseline` (directory in
/// `KASNAK_PLAN_CAPTURE`) and compare the streams bit for bit, also with empty extras and
/// through `color_blocks`.
#[test]
#[ignore]
fn replay_capture_k5() {
    let Ok(dir) = std::env::var("KASNAK_PLAN_CAPTURE") else { return };
    let mut paths: Vec<std::path::PathBuf> =
        std::fs::read_dir(&dir).unwrap().filter_map(|e| e.ok().map(|e| e.path())).collect();
    paths.sort();
    let (mut checked, mut stitches) = (0, 0);
    let mut failed = Vec::new();
    for path in paths.iter().filter(|p| p.extension().is_some_and(|x| x == "json")) {
        let case: PlanCase = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        let objects: Vec<ObjectStitches> =
            case.objects.iter().map(|(id, c)| ObjectStitches::new(*id, from_exact(c))).collect();
        let refs: Vec<&ObjectStitches> = objects.iter().collect();
        let ctx = PlanContext { machine: &case.machine, fabric: &case.fabric };
        let now = plan(&case.design, &refs, &ctx).unwrap();
        let options = PlanOptions::for_design(&case.design);
        let extras = plan_with_extras(&case.design, &refs, &ctx, &options, &PlanExtras::default()).unwrap();
        let expected = from_exact(&case.pattern);
        if now.commands != expected || now.threads != case.threads || extras.commands != expected {
            failed.push(case.name.clone());
        }
        assert_eq!(color_blocks(&case.design, &refs).len(), now.threads.len(), "{}", case.name);
        checked += 1;
        stitches += now.stitch_count();
    }
    eprintln!("replayed {checked} cases ({stitches} stitches)");
    assert!(checked > 0);
    assert!(failed.is_empty(), "planner output changed for {failed:?}");
}

// ----- basting (HO-10) ---------------------------------------------------------------------

fn basting_design(when: Basting) -> (Design, Vec<ObjectStitches>) {
    let a = fill(0);
    let b = fill(1);
    let mut d = design_of(&[&a, &b]);
    d.settings.basting = when;
    d.settings.basting_margin = 5.0;
    let list = vec![rows(&a, -20.0, -10.0, 20.0, 20.0), rows(&b, 0.0, -10.0, 20.0, 20.0)];
    (d, list)
}

#[test]
fn basting_first_is_its_own_colour_block() {
    let (d, list) = basting_design(Basting::First);
    let m = machine();
    let pat = plan_list(&d, &list, &m);
    check(&pat);
    let mut off_d = d.clone();
    off_d.settings.basting = Basting::Off;
    let off = plan_list(&off_d, &list, &m);
    assert_eq!(pat.threads.len(), off.threads.len() + 1, "one more colour block");
    assert_eq!(pat.threads[0], pat.threads[1], "basting in the first block's thread");
    let refs: Vec<&ObjectStitches> = list.iter().collect();
    assert_eq!(color_blocks(&d, &refs).len(), pat.threads.len());
    assert_eq!(color_blocks(&d, &refs)[0], color_blocks(&d, &refs)[1]);
    // The basting loop: every needle drop before the first colour change is 5 mm (± corner
    // chords) outside the design bounds, and the loop closes.
    let cc = pat.commands.iter().position(|c| c.kind == CmdKind::ColorChange).unwrap();
    let loop_pts: Vec<Point> =
        pat.commands[..cc].iter().filter(|c| c.kind == CmdKind::Stitch).map(|c| c.pos()).collect();
    let outside = loop_pts
        .iter()
        .filter(|q| {
            let dx = (-20.0 - q.x).max(q.x - 20.0).max(0.0);
            let dy = (-10.0 - q.y).max(q.y - 10.0).max(0.0);
            dx.k_hypot(dy) >= 4.5
        })
        .count();
    assert!(outside as f64 >= 0.9 * loop_pts.len() as f64, "{outside} of {}", loop_pts.len());
    let b = Rect::from_points(loop_pts.iter().copied());
    assert!((b.min.x + 25.0).abs() < 0.6 && (b.max.x - 25.0).abs() < 0.6, "{b:?}");
    // Stitches of about 4 mm.
    let long = loop_pts.windows(2).map(|w| w[0].dist(w[1])).fold(0.0, f64::max);
    assert!(long <= BASTING_STITCH + 1e-6, "{long}");
    // The design after the colour change is the plain plan's design part.
    assert_eq!(needles(&pat).len() - loop_pts.len(), needles(&off).len());
}

#[test]
fn basting_before_first_stop_pauses_without_colour_change() {
    let (d, list) = basting_design(Basting::BeforeFirstStop);
    let m = machine();
    let pat = plan_list(&d, &list, &m);
    check(&pat);
    let mut off_d = d.clone();
    off_d.settings.basting = Basting::Off;
    let off = plan_list(&off_d, &list, &m);
    assert_eq!(pat.threads, off.threads);
    assert_eq!(count(&pat, CmdKind::Stop), 1);
    let refs: Vec<&ObjectStitches> = list.iter().collect();
    assert_eq!(color_blocks(&d, &refs).len(), pat.threads.len());
    // The stop comes after the basting loop and before the first object.
    let stop = pat.commands.iter().position(|c| c.kind == CmdKind::Stop).unwrap();
    let before: Vec<Point> =
        pat.commands[..stop].iter().filter(|c| c.kind == CmdKind::Stitch).map(|c| c.pos()).collect();
    assert!(before.iter().all(|q| {
        let dx = (-20.0 - q.x).max(q.x - 20.0).max(0.0);
        let dy = (-10.0 - q.y).max(q.y - 10.0).max(0.0);
        dx.k_hypot(dy) >= 4.5
    }));
}

#[test]
fn basting_stays_in_the_hoop_and_skips_multi_hoop_designs() {
    let (mut d, list) = basting_design(Basting::First);
    let m = machine();
    let hoop = m.hoops[0].clone();
    // A margin far larger than the hoop allows: the loop is pulled inside the field.
    d.settings.basting_margin = 200.0;
    let pat = plan_list(&d, &list, &m);
    let field = Field::new(&hoop, Point::ZERO, 0.0).unwrap();
    assert!(needles(&pat).iter().all(|q| field.contains(*q)));
    // Multi-hoop designs are basted per hooping by the engine, not here.
    d.hoopings.push(Hooping {
        id: uuid_like(),
        name: String::new(),
        hoop,
        center: Point::ZERO,
        rotation_deg: 0.0,
    });
    let multi = plan_list(&d, &list, &m);
    let mut off_d = d.clone();
    off_d.settings.basting = Basting::Off;
    assert_eq!(multi.commands, plan_list(&off_d, &list, &m).commands);
}

fn uuid_like() -> ObjectId {
    Object::new(Shape::Points { points: vec![] }, StitchKind::Manual, 0).id
}

// ----- extras (D-58) -----------------------------------------------------------------------

#[test]
fn extras_add_marks_in_the_first_and_last_threads() {
    let a = fill(0);
    let b = fill(1);
    let d = design_of(&[&a, &b]);
    let list = [rows(&a, 0.0, 0.0, 10.0, 10.0), rows(&b, 20.0, 0.0, 10.0, 10.0)];
    let m = machine();
    let f = builtin_fabrics().remove(0);
    let refs: Vec<&ObjectStitches> = list.iter().collect();
    let ctx = PlanContext { machine: &m, fabric: &f };
    let options = PlanOptions::for_design(&d);
    let base = plan_with(&d, &refs, &ctx, &options).unwrap();
    let empty = plan_with_extras(&d, &refs, &ctx, &options, &PlanExtras::default()).unwrap();
    assert_eq!(base.commands, empty.commands);
    let extras = PlanExtras {
        lead: vec![crosshair(p(-30.0, 0.0))],
        tail: vec![crosshair(p(60.0, 0.0)), crosshair(p(60.0, 30.0))],
        basting: Some(BastingRun {
            when: Basting::First,
            ring: basting_ring(Rect::new(p(0.0, 0.0), p(30.0, 10.0)), 5.0, 4.0, None),
        }),
    };
    let pat = plan_with_extras(&d, &refs, &ctx, &options, &extras).unwrap();
    check(&pat);
    assert_eq!(pat.threads.len(), base.threads.len() + 1);
    let first = needles(&pat)[0];
    assert!(first.dist(p(-33.0, 0.0)) < 1e-9, "the lead mark is sewn first: {first:?}");
    // The tail marks are sewn last, after the last object, without a colour change.
    let last_cc = pat.commands.iter().rposition(|c| c.kind == CmdKind::ColorChange).unwrap();
    let after: Vec<Point> =
        pat.commands[last_cc..].iter().filter(|c| c.kind == CmdKind::Stitch).map(|c| c.pos()).collect();
    assert!(after.iter().any(|q| q.dist(p(60.0, 33.0)) < 1e-9));
    assert!(after.iter().any(|q| q.x > 20.0 && q.x < 30.0));
    assert!(*pat.threads.last().unwrap() == base.threads[1]);
}

// ----- function pins (SM-03) ---------------------------------------------------------------

#[test]
fn pins_insert_trims_stops_and_tie_offs() {
    let mut a = fill(0);
    a.locks = LockSettings::default();
    let b = fill(0);
    let list_for =
        |a: &Object, b: &Object| vec![rows(a, 0.0, 0.0, 10.0, 10.0), rows(b, 10.5, 0.0, 10.0, 10.0)];
    let m = machine();
    let base = plan_list(&design_of(&[&a, &b]), &list_for(&a, &b), &m);
    assert_eq!(count(&base, CmdKind::Trim), 1, "only the final trim");
    // A trim in the middle of `a`.
    a.pins = vec![FunctionPin { at: p(5.0, 5.0), kind: PinKind::Trim }];
    let pat = plan_list(&design_of(&[&a, &b]), &list_for(&a, &b), &m);
    check(&pat);
    assert_eq!(count(&pat, CmdKind::Trim), 2);
    let t = pat.commands.iter().position(|c| c.kind == CmdKind::Trim).unwrap();
    assert!(pat.commands[t].pos().dist(p(5.0, 5.0)) < 1.3, "{:?}", pat.commands[t].pos());
    // A stop instead.
    a.pins = vec![FunctionPin { at: p(5.0, 5.0), kind: PinKind::Stop }];
    let pat = plan_list(&design_of(&[&a, &b]), &list_for(&a, &b), &m);
    check(&pat);
    assert_eq!(count(&pat, CmdKind::Stop), 1);
    // A tie-off: more stitches, no trim, no jump.
    a.pins = vec![FunctionPin { at: p(5.0, 5.0), kind: PinKind::TieOff }];
    let pat = plan_list(&design_of(&[&a, &b]), &list_for(&a, &b), &m);
    check(&pat);
    assert_eq!(count(&pat, CmdKind::Trim), 1);
    assert_eq!(count(&pat, CmdKind::Jump), count(&base, CmdKind::Jump));
    assert!(pat.stitch_count() > base.stitch_count());
    // A trim at the last stitch of `a`: `a` and `b` (0.5 mm apart) get a trim between them.
    let last = list_for(&a, &b)[0].stitches.last().unwrap().pos();
    a.pins = vec![FunctionPin { at: last, kind: PinKind::Trim }];
    let pat = plan_list(&design_of(&[&a, &b]), &list_for(&a, &b), &m);
    check(&pat);
    assert_eq!(count(&pat, CmdKind::Trim), 2);
}

#[test]
fn pinned_trims_are_not_replaced_by_hidden_travel() {
    // A trim generated inside a fill is hidden when possible; a pinned one never.
    let mut a = fill(0);
    let mut cmds = rows(&a, 0.0, 0.0, 20.0, 20.0).stitches;
    let k = cmds.len() / 2;
    cmds.insert(k, StitchCmd::new(cmds[k - 1].x, cmds[k - 1].y, CmdKind::Trim));
    let list = vec![ObjectStitches::new(a.id, cmds.clone())];
    let m = machine();
    let hidden = plan_list(&design_of(&[&a]), &list, &m);
    assert_eq!(count(&hidden, CmdKind::Trim), 1, "generator trim hidden");
    a.pins = vec![FunctionPin { at: cmds[k - 1].pos(), kind: PinKind::Trim }];
    let cmds_plain: Vec<StitchCmd> = cmds.iter().copied().filter(|c| c.kind != CmdKind::Trim).collect();
    let list = vec![ObjectStitches::new(a.id, cmds_plain)];
    let pinned = plan_list(&design_of(&[&a]), &list, &m);
    assert_eq!(count(&pinned, CmdKind::Trim), 2, "pinned trim kept");
}

// ----- branch units and redwork (SQ-09, SQ-10) ---------------------------------------------

/// Four same-colour run segments forming a square outline with gaps of 3 mm at the corners,
/// listed in an order that zig-zags across the square.
fn square_runs() -> (Vec<Object>, Vec<ObjectStitches>) {
    let segs = [
        (p(0.0, 0.0), p(17.0, 0.0)),
        (p(20.0, 20.0), p(3.0, 20.0)),
        (p(20.0, 3.0), p(20.0, 17.0)),
        (p(0.0, 20.0), p(0.0, 3.0)),
    ];
    let mut objects = Vec::new();
    let mut list = Vec::new();
    for (a, b) in segs {
        let mut o = run(0);
        o.locks = LockSettings::default();
        list.push(ObjectStitches::new(o.id, line(a, b, 2.0)));
        objects.push(o);
    }
    (objects, list)
}

#[test]
fn branch_units_never_add_trims() {
    let (objects, list) = square_runs();
    let refs: Vec<&Object> = objects.iter().collect();
    let m = machine();
    let separate = plan_list(&design_of(&refs), &list, &m);
    let mut d = design_of(&refs);
    d.branches.push(BranchUnit {
        id: uuid_like(),
        members: objects.iter().map(|o| o.id).collect(),
        redwork: false,
    });
    let unit = plan_list(&d, &list, &m);
    check(&unit);
    assert!(count(&unit, CmdKind::Trim) <= count(&separate, CmdKind::Trim));
}

#[test]
fn branch_unit_travels_along_its_run_lines() {
    // A comb: a long spine and teeth hanging from it, each a separate run. Separately every
    // tooth needs a trim (runs hide nothing); as a unit the machine travels along the spine.
    let mut objects = Vec::new();
    let mut list = Vec::new();
    let mut spine = run(0);
    spine.locks = LockSettings::default();
    list.push(ObjectStitches::new(spine.id, line(p(0.0, 0.0), p(60.0, 0.0), 2.0)));
    objects.push(spine);
    for k in 0..5 {
        let x = 5.0 + 12.0 * k as f64;
        let mut t = run(0);
        t.locks = LockSettings::default();
        // Teeth listed far end first, so a plain plan must jump to every one of them.
        list.push(ObjectStitches::new(t.id, line(p(x, 15.0), p(x, 0.0), 2.0)));
        objects.push(t);
    }
    let refs: Vec<&Object> = objects.iter().collect();
    let m = machine();
    // Defaults v6 travel along run lines without a unit too: compare with v5.
    let mut v5 = design_of(&refs);
    v5.settings.defaults_version = 5;
    let separate = plan_list(&v5, &list, &m);
    let mut d = design_of(&refs);
    d.branches.push(BranchUnit {
        id: uuid_like(),
        members: objects.iter().map(|o| o.id).collect(),
        redwork: false,
    });
    let unit = plan_list(&d, &list, &m);
    check(&unit);
    assert!(count(&separate, CmdKind::Trim) >= 3, "separate: {}", count(&separate, CmdKind::Trim));
    assert_eq!(count(&unit, CmdKind::Trim), 1, "only the final trim");
}

#[test]
fn redwork_route_ends_where_it_started() {
    // A "Y" of three lines meeting at the centre plus a crossing bar: one closed route.
    let mut objects = Vec::new();
    let mut list = Vec::new();
    for (a, b) in [
        (p(0.0, 0.0), p(20.0, 0.0)),
        (p(0.0, 0.0), p(-10.0, 16.0)),
        (p(0.0, 0.0), p(-10.0, -16.0)),
        (p(10.0, -8.0), p(10.0, 8.0)),
    ] {
        let o = run(0);
        list.push(ObjectStitches::new(o.id, line(a, b, 2.0)));
        objects.push(o);
    }
    let refs: Vec<&Object> = objects.iter().collect();
    let m = machine();
    let mut d = design_of(&refs);
    d.branches.push(BranchUnit {
        id: uuid_like(),
        members: objects.iter().map(|o| o.id).collect(),
        redwork: true,
    });
    let pat = plan_list(&d, &list, &m);
    check(&pat);
    assert_eq!(count(&pat, CmdKind::Trim), 1, "only the final trim");
    assert!(count(&pat, CmdKind::Jump) <= 1, "at most the move to the start");
    let pts = needles(&pat);
    assert!(pts[0].dist(pts[pts.len() - 1]) < 1e-9, "ends where it started");
    // Every needle drop lies on one of the lines (doubled passes reuse the holes).
    let on_line = |q: Point| {
        list.iter().any(|os| {
            os.stitches.windows(2).any(|w| {
                let (a, b) = (w[0].pos(), w[1].pos());
                let t = ((q - a).dot(b - a) / (b - a).dot(b - a)).clamp(0.0, 1.0);
                a.lerp(b, t).dist(q) < 1e-6
            })
        })
    };
    assert!(pts.iter().all(|q| on_line(*q)));
    let mut v5 = design_of(&refs); // v6 travels along the lines without a unit too
    v5.settings.defaults_version = 5;
    let separate = plan_list(&v5, &list, &m);
    assert!(count(&separate, CmdKind::Trim) > 1);
}

#[test]
fn units_keep_layering_and_colour_blocks() {
    // Members a (thread 0) and c (thread 0) with a fill x (thread 0) between them that
    // overlaps c: c must stay after x, so a and c are not gathered past x. Member d has
    // another thread and is planned in its own block.
    let a = fill(0);
    let x = fill(0);
    let c = fill(0);
    let dd = fill(1);
    let list = vec![
        rows(&a, 0.0, 0.0, 5.0, 5.0),
        rows(&x, 20.0, 0.0, 10.0, 10.0),
        rows(&c, 25.0, 2.0, 10.0, 5.0),
        rows(&dd, 0.0, 20.0, 5.0, 5.0),
    ];
    let mut d = design_of(&[&a, &x, &c, &dd]);
    d.branches.push(BranchUnit { id: uuid_like(), members: vec![a.id, c.id, dd.id], redwork: false });
    let m = machine();
    let pat = plan_list(&d, &list, &m);
    check(&pat);
    let refs: Vec<&ObjectStitches> = list.iter().collect();
    assert_eq!(color_blocks(&d, &refs).len(), pat.threads.len());
    assert_eq!(pat.threads.len(), 2);
    // x's first row (y = 0, x 20..30) is sewn before c's rows that cross it.
    let pts = needles(&pat);
    let first_x = pts.iter().position(|q| q.y.abs() < 1e-9 && q.x > 29.0 && q.x <= 30.0).unwrap();
    let first_c = pts.iter().position(|q| (q.y - 2.0).abs() < 1e-9 && q.x > 34.0).unwrap();
    assert!(first_x < first_c);
}

// ----- appliqué batching (AP-06) -----------------------------------------------------------

/// Appliqué stitches of a square: placement ring, stop, tack-down ring 0.5 mm inside, stop,
/// cover zig-zag around the outline.
fn applique_stitches(o: &Object, x: f64, y: f64, s: f64) -> ObjectStitches {
    let ring = |d: f64| {
        polyline_cmds(&[
            p(x + d, y + d),
            p(x + s - d, y + d),
            p(x + s - d, y + s - d),
            p(x + d, y + s - d),
            p(x + d, y + d),
        ])
    };
    let mut cmds = ring(0.0);
    cmds.push(StitchCmd::new(x, y, CmdKind::Stop));
    cmds.extend(ring(0.5));
    cmds.push(StitchCmd::new(x + 0.5, y + 0.5, CmdKind::Stop));
    // Cover: zig-zag across the outline (±1 mm) along all four sides.
    let mut k = 0;
    let mut t = 0.0;
    while t < 4.0 * s {
        let side = (t / s) as usize;
        let u = t - side as f64 * s;
        let (base, normal) = match side {
            0 => (p(x + u, y), p(0.0, 1.0)),
            1 => (p(x + s, y + u), p(-1.0, 0.0)),
            2 => (p(x + s - u, y + s), p(0.0, -1.0)),
            _ => (p(x, y + s - u), p(1.0, 0.0)),
        };
        let off = if k % 2 == 0 { 1.0 } else { -1.0 };
        cmds.push(StitchCmd::stitch(base + normal * off));
        k += 1;
        t += 0.4;
    }
    ObjectStitches::new(o.id, cmds)
}

fn polyline_cmds(pts: &[Point]) -> Vec<StitchCmd> {
    let mut out: Vec<StitchCmd> = Vec::new();
    for w in pts.windows(2) {
        let l = line(w[0], w[1], 2.5);
        let skip = usize::from(!out.is_empty());
        out.extend(l.into_iter().skip(skip));
    }
    out
}

#[test]
fn applique_units_share_stops_and_drop_hidden_covers() {
    let mk = || {
        let mut o = Object::new(
            Shape::Path { path: Path::rect(0.0, 0.0, 1.0, 1.0) },
            StitchKind::Applique(Default::default()),
            0,
        );
        o.locks = no_locks();
        o
    };
    let (lower, upper) = (mk(), mk());
    let list = vec![applique_stitches(&lower, 0.0, 0.0, 20.0), applique_stitches(&upper, 10.0, 10.0, 20.0)];
    let m = machine();
    let separate = plan_list(&design_of(&[&lower, &upper]), &list, &m);
    assert_eq!(count(&separate, CmdKind::Stop), 4);
    let mut d = design_of(&[&lower, &upper]);
    d.branches.push(BranchUnit { id: uuid_like(), members: vec![lower.id, upper.id], redwork: false });
    let batched = plan_list(&d, &list, &m);
    check(&batched);
    assert_eq!(count(&batched, CmdKind::Stop), 2, "one stop after all placements, one after all tack-downs");
    // Both placement rings come before the first stop.
    let first_stop = batched.commands.iter().position(|c| c.kind == CmdKind::Stop).unwrap();
    let before: Vec<Point> = batched.commands[..first_stop]
        .iter()
        .filter(|c| c.kind == CmdKind::Stitch)
        .map(|c| c.pos())
        .collect();
    assert!(
        before.iter().any(|q| q.dist(p(30.0, 30.0)) < 1e-9)
            && before.iter().any(|q| q.dist(p(20.0, 0.0)) < 1e-9)
    );
    // The lower cover is gone deep inside the upper piece (e.g. its corner at (20, 20)).
    let last_stop = batched.commands.iter().rposition(|c| c.kind == CmdKind::Stop).unwrap();
    let covers: Vec<Point> =
        batched.commands[last_stop..].iter().filter(|c| c.kind == CmdKind::Stitch).map(|c| c.pos()).collect();
    assert!(!covers.iter().any(|q| q.x > 12.5 && q.x < 21.5 && q.y > 12.5 && q.y < 21.5));
    assert!(batched.stitch_count() < separate.stitch_count());
}
