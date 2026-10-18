//! Cross-generator invariant tests: every stitch kind on a set of shapes.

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
            p(cx + r * a.cos(), cy + r * a.sin())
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
        gen_obj(&Object::new(Shape::Path { path: path.clone() }, StitchKind::Run(RunParams::default()), 0))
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
            p(r * a.cos(), r * a.sin())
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
        let t = std::time::Instant::now();
        let s = gen_with(&obj, &m, &f).unwrap();
        let el = t.elapsed();
        println!("{name}: {} stitches in {el:?}", s.stitch_count());
        assert!(
            el.as_secs_f64() * 1000.0 < 50.0 * (s.stitch_count() as f64 / 20_000.0).max(1.0),
            "{name}: {el:?}"
        );
    }
    // Fixed-angle satin: a closed shape (scan satin), a long wavy line and a big loop.
    let wave: Vec<Point> =
        (0..=4000).map(|i| p(i as f64 * 0.25, 8.0 * (i as f64 * 0.25 / 12.0).sin())).collect();
    let circle: Vec<Point> = (0..720)
        .map(|i| {
            let a = i as f64 / 720.0 * std::f64::consts::TAU;
            p(100.0 * a.cos(), 100.0 * a.sin())
        })
        .collect();
    for (name, shape, centre_line) in [
        ("satin 30deg star", Shape::Path { path: star(0.0, 0.0, 150.0, 60.0, 5) }, false),
        ("satin 30deg wave", Shape::Path { path: Path::polyline(&wave, false) }, false),
        ("satin 30deg loop", Shape::Path { path: Path::polyline(&circle, true) }, true),
    ] {
        let sp = SatinParams { width: 4.0, angle_deg: Some(30.0), centre_line, ..Default::default() };
        let obj = Object::new(shape, StitchKind::Satin(sp), 0);
        let t = std::time::Instant::now();
        let s = gen_with(&obj, &m, &f).unwrap();
        let el = t.elapsed();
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
        pts.push(p(r * a.cos(), -r + r * a.sin()));
    }
    // Lower arc: centre (0, r), from (0, 0) around the right and bottom to the left.
    for i in 1..=80 {
        let a = (-90.0f64).to_radians() + (260.0f64).to_radians() * i as f64 / 80.0;
        pts.push(p(r * a.cos(), r + r * a.sin()));
    }
    pts
}

fn near_circle(r: f64, overlap: f64) -> Vec<Point> {
    let n = 120;
    (0..=n)
        .map(|i| {
            let a = (std::f64::consts::TAU + overlap) * i as f64 / n as f64;
            p(r * a.cos(), r * a.sin())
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
            p(r * a.cos(), r * a.sin())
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
                p(r * a.cos(), r * a.sin())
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
    let x = (d.y.atan2(d.x).to_degrees() - deg).rem_euclid(180.0);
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
                p(r * a.cos(), r * a.sin())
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
                p(x, dy + 3.0 * (x / 40.0 * std::f64::consts::PI).sin())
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
                best = (d, dir.y.atan2(dir.x).to_degrees(), corner);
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
                let slant = (1.05 * spacing / 2.0 / len).atan().to_degrees();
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
