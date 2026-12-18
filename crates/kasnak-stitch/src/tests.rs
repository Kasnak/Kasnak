//! Cross-generator invariant tests: every stitch kind on a set of shapes.

use kasnak_core::fmath::KMath as _;
use super::*;
use kasnak_core::defaults::{builtin_fabrics, builtin_machines};
use kasnak_core::{
    AppliqueParams, ContourParams, FillParams, Path, PathNode, Rect, RunParams, SatinParams, Shape, SubPath,
    Underlay, UnderlayKind, UnderlayLayer,
};
use kasnak_geom::SegmentIndex;

fn p(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

fn machine() -> MachineProfile {
    builtin_machines().remove(0)
}

fn fabric() -> FabricProfile {
    builtin_fabrics().remove(0)
}

fn gen_with(obj: &Object, m: &MachineProfile, f: &FabricProfile) -> Result<ObjectStitches> {
    generate(obj, &GenContext { fabric: f, machine: m })
}

fn gen_obj(obj: &Object) -> Result<ObjectStitches> {
    gen_with(obj, &machine(), &fabric())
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

/// The test shapes: (name, shape, closed area?).
fn shapes() -> Vec<(&'static str, Shape, bool)> {
    let curve = Path {
        subpaths: vec![SubPath {
            nodes: vec![
                PathNode { p: p(0., 0.), h_in: None, h_out: Some(p(10., -15.)), kind: Default::default() },
                PathNode { p: p(30., 0.), h_in: Some(p(20., 15.)), h_out: None, kind: Default::default() },
            ],
            closed: false,
        }],
    };
    vec![
        ("rect", Shape::Path { path: Path::rect(0.0, 0.0, 30.0, 20.0) }, true),
        ("ellipse", Shape::Path { path: Path::ellipse(10.0, 10.0, 12.0, 8.0) }, true),
        ("star", Shape::Path { path: star(0.0, 0.0, 20.0, 8.0, 5) }, true),
        (
            "l_shape",
            Shape::Path {
                path: Path::polyline(
                    &[p(0., 0.), p(25., 0.), p(25., 8.), p(8., 8.), p(8., 30.), p(0., 30.)],
                    true,
                ),
            },
            true,
        ),
        ("ring", Shape::Path { path: ring_path() }, true),
        ("thin_bar", Shape::Path { path: Path::rect(0.0, 0.0, 40.0, 1.2) }, true),
        ("tiny", Shape::Path { path: Path::rect(5.0, 5.0, 1.0, 1.0) }, true),
        (
            "bowtie",
            Shape::Path { path: Path::polyline(&[p(0., 0.), p(20., 15.), p(20., 0.), p(0., 15.)], true) },
            true,
        ),
        ("open_curve", Shape::Path { path: curve }, false),
    ]
}

fn kinds() -> Vec<(&'static str, StitchKind, f64)> {
    // (name, kind, extra margin beyond the shape bounds)
    vec![
        ("run", StitchKind::Run(RunParams::default()), 0.05),
        ("bean", StitchKind::Run(RunParams { length: 2.0, repeats: 3, ..Default::default() }), 0.05),
        ("satin", StitchKind::Satin(SatinParams::default()), 2.0),
        ("fill", StitchKind::Fill(FillParams::default()), 0.5),
        ("fill_0", StitchKind::Fill(FillParams { angle_deg: 0.0, ..Default::default() }), 0.5),
        ("contour", StitchKind::Contour(ContourParams::default()), 0.3),
        (
            "contour_out",
            StitchKind::Contour(ContourParams { spiral: false, inward: false, ..Default::default() }),
            0.3,
        ),
        ("applique", StitchKind::Applique(AppliqueParams::default()), 3.3),
        ("manual", StitchKind::Manual, 0.05),
        ("imported", StitchKind::Imported, 0.05),
    ]
}

fn moves(s: &ObjectStitches) -> Vec<StitchCmd> {
    s.stitches.iter().copied().filter(|c| c.is_move()).collect()
}

/// Lengths of stitch segments (Stitch following a move).
fn stitch_lengths(s: &ObjectStitches) -> Vec<f64> {
    let mut out = Vec::new();
    let mut prev: Option<Point> = None;
    for c in &s.stitches {
        if c.kind == CmdKind::Stitch
            && let Some(q) = prev
        {
            out.push(q.dist(c.pos()));
        }
        if c.is_move() {
            prev = Some(c.pos());
        }
        if c.kind == CmdKind::Jump {
            prev = None; // the stitch after a jump starts a new chunk
        }
    }
    out
}

fn shape_bounds(obj: &Object) -> Rect {
    match &obj.shape {
        Shape::Path { path } => path.bounds(),
        _ => Rect::EMPTY,
    }
}

fn check_invariants(name: &str, obj: &Object, s: &ObjectStitches, margin: f64, m: &MachineProfile) {
    assert!(!s.stitches.is_empty(), "{name}: empty");
    assert_eq!(s.stitches[0].kind, CmdKind::Stitch, "{name}: must start with a stitch");
    assert_eq!(s.stitches.last().unwrap().kind, CmdKind::Stitch, "{name}: must end with a stitch");
    let allowed_stop = matches!(obj.stitch, StitchKind::Applique(_));
    for c in &s.stitches {
        assert!(c.x.is_finite() && c.y.is_finite(), "{name}: NaN");
        match c.kind {
            CmdKind::Stitch | CmdKind::Jump | CmdKind::Trim => {}
            CmdKind::Stop => assert!(allowed_stop, "{name}: stop outside applique"),
            k => panic!("{name}: unexpected command {k:?}"),
        }
    }
    let b = shape_bounds(obj).inflate(margin);
    for c in moves(s) {
        assert!(b.contains(c.pos()), "{name}: {:?} outside {:?}", c.pos(), b);
    }
    let lens = stitch_lengths(s);
    let max = lens.iter().copied().fold(0.0, f64::max);
    assert!(max <= m.max_stitch + 1e-6, "{name}: stitch {max} > max");
    let short = lens.iter().filter(|&&l| l < m.min_stitch - 1e-9 && l > 1e-9).count();
    assert!(
        short as f64 <= 0.01 * lens.len() as f64 + 1.0,
        "{name}: {short} short stitches of {}",
        lens.len()
    );
}

#[test]
fn all_kinds_on_all_shapes() {
    let m = machine();
    let f = fabric();
    for (sname, shape, _closed) in shapes() {
        for (kname, kind, margin) in kinds() {
            let name = format!("{kname}/{sname}");
            let obj = Object::new(shape.clone(), kind.clone(), 0);
            let s = gen_with(&obj, &m, &f).unwrap_or_else(|e| panic!("{name}: {e}"));
            check_invariants(&name, &obj, &s, margin, &m);
        }
    }
}

#[test]
fn all_kinds_with_transform_and_pins() {
    let m = machine();
    let f = fabric();
    for (sname, shape, _) in shapes() {
        for (kname, kind, margin) in kinds() {
            let name = format!("{kname}/{sname}/pinned");
            let mut obj = Object::new(shape.clone(), kind.clone(), 0);
            obj.transform = kasnak_core::Affine::rotate(0.4).then(&kasnak_core::Affine::translate(3.0, -2.0));
            let b = shape_bounds(&obj);
            let tb = Rect::from_points(
                [b.min, b.max, p(b.min.x, b.max.y), p(b.max.x, b.min.y)].map(|q| obj.transform.apply(q)),
            );
            obj.entry = Some(tb.min);
            obj.exit = Some(tb.max);
            let s = gen_with(&obj, &m, &f).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert!(!s.stitches.is_empty());
            for c in &s.stitches {
                assert!(tb.inflate(margin + 0.01).contains(c.pos()), "{name}: {:?} outside {tb:?}", c.pos());
            }
        }
    }
}

#[test]
fn fill_covers_area() {
    for (sname, shape, closed) in shapes() {
        if !closed || sname == "tiny" || sname == "thin_bar" {
            continue;
        }
        for angle in [0.0, 30.0, 45.0, 90.0, 137.0] {
            let obj = Object::new(
                shape.clone(),
                StitchKind::Fill(FillParams { angle_deg: angle, ..Default::default() }),
                0,
            );
            let s = gen_obj(&obj).unwrap();
            assert_coverage(&format!("fill {angle}/{sname}"), &shape, &s, 0.35);
        }
    }
}

#[test]
fn contour_covers_area() {
    for (sname, shape, closed) in shapes() {
        if !closed || sname == "tiny" || sname == "thin_bar" {
            continue;
        }
        let obj = Object::new(shape.clone(), StitchKind::Contour(ContourParams::default()), 0);
        let s = gen_obj(&obj).unwrap();
        assert_coverage(&format!("contour/{sname}"), &shape, &s, 0.45);
    }
}

/// Every point at least 1 mm inside the shape is within `tol` of a stitch segment.
fn assert_coverage(name: &str, shape: &Shape, s: &ObjectStitches, tol: f64) {
    let Shape::Path { path } = shape else { return };
    let polys = kasnak_geom::polygons_from_path(path, 0.02);
    let mut segs = Vec::new();
    let mut prev: Option<Point> = None;
    for c in &s.stitches {
        if c.kind == CmdKind::Stitch {
            if let Some(q) = prev {
                segs.push((q, c.pos()));
            }
            prev = Some(c.pos());
        } else if c.kind == CmdKind::Jump {
            prev = None;
        }
    }
    let idx = SegmentIndex::new(segs);
    let b = kasnak_geom::polygon::bounds(&polys);
    let mut y = b.min.y + 0.25;
    let mut checked = 0;
    while y < b.max.y {
        let mut x = b.min.x + 0.25;
        while x < b.max.x {
            let q = p(x, y);
            if kasnak_geom::polygon::contains(&polys, q)
                && kasnak_geom::polygon::boundary_distance(&polys, q) >= 1.0
            {
                checked += 1;
                let d = idx.nearest(q, 5.0).map_or(f64::INFINITY, |n| n.1);
                assert!(d <= tol, "{name}: {q:?} is {d} mm from the nearest stitch");
            }
            x += 0.5;
        }
        y += 0.5;
    }
    assert!(checked > 10, "{name}: too few samples");
}

#[test]
fn satin_column_alternates_between_rails() {
    let rail_a = Path::polyline(&[p(0., 0.), p(20., 0.), p(30., 10.)], false);
    let rail_b = Path::polyline(&[p(0., 4.), p(18., 4.), p(27., 13.)], false);
    let obj = Object::new(
        Shape::Column { rail_a: rail_a.clone(), rail_b: rail_b.clone(), rungs: vec![] },
        StitchKind::Satin(SatinParams { pull_comp: 0.0, short_stitches: false, ..Default::default() }),
        0,
    );
    let mut obj = obj;
    obj.underlay = Underlay::None;
    let s = gen_obj(&obj).unwrap();
    let a = rail_a.flatten(0.02).remove(0).points;
    let b = rail_b.flatten(0.02).remove(0).points;
    let side = |q: Point| -> i32 {
        let da = kasnak_geom::polyline::dist_point_polyline(q, &a, false);
        let db = kasnak_geom::polyline::dist_point_polyline(q, &b, false);
        if da < 0.05 {
            0
        } else if db < 0.05 {
            1
        } else {
            -1
        }
    };
    let sides: Vec<i32> = s.stitches.iter().map(|c| side(c.pos())).collect();
    assert!(sides.iter().all(|&x| x >= 0), "needle points off the rails");
    let alternations = sides.windows(2).filter(|w| w[0] != w[1]).count();
    assert!(alternations as f64 >= 0.95 * (sides.len() - 1) as f64, "{alternations} of {}", sides.len());
    // Pull compensation widens the column.
    let mut obj2 = obj.clone();
    obj2.stitch =
        StitchKind::Satin(SatinParams { pull_comp: 0.3, short_stitches: false, ..Default::default() });
    let s2 = gen_obj(&obj2).unwrap();
    assert!(s2.bounds().height() > s.bounds().height() + 0.2);
}

#[test]
fn satin_line_width_and_underlay() {
    let path = Path::polyline(&[p(0., 0.), p(30., 0.)], false);
    let mut obj = Object::new(
        Shape::Path { path },
        StitchKind::Satin(SatinParams { width: 4.0, ..Default::default() }),
        0,
    );
    obj.underlay = Underlay::None;
    let plain = gen_obj(&obj).unwrap();
    let h = plain.bounds().height();
    assert!((h - (4.0 + 2.0 * 0.2)).abs() < 0.05, "{h}");
    obj.underlay = Underlay::Auto;
    let with = gen_obj(&obj).unwrap();
    assert!(with.stitch_count() > plain.stitch_count() + 10);
    // Underlay sews first: the first stitches are inside the column (edge run inset 0.35).
    for c in with.stitches.iter().take(5) {
        assert!(c.y.abs() <= 2.0 - 0.3 + 1e-6, "{c:?}");
    }
    obj.underlay = Underlay::Manual {
        layers: vec![
            UnderlayLayer { kind: UnderlayKind::CenterRun, ..Default::default() },
            UnderlayLayer { kind: UnderlayKind::ZigZag, ..Default::default() },
            UnderlayLayer { kind: UnderlayKind::DoubleZigZag, ..Default::default() },
            UnderlayLayer { kind: UnderlayKind::EdgeRun, ..Default::default() },
            UnderlayLayer { kind: UnderlayKind::Tatami, ..Default::default() },
        ],
    };
    let manual = gen_obj(&obj).unwrap();
    assert!(manual.stitch_count() > with.stitch_count());
}

#[test]
fn split_satin_above_split_width() {
    let path = Path::polyline(&[p(0., 0.), p(20., 0.)], false);
    let mut obj = Object::new(
        Shape::Path { path },
        StitchKind::Satin(SatinParams { width: 10.0, ..Default::default() }),
        0,
    );
    obj.underlay = Underlay::None;
    let s = gen_obj(&obj).unwrap();
    let lens = stitch_lengths(&s);
    assert!(lens.iter().all(|&l| l <= 7.0 + 1e-9));
    // Split points are staggered: many distinct y values inside the column.
    let mut ys: Vec<i64> = s.stitches.iter().map(|c| (c.y * 10.0).round() as i64).collect();
    ys.sort();
    ys.dedup();
    assert!(ys.len() >= 4, "{ys:?}");
}

#[test]
fn fabric_adjusts_density_and_comp() {
    let m = machine();
    let shape = Shape::Path { path: Path::rect(0.0, 0.0, 30.0, 20.0) };
    let mut obj = Object::new(shape, StitchKind::Fill(FillParams::default()), 0);
    obj.underlay = Underlay::None;
    let base = gen_with(&obj, &m, &fabric()).unwrap();
    let mut loose = fabric();
    loose.spacing_factor = 2.0;
    loose.pull_comp_add = 0.5;
    let s = gen_with(&obj, &m, &loose).unwrap();
    assert!((s.stitch_count() as f64) < 0.7 * base.stitch_count() as f64);
    assert!(s.bounds().width() > base.bounds().width() + 0.5);
}

#[test]
fn applique_sequence_has_stops() {
    let shape = Shape::Path { path: Path::ellipse(0.0, 0.0, 15.0, 10.0) };
    let obj = Object::new(shape.clone(), StitchKind::Applique(AppliqueParams::default()), 0);
    let s = gen_obj(&obj).unwrap();
    let stops = s.stitches.iter().filter(|c| c.kind == CmdKind::Stop).count();
    assert_eq!(stops, 2);
    let obj =
        Object::new(shape, StitchKind::Applique(AppliqueParams { stops: false, ..Default::default() }), 0);
    let s = gen_obj(&obj).unwrap();
    assert_eq!(s.stitches.iter().filter(|c| c.kind == CmdKind::Stop).count(), 1);
    // Placement line lies on the outline.
    let first_stop = s.stitches.iter().position(|c| c.kind == CmdKind::Stop).unwrap();
    for c in &s.stitches[..first_stop] {
        let r = ((c.x / 15.0).powi(2) + (c.y / 10.0).powi(2)).sqrt();
        assert!((r - 1.0).abs() < 0.05, "{c:?}");
    }
}

#[test]
fn entry_and_exit_are_honoured() {
    let shape = Shape::Path { path: Path::rect(0.0, 0.0, 30.0, 20.0) };
    for kind in [
        StitchKind::Fill(FillParams::default()),
        StitchKind::Run(RunParams::default()),
        StitchKind::Satin(SatinParams::default()),
        StitchKind::Contour(ContourParams::default()),
    ] {
        let mut obj = Object::new(shape.clone(), kind.clone(), 0);
        obj.entry = Some(p(30.0, 20.0));
        let s = gen_obj(&obj).unwrap();
        let e = s.entry().unwrap();
        assert!(e.dist(p(30.0, 20.0)) < 2.5, "{}: entry {e:?}", kind.name());
    }
    let mut obj =
        Object::new(shape.clone(), StitchKind::Fill(FillParams { angle_deg: 0.0, ..Default::default() }), 0);
    obj.entry = Some(p(0.0, 0.0));
    obj.exit = Some(p(30.0, 20.0));
    let s = gen_obj(&obj).unwrap();
    assert!(s.entry().unwrap().dist(p(0.0, 0.0)) < 1.0);
    assert!(s.exit().unwrap().dist(p(30.0, 20.0)) < 2.0, "{:?}", s.exit());
    let path = Path::polyline(&[p(0., 0.), p(30., 0.)], false);
    let mut obj = Object::new(Shape::Path { path }, StitchKind::Run(RunParams::default()), 0);
    obj.exit = Some(p(-1.0, 0.0));
    let s = gen_obj(&obj).unwrap();
    assert!(s.exit().unwrap().dist(p(0.0, 0.0)) < 1e-6);
}

#[test]
fn bean_triples_stitches() {
    let path = Path::polyline(&[p(0., 0.), p(30., 0.)], false);
    let run =
        // Same length as the bean below (the default run length changed with D-48).
        gen_obj(&Object::new(
            Shape::Path { path: path.clone() },
            StitchKind::Run(RunParams { length: 2.5, ..Default::default() }),
            0,
        ))
        .unwrap();
    let bean = gen_obj(&Object::new(
        Shape::Path { path },
        StitchKind::Run(RunParams { repeats: 3, length: 2.5, ..Default::default() }),
        0,
    ))
    .unwrap();
    assert_eq!(bean.stitch_count(), 3 * (run.stitch_count() - 1) + 1);
}

#[test]
fn manual_and_imported_points() {
    let pts = vec![p(0., 0.), p(1., 0.), p(20., 0.), p(20., 0.)];
    let obj = Object::new(Shape::Points { points: pts }, StitchKind::Manual, 0);
    let s = gen_obj(&obj).unwrap();
    // 19 mm move split into 3; duplicate removed.
    assert_eq!(s.stitch_count(), 2 + 3);
    let cmds = vec![
        StitchCmd::stitch(p(0., 0.)),
        StitchCmd::stitch(p(0.1, 0.)),
        StitchCmd::new(5.0, 5.0, CmdKind::Trim),
        StitchCmd::jump(p(10., 10.)),
        StitchCmd::stitch(p(10., 10.)),
        StitchCmd::new(10.0, 10.0, CmdKind::ColorChange),
        StitchCmd::stitch(p(11., 10.)),
    ];
    let mut obj = Object::new(Shape::Stitches { stitches: cmds }, StitchKind::Imported, 0);
    obj.transform = kasnak_core::Affine::translate(1.0, 0.0);
    let s = gen_obj(&obj).unwrap();
    let kinds: Vec<CmdKind> = s.stitches.iter().map(|c| c.kind).collect();
    use CmdKind::*;
    assert_eq!(kinds, vec![Stitch, Stitch, Trim, Jump, Stitch, Stitch]);
    assert_eq!(s.stitches[0].pos(), p(1.0, 0.0));
}

#[test]
fn errors_and_degenerate_inputs() {
    let text = Object::new(Shape::Text(Default::default()), StitchKind::default(), 0);
    assert!(matches!(gen_obj(&text), Err(Error::Unsupported(_))));
    let empty = Object::new(Shape::Path { path: Path::new() }, StitchKind::Fill(Default::default()), 0);
    assert!(matches!(gen_obj(&empty), Err(Error::Invalid(_))));
    let nan = Object::new(
        Shape::Path { path: Path::polyline(&[p(f64::NAN, 0.0), p(1.0, f64::INFINITY)], true) },
        StitchKind::Fill(Default::default()),
        0,
    );
    assert!(gen_obj(&nan).is_err());
    let huge = Object::new(
        Shape::Path { path: Path::rect(0.0, 0.0, 9000.0, 9000.0) },
        StitchKind::Fill(Default::default()),
        0,
    );
    assert!(matches!(gen_obj(&huge), Err(Error::Invalid(_))));
    // Weird parameters never panic and still produce stitches.
    let shape = Shape::Path { path: Path::rect(0.0, 0.0, 10.0, 10.0) };
    let weird = [
        StitchKind::Run(RunParams { length: f64::NAN, repeats: 0, ..Default::default() }),
        StitchKind::Run(RunParams { length: -3.0, repeats: 255, ..Default::default() }),
        StitchKind::Satin(SatinParams {
            spacing: 0.0,
            pull_comp: f64::INFINITY,
            pull_comp_percent: -1.0,
            split_width: 0.0,
            width: f64::NAN,
            centre_line: true,
            angle_deg: Some(f64::NAN),
            short_stitches: true,
            ..Default::default()
        }),
        StitchKind::Fill(FillParams {
            angle_deg: f64::NAN,
            spacing: -1.0,
            stitch_length: 0.0,
            stagger: 0,
            pull_comp: -50.0,
            min_segment: f64::NAN,
            travel_inset: 1e9,
            ..Default::default()
        }),
        StitchKind::Contour(ContourParams { spacing: 1e-9, stitch_length: 1e9, spiral: true, inward: false }),
        StitchKind::Applique(AppliqueParams {
            tack_down_width: -1.0,
            cover_width: 1e9,
            cover_spacing: 0.0,
            stops: true,
            ..Default::default()
        }),
    ];
    for k in weird {
        let obj = Object::new(shape.clone(), k.clone(), 0);
        let s = gen_obj(&obj).unwrap_or_else(|e| panic!("{}: {e}", k.name()));
        assert!(s.stitch_count() > 0);
    }
    // Single point path.
    let one = Object::new(
        Shape::Path { path: Path::polyline(&[p(1.0, 1.0)], false) },
        StitchKind::Satin(Default::default()),
        0,
    );
    assert!(gen_obj(&one).unwrap().stitch_count() >= 1);
    // Collinear "closed" shape.
    let flat = Object::new(
        Shape::Path { path: Path::polyline(&[p(0., 0.), p(5., 0.), p(10., 0.)], true) },
        StitchKind::Fill(Default::default()),
        0,
    );
    assert!(gen_obj(&flat).unwrap().stitch_count() > 0);
}

/// Deterministic pseudo-random generator for property tests.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
}

fn random_polygon(rng: &mut Rng) -> Path {
    let n = 5 + (rng.next() * 25.0) as usize;
    let base = 5.0 + rng.next() * 25.0;
    let pts: Vec<Point> = (0..n)
        .map(|i| {
            let a = i as f64 / n as f64 * std::f64::consts::TAU;
            let r = base * (0.35 + 0.65 * rng.next());
            p(r * a.k_cos(), r * a.k_sin())
        })
        .collect();
    Path::polyline(&pts, true)
}

#[test]
fn random_polygons_all_kinds() {
    let m = machine();
    let f = fabric();
    let mut rng = Rng(0x5eed);
    for i in 0..12 {
        let path = random_polygon(&mut rng);
        let shape = Shape::Path { path };
        for (kname, kind, margin) in kinds() {
            let name = format!("{kname}/random{i}");
            let obj = Object::new(shape.clone(), kind, 0);
            let s = gen_with(&obj, &m, &f).unwrap_or_else(|e| panic!("{name}: {e}"));
            check_invariants(&name, &obj, &s, margin, &m);
        }
        let obj = Object::new(
            shape.clone(),
            StitchKind::Fill(FillParams { angle_deg: rng.next() * 180.0, ..Default::default() }),
            0,
        );
        let s = gen_with(&obj, &m, &f).unwrap();
        assert_coverage(&format!("fill/random{i}"), &shape, &s, 0.35);
    }
}

/// Release-mode timing: `cargo test -p kasnak-stitch --release -- --ignored timing --nocapture`.
#[test]
#[ignore]
fn timing_100mm_fill() {
    let m = machine();
    let f = fabric();
    let obj = Object::new(
        Shape::Path { path: Path::rect(0.0, 0.0, 100.0, 100.0) },
        StitchKind::Fill(FillParams::default()),
        0,
    );
    let _ = gen_with(&obj, &m, &f).unwrap();
    let t = std::time::Instant::now();
    let s = gen_with(&obj, &m, &f).unwrap();
    let el = t.elapsed();
    println!("100x100 fill: {} stitches in {:?}", s.stitch_count(), el);
    let star_obj = Object::new(
        Shape::Path { path: star(0.0, 0.0, 60.0, 25.0, 7) },
        StitchKind::Fill(FillParams::default()),
        0,
    );
    let t = std::time::Instant::now();
    let s2 = gen_with(&star_obj, &m, &f).unwrap();
    println!("star fill: {} stitches in {:?}", s2.stitch_count(), t.elapsed());
    let ring = Object::new(Shape::Path { path: ring_path() }, StitchKind::Satin(SatinParams::default()), 0);
    let t = std::time::Instant::now();
    let s3 = gen_with(&ring, &m, &f).unwrap();
    println!("ring satin: {} stitches in {:?}", s3.stitch_count(), t.elapsed());
    let c = Object::new(
        Shape::Path { path: Path::rect(0.0, 0.0, 100.0, 100.0) },
        StitchKind::Contour(ContourParams::default()),
        0,
    );
    let t = std::time::Instant::now();
    let s4 = gen_with(&c, &m, &f).unwrap();
    println!("100x100 contour: {} stitches in {:?}", s4.stitch_count(), t.elapsed());
    assert!(el.as_millis() < 50, "{el:?}");
    // ~20k-stitch objects must generate in < 50 ms (release).
    for (name, kind) in [
        ("fill", StitchKind::Fill(FillParams::default())),
        ("contour", StitchKind::Contour(ContourParams::default())),
        ("satin", StitchKind::Satin(SatinParams::default())),
    ] {
        let shape = match name {
            "satin" => Shape::Path { path: star(0.0, 0.0, 150.0, 60.0, 5) },
            "contour" => Shape::Path { path: Path::rect(0.0, 0.0, 140.0, 140.0) },
            _ => Shape::Path { path: Path::rect(0.0, 0.0, 150.0, 150.0) },
        };
        let obj = Object::new(shape, kind, 0);
        // Best of three (the machine may be busy with other builds).
        let (mut el, mut s) = (std::time::Duration::MAX, gen_with(&obj, &m, &f).unwrap());
        for _ in 0..3 {
            let t = std::time::Instant::now();
            s = gen_with(&obj, &m, &f).unwrap();
            el = el.min(t.elapsed());
        }
        println!("{name}: {} stitches in {el:?}", s.stitch_count());
        assert!(
            el.as_secs_f64() * 1000.0 < 50.0 * (s.stitch_count() as f64 / 20_000.0).max(1.0),
            "{name}: {el:?}"
        );
    }
    // Fixed-angle satin: a closed shape (scan satin), a long wavy line and a big loop.
    let wave: Vec<Point> =
        (0..=4000).map(|i| p(i as f64 * 0.25, 8.0 * (i as f64 * 0.25 / 12.0).k_sin())).collect();
    let circle: Vec<Point> = (0..720)
        .map(|i| {
            let a = i as f64 / 720.0 * std::f64::consts::TAU;
            p(100.0 * a.k_cos(), 100.0 * a.k_sin())
        })
        .collect();
    for (name, shape, centre_line) in [
        ("satin 30deg star", Shape::Path { path: star(0.0, 0.0, 150.0, 60.0, 5) }, false),
        ("satin 30deg wave", Shape::Path { path: Path::polyline(&wave, false) }, false),
        ("satin 30deg loop", Shape::Path { path: Path::polyline(&circle, true) }, true),
    ] {
        let sp = SatinParams { width: 4.0, angle_deg: Some(30.0), centre_line, ..Default::default() };
        let obj = Object::new(shape, StitchKind::Satin(sp), 0);
        // Best of three (the machine may be busy with other builds).
        let (mut el, mut s) = (std::time::Duration::MAX, gen_with(&obj, &m, &f).unwrap());
        for _ in 0..3 {
            let t = std::time::Instant::now();
            s = gen_with(&obj, &m, &f).unwrap();
            el = el.min(t.elapsed());
        }
        println!("{name}: {} stitches in {el:?}", s.stitch_count());
        assert!(
            el.as_secs_f64() * 1000.0 < 50.0 * (s.stitch_count() as f64 / 20_000.0).max(1.0),
            "{name}: {el:?}"
        );
    }
}

/// Lettering strokes (kasnak-text): open curved paths sewn as satin at exactly `width`.
fn s_curve(r: f64) -> Vec<Point> {
    let mut pts = Vec::new();
    // Upper arc: centre (0, -r), from just right of the centre over the top to (0, 0).
    for i in 0..=80 {
        let a = (-10.0f64).to_radians() - (260.0f64).to_radians() * i as f64 / 80.0;
        pts.push(p(r * a.k_cos(), -r + r * a.k_sin()));
    }
    // Lower arc: centre (0, r), from (0, 0) around the right and bottom to the left.
    for i in 1..=80 {
        let a = (-90.0f64).to_radians() + (260.0f64).to_radians() * i as f64 / 80.0;
        pts.push(p(r * a.k_cos(), r + r * a.k_sin()));
    }
    pts
}

fn near_circle(r: f64, overlap: f64) -> Vec<Point> {
    let n = 120;
    (0..=n)
        .map(|i| {
            let a = (std::f64::consts::TAU + overlap) * i as f64 / n as f64;
            p(r * a.k_cos(), r * a.k_sin())
        })
        .collect()
}

#[test]
fn lettering_strokes_satin_width_and_spacing() {
    let m = machine();
    let f = fabric();
    let spacing = 0.4;
    let strokes: Vec<(&str, Vec<Point>)> =
        vec![("s_curve", s_curve(5.0)), ("small_s", s_curve(2.5)), ("near_circle", near_circle(6.0, 0.4))];
    for (name, pts) in strokes {
        let centre = pts.clone();
        let len = kasnak_geom::polyline::length(&centre);
        for width in [1.0, 2.0, 3.5, 6.0] {
            let r_min = if name == "small_s" { 2.5 } else { 5.0 };
            if width / 2.0 >= r_min {
                continue; // physically impossible column (inner side folds)
            }
            let label = format!("{name} w={width}");
            // Exact geometry: no pull comp, no short stitches, no underlay.
            let mut obj = Object::new(
                Shape::Path { path: Path::polyline(&pts, false) },
                StitchKind::Satin(SatinParams {
                    width,
                    spacing,
                    pull_comp: 0.0,
                    short_stitches: false,
                    // Exact spacing and ends (wave K2 defaults would vary them).
                    auto_spacing: false,
                    push_comp: Some(0.0),
                    ..Default::default()
                }),
                0,
            );
            obj.underlay = Underlay::None;
            let s = gen_with(&obj, &m, &f).unwrap();
            assert!(s.stitches.iter().all(|c| c.kind == CmdKind::Stitch), "{label}: one continuous column");
            let mut proj: Vec<f64> = Vec::new();
            for c in &s.stitches {
                // Anchor the first projection at the stroke start (loop ends overlap).
                let (d, ps) = project_near(c.pos(), &centre, Some(proj.last().copied().unwrap_or(0.0)), 2.0);
                assert!((d - width / 2.0).abs() < 0.03, "{label}: {:?} at {d} from the centre", c.pos());
                proj.push(ps);
            }
            // Advance along the centre line: ~`spacing / 2` per stitch (D-33: needle points on
            // the same rail are `spacing` apart; denser on tight curves, never sparser), and
            // the column spans the whole stroke.
            let step = spacing / 2.0;
            let n = s.stitch_count() as f64;
            assert!(
                n >= 0.95 * len / step && n <= 1.45 * len / step + 2.0,
                "{label}: {n} stitches for {len} mm"
            );
            for w in proj.windows(2) {
                let adv = (w[1] - w[0]).abs();
                assert!(adv <= step * 1.1 + 0.06, "{label}: advance {adv}"); // projection noise on polylines
            }
            assert!(proj[0] < 0.05 && (proj[proj.len() - 1] - len).abs() < 0.05, "{label}: ends");
            // With the defaults (pull comp 0.2, short stitches) the column is wider by the
            // pull comp only, and tight inner curves get short stitches.
            obj.stitch = StitchKind::Satin(SatinParams { width, spacing, ..Default::default() });
            let s = gen_with(&obj, &m, &f).unwrap();
            let max_d = s
                .stitches
                .iter()
                .map(|c| kasnak_geom::polyline::project(c.pos(), &centre, false).unwrap().dist)
                .fold(0.0, f64::max);
            assert!((max_d - (width / 2.0 + 0.2)).abs() < 0.05, "{label}: max half width {max_d}");
            let short = s
                .stitches
                .iter()
                .filter(|c| {
                    let d = kasnak_geom::polyline::project(c.pos(), &centre, false).unwrap().dist;
                    d < width / 2.0 - 0.1
                })
                .count();
            let tight = (r_min - width / 2.0) / (r_min + width / 2.0) < 0.6;
            if tight && width >= 2.0 {
                assert!(short > 10, "{label}: expected short stitches on the inner curves, got {short}");
            }
        }
    }
}

#[test]
fn closing_rule_for_lettering_loops() {
    // Ends within 0.05 mm: closed (sewn as a ring column); farther apart: open stroke.
    let closed = near_circle(6.0, 0.0);
    let mut almost = closed.clone();
    let last = almost.len() - 1;
    almost[last] = p(6.0, 0.04);
    let open = near_circle(6.0, 0.05);
    for (pts, expect_closed) in [(almost, true), (open, false)] {
        let obj = Object::new(
            Shape::Path { path: Path::polyline(&pts, false) },
            StitchKind::Run(RunParams::default()),
            0,
        );
        let Ok(shape::Geo::Lines(lines)) = shape::prepare(&obj) else { panic!() };
        assert_eq!(lines[0].closed, expect_closed);
    }
}

/// Projection onto the part of `centre` within ±`win` mm of arc length `near` (or anywhere).
fn project_near(q: Point, centre: &[Point], near: Option<f64>, win: f64) -> (f64, f64) {
    let mut best = (f64::INFINITY, 0.0);
    let mut acc = 0.0;
    for w in centre.windows(2) {
        let l = w[0].dist(w[1]);
        let (cp, t) = kasnak_geom::polyline::closest_point_on_segment(q, w[0], w[1]);
        let s = acc + t * l;
        if near.is_none_or(|n| (s - n).abs() <= win) {
            let d = cp.dist(q);
            if d < best.0 {
                best = (d, s);
            }
        }
        acc += l;
    }
    best
}

#[test]
fn fuzz_random_shapes_and_params_never_panic() {
    let m = machine();
    let f = fabric();
    let mut rng = Rng(0xF00D);
    for case in 0..150 {
        let nsub = 1 + (rng.next() * 3.0) as usize;
        let mut path = Path::new();
        for _ in 0..nsub {
            let n = (rng.next() * 12.0) as usize;
            let scale = [0.05, 1.0, 10.0, 80.0][(rng.next() * 4.0) as usize];
            let mut pts: Vec<Point> = Vec::new();
            for _ in 0..n {
                let q = if !pts.is_empty() && rng.next() < 0.15 {
                    pts[pts.len() - 1] // duplicate
                } else if pts.len() >= 2 && rng.next() < 0.1 {
                    pts[pts.len() - 1].lerp(pts[pts.len() - 2], -1.0) // collinear spike
                } else {
                    p(rng.next() * scale, rng.next() * scale)
                };
                pts.push(q);
            }
            let mut sp = Path::polyline(&pts, rng.next() < 0.6).subpaths;
            path.subpaths.append(&mut sp);
        }
        let r = |rng: &mut Rng, lo: f64, hi: f64| lo + (hi - lo) * rng.next();
        let kinds = [
            StitchKind::Run(RunParams {
                length: r(&mut rng, -1.0, 9.0),
                repeats: (rng.next() * 6.0) as u8,
                ..Default::default()
            }),
            StitchKind::Satin(SatinParams {
                spacing: r(&mut rng, -0.1, 2.0),
                pull_comp: r(&mut rng, -1.0, 1.0),
                pull_comp_percent: r(&mut rng, -0.5, 0.5),
                short_stitches: rng.next() < 0.5,
                split_width: r(&mut rng, 0.0, 10.0),
                width: r(&mut rng, 0.0, 10.0),
                centre_line: rng.next() < 0.3,
                angle_deg: if rng.next() < 0.4 { Some(r(&mut rng, -400.0, 400.0)) } else { None },
                ..Default::default()
            }),
            StitchKind::Fill(FillParams {
                angle_deg: r(&mut rng, -400.0, 400.0),
                spacing: r(&mut rng, 0.05, 3.0),
                stitch_length: r(&mut rng, 0.0, 9.0),
                stagger: (rng.next() * 7.0) as u8,
                pull_comp: r(&mut rng, -1.0, 1.0),
                min_segment: r(&mut rng, -1.0, 3.0),
                travel_inset: r(&mut rng, -1.0, 3.0),
                ..Default::default()
            }),
            StitchKind::Contour(ContourParams {
                spacing: r(&mut rng, 0.1, 3.0),
                stitch_length: r(&mut rng, 0.0, 9.0),
                spiral: rng.next() < 0.5,
                inward: rng.next() < 0.5,
            }),
            StitchKind::Applique(AppliqueParams {
                tack_down_width: r(&mut rng, -1.0, 4.0),
                cover_width: r(&mut rng, -1.0, 8.0),
                cover_spacing: r(&mut rng, 0.0, 1.0),
                stops: rng.next() < 0.5,
                ..Default::default()
            }),
            StitchKind::Manual,
            StitchKind::Imported,
        ];
        for kind in kinds {
            let mut obj = Object::new(Shape::Path { path: path.clone() }, kind.clone(), 0);
            obj.underlay = match case % 3 {
                0 => Underlay::Auto,
                1 => Underlay::None,
                _ => Underlay::Manual {
                    layers: vec![
                        UnderlayLayer {
                            kind: UnderlayKind::DoubleZigZag,
                            spacing: r(&mut rng, -1.0, 3.0),
                            ..Default::default()
                        },
                        UnderlayLayer {
                            kind: UnderlayKind::Tatami,
                            inset: r(&mut rng, -1.0, 3.0),
                            ..Default::default()
                        },
                    ],
                },
            };
            if rng.next() < 0.3 {
                obj.entry = Some(p(r(&mut rng, -10.0, 90.0), r(&mut rng, -10.0, 90.0)));
                obj.exit = Some(p(r(&mut rng, -10.0, 90.0), r(&mut rng, -10.0, 90.0)));
            }
            match gen_with(&obj, &m, &f) {
                Ok(s) => {
                    assert_eq!(s.stitches[0].kind, CmdKind::Stitch, "case {case} {}", kind.name());
                    assert!(s.stitches.iter().all(|c| c.x.is_finite() && c.y.is_finite()));
                    let lens = stitch_lengths(&s);
                    assert!(lens.iter().all(|&l| l <= m.max_stitch + 1e-6), "case {case} {}", kind.name());
                }
                Err(Error::Invalid(_)) => {}
                Err(e) => panic!("case {case} {}: unexpected error {e}", kind.name()),
            }
        }
    }
}

#[test]
fn closed_centre_line_satin_is_a_seamless_border_loop() {
    let m = machine();
    let f = fabric();
    let spacing = 0.4;
    let shapes: Vec<(&str, Path)> = vec![
        ("circle", Path::polyline(&near_circle(10.0, 0.0)[..120], true)),
        ("ellipse", Path::ellipse(0.0, 0.0, 15.0, 9.0)),
        ("rect", Path::rect(-12.0, -8.0, 24.0, 16.0)),
    ];
    for (name, path) in shapes {
        let ring = path.flatten(0.02).remove(0).points;
        for width in [1.0, 3.0, 5.0] {
            let label = format!("{name} w={width}");
            let mut obj = Object::new(
                Shape::Path { path: path.clone() },
                StitchKind::Satin(SatinParams {
                    width,
                    spacing,
                    pull_comp: 0.0,
                    short_stitches: false,
                    centre_line: true,
                    // Exact spacing (wave K2 auto spacing would vary it with the width).
                    auto_spacing: false,
                    ..Default::default()
                }),
                0,
            );
            obj.underlay = Underlay::None;
            let s = gen_with(&obj, &m, &f).unwrap();
            assert!(s.stitches.iter().all(|c| c.kind == CmdKind::Stitch), "{label}: one continuous loop");
            let pts: Vec<Point> = s.stitches.iter().map(|c| c.pos()).collect();
            // Seamless: ends where it starts, and the start is not sewn twice more.
            assert!(pts[0].dist(pts[pts.len() - 1]) < 1e-6, "{label}: loop not closed");
            let at_start = pts.iter().filter(|q| q.dist(pts[0]) < 0.05).count();
            // The loop starts at the first node; at a sharp first node the corner fan shares
            // the inner mitre point (documented), so only smooth starts are checked.
            let allowed = if name == "rect" { usize::MAX } else { 2 };
            assert!(at_start <= allowed, "{label}: pile-up at the join ({at_start})");
            let corner = name == "rect";
            for q in &pts {
                let d = kasnak_geom::polyline::dist_point_polyline(*q, &ring, true);
                if corner {
                    // Corner diagonals longer than the machine maximum are split (points inside).
                    assert!(d <= width / 2.0 * 2.0 + 1e-6, "{label}: {q:?} at {d}");
                } else {
                    assert!((d - width / 2.0).abs() < 0.03, "{label}: {q:?} at {d}");
                }
            }
            // Even spacing all round, including across the join (D-33: consecutive stitches
            // advance half the spacing).
            let step = spacing / 2.0;
            let ap = kasnak_geom::ArcPolyline::new(&ring, true);
            let len = ap.length();
            let proj: Vec<f64> = pts.iter().map(|q| ap.project(*q).unwrap().s).collect();
            let mut prev = proj[0];
            let mut travelled = 0.0;
            for &s1 in &proj[1..] {
                let mut adv = s1 - prev;
                if adv < -len / 2.0 {
                    adv += len;
                }
                if adv > len / 2.0 {
                    adv -= len;
                }
                if !corner {
                    // Projection onto the flattened ring snaps near vertices: loose bound, gaps
                    // would be ~2x.
                    assert!(adv.abs() <= step * 1.35, "{label}: advance {adv}");
                }
                travelled += adv;
                prev = s1;
            }
            assert!((travelled - len).abs() < 0.5, "{label}: covers {travelled} of {len}");
            let n = (pts.len() - 1) as f64;
            assert!(n >= 0.97 * len / step && n <= 1.35 * len / step, "{label}: {n} stitches for {len} mm");
            // Defaults (pull comp, short stitches, auto underlay) also work and stay closed.
            obj.stitch = StitchKind::Satin(SatinParams { width, centre_line: true, ..Default::default() });
            obj.underlay = Underlay::Auto;
            let s2 = gen_with(&obj, &m, &f).unwrap();
            assert!(s2.stitch_count() > s.stitch_count());
            assert!(
                s2.stitches.iter().all(|c| c.kind == CmdKind::Stitch),
                "{label}: underlay + top in one go"
            );
        }
        // Without the flag the same closed path is filled with auto columns instead.
        let filled = gen_with(
            &Object::new(Shape::Path { path: path.clone() }, StitchKind::Satin(SatinParams::default()), 0),
            &m,
            &f,
        )
        .unwrap();
        let near_centre = filled.stitches.iter().any(|c| c.pos().length() < 3.0);
        assert!(near_centre, "{name}: auto columns should cover the inside");
    }
}

/// Segments sewn after top-fill rows that cross them (visible travel on top):
/// `(count, total length)`. Rows are segments parallel to the fill angle.
fn visible_over_rows(s: &ObjectStitches, angle_deg: f64) -> (usize, f64) {
    let frame = kasnak_geom::Frame::new(angle_deg.to_radians());
    let mut rows: Vec<(Point, Point)> = Vec::new();
    let mut prev: Option<Point> = None;
    let (mut count, mut len) = (0, 0.0);
    for c in &s.stitches {
        let b = frame.to_local(c.pos());
        if c.kind == CmdKind::Stitch
            && let Some(a) = prev
        {
            if (a.y - b.y).abs() < 1e-6 {
                rows.push((a, b));
            } else if a.dist(b) > 0.3 {
                // The part of the segment between its first and last crossing of sewn rows
                // lies on top of them.
                let ts: Vec<f64> = rows
                    .iter()
                    .filter_map(|(r0, r1)| {
                        kasnak_geom::polyline::segment_intersection(a, b, *r0, *r1)
                            .filter(|&(t, u)| t > 0.02 && t < 0.98 && u > 0.02 && u < 0.98)
                            .map(|(t, _)| t)
                    })
                    .collect();
                if !ts.is_empty() {
                    let lo = ts.iter().copied().fold(f64::INFINITY, f64::min);
                    let hi = ts.iter().copied().fold(f64::NEG_INFINITY, f64::max);
                    count += 1;
                    len += (hi - lo) * a.dist(b);
                }
            }
        }
        if c.is_move() {
            prev = Some(b);
        }
    }
    (count, len)
}

fn holes_shapes() -> Vec<(&'static str, Path)> {
    let mut ring = Path::ellipse(-30.29, -2.94, 14.706, 14.706);
    ring.subpaths.extend(Path::ellipse(-30.29, -2.94, 8.824, 8.824).subpaths);
    let mut o = Path::rect(60.0, 5.0, 35.0, 50.0);
    o.subpaths.extend(Path::rect(70.0, 15.0, 15.0, 30.0).subpaths);
    let mut two = Path::rect(0.0, 0.0, 40.0, 20.0);
    two.subpaths.extend(Path::ellipse(10.0, 10.0, 5.0, 5.0).subpaths);
    two.subpaths.extend(Path::ellipse(30.0, 10.0, 5.0, 5.0).subpaths);
    vec![("logo_ring", ring), ("letter_o", o), ("two_holes", two), ("star", star(0.0, 0.0, 20.0, 8.0, 5))]
}

#[test]
#[ignore]
fn fill_quality_report() {
    for (name, path) in holes_shapes() {
        for angle in [0.0, 45.0, -45.0, 90.0] {
            let mut obj = Object::new(
                Shape::Path { path: path.clone() },
                StitchKind::Fill(FillParams { angle_deg: angle, ..Default::default() }),
                0,
            );
            let s = gen_obj(&obj).unwrap();
            let trims = s.stitches.iter().filter(|c| c.kind == CmdKind::Trim).count();
            obj.underlay = Underlay::None;
            let top = gen_obj(&obj).unwrap();
            let top_trims = top.stitches.iter().filter(|c| c.kind == CmdKind::Trim).count();
            let (vc, vl) = visible_over_rows(&top, angle);
            println!(
                "{name} {angle}: {} st, {trims} trims ({top_trims} in the top), visible travel {vc} segs {vl:.1} mm",
                s.stitch_count()
            );
        }
    }
}

#[test]
fn fill_travel_never_visible_on_top() {
    // PLAN §6.4: no travel on top of sewn rows (trim instead), and the underlay (hidden
    // under the top) never needs extra trims.
    for (name, path) in holes_shapes() {
        for angle in [0.0, 30.0, 45.0, -45.0, 90.0, 120.0] {
            let mut obj = Object::new(
                Shape::Path { path: path.clone() },
                StitchKind::Fill(FillParams { angle_deg: angle, ..Default::default() }),
                0,
            );
            let with = gen_obj(&obj).unwrap();
            obj.underlay = Underlay::None;
            let top = gen_obj(&obj).unwrap();
            let (vc, vl) = visible_over_rows(&top, angle);
            assert!(vl <= 1.0, "{name} {angle}: {vc} visible travel segments, {vl:.1} mm");
            let trims = |s: &ObjectStitches| s.stitches.iter().filter(|c| c.kind == CmdKind::Trim).count();
            assert!(trims(&with) <= trims(&top), "{name} {angle}: underlay added trims");
            assert!(trims(&top) <= 3, "{name} {angle}: {} trims", trims(&top));
        }
    }
}

fn qa_input(name: &str) -> Option<kasnak_core::Design> {
    let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/qa").join(name);
    let s = std::fs::read_to_string(p).ok()?;
    serde_json::from_str(&s).ok()
}

/// Deterministic "freehand scribble": a closed path through `n` random points in a disc,
/// crossing itself roughly n²/16 times.
fn scribble(n: usize, seed: u64) -> Path {
    let mut rng = Rng(seed);
    let pts: Vec<Point> = (0..n)
        .map(|_| {
            let a = rng.next() * std::f64::consts::TAU;
            let r = 50.0 * rng.next().sqrt();
            p(r * a.k_cos(), r * a.k_sin())
        })
        .collect();
    Path::polyline(&pts, true)
}

fn scribble_kinds() -> Vec<StitchKind> {
    vec![
        StitchKind::Run(RunParams::default()),
        StitchKind::Satin(SatinParams::default()),
        StitchKind::Satin(SatinParams { centre_line: true, ..Default::default() }),
        StitchKind::Fill(FillParams::default()),
        StitchKind::Contour(ContourParams::default()),
        StitchKind::Contour(ContourParams { spiral: false, ..Default::default() }),
        StitchKind::Applique(AppliqueParams::default()),
    ]
}

/// Generate with a wall-clock guard; returns the elapsed time.
fn timed_generate(obj: &Object) -> std::time::Duration {
    let t = std::time::Instant::now();
    match gen_obj(obj) {
        Ok(s) => assert!(s.stitch_count() > 0),
        Err(Error::Invalid(_)) => {}
        Err(e) => panic!("unexpected error {e}"),
    }
    t.elapsed()
}

#[test]
fn self_intersecting_scribbles_stay_fast_debug() {
    // Debug-mode guard (smaller inputs, generous budget): no super-linear blow-up.
    for (n, budget_ms) in [(120, 4000u128), (250, 8000)] {
        let path = scribble(n, 99 + n as u64);
        for kind in scribble_kinds() {
            let obj = Object::new(Shape::Path { path: path.clone() }, kind.clone(), 0);
            let el = timed_generate(&obj);
            assert!(el.as_millis() < budget_ms, "{} on a {n}-vertex scribble took {el:?}", kind.name());
        }
    }
}

/// Release guard: `cargo test -p kasnak-stitch --release -- --ignored scribble --nocapture`.
#[test]
#[ignore]
fn self_intersecting_scribbles_stay_fast_release() {
    let mut inputs: Vec<(String, Object)> = Vec::new();
    for n in [200, 400, 800, 1200, 1600, 2000, 3000, 5000] {
        for kind in scribble_kinds() {
            inputs.push((
                format!("{n}-vertex scribble, {}", kind.name()),
                Object::new(Shape::Path { path: scribble(n, 7 + n as u64) }, kind, 0),
            ));
        }
    }
    for name in [
        "inputs/satin_selfintersect_200.kas",
        "inputs/satin_selfintersect_400.kas",
        "inputs/fill_selfintersect_1000.kas",
        "inputs/contour_selfintersect_3000.kas",
    ] {
        if let Some(d) = qa_input(name) {
            for kind in scribble_kinds() {
                let mut obj = d.objects[0].clone();
                obj.stitch = kind.clone();
                inputs.push((format!("{name}, {}", kind.name()), obj));
            }
        }
    }
    let mut worst = std::time::Duration::ZERO;
    for (label, obj) in &inputs {
        let el = timed_generate(obj);
        worst = worst.max(el);
        println!("{label}: {el:?}");
        assert!(el.as_millis() < 1000, "{label} took {el:?}");
    }
    println!("worst: {worst:?}");
}

fn concave_shapes() -> Vec<(&'static str, Path)> {
    let mut comb = vec![p(0., 0.), p(60., 0.), p(60., 8.)];
    for t in (0..6).rev() {
        let x = 4.0 + t as f64 * 10.0;
        comb.extend([p(x + 4.0, 8.0), p(x + 4.0, 30.0), p(x, 30.0), p(x, 8.0)]);
    }
    comb.push(p(0., 8.));
    let mut band = Vec::new();
    for i in 0..=8 {
        band.push(p(i as f64 * 8.0, if i % 2 == 0 { 0.0 } else { 12.0 }));
    }
    for i in (0..=8).rev() {
        band.push(p(i as f64 * 8.0, if i % 2 == 0 { 6.0 } else { 18.0 }));
    }
    vec![
        (
            "L",
            Path::polyline(
                &[p(-12., -15.), p(13., -15.), p(13., -7.), p(-4., -7.), p(-4., 15.), p(-12., 15.)],
                true,
            ),
        ),
        ("comb", Path::polyline(&comb, true)),
        (
            "U",
            Path::polyline(
                &[
                    p(0., 0.),
                    p(30., 0.),
                    p(30., 30.),
                    p(22., 30.),
                    p(22., 8.),
                    p(8., 8.),
                    p(8., 30.),
                    p(0., 30.),
                ],
                true,
            ),
        ),
        ("zigzag_band", Path::polyline(&band, true)),
    ]
}

/// Largest distance outside the shape of any needle drop.
fn max_outside(s: &ObjectStitches, path: &Path) -> f64 {
    let polys = kasnak_geom::polygons_from_path(path, 0.02);
    s.stitches
        .iter()
        .filter(|c| c.kind == CmdKind::Stitch)
        .map(|c| {
            let q = c.pos();
            if kasnak_geom::polygon::contains(&polys, q) {
                0.0
            } else {
                kasnak_geom::polygon::boundary_distance(&polys, q)
            }
        })
        .fold(0.0, f64::max)
}

#[test]
fn fill_with_underlay_stays_inside_concave_shapes() {
    let mut shapes = concave_shapes();
    if let Some(d) = qa_input("inputs/fill_L_underlay_outside.kas")
        && let Shape::Path { path } = &d.objects[0].shape
    {
        shapes.push(("qa_L", path.clone()));
    }
    if let Some(d) = qa_input("designs/fill_comb.kas")
        && let Shape::Path { path } = &d.objects[0].shape
    {
        shapes.push(("qa_comb", path.clone()));
    }
    let knit = builtin_fabrics().into_iter().find(|f| f.id == "knit").unwrap();
    for (name, path) in shapes {
        for angle in [0.0, 30.0, 45.0, 90.0, 135.0] {
            for fabric in [fabric(), knit.clone()] {
                let obj = Object::new(
                    Shape::Path { path: path.clone() },
                    StitchKind::Fill(FillParams { angle_deg: angle, ..Default::default() }),
                    0,
                );
                let s = gen_with(&obj, &machine(), &fabric).unwrap();
                let out = max_outside(&s, &path);
                let tol = 0.3 + fabric.pull_comp_add;
                assert!(out <= tol, "{name} {angle}° {}: needle drop {out:.2} mm outside", fabric.id);
            }
        }
    }
}

/// Radii of the rings of a contour fill around the origin (clusters of needle radii).
fn ring_radii(s: &ObjectStitches) -> Vec<f64> {
    let mut r: Vec<f64> =
        s.stitches.iter().filter(|c| c.kind == CmdKind::Stitch).map(|c| c.pos().length()).collect();
    r.sort_by(f64::total_cmp);
    let mut clusters: Vec<Vec<f64>> = Vec::new();
    for x in r {
        match clusters.last_mut() {
            // Exact positions: rings (D-33: 0.2 mm, half levels 0.1 mm apart) separate cleanly.
            Some(c) if x - c[c.len() - 1] < 0.05 => c.push(x),
            _ => clusters.push(vec![x]),
        }
    }
    clusters.into_iter().filter(|c| c.len() >= 15).map(|c| c[c.len() / 2]).collect()
}

#[test]
fn concentric_contour_has_no_gap_where_rings_meet() {
    let circle = |r: f64| -> Vec<Point> {
        (0..180)
            .map(|i| {
                let a = i as f64 / 180.0 * std::f64::consts::TAU;
                p(r * a.k_cos(), r * a.k_sin())
            })
            .collect()
    };
    let mut objs: Vec<(String, Object)> = Vec::new();
    for (outer, hole) in [(20.0, 8.0), (20.0, 8.1), (20.0, 8.2), (20.0, 8.3), (15.0, 6.5)] {
        let mut path = Path::polyline(&circle(outer), true);
        path.subpaths.extend(Path::polyline(&circle(hole), true).subpaths);
        let mut obj = Object::new(
            Shape::Path { path },
            StitchKind::Contour(ContourParams { spiral: false, ..Default::default() }),
            0,
        );
        obj.underlay = Underlay::None;
        objs.push((format!("ring {outer}/{hole}"), obj));
    }
    if let Some(d) = qa_input("inputs/contour_ring_gap.kas") {
        let mut obj = d.objects[0].clone();
        obj.underlay = Underlay::None;
        objs.push(("qa ring".into(), obj));
    }
    for (name, obj) in objs {
        let s = gen_obj(&obj).unwrap();
        let rr = ring_radii(&s);
        let gap = rr.windows(2).map(|w| w[1] - w[0]).fold(0.0, f64::max);
        println!("{name}: largest ring gap {gap:.2} mm");
        // D-33: adjacent rings are 0.2 mm apart by default.
        assert!(gap <= 0.35, "{name}: largest gap {gap:.2} mm ({rr:?})");
    }
}

#[test]
fn auto_satin_never_stitches_along_arms() {
    let e = Path::polyline(
        &[
            p(0., 0.),
            p(14., 0.),
            p(14., 3.),
            p(3., 3.),
            p(3., 8.5),
            p(11., 8.5),
            p(11., 11.5),
            p(3., 11.5),
            p(3., 17.),
            p(14., 17.),
            p(14., 20.),
            p(0., 20.),
        ],
        true,
    );
    let t = Path::polyline(
        &[p(0., 0.), p(20., 0.), p(20., 3.), p(11.5, 3.), p(11.5, 22.), p(8.5, 22.), p(8.5, 3.), p(0., 3.)],
        true,
    );
    let mut shapes: Vec<(String, Path)> = vec![("E".into(), e), ("T".into(), t)];
    if let Some(d) = qa_input("designs/auto_satin_letters_AE.kas") {
        for (i, o) in d.objects.iter().enumerate() {
            if let Shape::Path { path } = &o.shape {
                shapes.push((format!("qa{i}"), path.clone()));
            }
        }
    }
    for (name, path) in shapes {
        let obj =
            Object::new(Shape::Path { path: path.clone() }, StitchKind::Satin(SatinParams::default()), 0);
        let s = gen_obj(&obj).unwrap();
        let polys = kasnak_geom::polygons_from_path(&path, 0.02);
        let idx = SegmentIndex::from_polygons(&polys);
        let mut prev: Option<Point> = None;
        let mut bad = 0;
        for c in &s.stitches {
            if c.kind == CmdKind::Stitch
                && let Some(a) = prev
            {
                let b = c.pos();
                let len = a.dist(b);
                if len > 4.0 {
                    let mid = a.lerp(b, 0.5);
                    let n = (b - a).normalized().perp();
                    let up = idx.ray_hit(mid, n, 1e-9, 100.0).map_or(100.0, |h| h.0);
                    let down = idx.ray_hit(mid, -n, 1e-9, 100.0).map_or(100.0, |h| h.0);
                    if len > 2.0 * (up + down) {
                        bad += 1;
                    }
                }
            }
            if c.is_move() {
                prev = Some(c.pos());
            }
            if c.kind == CmdKind::Jump {
                prev = None;
            }
        }
        assert_eq!(bad, 0, "{name}: {bad} stitches run along an arm");
    }
}

/// Stitch segments of a result (jumps break the chain).
fn segments(s: &ObjectStitches) -> Vec<(Point, Point)> {
    let mut out = Vec::new();
    let mut prev: Option<Point> = None;
    for c in &s.stitches {
        if c.kind == CmdKind::Stitch
            && let Some(a) = prev
        {
            out.push((a, c.pos()));
        }
        if c.is_move() {
            prev = Some(c.pos());
        }
        if c.kind == CmdKind::Jump {
            prev = None;
        }
    }
    out
}

/// Angle (degrees, 0..90) between the line along `d` and the direction `deg`.
fn line_angle_diff(d: Point, deg: f64) -> f64 {
    let x = (d.y.k_atan2(d.x).to_degrees() - deg).rem_euclid(180.0);
    x.min(180.0 - x)
}

/// A fixed-angle satin case: the region it must cover and, for columns, the centre line
/// (local column direction for the skew limit).
struct FixedCase {
    name: String,
    shape: Shape,
    centre_line: bool,
    region: Vec<kasnak_geom::Polygon>,
    centre: Option<(Vec<Point>, bool)>,
}

fn fixed_cases() -> Vec<FixedCase> {
    let width = 3.0;
    let circle = |r: f64, n: usize| -> Vec<Point> {
        (0..n)
            .map(|i| {
                let a = i as f64 / n as f64 * std::f64::consts::TAU;
                p(r * a.k_cos(), r * a.k_sin())
            })
            .collect()
    };
    let band = |c: &[Point]| -> Vec<kasnak_geom::Polygon> {
        let mut ring = kasnak_geom::offset_polyline(c, width / 2.0, 2.0);
        let mut other = kasnak_geom::offset_polyline(c, -width / 2.0, 2.0);
        other.reverse();
        ring.extend(other);
        kasnak_geom::polygons_from_rings(&[ring])
    };
    let mut cases = Vec::new();
    // Closed shapes: fixed-angle scan satin.
    let disc = Path::polyline(&circle(10.0, 120), true);
    cases.push(FixedCase {
        name: "circle".into(),
        region: kasnak_geom::polygons_from_path(&disc, 0.02),
        shape: Shape::Path { path: disc },
        centre_line: false,
        centre: None,
    });
    let ring = ring_path();
    cases.push(FixedCase {
        name: "ring".into(),
        region: kasnak_geom::polygons_from_path(&ring, 0.02),
        shape: Shape::Path { path: ring },
        centre_line: false,
        centre: None,
    });
    // An S-curve satin line.
    let s = s_curve(5.0);
    cases.push(FixedCase {
        name: "s_curve".into(),
        region: band(&s),
        shape: Shape::Path { path: Path::polyline(&s, false) },
        centre_line: false,
        centre: Some((s, false)),
    });
    // A rect border loop (centre line).
    let rect = vec![p(-12., -8.), p(12., -8.), p(12., 8.), p(-12., 8.)];
    let h = width / 2.0;
    let outer = vec![p(-12. - h, -8. - h), p(12. + h, -8. - h), p(12. + h, 8. + h), p(-12. - h, 8. + h)];
    let inner = vec![p(-12. + h, -8. + h), p(12. - h, -8. + h), p(12. - h, 8. - h), p(-12. + h, 8. - h)];
    cases.push(FixedCase {
        name: "rect_loop".into(),
        shape: Shape::Path { path: Path::polyline(&rect, true) },
        centre_line: true,
        region: kasnak_geom::polygons_from_rings(&[outer, inner]),
        centre: Some((rect, true)),
    });
    // A gently curved two-rail column.
    let rail = |dy: f64| -> Vec<Point> {
        (0..=40)
            .map(|i| {
                let x = i as f64;
                p(x, dy + 3.0 * (x / 40.0 * std::f64::consts::PI).k_sin())
            })
            .collect()
    };
    let (ra, rb) = (rail(-2.0), rail(2.0));
    let mut ring = ra.clone();
    ring.extend(rb.iter().rev().copied());
    cases.push(FixedCase {
        name: "column".into(),
        shape: Shape::Column {
            rail_a: Path::polyline(&ra, false),
            rail_b: Path::polyline(&rb, false),
            rungs: vec![],
        },
        centre_line: false,
        region: kasnak_geom::polygons_from_rings(&[ring]),
        centre: Some((rail(0.0), false)),
    });
    cases
}

/// Direction (degrees) of the centre line where the stitch `p`-`q` crosses it (nearest to
/// the stitch middle; else at the point nearest to the middle), and whether that point is
/// within `zone` mm of a sharp vertex (or `2 zone` of an open end).
fn centre_dir(p: Point, q: Point, centre: &[Point], closed: bool, zone: f64) -> (f64, bool) {
    let n = centre.len();
    let segs = if closed { n } else { n - 1 };
    let mid = p.lerp(q, 0.5);
    let sharp = |k: usize| {
        (closed || (k > 0 && k + 1 < n))
            && kasnak_geom::polyline::turn_angle(centre[(k + n - 1) % n], centre[k], centre[(k + 1) % n])
                > 30f64.to_radians()
    };
    let mut best = (f64::INFINITY, 0.0, false);
    for crossing_only in [true, false] {
        for i in 0..segs {
            let j = (i + 1) % n;
            let (a, b) = (centre[i], centre[j]);
            let c = if crossing_only {
                match kasnak_geom::polyline::segment_intersection(p, q, a, b) {
                    Some((t, _)) => p.lerp(q, t),
                    None => continue,
                }
            } else {
                kasnak_geom::polyline::closest_point_on_segment(mid, a, b).0
            };
            let d = c.dist(mid);
            if d < best.0 {
                let dir = b - a;
                // Open ends: the fixed-angle lines are cut by the column end there.
                let end =
                    !closed && (mid.dist(centre[0]) < 2.0 * zone || mid.dist(centre[n - 1]) < 2.0 * zone);
                let corner = end || (sharp(i) && c.dist(a) < zone) || (sharp(j) && c.dist(b) < zone);
                best = (d, dir.y.k_atan2(dir.x).to_degrees(), corner);
            }
        }
        if best.0.is_finite() {
            break;
        }
    }
    (best.1, best.2)
}

#[test]
fn fixed_angle_satin_keeps_its_angle_covers_and_stays_inside() {
    let m = machine();
    let f = fabric();
    let spacing = 0.4;
    let tol_out = 0.05 + f.pull_comp_add.max(0.0);
    let lim = satin::FIXED_MIN_ANGLE_DEG;
    for case in fixed_cases() {
        let idx_region = SegmentIndex::from_polygons(&case.region);
        let bounds = kasnak_geom::polygon::bounds(&case.region);
        for angle in [0.0, 30.0, 45.0, 90.0, 135.0, -60.0] {
            let label = format!("{} {angle} deg", case.name);
            let mut obj = Object::new(
                case.shape.clone(),
                StitchKind::Satin(SatinParams {
                    width: 3.0,
                    spacing,
                    pull_comp: 0.0,
                    centre_line: case.centre_line,
                    angle_deg: Some(angle),
                    ..Default::default()
                }),
                0,
            );
            obj.underlay = Underlay::None;
            let s = gen_with(&obj, &m, &f).unwrap();
            assert!(s.stitch_count() > 20, "{label}: too few stitches");
            assert!(s.stitches.iter().all(|c| c.pos().is_finite()), "{label}: NaN");
            // No needle outside the shape.
            for c in s.stitches.iter().filter(|c| c.kind == CmdKind::Stitch) {
                let q = c.pos();
                let out = if kasnak_geom::polygon::contains(&case.region, q) {
                    0.0
                } else {
                    kasnak_geom::polygon::boundary_distance(&case.region, q)
                };
                assert!(out <= tol_out, "{label}: needle {q:?} {out:.3} mm outside");
            }
            // Directions: the fixed angle (within the zig-zag slant), or - where the column
            // runs within 20 deg of it - at least 20 deg to the column.
            let segs = segments(&s);
            // Split satin cuts long stitches into collinear pieces: judge whole stitches.
            let mut whole: Vec<(Point, Point)> = Vec::new();
            for &(a, b) in &segs {
                match whole.last_mut() {
                    Some(w)
                        if w.1 == a && {
                            let (d0, d1) = (w.1 - w.0, b - a);
                            d0.dot(d1) > 0.0 && d0.cross(d1).abs() <= 1e-6 * d0.length() * d1.length()
                        } =>
                    {
                        w.1 = b
                    }
                    _ => whole.push((a, b)),
                }
            }
            let (mut exact, mut skewed, mut travel) = (0usize, 0usize, 0usize);
            // (Areas: pieces, so travel runs are not merged into boundary-to-boundary lines.)
            for &(a, b) in if case.centre.is_some() { &whole } else { &segs } {
                let len = a.dist(b);
                if len < 1.0 {
                    continue;
                }
                let dev = line_angle_diff(b - a, angle);
                // Zig-zag slant: consecutive stitches advance spacing / 2 (D-33).
                let slant = (1.05 * spacing / 2.0 / len).k_atan().to_degrees();
                if dev <= slant + 1.0 {
                    exact += 1;
                    continue;
                }
                let Some((centre, closed)) = &case.centre else {
                    // Areas: only travel between scan cells (from or to inside points) differs.
                    let inside = |q: Point| idx_region.nearest(q, 0.1).is_none();
                    assert!(inside(a) || inside(b), "{label}: stitch {a:?}-{b:?} {dev:.1} deg off the angle");
                    travel += 1;
                    continue;
                };
                let (dir, corner) = centre_dir(a, b, centre, *closed, 3.0);
                if corner {
                    continue; // corner fans
                }
                let to_col = line_angle_diff(b - a, dir);
                assert!(
                    to_col >= lim - 5.0,
                    "{label}: stitch {a:?}-{b:?} {dev:.1} deg off the angle, {to_col:.1} deg to the column"
                );
                skewed += 1;
            }
            assert!(exact > 0, "{label}: no stitch at the angle");
            assert!(travel * 10 <= exact, "{label}: {travel} travel stitches for {exact} satin stitches");
            if case.centre.is_none() {
                assert_eq!(skewed, 0, "{label}");
            }
            // Coverage: every point at least 0.25 mm inside is within 1.5 spacings of a stitch
            // (scan cells meet with the half-slanted first / last satin stitch).
            let idx = SegmentIndex::new(segs.clone());
            let mut missed = Vec::new();
            let step = 0.5;
            let mut y = bounds.min.y;
            while y <= bounds.max.y {
                let mut x = bounds.min.x;
                while x <= bounds.max.x {
                    let q = p(x, y);
                    if kasnak_geom::polygon::contains(&case.region, q)
                        && kasnak_geom::polygon::boundary_distance(&case.region, q) > 0.25
                        && idx.nearest(q, 1.5 * spacing).is_none()
                    {
                        missed.push(q);
                    }
                    x += step;
                }
                y += step;
            }
            assert!(
                missed.is_empty(),
                "{label}: {} uncovered points, e.g. {:?}",
                missed.len(),
                &missed[..missed.len().min(5)]
            );
        }
    }
}

#[test]
fn fixed_angle_none_and_nan_keep_automatic_satin() {
    let m = machine();
    let f = fabric();
    for case in fixed_cases() {
        let base = SatinParams { centre_line: case.centre_line, ..Default::default() };
        let gen_p = |sp: SatinParams| {
            gen_with(&Object::new(case.shape.clone(), StitchKind::Satin(sp), 0), &m, &f).unwrap()
        };
        let auto = gen_p(base.clone());
        let nan = gen_p(SatinParams { angle_deg: Some(f64::NAN), ..base.clone() });
        let inf = gen_p(SatinParams { angle_deg: Some(f64::INFINITY), ..base.clone() });
        assert_eq!(auto.stitches, nan.stitches, "{}: NaN angle = automatic", case.name);
        assert_eq!(auto.stitches, inf.stitches, "{}: infinite angle = automatic", case.name);
        let fixed = gen_p(SatinParams { angle_deg: Some(45.0), ..base });
        assert_ne!(auto.stitches, fixed.stitches, "{}: a fixed angle changes the stitches", case.name);
    }
}

/// D-33 density report: thread per area on a 50x50 mm square.
#[test]
#[ignore]
fn density_report() {
    let m = machine();
    let f = fabric();
    let sq = Shape::Path { path: Path::rect(0.0, 0.0, 50.0, 50.0) };
    let thread = |s: &ObjectStitches| -> f64 {
        let mut len = 0.0;
        let mut prev: Option<Point> = None;
        for c in &s.stitches {
            if c.kind == CmdKind::Stitch
                && let Some(q) = prev
            {
                len += q.dist(c.pos());
            }
            if c.is_move() {
                prev = Some(c.pos());
            }
        }
        len
    };
    for (name, kind) in [
        ("fill", StitchKind::Fill(FillParams::default())),
        ("satin", StitchKind::Satin(SatinParams::default())),
        ("satin 45deg", StitchKind::Satin(SatinParams { angle_deg: Some(45.0), ..Default::default() })),
        ("contour", StitchKind::Contour(ContourParams::default())),
    ] {
        for ul in [Underlay::None, Underlay::Auto] {
            let mut obj = Object::new(sq.clone(), kind.clone(), 0);
            obj.underlay = ul.clone();
            let s = gen_with(&obj, &m, &f).unwrap();
            println!(
                "{name} {ul:?}: {} stitches, thread {:.0} mm, {:.2} mm/mm2",
                s.stitch_count(),
                thread(&s),
                thread(&s) / 2500.0
            );
        }
    }
}

// ---------------------------------------------------------------------------------------
// D-45: designs saved before wave K2 must sew exactly as before.
// ---------------------------------------------------------------------------------------

/// FNV-1a over 64-bit words.
fn fnv(h: &mut u64, v: u64) {
    for b in v.to_le_bytes() {
        *h ^= u64::from(b);
        *h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
}

fn kind_code(k: CmdKind) -> u64 {
    match k {
        CmdKind::Stitch => 1,
        CmdKind::Jump => 2,
        CmdKind::Trim => 3,
        CmdKind::ColorChange => 4,
        CmdKind::Stop => 5,
        CmdKind::End => 6,
    }
}

/// (command count, exact hash of every bit, hash of positions rounded to 0.1 µm). The
/// rounded hash is platform independent (libm differences are far below 0.1 µm); the
/// exact one proves bit-identical output on the platform that recorded it.
fn fingerprint(r: &Result<ObjectStitches>) -> (usize, u64, u64) {
    let (mut exact, mut quant) = (0xcbf2_9ce4_8422_2325u64, 0xcbf2_9ce4_8422_2325u64);
    match r {
        Ok(s) => {
            for c in &s.stitches {
                fnv(&mut exact, kind_code(c.kind));
                fnv(&mut exact, c.x.to_bits());
                fnv(&mut exact, c.y.to_bits());
                fnv(&mut quant, kind_code(c.kind));
                fnv(&mut quant, (c.x * 1e4).round() as i64 as u64);
                fnv(&mut quant, (c.y * 1e4).round() as i64 as u64);
            }
            (s.stitches.len(), exact, quant)
        }
        Err(e) => {
            let code = match e {
                Error::Invalid(_) => 101,
                Error::Unsupported(_) => 102,
                Error::NotImplemented(_) => 103,
                _ => 104,
            };
            fnv(&mut exact, code);
            fnv(&mut quant, code);
            (0, exact, quant)
        }
    }
}

/// Parameters as an old file stores them (no wave-K2 fields).
fn old_satin(json: &str) -> StitchKind {
    StitchKind::Satin(serde_json::from_str(json).expect("old satin json"))
}
fn old_fill(json: &str) -> StitchKind {
    StitchKind::Fill(serde_json::from_str(json).expect("old fill json"))
}
fn old_contour(json: &str) -> StitchKind {
    StitchKind::Contour(serde_json::from_str(json).expect("old contour json"))
}

/// Legacy cases sewn by the satin, fill and contour generators: (name, object, fabric).
fn legacy_cases_stitch_a() -> Vec<(String, Object, usize)> {
    let mut out: Vec<(String, Object, usize)> = Vec::new();
    let mut add = |name: String, mut obj: Object, fabric: usize| {
        obj.id =
            kasnak_core::ObjectId::from_u128(0x1234_5678_9abc_def0_0000_0000_0000_0000 + out.len() as u128);
        out.push((name, obj, fabric));
    };
    let kinds: Vec<(&str, StitchKind)> = vec![
        ("satin", old_satin("{}")),
        ("satin_line", old_satin(r#"{"centre_line":true,"width":3.0}"#)),
        ("satin_a30", old_satin(r#"{"angle_deg":30.0}"#)),
        ("satin_flat", old_satin(r#"{"pull_comp":0.0,"short_stitches":false,"spacing":0.6}"#)),
        ("fill", old_fill("{}")),
        ("fill_0", old_fill(r#"{"angle_deg":0.0,"pull_comp":0.3}"#)),
        ("contour", old_contour("{}")),
        ("contour_out", old_contour(r#"{"spiral":false,"inward":false}"#)),
    ];
    for (sname, shape, _) in shapes() {
        for (kname, kind) in &kinds {
            add(format!("{kname}/{sname}"), Object::new(shape.clone(), kind.clone(), 0), 0);
        }
    }
    // Columns with rails and rungs.
    let rail_a = Path::polyline(&[p(0., 0.), p(20., 0.), p(30., 10.)], false);
    let rail_b = Path::polyline(&[p(0., 4.), p(18., 4.), p(27., 13.)], false);
    let column = Shape::Column { rail_a, rail_b, rungs: vec![[p(10., 0.), p(12., 4.)]] };
    for (i, json) in [
        "{}",
        r#"{"pull_comp":0.0,"short_stitches":false}"#,
        r#"{"pull_comp_percent":0.1,"split_width":3.0}"#,
        r#"{"angle_deg":-20.0}"#,
    ]
    .iter()
    .enumerate()
    {
        add(format!("column{i}"), Object::new(column.clone(), old_satin(json), 0), 0);
    }
    // Ring column from two closed rails.
    let ring = Shape::Column {
        rail_a: Path::ellipse(0.0, 0.0, 15.0, 12.0),
        rail_b: Path::ellipse(0.0, 0.0, 11.0, 8.0),
        rungs: vec![],
    };
    add("column_ring".into(), Object::new(ring, old_satin("{}"), 0), 0);
    // Lettering-like strokes and border loops.
    let strokes: Vec<(&str, Path, &str)> = vec![
        ("s_curve", Path::polyline(&s_curve(5.0), false), r#"{"width":2.0}"#),
        ("small_s", Path::polyline(&s_curve(2.5), false), r#"{"width":1.2,"pull_comp":0.1}"#),
        ("near_circle", Path::polyline(&near_circle(6.0, 0.4), false), r#"{"width":1.6}"#),
        ("rect_loop", Path::rect(-12.0, -8.0, 24.0, 16.0), r#"{"width":5.0,"centre_line":true}"#),
        (
            "ellipse_loop_a30",
            Path::ellipse(0.0, 0.0, 15.0, 9.0),
            r#"{"width":3.0,"centre_line":true,"angle_deg":30.0}"#,
        ),
        ("wide_line", Path::polyline(&[p(0., 0.), p(20., 0.)], false), r#"{"width":10.0}"#),
        (
            "zigzag_line",
            Path::polyline(&[p(0., 0.), p(10., 8.), p(20., 0.), p(30., 8.)], false),
            r#"{"width":4.0}"#,
        ),
    ];
    for (name, path, json) in strokes {
        add(format!("stroke/{name}"), Object::new(Shape::Path { path }, old_satin(json), 0), 0);
    }
    // Manual underlay layers.
    let all_layers = Underlay::Manual {
        layers: vec![
            UnderlayLayer { kind: UnderlayKind::CenterRun, ..Default::default() },
            UnderlayLayer { kind: UnderlayKind::ZigZag, ..Default::default() },
            UnderlayLayer { kind: UnderlayKind::DoubleZigZag, ..Default::default() },
            UnderlayLayer { kind: UnderlayKind::EdgeRun, ..Default::default() },
            UnderlayLayer { kind: UnderlayKind::Tatami, ..Default::default() },
        ],
    };
    let line = Shape::Path { path: Path::polyline(&[p(0., 0.), p(30., 0.)], false) };
    let mut o = Object::new(line, old_satin(r#"{"width":4.0}"#), 0);
    o.underlay = all_layers.clone();
    add("underlay/satin_line".into(), o, 0);
    for (kname, kind) in
        [("satin", old_satin("{}")), ("fill", old_fill("{}")), ("contour", old_contour("{}"))]
    {
        let mut o = Object::new(Shape::Path { path: star(0.0, 0.0, 20.0, 8.0, 5) }, kind, 0);
        o.underlay = all_layers.clone();
        add(format!("underlay/{kname}_star"), o, 0);
    }
    let mut o = Object::new(Shape::Path { path: ring_path() }, old_satin(r#"{"angle_deg":75.0}"#), 0);
    o.underlay = all_layers.clone();
    add("underlay/satin_ring_a75".into(), o, 0);
    // Pinned entry / exit.
    for (kname, kind) in [
        ("satin", old_satin("{}")),
        ("satin_a30", old_satin(r#"{"angle_deg":30.0}"#)),
        ("fill", old_fill(r#"{"angle_deg":0.0}"#)),
        ("contour", old_contour("{}")),
    ] {
        let mut o = Object::new(Shape::Path { path: star(0.0, 0.0, 20.0, 8.0, 5) }, kind, 0);
        o.entry = Some(p(20.0, 0.0));
        o.exit = Some(p(-15.0, 5.0));
        add(format!("pins/{kname}"), o, 0);
    }
    // Every built-in fabric.
    for fi in 0..builtin_fabrics().len() {
        let ring = Shape::Path { path: ring_path() };
        add(format!("fabric{fi}/satin_ring"), Object::new(ring, old_satin("{}"), 0), fi);
        let s = Shape::Path { path: Path::polyline(&s_curve(5.0), false) };
        add(format!("fabric{fi}/satin_line"), Object::new(s, old_satin(r#"{"width":5.0}"#), 0), fi);
        let st = Shape::Path { path: star(0.0, 0.0, 20.0, 8.0, 5) };
        add(format!("fabric{fi}/fill_star"), Object::new(st, old_fill("{}"), 0), fi);
    }
    // Self-intersecting scribble.
    for (kname, kind) in
        [("satin", old_satin("{}")), ("fill", old_fill("{}")), ("contour", old_contour("{}"))]
    {
        add(format!("scribble/{kname}"), Object::new(Shape::Path { path: scribble(40, 4242) }, kind, 0), 0);
    }
    // Transform.
    let mut o = Object::new(Shape::Path { path: star(0.0, 0.0, 20.0, 8.0, 5) }, old_satin("{}"), 0);
    o.transform = kasnak_core::Affine([0.8, 0.3, -0.2, 1.1, 5.0, -3.0]);
    add("transform/satin_star".into(), o, 0);
    out
}

/// Legacy cases sewn by the other generators (run, applique, manual): guards shared code.
fn legacy_cases_other() -> Vec<(String, Object, usize)> {
    let mut out: Vec<(String, Object, usize)> = Vec::new();
    let kinds: Vec<(&str, StitchKind)> = vec![
        ("run", StitchKind::Run(serde_json::from_str("{}").unwrap())),
        ("bean", StitchKind::Run(serde_json::from_str(r#"{"repeats":3,"length":2.0}"#).unwrap())),
        ("applique", StitchKind::Applique(serde_json::from_str("{}").unwrap())),
        ("manual", StitchKind::Manual),
    ];
    for (sname, shape, _) in shapes() {
        for (kname, kind) in &kinds {
            let mut obj = Object::new(shape.clone(), kind.clone(), 0);
            obj.id = kasnak_core::ObjectId::from_u128(
                0x0bad_cafe_0000_0000_0000_0000_0000_0000 + out.len() as u128,
            );
            out.push((format!("{kname}/{sname}"), obj, 0));
        }
    }
    out
}

fn legacy_gen(obj: &Object, fabric: usize) -> Result<ObjectStitches> {
    gen_with(obj, &machine(), &builtin_fabrics()[fabric])
}

/// The QA designs (`tests/qa/designs/*.kas`, saved before wave K2): (file name, input hash,
/// output fingerprints of every object combined). The input hash ignores `\r` so line-ending
/// conversion does not matter; a design whose input changed is skipped by the check.
fn qa_corpus() -> Vec<(String, u64, (usize, u64, u64))> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/qa/designs");
    let Ok(rd) = std::fs::read_dir(&dir) else { return Vec::new() };
    let mut files: Vec<std::path::PathBuf> = rd
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "kas"))
        .collect();
    files.sort();
    let mut out = Vec::new();
    for f in files {
        let Ok(text) = std::fs::read_to_string(&f) else { continue };
        let mut ih = 0xcbf2_9ce4_8422_2325u64;
        for b in text.bytes().filter(|b| *b != b'\r') {
            fnv(&mut ih, u64::from(b));
        }
        let Ok(design) = serde_json::from_str::<kasnak_core::Design>(&text) else { continue };
        let m = kasnak_core::defaults::machine_by_id(&design.settings.machine).unwrap_or_else(machine);
        let fab = kasnak_core::defaults::fabric_by_id(&design.settings.fabric).unwrap_or_else(fabric);
        let (mut n, mut e, mut q) = (0usize, 0u64, 0u64);
        for obj in &design.objects {
            let (on, oe, oq) = fingerprint(&gen_with(obj, &m, &fab));
            n += on;
            e = e.rotate_left(7) ^ oe;
            q = q.rotate_left(7) ^ oq;
        }
        let name = f.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        out.push((name, ih, (n, e, q)));
    }
    out
}

/// Prints the fingerprint tables (used once, before wave K2, to record the baseline):
/// `cargo test -p kasnak-stitch -- --ignored print_legacy_fingerprints --nocapture`.
#[test]
#[ignore]
fn print_legacy_fingerprints() {
    for (label, cases) in [("STITCH_A", legacy_cases_stitch_a()), ("OTHER", legacy_cases_other())] {
        println!("const LEGACY_{label}: &[(&str, usize, u64, u64)] = &[");
        for (name, obj, fabric) in &cases {
            let (n, e, q) = fingerprint(&legacy_gen(obj, *fabric));
            println!("    (\"{name}\", {n}, 0x{e:016x}, 0x{q:016x}),");
        }
        println!("];");
    }
    println!("const LEGACY_QA: &[(&str, u64, usize, u64, u64)] = &[");
    for (name, ih, (n, e, q)) in qa_corpus() {
        println!("    (\"{name}\", 0x{ih:016x}, {n}, 0x{e:016x}, 0x{q:016x}),");
    }
    println!("];");
}

/// Baseline recorded before wave K2 (Windows x86_64) with `print_legacy_fingerprints`:
/// (case, command count, exact hash, rounded hash).
#[rustfmt::skip]
const LEGACY_STITCH_A: &[(&str, usize, u64, u64)] = &[
    ("satin/rect", 610, 0x8bc58498efa65a33, 0x08f276317feb21ae),
    ("satin_line/rect", 621, 0xddb2d62978f5e01e, 0xe5cfb598c1943b15),
    ("satin_a30/rect", 694, 0xe5dd6117d670ec95, 0x00afc5c7c5aad9d1),
    ("satin_flat/rect", 435, 0x9275be6e8801c63f, 0x4e7cbcf973a273dd),
    ("fill/rect", 964, 0x996710111944cb2e, 0x00cb982d84983e95),
    ("fill_0/rect", 924, 0xbb36eb4cd5cf9481, 0xcd4d4732e910de09),
    ("contour/rect", 1259, 0x2fed7827f7476157, 0x13b08638908179e8),
    ("contour_out/rect", 1274, 0x53637ddfba4d897c, 0xcac388d8ad8703a4),
    ("satin/ellipse", 409, 0xcbe13677faacee61, 0x2e173e60bd370898),
    ("satin_line/ellipse", 386, 0xf5967de9af98a14a, 0x882359f496ce1d9f),
    ("satin_a30/ellipse", 366, 0x269ac6d051844a49, 0xe316287585386b00),
    ("satin_flat/ellipse", 286, 0x2d882182e4452ed3, 0xa7da32ed80da7a21),
    ("fill/ellipse", 513, 0xe09006975bc9de24, 0xe184c33adb2a6449),
    ("fill_0/ellipse", 521, 0x7051ef7bb8fbfaf5, 0x2fb8e1ebdb19b5ef),
    ("contour/ellipse", 630, 0x75ef1dd5a1069771, 0x31d47cc3cd452891),
    ("contour_out/ellipse", 651, 0xc7d50bc20749a658, 0x103f8f81a2771d98),
    ("satin/star", 962, 0x48e831dc97a4c7bf, 0x28f3d7c32890ff2d),
    ("satin_line/star", 905, 0xe8ce4828a8280429, 0xa0a31f039d48087f),
    ("satin_a30/star", 699, 0x703bac58736b49a0, 0x7cfd665231d62adb),
    ("satin_flat/star", 801, 0xc01a59de459fcecc, 0xde483d23c91692a8),
    ("fill/star", 874, 0x0c749a4c6796a958, 0x7e0ee58b8b188205),
    ("fill_0/star", 926, 0xb84a2da09cd7d9f9, 0x5da7b6ddd3fc6e3b),
    ("contour/star", 1357, 0x58dc05ae6d6c9114, 0xb94aca78453e12cf),
    ("contour_out/star", 1407, 0xfd36b6aa69aec25c, 0x592ae41594eb143c),
    ("satin/l_shape", 671, 0xdd1f050e4bf5d2ab, 0x9e0ca9c894b273e6),
    ("satin_line/l_shape", 690, 0xcfc5f5185d5c7829, 0x6cc701df77bd9204),
    ("satin_a30/l_shape", 589, 0x8ea755f1f9637d84, 0x2895969ef0d3f156),
    ("satin_flat/l_shape", 511, 0x08090230adf018cb, 0x5bf3240d9621e8f5),
    ("fill/l_shape", 659, 0x032958363ce9c49a, 0x2997cb884517ae6e),
    ("fill_0/l_shape", 659, 0xa9e1f857111e9787, 0x31c7eb987d7e9e9d),
    ("contour/l_shape", 797, 0x23439ee6fa850613, 0x41b6f467a9bcf676),
    ("contour_out/l_shape", 818, 0x6e9fe284acb169ec, 0x6c6a0e6abbebf203),
    ("satin/ring", 738, 0x11d55c40c0389d59, 0x37a0672f495fcf32),
    ("satin_line/ring", 755, 0x7003e1c3641ab2ab, 0x34c071a96ba3b64f),
    ("satin_a30/ring", 644, 0xfd0b2eb2d9f9f883, 0x0b6d410fb2497592),
    ("satin_flat/ring", 664, 0x4fcaeba211f04907, 0xc8f9c0e98feade14),
    ("fill/ring", 835, 0xcb5bc75ef0018775, 0x6fe1555e40800aeb),
    ("fill_0/ring", 850, 0xff8341de31d4efde, 0xdcae26ed31b988f7),
    ("contour/ring", 1005, 0x5a9ed8018217eed6, 0x82056a7355bd2597),
    ("contour_out/ring", 1005, 0x68db8098cfb88a9e, 0x30dbdf9a9f44a6f3),
    ("satin/thin_bar", 222, 0x47b0728423165348, 0x2056ac602f157149),
    ("satin_line/thin_bar", 533, 0xa82b5b63ce4c0cb8, 0xf4e3c18a87cbd8d7),
    ("satin_a30/thin_bar", 148, 0xce6b792817ca0318, 0x8392f35bca29cb1f),
    ("satin_flat/thin_bar", 155, 0xe35370f2f0d67a6f, 0x297caa7b7a1be147),
    ("fill/thin_bar", 144, 0xea49d3b805aabfaf, 0x63f8330c7a641a50),
    ("fill_0/thin_bar", 65, 0x61e666b9aac186a8, 0x453d8db6edc76474),
    ("contour/thin_bar", 134, 0xb0a34d5c2d959bc2, 0x17f3d7bfb0f68ad8),
    ("contour_out/thin_bar", 136, 0x665378a988d22584, 0x6113252dd4753022),
    ("satin/tiny", 8, 0x032ac576fa2dcfb8, 0x6ab90174aabd2ff2),
    ("satin_line/tiny", 70, 0x6e1b09bcf67ea6b8, 0x46ecdc8b13a584a3),
    ("satin_a30/tiny", 11, 0x26d7e4d2dee2ac93, 0x0724fde87c8ab5d6),
    ("satin_flat/tiny", 7, 0xa60dcba6e701f94a, 0x3c1f3d5a84ab53a9),
    ("fill/tiny", 5, 0x336d930a6c5f1657, 0xfb0a4ed2d158147b),
    ("fill_0/tiny", 6, 0xd559a722cd639b4a, 0xfdfa1e76a4d51261),
    ("contour/tiny", 9, 0x627fcc64bfff6ba6, 0x3d05ec461c1852e4),
    ("contour_out/tiny", 9, 0x5f8900de48c558dc, 0x5c971aa6ccf50337),
    ("satin/bowtie", 331, 0xcdb5ddd91acdb515, 0xb203d9e9c1f8820c),
    ("satin_line/bowtie", 511, 0x273fc54c0d232e1d, 0x020c5266882caa59),
    ("satin_a30/bowtie", 287, 0xc38016d889ae21d3, 0x4274af58d6566f03),
    ("satin_flat/bowtie", 297, 0x4d616f97ae97bf46, 0xadaa4d00d280e558),
    ("fill/bowtie", 300, 0xd190e6a60493c4cb, 0x1ddd736fc1695dc2),
    ("fill_0/bowtie", 389, 0xe33eb31f14b6d2d3, 0xa9903e54b58d990c),
    ("contour/bowtie", 430, 0x71bdc6f7dc309015, 0x4ff5d7e3b477fd34),
    ("contour_out/bowtie", 427, 0xfa1577245429eb82, 0x4c90f332bc33dac3),
    ("satin/open_curve", 218, 0xb181eebf2fa78831, 0xd1c1c767c86e2224),
    ("satin_line/open_curve", 218, 0xb181eebf2fa78831, 0xd1c1c767c86e2224),
    ("satin_a30/open_curve", 174, 0x4e503eae004b73af, 0xe75e350a1534c2c4),
    ("satin_flat/open_curve", 159, 0x3ab588fb887f0501, 0x7e05d1c2e1ca9ca5),
    ("fill/open_curve", 15, 0x649a121ad7f1f3ea, 0xc7a54a48b7162bbc),
    ("fill_0/open_curve", 15, 0x649a121ad7f1f3ea, 0xc7a54a48b7162bbc),
    ("contour/open_curve", 15, 0x649a121ad7f1f3ea, 0xc7a54a48b7162bbc),
    ("contour_out/open_curve", 15, 0x649a121ad7f1f3ea, 0xc7a54a48b7162bbc),
    ("column0", 216, 0x55ba4a7f284c5b2d, 0x667f2465f102307b),
    ("column1", 216, 0x7a632ff7448267f2, 0xd514b582e35fb71f),
    ("column2", 467, 0x1296142ed71f9585, 0x5d1acf3ad65fd62f),
    ("column3", 209, 0x6f95474cdf7efdb8, 0xf15c7c75f6d61348),
    ("column_ring", 478, 0x6a14010109d1857d, 0x6f0a26622c676a35),
    ("stroke/s_curve", 276, 0x6c88031a7c504550, 0x0566fe70b7f2092d),
    ("stroke/small_s", 127, 0x36e8ec12a408a253, 0x3b441411f2c3d0c7),
    ("stroke/near_circle", 245, 0xe2c13a8252df8fff, 0xcaf2c6f19a1683f2),
    ("stroke/rect_loop", 566, 0x6c61056240e2f05f, 0xd1c4201065c4f375),
    ("stroke/ellipse_loop_a30", 404, 0x9b5b6f478722dca5, 0x6be84126873e2e98),
    ("stroke/wide_line", 296, 0x32ced7b44e1e4f04, 0x688a87c5f2b46079),
    ("stroke/zigzag_line", 244, 0xb11f0a270257b31d, 0x71df8483b335c9a6),
    ("underlay/satin_line", 254, 0xc9ea4b8b78db0845, 0x20cd84fac7c13a16),
    ("underlay/satin_star", 1534, 0x604345acf39623d6, 0x2648dd5b06eab89c),
    ("underlay/fill_star", 1446, 0x3088b9c87cbb3665, 0x8d9d03527ef0f73c),
    ("underlay/contour_star", 1956, 0x04bd97d41f4e21b4, 0x7424fcce83fa9d9b),
    ("underlay/satin_ring_a75", 846, 0x439b3e18ec220a83, 0x1c81581b34f8f922),
    ("pins/satin", 980, 0xc5b389ccc935315e, 0xcefe8ba6845e4ddf),
    ("pins/satin_a30", 716, 0xb2809309bec2f710, 0x9907f60c501ee912),
    ("pins/fill", 941, 0x98782cc55e1d679d, 0x2178c8fbdfb80a5c),
    ("pins/contour", 1365, 0x32cdbf6e723d5e51, 0x86c249ca9e47b222),
    ("fabric0/satin_ring", 738, 0x11d55c40c0389d59, 0x37a0672f495fcf32),
    ("fabric0/satin_line", 330, 0xcb7ffcfef98e5136, 0xac61f805578fdb93),
    ("fabric0/fill_star", 874, 0x0c749a4c6796a958, 0x7e0ee58b8b188205),
    ("fabric1/satin_ring", 738, 0x11d55c40c0389d59, 0x37a0672f495fcf32),
    ("fabric1/satin_line", 330, 0xcb7ffcfef98e5136, 0xac61f805578fdb93),
    ("fabric1/fill_star", 874, 0x0c749a4c6796a958, 0x7e0ee58b8b188205),
    ("fabric2/satin_ring", 707, 0x31161e975a20daf8, 0x1efa30ec38f2c251),
    ("fabric2/satin_line", 318, 0xde23f75c05989ea6, 0x2b9c0669c00d5076),
    ("fabric2/fill_star", 871, 0x4f2d0ecfc59953b0, 0xda993cac9b5a8c3b),
    ("fabric3/satin_ring", 729, 0xc541ce5aa1b9c39e, 0xb50b08ad0a8138d3),
    ("fabric3/satin_line", 333, 0xa7d36e4647ce45f7, 0x03da2d50fed79b49),
    ("fabric3/fill_star", 934, 0x9d3a547df2fe6874, 0x03d659874bc2dd7c),
    ("fabric4/satin_ring", 729, 0xc541ce5aa1b9c39e, 0xb50b08ad0a8138d3),
    ("fabric4/satin_line", 333, 0xa7d36e4647ce45f7, 0x03da2d50fed79b49),
    ("fabric4/fill_star", 934, 0x9d3a547df2fe6874, 0x03d659874bc2dd7c),
    ("fabric5/satin_ring", 729, 0xc541ce5aa1b9c39e, 0xb50b08ad0a8138d3),
    ("fabric5/satin_line", 333, 0xa7d36e4647ce45f7, 0x03da2d50fed79b49),
    ("fabric5/fill_star", 934, 0x9d3a547df2fe6874, 0x03d659874bc2dd7c),
    ("fabric6/satin_ring", 690, 0xfd280fc5c5cc2b05, 0x1a8ae51db3dda375),
    ("fabric6/satin_line", 304, 0x4669d8c5c6e6498b, 0xab44532166433a60),
    ("fabric6/fill_star", 860, 0x641c6f5f0f28b4b3, 0x35d90792d9c59384),
    ("fabric7/satin_ring", 561, 0x873497fa275c26f7, 0x67e392db40814468),
    ("fabric7/satin_line", 253, 0x7192999d0a637358, 0xdc7902c6276f6ac7),
    ("fabric7/fill_star", 728, 0x282d84ea1838bc97, 0xe79f04b4e309e005),
    ("fabric8/satin_ring", 738, 0x4c421be12f766850, 0x8bc55e02c7a17a42),
    ("fabric8/satin_line", 330, 0x3b0cdf09a41d1141, 0x57c6f19b1d48657e),
    ("fabric8/fill_star", 891, 0x2fc289915c8ae633, 0xab0bd2eea71c377f),
    ("scribble/satin", 6770, 0x2d723928ecd993b3, 0x8e221442ef26b8dd),
    ("scribble/fill", 6343, 0x18fed5f4ed959fa8, 0xd0ee1f3f4a95c81b),
    ("scribble/contour", 7882, 0xd0d3015040b49dc6, 0xcf1f2e77cedf1e18),
    ("transform/satin_star", 951, 0x6ccc6a43f40e9c8d, 0xe9c06d79f97bf09e),
];
#[rustfmt::skip]
const LEGACY_OTHER: &[(&str, usize, u64, u64)] = &[
    ("run/rect", 41, 0x046ba8ff89f8a41e, 0xfc5ada9a3db49ea5),
    ("bean/rect", 151, 0x4a9b789921b9297a, 0x79f6a0395ad323d9),
    ("applique/rect", 661, 0xefc0ce0df9264548, 0xe43398d0d5b0f4c0),
    ("manual/rect", 17, 0x24e56599d8132cbb, 0x0963a4ed9bd93c8c),
    ("run/ellipse", 26, 0x23a14263b801172b, 0x845760c8b243d062),
    ("bean/ellipse", 97, 0x735f404f56445854, 0x54f07ad688293347),
    ("applique/ellipse", 411, 0xe8ee0d2255124a16, 0x28a4f6cc1d1d800f),
    ("manual/ellipse", 73, 0x30dd21847b07f629, 0xc20e7a51c93adc4f),
    ("run/star", 61, 0xb430e2348d2f394e, 0x564f633b80ec9f50),
    ("bean/star", 211, 0x7fe81989af754b0b, 0x0d797ad90fe08c17),
    ("applique/star", 969, 0x680fa6ee46c64c38, 0x680312b3be82e0c0),
    ("manual/star", 31, 0xbba1b052d5c9f241, 0x2941afccb55cec2d),
    ("run/l_shape", 45, 0xd94728646d04a827, 0xacf965e8d0ea75de),
    ("bean/l_shape", 169, 0xc4f9a368a67419ca, 0x5e7c6c6801a5ef38),
    ("applique/l_shape", 735, 0x93bca50b0063936c, 0x4e539c380226f55c),
    ("manual/l_shape", 21, 0x81b6fec09e341bb3, 0x705eaae384d364af),
    ("run/ring", 53, 0x32a479ed1da0b740, 0x8a05c8bcce3521d7),
    ("bean/ring", 190, 0x13716422370903ff, 0x450f4018cc9e6028),
    ("applique/ring", 817, 0x11a9109e13208d04, 0x09ec9c63ed115957),
    ("manual/ring", 180, 0xeb17968d7cb77e14, 0x88b6bc0488b678e0),
    ("run/thin_bar", 35, 0xc457f74ef39bef80, 0x8fb7fabe0f8afb12),
    ("bean/thin_bar", 127, 0x9aa40a30fe3c2a70, 0x80aeb37bdf22edd2),
    ("applique/thin_bar", 569, 0x84d2dfa22f154a69, 0x4db7e1afcfd7ce9c),
    ("manual/thin_bar", 15, 0xe9a88a44aa94861d, 0x24a4bef7d3dfaf42),
    ("run/tiny", 5, 0x10ac5922487616e4, 0x608bef01ded3e704),
    ("bean/tiny", 13, 0xf07f421429a779e4, 0x873669c52e360124),
    ("applique/tiny", 71, 0xd2aef9307f494429, 0x3f6956192982ebd6),
    ("manual/tiny", 5, 0x10ac5922487616e4, 0x608bef01ded3e704),
    ("run/bowtie", 33, 0x27183428292b74b0, 0x682eceb81200e3b4),
    ("bean/bowtie", 127, 0x267cdddc5e11c504, 0xd0d9e785497841cc),
    ("applique/bowtie", 558, 0xe97c4576d5c8f98a, 0xf377c955b20aa4c7),
    ("manual/bowtie", 15, 0x86ecf403907d7984, 0x23c3975589c0b72c),
    ("run/open_curve", 15, 0x649a121ad7f1f3ea, 0xc7a54a48b7162bbc),
    ("bean/open_curve", 55, 0x6300228d714dfadc, 0x424bcc2d518b3ca2),
    ("applique/open_curve", 15, 0x649a121ad7f1f3ea, 0xc7a54a48b7162bbc),
    ("manual/open_curve", 49, 0xfdb986c95a1e8b4e, 0xe2b84918de5e4efc),
];
/// QA designs: (file, input hash, command count, exact hash, rounded hash).
#[rustfmt::skip]
const LEGACY_QA: &[(&str, u64, usize, u64, u64)] = &[
    ("applique_circle.kas", 0xb5be404c57913eaf, 1009, 0x128fa94a491f3b55, 0xe5fbdb899b3f8734),
    ("applique_star.kas", 0xa0f08e4578f95f57, 1354, 0x7b73ae47651c6247, 0x1c29538e84f1a36e),
    ("auto_Y.kas", 0xdbc0df4eb51dc4c2, 442, 0x7b4d2091b4432911, 0x0add272574e8d75b),
    ("auto_banana.kas", 0x281f122fdf91d3ea, 402, 0xb1794453ce2ce0a2, 0x291b19509f9db66b),
    ("auto_rect_50x12.kas", 0xd4341ff9670da2c8, 745, 0x2f7ba886dfe679ae, 0x32f1729b57f02f6a),
    ("auto_rect_50x5.kas", 0xe35b73a57a3af7c6, 332, 0xe4ecbda2181282ce, 0x71b21729c9a115c3),
    ("auto_ring.kas", 0x76bd68ecd006e070, 720, 0xbc19e345fd7b2e95, 0x50a549746bd89b1e),
    ("auto_satin_letters_AE.kas", 0xd13c4e62fd6ded60, 730, 0xb8898e37abd9af8d, 0x048c51752b397400),
    ("auto_square_20.kas", 0x485ace56962c4e5c, 408, 0x3e6b9f0e8ed64d2b, 0x20bea626eac40daf),
    ("badge_border_first.kas", 0x725f161ed0f89692, 5856, 0x278a8aa6c33e57b5, 0x46734f14b8ea998f),
    ("badge_fill_border.kas", 0x42a6159922e87b6a, 5856, 0x12ba1fe79cab0f4b, 0xce6a6755fe4583c6),
    ("bean_star.kas", 0x70bf90140449518a, 211, 0x727075e57b92dbe2, 0xe1d167b9e0fba43f),
    ("column_arch.kas", 0x0ac5fc5cc0a27366, 387, 0x9dd744fef2a06bf2, 0x7aaf37f04b452074),
    ("contour_circle_spiral.kas", 0x32a63db3064219a1, 2578, 0x9231d93f767021c7, 0x3d7550b9cddc6980),
    ("contour_outward.kas", 0x60180a208aae0e15, 1471, 0xc8847dcc4cf02743, 0x4bcecb6b1eeb42bc),
    ("contour_ring_concentric.kas", 0xf989b4804170b0f9, 2347, 0x6de4a01f6f263892, 0x8866e1b4b82da79d),
    ("contour_star.kas", 0x0788b9d4db268fc1, 2184, 0x5200acbcf5236f55, 0x76a7ba7a8f48b2b2),
    ("fill_9holes.kas", 0x94158e717559ca78, 7304, 0x396c72aee2a3e8f7, 0x169f94e691ccf305),
    ("fill_bez_ellipse.kas", 0x109003421b1361f0, 2892, 0x9bbdb721063b9ce9, 0x9155ee3afc11d24e),
    ("fill_circle150.kas", 0x648e8b11c9ce67d9, 28337, 0x8bd5894b8a48e866, 0x6eb14b32ed67497f),
    ("fill_comb.kas", 0xc858e2e5a0a6207e, 3723, 0x425eb58825725241, 0x488b772209b143d6),
    ("fill_comb_45.kas", 0xc8b3c13fcab08a93, 3838, 0x59754ef983490c9c, 0x88961393e38832bc),
    ("fill_holes.kas", 0x6d0ef2e4fcca500d, 3683, 0x540d1883d73d0342, 0x3f57a1c4d928fe63),
    ("fill_sliver.kas", 0xc39dfe9307315412, 266, 0x5b1b625d52f4287c, 0x503832ccf3eccfb4),
    ("fill_square150_0.kas", 0x479c017606658587, 35529, 0x09cb0d80fd091975, 0x2bbbbf509ddaf08f),
    ("fill_thin_bar_0.kas", 0x6c11e26f40cc4c40, 541, 0x0dc1dc52afccc86b, 0x9941d1edca7f591b),
    ("fill_thin_bar_45.kas", 0x0b21c2a164e6de88, 746, 0x082575b8fc104974, 0x6f0ee736dcf96c17),
    ("fill_thin_bar_90.kas", 0x2ac75034910afe1c, 626, 0x3a58542bd9af6db8, 0x4f7baf5ff3eaed3a),
    ("fill_tiny.kas", 0xc7e73a444dd5a3a4, 43, 0xfdc9a41facb953ff, 0xf0f0f2cf6fd4959e),
    ("fill_tiny_1x1.kas", 0x3c590ce1e5330e3c, 5, 0x3bba7e0ffc6927cd, 0x3981a09a59d65369),
    ("fill_tiny_2mm.kas", 0x645b36091562c3ed, 15, 0x6c5fde43081e0180, 0x404ee8e41225aba2),
    ("loop_bez_circle_w3.kas", 0x036b9173ec00ed0d, 758, 0x62dd3ae3e04d6a0b, 0x1514c04c0ed4e1d5),
    ("loop_circle_w3.kas", 0x2ce0a51cf4573d16, 758, 0xc023d89203a3cdbd, 0xafdf60cd793fff13),
    ("loop_rect_w4.kas", 0x412507504e029c83, 867, 0xd3830e60115c7f90, 0x6159ebdbbf832bcf),
    ("loop_small_circle_w3.kas", 0xe81a3f3b4260ac24, 128, 0x0350d08f003e5b55, 0x59d4ac40dbb40745),
    ("loop_star_w2.kas", 0x3ec7ef4c43410775, 1073, 0xd76c3e067c768437, 0x5cbe903aad086097),
    ("manual_points.kas", 0x4c319f75ca04afc7, 8, 0x7ad2410f15f5065d, 0x2e2b2dd34b2de368),
    ("perf_100k.kas", 0xb2761aaa131fff4f, 154052, 0xd6282e08375268d7, 0x3b358d3ec0127659),
    ("plan_alternating_colors.kas", 0xd70f9a62908ef0bf, 1404, 0xf353a0197243166a, 0xb46b13a070a62b6c),
    ("plan_same_color_spread.kas", 0x804228d57ece5365, 2907, 0x47ff64af18d7af1d, 0x19f89298e4d4efb0),
    ("plan_travel.kas", 0x5072994a9a01339f, 39, 0x756a8c4699cd1515, 0x428dc5766b9c98eb),
    ("run_spiral.kas", 0x6230ca6ef40af6f8, 231, 0x2f5b416c94e4dcd3, 0xd583c5740275ccc2),
    ("satin_corner_30_w3.kas", 0x214c1973ada7227b, 499, 0x95ef1dbbcf9e0f36, 0xefea3a9792ed54cd),
    ("satin_corner_90_w4.kas", 0x27a2319a30168430, 369, 0x3fc96d059cc3a055, 0x41bdfddf512c277b),
    ("satin_line_w1.kas", 0x0b69319bda936465, 442, 0x62636ee94308080b, 0x8000d69ba7b4c756),
    ("satin_line_w9.kas", 0x69d272e7d470718b, 1166, 0xd92022d2463dc28d, 0x29c02e1bd871fc1a),
    ("satin_s_curve_w3.kas", 0x922279437d40ee64, 481, 0x6db6131d23153bf1, 0x37bbf6d1558a834c),
    ("satin_tight_arc_r2.5_w3.kas", 0x4611dc48f066ba5b, 151, 0xff35b956e1b10758, 0xa0683e1339961740),
    ("satin_widths.kas", 0xbf68e6195c6bcf3e, 2615, 0xa2a0fbe7e5865bbf, 0x15e7c27bca02f7f5),
    ("satin_zigzag_corners_w3.kas", 0x596c0bab74ce94c2, 796, 0xbde8dc860ecf480d, 0x38776d453b596997),
    ("text_arc_ccw_kasnak-block.kas", 0x0da94baa43769965, 0, 0x4a2b4b417024e9a3, 0x4a2b4b417024e9a3),
    ("text_arc_ccw_kasnak-sans.kas", 0x7af1ee48d549083a, 0, 0x4a2b4b417024e9a3, 0x4a2b4b417024e9a3),
    ("text_arc_kasnak-block.kas", 0x4a5c0987a00c379f, 0, 0x4a2b4b417024e9a3, 0x4a2b4b417024e9a3),
    ("text_arc_kasnak-sans.kas", 0xb1d30ebd8c1757e6, 0, 0x4a2b4b417024e9a3, 0x4a2b4b417024e9a3),
    ("text_arc_tiny_radius.kas", 0x9219b1a2b51525c6, 0, 0x4a2b4b417024e9a3, 0x4a2b4b417024e9a3),
    ("text_circle_kasnak-block.kas", 0x55fde19416a2fce2, 0, 0x4a2b4b417024e9a3, 0x4a2b4b417024e9a3),
    ("text_circle_kasnak-sans.kas", 0xb93a44313f1abafd, 0, 0x4a2b4b417024e9a3, 0x4a2b4b417024e9a3),
    ("text_multiline.kas", 0x4af964ed257f8ff8, 0, 0x4a2b4b417024e9a3, 0x4a2b4b417024e9a3),
    ("text_weight_heavy.kas", 0xb8b62dfd331b8796, 0, 0x4a2b4b417024e9a3, 0x4a2b4b417024e9a3),
    ("val_colors_alternating.kas", 0x13172fa21f2fe7d6, 750, 0x1df019fcfaadbbe5, 0x82cd60bb4f036717),
    ("val_density_4_layers.kas", 0xc7f5266ddea9799e, 2572, 0x88e5f9ea1228a162, 0xca11d36f56998103),
    ("val_fill_border_ok.kas", 0xb195349fb31ed19e, 3406, 0x09d38ab05b7344e5, 0x4d7976c8a9c1a1ba),
    ("val_hoop_too_small.kas", 0x96e5fd30cb93b2d3, 20521, 0xbdf5ff7b6fe6b253, 0x03e8b5e9afd1e962),
    ("val_manual_short.kas", 0x0e876d6b4167af6d, 4, 0xe13176d0b7540fc1, 0xc2a8cf306ae85c50),
    ("val_missing_font.kas", 0x691f3cd8b6d63073, 0, 0x4a2b4b417024e9a3, 0x4a2b4b417024e9a3),
    ("val_outside_hoop.kas", 0xc4d4e2c812df8686, 3708, 0x0e9d88bb2e73d4a1, 0x6e3b9d1b02197704),
    ("val_satin_wide.kas", 0x3de9535bf558f27a, 586, 0x792ba71cccbc189b, 0xc13b1a88e83993ce),
    ("val_thread_oor.kas", 0xc71957b644703464, 650, 0xc31a5226cadcd8dc, 0x2cfddfe3b1895e19),
    ("val_tiny_0_5mm.kas", 0x9fc7b043557fb0b9, 3, 0x17af88f0e1e4132c, 0xc067e4f038227104),
];

/// The tables were recorded on this platform. Linux and macOS sew some of these cases a few
/// stitches differently (their floating-point results differ slightly), so only this platform
/// compares with them.
const EXACT_PLATFORM: bool = cfg!(all(windows, target_arch = "x86_64"));

fn check_legacy_table(table: &[(&str, usize, u64, u64)], cases: &[(String, Object, usize)]) {
    assert_eq!(table.len(), cases.len(), "case list changed: re-record only before wave K2");
    let mut bad = Vec::new();
    for ((name, obj, fab), &(tname, tn, te, tq)) in cases.iter().zip(table) {
        assert_eq!(name, tname);
        let (n, e, q) = fingerprint(&legacy_gen(obj, *fab));
        if EXACT_PLATFORM && (n != tn || q != tq || e != te) {
            bad.push(format!("{name}: {n} commands (was {tn})"));
        }
    }
    assert!(bad.is_empty(), "legacy output changed (D-45):\n{}", bad.join("\n"));
}

#[test]
fn legacy_parameters_load_as_old_behaviour() {
    let StitchKind::Satin(s) = old_satin("{}") else { unreachable!() };
    assert!(!s.auto_spacing && s.push_comp == Some(0.0) && s.pull_comp_sides.is_none());
    assert_eq!(s.corner, kasnak_core::CornerStyle::Fan);
    assert!(
        s.layers == 1 && !s.along && !s.keep_long && s.rough_edge.is_none() && s.density_profile.is_none()
    );
    let StitchKind::Fill(f) = old_fill("{}") else { unreachable!() };
    assert!(f.random_offset == 0.0 && f.rough_edge.is_none() && f.density_profile.is_none());
    let obj: Object = serde_json::from_str(
        r#"{"id":"00000000-0000-0000-0000-000000000001","thread":0,
            "shape":{"type":"path","path":{"subpaths":[]}},"stitch":{"type":"satin"}}"#,
    )
    .unwrap();
    assert!(obj.angle_lines.is_empty());
}

/// D-45: satin, fill and contour objects of designs saved before wave K2 sew exactly as
/// before (bit-identical on the recording platform).
#[test]
fn legacy_satin_fill_contour_output_is_unchanged() {
    check_legacy_table(LEGACY_STITCH_A, &legacy_cases_stitch_a());
}

/// D-45 for the other kinds (run, bean, appliqué, manual), which share helpers with satin.
#[test]
fn legacy_run_applique_manual_output_is_unchanged() {
    check_legacy_table(LEGACY_OTHER, &legacy_cases_other());
}

/// D-45 on the QA corpus: every object of the 69 QA designs (files saved before wave K2).
/// Designs whose file changed since the baseline are skipped.
#[test]
fn legacy_qa_designs_are_unchanged() {
    let corpus = qa_corpus();
    let mut bad = Vec::new();
    let mut checked = 0;
    for (name, ih, (n, e, q)) in &corpus {
        let Some(&(_, tih, tn, te, tq)) = LEGACY_QA.iter().find(|r| r.0 == name) else { continue };
        if tih != *ih {
            continue;
        }
        checked += 1;
        if EXACT_PLATFORM && (*n != tn || *q != tq || *e != te) {
            bad.push(format!("{name}: {n} commands (was {tn})"));
        }
    }
    assert!(bad.is_empty(), "legacy QA designs changed (D-45):\n{}", bad.join("\n"));
    if !corpus.is_empty() {
        assert!(checked > 0, "no QA design matched the baseline inputs");
    }
}

// ---------------------------------------------------------------------------------------
// Wave K2 (D-45): stitch-quality effects.
// ---------------------------------------------------------------------------------------

fn k2_grad(f0: f64, f1: f64) -> Option<kasnak_core::DensityProfile> {
    Some(kasnak_core::DensityProfile {
        stops: vec![
            kasnak_core::DensityStop { at: 0.0, factor: f0 },
            kasnak_core::DensityStop { at: 1.0, factor: f1 },
        ],
    })
}

/// A leaf: two arcs meeting at sharp tips (length `l`, width `w`).
fn leaf(l: f64, w: f64) -> Path {
    let n = 60;
    let mut pts = Vec::new();
    for i in 0..=n {
        let t = i as f64 / n as f64;
        pts.push(p(-l / 2.0 + l * t, -w / 2.0 * (std::f64::consts::PI * t).k_sin()));
    }
    for i in 1..n {
        let t = 1.0 - i as f64 / n as f64;
        pts.push(p(-l / 2.0 + l * t, w / 2.0 * (std::f64::consts::PI * t).k_sin()));
    }
    Path::polyline(&pts, true)
}

/// Objects of the wave-K2 timing budget (D-47: ≤ 20k stitches regenerate in < 50 ms).
fn k2_timing_objects() -> Vec<(&'static str, Object)> {
    let rough = Some(kasnak_core::RoughEdge::default());
    let mut out = Vec::new();
    let mut fill = Object::new(
        Shape::Path { path: Path::rect(0.0, 0.0, 100.0, 70.0) },
        StitchKind::Fill(FillParams { random_offset: 0.6, rough_edge: rough.clone(), ..Default::default() }),
        0,
    );
    fill.angle_lines =
        vec![[p(10.0, 10.0), p(30.0, 30.0)], [p(70.0, 60.0), p(90.0, 20.0)], [p(50.0, 0.0), p(50.0, 70.0)]];
    out.push(("fill 100x70, 3 angle lines, rough, random", fill.clone()));
    fill.stitch = StitchKind::Fill(FillParams { density_profile: k2_grad(1.0, 3.0), ..Default::default() });
    fill.angle_lines.clear();
    out.push(("fill 100x70, gradient", fill));
    let mut big = Object::new(
        Shape::Path { path: star(0.0, 0.0, 75.0, 40.0, 7) },
        StitchKind::Fill(FillParams { rough_edge: rough.clone(), ..Default::default() }),
        0,
    );
    big.angle_lines = vec![[p(-60.0, 0.0), p(-40.0, 20.0)], [p(40.0, -20.0), p(60.0, 10.0)]];
    out.push(("fill star 150 mm, 2 angle lines, rough", big));
    let mut leaf_obj = Object::new(
        Shape::Path { path: leaf(90.0, 25.0) },
        StitchKind::Satin(SatinParams {
            rough_edge: rough.clone(),
            density_profile: k2_grad(1.0, 2.0),
            ..Default::default()
        }),
        0,
    );
    leaf_obj.angle_lines = vec![
        [p(-30.0, -15.0), p(-40.0, 15.0)],
        [p(0.0, -15.0), p(0.0, 15.0)],
        [p(30.0, -15.0), p(40.0, 15.0)],
    ];
    out.push(("satin leaf 90 mm, 3 angle lines, rough, gradient", leaf_obj));
    let s = Path::polyline(&s_curve(20.0), false);
    out.push((
        "satin S line 4 mm, raised x3, rough, gradient, mitre",
        Object::new(
            Shape::Path { path: s.clone() },
            StitchKind::Satin(SatinParams {
                width: 4.0,
                layers: 3,
                rough_edge: rough.clone(),
                density_profile: k2_grad(1.0, 2.0),
                corner: kasnak_core::CornerStyle::Mitre,
                ..Default::default()
            }),
            0,
        ),
    ));
    out.push((
        "satin S line 6 mm, along",
        Object::new(
            Shape::Path { path: s },
            StitchKind::Satin(SatinParams { width: 6.0, along: true, ..Default::default() }),
            0,
        ),
    ));
    out.push((
        "satin star auto columns (defaults)",
        Object::new(
            Shape::Path { path: star(0.0, 0.0, 40.0, 16.0, 5) },
            StitchKind::Satin(SatinParams::default()),
            0,
        ),
    ));
    out
}

/// Release timing (D-47): `cargo test -p kasnak-stitch --release -- --ignored timing_k2 --nocapture`.
#[test]
#[ignore]
fn timing_k2_effects() {
    for (name, obj) in k2_timing_objects() {
        let _ = gen_obj(&obj).unwrap();
        let mut best = std::time::Duration::MAX;
        let mut n = 0;
        for _ in 0..5 {
            let t = std::time::Instant::now();
            let s = gen_obj(&obj).unwrap();
            best = best.min(t.elapsed());
            n = s.stitch_count();
        }
        println!("{name}: {n} stitches in {best:?}");
        if n <= 20_000 {
            assert!(best.as_secs_f64() < 0.050, "{name}: {best:?} for {n} stitches");
        }
    }
}

/// Star fill with and without angle lines (release timing probe).
#[test]
#[ignore]
fn probe_star_cells() {
    let rough = Some(kasnak_core::RoughEdge::default());
    let mut big = Object::new(
        Shape::Path { path: star(0.0, 0.0, 75.0, 40.0, 7) },
        StitchKind::Fill(FillParams { rough_edge: rough.clone(), ..Default::default() }),
        0,
    );
    big.underlay = Underlay::None;
    for lines in [vec![], vec![[p(-60.0, 0.0), p(-40.0, 20.0)], [p(40.0, -20.0), p(60.0, 10.0)]]] {
        big.angle_lines = lines;
        let t = std::time::Instant::now();
        let s = gen_obj(&big).unwrap();
        println!("{} stitches {:?}", s.stitch_count(), t.elapsed());
    }
}

fn gen_v(obj: &Object, version: u32) -> ObjectStitches {
    generate_with(obj, &GenContext { fabric: &fabric(), machine: &machine() }, version).unwrap()
}

fn needles(s: &ObjectStitches) -> Vec<Point> {
    s.stitches.iter().filter(|c| c.kind == CmdKind::Stitch).map(|c| c.pos()).collect()
}

/// A straight horizontal satin line (0,0)–(len,0) without underlay.
fn satin_line(len: f64, sp: SatinParams) -> Object {
    let mut o = Object::new(
        Shape::Path { path: Path::polyline(&[p(0., 0.), p(len, 0.)], false) },
        StitchKind::Satin(sp),
        0,
    );
    o.underlay = Underlay::None;
    o
}

/// Median same-rail spacing of a horizontal satin line: needle points on the rail at
/// `y_rail` (within 0.05 mm), consecutive x distances.
fn same_rail_spacing(s: &ObjectStitches, y_rail: f64) -> f64 {
    let mut xs: Vec<f64> = needles(s).iter().filter(|q| (q.y - y_rail).abs() < 0.05).map(|q| q.x).collect();
    xs.sort_by(f64::total_cmp);
    xs.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
    let mut d: Vec<f64> = xs.windows(2).map(|w| w[1] - w[0]).collect();
    d.sort_by(f64::total_cmp);
    d.get(d.len() / 2).copied().unwrap_or(f64::NAN)
}

/// EF-09 / D-48: automatic satin spacing lands on the reference curve (same-rail spacing vs
/// needle-to-needle width), measured on straight columns with the default pull compensation.
#[test]
fn k2_auto_spacing_follows_reference_curve() {
    // (stitch length bin centre, reference same-rail spacing)
    let reference = [
        (1.0, 0.45),
        (1.5, 0.44),
        (2.5, 0.40),
        (3.5, 0.37),
        (4.5, 0.36),
        (5.5, 0.33),
        (7.0, 0.32),
        (9.0, 0.31),
        (11.0, 0.31),
    ];
    println!("stitch length | target | Kasnak auto | fixed (legacy)");
    for (len, target) in reference {
        let width = len - 2.0 * 0.2; // default pull compensation 0.2 per side
        let auto = gen_obj(&satin_line(40.0, SatinParams { width, ..Default::default() })).unwrap();
        let fixed =
            gen_obj(&satin_line(40.0, SatinParams { width, auto_spacing: false, ..Default::default() }))
                .unwrap();
        let rail = width / 2.0 + 0.2;
        let sa = same_rail_spacing(&auto, rail).min(same_rail_spacing(&auto, -rail));
        let sf = same_rail_spacing(&fixed, rail);
        println!("{len:>5.1} mm | {target:.2} | {sa:.3} | {sf:.3}");
        assert!((sa - target).abs() <= 0.015, "stitch length {len}: spacing {sa}, reference {target}");
        assert!((sf - 0.40).abs() <= 0.01, "fixed spacing {sf}");
    }
}

/// EF-08: push compensation shortens open column ends (automatic by width, explicit, off);
/// closed loops are not shortened.
#[test]
fn k2_push_compensation() {
    let ext = |sp: SatinParams| -> (f64, f64) {
        let s = gen_obj(&satin_line(30.0, sp)).unwrap();
        let xs: Vec<f64> = needles(&s).iter().map(|q| q.x).collect();
        (
            xs.iter().copied().fold(f64::INFINITY, f64::min),
            xs.iter().copied().fold(f64::NEG_INFINITY, f64::max),
        )
    };
    let base = SatinParams { width: 4.0, auto_spacing: false, ..Default::default() };
    let off = ext(SatinParams { push_comp: Some(0.0), ..base.clone() });
    assert!(off.0.abs() < 1e-6 && (off.1 - 30.0).abs() < 1e-6, "{off:?}");
    let auto = ext(SatinParams { push_comp: None, ..base.clone() });
    let expect = crate::common::table(crate::common::AUTO_PUSH, 4.0);
    assert!((auto.0 - expect).abs() < 0.02 && (30.0 - auto.1 - expect).abs() < 0.02, "{auto:?} vs {expect}");
    let one = ext(SatinParams { push_comp: Some(1.0), ..base.clone() });
    assert!((one.0 - 1.0).abs() < 0.02 && (one.1 - 29.0).abs() < 0.02, "{one:?}");
    // Narrow columns get no automatic push; odd values are clamped.
    let narrow = ext(SatinParams { width: 1.0, push_comp: None, ..base.clone() });
    assert!(narrow.0.abs() < 1e-6, "{narrow:?}");
    for v in [f64::NAN, -3.0, 1e9] {
        let r = ext(SatinParams { push_comp: Some(v), ..base.clone() });
        assert!(r.0 >= -1e-6 && r.1 <= 30.0 + 1e-6 && r.1 - r.0 > 10.0, "{v}: {r:?}");
    }
    // Closed border loops have no ends: the same with and without push compensation.
    let mut lp = Object::new(
        Shape::Path { path: Path::rect(0.0, 0.0, 30.0, 20.0) },
        StitchKind::Satin(SatinParams { centre_line: true, push_comp: Some(0.0), ..base.clone() }),
        0,
    );
    lp.underlay = Underlay::None;
    let a = gen_obj(&lp).unwrap();
    lp.stitch = StitchKind::Satin(SatinParams { centre_line: true, push_comp: Some(2.0), ..base });
    assert_eq!(a.stitches, gen_obj(&lp).unwrap().stitches);
}

/// EF-07: independent pull compensation per side (side A = right of the drawing direction).
#[test]
fn k2_pull_compensation_per_side() {
    let s = gen_obj(&satin_line(
        30.0,
        SatinParams {
            width: 4.0,
            pull_comp_sides: Some([0.8, 0.0]),
            push_comp: Some(0.0),
            ..Default::default()
        },
    ))
    .unwrap();
    let ys: Vec<f64> = needles(&s).iter().map(|q| q.y).collect();
    let lo = ys.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = ys.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    // Point::perp of +x is +y (side A): 2 + 0.8; side B: 2 + 0.
    assert!((hi - 2.8).abs() < 1e-6 && (lo + 2.0).abs() < 1e-6, "{lo} {hi}");
    // The percentage still applies on both sides.
    let s = gen_obj(&satin_line(
        30.0,
        SatinParams {
            width: 4.0,
            pull_comp_sides: Some([0.0, 0.0]),
            pull_comp_percent: 0.1,
            push_comp: Some(0.0),
            ..Default::default()
        },
    ))
    .unwrap();
    let hi = needles(&s).iter().map(|q| q.y).fold(f64::NEG_INFINITY, f64::max);
    assert!((hi - 2.2).abs() < 1e-6, "{hi}");
}

/// DE-01: rough edges on one side shorten edge stitches inward (bounded), reproducibly per
/// object id; fills get rough row ends.
#[test]
fn k2_rough_edges() {
    let rough = |sides, randomness| Some(kasnak_core::RoughEdge { amount: 1.5, randomness, sides });
    let sp = |r| SatinParams {
        width: 4.0,
        pull_comp: 0.0,
        rough_edge: r,
        push_comp: Some(0.0),
        ..Default::default()
    };
    let s = gen_obj(&satin_line(30.0, sp(rough(kasnak_core::EdgeSides::A, 0.0)))).unwrap();
    let pts = needles(&s);
    let a: Vec<f64> = pts.iter().filter(|q| q.y > 0.05).map(|q| q.y).collect();
    let b: Vec<f64> = pts.iter().filter(|q| q.y < -0.05).map(|q| q.y).collect();
    assert!(b.iter().all(|y| (y + 2.0).abs() < 1e-6), "side B stays clean");
    let amin = a.iter().copied().fold(f64::INFINITY, f64::min);
    assert!((2.0 - 1.5 - 1e-6..1.0).contains(&amin), "teeth reach 1.5 mm in: {amin}");
    assert!(
        a.iter().filter(|y| (**y - 2.0).abs() < 1e-6).count() > a.len() / 6,
        "saw tooth starts at the edge"
    );
    // Random part: reproducible per id, different between ids.
    let mut o1 = satin_line(30.0, sp(rough(kasnak_core::EdgeSides::Both, 0.8)));
    o1.id = kasnak_core::ObjectId::from_u128(1);
    let mut o2 = o1.clone();
    assert_eq!(gen_obj(&o1).unwrap().stitches, gen_obj(&o2).unwrap().stitches);
    o2.id = kasnak_core::ObjectId::from_u128(2);
    assert_ne!(gen_obj(&o1).unwrap().stitches, gen_obj(&o2).unwrap().stitches);
    // Depth is capped at 40 % of the stitch per side.
    let deep = gen_obj(&satin_line(
        30.0,
        sp(Some(kasnak_core::RoughEdge {
            amount: 9.0,
            randomness: 0.0,
            sides: kasnak_core::EdgeSides::Both,
        })),
    ))
    .unwrap();
    // 40 % of 4 mm per side at most: every stitch keeps 0.8 mm (y = ±0.4).
    assert!(needles(&deep).iter().all(|q| q.y.abs() >= 0.4 - 1e-6), "stitches keep 20 % of the width");
    // Fill: rough row ends stay inside the shape and leave the middle covered.
    let shape = Shape::Path { path: Path::rect(0.0, 0.0, 30.0, 20.0) };
    let mut f = Object::new(
        shape.clone(),
        StitchKind::Fill(FillParams {
            rough_edge: rough(kasnak_core::EdgeSides::Both, 0.5),
            ..Default::default()
        }),
        0,
    );
    f.underlay = Underlay::None;
    let s = gen_obj(&f).unwrap();
    check_invariants("fill rough", &f, &s, 0.5, &machine());
    assert_coverage("fill rough", &shape, &s, 0.35);
}

/// The ideal outline of an open centre line (mitred offsets on both sides) as polygons.
fn band_polygon(c: &[Point], width: f64) -> Vec<kasnak_geom::Polygon> {
    let mut ring = kasnak_geom::offset_polyline(c, width / 2.0, 10.0);
    ring.extend(kasnak_geom::offset_polyline(c, -width / 2.0, 10.0).into_iter().rev());
    kasnak_geom::polygons_from_rings(&[ring])
}

/// EF-14: corner styles on 90° and 60° corners stay inside the mitred outline, cover it, and
/// need no jumps or trims.
#[test]
fn k2_corner_styles() {
    use kasnak_core::CornerStyle::*;
    let deg60 = p(20.0 + 20.0 * 60f64.to_radians().k_cos(), 20.0 * 60f64.to_radians().k_sin());
    let lines: Vec<(&str, Vec<Point>)> =
        vec![("90", vec![p(0., 0.), p(20., 0.), p(20., 20.)]), ("60", vec![p(0., 0.), p(20., 0.), deg60])];
    for (name, c) in lines {
        let polys = band_polygon(&c, 4.0);
        let shape = Shape::Path { path: Path::polyline(&c, false) };
        let mut counts = Vec::new();
        for style in [Fan, Mitre, Cap, Overlap] {
            let label = format!("{name} deg {style:?}");
            let mut o = Object::new(
                shape.clone(),
                StitchKind::Satin(SatinParams {
                    width: 4.0,
                    pull_comp: 0.0,
                    corner: style,
                    push_comp: Some(0.0),
                    ..Default::default()
                }),
                0,
            );
            o.underlay = Underlay::None;
            let s = gen_obj(&o).unwrap();
            assert!(s.stitches.iter().all(|c| c.kind == CmdKind::Stitch), "{label}: no jumps / trims");
            for q in needles(&s) {
                let inside = kasnak_geom::polygon::contains(&polys, q)
                    || kasnak_geom::polygon::boundary_distance(&polys, q) < 0.05;
                assert!(inside, "{label}: {q:?} outside the outline");
            }
            // Coverage of the outline, corner included.
            let idx = SegmentIndex::new(needles(&s).windows(2).map(|w| (w[0], w[1])).collect());
            let b = kasnak_geom::polygon::bounds(&polys);
            let mut y = b.min.y + 0.1;
            while y < b.max.y {
                let mut x = b.min.x + 0.1;
                while x < b.max.x {
                    let q = p(x, y);
                    if kasnak_geom::polygon::contains(&polys, q)
                        && kasnak_geom::polygon::boundary_distance(&polys, q) > 0.4
                    {
                        let d = idx.nearest(q, 5.0).map_or(f64::INFINITY, |n| n.1);
                        assert!(d < 0.35, "{label}: gap at {q:?} ({d})");
                    }
                    x += 0.2;
                }
                y += 0.2;
            }
            counts.push(s.stitch_count());
        }
        println!("{name} deg corner: fan / mitre / cap / overlap stitches {counts:?}");
    }
}

/// OS-10, OS-12, EF-13: raised passes, rows along the column, long stitches kept.
#[test]
fn k2_raised_along_keep_long() {
    let base = SatinParams { width: 4.0, push_comp: Some(0.0), ..Default::default() };
    let one = gen_obj(&satin_line(30.0, base.clone())).unwrap();
    let three = gen_obj(&satin_line(30.0, SatinParams { layers: 3, ..base.clone() })).unwrap();
    let ratio = three.stitch_count() as f64 / one.stitch_count() as f64;
    assert!((2.0..2.6).contains(&ratio), "3 layers: {ratio} times the stitches");
    // Padding passes are narrower than the top.
    let pts = needles(&three);
    assert!(pts[..pts.len() / 3].iter().all(|q| q.y.abs() <= 2.0 - 0.25), "padding inset");
    let wild = gen_obj(&satin_line(30.0, SatinParams { layers: 255, ..base.clone() })).unwrap();
    assert!(wild.stitch_count() < 6 * one.stitch_count(), "layers are capped");
    // Along: stitches follow the column (mostly horizontal), rows `spacing / 2` apart.
    let along = gen_obj(&satin_line(30.0, SatinParams { along: true, ..base.clone() })).unwrap();
    let pts = needles(&along);
    let horizontal = pts.windows(2).filter(|w| (w[1].y - w[0].y).abs() < 0.05).count();
    assert!(horizontal as f64 > 0.8 * (pts.len() - 1) as f64, "{horizontal} of {}", pts.len());
    let mut ys: Vec<i64> = pts.iter().map(|q| (q.y * 100.0).round() as i64).collect();
    ys.sort();
    ys.dedup();
    assert_eq!(ys.len(), 20, "4 mm / 0.2 mm rows: {ys:?}");
    // 3 mm stitches; the last one of a row may be up to a quarter longer (no tiny end stitch).
    assert!(stitch_lengths(&along).iter().all(|l| *l <= 3.75 + 1e-6));
    // keep_long: a 12 mm column with a 20 mm split width keeps 12.4 mm stitches.
    let wide = SatinParams { width: 12.0, split_width: 20.0, ..base };
    let split = gen_obj(&satin_line(20.0, wide.clone())).unwrap();
    assert!(stitch_lengths(&split).iter().all(|l| *l <= machine().max_stitch + 1e-6));
    let kept = gen_obj(&satin_line(20.0, SatinParams { keep_long: true, ..wide })).unwrap();
    let longest = stitch_lengths(&kept).into_iter().fold(0.0, f64::max);
    assert!(longest > 12.0, "{longest}");
}

/// FS-17: gradient density for satin (start to end of the column) and fill (first to last row).
#[test]
fn k2_gradient_density() {
    let grad = k2_grad(1.0, 3.0);
    let s = gen_obj(&satin_line(
        30.0,
        SatinParams { width: 4.0, density_profile: grad.clone(), auto_spacing: false, ..Default::default() },
    ))
    .unwrap();
    let pts = needles(&s);
    let first = pts.iter().filter(|q| q.x < 10.0).count() as f64;
    let last = pts.iter().filter(|q| q.x > 20.0).count() as f64;
    assert!(first / last > 1.7, "{first} vs {last}");
    // Sewn backwards (pinned entry at the end) the gradient stays where it was drawn.
    let mut o =
        satin_line(30.0, SatinParams { width: 4.0, density_profile: grad.clone(), ..Default::default() });
    o.entry = Some(p(30.0, 0.0));
    let r = gen_obj(&o).unwrap();
    let pts = needles(&r);
    assert!(pts[0].x > 25.0, "starts at the pinned end");
    let first = pts.iter().filter(|q| q.x < 10.0).count() as f64;
    let last = pts.iter().filter(|q| q.x > 20.0).count() as f64;
    assert!(first / last > 1.7, "reversed: {first} vs {last}");
    // Fill: rows open up from the first row to the last.
    let shape = Shape::Path { path: Path::rect(0.0, 0.0, 30.0, 30.0) };
    let mut f = Object::new(
        shape,
        StitchKind::Fill(FillParams { angle_deg: 0.0, density_profile: grad, ..Default::default() }),
        0,
    );
    f.underlay = Underlay::None;
    let s = gen_obj(&f).unwrap();
    let rows = |lo: f64, hi: f64| {
        let mut ys: Vec<i64> = needles(&s)
            .iter()
            .filter(|q| q.y > lo && q.y < hi)
            .map(|q| (q.y * 1000.0).round() as i64)
            .collect();
        ys.sort();
        ys.dedup();
        ys.len() as f64
    };
    assert!(rows(0.0, 10.0) / rows(20.0, 30.0) > 1.7, "{} vs {}", rows(0.0, 10.0), rows(20.0, 30.0));
    assert!(s.stitches.iter().all(|c| c.kind == CmdKind::Stitch), "no jumps");
}

/// FS-02: random offset breaks the needle-point grid, reproducibly per object id.
#[test]
fn k2_random_offset() {
    let shape = Shape::Path { path: Path::rect(0.0, 0.0, 30.0, 20.0) };
    let mk = |r: f64, id: u128| {
        let mut o = Object::new(
            shape.clone(),
            StitchKind::Fill(FillParams { angle_deg: 0.0, random_offset: r, ..Default::default() }),
            0,
        );
        o.underlay = Underlay::None;
        o.id = kasnak_core::ObjectId::from_u128(id);
        gen_obj(&o).unwrap()
    };
    let on_grid = |s: &ObjectStitches| {
        // Interior points on the stagger-4 grid of a 4 mm stitch: x = m · 1.0.
        let pts: Vec<Point> = needles(s).into_iter().filter(|q| q.x > 1.0 && q.x < 29.0).collect();
        pts.iter().filter(|q| (q.x - q.x.round()).abs() < 1e-6).count() as f64 / pts.len() as f64
    };
    assert!(on_grid(&mk(0.0, 1)) > 0.95);
    assert!(on_grid(&mk(1.0, 1)) < 0.2);
    assert_eq!(mk(1.0, 7).stitches, mk(1.0, 7).stitches);
    assert_ne!(mk(1.0, 7).stitches, mk(1.0, 8).stitches);
    assert_coverage("random offset", &shape, &mk(1.0, 3), 0.35);
}

/// Direction of the stitches near `at` (median of segment angles within `r`, axial degrees).
fn direction_near(s: &ObjectStitches, at: Point, r: f64, min_len: f64) -> f64 {
    let mut angles: Vec<f64> = segments(s)
        .into_iter()
        .filter(|(a, b)| a.lerp(*b, 0.5).dist(at) < r && a.dist(*b) > min_len)
        .map(|(a, b)| (b.y - a.y).k_atan2(b.x - a.x).to_degrees().rem_euclid(180.0))
        .collect();
    angles.sort_by(f64::total_cmp);
    angles.get(angles.len() / 2).copied().unwrap_or(f64::NAN)
}

/// IN-09: one angle line = fixed angle; two lines = blended field (curved fill rows, turning
/// satin) that still covers the shape and stays inside it.
#[test]
fn k2_angle_lines() {
    let shape = Shape::Path { path: Path::rect(0.0, 0.0, 40.0, 24.0) };
    let mut f = Object::new(shape.clone(), StitchKind::Fill(FillParams::default()), 0);
    f.underlay = Underlay::None;
    // One line at 30° = angle_deg 30.
    let (c30, s30d) = (30f64.to_radians().k_cos(), 30f64.to_radians().k_sin());
    f.angle_lines = vec![[p(5.0, 5.0), p(5.0 + c30 * 10.0, 5.0 + s30d * 10.0)]];
    let one = gen_obj(&f).unwrap();
    let mut g = f.clone();
    g.angle_lines.clear();
    g.stitch = StitchKind::Fill(FillParams { angle_deg: 30.0, ..Default::default() });
    let s30 = gen_obj(&g).unwrap();
    assert_eq!(one.stitches.len(), s30.stitches.len());
    for (a, b) in one.stitches.iter().zip(&s30.stitches) {
        assert!(a.pos().dist(b.pos()) < 1e-6);
    }
    // Two lines: 10° on the left, 60° on the right.
    let line = |c: Point, deg: f64| {
        let d = p(deg.to_radians().k_cos(), deg.to_radians().k_sin()) * 8.0;
        [c - d, c + d]
    };
    f.angle_lines = vec![line(p(6.0, 12.0), 10.0), line(p(34.0, 12.0), 60.0)];
    let s = gen_obj(&f).unwrap();
    check_invariants("fill 2 lines", &f, &s, 0.5, &machine());
    assert_coverage("fill 2 lines", &shape, &s, 0.4);
    let dl = direction_near(&s, p(6.0, 12.0), 3.0, 1.0);
    let dr = direction_near(&s, p(34.0, 12.0), 3.0, 1.0);
    assert!((dl - 10.0).abs() < 8.0, "left rows at {dl} deg");
    assert!((dr - 60.0).abs() < 8.0, "right rows at {dr} deg");
    let mid = direction_near(&s, p(20.0, 12.0), 3.0, 1.0);
    assert!(mid > dl + 5.0 && mid < dr - 5.0, "rows turn in between: {mid} deg");
    // Lines on a closed satin shape: the stitches turn the same way.
    let leaf_shape = Shape::Path { path: leaf(40.0, 12.0) };
    let mut sat = Object::new(leaf_shape.clone(), StitchKind::Satin(SatinParams::default()), 0);
    sat.underlay = Underlay::None;
    sat.angle_lines = vec![line(p(-12.0, 0.0), 70.0), line(p(12.0, 0.0), 110.0)];
    let s = gen_obj(&sat).unwrap();
    check_invariants("satin 2 lines", &sat, &s, 1.0, &machine());
    assert_coverage("satin 2 lines", &leaf_shape, &s, 0.4);
    let dl = direction_near(&s, p(-12.0, 0.0), 2.0, 2.0);
    let dr = direction_near(&s, p(12.0, 0.0), 2.0, 2.0);
    assert!((dl - 70.0).abs() < 10.0 && (dr - 110.0).abs() < 10.0, "satin turns {dl} to {dr} deg");
    // Degenerate lines are ignored or fall back without panicking.
    for lines in [
        vec![[p(0.0, 0.0), p(0.0, 0.0)]],
        vec![[p(f64::NAN, 0.0), p(1.0, 1.0)], [p(0.0, 0.0), p(1e9, 0.0)]],
        vec![line(p(20.0, 12.0), 0.0), line(p(20.5, 12.0), 90.0), line(p(21.0, 12.0), 45.0)],
    ] {
        f.angle_lines = lines;
        let s = gen_obj(&f).unwrap();
        check_invariants("fill odd lines", &f, &s, 0.5, &machine());
    }
}

/// D-48: `generate` is version 1; version 2 changes split satin, short stitches, underlay and
/// travel as measured on the reference.
#[test]
fn k2_defaults_v2() {
    // Version 1 (and 0) is exactly `generate`.
    for (_, obj, fab) in legacy_cases_stitch_a().into_iter().step_by(7) {
        let fb = builtin_fabrics()[fab].clone();
        let m = machine();
        let ctx = GenContext { fabric: &fb, machine: &m };
        assert_eq!(fingerprint(&generate(&obj, &ctx)), fingerprint(&generate_with(&obj, &ctx, 1)));
        assert_eq!(fingerprint(&generate(&obj, &ctx)), fingerprint(&generate_with(&obj, &ctx, 0)));
    }
    // Split satin: ceil(len / 7) pieces, split points 37–50 % from the stitch start, no piece
    // above 7 mm.
    for width in [8.0, 10.0, 12.6, 16.0] {
        let sp = SatinParams {
            width,
            pull_comp: 0.0,
            push_comp: Some(0.0),
            auto_spacing: false,
            short_stitches: false,
            split_width: 30.0,
            ..Default::default()
        };
        let s = gen_v(&satin_line(30.0, sp), 2);
        let pts = needles(&s);
        let rail = |q: &Point| (q.y.abs() - width / 2.0).abs() < 1e-6;
        let mut k = 0;
        let mut fracs = Vec::new();
        while k < pts.len() {
            let mut j = k + 1;
            while j < pts.len() && !rail(&pts[j]) {
                j += 1;
            }
            if j >= pts.len() {
                break;
            }
            let pieces = j - k;
            let len = pts[k].dist(pts[j]);
            // Pieces stay quantisation-safe: 0.15 mm below the 7.0 mm machine maximum.
            let limit = machine().max_stitch - crate::common::QUANT_MARGIN_V2;
            if len > 1.0 {
                assert_eq!(pieces, (len / limit).ceil() as usize, "width {width}: {pieces} pieces for {len}");
            }
            for w in pts[k..=j].windows(2) {
                assert!(w[0].dist(w[1]) <= limit + 1e-6, "width {width}: piece {}", w[0].dist(w[1]));
            }
            if pieces == 2 {
                fracs.push(pts[k].dist(pts[k + 1]) / len);
            }
            k = j;
        }
        if !fracs.is_empty() {
            let lo = fracs.iter().copied().fold(1.0, f64::min);
            let hi = fracs.iter().copied().fold(0.0, f64::max);
            println!("width {width}: 2-piece split at {lo:.3}..{hi:.3} of the stitch");
            assert!(lo >= 0.37 - 1e-6 && hi <= 0.5 + 1e-6, "{lo} {hi}");
        }
    }
    // Short stitches on a tight curve stop at 78 % (v1: 60 %).
    let ring = Shape::Column {
        rail_a: Path::ellipse(0.0, 0.0, 6.0, 6.0),
        rail_b: Path::ellipse(0.0, 0.0, 1.5, 1.5),
        rungs: vec![],
    };
    let mut o = Object::new(
        ring,
        StitchKind::Satin(SatinParams { pull_comp: 0.0, auto_spacing: false, ..Default::default() }),
        0,
    );
    o.underlay = Underlay::None;
    for (v, depth) in [(1, 0.6), (2, 0.78)] {
        let s = gen_v(&o, v);
        let r: Vec<f64> = needles(&s).iter().map(|q| q.length()).collect();
        let short = r.iter().filter(|x| (**x - (6.0 - depth * 4.5)).abs() < 0.05).count();
        assert!(short > 5, "v{v}: {short} short stitches at {depth}");
    }
    // Satin underlay: zig-zag at 1.25 mm per stitch, 0.25 mm in (v1: 2.0, 0.4).
    let mut wide = satin_line(30.0, SatinParams { width: 6.0, ..Default::default() });
    wide.underlay = Underlay::Auto;
    let (v1, v2) = (gen_v(&wide, 1), gen_v(&wide, 2));
    assert!(v2.stitch_count() > v1.stitch_count() + 15, "{} vs {}", v2.stitch_count(), v1.stitch_count());
    // Fill underlay: edge run 0.5 mm in, then rows; light fills only an edge run.
    let rect = Shape::Path { path: Path::rect(0.0, 0.0, 40.0, 30.0) };
    let mut f = Object::new(rect, StitchKind::Fill(FillParams { angle_deg: 0.0, ..Default::default() }), 0);
    f.underlay = Underlay::Auto;
    let s = gen_v(&f, 2);
    let first: Vec<Point> = needles(&s).into_iter().take(20).collect();
    let on_edge = first
        .iter()
        .filter(|q| {
            let d = q.x.min(40.0 - q.x).min(q.y).min(30.0 - q.y);
            (d - 0.1).abs() < 0.05
        })
        .count();
    assert!(on_edge >= 18, "v2 fill underlay starts with an edge run: {first:?}");
    let underlay_of = |g: &Object, v: u32| {
        let mut h = g.clone();
        h.underlay = Underlay::None;
        gen_v(g, v).stitch_count() - gen_v(&h, v).stitch_count()
    };
    assert!(underlay_of(&f, 2) > 100);
    let mut light = f.clone();
    light.stitch = StitchKind::Fill(FillParams { angle_deg: 0.0, spacing: 1.0, ..Default::default() });
    let (l2, l1) = (underlay_of(&light, 2), underlay_of(&light, 1));
    assert!(l2 < 80 && l1 > 150, "light fill underlay v2 {l2} (edge run) vs v1 {l1}");
}

/// Fuzz: every wave-K2 parameter (and angle lines, defaults versions) with odd values on
/// random shapes never panics, never produces NaN and respects the machine maximum (except
/// satin `keep_long`).
#[test]
fn fuzz_k2_params_never_panic() {
    let m = machine();
    let f = fabric();
    let mut rng = Rng(0xC0FFEE);
    let odd = [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1.0, 0.0, 1e-9, 0.5, 3.0, 1e6, -1e9];
    for case in 0..140 {
        let pick = |rng: &mut Rng| odd[(rng.next() * odd.len() as f64) as usize % odd.len()];
        let r = |rng: &mut Rng, lo: f64, hi: f64| lo + (hi - lo) * rng.next();
        // Shape: random polygons and polylines at different scales.
        let mut path = Path::new();
        for _ in 0..1 + (rng.next() * 2.0) as usize {
            let n = 2 + (rng.next() * 10.0) as usize;
            let scale = [0.3, 5.0, 40.0][(rng.next() * 3.0) as usize % 3];
            let pts: Vec<Point> = (0..n).map(|_| p(rng.next() * scale, rng.next() * scale)).collect();
            path.subpaths.append(&mut Path::polyline(&pts, rng.next() < 0.7).subpaths);
        }
        let profile = |rng: &mut Rng| -> Option<kasnak_core::DensityProfile> {
            if rng.next() < 0.3 {
                return None;
            }
            let n = (rng.next() * 5.0) as usize;
            let stops = (0..n)
                .map(|_| kasnak_core::DensityStop {
                    at: if rng.next() < 0.3 { pick(rng) } else { rng.next() },
                    factor: if rng.next() < 0.3 { pick(rng) } else { r(rng, 0.1, 30.0) },
                })
                .collect();
            Some(kasnak_core::DensityProfile { stops })
        };
        let rough = |rng: &mut Rng| -> Option<kasnak_core::RoughEdge> {
            (rng.next() < 0.5).then(|| kasnak_core::RoughEdge {
                amount: if rng.next() < 0.3 { pick(rng) } else { r(rng, 0.0, 5.0) },
                randomness: if rng.next() < 0.3 { pick(rng) } else { rng.next() },
                sides: [kasnak_core::EdgeSides::Both, kasnak_core::EdgeSides::A, kasnak_core::EdgeSides::B]
                    [(rng.next() * 3.0) as usize % 3],
            })
        };
        let corners = [
            kasnak_core::CornerStyle::Fan,
            kasnak_core::CornerStyle::Mitre,
            kasnak_core::CornerStyle::Cap,
            kasnak_core::CornerStyle::Overlap,
        ];
        let satin = SatinParams {
            spacing: r(&mut rng, -0.1, 2.0),
            width: r(&mut rng, -1.0, 12.0),
            centre_line: rng.next() < 0.4,
            angle_deg: if rng.next() < 0.3 { Some(r(&mut rng, -400.0, 400.0)) } else { None },
            auto_spacing: rng.next() < 0.6,
            pull_comp_sides: (rng.next() < 0.4).then(|| [pick(&mut rng), r(&mut rng, -1.0, 2.0)]),
            push_comp: match (rng.next() * 3.0) as usize {
                0 => None,
                1 => Some(pick(&mut rng)),
                _ => Some(r(&mut rng, 0.0, 3.0)),
            },
            corner: corners[(rng.next() * 4.0) as usize % 4],
            layers: (rng.next() * 255.0) as u8,
            along: rng.next() < 0.25,
            keep_long: rng.next() < 0.25,
            rough_edge: rough(&mut rng),
            density_profile: profile(&mut rng),
            ..Default::default()
        };
        let fill = FillParams {
            angle_deg: r(&mut rng, -400.0, 400.0),
            spacing: r(&mut rng, 0.05, 3.0),
            random_offset: if rng.next() < 0.3 { pick(&mut rng) } else { rng.next() },
            rough_edge: rough(&mut rng),
            density_profile: profile(&mut rng),
            ..Default::default()
        };
        let lines: Vec<[Point; 2]> = (0..(rng.next() * 5.0) as usize)
            .map(|_| {
                if rng.next() < 0.2 {
                    [p(pick(&mut rng), pick(&mut rng)), p(pick(&mut rng), 1.0)]
                } else {
                    [
                        p(r(&mut rng, -10.0, 50.0), r(&mut rng, -10.0, 50.0)),
                        p(r(&mut rng, -10.0, 50.0), r(&mut rng, -10.0, 50.0)),
                    ]
                }
            })
            .collect();
        let version = [0u32, 1, 2, 3, 99][(rng.next() * 5.0) as usize % 5];
        for kind in [StitchKind::Satin(satin.clone()), StitchKind::Fill(fill.clone())] {
            let mut obj = Object::new(Shape::Path { path: path.clone() }, kind.clone(), 0);
            obj.id = kasnak_core::ObjectId::from_u128(case as u128 * 7919);
            obj.angle_lines = lines.clone();
            obj.underlay = if case % 2 == 0 { Underlay::Auto } else { Underlay::None };
            if rng.next() < 0.3 {
                obj.entry = Some(p(r(&mut rng, -10.0, 50.0), r(&mut rng, -10.0, 50.0)));
                obj.exit = Some(p(r(&mut rng, -10.0, 50.0), r(&mut rng, -10.0, 50.0)));
            }
            match generate_with(&obj, &GenContext { fabric: &f, machine: &m }, version) {
                Ok(s) => {
                    let name = format!("case {case} {} v{version}", kind.name());
                    assert_eq!(s.stitches[0].kind, CmdKind::Stitch, "{name}");
                    assert!(s.stitches.iter().all(|c| c.x.is_finite() && c.y.is_finite()), "{name}: NaN");
                    let keep_long = matches!(&kind, StitchKind::Satin(p) if p.keep_long);
                    if !keep_long {
                        let lens = stitch_lengths(&s);
                        assert!(lens.iter().all(|&l| l <= m.max_stitch + 1e-6), "{name}: long stitch");
                    }
                }
                Err(Error::Invalid(_)) => {}
                Err(e) => panic!("case {case} {}: unexpected error {e}", kind.name()),
            }
        }
    }
}

/// Largest distance outside the shape of any point along the stitches (5 samples per
/// segment).
fn segments_outside(s: &ObjectStitches, path: &Path) -> (f64, Point) {
    let polys = kasnak_geom::polygons_from_path(path, 0.02);
    let mut worst = (0.0, Point::ZERO);
    for (a, b) in segments(s) {
        for k in 0..=4 {
            let q = a.lerp(b, k as f64 / 4.0);
            if !kasnak_geom::polygon::contains(&polys, q) {
                let d = kasnak_geom::polygon::boundary_distance(&polys, q);
                if d > worst.0 {
                    worst = (d, q);
                }
            }
        }
    }
    worst
}

/// A band along an arc (C stroke).
fn arc_band(r_out: f64, r_in: f64, a0: f64, a1: f64) -> Path {
    let n = 48;
    let mut pts: Vec<Point> = (0..=n)
        .map(|i| {
            let a = a0 + (a1 - a0) * i as f64 / n as f64;
            p(r_out * a.k_cos(), r_out * a.k_sin())
        })
        .collect();
    pts.extend((0..=n).rev().map(|i| {
        let a = a0 + (a1 - a0) * i as f64 / n as f64;
        p(r_in * a.k_cos(), r_in * a.k_sin())
    }));
    Path::polyline(&pts, true)
}

/// IN-09: with angle lines the stitches stay inside concave shapes (the rows are curves; the
/// stitches follow them where a straight stitch would cut a corner).
#[test]
fn k2_angle_lines_stay_inside_concave_shapes() {
    let line = |c: Point, deg: f64, l: f64| {
        let d = p(deg.to_radians().k_cos(), deg.to_radians().k_sin()) * l;
        [c - d, c + d]
    };
    let cases: Vec<(&str, Path, Vec<[Point; 2]>)> = vec![
        (
            "c_stroke",
            arc_band(15.0, 11.0, 0.6, 5.7),
            vec![line(p(-9.0, 0.0), 20.0, 6.0), line(p(9.0, 0.0), 110.0, 6.0)],
        ),
        ("ring", ring_path(), vec![line(p(-10.0, 0.0), 0.0, 5.0), line(p(10.0, 0.0), 90.0, 5.0)]),
        (
            "star",
            star(0.0, 0.0, 20.0, 8.0, 5),
            vec![line(p(-12.0, 0.0), 30.0, 5.0), line(p(12.0, 0.0), 120.0, 5.0)],
        ),
    ];
    for (name, path, lines) in cases {
        for (kname, kind, tol) in [
            ("satin", StitchKind::Satin(SatinParams { pull_comp: 0.0, ..Default::default() }), 0.3),
            ("fill", StitchKind::Fill(FillParams { pull_comp: 0.0, ..Default::default() }), 0.3),
        ] {
            let mut o = Object::new(Shape::Path { path: path.clone() }, kind, 0);
            o.angle_lines = lines.clone();
            for ul in [Underlay::None, Underlay::Auto] {
                o.underlay = ul.clone();
                let s = gen_obj(&o).unwrap();
                let (d, at) = segments_outside(&s, &path);
                println!(
                    "{kname} {name} {ul:?}: {} stitches, worst outside {d:.3} at {at:?}",
                    s.stitch_count()
                );
                assert!(d <= tol, "{kname} {name} {ul:?}: {d} mm outside at {at:?}");
            }
        }
    }
}

/// Release probe: fixed-angle satin with legacy vs new default parameters (best of 5).
#[test]
#[ignore]
fn probe_fixed_angle_defaults() {
    let wave: Vec<Point> =
        (0..=4000).map(|i| p(i as f64 * 0.25, 8.0 * (i as f64 * 0.25 / 12.0).k_sin())).collect();
    for (name, shape) in [
        ("star", Shape::Path { path: star(0.0, 0.0, 150.0, 60.0, 5) }),
        ("wave", Shape::Path { path: Path::polyline(&wave, false) }),
    ] {
        for legacy in [true, false] {
            let sp = if legacy {
                SatinParams {
                    width: 4.0,
                    angle_deg: Some(30.0),
                    auto_spacing: false,
                    push_comp: Some(0.0),
                    ..Default::default()
                }
            } else {
                SatinParams { width: 4.0, angle_deg: Some(30.0), ..Default::default() }
            };
            let obj = Object::new(shape.clone(), StitchKind::Satin(sp), 0);
            let mut best = std::time::Duration::MAX;
            let mut n = 0;
            for _ in 0..5 {
                let t = std::time::Instant::now();
                n = gen_obj(&obj).unwrap().stitch_count();
                best = best.min(t.elapsed());
            }
            println!("{name} legacy={legacy}: {n} stitches, best {best:?}");
        }
    }
}

/// Numbers for the wave-K2 report: `cargo test -p kasnak-stitch -- --ignored report_k2 --nocapture`.
#[test]
#[ignore]
fn report_k2_numbers() {
    for width in [2.0, 8.0] {
        let legacy = SatinParams { width, auto_spacing: false, push_comp: Some(0.0), ..Default::default() };
        let new = SatinParams { width, ..Default::default() };
        let mut row = format!("satin line 50 mm, width {width} (+0.4 pull):");
        for (label, sp) in [("legacy", legacy), ("defaults", new)] {
            for v in [1, 2] {
                let s = gen_v(&satin_line(50.0, sp.clone()), v);
                row += &format!(" {label} v{v} {} st;", s.stitch_count());
            }
        }
        println!("{row}");
    }
    let mut f = Object::new(
        Shape::Path { path: Path::rect(0.0, 0.0, 50.0, 30.0) },
        StitchKind::Fill(FillParams::default()),
        0,
    );
    f.underlay = Underlay::Auto;
    println!(
        "fill 50x30 with auto underlay: v1 {} st, v2 {} st",
        gen_v(&f, 1).stitch_count(),
        gen_v(&f, 2).stitch_count()
    );
    let mut s = satin_line(50.0, SatinParams { width: 6.0, ..Default::default() });
    s.underlay = Underlay::Auto;
    println!(
        "satin 6 mm line with auto underlay: v1 {} st, v2 {} st",
        gen_v(&s, 1).stitch_count(),
        gen_v(&s, 2).stitch_count()
    );
}

/// Largest distance from a point of a satin border loop (0.15 mm inside its rails) to the
/// nearest stitch, sampled every `step` mm.
fn loop_gap(s: &ObjectStitches, ring: &[Point], half: f64, step: f64) -> f64 {
    loop_gap_at(s, ring, half, step).0
}

fn loop_gap_at(s: &ObjectStitches, ring: &[Point], half: f64, step: f64) -> (f64, Point) {
    let idx = SegmentIndex::new(segments(s));
    let b = kasnak_core::Rect::from_points(ring.iter().copied()).inflate(half);
    let mut worst = (0.0, Point::ZERO);
    let mut y = b.min.y;
    while y < b.max.y {
        let mut x = b.min.x;
        while x < b.max.x {
            let q = p(x, y);
            if kasnak_geom::polyline::dist_point_polyline(q, ring, true) < half - 0.15 {
                let g = idx.nearest(q, 5.0).map_or(f64::INFINITY, |n| n.1);
                if g > worst.0 {
                    worst = (g, q);
                }
            }
            x += step;
        }
        y += step;
    }
    worst
}

/// D-48 (v2): a lettering "O" (40 mm, weight 3: a 7 mm border loop) keeps its inner band
/// covered (fewer short stitches) and its outer rail dense; every stitch stays
/// quantisation-safe below the machine maximum.
#[test]
fn k2_v2_letter_o_coverage_and_quantisation() {
    let path = Path::ellipse(0.0, 0.0, 300.0 * 40.0 / 700.0, 360.0 * 40.0 / 700.0);
    let ring = path.flatten(0.02).remove(0).points;
    let mut o = Object::new(
        Shape::Path { path },
        StitchKind::Satin(SatinParams { width: 7.0, centre_line: true, ..Default::default() }),
        0,
    );
    o.underlay = Underlay::None;
    let (g1, (g2, at)) =
        (loop_gap(&gen_v(&o, 1), &ring, 3.5, 0.2), loop_gap_at(&gen_v(&o, 2), &ring, 3.5, 0.2));
    let d = kasnak_geom::polyline::dist_point_polyline(at, &ring, true);
    println!(
        "letter O worst gap: v1 {g1:.3}, v2 {g2:.3} at {at:?}, {d:.2} mm from the centre line, |p| {:.2}",
        at.length()
    );
    assert!(g2 < 0.235 && g2 < g1, "v1 {g1}, v2 {g2}");
    // Quantisation-safe stitches in v2 (machine formats round to 0.1 mm).
    let limit = machine().max_stitch - crate::common::QUANT_MARGIN_V2 + 1e-9;
    o.underlay = Underlay::Auto;
    let mut f = Object::new(
        Shape::Path { path: star(0.0, 0.0, 30.0, 12.0, 5) },
        StitchKind::Fill(FillParams::default()),
        0,
    );
    f.underlay = Underlay::Auto;
    let wide = satin_line(30.0, SatinParams { width: 13.6, pull_comp: 0.0, ..Default::default() });
    for (name, obj) in [("O", &o), ("fill", &f), ("wide satin", &wide)] {
        let longest = stitch_lengths(&gen_v(obj, 2)).into_iter().fold(0.0, f64::max);
        assert!(longest <= limit, "{name}: {longest}");
    }
}

/// Same-rail spacing of a satin arc (centre line of radius `r`): (centre, inner rail, outer
/// rail, inner rail median gap) in mm. Rail values are the mean spacing (rail arc length per
/// hole) of needle points within 0.05 mm of the rail (pull compensation 0); the centre value
/// is 2 × the centre arc length per stitch.
fn arc_spacing(s: &ObjectStitches, r: f64, width: f64, arc: f64) -> (f64, f64, f64, f64) {
    let pts = needles(s);
    let (rin, rout) = (r - width / 2.0, r + width / 2.0);
    let angles = |rad: f64| -> Vec<f64> {
        let mut a: Vec<f64> =
            pts.iter().filter(|q| (q.length() - rad).abs() < 0.05).map(|q| q.y.k_atan2(q.x)).collect();
        a.sort_by(f64::total_cmp);
        a.dedup_by(|x, y| (*x - *y).abs() < 1e-9);
        a
    };
    let rail = |rad: f64| -> f64 { rad * arc / angles(rad).len().max(1) as f64 };
    let median = |rad: f64| -> f64 {
        let a = angles(rad);
        let mut d: Vec<f64> = a.windows(2).map(|w| (w[1] - w[0]) * rad).collect();
        d.sort_by(f64::total_cmp);
        d.get(d.len() / 2).copied().unwrap_or(f64::NAN)
    };
    // Full stitches cross the centre circle once each.
    let crossings = segments(s).iter().filter(|(a, b)| (a.length() - r) * (b.length() - r) < 0.0).count();
    (2.0 * r * arc / crossings.max(1) as f64, rail(rin), rail(rout), median(rin))
}

/// D-48 (v2): wide satin in a tight turn keeps the reference spacing: centre and outer rail
/// like the reference (outer ≤ 1.25 × centre) and the inner rail at least ~0.22 mm.
#[test]
fn k2_v2_wide_tight_turn() {
    let (r, width, arc) = (13.5, 9.0, std::f64::consts::PI);
    let centre: Vec<Point> = (0..=180)
        .map(|i| {
            let a = arc * i as f64 / 180.0;
            p(r * a.k_cos(), r * a.k_sin())
        })
        .collect();
    let mut o = Object::new(
        Shape::Path { path: Path::polyline(&centre, false) },
        StitchKind::Satin(SatinParams { width, pull_comp: 0.0, push_comp: Some(0.0), ..Default::default() }),
        0,
    );
    o.underlay = Underlay::None;
    for v in [1, 2] {
        let s = gen_v(&o, v);
        let (c, i, out, im) = arc_spacing(&s, r, width, arc);
        println!(
            "wide turn v{v}: {} stitches, centre {c:.3}, inner rail {i:.3} (median gap {im:.3}), outer rail {out:.3}",
            s.stitch_count()
        );
        if v == 2 {
            // Nominal same-rail spacing at a 9 mm stitch: 0.40 × 0.78.
            let nominal = 0.4 * 0.78;
            assert!(i >= 0.22, "inner rail {i}");
            assert!(out <= 1.26 * nominal && c >= 0.9 * nominal, "centre {c}, outer {out}");
        }
    }
}
