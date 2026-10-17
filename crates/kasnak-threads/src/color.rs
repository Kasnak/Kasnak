//! Color science: sRGB → linear RGB → CIE XYZ (D65) → CIELAB, and the CIEDE2000 color
//! difference.
//!
//! References (public): IEC 61966-2-1 (sRGB transfer function and primaries), CIE 15
//! (CIELAB), and G. Sharma, W. Wu, E. N. Dalal, "The CIEDE2000 Color-Difference Formula:
//! Implementation Notes, Supplementary Test Data, and Mathematical Observations",
//! Color Research & Application 30(1), 2005. The implementation below is written from the
//! published formulas; the unit tests use test pairs from Sharma et al.

use kasnak_core::Rgb;
use serde::{Deserialize, Serialize};

/// A CIELAB color (D65 reference white, 2° observer).
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Lab {
    /// Lightness, 0 (black) ..= 100 (white).
    pub l: f64,
    /// Green (−) ↔ red (+) axis.
    pub a: f64,
    /// Blue (−) ↔ yellow (+) axis.
    pub b: f64,
}

impl Lab {
    pub const fn new(l: f64, a: f64, b: f64) -> Self {
        Lab { l, a, b }
    }
}

/// D65 reference white in XYZ (Y = 1), consistent with the sRGB matrix below
/// (the rows of the matrix sum to these values).
const WHITE_X: f64 = 0.950_47;
const WHITE_Y: f64 = 1.0;
const WHITE_Z: f64 = 1.088_83;

/// sRGB 8-bit channel → linear-light value in `0.0..=1.0` (IEC 61966-2-1 transfer function).
pub fn srgb_to_linear(c: u8) -> f64 {
    let v = c as f64 / 255.0;
    if v <= 0.040_45 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
}

/// sRGB → CIE XYZ (D65), with Y of the white point = 1.
pub fn rgb_to_xyz(c: Rgb) -> [f64; 3] {
    let r = srgb_to_linear(c.r);
    let g = srgb_to_linear(c.g);
    let b = srgb_to_linear(c.b);
    [
        0.412_456_4 * r + 0.357_576_1 * g + 0.180_437_5 * b,
        0.212_672_9 * r + 0.715_152_2 * g + 0.072_175_0 * b,
        0.019_333_9 * r + 0.119_192_0 * g + 0.950_304_1 * b,
    ]
}

/// CIE XYZ (D65, white Y = 1) → CIELAB.
pub fn xyz_to_lab(xyz: [f64; 3]) -> Lab {
    // f(t) from CIE 15: cube root above (6/29)^3, linear segment below.
    const DELTA: f64 = 6.0 / 29.0;
    let f = |t: f64| {
        if t > DELTA * DELTA * DELTA { t.cbrt() } else { t / (3.0 * DELTA * DELTA) + 4.0 / 29.0 }
    };
    let fx = f(xyz[0] / WHITE_X);
    let fy = f(xyz[1] / WHITE_Y);
    let fz = f(xyz[2] / WHITE_Z);
    Lab { l: 116.0 * fy - 16.0, a: 500.0 * (fx - fy), b: 200.0 * (fy - fz) }
}

/// sRGB → CIELAB (D65).
pub fn rgb_to_lab(c: Rgb) -> Lab {
    xyz_to_lab(rgb_to_xyz(c))
}

/// Hue angle in degrees, `0.0..360.0`, of the vector `(a, b)`; 0 when both are zero.
fn hue_deg(b: f64, a: f64) -> f64 {
    if a == 0.0 && b == 0.0 {
        return 0.0;
    }
    let h = b.atan2(a).to_degrees();
    if h < 0.0 { h + 360.0 } else { h }
}

/// CIEDE2000 color difference ΔE00 between two CIELAB colors (kL = kC = kH = 1).
pub fn ciede2000_lab(c1: Lab, c2: Lab) -> f64 {
    ciede2000_lab_weighted(c1, c2, 1.0, 1.0, 1.0)
}

/// CIEDE2000 with the parametric factors kL, kC, kH (e.g. kL = 2 is common practice for
/// textiles: lightness differences count half). Factors must be positive.
pub fn ciede2000_lab_weighted(c1: Lab, c2: Lab, kl: f64, kc: f64, kh: f64) -> f64 {
    ciede2000_core(c1, c2, kl, kc, kh, true)
}

