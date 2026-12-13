//! Engine unit tests (commands, history, caches, hit-testing, outlines, error policy,
//! previews, validation, stats).

use super::*;
use kasnak_core::{FillParams, Path, RunParams, SatinParams};

/// Test-only fault injection: objects named `__fail__` fail to generate, `__panic__` panic.
pub(crate) fn fault_injection(object: &Object) -> Result<()> {
    match object.name.as_str() {
        "__fail__" => Err(Error::Invalid("injected failure".into())),
        "__panic__" => panic!("injected panic"),
        _ => Ok(()),
    }
}

fn rect_fill(x: f64, y: f64, w: f64, h: f64, thread: usize) -> Object {
    Object::new(Shape::Path { path: Path::rect(x, y, w, h) }, StitchKind::Fill(FillParams::default()), thread)
}

fn run_line(a: Point, b: Point, thread: usize) -> Object {
    Object::new(
        Shape::Path { path: Path::polyline(&[a, b], false) },
        StitchKind::Run(RunParams::default()),
        thread,
    )
}

/// Imported (stitch-only) object: sewn exactly as given by every generator.
fn imported(stitches: Vec<StitchCmd>, thread: usize) -> Object {
    Object::new(Shape::Stitches { stitches }, StitchKind::Imported, thread)
}

fn add(e: &mut Engine, o: Object) -> ObjectId {
    let id = o.id;
    e.apply(Command::AddObject { object: o, index: None }).unwrap();
    id
}

/// Dense rows covering `[x, x+w] × [y, y+h]`, `spacing` apart.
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

fn codes(w: &[Warning]) -> Vec<&str> {
    w.iter().map(|w| w.code.as_str()).collect()
}

// ----- commands and history ----------------------------------------------------------------

#[test]
fn apply_undo_redo_and_labels() {
    let mut e = Engine::new();
    assert!(!e.can_undo());
    let r0 = e.revision();
    let id = add(&mut e, rect_fill(0.0, 0.0, 10.0, 10.0, 0));
    assert_eq!(e.design().objects.len(), 1);
    assert!(e.revision() > r0);
    assert_eq!(e.undo_label(), Some("Add object"));
    assert!(e.undo());
    assert_eq!(e.design().objects.len(), 0);
    assert_eq!(e.redo_label(), Some("Add object"));
    assert!(e.can_redo());
    assert!(e.redo());
    assert_eq!(e.design().objects.len(), 1);
    assert!(!e.redo());
    let p = e.stitch_pattern().unwrap();
    assert!(p.stitch_count() > 0);

    // A new command clears redo.
    e.undo();
    add(&mut e, rect_fill(20.0, 0.0, 5.0, 5.0, 1));
    assert!(!e.can_redo());
    assert!(e.design().object(id).is_none());

    e.apply(Command::RemoveObjects { ids: e.design().objects.iter().map(|o| o.id).collect() }).unwrap();
    assert_eq!(e.undo_label(), Some("Delete object"));
}

#[test]
fn batch_is_one_step_and_atomic() {
    let mut e = Engine::new();
    let a = rect_fill(0.0, 0.0, 10.0, 10.0, 0);
    let b = rect_fill(20.0, 0.0, 10.0, 10.0, 1);
    e.apply(Command::Batch {
        commands: vec![
            Command::AddObject { object: a.clone(), index: None },
            Command::AddObject { object: b.clone(), index: Some(0) },
        ],
        label: "Add two".into(),
    })
    .unwrap();
    assert_eq!(e.design().objects.iter().map(|o| o.id).collect::<Vec<_>>(), vec![b.id, a.id]);
    assert_eq!(e.undo_label(), Some("Add two"));
    let rev = e.revision();
    // Second command fails: nothing changes, no history entry.
    let err = e.apply(Command::Batch {
        commands: vec![
            Command::RemoveObjects { ids: vec![a.id] },
            Command::UpdateObject { object: rect_fill(0.0, 0.0, 1.0, 1.0, 0) },
        ],
        label: "bad".into(),
    });
    assert!(err.is_err());
    assert_eq!(e.design().objects.len(), 2);
    assert_eq!(e.revision(), rev);
    assert_eq!(e.undo_label(), Some("Add two"));
    e.undo();
    assert!(e.design().objects.is_empty());
}

#[test]
fn reorder_validation() {
    let mut e = Engine::new();
    let a = add(&mut e, rect_fill(0.0, 0.0, 10.0, 10.0, 0));
    let b = add(&mut e, rect_fill(20.0, 0.0, 10.0, 10.0, 1));
    assert!(e.apply(Command::Reorder { ids: vec![a, a] }).is_err());
    assert!(e.apply(Command::Reorder { ids: vec![a] }).is_err());
    assert_eq!(e.design().objects.len(), 2);
    e.apply(Command::Reorder { ids: vec![b, a] }).unwrap();
    assert_eq!(e.design().objects[0].id, b);
    assert_eq!(e.undo_label(), Some("Change sewing order"));
    // Adding a duplicate id fails.
    let dup = e.design().objects[0].clone();
    assert!(e.apply(Command::AddObject { object: dup, index: None }).is_err());
}

// ----- caches --------------------------------------------------------------------------------

#[test]
fn object_cache_invalidation() {
    let mut e = Engine::new();
    let id = add(&mut e, rect_fill(0.0, 0.0, 10.0, 10.0, 0));
    let s1 = e.object_stitches(id).unwrap();
    let s2 = e.object_stitches(id).unwrap();
    assert!(Arc::ptr_eq(&s1, &s2), "unchanged object is cached");

    // Palette and metadata do not affect generation.
    let mut palette = e.design().palette.clone();
    palette[0].name = "Changed".into();
    e.apply(Command::SetPalette { palette }).unwrap();
    assert!(Arc::ptr_eq(&s1, &e.object_stitches(id).unwrap()));

    // Geometry change regenerates.
    let mut o = e.design().object(id).unwrap().clone();
    o.transform = kasnak_core::Affine::translate(5.0, 0.0);
    e.apply(Command::UpdateObject { object: o }).unwrap();
    let s3 = e.object_stitches(id).unwrap();
    assert!(!Arc::ptr_eq(&s1, &s3));
    assert!((s3.bounds().min.x - s1.bounds().min.x - 5.0).abs() < 1e-6);

    // Fabric and machine changes regenerate.
    let mut settings = e.design().settings.clone();
    settings.fabric = "knit".into();
    e.apply(Command::SetSettings { settings: settings.clone() }).unwrap();
    let s4 = e.object_stitches(id).unwrap();
    assert!(!Arc::ptr_eq(&s3, &s4));
    settings.machine = "generic-dst".into();
    e.apply(Command::SetSettings { settings }).unwrap();
    let s5 = e.object_stitches(id).unwrap();
    assert!(!Arc::ptr_eq(&s4, &s5));
}

#[test]
fn pattern_cache_follows_revision() {
    let mut e = Engine::new();
    add(&mut e, rect_fill(0.0, 0.0, 10.0, 10.0, 0));
    let p1 = e.stitch_pattern().unwrap();
    assert!(Arc::ptr_eq(&p1, &e.stitch_pattern().unwrap()));
    add(&mut e, rect_fill(20.0, 0.0, 10.0, 10.0, 1));
    let p2 = e.stitch_pattern().unwrap();
    assert!(!Arc::ptr_eq(&p1, &p2));
    assert_eq!(p2.color_change_count(), 1);
    e.undo();
    let p3 = e.stitch_pattern().unwrap();
    assert_eq!(p3.stitch_count(), p1.stitch_count());
}

