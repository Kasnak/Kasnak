//! Wave K3 tests: thread usage (CO-13), colorways (D-49), user machines (OU-03), user thread
//! charts (CO-05, D-51), needles per block (CO-14), import options (IO-07), batch conversion
//! (LB-03) and the forwarding of reports and vector files.

use super::*;
use kasnak_core::{Colorway, FillParams, Hoop, Path, Rgb, RunParams, SatinParams};

fn rect_fill(x: f64, y: f64, w: f64, h: f64, thread: usize) -> Object {
    Object::new(Shape::Path { path: Path::rect(x, y, w, h) }, StitchKind::Fill(FillParams::default()), thread)
}

fn satin_line(a: Point, b: Point, thread: usize) -> Object {
    Object::new(
        Shape::Path { path: Path::polyline(&[a, b], false) },
        StitchKind::Satin(SatinParams { width: 3.0, ..Default::default() }),
        thread,
    )
}

fn run_line(a: Point, b: Point, thread: usize) -> Object {
    Object::new(
        Shape::Path { path: Path::polyline(&[a, b], false) },
        StitchKind::Run(RunParams::default()),
        thread,
    )
}

fn add_all(e: &mut Engine, objects: Vec<Object>) {
    let commands = objects.into_iter().map(|object| Command::AddObject { object, index: None }).collect();
    e.apply(Command::Batch { commands, label: "test".into() }).unwrap();
}

/// Fill (slot 2), satin (slot 0), run (slot 2): blocks 2, 0, 2.
fn three_blocks() -> Engine {
    let mut e = Engine::new();
    add_all(
        &mut e,
        vec![
            rect_fill(-20.0, -20.0, 30.0, 20.0, 2),
            satin_line(Point::new(-20.0, 10.0), Point::new(20.0, 10.0), 0),
            run_line(Point::new(-20.0, 20.0), Point::new(20.0, 25.0), 2),
        ],
    );
    // Three colour blocks as listed (colour grouping, defaults 6, would join the two red ones).
    let mut settings = e.design().settings.clone();
    settings.sew_as_listed = Some(true);
    e.apply(Command::SetSettings { settings }).unwrap();
    e
}

fn red() -> Thread {
    Thread::new(Rgb::new(200, 0, 0), "Red")
}

fn green() -> Thread {
    Thread::new(Rgb::new(0, 160, 0), "Green")
}

fn set_colorways(e: &mut Engine, colorways: Vec<Colorway>) {
    e.apply(Command::SetColorways { colorways }).unwrap();
}

// ----- thread usage (CO-13) ------------------------------------------------------------------

#[test]
fn thread_usage_per_slot_in_order_of_first_use() {
    let mut e = three_blocks();
    let stats = e.stats().unwrap();
    let u = &stats.thread_usage;
    assert_eq!(u.iter().map(|u| u.thread).collect::<Vec<_>>(), vec![2, 0]);
    assert_eq!(u.iter().map(|u| u.stitches).sum::<usize>(), stats.stitch_count);
    for x in u {
        assert!(x.top_m > 0.0 && x.bobbin_m > 0.0 && x.top_m > x.bobbin_m, "{x:?}");
        // Every needle drop needs at least its take-up and at most a few cm of thread.
        let per = x.top_m * 1000.0 / x.stitches as f64;
        assert!((1.0..20.0).contains(&per), "{per} mm per stitch");
    }
    // Satin (slot 0) uses far less bobbin per metre of top thread than the fill + run slot.
    let ratio = |s: &ThreadUsage| s.bobbin_m / s.top_m;
    assert!(ratio(&u[1]) < ratio(&u[0]), "satin {} vs fill {}", ratio(&u[1]), ratio(&u[0]));
    // JSON: thread_usage is serialised; older JSON without it still loads.
    let json = serde_json::to_value(&stats).unwrap();
    assert!(json["thread_usage"].is_array());
    let mut old = json.clone();
    old.as_object_mut().unwrap().remove("thread_usage");
    let back: DesignStats = serde_json::from_value(old).unwrap();
    assert!(back.thread_usage.is_empty());
    assert_eq!(back.stitch_count, stats.stitch_count);
}

