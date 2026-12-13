//! Thread shading for the realistic mode.
//!
//! A stitch is modelled as a cylinder lying on the fabric along the stitch direction. For a
//! position `u` across the thread (`-1..=1`) the surface normal is
//! `n = (u·nₓ, u·n_y, √(1−u²))` where `(nₓ, n_y)` is the in-plane normal of the stitch. One
//! fixed light from the top-left (screen space, Y down) gives:
//!
//! - **diffuse** `max(n·L, 0)`, the brighter of the two flanks (`u` and `−u`): fill rows lie half
//!   a thread apart, so each row hides one half of the row before it, and which half stays
//!   visible depends on the sewing direction. A one-sided light made a fill section sewn towards
//!   the light show only dark flanks — a dark band across a one-colour area;
//! - **edge darkening** — the thread's flanks curve away and receive less light (a cheap
//!   ambient-occlusion term), which separates neighbouring satin stitches;
//! - **sheen** — a Blinn–Phong highlight `max(n·H, 0)^k` (the brighter flank too),
//!   strongest when the stitch runs across the light direction, so satin columns with different
//!   angles catch the light differently, as real thread does.
//!
//! The result only depends on the stitch angle and `u`, so it is precomputed per thread color
//! into a table of [`ANGLE_STEPS`] × [`U_STEPS`] entries.

use kasnak_core::Rgb;

/// Number of stitch-direction buckets (full circle).
pub(crate) const ANGLE_STEPS: usize = 64;
/// Number of samples across the thread.
pub(crate) const U_STEPS: usize = 33;

/// Light direction (normalised below): from the top-left and above.
const LIGHT: [f32; 3] = [-0.45, -0.6, 0.66];
/// Sheen exponent (higher = narrower highlight).
const SHININESS: f32 = 18.0;
/// Sheen strength.
const SHEEN: f32 = 0.42;
/// Ambient light.
const AMBIENT: f32 = 0.38;
/// Diffuse light.
const DIFFUSE: f32 = 0.78;

fn normalize(v: [f32; 3]) -> [f32; 3] {
    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    [v[0] / l, v[1] / l, v[2] / l]
}

/// Precomputed shading of one thread color.
pub(crate) struct ThreadShade {
    lut: Vec<[f32; 3]>,
}

impl ThreadShade {
    pub fn new(color: Rgb) -> ThreadShade {
        let base = [color.r as f32 / 255.0, color.g as f32 / 255.0, color.b as f32 / 255.0];
        let l = normalize(LIGHT);
        let h = normalize([l[0], l[1], l[2] + 1.0]); // half vector with the viewer at +z
        let mut lut = Vec::with_capacity(ANGLE_STEPS * U_STEPS);
        for ai in 0..ANGLE_STEPS {
            let theta = (ai as f32 + 0.5) / ANGLE_STEPS as f32 * std::f32::consts::TAU;
            let (uy, ux) = theta.sin_cos();
            let (nx, ny) = (-uy, ux);
            for ui in 0..U_STEPS {
                let u = ui as f32 / (U_STEPS - 1) as f32 * 2.0 - 1.0;
                let z = (1.0 - u * u).max(0.0).sqrt();
                let (mut diffuse, mut spec) = (0.0, 0.0);
                for side in [u, -u] {
                    let n = [side * nx, side * ny, z];
                    diffuse = f32::max(diffuse, (n[0] * l[0] + n[1] * l[1] + n[2] * l[2]).max(0.0));
                    spec = f32::max(spec, (n[0] * h[0] + n[1] * h[1] + n[2] * h[2]).max(0.0).powf(SHININESS));
                }
                let edge = 0.55 + 0.45 * z.powf(0.6);
                let light = (AMBIENT + DIFFUSE * diffuse) * edge;
                let rgb =
                    [0, 1, 2].map(|c| (base[c] * light + SHEEN * spec * (0.55 + 0.45 * base[c])).min(1.0));
                lut.push(rgb);
            }
        }
        ThreadShade { lut }
    }

    /// The row of the table for a stitch with unit direction `(ux, uy)`.
    pub fn row(&self, ux: f32, uy: f32) -> &[[f32; 3]] {
        let angle = uy.atan2(ux).rem_euclid(std::f32::consts::TAU);
        let ai = ((angle / std::f32::consts::TAU * ANGLE_STEPS as f32) as usize).min(ANGLE_STEPS - 1);
        &self.lut[ai * U_STEPS..(ai + 1) * U_STEPS]
    }
}

/// Look up `u` (`-1..=1`) in a table row.
#[inline]
pub(crate) fn sample(row: &[[f32; 3]], u: f32) -> [f32; 3] {
    let i = ((u + 1.0) * 0.5 * (U_STEPS - 1) as f32 + 0.5) as usize;
    row[i.min(U_STEPS - 1)]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lum(c: [f32; 3]) -> f32 {
        0.3 * c[0] + 0.59 * c[1] + 0.11 * c[2]
    }

    #[test]
    fn edges_are_darker_than_the_middle_and_alike() {
        let s = ThreadShade::new(Rgb::new(200, 40, 40));
        let row = s.row(1.0, 0.0); // horizontal stitch: the light comes from above (−y)
        let top_edge = sample(row, -1.0);
        let lit = sample(row, -0.35);
        let bottom_edge = sample(row, 1.0);
        assert!(lum(lit) > lum(top_edge), "{lit:?} {top_edge:?}");
        assert!(lum(lit) > lum(bottom_edge));
        // Both flanks alike: a fill row half covered by the next one looks the same whichever
        // half stays visible (no dark bands where the rows advance towards the light).
        assert_eq!(top_edge, bottom_edge);
        assert_eq!(sample(row, -0.5), sample(row, 0.5));
    }

    #[test]
    fn stitch_angle_still_changes_the_sheen() {
        let s = ThreadShade::new(Rgb::new(200, 40, 40));
        let mid = |ux: f32, uy: f32| lum(sample(s.row(ux, uy), 0.6));
        let (a, b) = (mid(1.0, 0.0), mid(0.6, 0.8));
        assert!((a - b).abs() > 0.01, "{a} {b}");
    }

    #[test]
    fn values_in_range() {
        for c in [Rgb::new(0, 0, 0), Rgb::new(255, 255, 255), Rgb::new(255, 205, 0)] {
            let s = ThreadShade::new(c);
            assert!(s.lut.iter().flatten().all(|v| (0.0..=1.0).contains(v)));
        }
        let s = ThreadShade::new(Rgb::new(10, 10, 10));
        let _ = s.row(f32::NAN, 0.0);
        let _ = sample(s.row(0.0, -1.0), 2.0);
    }
}
