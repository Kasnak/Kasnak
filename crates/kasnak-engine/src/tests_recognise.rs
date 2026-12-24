//! D-118: Kasnak's own designs are exported to DST and VP3, imported, converted to objects and
//! compared with the objects they were made from. `measure_round_trips` (ignored) prints the
//! numbers of the pull request and, with `KASNAK_D118_OUT=<folder>`, writes its pictures.

use super::*;
use kasnak_core::{Affine, Path};
use kasnak_geom::Polygon;
use std::collections::HashSet;

const QA: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/qa/designs/");

fn load(path: &str) -> Engine {
    let mut e = Engine::new();
    e.load_kas(&std::fs::read(path).unwrap_or_else(|_| panic!("{path}"))).unwrap();
    e
}

fn qa(name: &str) -> Engine {
    load(&format!("{QA}{name}.kas"))
}

/// `a` written as `format` and read into a new design (stitches only).
fn imported(a: &mut Engine, format: Format) -> Engine {
    let bytes = a.export(format).unwrap();
    let mut b = Engine::new();
    b.import_machine_file(&format!("design.{}", format.extension()), &bytes).unwrap();
    b
}

fn convert(b: &mut Engine) -> ConvertStitchesResult {
    let r = b.convert_stitches(&[]).unwrap();
    b.apply(Command::Batch { commands: r.commands.clone(), label: CONVERT_STITCHES_LABEL.into() }).unwrap();
    r
}

fn drops(p: &StitchPattern) -> impl Iterator<Item = Point> + '_ {
    p.commands.iter().filter(|c| c.kind == CmdKind::Stitch).map(|c| c.pos())
}

fn centre(p: &StitchPattern) -> Point {
    Rect::from_points(drops(p)).center()
}

/// Cells of 0.25 mm the thread covers (drawn about 0.5 mm wide), moved by `shift`.
fn cover(p: &StitchPattern, shift: Point) -> HashSet<(i64, i64)> {
    const CELL: f64 = 0.25;
    let mut out = HashSet::new();
    let mut last: Option<Point> = None;
    for c in &p.commands {
        let q = c.pos() + shift;
        match c.kind {
            CmdKind::Stitch => {
                if let Some(a) = last {
                    let n = (a.dist(q) / (0.5 * CELL)).ceil().max(1.0) as usize;
                    for i in 0..=n {
                        let s = a.lerp(q, i as f64 / n as f64);
                        let (x, y) = ((s.x / CELL).floor() as i64, (s.y / CELL).floor() as i64);
                        for dx in -1..=1 {
                            for dy in -1..=1 {
                                out.insert((x + dx, y + dy));
                            }
                        }
                    }
                }
                last = Some(q);
            }
            CmdKind::Jump | CmdKind::Trim | CmdKind::ColorChange | CmdKind::Stop => last = Some(q),
            CmdKind::End => {}
        }
    }
    out
}

fn iou<T: std::hash::Hash + Eq>(a: &HashSet<T>, b: &HashSet<T>) -> f64 {
    let inter = a.intersection(b).count();
    inter as f64 / (a.len() + b.len() - inter).max(1) as f64
}

/// Areas of the fill objects (design coordinates, moved by `shift`).
fn fill_areas(d: &Design, shift: Point) -> Vec<(Vec<Polygon>, f64, f64)> {
    d.objects
        .iter()
        .filter(|o| o.visible)
        .filter_map(|o| match (&o.shape, &o.stitch) {
            (Shape::Path { path }, StitchKind::Fill(f)) => {
                let t = o.transform.then(&Affine::translate(shift.x, shift.y));
                Some((kasnak_geom::polygons_from_path(&path.transform(&t), 0.05), f.angle_deg, f.spacing))
            }
            _ => None,
        })
        .collect()
}

fn area_iou(a: &[Polygon], b: &[Polygon]) -> f64 {
    let inter = kasnak_geom::polygon::area(&kasnak_geom::intersection(a, b));
    let union = kasnak_geom::polygon::area(&kasnak_geom::union(a, b));
    if union > 0.0 { inter / union } else { 1.0 }
}

