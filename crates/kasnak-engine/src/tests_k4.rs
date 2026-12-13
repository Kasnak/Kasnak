//! Wave K4 tests: guide objects (OS-13), envelopes (LT-11, AR-21), convert text to objects
//! (LT-18), roster export (LT-22), multi-thread text, embedded font assets and the D-45 rule
//! (designs without the new fields generate, plan and export bit for bit as before).

use super::*;
use kasnak_core::{
    Affine, Connector, Envelope, FillParams, FontRef, Group, GroupId, Path, Roster, RunParams, SatinParams,
    TextSpec,
};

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

fn satin_line(a: Point, b: Point, thread: usize) -> Object {
    Object::new(
        Shape::Path { path: Path::polyline(&[a, b], false) },
        StitchKind::Satin(SatinParams { width: 3.0, ..Default::default() }),
        thread,
    )
}

fn text(s: &str, thread: usize) -> Object {
    let spec = TextSpec { text: s.into(), height_mm: 10.0, ..TextSpec::default() };
    Object::new(Shape::Text(spec), StitchKind::Satin(SatinParams::default()), thread)
}

fn column(thread: usize) -> Object {
    Object::new(
        Shape::Column {
            rail_a: Path::polyline(&[Point::new(-20.0, 30.0), Point::new(20.0, 30.0)], false),
            rail_b: Path::polyline(&[Point::new(-20.0, 34.0), Point::new(20.0, 34.0)], false),
            rungs: vec![[Point::new(0.0, 30.0), Point::new(2.0, 34.0)]],
        },
        StitchKind::Satin(SatinParams::default()),
        thread,
    )
}

fn add_all(e: &mut Engine, objects: Vec<Object>) -> Vec<ObjectId> {
    let ids = objects.iter().map(|o| o.id).collect();
    let commands = objects.into_iter().map(|object| Command::AddObject { object, index: None }).collect();
    e.apply(Command::Batch { commands, label: "test".into() }).unwrap();
    ids
}

fn arch() -> Envelope {
    Envelope {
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
        preset: "arch_up".into(),
    }
}

/// A design using every kind of object but none of the K4 fields.
fn rich_design() -> Engine {
    let mut e = Engine::new();
    let mut imported = Object::new(
        Shape::Stitches {
            stitches: (0..40)
                .map(|i| StitchCmd::stitch(Point::new(30.0 + i as f64 * 0.5, (i % 2) as f64)))
                .collect(),
        },
        StitchKind::Imported,
        3,
    );
    imported.locks.tie_in = false;
    let mut moved = text("Kasnak", 2);
    moved.transform = Affine::translate(0.0, -30.0);
    add_all(
        &mut e,
        vec![
            rect_fill(-30.0, -10.0, 25.0, 20.0, 0),
            satin_line(Point::new(-30.0, 15.0), Point::new(10.0, 18.0), 1),
            run_line(Point::new(-30.0, 22.0), Point::new(25.0, 24.0), 1),
            column(0),
            moved,
            imported,
            Object::new(
                Shape::Points {
                    points: vec![Point::new(0.0, 40.0), Point::new(3.0, 41.0), Point::new(6.0, 40.0)],
                },
                StitchKind::Manual,
                2,
            ),
        ],
    );
    e
}

/// The pre-K4 generation path, written out: text glyphs joined with jumps, everything else
/// straight to the generators.
fn old_generate(
    o: &Object,
    machine: &MachineProfile,
    fabric: &FabricProfile,
    version: u32,
) -> ObjectStitches {
    let ctx = kasnak_stitch::GenContext { fabric, machine };
    if let Shape::Text(_) = &o.shape {
        let mut all: Vec<StitchCmd> = Vec::new();
        for g in kasnak_text::expand_text_with(o, version).unwrap() {
            let s = kasnak_stitch::generate_with(&g, &ctx, version).unwrap();
            if let Some(entry) = s.entry()
                && !all.is_empty()
            {
                all.push(StitchCmd::jump(entry));
            }
            all.extend(s.stitches);
        }
        return ObjectStitches::new(o.id, all);
    }
    let mut s = kasnak_stitch::generate_with(o, &ctx, version).unwrap();
    s.object = o.id;
    s
}

// ----- D-45: designs without the new fields are unchanged ---------------------------------------

