//! Normalised per-object stitch data used by the planner and the sequencer.
//!
//! Generators deliver a flat command list. For planning we split it into **chunks** (maximal
//! runs of consecutive needle drops) separated by **connectors** (the jumps / trims / stops in
//! between). This makes reversal, lock placement and connection decisions simple and robust.

use kasnak_core::{CmdKind, Point, StitchCmd};

/// Positions closer than this are treated as identical (mm). Machine formats store 0.1 mm
/// units, so anything below 0.01 mm is "zero length".
pub(crate) const EPS: f64 = 0.01;

/// A non-move operation inside a connector.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Op {
    Trim,
    Stop,
    /// A trim pinned by the user (SM-03): like `Trim`, but never replaced by hidden travel.
    PinTrim,
    /// Tie-off stitches pinned by the user (SM-03); sewing goes on without a trim.
    PinTieOff,
}

/// One object's stitches, normalised.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Prepared {
    /// Needle positions; every chunk is non-empty. The first point of each chunk is a needle
    /// drop reached by a jump (or by the planner's connection for chunk 0).
    pub chunks: Vec<Vec<Point>>,
    /// `connectors[i]` sits between `chunks[i]` and `chunks[i + 1]`: the trims / stops to
    /// perform before jumping to the next chunk (empty = plain jump).
    pub connectors: Vec<Vec<Op>>,
    /// Stops before the first needle drop.
    pub leading_stops: usize,
    /// Stops after the last needle drop.
    pub trailing_stops: usize,
}

impl Prepared {
    /// Normalise a generator command list. Returns `None` when it contains no needle drop.
    ///
    /// - Non-finite positions, `ColorChange` and `End` are dropped (the planner owns those).
    /// - Leading jumps / trims and trailing jumps / trims are dropped (the planner connects).
    /// - Jumps to the current position are ignored.
    pub fn from_cmds(cmds: &[StitchCmd]) -> Option<Prepared> {
        let mut chunks: Vec<Vec<Point>> = Vec::new();
        let mut connectors: Vec<Vec<Op>> = Vec::new();
        let mut pending: Vec<Op> = Vec::new();
        let mut pending_jump = false;
        let mut leading_stops = 0usize;
        for c in cmds {
            if !(c.x.is_finite() && c.y.is_finite()) {
                continue;
            }
            match c.kind {
                CmdKind::Stitch => {
                    let p = c.pos();
                    match chunks.last_mut() {
                        Some(chunk) if pending.is_empty() && !pending_jump => {
                            // Drop zero-length stitches inside a chunk.
                            if chunk.last().is_none_or(|q| q.dist(p) >= EPS) {
                                chunk.push(p);
                            }
                        }
                        Some(_) => {
                            connectors.push(std::mem::take(&mut pending));
                            pending_jump = false;
                            chunks.push(vec![p]);
                        }
                        None => {
                            pending.clear();
                            pending_jump = false;
                            chunks.push(vec![p]);
                        }
                    }
                }
                CmdKind::Jump => {
                    if let Some(chunk) = chunks.last() {
                        let at = chunk.last().copied().unwrap_or(Point::ZERO);
                        if at.dist(c.pos()) >= EPS {
                            pending_jump = true;
                        }
                    }
                }
                CmdKind::Trim => {
                    if !chunks.is_empty() {
                        pending.push(Op::Trim);
                    }
                }
                CmdKind::Stop => {
                    if chunks.is_empty() {
                        leading_stops += 1;
                    } else {
                        pending.push(Op::Stop);
                    }
                }
                CmdKind::ColorChange | CmdKind::End => {}
            }
        }
        if chunks.is_empty() {
            return None;
        }
        let trailing_stops = pending.iter().filter(|o| **o == Op::Stop).count();
        Some(Prepared { chunks, connectors, leading_stops, trailing_stops })
    }

    /// First needle position.
    pub fn entry(&self) -> Point {
        self.chunks[0][0]
    }

