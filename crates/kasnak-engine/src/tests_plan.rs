//! Tests for the planning features of wave K2: per-object connectors (SQ-06), travel length
//! (SQ-07), design start / end anchors (SQ-11), overlap removal (EF-20) and the density grid
//! (CV-23), plus the D-45 regression guard (designs saved before the wave plan exactly as
//! before).

use super::*;
use kasnak_core::{Affine, Connector, FillParams, Path, RunParams, SatinParams, TextSpec};

// ----- D-45 regression: replay planner inputs captured before wave K2 ------------------------

/// One captured planning case: the design, the profiles, the generated stitches of the visible
/// objects (planner input) and the planned stream (planner output). Stitch positions are stored
/// as exact `f64` bits (JSON number parsing is not guaranteed to round-trip).
#[derive(Serialize, Deserialize)]
struct PlanCase {
    name: String,
    design: Design,
    machine: MachineProfile,
    fabric: FabricProfile,
    objects: Vec<(ObjectId, Vec<[u64; 3]>)>,
    pattern: Vec<[u64; 3]>,
    threads: Vec<Thread>,
}

fn exact(cmds: &[StitchCmd]) -> Vec<[u64; 3]> {
    cmds.iter().map(|c| [c.x.to_bits(), c.y.to_bits(), c.kind as u64]).collect()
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

/// Designs used for the capture: every `.kas` under `tests/qa`, the SVG and machine samples,
/// the 100k benchmark and a few synthetic designs (text, applique, runs, caps).
fn capture_designs() -> Vec<(String, Engine)> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut out: Vec<(String, Engine)> = Vec::new();
    for dir in ["tests/qa/designs", "tests/qa/inputs"] {
        let Ok(rd) = std::fs::read_dir(root.join(dir)) else { continue };
        let mut paths: Vec<std::path::PathBuf> = rd.filter_map(|e| e.ok().map(|e| e.path())).collect();
        paths.sort();
        for p in paths {
            if p.extension().is_some_and(|x| x == "kas") {
                let mut e = Engine::new();
                if e.load_kas(&std::fs::read(&p).unwrap()).is_ok() {
                    out.push((format!("{dir}/{}", p.file_name().unwrap().to_string_lossy()), e));
                }
            }
        }
    }
    for dir in ["tests/samples/svg", "tests/samples/machine", "tests/e2e"] {
        let Ok(rd) = std::fs::read_dir(root.join(dir)) else { continue };
        let mut paths: Vec<std::path::PathBuf> = rd.filter_map(|e| e.ok().map(|e| e.path())).collect();
        paths.sort();
        for p in paths {
            let name = p.file_name().unwrap().to_string_lossy().to_string();
            let mut e = Engine::new();
            if e.import_file(&name, &std::fs::read(&p).unwrap()).is_ok() {
                out.push((format!("{dir}/{name}"), e));
            }
        }
    }
    out.push(("synthetic/mixed".into(), synthetic_mixed()));
    let mut cap = synthetic_mixed();
    let mut settings = cap.design().settings.clone();
    settings.fabric = "cap".into();
    settings.travel_threshold = 6.0;
    cap.apply(Command::SetSettings { settings }).unwrap();
    out.push(("synthetic/mixed-cap".into(), cap));
    out
}

/// A design with text, an applique, runs that can be reversed, overlapping fills of several
/// colours and same-colour objects far apart.
fn synthetic_mixed() -> Engine {
    let mut e = Engine::new();
    let mut objects = vec![
        Object::new(
            Shape::Path { path: Path::rect(-40.0, -20.0, 80.0, 40.0) },
            StitchKind::Fill(FillParams::default()),
            0,
        ),
        Object::new(
            Shape::Text(TextSpec { text: "Kasnak".into(), height_mm: 12.0, ..Default::default() }),
            StitchKind::Satin(SatinParams::default()),
            1,
        ),
        Object::new(
            Shape::Path { path: Path::ellipse(55.0, 0.0, 10.0, 10.0) },
            StitchKind::Applique(Default::default()),
            2,
        ),
    ];
    for k in 0..6 {
        let y = -30.0 + k as f64 * 12.0;
        objects.push(Object::new(
            Shape::Path { path: Path::polyline(&[Point::new(-70.0, y), Point::new(-50.0, y + 4.0)], false) },
            StitchKind::Run(RunParams::default()),
            3,
        ));
    }
    for k in 0..4 {
        let x = -60.0 + k as f64 * 35.0;
        objects.push(Object::new(
            Shape::Path { path: Path::rect(x, 30.0, 8.0, 8.0) },
            StitchKind::Fill(FillParams::default()),
            k % 2,
        ));
    }
    objects.push(Object::new(
        Shape::Column {
            rail_a: Path::polyline(&[Point::new(-40.0, 45.0), Point::new(40.0, 45.0)], false),
            rail_b: Path::polyline(&[Point::new(-40.0, 49.0), Point::new(40.0, 49.0)], false),
            rungs: vec![],
        },
        StitchKind::Satin(SatinParams::default()),
        0,
    ));
    let commands = objects.into_iter().map(|object| Command::AddObject { object, index: None }).collect();
    e.apply(Command::Batch { commands, label: "synthetic".into() }).unwrap();
    e
}