#[test]
fn designs_without_k4_fields_are_bit_identical() {
    let mut e = rich_design();
    let design = e.design_arc();
    let machine = e.machine();
    let fabric = e.fabric();
    let version = design.settings.defaults_version;
    let old: Vec<Arc<ObjectStitches>> =
        design.objects.iter().map(|o| Arc::new(old_generate(o, &machine, &fabric, version))).collect();
    for (o, s) in design.objects.iter().zip(&old) {
        assert_eq!(*e.object_stitches(o.id).unwrap(), **s, "object {}", o.name);
    }
    let expected = plan_design(&design, &old).unwrap();
    let pattern = e.stitch_pattern().unwrap();
    assert_eq!(*pattern, expected);
    let write = kasnak_formats::WriteOptions {
        name: Some(design.meta.name.clone()).filter(|n| !n.trim().is_empty()),
        timestamp: current_timestamp(),
    };
    for format in [Format::Dst, Format::Pes, Format::Vp3] {
        let a = e.export(format).unwrap();
        let b = kasnak_formats::write_with_options(format, &expected, &machine, &write).unwrap();
        // JEF-like timestamps aside, the bytes are equal.
        assert_eq!(a, b, "{format:?}");
    }

    // Explicit "no effect" values change nothing either: identity envelopes, guide = false.
    let before = (*pattern).clone();
    let stats = e.stats().unwrap();
    let mut changed = (*e.design_arc()).clone();
    for o in &mut changed.objects {
        o.envelope = Some(Envelope::default());
        o.guide = false;
    }
    let mut e2 = Engine::with_design(changed);
    assert_eq!(*e2.stitch_pattern().unwrap(), before);
    assert_eq!(e2.stats().unwrap(), stats);
    assert_eq!(e2.validate().unwrap(), e.validate().unwrap());
}

// ----- guides (OS-13) ---------------------------------------------------------------------

#[test]
fn guides_are_never_stitched() {
    let mut plain = Engine::new();
    let base =
        vec![rect_fill(0.0, 0.0, 20.0, 10.0, 0), run_line(Point::new(0.0, 20.0), Point::new(30.0, 20.0), 1)];
    add_all(&mut plain, base.clone());
    let mut guided = Engine::new();
    add_all(&mut guided, base.clone());
    let mut g1 = rect_fill(-5.0, -5.0, 40.0, 40.0, 3);
    g1.guide = true;
    g1.name = "garment outline".into();
    let mut g2 = text("Guide", 4);
    g2.guide = true;
    let mut g3 = run_line(Point::new(100.0, 0.0), Point::new(300.0, 0.0), 5);
    g3.guide = true;
    let gids = add_all(&mut guided, vec![g1.clone(), g2, g3]);

    // Pattern, stats (except the object count), usage, density and files are as without them.
    assert_eq!(*guided.stitch_pattern().unwrap(), *plain.stitch_pattern().unwrap());
    let (sp, sg) = (plain.stats().unwrap(), guided.stats().unwrap());
    assert_eq!(sg.object_count, sp.object_count + 3);
    assert_eq!(DesignStats { object_count: sp.object_count, ..sg.clone() }, sp);
    assert!(sg.thread_usage.iter().all(|u| u.thread < 3), "guide threads are not used");
    assert_eq!(guided.density_grid(1.0).unwrap(), plain.density_grid(1.0).unwrap());
    for f in [Format::Dst, Format::Pes] {
        assert_eq!(guided.export(f).unwrap(), plain.export(f).unwrap());
    }
    assert!(guided.object_stitches(gids[0]).unwrap().stitches.is_empty());

    // No warnings about guides (the far-away line would be outside any hoop, the text is fine).
    let w = guided.validate().unwrap();
    assert!(w.iter().all(|w| w.object.is_none_or(|id| !gids.contains(&id))), "{w:?}");
    assert_eq!(w.len(), plain.validate().unwrap().len());

    // Outlines, bounds and hit tests still work.
    assert!(!guided.object_outlines(gids[0]).unwrap().is_empty());
    assert!(!guided.object_outlines(gids[1]).unwrap().is_empty());
    let bounds = guided.object_bounds().unwrap();
    assert!(bounds.iter().any(|(id, b)| *id == gids[0] && (b.width() - 40.0).abs() < 0.2));
    // Near the guide's outline: hit; inside it (but off other objects): not the guide.
    assert_eq!(guided.hit_test(Point::new(-5.0, 15.0), 0.3).unwrap(), Some(gids[0]));
    assert_ne!(guided.hit_test(Point::new(30.0, 30.0), 0.3).unwrap(), Some(gids[0]));

    // Auto-sequence keeps the guides where they are.
    guided.auto_sequence().unwrap();
    let order: Vec<ObjectId> = guided.design().objects.iter().map(|o| o.id).collect();
    assert_eq!(&order[2..], &gids[..]);
}

