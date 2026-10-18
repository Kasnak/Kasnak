//! Sewing order: layering constraints between overlapping objects, sewn in color blocks
//! (a color is split only when an overlap constraint forces another color in between).

/// Depth of colors sewn last (line art and contour threads, and regions of those colors).
pub(crate) const LATE_DEPTH: f64 = 1e15;

/// One object to be ordered.
#[derive(Debug, Clone)]
pub(crate) struct Item {
    /// Thread color index.
    pub color: u16,
    /// Layer rank: 0 fill, 1 satin, 2 run line, 3 outline.
    pub rank: u8,
    /// Area in pixels (larger first).
    pub area: f64,
    /// Depth when switching threads (smaller = further back = earlier), e.g. minus the hull
    /// area of all fills of the color: background colors first, details last.
    pub depth: f64,
    /// Centroid (pixels), for nearest-neighbour choice within one color.
    pub centroid: (f64, f64),
    /// Bounding box `(x0, y0, x1, y1)` (pixels): the gap between boxes estimates the jump.
    pub bbox: (f64, f64, f64, f64),
}

/// Order `items` respecting `before` constraints (`(a, b)`: `a` must be sewn before `b`).
///
/// Colors are sewn as blocks: the color order is chosen greedily to violate as few
/// cross-color constraints as possible (ties: smaller depth, i.e. background colors, then
/// larger area). Each color block takes every item of that color whose predecessors are done
/// (lowest rank first, then nearest neighbour); items still blocked by a later color are sewn
/// in a later pass. A color is therefore split only when the overlap constraints require it.
///
/// `prefer` are soft constraints (a small detail on top of the large region around it): they
/// steer the color order (after the hard constraints, weighted by the detail's area) and
/// never split a color.
pub(crate) fn sequence(items: &[Item], before: &[(usize, usize)], prefer: &[(usize, usize)]) -> Vec<usize> {
    let n = items.len();
    let mut indeg = vec![0usize; n];
    let mut succ: Vec<Vec<usize>> = vec![Vec::new(); n];
    for &(a, b) in before {
        if a < n && b < n && a != b {
            succ[a].push(b);
            indeg[b] += 1;
        }
    }
    // Colors and their keys.
    let mut colors: Vec<u16> = Vec::new();
    for it in items {
        if !colors.contains(&it.color) {
            colors.push(it.color);
        }
    }
    let nc = colors.len();
    let cidx = |c: u16| colors.iter().position(|&x| x == c).unwrap_or(0);
    let mut depth = vec![f64::INFINITY; nc];
    let mut area = vec![0.0; nc];
    for it in items {
        let k = cidx(it.color);
        depth[k] = depth[k].min(it.depth);
        area[k] += it.area;
    }
    let mut wgt = vec![vec![0usize; nc]; nc];
    for &(a, b) in before {
        if a < n && b < n && items[a].color != items[b].color {
            wgt[cidx(items[a].color)][cidx(items[b].color)] += 1;
        }
    }
    // Soft constraints weigh with the area of the detail they protect.
    let mut soft = vec![vec![0f64; nc]; nc];
    for &(a, b) in prefer {
        if a < n && b < n && items[a].color != items[b].color {
            soft[cidx(items[a].color)][cidx(items[b].color)] += items[b].area;
        }
    }
    let mut remaining: Vec<usize> = (0..nc).collect();
    let mut corder = Vec::with_capacity(nc);
    while !remaining.is_empty() {
        let key = |x: usize| {
            let violations: usize = remaining.iter().filter(|&&z| z != x).map(|&z| wgt[z][x]).sum();
            let soft_violations: f64 = remaining.iter().filter(|&&z| z != x).map(|&z| soft[z][x]).sum();
            (violations, depth[x] >= 0.5 * LATE_DEPTH, soft_violations, depth[x], -area[x], x)
        };
        let best = remaining
            .iter()
            .copied()
            .min_by(|&a, &b| key(a).partial_cmp(&key(b)).unwrap_or(std::cmp::Ordering::Equal))
            .unwrap_or(remaining[0]);
        corder.push(best);
        remaining.retain(|&x| x != best);
    }
    // Improve the greedy order by moving single colors while that lowers the cost
    // (hard violations, late colors not last, soft violations): the greedy choice cannot see
    // that sewing a color later would satisfy a detail further down.
    let late = |x: usize| depth[x] >= 0.5 * LATE_DEPTH;
    let cost = |ord: &[usize]| -> (usize, usize, f64) {
        let (mut hard, mut late_early, mut soft_cost) = (0, 0, 0.0);
        for (i, &x) in ord.iter().enumerate() {
            for &z in &ord[i + 1..] {
                hard += wgt[z][x];
                soft_cost += soft[z][x];
                late_early += usize::from(late(x) && !late(z));
            }
        }
        (hard, late_early, soft_cost)
    };
    let mut best_cost = cost(&corder);
    for _ in 0..4 * nc {
        let mut improved = false;
        for from in 0..nc {
            for to in 0..nc {
                if from == to {
                    continue;
                }
                let mut cand = corder.clone();
                let c = cand.remove(from);
                cand.insert(to, c);
                let cc = cost(&cand);
                if cc.partial_cmp(&best_cost) == Some(std::cmp::Ordering::Less) {
                    corder = cand;
                    best_cost = cc;
                    improved = true;
                }
            }
        }
        if !improved {
            break;
        }
    }
    let mut done = vec![false; n];
    let mut out = Vec::with_capacity(n);
    let mut last: Option<usize> = None;
    // Jump estimate: the gap between the bounding boxes (a jump under the machine's trim
    // threshold costs no trim), centroid distance as tie-break.
    let dist = |i: usize, last: Option<usize>| match last {
        Some(j) => {
            let (a, b) = (items[i].bbox, items[j].bbox);
            let gx = (a.0 - b.2).max(b.0 - a.2).max(0.0);
            let gy = (a.1 - b.3).max(b.1 - a.3).max(0.0);
            let (ca, cb) = (items[i].centroid, items[j].centroid);
            gx.hypot(gy) + 0.1 * (ca.0 - cb.0).hypot(ca.1 - cb.1)
        }
        None => 0.0,
    };
    while out.len() < n {
        let progress = out.len();
        for &c in &corder {
            loop {
                let pick = (0..n).filter(|&i| !done[i] && indeg[i] == 0 && cidx(items[i].color) == c).min_by(
                    |&a, &b| {
                        items[a]
                            .rank
                            .cmp(&items[b].rank)
                            .then(dist(a, last).total_cmp(&dist(b, last)))
                            .then(a.cmp(&b))
                    },
                );
                let Some(i) = pick else { break };
                done[i] = true;
                out.push(i);
                last = Some(i);
                for &s in &succ[i] {
                    indeg[s] -= 1;
                }
            }
        }
        if out.len() == progress {
            // Cycle (should not happen): release the remaining item with the lowest rank.
            if let Some(i) = (0..n).filter(|&i| !done[i]).min_by_key(|&i| (items[i].rank, i)) {
                indeg[i] = 0;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(color: u16, rank: u8, area: f64) -> Item {
        Item { color, rank, area, depth: 0.0, centroid: (0.0, 0.0), bbox: (0.0, 0.0, 0.0, 0.0) }
    }

    #[test]
    fn respects_constraints_and_groups_colors() {
        // 0: big red fill, 1: blue fill on top of 0, 2: red detail (free), 3: blue satin.
        let items = vec![item(0, 0, 1000.0), item(1, 0, 100.0), item(0, 0, 50.0), item(1, 1, 30.0)];
        let order = sequence(&items, &[(0, 1), (1, 3)], &[]);
        assert_eq!(order, vec![0, 2, 1, 3]);
    }

    #[test]
    fn deeper_color_first_even_when_smaller() {
        // Red pieces of a background circle (large hull) before a bigger white subject.
        let mut red = item(0, 0, 100.0);
        red.depth = -5000.0;
        let mut red2 = item(0, 0, 80.0);
        red2.depth = -5000.0;
        let mut white = item(1, 0, 900.0);
        white.depth = -3000.0;
        let line_art = item(2, 2, 50.0);
        assert_eq!(sequence(&[white, red, line_art, red2], &[], &[]), vec![1, 3, 0, 2]);
    }

    #[test]
    fn soft_constraints_steer_the_color_order_without_splitting_colors() {
        // 0: skin (big), 1: eye white (small, on skin), 2: iris (on white), 3: hair (big),
        // 4: hair shading (same color as the iris, on hair).
        let items = vec![
            item(0, 0, 5000.0),
            item(1, 0, 300.0),
            item(2, 0, 80.0),
            item(3, 0, 4000.0),
            item(2, 0, 400.0),
        ];
        let order = sequence(&items, &[], &[(0, 1), (1, 2), (3, 4)]);
        let pos = |i: usize| order.iter().position(|&x| x == i).unwrap();
        assert!(pos(0) < pos(1) && pos(1) < pos(2) && pos(3) < pos(4), "{order:?}");
        // The two gold items stay one block.
        assert_eq!((pos(2) as isize - pos(4) as isize).abs(), 1, "{order:?}");
        // Conflicting soft constraints (white on gold and gold on white): still one block each.
        let order = sequence(&items[..3], &[], &[(1, 2), (2, 1)]);
        assert_eq!(order.len(), 3);
    }

    #[test]
    fn larger_first_when_free() {
        let items = vec![item(0, 0, 10.0), item(1, 0, 500.0)];
        assert_eq!(sequence(&items, &[], &[]), vec![1, 0]);
    }
}
