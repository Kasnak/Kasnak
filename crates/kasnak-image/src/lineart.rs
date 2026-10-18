//! Line art: dark thin strokes (cartoon / anime outlines) separated *before* color reduction.
//!
//! Detection is a black top-hat on lightness: `closing(L) − L`, with a square structuring
//! element a little wider than the widest line. Thin dark strokes are filled by the closing
//! and stand out; flat areas and **large dark areas** (a black shirt) are left alone because
//! the closing cannot fill them. Candidates must also be dark in absolute terms. Connected
//! candidates are kept as line art only when they are elongated (length ≥ 3 × width) and
//! long enough; dark dots (pupils) stay in the image as small regions.
//!
//! The line pixels (plus a one-pixel anti-aliasing halo) are then **in-painted** with the
//! nearest surrounding color (multi-source breadth-first propagation, so each side of a line
//! keeps its own color up to the line's centre). The regions under the lines become complete
//! instead of fragmenting, and the lines are emitted separately and sewn last.

use crate::color::Lab;
use crate::distance::edt;
use crate::prepare::Working;
use std::collections::VecDeque;

/// Darkest point of a line-art stroke: at most this light (L*) ...
const CORE_MAX_L: f32 = 35.0;
/// ... and at most this colorful (Lab chroma).
const CORE_MAX_CHROMA: f32 = 25.0;

/// Line-art detection parameters (working pixels).
pub(crate) struct LineArtParams {
    /// Widest stroke treated as line art.
    pub max_width_px: f64,
    /// Minimum darkness against the surroundings (ΔL*).
    pub contrast: f32,
    /// Lines must be at least this dark (L*).
    pub max_l: f32,
    /// Thick parts of strokes smaller than this (px²) stay line art.
    pub blob_min_px: f64,
    /// Shortest stroke kept (centre-line length).
    pub min_len_px: f64,
}

/// The detected line-art layer.
pub(crate) struct LineArtLayer {
    /// Line pixels of the working image.
    pub mask: Vec<bool>,
    /// Line color index per pixel (`u8::MAX` = not a line pixel).
    pub labels: Vec<u8>,
    /// Line colors.
    pub colors: Vec<Lab>,
    /// Estimated total centre-line length (px).
    pub length_px: f64,
}

/// Sliding-window maximum (or minimum with `max = false`) of radius `r` along a sequence.
fn sliding(v: &[f32], r: usize, max: bool, out: &mut [f32]) {
    let n = v.len();
    let better = |a: f32, b: f32| if max { a >= b } else { a <= b };
    let mut dq: VecDeque<usize> = VecDeque::new();
    // Window for output i is [i - r, i + r].
    let mut next = 0;
    for i in 0..n {
        let hi = (i + r).min(n - 1);
        while next <= hi {
            while let Some(&b) = dq.back() {
                if better(v[next], v[b]) {
                    dq.pop_back();
                } else {
                    break;
                }
            }
            dq.push_back(next);
            next += 1;
        }
        while let Some(&f) = dq.front() {
            if f + r < i {
                dq.pop_front();
            } else {
                break;
            }
        }
        out[i] = v[*dq.front().unwrap_or(&i)];
    }
}

/// Separable square max / min filter.
fn filter2d(v: &[f32], w: usize, h: usize, r: usize, max: bool) -> Vec<f32> {
    let mut tmp = vec![0f32; w * h];
    let mut row_out = vec![0f32; w];
    for y in 0..h {
        sliding(&v[y * w..(y + 1) * w], r, max, &mut row_out);
        tmp[y * w..(y + 1) * w].copy_from_slice(&row_out);
    }
    let mut out = vec![0f32; w * h];
    let mut col = vec![0f32; h];
    let mut col_out = vec![0f32; h];
    for x in 0..w {
        for y in 0..h {
            col[y] = tmp[y * w + x];
        }
        sliding(&col, r, max, &mut col_out);
        for y in 0..h {
            out[y * w + x] = col_out[y];
        }
    }
    out
}

