//! Wave K5 engine tests: linked copies (D-59), split at a point (SM-04), appliqué batching
//! (AP-06), basting (HO-10) and multi-hooping plan / export (D-58).

use super::*;
use kasnak_core::{
    Affine, AppliqueParams, Basting, DesignMeta, FillParams, GroupId, Hoop, Hooping, Link, LinkKind,
    MirrorAxis, Path, RunParams,
};

fn p(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

fn rect_fill(x: f64, y: f64, w: f64, h: f64, thread: usize) -> Object {
    Object::new(Shape::Path { path: Path::rect(x, y, w, h) }, StitchKind::Fill(FillParams::default()), thread)
}

fn add_all(e: &mut Engine, objects: Vec<Object>) {
    let commands = objects.into_iter().map(|object| Command::AddObject { object, index: None }).collect();
    e.apply(Command::Batch { commands, label: "test".into() }).unwrap();
}

fn count(p: &StitchPattern, k: CmdKind) -> usize {
    p.commands.iter().filter(|c| c.kind == k).count()
}

// ----- links (D-59) ------------------------------------------------------------------------

#[test]
fn wreath_copies_follow_the_source_in_one_undo_step() {
    let mut e = Engine::new();
    let source = rect_fill(20.0, -3.0, 8.0, 6.0, 1);
    let copies: Vec<Object> = (0..11).map(|_| rect_fill(0.0, 0.0, 1.0, 1.0, 0)).collect();
    let ids: Vec<ObjectId> = copies.iter().map(|c| c.id).collect();
    let mut objects = vec![source.clone()];
    objects.extend(copies);
    let link = Link {
        id: GroupId::new_v4(),
        source: source.id,
        copies: ids.clone(),
        kind: LinkKind::Wreath { count: 12, centre: Point::ZERO, kaleidoscope: false },
        sync_thread: true,
    };
    let mut commands: Vec<Command> =
        objects.into_iter().map(|object| Command::AddObject { object, index: None }).collect();
    commands.push(Command::SetLinks { links: vec![link] });
    e.apply(Command::Batch { commands, label: "Wreath".into() }).unwrap();
    // Copy 3 (a quarter turn) is the source turned by 90°.
    let c = e.design().object(ids[2]).unwrap().clone();
    assert_eq!(c.thread, 1);
    assert!(c.transform.apply(p(24.0, 0.0)).dist(p(0.0, 24.0)) < 1e-9);
    // Edit the source: every copy follows, in the same undo step.
    let mut moved = source.clone();
    moved.shape = Shape::Path { path: Path::rect(30.0, -3.0, 8.0, 6.0) };
    moved.thread = 2;
    let started = std::time::Instant::now();
    e.apply(Command::UpdateObject { object: moved }).unwrap();
    let sync_ms = started.elapsed().as_secs_f64() * 1000.0;
    let pattern_started = std::time::Instant::now();
    let pattern = e.stitch_pattern().unwrap();
    let regen_ms = pattern_started.elapsed().as_secs_f64() * 1000.0;
    eprintln!("12-copy wreath: apply + sync {sync_ms:.2} ms, regenerate + plan {regen_ms:.1} ms");
    let c = e.design().object(ids[2]).unwrap();
    assert_eq!(c.thread, 2);
    assert!(c.transform.apply(p(34.0, 0.0)).dist(p(0.0, 34.0)) < 1e-9);
    assert!(pattern.stitch_count() > 0);
    assert!(e.undo());
    assert_eq!(e.design().object(ids[2]).unwrap().thread, 1, "one undo step restores the copies too");
    // Deleting a copy keeps the others in place; deleting the source drops the link.
    e.redo();
    e.apply(Command::RemoveObjects { ids: vec![ids[0]] }).unwrap();
    assert!(e.design().links[0].copies[0].is_nil());
    assert_eq!(e.design().links[0].copies[1], ids[1]);
    e.apply(Command::RemoveObjects { ids: vec![source.id] }).unwrap();
    assert!(e.design().links.is_empty());
    assert_eq!(e.design().objects.len(), 10);
}

#[test]
fn mirror_copy_previews_follow_a_dragged_source() {
    let mut e = Engine::new();
    let source = rect_fill(5.0, 0.0, 10.0, 10.0, 0);
    let copy = rect_fill(0.0, 0.0, 1.0, 1.0, 0);
    add_all(&mut e, vec![source.clone(), copy.clone()]);
    e.apply(Command::SetLinks {
        links: vec![Link {
            id: GroupId::new_v4(),
            source: source.id,
            copies: vec![copy.id],
            kind: LinkKind::Mirror { axis: MirrorAxis::Horizontal, centre: Point::ZERO },
            sync_thread: true,
        }],
    })
    .unwrap();
    let mut dragged = source.clone();
    dragged.transform = Affine::translate(10.0, 0.0);
    let preview = e.preview_pattern(Command::UpdateObject { object: dragged }).unwrap();
    let b = Rect::from_points(preview.commands.iter().filter(|c| c.kind == CmdKind::Stitch).map(|c| c.pos()));
    assert!(b.min.x < -24.0 && b.max.x > 24.0, "the mirrored copy moved too: {b:?}");
}

// ----- split at a point (SM-04) --------------------------------------------------------------

#[test]
fn split_object_is_one_undo_step() {
    let mut e = Engine::new();
    let run = Object::new(
        Shape::Path { path: Path::polyline(&[p(0.0, 0.0), p(40.0, 0.0)], false) },
        StitchKind::Run(RunParams::default()),
        0,
    );
    let fill = rect_fill(0.0, 10.0, 30.0, 20.0, 1);
    add_all(&mut e, vec![run.clone(), fill.clone()]);
    let before = e.stitch_pattern().unwrap().stitch_count();
    let second = e.split_object_at(run.id, p(10.0, 1.0)).unwrap();
    assert_eq!(e.design().objects.len(), 3);
    assert_eq!(e.design().object_index(second), Some(1));
    let third = e.split_object_at(fill.id, p(15.0, 20.0)).unwrap();
    assert_eq!(e.design().objects.len(), 4);
    assert_eq!(e.design().object_index(third), Some(3));
    let after = e.stitch_pattern().unwrap();
    assert!(after.stitch_count() as f64 > 0.9 * before as f64);
    assert_eq!(e.undo_label(), Some("Split object"));
    e.undo();
    e.undo();
    assert_eq!(e.design().objects.len(), 2);
    assert!(e.split_object_at(run.id, p(0.0, 0.0)).is_err(), "nothing to split at an end");
}

// ----- appliqué batching (AP-06) -------------------------------------------------------------

#[test]
fn batch_applique_cuts_lower_pieces_and_shares_stops() {
    let mut e = Engine::new();
    let app = |x: f64, y: f64| {
        Object::new(
            Shape::Path { path: Path::rect(x, y, 30.0, 30.0) },
            StitchKind::Applique(AppliqueParams::default()),
            0,
        )
    };
    let (lower, upper) = (app(0.0, 0.0), app(15.0, 15.0));
    add_all(&mut e, vec![lower.clone(), upper.clone()]);
    let separate = e.stitch_pattern().unwrap();
    assert_eq!(count(&separate, CmdKind::Stop), 4);
    e.batch_applique(&[lower.id, upper.id]).unwrap();
    assert_eq!(e.undo_label(), Some("Batch appliqué"));
    // The lower piece reaches 1 mm under the upper one.
    let Shape::Path { path } = &e.design().object(lower.id).unwrap().shape else { panic!() };
    let lb = path.bounds();
    assert!((lb.max.x - 30.0).abs() < 1e-6 && path.subpaths[0].nodes.len() > 4, "{lb:?}");
    assert_eq!(e.design().branches.len(), 1);
    let batched = e.stitch_pattern().unwrap();
    let st = e.stats().unwrap();
    eprintln!(
        "appliqué batch: stops {} → {}, trims {} → {}, stitches {} → {}",
        count(&separate, CmdKind::Stop),
        count(&batched, CmdKind::Stop),
        count(&separate, CmdKind::Trim),
        count(&batched, CmdKind::Trim),
        separate.stitch_count(),
        batched.stitch_count()
    );
    assert_eq!(st.stops, 2);
    assert!(batched.stitch_count() < separate.stitch_count());
    assert!(e.batch_applique(&[lower.id]).is_err());
}

// ----- basting (HO-10) -----------------------------------------------------------------------

#[test]
fn basting_first_adds_one_colour_block_and_keeps_exports_valid() {
    let mut e = Engine::new();
    add_all(&mut e, vec![rect_fill(-20.0, -10.0, 40.0, 20.0, 0), rect_fill(-5.0, -5.0, 10.0, 10.0, 1)]);
    let before = e.stats().unwrap();
    let mut settings = e.design().settings.clone();
    settings.basting = Basting::First;
    e.apply(Command::SetSettings { settings }).unwrap();
    let after = e.stats().unwrap();
    assert_eq!(after.color_changes, before.color_changes + 1);
    assert_eq!(e.block_palette_slots().unwrap().len(), after.thread_count);
    assert!(after.width_mm > before.width_mm + 9.0);
    assert!(!e.export(Format::Dst).unwrap().is_empty());
    assert_eq!(e.thread_usage().unwrap().len(), 2);
}

// ----- multi-hooping (D-58) ------------------------------------------------------------------

fn hooping(center: Point) -> Hooping {
    Hooping {
        id: GroupId::new_v4(),
        name: format!("at {:.0}", center.x),
        hoop: Hoop::new("h100", "100 × 100", 100.0, 100.0),
        center,
        rotation_deg: 0.0,
    }
}

#[test]
fn two_hoopings_split_a_wide_design() {
    let mut e = Engine::new();
    e.apply(Command::SetMeta { meta: DesignMeta { name: "Border".into(), ..Default::default() } }).unwrap();
    // A 170 mm wide fill (must be split), a small fill in each half (whole), a small fill in
    // the overlap (whole, in the first hooping).
    add_all(
        &mut e,
        vec![
            rect_fill(-85.0, -20.0, 170.0, 15.0, 0),
            rect_fill(-70.0, 10.0, 20.0, 20.0, 1),
            rect_fill(50.0, 10.0, 20.0, 20.0, 1),
            rect_fill(-3.0, 10.0, 6.0, 6.0, 2),
        ],
    );
    e.apply(Command::SetHoopings { hoopings: vec![hooping(p(-45.0, 0.0)), hooping(p(45.0, 0.0))] }).unwrap();
    let started = std::time::Instant::now();
    let plan = e.hooping_plan().unwrap();
    eprintln!("2-hooping plan: {:.1} ms", started.elapsed().as_secs_f64() * 1000.0);
    assert!(plan.uncovered.is_empty(), "{:?}", plan.warnings);
    assert_eq!(plan.hoopings.len(), 2);
    assert!(plan.warnings.iter().any(|w| w.code == "hooping_split"));
    assert!(plan.hoopings.iter().all(|h| h.stitch_count > 0 && !h.outlines.is_empty()));
    // Marks for the live preview: hooping 1 leaves them, hooping 2 aligns to the same points.
    assert!(plan.hoopings[0].marks_in.is_empty() && !plan.hoopings[0].marks_out.is_empty());
    assert_eq!(plan.hoopings[1].marks_in, plan.hoopings[0].marks_out);
    assert!(plan.hoopings[1].marks_in.iter().all(|m| m.x.abs() < 5.0), "marks in the overlap");
    // Each hooping's stream is centred on its hoop and stays inside the field.
    for i in 0..2 {
        let pat = e.hooping_pattern(i).unwrap();
        for c in pat.commands.iter().filter(|c| c.kind == CmdKind::Stitch) {
            assert!(c.x.abs() <= 50.0 && c.y.abs() <= 50.0, "hooping {i}: {c:?}");
        }
        // Registration marks: crosshair arms of 3 mm sewn in both hoopings.
        let first = pat.commands.iter().find(|c| c.kind == CmdKind::Stitch).unwrap();
        if i == 1 {
            assert!(first.x < -40.0, "hooping 2 starts with its marks in the overlap: {first:?}");
        }
    }
    // Overlap: both parts of the wide fill reach past the split line (x = 0) by 1 mm.
    let h1 = e.hooping_pattern(0).unwrap();
    let h2 = e.hooping_pattern(1).unwrap();
    let max1 = h1
        .commands
        .iter()
        .filter(|c| c.kind == CmdKind::Stitch && c.y < -4.0)
        .map(|c| c.x - 45.0)
        .fold(f64::MIN, f64::max);
    let min2 = h2
        .commands
        .iter()
        .filter(|c| c.kind == CmdKind::Stitch && c.y < -4.0)
        .map(|c| c.x + 45.0)
        .fold(f64::MAX, f64::min);
    assert!(max1 >= 0.99 && min2 <= -0.99, "{max1} {min2}");
    let files = e.export_hoopings(Format::Dst, &ExportOptions::default()).unwrap();
    assert_eq!(files.len(), 2);
    assert_eq!(files[0].name, "Border - 1 of 2.dst");
    assert!(files.iter().all(|f| !f.bytes.is_empty()));
    // The main pattern is unchanged by the hoopings (D-45).
    let mut plain = Engine::with_design(e.design().clone());
    let mut d = plain.design().clone();
    d.hoopings.clear();
    plain = Engine::with_design(d);
    assert_eq!(plain.stitch_pattern().unwrap().commands, e.stitch_pattern().unwrap().commands);
}

#[test]
fn uncovered_designs_are_reported_and_not_exported() {
    let mut e = Engine::new();
    add_all(&mut e, vec![rect_fill(-80.0, -10.0, 160.0, 20.0, 0)]);
    e.apply(Command::SetHoopings { hoopings: vec![hooping(p(-30.0, 0.0))] }).unwrap();
    let plan = e.hooping_plan().unwrap();
    assert!(!plan.uncovered.is_empty());
    assert!(plan.warnings.iter().any(|w| w.code == "hooping_uncovered" && w.severity == Severity::Error));
    assert!(e.export_hoopings(Format::Dst, &ExportOptions::default()).is_err());
    let mut none = Engine::new();
    assert!(none.hooping_plan().is_err());
}

/// 3-hooping split of a ~50k-stitch design (D-47 budget: < 1 s in release).
#[test]
#[ignore]
fn three_hooping_split_timing() {
    let mut e = Engine::new();
    let mut objects = Vec::new();
    for k in 0..12 {
        let x = -120.0 + k as f64 * 20.0;
        objects.push(rect_fill(x, -45.0, 18.0, 90.0, k % 3));
        objects.push(rect_fill(x + 4.0, -40.0, 10.0, 80.0, (k + 1) % 3));
    }
    add_all(&mut e, objects);
    let n = e.stitch_pattern().unwrap().stitch_count();
    e.apply(Command::SetHoopings {
        hoopings: vec![hooping(p(-85.0, 0.0)), hooping(p(0.0, 0.0)), hooping(p(85.0, 0.0))],
    })
    .unwrap();
    let started = std::time::Instant::now();
    let plan = e.hooping_plan().unwrap();
    let plan_ms = started.elapsed().as_secs_f64() * 1000.0;
    let started = std::time::Instant::now();
    let files = e.export_hoopings(Format::Dst, &ExportOptions::default()).unwrap();
    let export_ms = started.elapsed().as_secs_f64() * 1000.0;
    let parts: usize = plan.hoopings.iter().map(|h| h.stitch_count).sum();
    eprintln!(
        "{n} stitches, 3 hoopings ({parts} stitches in parts): plan {plan_ms:.0} ms, export {export_ms:.0} ms"
    );
    assert_eq!(files.len(), 3);
    assert!(plan.uncovered.is_empty());
}
