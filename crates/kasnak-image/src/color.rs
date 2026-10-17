//! Color science helpers: sRGB ↔ CIELAB (D65), ΔE76, CIEDE2000 and descriptive color names.
//!
//! Written from the published formulas (CIE 15, Sharma et al. 2005 for CIEDE2000).

use kasnak_core::Rgb;
use std::sync::OnceLock;

/// A CIELAB color (D65 white point). `l` in 0..100, `a`/`b` roughly -128..128.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(crate) struct Lab {
    pub l: f32,
    pub a: f32,
    pub b: f32,
}

impl Lab {
    pub const fn new(l: f32, a: f32, b: f32) -> Self {
        Lab { l, a, b }
    }

    /// Squared Euclidean distance (ΔE76²).
    #[inline]
    pub fn dist2(self, o: Lab) -> f32 {
        let dl = self.l - o.l;
        let da = self.a - o.a;
        let db = self.b - o.b;
        dl * dl + da * da + db * db
    }

    /// Euclidean distance (ΔE76).
    #[inline]
    pub fn dist(self, o: Lab) -> f32 {
        self.dist2(o).sqrt()
    }

    /// Chroma.
    pub fn chroma(self) -> f32 {
        self.a.hypot(self.b)
    }
}

const LUT_SIZE: usize = 1024;

/// sRGB (0..255, fractional allowed) → linear light (0..1), via an interpolated table.
fn srgb_lut() -> &'static [f32; LUT_SIZE + 1] {
    static LUT: OnceLock<Box<[f32; LUT_SIZE + 1]>> = OnceLock::new();
    LUT.get_or_init(|| {
        let mut t = Box::new([0.0f32; LUT_SIZE + 1]);
        for (i, v) in t.iter_mut().enumerate() {
            let c = i as f64 / LUT_SIZE as f64;
            *v = if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) } as f32;
        }
        t
    })
}

#[inline]
fn srgb_to_linear(c255: f32, lut: &[f32; LUT_SIZE + 1]) -> f32 {
    let x = (c255 / 255.0).clamp(0.0, 1.0) * LUT_SIZE as f32;
    let i = (x as usize).min(LUT_SIZE - 1);
    let f = x - i as f32;
    lut[i] + (lut[i + 1] - lut[i]) * f
}

fn linear_to_srgb(c: f64) -> f64 {
    let c = c.clamp(0.0, 1.0);
    if c <= 0.003_130_8 { 12.92 * c } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 }
}

const XN: f32 = 0.950_47;
const ZN: f32 = 1.088_83;
const EPS: f32 = 216.0 / 24389.0;
const KAPPA: f32 = 24389.0 / 27.0;

/// Cube root for positive inputs: bit-level initial guess refined by two Newton steps
/// (relative error < 1e-5, several times faster than `f32::cbrt`; deterministic).
#[inline]
fn fast_cbrt(x: f32) -> f32 {
    if x <= 0.0 {
        return 0.0;
    }
    let mut y = f32::from_bits(x.to_bits() / 3 + 0x2A51_4067);
    y = (2.0 * y + x / (y * y)) * (1.0 / 3.0);
    y = (2.0 * y + x / (y * y)) * (1.0 / 3.0);
    y
}

#[inline]
fn lab_f(t: f32) -> f32 {
    if t > EPS { fast_cbrt(t) } else { (KAPPA * t + 16.0) / 116.0 }
}

/// Convert sRGB components (0..255, fractional allowed) to CIELAB.
pub(crate) fn rgb_to_lab(r: f32, g: f32, b: f32) -> Lab {
    let lut = srgb_lut();
    let r = srgb_to_linear(r, lut);
    let g = srgb_to_linear(g, lut);
    let b = srgb_to_linear(b, lut);
    let x = 0.412_456_4 * r + 0.357_576_1 * g + 0.180_437_5 * b;
    let y = 0.212_672_9 * r + 0.715_152_2 * g + 0.072_175 * b;
    let z = 0.019_333_9 * r + 0.119_192 * g + 0.950_304_1 * b;
    let fx = lab_f(x / XN);
    let fy = lab_f(y);
    let fz = lab_f(z / ZN);
    Lab { l: 116.0 * fy - 16.0, a: 500.0 * (fx - fy), b: 200.0 * (fy - fz) }
}

/// Convert an [`Rgb`] to CIELAB.
#[cfg(test)]
pub(crate) fn rgb8_to_lab(c: Rgb) -> Lab {
    rgb_to_lab(c.r as f32, c.g as f32, c.b as f32)
}

