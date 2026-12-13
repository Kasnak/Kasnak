//! Wave K2 planner tests: per-object connectors (SQ-06), travel length (SQ-07), design start /
//! end anchors (SQ-11), and the D-45 guard that old designs plan exactly as before.

use super::*;
use kasnak_core::defaults::{builtin_fabrics, builtin_machines};
use kasnak_core::{
    Anchor, CmdKind, Connector, FillParams, LockSettings, LockStyle, Object, Path, Point, RunParams,
    SatinParams, Shape, StitchCmd, StitchKind, TextSpec,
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

/// Lock settings of objects saved before D-48 (back-and-forth 0.7 mm × 3, same tie-off).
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

/// A fill with the pre-D-48 locks (the planner tests below were written against them).
fn fill(thread: usize) -> Object {
    let mut o = Object::new(
        Shape::Path { path: Path::rect(0.0, 0.0, 1.0, 1.0) },
        StitchKind::Fill(FillParams::default()),
        thread,
    );
    o.locks = legacy_locks();
    o
}

fn run(thread: usize) -> Object {
    let mut o = Object::new(
        Shape::Path { path: Path::rect(0.0, 0.0, 1.0, 1.0) },
        StitchKind::Run(RunParams::default()),
        thread,
    );
    o.locks = legacy_locks();
    o
}

fn no_locks(mut o: Object) -> Object {
    o.locks = LockSettings { tie_in: false, tie_off: false, style: LockStyle::None, ..Default::default() };
    o
}

/// Rows every 0.5 mm over a `size` square (a dense area object).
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

fn plan_list(d: &Design, list: &[ObjectStitches], m: &MachineProfile) -> StitchPattern {
    let f = builtin_fabrics().remove(0);
    let refs: Vec<&ObjectStitches> = list.iter().collect();
    plan(d, &refs, &PlanContext { machine: m, fabric: &f }).unwrap()
}

fn design_of(objects: &[&Object]) -> Design {
    let mut d = Design::new();
    d.objects = objects.iter().map(|o| (*o).clone()).collect();
    d
}

fn count(p: &StitchPattern, k: CmdKind) -> usize {
    p.commands.iter().filter(|c| c.kind == k).count()
}

/// Same output guarantees as the main planner tests.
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

/// FNV-1a over the exact command stream and thread colours.
fn fingerprint(p: &StitchPattern) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut eat = |v: u64| {
        for b in v.to_le_bytes() {
            h ^= b as u64;
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
    };
    for c in &p.commands {
        eat(c.x.to_bits());
        eat(c.y.to_bits());
        eat(c.kind as u64);
    }
    for t in &p.threads {
        eat(u64::from(t.color.r) << 16 | u64::from(t.color.g) << 8 | u64::from(t.color.b));
    }
    h
}

/// A design exercising every planner path: colour blocks, hidden travel under a later fill,
/// reordering within a block, reversible runs, a text object with glyph jumps, stops, an
/// internal generator trim and default locks.
fn rich_design() -> (Design, Vec<ObjectStitches>) {
    let mut objects: Vec<Object> = Vec::new();
    let mut stitches: Vec<ObjectStitches> = Vec::new();
    let mut push = |o: Object, s: Vec<StitchCmd>| {
        stitches.push(ObjectStitches::new(o.id, s));
        objects.push(o);
    };
    // Hidden travel: A → B under the later large fill C.
    let a = fill(0);
    push(a.clone(), square(&a, 0.0, 0.0, 6.0).stitches);
    let b = fill(0);
    push(b.clone(), square(&b, 16.0, 0.0, 6.0).stitches);
    let c = fill(2);
    push(c.clone(), square(&c, -2.0, -2.0, 28.0).stitches);
    // A block listed far-near-far (reordered), then runs that may be reversed.
    for x in [0.0, 80.0, 20.0, 60.0, 40.0] {
        let o = fill(1);
        push(o.clone(), square(&o, x, 40.0, 4.0).stitches);
    }
    for k in 0..3 {
        let y = 60.0 + k as f64 * 3.0;
        let (from, to) = if k % 2 == 0 { (p(30.0, y), p(0.0, y)) } else { (p(0.0, y), p(30.0, y)) };
        push(run(1), line(from, to, 2.5));
    }
    // A text object: glyphs joined by jumps (short and long).
    let mut text = Object::new(
        Shape::Text(TextSpec { text: "AB".into(), ..Default::default() }),
        StitchKind::Satin(SatinParams::default()),
        3,
    );
    text.locks = legacy_locks();
    let mut t = line(p(0.0, 80.0), p(10.0, 80.0), 2.5);
    t.push(StitchCmd::jump(p(11.5, 80.0)));
    t.extend(line(p(11.5, 80.0), p(11.5, 90.0), 2.5));
    t.push(StitchCmd::jump(p(25.0, 80.0)));
    t.extend(line(p(25.0, 80.0), p(35.0, 90.0), 2.5));
    push(text, t);
    // Applique-like stops and an internal trim.
    let mut s = line(p(50.0, 80.0), p(60.0, 80.0), 2.5);
    s.push(StitchCmd::new(60.0, 80.0, CmdKind::Stop));
    s.extend(line(p(60.0, 80.0), p(50.0, 80.0), 2.5));
    s.push(StitchCmd::new(50.0, 80.0, CmdKind::Trim));
    s.push(StitchCmd::jump(p(50.0, 95.0)));
    s.extend(line(p(50.0, 95.0), p(65.0, 95.0), 2.5));
    push(fill(3), s);
    // Same thread far away, no cover: jump + trim; then a short travel run.
    let far = fill(3);
    push(far.clone(), square(&far, 100.0, 100.0, 5.0).stitches);
    let near = no_locks(fill(3));
    push(near.clone(), square(&near, 106.5, 100.0, 5.0).stitches);
    let mut d = Design::new();
    d.settings.defaults_version = 4; // a design saved before defaults v5 (D-67)
    d.objects = objects;
    (d, stitches)
}

/// D-45: designs that leave the new fields at their defaults (connector Auto, start / end
/// Auto, travel length 2.5) plan bit for bit as before wave K2. The fingerprints were taken
/// with the planner of commit b03e2df.
#[test]
fn defaults_plan_exactly_as_before_k2() {
    let (d, s) = rich_design();
    let m = machine();
    let mut no_trimmer = m.clone();
    no_trimmer.trimmer = false;
    let mut coarse = m.clone();
    coarse.min_stitch = 1.0;
    let mut wide = d.clone();
    wide.settings.travel_threshold = 6.0;
    let mut cap = d.clone();
    cap.settings.fabric = "cap".into();
    let prints: Vec<u64> = [(&d, &m), (&d, &no_trimmer), (&d, &coarse), (&wide, &m), (&cap, &m)]
        .iter()
        .map(|(d, m)| {
            let pat = plan_list(d, &s, m);
            check(&pat);
            fingerprint(&pat)
        })
        .collect();
    eprintln!("fingerprints: {prints:#x?}");
    assert_eq!(prints, BEFORE_K2);
}

const BEFORE_K2: [u64; 5] =
    [0xb5cd6372183b7c4a, 0x77bcbc172e93f4da, 0x3629a0ccab07a926, 0xc25d0a78e0f5cc9a, 0xc22820de7e9d7d39];

// ----- SQ-07 travel length -------------------------------------------------------------------

/// Longest stitch between consecutive needle drops.
fn longest_stitch(cmds: &[StitchCmd]) -> f64 {
    cmds.windows(2)
        .filter(|w| w[0].kind == CmdKind::Stitch && w[1].kind == CmdKind::Stitch)
        .map(|w| w[0].pos().dist(w[1].pos()))
        .fold(0.0, f64::max)
}

#[test]
fn travel_length_sets_travel_stitches() {
    let (a, b) = (no_locks(fill(0)), no_locks(fill(0)));
    // Objects made of 1 mm stitches, 9 mm apart: the connection is the only longer stitch.
    let s = vec![
        ObjectStitches::new(a.id, line(p(0.0, 0.0), p(5.0, 0.0), 1.0)),
        ObjectStitches::new(b.id, line(p(14.0, 0.0), p(20.0, 0.0), 1.0)),
    ];
    let mut d = design_of(&[&a, &b]);
    d.settings.travel_threshold = 10.0;
    let m = machine();
    let base = plan_list(&d, &s, &m);
    check(&base);
    assert!((longest_stitch(&base.commands) - 9.0 / 4.0).abs() < 1e-9, "default 2.5: 4 stitches of 2.25");
    d.settings.travel_length = 1.5;
    let short = plan_list(&d, &s, &m);
    check(&short);
    assert!(longest_stitch(&short.commands) <= 1.5 + 1e-9);
    assert_eq!(short.stitch_count(), base.stitch_count() + 2, "9 mm: 6 stitches instead of 4");
    // Clamped to the machine (7 mm max, 0.3 mm min); nonsense falls back to 2.5.
    d.settings.travel_length = 50.0;
    assert_eq!(travel_length(&d, &m), 7.0);
    d.settings.travel_length = 0.01;
    assert_eq!(travel_length(&d, &m), 0.3);
    d.settings.travel_length = f64::NAN;
    assert_eq!(travel_length(&d, &m), TRAVEL_STITCH_MAX);
    assert_eq!(plan_list(&d, &s, &m), base);
}

#[test]
fn travel_length_applies_to_hidden_travel() {
    let (a, b, c) = (fill(0), fill(0), fill(2));
    let s = vec![square(&a, 0.0, 0.0, 6.0), square(&b, 16.0, 0.0, 6.0), square(&c, -2.0, -2.0, 28.0)];
    let mut d = design_of(&[&a, &b, &c]);
    d.settings.travel_length = 1.2;
    let pat = plan_list(&d, &s, &machine());
    check(&pat);
    let cc = pat.commands.iter().position(|c| c.kind == CmdKind::ColorChange).unwrap();
    assert_eq!(count(&pat, CmdKind::Trim), 2, "hidden travel, no trim");
    // The hop between the squares (x 6..16) is split into stitches of at most 1.2 mm.
    let hop: Vec<&StitchCmd> = pat.commands[..cc]
        .iter()
        .filter(|c| c.kind == CmdKind::Stitch && c.x > 6.0 + 1e-9 && c.x < 16.0 - 1e-9)
        .collect();
    assert!(hop.len() >= 8, "{}", hop.len());
    for w in hop.windows(2) {
        assert!(w[0].pos().dist(w[1].pos()) <= 1.2 + 1e-9);
    }
}

// ----- SQ-06 connectors ----------------------------------------------------------------------

/// Two same-thread fills 0.5 mm apart (normally one direct stitch), `connector` on the first.
fn close_pair(connector: Connector) -> (Design, Vec<ObjectStitches>) {
    let mut a = fill(0);
    a.connector = connector;
    let b = fill(0);
    let s = vec![
        ObjectStitches::new(a.id, line(p(0.0, 0.0), p(10.0, 0.0), 2.5)),
        ObjectStitches::new(b.id, line(p(10.5, 0.0), p(20.0, 0.0), 2.5)),
    ];
    (design_of(&[&a, &b]), s)
}

#[test]
fn trim_connector_always_trims() {
    let m = machine();
    let (d, s) = close_pair(Connector::Auto);
    let auto = plan_list(&d, &s, &m);
    assert_eq!(count(&auto, CmdKind::Trim), 1, "only the final trim");
    let (d, s) = close_pair(Connector::Trim);
    let pat = plan_list(&d, &s, &m);
    check(&pat);
    assert_eq!(count(&pat, CmdKind::Trim), 2);
    let ti = pat.commands.iter().position(|c| c.kind == CmdKind::Trim).unwrap();
    // Tie-off before the trim (back along the object), jump, needle drop and tie-in after it.
    let before: Vec<Point> = pat.commands[ti - 4..ti].iter().map(|c| c.pos()).collect();
    assert_eq!(before, vec![p(10.0, 0.0), p(9.3, 0.0), p(10.0, 0.0), p(9.3, 0.0)]);
    assert_eq!(pat.commands[ti + 1].kind, CmdKind::Jump);
    assert_eq!(pat.commands[ti + 2].pos(), p(10.5, 0.0));
    assert!(pat.stitch_count() > auto.stitch_count(), "locks around the trim");
    // Without a trimmer: locks only (the thread is cut by hand), no trim command.
    let mut no_trimmer = m.clone();
    no_trimmer.trimmer = false;
    let pat = plan_list(&d, &s, &no_trimmer);
    check(&pat);
    assert_eq!(count(&pat, CmdKind::Trim), 0);
    assert_eq!(count(&pat, CmdKind::Jump), 1);
}

#[test]
fn stop_connector_pauses_without_colour_change() {
    let (d, s) = close_pair(Connector::Stop);
    let pat = plan_list(&d, &s, &machine());
    check(&pat);
    assert_eq!(pat.stop_count(), 1);
    assert_eq!(pat.color_change_count(), 0);
    assert_eq!(pat.threads.len(), 1);
    let si = pat.commands.iter().position(|c| c.kind == CmdKind::Stop).unwrap();
    assert_eq!(pat.commands[si - 1].kind, CmdKind::Trim, "tie-off and trim before the stop");
    assert_eq!(pat.commands[si + 1].kind, CmdKind::Jump);
    // On a thread change the colour change already pauses: no extra stop.
    let mut a = fill(0);
    a.connector = Connector::Stop;
    let b = fill(1);
    let s = vec![
        ObjectStitches::new(a.id, line(p(0.0, 0.0), p(10.0, 0.0), 2.5)),
        ObjectStitches::new(b.id, line(p(10.5, 0.0), p(20.0, 0.0), 2.5)),
    ];
    let pat = plan_list(&design_of(&[&a, &b]), &s, &machine());
    check(&pat);
    assert_eq!(pat.stop_count(), 0);
    assert_eq!(pat.color_change_count(), 1);
}

#[test]
fn last_object_connector_is_ignored() {
    let (d, s) = close_pair(Connector::Auto);
    let auto = plan_list(&d, &s, &machine());
    for c in [Connector::Trim, Connector::Travel, Connector::Stop] {
        let mut d = d.clone();
        d.objects[1].connector = c;
        assert_eq!(plan_list(&d, &s, &machine()), auto, "{c:?}");
    }
}

#[test]
fn travel_connector_never_trims() {
    let m = machine();
    let mk = |connector: Connector, gap: f64| {
        let mut a = no_locks(fill(0));
        a.connector = connector;
        let b = no_locks(fill(0));
        let s = vec![
            ObjectStitches::new(a.id, line(p(0.0, 0.0), p(10.0, 0.0), 2.5)),
            ObjectStitches::new(b.id, line(p(10.0 + gap, 0.0), p(20.0 + gap, 0.0), 2.5)),
        ];
        (design_of(&[&a, &b]), s)
    };
    for gap in [30.0, 80.0] {
        let (d, s) = mk(Connector::Auto, gap);
        let auto = plan_list(&d, &s, &m);
        assert_eq!(count(&auto, CmdKind::Trim), 2, "Auto: jump + trim");
        let (d, s) = mk(Connector::Travel, gap);
        let pat = plan_list(&d, &s, &m);
        check(&pat);
        assert_eq!(count(&pat, CmdKind::Trim), 1, "only the final trim");
        assert_eq!(count(&pat, CmdKind::Jump), 0);
        assert!(longest_stitch(&pat.commands) <= 2.5 + 1e-9);
        let travel = (gap / 2.5).ceil() as usize - 1;
        assert_eq!(pat.stitch_count(), s[0].stitch_count() + s[1].stitch_count() + travel);
    }
    // A hidden way is preferred: the run detours through a later cover around a gap.
    let mut a = fill(0);
    a.connector = Connector::Travel;
    let b = fill(0);
    let c = fill(2);
    // A later cover around the exit, around the entry and below the straight line (y ≥ 4),
    // which is not covered between x = 3 and 13.
    let mut cover = square(&c, -3.0, 4.0, 22.0).stitches;
    cover.extend(square(&c, -3.0, -1.0, 6.0).stitches);
    cover.extend(square(&c, 13.0, -1.0, 6.0).stitches);
    let s = vec![
        ObjectStitches::new(a.id, line(p(-1.0, 2.0), p(0.0, 2.0), 0.5)),
        ObjectStitches::new(b.id, line(p(16.0, 2.0), p(17.0, 2.0), 0.5)),
        ObjectStitches::new(c.id, cover),
    ];
    let pat = plan_list(&design_of(&[&a, &b, &c]), &s, &m);
    check(&pat);
    let cc = pat.commands.iter().position(|c| c.kind == CmdKind::ColorChange).unwrap();
    let first = pat.commands.iter().position(|c| c.kind == CmdKind::Stitch).unwrap();
    assert!(
        pat.commands[first..cc].iter().all(|c| c.kind != CmdKind::Jump),
        "no jump before the colour change"
    );
    assert_eq!(count(&pat, CmdKind::Trim), 2, "trims only at the colour change and the end");
    assert!(
        pat.commands[..cc].iter().any(|c| c.kind == CmdKind::Stitch && c.y > 4.0),
        "the travel detours under the later cover"
    );
}

#[test]
fn reordering_keeps_explicit_successors() {
    // Same-thread squares listed far-near-far: reordering chains them by distance, but an
    // object with an explicit connector keeps its successor.
    let mut objs: Vec<Object> = (0..5).map(|_| no_locks(fill(0))).collect();
    let xs = [0.0, 80.0, 20.0, 60.0, 40.0];
    let s: Vec<ObjectStitches> = objs.iter().zip(xs).map(|(o, x)| square(o, x, 10.0, 4.0)).collect();
    // x of the first needle drop after each jump (the object entries).
    let entries_x = |pat: &StitchPattern| -> Vec<f64> {
        pat.commands.windows(2).filter(|w| w[0].kind == CmdKind::Jump).map(|w| w[1].x).collect()
    };
    let refs: Vec<&Object> = objs.iter().collect();
    let free = plan_list(&design_of(&refs), &s, &machine());
    assert_eq!(entries_x(&free), vec![0.0, 20.0, 40.0, 60.0, 80.0]);
    objs[0].connector = Connector::Trim; // keeps x = 80 right after x = 0
    let refs: Vec<&Object> = objs.iter().collect();
    let kept = plan_list(&design_of(&refs), &s, &machine());
    check(&kept);
    let xs = entries_x(&kept);
    let at = xs.iter().position(|&x| x == 0.0).unwrap();
    assert_eq!(xs[at + 1], 80.0, "{xs:?}");
    // The last object of a colour block keeps the next block's first object after it.
    let mut objs: Vec<Object> = (0..3).map(|_| no_locks(fill(0))).collect();
    objs.push(no_locks(fill(1)));
    objs[2].connector = Connector::Stop;
    let xs = [40.0, 0.0, 20.0, 60.0];
    let s: Vec<ObjectStitches> = objs.iter().zip(xs).map(|(o, x)| square(o, x, 10.0, 4.0)).collect();
    let refs: Vec<&Object> = objs.iter().collect();
    let pat = plan_list(&design_of(&refs), &s, &machine());
    check(&pat);
    let cc = pat.commands.iter().position(|c| c.kind == CmdKind::ColorChange).unwrap();
    let last_entry = pat.commands[..cc].windows(2).rev().find(|w| w[0].kind == CmdKind::Jump).map(|w| w[1].x);
    assert_eq!(last_entry, Some(20.0), "the object with the connector is still the last of its block");
}

// ----- SQ-11 start / end anchors -------------------------------------------------------------

#[test]
fn start_and_end_anchors() {
    let (d, s) = close_pair(Connector::Auto);
    let m = machine();
    let auto = plan_list(&d, &s, &m);
    // Centre start = the stream's origin: nothing changes at the start.
    let mut centre = d.clone();
    centre.settings.start = Anchor::Centre;
    assert_eq!(plan_list(&centre, &s, &m), auto);
    // Centre end: tie-off, trim, move back to the hoop centre, end.
    centre.settings.end = Anchor::Centre;
    let pat = plan_list(&centre, &s, &m);
    check(&pat);
    let n = pat.commands.len();
    assert_eq!(pat.commands[n - 3].kind, CmdKind::Trim);
    assert_eq!((pat.commands[n - 2].kind, pat.commands[n - 2].pos()), (CmdKind::Jump, Point::ZERO));
    assert_eq!((pat.commands[n - 1].kind, pat.commands[n - 1].pos()), (CmdKind::End, Point::ZERO));
    assert_eq!(count(&pat, CmdKind::Trim), count(&auto, CmdKind::Trim), "no extra trim");
    assert_eq!(pat.stitch_count(), auto.stitch_count());
    // A chosen point: the frame moves there first, then to the first stitch (two moves).
    let mut point = d.clone();
    point.settings.start = Anchor::Point { at: p(-30.0, 40.0) };
    point.settings.end = Anchor::Point { at: p(50.0, -20.0) };
    let pat = plan_list(&point, &s, &m);
    check(&pat);
    let n = pat.commands.len();
    assert_eq!((pat.commands[0].kind, pat.commands[0].pos()), (CmdKind::Jump, p(-30.0, 40.0)));
    assert_eq!((pat.commands[1].kind, pat.commands[1].pos()), (CmdKind::Jump, p(0.0, 0.0)));
    assert_eq!(pat.commands[2].kind, CmdKind::Stitch);
    assert_eq!(pat.commands[n - 2].pos(), p(50.0, -20.0));
    // (The plain design starts at the origin itself: no jump there.)
    assert_eq!(count(&auto, CmdKind::Jump), 0);
    assert_eq!(count(&pat, CmdKind::Jump), 3);
    // Without a trimmer: tie-off, then the move (the jump thread is cut by hand).
    let mut no_trimmer = m.clone();
    no_trimmer.trimmer = false;
    let pat = plan_list(&centre, &s, &no_trimmer);
    check(&pat);
    assert_eq!(count(&pat, CmdKind::Trim), 0);
    assert_eq!(pat.commands[pat.commands.len() - 2].kind, CmdKind::Jump);
    // Non-finite points are ignored; an empty design stays empty.
    let mut bad = d.clone();
    bad.settings.start = Anchor::Point { at: p(f64::NAN, 0.0) };
    bad.settings.end = Anchor::Point { at: p(0.0, f64::INFINITY) };
    assert_eq!(plan_list(&bad, &s, &m), auto);
    assert!(plan_list(&centre, &[], &m).commands.is_empty());
}

// ----- D-48 locks ------------------------------------------------------------------------------

#[test]
fn default_locks_follow_the_reference() {
    // New objects tie in with a run-back (two 1 mm steps along the path and back to the start)
    // and tie off with one 0.5 mm stitch back along the path and forward (D-48).
    let o = Object::new(
        Shape::Path { path: Path::rect(0.0, 0.0, 1.0, 1.0) },
        StitchKind::Fill(FillParams::default()),
        0,
    );
    let s = vec![ObjectStitches::new(o.id, line(p(5.0, 5.0), p(15.0, 5.0), 2.5))];
    let pat = plan_list(&design_of(&[&o]), &s, &machine());
    check(&pat);
    let pts: Vec<(CmdKind, f64)> = pat.commands.iter().map(|c| (c.kind, c.x)).collect();
    use CmdKind::{End, Jump, Stitch, Trim};
    assert_eq!(
        pts,
        vec![
            (Jump, 5.0),
            (Stitch, 5.0),
            (Stitch, 6.0),
            (Stitch, 7.0),
            (Stitch, 6.0),
            (Stitch, 5.0),
            (Stitch, 7.5),
            (Stitch, 10.0),
            (Stitch, 12.5),
            (Stitch, 15.0),
            (Stitch, 14.5),
            (Stitch, 15.0),
            (Trim, 15.0),
            (End, 15.0),
        ]
    );
}

#[test]
fn run_back_locks_respect_min_stitch() {
    // Same sweep as for the other styles: short first segments, folds, zig-zags.
    let m = machine();
    let mut paths: Vec<Vec<StitchCmd>> = Vec::new();
    for k in 0..30 {
        let first = 0.3 + k as f64 * 0.05;
        let mut v = vec![StitchCmd::stitch(p(0.0, 0.0)), StitchCmd::stitch(p(first, 0.0))];
        for i in 0..8 {
            let y = if i % 2 == 0 { 0.4 + 0.1 * (k % 4) as f64 } else { 0.0 };
            v.push(StitchCmd::stitch(p(first - 0.35 * (i + 1) as f64, y)));
        }
        paths.push(v);
    }
    for count in 1..=4u8 {
        for length in [0.3, 0.5, 1.0, 1.5] {
            for (tie_off_style, tie_off_length) in [(None, None), (Some(LockStyle::BackAndForth), Some(0.5))]
            {
                for cmds in &paths {
                    let mut o = fill(0);
                    o.locks = LockSettings {
                        style: LockStyle::RunBack,
                        length,
                        count,
                        tie_off_style,
                        tie_off_length,
                        tie_off_count: Some(2),
                        ..legacy_locks()
                    };
                    let s = vec![ObjectStitches::new(o.id, cmds.clone())];
                    let pat = plan_list(&design_of(&[&o]), &s, &m);
                    check(&pat);
                    let short = pat
                        .commands
                        .windows(2)
                        .filter(|w| w[0].kind == CmdKind::Stitch && w[1].kind == CmdKind::Stitch)
                        .map(|w| w[0].pos().dist(w[1].pos()))
                        .fold(f64::INFINITY, f64::min);
                    assert!(short >= m.min_stitch - 1e-9, "count {count} length {length}: {short} mm stitch");
                }
            }
        }
    }
}

#[test]
fn legacy_locks_are_unchanged_by_the_tie_off_fields() {
    // Objects without tie-off fields lock exactly like the explicit same settings.
    let mut a = fill(0);
    let s = vec![ObjectStitches::new(a.id, line(p(0.0, 0.0), p(10.0, 0.0), 2.5))];
    let legacy = plan_list(&design_of(&[&a]), &s, &machine());
    a.locks.tie_off_style = Some(LockStyle::BackAndForth);
    a.locks.tie_off_length = Some(0.7);
    a.locks.tie_off_count = Some(3);
    assert_eq!(plan_list(&design_of(&[&a]), &s, &machine()), legacy);
    // A different tie-off changes only the tie-off.
    a.locks.tie_off_length = Some(0.5);
    a.locks.tie_off_count = Some(2);
    let pat = plan_list(&design_of(&[&a]), &s, &machine());
    let n = pat.commands.len();
    assert_eq!(pat.commands[..n - 4], legacy.commands[..n - 4]);
    let tail: Vec<f64> = pat.commands[n - 5..].iter().map(|c| c.x).collect();
    assert_eq!(tail, vec![10.0, 9.5, 10.0, 10.0, 10.0]);
}