#[test]
fn guides_do_not_cover_other_objects() {
    let mut under = rect_fill(0.0, 0.0, 30.0, 20.0, 0);
    under.remove_overlaps = Some(true);
    let cover = rect_fill(5.0, 5.0, 10.0, 10.0, 1);
    let mut e = Engine::new();
    let ids = add_all(&mut e, vec![under.clone(), cover.clone()]);
    let cut = e.object_stitches(ids[0]).unwrap().stitch_count();
    let mut guide_cover = cover;
    guide_cover.id = ObjectId::new_v4();
    guide_cover.guide = true;
    let mut g = Engine::new();
    let gids = add_all(&mut g, vec![under.clone(), guide_cover]);
    let mut whole = Engine::new();
    let mut alone = under;
    alone.remove_overlaps = Some(false);
    let wid = add_all(&mut whole, vec![alone]);
    let full = whole.object_stitches(wid[0]).unwrap().stitch_count();
    assert!(cut < full, "a real cover cuts");
    assert_eq!(g.object_stitches(gids[0]).unwrap().stitch_count(), full, "a guide does not");
}

#[test]
fn auto_digitize_outlines_only_adds_guides_in_one_step() {
    // A two-colour image: a dark square on white.
    let mut img = image::RgbImage::from_pixel(64, 64, image::Rgb([255, 255, 255]));
    for y in 16..48 {
        for x in 16..48 {
            img.put_pixel(x, y, image::Rgb([20, 40, 160]));
        }
    }
    let mut png = Vec::new();
    image::DynamicImage::ImageRgb8(img)
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .unwrap();
    let mut e = Engine::new();
    let undo_before = e.undo.len();
    let options = AutoDigitizeOptions { outlines_only: true, ..Default::default() };
    let ids = e.auto_digitize(&png, &options).unwrap();
    assert!(!ids.is_empty());
    assert_eq!(e.undo.len(), undo_before + 1, "one undo step");
    assert!(e.design().objects.iter().all(|o| o.guide));
    assert_eq!(e.stitch_pattern().unwrap().stitch_count(), 0);
    for id in &ids {
        assert!(!e.object_outlines(*id).unwrap().is_empty());
    }
}

// ----- envelopes (LT-11, AR-21) ---------------------------------------------------------------

#[test]
fn envelopes_bend_paths_and_their_outlines() {
    let mut line = run_line(Point::new(0.0, 0.0), Point::new(60.0, 0.0), 0);
    let mut e = Engine::new();
    let ids = add_all(&mut e, vec![line.clone()]);
    let flat = e.object_stitches(ids[0]).unwrap();
    assert!(flat.stitches.iter().all(|c| c.y.abs() < 1e-9));
    line.envelope = Some(arch());
    e.apply(Command::UpdateObject { object: line.clone() }).unwrap();
    let bent = e.object_stitches(ids[0]).unwrap();
    // A horizontal line's frame gets its length as height (60 mm): the middle rises.
    let mid = bent.stitches.iter().map(|c| c.y).fold(f64::INFINITY, f64::min);
    assert!(mid < -10.0, "{mid}");
    let ends = [bent.stitches.first().unwrap().pos(), bent.stitches.last().unwrap().pos()];
    assert!(ends[0].dist(Point::new(0.0, 0.0)) < 0.5 && ends[1].dist(Point::new(60.0, 0.0)) < 0.5);
    // Outlines and bounds show the warp.
    let outline = e.object_outlines(ids[0]).unwrap();
    assert!(outline[0].points.len() > 10);
    let top = outline[0].points.iter().map(|p| p.y).fold(f64::INFINITY, f64::min);
    assert!((top - mid).abs() < 1.0);
    let b = e.object_bounds().unwrap()[0].1;
    assert!(b.min.y < -10.0);
    // Hit test on the warped line, not on the straight one.
    assert_eq!(e.hit_test(Point::new(30.0, top), 0.5).unwrap(), Some(ids[0]));
    assert_eq!(e.hit_test(Point::new(30.0, 0.0), 0.5).unwrap(), None);
    // Undo returns the straight line (the cache keys on the envelope).
    e.undo();
    assert_eq!(*e.object_stitches(ids[0]).unwrap(), *flat);
}

