//! Hand-built streams with known answers.

use super::*;
use kasnak_core::{CmdKind, FillParams, Object, Path, Point, Shape, StitchCmd, StitchKind};

fn st(x: f64, y: f64) -> StitchCmd {
    StitchCmd::new(x, y, CmdKind::Stitch)
}

fn cmd(kind: CmdKind) -> StitchCmd {
    StitchCmd::new(0.0, 0.0, kind)
}

fn jump(x: f64, y: f64) -> StitchCmd {
    StitchCmd::new(x, y, CmdKind::Jump)
}

fn pattern(mut commands: Vec<StitchCmd>) -> StitchPattern {
    commands.push(cmd(CmdKind::End));
    StitchPattern { commands, ..Default::default() }
}

/// Satin 3 mm wide, 8 mm long, 0.4 mm same-rail spacing, starting at `x0`.
fn satin(x0: f64) -> Vec<StitchCmd> {
    (0..=40).map(|i| st(x0 + i as f64 * 0.2, if i % 2 == 0 { 0.0 } else { 3.0 })).collect()
}

/// Tatami rows over `[0, 10]²` (0.2 mm apart, 4 mm stitches), skipping rows in `gap`.
fn fill(gap: std::ops::Range<f64>) -> Vec<StitchCmd> {
    let mut v = Vec::new();
    for r in 0..=50 {
        let y = r as f64 * 0.2;
        if gap.contains(&y) {
            continue;
        }
        let xs = [0.0, 4.0, 8.0, 10.0];
        if r % 2 == 0 {
            v.extend(xs.iter().map(|&x| st(x, y)));
        } else {
            v.extend(xs.iter().rev().map(|&x| st(x, y)));
        }
    }
    v
}

fn square_design() -> Design {
    let mut d = Design::default();
    d.objects.push(Object::new(
        Shape::Path { path: Path::rect(0.0, 0.0, 10.0, 10.0) },
        StitchKind::Fill(FillParams::default()),
        0,
    ));
    d
}

#[test]
fn known_satin() {
    let m = measure(&pattern(satin(0.0)), None, None);
    assert_eq!(m.needle_drops, 41);
    assert_eq!(m.satin_pile.satin_passes, 1);
    assert_eq!(m.satin_pile.max_depth, 1);
    assert_eq!(m.satin_spacing.len(), 1);
    assert_eq!((m.satin_spacing[0].width_from_mm, m.satin_spacing[0].stitches), (3.0, 39));
    assert!((m.satin_spacing[0].spacing_p50 - 0.4).abs() < 1e-9);
    assert_eq!(m.fill.stitches, 0);
    assert_eq!(m.connectors.total, 0);
    assert_eq!(m.short_stitches, 0);
    assert!((m.stitch_length.p50 - 3.0067).abs() < 1e-3, "{:?}", m.stitch_length);
    assert_eq!(m.visible_travel_mm, 0.0);
    assert!((m.width_mm - 8.0).abs() < 1e-9 && (m.height_mm - 3.0).abs() < 1e-9);
    // Rails: 21 and 20 drops over 8 mm → about 2.5 per 1 mm cell.
    assert!(m.density.max_per_mm2 >= 2 && m.density.max_per_mm2 <= 4, "{:?}", m.density);

    // The same column sewn three times: piled 3 deep over the whole column.
    let mut cmds = satin(0.0);
    for _ in 0..2 {
        cmds.push(jump(0.0, 0.0));
        cmds.extend(satin(0.0));
    }
    let m = measure(&pattern(cmds), None, None);
    assert_eq!(m.satin_pile.satin_passes, 3);
    assert_eq!(m.satin_pile.max_depth, 3);
    assert!(m.satin_pile.area_3_deep_mm2 > 20.0 && m.satin_pile.area_3_deep_mm2 < 32.0, "{:?}", m.satin_pile);
}

