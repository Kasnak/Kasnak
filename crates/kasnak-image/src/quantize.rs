//! Color reduction: k-means in CIELAB with k-means++ seeding (fixed seed → deterministic),
//! merging of near-identical clusters (CIEDE2000) and anti-aliasing-aware assignment.
//!
//! Anti-aliased (mixed) pixels — pixels whose color lies between the colors of two opposite
//! neighbours — are excluded from training and afterwards take the label of the closest
//! *nearby* pure color (or the background), so blended edge pixels never form colors of
//! their own.

use crate::color::{Lab, ciede2000};
use crate::prepare::Working;
use std::collections::HashMap;

/// Label of background pixels.
pub(crate) const BG: u16 = u16::MAX;

/// Seed of the k-means++ initialisation ("KASNAK").
const SEED: u64 = 0x4B41_534E_414B;

/// Result of color reduction.
pub(crate) struct Quantized {
    /// Cluster index per pixel, or [`BG`].
    pub labels: Vec<u16>,
    /// Cluster colors.
    pub centers: Vec<Lab>,
}

/// Parameters for [`quantize`].
pub(crate) struct QuantParams {
    /// Maximum number of clusters.
    pub k: usize,
    /// Merge clusters closer than this (ΔE00).
    pub merge_de00: f64,
    /// Clusters with fewer pixels are dropped (their pixels go to the nearest other cluster).
    pub min_cluster_px: usize,
}

/// Tiny deterministic PRNG (SplitMix64).
pub(crate) struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Rng(seed)
    }
    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    pub fn next_f64(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// Detect anti-aliased (mixed) pixels: the color lies on the segment between two opposite
/// neighbours (distance 1 or 2 source pixels) that differ clearly from each other.
pub(crate) fn mixed_mask(work: &Working) -> Vec<bool> {
    let (w, h) = (work.w as isize, work.h as isize);
    let mut mixed = vec![false; work.w * work.h];
    let lab = &work.lab;
    let usable = |x: isize, y: isize| x >= 0 && y >= 0 && x < w && y < h && work.opaque[(y * w + x) as usize];
    // Anti-aliasing bands are one or two *source* pixels wide.
    let s1 = (work.upscale.round() as isize).max(1);
    let s2 = ((2.0 * work.upscale).round() as isize).max(2);
    for y in 0..h {
        for x in 0..w {
            let i = (y * w + x) as usize;
            if !work.fg[i] {
                continue;
            }
            let c = lab[i];
            // Quick reject: flat neighbourhood.
            let mut flat = true;
            for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                let (nx, ny) = (x + dx * s1, y + dy * s1);
                if usable(nx, ny) && lab[(ny * w + nx) as usize].dist2(c) > 9.0 {
                    flat = false;
                    break;
                }
            }
            if flat {
                continue;
            }
            'dirs: for (dx, dy) in [(1, 0), (0, 1), (1, 1), (1, -1)] {
                for s in [s1, s2] {
                    let (qx, qy, rx, ry) = (x - s * dx, y - s * dy, x + s * dx, y + s * dy);
                    if !usable(qx, qy) || !usable(rx, ry) {
                        continue;
                    }
                    let a = lab[(qy * w + qx) as usize];
                    let b = lab[(ry * w + rx) as usize];
                    let ab = (b.l - a.l, b.a - a.a, b.b - a.b);
                    let len2 = ab.0 * ab.0 + ab.1 * ab.1 + ab.2 * ab.2;
                    if len2 < 100.0 {
                        continue;
                    }
                    let t = ((c.l - a.l) * ab.0 + (c.a - a.a) * ab.1 + (c.b - a.b) * ab.2) / len2;
                    if !(0.02..=0.98).contains(&t) {
                        continue;
                    }
                    let proj = Lab::new(a.l + ab.0 * t, a.a + ab.1 * t, a.b + ab.2 * t);
                    let tol = (0.15 * len2.sqrt()).max(3.0);
                    if c.dist2(proj) <= tol * tol {
                        mixed[i] = true;
                        break 'dirs;
                    }
                }
            }
        }
    }
    mixed
}

/// Weighted color samples: pixels binned in Lab (2 ΔE cells), each bin = mean color + count.
fn histogram(work: &Working, use_px: impl Fn(usize) -> bool) -> Vec<(Lab, f64)> {
    let mut bins: HashMap<u32, (f64, f64, f64, f64)> = HashMap::new();
    for (i, c) in work.lab.iter().enumerate() {
        if !use_px(i) {
            continue;
        }
        let kl = ((c.l.clamp(0.0, 100.0)) / 2.0) as u32;
        let ka = ((c.a.clamp(-128.0, 127.0) + 128.0) / 2.0) as u32;
        let kb = ((c.b.clamp(-128.0, 127.0) + 128.0) / 2.0) as u32;
        let e = bins.entry((kl << 16) | (ka << 8) | kb).or_insert((0.0, 0.0, 0.0, 0.0));
        e.0 += c.l as f64;
        e.1 += c.a as f64;
        e.2 += c.b as f64;
        e.3 += 1.0;
    }
    let mut v: Vec<(u32, (f64, f64, f64, f64))> = bins.into_iter().collect();
    v.sort_unstable_by_key(|(k, _)| *k);
    v.into_iter()
        .map(|(_, (l, a, b, n))| (Lab::new((l / n) as f32, (a / n) as f32, (b / n) as f32), n))
        .collect()
}

