//! A small baseline JPEG encoder (JFIF, YCbCr 4:2:0, 8-bit, Huffman), written from the
//! public JPEG standard (ITU-T T.81 / ISO 10918-1) and the JFIF specification.
//!
//! Quantisation and Huffman tables are the example tables of T.81 Annex K (interoperability
//! data); quality scales the quantisation tables. Only what thumbnails need: no progressive
//! mode, no restart markers, no metadata besides the JFIF header.

use crate::RgbaImage;
use kasnak_core::{Error, Result};

/// Annex K.1 luminance quantisation table (natural order).
const Q_LUMA: [u16; 64] = [
    16, 11, 10, 16, 24, 40, 51, 61, 12, 12, 14, 19, 26, 58, 60, 55, 14, 13, 16, 24, 40, 57, 69, 56, 14, 17,
    22, 29, 51, 87, 80, 62, 18, 22, 37, 56, 68, 109, 103, 77, 24, 35, 55, 64, 81, 104, 113, 92, 49, 64, 78,
    87, 103, 121, 120, 101, 72, 92, 95, 98, 112, 100, 103, 99,
];

/// Annex K.1 chrominance quantisation table (natural order).
const Q_CHROMA: [u16; 64] = [
    17, 18, 24, 47, 99, 99, 99, 99, 18, 21, 26, 66, 99, 99, 99, 99, 24, 26, 56, 99, 99, 99, 99, 99, 47, 66,
    99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99,
    99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99,
];

