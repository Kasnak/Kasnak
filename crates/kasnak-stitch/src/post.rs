//! Post-processing of generated commands (PLAN.md §5.4 step 5, §6.9):
//! structural clean-up, splitting of over-long stitches and removal / merging of
//! too-short stitches (keeping corners where possible).

use crate::common::Env;
use kasnak_core::{CmdKind, Point, StitchCmd};
use kasnak_geom::polyline::turn_angle;

/// How aggressively stitches are cleaned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PostMode {
    /// Generated stitches: split long, merge short.
    Generated,
    /// Manual stitches: split long, drop exact duplicates only.
    Manual,
    /// Imported stitches: split long only.
    Imported,
}

/// Positions closer than this are identical (mm).
const EPS: f64 = 0.01;

/// Clean up a command list.
pub(crate) fn finish(cmds: Vec<StitchCmd>, env: &Env, mode: PostMode) -> Vec<StitchCmd> {
    let cmds = structure(cmds);
    // Merge first: dropping a short stitch can lengthen its neighbour beyond the limit.
    // Split parts are at least max / 2 ≥ 2 · min long, so splitting creates no short ones.
    let cmds = match mode {
        PostMode::Generated => merge_short(cmds, env.min_stitch),
        PostMode::Manual => merge_short(cmds, EPS),
        PostMode::Imported => cmds,
    };
    structure(split_long(cmds, env.max_stitch))
}

/// Drop non-finite and foreign commands, leading/trailing jumps and trims, duplicate
/// trims / jumps and jumps that do not move.
fn structure(cmds: Vec<StitchCmd>) -> Vec<StitchCmd> {
    let mut out: Vec<StitchCmd> = Vec::with_capacity(cmds.len());
    let mut pos: Option<Point> = None;
    for c in cmds {
        if !(c.x.is_finite() && c.y.is_finite()) {
            continue;
        }
        match c.kind {
            CmdKind::Stitch => {
                out.push(c);
                pos = Some(c.pos());
            }
            CmdKind::Jump => {
                if pos.is_none() {
                    continue; // leading jump: the planner connects to the entry
                }
                if pos.is_some_and(|p| p.dist(c.pos()) < EPS) {
                    continue;
                }
                if out.last().is_some_and(|l| l.kind == CmdKind::Jump) {
                    out.pop();
                }
                out.push(c);
                pos = Some(c.pos());
            }
            CmdKind::Trim => {
                let Some(p) = pos else { continue };
                if out.last().is_some_and(|l| l.kind == CmdKind::Trim) {
                    continue;
                }
                out.push(StitchCmd::new(p.x, p.y, CmdKind::Trim));
            }
            CmdKind::Stop => {
                if let Some(p) = pos {
                    out.push(StitchCmd::new(p.x, p.y, CmdKind::Stop));
                }
            }
            CmdKind::ColorChange | CmdKind::End => {}
        }
    }
    while out.last().is_some_and(|c| matches!(c.kind, CmdKind::Jump | CmdKind::Trim)) {
        out.pop();
    }
    // A trim directly followed by a stitch without a jump is meaningless.
    let mut cleaned = Vec::with_capacity(out.len());
    for i in 0..out.len() {
        if out[i].kind == CmdKind::Trim && out.get(i + 1).is_some_and(|n| n.kind != CmdKind::Jump) {
            continue;
        }
        cleaned.push(out[i]);
    }
    cleaned
}

/// Split stitches longer than `max` into equal parts.
fn split_long(cmds: Vec<StitchCmd>, max: f64) -> Vec<StitchCmd> {
    let mut out = Vec::with_capacity(cmds.len());
    let mut pos: Option<Point> = None;
    for c in cmds {
        if c.kind == CmdKind::Stitch
            && let Some(p) = pos
        {
            let d = p.dist(c.pos());
            if d > max {
                let n = (d / max).ceil().min(100_000.0) as usize;
                for k in 1..n {
                    out.push(StitchCmd::stitch(p.lerp(c.pos(), k as f64 / n as f64)));
                }
            }
        }
        if c.is_move() {
            pos = Some(c.pos());
        }
        out.push(c);
    }
    out
}