#[inline]
pub(crate) fn nearest(centers: &[Lab], c: Lab) -> usize {
    let mut best = 0;
    let mut bd = f32::INFINITY;
    for (j, m) in centers.iter().enumerate() {
        let d = m.dist2(c);
        if d < bd {
            bd = d;
            best = j;
        }
    }
    best
}

/// k-means++ seeding (first center = heaviest sample).
fn seed_centers(samples: &[(Lab, f64)], k: usize, rng: &mut Rng) -> Vec<Lab> {
    let mut centers = Vec::with_capacity(k);
    let Some(first) = samples.iter().enumerate().max_by(|a, b| a.1.1.total_cmp(&b.1.1).then(b.0.cmp(&a.0)))
    else {
        return centers;
    };
    centers.push(first.1.0);
    let mut d2: Vec<f64> = samples.iter().map(|(c, _)| c.dist2(first.1.0) as f64).collect();
    while centers.len() < k {
        let total: f64 = samples.iter().zip(&d2).map(|((_, w), d)| w * d).sum();
        if total <= 1e-6 {
            break;
        }
        let target = rng.next_f64() * total;
        let mut acc = 0.0;
        let mut pick = samples.len() - 1;
        for (i, ((_, w), d)) in samples.iter().zip(&d2).enumerate() {
            acc += w * d;
            if acc >= target && w * d > 0.0 {
                pick = i;
                break;
            }
        }
        let c = samples[pick].0;
        centers.push(c);
        for (i, (s, _)) in samples.iter().enumerate() {
            d2[i] = d2[i].min(s.dist2(c) as f64);
        }
    }
    centers
}

/// Lloyd iterations; returns the weight of each (non-empty) cluster. Empty clusters are removed.
fn lloyd(samples: &[(Lab, f64)], centers: &mut Vec<Lab>, iters: usize) -> Vec<f64> {
    let mut assign = vec![usize::MAX; samples.len()];
    let mut weights = vec![0.0; centers.len()];
    for _ in 0..iters {
        let mut changed = false;
        let mut sums = vec![(0f64, 0f64, 0f64, 0f64); centers.len()];
        for (i, (c, w)) in samples.iter().enumerate() {
            let j = nearest(centers, *c);
            if assign[i] != j {
                changed = true;
                assign[i] = j;
            }
            let s = &mut sums[j];
            s.0 += c.l as f64 * w;
            s.1 += c.a as f64 * w;
            s.2 += c.b as f64 * w;
            s.3 += w;
        }
        for (m, s) in centers.iter_mut().zip(&sums) {
            if s.3 > 0.0 {
                *m = Lab::new((s.0 / s.3) as f32, (s.1 / s.3) as f32, (s.2 / s.3) as f32);
            }
        }
        weights = sums.iter().map(|s| s.3).collect();
        if !changed {
            break;
        }
    }
    let keep: Vec<bool> = weights.iter().map(|&w| w > 0.0).collect();
    let mut i = 0;
    centers.retain(|_| {
        i += 1;
        keep[i - 1]
    });
    weights.retain(|&w| w > 0.0);
    weights
}

/// Merge the closest pair of clusters while their CIEDE2000 distance is below `thr`.
fn merge_close(centers: &mut Vec<Lab>, weights: &mut Vec<f64>, thr: f64) -> bool {
    let mut merged = false;
    loop {
        let mut best: Option<(usize, usize, f64)> = None;
        for i in 0..centers.len() {
            for j in i + 1..centers.len() {
                let d = ciede2000(centers[i], centers[j]);
                if d < thr && best.is_none_or(|b| d < b.2) {
                    best = Some((i, j, d));
                }
            }
        }
        let Some((i, j, _)) = best else { break };
        let (wi, wj) = (weights[i], weights[j]);
        let t = (wj / (wi + wj).max(1e-12)) as f32;
        let (a, b) = (centers[i], centers[j]);
        centers[i] = Lab::new(a.l + (b.l - a.l) * t, a.a + (b.a - a.a) * t, a.b + (b.b - a.b) * t);
        weights[i] = wi + wj;
        centers.remove(j);
        weights.remove(j);
        merged = true;
    }
    merged
}

/// Find cluster colors for the training samples.
pub(crate) fn cluster(samples: &[(Lab, f64)], k: usize, merge_de00: f64) -> Vec<Lab> {
    let mut rng = Rng::new(SEED);
    let mut centers = seed_centers(samples, k.max(1), &mut rng);
    let mut weights = lloyd(samples, &mut centers, 40);
    for _ in 0..4 {
        if !merge_close(&mut centers, &mut weights, merge_de00) {
            break;
        }
        weights = lloyd(samples, &mut centers, 10);
    }
    centers
}