#[test]
fn invisible_objects_are_not_sewn() {
    let mut e = Engine::new();
    add(&mut e, rect_fill(0.0, 0.0, 10.0, 10.0, 0));
    let mut hidden = rect_fill(50.0, 0.0, 10.0, 10.0, 1);
    hidden.visible = false;
    add(&mut e, hidden);
    let p = e.stitch_pattern().unwrap();
    assert_eq!(p.threads.len(), 1);
    assert!(p.bounds().max.x < 20.0);
}

// ----- error policy ------------------------------------------------------------------------

#[test]
fn failing_object_does_not_fail_the_pattern() {
    let mut e = Engine::new();
    add(&mut e, rect_fill(0.0, 0.0, 10.0, 10.0, 0));
    let bad = add(&mut e, rect_fill(20.0, 0.0, 10.0, 10.0, 1).with_name("__fail__"));
    let crash = add(&mut e, rect_fill(40.0, 0.0, 10.0, 10.0, 2).with_name("__panic__"));
    add(&mut e, rect_fill(60.0, 0.0, 10.0, 10.0, 3));
    let p = e.stitch_pattern().unwrap();
    assert_eq!(p.threads.len(), 2, "the two good objects are planned");
    assert!(e.object_stitches(bad).is_err());
    assert!(e.object_stitches(crash).is_err());
    let failed = e.failed_objects();
    assert_eq!(failed.len(), 2);
    let w = e.validate().unwrap();
    let errs: Vec<&Warning> = w.iter().filter(|w| w.code == "object_failed").collect();
    assert_eq!(errs.len(), 2);
    assert!(errs.iter().all(|w| w.severity == Severity::Error));
    assert!(errs.iter().any(|w| w.object == Some(bad) && w.message.contains("injected failure")));
    assert!(errs.iter().any(|w| w.object == Some(crash) && w.message.contains("injected panic")));
    assert!(errs.iter().all(|w| w.position.is_some()));
    // Errors come first.
    assert_eq!(w[0].severity, Severity::Error);
    // Stats, export paths and bounds still work.
    assert!(e.stats().unwrap().stitch_count > 0);
    let bounds = e.object_bounds().unwrap();
    assert_eq!(bounds.len(), 4, "failed objects still have outline bounds");
    // Hit-testing a failed object still works (so the user can select and fix it).
    assert_eq!(e.hit_test(Point::new(25.0, 5.0), 0.5).unwrap(), Some(bad));
}

// ----- preview -------------------------------------------------------------------------------

#[test]
fn preview_pattern_leaves_document_untouched() {
    let mut e = Engine::new();
    let id = add(&mut e, rect_fill(0.0, 0.0, 10.0, 10.0, 0));
    let before = e.stitch_pattern().unwrap();
    let rev = e.revision();
    let design = e.design_arc();
    let cached = e.object_stitches(id).unwrap();

    let extra = rect_fill(30.0, 0.0, 10.0, 10.0, 2);
    let preview = e.preview_pattern(Command::AddObject { object: extra.clone(), index: None }).unwrap();
    assert!(preview.stitch_count() > before.stitch_count());
    assert_eq!(preview.color_change_count(), 1);

    assert_eq!(e.revision(), rev);
    assert!(Arc::ptr_eq(&design, &e.design_arc()));
    assert_eq!(e.undo_label(), Some("Add object"));
    assert!(!e.can_redo());
    assert!(Arc::ptr_eq(&before, &e.stitch_pattern().unwrap()), "pattern cache untouched");
    assert!(Arc::ptr_eq(&cached, &e.object_stitches(id).unwrap()), "object cache reused");

    // Applying the previewed command reuses the preview's generated stitches.
    e.apply(Command::AddObject { object: extra.clone(), index: None }).unwrap();
    let after = e.stitch_pattern().unwrap();
    assert_eq!(after.commands, preview.commands);

    // Invalid commands fail without side effects.
    assert!(e.preview_pattern(Command::UpdateObject { object: rect_fill(0.0, 0.0, 1.0, 1.0, 0) }).is_err());
    assert_eq!(e.design().objects.len(), 2);
}

// ----- auto-sequence -----------------------------------------------------------------------

#[test]
fn new_designs_group_colours_at_planning() {
    let mut e = Engine::new();
    let ids: Vec<ObjectId> = [2usize, 3, 2, 3]
        .iter()
        .enumerate()
        .map(|(k, t)| add(&mut e, rect_fill(k as f64 * 30.0, 0.0, 10.0, 10.0, *t)))
        .collect();
    let colour_changes = |e: &mut Engine| e.stitch_pattern().unwrap().color_change_count();
    assert_eq!(colour_changes(&mut e), 1);
    assert_eq!(e.block_palette_slots().unwrap(), vec![Some(2), Some(3)]);
    assert_eq!(e.stats().unwrap().color_changes, 1);
    // The list keeps its order; only the sewing order is grouped.
    assert_eq!(e.design().objects.iter().map(|o| o.id).collect::<Vec<_>>(), ids);
    // "Sew exactly as listed".
    let mut settings = e.design().settings.clone();
    settings.sew_as_listed = Some(true);
    e.apply(Command::SetSettings { settings: settings.clone() }).unwrap();
    assert_eq!(colour_changes(&mut e), 3);
    // A design from before defaults 6 sews as listed until grouping is turned on (D-45).
    settings.sew_as_listed = None;
    settings.defaults_version = 5;
    e.apply(Command::SetSettings { settings: settings.clone() }).unwrap();
    assert_eq!(colour_changes(&mut e), 3);
    settings.sew_as_listed = Some(false);
    e.apply(Command::SetSettings { settings }).unwrap();
    assert_eq!(colour_changes(&mut e), 1);
}

#[test]
fn auto_sequence_is_one_undo_step() {
    let mut e = Engine::new();
    // The manual step on a design sewn as listed (planning would group these colours itself).
    let mut settings = e.design().settings.clone();
    settings.sew_as_listed = Some(true);
    e.apply(Command::SetSettings { settings }).unwrap();
    let ids: Vec<ObjectId> = [2usize, 3, 2, 3]
        .iter()
        .enumerate()
        .map(|(k, t)| add(&mut e, rect_fill(k as f64 * 30.0, 0.0, 10.0, 10.0, *t)))
        .collect();
    assert_eq!(e.stitch_pattern().unwrap().color_change_count(), 3);
    let w = e.validate().unwrap();
    assert!(codes(&w).contains(&"too_many_color_changes"), "{w:?}");
    e.auto_sequence().unwrap();
    assert_eq!(e.undo_label(), Some("Auto-sequence"));
    assert_eq!(e.stitch_pattern().unwrap().color_change_count(), 1);
    assert!(!codes(&e.validate().unwrap()).contains(&"too_many_color_changes"));
    let mut order: Vec<ObjectId> = e.design().objects.iter().map(|o| o.id).collect();
    order.sort();
    let mut expected = ids.clone();
    expected.sort();
    assert_eq!(order, expected);
    // Already optimal: no new undo step.
    let rev = e.revision();
    e.auto_sequence().unwrap();
    assert_eq!(e.revision(), rev);
    e.undo();
    assert_eq!(e.design().objects.iter().map(|o| o.id).collect::<Vec<_>>(), ids);
}

// ----- outlines, bounds, hit-testing -------------------------------------------------------