/// Detect the line-art layer. `None` when there is no line art.
pub(crate) fn detect(work: &Working, p: &LineArtParams) -> Option<LineArtLayer> {
    let (w, h) = (work.w, work.h);
    let n = w * h;
    if n == 0 {
        return None;
    }
    // Lightness; transparent and background pixels count as white so silhouette outlines are
    // detected against the outside.
    let l: Vec<f32> = (0..n).map(|i| if work.fg[i] { work.lab[i].l } else { 100.0 }).collect();
    let r = ((p.max_width_px * 0.5).ceil() as usize + 1).max(1);
    let closing = filter2d(&filter2d(&l, w, h, r, true), w, h, r, false);
    let raw: Vec<bool> =
        (0..n).map(|i| work.fg[i] && l[i] <= p.max_l && closing[i] - l[i] >= p.contrast).collect();
    // Line art is near-black: the stroke core (darkest candidate pixel around) must be dark and
    // nearly neutral. Dark *colored* strokes (shading folds on a red coat) stay in the image as
    // regions of their color.
    let cand: Vec<bool> = (0..n)
        .map(|i| {
            if !raw[i] {
                return false;
            }
            let (x, y) = (i % w, i / w);
            let mut core = work.lab[i];
            for yy in y.saturating_sub(1)..=(y + 1).min(h - 1) {
                for xx in x.saturating_sub(1)..=(x + 1).min(w - 1) {
                    let j = yy * w + xx;
                    if raw[j] && work.lab[j].l < core.l {
                        core = work.lab[j];
                    }
                }
            }
            core.l <= CORE_MAX_L && core.chroma() <= CORE_MAX_CHROMA
        })
        .collect();
    // Components (8-connected) with width / length estimates from the distance transform.
    let outside: Vec<bool> = cand.iter().map(|&c| !c).collect();
    let dt = edt(&outside, w, h);
    let mut seen = vec![false; n];
    let mut mask = vec![false; n];
    let (mut area_px, mut length_px) = (0usize, 0f64);
    let mut comp = Vec::new();
    let mut stamp = vec![0u32; n];
    let mut stamp_id = 0u32;
    for start in 0..n {
        if !cand[start] || seen[start] {
            continue;
        }
        comp.clear();
        comp.push(start);
        seen[start] = true;
        let mut k = 0;
        while k < comp.len() {
            let i = comp[k];
            k += 1;
            let (x, y) = ((i % w) as isize, (i / w) as isize);
            for dy in -1..=1 {
                for dx in -1..=1 {
                    let (nx, ny) = (x + dx, y + dy);
                    if nx < 0 || ny < 0 || nx >= w as isize || ny >= h as isize {
                        continue;
                    }
                    let j = ny as usize * w + nx as usize;
                    if cand[j] && !seen[j] {
                        seen[j] = true;
                        comp.push(j);
                    }
                }
            }
        }
        // Ridge (local maximum) distances give the stroke width.
        let mut ridge: Vec<f32> = comp
            .iter()
            .filter(|&&i| {
                let (x, y) = (i % w, i / w);
                let d = dt[i];
                (y.saturating_sub(1)..=(y + 1).min(h - 1)).all(|yy| {
                    (x.saturating_sub(1)..=(x + 1).min(w - 1))
                        .all(|xx| !cand[yy * w + xx] || dt[yy * w + xx] <= d)
                })
            })
            .map(|&i| dt[i])
            .collect();
        ridge.sort_by(f32::total_cmp);
        let med = ridge.get(ridge.len() / 2).copied().unwrap_or(1.0) as f64;
        let width = (2.0 * med - 1.0).max(1.0);
        let length = comp.len() as f64 / width;
        if width > p.max_width_px + 1.0 || length < (3.0 * width).max(p.min_len_px) {
            continue;
        }
        // Blobs attached to the strokes (a pupil on an iris ring, a dark shadow wedge on an
        // outline) are clearly thicker than the stroke: they stay in the image as regions.
        // Small thickenings (junctions, line ends) stay line art.
        stamp_id += 1;
        for &i in &comp {
            stamp[i] = stamp_id;
        }
        let thr = (1.8 * med).max(med + 2.0) as f32;
        let mut blob: Vec<usize> = Vec::new();
        for &p in comp.iter().filter(|&&p| dt[p] >= thr) {
            let rad = dt[p].floor() as isize;
            let (px, py) = ((p % w) as isize, (p / w) as isize);
            for yy in (py - rad).max(0)..=(py + rad).min(h as isize - 1) {
                for xx in (px - rad).max(0)..=(px + rad).min(w as isize - 1) {
                    let q = yy as usize * w + xx as usize;
                    if stamp[q] == stamp_id && ((xx - px).pow(2) + (yy - py).pow(2)) as f32 <= dt[p] * dt[p] {
                        stamp[q] = stamp_id + 1; // blob
                        blob.push(q);
                    }
                }
            }
        }
        // Keep only substantial blobs (connected groups of at least `blob_min_px`).
        let mut keep_blob = std::collections::HashSet::new();
        for &b in &blob {
            if stamp[b] != stamp_id + 1 || keep_blob.contains(&b) {
                continue;
            }
            let mut group = vec![b];
            let mut seen_g = std::collections::HashSet::from([b]);
            let mut k = 0;
            while k < group.len() {
                let i = group[k];
                k += 1;
                let (x, y) = (i % w, i / w);
                for (nx, ny) in [(x.wrapping_sub(1), y), (x + 1, y), (x, y.wrapping_sub(1)), (x, y + 1)] {
                    if nx < w && ny < h {
                        let j = ny * w + nx;
                        if stamp[j] == stamp_id + 1 && seen_g.insert(j) {
                            group.push(j);
                        }
                    }
                }
            }
            if group.len() as f64 >= p.blob_min_px {
                keep_blob.extend(group);
            } else {
                for i in group {
                    stamp[i] = stamp_id;
                }
            }
        }
        stamp_id += 1;
        for &i in comp.iter().filter(|i| !keep_blob.contains(*i)) {
            mask[i] = true;
        }
        area_px += comp.len().saturating_sub(keep_blob.len());
        length_px += length;
    }
    if area_px == 0 {
        return None;
    }
    // Line colors. Anti-aliasing lightens thin strokes, so every line pixel takes the color of
    // the darkest line pixel next to it (the stroke core); core colors are clustered (k ≤ 3,
    // similar colors merged), so black outlines and colored shading strokes keep their own
    // threads without splitting one outline into "black" and "dark gray".
    let core: Vec<Lab> = (0..n)
        .map(|i| {
            if !mask[i] {
                return work.lab[i];
            }
            let (x, y) = (i % w, i / w);
            let mut best = work.lab[i];
            for yy in y.saturating_sub(1)..=(y + 1).min(h - 1) {
                for xx in x.saturating_sub(1)..=(x + 1).min(w - 1) {
                    let j = yy * w + xx;
                    if mask[j] && work.lab[j].l < best.l {
                        best = work.lab[j];
                    }
                }
            }
            best
        })
        .collect();
    let samples: Vec<(Lab, f64)> = (0..n).filter(|&i| mask[i]).map(|i| (core[i], 1.0)).collect();
    let colors = crate::quantize::cluster(&samples, 3, 15.0);
    let labels: Vec<u8> = (0..n)
        .map(|i| if mask[i] { crate::quantize::nearest(&colors, core[i]) as u8 } else { u8::MAX })
        .collect();
    Some(LineArtLayer { mask, labels, colors, length_px })
}