/// Annex K.3 Huffman tables: code counts per length 1..=16 and symbols.
const DC_LUMA_BITS: [u8; 16] = [0, 1, 5, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0];
const DC_CHROMA_BITS: [u8; 16] = [0, 3, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0];
const DC_VALUES: [u8; 12] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11];
const AC_LUMA_BITS: [u8; 16] = [0, 2, 1, 3, 3, 2, 4, 3, 5, 5, 4, 4, 0, 0, 1, 0x7d];
const AC_LUMA_VALUES: [u8; 162] = [
    0x01, 0x02, 0x03, 0x00, 0x04, 0x11, 0x05, 0x12, 0x21, 0x31, 0x41, 0x06, 0x13, 0x51, 0x61, 0x07, 0x22,
    0x71, 0x14, 0x32, 0x81, 0x91, 0xa1, 0x08, 0x23, 0x42, 0xb1, 0xc1, 0x15, 0x52, 0xd1, 0xf0, 0x24, 0x33,
    0x62, 0x72, 0x82, 0x09, 0x0a, 0x16, 0x17, 0x18, 0x19, 0x1a, 0x25, 0x26, 0x27, 0x28, 0x29, 0x2a, 0x34,
    0x35, 0x36, 0x37, 0x38, 0x39, 0x3a, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48, 0x49, 0x4a, 0x53, 0x54, 0x55,
    0x56, 0x57, 0x58, 0x59, 0x5a, 0x63, 0x64, 0x65, 0x66, 0x67, 0x68, 0x69, 0x6a, 0x73, 0x74, 0x75, 0x76,
    0x77, 0x78, 0x79, 0x7a, 0x83, 0x84, 0x85, 0x86, 0x87, 0x88, 0x89, 0x8a, 0x92, 0x93, 0x94, 0x95, 0x96,
    0x97, 0x98, 0x99, 0x9a, 0xa2, 0xa3, 0xa4, 0xa5, 0xa6, 0xa7, 0xa8, 0xa9, 0xaa, 0xb2, 0xb3, 0xb4, 0xb5,
    0xb6, 0xb7, 0xb8, 0xb9, 0xba, 0xc2, 0xc3, 0xc4, 0xc5, 0xc6, 0xc7, 0xc8, 0xc9, 0xca, 0xd2, 0xd3, 0xd4,
    0xd5, 0xd6, 0xd7, 0xd8, 0xd9, 0xda, 0xe1, 0xe2, 0xe3, 0xe4, 0xe5, 0xe6, 0xe7, 0xe8, 0xe9, 0xea, 0xf1,
    0xf2, 0xf3, 0xf4, 0xf5, 0xf6, 0xf7, 0xf8, 0xf9, 0xfa,
];
const AC_CHROMA_BITS: [u8; 16] = [0, 2, 1, 2, 4, 4, 3, 4, 7, 5, 4, 4, 0, 1, 2, 0x77];
const AC_CHROMA_VALUES: [u8; 162] = [
    0x00, 0x01, 0x02, 0x03, 0x11, 0x04, 0x05, 0x21, 0x31, 0x06, 0x12, 0x41, 0x51, 0x07, 0x61, 0x71, 0x13,
    0x22, 0x32, 0x81, 0x08, 0x14, 0x42, 0x91, 0xa1, 0xb1, 0xc1, 0x09, 0x23, 0x33, 0x52, 0xf0, 0x15, 0x62,
    0x72, 0xd1, 0x0a, 0x16, 0x24, 0x34, 0xe1, 0x25, 0xf1, 0x17, 0x18, 0x19, 0x1a, 0x26, 0x27, 0x28, 0x29,
    0x2a, 0x35, 0x36, 0x37, 0x38, 0x39, 0x3a, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48, 0x49, 0x4a, 0x53, 0x54,
    0x55, 0x56, 0x57, 0x58, 0x59, 0x5a, 0x63, 0x64, 0x65, 0x66, 0x67, 0x68, 0x69, 0x6a, 0x73, 0x74, 0x75,
    0x76, 0x77, 0x78, 0x79, 0x7a, 0x82, 0x83, 0x84, 0x85, 0x86, 0x87, 0x88, 0x89, 0x8a, 0x92, 0x93, 0x94,
    0x95, 0x96, 0x97, 0x98, 0x99, 0x9a, 0xa2, 0xa3, 0xa4, 0xa5, 0xa6, 0xa7, 0xa8, 0xa9, 0xaa, 0xb2, 0xb3,
    0xb4, 0xb5, 0xb6, 0xb7, 0xb8, 0xb9, 0xba, 0xc2, 0xc3, 0xc4, 0xc5, 0xc6, 0xc7, 0xc8, 0xc9, 0xca, 0xd2,
    0xd3, 0xd4, 0xd5, 0xd6, 0xd7, 0xd8, 0xd9, 0xda, 0xe2, 0xe3, 0xe4, 0xe5, 0xe6, 0xe7, 0xe8, 0xe9, 0xea,
    0xf2, 0xf3, 0xf4, 0xf5, 0xf6, 0xf7, 0xf8, 0xf9, 0xfa,
];

/// Natural index of the k-th coefficient in zig-zag order.
fn zigzag() -> [usize; 64] {
    let mut out = [0usize; 64];
    let mut k = 0;
    for s in 0..15usize {
        // Diagonal s = row + col; alternate direction.
        let range: Vec<usize> = (0..=s).filter(|&r| r < 8 && s - r < 8).collect();
        let rows: Vec<usize> = if s % 2 == 0 { range.into_iter().rev().collect() } else { range };
        for r in rows {
            out[k] = r * 8 + (s - r);
            k += 1;
        }
    }
    out
}

/// Quantisation table for `quality` (1–100), natural order.
fn scaled(base: &[u16; 64], quality: u8) -> [u16; 64] {
    let q = u32::from(quality.clamp(1, 100));
    let scale = if q < 50 { 5000 / q } else { 200 - 2 * q };
    base.map(|v| ((u32::from(v) * scale + 50) / 100).clamp(1, 255) as u16)
}

/// Huffman code table: `(code, length)` per symbol.
struct Huffman {
    codes: [(u16, u8); 256],
}

impl Huffman {
    fn new(bits: &[u8; 16], values: &[u8]) -> Huffman {
        let mut codes = [(0u16, 0u8); 256];
        let mut code: u16 = 0;
        let mut k = 0;
        for (len, &n) in bits.iter().enumerate() {
            for _ in 0..n {
                codes[values[k] as usize] = (code, len as u8 + 1);
                code = code.wrapping_add(1);
                k += 1;
            }
            code <<= 1;
        }
        Huffman { codes }
    }
}