#[test]
fn identical_palette_slots_share_a_block_and_split_usage() {
    let mut e = Engine::new();
    let mut palette = e.design().palette.clone();
    palette.push(palette[3].clone()); // slot 10 = slot 3's thread
    e.apply(Command::SetPalette { palette }).unwrap();
    add_all(&mut e, vec![rect_fill(0.0, 0.0, 20.0, 20.0, 3), rect_fill(22.0, 0.0, 20.0, 40.0, 10)]);
    let p = e.stitch_pattern().unwrap();
    assert_eq!(p.threads.len(), 1, "one colour block");
    let u = e.thread_usage().unwrap();
    assert_eq!(u.iter().map(|u| u.thread).collect::<Vec<_>>(), vec![3, 10]);
    assert_eq!(u[0].stitches + u[1].stitches, p.stitch_count());
    assert!(u[1].stitches > u[0].stitches, "the larger fill gets the larger share");
    assert_eq!(e.block_palette_slots().unwrap(), vec![Some(3)]);
}

#[test]
fn empty_design_has_no_usage() {
    let mut e = Engine::new();
    assert!(e.stats().unwrap().thread_usage.is_empty());
}

// ----- colorways (D-49) ----------------------------------------------------------------------

#[test]
fn colorway_swaps_threads_without_regenerating() {
    let mut e = three_blocks();
    let main = e.stitch_pattern().unwrap();
    let fill_id = e.design().objects[0].id;
    let before = e.object_stitches(fill_id).unwrap();
    set_colorways(
        &mut e,
        vec![
            Colorway { name: "Red".into(), threads: vec![None, None, Some(red())], fabric_color: None },
            Colorway { name: "Same".into(), threads: vec![], fabric_color: Some(Rgb::new(0, 0, 0)) },
        ],
    );
    // Editing colorways keeps the main pattern (no re-planning) …
    assert!(Arc::ptr_eq(&main, &e.stitch_pattern().unwrap()));
    let cw = e.colorway_pattern(Some(0)).unwrap();
    // … and colorway patterns have the same stitches, only other threads.
    assert_eq!(cw.commands, main.commands);
    assert_eq!(cw.threads, vec![red(), main.threads[1].clone(), red()]);
    // Nothing was regenerated.
    assert!(Arc::ptr_eq(&before, &e.object_stitches(fill_id).unwrap()));
    // Cached per revision; a colorway equal to the palette is the main pattern.
    assert!(Arc::ptr_eq(&cw, &e.colorway_pattern(Some(0)).unwrap()));
    assert!(Arc::ptr_eq(&main, &e.colorway_pattern(Some(1)).unwrap()));
    assert!(Arc::ptr_eq(&main, &e.colorway_pattern(None).unwrap()));
    // Unknown colorways are an error everywhere.
    assert!(matches!(e.colorway_pattern(Some(2)), Err(Error::Invalid(_))));
    assert!(e.export_with(Format::Dst, &ExportOptions { colorway: Some(5) }).is_err());
    let bad = RenderOptions { colorway: Some(9), ..Default::default() };
    assert!(e.render_png(&bad).is_err());
    // Usage is per palette slot, the same in every colorway.
    assert_eq!(e.thread_usage_for(Some(0), &UsageModel::default()).unwrap(), e.thread_usage().unwrap());
}

#[test]
fn colorway_export_and_render_use_the_colorway_threads() {
    let mut e = three_blocks();
    set_colorways(
        &mut e,
        vec![Colorway { name: "Green".into(), threads: vec![Some(green())], fabric_color: None }],
    );
    let main = kasnak_formats::read(Format::Vp3, &e.export(Format::Vp3).unwrap()).unwrap();
    let cw = kasnak_formats::read(
        Format::Vp3,
        &e.export_with(Format::Vp3, &ExportOptions { colorway: Some(0) }).unwrap(),
    )
    .unwrap();
    assert_eq!(cw.commands, main.commands, "same stitches");
    assert_eq!(cw.threads.len(), 3);
    assert_eq!(cw.threads[1].color, green().color, "slot 0 sews green in the colorway");
    assert_eq!(cw.threads[0].color, main.threads[0].color);
    let opts = RenderOptions { width_px: 64, height_px: 64, ..Default::default() };
    let a = e.render_png(&opts).unwrap();
    let b = e.render_png(&RenderOptions { colorway: Some(0), ..opts }).unwrap();
    assert!(!a.is_empty() && a != b);
}

