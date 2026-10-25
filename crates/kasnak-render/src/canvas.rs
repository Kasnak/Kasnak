//! A premultiplied RGBA8 pixel buffer with an anti-aliased capsule (thick line) rasteriser.
//!
//! Every stitch is a *capsule*: a segment with round caps. Coverage is computed analytically
//! from the distance of each pixel centre to the segment (`(R − d) / soft`, clamped), which
//! gives smooth edges at any width without supersampling. Rows are scanned only inside the
//! strip around the segment, so the cost is proportional to the covered area.

/// Pixel buffer, premultiplied RGBA, row-major, 4 bytes per pixel.
pub(crate) struct Canvas {
    pub w: usize,
    pub h: usize,
    pub data: Vec<u8>,
}

/// What a shader returns for one pixel: straight RGB in `0..=1` and an opacity factor.
pub(crate) type Shaded = ([f32; 3], f32);

impl Canvas {
    /// New canvas filled with `bg` (straight RGB + alpha in `0..=255`).
    pub fn new(w: usize, h: usize, bg: [u8; 4]) -> Canvas {
        let a = bg[3] as u32;
        let pm = |c: u8| ((c as u32 * a + 127) / 255) as u8;
        let px = [pm(bg[0]), pm(bg[1]), pm(bg[2]), bg[3]];
        let mut data = Vec::with_capacity(w * h * 4);
        for _ in 0..w * h {
            data.extend_from_slice(&px);
        }
        Canvas { w, h, data }
    }

    /// Composite a straight-alpha color over the pixel at byte index `i`.
    #[inline]
    fn blend(&mut self, i: usize, rgb: [f32; 3], a: f32) {
        if a <= 0.0 {
            return;
        }
        let d = &mut self.data[i..i + 4];
        if a >= 1.0 {
            // Opaque: replace.
            let c = |v: f32| (v * 255.0 + 0.5) as u8;
            d.copy_from_slice(&[c(rgb[0]), c(rgb[1]), c(rgb[2]), 255]);
            return;
        }
        let inv = 1.0 - a;
        d[0] = (rgb[0] * a * 255.0 + d[0] as f32 * inv + 0.5) as u8;
        d[1] = (rgb[1] * a * 255.0 + d[1] as f32 * inv + 0.5) as u8;
        d[2] = (rgb[2] * a * 255.0 + d[2] as f32 * inv + 0.5) as u8;
        d[3] = (a * 255.0 + d[3] as f32 * inv + 0.5) as u8;
    }

    /// Composite a straight-alpha colour over pixel (x, y) (ignored outside the canvas).
    #[inline]
    pub fn blend_at(&mut self, x: usize, y: usize, rgb: [f32; 3], a: f32) {
        if x < self.w && y < self.h {
            self.blend((y * self.w + x) * 4, rgb, a.min(1.0));
        }
    }

    /// Fill a capsule from `a` to `b` (pixel coordinates) with radius `r` (pixels).
    ///
    /// `soft` is the width of the anti-aliasing ramp in pixels (1 = crisp edge, larger values
    /// give soft shadows). The shader receives `u` (signed position across the thread,
    /// `-1..=1`, positive on the left of the direction of travel in a Y-down image) and `s`
    /// (distance along the segment in pixels, may be outside `0..len` on the caps).
    pub fn capsule<F>(&mut self, a: [f32; 2], b: [f32; 2], r: f32, soft: f32, mut shader: F)
    where
        F: FnMut(f32, f32) -> Shaded,
    {
        if !(a[0].is_finite() && a[1].is_finite() && b[0].is_finite() && b[1].is_finite()) || r <= 0.0 {
            return;
        }
        let soft = soft.max(0.25);
        let outer = r + soft * 0.5;
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let len = (dx * dx + dy * dy).sqrt();
        let (ux, uy) = if len > 1e-6 { (dx / len, dy / len) } else { (1.0, 0.0) };
        let (nx, ny) = (-uy, ux);

        let wmax = self.w as f32 - 1.0;
        let hmax = self.h as f32 - 1.0;
        let bx0 = (a[0].min(b[0]) - outer).floor().max(0.0);
        let bx1 = (a[0].max(b[0]) + outer).ceil().min(wmax);
        let by0 = (a[1].min(b[1]) - outer).floor().max(0.0);
        let by1 = (a[1].max(b[1]) + outer).ceil().min(hmax);
        if bx0 > bx1 || by0 > by1 {
            return;
        }
        let outer2 = outer * outer;
        // Pixels closer than this are fully covered (no square root needed).
        let inner = (outer - soft).max(0.0);
        let inner2 = inner * inner;
        let inv_r = 1.0 / r;
        let inv_soft = 1.0 / soft;
        let row_bytes = self.w * 4;

        for y in by0 as usize..=by1 as usize {
            let py = y as f32 + 0.5 - a[1];
            // Restrict the row to the strip |(p − a)·n| ≤ outer around the infinite line.
            let (mut x0, mut x1) = (bx0, bx1);
            if nx.abs() > 1e-4 {
                let c = py * ny;
                let xa = a[0] + (-outer - c) / nx;
                let xb = a[0] + (outer - c) / nx;
                let (lo, hi) = if xa < xb { (xa, xb) } else { (xb, xa) };
                x0 = x0.max((lo - 0.5).floor());
                x1 = x1.min((hi - 0.5).ceil());
            } else if (py * ny).abs() > outer {
                continue;
            }
            if x0 > x1 {
                continue;
            }
            let row = y * row_bytes;
            for x in x0 as usize..=x1 as usize {
                let px = x as f32 + 0.5 - a[0];
                let along = px * ux + py * uy;
                let across = px * nx + py * ny;
                let excess = along - along.clamp(0.0, len);
                let d2 = excess * excess + across * across;
                if d2 >= outer2 {
                    continue;
                }
                let cov = if d2 <= inner2 { 1.0 } else { ((outer - d2.sqrt()) * inv_soft).min(1.0) };
                let (rgb, alpha) = shader((across * inv_r).clamp(-1.0, 1.0), along);
                self.blend(row + x * 4, rgb, cov * alpha);
            }
        }
    }