#[test]
fn envelopes_warp_areas_columns_points_and_stitches() {
    let objects = vec![
        rect_fill(0.0, 0.0, 40.0, 10.0, 0),
        column(1),
        Object::new(
            Shape::Points { points: (0..9).map(|i| Point::new(i as f64 * 5.0, 50.0)).collect() },
            StitchKind::Manual,
            2,
        ),
        Object::new(
            Shape::Stitches {
                stitches: (0..9).map(|i| StitchCmd::stitch(Point::new(i as f64 * 5.0, 60.0))).collect(),
            },
            StitchKind::Imported,
            3,
        ),
    ];
    for o in objects {
        let mut e = Engine::new();
        let ids = add_all(&mut e, vec![o.clone()]);
        let plain = e.object_stitches(ids[0]).unwrap().bounds();
        let mut w = o.clone();
        w.envelope = Some(arch());
        e.apply(Command::UpdateObject { object: w }).unwrap();
        let warped = e.object_stitches(ids[0]).unwrap();
        assert!(warped.stitch_count() > 0, "{:?}", o.shape);
        let wb = warped.bounds();
        assert!(wb.min.y < plain.min.y - 1.0, "{:?}: {plain:?} -> {wb:?}", o.stitch.name());
        // Planning and validation work on the warped shape.
        assert!(e.stitch_pattern().unwrap().stitch_count() > 0);
        assert!(e.validate().unwrap().iter().all(|w| w.code != "object_failed"));
    }
}

#[test]
fn envelopes_bend_text_letter_by_letter() {
    let mut t = text("HELLO WORLD", 0);
    let mut e = Engine::new();
    let ids = add_all(&mut e, vec![t.clone()]);
    let straight = e.object_outlines(ids[0]).unwrap();
    let flat_bounds = geometry::polylines_bounds(&straight);
    t.envelope = Some(arch());
    e.apply(Command::UpdateObject { object: t }).unwrap();
    let bent = e.object_outlines(ids[0]).unwrap();
    let bent_bounds = geometry::polylines_bounds(&bent);
    // The middle letters rise: the top goes up, the width stays.
    assert!(bent_bounds.min.y < flat_bounds.min.y - 2.0, "{flat_bounds:?} {bent_bounds:?}");
    assert!((bent_bounds.width() - flat_bounds.width()).abs() < 1.0);
    let s = e.object_stitches(ids[0]).unwrap();
    assert!(s.bounds().min.y < flat_bounds.min.y - 2.0);
    // The outline (shaping) follows the warp too.
    let area = e.outline_of(&ids).unwrap();
    assert!(area.bounds().min.y < flat_bounds.min.y - 2.0);
}

// ----- convert text to objects (LT-18) ---------------------------------------------------------

/// The stitches of `glyphs` joined as the text generator joins them.
fn joined(e: &mut Engine, glyphs: &[ObjectId]) -> Vec<StitchCmd> {
    let mut all: Vec<StitchCmd> = Vec::new();
    for id in glyphs {
        let s = e.object_stitches(*id).unwrap();
        if let Some(entry) = s.entry()
            && !all.is_empty()
        {
            all.push(StitchCmd::jump(entry));
        }
        all.extend(s.stitches.iter().copied());
    }
    all
}

