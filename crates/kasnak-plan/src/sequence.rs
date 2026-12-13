//! Automatic sewing order (PLAN.md §6.10, "auto-sequence").
//!
//! 1. **Layering.** Two objects *overlap* when their stitches cover a common cell of a
//!    0.5 mm grid (stitch segments are rasterised every 0.5 mm). For every overlapping pair the object that
//!    is sewn first in the current order must stay first (whatever the colors: even a
//!    same-colored border must stay on top of its fill). This is a precedence DAG.
//! 2. **Color blocks.** Greedy over the DAG: keep sewing the current color while any object of
//!    it is available (all its predecessors sewn); when none is, switch to the color whose
//!    *closure* (objects of that color that can be sewn in a row) is largest, ties broken by the
//!    earliest original position.
//! 3. **Travel.** Inside each color block: nearest-neighbour from the previous exit, then 2-opt
//!    (segment reversal) respecting the precedence inside the block; open runs may be flipped.
//! 4. **Guard.** The proposal is only used when it is not worse than the current order
//!    (fewer color changes, or equal color changes and less travel).

use crate::planner::{is_reversible, thread_for};
use crate::prepare::Prepared;
use kasnak_core::{CmdKind, Design, ObjectId, ObjectStitches, Point, Thread};
use std::collections::{BTreeSet, HashMap};

/// Grid cell size for the overlap test (mm).
const CELL: f64 = 0.5;

/// One sequenced object.
#[derive(Debug, Clone)]
pub(crate) struct Node {
    pub(crate) color: usize,
    pub(crate) entry: Option<Point>,
    pub(crate) exit: Option<Point>,
    pub(crate) reversible: bool,
}

impl Node {
    fn start(&self, flipped: bool) -> Option<Point> {
        if flipped { self.exit } else { self.entry }
    }
    fn end(&self, flipped: bool) -> Option<Point> {
        if flipped { self.entry } else { self.exit }
    }
}

fn gap(a: Option<Point>, b: Option<Point>) -> f64 {
    match (a, b) {
        (Some(a), Some(b)) => a.dist(b),
        _ => 0.0,
    }
}

/// Grid cells covered by the needle drops and thread segments of `cmds`.
fn covered_cells(cmds: &[kasnak_core::StitchCmd]) -> Vec<u64> {
    let key = |p: Point| -> u64 {
        let cx = (p.x / CELL).floor().clamp(-1.0e9, 1.0e9) as i64 as i32 as u32 as u64;
        let cy = (p.y / CELL).floor().clamp(-1.0e9, 1.0e9) as i64 as i32 as u32 as u64;
        (cx << 32) | cy
    };
    let mut cells = Vec::new();
    let mut prev: Option<Point> = None;
    for c in cmds {
        if !(c.x.is_finite() && c.y.is_finite()) {
            continue;
        }
        match c.kind {
            CmdKind::Stitch => {
                let p = c.pos();
                if let Some(q) = prev {
                    let len = q.dist(p);
                    // Long "stitches" are not real thread (sanity limit).
                    if len <= 20.0 {
                        let n = (len / CELL).ceil() as usize;
                        for k in 1..n {
                            cells.push(key(q.lerp(p, k as f64 / n as f64)));
                        }
                    }
                }
                cells.push(key(p));
                prev = Some(p);
            }
            CmdKind::Jump | CmdKind::Trim | CmdKind::Stop | CmdKind::ColorChange | CmdKind::End => {
                prev = None
            }
        }
    }
    cells.sort_unstable();
    cells.dedup();
    cells
}

/// Precedence edges `(i, j)` with `i < j` for every overlapping pair of objects.
pub(crate) fn overlap_pairs(stitches: &[&[kasnak_core::StitchCmd]]) -> Vec<(u32, u32)> {
    let mut all: Vec<(u64, u32)> = Vec::new();
    for (i, s) in stitches.iter().enumerate() {
        all.extend(covered_cells(s).into_iter().map(|c| (c, i as u32)));
    }
    all.sort_unstable();
    let mut pairs = Vec::new();
    let mut k = 0;
    while k < all.len() {
        let mut e = k + 1;
        while e < all.len() && all[e].0 == all[k].0 {
            e += 1;
        }
        let group = &all[k..e];
        if group.len() > 1 {
            for a in 0..group.len() {
                for b in a + 1..group.len() {
                    pairs.push((group[a].1, group[b].1));
                }
            }
        }
        k = e;
    }
    pairs.sort_unstable();
    pairs.dedup();
    pairs
}

