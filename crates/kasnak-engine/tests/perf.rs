//! Performance targets (PLAN §13.2, D-47). Ignored by default; run in release:
//! `cargo test -p kasnak-engine --release --test perf -- --ignored --nocapture`.

#[path = "../benches/common/mod.rs"]
mod common;

use kasnak_engine::core::{
    Colorway, Command, FillParams, Object, Path, Point, Rgb, SatinParams, Shape, StitchKind, Thread,
};
use kasnak_engine::{Engine, ExportOptions, Format};
use std::time::{Duration, Instant};

#[test]
#[ignore]
fn full_regeneration_100k_under_500ms() {
    let mut e = Engine::new();
    common::build_100k(&mut e);
    let p = e.stitch_pattern().unwrap();
    let n = p.stitch_count();
    eprintln!("design: {n} stitches");
    assert!(n >= 80_000, "benchmark design too small: {n}");
    let mut best = std::time::Duration::MAX;
    for f in ["denim", "woven-cotton", "knit"] {
        best = best.min(common::regenerate(&mut e, f));
    }
    eprintln!("full regeneration: {best:?}");
    assert!(best.as_millis() < 500, "full regeneration took {best:?}");
}

/// About 50k stitches: 9 tatami tiles with satin borders, five colours.
fn build_50k(e: &mut Engine) {
    let mut commands = Vec::new();
    for k in 0..9 {
        let x = (k % 3) as f64 * 48.0 - 72.0;
        let y = (k / 3) as f64 * 48.0 - 72.0;
        let fill = Object::new(
            Shape::Path { path: Path::rect(x, y, 44.0, 44.0) },
            StitchKind::Fill(FillParams { angle_deg: (k * 15) as f64, ..Default::default() }),
            k % 5,
        );
        let pts = [
            Point::new(x, y),
            Point::new(x + 44.0, y),
            Point::new(x + 44.0, y + 44.0),
            Point::new(x, y + 44.0),
            Point::new(x, y),
        ];
        let border = Object::new(
            Shape::Path { path: Path::polyline(&pts, false) },
            StitchKind::Satin(SatinParams { width: 2.0, ..Default::default() }),
            (k + 1) % 5,
        );
        commands.push(Command::AddObject { object: fill, index: None });
        commands.push(Command::AddObject { object: border, index: None });
    }
    e.apply(Command::Batch { commands, label: "bench".into() }).unwrap();
}

fn best_of<T>(runs: usize, mut f: impl FnMut() -> T) -> Duration {
    (0..runs)
        .map(|_| {
            let t = Instant::now();
            std::hint::black_box(f());
            t.elapsed()
        })
        .min()
        .unwrap()
}

/// D-49 / D-47: switching colorways never regenerates or re-plans; < 20 ms for 50k stitches.
#[test]
#[ignore]
fn colorway_switch_50k_under_20ms() {
    let mut e = Engine::new();
    build_50k(&mut e);
    let n = e.stitch_pattern().unwrap().stitch_count();
    eprintln!("design: {n} stitches");
    assert!((40_000..70_000).contains(&n), "benchmark design is not ~50k stitches: {n}");
    let red = Thread::new(Rgb::new(200, 0, 0), "Red");
    let colorways = |k: usize| -> Vec<Colorway> {
        (0..3)
            .map(|c| Colorway {
                name: format!("cw {c}"),
                threads: (0..5).map(|s| (s + c + k).is_multiple_of(2).then(|| red.clone())).collect(),
                fabric_color: None,
            })
            .collect()
    };
    // Edit the colorways, then show colorway 0 (cold: new revision).
    let mut k = 0;
    let edit_and_switch = best_of(5, || {
        k += 1;
        e.apply(Command::SetColorways { colorways: colorways(k) }).unwrap();
        e.colorway_pattern(Some(0)).unwrap()
    });
    // Switch between existing colorways (each first use at this revision is a cache miss).
    let mut switch = Duration::MAX;
    for _ in 0..5 {
        k += 1;
        e.apply(Command::SetColorways { colorways: colorways(k) }).unwrap();
        for c in 0..3 {
            let t = Instant::now();
            std::hint::black_box(e.colorway_pattern(Some(c)).unwrap());
            switch = switch.min(t.elapsed());
        }
    }
    let warm = best_of(20, || e.colorway_pattern(Some(1)).unwrap());
    let usage = best_of(5, || e.thread_usage().unwrap());
    let export = best_of(3, || e.export_with(Format::Dst, &ExportOptions { colorway: Some(2) }).unwrap());
    eprintln!("edit colorways + switch: {edit_and_switch:?}");
    eprintln!("switch (cold): {switch:?}; switch (cached): {warm:?}");
    eprintln!("thread usage (cached pattern): {usage:?}; DST export of a colorway: {export:?}");
    assert!(edit_and_switch.as_millis() < 20, "colorway edit + switch took {edit_and_switch:?}");
    assert!(switch.as_millis() < 20, "colorway switch took {switch:?}");
}

/// D-96: Final look's top stitching (every object again without underlay, no planning). Cold =
/// first call after an edit (generation through the preview cache), warm = the view reopened.
#[test]
#[ignore]
fn top_pattern_50k() {
    let mut e = Engine::new();
    build_50k(&mut e);
    let n = e.stitch_pattern().unwrap().stitch_count();
    let t = Instant::now();
    let top = e.top_pattern(None).unwrap();
    let cold = t.elapsed();
    let warm = best_of(5, || e.top_pattern(None).unwrap());
    eprintln!("design: {n} stitches; top stitching: {} stitches", top.stitch_count());
    eprintln!("top pattern: cold {cold:?}, warm {warm:?}");
    assert!(cold.as_millis() < 1000, "top pattern took {cold:?}");
}
