//! The top stitching for the Final look view (D-96): no underlay, travel, locks or trims, and the
//! sewn pattern and machine files stay byte for byte as they were.

use super::*;
use kasnak_core::{FillParams, Path, Rgb, SatinParams, TextSpec, Thread, Underlay};

fn design() -> Design {
    let fill = Object::new(
        Shape::Path { path: Path::rect(0.0, 0.0, 30.0, 20.0) },
        StitchKind::Fill(FillParams::default()),
        0,
    );
    let border =
        Path::polyline(&[Point::new(-2.0, -2.0), Point::new(32.0, -2.0), Point::new(32.0, 22.0)], false);
    let satin = Object::new(
        Shape::Path { path: border },
        StitchKind::Satin(SatinParams { width: 3.0, ..Default::default() }),
        1,
    );
    let far = Object::new(
        Shape::Path { path: Path::rect(60.0, 0.0, 10.0, 10.0) },
        StitchKind::Fill(FillParams::default()),
        1,
    );
    let text = Object::new(
        Shape::Text(TextSpec { text: "Hi".into(), height_mm: 12.0, ..Default::default() }),
        StitchKind::Satin(SatinParams::default()),
        0,
    );
    Design {
        palette: vec![Thread::new(Rgb::new(200, 30, 30), "Red"), Thread::new(Rgb::new(20, 60, 200), "Blue")],
        objects: vec![fill, satin, far, text],
        ..Default::default()
    }
}

fn stitch_points(cmds: &[StitchCmd]) -> Vec<(f64, f64)> {
    cmds.iter().filter(|c| c.kind == CmdKind::Stitch).map(|c| (c.x, c.y)).collect()
}

#[test]
fn top_pattern_is_every_object_without_underlay_joined_by_jumps() {
    let mut e = Engine::with_design(design());
    let sewn = e.stitch_pattern().unwrap();
    let top = e.top_pattern(None).unwrap();
    // The same objects with no underlay, generated on their own: exactly the top stitching.
    let mut bare = design();
    for o in &mut bare.objects {
        o.underlay = Underlay::None;
    }
    let ids: Vec<ObjectId> = bare.objects.iter().map(|o| o.id).collect();
    let mut b = Engine::with_design(bare);
    let want: Vec<(f64, f64)> =
        ids.iter().flat_map(|id| stitch_points(&b.object_stitches(*id).unwrap().stitches)).collect();
    assert_eq!(stitch_points(&top.commands), want);
    assert!(top.stitch_count() < sewn.stitch_count(), "{} vs {}", top.stitch_count(), sewn.stitch_count());
    // No trims or locks; a colour change at every thread change (red, blue, blue, red).
    assert_eq!(top.trim_count(), 0);
    assert_eq!(top.color_change_count(), 2);
    let names: Vec<&str> = top.threads.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(names, ["Red", "Blue", "Red"]);
    assert_eq!(top.commands.last().map(|c| c.kind), Some(CmdKind::End));
    // Objects meet with a jump: the first stitch after one is where its object starts.
    for w in top.commands.windows(2) {
        if w[0].kind == CmdKind::Jump {
            assert_eq!(w[1].kind, CmdKind::Stitch);
        }
    }
}

#[test]
fn top_pattern_leaves_the_sewn_pattern_and_machine_files_byte_identical() {
    let mut fresh = Engine::with_design(design());
    let before = (
        fresh.pattern_buffer().unwrap(),
        fresh.export(Format::Dst).unwrap(),
        fresh.export(Format::Pes).unwrap(),
        fresh.export(Format::Vp3).unwrap(),
    );
    let mut e = Engine::with_design(design());
    e.top_pattern(None).unwrap();
    let colourway = Command::SetPalette { palette: vec![Thread::new(Rgb::new(0, 0, 0), "Black"); 2] };
    let recoloured = e.top_pattern(Some(colourway)).unwrap();
    assert!(recoloured.threads.iter().all(|t| t.name == "Black"));
    let after = (
        e.pattern_buffer().unwrap(),
        e.export(Format::Dst).unwrap(),
        e.export(Format::Pes).unwrap(),
        e.export(Format::Vp3).unwrap(),
    );
    assert!(before == after, "the planned pattern or a machine file changed");
    // The document is untouched (the colourway was a scratch copy).
    assert_eq!(e.design().palette[0].name, "Red");
    assert_eq!(e.revision(), fresh.revision());
    // And asking again after the document planned gives the same top stitching.
    assert_eq!(e.top_pattern(None).unwrap(), Engine::with_design(design()).top_pattern(None).unwrap());
}

#[test]
fn top_pattern_of_an_empty_design_is_empty() {
    let p = Engine::new().top_pattern(None).unwrap();
    assert!(p.commands.is_empty() && p.threads.is_empty());
}
