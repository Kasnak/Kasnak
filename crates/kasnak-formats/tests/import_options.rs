//! Machine-file import options (IO-07): default options read exactly like `read`, lenient
//! reading recovers damaged files, and the clean-up options do what they say.

mod common;

use common::*;
use kasnak_core::{CmdKind, StitchPattern};
use kasnak_formats::{Format, MachineImportOptions, read, read_any_with_options, read_with_options, write};

fn files(format: Format) -> Vec<Vec<u8>> {
    let mut out: Vec<Vec<u8>> =
        (0..6).map(|seed| test_file(format, &random_design(seed + 900, 30.0, seed % 2 == 0))).collect();
    out.push(test_file(format, &StitchPattern::default()));
    out
}

/// Same result (pattern, or error text) as the plain reader.
fn assert_same_as_read(format: Format, bytes: &[u8]) {
    let plain = read(format, bytes);
    let opts = read_with_options(format, bytes, &MachineImportOptions::default(), None);
    match (plain, opts) {
        (Ok(a), Ok(b)) => {
            assert_eq!(a, b.pattern, "{format:?}: default options changed the pattern");
            assert_eq!(b.report.removed_stitches + b.report.merged_blocks + b.report.mapped_threads, 0);
        }
        (Err(a), Err(b)) => assert_eq!(a.to_string(), b.to_string(), "{format:?}"),
        (a, b) => panic!("{format:?}: read {:?} vs read_with_options {:?}", a.is_ok(), b.is_ok()),
    }
}

#[test]
fn default_options_read_exactly_like_read() {
    let mut rng = Rng::new(77);
    for format in Format::ALL {
        for f in files(format) {
            assert_same_as_read(format, &f);
            // Truncated and mutated copies too (errors must match as well).
            for k in 1..=8 {
                assert_same_as_read(format, &f[..f.len() * k / 9]);
            }
            for _ in 0..40 {
                let mut g = f.clone();
                if g.is_empty() {
                    break;
                }
                for _ in 0..1 + rng.below(6) {
                    let at = rng.below(g.len() as u64) as usize;
                    g[at] = rng.byte();
                }
                assert_same_as_read(format, &g);
            }
        }
    }
}

#[test]
fn committed_samples_read_the_same_with_default_options() {
    let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/samples/machine");
    for format in writable() {
        let path = dir.join(format!("kasnak-sample.{}", format.extension()));
        // (A sample of a newly added format appears once the samples test has written it.)
        let Ok(bytes) = std::fs::read(&path) else { continue };
        assert_same_as_read(format, &bytes);
        let r = read_any_with_options(&bytes, Some("x"), &MachineImportOptions::default(), None).unwrap();
        assert_eq!(r.format, format);
        assert!(r.report.warnings.is_empty(), "{format:?}: {:?}", r.report.warnings);
    }
}

fn lenient() -> MachineImportOptions {
    MachineImportOptions { lenient: true, ..Default::default() }
}

#[test]
fn lenient_reading_recovers_truncated_files() {
    for format in Format::ALL {
        let p = random_design(4242, 20.0, true);
        let full = test_file(format, &p);
        // Cut inside the stitch data (SEW and U01 have large fixed headers).
        let start = match format {
            Format::Sew => 0x1D78,
            Format::U01 => 0x100,
            _ => 0,
        };
        let total = read(format, &full).unwrap().stitch_count();
        assert!(total > 30);
        let mut strict_failures = 0;
        for keep in [60usize, 75, 90, 97] {
            let cut = &full[..start + (full.len() - start) * keep / 100];
            if read(format, cut).is_err() {
                strict_failures += 1;
            }
            let r = read_with_options(format, cut, &lenient(), None)
                .unwrap_or_else(|e| panic!("{format:?} {keep}%: lenient read failed: {e}"));
            let n = r.pattern.stitch_count();
            assert!(n > 0 && n <= total, "{format:?} {keep}%: {n} of {total} stitches");
            // (A PES cut inside its thumbnails keeps every stitch: nothing to report. EXP has no end
            // marker: a cut between two records cannot be noticed.)
            let noticed = n == total || format == Format::Exp || !r.report.warnings.is_empty();
            assert!(noticed, "{format:?} {keep}%: truncation not reported");
            assert_eq!(r.pattern.commands.last().map(|c| c.kind), Some(CmdKind::End));
            if r.pattern.commands.iter().any(|c| c.is_move()) {
                assert_eq!(r.pattern.threads.len(), r.pattern.color_change_count() + 1);
            }
        }
        // VP3 cannot be read at all without the lenient path once its packets are cut.
        if format == Format::Vp3 {
            assert_eq!(strict_failures, 4);
        }
    }
}