#[test]
fn known_fill() {
    let d = square_design();
    let m = measure(&pattern(fill(20.0..20.0)), Some(&d), None);
    assert_eq!(m.satin_pile.satin_passes, 0);
    assert!((m.fill.row_spacing_p50 - 0.2).abs() < 1e-9, "{:?}", m.fill);
    assert!((m.fill.stitch_length_p50 - 4.0).abs() < 1e-9);
    let s = m.shape.clone().unwrap();
    assert_eq!(s.pieces, 1);
    assert_eq!(s.outside_points, 0);
    assert!((s.filled_area_mm2 - 100.0).abs() < 3.0, "{s:?}");
    assert!(s.bare_cloth_mm2 < 1.0, "{s:?}");
    assert_eq!(m.visible_travel_mm, 0.0);
    assert!((m.stitch_length.p50 - 4.0).abs() < 1e-9);

    // Leave out the rows from 4 to 6 mm: a bare band of about 2 × 10 mm.
    let m = measure(&pattern(fill(3.9..6.1)), Some(&d), None);
    let s = m.shape.unwrap();
    assert!(s.bare_cloth_mm2 > 12.0 && s.bare_cloth_mm2 < 24.0, "{s:?}");

    // Two needle points 2 and 3 mm outside the square.
    let mut cmds = fill(20.0..20.0);
    cmds.extend([jump(12.0, 5.0), st(12.0, 5.0), st(13.0, 5.0)]);
    let s = measure(&pattern(cmds), Some(&d), None).shape.unwrap();
    assert_eq!(s.outside_points, 2);
    assert!((s.outside_max_mm - 3.0).abs() < 0.01, "{s:?}");
}

#[test]
fn wide_satin_curve_ends_flat() {
    // A 10 mm satin line on a quarter circle of radius 20 mm, drawn in 1 mm steps, and a satin
    // sewn exactly over its band (rails at radius 15 and 25, 0.2 mm steps on the outer rail).
    let arc = |r: f64, a: f64| Point::new(r * a.cos(), r * a.sin());
    let quarter = std::f64::consts::FRAC_PI_2;
    let centre: Vec<Point> = (0..=31).map(|i| arc(20.0, quarter * i as f64 / 31.0)).collect();
    let mut d = Design::default();
    let params = kasnak_core::SatinParams { width: 10.0, ..Default::default() };
    d.objects.push(Object::new(
        Shape::Path { path: Path::polyline(&centre, false) },
        StitchKind::Satin(params),
        0,
    ));
    let cmds: Vec<StitchCmd> = (0..=400)
        .map(|k| {
            let p = arc(if k % 2 == 0 { 14.9 } else { 25.1 }, quarter * k as f64 / 400.0);
            st(p.x, p.y)
        })
        .collect();
    let s = measure(&pattern(cmds), Some(&d), None).shape.unwrap();
    // The band is θ/2 · (25² − 15²) = 314 mm²; round joins next to the ends must not add caps.
    assert!((s.filled_area_mm2 - 314.2).abs() < 5.0, "{s:?}");
    assert!(s.bare_cloth_mm2 < 1.0, "{s:?}");
}

fn run(x0: f64, x1: f64, step: f64) -> Vec<StitchCmd> {
    let n = ((x1 - x0) / step).round() as usize;
    (0..=n).map(|i| st(x0 + i as f64 * step, 0.0)).collect()
}