#[test]
fn outlines_per_shape() {
    let mut e = Engine::new();
    let mut r = rect_fill(0.0, 0.0, 10.0, 5.0, 0);
    r.transform = kasnak_core::Affine::translate(1.0, 2.0);
    let rid = add(&mut e, r);
    let out = e.object_outlines(rid).unwrap();
    assert_eq!(out.len(), 1);
    assert!(out[0].closed);
    assert_eq!(out[0].points[0], Point::new(1.0, 2.0));

    let col = Object::new(
        Shape::Column {
            rail_a: Path::polyline(&[Point::new(0.0, 0.0), Point::new(20.0, 0.0)], false),
            rail_b: Path::polyline(&[Point::new(0.0, 3.0), Point::new(20.0, 3.0)], false),
            rungs: vec![],
        },
        StitchKind::Satin(SatinParams::default()),
        0,
    );
    let cid = add(&mut e, col);
    assert_eq!(e.object_outlines(cid).unwrap().len(), 2);

    let pts = Object::new(
        Shape::Points { points: vec![Point::new(0.0, 0.0), Point::new(1.0, 1.0)] },
        StitchKind::Manual,
        0,
    );
    let pid = add(&mut e, pts);
    let o = e.object_outlines(pid).unwrap();
    assert_eq!(o.len(), 1);
    assert!(!o[0].closed);

    let st = imported(
        vec![
            StitchCmd::stitch(Point::new(0.0, 0.0)),
            StitchCmd::stitch(Point::new(2.0, 0.0)),
            StitchCmd::new(2.0, 0.0, CmdKind::Trim),
            StitchCmd::jump(Point::new(10.0, 0.0)),
            StitchCmd::stitch(Point::new(12.0, 0.0)),
        ],
        0,
    );
    let sid = add(&mut e, st);
    assert_eq!(e.object_outlines(sid).unwrap().len(), 2);

    // Text: glyph outlines once kasnak-text is implemented; until then a clear error.
    let text = Object::new(
        Shape::Text(kasnak_core::TextSpec { text: "Hi".into(), ..Default::default() }),
        StitchKind::Satin(SatinParams::default()),
        0,
    );
    let tid = add(&mut e, text);
    match e.object_outlines(tid) {
        Ok(polys) => assert!(!polys.is_empty()),
        Err(err) => assert!(matches!(err, Error::NotImplemented(_)), "{err}"),
    }
    assert!(e.object_outlines(uuid_of_nothing()).is_err());
}

fn uuid_of_nothing() -> ObjectId {
    rect_fill(0.0, 0.0, 1.0, 1.0, 0).id
}

#[test]
fn hit_test_rules() {
    let mut e = Engine::new();
    let below = add(&mut e, rect_fill(0.0, 0.0, 20.0, 20.0, 0));
    let above = add(&mut e, rect_fill(10.0, 10.0, 20.0, 20.0, 1));
    let line = add(&mut e, run_line(Point::new(50.0, 0.0), Point::new(70.0, 0.0), 2));
    let mut donut = Object::new(
        Shape::Path {
            path: Path {
                subpaths: vec![
                    Path::rect(100.0, 0.0, 30.0, 30.0).subpaths[0].clone(),
                    Path::rect(110.0, 10.0, 10.0, 10.0).subpaths[0].clone(),
                ],
            },
        },
        StitchKind::Fill(FillParams::default()),
        3,
    );
    donut.name = "donut".into();
    let donut = add(&mut e, donut);

    assert_eq!(e.hit_test(Point::new(5.0, 5.0), 0.1).unwrap(), Some(below));
    assert_eq!(e.hit_test(Point::new(15.0, 15.0), 0.1).unwrap(), Some(above), "topmost wins");
    assert_eq!(e.hit_test(Point::new(40.0, 40.0), 0.1).unwrap(), None);
    assert_eq!(e.hit_test(Point::new(60.0, 0.4), 0.5).unwrap(), Some(line));
    assert_eq!(e.hit_test(Point::new(60.0, 2.0), 0.5).unwrap(), None, "open path: distance only");
    assert_eq!(e.hit_test(Point::new(105.0, 5.0), 0.1).unwrap(), Some(donut));
    assert_eq!(e.hit_test(Point::new(115.0, 15.0), 0.1).unwrap(), None, "even-odd hole");
    assert_eq!(e.hit_test(Point::new(f64::NAN, 0.0), 1.0).unwrap(), None);

    // Locked and hidden objects are skipped.
    let mut o = e.design().object(above).unwrap().clone();
    o.locked = true;
    e.apply(Command::UpdateObject { object: o.clone() }).unwrap();
    assert_eq!(e.hit_test(Point::new(15.0, 15.0), 0.1).unwrap(), Some(below));
    o.locked = false;
    o.visible = false;
    e.apply(Command::UpdateObject { object: o }).unwrap();
    assert_eq!(e.hit_test(Point::new(15.0, 15.0), 0.1).unwrap(), Some(below));
    assert_eq!(e.hit_test(Point::new(25.0, 25.0), 0.1).unwrap(), None);
}

#[test]
fn hit_test_columns_and_stitches() {
    let mut e = Engine::new();
    let col = add(
        &mut e,
        Object::new(
            Shape::Column {
                rail_a: Path::polyline(&[Point::new(0.0, 0.0), Point::new(20.0, 0.0)], false),
                rail_b: Path::polyline(&[Point::new(0.0, 4.0), Point::new(20.0, 4.0)], false),
                rungs: vec![],
            },
            StitchKind::Satin(SatinParams::default()),
            0,
        ),
    );
    let st = add(
        &mut e,
        imported(
            vec![StitchCmd::stitch(Point::new(0.0, 50.0)), StitchCmd::stitch(Point::new(10.0, 50.0))],
            1,
        ),
    );
    assert_eq!(e.hit_test(Point::new(10.0, 2.0), 0.0).unwrap(), Some(col));
    assert_eq!(e.hit_test(Point::new(5.0, 50.3), 0.5).unwrap(), Some(st));
    assert_eq!(e.hit_test(Point::new(5.0, 52.0), 0.5).unwrap(), None);
    // Satin ring (closed rails, as kasnak-svg makes from closed strokes).
    let ring = add(
        &mut e,
        Object::new(
            Shape::Column {
                rail_a: Path::ellipse(100.0, 0.0, 10.0, 10.0),
                rail_b: Path::ellipse(100.0, 0.0, 7.0, 7.0),
                rungs: vec![],
            },
            StitchKind::Satin(SatinParams::default()),
            2,
        ),
    );
    let outlines = e.object_outlines(ring).unwrap();
    assert_eq!(outlines.len(), 2);
    assert!(outlines.iter().all(|p| p.closed));
    assert_eq!(e.hit_test(Point::new(108.5, 0.0), 0.1).unwrap(), Some(ring));
    assert_eq!(e.hit_test(Point::new(100.0, 0.0), 0.1).unwrap(), None, "the hole of the ring");
    assert!(!codes(&e.validate().unwrap()).contains(&"satin_too_wide"));
}

#[test]
fn bounds_and_marquee() {
    let mut e = Engine::new();
    let a = add(&mut e, rect_fill(0.0, 0.0, 10.0, 10.0, 0));
    let b = add(&mut e, rect_fill(20.0, 0.0, 10.0, 10.0, 1));
    let mut hidden = rect_fill(40.0, 0.0, 5.0, 5.0, 1);
    hidden.visible = false;
    add(&mut e, hidden);
    let bounds = e.object_bounds().unwrap();
    assert_eq!(bounds.len(), 2);
    assert_eq!(bounds[0].0, a);
    let r = bounds[0].1;
    assert!(r.min.x >= -1.0 && r.max.x <= 11.0);

    let all = Rect::new(Point::new(-5.0, -5.0), Point::new(35.0, 15.0));
    assert_eq!(e.objects_in_rect(all).unwrap(), vec![a, b]);
    // Corners in any order.
    let reversed = Rect::new(Point::new(15.0, 15.0), Point::new(-5.0, -5.0));
    assert_eq!(e.objects_in_rect(reversed).unwrap(), vec![a]);
    // Partially covered objects are not selected; locked ones neither.
    assert!(e.objects_in_rect(Rect::from_xywh(5.0, -5.0, 30.0, 20.0)).unwrap() == vec![b]);
    let mut o = e.design().object(b).unwrap().clone();
    o.locked = true;
    e.apply(Command::UpdateObject { object: o }).unwrap();
    assert_eq!(e.objects_in_rect(all).unwrap(), vec![a]);
}

