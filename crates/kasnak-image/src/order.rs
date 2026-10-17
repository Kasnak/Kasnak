//! Sewing order: layering constraints between overlapping objects plus a greedy topological
//! sort that keeps the current thread as long as the constraints allow (fewer color changes).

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
}

/// Order `items` respecting `before` constraints (`(a, b)`: `a` must be sewn before `b`).
/// Constraints must be acyclic (callers derive them from a total key order).
pub(crate) fn sequence(items: &[Item], before: &[(usize, usize)]) -> Vec<usize> {
    let n = items.len();
    let mut indeg = vec![0usize; n];
    let mut succ: Vec<Vec<usize>> = vec![Vec::new(); n];
    for &(a, b) in before {
        if a < n && b < n && a != b {
            succ[a].push(b);
            indeg[b] += 1;
        }
    }
    let mut available: Vec<usize> = (0..n).filter(|&i| indeg[i] == 0).collect();
    let mut done = vec![false; n];
    let mut out = Vec::with_capacity(n);
    let mut current: Option<u16> = None;
    let mut last: Option<(f64, f64)> = None;
    let key_new = |i: usize| (items[i].rank, items[i].depth, -items[i].area);
    while out.len() < n {
        if available.is_empty() {
            // Cycle (should not happen): release the remaining item with the best key.
            let Some(i) = (0..n).filter(|&i| !done[i]).min_by(|&a, &b| {
                key_new(a).partial_cmp(&key_new(b)).unwrap_or(std::cmp::Ordering::Equal).then(a.cmp(&b))
            }) else {
                break;
            };
            available.push(i);
            indeg[i] = 0;
        }
        let same: Vec<usize> =
            available.iter().copied().filter(|&i| Some(items[i].color) == current).collect();
        let pick = if !same.is_empty() {
            let min_rank = same.iter().map(|&i| items[i].rank).min().unwrap_or(0);
            let dist = |i: usize| match last {
                Some((x, y)) => (items[i].centroid.0 - x).hypot(items[i].centroid.1 - y),
                None => 0.0,
            };
            same.iter()
                .copied()
                .filter(|&i| items[i].rank == min_rank)
                .min_by(|&a, &b| dist(a).total_cmp(&dist(b)).then(a.cmp(&b)))
                .unwrap_or(same[0])
        } else {
            available
                .iter()
                .copied()
                .min_by(|&a, &b| {
                    key_new(a).partial_cmp(&key_new(b)).unwrap_or(std::cmp::Ordering::Equal).then(a.cmp(&b))
                })
                .unwrap_or(available[0])
        };
        available.retain(|&i| i != pick);
        done[pick] = true;
        out.push(pick);
        current = Some(items[pick].color);
        last = Some(items[pick].centroid);
        for &s in &succ[pick] {
            indeg[s] -= 1;
            if indeg[s] == 0 && !done[s] {
                available.push(s);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(color: u16, rank: u8, area: f64) -> Item {
        Item { color, rank, area, depth: 0.0, centroid: (0.0, 0.0) }
    }

    #[test]
    fn respects_constraints_and_groups_colors() {
        // 0: big red fill, 1: blue fill on top of 0, 2: red detail (free), 3: blue satin.
        let items = vec![item(0, 0, 1000.0), item(1, 0, 100.0), item(0, 0, 50.0), item(1, 1, 30.0)];
        let order = sequence(&items, &[(0, 1), (1, 3)]);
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
        assert_eq!(sequence(&[white, red, line_art, red2], &[]), vec![1, 3, 0, 2]);
    }

    #[test]
    fn larger_first_when_free() {
        let items = vec![item(0, 0, 10.0), item(1, 0, 500.0)];
        assert_eq!(sequence(&items, &[]), vec![1, 0]);
    }
}
