//! Tests of wave Z (D-66): pre-flight checks with per-machine limits, hidden issues and
//! "Simplify design".

use super::*;
use crate::simplify::{SimplifyOptions, Unite};
use kasnak_core::{CheckLimits, FillParams, HiddenIssue, Path, Rgb, SatinParams, TextSpec};

fn engine_with(objects: Vec<Object>) -> Engine {
    let mut e = Engine::new();
    let commands = objects.into_iter().map(|object| Command::AddObject { object, index: None }).collect();
    e.apply(Command::Batch { commands, label: "test".into() }).unwrap();
    e
}

fn fill(x: f64, y: f64, w: f64, h: f64, thread: usize) -> Object {
    Object::new(Shape::Path { path: Path::rect(x, y, w, h) }, StitchKind::Fill(FillParams::default()), thread)
}

fn satin_line(width: f64) -> Object {
    let path = Path::polyline(&[Point::new(-10.0, 0.0), Point::new(10.0, 0.0)], false);
    Object::new(Shape::Path { path }, StitchKind::Satin(SatinParams { width, ..Default::default() }), 0)
}

fn text(height_mm: f64) -> Object {
    Object::new(
        Shape::Text(TextSpec { text: "Hi".into(), height_mm, ..Default::default() }),
        StitchKind::Satin(SatinParams::default()),
        0,
    )
}

/// A stitch-only object sewn exactly as given (no locks), like an imported machine file.
fn stitches(cmds: Vec<StitchCmd>) -> Object {
    let pattern = StitchPattern { commands: cmds, ..Default::default() };
    let (mut objects, _) = pattern_to_objects(&pattern, "test");
    objects.remove(0)
}

fn run(from: Point, to: Point, steps: usize) -> Vec<StitchCmd> {
    (0..=steps).map(|i| StitchCmd::stitch(from.lerp(to, i as f64 / steps as f64))).collect()
}

fn codes(e: &mut Engine) -> Vec<String> {
    e.validate().unwrap().into_iter().map(|w| w.code).collect()
}

fn has(e: &mut Engine, code: &str) -> bool {
    codes(e).iter().any(|c| c == code)
}

/// Select a user machine with these check limits (the design's copy of it, D-44).
fn with_limits(e: &mut Engine, limits: CheckLimits) {
    let mut settings = e.design().settings.clone();
    let mut m = e.machine();
    m.id = "user-limits".into();
    m.check_limits = Some(limits);
    settings.machine = m.id.clone();
    settings.custom_machine = Some(m);
    e.apply(Command::SetSettings { settings }).unwrap();
}

#[test]
fn satin_narrower_than_the_limit_is_reported() {
    assert!(has(&mut engine_with(vec![satin_line(0.3)]), "satin_too_narrow"));
    assert!(!has(&mut engine_with(vec![satin_line(1.0)]), "satin_too_narrow"));
    // The machine's limit replaces the built-in one, both ways.
    let mut e = engine_with(vec![satin_line(1.0)]);
    with_limits(&mut e, CheckLimits { narrowest_satin: Some(1.5), ..Default::default() });
    assert!(has(&mut e, "satin_too_narrow"));
    let mut e = engine_with(vec![satin_line(0.3)]);
    with_limits(&mut e, CheckLimits { narrowest_satin: Some(0.2), ..Default::default() });
    assert!(!has(&mut e, "satin_too_narrow"));
}

#[test]
fn widest_satin_limit_replaces_the_split_width() {
    let mut e = engine_with(vec![satin_line(5.0)]);
    assert!(!has(&mut e, "satin_too_wide"));
    with_limits(&mut e, CheckLimits { widest_satin: Some(4.0), ..Default::default() });
    let w = e.validate().unwrap().into_iter().find(|w| w.code == "satin_too_wide").expect("too wide");
    assert!(w.message.contains("limit is 4.0 mm"), "{}", w.message);
}