fn capture_case(name: &str, e: &mut Engine) -> Vec<PlanCase> {
    let design = e.design_arc();
    let objects: Vec<ObjectStitches> = design
        .objects
        .iter()
        .filter(|o| o.visible)
        .filter_map(|o| e.object_stitches(o.id).ok())
        .map(|s| (*s).clone())
        .collect();
    let machine = e.machine();
    let fabric = e.fabric();
    let refs: Vec<&ObjectStitches> = objects.iter().collect();
    let mut cases = Vec::new();
    // As planned by the engine, plus variants without a trimmer and with a larger minimum
    // stitch (they exercise the lock / cut paths).
    let mut no_trimmer = machine.clone();
    no_trimmer.trimmer = false;
    let mut long_min = machine.clone();
    long_min.min_stitch = 0.6;
    for (suffix, m) in [("", machine), ("#no-trimmer", no_trimmer), ("#min-0.6", long_min)] {
        let ctx = kasnak_plan::PlanContext { machine: &m, fabric: &fabric };
        let pattern = kasnak_plan::plan(&design, &refs, &ctx).unwrap();
        cases.push(PlanCase {
            name: format!("{name}{suffix}"),
            design: (*design).clone(),
            machine: m.clone(),
            fabric: fabric.clone(),
            objects: objects.iter().map(|s| (s.object, exact(&s.stitches))).collect(),
            pattern: exact(&pattern.commands),
            threads: pattern.threads,
        });
    }
    cases
}

/// Capture planner inputs and outputs into `$KASNAK_PLAN_CAPTURE` (a directory). Run once
/// with the planner of a known-good revision; [`replay_plan_capture`] then checks that the
/// current planner produces identical streams from the same inputs.
#[test]
#[ignore]
fn capture_plan_baseline() {
    let Ok(dir) = std::env::var("KASNAK_PLAN_CAPTURE") else { return };
    std::fs::create_dir_all(&dir).unwrap();
    let mut n = 0;
    for (name, mut e) in capture_designs() {
        for case in capture_case(&name, &mut e) {
            let file = format!("{dir}/{n:03}.json");
            std::fs::write(&file, serde_json::to_vec(&case).unwrap()).unwrap();
            n += 1;
        }
    }
    eprintln!("captured {n} cases into {dir}");
}

/// Re-plan every case captured by [`capture_plan_baseline`] and compare the streams exactly.
#[test]
#[ignore]
fn replay_plan_capture() {
    let Ok(dir) = std::env::var("KASNAK_PLAN_CAPTURE") else { return };
    let mut paths: Vec<std::path::PathBuf> =
        std::fs::read_dir(&dir).unwrap().filter_map(|e| e.ok().map(|e| e.path())).collect();
    paths.sort();
    let mut checked = 0;
    let mut stitches = 0;
    let mut failed = Vec::new();
    for p in paths {
        let case: PlanCase = serde_json::from_slice(&std::fs::read(&p).unwrap()).unwrap();
        let objects: Vec<ObjectStitches> =
            case.objects.iter().map(|(id, c)| ObjectStitches::new(*id, from_exact(c))).collect();
        let refs: Vec<&ObjectStitches> = objects.iter().collect();
        let ctx = kasnak_plan::PlanContext { machine: &case.machine, fabric: &case.fabric };
        let now = kasnak_plan::plan(&case.design, &refs, &ctx).unwrap();
        if now.commands != from_exact(&case.pattern) || now.threads != case.threads {
            failed.push(case.name.clone());
        }
        checked += 1;
        stitches += now.stitch_count();
    }
    eprintln!("replayed {checked} cases ({stitches} stitches)");
    assert!(failed.is_empty(), "planner output changed for {failed:?}");
}

// ----- helpers ---------------------------------------------------------------------------------

fn rect_fill(x: f64, y: f64, w: f64, h: f64, thread: usize) -> Object {
    Object::new(Shape::Path { path: Path::rect(x, y, w, h) }, StitchKind::Fill(FillParams::default()), thread)
}

fn engine_with(objects: Vec<Object>) -> Engine {
    let mut e = Engine::new();
    let commands = objects.into_iter().map(|object| Command::AddObject { object, index: None }).collect();
    e.apply(Command::Batch { commands, label: "test".into() }).unwrap();
    e
}

fn set_object(e: &mut Engine, o: Object) {
    e.apply(Command::UpdateObject { object: o }).unwrap();
}

fn needles(s: &ObjectStitches) -> Vec<Point> {
    s.stitches.iter().filter(|c| c.kind == CmdKind::Stitch).map(|c| c.pos()).collect()
}

/// Needle drops of `s` lying inside the square `[lo, hi]²`.
fn inside(s: &ObjectStitches, lo: f64, hi: f64) -> usize {
    needles(s).iter().filter(|p| p.x > lo && p.x < hi && p.y > lo && p.y < hi).count()
}

/// Every 0.5 mm cell around `[lo, hi]²` has at least one thread layer.
fn assert_covered(e: &mut Engine, lo: f64, hi: f64) {
    assert_covered_rect(e, Rect::new(Point::new(lo, lo), Point::new(hi, hi)));
}

/// Every 0.5 mm cell around `r` has at least one thread layer (no fabric shows).
fn assert_covered_rect(e: &mut Engine, r: Rect) {
    let g = e.density_grid(0.5).unwrap();
    let mut y = r.min.y;
    while y <= r.max.y {
        let mut x = r.min.x;
        while x <= r.max.x {
            assert!(g.at_point(Point::new(x, y)) >= 1, "bare fabric at ({x:.2}, {y:.2})");
            x += 0.25;
        }
        y += 0.25;
    }
}

