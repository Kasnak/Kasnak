//! Thread usage per palette slot (CO-13): top and bobbin thread length of the planned stream.
//!
//! ## Model (documented with its sources in `docs/engine/engine.md` §6b)
//!
//! A lockstitch machine joins the top and the bobbin thread in every needle hole. On the front
//! the top thread lies along each stitch; on the back the bobbin thread does, except near the
//! holes, where embroidery tension pulls a loop of top thread to the back. So per **span**
//! (the stitch between two consecutive needle drops, length `L`) and per **hole**:
//!
//! - top thread = `L` (front) + per hole: [`UsageModel::take_up_mm`] (the thread goes down and
//!   up through the fabric and round the bobbin thread) + `pull` along the back of each
//!   adjacent stitch (the legs of the loop; two for a hole inside a run, one at its ends);
//! - bobbin thread = per span: `L − pull(start hole) − pull(end hole)`.
//!
//! The pull of a hole depends on how the thread turns there:
//!
//! - **satin-like** holes (the next stitch goes back the way the last one came, turn > 120°:
//!   satin columns, zig-zag underlay, E-stitch) follow the embroidery "one-third rule": on the
//!   back of a satin column the bobbin shows in the middle third and the top thread in the
//!   outer thirds, so `pull = L / 3` ([`UsageModel::satin_pull`], `L` = the shorter adjacent
//!   stitch). A satin stitch therefore takes `5/3 L` of top and `1/3 L` of bobbin thread;
//! - **step** holes (fill rows and running stitches, where the thread goes on in about the
//!   same direction) pull a short fixed loop, [`UsageModel::step_pull_mm`] (at most a third of
//!   the shorter adjacent stitch), so the bobbin ratio grows with the stitch length (a 4 mm
//!   fill stitch ≈ 0.85, a 2 mm run ≈ 0.7).
//!
//! Thread is conserved: top + bobbin = `2 Σ L + holes × take_up` whatever the pulls are.
//! Besides the stitches:
//!
//! - an **untrimmed jump** carries both threads across: + its length to top and bobbin;
//! - every **thread start** (the first stitch of a colour block, and after every trim) costs
//!   the tails that are cut off or left on the back: [`UsageModel::start_top_mm`] and
//!   [`UsageModel::start_bobbin_mm`].

use kasnak_core::{CmdKind, Point, StitchCmd};
use serde::{Deserialize, Serialize};

/// Thread consumption of one palette slot (CO-13; `ThreadUsage` in `@kasnak/engine-api`).
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ThreadUsage {
    /// Palette index (may be ≥ the palette length for objects whose thread is out of range;
    /// those are sewn in black).
    pub thread: usize,
    /// Needle penetrations sewn with this thread.
    pub stitches: usize,
    /// Top thread length in metres (stitch path + take-up per penetration + tails).
    pub top_m: f64,
    /// Estimated bobbin thread in metres.
    pub bobbin_m: f64,
}

/// Constants of the thread-usage model (starting values; Phase 9 tunes them with measured
/// sew-outs). See the module docs and `docs/engine/engine.md` §6b for the derivation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UsageModel {
    /// Top thread per needle penetration for passing through the fabric twice (≈ 2 × 0.2 mm
    /// for garment fabrics) and wrapping the bobbin thread (mm).
    pub take_up_mm: f64,
    /// Loop of top thread pulled to the back at a step (fill / run) hole, towards each
    /// adjacent stitch (mm).
    pub step_pull_mm: f64,
    /// Share of the shorter adjacent stitch pulled to the back at a satin-like hole (the
    /// one-third rule).
    pub satin_pull: f64,
    /// A hole is satin-like when the cosine of the angle between the incoming and the outgoing
    /// stitch is below this (−0.5 = the thread turns by more than 120°).
    pub reversal_cos: f64,
    /// Top thread lost at every thread start (tail cut off or left on the back) (mm).
    pub start_top_mm: f64,
    /// Bobbin thread lost at every thread start (mm).
    pub start_bobbin_mm: f64,
}

