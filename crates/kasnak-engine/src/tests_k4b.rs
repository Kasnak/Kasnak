//! Wave K4 / K5 follow-ups (engine-k4): built-in motifs and "save as motif", free-standing lace
//! warnings, glyph layout for the letter handles, hooping previews and per-hooping streams,
//! report inputs.

use super::*;
use kasnak_core::{Affine, FillParams, GroupId, Hoop, Hooping, HoopingSettings, MotifKind, Path, RunParams};

fn rect_fill(x: f64, y: f64, w: f64, h: f64, thread: usize) -> Object {
    Object::new(Shape::Path { path: Path::rect(x, y, w, h) }, StitchKind::Fill(FillParams::default()), thread)
}

fn add_all(e: &mut Engine, objects: Vec<Object>) -> Vec<ObjectId> {
    let ids = objects.iter().map(|o| o.id).collect();
    let commands = objects.into_iter().map(|object| Command::AddObject { object, index: None }).collect();
    e.apply(Command::Batch { commands, label: "test".into() }).unwrap();
    ids
}

// ----- motifs (D-60) ------------------------------------------------------------------------

#[test]
fn builtin_motifs_and_motif_from_object() {
    let builtin = Engine::builtin_motifs();
    assert!(!builtin.is_empty());
    assert!(builtin.iter().all(|m| m.id.starts_with("builtin:") && !m.name.is_empty()));
    assert_eq!(builtin, kasnak_stitch::builtin_motifs());

    let mut e = Engine::new();
    let leaf = Object::new(
        Shape::Path {
            path: Path::polyline(
                &[Point::new(0.0, 0.0), Point::new(4.0, -2.0), Point::new(8.0, 0.0), Point::new(4.0, 2.0)],
                true,
            ),
        },
        StitchKind::Run(RunParams::default()),
        0,
    )
    .with_name("Leaf");
    let ids = add_all(&mut e, vec![leaf]);
    let rev = e.revision();
    let undo = e.undo.len();
    let m = e.motif_from_object(ids[0]).unwrap();
    assert!(m.id.starts_with(MOTIF_ID_PREFIX) && m.id.len() == MOTIF_ID_PREFIX.len() + 32, "{}", m.id);
    assert_eq!(m.name, "Leaf");
    assert_eq!(m.kind, MotifKind::Motif);
    assert!(!m.path.is_empty());
    // Not applied.
    assert_eq!(e.revision(), rev);
    assert_eq!(e.undo.len(), undo);
    assert!(e.design().motifs.is_empty());
    // A second call gives another id.
    assert_ne!(e.motif_from_object(ids[0]).unwrap().id, m.id);
    assert!(e.motif_from_object(ObjectId::new_v4()).is_err());
}

// ----- free-standing lace (SP-02) -----------------------------------------------------------

/// Horizontal rows `spacing` apart over `[x, x+w] × [y, y+h]` (one stitch direction).
fn rows(x: f64, y: f64, w: f64, h: f64, spacing: f64) -> Vec<StitchCmd> {
    let mut v = Vec::new();
    let n = (h / spacing) as usize;
    for r in 0..=n {
        let yy = y + r as f64 * spacing;
        let k = (w / 2.0).ceil() as usize;
        for i in 0..=k {
            let t = i as f64 / k as f64;
            let xx = if r % 2 == 0 { x + w * t } else { x + w * (1.0 - t) };
            v.push(StitchCmd::stitch(Point::new(xx, yy)));
        }
    }
    v
}

