//! Write → read round trips for every format, plus profile-driven behaviour (long-move
//! splitting, trims, stops vs color changes), edge cases and Y-axis orientation.

mod common;

use common::*;
use kasnak_core::{CmdKind, Rgb, StitchPattern, Thread, TrimMode};
use kasnak_formats::{Format, detect, read, write};

fn roundtrip(format: Format, p: &StitchPattern, m: &kasnak_core::MachineProfile) -> StitchPattern {
    let bytes = write(format, p, m).unwrap_or_else(|e| panic!("{format:?} write failed: {e}"));
    assert_eq!(detect(&bytes, None).or_else(|| detect(&bytes, Some(format.extension()))), Some(format));
    read(format, &bytes).unwrap_or_else(|e| panic!("{format:?} read failed: {e}"))
}

fn max_travel(format: Format) -> f64 {
    // DST reads >= 3 consecutive jump records as a trim: keep untrimmed travel <= 2 records.
    if matches!(format, Format::Dst | Format::Tap) { 24.0 } else { 60.0 }
}

#[test]
fn random_designs_roundtrip_in_every_format() {
    for format in writable() {
        let m = machine_for(format);
        // (trims, stops, color changes, jumps) seen in the read patterns: the designs must
        // actually exercise every command kind.
        let mut seen = (0, 0, 0, 0);
        for seed in 0..60 {
            let p = random_design(seed, max_travel(format), seed % 3 != 0);
            let r = roundtrip(format, &p, &m);
            assert_equivalent(format, &m, &p, &r);
            seen.0 += r.trim_count();
            seen.1 += r.stop_count();
            seen.2 += r.color_change_count();
            seen.3 += r.jump_count();
        }
        assert!(seen.2 > 20 && seen.3 > 50, "{format:?}: {seen:?}");
        if keeps_trims(format, &m) {
            assert!(seen.0 > 20, "{format:?}: {seen:?}");
        }
        if format.stores_colors() {
            assert!(seen.1 > 5, "{format:?}: {seen:?}");
        }
    }
}

#[test]
fn roundtrip_with_trim_modes() {
    for format in writable() {
        for trim in [TrimMode::Command, TrimMode::None, TrimMode::Jumps { count: 3 }] {
            if trim == (TrimMode::Jumps { count: 3 }) && !matches!(format, Format::Dst | Format::Tap) {
                continue; // jump-encoded trims are only read back as trims by DST
            }
            let m = with_trim(machine_for(format), trim);
            for seed in 100..120 {
                let p = random_design(seed, max_travel(format), true);
                let r = roundtrip(format, &p, &m);
                assert_equivalent(format, &m, &p, &r);
            }
        }
    }
}

fn simple(cmds: &[(CmdKind, f64, f64)], threads: usize) -> StitchPattern {
    StitchPattern {
        commands: cmds.iter().map(|&(k, x, y)| cmd(k, x, y)).collect(),
        threads: test_threads(threads),
        name: "simple".into(),
    }
}