#[test]
fn lenient_reading_repairs_bad_header_fields() {
    let p = random_design(31, 20.0, true);
    // JEF with a broken stitch offset: derived from the colour count instead.
    let mut jef = write(Format::Jef, &p, &machine_for(Format::Jef)).unwrap();
    let good = read(Format::Jef, &jef).unwrap();
    jef[0..4].copy_from_slice(&0xFFFF_0000u32.to_le_bytes());
    assert!(read(Format::Jef, &jef).is_err());
    let r = read_with_options(Format::Jef, &jef, &lenient(), None).unwrap();
    assert_eq!(r.pattern, good);
    assert_eq!(r.report.warnings.len(), 1, "{:?}", r.report.warnings);
    // JEF with an absurd colour count but a sane offset.
    let mut jef = write(Format::Jef, &p, &machine_for(Format::Jef)).unwrap();
    jef[0x18..0x1C].copy_from_slice(&0x7FFF_FFFFu32.to_le_bytes());
    assert!(read(Format::Jef, &jef).is_err());
    let r = read_with_options(Format::Jef, &jef, &lenient(), None).unwrap();
    assert_eq!(r.pattern, good);
    // PES with a broken PEC offset: the PEC block is found by its label.
    let mut pes = write(Format::Pes, &p, &machine_for(Format::Pes)).unwrap();
    let good = read(Format::Pes, &pes).unwrap();
    pes[8..12].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(read(Format::Pes, &pes).is_err());
    let r = read_with_options(Format::Pes, &pes, &lenient(), None).unwrap();
    assert_eq!(r.pattern, good);
    // Lenient reading of an intact file is the strict result, without warnings.
    for format in Format::ALL {
        let f = test_file(format, &p);
        let r = read_with_options(format, &f, &lenient(), None).unwrap();
        assert_eq!(r.pattern, read(format, &f).unwrap(), "{format:?}");
        assert!(r.report.warnings.is_empty(), "{format:?}: {:?}", r.report.warnings);
    }
}

#[test]
fn lenient_reading_never_panics_on_hostile_input() {
    let mut rng = Rng::new(0xBADF00D);
    for format in Format::ALL {
        for f in files(format) {
            for _ in 0..300 {
                let mut g = f.clone();
                if g.is_empty() {
                    break;
                }
                match rng.below(3) {
                    0 => {
                        let at = rng.below(g.len() as u64) as usize;
                        g[at] = rng.byte();
                    }
                    1 => g.truncate(rng.below(g.len() as u64) as usize),
                    _ => {
                        let at = rng.below(g.len().saturating_sub(4).max(1) as u64) as usize;
                        for b in g.iter_mut().skip(at).take(4) {
                            *b = 0xFF;
                        }
                    }
                }
                if let Ok(r) = read_with_options(format, &g, &lenient(), None) {
                    let p = &r.pattern;
                    assert!(p.commands.iter().all(|c| c.x.is_finite() && c.y.is_finite()));
                    assert_eq!(p.commands.last().map(|c| c.kind), Some(CmdKind::End));
                    if p.commands.iter().any(|c| c.is_move()) {
                        assert_eq!(p.threads.len(), p.color_change_count() + 1, "{format:?}");
                    }
                }
            }
        }
    }
}