#[test]
fn lace_designs_report_islands_and_one_direction_areas() {
    let mut e = Engine::new();
    let mut parallel =
        Object::new(Shape::Stitches { stitches: rows(0.0, 0.0, 12.0, 6.0, 0.2) }, StitchKind::Imported, 0);
    parallel.locks.tie_in = false;
    let island = Object::new(
        Shape::Stitches {
            stitches: vec![
                StitchCmd::stitch(Point::new(40.0, 0.0)),
                StitchCmd::stitch(Point::new(41.0, 1.0)),
                StitchCmd::stitch(Point::new(40.0, 1.0)),
                StitchCmd::stitch(Point::new(41.0, 0.0)),
            ],
        },
        StitchKind::Imported,
        0,
    );
    add_all(&mut e, vec![parallel, island]);
    let lace_codes = |w: &[Warning]| -> Vec<String> {
        w.iter().filter(|w| w.code.starts_with("lace_")).map(|w| w.code.clone()).collect()
    };
    assert!(lace_codes(&e.validate().unwrap()).is_empty(), "no lace checks unless the design is lace");
    let mut settings = e.design().settings.clone();
    settings.lace = true;
    e.apply(Command::SetSettings { settings }).unwrap();
    let w = e.validate().unwrap();
    let codes = lace_codes(&w);
    assert!(codes.iter().any(|c| c == "lace_island"), "{codes:?}");
    assert!(codes.iter().any(|c| c == "lace_one_direction"), "{codes:?}");
    for w in w.iter().filter(|w| w.code.starts_with("lace_")) {
        assert_eq!(w.severity, Severity::Warning);
        assert!(w.position.is_some());
    }
    let island_at = w.iter().find(|w| w.code == "lace_island").unwrap().position.unwrap();
    assert!(island_at.x > 35.0, "the small part is the island: {island_at:?}");
}

// ----- hooping previews (D-58) ---------------------------------------------------------------

fn hooping(center: Point) -> Hooping {
    Hooping {
        id: GroupId::new_v4(),
        name: String::new(),
        hoop: Hoop::new("h100", "100 × 100", 100.0, 100.0),
        center,
        rotation_deg: 0.0,
    }
}

#[test]
fn hooping_plan_with_previews_without_changing_the_document() {
    let mut e = Engine::new();
    add_all(&mut e, vec![rect_fill(-80.0, -10.0, 160.0, 20.0, 0), rect_fill(-60.0, 15.0, 10.0, 10.0, 1)]);
    let one = vec![hooping(Point::new(-35.0, 0.0))];
    e.apply(Command::SetHoopings { hoopings: one.clone() }).unwrap();
    let (rev, undo) = (e.revision(), e.undo.len());
    let doc = e.hooping_plan().unwrap();
    assert!(!doc.uncovered.is_empty());
    assert_eq!(e.hooping_plan_with(None, None).unwrap(), doc);

    // Two hoopings cover the design.
    let two = vec![hooping(Point::new(-35.0, 0.0)), hooping(Point::new(35.0, 0.0))];
    let preview = e.hooping_plan_with(Some(&two), None).unwrap();
    assert!(preview.uncovered.is_empty(), "{:?}", preview.warnings);
    assert_eq!(preview.hoopings.len(), 2);
    assert!(preview.hoopings.iter().all(|h| h.stitch_count > 0));
    // Without registration marks the second hooping sews fewer stitches.
    let no_marks = HoopingSettings { registration_marks: false, ..HoopingSettings::default() };
    let plain = e.hooping_plan_with(Some(&two), Some(&no_marks)).unwrap();
    assert!(plain.hoopings[1].stitch_count < preview.hoopings[1].stitch_count);
    // The document did not change.
    assert_eq!(e.revision(), rev);
    assert_eq!(e.undo.len(), undo);
    assert_eq!(e.design().hoopings, one);
    assert_eq!(e.hooping_plan().unwrap(), doc);
    // Applying the previewed hoopings gives the previewed plan (ids and counts).
    e.apply(Command::SetHoopings { hoopings: two.clone() }).unwrap();
    assert_eq!(e.hooping_plan().unwrap(), preview);
}

#[test]
fn hooping_pattern_has_marks_and_basting() {
    let mut e = Engine::new();
    add_all(&mut e, vec![rect_fill(-80.0, -10.0, 160.0, 20.0, 0)]);
    e.apply(Command::SetHoopings {
        hoopings: vec![hooping(Point::new(-35.0, 0.0)), hooping(Point::new(35.0, 0.0))],
    })
    .unwrap();
    let stitched = |p: &StitchPattern| {
        Rect::from_points(p.commands.iter().filter(|c| c.kind == CmdKind::Stitch).map(|c| c.pos()))
    };
    let with = e.hooping_pattern(1).unwrap();
    let mut settings = e.design().settings.clone();
    settings.hooping =
        HoopingSettings { registration_marks: false, baste_each: false, ..HoopingSettings::default() };
    e.apply(Command::SetSettings { settings }).unwrap();
    let without = e.hooping_pattern(1).unwrap();
    assert!(with.stitch_count() > without.stitch_count());
    // Basting runs `basting_margin` (5 mm) around the hooping's needle drops.
    let (a, b) = (stitched(&with), stitched(&without));
    assert!(a.height() > b.height() + 9.0, "{a:?} vs {b:?}");
    // Hoop coordinates: everything inside the 100 mm hoop around its centre.
    assert!(a.min.x >= -50.0 && a.max.x <= 50.0 && a.min.y >= -50.0 && a.max.y <= 50.0);
    assert!(e.hooping_pattern(5).is_err());
}