#[test]
fn small_and_narrow_fills_are_reported() {
    assert!(has(&mut engine_with(vec![fill(0.0, 0.0, 1.5, 1.5, 0)]), "fill_too_small"));
    assert!(!has(&mut engine_with(vec![fill(0.0, 0.0, 6.0, 6.0, 0)]), "fill_too_small"));
    // Two squares joined by a 0.5 mm bridge: narrow in one place.
    let dumbbell = Path::polyline(
        &[
            Point::new(0.0, 0.0),
            Point::new(10.0, 0.0),
            Point::new(10.0, 4.75),
            Point::new(16.0, 4.75),
            Point::new(16.0, 0.0),
            Point::new(26.0, 0.0),
            Point::new(26.0, 10.0),
            Point::new(16.0, 10.0),
            Point::new(16.0, 5.25),
            Point::new(10.0, 5.25),
            Point::new(10.0, 10.0),
            Point::new(0.0, 10.0),
        ],
        true,
    );
    let o = Object::new(Shape::Path { path: dumbbell }, StitchKind::Fill(FillParams::default()), 0);
    let mut e = engine_with(vec![o]);
    let w = e.validate().unwrap().into_iter().find(|w| w.code == "fill_too_narrow").expect("narrow");
    assert!(w.message.contains("in 1 place (about 0.5 mm)"), "{}", w.message);
    // Plain squares and stars with ordinary corners are not narrow.
    assert!(!has(&mut engine_with(vec![fill(0.0, 0.0, 20.0, 20.0, 0)]), "fill_too_narrow"));
    // A higher limit makes a 3 mm bar narrow; the cached result follows a limit change of the
    // same machine (the stitch cache stays valid).
    let mut e = engine_with(vec![fill(0.0, 0.0, 30.0, 3.0, 0)]);
    assert!(!has(&mut e, "fill_too_narrow"));
    with_limits(&mut e, CheckLimits { narrowest_fill: Some(1.0), ..Default::default() });
    assert!(!has(&mut e, "fill_too_narrow"));
    with_limits(&mut e, CheckLimits { narrowest_fill: Some(4.0), ..Default::default() });
    assert!(has(&mut e, "fill_too_narrow"));
}

#[test]
fn narrow_gaps_between_areas_are_reported() {
    let gap_of = |objects: Vec<Object>| {
        engine_with(objects).validate().unwrap().into_iter().find(|w| w.code == "gap_too_narrow")
    };
    // 0.5 mm of cloth between two fills.
    let (a, b) = (fill(0.0, 0.0, 10.0, 10.0, 0), fill(10.5, 0.0, 10.0, 10.0, 1));
    let id = b.id;
    let w = gap_of(vec![a, b]).expect("narrow gap");
    assert_eq!(w.object, Some(id));
    assert!(w.message.contains("only 0.50 mm from"), "{}", w.message);
    // Apart, touching, overlapping, crossing without a corner inside: no warning.
    assert!(gap_of(vec![fill(0.0, 0.0, 10.0, 10.0, 0), fill(13.0, 0.0, 10.0, 10.0, 1)]).is_none());
    assert!(gap_of(vec![fill(0.0, 0.0, 10.0, 10.0, 0), fill(10.0, 0.0, 10.0, 10.0, 1)]).is_none());
    assert!(gap_of(vec![fill(0.0, 0.0, 10.0, 10.0, 0), fill(9.0, 0.0, 10.0, 10.0, 1)]).is_none());
    assert!(gap_of(vec![fill(-10.0, -1.0, 20.0, 2.0, 0), fill(-1.0, -10.0, 2.0, 20.0, 1)]).is_none());
    // A fill in a hole of another, with a thin ring of cloth around it.
    let mut ring = Path::rect(0.0, 0.0, 20.0, 20.0);
    ring.subpaths.extend(Path::rect(5.0, 5.0, 10.0, 10.0).subpaths);
    let ring = Object::new(Shape::Path { path: ring }, StitchKind::Fill(FillParams::default()), 0);
    assert!(gap_of(vec![ring, fill(5.6, 5.6, 8.8, 8.8, 1)]).is_some());
    // The machine's limit.
    let mut e = engine_with(vec![fill(0.0, 0.0, 10.0, 10.0, 0), fill(12.0, 0.0, 10.0, 10.0, 1)]);
    assert!(!has(&mut e, "gap_too_narrow"));
    with_limits(&mut e, CheckLimits { narrowest_gap: Some(2.5), ..Default::default() });
    assert!(has(&mut e, "gap_too_narrow"));
}