#[test]
fn long_jumps_are_split_within_profile_and_format_limits() {
    use CmdKind::*;
    let p = simple(
        &[(Stitch, -60.0, -40.0), (Stitch, -59.0, -40.0), (Jump, 61.5, 43.2), (Stitch, 61.5, 43.2)],
        1,
    );
    for format in writable() {
        let m = with_trim(machine_for(format), TrimMode::None);
        let bytes = write(format, &p, &m).unwrap();
        let r = read(format, &bytes).unwrap();
        // Ends at the right place.
        let last = r.commands.iter().rev().find(|c| c.is_move()).unwrap();
        assert!((last.x - 61.5).abs() < 1e-6 && (last.y - 43.2).abs() < 1e-6, "{format:?}: {last:?}");
        if matches!(format, Format::Dst | Format::Tap) {
            // 147.3 mm travel at <= 12.1 mm per record → >= 13 records; DST reports that run
            // as a trim plus one jump. Check the record count instead.
            let records = (bytes.len() - if format == Format::Dst { 512 } else { 0 }) / 3;
            assert!(records > 2 + 13, "{records}");
            continue;
        }
        let mut prev = (r.commands[0].x, r.commands[0].y);
        let mut jumps = 0;
        for c in &r.commands {
            if c.kind == Jump {
                jumps += 1;
                let (dx, dy) = (c.x - prev.0, c.y - prev.1);
                let len = dx.hypot(dy);
                assert!(len <= m.max_jump + 1e-9, "{format:?}: jump of {len} mm > {}", m.max_jump);
                if format != Format::Vp3 {
                    // Byte-sized move records; VP3 has long-move records (see max_jump).
                    assert!(dx.abs() <= 12.7 + 1e-9 && dy.abs() <= 12.7 + 1e-9, "{format:?}");
                }
            }
            if c.is_move() {
                prev = (c.x, c.y);
            }
        }
        let min_jumps = if format == Format::Vp3 { 3 } else { 12 };
        assert!(jumps >= min_jumps, "{format:?}: {jumps} jumps");
    }
}

#[test]
fn long_stitches_are_split_for_record_limits() {
    use CmdKind::*;
    let p = simple(&[(Stitch, 0.0, 0.0), (Stitch, 30.0, 0.0)], 1);
    for format in [Format::Dst, Format::Exp, Format::Jef, Format::Vp3, Format::Tap] {
        let r = roundtrip(format, &p, &machine_for(format));
        let stitches: Vec<_> = r.commands.iter().filter(|c| c.kind == Stitch).collect();
        assert!(stitches.len() >= 4, "{format:?}: {stitches:?}");
        for w in stitches.windows(2) {
            assert!((w[1].x - w[0].x).abs() <= 12.7 + 1e-9);
        }
        assert!((stitches.last().unwrap().x - 30.0).abs() < 1e-9);
    }
    // PEC's long form holds the 30 mm stitch in one record.
    let r = roundtrip(Format::Pes, &p, &machine_for(Format::Pes));
    assert_eq!(r.stitch_count(), 2);
}

#[test]
fn trims_follow_the_machine_profile() {
    use CmdKind::*;
    let p = simple(
        &[
            (Stitch, 0.0, 0.0),
            (Stitch, 2.0, 0.0),
            (Trim, 2.0, 0.0),
            (Jump, 8.0, 0.0),
            (Stitch, 8.0, 0.0),
            (Stitch, 9.0, 0.0),
        ],
        1,
    );
    let trims = |f: Format, t: TrimMode| roundtrip(f, &p, &with_trim(machine_for(f), t)).trim_count();
    // Native / documented trims survive.
    assert_eq!(trims(Format::Pes, TrimMode::Command), 1);
    assert_eq!(trims(Format::Jef, TrimMode::Command), 1);
    assert_eq!(trims(Format::Dst, TrimMode::Command), 1); // DST: 3 jumps
    assert_eq!(trims(Format::Dst, TrimMode::Jumps { count: 3 }), 1);
    assert_eq!(trims(Format::Dst, TrimMode::Jumps { count: 5 }), 1);
    // No documented trim code: the jump carries it.
    assert_eq!(trims(Format::Exp, TrimMode::Command), 0);
    // VP3: written as a thread cut `80 03` (as observed in files from other software).
    assert_eq!(trims(Format::Vp3, TrimMode::Command), 1);
    // TrimMode::None drops trims everywhere (a VP3 without cuts makes the reader infer one from
    // the 6 mm jump).
    for f in [Format::Dst, Format::Pes, Format::Jef, Format::Exp] {
        assert_eq!(trims(f, TrimMode::None), 0, "{f:?}");
    }
    assert_eq!(trims(Format::Vp3, TrimMode::None), 1);
    // A short (2 mm) VP3 travel is not trimmed.
    let short = simple(&[(Stitch, 0.0, 0.0), (Stitch, 2.0, 0.0), (Jump, 4.0, 0.0), (Stitch, 4.0, 0.0)], 1);
    assert_eq!(roundtrip(Format::Vp3, &short, &machine_for(Format::Vp3)).trim_count(), 0);
    // DST: Jumps{count} writes exactly `count` extra jump records.
    let len = |t: TrimMode| write(Format::Dst, &p, &with_trim(machine_for(Format::Dst), t)).unwrap().len();
    assert_eq!(len(TrimMode::Jumps { count: 3 }) - len(TrimMode::None), 9);
    assert_eq!(len(TrimMode::Jumps { count: 5 }) - len(TrimMode::None), 15);
    // TrimMode::Jumps on a format with a trim command writes jumps instead of the command.
    let r = roundtrip(Format::Pes, &p, &with_trim(machine_for(Format::Pes), TrimMode::Jumps { count: 2 }));
    assert_eq!(r.trim_count(), 0);
    assert!(r.jump_count() >= 3);
}