// ----- glyph layout (LT-10) --------------------------------------------------------------------

fn text(s: &str) -> Object {
    let spec = kasnak_core::TextSpec { text: s.into(), height_mm: 10.0, ..Default::default() };
    Object::new(Shape::Text(spec), StitchKind::Satin(kasnak_core::SatinParams::default()), 0)
}

#[test]
fn glyph_layout_places_letters_in_design_mm() {
    let mut e = Engine::new();
    let ids = add_all(&mut e, vec![text("A BC")]);
    let plain = e.glyph_layout(ids[0]).unwrap();
    // Spaces sew nothing: letters 0, 2, 3.
    assert_eq!(plain.iter().map(|g| g.index).collect::<Vec<_>>(), vec![0, 2, 3]);
    for g in &plain {
        assert!(g.angle_deg.abs() < 1e-6);
        assert!(g.base.y.abs() < 1e-6, "baseline at y 0: {:?}", g.base);
        assert!((g.centre.y + 5.0).abs() < 1e-6, "half cap height: {:?}", g.centre);
        assert!((g.centre.x - g.base.x).abs() < 1e-6);
        assert!(!g.bounds.is_empty() && g.bounds.max.y <= 0.5 && g.bounds.min.y < -5.0);
    }
    assert!(plain[0].base.x < plain[1].base.x && plain[1].base.x < plain[2].base.x);

    // The object's transform moves and scales the placements.
    let mut moved = e.design().objects[0].clone();
    moved.transform = Affine::scale(2.0, 2.0).then(&Affine::translate(10.0, 20.0));
    e.apply(Command::UpdateObject { object: moved.clone() }).unwrap();
    let scaled = e.glyph_layout(ids[0]).unwrap();
    for (a, b) in plain.iter().zip(&scaled) {
        assert!(b.base.dist(Point::new(a.base.x * 2.0 + 10.0, a.base.y * 2.0 + 20.0)) < 1e-6);
        assert!((b.bounds.height() - 2.0 * a.bounds.height()).abs() < 1e-6);
    }

    // A rotated letter turns its frame; an arch lifts the middle letter.
    let mut rotated = moved.clone();
    rotated.transform = Affine::IDENTITY;
    if let Shape::Text(spec) = &mut rotated.shape {
        spec.glyph_overrides =
            vec![kasnak_core::GlyphOverride { index: 2, rotation_deg: 90.0, ..Default::default() }];
    }
    e.apply(Command::UpdateObject { object: rotated.clone() }).unwrap();
    let r = e.glyph_layout(ids[0]).unwrap();
    assert!((r[1].angle_deg - 90.0).abs() < 1e-6, "{}", r[1].angle_deg);
    assert!(r[1].centre.dist(plain[1].centre) < 1e-6, "rotation keeps the pivot");
    let mut arched = rotated;
    if let Shape::Text(spec) = &mut arched.shape {
        spec.glyph_overrides.clear();
    }
    arched.envelope = Some(kasnak_core::Envelope {
        top: [
            Point::new(0.0, 0.0),
            Point::new(1.0 / 3.0, -0.6),
            Point::new(2.0 / 3.0, -0.6),
            Point::new(1.0, 0.0),
        ],
        bottom: [
            Point::new(0.0, 1.0),
            Point::new(1.0 / 3.0, 0.4),
            Point::new(2.0 / 3.0, 0.4),
            Point::new(1.0, 1.0),
        ],
        preset: String::new(),
    });
    e.apply(Command::UpdateObject { object: arched }).unwrap();
    let a = e.glyph_layout(ids[0]).unwrap();
    assert!(a[1].centre.y < plain[1].centre.y - 1.0, "{:?} vs {:?}", a[1].centre, plain[1].centre);
    assert!(
        a[0].angle_deg < -5.0 && a[2].angle_deg > 5.0,
        "letters follow the arch: {} {}",
        a[0].angle_deg,
        a[2].angle_deg
    );

    let other = add_all(&mut e, vec![rect_fill(0.0, 0.0, 5.0, 5.0, 0)]);
    assert!(e.glyph_layout(other[0]).is_err());
    assert!(e.glyph_layout(ObjectId::new_v4()).is_err());
}