/// No `cell`-sized cell inside `r` that has thread in `whole` is bare in `cut` (overlap removal
/// opens no gap). Cells on the object's outer edge are left out (`r` lies inside the object):
/// there a partly covered cell can round either way.
fn assert_no_new_gaps(whole: &mut Engine, cut: &mut Engine, r: Rect, cell: f64) {
    let (a, b) = (whole.density_grid(cell).unwrap(), cut.density_grid(cell).unwrap());
    for row in 0..a.rows {
        for col in 0..a.cols {
            let p = Point::new(
                a.origin.x + (col as f64 + 0.5) * a.cell,
                a.origin.y + (row as f64 + 0.5) * a.cell,
            );
            if r.contains(p) {
                assert!(a.at(col, row) == 0 || b.at_point(p) > 0, "new gap at ({:.2}, {:.2})", p.x, p.y);
            }
        }
    }
}

// ----- EF-20 remove overlaps -------------------------------------------------------------------

#[test]
fn remove_overlaps_cuts_under_later_objects() {
    for version in [1, 2] {
        remove_overlaps_two_layers(version);
    }
}

fn remove_overlaps_two_layers(version: u32) {
    let bg = rect_fill(-20.0, -20.0, 40.0, 40.0, 0);
    let top = rect_fill(-10.0, -10.0, 20.0, 20.0, 1);
    let mut e = engine_with(vec![bg.clone(), top.clone()]);
    let mut settings = e.design().settings.clone();
    settings.defaults_version = version;
    e.apply(Command::SetSettings { settings }).unwrap();
    let full = e.object_stitches(bg.id).unwrap();
    let top_before = e.object_stitches(top.id).unwrap();
    let total_before = e.stats().unwrap().stitch_count;
    assert!(inside(&full, -8.0, 8.0) > 100);

    let mut cut_bg = bg.clone();
    cut_bg.remove_overlaps = Some(true);
    set_object(&mut e, cut_bg.clone());
    let cut = e.object_stitches(bg.id).unwrap();
    let total_after = e.stats().unwrap().stitch_count;
    eprintln!(
        "EF-20 two-layer design (defaults v{version}): background {} → {} stitches, design {} → {} ({:.1} % saved)",
        full.stitch_count(),
        cut.stitch_count(),
        total_before,
        total_after,
        100.0 * (total_before - total_after) as f64 / total_before as f64
    );
    // A quarter of the background lies under the top square (less the 0.4 mm overlap; the hole
    // gets its own row ends and, with defaults v2, an edge-run underlay around it).
    assert!(
        cut.stitch_count() < full.stitch_count() * 90 / 100,
        "{} vs {}",
        cut.stitch_count(),
        full.stitch_count()
    );
    assert!(total_after < total_before);
    // Nothing of the background deeper than the overlap (+ pull compensation) under the top...
    assert_eq!(inside(&cut, -8.8, 8.8), 0);
    // ... but it still reaches under the top's edge, so no fabric shows.
    assert!(needles(&cut).iter().any(|p| p.x > -9.6 && p.x < -9.0 && p.y.abs() < 8.0));
    assert_covered(&mut e, -19.5, 19.5);
    // Non-destructive; the later object is untouched.
    assert_eq!(e.design().object(bg.id).unwrap().shape, bg.shape);
    assert_eq!(e.object_stitches(top.id).unwrap(), top_before);
    // Nothing is reported as failed.
    assert!(!codes_of(&e.validate().unwrap()).contains(&"object_failed"));
}

fn codes_of(w: &[Warning]) -> Vec<&str> {
    w.iter().map(|w| w.code.as_str()).collect()
}

#[test]
fn remove_overlaps_cache_follows_later_objects_only() {
    let mut bg = rect_fill(-20.0, -20.0, 40.0, 40.0, 0);
    bg.remove_overlaps = Some(true);
    let early = rect_fill(-60.0, -60.0, 10.0, 10.0, 2);
    let mut top = rect_fill(-10.0, -10.0, 20.0, 20.0, 1);
    let mut far = rect_fill(60.0, 60.0, 10.0, 10.0, 2);
    let mut e = engine_with(vec![early.clone(), bg.clone(), top.clone(), far.clone()]);
    let a = e.object_stitches(bg.id).unwrap();
    // Unrelated changes (an earlier object, a later object far away) reuse the cut.
    let mut early2 = early.clone();
    early2.transform = Affine::translate(-5.0, 0.0);
    set_object(&mut e, early2);
    far.transform = Affine::translate(10.0, 0.0);
    set_object(&mut e, far.clone());
    assert!(Arc::ptr_eq(&a, &e.object_stitches(bg.id).unwrap()), "cache kept");
    // Moving the cover regenerates the cut.
    top.transform = Affine::translate(3.0, 0.0);
    set_object(&mut e, top.clone());
    let b = e.object_stitches(bg.id).unwrap();
    assert!(!Arc::ptr_eq(&a, &b));
    assert_eq!(inside(&b, -8.8 + 3.0, 8.8), 0);
    assert!(inside(&b, -8.8, -7.0) > 0, "the uncovered strip is sewn again");
    // A later object moved over the background cuts it too.
    far.transform = Affine::translate(-55.0, -75.0); // now at (5..15, -15..-5)
    set_object(&mut e, far.clone());
    let c = e.object_stitches(bg.id).unwrap();
    assert!(c.stitch_count() < b.stitch_count());
    // Previews see the same cut as the applied command.
    top.transform = Affine::translate(-4.0, 2.0);
    let preview = e.preview_pattern(Command::UpdateObject { object: top.clone() }).unwrap();
    set_object(&mut e, top);
    assert_eq!(*preview, *e.stitch_pattern().unwrap());
    // Hiding the cover gives the full background back.
    let mut hidden = e.design().clone();
    for o in hidden.objects.iter_mut().skip(2) {
        o.visible = false;
    }
    let mut e2 = Engine::with_design(hidden);
    let mut plain = bg.clone();
    plain.remove_overlaps = Some(false);
    let mut e3 = engine_with(vec![plain.clone()]);
    assert_eq!(e2.object_stitches(bg.id).unwrap().stitches, e3.object_stitches(plain.id).unwrap().stitches);
}