#[test]
fn trim_with_locks() {
    let mut cmds = run(0.0, 10.0, 2.0);
    cmds.extend([st(9.5, 0.0), st(10.0, 0.0)]); // tie-off: back and forth
    cmds.push(StitchCmd::new(10.0, 0.0, CmdKind::Trim));
    cmds.extend([st(20.0, 0.0), st(21.0, 0.0), st(22.0, 0.0), st(21.0, 0.0), st(20.0, 0.0)]); // run-back tie-in
    cmds.extend(run(22.0, 30.0, 2.0));
    let m = measure(&pattern(cmds), None, None);
    assert_eq!(m.trims, 1);
    assert_eq!(m.trims_at_block_end, 0);
    assert_eq!(m.connectors.total, 1);
    assert_eq!(m.connectors.cut_move, 1);
    assert_eq!(m.connectors.cut_move_mm, Range { min: 10.0, max: 10.0 });
    assert_eq!(m.locks.trims_locked, 1);
    assert_eq!(m.locks.connectors_locked, 1);

    // The same without locks.
    let mut cmds = run(0.0, 10.0, 2.0);
    cmds.push(StitchCmd::new(10.0, 0.0, CmdKind::Trim));
    cmds.extend(run(20.0, 30.0, 2.0));
    let m = measure(&pattern(cmds), None, None);
    assert_eq!(m.locks.trims_unlocked, 1);
    assert_eq!(m.locks.missing_tie_off, 1);
    assert_eq!(m.locks.missing_tie_in, 1);
    assert_eq!(m.connectors.cut_move, 1);
}

#[test]
fn uncut_and_locked_jumps() {
    let mut cmds = run(0.0, 10.0, 2.0);
    cmds.push(jump(15.0, 0.0));
    cmds.extend(run(15.0, 25.0, 2.0));
    let m = measure(&pattern(cmds), None, None);
    assert_eq!(m.trims, 0);
    assert_eq!(m.jumps, 1);
    assert_eq!(m.connectors.uncut_jump, 1);
    assert_eq!(m.connectors.uncut_jump_mm, Range { min: 5.0, max: 5.0 });

    // Locked on both sides, no cut code: a locked move; the time model's second value adds a cut.
    let mut cmds = run(0.0, 10.0, 2.0);
    cmds.extend([st(9.5, 0.0), st(10.0, 0.0)]);
    cmds.push(jump(30.0, 0.0));
    cmds.extend([st(30.0, 0.0), st(31.0, 0.0), st(30.0, 0.0)]);
    cmds.extend(run(32.0, 40.0, 2.0));
    let m = measure(&pattern(cmds), None, None);
    assert_eq!(m.connectors.locked_move, 1);
    assert!((m.sewing_time_locked_moves_cut_s - m.sewing_time_s - 6.0).abs() < 1e-9);

    // A plain 15 mm stitch is a connector too.
    let mut cmds = run(0.0, 10.0, 2.0);
    cmds.extend(run(25.0, 31.0, 2.0));
    let m = measure(&pattern(cmds), None, Some(&kasnak_core::defaults::builtin_machines()[0]));
    assert_eq!(m.long_stitches, 1);
    assert_eq!(m.connectors.uncut_jump, 1);
    assert_eq!(m.over_machine_max, Some(1));
}

#[test]
fn tiny_and_zero_stitches() {
    let m = measure(
        &pattern(vec![st(0.0, 0.0), st(2.0, 0.0), st(2.2, 0.0), st(2.2, 0.0), st(4.0, 0.0)]),
        None,
        None,
    );
    assert_eq!(m.short_stitches, 1);
    assert_eq!(m.zero_length_stitches, 1);
    assert_eq!(m.stitch_length.count, 3);
    assert!((m.stitch_length.min - 0.2).abs() < 1e-9);
}

#[test]
fn time_model_matches_reference_metrics() {
    let mut cmds: Vec<StitchCmd> = (0..650).map(|i| st(i as f64 * 0.01, 0.0)).collect();
    let m = measure(&pattern(cmds.clone()), None, None);
    assert!((m.sewing_time_s - 60.0).abs() < 1e-9);
    cmds.push(StitchCmd::new(6.49, 0.0, CmdKind::Trim));
    cmds.push(StitchCmd::new(6.49, 0.0, CmdKind::ColorChange));
    cmds.push(jump(6.49 + 8.0, 0.0));
    let m = measure(&pattern(cmds), None, None);
    assert!((m.sewing_time_s - (60.0 + 6.0 + 45.0 + 0.2 + 0.1)).abs() < 1e-9);
    assert_eq!(m.trims_at_block_end, 1);
    assert_eq!(m.colour_changes, 1);
}