/// Writes entropy-coded bits with 0xFF byte stuffing.
struct BitWriter {
    out: Vec<u8>,
    acc: u32,
    n: u32,
}

impl BitWriter {
    fn put(&mut self, bits: u16, len: u8) {
        if len == 0 {
            return;
        }
        self.acc = (self.acc << len) | (u32::from(bits) & ((1u32 << len) - 1));
        self.n += u32::from(len);
        while self.n >= 8 {
            let byte = (self.acc >> (self.n - 8)) as u8;
            self.out.push(byte);
            if byte == 0xFF {
                self.out.push(0x00);
            }
            self.n -= 8;
            self.acc &= (1u32 << self.n) - 1;
        }
    }

    fn flush(&mut self) {
        if self.n > 0 {
            let pad = 8 - self.n as u8;
            self.put((1u16 << pad) - 1, pad);
        }
    }
}

/// Number of bits needed for `v` (JPEG "category").
fn category(v: i32) -> u8 {
    (32 - v.unsigned_abs().leading_zeros()) as u8
}

/// The bits written after a category code: `v` for positive, `v - 1` (low bits) for negative.
fn magnitude_bits(v: i32, cat: u8) -> u16 {
    if v >= 0 { v as u16 } else { (v - 1) as u16 & ((1u16 << cat) - 1) }
}

/// Forward DCT of a level-shifted 8×8 block (natural order in and out).
fn fdct(block: &[f32; 64], cos: &[[f32; 8]; 8]) -> [f32; 64] {
    // Rows then columns (separable).
    let mut tmp = [0f32; 64];
    for y in 0..8 {
        for u in 0..8 {
            let mut s = 0.0;
            for x in 0..8 {
                s += block[y * 8 + x] * cos[u][x];
            }
            tmp[y * 8 + u] = s;
        }
    }
    let mut out = [0f32; 64];
    for u in 0..8 {
        for v in 0..8 {
            let mut s = 0.0;
            for y in 0..8 {
                s += tmp[y * 8 + u] * cos[v][y];
            }
            out[v * 8 + u] = s;
        }
    }
    out
}

struct Encoder {
    bits: BitWriter,
    zz: [usize; 64],
    cos: [[f32; 8]; 8],
}

impl Encoder {
    fn block(&mut self, block: &[f32; 64], q: &[u16; 64], dc: &Huffman, ac: &Huffman, pred: &mut i32) {
        let coef = fdct(block, &self.cos);
        // Zig-zag order, clamped to the baseline range (categories ≤ 11 for DC differences,
        // ≤ 10 for AC).
        let quant: [i32; 64] =
            self.zz.map(|i| ((coef[i] / f32::from(q[i])).round() as i32).clamp(-1023, 1023));
        // DC: difference to the previous block of the same component.
        let diff = quant[0] - *pred;
        *pred = quant[0];
        let cat = category(diff);
        let (code, len) = dc.codes[cat as usize];
        self.bits.put(code, len);
        self.bits.put(magnitude_bits(diff, cat), cat);
        // AC: run-length coded zig-zag sequence.
        let mut run = 0u8;
        for &v in &quant[1..] {
            if v == 0 {
                run += 1;
                continue;
            }
            while run >= 16 {
                let (code, len) = ac.codes[0xF0];
                self.bits.put(code, len);
                run -= 16;
            }
            let cat = category(v);
            let (code, len) = ac.codes[((run << 4) | cat) as usize];
            self.bits.put(code, len);
            self.bits.put(magnitude_bits(v, cat), cat);
            run = 0;
        }
        if run > 0 {
            let (code, len) = ac.codes[0x00];
            self.bits.put(code, len);
        }
    }
}