/// CIEDE2000 steps 1–3 with parametric factors; `rotation` enables the blue-region rotation
/// term R_T (always on for standard ΔE00).
fn ciede2000_core(c1: Lab, c2: Lab, kl: f64, kc: f64, kh: f64, rotation: bool) -> f64 {
    let pow25_7 = 25.0f64.powi(7);

    // Step 1: C', h'.
    let c1_ab = c1.a.hypot(c1.b);
    let c2_ab = c2.a.hypot(c2.b);
    let c_bar = (c1_ab + c2_ab) / 2.0;
    let c_bar7 = c_bar.powi(7);
    let g = 0.5 * (1.0 - (c_bar7 / (c_bar7 + pow25_7)).sqrt());
    let a1p = (1.0 + g) * c1.a;
    let a2p = (1.0 + g) * c2.a;
    let c1p = a1p.hypot(c1.b);
    let c2p = a2p.hypot(c2.b);
    let h1p = hue_deg(c1.b, a1p);
    let h2p = hue_deg(c2.b, a2p);

    // Step 2: ΔL', ΔC', ΔH'.
    let d_lp = c2.l - c1.l;
    let d_cp = c2p - c1p;
    let chroma_product = c1p * c2p;
    let d_hp_angle = if chroma_product == 0.0 {
        0.0
    } else {
        let d = h2p - h1p;
        if d > 180.0 {
            d - 360.0
        } else if d < -180.0 {
            d + 360.0
        } else {
            d
        }
    };
    let d_hp = 2.0 * chroma_product.sqrt() * (d_hp_angle.to_radians() / 2.0).sin();

    // Step 3: weighting functions.
    let l_bar_p = (c1.l + c2.l) / 2.0;
    let c_bar_p = (c1p + c2p) / 2.0;
    let h_bar_p = if chroma_product == 0.0 {
        h1p + h2p
    } else if (h1p - h2p).abs() <= 180.0 {
        (h1p + h2p) / 2.0
    } else if h1p + h2p < 360.0 {
        (h1p + h2p + 360.0) / 2.0
    } else {
        (h1p + h2p - 360.0) / 2.0
    };
    let cos_deg = |d: f64| d.to_radians().cos();
    let t = 1.0 - 0.17 * cos_deg(h_bar_p - 30.0)
        + 0.24 * cos_deg(2.0 * h_bar_p)
        + 0.32 * cos_deg(3.0 * h_bar_p + 6.0)
        - 0.20 * cos_deg(4.0 * h_bar_p - 63.0);
    let d_theta = 30.0 * (-((h_bar_p - 275.0) / 25.0).powi(2)).exp();
    let c_bar_p7 = c_bar_p.powi(7);
    let r_c = 2.0 * (c_bar_p7 / (c_bar_p7 + pow25_7)).sqrt();
    let l50 = (l_bar_p - 50.0).powi(2);
    let s_l = 1.0 + 0.015 * l50 / (20.0 + l50).sqrt();
    let s_c = 1.0 + 0.045 * c_bar_p;
    let s_h = 1.0 + 0.015 * c_bar_p * t;
    let r_t = if rotation { -(2.0 * d_theta).to_radians().sin() * r_c } else { 0.0 };

    let dl = d_lp / (kl * s_l);
    let dc = d_cp / (kc * s_c);
    let dh = d_hp / (kh * s_h);
    (dl * dl + dc * dc + dh * dh + r_t * dc * dh).max(0.0).sqrt()
}

/// Lightness weight kL used by [`palette_distance_lab`] (CIE textile practice: kL = 2).
pub const PALETTE_KL: f64 = 2.0;

