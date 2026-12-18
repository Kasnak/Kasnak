//! Kasnak's own objects, sewn by `kasnak-stitch`, rounded to the 0.1 mm steps of machine files and
//! read back. (Whole designs through real DST and VP3 files: `kasnak-engine`'s `tests_recognise`.)

use super::*;
use kasnak_core::defaults::{builtin_fabrics, builtin_machines};
use kasnak_core::{FillParams, Object, Path, RunParams, SatinParams, Shape, StitchKind};
use kasnak_stitch::{GenContext, generate_with};

fn p(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

/// Sew `o` (current defaults) and round every point to 0.1 mm, as machine files do.
fn sew(o: &Object) -> Vec<StitchCmd> {
    let (m, f) = (builtin_machines().remove(0), builtin_fabrics().remove(0));
    let s = generate_with(o, &GenContext { fabric: &f, machine: &m }, kasnak_core::defaults::DEFAULTS_VERSION).unwrap();
    s.stitches
        .iter()
        .map(|c| StitchCmd::new((c.x * 10.0).round() / 10.0, (c.y * 10.0).round() / 10.0, c.kind))
        .collect()
}

fn found(o: &Object) -> Recognised {
    recognise(&sew(o), &Options::default())
}

fn arc(cx: f64, cy: f64, r: f64, a0: f64, a1: f64, n: usize) -> Vec<Point> {
    (0..=n)
        .map(|i| {
            let a = a0 + (a1 - a0) * i as f64 / n as f64;
            p(cx + r * a.cos(), cy + r * a.sin())
        })
        .collect()
}

/// Mean distance from the points of `a` to the polyline `b`.
fn mean_dist(a: &[Point], b: &[Point]) -> f64 {
    a.iter().map(|&q| kasnak_geom::polyline::dist_point_polyline(q, b, false)).sum::<f64>() / a.len() as f64
}

#[test]
fn a_curved_satin_column_comes_back_with_its_rails() {
    let (ra, rb) = (arc(0.0, 0.0, 20.0, 0.2, 1.4, 40), arc(0.0, 0.0, 16.0, 0.2, 1.4, 40));
    let o = Object::new(
        Shape::Column { rail_a: Path::polyline(&ra, false), rail_b: Path::polyline(&rb, false), rungs: vec![] },
        StitchKind::Satin(SatinParams { auto_spacing: false, ..SatinParams::default() }),
        0,
    );
    let r = found(&o);
    eprintln!("{:?}", r.report);
    assert_eq!((r.report.satins, r.report.fills, r.report.kept), (1, 0, 0), "{:?}", r.report);
    let Some(Found::Satin { rail_a, rail_b, spacing, .. }) = r.found.iter().find(|f| matches!(f, Found::Satin { .. }))
    else {
        panic!()
    };
    // Which rail is called A does not matter.
    let (rail_a, rail_b) = if mean_dist(rail_a, &ra) < mean_dist(rail_a, &rb) { (rail_a, rail_b) } else { (rail_b, rail_a) };
    let (da, db) = (mean_dist(rail_a, &ra), mean_dist(rail_b, &rb));
    eprintln!("rail error {da:.3} {db:.3}, spacing {spacing}");
    assert!(da < 0.15 && db < 0.15, "{da} {db}");
    assert!((spacing - 0.4).abs() < 0.08, "{spacing}");
}

#[test]
fn a_fill_with_a_hole_comes_back_as_one_fill() {
    let mut path = Path::rect(0.0, 0.0, 30.0, 20.0);
    path.subpaths.extend(Path::ellipse(15.0, 10.0, 5.0, 4.0).subpaths);
    let params = FillParams { angle_deg: 30.0, ..FillParams::default() };
    let o = Object::new(Shape::Path { path }, StitchKind::Fill(params), 0);
    let r = found(&o);
    eprintln!("{:?}", r.report);
    assert_eq!((r.report.fills, r.report.satins), (1, 0), "{:?}", r.report);
    let Some(Found::Fill { outline, angle_deg, spacing, stitch_length }) =
        r.found.iter().find(|f| matches!(f, Found::Fill { .. }))
    else {
        panic!()
    };
    let area: f64 = outline.iter().map(|q| q.area()).sum();
    eprintln!("area {area:.1} angle {angle_deg} spacing {spacing} stitch {stitch_length}");
    let want = 600.0 - std::f64::consts::PI * 20.0;
    assert!((area - want).abs() < 0.03 * want, "{area} vs {want}");
    assert!((angle_deg - 30.0).abs() < 0.5, "{angle_deg}");
    assert!((spacing - 0.4).abs() < 0.03, "{spacing}");
    assert!((stitch_length - 4.0).abs() < 0.3, "{stitch_length}");
}

#[test]
fn runs_and_triple_runs_come_back() {
    let line = vec![p(0.0, 0.0), p(20.0, 5.0), p(30.0, 25.0)];
    for repeats in [1u8, 3] {
        let params = RunParams { length: 2.5, repeats, ..RunParams::default() };
        let o = Object::new(Shape::Path { path: Path::polyline(&line, false) }, StitchKind::Run(params), 0);
        let r = found(&o);
        eprintln!("{:?}", r.report);
        let Some(Found::Run { path, length, repeats: got, .. }) = r.found.first() else { panic!("{:?}", r.found) };
        assert_eq!(r.found.len(), 1);
        assert_eq!(*got, repeats);
        assert!((length - 2.5).abs() < 0.2, "{length}");
        assert!(mean_dist(path, &line) < 0.06);
    }
}

#[test]
#[ignore]
fn dump_fill_passes() {
    let mut path = Path::rect(0.0, 0.0, 30.0, 20.0);
    path.subpaths.extend(Path::ellipse(15.0, 10.0, 5.0, 4.0).subpaths);
    let params = FillParams { angle_deg: 30.0, ..FillParams::default() };
    let o = Object::new(Shape::Path { path }, StitchKind::Fill(params), 0);
    let s = sew(&o);
    let seqs = trace::sequences(&s);
    let nodes = trace::fold(&seqs[1]);
    let passes = trace::passes(&nodes);
    for (i, ps) in passes.iter().enumerate().take(140) {
        let d = ps.end(&nodes) - ps.start(&nodes);
        eprintln!("{i} nodes {}..{} len {:.2} ang {:.1} from ({:.1},{:.1})", ps.a, ps.b, ps.len(&nodes), d.y.atan2(d.x).to_degrees(), ps.start(&nodes).x, ps.start(&nodes).y);
    }
}
