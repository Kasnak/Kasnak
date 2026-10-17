//! Full-design regeneration benchmark (PLAN §13.2: < 500 ms for 100k stitches, release).
//! Run with `cargo bench -p kasnak-engine --bench regenerate`.

mod common;

use kasnak_engine::Engine;

fn main() {
    let mut e = Engine::new();
    common::build_100k(&mut e);
    let t = std::time::Instant::now();
    let p = e.stitch_pattern().unwrap();
    println!("first generation: {} stitches in {:?}", p.stitch_count(), t.elapsed());
    let fabrics = ["denim", "woven-cotton", "knit", "felt", "woven-cotton"];
    let mut times = Vec::new();
    for f in fabrics {
        times.push(common::regenerate(&mut e, f));
    }
    times.sort();
    println!("full regeneration (5 runs): min {:?}, median {:?}, max {:?}", times[0], times[2], times[4]);
    // Planning only (all objects cached).
    let mut settings = e.design().settings.clone();
    settings.travel_threshold += 0.5;
    e.apply(kasnak_engine::core::Command::SetSettings { settings }).unwrap();
    let t = std::time::Instant::now();
    e.stitch_pattern().unwrap();
    println!("re-plan with cached objects: {:?}", t.elapsed());
    let t = std::time::Instant::now();
    let w = e.validate().unwrap();
    println!("validate: {} findings in {:?}", w.len(), t.elapsed());
    for w in &w {
        println!("  {:?} {}: {}", w.severity, w.code, w.message);
    }
}