// ----- validation and stats ------------------------------------------------------------------

#[test]
fn validate_hoop_rules() {
    // UX F1: with no hoop chosen, the machine's first (default) hoop is checked — the hoop the
    // UI shows. generic-vp3's default hoop is 100 × 100 mm.
    let mut e = Engine::new();
    add(&mut e, rect_fill(-45.0, -45.0, 90.0, 90.0, 0));
    assert!(!codes(&e.validate().unwrap()).contains(&"hoop_too_small"), "90 mm fits the default hoop");
    let mut big = Engine::new();
    add(&mut big, rect_fill(-50.5, -10.0, 101.0, 20.0, 0));
    let w = big.validate().unwrap();
    let h = w.iter().find(|w| w.code == "hoop_too_small").expect("101 mm is too wide for 100 × 100");
    assert_eq!(h.severity, Severity::Error);
    assert!(h.message.contains("default hoop") && h.message.contains("no hoop chosen"), "{}", h.message);
    assert!(h.message.contains("120 × 115"), "suggests a hoop that fits: {}", h.message);

    let mut e = Engine::new();
    add(&mut e, rect_fill(-75.0, -10.0, 150.0, 20.0, 0));
    let mut s = e.design().settings.clone();
    s.hoop = Some("100x100".into());
    e.apply(Command::SetSettings { settings: s.clone() }).unwrap();
    let w = e.validate().unwrap();
    let h = w.iter().find(|w| w.code == "hoop_too_small").expect("too small");
    assert_eq!(h.severity, Severity::Error);
    assert!(!h.message.contains("no hoop chosen"));
    s.hoop = Some("240x150".into());
    e.apply(Command::SetSettings { settings: s.clone() }).unwrap();
    assert!(!codes(&e.validate().unwrap()).contains(&"hoop_too_small"));
    // Off-centre design inside a big enough hoop.
    add(&mut e, rect_fill(100.0, 0.0, 30.0, 10.0, 0));
    assert!(codes(&e.validate().unwrap()).contains(&"outside_hoop"));
    // Off-centre in the default hoop (no hoop chosen).
    let mut off = Engine::new();
    add(&mut off, rect_fill(30.0, 0.0, 40.0, 10.0, 0));
    let w = off.validate().unwrap();
    let o = w.iter().find(|w| w.code == "outside_hoop").expect("outside the default hoop");
    assert!(o.message.contains("default hoop"), "{}", o.message);
    // Unknown ids fall back to the defaults.
    s.hoop = Some("nope".into());
    s.machine = "no-such-machine".into();
    s.fabric = "no-such-fabric".into();
    e.apply(Command::SetSettings { settings: s }).unwrap();
    let c = e.validate().unwrap();
    for code in ["unknown_hoop", "unknown_machine", "unknown_fabric", "hoop_too_small"] {
        assert!(codes(&c).contains(&code), "{code}");
    }
}

#[test]
fn validate_object_rules() {
    let mut e = Engine::new();
    let tiny = add(&mut e, rect_fill(0.0, 0.0, 0.5, 0.5, 0));
    let bad_thread = add(&mut e, rect_fill(10.0, 0.0, 10.0, 10.0, 99));
    let wide = add(
        &mut e,
        Object::new(
            Shape::Column {
                rail_a: Path::polyline(&[Point::new(30.0, 0.0), Point::new(50.0, 0.0)], false),
                rail_b: Path::polyline(&[Point::new(30.0, 10.0), Point::new(50.0, 10.0)], false),
                rungs: vec![],
            },
            StitchKind::Satin(SatinParams::default()),
            0,
        ),
    );
    let short = add(
        &mut e,
        imported(
            vec![
                StitchCmd::stitch(Point::new(0.0, 40.0)),
                StitchCmd::stitch(Point::new(2.0, 40.0)),
                StitchCmd::stitch(Point::new(2.1, 40.0)),
                StitchCmd::stitch(Point::new(4.0, 40.0)),
            ],
            0,
        ),
    );
    let empty = add(&mut e, imported(vec![StitchCmd::jump(Point::new(0.0, 60.0))], 0));
    let w = e.validate().unwrap();
    let find = |code: &str, id: ObjectId| w.iter().any(|w| w.code == code && w.object == Some(id));
    assert!(find("tiny_object", tiny), "{w:#?}");
    assert!(find("thread_out_of_range", bad_thread));
    assert!(find("satin_too_wide", wide));
    assert!(find("stitch_too_short", short));
    // Generators may reject an object without needle points (then it is `object_failed`).
    assert!(find("empty_object", empty) || find("object_failed", empty));
    assert!(w.iter().all(|w| !w.message.is_empty() && !w.code.is_empty()));
}

#[test]
fn validate_density() {
    let mut e = Engine::new();
    // Three stacked layers at the D-33 spacing (0.2 mm rows, ~15 mm/mm², like a professional
    // design where layers overlap) are fine.
    for _ in 0..3 {
        add(&mut e, imported(rows(0.0, 0.0, 10.0, 10.0, 0.2), 0));
    }
    assert!(!codes(&e.validate().unwrap()).contains(&"density_too_high"));
    // Five stacked layers are too dense: one area, one warning naming the topmost object.
    let mut top = ObjectId::nil();
    for _ in 0..2 {
        top = add(&mut e, imported(rows(0.0, 0.0, 10.0, 10.0, 0.2), 0));
    }
    let w = e.validate().unwrap();
    let d: Vec<&Warning> = w.iter().filter(|w| w.code == "density_too_high").collect();
    assert_eq!(d.len(), 1, "one area: {d:#?}");
    assert_eq!(d[0].object, Some(top));
    let p = d[0].position.unwrap();
    assert!(p.x >= 0.0 && p.x <= 10.0 && p.y >= 0.0 && p.y <= 10.0);

    // Many dense areas: one summary plus the worst three.
    let mut e = Engine::new();
    for k in 0..6 {
        let x = k as f64 * 30.0;
        for _ in 0..(5 + k % 2) {
            add(&mut e, imported(rows(x, 0.0, 8.0, 8.0, 0.2), 0));
        }
    }
    let w = e.validate().unwrap();
    let d: Vec<&Warning> = w.iter().filter(|w| w.code == "density_too_high").collect();
    assert_eq!(d.len(), 4, "{d:#?}");
    assert!(d[0].object.is_none() && d[0].message.contains("6 areas"), "{}", d[0].message);
    assert!(d[1..].iter().all(|w| w.object.is_some() && w.position.is_some()));
}

#[test]
fn stats_and_time_estimate() {
    let mut e = Engine::new();
    add(&mut e, rect_fill(0.0, 0.0, 10.0, 10.0, 0));
    add(&mut e, rect_fill(30.0, 0.0, 10.0, 10.0, 1));
    let s = e.stats().unwrap();
    let p = e.stitch_pattern().unwrap();
    assert_eq!(s.object_count, 2);
    assert_eq!(s.stitch_count, p.stitch_count());
    assert_eq!(s.color_changes, 1);
    assert_eq!(s.thread_count, 2);
    assert!(s.trim_count >= 1);
    assert!(s.width_mm >= 40.0 - 1.0);
    let min = s.stitch_count as f64 * 60.0 / 650.0 + 45.0;
    assert!(s.estimated_seconds >= min, "{} < {min}", s.estimated_seconds);
    assert_eq!(Engine::new().stats().unwrap().stitch_count, 0);
}

