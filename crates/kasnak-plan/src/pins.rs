//! Function pins (SM-03, D-61): trims, stops and tie-offs pinned to points of an object's
//! stitching.
//!
//! A pin applies after the object's needle drop nearest to `FunctionPin::at` (ties go to the
//! earlier drop in sewing order). The planner splits the object's chunk there and puts a pin
//! connector between the halves, so the rest of the planner treats it like a generator trim or
//! stop — except that a pinned trim is never replaced by hidden travel:
//!
//! | pin | inside the object | at the object's last needle drop |
//! |---|---|---|
//! | `trim` | tie-off, trim (trimmer only), jump to the next drop, tie-in | as connector `Trim` |
//! | `stop` | tie-off, trim (trimmer only), `Stop`, tie-in | as connector `Stop` |
//! | `tie_off` | tie-off stitches, then sewing goes on (no trim, no tie-in) | tie-off, then the normal connection (no second tie-off) |
//!
//! Pins are resolved on the stitches as they are sewn (after a run was reversed or a redwork
//! route re-rooted), so they survive regeneration: only the pinned point is stored.

use crate::prepare::{Op, Prepared};
use kasnak_core::{FunctionPin, PinKind};

/// Split `prepared` at its pins. Returns the new stitches and the pin at the very last needle
/// drop, if any (handled by the planner as the object's connection to the next one).
pub(crate) fn apply_pins(prepared: &Prepared, pins: &[FunctionPin]) -> (Prepared, Option<PinKind>) {
    // (chunk, index, kind) of every usable pin.
    let mut at: Vec<(usize, usize, PinKind)> = Vec::new();
    for pin in pins {
        if !pin.at.is_finite() {
            continue;
        }
        let mut best: Option<(f64, usize, usize)> = None;
        for (ci, chunk) in prepared.chunks.iter().enumerate() {
            for (k, p) in chunk.iter().enumerate() {
                let d = p.dist_sq(pin.at);
                if best.is_none_or(|b| d < b.0) {
                    best = Some((d, ci, k));
                }
            }
        }
        if let Some((_, ci, k)) = best {
            at.push((ci, k, pin.kind));
        }
    }
    if at.is_empty() {
        return (prepared.clone(), None);
    }
    let last_chunk = prepared.chunks.len() - 1;
    let last_index = prepared.chunks[last_chunk].len() - 1;
    // The strongest pin at the very end becomes the object's own connection.
    let rank = |k: PinKind| match k {
        PinKind::TieOff => 0,
        PinKind::Trim => 1,
        PinKind::Stop => 2,
    };
    let mut end: Option<PinKind> = None;
    at.retain(|&(ci, k, kind)| {
        if ci == last_chunk && k == last_index {
            if end.is_none_or(|e| rank(kind) > rank(e)) {
                end = Some(kind);
            }
            false
        } else {
            true
        }
    });
    // Later positions first, so earlier indices stay valid while splitting.
    at.sort_by(|a, b| (b.0, b.1).cmp(&(a.0, a.1)).then(rank(b.2).cmp(&rank(a.2))));
    at.dedup_by(|a, b| a.0 == b.0 && a.1 == b.1);
    let op = |k: PinKind| match k {
        PinKind::Trim => Op::PinTrim,
        PinKind::Stop => Op::Stop,
        PinKind::TieOff => Op::PinTieOff,
    };
    let mut out = prepared.clone();
    for (ci, k, kind) in at {
        let chunk_len = out.chunks[ci].len();
        if k + 1 == chunk_len {
            // At the end of a chunk: the pin joins the connector to the next chunk.
            let ops = &mut out.connectors[ci];
            if !ops.contains(&op(kind)) {
                ops.insert(0, op(kind));
            }
        } else {
            let tail = out.chunks[ci].split_off(k + 1);
            out.chunks.insert(ci + 1, tail);
            out.connectors.insert(ci, vec![op(kind)]);
        }
    }
    (out, end)
}

#[cfg(test)]
mod tests {
    use super::*;
    use kasnak_core::{CmdKind, Point, StitchCmd};

    fn prep(pts: &[(f64, f64)]) -> Prepared {
        let cmds: Vec<StitchCmd> = pts.iter().map(|&(x, y)| StitchCmd::new(x, y, CmdKind::Stitch)).collect();
        Prepared::from_cmds(&cmds).unwrap()
    }

    #[test]
    fn pins_split_chunks_and_mark_the_end() {
        let p = prep(&[(0.0, 0.0), (2.0, 0.0), (4.0, 0.0), (6.0, 0.0), (8.0, 0.0)]);
        let pins = vec![
            FunctionPin { at: Point::new(2.1, 0.3), kind: PinKind::Trim },
            FunctionPin { at: Point::new(5.9, 0.0), kind: PinKind::TieOff },
            FunctionPin { at: Point::new(9.0, 0.0), kind: PinKind::Stop },
        ];
        let (out, end) = apply_pins(&p, &pins);
        assert_eq!(end, Some(PinKind::Stop));
        assert_eq!(out.chunks.len(), 3);
        assert_eq!(out.chunks[0], vec![Point::new(0.0, 0.0), Point::new(2.0, 0.0)]);
        assert_eq!(out.connectors, vec![vec![Op::PinTrim], vec![Op::PinTieOff]]);
        assert_eq!(out.chunks[2], vec![Point::new(8.0, 0.0)]);
        // No pins: unchanged.
        let (same, none) = apply_pins(&p, &[]);
        assert_eq!(same, p);
        assert_eq!(none, None);
    }
}