/// Convert CIELAB back to 8-bit sRGB (clamped to the gamut).
pub(crate) fn lab_to_rgb(lab: Lab) -> Rgb {
    let (l, a, b) = (lab.l as f64, lab.a as f64, lab.b as f64);
    let fy = (l + 16.0) / 116.0;
    let fx = fy + a / 500.0;
    let fz = fy - b / 200.0;
    let eps = EPS as f64;
    let kappa = KAPPA as f64;
    let inv = |f: f64| {
        let f3 = f * f * f;
        if f3 > eps { f3 } else { (116.0 * f - 16.0) / kappa }
    };
    let x = inv(fx) * XN as f64;
    let y = if l > kappa * eps { fy * fy * fy } else { l / kappa };
    let z = inv(fz) * ZN as f64;
    let r = 3.240_454_2 * x - 1.537_138_5 * y - 0.498_531_4 * z;
    let g = -0.969_266 * x + 1.876_010_8 * y + 0.041_556 * z;
    let bl = 0.055_643_4 * x - 0.204_025_9 * y + 1.057_225_2 * z;
    let to8 = |c: f64| (linear_to_srgb(c) * 255.0).round().clamp(0.0, 255.0) as u8;
    Rgb::new(to8(r), to8(g), to8(bl))
}

/// CIEDE2000 color difference (ΔE00).
pub(crate) fn ciede2000(c1: Lab, c2: Lab) -> f64 {
    let (l1, a1, b1) = (c1.l as f64, c1.a as f64, c1.b as f64);
    let (l2, a2, b2) = (c2.l as f64, c2.a as f64, c2.b as f64);
    let pow7_25 = 25f64.powi(7);
    let cab1 = a1.hypot(b1);
    let cab2 = a2.hypot(b2);
    let cbar = 0.5 * (cab1 + cab2);
    let cbar7 = cbar.powi(7);
    let g = 0.5 * (1.0 - (cbar7 / (cbar7 + pow7_25)).sqrt());
    let a1p = (1.0 + g) * a1;
    let a2p = (1.0 + g) * a2;
    let c1p = a1p.hypot(b1);
    let c2p = a2p.hypot(b2);
    let hue = |b: f64, ap: f64| {
        if b == 0.0 && ap == 0.0 {
            0.0
        } else {
            let h = b.atan2(ap).to_degrees();
            if h < 0.0 { h + 360.0 } else { h }
        }
    };
    let h1p = hue(b1, a1p);
    let h2p = hue(b2, a2p);
    let dlp = l2 - l1;
    let dcp = c2p - c1p;
    let dhp = if c1p * c2p == 0.0 {
        0.0
    } else {
        let d = h2p - h1p;
        if d.abs() <= 180.0 {
            d
        } else if d > 180.0 {
            d - 360.0
        } else {
            d + 360.0
        }
    };
    let dhp_big = 2.0 * (c1p * c2p).sqrt() * (dhp.to_radians() / 2.0).sin();
    let lbarp = 0.5 * (l1 + l2);
    let cbarp = 0.5 * (c1p + c2p);
    let hbarp = if c1p * c2p == 0.0 {
        h1p + h2p
    } else if (h1p - h2p).abs() <= 180.0 {
        0.5 * (h1p + h2p)
    } else if h1p + h2p < 360.0 {
        0.5 * (h1p + h2p + 360.0)
    } else {
        0.5 * (h1p + h2p - 360.0)
    };
    let t = 1.0 - 0.17 * (hbarp - 30.0).to_radians().cos()
        + 0.24 * (2.0 * hbarp).to_radians().cos()
        + 0.32 * (3.0 * hbarp + 6.0).to_radians().cos()
        - 0.20 * (4.0 * hbarp - 63.0).to_radians().cos();
    let dtheta = 30.0 * (-((hbarp - 275.0) / 25.0).powi(2)).exp();
    let cbarp7 = cbarp.powi(7);
    let rc = 2.0 * (cbarp7 / (cbarp7 + pow7_25)).sqrt();
    let l50 = (lbarp - 50.0).powi(2);
    let sl = 1.0 + 0.015 * l50 / (20.0 + l50).sqrt();
    let sc = 1.0 + 0.045 * cbarp;
    let sh = 1.0 + 0.015 * cbarp * t;
    let rt = -(2.0 * dtheta).to_radians().sin() * rc;
    let (x, y, z) = (dlp / sl, dcp / sc, dhp_big / sh);
    (x * x + y * y + z * z + rt * y * z).max(0.0).sqrt()
}