#[test]
fn visible_travel_between_parts() {
    let mut cmds = satin(0.0);
    cmds.extend(run(10.5, 15.5, 2.5));
    cmds.push(st(16.0, 0.0));
    cmds.extend(satin(16.0).into_iter().skip(1));
    let m = measure(&pattern(cmds.clone()), None, None);
    // 8 → 10.5 → 13 → 15.5 (three 2.5 mm stitches); the 0.5 mm one is too short to count.
    assert!((m.visible_travel_mm - 7.5).abs() < 1e-9, "{}", m.visible_travel_mm);

    // Sewn over later (another colour): hidden.
    cmds.push(cmd(CmdKind::ColorChange));
    for r in 0..=4 {
        let y = -0.4 + r as f64 * 0.2;
        cmds.extend([st(8.0, y), st(12.0, y), st(16.0, y)]);
    }
    let m = measure(&pattern(cmds), None, None);
    assert_eq!(m.visible_travel_mm, 0.0);
}

#[test]
fn cut_reasons() {
    let mut cmds = run(0.0, 4.0, 2.0);
    cmds.push(cmd(CmdKind::Trim));
    cmds.push(cmd(CmdKind::ColorChange));
    cmds.extend(run(0.0, 4.0, 2.0));
    cmds.push(StitchCmd::new(4.0, 0.0, CmdKind::Trim));
    cmds.extend(run(5.0, 9.0, 2.0)); // 1 mm on
    cmds.push(StitchCmd::new(9.0, 0.0, CmdKind::Trim));
    cmds.extend(run(14.0, 18.0, 2.0)); // 5 mm on
    cmds.push(StitchCmd::new(18.0, 0.0, CmdKind::Trim));
    let p = pattern(cmds);
    let c = cuts(&p, None, None);
    let reasons: Vec<CutReason> = c.iter().map(|c| c.reason).collect();
    assert_eq!(reasons, [CutReason::ColourChange, CutReason::ShortGap, CutReason::Gap, CutReason::End]);
    assert!((c[2].gap_mm - 5.0).abs() < 1e-9);
    assert_eq!(c[1].at, 8);
    assert_eq!(measure(&p, None, None).trims_at_block_end, 2);
}

#[test]
fn empty_stream() {
    let m = measure(&pattern(Vec::new()), Some(&square_design()), None);
    assert_eq!(m.needle_drops, 0);
    assert_eq!(m.shape.unwrap().outside_points, 0);
    assert!(cuts(&pattern(vec![cmd(CmdKind::Trim)]), None, None).len() == 1);
    let _ = Point::ZERO;
}

#[test]
fn layer_histogram_counts_area_and_percentiles() {
    // 200 cells of 1 mm: 10 bare, 160 at 2 layers, 25 at 3, 3 at 5, 1 at 7, 1 at 9.
    let mut grid = vec![0u8; 10];
    grid.extend([2u8; 160]);
    grid.extend([3u8; 25]);
    grid.extend([5u8; 3]);
    grid.extend([7u8, 9]);
    let h = layer_histogram(&grid, 1.0);
    assert_eq!(h.sewn_mm2, 190.0);
    assert_eq!(h.area_mm2, [0.0, 160.0, 25.0, 0.0, 3.0, 0.0, 1.0, 1.0]);
    // Nearest rank: 95 % of 190 cells → the 181st (2 and 3 layers cover 185); 99 % → the 189th.
    assert_eq!((h.p95, h.p99, h.max), (3, 7, 9));
    assert_eq!(h.area_at_least(5), 5.0);
    assert_eq!(h.area_at_least(8), 1.0);
    // Half-millimetre cells count a quarter of the area each.
    assert_eq!(layer_histogram(&grid, 0.5).sewn_mm2, 47.5);
    // Nothing sewn.
    let h = layer_histogram(&[0, 0], 1.0);
    assert_eq!((h.sewn_mm2, h.p95, h.p99, h.max), (0.0, 0, 0, 0));
    assert_eq!(h.area_mm2.len(), 8);
}