#[test]
fn small_lettering_is_reported() {
    assert!(has(&mut engine_with(vec![text(3.0)]), "letters_too_small"));
    assert!(!has(&mut engine_with(vec![text(8.0)]), "letters_too_small"));
    let mut e = engine_with(vec![text(3.0)]);
    with_limits(&mut e, CheckLimits { smallest_letters: Some(2.5), ..Default::default() });
    assert!(!has(&mut e, "letters_too_small"));
}

#[test]
fn lettering_below_its_font_range_offers_the_small_font() {
    // The default font sews well from 6.5 mm; Kasnak Small covers 4–14 mm.
    let mut e = engine_with(vec![text(5.0)]);
    let w = e.validate().unwrap().into_iter().find(|w| w.code == "text_below_font_range").expect("flagged");
    assert!(w.message.contains("Kasnak Small") && w.message.contains("6.5 mm"), "{}", w.message);
    assert!(!has(&mut engine_with(vec![text(8.0)]), "text_below_font_range"));
    // Below the machine's smallest letters only that is reported.
    let mut e = engine_with(vec![text(4.5)]);
    assert!(has(&mut e, "letters_too_small") && !has(&mut e, "text_below_font_range"));
    // Kasnak Small itself is not flagged.
    let mut small = text(5.0);
    if let Shape::Text(s) = &mut small.shape {
        s.font = kasnak_core::FontRef::Builtin { name: kasnak_core::SMALL_TEXT_FONT.into() };
    }
    assert!(!has(&mut engine_with(vec![small]), "text_below_font_range"));
    // Nor is Japanese text: Kasnak Small does not have its characters.
    let mut japanese = text(8.0);
    if let Shape::Text(s) = &mut japanese.shape {
        s.text = "さくら".into();
        s.font = kasnak_core::FontRef::Builtin { name: "kasnak-japanese".into() };
    }
    assert!(!has(&mut engine_with(vec![japanese]), "text_below_font_range"));
}

#[test]
fn stacked_fills_sewing_the_same_way_are_reported() {
    let lower = fill(0.0, 0.0, 30.0, 30.0, 0);
    let upper = fill(10.0, 10.0, 10.0, 10.0, 1);
    let mut e = engine_with(vec![lower.clone(), upper.clone()]);
    let w = e.validate().unwrap().into_iter().find(|w| w.code == "fills_same_direction").expect("flagged");
    assert_eq!((w.object, w.severity), (Some(upper.id), Severity::Info));
    let turned = (FillParams::default().angle_deg + validate::FILL_TURN_DEG).rem_euclid(180.0);
    assert!(w.message.ends_with(&format!(" to {turned:.0}°.")), "{}", w.message);
    // Turned as suggested, the rows cross.
    let mut upper_turned = upper.clone();
    if let StitchKind::Fill(p) = &mut upper_turned.stitch {
        p.angle_deg = turned;
    }
    assert!(!has(&mut engine_with(vec![lower.clone(), upper_turned]), "fills_same_direction"));
    // Side by side, touching only along an edge: not stacked.
    let side = vec![fill(0.0, 0.0, 10.0, 10.0, 0), fill(10.0, 0.0, 10.0, 10.0, 1)];
    assert!(!has(&mut engine_with(side), "fills_same_direction"));
}

#[test]
fn design_near_the_hoop_edge_is_reported() {
    let hoop = Engine::new().hoop().expect("default hoop");
    let edge = hoop.width / 2.0;
    // A run whose last needle drop is 0.5 mm inside the field's right edge.
    let near = stitches(run(Point::new(edge - 20.5, 0.0), Point::new(edge - 0.5, 0.0), 10));
    let mut e = engine_with(vec![near]);
    assert!(has(&mut e, "near_hoop_edge"));
    with_limits(&mut e, CheckLimits { hoop_margin: Some(0.2), ..Default::default() });
    assert!(!has(&mut e, "near_hoop_edge"));
    let centred = stitches(run(Point::new(-10.0, 0.0), Point::new(10.0, 0.0), 10));
    assert!(!has(&mut engine_with(vec![centred]), "near_hoop_edge"));
}