#[test]
fn remove_overlaps_only_cuts_area_kinds_under_covering_kinds() {
    let base = rect_fill(-20.0, -20.0, 40.0, 40.0, 0);
    let plain = engine_with(vec![base.clone()]).object_stitches(base.id).unwrap();
    let mut bg = base.clone();
    bg.remove_overlaps = Some(true);
    // Later objects that do not hide what is under them: runs, light kinds, hidden objects.
    let run = Object::new(
        Shape::Path { path: Path::rect(-10.0, -10.0, 20.0, 20.0) },
        StitchKind::Run(RunParams::default()),
        1,
    );
    let stipple = Object::new(
        Shape::Path { path: Path::rect(-10.0, -10.0, 20.0, 20.0) },
        StitchKind::Stipple(Default::default()),
        1,
    );
    let mut hidden = rect_fill(-10.0, -10.0, 20.0, 20.0, 1);
    hidden.visible = false;
    let mut e = engine_with(vec![bg.clone(), run, stipple, hidden]);
    assert_eq!(e.object_stitches(bg.id).unwrap().stitches, plain.stitches, "nothing covers it");
    // Objects that are not cut: a run with remove_overlaps keeps all its stitches.
    let mut line = Object::new(
        Shape::Path { path: Path::polyline(&[Point::new(-20.0, 0.0), Point::new(20.0, 0.0)], false) },
        StitchKind::Run(RunParams::default()),
        0,
    );
    let before = engine_with(vec![line.clone()]).object_stitches(line.id).unwrap();
    line.remove_overlaps = Some(true);
    let mut e = engine_with(vec![line.clone(), rect_fill(-10.0, -10.0, 20.0, 20.0, 1)]);
    assert_eq!(e.object_stitches(line.id).unwrap().stitches, before.stitches);
    // Completely covered: no stitches, not a failure.
    let mut small = rect_fill(-5.0, -5.0, 10.0, 10.0, 0);
    small.remove_overlaps = Some(true);
    let mut e = engine_with(vec![small.clone(), rect_fill(-10.0, -10.0, 20.0, 20.0, 1)]);
    assert!(e.object_stitches(small.id).unwrap().stitches.is_empty());
    assert!(!codes_of(&e.validate().unwrap()).contains(&"object_failed"));
    assert_eq!(e.stitch_pattern().unwrap().threads.len(), 1, "the hidden object adds no colour block");
}

#[test]
fn hidden_edge_runs_are_left_out() {
    // As auto-digitize makes them: a face fill tucked under a satin border, a cheek fill on top
    // of it. With `skip_hidden_edge_run` the face's edge run under the border is left out.
    let face = rect_fill(-20.0, -20.0, 40.0, 40.0, 0);
    let cheek = rect_fill(-12.0, 2.0, 24.0, 8.0, 1);
    let border = Object::new(
        Shape::Path { path: Path::rect(-19.5, -19.5, 39.0, 39.0) },
        StitchKind::Satin(SatinParams { width: 1.6, centre_line: true, ..Default::default() }),
        2,
    );
    let run = |skip: bool| {
        let (mut face, mut cheek) = (face.clone(), cheek.clone());
        face.skip_hidden_edge_run = Some(skip);
        cheek.skip_hidden_edge_run = Some(skip);
        // Edge runs only: nothing cut (defaults v6 would cut by default).
        face.remove_overlaps = Some(false);
        cheek.remove_overlaps = Some(false);
        let mut e = engine_with(vec![face.clone(), cheek.clone(), border.clone()]);
        let grid = e.density_grid(1.0).unwrap();
        let deep = grid.layers.iter().filter(|&&l| l >= 5).count();
        let stitches = (e.object_stitches(face.id).unwrap(), e.object_stitches(cheek.id).unwrap());
        assert_covered(&mut e, -20.0, 20.0);
        (deep, stitches, grid)
    };
    let (deep_a, (face_a, cheek_a), grid_a) = run(false);
    let (deep_b, (face_b, cheek_b), grid_b) = run(true);
    eprintln!(
        "face {} → {} stitches, 5 or more layers {deep_a} → {deep_b} mm²",
        face_a.stitch_count(),
        face_b.stitch_count()
    );
    // The face's outer ring (≈ 160 mm under the border) loses its edge run (2 mm stitches)...
    assert!(face_a.stitch_count() - face_b.stitch_count() > 60);
    assert!(deep_b < deep_a, "{deep_a} → {deep_b}");
    // ... and nothing else: its rows still run under the cheek (no cut without
    // `remove_overlaps`), and the cheek, sewn on top with a free outline, keeps its edge run.
    assert_eq!(inside(&face_a, -8.0, 8.0), inside(&face_b, -8.0, 8.0));
    assert_eq!(cheek_a.stitches, cheek_b.stitches);
    // Nothing that was sewn becomes bare.
    for (a, b) in grid_a.layers.iter().zip(&grid_b.layers) {
        assert!(*a == 0 || *b > 0);
    }
    // Files without the field load with it unset (off before defaults v6).
    let json = serde_json::to_string(&face).unwrap();
    assert!(!json.contains("skip_hidden_edge_run"));
    assert_eq!(serde_json::from_str::<Object>(&json).unwrap().skip_hidden_edge_run, None);
}