/// Flattened lines (design coordinates, moved by `shift`) of the objects `pick` chooses.
fn lines(d: &Design, shift: Point, pick: impl Fn(&Object) -> Vec<Path>) -> Vec<Vec<Point>> {
    let mut out = Vec::new();
    for o in d.objects.iter().filter(|o| o.visible) {
        let t = o.transform.then(&Affine::translate(shift.x, shift.y));
        for path in pick(o) {
            for pl in path.transform(&t).flatten(0.02) {
                let mut pts = pl.points;
                if pl.closed && !pts.is_empty() {
                    pts.push(pts[0]);
                }
                out.push(pts);
            }
        }
    }
    out
}

fn rails(o: &Object) -> Vec<Path> {
    match (&o.shape, &o.stitch) {
        (Shape::Column { rail_a, rail_b, .. }, StitchKind::Satin(_)) => vec![rail_a.clone(), rail_b.clone()],
        _ => Vec::new(),
    }
}

fn run_paths(o: &Object) -> Vec<Path> {
    match (&o.shape, &o.stitch) {
        (Shape::Path { path }, StitchKind::Run(_)) => vec![path.clone()],
        _ => Vec::new(),
    }
}

/// Mean distance from points every 0.5 mm along `of` to the nearest of `to` (`None` if either is empty).
fn mean_distance(of: &[Vec<Point>], to: &[Vec<Point>]) -> Option<f64> {
    let mut sum = 0.0;
    let mut n = 0usize;
    for line in of {
        for q in kasnak_geom::resample(line, false, 0.5, 180.0) {
            let d = to
                .iter()
                .map(|l| kasnak_geom::polyline::dist_point_polyline(q, l, false))
                .fold(f64::INFINITY, f64::min);
            sum += d;
            n += 1;
        }
    }
    (n > 0 && !to.is_empty()).then_some(sum / n as f64)
}

/// The design's satin objects (columns, satin shapes, satin text) as the columns Kasnak sews.
fn satin_columns(a: &Engine) -> Design {
    let mut e = Engine::with_design(a.design().clone());
    let ids: Vec<ObjectId> = e
        .design()
        .objects
        .iter()
        .filter(|o| matches!(o.stitch, StitchKind::Satin(_)) && !matches!(o.shape, Shape::Column { .. }))
        .map(|o| o.id)
        .collect();
    for id in ids {
        let _ = e.break_into_columns(id);
    }
    e.design().clone()
}

/// The design scaled by `f` around `c`.
fn scaled(e: &Engine, f: f64, c: Point) -> Engine {
    let mut s = Engine::with_design(e.design().clone());
    let t = Affine::translate(-c.x, -c.y).then(&Affine::scale(f, f)).then(&Affine::translate(c.x, c.y));
    let commands = s
        .design()
        .objects
        .iter()
        .map(|o| {
            let mut o = o.clone();
            o.transform = o.transform.then(&t);
            Command::UpdateObject { object: o }
        })
        .collect();
    s.apply(Command::Batch { commands, label: "scale".into() }).unwrap();
    s
}

#[derive(Debug, Default)]
struct Numbers {
    report: kasnak_recognise::Report,
    /// Thread cover of the converted design against the original (1 = the same).
    cover: f64,
    stitches: (usize, usize),
    fill_iou: Option<f64>,
    fill_angle: Option<f64>,
    fill_spacing: Option<f64>,
    rail_mm: Option<f64>,
    run_mm: Option<f64>,
    /// At 150 %: needle drops of the original, the converted design and the plain stretch, and
    /// the cover of the latter two against the original.
    big: (usize, usize, usize),
    big_cover: (f64, f64),
}