#[test]
fn colorway_splitting_identical_slots_is_replanned() {
    let mut e = Engine::new();
    let mut palette = e.design().palette.clone();
    palette.push(palette[3].clone()); // slot 10 = slot 3
    e.apply(Command::SetPalette { palette }).unwrap();
    add_all(&mut e, vec![rect_fill(0.0, 0.0, 20.0, 20.0, 3), rect_fill(22.0, 0.0, 20.0, 20.0, 10)]);
    let mut threads = vec![None; 11];
    threads[10] = Some(red());
    set_colorways(&mut e, vec![Colorway { name: "Split".into(), threads, fabric_color: None }]);
    let main = e.stitch_pattern().unwrap();
    let cw = e.colorway_pattern(Some(0)).unwrap();
    assert_eq!(main.threads.len(), 1);
    assert_eq!(cw.threads.len(), 2, "the colorway needs its own colour change");
    assert_eq!(cw.threads[1], red());
    assert_eq!(e.block_palette_slots_for(Some(0)).unwrap(), vec![Some(3), Some(10)]);
    let u = e.thread_usage_for(Some(0), &UsageModel::default()).unwrap();
    assert_eq!(u.iter().map(|u| u.thread).collect::<Vec<_>>(), vec![3, 10]);
    assert_eq!(u.iter().map(|u| u.stitches).sum::<usize>(), cw.stitch_count());
}

#[test]
fn palette_and_object_edits_still_replan_after_colorway_edits() {
    let mut e = three_blocks();
    let p1 = e.stitch_pattern().unwrap();
    set_colorways(&mut e, vec![Colorway::default()]);
    assert!(Arc::ptr_eq(&p1, &e.stitch_pattern().unwrap()));
    let mut palette = e.design().palette.clone();
    palette[2] = red();
    e.apply(Command::SetPalette { palette }).unwrap();
    let p2 = e.stitch_pattern().unwrap();
    assert!(!Arc::ptr_eq(&p1, &p2));
    assert_eq!(p2.threads[0], red());
    // Undo of a colorway edit re-plans normally (and gives the same pattern).
    assert!(e.undo());
    assert!(e.undo());
    assert_eq!(e.stitch_pattern().unwrap().commands, p1.commands);
}

// ----- update to current defaults (D-53) -----------------------------------------------------

#[test]
fn upgrade_defaults_is_one_undo_step_and_regenerates() {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/qa/designs/badge_fill_border.kas");
    let mut e = Engine::new();
    e.load_kas(&std::fs::read(path).unwrap()).unwrap();
    assert_eq!(e.design().settings.defaults_version, 1);
    let before = e.stitch_pattern().unwrap();
    let ids: Vec<ObjectId> = e.design().objects.iter().map(|o| o.id).collect();
    let old: Vec<Arc<ObjectStitches>> = ids.iter().map(|id| e.object_stitches(*id).unwrap()).collect();
    let rev = e.revision();
    e.upgrade_defaults().unwrap();
    assert_eq!(e.revision(), rev + 1, "one step");
    assert_eq!(e.undo_label(), Some("Update to current defaults"));
    assert_eq!(e.design().settings.defaults_version, kasnak_core::defaults::DEFAULTS_VERSION);
    // The stitch cache keys on the version: every object is generated again.
    for (id, s) in ids.iter().zip(&old) {
        assert!(!Arc::ptr_eq(s, &e.object_stitches(*id).unwrap()), "object regenerated");
    }
    assert_ne!(e.stitch_pattern().unwrap().commands, before.commands, "v2 sews differently");
    // Already current: no-op, no undo step.
    e.upgrade_defaults().unwrap();
    assert_eq!(e.revision(), rev + 1);
    // Undo restores the old design and its stitches.
    assert!(e.undo());
    assert_eq!(e.design().settings.defaults_version, 1);
    assert_eq!(e.stitch_pattern().unwrap().commands, before.commands);
    // New designs are current already.
    let mut fresh = Engine::new();
    fresh.upgrade_defaults().unwrap();
    assert!(!fresh.can_undo());
}

// ----- needles (CO-14) -----------------------------------------------------------------------

#[test]
fn needles_follow_the_palette_slot_of_each_block() {
    let mut e = three_blocks();
    assert_eq!(e.block_needles(None).unwrap(), vec![0, 0, 0]);
    let mut settings = e.design().settings.clone();
    settings.needles = vec![4, 0, 7];
    e.apply(Command::SetSettings { settings }).unwrap();
    assert_eq!(e.block_needles(None).unwrap(), vec![7, 4, 7]);
    assert_eq!(e.block_palette_slots().unwrap(), vec![Some(2), Some(0), Some(2)]);
}

// ----- user machines (OU-03) -----------------------------------------------------------------

fn user_machine() -> MachineProfile {
    let mut m = machine_of(&Design::new());
    m.id = "my-machine".into();
    m.brand = "Mine".into();
    m.needles = 6;
    m.trimmer = false;
    m.trim_mode = kasnak_core::TrimMode::None;
    m.hoops = vec![Hoop::new("small", "Small", 30.0, 30.0)];
    m
}

fn use_machine(e: &mut Engine, m: MachineProfile) {
    let mut settings = e.design().settings.clone();
    settings.machine = m.id.clone();
    settings.custom_machine = Some(m);
    settings.hoop = None;
    e.apply(Command::SetSettings { settings }).unwrap();
}

