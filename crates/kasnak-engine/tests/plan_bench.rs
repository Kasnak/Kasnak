//! Planning benchmark on real designs (not run by default). Prints trims, jumps and sewing time
//! for each planner option combination, and where the trims come from.
//!
//! `KASNAK_PLAN_BENCH="a.kas;b.kas;bench:100k" cargo test -p kasnak-engine --release --test plan_bench -- --ignored --nocapture`

use kasnak_engine::core::{CmdKind, ObjectStitches};
use kasnak_engine::{Engine, TimeModel};
use kasnak_plan::{PlanContext, PlanOptions, plan_with};
use std::sync::Arc;

#[allow(dead_code)] // only `build_100k` is used here
#[path = "../benches/common/mod.rs"]
mod common;

#[test]
#[ignore]
fn plan_bench() {
    let Ok(list) = std::env::var("KASNAK_PLAN_BENCH") else {
        eprintln!("set KASNAK_PLAN_BENCH to a ';'-separated list of .kas files");
        return;
    };
    for path in list.split(';').filter(|s| !s.trim().is_empty()) {
        let mut e = Engine::new();
        if path == "bench:100k" {
            common::build_100k(&mut e);
        } else {
            e.load_kas(&std::fs::read(path).expect("read design")).expect("load design");
        }
        let design = e.design_arc();
        let stitches: Vec<Arc<ObjectStitches>> = design
            .objects
            .iter()
            .filter(|o| o.visible)
            .filter_map(|o| e.object_stitches(o.id).ok())
            .collect();
        let refs: Vec<&ObjectStitches> = stitches.iter().map(|s| s.as_ref()).collect();
        let internal_trims: usize =
            stitches.iter().map(|s| s.stitches.iter().filter(|c| c.kind == CmdKind::Trim).count()).sum();
        let machine = e.machine();
        let fabric = e.fabric();
        let ctx = PlanContext { machine: &machine, fabric: &fabric };
        println!("== {path}: {} objects, {internal_trims} trims inside objects (generators)", refs.len());
        for (name, opts) in [
            ("plain", PlanOptions { route_travel: false, reorder_within_blocks: false }),
            ("reorder", PlanOptions { route_travel: false, reorder_within_blocks: true }),
            ("route", PlanOptions { route_travel: true, reorder_within_blocks: false }),
            ("both", PlanOptions { route_travel: true, reorder_within_blocks: true }),
        ] {
            let t = std::time::Instant::now();
            let p = plan_with(&design, &refs, &ctx, &opts).unwrap();
            let el = t.elapsed();
            let secs = TimeModel::for_machine(&machine).estimate(&p);
            println!(
                "  {name:8} trims {:4}  jumps {:4}  color changes {:3}  stitches {:6}  time {:5.1} min  ({el:?})",
                p.trim_count(),
                p.jump_count(),
                p.color_change_count(),
                p.stitch_count(),
                secs / 60.0
            );
        }
    }
}
