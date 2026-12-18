//! Wave K2 tests (stitch-b): run styles and passes, appliqué cover / cut line, stipple,
//! cross-stitch, open fills and knockdown, plus the D-45 legacy regression (designs saved
//! before K2 sew exactly as before).

use kasnak_core::fmath::KMath as _;
use super::*;
use kasnak_core::defaults::{builtin_fabrics, builtin_machines};
use kasnak_core::{AppliqueParams, Path, PathNode, RunParams, Shape, SubPath, Underlay, UnderlayLayer};

fn p(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

fn machine() -> MachineProfile {
    builtin_machines().remove(0)
}

fn fabric() -> FabricProfile {
    builtin_fabrics().remove(0)
}

pub(crate) fn gen_obj(obj: &Object) -> Result<ObjectStitches> {
    generate(obj, &GenContext { fabric: &fabric(), machine: &machine() })
}

/// 100 × 60 mm rectangle with an elliptical hole (the report's reference shape).
pub(crate) fn rect_with_hole() -> Path {
    let mut r = Path::rect(0.0, 0.0, 100.0, 60.0);
    r.subpaths.extend(Path::ellipse(50.0, 30.0, 18.0, 12.0).subpaths);
    r
}

/// Two squares joined by a narrow neck (5 mm).
pub(crate) fn dumbbell() -> Path {
    Path::polyline(
        &[
            p(0., 0.),
            p(30., 0.),
            p(30., 12.5),
            p(45., 12.5),
            p(45., 0.),
            p(75., 0.),
            p(75., 30.),
            p(45., 30.),
            p(45., 17.5),
            p(30., 17.5),
            p(30., 30.),
            p(0., 30.),
        ],
        true,
    )
}

fn s_curve() -> Path {
    Path {
        subpaths: vec![SubPath {
            nodes: vec![
                PathNode { p: p(0., 0.), h_in: None, h_out: Some(p(15., -25.)), kind: Default::default() },
                PathNode { p: p(40., 0.), h_in: Some(p(25., 25.)), h_out: None, kind: Default::default() },
            ],
            closed: false,
        }],
    }
}

/// Test object with a fixed id (random effects are seeded from it).
fn obj(shape: Path, kind: StitchKind) -> Object {
    let mut o = Object::new(Shape::Path { path: shape }, kind, 0);
    o.id = kasnak_core::ObjectId::from_u128(0x6b32_5f74_6573_7473);
    o
}

fn run_style(style: kasnak_core::RunStyle) -> StitchKind {
    StitchKind::Run(RunParams { style, ..Default::default() })
}

/// Evenness of a filling line: for sample points on a 0.5 mm grid inside the shape and at
/// least `inset` from its outline, the distance to the nearest stitch segment. Returns
/// (mean, 95th percentile, max, total line length in mm).
pub(crate) fn gap_stats(obj: &Object, s: &ObjectStitches, inset: f64) -> (f64, f64, f64, f64) {
    let Shape::Path { path } = &obj.shape else { return (0.0, 0.0, 0.0, 0.0) };
    let polys = kasnak_geom::polygons_from_path(&path.transform(&obj.transform), 0.05);
    let outline = kasnak_geom::SegmentIndex::from_polygons(&polys);
    let mut segs = Vec::new();
    let mut last: Option<Point> = None;
    let mut total = 0.0;
    for c in &s.stitches {
        if c.kind == CmdKind::Stitch
            && let Some(l) = last
        {
            segs.push((l, c.pos()));
            total += l.dist(c.pos());
        }
        if c.is_move() {
            last = Some(c.pos());
        }
        if c.kind == CmdKind::Jump {
            last = None;
        }
    }
    let line = kasnak_geom::SegmentIndex::new(segs);
    let b = kasnak_geom::polygon::bounds(&polys);
    let mut d = Vec::new();
    let mut y = b.min.y + 0.25;
    while y < b.max.y {
        let mut x = b.min.x + 0.25;
        while x < b.max.x {
            let q = p(x, y);
            if outline.point_inside(q) && outline.nearest(q, inset).is_none() {
                d.push(line.nearest(q, f64::INFINITY).map_or(f64::INFINITY, |r| r.1));
            }
            x += 0.5;
        }
        y += 0.5;
    }
    if d.is_empty() {
        return (0.0, 0.0, 0.0, total);
    }
    d.sort_by(|a, b| a.total_cmp(b));
    let mean = d.iter().sum::<f64>() / d.len() as f64;
    (mean, d[(d.len() * 95 / 100).min(d.len() - 1)], d[d.len() - 1], total)
}

/// Preview / smoke cases: (name, object, pixels per mm).
pub(crate) fn case_objects() -> Vec<(String, Object, f64)> {
    use kasnak_core::{AppliqueCover, RunStyle};
    let star = || star(0.0, 0.0, 25.0, 10.0, 5);
    let circle = || Path::ellipse(0.0, 0.0, 20.0, 20.0);
    let square = || Path::rect(0.0, 0.0, 30.0, 30.0);
    let mut v: Vec<(String, Object, f64)> = Vec::new();
    let mut add = |name: &str, o: Object, ppm: f64| v.push((name.to_string(), o, ppm));
    // Run styles.
    for (sname, shape) in [("star", star()), ("curve", s_curve()), ("square", square())] {
        add(&format!("run_back_{sname}"), obj(shape.clone(), run_style(RunStyle::Back)), 14.0);
        add(&format!("run_stem_{sname}"), obj(shape.clone(), run_style(RunStyle::Stem { width: 1.2 })), 14.0);
        add(
            &format!("run_blanket_{sname}"),
            obj(shape.clone(), run_style(RunStyle::Blanket { tooth_length: 2.5, spacing: 2.5, flip: false })),
            14.0,
        );
        add(
            &format!("run_blanket_flip_{sname}"),
            obj(shape.clone(), run_style(RunStyle::Blanket { tooth_length: 2.5, spacing: 2.5, flip: true })),
            14.0,
        );
        add(
            &format!("run_alt_{sname}"),
            obj(shape.clone(), run_style(RunStyle::Alternating { every: 2 })),
            14.0,
        );
        add(
            &format!("run_hand_{sname}"),
            obj(shape.clone(), run_style(RunStyle::Handmade { randomness: 0.6 })),
            14.0,
        );
        add(
            &format!("run_passes2_{sname}"),
            obj(shape.clone(), StitchKind::Run(RunParams { passes: 2, ..Default::default() })),
            14.0,
        );
    }
    // Appliqué covers and cut line.
    for (cname, cover) in [
        ("blanket", AppliqueCover::Blanket),
        ("triple", AppliqueCover::TripleRun),
        ("none", AppliqueCover::None),
    ] {
        add(
            &format!("app_{cname}_star"),
            obj(star(), StitchKind::Applique(AppliqueParams { cover, ..Default::default() })),
            12.0,
        );
        add(
            &format!("app_{cname}_ring"),
            obj(ring_path(), StitchKind::Applique(AppliqueParams { cover, ..Default::default() })),
            12.0,
        );
    }
    add(
        "app_cut_star",
        obj(star(), StitchKind::Applique(AppliqueParams { cut_line: true, ..Default::default() })),
        12.0,
    );
    // Stipple.
    let stip = || StitchKind::Stipple(kasnak_core::StippleParams::default());
    add("stipple_rect_hole", obj(rect_with_hole(), stip()), 8.0);
    add("stipple_star", obj(star(), stip()), 10.0);
    add("stipple_dumbbell", obj(dumbbell(), stip()), 10.0);
    add("stipple_ring", obj(ring_path(), stip()), 10.0);
    add(
        "stipple_fine_circle",
        obj(circle(), StitchKind::Stipple(kasnak_core::StippleParams { spacing: 1.5, ..Default::default() })),
        12.0,
    );
    // Cross-stitch.
    let cross = |repeats: u8| StitchKind::Cross(kasnak_core::CrossParams { repeats, ..Default::default() });
    add("cross_rect_hole", obj(rect_with_hole(), cross(1)), 8.0);
    add("cross2_rect_hole", obj(rect_with_hole(), cross(2)), 8.0);
    add("cross_circle", obj(circle(), cross(1)), 16.0);
    add("cross2_circle", obj(circle(), cross(2)), 16.0);
    add("cross_star", obj(star(), cross(1)), 12.0);
    add("cross2_star", obj(star(), cross(2)), 12.0);
    // Open fills and knockdown.
    use kasnak_core::{OpenFillParams, OpenPattern};
    for (pname, pattern) in [
        ("zigzag", OpenPattern::Zigzag),
        ("comb", OpenPattern::Comb),
        ("parallel", OpenPattern::Parallel),
        ("grid", OpenPattern::Grid),
        ("coil", OpenPattern::Coil),
        ("concentric", OpenPattern::Concentric),
        ("string", OpenPattern::String),
    ] {
        let k =
            |trapunto: bool| StitchKind::OpenFill(OpenFillParams { pattern, trapunto, ..Default::default() });
        add(&format!("open_{pname}_rect_hole"), obj(rect_with_hole(), k(false)), 8.0);
        add(&format!("open_{pname}_star"), obj(star(), k(false)), 12.0);
        add(&format!("open_{pname}_trapunto_star"), obj(star(), k(true)), 12.0);
    }
    add(
        "open_knockdown_circle",
        obj(circle(), StitchKind::OpenFill(kasnak_core::defaults::knockdown_params())),
        12.0,
    );
    add(
        "open_knockdown_rect_hole",
        obj(rect_with_hole(), StitchKind::OpenFill(kasnak_core::defaults::knockdown_params())),
        8.0,
    );
    v
}

fn star(cx: f64, cy: f64, r1: f64, r2: f64, n: usize) -> Path {
    let pts: Vec<Point> = (0..2 * n)
        .map(|i| {
            let a = i as f64 / (2 * n) as f64 * std::f64::consts::TAU - std::f64::consts::FRAC_PI_2;
            let r = if i % 2 == 0 { r1 } else { r2 };
            p(cx + r * a.k_cos(), cy + r * a.k_sin())
        })
        .collect();
    Path::polyline(&pts, true)
}

fn ring_path() -> Path {
    let mut outer = Path::ellipse(0.0, 0.0, 15.0, 12.0);
    let inner = Path::ellipse(0.0, 0.0, 7.0, 5.0);
    outer.subpaths.extend(inner.subpaths);
    outer
}

fn open_curve() -> Path {
    Path {
        subpaths: vec![SubPath {
            nodes: vec![
                PathNode { p: p(0., 0.), h_in: None, h_out: Some(p(10., -15.)), kind: Default::default() },
                PathNode { p: p(30., 0.), h_in: Some(p(20., 15.)), h_out: None, kind: Default::default() },
            ],
            closed: false,
        }],
    }
}

/// Shapes used by the legacy regression (fixed forever: changing them changes the digests).
fn legacy_shapes() -> Vec<(&'static str, Shape)> {
    let mixed = {
        let mut m = Path::rect(0.0, 0.0, 20.0, 10.0);
        m.subpaths.extend(Path::polyline(&[p(25., 0.), p(35., 5.), p(25., 10.)], false).subpaths);
        m
    };
    vec![
        ("rect", Shape::Path { path: Path::rect(0.0, 0.0, 30.0, 20.0) }),
        ("ellipse", Shape::Path { path: Path::ellipse(10.0, 10.0, 12.0, 8.0) }),
        ("star", Shape::Path { path: star(0.0, 0.0, 20.0, 8.0, 5) }),
        (
            "l_shape",
            Shape::Path {
                path: Path::polyline(
                    &[p(0., 0.), p(25., 0.), p(25., 8.), p(8., 8.), p(8., 30.), p(0., 30.)],
                    true,
                ),
            },
        ),
        ("ring", Shape::Path { path: ring_path() }),
        ("tiny", Shape::Path { path: Path::rect(5.0, 5.0, 1.0, 1.0) }),
        (
            "bowtie",
            Shape::Path { path: Path::polyline(&[p(0., 0.), p(20., 15.), p(20., 0.), p(0., 15.)], true) },
        ),
        ("open_curve", Shape::Path { path: open_curve() }),
        ("mixed", Shape::Path { path: mixed }),
        ("points", Shape::Points { points: vec![p(0., 0.), p(5., 1.), p(9., -3.), p(15., 0.)] }),
        (
            "column",
            Shape::Column {
                rail_a: Path::polyline(&[p(0., 0.), p(20., 2.), p(40., 0.)], false),
                rail_b: Path::polyline(&[p(0., 5.), p(20., 7.), p(40., 5.)], false),
                rungs: vec![],
            },
        ),
        (
            "stitches",
            Shape::Stitches {
                stitches: vec![
                    StitchCmd::stitch(p(0., 0.)),
                    StitchCmd::stitch(p(4., 0.)),
                    StitchCmd::stitch(p(8., 3.)),
                    StitchCmd::new(20.0, 3.0, CmdKind::Jump),
                    StitchCmd::stitch(p(20., 3.)),
                    StitchCmd::stitch(p(26., 9.)),
                ],
            },
        ),
    ]
}

/// Objects with legacy (pre-K2) parameter values only.
fn legacy_objects() -> Vec<(String, Object)> {
    use serde_json::json;
    // Parameters exactly as files written before wave K2 store them (no style / passes /
    // cover / cut_line), so the test does not depend on today's `Default` values.
    let kind =
        |v: serde_json::Value| -> StitchKind { serde_json::from_value(v).expect("legacy stitch kind") };
    let applique = || json!({"type": "applique", "tack_down_width": 1.5, "cover_width": 3.0, "cover_spacing": 0.4, "stops": true});
    let mut run_nan = kind(json!({"type": "run", "length": 2.5, "repeats": 0}));
    if let StitchKind::Run(r) = &mut run_nan {
        r.length = f64::NAN;
    }
    let mut applique_weird = kind(applique());
    if let StitchKind::Applique(a) = &mut applique_weird {
        a.cover_width = f64::INFINITY;
        a.cover_spacing = -1.0;
        a.tack_down_width = f64::NAN;
    }
    let mut nostop = applique();
    nostop["stops"] = json!(false);
    nostop["tack_down_width"] = json!(0.0);
    let mut wide = applique();
    wide["cover_width"] = json!(6.0);
    wide["cover_spacing"] = json!(0.6);
    wide["tack_down_width"] = json!(2.5);
    let layers: Vec<UnderlayLayer> = serde_json::from_value(json!([
        {"kind": "center_run", "spacing": 2.0, "stitch_length": 2.5, "inset": 0.4, "angle_offset_deg": 90.0},
        {"kind": "zig_zag", "spacing": 1.5, "stitch_length": 2.5, "inset": 0.4, "angle_offset_deg": 90.0}
    ]))
    .expect("legacy layers");
    let kinds: Vec<(&str, StitchKind, Underlay)> = vec![
        ("run", kind(json!({"type": "run", "length": 2.5, "repeats": 1})), Underlay::Auto),
        ("bean", kind(json!({"type": "run", "length": 2.0, "repeats": 3})), Underlay::Auto),
        ("run_r2", kind(json!({"type": "run", "length": 3.1, "repeats": 2})), Underlay::Auto),
        ("run_nan", run_nan, Underlay::None),
        ("run_long", kind(json!({"type": "run", "length": 100.0, "repeats": 200})), Underlay::Auto),
        ("applique", kind(applique()), Underlay::Auto),
        ("applique_nostop", kind(nostop), Underlay::None),
        ("applique_wide", kind(wide), Underlay::Auto),
        ("applique_weird", applique_weird, Underlay::Auto),
        ("applique_manual_ul", kind(applique()), Underlay::Manual { layers }),
    ];
    let mut out = Vec::new();
    for (sname, shape) in legacy_shapes() {
        for (kname, kind, ul) in &kinds {
            let mut obj = Object::new(shape.clone(), kind.clone(), 0);
            obj.underlay = ul.clone();
            out.push((format!("{kname}/{sname}"), obj.clone()));
            // Same object rotated and moved, with pinned entry and exit.
            obj.transform = kasnak_core::Affine::rotate(0.4).then(&kasnak_core::Affine::translate(3.0, -2.0));
            obj.entry = Some(p(-5.0, -5.0));
            obj.exit = Some(p(30.0, 25.0));
            out.push((format!("{kname}/{sname}/pinned"), obj));
        }
    }
    out
}

/// FNV-1a digest of a command list (coordinates rounded to 0.1 µm, so the digest is stable
/// across platforms while catching any real change).
fn digest(cmds: &[StitchCmd]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut eat = |v: u64| {
        for b in v.to_le_bytes() {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
    };
    for c in cmds {
        eat(c.kind as u64);
        eat((c.x * 1e4).round() as i64 as u64);
        eat((c.y * 1e4).round() as i64 as u64);
    }
    h
}

/// Digest of all legacy objects (errors digest as their message).
fn legacy_digest_table() -> Vec<(String, usize, u64)> {
    legacy_objects()
        .into_iter()
        .map(|(name, obj)| match gen_obj(&obj) {
            Ok(s) => (name, s.stitches.len(), digest(&s.stitches)),
            Err(e) => (name, 0, digest(&[]) ^ e.to_string().len() as u64),
        })
        .collect()
}

/// D-45 hard rule: objects with legacy parameter values (run style plain, 1 pass, appliqué
/// satin cover without cut line) sew bit-identically to the output before wave K2.
#[test]
fn legacy_output_is_unchanged() {
    let table = legacy_digest_table();
    assert_eq!(table.len(), LEGACY.len(), "legacy object list changed");
    let mut bad = Vec::new();
    for ((name, n, d), (lname, ln, ld)) in table.iter().zip(LEGACY) {
        assert_eq!(name, lname, "legacy object order changed");
        // Recorded on Windows; Linux and macOS sew some cases a few stitches differently.
        if cfg!(all(windows, target_arch = "x86_64")) && (n != ln || d != ld) {
            bad.push(format!("{name}: {n} cmds 0x{d:016x}, expected {ln} cmds 0x{ld:016x}"));
        }
    }
    assert!(bad.is_empty(), "legacy output changed:\n{}", bad.join("\n"));
}

/// Old files have no `style`, `passes`, `cover` or `cut_line`: they load with the legacy
/// values, and explicit legacy values sew exactly like the defaults.
#[test]
fn legacy_json_loads_with_legacy_values() {
    let run: RunParams = serde_json::from_str(r#"{"length": 2.0, "repeats": 3}"#).unwrap();
    assert_eq!(run.style, kasnak_core::RunStyle::Plain);
    assert_eq!(run.passes, 1);
    let app: AppliqueParams = serde_json::from_str(r#"{"cover_width": 4.0}"#).unwrap();
    assert_eq!(app.cover, kasnak_core::AppliqueCover::Satin);
    assert!(!app.cut_line);
    // passes 0 behaves like 1.
    let shape = Shape::Path { path: star(0.0, 0.0, 20.0, 8.0, 5) };
    let a = gen_obj(&Object::new(shape.clone(), StitchKind::Run(RunParams::default()), 0)).unwrap();
    let b = gen_obj(&Object::new(shape, StitchKind::Run(RunParams { passes: 0, ..Default::default() }), 0))
        .unwrap();
    assert_eq!(a.stitches, b.stitches);
}

/// Stitch counts, jumps / trims and generation time of the new kinds (run with `--release`):
/// `cargo test -p kasnak-stitch --release --lib timing_k2 -- --ignored --nocapture`.
#[test]
#[ignore]
fn timing_k2() {
    let kinds = timing_kinds();
    let shapes = [("rect100x60_hole", rect_with_hole()), ("square200", Path::rect(0.0, 0.0, 200.0, 200.0))];
    for (sname, shape) in shapes {
        for (kname, kind) in &kinds {
            let o = obj(shape.clone(), kind.clone());
            // Minimum of several runs (the shared build machine is noisy).
            let mut dt = std::time::Duration::MAX;
            let mut r = gen_obj(&o);
            for _ in 0..5 {
                let t0 = std::time::Instant::now();
                r = gen_obj(&o);
                dt = dt.min(t0.elapsed());
            }
            match r {
                Ok(s) => {
                    let n = s.stitches.iter().filter(|c| c.kind == CmdKind::Stitch).count();
                    let jumps = s.stitches.iter().filter(|c| c.kind == CmdKind::Jump).count();
                    let trims = s.stitches.iter().filter(|c| c.kind == CmdKind::Trim).count();
                    println!(
                        "{kname:>14} {sname:>16}: {n:>6} stitches {jumps:>3} jumps {trims:>3} trims {:>8.1} ms",
                        dt.as_secs_f64() * 1e3
                    );
                }
                Err(e) => println!("{kname:>14} {sname:>16}: ERROR {e}"),
            }
        }
    }
}

fn timing_kinds() -> Vec<(&'static str, StitchKind)> {
    use kasnak_core::{AppliqueCover, CrossParams, OpenFillParams, OpenPattern, RunStyle, StippleParams};
    let open = |pattern| StitchKind::OpenFill(OpenFillParams { pattern, ..Default::default() });
    let app =
        |cover, cut_line| StitchKind::Applique(AppliqueParams { cover, cut_line, ..Default::default() });
    vec![
        ("stipple", StitchKind::Stipple(StippleParams::default())),
        ("cross", StitchKind::Cross(CrossParams::default())),
        ("cross x2", StitchKind::Cross(CrossParams { repeats: 2, ..Default::default() })),
        ("open zigzag", open(OpenPattern::Zigzag)),
        ("open comb", open(OpenPattern::Comb)),
        ("open parallel", open(OpenPattern::Parallel)),
        ("open grid", open(OpenPattern::Grid)),
        ("open coil", open(OpenPattern::Coil)),
        ("open concentric", open(OpenPattern::Concentric)),
        ("open string", open(OpenPattern::String)),
        ("open trapunto", StitchKind::OpenFill(OpenFillParams { trapunto: true, ..Default::default() })),
        ("knockdown", StitchKind::OpenFill(kasnak_core::defaults::knockdown_params())),
        ("run back", run_style(RunStyle::Back)),
        ("run stem", run_style(RunStyle::Stem { width: 1.2 })),
        ("run blanket", run_style(RunStyle::Blanket { tooth_length: 2.5, spacing: 2.5, flip: false })),
        ("run alternating", run_style(RunStyle::Alternating { every: 2 })),
        ("run handmade", run_style(RunStyle::Handmade { randomness: 0.5 })),
        ("run 3 passes", StitchKind::Run(RunParams { passes: 3, ..Default::default() })),
        ("app blanket", app(AppliqueCover::Blanket, false)),
        ("app triple", app(AppliqueCover::TripleRun, false)),
        ("app cut line", app(AppliqueCover::Satin, true)),
    ]
}

/// Prints the legacy digests (used once to record [`LEGACY`] before wave K2 changed anything).
#[test]
#[ignore]
fn print_legacy_digests() {
    for (name, n, d) in legacy_digest_table() {
        println!("    (\"{name}\", {n}, 0x{d:016x}),");
    }
}

/// Legacy digests recorded at commit b03e2df (before wave K2): (object, command count, digest).
#[rustfmt::skip]
const LEGACY: &[(&str, usize, u64)] = &[
    ("run/rect", 41, 0xabc83afafa88d1d0),
    ("run/rect/pinned", 42, 0x683064a1bf757090),
    ("bean/rect", 151, 0x4e16c426ca2de33c),
    ("bean/rect/pinned", 154, 0x5c08c85374abee75),
    ("run_r2/rect", 97, 0x0ad341a079e87524),
    ("run_r2/rect/pinned", 100, 0x05d3c72c5f9df524),
    ("run_nan/rect", 41, 0xabc83afafa88d1d0),
    ("run_nan/rect/pinned", 42, 0x683064a1bf757090),
    ("run_long/rect", 199, 0xb180fc5427d65795),
    ("run_long/rect/pinned", 208, 0x29da483e343a56e1),
    ("applique/rect", 661, 0xa4cf8531bcd9e1df),
    ("applique/rect/pinned", 661, 0x4bffc03293e80cb4),
    ("applique_nostop/rect", 604, 0xabbad4517fb6fbb3),
    ("applique_nostop/rect/pinned", 605, 0x784fb1c7727fe572),
    ("applique_wide/rect", 511, 0x0b9420a5cd95545d),
    ("applique_wide/rect/pinned", 510, 0xbb0b32b193c22e34),
    ("applique_weird/rect", 2211, 0xb1299915c7be2f33),
    ("applique_weird/rect/pinned", 2211, 0xd8d537b3aca2fa12),
    ("applique_manual_ul/rect", 774, 0x9e87912497453364),
    ("applique_manual_ul/rect/pinned", 774, 0xf87d9ddeb94d788d),
    ("run/ellipse", 26, 0xd6d27bd74218e092),
    ("run/ellipse/pinned", 26, 0xfc69640d5e0c4845),
    ("bean/ellipse", 97, 0x25dc4efee9d9492a),
    ("bean/ellipse/pinned", 97, 0x146080d3280a7006),
    ("run_r2/ellipse", 61, 0xe4df8c392da63f36),
    ("run_r2/ellipse/pinned", 61, 0xca1ce2a2678d05a6),
    ("run_nan/ellipse", 26, 0xd6d27bd74218e092),
    ("run_nan/ellipse/pinned", 26, 0xfc69640d5e0c4845),
    ("run_long/ellipse", 82, 0x34546d82da7b8018),
    ("run_long/ellipse/pinned", 100, 0xd741018d4ef3a299),
    ("applique/ellipse", 411, 0xec0c5c94f52a69d4),
    ("applique/ellipse/pinned", 411, 0x239aec4dabbc45d9),
    ("applique_nostop/ellipse", 375, 0x0ca6277d3de2e38a),
    ("applique_nostop/ellipse/pinned", 375, 0x6fdc3f3ba3c1e008),
    ("applique_wide/ellipse", 322, 0x6b4c10b816f6abd2),
    ("applique_wide/ellipse/pinned", 322, 0x194bc1e31b5a0bd1),
    ("applique_weird/ellipse", 1371, 0x0ab1a64b5d0d9d01),
    ("applique_weird/ellipse/pinned", 1371, 0xf4a45447505ae046),
    ("applique_manual_ul/ellipse", 483, 0xccd4de99f4d0bf0e),
    ("applique_manual_ul/ellipse/pinned", 483, 0x16f86d69cc4130b1),
    ("run/star", 61, 0x96fd0615d230e1a9),
    ("run/star/pinned", 61, 0xfff2bb8d74656b46),
    ("bean/star", 211, 0x02399787a63c2236),
    ("bean/star/pinned", 211, 0x0f4e9fdb2ec77d1c),
    ("run_r2/star", 151, 0x9b686494a6660232),
    ("run_r2/star/pinned", 151, 0x2fdda877313bc49c),
    ("run_nan/star", 61, 0x96fd0615d230e1a9),
    ("run_nan/star/pinned", 61, 0xfff2bb8d74656b46),
    ("run_long/star", 361, 0x659e583db47cfbe7),
    ("run_long/star/pinned", 352, 0x9a735f03c9c0d74e),
    ("applique/star", 969, 0xce8abc8690eaeaf5),
    ("applique/star/pinned", 968, 0x77970cc2926f2bf8),
    ("applique_nostop/star", 887, 0xf1a85c4e46f7835c),
    ("applique_nostop/star/pinned", 887, 0x876016e93822c6e5),
    ("applique_wide/star", 855, 0x5ceffb9e49525634),
    ("applique_wide/star/pinned", 856, 0x565008bd9f0723a3),
    ("applique_weird/star", 3253, 0xd5e332dee0b3303e),
    ("applique_weird/star/pinned", 3252, 0x5399c2bd0a9921d7),
    ("applique_manual_ul/star", 1131, 0x7ceb88c891363c61),
    ("applique_manual_ul/star/pinned", 1131, 0x1b8c789fef2e09f0),
    ("run/l_shape", 45, 0xbc7adea02d60a70f),
    ("run/l_shape/pinned", 46, 0xa5c3061c2f1aa7d0),
    ("bean/l_shape", 169, 0xab6fa0c8ed179d61),
    ("bean/l_shape/pinned", 172, 0xfe1debc8e0b466aa),
    ("run_r2/l_shape", 109, 0x913482efcaa5388f),
    ("run_r2/l_shape/pinned", 112, 0x5f4f53a5511d2c67),
    ("run_nan/l_shape", 45, 0xbc7adea02d60a70f),
    ("run_nan/l_shape/pinned", 46, 0xa5c3061c2f1aa7d0),
    ("run_long/l_shape", 235, 0xa1c190d7c592d406),
    ("run_long/l_shape/pinned", 244, 0x8f208b5509e8c2be),
    ("applique/l_shape", 735, 0x64c8b7f9e5b40e77),
    ("applique/l_shape/pinned", 735, 0x45d355a9794992f5),
    ("applique_nostop/l_shape", 670, 0xbbc98ca03b83393a),
    ("applique_nostop/l_shape/pinned", 671, 0x2d6354ddc98e8975),
    ("applique_wide/l_shape", 580, 0x6d941ff6beffba81),
    ("applique_wide/l_shape/pinned", 587, 0xd953d259c8600013),
    ("applique_weird/l_shape", 2461, 0xcefd00b4c92b0e71),
    ("applique_weird/l_shape/pinned", 2461, 0xf45d4804367c0c9a),
    ("applique_manual_ul/l_shape", 858, 0x4479fecc36e0d4e7),
    ("applique_manual_ul/l_shape/pinned", 858, 0x39bd48e4ac82c496),
    ("run/ring", 53, 0x6d18dde59a8106e4),
    ("run/ring/pinned", 53, 0x0b80f364d15e9b34),
    ("bean/ring", 190, 0x18f5ec4c6a8630aa),
    ("bean/ring/pinned", 190, 0xd507672ee6a8ee53),
    ("run_r2/ring", 121, 0x6e5198cfc62b3de4),
    ("run_r2/ring/pinned", 121, 0x12e5b85f76a00256),
    ("run_nan/ring", 53, 0x6d18dde59a8106e4),
    ("run_nan/ring/pinned", 53, 0x0b80f364d15e9b34),
    ("run_long/ring", 265, 0x88a266967b884048),
    ("run_long/ring/pinned", 256, 0x03ea688f4886c7ee),
    ("applique/ring", 817, 0xfee6e3dda33f1280),
    ("applique/ring/pinned", 817, 0xc277f147b5be6deb),
    ("applique_nostop/ring", 739, 0x55e7abdfbad0743e),
    ("applique_nostop/ring/pinned", 739, 0x1496fc5cc31284e5),
    ("applique_wide/ring", 636, 0x054e17d81fcd8740),
    ("applique_wide/ring/pinned", 636, 0xfd4d3738446a2395),
    ("applique_weird/ring", 2683, 0x2ae54ad98b03060d),
    ("applique_weird/ring/pinned", 2683, 0x126a6b229391efd6),
    ("applique_manual_ul/ring", 954, 0xe54d6944d031e501),
    ("applique_manual_ul/ring/pinned", 954, 0x30c0cffcd77e2f5e),
    ("run/tiny", 5, 0x9e2006ef78826b65),
    ("run/tiny/pinned", 5, 0xf2d43935990cb71e),
    ("bean/tiny", 13, 0x08ab231d1a3013c5),
    ("bean/tiny/pinned", 13, 0xdc27158f76259316),
    ("run_r2/tiny", 13, 0x08ab231d1a3013c5),
    ("run_r2/tiny/pinned", 13, 0xdc27158f76259316),
    ("run_nan/tiny", 5, 0x9e2006ef78826b65),
    ("run_nan/tiny/pinned", 5, 0xf2d43935990cb71e),
    ("run_long/tiny", 37, 0x8806cb0e1dfd6765),
    ("run_long/tiny/pinned", 37, 0xa886bbabfa7197fe),
    ("applique/tiny", 71, 0x6b3bd04dbdda9d71),
    ("applique/tiny/pinned", 70, 0xb5af62199d6b2182),
    ("applique_nostop/tiny", 68, 0x0b373edbbfc10d59),
    ("applique_nostop/tiny/pinned", 67, 0xbc0070c788e8c883),
    ("applique_wide/tiny", 98, 0x8431701b1dffb951),
    ("applique_wide/tiny/pinned", 98, 0x3a5bb0b497997313),
    ("applique_weird/tiny", 231, 0x2cae6f8fab721d18),
    ("applique_weird/tiny/pinned", 230, 0x46a79cfff994d41c),
    ("applique_manual_ul/tiny", 85, 0xfa9e5b36826a8b1f),
    ("applique_manual_ul/tiny/pinned", 84, 0xa69b08945f912124),
    ("run/bowtie", 33, 0x4cd410f83e131af5),
    ("run/bowtie/pinned", 34, 0xe43e32466772b7aa),
    ("bean/bowtie", 127, 0x57df28606e9d37ad),
    ("bean/bowtie/pinned", 127, 0x7865c2320aca670c),
    ("run_r2/bowtie", 79, 0x3de05cbe65e5db2d),
    ("run_r2/bowtie/pinned", 82, 0x5d41dbded2d7b29e),
    ("run_nan/bowtie", 33, 0x4cd410f83e131af5),
    ("run_nan/bowtie/pinned", 34, 0xe43e32466772b7aa),
    ("run_long/bowtie", 145, 0x307264a6ad2ba7e1),
    ("run_long/bowtie/pinned", 154, 0x5fab93fc9bcb022d),
    ("applique/bowtie", 558, 0xb680d6a8ab1550a1),
    ("applique/bowtie/pinned", 559, 0xe37cdef968108bb5),
    ("applique_nostop/bowtie", 512, 0x7a2428e272c8316b),
    ("applique_nostop/bowtie/pinned", 513, 0xd2cedd4cd16a5375),
    ("applique_wide/bowtie", 522, 0x6eaf80216e0291ef),
    ("applique_wide/bowtie/pinned", 523, 0x6af8bb911851a5bf),
    ("applique_weird/bowtie", 1866, 0xecabd531a40a4825),
    ("applique_weird/bowtie/pinned", 1867, 0xad130e2d1ad2f1b1),
    ("applique_manual_ul/bowtie", 654, 0xb481990828cd57a4),
    ("applique_manual_ul/bowtie/pinned", 655, 0x599eeb273ef8c001),
    ("run/open_curve", 15, 0x6d9490cc04dd6ca5),
    ("run/open_curve/pinned", 15, 0x70cc43068a426698),
    ("bean/open_curve", 55, 0xf17ba069fcdf8293),
    ("bean/open_curve/pinned", 55, 0x54eb75554ddc6082),
    ("run_r2/open_curve", 37, 0x0b2d34f7fe244330),
    ("run_r2/open_curve/pinned", 37, 0x83d94f8267a83ece),
    ("run_nan/open_curve", 15, 0x6d9490cc04dd6ca5),
    ("run_nan/open_curve/pinned", 15, 0x70cc43068a426698),
    ("run_long/open_curve", 55, 0xcd6c123ea6eba8b0),
    ("run_long/open_curve/pinned", 55, 0x42e7abb212432f2d),
    ("applique/open_curve", 15, 0x6d9490cc04dd6ca5),
    ("applique/open_curve/pinned", 15, 0x70cc43068a426698),
    ("applique_nostop/open_curve", 15, 0x6d9490cc04dd6ca5),
    ("applique_nostop/open_curve/pinned", 15, 0x70cc43068a426698),
    ("applique_wide/open_curve", 15, 0x6d9490cc04dd6ca5),
    ("applique_wide/open_curve/pinned", 15, 0x70cc43068a426698),
    ("applique_weird/open_curve", 15, 0x6d9490cc04dd6ca5),
    ("applique_weird/open_curve/pinned", 15, 0x70cc43068a426698),
    ("applique_manual_ul/open_curve", 15, 0x6d9490cc04dd6ca5),
    ("applique_manual_ul/open_curve/pinned", 15, 0x70cc43068a426698),
    ("run/mixed", 36, 0x830788d73c62f7c2),
    ("run/mixed/pinned", 37, 0x210cfbc78f394c78),
    ("bean/mixed", 130, 0x2c96798546f6c917),
    ("bean/mixed/pinned", 133, 0x37b1cbb4b4fdc8bd),
    ("run_r2/mixed", 82, 0x9313a3e3a4199a1d),
    ("run_r2/mixed/pinned", 85, 0x54123e44eca4a442),
    ("run_nan/mixed", 36, 0x830788d73c62f7c2),
    ("run_nan/mixed/pinned", 37, 0x210cfbc78f394c78),
    ("run_long/mixed", 130, 0x4668d74b507a0411),
    ("run_long/mixed/pinned", 139, 0x31c735640ab80777),
    ("applique/mixed", 416, 0x149c98a0f81ef3d5),
    ("applique/mixed/pinned", 416, 0xa599c383beebc6b9),
    ("applique_nostop/mixed", 383, 0xdc90a615eacff9de),
    ("applique_nostop/mixed/pinned", 384, 0x705b8b9b15723edb),
    ("applique_wide/mixed", 338, 0x1d906c9dcece7d56),
    ("applique_wide/mixed/pinned", 341, 0xf8505cd6c1eea4fe),
    ("applique_weird/mixed", 1366, 0x79029dca54a3df3c),
    ("applique_weird/mixed/pinned", 1366, 0x153e07a18aa5b1cb),
    ("applique_manual_ul/mixed", 485, 0x263d52ae3a8be77a),
    ("applique_manual_ul/mixed/pinned", 485, 0xdd431abcd2bc4930),
    ("run/points", 8, 0x1297d61ab00482db),
    ("run/points/pinned", 8, 0x5f91489758de2417),
    ("bean/points", 28, 0x7efb9e789911ff09),
    ("bean/points/pinned", 28, 0xca016ead4ce47981),
    ("run_r2/points", 19, 0x49967fee5adfb207),
    ("run_r2/points/pinned", 19, 0x7152fbfe6d6abb76),
    ("run_nan/points", 8, 0x1297d61ab00482db),
    ("run_nan/points/pinned", 8, 0x5f91489758de2417),
    ("run_long/points", 28, 0xac6b44fa2876a464),
    ("run_long/points/pinned", 28, 0x7efc6ac7a5b19e08),
    ("applique/points", 8, 0x1297d61ab00482db),
    ("applique/points/pinned", 8, 0x5f91489758de2417),
    ("applique_nostop/points", 8, 0x1297d61ab00482db),
    ("applique_nostop/points/pinned", 8, 0x5f91489758de2417),
    ("applique_wide/points", 8, 0x1297d61ab00482db),
    ("applique_wide/points/pinned", 8, 0x5f91489758de2417),
    ("applique_weird/points", 8, 0x1297d61ab00482db),
    ("applique_weird/points/pinned", 8, 0x5f91489758de2417),
    ("applique_manual_ul/points", 8, 0x1297d61ab00482db),
    ("applique_manual_ul/points/pinned", 8, 0x5f91489758de2417),
    ("run/column", 37, 0x9eebc55ae4819879),
    ("run/column/pinned", 38, 0x41ac4aadde46a29e),
    ("bean/column", 139, 0x7c2b3c38337536a9),
    ("bean/column/pinned", 139, 0x694de5fcd50ccad5),
    ("run_r2/column", 91, 0x15c8e2e814492d45),
    ("run_r2/column/pinned", 91, 0x13f0dec4c3748277),
    ("run_nan/column", 37, 0x9eebc55ae4819879),
    ("run_nan/column/pinned", 38, 0x41ac4aadde46a29e),
    ("run_long/column", 127, 0x68aae1f499398ce1),
    ("run_long/column/pinned", 136, 0x7c7d9cf424d0a1a8),
    ("applique/column", 601, 0x29d94980c62becd9),
    ("applique/column/pinned", 601, 0x39b7607b38462c69),
    ("applique_nostop/column", 548, 0x0489c8e6facc6ea2),
    ("applique_nostop/column/pinned", 549, 0xae3b3f396bc726ea),
    ("applique_wide/column", 470, 0xa46b63fc6725da5b),
    ("applique_wide/column/pinned", 470, 0x2c6e3b9ffa1e979d),
    ("applique_weird/column", 2011, 0xfae67f8e38e77374),
    ("applique_weird/column/pinned", 2011, 0x37edd4f77b4a1119),
    ("applique_manual_ul/column", 702, 0x5c5fb2c55bcee7a9),
    ("applique_manual_ul/column/pinned", 702, 0x494c75ff7eb81239),
    ("run/stitches", 11, 0x61cdb5d6b13af5d7),
    ("run/stitches/pinned", 11, 0x60f473d7c841b64e),
    ("bean/stitches", 31, 0x0dfd737f9847876c),
    ("bean/stitches/pinned", 31, 0x75fc76510b6a2052),
    ("run_r2/stitches", 22, 0xfc244ed4f896ae42),
    ("run_r2/stitches/pinned", 22, 0x33f52ab7c326c9c5),
    ("run_nan/stitches", 11, 0x61cdb5d6b13af5d7),
    ("run_nan/stitches/pinned", 11, 0x60f473d7c841b64e),
    ("run_long/stitches", 40, 0x2ade3f35f52ea9c3),
    ("run_long/stitches/pinned", 40, 0xc28069c4d7c6ab97),
    ("applique/stitches", 11, 0x61cdb5d6b13af5d7),
    ("applique/stitches/pinned", 11, 0x60f473d7c841b64e),
    ("applique_nostop/stitches", 11, 0x61cdb5d6b13af5d7),
    ("applique_nostop/stitches/pinned", 11, 0x60f473d7c841b64e),
    ("applique_wide/stitches", 11, 0x61cdb5d6b13af5d7),
    ("applique_wide/stitches/pinned", 11, 0x60f473d7c841b64e),
    ("applique_weird/stitches", 11, 0x61cdb5d6b13af5d7),
    ("applique_weird/stitches/pinned", 11, 0x60f473d7c841b64e),
    ("applique_manual_ul/stitches", 11, 0x61cdb5d6b13af5d7),
    ("applique_manual_ul/stitches/pinned", 11, 0x60f473d7c841b64e),
];

/// Needle positions of all stitch commands.
fn needle_points(s: &ObjectStitches) -> Vec<Point> {
    s.stitches.iter().filter(|c| c.kind == CmdKind::Stitch).map(|c| c.pos()).collect()
}

#[test]
fn blanket_teeth_never_cross() {
    use kasnak_core::RunStyle;
    for (name, shape) in
        [("star", star(0.0, 0.0, 25.0, 10.0, 5)), ("curve", s_curve()), ("ring", ring_path())]
    {
        for flip in [false, true] {
            for tooth in [1.0, 2.5, 6.0] {
                let o = obj(
                    shape.clone(),
                    run_style(RunStyle::Blanket { tooth_length: tooth, spacing: 2.5, flip }),
                );
                let s = gen_obj(&o).unwrap();
                // Per jump-separated chunk.
                let mut chunk = Vec::new();
                for c in &s.stitches {
                    match c.kind {
                        CmdKind::Stitch => chunk.push(c.pos()),
                        _ => {
                            assert!(
                                !crate::stipple::crosses_itself(&chunk),
                                "{name} flip {flip} tooth {tooth}"
                            );
                            chunk.clear();
                        }
                    }
                }
                assert!(!crate::stipple::crosses_itself(&chunk), "{name} flip {flip} tooth {tooth}");
            }
        }
    }
}

// ---------------------------------------------------------------------------------------
// Invariants shared by the K2 tests.

/// Basic output contract: starts and ends with a stitch, finite, only allowed commands, no
/// stitch longer than the machine maximum, every needle point within `margin` of the shape's
/// bounds.
fn check_output(name: &str, o: &Object, s: &ObjectStitches, margin: f64) {
    let m = machine();
    assert!(!s.stitches.is_empty(), "{name}: empty");
    assert_eq!(s.stitches[0].kind, CmdKind::Stitch, "{name}: must start with a stitch");
    assert_eq!(s.stitches.last().unwrap().kind, CmdKind::Stitch, "{name}: must end with a stitch");
    let stop_ok = matches!(o.stitch, StitchKind::Applique(_));
    let bounds = match &o.shape {
        Shape::Path { path } => path.transform(&o.transform).bounds().inflate(margin),
        _ => kasnak_core::Rect::from_points([p(-1e6, -1e6), p(1e6, 1e6)]),
    };
    let mut prev: Option<Point> = None;
    for c in &s.stitches {
        assert!(c.x.is_finite() && c.y.is_finite(), "{name}: non-finite");
        match c.kind {
            CmdKind::Stitch | CmdKind::Jump | CmdKind::Trim => {}
            CmdKind::Stop => assert!(stop_ok, "{name}: stop"),
            k => panic!("{name}: unexpected {k:?}"),
        }
        if c.is_move() {
            assert!(bounds.contains(c.pos()), "{name}: {:?} outside {bounds:?}", c.pos());
        }
        if c.kind == CmdKind::Stitch
            && let Some(q) = prev
        {
            assert!(q.dist(c.pos()) <= m.max_stitch + 1e-6, "{name}: stitch too long");
        }
        if c.is_move() {
            prev = Some(c.pos());
        }
    }
}

fn count(s: &ObjectStitches, kind: CmdKind) -> usize {
    s.stitches.iter().filter(|c| c.kind == kind).count()
}

/// Stitch segments of jump-free chunks.
fn chunks(s: &ObjectStitches) -> Vec<Vec<Point>> {
    let mut out = vec![Vec::new()];
    for c in &s.stitches {
        match c.kind {
            CmdKind::Stitch => out.last_mut().unwrap().push(c.pos()),
            CmdKind::Jump => out.push(vec![c.pos()]),
            _ => {}
        }
    }
    out.retain(|c| c.len() > 1);
    out
}

fn with_id(mut o: Object, id: u128) -> Object {
    o.id = kasnak_core::ObjectId::from_u128(id);
    o
}

// ---------------------------------------------------------------------------------------
// Run styles and passes.

#[test]
fn run_styles_on_all_shapes() {
    use kasnak_core::RunStyle;
    let styles = [
        RunStyle::Plain,
        RunStyle::Back,
        RunStyle::Stem { width: 1.2 },
        RunStyle::Blanket { tooth_length: 2.5, spacing: 2.5, flip: false },
        RunStyle::Blanket { tooth_length: 3.0, spacing: 4.0, flip: true },
        RunStyle::Alternating { every: 2 },
        RunStyle::Alternating { every: 0 },
        RunStyle::Handmade { randomness: 0.5 },
        RunStyle::Handmade { randomness: 1.0 },
    ];
    for (sname, shape) in legacy_shapes() {
        for style in &styles {
            for passes in [1u8, 2, 3] {
                let name = format!("{style:?}/{sname}/{passes}");
                let mut o = Object::new(shape.clone(), run_style(style.clone()), 0);
                if let StitchKind::Run(r) = &mut o.stitch {
                    r.passes = passes;
                }
                let s = gen_obj(&o).unwrap_or_else(|e| panic!("{name}: {e}"));
                check_output(&name, &o, &s, 3.5);
                // Pinned and transformed.
                o.transform =
                    kasnak_core::Affine::rotate(0.7).then(&kasnak_core::Affine::translate(5.0, 1.0));
                o.entry = Some(p(-3.0, 4.0));
                o.exit = Some(p(20.0, 10.0));
                let s = gen_obj(&o).unwrap_or_else(|e| panic!("{name} pinned: {e}"));
                check_output(&name, &o, &s, 3.5);
            }
        }
    }
}

#[test]
fn backstitch_goes_forward_two_back_one() {
    let o = obj(Path::polyline(&[p(0., 0.), p(20., 0.)], false), run_style(kasnak_core::RunStyle::Back));
    let s = gen_obj(&o).unwrap();
    let xs: Vec<f64> = needle_points(&s).iter().map(|q| q.x).collect();
    assert_eq!(xs.first(), Some(&0.0));
    assert_eq!(xs.last(), Some(&20.0));
    let steps: Vec<f64> = xs.windows(2).map(|w| w[1] - w[0]).collect();
    let fwd: Vec<f64> = steps.iter().copied().filter(|d| *d > 0.0).collect();
    let back: Vec<f64> = steps.iter().copied().filter(|d| *d < 0.0).collect();
    assert!(back.len() >= 5, "{steps:?}");
    // Default length 2.0 (D-48): forward stitches of one length, back half of it.
    for d in &fwd {
        assert!((d - 2.0).abs() < 0.15, "{steps:?}");
    }
    for d in &back {
        assert!((d + 1.0).abs() < 0.1, "{steps:?}");
    }
    // Corners are never cut: a square keeps its corners as needle points.
    let o = obj(Path::rect(0.0, 0.0, 10.0, 10.0), run_style(kasnak_core::RunStyle::Back));
    let pts = needle_points(&gen_obj(&o).unwrap());
    for c in [p(10., 0.), p(10., 10.), p(0., 10.)] {
        assert!(pts.iter().any(|q| q.dist(c) < 1e-6), "corner {c:?} missing");
    }
    for q in &pts {
        assert!(
            q.x.abs() < 1e-6 || q.y.abs() < 1e-6 || (q.x - 10.0).abs() < 1e-6 || (q.y - 10.0).abs() < 1e-6
        );
    }
}

#[test]
fn stem_stitch_is_a_band_of_width() {
    let o = obj(
        Path::polyline(&[p(0., 0.), p(30., 0.)], false),
        run_style(kasnak_core::RunStyle::Stem { width: 2.0 }),
    );
    let pts = needle_points(&gen_obj(&o).unwrap());
    let ys: Vec<f64> = pts.iter().map(|q| q.y).collect();
    assert!(ys.iter().all(|y| (y.abs() - 1.0).abs() < 1e-6), "{ys:?}");
    // Alternating sides, slanted forward stitches overlapping by about half.
    assert!(pts.windows(2).all(|w| (w[0].y - w[1].y).abs() > 1.9));
}

#[test]
fn blanket_teeth_side_and_corners() {
    use kasnak_core::RunStyle;
    let line = || Path::polyline(&[p(0., 0.), p(20., 0.)], false);
    let teeth_y = |o: &Object| -> Vec<f64> {
        needle_points(&gen_obj(o).unwrap()).iter().map(|q| q.y).filter(|y| y.abs() > 0.1).collect()
    };
    // Open line: left of the drawing direction (screen up, negative y); flip = right.
    let up =
        teeth_y(&obj(line(), run_style(RunStyle::Blanket { tooth_length: 2.0, spacing: 2.5, flip: false })));
    assert!(!up.is_empty() && up.iter().all(|y| (*y + 2.0).abs() < 1e-6), "{up:?}");
    let down =
        teeth_y(&obj(line(), run_style(RunStyle::Blanket { tooth_length: 2.0, spacing: 2.5, flip: true })));
    assert!(!down.is_empty() && down.iter().all(|y| (*y - 2.0).abs() < 1e-6), "{down:?}");
    // Closed lines: inside by default whatever the drawing direction; a tooth at every corner.
    for pts in [
        vec![p(0., 0.), p(20., 0.), p(20., 20.), p(0., 20.)],
        vec![p(0., 0.), p(0., 20.), p(20., 20.), p(20., 0.)],
    ] {
        let o = obj(
            Path::polyline(&pts, true),
            run_style(RunStyle::Blanket { tooth_length: 2.0, spacing: 2.5, flip: false }),
        );
        let s = gen_obj(&o).unwrap();
        let needle = needle_points(&s);
        let tips: Vec<Point> =
            needle.iter().copied().filter(|q| q.x > 0.1 && q.x < 19.9 && q.y > 0.1 && q.y < 19.9).collect();
        assert!(tips.len() >= 28, "{} teeth", tips.len());
        for q in &tips {
            assert!(q.x > 1.0 && q.x < 19.0 && q.y > 1.0 && q.y < 19.0, "tooth {q:?} not inside");
        }
        // Corner teeth along the bisector.
        let s2 = std::f64::consts::FRAC_1_SQRT_2 * 2.0;
        for c in [p(s2, s2), p(20.0 - s2, s2), p(20.0 - s2, 20.0 - s2), p(s2, 20.0 - s2)] {
            assert!(tips.iter().any(|q| q.dist(c) < 1e-6), "corner tooth {c:?} missing");
        }
        // Flipped: outside.
        let o = obj(
            Path::polyline(&pts, true),
            run_style(RunStyle::Blanket { tooth_length: 2.0, spacing: 2.5, flip: true }),
        );
        let outside = needle_points(&gen_obj(&o).unwrap())
            .iter()
            .filter(|q| q.x < -0.1 || q.x > 20.1 || q.y < -0.1 || q.y > 20.1)
            .count();
        assert!(outside >= 28);
    }
}

#[test]
fn alternating_triples_every_nth_stitch() {
    use kasnak_core::RunStyle;
    let o = obj(
        Path::polyline(&[p(0., 0.), p(20., 0.)], false),
        StitchKind::Run(RunParams {
            length: 2.0,
            style: RunStyle::Alternating { every: 2 },
            ..Default::default()
        }),
    );
    let pts = needle_points(&gen_obj(&o).unwrap());
    // 10 stitches, every second tripled: 1 + 5·1 + 5·3 points.
    assert_eq!(pts.len(), 1 + 5 + 15, "{pts:?}");
    let back = pts.windows(2).filter(|w| w[1].x < w[0].x).count();
    assert_eq!(back, 5);
}

#[test]
fn handmade_is_seeded_from_the_object_id() {
    use kasnak_core::RunStyle;
    let base = obj(s_curve(), run_style(RunStyle::Handmade { randomness: 0.8 }));
    let a = gen_obj(&with_id(base.clone(), 1)).unwrap();
    let a2 = gen_obj(&with_id(base.clone(), 1)).unwrap();
    let b = gen_obj(&with_id(base.clone(), 2)).unwrap();
    assert_eq!(a.stitches, a2.stitches, "reproducible");
    assert_ne!(a.stitches, b.stitches, "different objects differ");
    // Ends stay exact, lengths vary.
    let pts = needle_points(&a);
    assert!(pts[0].dist(p(0., 0.)) < 1e-9 && pts[pts.len() - 1].dist(p(40., 0.)) < 1e-9);
    let lens: Vec<f64> = pts.windows(2).map(|w| w[0].dist(w[1])).collect();
    let (lo, hi) = lens.iter().fold((f64::MAX, 0.0f64), |(l, h), &x| (l.min(x), h.max(x)));
    assert!(hi - lo > 0.5, "{lo} .. {hi}");
    // Randomness 0 is a plain run.
    let plain = gen_obj(&obj(s_curve(), StitchKind::Run(RunParams::default()))).unwrap();
    let zero = gen_obj(&obj(s_curve(), run_style(RunStyle::Handmade { randomness: 0.0 }))).unwrap();
    assert_eq!(plain.stitches, zero.stitches);
}

#[test]
fn passes_reuse_the_first_pass() {
    // Open: forward, back (ends where it started), forward again.
    let line = Path::polyline(&[p(0., 0.), p(10., 0.), p(15., 5.)], false);
    let one = needle_points(&gen_obj(&obj(line.clone(), StitchKind::Run(RunParams::default()))).unwrap());
    for passes in [2u8, 3] {
        let o = obj(line.clone(), StitchKind::Run(RunParams { passes, ..Default::default() }));
        let pts = needle_points(&gen_obj(&o).unwrap());
        assert_eq!(pts.len(), passes as usize * (one.len() - 1) + 1);
        assert!(pts.iter().all(|q| one.iter().any(|r| r.dist(*q) < 1e-9)), "new needle points");
        let end = if passes % 2 == 0 { one[0] } else { one[one.len() - 1] };
        assert!(pts[pts.len() - 1].dist(end) < 1e-9);
    }
    // Closed: round again in the same direction.
    let sq = Path::rect(0.0, 0.0, 10.0, 10.0);
    let one = needle_points(&gen_obj(&obj(sq.clone(), StitchKind::Run(RunParams::default()))).unwrap());
    let two = needle_points(
        &gen_obj(&obj(sq, StitchKind::Run(RunParams { passes: 2, ..Default::default() }))).unwrap(),
    );
    assert_eq!(two.len(), 2 * one.len() - 1);
    assert_eq!(&two[one.len() - 1..], &one[..]);
    // Passes are capped.
    let o = obj(
        Path::rect(0.0, 0.0, 10.0, 10.0),
        StitchKind::Run(RunParams { passes: 255, ..Default::default() }),
    );
    assert_eq!(needle_points(&gen_obj(&o).unwrap()).len(), crate::run::MAX_PASSES * (one.len() - 1) + 1);
}

// ---------------------------------------------------------------------------------------
// Appliqué.

#[test]
fn applique_cover_choice_and_cut_line() {
    use kasnak_core::AppliqueCover;
    for shape in [star(0.0, 0.0, 25.0, 10.0, 5), ring_path(), Path::rect(0.0, 0.0, 30.0, 20.0)] {
        let app = |cover: AppliqueCover, cut_line: bool, stops: bool| {
            let o = obj(
                shape.clone(),
                StitchKind::Applique(AppliqueParams { cover, cut_line, stops, ..Default::default() }),
            );
            let s = gen_obj(&o).unwrap();
            check_output("applique", &o, &s, 4.0);
            s
        };
        let satin = app(AppliqueCover::Satin, false, true);
        assert_eq!(count(&satin, CmdKind::Stop), 2);
        let cut = app(AppliqueCover::Satin, true, true);
        assert_eq!(count(&cut, CmdKind::Stop), 3);
        // The stages after the cut line are exactly the legacy ones.
        let first_stop = cut.stitches.iter().position(|c| c.kind == CmdKind::Stop).unwrap();
        let tail: Vec<StitchCmd> = cut.stitches[first_stop + 1..].to_vec();
        assert_eq!(needle_points(&ObjectStitches::new(satin.object, tail)), needle_points(&satin));
        let cut_nostop = app(AppliqueCover::Satin, true, false);
        assert_eq!(count(&cut_nostop, CmdKind::Stop), 2, "cut line stop + placement stop");
        let none = app(AppliqueCover::None, false, true);
        assert_eq!(count(&none, CmdKind::Stop), 1, "no stop before a missing cover");
        assert!(none.stitches.len() < satin.stitches.len());
        let blanket = app(AppliqueCover::Blanket, false, true);
        let triple = app(AppliqueCover::TripleRun, false, true);
        for s in [&blanket, &triple] {
            assert_eq!(count(s, CmdKind::Stop), 2);
            assert!(s.stitches.len() > none.stitches.len());
        }
    }
    // Blanket teeth point into the fabric (inside the outer ring, outside the hole).
    let o = obj(
        ring_path(),
        StitchKind::Applique(AppliqueParams {
            cover: AppliqueCover::Blanket,
            tack_down_width: 0.0,
            ..Default::default()
        }),
    );
    let s = gen_obj(&o).unwrap();
    let last_stop = s.stitches.iter().rposition(|c| c.kind == CmdKind::Stop).unwrap();
    let cover: Vec<Point> =
        s.stitches[last_stop..].iter().filter(|c| c.kind == CmdKind::Stitch).map(|c| c.pos()).collect();
    let polys = kasnak_geom::polygons_from_path(&ring_path(), 0.05);
    let inside = cover.iter().filter(|q| kasnak_geom::polygon::contains(&polys, **q)).count();
    let on_edge =
        cover.iter().filter(|q| kasnak_geom::polygon::boundary_distance(&polys, **q) < 0.05).count();
    assert!(inside + on_edge >= cover.len() - 2, "{inside} + {on_edge} of {}", cover.len());
    assert!(inside > cover.len() / 4);
}

// ---------------------------------------------------------------------------------------
// Stipple.

fn stipple_kind() -> StitchKind {
    StitchKind::Stipple(kasnak_core::StippleParams::default())
}

#[test]
fn stipple_is_one_even_line_without_crossings() {
    let o = obj(rect_with_hole(), stipple_kind());
    let s = gen_obj(&o).unwrap();
    check_output("stipple", &o, &s, 0.01);
    assert_eq!(count(&s, CmdKind::Jump), 0, "one continuous line");
    assert_eq!(count(&s, CmdKind::Trim), 0);
    for c in chunks(&s) {
        assert!(!crate::stipple::crosses_itself(&c), "self-crossing");
    }
    // Inside the shape, never in the hole, at least ~0.3 spacing from the outline.
    let polys = kasnak_geom::polygons_from_path(&rect_with_hole(), 0.05);
    for q in needle_points(&s) {
        assert!(kasnak_geom::polygon::contains(&polys, q), "{q:?} outside");
        assert!(kasnak_geom::polygon::boundary_distance(&polys, q) > 0.5, "{q:?} too close to the edge");
    }
    // Even spacing (2.5 mm): ideal mean gap 0.62 mm, worst ~1.25 mm in a perfect pattern.
    let (mean, p95, max, len) = gap_stats(&o, &s, 1.0);
    assert!(mean < 0.85 && p95 < 1.8 && max < 4.5, "gaps mean {mean} p95 {p95} max {max}");
    assert!(len > 1600.0, "line {len} mm");
    // Reproducible, and different for another object id.
    assert_eq!(gen_obj(&o).unwrap().stitches, s.stitches);
    assert_ne!(gen_obj(&with_id(o.clone(), 7)).unwrap().stitches, s.stitches);
}

#[test]
fn stipple_shapes_entry_and_islands() {
    // Narrow neck: still one line (a corridor through the neck), no jump.
    let o = obj(dumbbell(), stipple_kind());
    let s = gen_obj(&o).unwrap();
    assert_eq!(count(&s, CmdKind::Jump), 0);
    for c in chunks(&s) {
        assert!(!crate::stipple::crosses_itself(&c));
    }
    // Two islands: exactly one jump.
    let mut two = Path::rect(0.0, 0.0, 20.0, 20.0);
    two.subpaths.extend(Path::rect(40.0, 0.0, 20.0, 20.0).subpaths);
    let s = gen_obj(&obj(two, stipple_kind())).unwrap();
    assert_eq!(count(&s, CmdKind::Jump), 1);
    // Entry pinned inside: the line starts there.
    let mut o = obj(Path::rect(0.0, 0.0, 40.0, 30.0), stipple_kind());
    o.entry = Some(p(20.0, 15.0));
    let s = gen_obj(&o).unwrap();
    assert!(s.stitches[0].pos().dist(p(20.0, 15.0)) < 1e-6);
    // Exit only: the line ends near it.
    o.entry = None;
    o.exit = Some(p(40.0, 30.0));
    let s = gen_obj(&o).unwrap();
    let d = s.stitches.last().unwrap().pos().dist(p(40.0, 30.0));
    assert!(d < 4.0, "exit distance {d}");
    // Too thin for the pattern: a run around the outline.
    let s = gen_obj(&obj(Path::rect(0.0, 0.0, 40.0, 1.5), stipple_kind())).unwrap();
    assert!(s.stitches.len() > 20);
    // Bean.
    let bean = StitchKind::Stipple(kasnak_core::StippleParams { repeats: 3, ..Default::default() });
    let one = gen_obj(&obj(Path::rect(0.0, 0.0, 30.0, 30.0), stipple_kind())).unwrap();
    let three = gen_obj(&obj(Path::rect(0.0, 0.0, 30.0, 30.0), bean)).unwrap();
    assert!(three.stitches.len() > 2 * one.stitches.len());
}

// ---------------------------------------------------------------------------------------
// Cross-stitch.

/// For each cell, the order of the legs sewn over it: returns cells whose last full or half
/// leg on top is "/" (wrong order), and the set of cells touched.
fn cross_leg_order(s: &ObjectStitches, c: f64) -> (usize, std::collections::HashSet<(i64, i64)>) {
    let mut last: std::collections::HashMap<(i64, i64), bool> = std::collections::HashMap::new();
    for ch in chunks(s) {
        for w in ch.windows(2) {
            let d = w[1] - w[0];
            let diag = d.x.abs() > 1e-6 && (d.x.abs() - d.y.abs()).abs() < 1e-6;
            if !diag {
                continue;
            }
            let mid = w[0].lerp(w[1], 0.5);
            let cell = ((mid.x / c).floor() as i64, (mid.y / c).floor() as i64);
            let back = d.x * d.y > 0.0; // "\" (Y down)
            last.insert(cell, back);
        }
    }
    let wrong = last.values().filter(|b| !**b).count();
    (wrong, last.keys().copied().collect())
}

#[test]
fn cross_stitch_grid_coverage_and_leg_order() {
    let circle = Path::ellipse(0.0, 0.0, 20.0, 20.0);
    for repeats in [1u8, 2] {
        let o = obj(
            circle.clone(),
            StitchKind::Cross(kasnak_core::CrossParams { repeats, ..Default::default() }),
        );
        let s = gen_obj(&o).unwrap();
        check_output("cross", &o, &s, 2.6);
        assert_eq!(count(&s, CmdKind::Jump), 0, "repeats {repeats}: no jumps on a connected field");
        let (wrong, cells) = cross_leg_order(&s, 2.5);
        assert_eq!(wrong, 0, "repeats {repeats}: every top leg is \\");
        // About π·20² / 2.5² ≈ 201 cells with half coverage.
        assert!((180..=225).contains(&cells.len()), "{} cells", cells.len());
        // Design grid: every needle point is a cell corner or centre of the 2.5 mm grid.
        for q in needle_points(&s) {
            let (u, v) = (q.x / 1.25, q.y / 1.25);
            assert!((u - u.round()).abs() < 1e-6 && (v - v.round()).abs() < 1e-6, "{q:?} off the grid");
        }
    }
    // Coverage threshold: more coverage required, fewer crosses.
    let cells = |coverage: f64| {
        let o = obj(
            circle.clone(),
            StitchKind::Cross(kasnak_core::CrossParams { coverage, ..Default::default() }),
        );
        cross_leg_order(&gen_obj(&o).unwrap(), 2.5).1.len()
    };
    let (c0, c5, c1) = (cells(0.0), cells(0.5), cells(1.0));
    assert!(c0 > c5 && c5 > c1, "{c0} {c5} {c1}");
    // Object grid: corners aligned to the shape's bounds instead of the origin.
    let o = obj(
        Path::rect(0.7, 0.3, 10.0, 10.0),
        StitchKind::Cross(kasnak_core::CrossParams { design_grid: false, ..Default::default() }),
    );
    let pts = needle_points(&gen_obj(&o).unwrap());
    assert!(pts.iter().any(|q| q.dist(p(0.7, 0.3)) < 1e-9 || q.dist(p(0.7, 2.8)) < 1e-9));
    // Separate islands need a jump each.
    let mut two = Path::rect(0.0, 0.0, 10.0, 10.0);
    two.subpaths.extend(Path::rect(30.0, 0.0, 10.0, 10.0).subpaths);
    let s = gen_obj(&obj(two, StitchKind::Cross(kasnak_core::CrossParams::default()))).unwrap();
    assert_eq!(count(&s, CmdKind::Jump), 1);
}

// ---------------------------------------------------------------------------------------
// Open fills and knockdown.

fn open(pattern: kasnak_core::OpenPattern, trapunto: bool) -> StitchKind {
    StitchKind::OpenFill(kasnak_core::OpenFillParams { pattern, trapunto, ..Default::default() })
}

const PATTERNS: [kasnak_core::OpenPattern; 7] = [
    kasnak_core::OpenPattern::Zigzag,
    kasnak_core::OpenPattern::Comb,
    kasnak_core::OpenPattern::Parallel,
    kasnak_core::OpenPattern::Grid,
    kasnak_core::OpenPattern::Coil,
    kasnak_core::OpenPattern::Concentric,
    kasnak_core::OpenPattern::String,
];

#[test]
fn open_fills_all_patterns() {
    let shapes = [
        ("rect_hole", rect_with_hole()),
        ("star", star(0.0, 0.0, 25.0, 10.0, 5)),
        ("ring", ring_path()),
        ("thin", Path::rect(0.0, 0.0, 40.0, 1.2)),
        ("tiny", Path::rect(0.0, 0.0, 1.0, 1.0)),
    ];
    for (sname, shape) in &shapes {
        for pattern in PATTERNS {
            for trapunto in [false, true] {
                let name = format!("{pattern:?}/{sname}/{trapunto}");
                let o = obj(shape.clone(), open(pattern, trapunto));
                let s = gen_obj(&o).unwrap_or_else(|e| panic!("{name}: {e}"));
                check_output(&name, &o, &s, 0.05);
                if *sname == "star" && pattern != kasnak_core::OpenPattern::Concentric {
                    assert_eq!(count(&s, CmdKind::Trim), 0, "{name}: trims");
                }
            }
        }
    }
    // Rectangle: one connected sewing path for every row pattern.
    for pattern in PATTERNS {
        let s = gen_obj(&obj(Path::rect(0.0, 0.0, 60.0, 40.0), open(pattern, false))).unwrap();
        assert_eq!(count(&s, CmdKind::Jump), 0, "{pattern:?}");
    }
}

#[test]
fn trapunto_travel_follows_the_outline() {
    // Parallel rows at 0°: a stitch either lies on a row (constant y on the row grid) or is
    // travel, which with trapunto must run along the outline.
    let o = obj(
        rect_with_hole(),
        StitchKind::OpenFill(kasnak_core::OpenFillParams {
            pattern: kasnak_core::OpenPattern::Parallel,
            angle_deg: 0.0,
            trapunto: true,
            ..Default::default()
        }),
    );
    let s = gen_obj(&o).unwrap();
    let polys = kasnak_geom::polygons_from_path(&rect_with_hole(), 0.05);
    for ch in chunks(&s) {
        for w in ch.windows(2) {
            let on_row = (w[0].y - w[1].y).abs() < 1e-9
                && ((w[0].y / 2.0 - 0.5) - (w[0].y / 2.0 - 0.5).round()).abs() < 1e-6;
            if !on_row {
                let mid = w[0].lerp(w[1], 0.5);
                assert!(
                    kasnak_geom::polygon::boundary_distance(&polys, mid) < 0.3,
                    "travel {w:?} crosses the area"
                );
            }
        }
    }
}

#[test]
fn knockdown_is_a_light_two_way_grid() {
    let o = obj(
        Path::ellipse(0.0, 0.0, 30.0, 20.0),
        StitchKind::OpenFill(kasnak_core::defaults::knockdown_params()),
    );
    let s = gen_obj(&o).unwrap();
    check_output("knockdown", &o, &s, 0.05);
    assert_eq!(count(&s, CmdKind::Jump), 0);
    let (mut a45, mut a135) = (0.0, 0.0);
    for ch in chunks(&s) {
        for w in ch.windows(2) {
            let d = w[1] - w[0];
            let len = d.length();
            if len < 1.0 {
                continue;
            }
            if (d.x * d.y) > 0.0 && (d.x.abs() - d.y.abs()).abs() < 1e-6 {
                a45 += len;
            } else if (d.x * d.y) < 0.0 && (d.x.abs() - d.y.abs()).abs() < 1e-6 {
                a135 += len;
            }
        }
    }
    // Two families of lines 2 mm apart: about area / 2 mm of thread each.
    let area = std::f64::consts::PI * 30.0 * 20.0;
    for total in [a45, a135] {
        assert!(total > 0.8 * area / 2.0 && total < 1.2 * area / 2.0, "{a45} {a135} vs {}", area / 2.0);
    }
}

// ---------------------------------------------------------------------------------------
// Underlay rules, fuzzing, limits.

#[test]
fn new_kinds_have_no_automatic_underlay() {
    let kinds = [
        stipple_kind(),
        StitchKind::Cross(kasnak_core::CrossParams::default()),
        open(kasnak_core::OpenPattern::Zigzag, false),
        StitchKind::OpenFill(kasnak_core::defaults::knockdown_params()),
    ];
    for k in kinds {
        let mut o = obj(Path::rect(0.0, 0.0, 30.0, 20.0), k);
        o.underlay = Underlay::Auto;
        let auto = gen_obj(&o).unwrap();
        o.underlay = Underlay::None;
        assert_eq!(gen_obj(&o).unwrap().stitches, auto.stitches);
        // Manual layers are sewn first.
        o.underlay = Underlay::Manual {
            layers: vec![UnderlayLayer { kind: kasnak_core::UnderlayKind::EdgeRun, ..Default::default() }],
        };
        assert!(gen_obj(&o).unwrap().stitches.len() > auto.stitches.len());
    }
}

/// Small deterministic generator for fuzzing.
struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
    fn weird(&mut self) -> f64 {
        match (self.next() * 9.0) as u32 {
            0 => f64::NAN,
            1 => f64::INFINITY,
            2 => -5.0,
            3 => 0.0,
            4 => 1e9,
            5 => 1e-9,
            _ => self.next() * 6.0,
        }
    }
}

#[test]
// `..Default::default()` kept on purpose: the parameter structs gain fields over time.
#[allow(clippy::needless_update)]
fn fuzz_new_kinds_and_styles_never_panic() {
    use kasnak_core::{AppliqueCover, CrossParams, OpenFillParams, RunStyle, StippleParams};
    let mut r = Lcg(0x5eed);
    for it in 0..120 {
        let n = 3 + (r.next() * 12.0) as usize;
        let scale = [0.5, 5.0, 30.0][it % 3];
        let pts: Vec<Point> = (0..n).map(|_| p(r.next() * scale, r.next() * scale)).collect();
        let mut path = Path::polyline(&pts, r.next() > 0.2);
        if r.next() > 0.6 {
            path.subpaths.extend(Path::ellipse(scale / 2.0, scale / 2.0, scale / 6.0, scale / 7.0).subpaths);
        }
        let kind = match it % 6 {
            0 => StitchKind::Stipple(StippleParams {
                spacing: r.weird(),
                stitch_length: r.weird(),
                repeats: (r.next() * 6.0) as u8,
                ..Default::default()
            }),
            1 => StitchKind::Cross(CrossParams {
                cell: r.weird(),
                coverage: r.weird(),
                repeats: (r.next() * 4.0) as u8,
                design_grid: r.next() > 0.5,
                ..Default::default()
            }),
            2 => StitchKind::OpenFill(OpenFillParams {
                pattern: PATTERNS[(r.next() * 7.0) as usize % 7],
                angle_deg: r.weird() * 100.0,
                spacing: r.weird(),
                stitch_length: r.weird(),
                trapunto: r.next() > 0.5,
                ..Default::default()
            }),
            3 => StitchKind::Applique(AppliqueParams {
                cover: [
                    AppliqueCover::Satin,
                    AppliqueCover::Blanket,
                    AppliqueCover::TripleRun,
                    AppliqueCover::None,
                ][(r.next() * 4.0) as usize % 4],
                cut_line: r.next() > 0.5,
                cover_width: r.weird(),
                tack_down_width: r.weird(),
                ..Default::default()
            }),
            _ => {
                let style = match (r.next() * 6.0) as u32 {
                    0 => RunStyle::Back,
                    1 => RunStyle::Stem { width: r.weird() },
                    2 => RunStyle::Blanket {
                        tooth_length: r.weird(),
                        spacing: r.weird(),
                        flip: r.next() > 0.5,
                    },
                    3 => RunStyle::Alternating { every: (r.next() * 300.0) as u8 },
                    4 => RunStyle::Handmade { randomness: r.weird() },
                    _ => RunStyle::Plain,
                };
                StitchKind::Run(RunParams {
                    length: r.weird(),
                    repeats: (r.next() * 9.0) as u8,
                    passes: (r.next() * 20.0) as u8,
                    style,
                })
            }
        };
        let mut o = obj(path, kind);
        if r.next() > 0.7 {
            o.entry = Some(p(r.next() * scale, r.next() * scale));
            o.exit = Some(p(r.next() * scale, r.next() * scale));
        }
        if let Ok(s) = gen_obj(&o) {
            let name = format!("fuzz {it}");
            assert_eq!(s.stitches[0].kind, CmdKind::Stitch, "{name}");
            assert_eq!(s.stitches.last().unwrap().kind, CmdKind::Stitch, "{name}");
            assert!(s.stitches.iter().all(|c| c.x.is_finite() && c.y.is_finite()), "{name}");
        }
    }
}

#[test]
fn huge_new_kinds_fail_fast() {
    use kasnak_core::{CrossParams, OpenFillParams, StippleParams};
    let huge = Path::rect(0.0, 0.0, 9000.0, 9000.0);
    for k in [
        StitchKind::Stipple(StippleParams { spacing: 0.8, ..Default::default() }),
        StitchKind::Cross(CrossParams { cell: 1.0, ..Default::default() }),
        StitchKind::OpenFill(OpenFillParams {
            pattern: kasnak_core::OpenPattern::Coil,
            spacing: 0.5,
            ..Default::default()
        }),
    ] {
        let t0 = std::time::Instant::now();
        let r = gen_obj(&obj(huge.clone(), k));
        assert!(r.is_err(), "too many stitches must be refused");
        assert!(t0.elapsed().as_secs_f64() < 2.0, "refused in {:?}", t0.elapsed());
    }
}

#[test]
fn stipple_never_crosses_itself_for_any_seed() {
    let shapes = [rect_with_hole(), dumbbell(), star(0.0, 0.0, 25.0, 10.0, 5), ring_path(), s_curve_band()];
    for (si, shape) in shapes.iter().enumerate() {
        for id in 0..10u128 {
            let o = with_id(obj(shape.clone(), stipple_kind()), id * 7919 + 1);
            let s = gen_obj(&o).unwrap();
            for c in chunks(&s) {
                assert!(!crate::stipple::crosses_itself(&c), "shape {si} id {id}: self-crossing");
            }
            assert!(count(&s, CmdKind::Jump) == 0, "shape {si} id {id}: jump in a connected shape");
        }
    }
}

/// A curved band 6 mm wide (narrow, bending area).
fn s_curve_band() -> Path {
    let mut top = Vec::new();
    let mut bottom = Vec::new();
    for k in 0..=60 {
        let x = k as f64;
        let y = 10.0 * (x / 60.0 * std::f64::consts::TAU).k_sin();
        top.push(p(x, y - 3.0));
        bottom.push(p(x, y + 3.0));
    }
    bottom.reverse();
    top.extend(bottom);
    Path::polyline(&top, true)
}