#[test]
fn remove_overlaps_with_transforms_satin_bands_and_text() {
    // A rotated, scaled background (cut in design space, generated in its own frame).
    let mut bg = Object::new(
        Shape::Path { path: Path::rect(-15.0, -15.0, 30.0, 30.0) },
        StitchKind::Fill(FillParams::default()),
        0,
    );
    bg.transform = Affine::rotate(0.5).then(&Affine::scale(1.3, 1.3));
    let plain = engine_with(vec![bg.clone()]).object_stitches(bg.id).unwrap();
    bg.remove_overlaps = Some(true);
    let mut e = engine_with(vec![bg.clone(), rect_fill(-8.0, -8.0, 16.0, 16.0, 1)]);
    let cut = e.object_stitches(bg.id).unwrap();
    assert_eq!(inside(&cut, -6.8, 6.8), 0);
    assert!(cut.stitch_count() < plain.stitch_count());
    assert_covered(&mut e, -12.0, 12.0);
    // A satin centre line 4 mm wide across the background.
    let mut bg = rect_fill(-20.0, -20.0, 40.0, 40.0, 0);
    bg.remove_overlaps = Some(true);
    let band = Object::new(
        Shape::Path { path: Path::polyline(&[Point::new(-25.0, 0.0), Point::new(25.0, 0.0)], false) },
        StitchKind::Satin(SatinParams { width: 4.0, ..Default::default() }),
        1,
    );
    let mut e = engine_with(vec![bg.clone(), band]);
    let cut = e.object_stitches(bg.id).unwrap();
    assert!(
        needles(&cut).iter().all(|p| p.y.abs() > 0.8 || p.x.abs() > 19.0),
        "nothing under the band's middle"
    );
    assert_covered(&mut e, -19.5, 19.5);
    // Text glyphs cover what is under them. Thin strokes would split the fill's rows into
    // more stitches than they hide: then the object stays whole (never more stitches).
    let mut bg = rect_fill(-60.0, -25.0, 120.0, 50.0, 0);
    let plain = engine_with(vec![bg.clone()]).object_stitches(bg.id).unwrap();
    bg.remove_overlaps = Some(true);
    for (height, weight) in [(20.0, 1.0), (40.0, 3.0)] {
        let text = Object::new(
            Shape::Text(TextSpec { text: "HOME".into(), height_mm: height, weight, ..Default::default() }),
            StitchKind::Satin(SatinParams::default()),
            1,
        );
        let mut e = engine_with(vec![bg.clone(), text.clone()]);
        let cut = e.object_stitches(bg.id).unwrap();
        eprintln!(
            "text {height} mm × {weight}: background {} → {} stitches",
            plain.stitch_count(),
            cut.stitch_count()
        );
        assert!(cut.stitch_count() <= plain.stitch_count());
        let mut whole_bg = bg.clone();
        whole_bg.remove_overlaps = Some(false);
        let inner = Rect::new(Point::new(-59.5, -24.5), Point::new(59.5, 24.5));
        // 1 mm cells: wide satins have sub-millimetre openings of their own (between split
        // stitches) that the fill under them used to hide; those are the satin's, not the cut's.
        assert_no_new_gaps(&mut engine_with(vec![whole_bg, text]), &mut e, inner, 1.0);
    }
}

#[test]
fn designs_without_new_fields_generate_and_plan_as_before() {
    // A design JSON from before wave K2 (no defaults_version, connector, remove_overlaps, start,
    // end or travel_length; locks as stored then) loads with the old behaviour.
    let mut d = Design::new();
    d.settings.defaults_version = 1;
    d.objects = vec![rect_fill(-20.0, -20.0, 40.0, 40.0, 0), rect_fill(-10.0, -10.0, 20.0, 20.0, 1)];
    for o in &mut d.objects {
        o.locks = LockSettings {
            style: LockStyle::BackAndForth,
            length: 0.7,
            count: 3,
            tie_off_style: None,
            tie_off_length: None,
            tie_off_count: None,
            ..LockSettings::default()
        };
    }
    let mut json: serde_json::Value = serde_json::to_value(&d).unwrap();
    for key in ["start", "end", "travel_length", "defaults_version"] {
        json["settings"].as_object_mut().unwrap().remove(key);
    }
    for o in json["objects"].as_array_mut().unwrap() {
        o.as_object_mut().unwrap().remove("connector");
        o.as_object_mut().unwrap().remove("remove_overlaps");
    }
    let old: Design = serde_json::from_value(json).unwrap();
    assert_eq!(old, d);
    let mut e = Engine::with_design(old);
    // Same stitches as the generators gave before D-48 (`kasnak_stitch::generate` = version 1),
    // planned by the unchanged planner rules.
    let m = e.machine();
    let f = e.fabric();
    let ctx = kasnak_stitch::GenContext { machine: &m, fabric: &f };
    let direct: Vec<ObjectStitches> =
        d.objects.iter().map(|o| kasnak_stitch::generate(o, &ctx).unwrap()).collect();
    let refs: Vec<&ObjectStitches> = direct.iter().collect();
    let planned =
        kasnak_plan::plan(&d, &refs, &kasnak_plan::PlanContext { machine: &m, fabric: &f }).unwrap();
    assert_eq!(*e.stitch_pattern().unwrap(), planned);
    assert!(overlaps::cover_keys(&d, &d.objects.iter().collect::<Vec<_>>()).iter().all(Option::is_none));
}

// ----- SQ-06 / SQ-11 through the engine --------------------------------------------------------