#[test]
fn stop_versus_color_change() {
    use CmdKind::*;
    let p = simple(
        &[
            (Stitch, 0.0, 0.0),
            (Stitch, 3.0, 0.0),
            (Stop, 3.0, 0.0),
            (Stitch, 4.0, 0.0),
            (ColorChange, 4.0, 0.0),
            (Stitch, 5.0, 1.0),
            (End, 5.0, 1.0),
        ],
        2,
    );
    for format in writable() {
        let r = roundtrip(format, &p, &machine_for(format));
        if format.stores_colors() {
            // Stop = a new color slot with the same thread → read back as Stop.
            assert_eq!(r.stop_count(), 1, "{format:?}");
            assert_eq!(r.color_change_count(), 1, "{format:?}");
            assert_eq!(r.threads.len(), 2, "{format:?}");
        } else {
            // DST / EXP store no colors: a stop is a color change (operator keeps the needle).
            assert_eq!(r.stop_count(), 0, "{format:?}");
            assert_eq!(r.color_change_count(), 2, "{format:?}");
            assert_eq!(r.threads.len(), 3, "{format:?}");
            assert_ne!(r.threads[0].color, r.threads[1].color);
        }
    }
}

#[test]
fn empty_and_single_stitch_patterns() {
    let empty = StitchPattern::default();
    let single = simple(&[(CmdKind::Stitch, 1.5, -2.5)], 1);
    for format in writable() {
        let m = machine_for(format);
        let bytes = write(format, &empty, &m).unwrap();
        let r = read(format, &bytes).unwrap();
        assert_eq!(r.stitch_count(), 0, "{format:?}");
        assert_eq!(r.commands.last().map(|c| c.kind), Some(CmdKind::End));

        let r = roundtrip(format, &single, &m);
        assert_eq!(r.stitch_count(), 1, "{format:?}");
        let s = r.commands.iter().find(|c| c.kind == CmdKind::Stitch).unwrap();
        assert!((s.x - 1.5).abs() < 1e-9 && (s.y + 2.5).abs() < 1e-9, "{format:?}: {s:?}");
        assert_equivalent(format, &m, &single, &r);
    }
}

#[test]
fn y_axis_orientation_and_positions_are_preserved() {
    // A stitch above and right of the origin (Y down: negative y is up).
    let p = simple(&[(CmdKind::Stitch, 10.0, -20.0), (CmdKind::Stitch, 10.0, -19.0)], 1);
    for format in writable() {
        let r = roundtrip(format, &p, &machine_for(format));
        let s: Vec<_> = r.commands.iter().filter(|c| c.kind == CmdKind::Stitch).collect();
        assert!((s[0].x - 10.0).abs() < 1e-9 && (s[0].y + 20.0).abs() < 1e-9, "{format:?}: {s:?}");
        assert!((s[1].y + 19.0).abs() < 1e-9, "{format:?}");
    }
    // DST header: the design lies above the origin → +Y extent 200, -Y extent 0 (file Y up).
    let dst = write(Format::Dst, &p, &machine_for(Format::Dst)).unwrap();
    let header = String::from_utf8_lossy(&dst[..124]).to_string();
    assert!(header.contains("+Y:  200\r") && header.contains("-Y:    0\r"), "{header:?}");
}