// ----- files and helpers -------------------------------------------------------------------

#[test]
fn save_kas_survives_missing_renderer_and_roundtrips() {
    let mut e = Engine::new();
    add(&mut e, rect_fill(0.0, 0.0, 10.0, 10.0, 0));
    add(&mut e, rect_fill(0.0, 0.0, 10.0, 10.0, 0).with_name("__fail__"));
    let bytes = e.save_kas().unwrap();
    let mut f = Engine::new();
    f.load_kas(&bytes).unwrap();
    assert_eq!(f.design(), e.design());
    assert!(!f.can_undo());
}

#[test]
fn pattern_to_objects_imports_blocks() {
    let pattern = StitchPattern {
        commands: vec![
            StitchCmd::stitch(Point::new(0.0, 0.0)),
            StitchCmd::stitch(Point::new(1.0, 0.0)),
            StitchCmd::new(1.0, 0.0, CmdKind::Trim),
            StitchCmd::new(1.0, 0.0, CmdKind::ColorChange),
            StitchCmd::jump(Point::new(5.0, 0.0)),
            StitchCmd::stitch(Point::new(6.0, 0.0)),
            StitchCmd::new(6.0, 0.0, CmdKind::ColorChange),
            StitchCmd::stitch(Point::new(7.0, 0.0)),
            StitchCmd::new(7.0, 0.0, CmdKind::End),
        ],
        threads: vec![],
        name: String::new(),
    };
    let (objects, threads) = pattern_to_objects(&pattern, "rose");
    assert_eq!(objects.len(), 3);
    assert_eq!(threads.len(), 3);
    assert!(threads.windows(2).all(|w| w[0].color != w[1].color));
    assert_eq!(objects[0].name, "rose #1");
    assert!(!objects[0].locks.tie_in && !objects[0].locks.tie_off);
    assert_eq!(objects[2].thread, 2);
    // Import into an engine and plan: same stitch count, two color changes.
    let mut e = Engine::new();
    let ids = e.add_imported(objects, &threads, "Import").unwrap();
    assert_eq!(ids.len(), 3);
    let p = e.stitch_pattern().unwrap();
    assert_eq!(p.stitch_count(), pattern.stitch_count());
    assert_eq!(p.color_change_count(), 2);
    assert_eq!(file_stem("C:\\x\\rose.dst"), "rose");
    assert_eq!(file_stem("a/b.c/rose"), "rose");
}

#[test]
fn machine_file_cut_then_move_is_not_sewn() {
    // Two runs 20 mm apart with a cut between: VP3 stores the move after the cut and the next
    // needle drop as one record, which reads back as a stitch right after the trim.
    let mut commands = vec![StitchCmd::stitch(Point::new(0.0, 0.0))];
    commands.extend((1..=5).map(|i| StitchCmd::stitch(Point::new(i as f64, 0.0))));
    commands.push(StitchCmd::new(5.0, 0.0, CmdKind::Trim));
    commands.push(StitchCmd::jump(Point::new(5.0, 10.0)));
    commands.extend((0..=5).map(|i| StitchCmd::stitch(Point::new(5.0 + i as f64, 10.0))));
    commands.push(StitchCmd::new(10.0, 10.0, CmdKind::End));
    let pattern = StitchPattern { commands, threads: vec![], name: String::new() };
    let mut e = Engine::new();
    let bytes = kasnak_formats::write(Format::Vp3, &pattern, &e.machine()).unwrap();
    let read = kasnak_formats::read(Format::Vp3, &bytes).unwrap();
    let after = read.commands.iter().position(|c| c.kind == CmdKind::Trim).unwrap() + 1;
    assert_eq!(read.commands[after].kind, CmdKind::Stitch, "VP3 merges the move into the next stitch");
    e.import_machine_file("cut.vp3", &bytes).unwrap();
    let p = e.stitch_pattern().unwrap();
    // The cut stays between the two runs.
    let at = |q: Point| p.commands.iter().position(|c| c.kind == CmdKind::Stitch && c.pos() == q).unwrap();
    let between = &p.commands[at(Point::new(5.0, 0.0))..at(Point::new(5.0, 10.0))];
    assert!(between.iter().any(|c| c.kind == CmdKind::Trim), "{:?}", p.commands);
    assert_eq!(p.stitch_count(), pattern.stitch_count(), "no stitches sewn across the cut");
    // Nothing is drawn between the runs: the preview walk sees no stitch longer than 1 mm.
    let mut pen: Option<Point> = None;
    for c in &p.commands {
        match c.kind {
            CmdKind::Stitch => {
                assert!(pen.is_none_or(|q| q.dist(c.pos()) <= 1.0 + 1e-9), "thread drawn to {:?}", c.pos());
                pen = Some(c.pos());
            }
            CmdKind::Jump | CmdKind::Trim => pen = None,
            _ => {}
        }
    }
}

#[test]
fn encode_commands_flags() {
    let cmds = vec![
        StitchCmd::stitch(Point::new(1.0, 2.0)),
        StitchCmd::new(1.0, 2.0, CmdKind::ColorChange),
        StitchCmd::jump(Point::new(3.0, 4.0)),
        StitchCmd::new(3.0, 4.0, CmdKind::End),
    ];
    let b = encode_commands(&cmds);
    assert_eq!(b.len(), 48);
    let flags = |i: usize| u32::from_le_bytes(b[i * 12 + 8..i * 12 + 12].try_into().unwrap());
    assert_eq!(flags(0), 0);
    assert_eq!(flags(1), 3);
    assert_eq!(flags(2), 1 | (1 << 8));
    assert_eq!(flags(3), 5 | (1 << 8));
    assert_eq!(f32::from_le_bytes(b[12..16].try_into().unwrap()), 1.0);
}

#[test]
fn fonts_and_profiles() {
    let f = Engine::fonts();
    assert_eq!(f.builtin.first().map(|s| s.as_str()), Some(kasnak_core::DEFAULT_BUILTIN_FONT));
    assert!(!Engine::machines().is_empty());
    assert!(!Engine::fabrics().is_empty());
    assert!(!Engine::thread_charts().is_empty());
}