/// Export `a`, import, convert and compare. `pictures`: write before / after images there.
fn round_trip(a: &mut Engine, format: Format, pictures: Option<(&std::path::Path, &str)>) -> Numbers {
    let mut b = imported(a, format);
    let stretched_from = Engine::with_design(b.design().clone());
    let pa = a.stitch_pattern().unwrap();
    let pb = b.stitch_pattern().unwrap();
    let c = centre(&pa);
    let shift = c - centre(&pb);
    let r = convert(&mut b);
    let pc = b.stitch_pattern().unwrap();
    let mut n = Numbers {
        report: r.report,
        cover: iou(&cover(&pa, Point::ZERO), &cover(&pc, shift)),
        stitches: (pa.stitch_count(), pc.stitch_count()),
        ..Numbers::default()
    };

    let (fa, fb) = (fill_areas(a.design(), Point::ZERO), fill_areas(b.design(), shift));
    if !fa.is_empty() && !fb.is_empty() {
        let all = |v: &[(Vec<Polygon>, f64, f64)]| v.iter().flat_map(|x| x.0.clone()).collect::<Vec<_>>();
        n.fill_iou = Some(area_iou(&all(&fa), &all(&fb)));
        // Each converted fill against the original it overlaps most (worst of them).
        let (mut angle, mut spacing) = (0.0f64, 0.0f64);
        for (pb, ab, sb) in &fb {
            let best = fa.iter().max_by(|x, y| {
                let ix = kasnak_geom::polygon::area(&kasnak_geom::intersection(&x.0, pb));
                let iy = kasnak_geom::polygon::area(&kasnak_geom::intersection(&y.0, pb));
                ix.total_cmp(&iy)
            });
            if let Some((_, aa, sa)) = best {
                let d = (ab - aa).rem_euclid(180.0);
                angle = angle.max(d.min(180.0 - d));
                spacing = spacing.max((sb - sa).abs());
            }
        }
        n.fill_angle = Some(angle);
        n.fill_spacing = Some(spacing);
    }
    let cols = satin_columns(a);
    n.rail_mm = mean_distance(&lines(b.design(), shift, rails), &lines(&cols, Point::ZERO, rails));
    n.run_mm =
        mean_distance(&lines(b.design(), shift, run_paths), &lines(a.design(), Point::ZERO, run_paths));

    let mut big_a = scaled(a, 1.5, c);
    let mut big_c = scaled(&b, 1.5, c - shift);
    let mut big_s = scaled(&stretched_from, 1.5, c - shift);
    let (qa, qc, qs) = (big_a.clone_pattern(), big_c.clone_pattern(), big_s.clone_pattern());
    n.big = (qa.stitch_count(), qc.stitch_count(), qs.stitch_count());
    let ca = cover(&qa, Point::ZERO);
    n.big_cover = (iou(&ca, &cover(&qc, shift)), iou(&ca, &cover(&qs, shift)));

    if let Some((dir, name)) = pictures {
        let png = |e: &mut Engine| {
            let o =
                RenderOptions { width_px: 520, height_px: 520, padding_px: 16, ..RenderOptions::default() };
            image::load_from_memory(&e.render_png(&o).unwrap()).unwrap().to_rgba8()
        };
        let side = |l: image::RgbaImage, r: image::RgbaImage, file: String| {
            let mut out = image::RgbaImage::from_pixel(
                l.width() + r.width() + 12,
                l.height().max(r.height()),
                image::Rgba([200, 200, 200, 255]),
            );
            image::imageops::overlay(&mut out, &l, 0, 0);
            image::imageops::overlay(&mut out, &r, i64::from(l.width()) + 12, 0);
            image::DynamicImage::ImageRgba8(out).to_rgb8().save(dir.join(file)).unwrap();
        };
        side(png(a), png(&mut b), format!("{name}-before-after.jpg"));
        side(png(&mut big_s), png(&mut big_c), format!("{name}-150-stretch-vs-converted.jpg"));
    }
    n
}

impl Engine {
    fn clone_pattern(&mut self) -> StitchPattern {
        (*self.stitch_pattern().unwrap()).clone()
    }
}

#[test]
fn a_satin_column_survives_dst_and_vp3() {
    for format in [Format::Dst, Format::Vp3] {
        let n = round_trip(&mut qa("column_arch"), format, None);
        assert_eq!((n.report.satins, n.report.fills, n.report.kept), (1, 0, 0), "{format:?} {n:?}");
        assert!(n.rail_mm.unwrap() < 0.15, "{n:?}");
        assert!(n.cover > 0.85, "{n:?}");
    }
}