/// Reduce the working image to at most `params.k` colors and label every pixel.
pub(crate) fn quantize(work: &Working, params: &QuantParams) -> Quantized {
    let n = work.w * work.h;
    let mixed = mixed_mask(work);
    let fg_count = work.fg.iter().filter(|&&f| f).count();
    let pure_count = (0..n).filter(|&i| work.fg[i] && !mixed[i]).count();
    // Train on pure pixels; fall back to all foreground pixels for very busy images.
    let samples = if pure_count * 20 >= fg_count {
        histogram(work, |i| work.fg[i] && !mixed[i])
    } else {
        histogram(work, |i| work.fg[i])
    };
    let mut centers = cluster(&samples, params.k, params.merge_de00);
    if centers.is_empty() {
        return Quantized { labels: vec![BG; n], centers };
    }

    // Assign pure pixels.
    let mut labels = vec![BG; n];
    for i in 0..n {
        if work.fg[i] && !mixed[i] {
            labels[i] = nearest(&centers, work.lab[i]) as u16;
        }
    }
    // Drop clusters too small to form a region; their pixels go to the nearest remaining one.
    loop {
        if centers.len() <= 1 {
            break;
        }
        let mut counts = vec![0usize; centers.len()];
        for &l in &labels {
            if l != BG {
                counts[l as usize] += 1;
            }
        }
        let Some((victim, _)) = counts
            .iter()
            .enumerate()
            .filter(|(_, c)| **c < params.min_cluster_px)
            .min_by_key(|(i, c)| (**c, *i))
        else {
            break;
        };
        centers.remove(victim);
        for (l, c) in labels.iter_mut().zip(&work.lab) {
            if *l == BG {
                continue;
            }
            if *l as usize == victim {
                *l = nearest(&centers, *c) as u16;
            } else if *l as usize > victim {
                *l -= 1;
            }
        }
    }

    // Mixed pixels: closest color among nearby pure pixels (background included).
    let (w, h) = (work.w as isize, work.h as isize);
    // Window of ±2 source pixels, sampled sparsely when the image was enlarged.
    let radius = ((2.0 * work.upscale).round() as isize).max(2);
    let stride = ((work.upscale / 2.0).round() as usize).max(1);
    let bg_lab = work.bg.map(|b| b.lab);
    let mut out = labels.clone();
    for y in 0..h {
        for x in 0..w {
            let i = (y * w + x) as usize;
            if !(work.fg[i] && mixed[i]) {
                continue;
            }
            let c = work.lab[i];
            let mut best: Option<(f32, u16)> = None;
            for yy in ((y - radius).max(0)..=(y + radius).min(h - 1)).step_by(stride) {
                for xx in ((x - radius).max(0)..=(x + radius).min(w - 1)).step_by(stride) {
                    let j = (yy * w + xx) as usize;
                    if mixed[j] || !work.opaque[j] {
                        continue;
                    }
                    let (cand, col) = if work.fg[j] {
                        let l = labels[j];
                        if l == BG {
                            continue;
                        }
                        (l, centers[l as usize])
                    } else if let Some(bl) = bg_lab {
                        (BG, bl)
                    } else {
                        continue;
                    };
                    let d = c.dist2(col);
                    if best.is_none_or(|b| d < b.0 || (d == b.0 && cand < b.1)) {
                        best = Some((d, cand));
                    }
                }
            }
            out[i] = match best {
                Some((_, l)) => l,
                None => nearest(&centers, c) as u16,
            };
        }
    }
    Quantized { labels: out, centers }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rng_is_deterministic() {
        let mut a = Rng::new(7);
        let mut b = Rng::new(7);
        for _ in 0..10 {
            assert_eq!(a.next_u64(), b.next_u64());
        }
        let f = Rng::new(1).next_f64();
        assert!((0.0..1.0).contains(&f));
    }

    #[test]
    fn kmeans_finds_two_colors_and_merges_near_duplicates() {
        let red = Lab::new(53.0, 80.0, 67.0);
        let blue = Lab::new(32.0, 79.0, -108.0);
        let mut samples = vec![];
        for i in 0..20 {
            let d = i as f32 * 0.2;
            samples.push((Lab::new(red.l + d, red.a, red.b), 10.0));
            samples.push((Lab::new(blue.l - d, blue.a, blue.b), 10.0));
        }
        let c = cluster(&samples, 6, 8.0);
        assert_eq!(c.len(), 2, "{c:?}");
        let c2 = cluster(&samples, 6, 8.0);
        assert_eq!(c, c2);
    }

    #[test]
    fn kmeans_stops_with_fewer_distinct_colors() {
        let samples = vec![(Lab::new(50.0, 0.0, 0.0), 5.0)];
        assert_eq!(cluster(&samples, 4, 8.0).len(), 1);
        assert!(cluster(&[], 4, 8.0).is_empty());
    }
}