#[test]
fn short_pieces_between_cuts_are_reported() {
    let trim = |x: f64| StitchCmd::new(x, 0.0, CmdKind::Trim);
    let jump = |x: f64| StitchCmd::jump(Point::new(x, 0.0));
    let mut cmds = run(Point::new(0.0, 0.0), Point::new(20.0, 0.0), 8);
    cmds.push(trim(20.0));
    cmds.push(jump(30.0));
    // Three needle drops within 0.6 mm between two trims.
    cmds.extend([0.0, 0.6, 0.0].map(|dx| StitchCmd::stitch(Point::new(30.0 + dx, 0.0))));
    cmds.push(trim(30.0));
    cmds.push(jump(40.0));
    cmds.extend(run(Point::new(40.0, 0.0), Point::new(60.0, 0.0), 8));
    let o = stitches(cmds.clone());
    let id = o.id;
    let mut e = engine_with(vec![o]);
    let w = e.validate().unwrap().into_iter().find(|w| w.code == "piece_too_short").expect("short piece");
    assert_eq!(w.object, Some(id));
    let p = e.stitch_pattern().unwrap();
    let [a, b] = w.stitches.expect("stitch range");
    assert!(p.commands[a..b].iter().all(|c| c.kind == CmdKind::Stitch && (c.x - 30.0).abs() < 1.0));
    // A limit below the piece's span passes it.
    with_limits(&mut e, CheckLimits { shortest_piece_between_cuts: Some(0.5), ..Default::default() });
    assert!(!has(&mut e, "piece_too_short"));
    // Without the middle piece there is nothing to report.
    let mut cmds = run(Point::new(0.0, 0.0), Point::new(20.0, 0.0), 8);
    cmds.push(trim(20.0));
    cmds.extend(run(Point::new(40.0, 0.0), Point::new(60.0, 0.0), 8));
    assert!(!has(&mut engine_with(vec![stitches(cmds)]), "piece_too_short"));
}

#[test]
fn long_jumps_without_a_trim_are_reported() {
    let mut cmds = run(Point::new(0.0, 0.0), Point::new(20.0, 0.0), 8);
    cmds.push(StitchCmd::jump(Point::new(30.0, 0.0)));
    cmds.extend(run(Point::new(30.0, 0.0), Point::new(50.0, 0.0), 8));
    let mut e = engine_with(vec![stitches(cmds.clone())]);
    let w = e.validate().unwrap().into_iter().find(|w| w.code == "jump_not_trimmed").expect("uncut jump");
    assert!(w.message.contains("longest 10.0 mm"), "{}", w.message);
    let p = e.stitch_pattern().unwrap();
    let [a, b] = w.stitches.unwrap();
    assert_eq!(
        (p.commands[a].pos(), p.commands[b - 1].pos()),
        (Point::new(20.0, 0.0), Point::new(30.0, 0.0))
    );
    with_limits(&mut e, CheckLimits { longest_uncut_jump: Some(12.0), ..Default::default() });
    assert!(!has(&mut e, "jump_not_trimmed"));
    // The same jump with a trim is fine.
    cmds.insert(9, StitchCmd::new(20.0, 0.0, CmdKind::Trim));
    assert!(!has(&mut engine_with(vec![stitches(cmds)]), "jump_not_trimmed"));
}

#[test]
fn piled_needle_drops_are_a_note() {
    // Back and forth over the same two holes ten times.
    let cmds: Vec<StitchCmd> =
        (0..20).map(|i| StitchCmd::stitch(Point::new(if i % 2 == 0 { 0.0 } else { 1.0 }, 0.0))).collect();
    let mut e = engine_with(vec![stitches(cmds)]);
    let w = e.validate().unwrap().into_iter().find(|w| w.code == "needle_pile").expect("pile");
    assert_eq!(w.severity, Severity::Info);
    assert!(w.message.contains("2 spots (up to 10"), "{}", w.message);
    let line = stitches(run(Point::new(0.0, 0.0), Point::new(20.0, 0.0), 10));
    assert!(!has(&mut engine_with(vec![line]), "needle_pile"));
}

#[test]
fn short_stitch_finding_points_at_its_stitch() {
    // Manual points 0.1 mm apart: shorter than the machine's 0.3 mm. (Generators split long
    // stitches, so a long-stitch finding cannot be built this way; it shares the code.)
    let points = [0.0, 2.0, 4.0, 6.0, 6.1, 8.1, 10.1].map(|x| Point::new(x, 0.0)).to_vec();
    let mut e = engine_with(vec![Object::new(Shape::Points { points }, StitchKind::Manual, 0)]);
    let w = e.validate().unwrap().into_iter().find(|w| w.code == "stitch_too_short").expect("short");
    let p = e.stitch_pattern().unwrap();
    let [a, b] = w.stitches.expect("stitch range");
    assert_eq!(b - a, 2);
    assert!((p.commands[a].pos().dist(p.commands[a + 1].pos()) - 0.1).abs() < 1e-9);
}