#[test]
fn user_machine_is_used_for_planning_time_validation_and_hoops() {
    let mut e = Engine::new();
    add_all(&mut e, vec![rect_fill(-30.0, -10.0, 20.0, 20.0, 1), rect_fill(10.0, -10.0, 20.0, 20.0, 1)]);
    let home = e.stats().unwrap();
    assert!(e.stitch_pattern().unwrap().trim_count() > 0, "the default machine trims");
    use_machine(&mut e, user_machine());
    assert_eq!(e.machine().id, "my-machine");
    assert_eq!(e.stitch_pattern().unwrap().trim_count(), 0, "no trimmer: no trims");
    let stats = e.stats().unwrap();
    assert!(stats.estimated_seconds < home.estimated_seconds, "multi-needle time model");
    let w = e.validate().unwrap();
    let codes: Vec<&str> = w.iter().map(|w| w.code.as_str()).collect();
    assert!(!codes.contains(&"unknown_machine"), "{codes:?}");
    assert!(codes.contains(&"hoop_too_small"), "checked against the user machine's hoop: {codes:?}");
    assert_eq!(e.hoop().unwrap().id, "small");
    // A user machine whose id is not selected is ignored.
    let mut settings = e.design().settings.clone();
    settings.machine = "generic-dst".into();
    e.apply(Command::SetSettings { settings }).unwrap();
    assert_eq!(e.machine().id, "generic-dst");
}

#[test]
fn editing_a_user_machine_regenerates_under_the_same_id() {
    let mut e = Engine::new();
    add_all(&mut e, vec![run_line(Point::new(0.0, 0.0), Point::new(40.0, 0.0), 0)]);
    let mut m = user_machine();
    use_machine(&mut e, m.clone());
    let id = e.design().objects[0].id;
    let a = e.object_stitches(id).unwrap();
    m.max_stitch = 1.5;
    m.min_stitch = 0.2;
    use_machine(&mut e, m.clone());
    let b = e.object_stitches(id).unwrap();
    assert!(!Arc::ptr_eq(&a, &b), "max_stitch is part of the cache key");
    // Changing a field the generators do not read keeps the cache.
    m.brand = "Renamed".into();
    use_machine(&mut e, m);
    assert!(Arc::ptr_eq(&b, &e.object_stitches(id).unwrap()));
}

#[test]
fn unusable_user_machine_values_are_made_safe() {
    let mut m = user_machine();
    m.max_stitch = f64::NAN;
    m.min_stitch = -1.0;
    m.max_jump = 0.0;
    m.needles = 0;
    let (safe, changed) = sanitize_machine(&m);
    assert_eq!(changed, vec!["max_stitch", "min_stitch", "max_jump", "needles"]);
    assert_eq!((safe.max_stitch, safe.min_stitch, safe.max_jump, safe.needles), (7.0, 0.0, 1.0, 1));
    assert!(sanitize_machine(&machine_of(&Design::new())).1.is_empty(), "built-ins are fine");
    let mut e = Engine::new();
    add_all(&mut e, vec![run_line(Point::new(0.0, 0.0), Point::new(40.0, 0.0), 0)]);
    use_machine(&mut e, m);
    assert_eq!(e.machine().max_stitch, 7.0);
    let w = e.validate().unwrap();
    assert!(w.iter().any(|w| w.code == "invalid_machine" && w.message.contains("max_stitch")), "{w:?}");
    assert!(!e.export(Format::Dst).unwrap().is_empty());
}

// ----- user thread charts (CO-05, D-51) ------------------------------------------------------

fn stash() -> ThreadChart {
    ThreadChart {
        id: "user-stash".into(),
        name: "My stash".into(),
        threads: vec![
            Thread {
                color: Rgb::new(180, 20, 30),
                name: "Cherry".into(),
                brand: Some("Stash".into()),
                code: Some("7".into()),
            },
            Thread {
                color: Rgb::new(250, 250, 250),
                name: "Snow".into(),
                brand: Some("Stash".into()),
                code: Some("1".into()),
            },
        ],
    }
}

/// A 64×64 PNG: red square on white.
fn red_square_png() -> Vec<u8> {
    let mut img = image::RgbaImage::from_pixel(64, 64, image::Rgba([255, 255, 255, 255]));
    for y in 16..48 {
        for x in 16..48 {
            img.put_pixel(x, y, image::Rgba([220, 30, 30, 255]));
        }
    }
    let mut out = Vec::new();
    img.write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png).unwrap();
    out
}