/// Remove stitches shorter than `min` inside every block of consecutive stitches.
/// The first stitch of a block (needle-down after a jump / at the entry) is kept, and the
/// block's last point is kept (by moving the previous kept point onto it when needed).
/// Corner points are preferred over plain points.
fn merge_short(cmds: Vec<StitchCmd>, min: f64) -> Vec<StitchCmd> {
    if min <= 0.0 {
        return cmds;
    }
    let mut out = Vec::with_capacity(cmds.len());
    let mut i = 0;
    while i < cmds.len() {
        if cmds[i].kind != CmdKind::Stitch {
            out.push(cmds[i]);
            i += 1;
            continue;
        }
        let mut j = i;
        while j < cmds.len() && cmds[j].kind == CmdKind::Stitch {
            j += 1;
        }
        let block: Vec<Point> = cmds[i..j].iter().map(|c| c.pos()).collect();
        for p in merge_block(&block, min) {
            out.push(StitchCmd::stitch(p));
        }
        i = j;
    }
    out
}

fn merge_block(pts: &[Point], min: f64) -> Vec<Point> {
    let n = pts.len();
    if n < 2 {
        return pts.to_vec();
    }
    let corner = |k: usize| -> bool {
        k > 0
            && k + 1 < n
            && turn_angle(pts[k - 1], pts[k], pts[k + 1]) > crate::common::CORNER_DEG.to_radians()
    };
    // (point, fixed): fixed points (anchor, corners, end) are not replaced.
    let mut kept: Vec<(Point, bool)> = vec![(pts[0], true)];
    for (k, &p) in pts.iter().enumerate().skip(1) {
        let is_last = k == n - 1;
        let is_corner = corner(k);
        let (lp, l_fixed) = kept[kept.len() - 1];
        if lp.dist(p) >= min {
            kept.push((p, is_last || is_corner));
        } else if (is_last || is_corner) && !l_fixed {
            // Move the previous plain point onto this more important one.
            kept.pop();
            kept.push((p, true));
        }
        // Otherwise drop `p` (it is within `min` of a kept point).
    }
    kept.into_iter().map(|(p, _)| p).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env() -> Env {
        Env {
            min_stitch: 0.3,
            max_stitch: 7.0,
            trim_threshold: 2.0,
            spacing_factor: 1.0,
            pull_add: 0.0,
            strength: kasnak_core::UnderlayStrength::Standard,
            version: 1,
        }
    }

    fn st(x: f64, y: f64) -> StitchCmd {
        StitchCmd::stitch(Point::new(x, y))
    }

    #[test]
    fn splits_long_stitches() {
        let out = finish(vec![st(0., 0.), st(20., 0.)], &env(), PostMode::Generated);
        assert_eq!(out.len(), 4);
        for w in out.windows(2) {
            assert!(w[0].pos().dist(w[1].pos()) <= 7.0 + 1e-9);
        }
    }

    #[test]
    fn merges_short_stitches_keeping_ends_and_corners() {
        let cmds = vec![st(0., 0.), st(0.1, 0.), st(2., 0.), st(2.0, 0.1), st(2., 2.), st(2.0, 2.1)];
        let out = finish(cmds, &env(), PostMode::Generated);
        let pts: Vec<Point> = out.iter().map(|c| c.pos()).collect();
        assert_eq!(pts.first(), Some(&Point::new(0., 0.)));
        assert_eq!(pts.last(), Some(&Point::new(2.0, 2.1)));
        assert!(pts.contains(&Point::new(2.0, 0.0)), "{pts:?}");
        for w in pts.windows(2) {
            assert!(w[0].dist(w[1]) >= 0.3 - 1e-9, "{pts:?}");
        }
    }

    #[test]
    fn structure_cleanup() {
        let cmds = vec![
            StitchCmd::new(0., 0., CmdKind::Jump),
            StitchCmd::new(0., 0., CmdKind::Trim),
            st(0., 0.),
            st(1., 0.),
            StitchCmd::new(1., 0., CmdKind::Trim),
            StitchCmd::new(1., 0., CmdKind::Trim),
            StitchCmd::new(5., 0., CmdKind::Jump),
            StitchCmd::new(6., 0., CmdKind::Jump),
            st(6., 0.),
            StitchCmd::new(9., 0., CmdKind::Jump),
            StitchCmd::new(9., 0., CmdKind::Trim),
        ];
        let out = finish(cmds, &env(), PostMode::Generated);
        let kinds: Vec<CmdKind> = out.iter().map(|c| c.kind).collect();
        use CmdKind::*;
        assert_eq!(kinds, vec![Stitch, Stitch, Trim, Jump, Stitch]);
        assert_eq!(out[3].pos(), Point::new(6., 0.));
    }

    #[test]
    fn tiny_block_survives() {
        let out = finish(vec![st(0., 0.), st(0.1, 0.)], &env(), PostMode::Generated);
        assert!(!out.is_empty());
    }
}