// ----- report inputs (guides, roster, hooping sheet) ----------------------------------------------

#[test]
fn report_inputs_guides_roster_and_hooping_sheet() {
    let mut e = Engine::new();
    let mut guide = rect_fill(-90.0, -40.0, 180.0, 80.0, 1);
    guide.guide = true;
    let mut name = text("Name");
    if let Shape::Text(spec) = &mut name.shape {
        spec.placeholder = Some("name".into());
    }
    let mut number = text("10");
    if let Shape::Text(spec) = &mut number.shape {
        spec.placeholder = Some("number".into());
    }
    number.transform = Affine::translate(0.0, 15.0);
    add_all(&mut e, vec![rect_fill(-80.0, -10.0, 160.0, 5.0, 0), name, number, guide]);
    // Guides: only the guide's outline.
    let guides = e.guide_outlines();
    assert_eq!(guides.len(), 1);
    assert!((Rect::from_points(guides[0].points.iter().copied()).width() - 180.0).abs() < 1e-6);
    // Roster with missing cells: filled with the placeholders' preview texts.
    assert!(e.resolved_roster().is_none());
    e.apply(Command::SetRoster {
        roster: Some(kasnak_core::Roster {
            columns: vec!["name".into(), "number".into(), "unused".into()],
            rows: vec![vec!["Ece".into()], vec!["Ali".into(), "7".into(), "x".into()]],
        }),
    })
    .unwrap();
    let r = e.resolved_roster().unwrap();
    assert_eq!(r.rows[0], vec!["Ece".to_string(), "10".into(), String::new()]);
    assert_eq!(r.rows[1], vec!["Ali".to_string(), "7".into(), "x".into()]);
    // No hoopings: an empty sheet.
    assert!(e.hooping_sheet(None).unwrap().is_empty());
    e.apply(Command::SetHoopings {
        hoopings: vec![hooping(Point::new(-35.0, 0.0)), hooping(Point::new(35.0, 0.0))],
    })
    .unwrap();
    let sheet = e.hooping_sheet(None).unwrap();
    let plan = e.hooping_plan().unwrap();
    assert_eq!(sheet.len(), 2);
    let ext = e.machine().formats.first().map(|f| f.to_ascii_lowercase()).unwrap();
    for (k, (entry, summary)) in sheet.iter().zip(&plan.hoopings).enumerate() {
        assert_eq!(entry.stitch_count, summary.stitch_count);
        assert_eq!(entry.threads.len(), summary.color_count);
        assert_eq!(entry.outlines, summary.outlines);
        assert!(entry.estimated_seconds > 0.0);
        assert_eq!(entry.file.as_deref(), Some(format!("Untitled - {} of 2.{ext}", k + 1).as_str()));
        assert_eq!(entry.name, format!("Hooping {}", k + 1));
    }
    assert!(sheet[0].marks_in.is_empty() && !sheet[0].marks_out.is_empty());
    assert_eq!(sheet[1].marks_in, sheet[0].marks_out);
    // The reports accept them (PDF bytes when the report crate is built in).
    for kind in [kasnak_report::ReportKind::Worksheet, kasnak_report::ReportKind::Hoopings] {
        let req = kasnak_report::ReportRequest { kind, ..Default::default() };
        let pdf = e.report(&req, None, None).unwrap();
        assert!(pdf.starts_with(b"%PDF"), "{kind:?}");
    }
}

// ----- appliqué fabric photos (AP-07) -------------------------------------------------------

#[test]
fn applique_fabric_photo_is_a_referenced_asset() {
    let mut e = Engine::new();
    let params = kasnak_core::AppliqueParams {
        fabric: Some(kasnak_core::AppliqueFabric {
            image: Some("img-felt.png".into()),
            ..Default::default()
        }),
        ..Default::default()
    };
    let patch =
        Object::new(Shape::Path { path: Path::rect(0.0, 0.0, 30.0, 20.0) }, StitchKind::Applique(params), 0);
    add_all(&mut e, vec![patch]);
    assert_eq!(referenced_assets(e.design()), vec!["img-felt.png".to_string()]);
}
