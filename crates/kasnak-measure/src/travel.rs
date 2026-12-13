//! Where visible travel comes from: each run of visible travel (design-aware rule) with the
//! objects it leaves and reaches and the step that laid it.

use crate::stream::Stream;
use crate::{CutObjects, TravelRun, TravelStage};
use kasnak_core::{CmdKind, Design, ObjectId, ObjectStitches, Point, Shape, StitchKind};
use std::collections::HashMap;

/// A needle drop of the stream is an object's own needle point when it lies this close (mm;
/// machine files round positions).
const MATCH_MM: f64 = 0.03;

/// The objects' own needle points, for looking up which object a needle drop belongs to.
struct Owners<'a> {
    objects: &'a [&'a ObjectStitches],
    index: HashMap<(i64, i64), Vec<(usize, usize)>>,
}

fn key(p: Point) -> (i64, i64) {
    ((p.x / MATCH_MM).floor() as i64, (p.y / MATCH_MM).floor() as i64)
}

impl<'a> Owners<'a> {
    fn new(objects: &'a [&'a ObjectStitches]) -> Owners<'a> {
        let mut index: HashMap<(i64, i64), Vec<(usize, usize)>> = HashMap::new();
        for (o, os) in objects.iter().enumerate() {
            for (i, c) in os.stitches.iter().enumerate() {
                if c.kind == CmdKind::Stitch && c.pos().is_finite() {
                    index.entry(key(c.pos())).or_default().push((o, i));
                }
            }
        }
        Owners { objects, index }
    }

    /// `(object, command index)` of the own needle points at `p`.
    fn at(&self, p: Point) -> impl Iterator<Item = (usize, usize)> + '_ {
        let (x, y) = key(p);
        (x - 1..=x + 1)
            .flat_map(move |x| (y - 1..=y + 1).map(move |y| (x, y)))
            .filter_map(|k| self.index.get(&k))
            .flatten()
            .copied()
            .filter(move |&(o, i)| self.objects[o].stitches[i].pos().dist(p) <= MATCH_MM)
    }

    /// The object whose own stitch (two consecutive needle points, either way) `a → b` is.
    fn own_stitch(&self, a: Point, b: Point) -> Option<usize> {
        self.at(a).find_map(|(o, i)| {
            let cmds = &self.objects[o].stitches;
            let next =
                |j: usize| cmds.get(j).filter(|c| c.kind == CmdKind::Stitch && c.pos().dist(b) <= MATCH_MM);
            (next(i + 1).is_some() || i.checked_sub(1).and_then(next).is_some()).then_some(o)
        })
    }
}

/// A line-art object: a run or satin along an open path (what image-to-design chains).
fn is_line(design: &Design, id: ObjectId) -> bool {
    design.object(id).is_some_and(|o| match (&o.stitch, &o.shape) {
        (StitchKind::Run(_), _) => true,
        (StitchKind::Satin(s), Shape::Path { path }) => s.centre_line || !path.is_closed(),
        _ => false,
    })
}

/// Own object (index into `objects`) of every sewn stitch, by its first needle drop.
fn own_stitches(s: &Stream, objects: &[&ObjectStitches]) -> Vec<Option<usize>> {
    let owners = Owners::new(objects);
    let mut own_seg: Vec<Option<usize>> = vec![None; s.drops.len()];
    for a in s.segs() {
        own_seg[a] = owners.own_stitch(s.drops[a].p, s.drops[a + 1].p);
    }
    own_seg
}

/// The objects sewn before and after every cut inside a colour block.
pub(crate) fn cut_objects(s: &Stream, objects: &[&ObjectStitches]) -> Vec<CutObjects> {
    let own_seg = own_stitches(s, objects);
    let id = |o: usize| objects[o].object;
    s.cuts
        .iter()
        .filter_map(|c| {
            let (b, a) = (c.before?, c.after?);
            let from = (0..=b).rev().find_map(|i| own_seg[i].or(i.checked_sub(1).and_then(|j| own_seg[j])));
            let to = (a..s.drops.len()).find_map(|i| own_seg[i]);
            Some(CutObjects { at: c.cmd, from_object: from.map(id), to_object: to.map(id) })
        })
        .collect()
}

pub(crate) fn runs(
    s: &Stream,
    segs: &[usize],
    design: &Design,
    objects: &[&ObjectStitches],
) -> Vec<TravelRun> {
    let p = |i: usize| s.drops[i].p;
    let n = s.drops.len();
    // Own object of every sewn stitch (by its first needle drop), and of every needle drop.
    let own_seg = own_stitches(s, objects);
    let own_drop = |i: usize| -> Option<usize> {
        own_seg[i]
            .or(i.checked_sub(1).and_then(|j| own_seg[j].filter(|_| s.drops[j].chain == s.drops[i].chain)))
    };
    let id = |o: usize| objects[o].object;
    let mut out: Vec<TravelRun> = Vec::new();
    let mut k = 0;
    while k < segs.len() {
        // A run: consecutive visible stitches of one chain.
        let first = segs[k];
        let mut last = first;
        let mut length = p(first).dist(p(first + 1));
        while k + 1 < segs.len() && segs[k + 1] == last + 1 {
            k += 1;
            last = segs[k];
            length += p(last).dist(p(last + 1));
        }
        k += 1;
        let own = own_seg[first].filter(|&o| (first..=last).all(|a| own_seg[a] == Some(o)));
        let (stage, from, to, connection) = match own {
            Some(o) => {
                let fill = design.object(id(o)).is_some_and(|ob| matches!(ob.stitch, StitchKind::Fill(_)));
                let stage = if fill { TravelStage::FillRouter } else { TravelStage::ObjectStitches };
                (stage, Some(id(o)), Some(id(o)), None)
            }
            None => {
                // The whole planner-made connection around the run: back to the last own needle
                // drop and on to the next one.
                let mut a = first;
                while a > 0 && own_seg[a].is_none() && s.drops[a - 1].chain == s.drops[a].chain {
                    a -= 1;
                }
                let mut b = last + 1;
                while b + 1 < n && own_seg[b].is_none() && s.drops[b + 1].chain == s.drops[b].chain {
                    b += 1;
                }
                let before = (0..=a).rev().find_map(own_drop);
                let after = (b..n).find_map(own_drop);
                let len: f64 = (a..b).map(|i| p(i).dist(p(i + 1))).sum();
                let stage = match (before, after) {
                    (Some(x), Some(y)) if x == y => TravelStage::InsideObject,
                    (Some(x), Some(y)) if is_line(design, id(x)) && is_line(design, id(y)) => {
                        TravelStage::LineChain
                    }
                    (Some(_), Some(_)) => TravelStage::Connector,
                    _ => TravelStage::Unknown,
                };
                (stage, before.map(id), after.map(id), Some((len, p(a).dist(p(b)))))
            }
        };
        out.push(TravelRun {
            first_drop: first,
            last_drop: last + 1,
            start: p(first),
            end: p(last + 1),
            length_mm: length,
            from_object: from,
            to_object: to,
            stage,
            connection_mm: connection.map(|c| c.0),
            connection_gap_mm: connection.map(|c| c.1),
        });
    }
    out
}