    /// Last needle position.
    pub fn exit(&self) -> Point {
        let last = &self.chunks[self.chunks.len() - 1];
        last[last.len() - 1]
    }

    /// True if the object contains a machine stop.
    pub fn has_stop(&self) -> bool {
        self.leading_stops > 0
            || self.trailing_stops > 0
            || self.connectors.iter().any(|c| c.contains(&Op::Stop))
    }

    /// A single chunk of needle points (planner-made runs: basting, marks).
    pub fn from_points(points: Vec<kasnak_core::Point>) -> Option<Prepared> {
        let mut pts: Vec<Point> = Vec::with_capacity(points.len());
        for p in points.into_iter().filter(|p| p.is_finite()) {
            if pts.last().is_none_or(|q: &Point| q.dist(p) >= EPS) {
                pts.push(p);
            }
        }
        (!pts.is_empty()).then(|| Prepared {
            chunks: vec![pts],
            connectors: Vec::new(),
            leading_stops: 0,
            trailing_stops: 0,
        })
    }

    /// Number of needle drops.
    #[cfg(test)]
    pub fn stitch_count(&self) -> usize {
        self.chunks.iter().map(|c| c.len()).sum()
    }

    /// The same stitches sewn in the opposite direction (same needle holes, same thread
    /// segments). Only meaningful for objects without stops.
    pub fn reversed(&self) -> Prepared {
        let chunks = self
            .chunks
            .iter()
            .rev()
            .map(|c| {
                let mut c = c.clone();
                c.reverse();
                c
            })
            .collect();
        let connectors = self.connectors.iter().rev().cloned().collect();
        Prepared {
            chunks,
            connectors,
            leading_stops: self.trailing_stops,
            trailing_stops: self.leading_stops,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(x: f64, y: f64) -> StitchCmd {
        StitchCmd::new(x, y, CmdKind::Stitch)
    }

    #[test]
    fn splits_into_chunks_and_drops_junk() {
        let cmds = vec![
            StitchCmd::new(0.0, 0.0, CmdKind::Jump),
            StitchCmd::new(0.0, 0.0, CmdKind::Trim),
            s(0.0, 0.0),
            s(1.0, 0.0),
            s(1.0, 0.0), // zero length
            StitchCmd::new(f64::NAN, 0.0, CmdKind::Stitch),
            StitchCmd::new(1.0, 0.0, CmdKind::Trim),
            StitchCmd::new(5.0, 0.0, CmdKind::Jump),
            s(5.0, 0.0),
            s(6.0, 0.0),
            StitchCmd::new(6.0, 0.0, CmdKind::ColorChange),
            StitchCmd::new(6.0, 0.0, CmdKind::Trim),
        ];
        let p = Prepared::from_cmds(&cmds).unwrap();
        assert_eq!(p.chunks.len(), 2);
        assert_eq!(p.chunks[0].len(), 2);
        assert_eq!(p.connectors, vec![vec![Op::Trim]]);
        assert_eq!(p.stitch_count(), 4);
        assert_eq!(p.entry(), Point::new(0.0, 0.0));
        assert_eq!(p.exit(), Point::new(6.0, 0.0));
        let r = p.reversed();
        assert_eq!(r.entry(), Point::new(6.0, 0.0));
        assert_eq!(r.exit(), Point::new(0.0, 0.0));
        assert_eq!(r.connectors, vec![vec![Op::Trim]]);
    }

    #[test]
    fn empty_and_stop_handling() {
        assert!(Prepared::from_cmds(&[]).is_none());
        assert!(Prepared::from_cmds(&[StitchCmd::new(1.0, 1.0, CmdKind::Jump)]).is_none());
        let cmds = vec![s(0.0, 0.0), s(2.0, 0.0), StitchCmd::new(2.0, 0.0, CmdKind::Stop), s(2.0, 1.0)];
        let p = Prepared::from_cmds(&cmds).unwrap();
        assert!(p.has_stop());
        assert_eq!(p.connectors, vec![vec![Op::Stop]]);
    }
}
