//! Wave Z (D-66): lettering that arrives as filled outlines sews like Kasnak's own lettering:
//! one satin object per letter, branched letters split into columns joined inside the letter
//! (defaults version 5), no needle point outside the letter.

use kasnak_core::defaults::{builtin_fabrics, builtin_machines};
use kasnak_core::{CmdKind, Object, Shape, StitchKind};
use kasnak_stitch::{GenContext, generate_with};
use kasnak_svg::{SvgImportOptions, import_svg};

/// "HTEO." 12 mm tall, 1.8 mm strokes, as one even-odd outline path (y down, baseline y 12).
const LETTERS: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="40mm" height="14mm" viewBox="0 -1 40 14">
<path fill="#000" fill-rule="evenodd" d="
M0 0 L1.8 0 L1.8 5.1 L5.2 5.1 L5.2 0 L7 0 L7 12 L5.2 12 L5.2 6.9 L1.8 6.9 L1.8 12 L0 12 Z
M9 0 L17 0 L17 1.8 L13.9 1.8 L13.9 12 L12.1 12 L12.1 1.8 L9 1.8 Z
M19 0 L25 0 L25 1.8 L20.8 1.8 L20.8 5.1 L24 5.1 L24 6.9 L20.8 6.9 L20.8 10.2 L25 10.2 L25 12 L19 12 Z
M27 0 L34 0 L34 12 L27 12 Z M28.8 1.8 L28.8 10.2 L32.2 10.2 L32.2 1.8 Z
M36 10.2 L37.8 10.2 L37.8 12 L36 12 Z"/>
</svg>"##;

const AS_IS: SvgImportOptions = SvgImportOptions { target_width_mm: None, center: false };

/// Needle points more than 0.5 mm outside the object's outline, and the cuts / jumps inside it.
fn faults(o: &Object, version: u32) -> (Vec<(f64, f64, f64)>, usize) {
    let (fabric, machine) = (builtin_fabrics().remove(0), builtin_machines().remove(0));
    let s = generate_with(o, &GenContext { fabric: &fabric, machine: &machine }, version)
        .unwrap_or_else(|e| panic!("{}: {e}", o.name));
    let Shape::Path { path } = &o.shape else { panic!("{}: not a path", o.name) };
    let polys = kasnak_geom::polygons_from_path(&path.transform(&o.transform), 0.02);
    let outside = s
        .stitches
        .iter()
        .filter(|c| c.kind == CmdKind::Stitch)
        .map(|c| c.pos())
        .filter_map(|p| {
            if polys.iter().any(|q| q.contains(p)) {
                return None;
            }
            let d = polys.iter().map(|q| q.boundary_distance(p)).fold(f64::INFINITY, f64::min);
            (d > 0.5).then_some((p.x, p.y, d))
        })
        .collect();
    let breaks = s.stitches.iter().filter(|c| matches!(c.kind, CmdKind::Trim | CmdKind::Jump)).count();
    (outside, breaks)
}

#[test]
fn outline_letters_sew_as_one_piece_each() {
    let (objects, _) = import_svg(LETTERS, &AS_IS).unwrap();
    assert_eq!(objects.len(), 5, "{:?}", objects.iter().map(|o| &o.name).collect::<Vec<_>>());
    assert!(objects.iter().all(|o| matches!(o.stitch, StitchKind::Satin(_)) && o.name.contains("letter")));
    for (k, o) in objects.iter().enumerate() {
        let (outside, breaks) = faults(o, 5);
        assert!(outside.is_empty(), "{}: needle points outside {outside:?}", o.name);
        // H: after the first stem there is no hidden way to the cross-bar (one cut, as in
        // lettering); T, E, O and the dot are sewn in one piece.
        assert!(breaks <= if k == 0 { 2 } else { 0 }, "{}: {breaks} trim / jump commands", o.name);
        // Older designs: the same objects sew as before (branched letters as tatami) and stay inside.
        assert!(faults(o, 4).0.is_empty(), "{} (v4)", o.name);
    }
}

/// "Hamburg 1984" in kasnak-geometric, 15 mm, exported by Kasnak as filled outlines.
const HAMBURG: &str =
    include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/samples/svg/outline_lettering.svg"));

#[test]
fn outline_lettering_sample() {
    let (objects, _) = import_svg(HAMBURG, &SvgImportOptions::default()).unwrap();
    assert_eq!(objects.len(), 11, "one object per letter");
    let mut cuts = 0;
    for o in &objects {
        let (outside, breaks) = faults(o, 5);
        assert!(outside.is_empty(), "{}: needle points outside {outside:?}", o.name);
        cuts += breaks;
    }
    // H and 4 need one cut each (no hidden way back to their first column); every other
    // letter is sewn in one piece.
    assert!(cuts <= 4, "{cuts} trim / jump commands inside the letters");
}

#[test]
fn one_fill_of_many_letters_stays_inside_from_v5() {
    // The old import: all letters in one tatami fill. Travel from a thin part reached for the
    // inset outline of the neighbouring letter across bare cloth (v4: needle points up to 3 mm
    // outside); from defaults version 5 it does not.
    let (objects, _) = import_svg(HAMBURG, &SvgImportOptions::default()).unwrap();
    let mut path = kasnak_core::Path::default();
    for o in &objects {
        if let Shape::Path { path: p } = &o.shape {
            path.subpaths.extend(p.transform(&o.transform).subpaths.clone());
        }
    }
    let fill = Object::new(Shape::Path { path }, StitchKind::Fill(Default::default()), 0);
    assert!(!faults(&fill, 4).0.is_empty(), "the v4 behaviour this guards against");
    assert!(faults(&fill, 5).0.is_empty());
}

#[test]
fn logos_stay_logos() {
    for svg in [
        include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/samples/svg/vector_logo.svg")),
        include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/samples/svg/logo_holes.svg")),
        include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/samples/svg/groups.svg")),
    ] {
        let (objects, _) = import_svg(svg, &SvgImportOptions::default()).unwrap();
        assert!(
            objects.iter().all(|o| !o.name.contains("(letter ")),
            "{:?}",
            objects.iter().map(|o| &o.name).collect::<Vec<_>>()
        );
    }
}

/// Diagnostic: `KASNAK_SVG=file.svg cargo test -p kasnak-svg --test lettering_import --
/// --ignored --nocapture` lists every object's needle points outside its outline and its
/// cuts / jumps (`KASNAK_VERSION`, default 5).
#[test]
#[ignore]
fn report_outside_points() {
    let Ok(file) = std::env::var("KASNAK_SVG") else { return };
    let version = std::env::var("KASNAK_VERSION").ok().and_then(|v| v.parse().ok()).unwrap_or(5);
    let svg = std::fs::read_to_string(file).unwrap();
    let (objects, _) = import_svg(&svg, &SvgImportOptions::default()).unwrap();
    for o in &objects {
        let (outside, breaks) = faults(o, version);
        let first: Vec<String> =
            outside.iter().take(6).map(|(x, y, d)| format!("({x:.1},{y:.1}) {d:.2}")).collect();
        println!(
            "{:40} {:9} outside {:3} breaks {:3} {first:?}",
            o.name,
            o.stitch.name(),
            outside.len(),
            breaks
        );
    }
}
