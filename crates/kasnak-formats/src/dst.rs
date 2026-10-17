//! Tajima DST.
//!
//! Layout: a 512-byte ASCII header (`LA:`, `ST:`, `CO:`, extents, `AX/AY/MX/MY`, `PD:`, each
//! field terminated by CR, then 0x1A and space padding) followed by 3-byte records. Each
//! record holds a relative move of up to ±121 units (0.1 mm) per axis in balanced ternary
//! (digits 1, 3, 9, 27, 81) and two control bits (jump; jump + stop = color change). The file
//! Y axis points up. `00 00 F3` ends the design. See `docs/formats/dst.md`.

use crate::WriteOptions;
use crate::common::{
    Builder, Cursor, DST_TRIM_JUMP_RUN, FormatSpec, Op, ascii_field, ascii_name, check_input_size,
    finish_pattern, parse_err, prepare,
};
use kasnak_core::{CmdKind, MachineProfile, Result, StitchPattern};

pub(crate) const HEADER_LEN: usize = 512;
/// Largest offset of one record per axis (1 + 3 + 9 + 27 + 81).
pub(crate) const MAX_STEP: i64 = 121;

pub(crate) const SPEC: FormatSpec = FormatSpec {
    max_stitch_axis: MAX_STEP,
    max_jump_axis: MAX_STEP,
    y_up: true,
    native_trim: false,
    // TrimMode::Command on DST: the common "3 consecutive jumps" trim.
    fallback_trim_jumps: 3,
};

/// Bit positions of the balanced-ternary digits, per byte: `(byte, plus_bit, minus_bit)` for
/// the digit values 1, 3, 9, 27, 81.
const X_BITS: [(usize, u8, u8); 5] = [(0, 0, 1), (1, 0, 1), (0, 2, 3), (1, 2, 3), (2, 2, 3)];
const Y_BITS: [(usize, u8, u8); 5] = [(0, 7, 6), (1, 7, 6), (0, 5, 4), (1, 5, 4), (2, 5, 4)];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Rec {
    Stitch,
    Jump,
    ColorChange,
}

/// Balanced-ternary digits (-1, 0, 1) of `v` for 1, 3, 9, 27, 81. `v` must be within ±121.
fn ternary(v: i64) -> [i8; 5] {
    let mut d = [0i8; 5];
    let mut v = v;
    for digit in &mut d {
        let r = v.rem_euclid(3);
        let t = match r {
            0 => 0,
            1 => 1,
            _ => -1,
        };
        *digit = t as i8;
        v = (v - t) / 3;
    }
    debug_assert_eq!(v, 0, "value out of range for one DST record");
    d
}

fn encode(dx: i64, dy: i64, rec: Rec) -> [u8; 3] {
    let mut b = [0u8, 0u8, 0x03u8];
    for (digits, bits) in [(ternary(dx), &X_BITS), (ternary(dy), &Y_BITS)] {
        for (d, &(byte, plus, minus)) in digits.iter().zip(bits.iter()) {
            match d {
                1 => b[byte] |= 1 << plus,
                -1 => b[byte] |= 1 << minus,
                _ => {}
            }
        }
    }
    match rec {
        Rec::Stitch => {}
        Rec::Jump => b[2] |= 0x80,
        Rec::ColorChange => b[2] |= 0xC0,
    }
    b
}

fn decode(b: [u8; 3]) -> (i64, i64) {
    const W: [i64; 5] = [1, 3, 9, 27, 81];
    let mut x = 0;
    let mut y = 0;
    for (i, &(byte, plus, minus)) in X_BITS.iter().enumerate() {
        if b[byte] & (1 << plus) != 0 {
            x += W[i];
        }
        if b[byte] & (1 << minus) != 0 {
            x -= W[i];
        }
    }
    for (i, &(byte, plus, minus)) in Y_BITS.iter().enumerate() {
        if b[byte] & (1 << plus) != 0 {
            y += W[i];
        }
        if b[byte] & (1 << minus) != 0 {
            y -= W[i];
        }
    }
    (x, y)
}

