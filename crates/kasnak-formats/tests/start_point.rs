//! SQ-11: a design start point (`Anchor::Point`) reaches every written file as its own leading
//! move — the planner emits `Jump(start)`, `Jump(first stitch)` and the writers keep the first
//! one instead of merging the two. Designs without a start point are written byte for byte as
//! before (the golden samples in `samples.rs` guard that too).

mod common;

use common::*;
use kasnak_core::{CmdKind, StitchCmd, StitchPattern};
use kasnak_formats::{Format, read, write};

/// A small design entered at `entry`, optionally with a start point first.
fn design(start: Option<(f64, f64)>, entry: (f64, f64)) -> StitchPattern {
    let mut c = Vec::new();
    if let Some(s) = start {
        c.push(cmd(CmdKind::Jump, s.0, s.1));
    }
    c.push(cmd(CmdKind::Jump, entry.0, entry.1));
    c.push(cmd(CmdKind::Stitch, entry.0, entry.1));
    for i in 1..=30 {
        let t = i as f64 * 0.4;
        c.push(cmd(CmdKind::Stitch, entry.0 + t, entry.1 + (t * 1.3).sin() * 3.0));
    }
    let last = *c.last().unwrap();
    c.push(StitchCmd::new(last.x, last.y, CmdKind::Trim));
    c.push(StitchCmd::new(last.x, last.y, CmdKind::End));
    StitchPattern { commands: c, threads: test_threads(1), name: "anchor".into() }
}

/// Frame positions (0.1 mm, Y down) visited before the first needle drop, from the raw DST
/// records (the DST reader folds a run of 3+ jump records into one move, so the raw records
/// are decoded here).
fn dst_positions_before_first_stitch(bytes: &[u8], start: usize) -> Vec<(i64, i64)> {
    const W: [i64; 5] = [1, 3, 9, 27, 81];
    const X: [(usize, u8, u8); 5] = [(0, 0, 1), (1, 0, 1), (0, 2, 3), (1, 2, 3), (2, 2, 3)];
    const Y: [(usize, u8, u8); 5] = [(0, 7, 6), (1, 7, 6), (0, 5, 4), (1, 5, 4), (2, 5, 4)];
    let mut out = Vec::new();
    let (mut x, mut y) = (0i64, 0i64);
    for r in bytes[start..].as_chunks::<3>().0 {
        let digit = |bits: &[(usize, u8, u8); 5]| {
            bits.iter()
                .zip(W)
                .map(|(&(b, p, m), w)| ((r[b] >> p) & 1) as i64 * w - ((r[b] >> m) & 1) as i64 * w)
                .sum::<i64>()
        };
        x += digit(&X);
        y += digit(&Y);
        if r[2] & 0xC0 == 0 {
            break; // first stitch record
        }
        out.push((x, -y));
    }
    out
}

fn positions_before_first_stitch(format: Format, bytes: &[u8]) -> Vec<(i64, i64)> {
    if format == Format::Dst {
        return dst_positions_before_first_stitch(bytes, 512);
    }
    if format == Format::Tap {
        return dst_positions_before_first_stitch(bytes, 0);
    }
    let p = read(format, bytes).unwrap();
    p.commands
        .iter()
        .take_while(|c| c.kind != CmdKind::Stitch)
        .filter(|c| c.kind == CmdKind::Jump)
        .map(|c| ((c.x * 10.0).round() as i64, (c.y * 10.0).round() as i64))
        .collect()
}

#[test]
fn start_point_is_kept_as_a_leading_move_in_every_format() {
    for format in writable() {
        let m = machine_for(format);
        for (start, entry) in [
            ((-8.0, 6.0), (4.0, -3.0)),     // short moves (one record each)
            ((-60.0, 45.0), (30.0, -20.0)), // long moves, split by the format and the profile
            ((25.0, 25.0), (-25.0, 25.0)),
        ] {
            let with = write(format, &design(Some(start), entry), &m).unwrap();
            let without = write(format, &design(None, entry), &m).unwrap();
            assert_ne!(with, without, "{format:?}: the start point is not in the file");
            let visited = positions_before_first_stitch(format, &with);
            let target = ((start.0 * 10.0) as i64, (start.1 * 10.0) as i64);
            assert!(visited.contains(&target), "{format:?}: start {target:?} not visited: {visited:?}");
            // And the move to the start point comes first: it is not preceded by the entry.
            let entry_u = ((entry.0 * 10.0) as i64, (entry.1 * 10.0) as i64);
            let at_start = visited.iter().position(|&p| p == target).unwrap();
            assert!(!visited[..at_start].contains(&entry_u), "{format:?}");
            assert_eq!(visited.last(), Some(&entry_u), "{format:?}: last move must reach the entry");
            // The stitches are untouched.
            let a = read(format, &with).unwrap();
            let b = read(format, &without).unwrap();
            assert_eq!(a.stitch_count(), b.stitch_count(), "{format:?}");
            let sa: Vec<_> = a.commands.iter().filter(|c| c.kind == CmdKind::Stitch).collect();
            let sb: Vec<_> = b.commands.iter().filter(|c| c.kind == CmdKind::Stitch).collect();
            assert_eq!(sa, sb, "{format:?}");
        }
    }
}

#[test]
fn designs_without_a_start_point_are_unchanged() {
    for format in writable() {
        let m = machine_for(format);
        // A start point at the entry, or at the origin (where the frame already is), changes
        // nothing.
        let entry = (12.0, -7.0);
        let plain = write(format, &design(None, entry), &m).unwrap();
        assert_eq!(write(format, &design(Some(entry), entry), &m).unwrap(), plain, "{format:?}");
        assert_eq!(write(format, &design(Some((0.0, 0.0)), entry), &m).unwrap(), plain, "{format:?}");
        // Random designs (one leading move) still round-trip exactly as before.
        for seed in 0..10 {
            let p = random_design(seed + 3000, 20.0, true);
            let r = read(format, &write(format, &p, &m).unwrap()).unwrap();
            assert_equivalent(format, &m, &p, &r);
        }
    }
}

#[test]
fn start_point_round_trips_through_the_readers() {
    // Readers return the move to the start point as leading jump(s) (DST: when the moves are
    // short enough not to look like a trim).
    for format in writable() {
        let m = machine_for(format);
        let p = design(Some((-5.0, 4.0)), (3.0, -2.0));
        let r = read(format, &write(format, &p, &m).unwrap()).unwrap();
        let first = r.commands.iter().find(|c| c.kind == CmdKind::Jump).unwrap();
        assert_eq!((first.x, first.y), (-5.0, 4.0), "{format:?}");
        assert_equivalent(format, &m, &p, &r);
    }
}