#[test]
fn validate_stitch_lengths_directly() {
    // Generators split long stitches, so check the rule on hand-made generated stitches.
    let design = Design::new();
    let machine = kasnak_core::defaults::machine_by_id("generic-vp3").unwrap();
    let o = imported(vec![], 0);
    let s = Arc::new(ObjectStitches::new(
        o.id,
        vec![
            StitchCmd::stitch(Point::new(0.0, 0.0)),
            StitchCmd::stitch(Point::new(9.5, 0.0)),
            StitchCmd::stitch(Point::new(9.6, 0.0)),
            StitchCmd::stitch(Point::new(12.0, 0.0)),
        ],
    ));
    let pattern = StitchPattern::default();
    let input = validate::ValidateInput {
        design: &design,
        machine: &machine,
        machine_known: true,
        machine_adjusted: Vec::new(),
        fabric_known: true,
        pattern: &pattern,
        objects: vec![validate::ObjectResult { object: &o, stitches: Ok(s), narrow: None, font_min: None }],
        resequenced: None,
        backdrop_missing: None,
        lace: Vec::new(),
    };
    let w = validate::validate(&input);
    let long = w.iter().find(|w| w.code == "stitch_too_long").expect("long");
    assert_eq!(long.object, Some(o.id));
    assert_eq!(long.position, Some(Point::new(9.5, 0.0)));
    assert!(long.message.contains("9.5"));
    let short = w.iter().find(|w| w.code == "stitch_too_short").expect("short");
    assert_eq!(short.position, Some(Point::new(9.6, 0.0)));

    let empty = imported(vec![], 0);
    let input = validate::ValidateInput {
        design: &design,
        machine: &machine,
        machine_known: true,
        machine_adjusted: Vec::new(),
        fabric_known: true,
        pattern: &pattern,
        objects: vec![validate::ObjectResult {
            object: &empty,
            stitches: Ok(Arc::new(ObjectStitches::new(empty.id, vec![]))),
            narrow: None,
            font_min: None,
        }],
        resequenced: None,
        backdrop_missing: None,
        lace: Vec::new(),
    };
    let w = validate::validate(&input);
    assert_eq!(codes(&w), vec!["empty_object"]);
}

#[test]
fn unix_timestamps_to_calendar() {
    let t = timestamp_from_unix(0);
    assert_eq!((t.year, t.month, t.day, t.hour, t.minute, t.second), (1970, 1, 1, 0, 0, 0));
    let t = timestamp_from_unix(951_782_400);
    assert_eq!((t.year, t.month, t.day), (2000, 2, 29));
    let t = timestamp_from_unix(1_792_244_730);
    assert_eq!((t.year, t.month, t.day, t.hour, t.minute, t.second), (2026, 10, 17, 13, 45, 30));
    let t = timestamp_from_unix(1_798_761_599);
    assert_eq!((t.year, t.month, t.day, t.hour, t.minute, t.second), (2026, 12, 31, 23, 59, 59));
    #[cfg(not(target_arch = "wasm32"))]
    assert!(current_timestamp().is_some_and(|t| t.year >= 2024));
}

#[test]
fn imported_stops_survive_as_color_changes() {
    let black = Thread::new(kasnak_core::Rgb::new(0, 0, 0), "Black");
    let pattern = StitchPattern {
        commands: vec![
            StitchCmd::stitch(Point::new(0.0, 0.0)),
            StitchCmd::stitch(Point::new(2.0, 0.0)),
            StitchCmd::new(2.0, 0.0, CmdKind::Stop),
            StitchCmd::stitch(Point::new(4.0, 0.0)),
            StitchCmd::stitch(Point::new(6.0, 0.0)),
            StitchCmd::new(6.0, 0.0, CmdKind::End),
        ],
        threads: vec![black.clone()],
        name: String::new(),
    };
    let (objects, threads) = pattern_to_objects(&pattern, "appl");
    assert_eq!(objects.len(), 2);
    assert_eq!(threads.len(), 1);
    assert_eq!(objects[0].thread, objects[1].thread);
    // Through a VP3 file and the engine: the pause becomes a color change to a renamed copy of
    // the same thread.
    let mut e = Engine::new();
    match kasnak_formats::write(Format::Vp3, &pattern, &e.machine()) {
        Ok(bytes) => {
            e.import_machine_file("appl.vp3", &bytes).unwrap();
            let p = e.stitch_pattern().unwrap();
            assert_eq!(p.color_change_count() + p.stop_count(), 1, "{:?}", p.commands);
            assert_eq!(p.threads.len(), 2);
            assert_eq!(p.threads[0].color, p.threads[1].color);
        }
        Err(Error::NotImplemented(_)) => eprintln!("SKIPPED: VP3 writer not implemented"),
        Err(other) => panic!("{other}"),
    }
}

#[test]
fn kas_unknown_data_survives_open_and_save() {
    // A legacy bare-JSON design with members from a "future" version.
    let mut e = Engine::new();
    add(&mut e, rect_fill(0.0, 0.0, 10.0, 10.0, 0));
    let mut v = serde_json::to_value(e.design()).unwrap();
    v["future_feature"] = serde_json::json!({ "level": 3 });
    v["objects"][0]["sparkle"] = serde_json::json!(true);
    let bytes = serde_json::to_vec(&v).unwrap();

    let mut opened = Engine::new();
    opened.load_kas(&bytes).unwrap();
    assert_eq!(opened.design().objects.len(), 1);
    let saved = opened.save_kas().unwrap();
    let file = kasnak_file::load_kas_file(&saved).unwrap();
    assert!(file.extras.has_unknown_fields(), "unknown members are written back");
    let mut again = Engine::new();
    again.load_kas(&saved).unwrap();
    let file2 = kasnak_file::load_kas_file(&again.save_kas().unwrap()).unwrap();
    assert_eq!(file2.extras, file.extras);

    // A new document forgets them.
    again.new_design();
    let file3 = kasnak_file::load_kas_file(&again.save_kas().unwrap()).unwrap();
    assert!(file3.extras.is_empty());
}

#[test]
fn centre_line_satin_loops_are_hollow() {
    let mut e = Engine::new();
    let loop_obj = Object::new(
        Shape::Path { path: Path::ellipse(50.0, 0.0, 20.0, 20.0) },
        StitchKind::Satin(SatinParams { width: 3.0, centre_line: true, ..Default::default() }),
        0,
    );
    let id = add(&mut e, loop_obj.clone());
    // On the loop: within width / 2 + tolerance of the centre line.
    assert_eq!(e.hit_test(Point::new(71.2, 0.0), 0.1).unwrap(), Some(id));
    assert_eq!(e.hit_test(Point::new(50.0, 21.4), 0.1).unwrap(), Some(id));
    assert_eq!(e.hit_test(Point::new(74.0, 0.0), 0.1).unwrap(), None);
    // Inside the loop: hollow, unless generated stitches really cover it (generators that do
    // not support `centre_line` yet fill the shape).
    let centre = Point::new(50.0, 0.0);
    let s = e.object_stitches(id).unwrap();
    if geometry::dist_to_stitches(centre, &s.stitches) > 0.1 {
        assert_eq!(e.hit_test(centre, 0.1).unwrap(), None, "the inside of a satin loop is hollow");
    } else {
        eprintln!("PENDING: kasnak-stitch does not sew centre_line satin loops as loops yet");
    }
    // Validation uses `width` for centre-line satins.
    assert!(!codes(&e.validate().unwrap()).contains(&"satin_too_wide"));
    let mut wide = loop_obj;
    wide.stitch = StitchKind::Satin(SatinParams { width: 9.0, centre_line: true, ..Default::default() });
    e.apply(Command::UpdateObject { object: wide }).unwrap();
    let w = e.validate().unwrap();
    let sw = w.iter().find(|w| w.code == "satin_too_wide").expect("9 mm loop is too wide");
    assert!(sw.message.contains("9.0"), "{}", sw.message);
}