/// Total travel and color changes of an order (open runs flipped greedily, like the planner).
fn evaluate(nodes: &[Node], order: &[usize]) -> (usize, f64) {
    let mut changes = 0;
    let mut travel = 0.0;
    let mut pos: Option<Point> = None;
    let mut color: Option<usize> = None;
    for &i in order {
        let n = &nodes[i];
        if color.is_some_and(|c| c != n.color) {
            changes += 1;
        }
        color = Some(n.color);
        let flipped = n.reversible && gap(pos, n.exit) + 1e-9 < gap(pos, n.entry);
        travel += gap(pos, n.start(flipped));
        if let Some(e) = n.end(flipped) {
            pos = Some(e);
        }
    }
    (changes, travel)
}

/// 2-opt over an open path starting at `start`: reverse `seq[i..=j]` when that shortens the
/// travel and no precedence edge lies inside the segment. Reversible nodes inside a reversed
/// segment are flipped (so the segment is the exact geometric reverse).
fn two_opt(nodes: &[Node], preds: &[Vec<usize>], start: Option<Point>, seq: &mut [usize], flip: &mut [bool]) {
    let m = seq.len();
    let window = if m > 400 { 60 } else { m };
    let mut budget = 20_000usize;
    for _pass in 0..50 {
        let mut improved = false;
        let mut i = 0;
        while i < m && budget > 0 {
            // Recompute helpers for the current sequence.
            let mut at = vec![0usize; m];
            for (p, &k) in seq.iter().enumerate() {
                at[k] = p;
            }
            let last_pred: Vec<isize> =
                seq.iter().map(|&k| preds[k].iter().map(|&p| at[p] as isize).max().unwrap_or(-1)).collect();
            let st = |p: usize, f: bool| nodes[seq[p]].start(f);
            let en = |p: usize, f: bool| nodes[seq[p]].end(f);
            let nf = |p: usize| flip[p] ^ nodes[seq[p]].reversible;
            // Prefix sums of forward and reversed internal edges.
            let mut pf = vec![0.0; m];
            let mut pr = vec![0.0; m];
            for p in 0..m - 1 {
                pf[p + 1] = pf[p] + gap(en(p, flip[p]), st(p + 1, flip[p + 1]));
                pr[p + 1] = pr[p] + gap(en(p + 1, nf(p + 1)), st(p, nf(p)));
            }
            let mut applied = None;
            while i < m && applied.is_none() {
                let before = if i == 0 { start } else { en(i - 1, flip[i - 1]) };
                for j in i + 1..m.min(i + window) {
                    if last_pred[j] >= i as isize {
                        break;
                    }
                    let after = if j + 1 < m { st(j + 1, flip[j + 1]) } else { None };
                    let old = gap(before, st(i, flip[i])) + (pf[j] - pf[i]) + gap(en(j, flip[j]), after);
                    let new = gap(before, st(j, nf(j))) + (pr[j] - pr[i]) + gap(en(i, nf(i)), after);
                    if new + 1e-6 < old {
                        applied = Some(j);
                        break;
                    }
                }
                if applied.is_none() {
                    i += 1;
                }
            }
            if let Some(j) = applied {
                seq[i..=j].reverse();
                flip[i..=j].reverse();
                for p in i..=j {
                    if nodes[seq[p]].reversible {
                        flip[p] = !flip[p];
                    }
                }
                improved = true;
                budget -= 1;
            }
        }
        if !improved || budget == 0 {
            break;
        }
    }
}

