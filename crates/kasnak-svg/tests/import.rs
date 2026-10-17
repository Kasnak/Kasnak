//! Integration tests for SVG import, using the samples in `tests/samples/svg/`.

use kasnak_core::{Error, Object, Path, Rect, Rgb, Shape, StitchKind};
use kasnak_svg::{SvgImportOptions, import_svg};

macro_rules! sample {
    ($name:literal) => {
        include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/samples/svg/", $name))
    };
}

const AS_IS: SvgImportOptions = SvgImportOptions { target_width_mm: None, center: false };

fn path(o: &Object) -> &Path {
    match &o.shape {
        Shape::Path { path } => path,
        other => panic!("expected a path: {other:?}"),
    }
}

fn bounds(objects: &[Object]) -> Rect {
    objects.iter().fold(Rect::EMPTY, |r, o| r.union(&path(o).bounds()))
}

fn by_name<'a>(objects: &'a [Object], name: &str) -> &'a Object {
    objects.iter().find(|o| o.name == name).unwrap_or_else(|| {
        panic!("no object {name:?} in {:?}", objects.iter().map(|o| &o.name).collect::<Vec<_>>())
    })
}

fn satin_width(o: &Object) -> f64 {
    match &o.stitch {
        StitchKind::Satin(s) => s.width,
        other => panic!("{}: expected satin, got {other:?}", o.name),
    }
}

fn fill_angle(o: &Object) -> f64 {
    match &o.stitch {
        StitchKind::Fill(f) => f.angle_deg,
        other => panic!("{}: expected fill, got {other:?}", o.name),
    }
}

fn run_repeats(o: &Object) -> u8 {
    match &o.stitch {
        StitchKind::Run(r) => r.repeats,
        other => panic!("{}: expected run, got {other:?}", o.name),
    }
}

fn close(a: f64, b: f64, tol: f64) -> bool {
    (a - b).abs() <= tol
}

#[test]
fn logo_with_holes() {
    let (objects, threads) = import_svg(sample!("logo_holes.svg"), &AS_IS).unwrap();
    let names: Vec<_> = objects.iter().map(|o| o.name.as_str()).collect();
    assert_eq!(names, ["ring", "letter-o", "badge", "swoosh", "eight"], "document order");

    let ring = by_name(&objects, "ring");
    assert_eq!(path(ring).subpaths.len(), 2, "even-odd hole kept");
    assert!(path(ring).is_closed());
    fill_angle(ring);
    assert_eq!(path(by_name(&objects, "letter-o")).subpaths.len(), 2, "nonzero reversed contour = hole");
    assert_eq!(path(by_name(&objects, "badge")).subpaths.len(), 1, "nonzero same-direction contour dropped");
    assert_eq!(path(by_name(&objects, "eight")).subpaths.len(), 3);
    let swoosh = by_name(&objects, "swoosh");
    assert!(close(satin_width(swoosh), 3.0, 0.15));
    assert!(path(swoosh).is_closed(), "auto satin uses the closed outline");

    // Same red for ring and eight.
    assert_eq!(threads.len(), 4);
    assert_eq!(ring.thread, by_name(&objects, "eight").thread);
    assert_eq!(threads[ring.thread].color, Rgb::new(0xc8, 0x10, 0x2e));

    // Physical size: 1 user unit = 1 mm.
    let b = bounds(&objects);
    assert!(close(b.min.x, 5.0, 1e-4) && close(b.max.x, 158.0, 1e-4), "{b:?}");
}

#[test]
fn centering_and_target_width() {
    let svg = sample!("logo_holes.svg");
    let (objects, _) = import_svg(svg, &SvgImportOptions::default()).unwrap();
    let b = bounds(&objects);
    assert!(b.center().length() < 1e-4, "centred: {b:?}");
    assert!(close(b.width(), 153.0, 1e-4));

    let opts = SvgImportOptions { target_width_mm: Some(80.0), center: true };
    let (objects, _) = import_svg(svg, &opts).unwrap();
    let b = bounds(&objects);
    assert!(close(b.width(), 80.0, 1e-6), "{b:?}");
    assert!(close(b.height() / b.width(), 66.0 / 153.0, 1e-6), "aspect kept");
    assert!(b.center().length() < 1e-6);
    // Scaling down makes the 3 mm swoosh ~1.6 mm wide: still satin, with the scaled width.
    assert!(close(satin_width(by_name(&objects, "swoosh")), 1.6, 0.15));

    // Scale about the SVG origin when not centring.
    let opts = SvgImportOptions { target_width_mm: Some(306.0), center: false };
    let (objects, _) = import_svg(svg, &opts).unwrap();
    let b = bounds(&objects);
    assert!(close(b.min.x, 10.0, 1e-4) && close(b.width(), 306.0, 1e-4), "{b:?}");
    // Twice as large: the swoosh is now 6 mm wide → fill.
    fill_angle(by_name(&objects, "swoosh"));
}