#[test]
fn anchors_and_connectors_through_the_engine() {
    let a = rect_fill(10.0, 10.0, 10.0, 10.0, 0);
    let b = rect_fill(22.0, 10.0, 10.0, 10.0, 0);
    let mut e = engine_with(vec![a.clone(), b.clone()]);
    let auto = e.stitch_pattern().unwrap();
    let stats = e.stats().unwrap();
    let mut settings = e.design().settings.clone();
    settings.end = kasnak_core::Anchor::Centre;
    settings.start = kasnak_core::Anchor::Point { at: Point::new(-30.0, -30.0) };
    e.apply(Command::SetSettings { settings }).unwrap();
    let p = e.stitch_pattern().unwrap();
    assert_eq!(p.commands[0].pos(), Point::new(-30.0, -30.0));
    let n = p.commands.len();
    assert_eq!((p.commands[n - 2].kind, p.commands[n - 2].pos()), (CmdKind::Jump, Point::ZERO));
    assert_eq!(p.trim_count(), auto.trim_count());
    // The design's size is its stitched area, not the moves to the anchors.
    let s = e.stats().unwrap();
    assert_eq!((s.width_mm, s.height_mm), (stats.width_mm, stats.height_mm));
    // A Stop connector pauses between the two same-colour fills.
    let mut a2 = a.clone();
    a2.connector = Connector::Stop;
    set_object(&mut e, a2);
    let p = e.stitch_pattern().unwrap();
    assert_eq!(p.stop_count(), 1);
    assert_eq!(p.color_change_count(), 0);
}

// ----- CV-23 density grid ----------------------------------------------------------------------

#[test]
fn density_grid_counts_thread_layers() {
    let mut e = Engine::new();
    let g = e.density_grid(1.0).unwrap();
    assert_eq!((g.cols, g.rows, g.layers.len()), (0, 0, 0));
    let mut a = rect_fill(0.0, 0.0, 20.0, 20.0, 0);
    // Stacked on purpose (unset would drop the hidden part in a defaults-v6 design).
    a.remove_overlaps = Some(false);
    let b = rect_fill(10.0, 0.0, 20.0, 20.0, 1);
    let far = rect_fill(80.0, 0.0, 10.0, 10.0, 0);
    let mut e = engine_with(vec![a, far]);
    let one = e.density_grid(1.0).unwrap();
    assert_eq!(one.layers.len(), (one.cols * one.rows) as usize);
    assert_eq!(one.origin.x % 1.0, 0.0, "aligned to the cell size");
    let single = one.at_point(Point::new(5.5, 10.5));
    assert!((1..=5).contains(&single), "one fill: {single} layers");
    assert_eq!(one.at_point(Point::new(50.0, 5.0)), 0, "jumps are not thread");
    assert_eq!(one.at_point(Point::new(-100.0, 5.0)), 0);
    let b_id = b.id;
    e.apply(Command::AddObject { object: b, index: None }).unwrap();
    let two = e.density_grid(1.0).unwrap();
    let both = two.at_point(Point::new(15.5, 10.5));
    assert!(both > single, "two fills: {both} vs {single}");
    assert_eq!(two.at_point(Point::new(5.5, 10.5)), single);
    // Overlap removal shows on the map: the lower fill no longer lies under the upper one.
    let mut cut = e.design().objects[0].clone();
    cut.remove_overlaps = Some(true);
    set_object(&mut e, cut);
    let removed = e.density_grid(1.0).unwrap();
    assert!(removed.at_point(Point::new(15.5, 10.5)) < both);
    assert!(e.design().object(b_id).is_some());
    // Cell sizes are clamped.
    assert_eq!(e.density_grid(0.1).unwrap().cell, 0.5);
    assert_eq!(e.density_grid(100.0).unwrap().cell, 5.0);
    assert_eq!(e.density_grid(f64::NAN).unwrap().cell, 1.0);
}

#[test]
fn density_grid_saturates_and_stays_small() {
    // 2000 passes over the same 10 mm line: saturates at 255.
    let mut cmds = Vec::new();
    for k in 0..2000 {
        let x = if k % 2 == 0 { 0.0 } else { 10.0 };
        cmds.push(StitchCmd::stitch(Point::new(x, 0.0)));
    }
    let g = density::density_of(&cmds, 0.5);
    assert_eq!(g.at_point(Point::new(5.1, 0.1)), 255);
    // Two stitches 2 m apart (joined by a jump): the cell grows to stay under ~1 M cells.
    let cmds = vec![
        StitchCmd::stitch(Point::new(-1000.0, -1000.0)),
        StitchCmd::stitch(Point::new(-999.0, -1000.0)),
        StitchCmd::jump(Point::new(1000.0, 1000.0)),
        StitchCmd::stitch(Point::new(1000.0, 1000.0)),
        StitchCmd::stitch(Point::new(1001.0, 1000.0)),
    ];
    let g = density::density_of(&cmds, 0.5);
    assert!((g.cols as usize) * (g.rows as usize) <= MAX_DENSITY_CELLS);
    assert!(g.cell > 1.9, "{}", g.cell);
    assert!(g.layers.iter().filter(|&&l| l > 0).count() <= 4);
    // Non-finite input is ignored.
    let g = density::density_of(&[StitchCmd::stitch(Point::new(f64::NAN, 0.0))], 1.0);
    assert_eq!(g.layers.len(), 0);
}

// ----- performance (release) -------------------------------------------------------------------