/// Order the objects of one color block: nearest neighbour + 2-opt with precedence.
pub(crate) fn order_block(
    nodes: &[Node],
    block: &[usize],
    preds: &[Vec<usize>],
    start: Option<Point>,
) -> (Vec<usize>, Vec<bool>, Option<Point>) {
    let local: HashMap<usize, usize> = block.iter().enumerate().map(|(k, &i)| (i, k)).collect();
    let m = block.len();
    // In-block predecessor counts.
    let mut indeg = vec![0usize; m];
    let mut succ: Vec<Vec<usize>> = vec![Vec::new(); m];
    for (k, &i) in block.iter().enumerate() {
        for p in &preds[i] {
            if let Some(&pk) = local.get(p) {
                indeg[k] += 1;
                succ[pk].push(k);
            }
        }
    }
    // Nearest neighbour.
    let mut avail: Vec<usize> = (0..m).filter(|&k| indeg[k] == 0).collect();
    let mut seq: Vec<usize> = Vec::with_capacity(m);
    let mut flip: Vec<bool> = Vec::with_capacity(m);
    let mut pos = start;
    while !avail.is_empty() {
        let mut best = (f64::INFINITY, 0usize, false);
        for (ai, &k) in avail.iter().enumerate() {
            let n = &nodes[block[k]];
            let d = gap(pos, n.entry);
            if d < best.0 {
                best = (d, ai, false);
            }
            if n.reversible {
                let d = gap(pos, n.exit);
                if d < best.0 {
                    best = (d, ai, true);
                }
            }
        }
        let k = avail.swap_remove(best.1);
        let n = &nodes[block[k]];
        if let Some(e) = n.end(best.2) {
            pos = Some(e);
        }
        seq.push(k);
        flip.push(best.2);
        for &s in &succ[k] {
            indeg[s] -= 1;
            if indeg[s] == 0 {
                avail.push(s);
            }
        }
    }

    // 2-opt: reverse seq[i..=j] when it shortens the path and keeps the in-block precedence.
    if m >= 3 {
        let mut preds_local = vec![Vec::<usize>::new(); m];
        for (k, list) in succ.iter().enumerate() {
            for &s in list {
                preds_local[s].push(k);
            }
        }
        let local_nodes: Vec<Node> = block.iter().map(|&i| nodes[i].clone()).collect();
        two_opt(&local_nodes, &preds_local, start, &mut seq, &mut flip);
    }
    let end = seq.iter().zip(&flip).rev().find_map(|(&k, &f)| nodes[block[k]].end(f)).or(start);
    (seq.into_iter().map(|k| block[k]).collect(), flip, end)
}

/// Propose a sewing order for `nodes` (indices) under precedence `preds` / `succs`.
fn propose(nodes: &[Node], preds: &[Vec<usize>], succs: &[Vec<usize>]) -> Vec<usize> {
    let n = nodes.len();
    let mut indeg: Vec<usize> = preds.iter().map(|p| p.len()).collect();
    let mut avail: BTreeSet<usize> = (0..n).filter(|&i| indeg[i] == 0).collect();
    let mut blocks: Vec<Vec<usize>> = Vec::new();
    let mut current: Option<usize> = None;
    while !avail.is_empty() {
        let color = match current.filter(|c| avail.iter().any(|&i| nodes[i].color == *c)) {
            Some(c) => c,
            None => {
                // Candidate colors with their earliest available object.
                let mut cands: Vec<(usize, usize)> = Vec::new();
                for &i in &avail {
                    if !cands.iter().any(|(c, _)| *c == nodes[i].color) {
                        cands.push((nodes[i].color, i));
                    }
                }
                let mut best: Option<(usize, usize, usize)> = None; // (closure size, earliest, color)
                for (c, earliest) in cands {
                    let size = closure_size(nodes, succs, &indeg, &avail, c);
                    let better = match best {
                        None => true,
                        Some((bs, be, _)) => size > bs || (size == bs && earliest < be),
                    };
                    if better {
                        best = Some((size, earliest, c));
                    }
                }
                best.map(|b| b.2).unwrap_or(nodes[*avail.iter().next().unwrap_or(&0)].color)
            }
        };
        current = Some(color);
        // Take the whole closure of this color.
        let mut block = Vec::new();
        let mut queue: Vec<usize> = avail.iter().copied().filter(|&i| nodes[i].color == color).collect();
        queue.reverse();
        while let Some(i) = queue.pop() {
            if !avail.remove(&i) {
                continue;
            }
            block.push(i);
            for &s in &succs[i] {
                indeg[s] -= 1;
                if indeg[s] == 0 {
                    avail.insert(s);
                    if nodes[s].color == color {
                        queue.push(s);
                    }
                }
            }
        }
        blocks.push(block);
    }
    // Safety: anything left (cannot happen for a DAG) keeps its original order.
    let placed: usize = blocks.iter().map(|b| b.len()).sum();
    let mut order = Vec::with_capacity(n);
    let mut pos: Option<Point> = Some(Point::ZERO);
    for block in &blocks {
        let (seq, _flip, end) = order_block(nodes, block, preds, pos);
        pos = end;
        order.extend(seq);
    }
    if placed < n {
        let seen: std::collections::HashSet<usize> = order.iter().copied().collect();
        order.extend((0..n).filter(|i| !seen.contains(i)));
    }
    order
}