#[test]
fn strokes_by_width() {
    let (objects, threads) = import_svg(sample!("strokes.svg"), &AS_IS).unwrap();
    assert_eq!(run_repeats(by_name(&objects, "hairline")), 1);
    assert_eq!(run_repeats(by_name(&objects, "bean")), 3);
    assert!(close(satin_width(by_name(&objects, "curve")), 2.0, 1e-9));

    let lp = by_name(&objects, "loop");
    assert!(close(satin_width(lp), 3.0, 1e-9));
    // A closed satin stroke is a satin ring: a column between the stroke's outer and inner edge.
    match &lp.shape {
        Shape::Column { rail_a, rail_b, .. } => {
            assert!(rail_a.is_closed() && rail_b.is_closed());
            assert!(close(rail_a.bounds().width(), 33.0, 0.05), "outer edge: r = 15 + 1.5");
            assert!(close(rail_b.bounds().width(), 27.0, 0.05), "inner edge: r = 15 - 1.5");
        }
        other => panic!("expected a column: {other:?}"),
    }

    let wide = objects.iter().find(|o| o.name.starts_with("wide")).unwrap();
    assert_eq!(satin_width(wide), 7.0);
    assert!(wide.name.contains("10.0 mm"), "{}", wide.name);

    let frame = by_name(&objects, "frame");
    assert_eq!(run_repeats(frame), 1);
    assert!(path(frame).is_closed(), "closed run stays closed");

    assert!(close(satin_width(by_name(&objects, "zigzag")), 1.5, 1e-9));
    assert_eq!(run_repeats(by_name(&objects, "dashed")), 1, "dashes are sewn as a continuous line");
    assert!(objects.iter().all(|o| o.name != "dot"), "zero-length stroke dropped");

    // Colors deduplicated: black, red, blue, green.
    assert_eq!(threads.len(), 4);
    assert_eq!(by_name(&objects, "hairline").thread, by_name(&objects, "frame").thread);
}

#[test]
fn transforms_viewbox_and_use() {
    let (objects, _) = import_svg(sample!("transforms.svg"), &AS_IS).unwrap();
    let mm = 2.0 * 25.4 / 96.0; // one user unit
    let b = path(by_name(&objects, "moved")).bounds();
    assert!(close(b.min.x, 20.0 * mm, 1e-4) && close(b.max.x, 60.0 * mm, 1e-4), "{b:?}");
    assert!(close(b.min.y, 20.0 * mm, 1e-4) && close(b.max.y, 40.0 * mm, 1e-4), "{b:?}");

    // 60 × 20 rotated 30°: fill rows 45° off the long axis.
    assert_eq!(fill_angle(by_name(&objects, "rotated")), 75.0);

    let scaled = path(by_name(&objects, "scaled")).bounds();
    assert!(close(scaled.width(), 20.0 * mm, 1e-3), "{scaled:?}");
    assert!(close(scaled.center().x, 40.0 * mm, 1e-4));

    // Stroke width 1.5 under scale(2): 3 user units.
    assert!(close(satin_width(by_name(&objects, "thick")), (3.0 * mm * 10.0).round() / 10.0, 1e-9));

    // <use> instances are named after the <use> element; small stars are fills, not satin.
    let a = by_name(&objects, "star-a");
    let b2 = by_name(&objects, "star-b");
    fill_angle(a);
    assert_eq!(a.thread, b2.thread);
    assert!(close(path(a).bounds().center().x, 170.0 * mm, 0.05));
    assert!(path(by_name(&objects, "skewed")).bounds().width() > 20.0 * mm * 1.4, "skew applied");
}

#[test]
fn groups_labels_hidden_text_images_clip() {
    let (objects, threads) = import_svg(sample!("groups.svg"), &AS_IS).unwrap();
    let names: Vec<_> = objects.iter().map(|o| o.name.as_str()).collect();
    assert_eq!(names, ["Sky", "Flower bed", "clipped (clip ignored)", "Fill 4"]);
    assert_eq!(threads.len(), 4);
    assert!(threads.iter().all(|t| t.color != Rgb::new(255, 0, 0)), "hidden red shapes skipped");
    // The clipped rectangle is imported whole.
    let b = path(by_name(&objects, "clipped (clip ignored)")).bounds();
    assert!(close(b.width(), 20.0, 1e-4));
}