#[test]
fn hidden_issues_are_still_returned_and_marked() {
    let (a, b) = (satin_line(0.3), satin_line(0.2));
    let (ia, ib) = (a.id, b.id);
    let mut e = engine_with(vec![a, b]);
    let hidden = vec![HiddenIssue { code: "satin_too_narrow".into(), object: Some(ia) }];
    e.apply(Command::SetHiddenIssues { hidden }).unwrap();
    let ws: Vec<Warning> =
        e.validate().unwrap().into_iter().filter(|w| w.code == "satin_too_narrow").collect();
    assert_eq!(ws.len(), 2);
    assert!(ws.iter().find(|w| w.object == Some(ia)).unwrap().hidden);
    assert!(!ws.iter().find(|w| w.object == Some(ib)).unwrap().hidden);
}

#[test]
fn density_limit_comes_from_the_machine() {
    let layers: Vec<Object> = (0..4)
        .map(|i| {
            let mut o = fill(-10.0, -10.0, 20.0, 20.0, 0);
            o.stitch = StitchKind::Fill(FillParams { angle_deg: 45.0 * i as f64, ..Default::default() });
            // Stacked on purpose: kept whole (defaults v6 would drop what the next layer hides).
            o.remove_overlaps = Some(false);
            o
        })
        .collect();
    let mut e = engine_with(layers);
    assert!(has(&mut e, "density_too_high"));
    with_limits(&mut e, CheckLimits { density: Some(1000.0), ..Default::default() });
    assert!(!has(&mut e, "density_too_high"));
    // Unusable values (a hand-edited file) fall back to the built-in limit.
    with_limits(&mut e, CheckLimits { density: Some(f64::NAN), ..Default::default() });
    assert!(has(&mut e, "density_too_high"));
}

// ----- simplify ------------------------------------------------------------------------------

#[test]
fn simplify_merges_threads_removes_details_and_unites() {
    let mut e = Engine::new();
    let palette = vec![
        Thread::new(Rgb::from_hex("#c8102e").unwrap(), "Red"),
        Thread::new(Rgb::from_hex("#c01530").unwrap(), "Almost red"),
        Thread::new(Rgb::from_hex("#0047ab").unwrap(), "Blue"),
    ];
    e.apply(Command::SetPalette { palette }).unwrap();
    let big_red = fill(0.0, 0.0, 30.0, 30.0, 0);
    let touching_red = fill(30.0, 0.0, 10.0, 30.0, 1); // shares an edge with big_red
    let blue = fill(60.0, 0.0, 20.0, 20.0, 2);
    let speck = fill(100.0, 0.0, 0.6, 0.6, 2);
    let (big, touching, speck_id) = (big_red.id, touching_red.id, speck.id);
    for object in [big_red, touching_red, blue, speck] {
        e.apply(Command::AddObject { object, index: None }).unwrap();
    }
    let revision = e.revision();
    let opts = SimplifyOptions {
        threads: Some(2),
        min_detail_mm: Some(1.0),
        connect_mm: Some(5.0),
        group_threads: true,
        unite: Unite::SameType,
    };
    let r = e.simplify_design(&opts).unwrap();
    assert_eq!(e.revision(), revision, "pure: the document is unchanged");
    assert_eq!((r.before.threads, r.after.threads), (3, 2));
    assert!(r.after.color_changes < r.before.color_changes);
    assert!(r.after.stitches < r.before.stitches);
    assert!(r.after.time_s < r.before.time_s);
    // The commands apply as one batch and give the promised totals.
    e.apply(Command::Batch { commands: r.commands.clone(), label: "Simplify".into() }).unwrap();
    let d = e.design().clone();
    assert!(d.object(speck_id).is_none(), "the speck is gone");
    assert!(d.object(big).is_none() != d.object(touching).is_none(), "the reds are united into one");
    assert_eq!(d.objects.len(), 2);
    assert!(d.objects.iter().all(|o| o.thread != 1), "almost red sews in red");
    assert_eq!(d.settings.travel_threshold, 5.0);
    let s = e.stats().unwrap();
    assert_eq!(
        (s.distinct_threads, s.color_changes, s.trim_count, s.stitch_count),
        (r.after.threads, r.after.color_changes, r.after.trims, r.after.stitches)
    );
    assert!((s.estimated_seconds - r.after.time_s).abs() < 1e-6);
    // Nothing left to do.
    let again = e.simplify_design(&opts).unwrap();
    assert!(again.commands.is_empty());
    assert_eq!(again.before, again.after);
}