/// Number of objects of `color` that could be sewn in a row from the current state.
fn closure_size(
    nodes: &[Node],
    succs: &[Vec<usize>],
    indeg: &[usize],
    avail: &BTreeSet<usize>,
    color: usize,
) -> usize {
    let mut dec: HashMap<usize, usize> = HashMap::new();
    let mut queue: Vec<usize> = avail.iter().copied().filter(|&i| nodes[i].color == color).collect();
    let mut count = 0;
    while let Some(i) = queue.pop() {
        count += 1;
        for &s in &succs[i] {
            let d = dec.entry(s).or_insert(0);
            *d += 1;
            if *d == indeg[s] && nodes[s].color == color {
                queue.push(s);
            }
        }
    }
    count
}

/// Colour grouping at planning (defaults 6, `DesignSettings::groups_colors`): the sewing order
/// of `objects` with same-thread colour blocks joined where layering allows, as indices into
/// `objects`, or `None` when that saves no colour change (the listed order is then kept as is).
///
/// A greedy list schedule: the next object is the first listed one that is free in the thread
/// already on the machine, else the first listed one that is free. An object is free when every
/// object listed before it that it overlaps (shared 0.5 mm cells, as auto-sequence) and every
/// earlier object of its own thread is sewn. Objects with an explicit connector or function
/// pins, and the object after an explicit connector, stay in their place with everything on
/// either side; designs with branch units keep their order.
pub(crate) fn group_colors(design: &Design, objects: &[&ObjectStitches]) -> Option<Vec<usize>> {
    if !design.settings.groups_colors() || !design.branches.is_empty() || objects.len() < 3 {
        return None;
    }
    let by_id: HashMap<ObjectId, &kasnak_core::Object> = design.objects.iter().map(|o| (o.id, o)).collect();
    let object = |i: usize| by_id.get(&objects[i].object).copied();
    // Thread of each object with a needle drop (the planner skips the others).
    let threads: Vec<Option<Thread>> = (0..objects.len())
        .map(|i| Prepared::from_cmds(&objects[i].stitches).map(|_| thread_for(design, object(i))))
        .collect();
    let blocks = |order: &mut dyn Iterator<Item = usize>| {
        let mut last: Option<&Thread> = None;
        let mut count = 0;
        for i in order {
            if let Some(t) = &threads[i] {
                if last != Some(t) {
                    count += 1;
                }
                last = Some(t);
            }
        }
        count
    };
    let listed = blocks(&mut (0..objects.len()));
    let mut distinct: Vec<&Thread> = Vec::new();
    for t in threads.iter().flatten() {
        if !distinct.contains(&t) {
            distinct.push(t);
        }
    }
    if listed <= distinct.len() {
        return None; // every thread is sewn in one block already
    }
    let explicit = |i: usize| {
        object(i).is_some_and(|o| o.connector != kasnak_core::Connector::Auto || !o.pins.is_empty())
    };
    let pinned: Vec<bool> = (0..objects.len()).map(|i| explicit(i) || (i > 0 && explicit(i - 1))).collect();

    let cmds: Vec<&[kasnak_core::StitchCmd]> = objects.iter().map(|s| s.stitches.as_slice()).collect();
    let mut preds: Vec<usize> = vec![0; objects.len()];
    let mut succs: Vec<Vec<usize>> = vec![Vec::new(); objects.len()];
    let mut link = |a: usize, b: usize| {
        preds[b] += 1;
        succs[a].push(b);
    };
    for (a, b) in overlap_pairs(&cmds) {
        link(a as usize, b as usize);
    }
    let mut last_of: Vec<(&Thread, usize)> = Vec::new();
    for (i, t) in threads.iter().enumerate() {
        let Some(t) = t else { continue };
        match last_of.iter_mut().find(|(c, _)| *c == t) {
            Some(e) => {
                link(e.1, i);
                e.1 = i;
            }
            None => last_of.push((t, i)),
        }
    }

    let mut order = Vec::with_capacity(objects.len());
    let mut current: Option<&Thread> = None;
    let mut start = 0;
    while start < objects.len() {
        // A pinned object is a barrier: schedule the stretch before it, then the object itself.
        let end = (start..objects.len()).find(|&i| pinned[i]).unwrap_or(objects.len());
        let mut left: Vec<usize> = (start..end).collect();
        while !left.is_empty() {
            let free = |i: usize| preds[i] == 0;
            // The first one left is always free: every edge points down the list.
            let k = left
                .iter()
                .position(|&i| free(i) && threads[i].is_some() && threads[i].as_ref() == current)
                .unwrap_or(0);
            let i = left.remove(k);
            for &s in &succs[i] {
                preds[s] = preds[s].saturating_sub(1);
            }
            if let Some(t) = &threads[i] {
                current = Some(t);
            }
            order.push(i);
        }
        if end < objects.len() {
            for &s in &succs[end] {
                preds[s] = preds[s].saturating_sub(1);
            }
            if let Some(t) = &threads[end] {
                current = Some(t);
            }
            order.push(end);
        }
        start = end + 1;
    }
    (blocks(&mut order.iter().copied()) < listed).then_some(order)
}