#[test]
fn user_charts_are_found_and_built_ins_win() {
    let mut e = Engine::new();
    let n = Engine::thread_charts().len();
    assert!(e.thread_chart("user-stash").is_none());
    let mut clash = stash();
    clash.id = kasnak_threads::CHART_BASIC.into();
    clash.name = "Not the built-in".into();
    e.set_user_charts(vec![stash(), clash, stash()]);
    assert_eq!(e.thread_chart("user-stash").unwrap().name, "My stash");
    assert_eq!(e.thread_chart(" user-stash ").unwrap().name, "My stash");
    assert_eq!(e.thread_chart(kasnak_threads::CHART_BASIC).unwrap().name, "Kasnak basic");
    let all = e.all_thread_charts();
    assert_eq!(all.len(), n + 1, "clashes and repeats are left out");
    assert_eq!(all.last().unwrap().id, "user-stash");
    // Session level: survives new documents, never saved.
    e.new_design();
    assert_eq!(e.user_charts().len(), 3);
    assert!(!String::from_utf8_lossy(&e.save_kas().unwrap()).contains("user-stash"));
}

/// A 96×64 PNG: two touching red rectangles of clearly different reds on white.
fn two_reds_png() -> Vec<u8> {
    let mut img = image::RgbaImage::from_pixel(96, 64, image::Rgba([255, 255, 255, 255]));
    for y in 12..52 {
        for x in 8..88 {
            let c = if x < 48 { [235, 60, 50, 255] } else { [150, 0, 45, 255] };
            img.put_pixel(x, y, image::Rgba(c));
        }
    }
    let mut out = Vec::new();
    img.write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png).unwrap();
    out
}

#[test]
fn user_chart_merges_touching_regions_before_segmentation() {
    let png = two_reds_png();
    let base = AutoDigitizeOptions { width_mm: 40.0, max_colors: 2, ..Default::default() };
    let threads_of = |e: &Engine, ids: &[ObjectId]| -> Vec<Thread> {
        ids.iter().map(|id| e.design().thread_of(e.design().object(*id).unwrap())).collect()
    };
    // Without a chart: two reds, two regions.
    let mut plain = Engine::new();
    let ids = plain.auto_digitize(&png, &base).unwrap();
    let mut distinct: Vec<Thread> = Vec::new();
    for t in threads_of(&plain, &ids) {
        if !distinct.contains(&t) {
            distinct.push(t);
        }
    }
    assert_eq!(distinct.len(), 2, "two reds without a chart: {distinct:?}");
    // With a user chart holding one red: one region of the chart's red.
    let mut e = Engine::new();
    let mut chart = stash();
    chart.threads.push(Thread::new(Rgb::new(20, 30, 120), "Navy"));
    e.set_user_charts(vec![chart]);
    let options = AutoDigitizeOptions { thread_chart: Some("user-stash".into()), ..base.clone() };
    let ids = e.auto_digitize(&png, &options).unwrap();
    let threads = threads_of(&e, &ids);
    assert!(threads.iter().all(|t| t.name == "Cherry"), "{threads:?}");
    let fills = ids
        .iter()
        .filter(|id| matches!(e.design().object(**id).unwrap().stitch, StitchKind::Fill(_)))
        .count();
    let plain_fills =
        plain.design().objects.iter().filter(|o| matches!(o.stitch, StitchKind::Fill(_))).count();
    assert_eq!(fills, 1, "the two reds merge into one region before segmentation");
    assert!(plain_fills >= 2);
    // The colour preview merges them too and shows the chart's colours.
    let p = e.preview_colors_with_user_charts(&png, &options).unwrap();
    assert_eq!(p.palette, vec![Rgb::new(180, 20, 30).to_hex()]);
    assert_eq!(p.thread_names, vec!["Cherry".to_string()]);
    // Built-in ids and no chart behave exactly as kasnak-image does on its own.
    for chart in [None, Some(kasnak_threads::CHART_EXTENDED.to_string())] {
        let o = AutoDigitizeOptions { thread_chart: chart, ..base.clone() };
        let a = e.preview_colors_with_user_charts(&png, &o).unwrap();
        let b = Engine::preview_colors(&png, &o).unwrap();
        assert_eq!((a.palette, a.thread_names, a.png), (b.palette, b.thread_names, b.png));
        let mut direct = kasnak_image::auto_digitize(&png, &o).unwrap();
        let mut fresh = Engine::new();
        fresh.set_user_charts(vec![stash()]);
        let ids = fresh.auto_digitize(&png, &o).unwrap();
        assert_eq!(ids.len(), direct.0.len());
        let mine: Vec<Thread> =
            ids.iter().map(|id| fresh.design().thread_of(fresh.design().object(*id).unwrap())).collect();
        let theirs: Vec<Thread> = direct.0.drain(..).map(|obj| direct.1[obj.thread].clone()).collect();
        assert_eq!(mine, theirs);
    }
}