#[test]
fn simplify_keeps_layering_and_the_thread_that_sews_more() {
    // Red, then blue over it, then a red square touching the first: the reds cannot be united
    // (the first red would move over the blue).
    let mut e = Engine::new();
    let palette = vec![
        Thread::new(Rgb::from_hex("#c8102e").unwrap(), "Red"),
        Thread::new(Rgb::from_hex("#0047ab").unwrap(), "Blue"),
        Thread::new(Rgb::from_hex("#d01020").unwrap(), "Red 2"),
    ];
    e.apply(Command::SetPalette { palette }).unwrap();
    for object in [
        fill(0.0, 0.0, 20.0, 20.0, 0),
        fill(5.0, 5.0, 10.0, 10.0, 1),
        fill(20.0, 0.0, 5.0, 5.0, 0),
        fill(60.0, 0.0, 4.0, 4.0, 2),
    ] {
        e.apply(Command::AddObject { object, index: None }).unwrap();
    }
    let r = e
        .simplify_design(&SimplifyOptions { threads: Some(2), unite: Unite::All, ..Default::default() })
        .unwrap();
    e.apply(Command::Batch { commands: r.commands, label: "Simplify".into() }).unwrap();
    let d = e.design();
    assert_eq!(d.objects.len(), 4, "no union across the blue layer");
    assert!(d.objects.iter().all(|o| o.thread != 2), "the small red 2 joins the red that sews more");
}

// ----- golden designs ----------------------------------------------------------------------

/// The golden designs: every `.kas` under `tests/qa`, the SVG and machine samples.
fn golden_designs() -> Vec<(String, Engine)> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut out = Vec::new();
    for dir in
        ["tests/qa/designs", "tests/qa/inputs", "tests/samples/svg", "tests/samples/machine", "tests/e2e"]
    {
        let Ok(rd) = std::fs::read_dir(root.join(dir)) else { continue };
        let mut paths: Vec<std::path::PathBuf> = rd.filter_map(|e| e.ok().map(|e| e.path())).collect();
        paths.sort();
        for p in paths {
            let name = p.file_name().unwrap().to_string_lossy().to_string();
            let bytes = std::fs::read(&p).unwrap();
            let mut e = Engine::new();
            let ok = if name.ends_with(".kas") {
                e.load_kas(&bytes).is_ok()
            } else {
                e.import_file(&name, &bytes).is_ok()
            };
            if ok {
                out.push((format!("{dir}/{name}"), e));
            }
        }
    }
    out
}

/// Warning census of the golden designs (run with `--ignored --nocapture`; `CENSUS_VERBOSE=code`
/// prints the messages of codes containing `code`, `CENSUS_ONLY=text` keeps designs whose name
/// contains `text`).
#[test]
#[ignore]
fn golden_warning_census() {
    let only = std::env::var("CENSUS_ONLY").unwrap_or_default();
    for (name, mut e) in golden_designs() {
        if name.contains("selfintersect") || !name.contains(&only) {
            continue;
        }
        let ws = e.validate().unwrap();
        // Warm (stitches cached), as in the app after an edit: best of three.
        let ms = (0..3)
            .map(|_| {
                let t = std::time::Instant::now();
                e.validate().unwrap();
                t.elapsed().as_millis()
            })
            .min()
            .unwrap_or(0);
        let mut codes: Vec<String> = ws.iter().map(|w| w.code.clone()).collect();
        codes.sort();
        println!("{name} ({ms} ms): {}", codes.join(","));
        for w in ws.iter().filter(|w| std::env::var("CENSUS_VERBOSE").is_ok_and(|v| w.code.contains(&v))) {
            println!("    {} {}", w.code, w.message);
        }
    }
}