#[test]
fn clean_up_options_apply_after_reading() {
    // A VP3 (stores colours) with tiny stitches, a redundant colour change (same thread) and a
    // stop: merging removes both, min_stitch removes the tiny stitches, the chart maps colours.
    let red = kasnak_core::Thread::new(kasnak_core::Rgb::new(236, 0, 0), "Red");
    let mut cmds = vec![cmd(CmdKind::Jump, 0.0, 0.0), cmd(CmdKind::Stitch, 0.0, 0.0)];
    for i in 1..=40 {
        cmds.push(cmd(CmdKind::Stitch, i as f64 * 0.1, 0.0)); // 0.1 mm stitches
    }
    cmds.push(cmd(CmdKind::Trim, 4.0, 0.0));
    cmds.push(cmd(CmdKind::ColorChange, 4.0, 0.0));
    cmds.push(cmd(CmdKind::Jump, 10.0, 0.0));
    for i in 0..=10 {
        cmds.push(cmd(CmdKind::Stitch, 10.0 + i as f64, 0.0));
    }
    cmds.push(cmd(CmdKind::End, 20.0, 0.0));
    let p = StitchPattern { commands: cmds, threads: vec![red.clone(), red], name: String::new() };
    let m = machine_for(Format::Vp3);
    let bytes = write(Format::Vp3, &p, &m).unwrap();
    let plain = read(Format::Vp3, &bytes).unwrap();
    assert_eq!(plain.stop_count(), 1);
    let chart = kasnak_threads::chart_by_id(kasnak_threads::CHART_PEC).unwrap();
    let opts = MachineImportOptions {
        min_stitch: 0.5,
        merge_same_color: true,
        thread_chart: Some(chart.id.clone()),
        lenient: false,
    };
    let r = read_with_options(Format::Vp3, &bytes, &opts, Some(&chart)).unwrap();
    assert_eq!(r.pattern.stop_count() + r.pattern.color_change_count(), 0);
    assert_eq!(r.pattern.threads.len(), 1);
    assert_eq!(r.pattern.threads[0].name, "Red");
    assert_eq!(r.report.merged_blocks, 1);
    assert_eq!(r.report.mapped_threads, plain.threads.len());
    assert!(r.pattern.stitch_count() < plain.stitch_count() - 25);
    assert_eq!(plain.stitch_count() - r.pattern.stitch_count(), r.report.removed_stitches);
    // The run ends are kept: the first run still ends at x = 4.0.
    let xs: Vec<f64> = r.pattern.commands.iter().filter(|c| c.kind == CmdKind::Stitch).map(|c| c.x).collect();
    assert!(xs.iter().any(|&x| (x - 4.0).abs() < 1e-9));
    assert!(xs.iter().any(|&x| (x - 20.0).abs() < 1e-9));
    // Options JSON from the front end.
    let o: MachineImportOptions =
        serde_json::from_str(r#"{"min_stitch":0.5,"merge_same_color":true,"thread_chart":"brother-pec"}"#)
            .unwrap();
    assert_eq!(read_with_options(Format::Vp3, &bytes, &o, Some(&chart)).unwrap().pattern, r.pattern);
}

#[test]
fn import_of_a_100k_stitch_file_is_fast() {
    // D-47: a 100k-stitch file imports in < 200 ms in release builds.
    let mut cmds = Vec::new();
    let mut threads = 1;
    for i in 0..100_000usize {
        if i % 10_000 == 0 && i > 0 {
            cmds.push(cmd(CmdKind::Trim, 0.0, 0.0));
            cmds.push(cmd(CmdKind::ColorChange, 0.0, 0.0));
            threads += 1;
        }
        let t = i as f64 * 0.01;
        cmds.push(cmd(CmdKind::Stitch, (t * 7.0).sin() * 40.0, (t * 3.0).cos() * 40.0));
    }
    let p = StitchPattern { commands: cmds, threads: test_threads(threads), name: String::new() };
    let opts = MachineImportOptions {
        min_stitch: 0.3,
        merge_same_color: true,
        thread_chart: Some(kasnak_threads::CHART_EXTENDED.into()),
        lenient: true,
    };
    let chart = kasnak_threads::chart_by_id(kasnak_threads::CHART_EXTENDED).unwrap();
    let budget = if cfg!(debug_assertions) { 2.0 } else { 0.2 };
    for format in Format::ALL {
        let bytes = test_file(format, &p);
        let started = std::time::Instant::now();
        let r = read_with_options(format, &bytes, &opts, Some(&chart)).unwrap();
        let secs = started.elapsed().as_secs_f64();
        assert!(r.pattern.stitch_count() > 50_000);
        eprintln!("import 100k stitches, all options, {format:?}: {:.1} ms", secs * 1000.0);
        assert!(secs < budget, "{format:?}: {:.0} ms", secs * 1000.0);
    }
}