fn is_end(b: [u8; 3]) -> bool {
    // Both ±81 Y bits and both control bits set: impossible as a move, used as END.
    b[2] & 0xF0 == 0xF0
}

/// Read a DST file.
pub(crate) fn read(bytes: &[u8]) -> Result<StitchPattern> {
    check_input_size(bytes)?;
    if bytes.len() < HEADER_LEN {
        return Err(parse_err("DST file is shorter than its 512-byte header"));
    }
    let name = if bytes.starts_with(b"LA:") { ascii_field(&bytes[3..19]) } else { String::new() };
    let mut cur = Cursor::at(bytes, HEADER_LEN)?;
    let mut b = Builder::new(0.1, true);
    let mut cmds_tmp: Vec<(Rec, i64, i64)> = Vec::new();
    while cur.remaining() >= 3 {
        let r = cur.bytes(3)?;
        let rec = [r[0], r[1], r[2]];
        if is_end(rec) {
            break;
        }
        let (dx, dy) = decode(rec);
        let kind = match rec[2] & 0xC0 {
            0xC0 => Rec::ColorChange,
            0x80 => Rec::Jump,
            // 0x40 alone is the sequin mode toggle; treat it as a plain move (jump).
            0x40 => Rec::Jump,
            _ => Rec::Stitch,
        };
        cmds_tmp.push((kind, dx, dy));
        if cmds_tmp.len() > crate::common::MAX_COMMANDS {
            return Err(parse_err("too many DST records"));
        }
    }
    // Convert records to commands; a run of >= DST_TRIM_JUMP_RUN consecutive jumps is the
    // machine's trim signal: emit Trim at the start of the run and one jump to its end.
    let mut i = 0;
    while i < cmds_tmp.len() {
        let (kind, dx, dy) = cmds_tmp[i];
        match kind {
            Rec::Stitch => b.move_rel(dx, dy, CmdKind::Stitch)?,
            Rec::ColorChange => {
                b.push(CmdKind::ColorChange)?;
                if dx != 0 || dy != 0 {
                    b.move_rel(dx, dy, CmdKind::Jump)?;
                }
            }
            Rec::Jump => {
                let mut j = i;
                let (mut sx, mut sy) = (0i64, 0i64);
                while j < cmds_tmp.len() && cmds_tmp[j].0 == Rec::Jump {
                    sx += cmds_tmp[j].1;
                    sy += cmds_tmp[j].2;
                    j += 1;
                }
                if j - i >= DST_TRIM_JUMP_RUN {
                    b.push(CmdKind::Trim)?;
                    if sx != 0 || sy != 0 {
                        b.move_rel(sx, sy, CmdKind::Jump)?;
                    }
                } else {
                    for &(_, dx, dy) in &cmds_tmp[i..j] {
                        b.move_rel(dx, dy, CmdKind::Jump)?;
                    }
                }
                i = j;
                continue;
            }
        }
        i += 1;
    }
    b.push(CmdKind::End)?;
    Ok(finish_pattern(b.into_commands(), None, name))
}