fn segment(out: &mut Vec<u8>, marker: u8, payload: &[u8]) {
    out.extend_from_slice(&[0xFF, marker]);
    out.extend_from_slice(&((payload.len() + 2) as u16).to_be_bytes());
    out.extend_from_slice(payload);
}

/// Encode an image as a baseline JPEG (JFIF). Transparent pixels are composited over white.
/// `quality` is 1–100 (85 is a good default for thumbnails).
pub fn encode_jpeg(image: &RgbaImage, quality: u8) -> Result<Vec<u8>> {
    let (w, h) = (image.width as usize, image.height as usize);
    if w == 0 || h == 0 || w > 65_535 || h > 65_535 || image.data.len() != w * h * 4 {
        return Err(Error::Invalid("image buffer does not match its size (or is too large for JPEG)".into()));
    }
    // Colour conversion (JFIF), full resolution.
    let mut ycc = vec![[0f32; 3]; w * h];
    for (i, p) in image.data.as_chunks::<4>().0.iter().enumerate() {
        let a = f32::from(p[3]) / 255.0;
        let c = |v: u8| f32::from(v) * a + 255.0 * (1.0 - a);
        let (r, g, b) = (c(p[0]), c(p[1]), c(p[2]));
        ycc[i] = [
            0.299 * r + 0.587 * g + 0.114 * b,
            -0.168_736 * r - 0.331_264 * g + 0.5 * b + 128.0,
            0.5 * r - 0.418_688 * g - 0.081_312 * b + 128.0,
        ];
    }
    let px = |x: usize, y: usize| ycc[y.min(h - 1) * w + x.min(w - 1)];

    let q_luma = scaled(&Q_LUMA, quality);
    let q_chroma = scaled(&Q_CHROMA, quality);
    let zz = zigzag();
    let mut cos = [[0f32; 8]; 8];
    for (u, row) in cos.iter_mut().enumerate() {
        let cu = if u == 0 { std::f32::consts::FRAC_1_SQRT_2 } else { 1.0 };
        for (x, c) in row.iter_mut().enumerate() {
            *c = 0.5 * cu * ((2 * x + 1) as f32 * u as f32 * std::f32::consts::PI / 16.0).cos();
        }
    }

    let mut out = Vec::with_capacity(w * h / 4);
    out.extend_from_slice(&[0xFF, 0xD8]);
    segment(&mut out, 0xE0, &[b'J', b'F', b'I', b'F', 0, 1, 1, 0, 0, 1, 0, 1, 0, 0]);
    let mut dqt = Vec::with_capacity(130);
    for (id, table) in [(0u8, &q_luma), (1, &q_chroma)] {
        dqt.push(id);
        dqt.extend(zz.iter().map(|&i| table[i] as u8));
    }
    segment(&mut out, 0xDB, &dqt);
    let mut sof = vec![8];
    sof.extend_from_slice(&(h as u16).to_be_bytes());
    sof.extend_from_slice(&(w as u16).to_be_bytes());
    sof.extend_from_slice(&[3, 1, 0x22, 0, 2, 0x11, 1, 3, 0x11, 1]);
    segment(&mut out, 0xC0, &sof);
    let mut dht = Vec::new();
    for (class_id, bits, values) in [
        (0x00u8, &DC_LUMA_BITS, &DC_VALUES[..]),
        (0x10, &AC_LUMA_BITS, &AC_LUMA_VALUES[..]),
        (0x01, &DC_CHROMA_BITS, &DC_VALUES[..]),
        (0x11, &AC_CHROMA_BITS, &AC_CHROMA_VALUES[..]),
    ] {
        dht.push(class_id);
        dht.extend_from_slice(bits);
        dht.extend_from_slice(values);
    }
    segment(&mut out, 0xC4, &dht);
    segment(&mut out, 0xDA, &[3, 1, 0x00, 2, 0x11, 3, 0x11, 0, 63, 0]);

    let dc_l = Huffman::new(&DC_LUMA_BITS, &DC_VALUES);
    let ac_l = Huffman::new(&AC_LUMA_BITS, &AC_LUMA_VALUES);
    let dc_c = Huffman::new(&DC_CHROMA_BITS, &DC_VALUES);
    let ac_c = Huffman::new(&AC_CHROMA_BITS, &AC_CHROMA_VALUES);
    let mut enc = Encoder { bits: BitWriter { out, acc: 0, n: 0 }, zz, cos };
    let (mut pred_y, mut pred_cb, mut pred_cr) = (0i32, 0i32, 0i32);
    let mut block = [0f32; 64];
    for my in (0..h).step_by(16) {
        for mx in (0..w).step_by(16) {
            // Four luminance blocks.
            for (bx, by) in [(0, 0), (8, 0), (0, 8), (8, 8)] {
                for y in 0..8 {
                    for x in 0..8 {
                        block[y * 8 + x] = px(mx + bx + x, my + by + y)[0] - 128.0;
                    }
                }
                enc.block(&block, &q_luma, &dc_l, &ac_l, &mut pred_y);
            }
            // Chrominance, averaged over 2×2 pixels.
            for (c, q, pred) in [(1usize, &q_chroma, &mut pred_cb), (2, &q_chroma, &mut pred_cr)] {
                for y in 0..8 {
                    for x in 0..8 {
                        let (sx, sy) = (mx + 2 * x, my + 2 * y);
                        let s = px(sx, sy)[c] + px(sx + 1, sy)[c] + px(sx, sy + 1)[c] + px(sx + 1, sy + 1)[c];
                        block[y * 8 + x] = s / 4.0 - 128.0;
                    }
                }
                enc.block(&block, q, &dc_c, &ac_c, pred);
            }
        }
    }
    enc.bits.flush();
    let mut out = enc.bits.out;
    out.extend_from_slice(&[0xFF, 0xD9]);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tables_are_complete() {
        // Every (run, size) symbol plus EOB and ZRL appears exactly once in both AC tables.
        for values in [&AC_LUMA_VALUES, &AC_CHROMA_VALUES] {
            let mut seen = [false; 256];
            for &v in values.iter() {
                assert!(!seen[v as usize], "duplicate {v:#x}");
                seen[v as usize] = true;
            }
            for run in 0..16u8 {
                for size in 1..=10u8 {
                    assert!(seen[((run << 4) | size) as usize]);
                }
            }
            assert!(seen[0x00] && seen[0xF0]);
        }
        for bits in [&AC_LUMA_BITS, &AC_CHROMA_BITS] {
            assert_eq!(bits.iter().map(|&b| b as usize).sum::<usize>(), 162);
        }
        for bits in [&DC_LUMA_BITS, &DC_CHROMA_BITS] {
            assert_eq!(bits.iter().map(|&b| b as usize).sum::<usize>(), 12);
        }
        // Kraft: the codes fit (no code is all ones).
        for (bits, values) in [(&AC_LUMA_BITS, &AC_LUMA_VALUES[..]), (&DC_CHROMA_BITS, &DC_VALUES[..])] {
            let h = Huffman::new(bits, values);
            for &v in values {
                let (code, len) = h.codes[v as usize];
                assert!(len > 0 && u32::from(code) < (1u32 << len) - 1, "{v:#x}");
            }
        }
    }

    #[test]
    fn zigzag_order() {
        let z = zigzag();
        assert_eq!(&z[..10], &[0, 1, 8, 16, 9, 2, 3, 10, 17, 24]);
        assert_eq!(z[63], 63);
        let mut sorted = z;
        sorted.sort_unstable();
        assert_eq!(sorted.to_vec(), (0..64).collect::<Vec<_>>());
    }

    #[test]
    fn categories() {
        assert_eq!(category(0), 0);
        assert_eq!(category(1), 1);
        assert_eq!(category(-1), 1);
        assert_eq!(category(255), 8);
        assert_eq!(category(-1024), 11);
        assert_eq!(magnitude_bits(-1, 1), 0);
        assert_eq!(magnitude_bits(-3, 2), 0);
        assert_eq!(magnitude_bits(3, 2), 3);
    }
}