#[test]
fn validate_checks_the_planned_stream() {
    let design = Design::new();
    let machine = kasnak_core::defaults::machine_by_id("generic-vp3").unwrap();
    let cmds = vec![
        StitchCmd::stitch(Point::new(0.0, 0.0)),
        StitchCmd::stitch(Point::new(5.0, 0.0)),
        StitchCmd::stitch(Point::new(5.1, 0.0)),
        StitchCmd::stitch(Point::new(14.0, 0.0)),
        StitchCmd::new(14.0, 0.0, CmdKind::End),
    ];
    let pattern = StitchPattern { commands: cmds.clone(), ..Default::default() };
    let run = |objects: Vec<validate::ObjectResult>| {
        validate::validate(&validate::ValidateInput {
            design: &design,
            machine: &machine,
            machine_known: true,
            machine_adjusted: Vec::new(),
            fabric_known: true,
            pattern: &pattern,
            objects,
            resequenced: None,
            backdrop_missing: None,
            lace: Vec::new(),
        })
    };
    // Stitches added by planning (no object has them): design-level warnings.
    let w = run(vec![]);
    let short = w.iter().find(|w| w.code == "stitch_too_short").expect("short");
    assert_eq!(short.object, None);
    assert_eq!(short.position, Some(Point::new(5.1, 0.0)));
    assert!(short.message.contains("planning"));
    assert!(w.iter().any(|w| w.code == "stitch_too_long" && w.object.is_none()));
    // The same stitches reported for their object are not repeated.
    let o = imported(vec![], 0);
    let s = Arc::new(ObjectStitches::new(o.id, cmds[..4].to_vec()));
    let w = run(vec![validate::ObjectResult { object: &o, stitches: Ok(s), narrow: None, font_min: None }]);
    assert_eq!(w.iter().filter(|w| w.code == "stitch_too_short").count(), 1);
    assert_eq!(w.iter().filter(|w| w.code == "stitch_too_long").count(), 1);
    assert!(w.iter().all(|w| w.object == Some(o.id) || !w.code.starts_with("stitch_too")));
}

#[test]
fn machine_file_threads_replace_palette_of_empty_design() {
    let thread = |hex: &str, name: &str, code: &str| Thread {
        color: kasnak_core::Rgb::from_hex(hex).unwrap(),
        name: name.into(),
        brand: Some("Isacord".into()),
        code: Some(code.into()),
    };
    // "Poppy" has the same color as the default palette's "Red": it must keep its own data.
    let poppy = thread("#c8102e", "Poppy", "1902");
    let navy = thread("#0a1a4a", "Navy", "3644");
    let mut src = Engine::new();
    src.apply(Command::SetPalette { palette: vec![poppy.clone(), navy.clone()] }).unwrap();
    add(&mut src, rect_fill(0.0, 0.0, 10.0, 10.0, 0));
    add(&mut src, rect_fill(20.0, 0.0, 10.0, 10.0, 1));
    let mut meta = src.design().meta.clone();
    meta.name = "Badge".into();
    src.apply(Command::SetMeta { meta }).unwrap();
    let vp3 = src.export(Format::Vp3).unwrap();

    let mut e = Engine::new();
    e.import_machine_file("badge.vp3", &vp3).unwrap();
    assert_eq!(e.design().palette, vec![poppy.clone(), navy.clone()], "no default threads left");
    assert!(["Badge", "badge"].contains(&e.design().meta.name.as_str()), "{}", e.design().meta.name);
    assert_eq!(e.undo_label(), Some("Import machine file"));
    // Brand and code survive import → export.
    let again = kasnak_formats::read(Format::Vp3, &e.export(Format::Vp3).unwrap()).unwrap();
    assert_eq!(again.threads, vec![poppy.clone(), navy.clone()]);

    // Importing into a design that already has objects keeps its palette and title.
    let before = e.design().palette.clone();
    e.import_machine_file("other.vp3", &vp3).unwrap();
    assert_eq!(&e.design().palette[..before.len()], &before[..]);
    assert!(["Badge", "badge"].contains(&e.design().meta.name.as_str()));
}

#[test]
fn kas_metadata_and_defaults_version_round_trip() {
    let mut e = Engine::new();
    assert_eq!(e.design().settings.defaults_version, kasnak_core::defaults::DEFAULTS_VERSION);
    add(&mut e, rect_fill(0.0, 0.0, 20.0, 10.0, 0));
    add(&mut e, rect_fill(30.0, 0.0, 10.0, 10.0, 2));
    let mut settings = e.design().settings.clone();
    settings.defaults_version = 7; // e.g. a design made with other defaults
    e.apply(Command::SetSettings { settings }).unwrap();
    let mut meta = e.design().meta.clone();
    meta.name = "Badge".into();
    e.apply(Command::SetMeta { meta }).unwrap();
    let pattern = e.stitch_pattern().unwrap();

    let bytes = e.save_kas().unwrap();
    let m = kasnak_file::read_metadata(&bytes).unwrap();
    assert_eq!(m.title.as_deref(), Some("Badge"));
    assert_eq!(m.stitch_count, Some(pattern.stitch_count() as u64));
    assert_eq!(m.color_count, Some(2));
    assert_eq!(m.trim_count, Some(pattern.trim_count() as u64));
    assert_eq!(m.defaults_version, Some(7));
    assert_eq!(m.threads.as_ref().map(|t| t.len()), Some(2));

    let mut loaded = Engine::new();
    loaded.load_kas(&bytes).unwrap();
    assert_eq!(loaded.design().settings.defaults_version, 7, "loaded designs keep their version");
    loaded.new_design();
    assert_eq!(loaded.design().settings.defaults_version, kasnak_core::defaults::DEFAULTS_VERSION);

    // A design that fails to plan still saves (summary without counts).
    let mut broken = Engine::new();
    add(&mut broken, rect_fill(0.0, 0.0, 5.0, 5.0, 0).with_name("__panic__"));
    let bytes = broken.save_kas().unwrap();
    assert!(kasnak_file::read_metadata(&bytes).is_ok());
}