/// 36 tatami fills with satin borders on top, five colours: about 100k stitches with the
/// defaults of version 1, about 200k with version 2 (D-48 underlay).
fn build_100k(remove_overlaps: bool, version: u32) -> Engine {
    let mut objects = Vec::new();
    for k in 0..36 {
        let x = (k % 6) as f64 * 48.0 - 144.0;
        let y = (k / 6) as f64 * 48.0 - 144.0;
        let mut fill = Object::new(
            Shape::Path { path: Path::rect(x, y, 44.0, 44.0) },
            StitchKind::Fill(FillParams { angle_deg: (k * 15) as f64, ..Default::default() }),
            k % 5,
        );
        fill.remove_overlaps = Some(remove_overlaps);
        let pts = [
            Point::new(x, y),
            Point::new(x + 44.0, y),
            Point::new(x + 44.0, y + 44.0),
            Point::new(x, y + 44.0),
            Point::new(x, y),
        ];
        let border = Object::new(
            Shape::Path { path: Path::polyline(&pts, false) },
            StitchKind::Satin(SatinParams { width: 2.0, ..Default::default() }),
            (k + 1) % 5,
        );
        objects.push(fill);
        objects.push(border);
    }
    let mut e = engine_with(objects);
    let mut settings = e.design().settings.clone();
    settings.defaults_version = version;
    e.apply(Command::SetSettings { settings }).unwrap();
    e
}

/// `cargo test -p kasnak-engine --release --lib tests_plan::perf -- --ignored --nocapture`
#[test]
#[ignore]
fn perf_plan_density_and_overlaps_100k() {
    for (remove, version) in [(false, 1), (true, 1), (false, 2), (true, 2)] {
        let mut e = build_100k(remove, version);
        let t = std::time::Instant::now();
        let p = e.stitch_pattern().unwrap();
        let generate_and_plan = t.elapsed();
        // Planning alone (objects cached).
        let design = e.design_arc();
        let stitches: Vec<Arc<ObjectStitches>> =
            design.objects.iter().map(|o| e.object_stitches(o.id).unwrap()).collect();
        let t = std::time::Instant::now();
        let again = plan_design(&design, &stitches).unwrap();
        let plan_only = t.elapsed();
        assert_eq!(again, *p);
        let t = std::time::Instant::now();
        let g = e.density_grid(0.5).unwrap();
        let grid = t.elapsed();
        let t = std::time::Instant::now();
        let g1 = e.density_grid(1.0).unwrap();
        let grid1 = t.elapsed();
        let s = e.stats().unwrap();
        eprintln!(
            "benchmark design, defaults v{version}, remove_overlaps {remove}: {} stitches, {} trims, {:.1} min; generate + plan {:?}, \
             plan {:?}; density grid 0.5 mm {}×{} in {:?}, 1 mm {}×{} in {:?}",
            s.stitch_count,
            s.trim_count,
            s.estimated_seconds / 60.0,
            generate_and_plan,
            plan_only,
            g.cols,
            g.rows,
            grid,
            g1.cols,
            g1.rows,
            grid1
        );
        assert!(plan_only.as_millis() < 500, "plan took {plan_only:?}");
        let limit = if version == 1 { 100 } else { 200 };
        assert!(grid.as_millis() < limit, "density grid took {grid:?}");
    }
}

#[test]
fn generation_follows_the_design_defaults_version() {
    // D-48: version 1 designs generate bit for bit as before; version 2 (new designs) use the
    // tuned generators; the cache keys on the version.
    let objects = vec![
        rect_fill(-20.0, -20.0, 40.0, 40.0, 0),
        Object::new(
            Shape::Path { path: Path::polyline(&[Point::new(-30.0, 25.0), Point::new(30.0, 25.0)], false) },
            StitchKind::Satin(SatinParams { width: 9.0, ..Default::default() }),
            1,
        ),
        Object::new(
            Shape::Text(TextSpec { text: "Ab".into(), height_mm: 10.0, ..Default::default() }),
            StitchKind::Satin(SatinParams::default()),
            2,
        ),
    ];
    let mut e = engine_with(objects.clone());
    assert_eq!(e.design().settings.defaults_version, kasnak_core::defaults::DEFAULTS_VERSION);
    let v2: Vec<Arc<ObjectStitches>> = objects.iter().map(|o| e.object_stitches(o.id).unwrap()).collect();
    let mut settings = e.design().settings.clone();
    settings.defaults_version = 1;
    e.apply(Command::SetSettings { settings }).unwrap();
    let (m, f) = (e.machine(), e.fabric());
    let mut differs = false;
    for (o, new) in objects.iter().zip(&v2) {
        let old = e.object_stitches(o.id).unwrap();
        assert_eq!(*old, generate_object(o, &m, &f).unwrap(), "version 1 = today");
        if !matches!(o.shape, Shape::Text(_)) {
            let ctx = kasnak_stitch::GenContext { machine: &m, fabric: &f };
            assert_eq!(*old, kasnak_stitch::generate(o, &ctx).unwrap());
        }
        differs |= old.stitches != new.stitches;
    }
    assert!(differs, "version 2 changes at least the fill underlay or the split satin");
    // The planned stream of a version 1 design: today's planner on today's stitches.
    let direct: Vec<Arc<ObjectStitches>> =
        objects.iter().map(|o| Arc::new(generate_object(o, &m, &f).unwrap())).collect();
    assert_eq!(*e.stitch_pattern().unwrap(), plan_design(e.design(), &direct).unwrap());
}