#[test]
fn auto_digitize_matches_a_user_chart() {
    let mut e = Engine::new();
    let options =
        AutoDigitizeOptions { width_mm: 30.0, thread_chart: Some("user-stash".into()), ..Default::default() };
    // Unknown until the chart is set (kasnak-image reports the id).
    assert!(e.auto_digitize(&red_square_png(), &options).is_err());
    e.set_user_charts(vec![stash()]);
    let ids = e.auto_digitize(&red_square_png(), &options).unwrap();
    assert!(!ids.is_empty());
    let d = e.design();
    for id in &ids {
        let t = d.thread_of(d.object(*id).unwrap());
        assert!(stash().threads.contains(&t), "{t:?} comes from the user chart");
    }
    let p = e.preview_colors_with_user_charts(&red_square_png(), &options).unwrap();
    assert_eq!(p.thread_names, vec!["Cherry".to_string()]);
    assert_eq!(p.palette, vec![Rgb::new(180, 20, 30).to_hex()]);
    let empty = ThreadChart { id: "user-empty".into(), name: "Empty".into(), threads: vec![] };
    e.set_user_charts(vec![empty]);
    let o = AutoDigitizeOptions { thread_chart: Some("user-empty".into()), ..options };
    assert!(matches!(e.auto_digitize(&red_square_png(), &o), Err(Error::Invalid(_))));
}

// ----- machine-file import options (IO-07) and batch conversion (LB-03) -------------------------

fn sample(name: &str) -> Vec<u8> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/samples/machine");
    std::fs::read(dir.join(name)).unwrap()
}

#[test]
fn machine_import_options_with_a_user_chart() {
    let bytes = sample("kasnak-sample.vp3");
    let mut plain = Engine::new();
    plain.import_file("kasnak-sample.vp3", &bytes).unwrap();
    let mut e = Engine::new();
    e.set_user_charts(vec![stash()]);
    let options = MachineImportOptions { thread_chart: Some("user-stash".into()), ..Default::default() };
    let ids = e.import_file_with("kasnak-sample.vp3", &bytes, &options).unwrap();
    assert_eq!(ids.len(), plain.design().objects.len());
    for o in &e.design().objects {
        let t = e.design().thread_of(o);
        assert!(stash().threads.iter().any(|s| s.color == t.color), "{t:?}");
    }
    assert!(e.last_import_report().unwrap().mapped_threads > 0);
    // Default options import exactly as before.
    let mut again = Engine::new();
    again.import_file_with("kasnak-sample.vp3", &bytes, &MachineImportOptions::default()).unwrap();
    assert_eq!(again.stitch_pattern().unwrap().commands, plain.stitch_pattern().unwrap().commands);
}