#[test]
fn text_to_objects_is_exact_and_one_undo_step() {
    for envelope in [None, Some(arch())] {
        let mut e = Engine::new();
        let mut t = text("Ab Ç", 1);
        t.envelope = envelope.clone();
        t.connector = Connector::Trim;
        let before = rect_fill(-40.0, -40.0, 10.0, 10.0, 0);
        let after = rect_fill(40.0, 40.0, 10.0, 10.0, 0);
        let ids = add_all(&mut e, vec![before, t.clone(), after]);
        let group = Group {
            id: GroupId::new_v4(),
            name: "g".into(),
            parent: None,
            members: vec![ids[1], ids[2]],
            collapsed: false,
        };
        e.apply(Command::SetGroups { groups: vec![group.clone()] }).unwrap();
        let text_stitches = e.object_stitches(ids[1]).unwrap().stitches.clone();
        let undo_len = e.undo.len();

        let new_ids = e.text_to_objects(ids[1]).unwrap();
        assert!(new_ids.len() >= 3);
        assert_eq!(e.undo.len(), undo_len + 1);
        assert_eq!(e.undo_label(), Some(TEXT_TO_OBJECTS_LABEL));
        // Same place in the sewing order.
        let order: Vec<ObjectId> = e.design().objects.iter().map(|o| o.id).collect();
        assert_eq!(order[0], ids[0]);
        assert_eq!(&order[1..1 + new_ids.len()], &new_ids[..]);
        assert_eq!(order[1 + new_ids.len()], ids[2]);
        // Exact: the letters sew the text's stitches.
        assert_eq!(joined(&mut e, &new_ids), text_stitches, "envelope {envelope:?}");
        // Letters are ordinary objects in a new group inside the text's group.
        let d = e.design();
        assert!(new_ids.iter().all(|id| !matches!(d.object(*id).unwrap().shape, Shape::Text(_))));
        assert!(new_ids.iter().all(|id| d.object(*id).unwrap().envelope.is_none()));
        let letters = d.groups.iter().find(|g| g.members == new_ids).expect("letters group");
        assert_eq!(letters.parent, Some(group.id));
        assert_eq!(d.object(*new_ids.last().unwrap()).unwrap().connector, Connector::Trim);
        assert!(d.groups.iter().find(|g| g.id == group.id).unwrap().members == vec![ids[2]]);
        // Undo brings the text back.
        assert!(e.undo());
        assert!(matches!(e.design().object(ids[1]).unwrap().shape, Shape::Text(_)));
    }
    let mut e = Engine::new();
    let ids = add_all(&mut e, vec![rect_fill(0.0, 0.0, 5.0, 5.0, 0)]);
    assert!(e.text_to_objects(ids[0]).is_err());
    assert!(e.text_to_objects(ObjectId::new_v4()).is_err());
}

// ----- multi-thread text ------------------------------------------------------------------------

#[test]
fn text_in_several_threads_gets_colour_changes() {
    let mut t = text("ABCD", 0);
    if let Shape::Text(spec) = &mut t.shape {
        spec.alternate_threads = vec![1, 2];
    }
    let mut e = Engine::new();
    let ids = add_all(&mut e, vec![t]);
    let glyph_threads: Vec<usize> =
        text_ops::expand(&e.design().objects[0], 2, None).unwrap().iter().map(|g| g.thread).collect();
    assert!(glyph_threads.contains(&1) && glyph_threads.contains(&2), "{glyph_threads:?}");
    let p = e.stitch_pattern().unwrap();
    assert!(p.color_change_count() >= 1, "{:?}", p.threads);
    let slots = e.block_palette_slots().unwrap();
    assert!(slots.contains(&Some(1)) && slots.contains(&Some(2)), "{slots:?}");
    let usage = e.thread_usage().unwrap();
    assert!(usage.iter().any(|u| u.thread == 1) && usage.iter().any(|u| u.thread == 2));
    // The object's own stitches stay one stream; text to objects keeps the threads.
    assert!(e.object_stitches(ids[0]).unwrap().stitch_count() > 0);
    let letters = e.text_to_objects(ids[0]).unwrap();
    let threads: HashSet<usize> = letters.iter().map(|id| e.design().object(*id).unwrap().thread).collect();
    assert!(threads.contains(&1) && threads.contains(&2));
}

#[test]
fn sewing_view_splits_runs_into_parts() {
    let design = Arc::new(Design::new());
    let mut t = text("x", 0);
    t.connector = Connector::Stop;
    let stitches: Vec<StitchCmd> = vec![
        StitchCmd::stitch(Point::new(0.0, 0.0)),
        StitchCmd::stitch(Point::new(1.0, 0.0)),
        StitchCmd::jump(Point::new(5.0, 0.0)),
        StitchCmd::stitch(Point::new(5.0, 0.0)),
        StitchCmd::stitch(Point::new(6.0, 0.0)),
    ];
    let mut d = (*design).clone();
    d.objects.push(t.clone());
    let d = Arc::new(d);
    let s = Arc::new(ObjectStitches::new(t.id, stitches));
    let runs = Arc::new(vec![(0usize, 1usize), (2, 2)]);
    let view = sewing::view(&d, &[&d.objects[0]], vec![(Ok(s), Some(runs))]);
    assert_eq!(view.design.objects.len(), 2);
    assert_eq!(view.stitches.len(), 2);
    let parts = view.objects();
    assert_eq!(parts[0].0.thread, 1);
    assert_eq!(parts[1].0.thread, 2);
    assert_eq!(parts[0].0.connector, Connector::Auto);
    assert_eq!(parts[1].0.connector, Connector::Stop);
    assert_eq!(parts[1].1.stitches[0].kind, CmdKind::Stitch, "leading jump dropped");
    assert_ne!(parts[0].0.id, t.id);
}