#[test]
fn gradients_patterns_and_duplicate_colors() {
    let (objects, threads) = import_svg(sample!("gradients.svg"), &AS_IS).unwrap();
    let color = |name: &str| threads[by_name(&objects, name).thread].color;
    assert_eq!(color("grey-box"), Rgb::new(128, 128, 128));
    assert_eq!(color("sun"), Rgb::new(255, 128, 0));
    assert_eq!(color("checked"), Rgb::new(0x6d, 0x20, 0x77));
    assert_eq!(color("red-a"), Rgb::new(0xc8, 0x10, 0x2e));
    assert_eq!(by_name(&objects, "red-a").thread, by_name(&objects, "red-b").thread, "opacity ignored");
    assert_eq!(color("gradient-line"), Rgb::new(0x00, 0x66, 0x74));
    assert_eq!(threads.len(), 5);
    // Thread names are the hex colors.
    assert_eq!(threads[0].name, "#808080");
}

#[test]
fn physical_units() {
    let (objects, _) = import_svg(sample!("units_in.svg"), &AS_IS).unwrap();
    let b = bounds(&objects);
    assert!(close(b.width(), 101.6, 1e-4) && close(b.height(), 50.8, 1e-4), "{b:?}");

    let (objects, _) = import_svg(sample!("units_mm.svg"), &AS_IS).unwrap();
    let b = path(by_name(&objects, "box")).bounds();
    assert!(close(b.width(), 30.0, 1e-4) && close(b.height(), 20.0, 1e-4), "{b:?}");
    let d = path(by_name(&objects, "dot")).bounds();
    assert!(close(d.width(), 10.0, 1e-3), "{d:?}");
    let m = by_name(&objects, "mm-units");
    assert!(close(path(m).bounds().width(), 40.0, 1e-4));
    assert!(close(satin_width(m), 2.0, 1e-9));
}

#[test]
fn polylines_lines_and_paint_order() {
    let (objects, _) = import_svg(sample!("polylines.svg"), &AS_IS).unwrap();
    let names: Vec<_> = objects.iter().map(|o| o.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "filled-polyline",
            "open-polyline",
            "triangle",
            "triangle outline",
            "line",
            "stroke-first outline",
            "stroke-first"
        ]
    );
    assert!(path(by_name(&objects, "filled-polyline")).is_closed());
    let open = by_name(&objects, "open-polyline");
    assert!(!path(open).subpaths[0].closed);
    assert_eq!(path(open).subpaths[0].nodes.len(), 4);
    assert_eq!(run_repeats(by_name(&objects, "triangle outline")), 3);
    assert!(close(satin_width(by_name(&objects, "line")), 1.2, 1e-12));
}

#[test]
fn deterministic_apart_from_ids() {
    let a = import_svg(sample!("transforms.svg"), &SvgImportOptions::default()).unwrap();
    let b = import_svg(sample!("transforms.svg"), &SvgImportOptions::default()).unwrap();
    assert_eq!(a.1, b.1);
    for (x, y) in a.0.iter().zip(&b.0) {
        assert_ne!(x.id, y.id, "fresh object ids");
        assert_eq!((&x.name, &x.shape, &x.stitch, x.thread), (&y.name, &y.shape, &y.stitch, y.thread));
    }
}

#[test]
fn nothing_to_import_is_an_error() {
    let cases = [
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"/>"#,
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><text x="1" y="5">Hi</text></svg>"#,
        r#"<svg xmlns="http://www.w3.org/2000/svg"><rect width="10" height="10" fill="none"/></svg>"#,
        r#"<svg xmlns="http://www.w3.org/2000/svg"><g style="display:none"><rect width="10" height="10"/></g></svg>"#,
    ];
    for c in cases {
        let err = import_svg(c, &AS_IS).unwrap_err();
        assert!(matches!(err, Error::Invalid(_)), "{c}: {err}");
        assert!(err.to_string().contains("no shapes"), "{err}");
    }
}

