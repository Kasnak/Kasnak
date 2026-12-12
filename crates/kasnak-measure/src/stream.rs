//! Reading the command stream: needle drops, chains, connectors, cuts, locks and time.

use crate::LONG_STITCH_MM;
use kasnak_core::{CmdKind, Point, StitchPattern};

/// Locks are looked for among this many needle drops next to a connector.
const LOCK_WINDOW: usize = 6;
/// A lock window stops at a stitch longer than this (mm).
const LOCK_MAX_STEP_MM: f64 = 2.5;
/// Two needle drops of a lock window this close (mm) are the same hole: a lock.
const LOCK_REVISIT_MM: f64 = 0.15;

/// One needle drop. `chain` numbers runs of consecutive drops without a move, cut, colour
/// change or long stitch between them.
pub(crate) struct Drop {
    pub p: Point,
    pub chain: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ConnKind {
    Cut,
    Locked,
    Uncut,
}

/// A connector inside a colour block, from drop `from` to drop `to`.
pub(crate) struct Conn {
    pub to: usize,
    pub len: f64,
    pub long_stitch: bool,
    pub tie_off: bool,
    pub tie_in: bool,
    pub kind: ConnKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BlockEnd {
    Colour,
    End,
}

/// A thread cut (consecutive cut commands merged).
pub(crate) struct Cut {
    /// Command index of the (first) cut command.
    pub cmd: usize,
    pub at: Point,
    /// Last needle drop of the block before the cut.
    pub before: Option<usize>,
    /// Next needle drop in the same block (`None`: the block ends).
    pub after: Option<usize>,
    pub block_end: BlockEnd,
}

#[derive(Default)]
pub(crate) struct Stream {
    pub drops: Vec<Drop>,
    pub conns: Vec<Conn>,
    pub cuts: Vec<Cut>,
    pub colour_changes: usize,
    pub stops: usize,
    pub jumps: usize,
    pub long_stitches: usize,
    pub time_s: f64,
}

impl Stream {
    /// First drop index `a` of every sewn stitch `a → a + 1`.
    pub fn segs(&self) -> impl Iterator<Item = usize> + '_ {
        (0..self.drops.len().saturating_sub(1)).filter(|&a| self.drops[a].chain == self.drops[a + 1].chain)
    }

    pub fn cut_locked(&self, c: &Cut) -> bool {
        c.before.is_some_and(|b| has_lock(&self.drops, b, false))
            && c.after.is_none_or(|a| has_lock(&self.drops, a, true))
    }
}

pub(crate) fn parse(pattern: &StitchPattern) -> Stream {
    let mut s = Stream::default();
    let mut pos = Point::ZERO;
    // Last needle drop of the current colour block.
    let mut last: Option<usize> = None;
    let mut jumped = false;
    let mut open_cut: Option<usize> = None;
    let mut chain = 0usize;
    for (ci, c) in pattern.commands.iter().enumerate() {
        let p = c.pos();
        if c.is_move() && !p.is_finite() {
            continue;
        }
        match c.kind {
            CmdKind::End => break,
            CmdKind::Stitch => {
                let idx = s.drops.len();
                let mut new_chain = last.is_none() || jumped || open_cut.is_some();
                if let Some(l) = last {
                    let d = s.drops[l].p.dist(p);
                    if open_cut.is_some() || jumped {
                        s.conns.push(Conn::new(idx, d, false, open_cut.is_some()));
                    } else if d > LONG_STITCH_MM {
                        new_chain = true;
                        s.long_stitches += 1;
                        s.conns.push(Conn::new(idx, d, true, false));
                    }
                }
                if new_chain && idx > 0 {
                    chain += 1;
                }
                if let Some(k) = open_cut.take() {
                    s.cuts[k].after = Some(idx);
                }
                s.drops.push(Drop { p, chain });
                last = Some(idx);
                jumped = false;
                s.time_s += 60.0 / 650.0;
                pos = p;
            }
            CmdKind::Jump => {
                s.time_s += 0.2 + pos.dist(p) / 80.0;
                s.jumps += 1;
                jumped = true;
                pos = p;
            }
            CmdKind::Trim => {
                s.time_s += 6.0;
                if open_cut.is_none() {
                    s.cuts.push(Cut {
                        cmd: ci,
                        at: pos,
                        before: last,
                        after: None,
                        block_end: BlockEnd::End,
                    });
                    open_cut = Some(s.cuts.len() - 1);
                }
            }
            CmdKind::ColorChange | CmdKind::Stop => {
                if c.kind == CmdKind::ColorChange {
                    s.colour_changes += 1;
                    s.time_s += 45.0;
                } else {
                    s.stops += 1;
                    s.time_s += 30.0;
                }
                if let Some(k) = open_cut.take() {
                    s.cuts[k].block_end = BlockEnd::Colour;
                }
                last = None;
                jumped = false;
            }
        }
    }
    for i in 0..s.conns.len() {
        let to = s.conns[i].to;
        let tie_off = has_lock(&s.drops, to - 1, false);
        let tie_in = has_lock(&s.drops, to, true);
        let k = &mut s.conns[i];
        k.tie_off = tie_off;
        k.tie_in = tie_in;
        if k.kind != ConnKind::Cut {
            k.kind = if tie_off && tie_in { ConnKind::Locked } else { ConnKind::Uncut };
        }
    }
    s
}

impl Conn {
    fn new(to: usize, len: f64, long_stitch: bool, cut: bool) -> Conn {
        let kind = if cut { ConnKind::Cut } else { ConnKind::Uncut };
        Conn { to, len, long_stitch, tie_off: false, tie_in: false, kind }
    }
}

/// Is there a lock next to drop `start`: among up to [`LOCK_WINDOW`] drops of its chain,
/// walking away from the connector (`forward` = into the chain after it) while stitches stay
/// within [`LOCK_MAX_STEP_MM`], two drops in the same hole?
pub(crate) fn has_lock(drops: &[Drop], start: usize, forward: bool) -> bool {
    let chain = drops[start].chain;
    let mut pts = vec![drops[start].p];
    let mut i = start;
    while pts.len() < LOCK_WINDOW {
        let next = if forward {
            i + 1
        } else {
            match i.checked_sub(1) {
                Some(n) => n,
                None => break,
            }
        };
        if next >= drops.len()
            || drops[next].chain != chain
            || drops[next].p.dist(drops[i].p) > LOCK_MAX_STEP_MM
        {
            break;
        }
        pts.push(drops[next].p);
        i = next;
    }
    pts.iter().enumerate().any(|(i, a)| pts[i + 1..].iter().any(|b| a.dist(*b) <= LOCK_REVISIT_MM))
}
