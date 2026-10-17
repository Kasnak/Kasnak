//! Click-to-digitize: select the connected region of similar color around a pixel.
//!
//! The selection is a 4-connected flood fill over pixels within a ΔE76 tolerance of the
//! seed color (mean of the opaque 3×3 neighbourhood of the clicked pixel). Anti-aliased edge
//! pixels are then added when their color is a blend that lies closer to the seed than to
//! the color just outside, so the selected shape keeps its true (half-coverage) outline.

use crate::color::{Lab, rgb_to_lab};
use crate::raster::{Decoded, PxRect};
use kasnak_core::{Error, Result};

/// A selected region at source resolution.
pub(crate) struct Selection {
    /// Selected pixels (full image, row-major).
    pub mask: Vec<bool>,
    /// Bounding box of the selection.
    pub bbox: PxRect,
    /// Mean color of the selected pixels.
    pub color: Lab,
}

#[inline]
fn lab_at(img: &Decoded, i: usize) -> Option<Lab> {
    let p = &img.rgba[i * 4..i * 4 + 4];
    (p[3] >= 128).then(|| rgb_to_lab(p[0] as f32, p[1] as f32, p[2] as f32))
}

/// Flood-select around `seed` (pixel coordinates) with ΔE76 `tolerance`.
pub(crate) fn select(img: &Decoded, seed: (usize, usize), tolerance: f32) -> Result<Selection> {
    let (w, h) = (img.width, img.height);
    if seed.0 >= w || seed.1 >= h {
        return Err(Error::Invalid(format!("pixel ({}, {}) is outside the {w}×{h} image", seed.0, seed.1)));
    }
    let si = seed.1 * w + seed.0;
    let Some(c0) = lab_at(img, si) else {
        return Err(Error::Invalid("the clicked pixel is transparent".into()));
    };
    // Seed color: mean of the opaque 3×3 neighbourhood that is close to the clicked pixel
    // (robust against noise, not against edges).
    let (mut l, mut a, mut b, mut k) = (0f64, 0f64, 0f64, 0usize);
    for y in seed.1.saturating_sub(1)..=(seed.1 + 1).min(h - 1) {
        for x in seed.0.saturating_sub(1)..=(seed.0 + 1).min(w - 1) {
            if let Some(c) = lab_at(img, y * w + x)
                && c.dist(c0) <= tolerance * 0.5
            {
                l += c.l as f64;
                a += c.a as f64;
                b += c.b as f64;
                k += 1;
            }
        }
    }
    let seed_lab = Lab::new((l / k as f64) as f32, (a / k as f64) as f32, (b / k as f64) as f32);
    let tol2 = tolerance * tolerance;
    let inside = |i: usize| lab_at(img, i).is_some_and(|c| c.dist2(seed_lab) <= tol2);
    let mut mask = vec![false; w * h];
    let mut stack = vec![si];
    mask[si] = true;
    while let Some(p) = stack.pop() {
        let (x, y) = (p % w, p / w);
        let mut go = |q: usize| {
            if !mask[q] && inside(q) {
                mask[q] = true;
                stack.push(q);
            }
        };
        if x > 0 {
            go(p - 1);
        }
        if x + 1 < w {
            go(p + 1);
        }
        if y > 0 {
            go(p - w);
        }
        if y + 1 < h {
            go(p + w);
        }
    }
    // Anti-aliased edge ring: a pixel next to the selection whose color lies on the segment
    // between the color beyond it and the seed, closer to the seed.
    let mut extra = Vec::new();
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            if !mask[i] {
                continue;
            }
            for (dx, dy) in [(1isize, 0isize), (-1, 0), (0, 1), (0, -1)] {
                let (qx, qy) = (x as isize + dx, y as isize + dy);
                let (ox, oy) = (x as isize + 2 * dx, y as isize + 2 * dy);
                if qx < 0 || qy < 0 || qx >= w as isize || qy >= h as isize {
                    continue;
                }
                let qi = qy as usize * w + qx as usize;
                if mask[qi] {
                    continue;
                }
                let Some(cq) = lab_at(img, qi) else { continue };
                let outside = if ox >= 0 && oy >= 0 && ox < w as isize && oy < h as isize {
                    let oi = oy as usize * w + ox as usize;
                    if mask[oi] { None } else { lab_at(img, oi) }
                } else {
                    None
                };
                let Some(co) = outside else { continue };
                let so = (seed_lab.l - co.l, seed_lab.a - co.a, seed_lab.b - co.b);
                let len2 = so.0 * so.0 + so.1 * so.1 + so.2 * so.2;
                if len2 < 100.0 {
                    continue;
                }
                let t = ((cq.l - co.l) * so.0 + (cq.a - co.a) * so.1 + (cq.b - co.b) * so.2) / len2;
                let proj = Lab::new(co.l + so.0 * t, co.a + so.1 * t, co.b + so.2 * t);
                let tol = (0.15 * len2.sqrt()).max(3.0);
                if t >= 0.5 && cq.dist2(proj) <= tol * tol {
                    extra.push(qi);
                }
            }
        }
    }
    for i in extra {
        mask[i] = true;
    }
    let (mut x0, mut y0, mut x1, mut y1) = (usize::MAX, usize::MAX, 0, 0);
    let (mut l, mut a, mut b, mut count) = (0f64, 0f64, 0f64, 0usize);
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            if !mask[i] {
                continue;
            }
            x0 = x0.min(x);
            y0 = y0.min(y);
            x1 = x1.max(x + 1);
            y1 = y1.max(y + 1);
            if let Some(c) = lab_at(img, i)
                && c.dist2(seed_lab) <= tol2
            {
                l += c.l as f64;
                a += c.a as f64;
                b += c.b as f64;
                count += 1;
            }
        }
    }
    let color = if count > 0 {
        Lab::new((l / count as f64) as f32, (a / count as f64) as f32, (b / count as f64) as f32)
    } else {
        seed_lab
    };
    Ok(Selection { mask, bbox: PxRect { x0, y0, x1, y1 }, color })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn img(w: usize, h: usize, f: impl Fn(usize, usize) -> [u8; 4]) -> Decoded {
        let mut rgba = Vec::with_capacity(w * h * 4);
        for y in 0..h {
            for x in 0..w {
                rgba.extend_from_slice(&f(x, y));
            }
        }
        Decoded { width: w, height: h, rgba }
    }

    #[test]
    fn selects_connected_similar_pixels_and_aa_edges() {
        // Red square 10..30 with a half-blended (pinkish) edge column at x = 30, a second red
        // square elsewhere (not connected), white background.
        let d = img(60, 40, |x, y| {
            if (10..30).contains(&x) && (10..30).contains(&y) {
                [220, 30, 30, 255]
            } else if x == 30 && (10..30).contains(&y) {
                [235, 120, 120, 255] // ~60 % red over white
            } else if (40..50).contains(&x) && (10..20).contains(&y) {
                [220, 30, 30, 255]
            } else {
                [255, 255, 255, 255]
            }
        });
        let s = select(&d, (15, 15), 12.0).unwrap();
        assert_eq!(s.bbox, PxRect { x0: 10, y0: 10, x1: 31, y1: 30 }, "edge column included");
        assert_eq!(s.mask.iter().filter(|&&m| m).count(), 20 * 21);
        assert!(!s.mask[15 * 60 + 45], "the other square is not connected");
        assert!(select(&d, (100, 5), 12.0).is_err());
    }
}