#[test]
fn emb_files_are_refused_clearly() {
    let mut e = Engine::new();
    let rev = e.revision();
    match e.import_file("Logo.EMB", b"\x00\x01not really emb") {
        Err(Error::Unsupported(msg)) => {
            assert_eq!(msg, EMB_UNSUPPORTED);
            assert_eq!(
                msg,
                "EMB design data is encrypted by its vendor and can't be opened. In your embroidery software, \
                 export the design as VP3, DST or PES and open that file here. Kasnak can show the EMB preview."
            );
            assert!(msg.contains("export the design as VP3, DST or PES"));
            assert!(msg.contains("can't be opened"));
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(e.revision(), rev);
}

#[test]
fn read_emb_rejects_non_emb_data() {
    assert!(Engine::read_emb(b"definitely not an OLE2 compound file").is_err());
}

#[test]
fn backdrop_assets_store_undo_and_kas() {
    let png = crate::assets::tests::tiny_png();
    let mut e = Engine::new();
    assert!(e.put_asset(b"nope", "x.txt").is_err());
    assert!(e.put_asset(&vec![0u8; MAX_ASSET_BYTES + 1], "big.png").is_err());
    let name = e.put_asset(&png, "photo.png").unwrap();
    assert!(name.starts_with("backdrop-") && name.ends_with(".png"));
    assert_eq!(e.put_asset(&png, "again.png").unwrap(), name, "content-addressed");
    assert_eq!(e.asset(&name).unwrap().as_slice(), png.as_slice());
    assert!(!e.can_undo(), "storing an asset is not an undo step");

    let backdrop =
        kasnak_core::Backdrop { asset: name.clone(), width: 80.0, height: 40.0, ..Default::default() };
    e.apply(Command::SetBackdrop { backdrop: Some(backdrop.clone()) }).unwrap();
    assert_eq!(e.undo_label(), Some("Change backdrop"));
    add(&mut e, rect_fill(0.0, 0.0, 10.0, 10.0, 0));
    assert!(!codes(&e.validate().unwrap()).contains(&"backdrop_missing"));

    // .kas round trip: the asset is saved under assets/ and loaded back.
    let bytes = e.save_kas().unwrap();
    let mut f = Engine::new();
    f.load_kas(&bytes).unwrap();
    assert_eq!(f.design().backdrop, Some(backdrop.clone()));
    assert_eq!(f.asset(&name).unwrap().as_slice(), png.as_slice());
    assert_eq!(f.asset_names(), vec![name.clone()]);
    let file = kasnak_file::load_kas_file(&bytes).unwrap();
    assert!(file.extras.entries.iter().any(|(p, _)| p == &format!("assets/{name}")));
    // Saving again does not duplicate the entry.
    let again = kasnak_file::load_kas_file(&f.save_kas().unwrap()).unwrap();
    assert_eq!(again.extras.entries.iter().filter(|(p, _)| p.starts_with("assets/")).count(), 1);

    // Removing the backdrop: the asset survives undo / redo, and is still saved while an undo
    // step uses it; a new document forgets it.
    f.apply(Command::SetBackdrop { backdrop: None }).unwrap();
    let saved = kasnak_file::load_kas_file(&f.save_kas().unwrap()).unwrap();
    assert!(
        !saved.extras.entries.iter().any(|(p, _)| p.starts_with("assets/")),
        "unused assets are not saved"
    );
    assert!(f.asset(&name).is_some(), "kept for undo");
    assert!(f.undo());
    assert_eq!(f.design().backdrop, Some(backdrop.clone()));
    assert!(f.asset(&name).is_some());
    f.new_design();
    assert!(f.asset(&name).is_none());

    // A backdrop whose image is missing is reported.
    let mut g = Engine::new();
    g.apply(Command::SetBackdrop { backdrop: Some(backdrop) }).unwrap();
    let w = g.validate().unwrap();
    assert!(codes(&w).contains(&"backdrop_missing"), "{w:?}");
}

#[test]
fn digitize_backdrop_region_checks_placement() {
    let png = crate::assets::tests::tiny_png();
    let mut e = Engine::new();
    let opts = AutoDigitizeOptions::default();
    assert!(matches!(e.digitize_backdrop_region(Point::ZERO, &opts, 10.0), Err(Error::Invalid(_))));
    let name = e.put_asset(&png, "p.png").unwrap();
    let backdrop = kasnak_core::Backdrop { asset: name, width: 20.0, height: 10.0, ..Default::default() };
    e.apply(Command::SetBackdrop { backdrop: Some(backdrop) }).unwrap();
    // Off the image.
    assert!(matches!(e.digitize_backdrop_region(Point::new(50.0, 0.0), &opts, 10.0), Err(Error::Invalid(_))));
}

#[test]
fn digitize_backdrop_region_on_rotated_backdrop() {
    // 200 × 120 px: white, a red rectangle (x 110..170, y 30..90) and a blue disc.
    let png = crate::assets::tests::png_rgb(200, 120, |x, y| {
        let (fx, fy) = (x as f64, y as f64);
        if (110.0..170.0).contains(&fx) && (30.0..90.0).contains(&fy) {
            [220, 30, 30]
        } else if (fx - 50.0).powi(2) + (fy - 60.0).powi(2) < 25.0f64.powi(2) {
            [20, 40, 200]
        } else {
            [255, 255, 255]
        }
    });
    let mut e = Engine::new();
    let name = e.put_asset(&png, "art.png").unwrap();
    // 0.5 mm per pixel, rotated 30° clockwise, off-centre.
    let backdrop = kasnak_core::Backdrop {
        asset: name,
        center: Point::new(15.0, -10.0),
        width: 100.0,
        height: 60.0,
        rotation_deg: 30.0,
        ..Default::default()
    };
    e.apply(Command::SetBackdrop { backdrop: Some(backdrop.clone()) }).unwrap();
    let to_design = crate::assets::pixel_to_design(&backdrop, (200, 120)).unwrap();
    let click = to_design.apply(Point::new(140.0, 60.0));
    let palette_before = e.design().palette.len();
    let ids = e.digitize_backdrop_region(click, &AutoDigitizeOptions::default(), 0.0).unwrap();
    assert!(!ids.is_empty());
    assert_eq!(e.undo_label(), Some("Digitize region"));
    // The region's red thread was merged into the palette.
    let t = e.design().thread_of(e.design().object(ids[0]).unwrap());
    assert!(t.color.r > 150 && t.color.g < 90 && t.color.b < 90, "{t:?}");
    assert!(e.design().palette.len() >= palette_before);
    // The objects lie where the red rectangle is drawn: every outline point maps back into it.
    let mut sum = Point::ZERO;
    let mut n = 0.0;
    for id in &ids {
        for poly in e.object_outlines(*id).unwrap() {
            for p in poly.points {
                let q = crate::assets::design_to_pixel(&backdrop, (200, 120), p).expect("on the image");
                assert!(
                    q.x > 107.0 && q.x < 173.0 && q.y > 27.0 && q.y < 93.0,
                    "outline point at pixel {q:?}"
                );
                sum += q;
                n += 1.0;
            }
        }
    }
    let centre = sum * (1.0 / n);
    assert!(centre.dist(Point::new(140.0, 60.0)) < 4.0, "centre at pixel {centre:?}");
    // Stitches are generated, inside the rotated rectangle.
    let s = e.object_stitches(ids[0]).unwrap();
    assert!(s.stitch_count() > 50);
    for c in s.stitches.iter().filter(|c| c.kind == CmdKind::Stitch) {
        let q = crate::assets::design_to_pixel(&backdrop, (200, 120), c.pos()).expect("stitch on the image");
        assert!(q.x > 104.0 && q.x < 176.0 && q.y > 24.0 && q.y < 96.0, "stitch at pixel {q:?}");
    }
    // One undo removes the whole region.
    assert!(e.undo());
    assert!(ids.iter().all(|id| e.design().object(*id).is_none()));
    // Clicking the white background is refused cleanly or gives a region; never panics.
    let _ = e.digitize_backdrop_region(
        to_design.apply(Point::new(5.0, 5.0)),
        &AutoDigitizeOptions::default(),
        0.0,
    );
}

#[test]
fn saved_kas_has_os_thumbnail() {
    let mut e = Engine::new();
    add(&mut e, rect_fill(0.0, 0.0, 30.0, 20.0, 2));
    let bytes = e.save_kas().unwrap();
    let jpeg = kasnak_file::read_thumbnail_jpeg(&bytes).expect("thumbnail.jpg");
    assert!(jpeg.starts_with(&[0xFF, 0xD8, 0xFF]));
    let img = image::load_from_memory(&jpeg).unwrap();
    assert_eq!((img.width(), img.height()), (512, 512));
    // The design still loads, and an empty design still saves.
    let mut f = Engine::new();
    f.load_kas(&bytes).unwrap();
    assert_eq!(f.design().objects.len(), 1);
    assert!(Engine::new().save_kas().is_ok());
}

#[test]
fn stats_distinguish_threads_from_color_blocks() {
    let mut e = Engine::new();
    // Red, blue, red, kept in this order by layering (each overlaps the previous one).
    add(&mut e, rect_fill(0.0, 0.0, 20.0, 20.0, 2));
    add(&mut e, rect_fill(5.0, 5.0, 10.0, 10.0, 3));
    add(&mut e, rect_fill(8.0, 8.0, 4.0, 4.0, 2));
    let s = e.stats().unwrap();
    assert_eq!(s.thread_count, 3, "color blocks");
    assert_eq!(s.color_changes, 2);
    assert_eq!(s.distinct_threads, 2, "spools");
    let json = serde_json::to_value(&s).unwrap();
    assert_eq!(json["distinct_threads"], 2);
    let empty = Engine::new().stats().unwrap();
    assert_eq!((empty.thread_count, empty.distinct_threads), (0, 0));
}