/// Remove the lines plus an anti-aliasing halo of `halo` pixels (about one source pixel)
/// from the working image: every such pixel takes the color, opacity and foreground flag of
/// the nearest pixel outside (multi-source breadth-first propagation).
pub(crate) fn inpaint(work: &mut Working, mask: &[bool], halo: usize) {
    let (w, h) = (work.w, work.h);
    let n = w * h;
    let mut target = vec![false; n];
    for i in (0..n).filter(|&i| mask[i]) {
        let (x, y) = (i % w, i / w);
        for yy in y.saturating_sub(halo)..=(y + halo).min(h - 1) {
            for xx in x.saturating_sub(halo)..=(x + halo).min(w - 1) {
                let j = yy * w + xx;
                if mask[j] || work.opaque[j] {
                    target[j] = true;
                }
            }
        }
    }
    let mut queued = vec![false; n];
    let mut q: VecDeque<usize> = VecDeque::new();
    let nbrs = |i: usize| {
        let (x, y) = (i % w, i / w);
        let mut v = [usize::MAX; 4];
        if y > 0 {
            v[0] = i - w;
        }
        if x > 0 {
            v[1] = i - 1;
        }
        if x + 1 < w {
            v[2] = i + 1;
        }
        if y + 1 < h {
            v[3] = i + w;
        }
        v
    };
    for i in (0..n).filter(|&i| target[i]) {
        if nbrs(i).iter().any(|&j| j != usize::MAX && !target[j]) {
            queued[i] = true;
            q.push_back(i);
        }
    }
    while let Some(i) = q.pop_front() {
        // Copy from the first filled neighbour.
        if let Some(&src) = nbrs(i).iter().find(|&&j| j != usize::MAX && !target[j]) {
            work.lab[i] = work.lab[src];
            work.opaque[i] = work.opaque[src];
            work.fg[i] = work.fg[src];
        }
        target[i] = false;
        for j in nbrs(i) {
            if j != usize::MAX && target[j] && !queued[j] {
                queued[j] = true;
                q.push_back(j);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn work_from(w: usize, h: usize, f: impl Fn(usize, usize) -> Lab) -> Working {
        let lab: Vec<Lab> = (0..w * h).map(|i| f(i % w, i / w)).collect();
        Working { w, h, lab, opaque: vec![true; w * h], fg: vec![true; w * h], bg: None, upscale: 1.0 }
    }

    #[test]
    fn sliding_max_and_min() {
        let v = [1.0, 5.0, 2.0, 0.0, 3.0];
        let mut out = [0.0; 5];
        sliding(&v, 1, true, &mut out);
        assert_eq!(out, [5.0, 5.0, 5.0, 3.0, 3.0]);
        sliding(&v, 1, false, &mut out);
        assert_eq!(out, [1.0, 1.0, 0.0, 0.0, 0.0]);
    }

    #[test]
    fn thin_dark_lines_are_line_art_but_dark_blobs_are_not() {
        let skin = Lab::new(85.0, 10.0, 20.0);
        let black = Lab::new(5.0, 0.0, 0.0);
        // A 3-px black line across skin, and a big 40x40 black blob.
        let mut work = work_from(200, 100, |x, y| {
            if (48..51).contains(&y) && (10..120).contains(&x)
                || (130..170).contains(&x) && (30..70).contains(&y)
            {
                black
            } else {
                skin
            }
        });
        let p = LineArtParams {
            max_width_px: 8.0,
            contrast: 25.0,
            max_l: 50.0,
            blob_min_px: 6.0,
            min_len_px: 10.0,
        };
        let layer = detect(&work, &p).expect("line art");
        assert!(layer.mask[49 * 200 + 60], "line pixel");
        assert!(!layer.mask[50 * 200 + 150], "blob is not line art");
        assert!((layer.length_px - 110.0).abs() < 15.0, "{}", layer.length_px);
        inpaint(&mut work, &layer.mask, 1);
        assert!(work.lab[49 * 200 + 60].dist(skin) < 1e-3, "line in-painted with skin");
        assert!(work.lab[50 * 200 + 150].dist(black) < 1e-3, "blob untouched");
    }
}