/// A short descriptive English color name ("Red", "Dark Blue", "Light Gray", ...).
pub(crate) fn color_name(lab: Lab) -> String {
    let l = lab.l;
    let c = lab.chroma();
    if c < 8.0 || (c < 12.0 && !(15.0..=92.0).contains(&l)) {
        return match l {
            l if l < 18.0 => "Black".into(),
            l if l > 93.0 => "White".into(),
            l if l < 40.0 => "Dark Gray".into(),
            l if l > 72.0 => "Light Gray".into(),
            _ => "Gray".into(),
        };
    }
    let mut h = lab.b.atan2(lab.a).to_degrees();
    if h < 0.0 {
        h += 360.0;
    }
    let base = match h {
        h if !(15.0..345.0).contains(&h) => {
            if l > 60.0 {
                "Pink"
            } else {
                "Crimson"
            }
        }
        h if h < 55.0 => {
            if l > 72.0 {
                "Pink"
            } else {
                "Red"
            }
        }
        h if h < 85.0 => {
            if l < 50.0 {
                "Brown"
            } else {
                "Orange"
            }
        }
        h if h < 115.0 => {
            if l < 55.0 {
                "Olive"
            } else {
                "Yellow"
            }
        }
        h if h < 170.0 => "Green",
        h if h < 235.0 => {
            if l < 55.0 {
                "Teal"
            } else {
                "Cyan"
            }
        }
        h if h < 315.0 => "Blue",
        _ => "Purple",
    };
    let prefix = if l < 32.0 && !matches!(base, "Brown" | "Crimson" | "Olive" | "Teal") {
        "Dark "
    } else if l > 80.0 && !matches!(base, "Pink" | "Yellow") {
        "Light "
    } else {
        ""
    };
    format!("{prefix}{base}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lab_of_primaries() {
        let w = rgb_to_lab(255.0, 255.0, 255.0);
        assert!((w.l - 100.0).abs() < 0.1 && w.a.abs() < 0.2 && w.b.abs() < 0.2, "{w:?}");
        let k = rgb_to_lab(0.0, 0.0, 0.0);
        assert!(k.l.abs() < 0.1);
        // Reference values for sRGB red (D65): L 53.24, a 80.09, b 67.20.
        let r = rgb_to_lab(255.0, 0.0, 0.0);
        assert!((r.l - 53.24).abs() < 0.3 && (r.a - 80.09).abs() < 0.5 && (r.b - 67.20).abs() < 0.5, "{r:?}");
    }

    #[test]
    fn fast_cube_root_is_accurate() {
        for i in 1..2000 {
            let x = i as f32 * 0.0005 + 0.008;
            let r = fast_cbrt(x);
            assert!((r - x.cbrt()).abs() / x.cbrt() < 1e-5, "{x}: {r} vs {}", x.cbrt());
        }
        assert_eq!(fast_cbrt(0.0), 0.0);
    }

    #[test]
    fn lab_roundtrip() {
        for c in [Rgb::new(12, 200, 99), Rgb::new(255, 255, 255), Rgb::new(0, 0, 0), Rgb::new(200, 30, 180)] {
            let back = lab_to_rgb(rgb8_to_lab(c));
            assert!(
                (back.r as i32 - c.r as i32).abs() <= 1
                    && (back.g as i32 - c.g as i32).abs() <= 1
                    && (back.b as i32 - c.b as i32).abs() <= 1,
                "{c:?} -> {back:?}"
            );
        }
    }

    #[test]
    fn ciede2000_reference_pairs() {
        // Pairs 1 and 7 from Sharma, Wu & Dalal (2005) test data.
        let d = ciede2000(Lab::new(50.0, 2.6772, -79.7751), Lab::new(50.0, 0.0, -82.7485));
        assert!((d - 2.0425).abs() < 1e-3, "{d}");
        let d = ciede2000(Lab::new(50.0, 0.0, 0.0), Lab::new(50.0, -1.0, 2.0));
        assert!((d - 2.3669).abs() < 1e-3, "{d}");
        assert_eq!(ciede2000(Lab::new(40.0, 10.0, 10.0), Lab::new(40.0, 10.0, 10.0)), 0.0);
    }

    #[test]
    fn names() {
        let n = |r, g, b| color_name(rgb8_to_lab(Rgb::new(r, g, b)));
        assert_eq!(n(255, 255, 255), "White");
        assert_eq!(n(0, 0, 0), "Black");
        assert_eq!(n(220, 30, 30), "Red");
        assert_eq!(n(30, 60, 200), "Blue");
        assert_eq!(n(20, 160, 40), "Green");
        assert_eq!(n(250, 220, 30), "Yellow");
        assert_eq!(n(128, 128, 128), "Gray");
    }
}