#[test]
fn a_fill_with_holes_survives_dst() {
    let n = round_trip(&mut qa("fill_holes"), Format::Dst, None);
    assert_eq!((n.report.fills, n.report.satins), (1, 0), "{n:?}");
    assert!(
        n.fill_iou.unwrap() > 0.97 && n.fill_angle.unwrap() < 1.0 && n.fill_spacing.unwrap() < 0.03,
        "{n:?}"
    );
}

#[test]
fn runs_and_triple_runs_survive_vp3() {
    for name in ["run_spiral", "bean_star"] {
        let n = round_trip(&mut qa(name), Format::Vp3, None);
        assert_eq!(n.report.runs + n.report.triple_runs, 1, "{name} {n:?}");
        assert!(n.run_mm.unwrap() < 0.1, "{name} {n:?}");
    }
}

#[test]
fn converting_is_one_undo_step_and_keeps_the_original_hidden() {
    let mut b = imported(&mut qa("badge_fill_border"), Format::Dst);
    let before = b.design().clone();
    let r = convert(&mut b);
    assert!(r.objects > 0 && !r.commands.is_empty());
    let d = b.design();
    assert!(before.objects.iter().all(|o| d.object(o.id).is_some_and(|x| !x.visible)), "originals hidden");
    assert!(d.objects.iter().any(|o| matches!(o.stitch, StitchKind::Fill(_))));
    // Resizing a converted design recalculates density: 150 % sews about 2.25× the stitches.
    let c = centre(&b.stitch_pattern().unwrap());
    let small = b.stitch_pattern().unwrap().stitch_count() as f64;
    let big = scaled(&b, 1.5, c).clone_pattern().stitch_count() as f64;
    assert!(big > 1.8 * small, "{small} → {big}");
    assert!(b.undo());
    assert_eq!(b.design().objects, before.objects);
    // Nothing left to convert after converting.
    b.redo();
    assert!(b.convert_stitches(&[]).unwrap().commands.is_empty());
}

/// The numbers and pictures of the pull request: `cargo test -p kasnak-engine measure_round_trips
/// -- --ignored --nocapture` (`KASNAK_D118_OUT=<folder>` for the pictures).
#[test]
#[ignore]
fn measure_round_trips() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../");
    let mut designs: Vec<(String, String)> = [
        "column_arch",
        "satin_s_curve_w3",
        "satin_widths",
        "satin_corner_90_w4",
        "satin_tight_arc_r2.5_w3",
        "loop_circle_w3",
        "auto_banana",
        "auto_satin_letters_AE",
        "text_arc_kasnak-sans",
        "text_multiline",
        "fill_holes",
        "fill_9holes",
        "fill_circle150",
        "fill_bez_ellipse",
        "fill_comb_45",
        "fill_thin_bar_45",
        "run_spiral",
        "bean_star",
        "badge_fill_border",
        "plan_travel",
    ]
    .iter()
    .map(|n| (n.to_string(), format!("{QA}{n}.kas")))
    .collect();
    designs.push(("kasnak-logo".into(), format!("{root}assets/logo/kasnak-logo.kas")));
    designs.push(("pfaff-test-1".into(), format!("{root}tests/sewout/pfaff-test-1.kas")));
    let out = std::env::var("KASNAK_D118_OUT").ok().map(std::path::PathBuf::from);
    if let Some(o) = &out {
        std::fs::create_dir_all(o).unwrap();
    }
    let f = |v: Option<f64>, d: usize| v.map_or("–".to_string(), |x| format!("{x:.d$}"));
    println!(
        "| design | format | satin | fill | run | triple | kept | left out | cover | stitches | fill area | fill angle ° | fill spacing | rails mm | runs mm | 150 % orig / conv / stretch | 150 % cover conv / stretch |"
    );
    println!("|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|");
    for (name, path) in &designs {
        for format in [Format::Dst, Format::Vp3] {
            let mut a = load(path);
            let pics = out.as_deref().filter(|_| format == Format::Vp3).map(|o| (o, name.as_str()));
            let n = round_trip(&mut a, format, pics);
            let r = n.report;
            println!(
                "| {name} | {format:?} | {} | {} | {} | {} | {} | {:.0} % | {:.3} | {} → {} | {} | {} | {} | {} | {} | {} / {} / {} | {:.3} / {:.3} |",
                r.satins,
                r.fills,
                r.runs,
                r.triple_runs,
                r.kept,
                100.0 * r.dropped as f64 / r.stitches.max(1) as f64,
                n.cover,
                n.stitches.0,
                n.stitches.1,
                f(n.fill_iou, 3),
                f(n.fill_angle, 1),
                f(n.fill_spacing, 2),
                f(n.rail_mm, 2),
                f(n.run_mm, 2),
                n.big.0,
                n.big.1,
                n.big.2,
                n.big_cover.0,
                n.big_cover.1,
            );
        }
    }
}