#[test]
fn travel_runs_name_their_objects_and_step() {
    // Fill A over [0, 10]², then B over [20, 30] × [0, 10] starting at (20, 10); 10 mm of
    // travel along y = 10 between them.
    let a_cmds = fill(0.0..0.0);
    let mut b_cmds = Vec::new();
    for r in 0..=50 {
        let y = 10.0 - r as f64 * 0.2;
        let xs = [20.0, 24.0, 28.0, 30.0];
        if r % 2 == 0 {
            b_cmds.extend(xs.iter().map(|&x| st(x, y)));
        } else {
            b_cmds.extend(xs.iter().rev().map(|&x| st(x, y)));
        }
    }
    let travel: Vec<StitchCmd> = [12.5, 15.0, 17.5].iter().map(|&x| st(x, 10.0)).collect();
    let mut d = square_design();
    d.objects.push(Object::new(
        Shape::Path { path: Path::rect(20.0, 0.0, 10.0, 10.0) },
        StitchKind::Fill(FillParams::default()),
        0,
    ));
    let (a, b) = (d.objects[0].id, d.objects[1].id);
    let cmds: Vec<StitchCmd> = a_cmds.iter().chain(&travel).chain(&b_cmds).copied().collect();
    let pat = pattern(cmds.clone());

    // Planner-made (in neither object's stitches): a connector from A to B.
    let own = [ObjectStitches::new(a, a_cmds.clone()), ObjectStitches::new(b, b_cmds.clone())];
    let refs: Vec<&ObjectStitches> = own.iter().collect();
    let runs = travel_runs(&pat, &d, &refs);
    assert_eq!(runs.len(), 1, "{runs:?}");
    let r = &runs[0];
    assert_eq!((r.stage, r.from_object, r.to_object), (TravelStage::Connector, Some(a), Some(b)));
    assert!((r.length_mm - 10.0).abs() < 1e-9, "{}", r.length_mm);
    let total = measure(&pat, Some(&d), None).visible_travel_mm;
    assert!((runs.iter().map(|r| r.length_mm).sum::<f64>() - total).abs() < 1e-9, "runs add up to the total");

    // The same stitches made by B's generator: the fill's own routing.
    let b_own: Vec<StitchCmd> =
        std::iter::once(st(10.0, 10.0)).chain(travel.iter().copied()).chain(b_cmds.iter().copied()).collect();
    let own = [ObjectStitches::new(a, a_cmds.clone()), ObjectStitches::new(b, b_own)];
    let refs: Vec<&ObjectStitches> = own.iter().collect();
    let runs = travel_runs(&pat, &d, &refs);
    assert_eq!(runs.len(), 1);
    assert_eq!((runs[0].stage, runs[0].from_object), (TravelStage::FillRouter, Some(b)));

    // A cut between them instead: the cut names both objects.
    let mut cut = a_cmds.clone();
    cut.push(cmd(CmdKind::Trim));
    cut.push(jump(20.0, 10.0));
    cut.extend(b_cmds.iter().copied());
    let own = [ObjectStitches::new(a, a_cmds), ObjectStitches::new(b, b_cmds)];
    let refs: Vec<&ObjectStitches> = own.iter().collect();
    let cuts = cut_objects(&pattern(cut), &refs);
    assert_eq!(cuts.len(), 1);
    assert_eq!((cuts[0].from_object, cuts[0].to_object), (Some(a), Some(b)));
}