    /// Convert to straight (non-premultiplied) RGBA8.
    pub fn into_straight_rgba(mut self) -> Vec<u8> {
        for p in self.data.as_chunks_mut::<4>().0 {
            let a = p[3] as u32;
            if a != 0 && a != 255 {
                for c in &mut p[..3] {
                    *c = ((*c as u32 * 255 + a / 2) / a).min(255) as u8;
                }
            }
        }
        self.data
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn alpha_at(c: &Canvas, x: usize, y: usize) -> u8 {
        c.data[(y * c.w + x) * 4 + 3]
    }

    #[test]
    fn horizontal_line_coverage() {
        let mut c = Canvas::new(20, 10, [0, 0, 0, 0]);
        c.capsule([2.0, 5.0], [18.0, 5.0], 1.0, 1.0, |_, _| ([1.0, 0.0, 0.0], 1.0));
        assert_eq!(alpha_at(&c, 10, 4), 255);
        assert_eq!(alpha_at(&c, 10, 5), 255);
        assert_eq!(alpha_at(&c, 10, 2), 0);
        assert_eq!(alpha_at(&c, 10, 7), 0);
        // Round caps: the corner pixel just outside the end is not fully covered.
        assert!(alpha_at(&c, 18, 3) < 255);
        assert_eq!(c.data[(5 * 20 + 10) * 4], 255);
    }

    #[test]
    fn degenerate_inputs_do_not_panic() {
        let mut c = Canvas::new(4, 4, [255, 255, 255, 255]);
        c.capsule([f32::NAN, 0.0], [1.0, 1.0], 1.0, 1.0, |_, _| ([0.0; 3], 1.0));
        c.capsule([-100.0, -100.0], [-50.0, -60.0], 2.0, 1.0, |_, _| ([0.0; 3], 1.0));
        c.capsule([1e9, 1e9], [2e9, 2e9], 2.0, 1.0, |_, _| ([0.0; 3], 1.0));
        c.capsule([2.0, 2.0], [2.0, 2.0], 1.0, 1.0, |_, _| ([0.0; 3], 1.0));
        c.capsule([0.0, 0.0], [3.0, 3.0], 0.0, 1.0, |_, _| ([0.0; 3], 1.0));
        assert!(c.data.chunks(4).all(|p| p[3] == 255));
    }

    #[test]
    fn unpremultiply() {
        let mut c = Canvas::new(1, 1, [0, 0, 0, 0]);
        c.capsule([0.5, 0.5], [0.5, 0.5], 3.0, 1.0, |_, _| ([1.0, 0.5, 0.0], 0.5));
        let s = c.into_straight_rgba();
        assert_eq!(s[3], 128);
        assert!((s[0] as i32 - 255).abs() <= 1 && (s[1] as i32 - 128).abs() <= 2 && s[2] == 0, "{s:?}");
    }
}