impl Default for UsageModel {
    fn default() -> Self {
        UsageModel {
            take_up_mm: 0.4,
            step_pull_mm: 0.3,
            satin_pull: 1.0 / 3.0,
            reversal_cos: -0.5,
            start_top_mm: 30.0,
            start_bobbin_mm: 5.0,
        }
    }
}

/// Usage of a slice of the planned stream (one colour block).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct BlockUsage {
    /// Needle penetrations.
    pub stitches: usize,
    /// Top thread (mm).
    pub top_mm: f64,
    /// Bobbin thread (mm).
    pub bobbin_mm: f64,
}

impl UsageModel {
    /// Top / bobbin thread of `cmds` (the commands of one colour block, without the
    /// `ColorChange`). The first needle drop is a thread start.
    pub fn block(&self, cmds: &[StitchCmd]) -> BlockUsage {
        let mut out = BlockUsage::default();
        // Needle drops connected by sewn stitches (no jump / trim in between).
        let mut run: Vec<Point> = Vec::new();
        // Thread cut since the last needle drop (or nothing sewn yet): the next drop is a start.
        let mut cut = true;
        // A jump since the last needle drop.
        let mut jumped = false;
        for c in cmds {
            if !(c.x.is_finite() && c.y.is_finite()) {
                continue;
            }
            match c.kind {
                CmdKind::Stitch => {
                    let p = c.pos();
                    out.stitches += 1;
                    if cut {
                        self.flush(&mut run, &mut out);
                        out.top_mm += self.start_top_mm;
                        out.bobbin_mm += self.start_bobbin_mm;
                    } else if jumped {
                        // Untrimmed jump: both threads span it.
                        if let Some(last) = run.last() {
                            let d = last.dist(p);
                            out.top_mm += d;
                            out.bobbin_mm += d;
                        }
                        self.flush(&mut run, &mut out);
                    }
                    run.push(p);
                    cut = false;
                    jumped = false;
                }
                CmdKind::Jump => jumped = true,
                CmdKind::Trim | CmdKind::ColorChange => cut = true,
                CmdKind::Stop | CmdKind::End => {}
            }
        }
        self.flush(&mut run, &mut out);
        out
    }

    /// Account for one run of connected needle drops and clear it.
    fn flush(&self, run: &mut Vec<Point>, out: &mut BlockUsage) {
        if run.is_empty() {
            return;
        }
        out.top_mm += run.len() as f64 * self.take_up_mm;
        // Distinct needle positions (repeated drops in the same hole add take-up only).
        let mut pts: Vec<Point> = Vec::with_capacity(run.len());
        for &p in run.iter() {
            if pts.last().is_none_or(|q| q.dist(p) > 1e-6) {
                pts.push(p);
            }
        }
        run.clear();
        if pts.len() < 2 {
            return;
        }
        let spans: Vec<f64> = pts.windows(2).map(|w| w[0].dist(w[1])).collect();
        let pulls: Vec<f64> = (0..pts.len()).map(|i| self.pull(&pts, &spans, i)).collect();
        for (k, l) in spans.iter().enumerate() {
            out.top_mm += l;
            out.bobbin_mm += (l - pulls[k] - pulls[k + 1]).max(0.0);
        }
        // Each hole's loop lies `pull` along the back of every adjacent stitch.
        let last = pulls.len() - 1;
        out.top_mm += pulls
            .iter()
            .enumerate()
            .map(|(i, p)| if i == 0 || i == last { *p } else { 2.0 * p })
            .sum::<f64>();
    }

