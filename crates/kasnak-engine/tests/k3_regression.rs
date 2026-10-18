//! Wave K3 regression guard: existing designs keep their statistics and exports. Thread usage,
//! colorways, needles and user machines are additions; designs that use none of them plan,
//! count and export exactly as before.

use kasnak_engine::{Engine, ExportOptions, Format};

fn qa(name: &str) -> Engine {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/qa/designs").join(name);
    let mut e = Engine::new();
    e.load_kas(&std::fs::read(path).unwrap()).unwrap();
    e
}

/// (file, defaults version, stitches, jumps, trims, colour changes, stops, colour blocks, spools,
/// width × 100, height × 100, seconds × 10), captured with the planner as it was before wave K3 (K3 does not change it).
type Golden = (&'static str, u32, usize, usize, usize, usize, usize, usize, usize, i64, i64, i64);

const GOLDEN: &[Golden] = &[
    ("badge_fill_border.kas", 1, 5868, 2, 2, 1, 0, 2, 2, 6339, 6339, 6001),
    ("fill_circle150.kas", 1, 28343, 1, 1, 0, 0, 1, 1, 15028, 15028, 26234),
    ("applique_circle.kas", 1, 1024, 2, 3, 0, 2, 1, 1, 5300, 5300, 1733),
    ("auto_satin_letters_AE.kas", 1, 742, 2, 2, 0, 0, 1, 1, 3614, 2028, 813),
    ("column_arch.kas", 1, 393, 1, 1, 0, 0, 1, 1, 6000, 1440, 429),
    ("bean_star.kas", 1, 217, 1, 1, 0, 0, 1, 1, 4755, 4523, 265),
];

#[test]
fn stats_of_existing_designs_are_unchanged() {
    for &(name, version, stitches, jumps, trims, ccs, stops, blocks, spools, w, h, secs) in GOLDEN {
        let mut e = qa(name);
        assert_eq!(e.design().settings.defaults_version, version, "{name}");
        let s = e.stats().unwrap();
        let got = (
            s.stitch_count,
            s.jump_count,
            s.trim_count,
            s.color_changes,
            s.stops,
            s.thread_count,
            s.distinct_threads,
            (s.width_mm * 100.0).round() as i64,
            (s.height_mm * 100.0).round() as i64,
            (s.estimated_seconds * 10.0).round() as i64,
        );
        assert_eq!(got, (stitches, jumps, trims, ccs, stops, blocks, spools, w, h, secs), "{name}");
        // The addition: one usage row per palette slot, adding up to the stitch count.
        assert_eq!(s.thread_usage.iter().map(|u| u.stitches).sum::<usize>(), s.stitch_count, "{name}");
    }
}

#[test]
fn exports_of_existing_designs_are_unchanged() {
    for &(name, ..) in GOLDEN {
        let mut e = qa(name);
        let pattern = e.stitch_pattern().unwrap();
        let machine = e.machine();
        for format in Format::ALL.into_iter().filter(|f| f.can_write()) {
            // The writer as called before K3 (the file's timestamp is the only difference
            // between two writes, so compare what the files contain).
            let options = kasnak_formats::WriteOptions {
                name: Some(e.design().meta.name.clone()).filter(|n| !n.trim().is_empty()),
                timestamp: kasnak_engine::current_timestamp(),
            };
            let before = kasnak_formats::write_with_options(format, &pattern, &machine, &options).unwrap();
            let now = e.export(format).unwrap();
            let main = e.export_with(format, &ExportOptions::default()).unwrap();
            let (a, b, c) = (
                kasnak_formats::read(format, &before).unwrap(),
                kasnak_formats::read(format, &now).unwrap(),
                kasnak_formats::read(format, &main).unwrap(),
            );
            assert_eq!(a.commands, b.commands, "{name} {format:?}");
            assert_eq!(a.threads, b.threads, "{name} {format:?}");
            assert_eq!(b.commands, c.commands, "{name} {format:?}");
            assert_eq!(before.len(), now.len(), "{name} {format:?}");
        }
    }
}