/// Distance used to map colors onto small **fixed** palettes (PEC, JEF): CIEDE2000 with the
/// textile parametric factor kL = 2 ([`PALETTE_KL`], lightness differences count half, so hue
/// and chroma weigh relatively more) and **without** the blue-region rotation term R_T.
///
/// Why: CIEDE2000 is calibrated for small differences, but the nearest entry of a 64/78-color
/// palette is often far away. There, R_T can cancel most of the distance in the blue region
/// (royal blue #0047ab ranked PEC "Peacock Blue" #23465f, a dull teal, first), and the full
/// lightness weight lets dark or grey entries win over entries of the right hue. For close
/// matches the ranking is essentially that of ΔE00. See `docs/formats/threads.md`.
pub fn palette_distance_lab(c1: Lab, c2: Lab) -> f64 {
    ciede2000_core(c1, c2, PALETTE_KL, 1.0, 1.0, false)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Test pairs from Sharma, Wu & Dalal (2005), table 1: (L1, a1, b1, L2, a2, b2, ΔE00).
    const SHARMA: &[[f64; 7]] = &[
        [50.0000, 2.6772, -79.7751, 50.0000, 0.0000, -82.7485, 2.0425],
        [50.0000, 3.1571, -77.2803, 50.0000, 0.0000, -82.7485, 2.8615],
        [50.0000, 2.8361, -74.0200, 50.0000, 0.0000, -82.7485, 3.4412],
        [50.0000, -1.3802, -84.2814, 50.0000, 0.0000, -82.7485, 1.0000],
        [50.0000, 0.0000, 0.0000, 50.0000, -1.0000, 2.0000, 2.3669],
        [50.0000, 2.4900, -0.0010, 50.0000, -2.4900, 0.0009, 7.1792],
        [50.0000, 2.4900, -0.0010, 50.0000, -2.4900, 0.0011, 7.2195],
        [50.0000, -0.0010, 2.4900, 50.0000, 0.0009, -2.4900, 4.8045],
        [50.0000, -0.0010, 2.4900, 50.0000, 0.0011, -2.4900, 4.7461],
        [50.0000, 2.5000, 0.0000, 50.0000, 0.0000, -2.5000, 4.3065],
        [50.0000, 2.5000, 0.0000, 73.0000, 25.0000, -18.0000, 27.1492],
        [50.0000, 2.5000, 0.0000, 61.0000, -5.0000, 29.0000, 22.8977],
        [50.0000, 2.5000, 0.0000, 56.0000, -27.0000, -3.0000, 31.9030],
        [50.0000, 2.5000, 0.0000, 58.0000, 24.0000, 15.0000, 19.4535],
        [50.0000, 2.5000, 0.0000, 50.0000, 3.1736, 0.5854, 1.0000],
        [60.2574, -34.0099, 36.2677, 60.4626, -34.1751, 39.4387, 1.2644],
        [63.0109, -31.0961, -5.8663, 62.8187, -29.7946, -4.0864, 1.2630],
        [35.0831, -44.1164, 3.7933, 35.0232, -40.0716, 1.5901, 1.8645],
        [22.7233, 20.0904, -46.6940, 23.0331, 14.9730, -42.5619, 2.0373],
        [90.8027, -2.0831, 1.4410, 91.1528, -1.6435, 0.0447, 1.4441],
        [6.7747, -0.2908, -2.4247, 5.8714, -0.0985, -2.2286, 0.6377],
        [2.0776, 0.0795, -1.1350, 0.9033, -0.0636, -0.5514, 0.9082],
    ];

    #[test]
    fn ciede2000_matches_sharma_reference_pairs() {
        for row in SHARMA {
            let a = Lab::new(row[0], row[1], row[2]);
            let b = Lab::new(row[3], row[4], row[5]);
            let d = ciede2000_lab(a, b);
            assert!((d - row[6]).abs() < 1e-4, "pair {row:?}: got {d}");
            // The formula is symmetric.
            let d2 = ciede2000_lab(b, a);
            assert!((d2 - row[6]).abs() < 1e-4, "reversed pair {row:?}: got {d2}");
        }
    }

    #[test]
    fn identical_colors_have_zero_difference() {
        for c in [Lab::new(0.0, 0.0, 0.0), Lab::new(50.0, 20.0, -30.0), Lab::new(100.0, 0.0, 0.0)] {
            assert_eq!(ciede2000_lab(c, c), 0.0);
        }
    }

    #[test]
    fn srgb_to_lab_known_values() {
        let close = |l: Lab, e: (f64, f64, f64)| {
            (l.l - e.0).abs() < 0.01 && (l.a - e.1).abs() < 0.01 && (l.b - e.2).abs() < 0.01
        };
        let white = rgb_to_lab(Rgb::new(255, 255, 255));
        assert!(close(white, (100.0, 0.0, 0.0)), "{white:?}");
        let black = rgb_to_lab(Rgb::new(0, 0, 0));
        assert!(close(black, (0.0, 0.0, 0.0)), "{black:?}");
        // Widely tabulated sRGB primaries in CIELAB (D65).
        let red = rgb_to_lab(Rgb::new(255, 0, 0));
        assert!(close(red, (53.24, 80.09, 67.20)), "{red:?}");
        let green = rgb_to_lab(Rgb::new(0, 255, 0));
        assert!(close(green, (87.73, -86.18, 83.18)), "{green:?}");
        let blue = rgb_to_lab(Rgb::new(0, 0, 255));
        assert!(close(blue, (32.30, 79.19, -107.86)), "{blue:?}");
        // Mid grey is neutral.
        let grey = rgb_to_lab(Rgb::new(128, 128, 128));
        assert!(grey.a.abs() < 1e-3 && grey.b.abs() < 1e-3, "{grey:?}");
    }

    #[test]
    fn linearisation_is_monotonic_and_bounded() {
        let mut prev = -1.0;
        for c in 0..=255u8 {
            let v = srgb_to_linear(c);
            assert!(v > prev && (0.0..=1.0).contains(&v));
            prev = v;
        }
        assert_eq!(srgb_to_linear(0), 0.0);
        assert!((srgb_to_linear(255) - 1.0).abs() < 1e-12);
    }
}