    /// Length of top thread pulled to the back at hole `i` (towards each adjacent stitch).
    fn pull(&self, pts: &[Point], spans: &[f64], i: usize) -> f64 {
        let before = i.checked_sub(1).map(|k| spans[k]);
        let after = spans.get(i).copied();
        let shortest = match (before, after) {
            (Some(a), Some(b)) => a.min(b),
            (Some(a), None) | (None, Some(a)) => a,
            (None, None) => return 0.0,
        };
        let cap = shortest * self.satin_pull;
        if let (Some(a), Some(b)) = (before, after) {
            let vin = pts[i] - pts[i - 1];
            let vout = pts[i + 1] - pts[i];
            let cos = (vin.x * vout.x + vin.y * vout.y) / (a * b);
            if cos < self.reversal_cos {
                return cap;
            }
        }
        self.step_pull_mm.min(cap)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stitches(points: &[(f64, f64)]) -> Vec<StitchCmd> {
        points.iter().map(|&(x, y)| StitchCmd::stitch(Point::new(x, y))).collect()
    }

    #[test]
    fn satin_follows_the_one_third_rule() {
        let m = UsageModel::default();
        // 101 satin stitches across a 4 mm column (0.4 mm spacing on each rail).
        let pts: Vec<(f64, f64)> =
            (0..=101).map(|i| (if i % 2 == 0 { 0.0 } else { 4.0 }, i as f64 * 0.2)).collect();
        let u = m.block(&stitches(&pts));
        let l: f64 =
            pts.windows(2).map(|w| ((w[1].0 - w[0].0).powi(2) + (w[1].1 - w[0].1).powi(2)).sqrt()).sum();
        let holes = pts.len() as f64;
        // Conservation: top + bobbin = 2 L + holes × take-up + tails.
        let total = u.top_mm + u.bobbin_mm;
        let expect = 2.0 * l + holes * m.take_up_mm + m.start_top_mm + m.start_bobbin_mm;
        assert!((total - expect).abs() < 1e-6, "{total} vs {expect}");
        // Bobbin ≈ L / 3 (the end holes pull less).
        let bobbin = u.bobbin_mm - m.start_bobbin_mm;
        assert!((bobbin / l - 1.0 / 3.0).abs() < 0.01, "bobbin ratio {}", bobbin / l);
        assert_eq!(u.stitches, pts.len());
    }

    #[test]
    fn step_stitches_pull_a_fixed_loop() {
        let m = UsageModel::default();
        // A 4 mm-stitch straight line: 25 stitches = 100 mm.
        let pts: Vec<(f64, f64)> = (0..=25).map(|i| (i as f64 * 4.0, 0.0)).collect();
        let u = m.block(&stitches(&pts));
        let bobbin = u.bobbin_mm - m.start_bobbin_mm;
        // Every span loses the pull at both ends (0.3 mm each).
        assert!((bobbin - (100.0 - 25.0 * 0.6)).abs() < 1e-6, "{bobbin}");
        let top = u.top_mm - m.start_top_mm;
        assert!((top - (100.0 + 26.0 * 0.4 + 24.0 * 0.6 + 2.0 * 0.3)).abs() < 1e-6, "{top}");
    }

    #[test]
    fn jumps_trims_and_starts() {
        let m = UsageModel::default();
        let mut cmds = stitches(&[(0.0, 0.0), (2.0, 0.0)]);
        // Untrimmed jump of 10 mm: both threads span it.
        cmds.push(StitchCmd::jump(Point::new(12.0, 0.0)));
        cmds.extend(stitches(&[(12.0, 0.0), (14.0, 0.0)]));
        let a = m.block(&cmds);
        // Trimmed jump: a new thread start instead.
        let mut cmds = stitches(&[(0.0, 0.0), (2.0, 0.0)]);
        cmds.push(StitchCmd::new(2.0, 0.0, CmdKind::Trim));
        cmds.push(StitchCmd::jump(Point::new(12.0, 0.0)));
        cmds.extend(stitches(&[(12.0, 0.0), (14.0, 0.0)]));
        let b = m.block(&cmds);
        assert_eq!(a.stitches, 4);
        assert_eq!(b.stitches, 4);
        assert!((b.top_mm - a.top_mm - (m.start_top_mm - 10.0)).abs() < 1e-6);
        assert!((b.bobbin_mm - a.bobbin_mm - (m.start_bobbin_mm - 10.0)).abs() < 1e-6);
        // Nothing sewn, nothing used.
        assert_eq!(m.block(&[]), BlockUsage::default());
        let junk = [StitchCmd::new(f64::NAN, 0.0, CmdKind::Stitch), StitchCmd::jump(Point::new(1.0, 1.0))];
        assert_eq!(m.block(&junk), BlockUsage::default());
    }
}