#[test]
fn import_report_is_kept_until_the_next_open() {
    let bytes = sample("kasnak-sample.vp3");
    let mut e = Engine::new();
    assert!(e.last_import_report().is_none());
    let options =
        MachineImportOptions { min_stitch: 1.0, thread_chart: Some("nope".into()), ..Default::default() };
    e.import_file_with("kasnak-sample.vp3", &bytes, &options).unwrap();
    let r = e.last_import_report().unwrap();
    assert!(!r.warnings.is_empty(), "unknown chart id is reported: {r:?}");
    let json = serde_json::to_value(&r).unwrap();
    for key in ["removed_stitches", "merged_blocks", "mapped_threads", "max_delta_e", "warnings"] {
        assert!(json.get(key).is_some(), "ImportReport.{key}");
    }
    // Other opens clear it.
    e.import_svg(r#"<svg xmlns="http://www.w3.org/2000/svg" width="10mm" height="10mm"><rect width="5" height="5"/></svg>"#, &SvgImportOptions::default())
        .unwrap();
    assert!(e.last_import_report().is_none());
    e.import_machine_file("kasnak-sample.vp3", &bytes).unwrap();
    assert!(e.last_import_report().is_some());
    assert!(e.import_file("broken.dst", b"\x00\x01").is_err());
    assert!(e.last_import_report().is_none(), "a failed import clears it");
    e.import_machine_file("kasnak-sample.vp3", &bytes).unwrap();
    e.new_design();
    assert!(e.last_import_report().is_none());
}

#[test]
fn chart_files_and_conversion_tables() {
    let csv = "name,code,color\nCherry,7,#b4141e\nSnow,1,#fafafa\n";
    let imported = Engine::parse_thread_chart("My stash.csv", csv.as_bytes()).unwrap();
    assert_eq!(imported.chart.threads.len(), 2);
    let json = serde_json::to_value(&imported).unwrap();
    for key in ["chart", "brand", "skipped"] {
        assert!(json.get(key).is_some(), "ImportedChart.{key}");
    }
    assert!(
        Engine::parse_thread_chart("x.csv", b"").is_err()
            || Engine::parse_thread_chart("x.csv", b"").unwrap().chart.threads.is_empty()
    );

    let mut e = Engine::new();
    let id = imported.chart.id.clone();
    assert!(matches!(e.conversion_table(&id, kasnak_threads::CHART_BASIC), Err(Error::Invalid(_))));
    e.set_user_charts(vec![imported.chart.clone()]);
    let rows = e.conversion_table(&id, kasnak_threads::CHART_BASIC).unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].from.name, "Cherry");
    assert!(rows.iter().all(|r| r.to.is_some() && r.delta_e.is_some_and(|d| d >= 0.0)));
    let json = serde_json::to_value(&rows[0]).unwrap();
    for key in ["from_index", "from", "to_index", "to", "delta_e"] {
        assert!(json.get(key).is_some(), "ConversionRow.{key}");
    }
    // Back the other way: every built-in thread finds its nearest stash thread.
    let back = e.conversion_table(kasnak_threads::CHART_BASIC, &id).unwrap();
    assert_eq!(back.len(), kasnak_threads::builtin_charts()[0].threads.len());
    assert!(matches!(e.conversion_table("nope", &id), Err(Error::Invalid(m)) if m.contains("nope")));
}

#[test]
fn convert_file_kas_and_machine_files() {
    let target = kasnak_core::defaults::machine_by_id("generic-dst").unwrap();
    let opts = MachineImportOptions::default();
    // Machine file → other format, stitches kept.
    let vp3 = sample("kasnak-sample.vp3");
    let dst = convert_file("a/kasnak-sample.vp3", &vp3, Format::Dst, &target, &opts).unwrap();
    let a = kasnak_formats::read(Format::Vp3, &vp3).unwrap();
    let b = kasnak_formats::read(Format::Dst, &dst).unwrap();
    assert!(b.stitch_count().abs_diff(a.stitch_count()) <= a.stitch_count() / 50 + 5);
    // DST has no separate stop: a stop of the VP3 file becomes a colour change.
    assert_eq!(b.color_change_count(), a.color_change_count() + a.stop_count());
    // .kas → planned for the target machine.
    let mut e = three_blocks();
    let kas = e.save_kas().unwrap();
    let out = convert_file("design.kas", &kas, Format::Dst, &target, &opts).unwrap();
    let p = kasnak_formats::read(Format::Dst, &out).unwrap();
    assert_eq!(p.color_change_count(), 2);
    // User charts in conversion.
    let chart = MachineImportOptions { thread_chart: Some("user-stash".into()), ..Default::default() };
    let pes = convert_file_with("x.vp3", &vp3, Format::Vp3, &target, &chart, &[stash()]).unwrap();
    let t = kasnak_formats::read(Format::Vp3, &pes).unwrap().threads;
    assert!(t.iter().all(|t| stash().threads.iter().any(|s| s.color == t.color)));
    // Refusals.
    assert!(matches!(
        convert_file("x.emb", b"whatever", Format::Dst, &target, &opts),
        Err(Error::Unsupported(_))
    ));
    assert!(matches!(
        convert_file("x.txt", b"hello", Format::Dst, &target, &opts),
        Err(Error::Unsupported(_))
    ));
    let empty = Engine::new().save_kas().unwrap();
    assert!(matches!(convert_file("e.kas", &empty, Format::Dst, &target, &opts), Err(Error::Invalid(_))));
}

// ----- forwarding: vector files and reports ---------------------------------------------------

/// `Some(v)`, or `None` while the dependency is still a stub.
fn pending<T>(what: &str, r: Result<T>) -> Option<T> {
    match r {
        Ok(v) => Some(v),
        Err(Error::NotImplemented(dep)) => {
            eprintln!("SKIPPED {what}: {dep} not implemented yet");
            None
        }
        Err(e) => panic!("{what}: {e}"),
    }
}