#[test]
fn coordinates_stay_on_the_grid_without_drift() {
    // Many tiny stitches that individually round differently must not accumulate error.
    let mut cmds = vec![(CmdKind::Stitch, 0.0, 0.0)];
    for i in 1..2000 {
        let t = i as f64 * 0.037;
        cmds.push((CmdKind::Stitch, t.sin() * 30.0 + t * 0.4, t.cos() * 25.0));
    }
    let p = simple(&cmds, 1);
    for format in writable() {
        let r = roundtrip(format, &p, &machine_for(format));
        let a = p.commands.last().unwrap();
        let b = r.commands.iter().rev().find(|c| c.kind == CmdKind::Stitch).unwrap();
        assert!((a.x - b.x).abs() <= 0.05 + 1e-9 && (a.y - b.y).abs() <= 0.05 + 1e-9, "{format:?}");
    }
}

#[test]
fn fixed_palettes_map_to_nearest_entry() {
    let mut p = simple(&[(CmdKind::Stitch, 0.0, 0.0), (CmdKind::Stitch, 1.0, 0.0)], 1);
    p.threads = vec![Thread::new(Rgb::new(250, 3, 3), "my red")];
    let r = roundtrip(Format::Pes, &p, &machine_for(Format::Pes));
    assert_eq!(r.threads[0].name, "Red");
    assert_eq!(r.threads[0].code.as_deref(), Some("5"));
    let r = roundtrip(Format::Jef, &p, &machine_for(Format::Jef));
    assert_eq!(r.threads[0].name, "Red");
    assert_eq!(r.threads[0].code.as_deref(), Some("10"));
    // Palette threads keep their exact index, even entries excluded from color matching.
    p.threads = vec![kasnak_threads::pec_thread(63).unwrap()];
    let r = roundtrip(Format::Pes, &p, &machine_for(Format::Pes));
    assert_eq!(r.threads[0].name, "Applique Position");
    // VP3 stores the full thread description.
    p.threads = vec![Thread {
        color: Rgb::new(12, 34, 56),
        name: "Kırmızı".into(),
        brand: Some("Brand X 40".into()),
        code: Some("1842".into()),
    }];
    let r = roundtrip(Format::Vp3, &p, &machine_for(Format::Vp3));
    assert_eq!(r.threads[0].color, Rgb::new(12, 34, 56));
    assert_eq!(r.threads[0].name, "Kirmizi");
    assert_eq!(r.threads[0].brand.as_deref(), Some("Brand X 40"));
    assert_eq!(r.threads[0].code.as_deref(), Some("1842"));
}

#[test]
fn different_threads_with_the_same_palette_color_read_back_as_a_stop() {
    let mut p = simple(
        &[
            (CmdKind::Stitch, 0.0, 0.0),
            (CmdKind::Stitch, 1.0, 0.0),
            (CmdKind::ColorChange, 1.0, 0.0),
            (CmdKind::Stitch, 2.0, 0.0),
        ],
        2,
    );
    p.threads = vec![Thread::new(Rgb::new(236, 0, 0), "red a"), Thread::new(Rgb::new(238, 2, 1), "red b")];
    let r = roundtrip(Format::Pes, &p, &machine_for(Format::Pes));
    assert_eq!((r.stop_count(), r.color_change_count(), r.threads.len()), (1, 0, 1));
}

