//! Wave Z satin options (D-66): lean, even / straight zig-zag, S-stitch and open zig-zag tops,
//! on straight and curved columns, and every satin source with every option.

use super::*;
use crate::common::Env;
use crate::satin::{Column, SatinFx, SatinOpts, from_centre_line, from_rails, satin_stitches_fx, top_opts};
use kasnak_core::defaults::{builtin_fabrics, builtin_machines};
use kasnak_core::fmath::KMath as _;
use kasnak_core::{Path, SatinParams, SatinTop, SatinZigzag, Shape, Underlay};
use std::f64::consts::PI;

fn p(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

fn env() -> Env {
    Env {
        min_stitch: 0.3,
        max_stitch: 7.0,
        trim_threshold: 2.0,
        spacing_factor: 1.0,
        pull_add: 0.0,
        strength: kasnak_core::UnderlayStrength::Standard,
        version: 1,
    }
}

/// Plain top options: 0.2 mm advance (0.4 mm same rail), nothing else.
fn opts() -> SatinOpts {
    SatinOpts {
        spacing: 0.2,
        pull_abs: 0.0,
        pull_frac: 0.0,
        short_stitches: false,
        split_len: f64::INFINITY,
        min_stitch: 0.3,
        phase: 0.0,
        angle: None,
        parallel: false,
        lean: 0.0,
        zigzag: SatinZigzag::Auto,
        top: SatinTop::Plain,
    }
}

/// 20 mm long, 3 mm wide, sewn +x; rail A at y = 0 (the left of the sewing direction on screen).
fn straight() -> Column {
    from_rails(&[p(0., 0.), p(20., 0.)], &[p(0., 3.), p(20., 3.)], &[], false, false).unwrap()
}

const R: f64 = 15.0;
const W: f64 = 3.0;

/// Half circle of radius 15 (θ 0 → π, i.e. clockwise on screen), 3 mm wide.
fn arc() -> Column {
    let c: Vec<Point> =
        (0..=90).map(|i| PI * i as f64 / 90.0).map(|t| p(R * t.k_cos(), R * t.k_sin())).collect();
    from_centre_line(&c, W, false).unwrap()
}

/// Top stitches of a column the way the generator sews them (lean included).
fn top(col: &Column, o: &SatinOpts) -> Vec<Point> {
    crate::satin::column_sequence_fx(
        col,
        &[],
        o,
        None,
        &env(),
        &SatinFx::NONE,
        &crate::satin::SatinStyle::LEGACY,
    )
}

/// Legs of a plain (two-point-per-crossing) needle list.
fn legs(pts: &[Point]) -> Vec<(Point, Point)> {
    pts.windows(2).map(|w| (w[0], w[1])).collect()
}

/// On the arc: (along, across) of a leg from its inner end to its outer end, in the frame of
/// the leg's midpoint (along = the sewing direction, across = outwards).
fn arc_frame(a: Point, b: Point) -> (f64, f64) {
    let (inner, outer) = if a.length() < b.length() { (a, b) } else { (b, a) };
    let m = inner.lerp(outer, 0.5);
    let th = m.y.k_atan2(m.x);
    let along = p(-th.k_sin(), th.k_cos());
    let radial = p(th.k_cos(), th.k_sin());
    let d = outer - inner;
    (d.dot(along), d.dot(radial))
}

fn dist_to_polyline(q: Point, pts: &[Point]) -> f64 {
    pts.windows(2)
        .map(|w| kasnak_geom::polyline::dist_point_segment(q, w[0], w[1]))
        .fold(f64::INFINITY, f64::min)
}

// ----- zig-zag ------------------------------------------------------------------------------

#[test]
fn even_is_the_old_pattern_exactly() {
    let ring = {
        let o: Vec<Point> =
            (0..90).map(|i| i as f64 * PI / 45.0).map(|t| p(6. * t.k_cos(), 6. * t.k_sin())).collect();
        let i: Vec<Point> =
            (0..90).map(|i| i as f64 * PI / 45.0).map(|t| p(2. * t.k_cos(), 2. * t.k_sin())).collect();
        from_rails(&o, &i, &[], true, false).unwrap()
    };
    let v2 = SatinFx { auto_spacing: true, v2: true, ..SatinFx::NONE };
    for col in [straight(), arc(), ring] {
        for fx in [SatinFx::NONE, v2] {
            let o = SatinOpts { short_stitches: true, split_len: 7.0, ..opts() };
            let even = SatinOpts { zigzag: SatinZigzag::Even, ..o };
            assert_eq!(satin_stitches_fx(&col, &o, &fx), satin_stitches_fx(&col, &even, &fx));
        }
    }
}

#[test]
fn even_legs_slant_equally() {
    let o = SatinOpts { zigzag: SatinZigzag::Even, ..opts() };
    // Straight: every leg, over and back, advances exactly one step.
    let pts = top(&straight(), &o);
    let step = 20.0 / (pts.len() - 1) as f64;
    for (a, b) in legs(&pts) {
        assert!(((b.x - a.x) - step).abs() < 1e-9, "{a:?} {b:?}");
    }
    // Curved: the mean slant of the stitches over equals that of the stitches back.
    let pts = top(&arc(), &o);
    let slant = |odd: usize| {
        let v: Vec<f64> = legs(&pts)
            .iter()
            .enumerate()
            .filter(|(k, _)| k % 2 == odd)
            .map(|(_, (a, b))| {
                // Along offset in the sewing direction (end minus start).
                let (along, _) = arc_frame(*a, *b);
                if a.length() < b.length() { along } else { -along }
            })
            .collect();
        v.iter().sum::<f64>() / v.len() as f64
    };
    let (over, back) = (slant(0), slant(1));
    assert!(over > 0.0 && back > 0.0, "{over} {back}");
    assert!((over - back).abs() < 0.1 * over.max(back), "{over} {back}");
}

#[test]
fn straight_legs_are_square_and_the_return_takes_the_step() {
    let o = SatinOpts { zigzag: SatinZigzag::Straight, ..opts() };
    let pts = top(&straight(), &o);
    assert!(pts.len() > 50);
    for (k, (a, b)) in legs(&pts).into_iter().enumerate() {
        assert!((a.y - b.y).abs() > 2.9, "every stitch crosses the column");
        if k % 2 == 0 {
            assert!((a.x - b.x).abs() < 1e-9, "A → B square: {a:?} {b:?}");
        } else if k + 2 < pts.len() - 1 {
            assert!(((b.x - a.x) - 0.4).abs() < 1e-9, "B → A takes the whole step: {a:?} {b:?}");
        }
    }
    // Square at both ends.
    let n = pts.len();
    assert!(pts[0].dist(p(0., 0.)) < 1e-9 && pts[1].dist(p(0., 3.)) < 1e-9);
    assert!((pts[n - 1].x - 20.0).abs() < 1e-9 && (pts[n - 2].x - 20.0).abs() < 1e-9);
    // Curved: the A → B stitches run straight across (radially), the others slant.
    let pts = top(&arc(), &o);
    for (k, (a, b)) in legs(&pts).into_iter().enumerate() {
        let (along, across) = arc_frame(a, b);
        if k % 2 == 0 {
            assert!(along.abs() < 0.02 * across.abs(), "{k}: {along} {across}");
        } else if k + 2 < pts.len() - 1 {
            assert!(along.abs() > 0.2, "{k}: {along}");
        }
    }
}

// ----- lean -----------------------------------------------------------------------------------

/// Mean along-offset of rail A's end over rail B's end, interior legs of the straight column.
fn mean_offset(pts: &[Point]) -> f64 {
    let v: Vec<f64> = legs(pts)
        .into_iter()
        .filter(|(a, b)| (4.0..16.0).contains(&a.x.min(b.x)))
        .map(|(a, b)| if a.y < b.y { a.x - b.x } else { b.x - a.x })
        .collect();
    v.iter().sum::<f64>() / v.len() as f64
}

#[test]
fn lean_angle_measured_from_needle_points() {
    let lean = 20f64.to_radians();
    let o = SatinOpts { lean, ..opts() };
    let col = straight();
    let pts = top(&col, &o);
    let deg = (mean_offset(&pts) / W).k_atan().to_degrees();
    assert!((deg - 20.0).abs() < 0.3, "{deg}");
    // Needle points stay on the rails.
    assert!(pts.iter().all(|q| q.y.abs() < 1e-9 || (q.y - 3.0).abs() < 1e-9));
    // The ends stay square (no point outside the column).
    assert!(pts.iter().all(|q| (-1e-9..=20.0 + 1e-9).contains(&q.x)));
    assert!(pts[0].dist(p(0., 0.)) < 1e-9);
    // Same slant on screen whichever way or side the column is sewn.
    for c in [col.reversed(), col.swapped(), col.reversed().swapped()] {
        let d = (mean_offset(&top(&c, &o)) / W).k_atan().to_degrees();
        assert!((d - 20.0).abs() < 0.3, "{d}");
    }
    // Negative lean tilts the other way.
    let d = (mean_offset(&top(&col, &SatinOpts { lean: -lean, ..opts() })) / W).k_atan().to_degrees();
    assert!((d + 20.0).abs() < 0.3, "{d}");
}

#[test]
fn lean_on_a_curve() {
    let o = SatinOpts { lean: 15f64.to_radians(), ..opts() };
    let pts = top(&arc(), &o);
    // θ increases while sewing; the outer rail is on the left (screen, y down): it leads.
    let angles: Vec<f64> = legs(&pts)
        .into_iter()
        .filter(|(a, _)| (0.3..PI - 0.3).contains(&a.y.k_atan2(a.x)))
        .map(|(a, b)| {
            let (along, across) = arc_frame(a, b);
            along.k_atan2(across).to_degrees()
        })
        .collect();
    let mean = angles.iter().sum::<f64>() / angles.len() as f64;
    assert!((mean - 15.0).abs() < 1.0, "{mean}");
    for q in &pts {
        let r = q.length();
        assert!((r - (R - W / 2.0)).abs() < 5e-3 || (r - (R + W / 2.0)).abs() < 5e-3, "{r}");
    }
}

#[test]
fn lean_never_exceeds_the_machine_max_or_crosses() {
    // 5 mm wide at 60°: unclamped stitches would be 10 mm.
    let col = from_rails(&[p(0., 0.), p(30., 0.)], &[p(0., 5.), p(30., 5.)], &[], false, false).unwrap();
    let pts = top(&col, &SatinOpts { lean: 60f64.to_radians(), ..opts() });
    for (a, b) in legs(&pts) {
        assert!(a.dist(b) <= 7.0 + 1e-9, "{}", a.dist(b));
    }
    // Tight curve (inner radius 2 mm) at 45°: needle points advance on each rail, no crossing.
    let c: Vec<Point> =
        (0..=60).map(|i| PI * i as f64 / 60.0).map(|t| p(4. * t.k_cos(), 4. * t.k_sin())).collect();
    let col = from_centre_line(&c, 4.0, false).unwrap();
    let pts = top(&col, &SatinOpts { lean: 45f64.to_radians(), ..opts() });
    for rail in [0, 1] {
        let th: Vec<f64> = pts
            .iter()
            .skip(rail)
            .step_by(2)
            .map(|q| q.y.k_atan2(q.x))
            .map(|t| if t < -PI / 2.0 { t + 2.0 * PI } else { t })
            .collect();
        for w in th.windows(2) {
            assert!(w[1] >= w[0] - 1e-9, "rail {rail} goes back: {w:?}");
        }
    }
}

// ----- tops -------------------------------------------------------------------------------------

#[test]
fn s_stitch_shape_and_coverage() {
    let o = SatinOpts { top: SatinTop::SStitch, ..opts() };
    let plain = top(&straight(), &opts());
    let pts = top(&straight(), &o);
    // Two inner points per crossing except the first and last (the S grows from the ends).
    assert!(pts.len() > 2 * plain.len(), "{} vs {}", pts.len(), plain.len());
    // Every rail point is followed by two inner points: back (−h) then forward (+h) along
    // the column, seen from rail A.
    let mut checked = 0;
    for k in 0..pts.len().saturating_sub(3) {
        let (a, x1, x2, b) = (pts[k], pts[k + 1], pts[k + 2], pts[k + 3]);
        if a.y.abs() < 1e-9 && (b.y - 3.0).abs() < 1e-9 && x1.y > 0.0 && x1.y < 3.0 && a.x > 3.0 && a.x < 17.0
        {
            let base = |q: Point| a.x + (b.x - a.x) * q.y / 3.0;
            // The shift is perpendicular to the (slightly slanted) stitch: ±w/6 within 0.01 mm along x.
            assert!((x1.x - base(x1) + 0.5).abs() < 0.01, "back by w/6: {a:?} {x1:?} {b:?}");
            assert!((x2.x - base(x2) - 0.5).abs() < 0.01, "forward by w/6: {a:?} {x2:?} {b:?}");
            checked += 1;
        }
    }
    assert!(checked > 20, "{checked}");
    // All inside the column.
    assert!(pts.iter().all(|q| (-1e-9..=20.0 + 1e-9).contains(&q.x) && (-1e-9..=3.0 + 1e-9).contains(&q.y)));
    // Covered like plain satin: the gaps between stitches (worst and mean distance from a
    // point of the column to the nearest stitch) are no larger than plain satin's.
    let grid: Vec<Point> = (0..=80)
        .flat_map(|i| (0..=12).map(move |j| p(1.0 + 18.0 * i as f64 / 80.0, 0.1 + 2.8 * j as f64 / 12.0)))
        .collect();
    let (gs, gp) = (gaps(&grid, &pts), gaps(&grid, &plain));
    assert!(gs.0 <= gp.0 + 0.01 && gs.1 <= gp.1 * 1.05, "S {gs:?} plain {gp:?}");
    // Curved column: covered too.
    let pts = top(&arc(), &o);
    let plain = top(&arc(), &opts());
    let grid: Vec<Point> = (0..=60)
        .flat_map(|i| {
            (0..=12).map(move |j| {
                let (t, r) = (0.3 + (PI - 0.6) * i as f64 / 60.0, R - 1.4 + 2.8 * j as f64 / 12.0);
                p(r * t.k_cos(), r * t.k_sin())
            })
        })
        .collect();
    let (gs, gp) = (gaps(&grid, &pts), gaps(&grid, &plain));
    assert!(gs.0 <= gp.0 + 0.01 && gs.1 <= gp.1 * 1.05, "S {gs:?} plain {gp:?}");
}

/// (worst, mean) distance from the sample points to the nearest stitch.
fn gaps(grid: &[Point], pts: &[Point]) -> (f64, f64) {
    let d: Vec<f64> = grid.iter().map(|q| dist_to_polyline(*q, pts)).collect();
    (d.iter().copied().fold(0.0, f64::max), d.iter().sum::<f64>() / d.len() as f64)
}

/// Share of sample points of the straight column farther than 0.3 mm from any stitch.
fn open_share(pts: &[Point]) -> f64 {
    let mut open = 0;
    let mut n = 0;
    for i in 0..=40 {
        for j in 0..=10 {
            let q = p(2.0 + 16.0 * i as f64 / 40.0, 0.1 + 2.8 * j as f64 / 10.0);
            n += 1;
            if dist_to_polyline(q, pts) > 0.3 {
                open += 1;
            }
        }
    }
    open as f64 / n as f64
}

#[test]
fn open_zigzag_top_shows_the_cloth() {
    let sp = SatinParams { spacing: 2.0, top: SatinTop::Zigzag, ..SatinParams::default() };
    let o = top_opts(&sp, &env());
    assert!((o.spacing - 2.0).abs() < 1e-12, "consecutive stitches `spacing` apart");
    assert!(!crate::satin::satin_style(&sp, &env(), 0).auto_spacing, "the typed spacing is kept");
    let plain = top_opts(&SatinParams { top: SatinTop::Plain, ..sp.clone() }, &env());
    assert!((plain.spacing - 1.0).abs() < 1e-12);
    let o = SatinOpts { short_stitches: false, pull_abs: 0.0, ..o };
    let pts = top(&straight(), &o);
    for (a, b) in legs(&pts) {
        assert!((a.y - b.y).abs() > 2.9, "every stitch spans the column");
        assert!((b.x - a.x - 2.0).abs() < 1e-9, "{a:?} {b:?}");
    }
    assert!(open_share(&pts) > 0.4, "{}", open_share(&pts));
    // Plain satin at the default density covers everything.
    assert_eq!(open_share(&top(&straight(), &opts())), 0.0);
    // Curved: needle points on the rails, the column open.
    let pts = top(&arc(), &o);
    for q in &pts {
        let r = q.length();
        assert!((r - (R - W / 2.0)).abs() < 5e-3 || (r - (R + W / 2.0)).abs() < 5e-3, "{r}");
    }
    let far = (0..=60)
        .map(|i| 0.3 + (PI - 0.6) * i as f64 / 60.0)
        .filter(|t| dist_to_polyline(p(R * t.k_cos(), R * t.k_sin()), &pts) > 0.3)
        .count();
    assert!(far > 10, "{far}");
}

// ----- every source, every option ---------------------------------------------------------------

fn ctx_gen(obj: &Object, version: u32) -> Result<ObjectStitches> {
    let (f, m) = (builtin_fabrics().remove(0), builtin_machines().remove(0));
    generate_with(obj, &GenContext { fabric: &f, machine: &m }, version)
}

fn sources() -> Vec<(&'static str, Shape, SatinParams)> {
    let d = SatinParams::default();
    let zig = Path::polyline(&[p(0., 0.), p(20., 0.), p(25., 15.), p(45., 10.)], false);
    let wave: Vec<Point> = (0..=80).map(|i| i as f64 * 0.5).map(|x| p(x, 6.0 * (x / 6.0).k_sin())).collect();
    vec![
        ("closed bar", Shape::Path { path: Path::rect(0., 0., 40., 4.) }, d.clone()),
        (
            "ring",
            Shape::Path {
                path: {
                    let mut r = Path::ellipse(0., 0., 15., 15.);
                    r.subpaths.extend(Path::ellipse(0., 0., 11., 11.).subpaths);
                    r
                },
            },
            d.clone(),
        ),
        ("line with corners", Shape::Path { path: zig.clone() }, SatinParams { width: 4.0, ..d.clone() }),
        (
            "mitred corners",
            Shape::Path { path: zig.clone() },
            SatinParams { width: 4.0, corner: kasnak_core::CornerStyle::Mitre, ..d.clone() },
        ),
        (
            "capped corners",
            Shape::Path { path: zig },
            SatinParams { width: 4.0, corner: kasnak_core::CornerStyle::Cap, ..d.clone() },
        ),
        (
            "border loop",
            Shape::Path { path: Path::ellipse(0., 0., 20., 12.) },
            SatinParams { centre_line: true, ..d.clone() },
        ),
        (
            "wide wave (split)",
            Shape::Path { path: Path::polyline(&wave, false) },
            SatinParams { width: 9.0, ..d.clone() },
        ),
        (
            "rails",
            Shape::Column {
                rail_a: Path::polyline(&[p(0., 0.), p(30., 2.), p(50., 0.)], false),
                rail_b: Path::polyline(&[p(0., 5.), p(30., 6.), p(50., 5.)], false),
                rungs: vec![],
            },
            d.clone(),
        ),
        (
            "rails, fixed angle",
            Shape::Column {
                rail_a: Path::polyline(&[p(0., 0.), p(50., 0.)], false),
                rail_b: Path::polyline(&[p(0., 5.), p(50., 5.)], false),
                rungs: vec![],
            },
            SatinParams { angle_deg: Some(30.0), ..d.clone() },
        ),
        (
            "closed, fixed angle",
            Shape::Path { path: Path::rect(0., 0., 30., 6.) },
            SatinParams { angle_deg: Some(60.0), ..d.clone() },
        ),
        ("raised", Shape::Path { path: Path::rect(0., 0., 40., 4.) }, SatinParams { layers: 2, ..d.clone() }),
    ]
}

/// A named change of the satin settings.
type SatinOption = (&'static str, fn(&mut SatinParams));

fn options() -> Vec<SatinOption> {
    vec![
        ("lean", |p| p.lean_deg = 15.0),
        ("even", |p| p.zigzag = SatinZigzag::Even),
        ("straight", |p| p.zigzag = SatinZigzag::Straight),
        ("s-stitch", |p| p.top = SatinTop::SStitch),
        ("open zig-zag", |p| p.top = SatinTop::Zigzag),
        ("all", |p| {
            p.lean_deg = -25.0;
            p.zigzag = SatinZigzag::Straight;
            p.top = SatinTop::SStitch;
        }),
    ]
}

#[test]
fn every_source_sews_with_every_option() {
    let max = builtin_machines().remove(0).max_stitch;
    for version in [1, 4] {
        for (name, shape, base) in sources() {
            let obj = |sp: SatinParams| {
                let mut o = Object::new(shape.clone(), StitchKind::Satin(sp), 0);
                o.underlay = Underlay::Auto;
                o
            };
            let plain = ctx_gen(&obj(base.clone()), version).unwrap_or_else(|e| panic!("{name}: {e}"));
            let bounds = plain.bounds().inflate(1.0);
            for (opt, set) in options() {
                let mut sp = base.clone();
                set(&mut sp);
                let s = ctx_gen(&obj(sp.clone()), version).unwrap_or_else(|e| panic!("{name} / {opt}: {e}"));
                let cmds: Vec<_> =
                    s.stitches.iter().filter(|c| c.kind == kasnak_core::CmdKind::Stitch).collect();
                assert!(cmds.len() > 10, "{name} / {opt}");
                for c in &cmds {
                    assert!(
                        bounds.contains(c.pos()),
                        "{name} / {opt} v{version}: {:?} outside {bounds:?}",
                        c.pos()
                    );
                }
                for w in cmds.windows(2) {
                    assert!(w[0].pos().dist(w[1].pos()) <= max + 1e-6, "{name} / {opt}: long stitch");
                }
                let fixed = sp.angle_deg.is_some();
                let same = s.stitches == plain.stitches;
                match opt {
                    "even" => assert!(same, "{name}: even = old"),
                    // Lean fades out where a stitch would pass the machine maximum (split satin).
                    "lean" if fixed || name.contains("split") => assert!(same, "{name}: lean ignored"),
                    _ => assert!(!same, "{name} / {opt} v{version}: no effect"),
                }
            }
        }
    }
}

// ----- defaults v5: outline lettering (wave Z, D-66) ---------------------------------------------

/// Needle points more than 0.5 mm outside `obj`'s path, and its trims.
fn outside_and_trims(obj: &Object, version: u32) -> (usize, usize) {
    let s = ctx_gen(obj, version).unwrap();
    let Shape::Path { path } = &obj.shape else { panic!() };
    let polys = kasnak_geom::polygons_from_path(path, 0.02);
    let outside = s
        .stitches
        .iter()
        .filter(|c| c.kind == kasnak_core::CmdKind::Stitch)
        .filter(|c| {
            let q = c.pos();
            !kasnak_geom::polygon::contains(&polys, q)
                && kasnak_geom::polygon::boundary_distance(&polys, q) > 0.5
        })
        .count();
    (outside, s.stitches.iter().filter(|c| c.kind == kasnak_core::CmdKind::Trim).count())
}

#[test]
fn branched_satin_areas_sew_as_lettering_columns_from_v5() {
    // Block letters 12 mm tall with 1.8 mm strokes: T and E branch, so automatic satin needs
    // tatami or several columns.
    let t =
        [p(0., 0.), p(8., 0.), p(8., 1.8), p(4.9, 1.8), p(4.9, 12.), p(3.1, 12.), p(3.1, 1.8), p(0., 1.8)];
    let e = [
        p(0., 0.),
        p(6., 0.),
        p(6., 1.8),
        p(1.8, 1.8),
        p(1.8, 5.1),
        p(5., 5.1),
        p(5., 6.9),
        p(1.8, 6.9),
        p(1.8, 10.2),
        p(6., 10.2),
        p(6., 12.),
        p(0., 12.),
    ];
    for letter in [&t[..], &e[..]] {
        let obj = Object::new(
            Shape::Path { path: Path::polyline(letter, true) },
            StitchKind::Satin(SatinParams::default()),
            0,
        );
        assert_ne!(
            ctx_gen(&obj, 5).unwrap().stitches,
            ctx_gen(&obj, 4).unwrap().stitches,
            "lettering from v5"
        );
        assert_eq!(outside_and_trims(&obj, 5), (0, 0), "inside the letter, in one piece");
        // Satin legs: most stitches turn back (zig-zag), unlike tatami rows.
        let s = ctx_gen(&obj, 5).unwrap();
        let pts: Vec<Point> = s.stitches.iter().map(|c| c.pos()).collect();
        let back = pts.windows(3).filter(|w| (w[1] - w[0]).dot(w[2] - w[1]) < 0.0).count();
        assert!(back * 2 > pts.len(), "satin: {back} of {}", pts.len());
    }
}

/// Diagnostic: `KASNAK_OBJECTS=objects.json cargo test -p kasnak-stitch report_fill_ends --
/// --ignored --nocapture` prints how each object's stitching ends (v4 / v5).
#[test]
#[ignore]
fn report_fill_ends() {
    let Ok(file) = std::env::var("KASNAK_OBJECTS") else { return };
    let objects: Vec<Object> = serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap();
    for o in &objects {
        for v in [4, 5] {
            let s = ctx_gen(o, v).unwrap();
            let n = s.stitches.len();
            let tail: Vec<String> = s.stitches[n.saturating_sub(10)..]
                .iter()
                .map(|c| format!("{:?}({:.1},{:.1})", c.kind, c.x, c.y))
                .collect();
            println!("{} v{v} n {n} exit {:?}: {}", o.name, o.exit, tail.join(" "));
        }
    }
}
