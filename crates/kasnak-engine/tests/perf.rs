//! Performance targets (PLAN §13.2). Ignored by default; run in release:
//! `cargo test -p kasnak-engine --release --test perf -- --ignored --nocapture`.

#[path = "../benches/common/mod.rs"]
mod common;

use kasnak_engine::Engine;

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