#[test]
fn names_are_stored_where_the_format_allows() {
    let mut p = simple(&[(CmdKind::Stitch, 0.0, 0.0), (CmdKind::Stitch, 1.0, 0.0)], 1);
    p.name = "Gül 2026".into();
    let r = roundtrip(Format::Dst, &p, &machine_for(Format::Dst));
    assert_eq!(r.name, "Gul 2026");
    let r = roundtrip(Format::Pes, &p, &machine_for(Format::Pes));
    assert_eq!(r.name, "Gul 2026");
    let opts = kasnak_formats::WriteOptions { name: Some("override".into()), ..Default::default() };
    let bytes =
        kasnak_formats::write_with_options(Format::Dst, &p, &machine_for(Format::Dst), &opts).unwrap();
    assert_eq!(read(Format::Dst, &bytes).unwrap().name, "override");
}

#[test]
fn invalid_patterns_are_rejected_not_panicking() {
    for format in writable() {
        let m = machine_for(format);
        let p = simple(&[(CmdKind::Stitch, f64::INFINITY, 0.0)], 1);
        assert!(write(format, &p, &m).is_err());
        let p = simple(&[(CmdKind::Stitch, 5000.0, 0.0)], 1);
        assert!(write(format, &p, &m).is_err());
        // Too few threads: falls back to default threads instead of failing.
        let mut p = random_design(7, 20.0, false);
        p.threads.clear();
        assert!(write(format, &p, &m).is_ok());
    }
}

#[test]
fn pec_thumbnails_show_the_design() {
    let p = random_design(3, 30.0, false);
    let bytes = write(Format::Pes, &p, &machine_for(Format::Pes)).unwrap();
    let thumbs = kasnak_formats::pec_thumbnails(&bytes).unwrap();
    assert_eq!(thumbs.len(), p.threads.len() + 1);
    let set = |img: &Vec<Vec<bool>>| img.iter().flatten().filter(|b| **b).count();
    let frame_only = set(&kasnak_formats::pec_thumbnails(
        &write(Format::Pes, &StitchPattern::default(), &machine_for(Format::Pes)).unwrap(),
    )
    .unwrap()[0]);
    assert!(frame_only > 100); // the frame
    assert!(set(&thumbs[0]) > frame_only + 20, "main thumbnail is blank");
    for t in &thumbs {
        assert_eq!(t.len(), 38);
        assert!(t.iter().all(|row| row.len() == 48));
    }
    // Standalone PEC carries the same block.
    let pec = kasnak_formats::write_pec(&p, &machine_for(Format::Pes), &Default::default()).unwrap();
    assert!(pec.starts_with(b"#PEC0001"));
    assert_eq!(detect(&pec, Some("x.pec")), Some(Format::Pes));
    assert_equivalent(Format::Pes, &machine_for(Format::Pes), &p, &read(Format::Pes, &pec).unwrap());
}

#[test]
fn large_designs_are_fast() {
    // 150k stitches in 30 color blocks with a trimmed travel every 500 stitches.
    let mut cmds = Vec::new();
    let mut threads = 0;
    for i in 0..150_000usize {
        if i % 5_000 == 0 && i > 0 {
            cmds.push((CmdKind::Trim, 0.0, 0.0));
            cmds.push((CmdKind::ColorChange, 0.0, 0.0));
            threads += 1;
        } else if i % 500 == 0 && i > 0 {
            cmds.push((CmdKind::Trim, 0.0, 0.0));
            cmds.push((CmdKind::Jump, ((i / 500) % 80) as f64 - 40.0, 30.0));
        }
        let t = i as f64 * 0.01;
        cmds.push((CmdKind::Stitch, (t * 7.0).sin() * 40.0, (t * 3.0).cos() * 40.0));
    }
    let p = simple(&cmds, threads + 1);
    for format in writable() {
        let started = std::time::Instant::now();
        let m = machine_for(format);
        let bytes = write(format, &p, &m).unwrap();
        let r = read(format, &bytes).unwrap();
        assert!(r.stitch_count() >= 150_000);
        let secs = started.elapsed().as_secs_f64();
        assert!(secs < 5.0, "{format:?}: {secs:.2} s for 150k stitches");
    }
}