#[test]
fn vector_export_forwards_colorway_and_text() {
    let mut e = three_blocks();
    e.apply(Command::AddObject {
        object: Object::new(
            Shape::Text(kasnak_core::TextSpec { text: "K".into(), height_mm: 10.0, ..Default::default() }),
            StitchKind::Satin(SatinParams::default()),
            1,
        ),
        index: None,
    })
    .unwrap();
    let bad = VectorExportOptions { colorway: Some(3), ..Default::default() };
    assert!(matches!(e.export_vector(&bad), Err(Error::Invalid(_))));
    for content in [
        kasnak_svg::VectorContent::Outlines,
        kasnak_svg::VectorContent::Stitches,
        kasnak_svg::VectorContent::AppliquePieces,
    ] {
        let o = VectorExportOptions { content, ..Default::default() };
        if content == crate::VectorContent::AppliquePieces {
            // No appliqué objects: nothing to cut.
            let r = e.export_vector(&o);
            assert!(matches!(r, Err(Error::Invalid(_)) | Err(Error::NotImplemented(_))), "{r:?}");
            continue;
        }
        if let Some(bytes) = pending("vector export", e.export_vector(&o)) {
            let text = String::from_utf8(bytes).unwrap();
            assert!(text.contains("<svg"), "{content:?}");
        }
    }
    // Colorway threads reach the file; appliqué pieces as DXF.
    set_colorways(
        &mut e,
        vec![Colorway { name: "Green".into(), threads: vec![Some(green())], fabric_color: None }],
    );
    let o = VectorExportOptions {
        content: crate::VectorContent::Stitches,
        colorway: Some(0),
        ..Default::default()
    };
    if let Some(bytes) = pending("vector export", e.export_vector(&o)) {
        assert!(
            String::from_utf8(bytes).unwrap().to_lowercase().contains(&green().color.to_hex().to_lowercase())
        );
    }
    let app = Object::new(
        Shape::Path { path: Path::rect(30.0, 30.0, 20.0, 15.0) },
        StitchKind::Applique(Default::default()),
        4,
    );
    e.apply(Command::AddObject { object: app, index: None }).unwrap();
    let o = VectorExportOptions {
        format: crate::VectorFormat::Dxf,
        content: crate::VectorContent::AppliquePieces,
        mirror: true,
        ..Default::default()
    };
    if let Some(bytes) = pending("vector export", e.export_vector(&o)) {
        assert!(String::from_utf8(bytes).unwrap().contains("SECTION"));
    }
}

#[test]
fn report_forwards_engine_numbers() {
    let mut e = three_blocks();
    set_colorways(
        &mut e,
        vec![Colorway { name: "Green".into(), threads: vec![Some(green())], fabric_color: None }],
    );
    let bad = kasnak_report::ReportRequest { colorway: Some(1), ..Default::default() };
    assert!(matches!(e.report(&bad, None, None), Err(Error::Invalid(_))));
    for kind in [
        kasnak_report::ReportKind::Worksheet,
        kasnak_report::ReportKind::Approval,
        kasnak_report::ReportKind::Placement,
    ] {
        let req = kasnak_report::ReportRequest { kind, colorway: Some(0), ..Default::default() };
        if let Some(pdf) = pending("report", e.report(&req, None, None)) {
            assert!(pdf.starts_with(b"%PDF"), "{kind:?}");
        }
    }
}

#[test]
fn pdf_and_ai_files_route_to_the_vector_import() {
    let mut e = Engine::new();
    // Not a valid PDF: the vector importer's error (or NotImplemented), never "unknown type".
    let r = e.import_file("art.ai", b"%PDF-1.4 broken");
    assert!(!matches!(&r, Err(Error::Unsupported(m)) if m.contains("unknown file type")), "{r:?}");
    assert!(e.import_vector("art.pdf", b"not a pdf", &SvgImportOptions::default()).is_err());
    assert_eq!(e.revision(), 1, "failed imports change nothing");
}

#[test]
fn dxf_outlines_round_trip_through_import_vector() {
    let mut e = three_blocks();
    let o = VectorExportOptions { format: crate::VectorFormat::Dxf, ..Default::default() };
    let Some(dxf) = pending("vector export", e.export_vector(&o)) else { return };
    let mut back = Engine::new();
    let label_before = back.undo_label().map(str::to_string);
    let ids = match back.import_file("outlines.dxf", &dxf) {
        Err(Error::NotImplemented(dep)) => {
            eprintln!("SKIPPED DXF import: {dep}");
            return;
        }
        r => r.unwrap(),
    };
    assert!(!ids.is_empty());
    assert_ne!(back.undo_label().map(str::to_string), label_before);
    assert_eq!(back.undo_label(), Some("Import DXF"), "one undo step");
    // The fill rectangle comes back at its size.
    let b = back.stitch_pattern().unwrap().bounds();
    assert!(b.width() > 35.0 && b.height() > 40.0, "{b:?}");
}