/// Write a DST file.
pub(crate) fn write(
    pattern: &StitchPattern,
    machine: &MachineProfile,
    opts: &WriteOptions,
) -> Result<Vec<u8>> {
    let prep = prepare(pattern, machine, &SPEC)?;
    let mut body: Vec<u8> = Vec::new();
    let mut records = 0usize;
    let mut color_changes = 0usize;
    let mut cur = (0i64, 0i64);
    for (k, slot) in prep.slots.iter().enumerate() {
        if k > 0 {
            body.extend_from_slice(&encode(0, 0, Rec::ColorChange));
            records += 1;
            color_changes += 1;
        }
        for op in &slot.ops {
            let (rec, x, y) = match *op {
                Op::Stitch(x, y) => (Rec::Stitch, x, y),
                Op::Jump(x, y) => (Rec::Jump, x, y),
                Op::Trim => continue, // never produced for DST (no native trim)
            };
            body.extend_from_slice(&encode(x - cur.0, y - cur.1, rec));
            records += 1;
            cur = (x, y);
        }
    }
    body.extend_from_slice(&[0x00, 0x00, 0xF3]);

    let bounds =
        prep.bounds(true).unwrap_or(crate::common::Bounds { min_x: 0, min_y: 0, max_x: 0, max_y: 0 });
    let name = opts.name.as_deref().unwrap_or(&pattern.name);
    let mut name = ascii_name(name, 8);
    if name.is_empty() {
        name = "Untitled".into();
    }
    let (ax, ay) = prep.end_position();
    let mut h = String::with_capacity(HEADER_LEN);
    h.push_str(&format!("LA:{name:<16}\r"));
    h.push_str(&format!("ST:{:>7}\r", records.min(9_999_999)));
    h.push_str(&format!("CO:{:>3}\r", color_changes.min(999)));
    h.push_str(&format!("+X:{:>5}\r", bounds.max_x.max(0)));
    h.push_str(&format!("-X:{:>5}\r", (-bounds.min_x).max(0)));
    h.push_str(&format!("+Y:{:>5}\r", bounds.max_y.max(0)));
    h.push_str(&format!("-Y:{:>5}\r", (-bounds.min_y).max(0)));
    let signed = |v: i64| format!("{}{:>5}", if v < 0 { '-' } else { '+' }, v.abs());
    h.push_str(&format!("AX:{}\r", signed(ax)));
    h.push_str(&format!("AY:{}\r", signed(ay)));
    h.push_str("MX:+    0\r");
    h.push_str("MY:+    0\r");
    h.push_str("PD:******\r");
    let mut out = h.into_bytes();
    out.push(0x1A);
    out.resize(HEADER_LEN, b' ');
    out.extend_from_slice(&body);
    Ok(out)
}

/// True when the bytes look like a DST file (header label field).
pub(crate) fn sniff(bytes: &[u8]) -> bool {
    bytes.len() >= HEADER_LEN && bytes.starts_with(b"LA:")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ternary_roundtrip_all_values() {
        for dx in -MAX_STEP..=MAX_STEP {
            for dy in [-MAX_STEP, -40, -1, 0, 1, 13, MAX_STEP] {
                let b = encode(dx, dy, Rec::Stitch);
                assert_eq!(decode(b), (dx, dy));
                assert!(!is_end(b));
                assert_eq!(b[2] & 0x03, 0x03);
                let j = encode(dx, dy, Rec::Jump);
                assert_eq!(decode(j), (dx, dy));
                assert_eq!(j[2] & 0xC0, 0x80);
            }
        }
    }

    #[test]
    fn known_bit_positions() {
        assert_eq!(encode(1, 0, Rec::Stitch), [0x01, 0x00, 0x03]);
        assert_eq!(encode(-1, 0, Rec::Stitch), [0x02, 0x00, 0x03]);
        assert_eq!(encode(0, 1, Rec::Stitch), [0x80, 0x00, 0x03]);
        assert_eq!(encode(0, -1, Rec::Stitch), [0x40, 0x00, 0x03]);
        assert_eq!(encode(81, 0, Rec::Stitch), [0x00, 0x00, 0x07]);
        assert_eq!(encode(0, -81, Rec::Stitch), [0x00, 0x00, 0x13]);
        assert_eq!(encode(0, 0, Rec::ColorChange), [0x00, 0x00, 0xC3]);
        assert_eq!(encode(0, 0, Rec::Jump), [0x00, 0x00, 0x83]);
        assert!(is_end([0x00, 0x00, 0xF3]));
    }
}