#[test]
fn keep_long_satins_are_not_flagged_for_long_stitches() {
    // EF-13: the user lets the machine split the long satin stitches.
    let column = |keep_long: bool| {
        Object::new(
            Shape::Column {
                rail_a: Path::polyline(&[Point::new(-20.0, 0.0), Point::new(20.0, 0.0)], false),
                rail_b: Path::polyline(&[Point::new(-20.0, 10.0), Point::new(20.0, 10.0)], false),
                rungs: vec![],
            },
            StitchKind::Satin(SatinParams { keep_long, ..Default::default() }),
            0,
        )
    };
    let kept = column(true);
    let mut e = engine_with(vec![kept.clone()]);
    let max = e.machine().max_stitch;
    let s = e.object_stitches(kept.id).unwrap();
    let longest = s
        .stitches
        .windows(2)
        .filter(|w| w[0].kind == CmdKind::Stitch && w[1].kind == CmdKind::Stitch)
        .map(|w| w[0].pos().dist(w[1].pos()))
        .fold(0.0, f64::max);
    assert!(longest > max + 0.1, "the satin keeps its {longest:.1} mm stitches");
    assert!(!codes_of(&e.validate().unwrap()).contains(&"stitch_too_long"));
    // The same long stitches in another object are still reported (generators split long
    // stitches, so the rule is checked on hand-made generated stitches).
    let design = Design::new();
    let machine = e.machine();
    let other = rect_fill(0.0, 0.0, 10.0, 10.0, 0);
    let long_cmds = vec![StitchCmd::stitch(Point::new(0.0, 0.0)), StitchCmd::stitch(Point::new(12.0, 0.0))];
    let kept = column(true);
    let (sk, so) = (
        Arc::new(ObjectStitches::new(kept.id, long_cmds.clone())),
        Arc::new(ObjectStitches::new(other.id, long_cmds)),
    );
    let pattern = StitchPattern::default();
    let input = validate::ValidateInput {
        design: &design,
        machine: &machine,
        machine_known: true,
        machine_adjusted: Vec::new(),
        fabric_known: true,
        pattern: &pattern,
        objects: vec![
            validate::ObjectResult { object: &kept, stitches: Ok(sk), narrow: None, font_min: None },
            validate::ObjectResult { object: &other, stitches: Ok(so), narrow: None, font_min: None },
        ],
        resequenced: None,
        backdrop_missing: None,
        lace: Vec::new(),
    };
    let long: Vec<Warning> =
        validate::validate(&input).into_iter().filter(|w| w.code == "stitch_too_long").collect();
    assert_eq!(long.len(), 1, "{long:?}");
    assert_eq!(long[0].object, Some(other.id));
}

#[test]
fn new_designs_drop_hidden_stitching_but_keep_shading_whole() {
    use kasnak_core::{DensityProfile, DensityStop};
    let shade = |o: &mut Object, a: f64, b: f64| {
        let stops = vec![DensityStop { at: 0.0, factor: a }, DensityStop { at: 1.0, factor: b }];
        o.stitch = StitchKind::Fill(FillParams {
            density_profile: Some(DensityProfile { stops }),
            ..Default::default()
        });
    };
    let count =
        |objects: Vec<Object>, id: ObjectId| engine_with(objects).object_stitches(id).unwrap().stitch_count();
    let base = rect_fill(-20.0, -20.0, 40.0, 40.0, 0);
    let mut whole = base.clone();
    whole.remove_overlaps = Some(false);
    let top = rect_fill(-10.0, -10.0, 20.0, 20.0, 1);
    // Defaults v6: unset = cut under a plain fill; an explicit false keeps it whole.
    let full = count(vec![whole.clone(), top.clone()], base.id);
    assert!(count(vec![base.clone(), top.clone()], base.id) < full);
    // A two-colour blend (FS-18: complementary gradients on one shape) on top: it shows through,
    // so it cuts nothing under it and its first half is not cut by the second.
    let (mut a, mut b) = (top.clone(), top.clone());
    b.id = ObjectId::new_v4();
    shade(&mut a, 1.0, 4.0);
    shade(&mut b, 4.0, 1.0);
    assert_eq!(count(vec![base.clone(), a.clone(), b.clone()], base.id), full);
    let mut a_whole = a.clone();
    a_whole.remove_overlaps = Some(false);
    assert_eq!(count(vec![a.clone(), b.clone()], a.id), count(vec![a_whole, b.clone()], a.id));
    // Old designs sew as before: unset stays off before v6.
    let mut old = engine_with(vec![base.clone(), top.clone()]);
    let mut settings = old.design().settings.clone();
    settings.defaults_version = 5;
    old.apply(Command::SetSettings { settings }).unwrap();
    assert_eq!(old.object_stitches(base.id).unwrap().stitch_count(), {
        let mut w = engine_with(vec![whole, top]);
        let mut s = w.design().settings.clone();
        s.defaults_version = 5;
        w.apply(Command::SetSettings { settings: s }).unwrap();
        w.object_stitches(base.id).unwrap().stitch_count()
    });
}

#[test]
fn v6_cut_keeps_islands_the_cover_never_reached() {
    // A fill of two pieces: a large square under a cover and a 1 mm² dot far from it. The dot is
    // under MIN_SCRAP_MM2 but no cover touches it, so it is not a scrap: it stays.
    let mut path = Path::rect(-20.0, -20.0, 40.0, 40.0);
    path.subpaths.extend(Path::rect(30.0, 0.0, 1.0, 1.0).subpaths);
    let fill = Object::new(Shape::Path { path }, StitchKind::Fill(FillParams::default()), 0);
    let cover = rect_fill(-10.0, -10.0, 20.0, 20.0, 1);
    let mut e = engine_with(vec![fill.clone(), cover]);
    let s = e.object_stitches(fill.id).unwrap();
    let near_dot =
        s.stitches.iter().filter(|c| c.kind == CmdKind::Stitch && c.pos().dist(Point::new(30.5, 0.5)) < 1.0);
    assert!(near_dot.count() > 0, "the dot is sewn");
    let mut whole = fill.clone();
    whole.remove_overlaps = Some(false);
    assert!(
        s.stitch_count()
            < engine_with(vec![whole, rect_fill(-10.0, -10.0, 20.0, 20.0, 1)])
                .object_stitches(fill.id)
                .unwrap()
                .stitch_count()
    );
}