// ----- roster export (LT-22) --------------------------------------------------------------------

fn roster_engine(rows: Vec<Vec<&str>>) -> (Engine, ObjectId) {
    let mut e = Engine::new();
    let mut name = text("Name", 1);
    if let Shape::Text(spec) = &mut name.shape {
        spec.placeholder = Some("name".into());
    }
    let mut number = text("10", 2);
    number.transform = Affine::translate(0.0, 20.0);
    if let Shape::Text(spec) = &mut number.shape {
        spec.placeholder = Some("number".into());
    }
    let ids = add_all(&mut e, vec![rect_fill(-30.0, -20.0, 60.0, 5.0, 0), name, number]);
    let roster = Roster {
        columns: vec!["name".into(), "number".into()],
        rows: rows.into_iter().map(|r| r.into_iter().map(String::from).collect()).collect(),
    };
    e.apply(Command::SetRoster { roster: Some(roster) }).unwrap();
    (e, ids[1])
}

#[test]
fn roster_export_writes_one_file_per_row() {
    let (mut e, _) = roster_engine(vec![vec!["Ece", "7"], vec!["Ali"], vec!["", "3"], vec!["Ece", "9"]]);
    let files = e.export_roster(Format::Dst, false, None).unwrap();
    let names: Vec<&str> = files.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names, ["Ece.dst", "Ali.dst", "row-003.dst", "Ece (2).dst"]);
    let rows = e.roster_rows(None).unwrap();
    // "Ali" with the missing number cell sews the preview number "10".
    let mut manual = e.design().clone();
    if let Shape::Text(spec) = &mut manual.objects[1].shape {
        spec.text = "Ali".into();
    }
    let mut m = Engine::with_design(manual);
    assert_eq!(*m.stitch_pattern().unwrap(), rows[1].pattern);
    assert_eq!(m.export(Format::Dst).unwrap().len(), files[1].bytes.len());
    // Row 3 has no name: fewer stitches than the others.
    assert!(rows[2].pattern.stitch_count() < rows[0].pattern.stitch_count());
    // The document is unchanged.
    assert!(matches!(&e.design().objects[1].shape, Shape::Text(s) if s.text == "Name"));
}

#[test]
fn roster_export_combined_has_a_stop_between_rows() {
    let (mut e, _) = roster_engine(vec![vec!["Ece", "7"], vec!["Ali", "8"], vec!["Can", "9"]]);
    let rows = e.roster_rows(None).unwrap();
    let combined = roster::combine(&rows.iter().map(|r| r.pattern.clone()).collect::<Vec<_>>(), "x");
    assert_eq!(combined.stop_count(), 2);
    assert_eq!(combined.stitch_count(), rows.iter().map(|r| r.pattern.stitch_count()).sum::<usize>());
    // Each row ends in thread 2 (the number) and starts in thread 0 (the bar): colour changes.
    assert_eq!(combined.threads.len(), combined.color_change_count() + 1);
    let files = e.export_roster(Format::Dst, true, None).unwrap();
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].name, "Untitled-roster.dst");
    assert!(!files[0].bytes.is_empty());
}

#[test]
fn roster_export_errors() {
    let mut e = Engine::new();
    add_all(&mut e, vec![text("Name", 0)]);
    assert!(e.export_roster(Format::Dst, false, None).is_err(), "no roster");
    e.apply(Command::SetRoster {
        roster: Some(Roster { columns: vec!["name".into()], rows: vec![vec!["A".into()]] }),
    })
    .unwrap();
    assert!(e.export_roster(Format::Dst, false, None).is_err(), "no placeholder");
    let (mut e, _) = roster_engine(vec![vec!["A"]]);
    assert!(e.export_roster(Format::Dst, false, Some(3)).is_err(), "unknown colorway");
}

// ----- embedded fonts (D-55) --------------------------------------------------------------------

#[test]
fn font_assets_are_named_kept_and_rejected_when_not_fonts() {
    let mut e = Engine::new();
    assert!(e.put_font_asset(b"not a font", "x.ttf").is_err());
    let mut t = text("A", 0);
    if let Shape::Text(spec) = &mut t.shape {
        spec.font = FontRef::Embedded { asset: "font-0000000000000000.kasfont".into() };
    }
    let ids = add_all(&mut e, vec![t]);
    // The font is missing: the text fails to generate and is reported.
    assert!(e.object_stitches(ids[0]).is_err());
    assert_eq!(referenced_assets(e.design()), vec!["font-0000000000000000.kasfont".to_string()]);
}