pub(crate) fn auto_sequence_impl(design: &Design, objects: &[&ObjectStitches]) -> Vec<ObjectId> {
    let all: Vec<ObjectId> = design.objects.iter().map(|o| o.id).collect();
    let by_id: HashMap<ObjectId, &ObjectStitches> = objects.iter().map(|s| (s.object, *s)).collect();

    // Participants: visible objects with generated stitches, in current order. Everything
    // else keeps its slot.
    let mut slots: Vec<usize> = Vec::new();
    let mut parts: Vec<(&kasnak_core::Object, &ObjectStitches)> = Vec::new();
    for (i, o) in design.objects.iter().enumerate() {
        if !o.visible {
            continue;
        }
        if let Some(s) = by_id.get(&o.id) {
            slots.push(i);
            parts.push((o, s));
        }
    }
    if parts.len() < 2 {
        return all;
    }

    let mut colors: Vec<Thread> = Vec::new();
    let nodes: Vec<Node> = parts
        .iter()
        .map(|(o, s)| {
            let t = thread_for(design, Some(o));
            let color = match colors.iter().position(|c| *c == t) {
                Some(c) => c,
                None => {
                    colors.push(t);
                    colors.len() - 1
                }
            };
            match Prepared::from_cmds(&s.stitches) {
                Some(p) => Node {
                    color,
                    entry: Some(p.entry()),
                    exit: Some(p.exit()),
                    reversible: is_reversible(Some(o), &p),
                },
                None => Node { color, entry: None, exit: None, reversible: false },
            }
        })
        .collect();

    let cmds: Vec<&[kasnak_core::StitchCmd]> = parts.iter().map(|(_, s)| s.stitches.as_slice()).collect();
    let n = nodes.len();
    let mut preds: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut succs: Vec<Vec<usize>> = vec![Vec::new(); n];
    for (a, b) in overlap_pairs(&cmds) {
        preds[b as usize].push(a as usize);
        succs[a as usize].push(b as usize);
    }

    let original: Vec<usize> = (0..n).collect();
    let proposal = propose(&nodes, &preds, &succs);
    let (oc, ot) = evaluate(&nodes, &original);
    let (pc, pt) = evaluate(&nodes, &proposal);
    let chosen = if pc < oc || (pc == oc && pt + 1e-6 < ot) { proposal } else { original };

    let mut out = all;
    for (slot, &k) in slots.iter().zip(&chosen) {
        out[*slot] = parts[k].0.id;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overlap_detects_shared_cells_only() {
        let a = vec![
            kasnak_core::StitchCmd::stitch(Point::new(0.0, 0.0)),
            kasnak_core::StitchCmd::stitch(Point::new(10.0, 0.0)),
        ];
        let b = vec![
            kasnak_core::StitchCmd::stitch(Point::new(5.0, -5.0)),
            kasnak_core::StitchCmd::stitch(Point::new(5.0, 5.0)),
        ];
        let c = vec![
            kasnak_core::StitchCmd::stitch(Point::new(0.0, 3.0)),
            kasnak_core::StitchCmd::stitch(Point::new(10.0, 3.0)),
        ];
        let pairs = overlap_pairs(&[&a, &b, &c]);
        assert_eq!(pairs, vec![(0, 1), (1, 2)]);
    }
}