#[test]
fn malformed_and_hostile_inputs() {
    let parse_errors = ["", "garbage", "<svg", "<html><body/></html>", "<?xml version=\"1.0\"?>"];
    for c in parse_errors {
        assert!(import_svg(c, &AS_IS).is_err(), "{c:?}");
    }

    // Billion laughs: must return quickly without exhausting memory (error or not).
    let laughs = r#"<?xml version="1.0"?>
<!DOCTYPE svg [
 <!ENTITY a "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa">
 <!ENTITY b "&a;&a;&a;&a;&a;&a;&a;&a;&a;&a;&a;&a;&a;&a;&a;&a;">
 <!ENTITY c "&b;&b;&b;&b;&b;&b;&b;&b;&b;&b;&b;&b;&b;&b;&b;&b;">
 <!ENTITY d "&c;&c;&c;&c;&c;&c;&c;&c;&c;&c;&c;&c;&c;&c;&c;&c;">
 <!ENTITY e "&d;&d;&d;&d;&d;&d;&d;&d;&d;&d;&d;&d;&d;&d;&d;&d;">
 <!ENTITY f "&e;&e;&e;&e;&e;&e;&e;&e;&e;&e;&e;&e;&e;&e;&e;&e;">
]>
<svg xmlns="http://www.w3.org/2000/svg"><title>&f;</title><rect width="5" height="5"/></svg>"#;
    let _ = import_svg(laughs, &AS_IS);

    // Deep nesting.
    let deep = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg">{}<rect width="5" height="5"/>{}</svg>"#,
        "<g>".repeat(50_000),
        "</g>".repeat(50_000)
    );
    assert!(import_svg(&deep, &AS_IS).is_err());

    // Absurd numbers do not panic.
    let huge = r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10">
        <rect width="1e38" height="1e38"/><path d="M 0 0 L 1e30 -1e30 L 5 5 Z"/>
        <circle r="1e-30"/><path d="M NaN 0 L 1 1" stroke="black"/>
        <rect width="5" height="5" transform="scale(0)"/>
        <rect width="5" height="5" stroke="black" stroke-width="1e30"/></svg>"#;
    let _ = import_svg(huge, &AS_IS);
    let _ = import_svg(huge, &SvgImportOptions { target_width_mm: Some(100.0), center: true });

    // Too many shapes.
    let mut many = String::from(r#"<svg xmlns="http://www.w3.org/2000/svg">"#);
    for i in 0..20_050 {
        many.push_str(&format!(r#"<rect x="{}" width="1" height="1"/>"#, i % 100));
    }
    many.push_str("</svg>");
    let err = import_svg(&many, &AS_IS).unwrap_err();
    assert!(err.to_string().contains("too many"), "{err}");

    // Bad options.
    let ok = r#"<svg xmlns="http://www.w3.org/2000/svg"><rect width="5" height="5"/></svg>"#;
    for w in [0.0, -5.0, f64::NAN, f64::INFINITY] {
        assert!(import_svg(ok, &SvgImportOptions { target_width_mm: Some(w), center: true }).is_err());
    }
    assert!(import_svg(ok, &AS_IS).is_ok());

    // Oversized input.
    let big =
        format!("<svg xmlns=\"http://www.w3.org/2000/svg\"><!--{}--></svg>", " ".repeat(33 * 1024 * 1024));
    assert!(matches!(import_svg(&big, &AS_IS), Err(Error::Invalid(_))));
}

#[test]
fn bom_and_entities_are_accepted() {
    let svg = "\u{feff}<?xml version=\"1.0\"?>\n<!DOCTYPE svg [ <!ENTITY red \"#ff0000\"> ]>\n\
               <svg xmlns=\"http://www.w3.org/2000/svg\"><rect width=\"5\" height=\"5\" fill=\"&red;\"/></svg>";
    let (objects, threads) = import_svg(svg, &AS_IS).unwrap();
    assert_eq!(objects.len(), 1);
    assert_eq!(threads[0].color, Rgb::new(255, 0, 0));
}

#[test]
fn absurdly_large_drawings_need_a_target_width() {
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg"><rect width="1e9" height="5e8"/></svg>"#;
    let err = import_svg(svg, &AS_IS).unwrap_err();
    assert!(err.to_string().contains("too large"), "{err}");
    let opts = SvgImportOptions { target_width_mm: Some(100.0), center: true };
    let (objects, _) = import_svg(svg, &opts).unwrap();
    assert!(close(bounds(&objects).width(), 100.0, 1e-3));
    assert!(import_svg(svg, &SvgImportOptions { target_width_mm: Some(1e9), center: true }).is_err());
}