/// Imported stitches as one object (no file).
fn imported_object(stitches: Vec<StitchCmd>) -> Object {
    Object::new(Shape::Stitches { stitches }, StitchKind::Imported, 0)
}

#[test]
fn a_line_sewn_out_and_back_on_bare_fabric_is_kept() {
    // A satin column, a cut, then a running line out and back to where it started.
    let mut s: Vec<StitchCmd> = (0..60)
        .map(|i| StitchCmd::stitch(Point::new(0.2 * i as f64, if i % 2 == 0 { 0.0 } else { 3.0 })))
        .collect();
    s.push(StitchCmd::new(11.8, 3.0, CmdKind::Trim));
    let line: Vec<Point> = (0..=10).map(|i| Point::new(30.0 + 2.0 * i as f64, 10.0)).collect();
    s.push(StitchCmd::jump(line[0]));
    s.extend(line.iter().chain(line.iter().rev().skip(1)).map(|&q| StitchCmd::stitch(q)));
    let mut e = Engine::new();
    e.apply(Command::AddObject { object: imported_object(s), index: None }).unwrap();
    let r = convert(&mut e);
    assert_eq!((r.report.satins, r.report.runs), (1, 1), "{:?}", r.report);
    let runs =
        e.design().objects.iter().filter(|o| o.visible && matches!(o.stitch, StitchKind::Run(_))).count();
    assert_eq!(runs, 1, "the line is an object");
}

#[test]
fn angles_follow_the_objects_rotation_guides_stay_and_pins_move_over() {
    let mut a = qa("fill_holes");
    let base = imported(&mut a, Format::Dst);
    let angle = |e: &Engine| {
        e.design()
            .objects
            .iter()
            .find_map(|o| {
                if let StitchKind::Fill(f) = &o.stitch { o.visible.then_some(f.angle_deg) } else { None }
            })
            .unwrap()
    };
    let mut plain = Engine::with_design(base.design().clone());
    convert(&mut plain);
    // Turned 90° before converting: the rows turn with it.
    let mut turned = Engine::with_design(base.design().clone());
    let mut o = turned.design().objects[0].clone();
    o.transform = Affine::rotate(std::f64::consts::FRAC_PI_2);
    let pin = kasnak_core::FunctionPin {
        at: o.transform.apply(Point::new(0.0, 0.0)),
        kind: kasnak_core::PinKind::Stop,
    };
    o.pins = vec![pin.clone()];
    turned.apply(Command::UpdateObject { object: o.clone() }).unwrap();
    convert(&mut turned);
    let d = (angle(&turned) - angle(&plain) - 90.0).rem_euclid(180.0);
    assert!(d.min(180.0 - d) < 0.2, "{} vs {}", angle(&turned), angle(&plain));
    assert!(
        turned.design().objects.iter().any(|x| x.visible && x.pins == vec![pin.clone()]),
        "the pin moved over"
    );
    // A guide is not converted.
    let mut guide = Engine::with_design(base.design().clone());
    let mut g = guide.design().objects[0].clone();
    g.guide = true;
    guide.apply(Command::UpdateObject { object: g }).unwrap();
    assert!(guide.convert_stitches(&[]).unwrap().commands.is_empty());
}
