//! Melco EXP (expanded).
//!
//! No header. Two-byte records `dx dy` (signed, 0.1 mm, Y up, ±127). A first byte of 0x80 is
//! an escape: the second byte is a command and two more bytes `dx dy` follow:
//! `80 01` color change / stop, `80 04` jump (move), `80 02` stitch, `80 80` trim (read
//! only). The file ends at end of data. See `docs/formats/exp.md`.

use crate::WriteOptions;
use crate::common::{Builder, Cursor, FormatSpec, Op, check_input_size, finish_pattern, parse_err, prepare};
use kasnak_core::{CmdKind, MachineProfile, Result, StitchPattern};

pub(crate) const SPEC: FormatSpec = FormatSpec {
    max_stitch_axis: 127,
    max_jump_axis: 127,
    y_up: true,
    // No reliably documented trim code (0x80 0x80 is described both as trim and as end):
    // trims in Command mode are dropped; TrimMode::Jumps still writes jump sequences.
    native_trim: false,
    fallback_trim_jumps: 0,
};

const ESC: u8 = 0x80;
const CMD_COLOR: u8 = 0x01;
const CMD_STITCH: u8 = 0x02;
const CMD_JUMP: u8 = 0x04;
const CMD_TRIM: u8 = 0x80;

/// Read an EXP file.
pub(crate) fn read(bytes: &[u8]) -> Result<StitchPattern> {
    check_input_size(bytes)?;
    let mut c = Cursor::new(bytes);
    let mut b = Builder::new(0.1, true);
    while c.remaining() >= 2 {
        let x = c.u8()?;
        let y = c.u8()?;
        if x != ESC {
            b.move_rel(x as i8 as i64, y as i8 as i64, CmdKind::Stitch)?;
            continue;
        }
        // Command: two parameter bytes follow (missing parameters at EOF are treated as 0).
        let (px, py) = if c.remaining() >= 2 {
            (c.i8()? as i64, c.i8()? as i64)
        } else {
            c.skip(c.remaining())?;
            (0, 0)
        };
        match y {
            CMD_COLOR => {
                b.push(CmdKind::ColorChange)?;
                if px != 0 || py != 0 {
                    b.move_rel(px, py, CmdKind::Jump)?;
                }
            }
            CMD_JUMP => b.move_rel(px, py, CmdKind::Jump)?,
            CMD_STITCH => b.move_rel(px, py, CmdKind::Stitch)?,
            CMD_TRIM => b.push(CmdKind::Trim)?,
            // Unknown commands: keep the move so positions stay consistent.
            _ => {
                if px != 0 || py != 0 {
                    b.move_rel(px, py, CmdKind::Jump)?;
                }
            }
        }
    }
    b.push(CmdKind::End)?;
    Ok(finish_pattern(b.into_commands(), None, String::new()))
}

fn byte(v: i64) -> u8 {
    debug_assert!((-127..=127).contains(&v));
    v as i8 as u8
}

/// Write an EXP file.
pub(crate) fn write(
    pattern: &StitchPattern,
    machine: &MachineProfile,
    _opts: &WriteOptions,
) -> Result<Vec<u8>> {
    let prep = prepare(pattern, machine, &SPEC)?;
    let mut out = Vec::new();
    let mut cur = (0i64, 0i64);
    for (k, slot) in prep.slots.iter().enumerate() {
        if k > 0 {
            out.extend_from_slice(&[ESC, CMD_COLOR, 0, 0]);
        }
        for op in &slot.ops {
            match *op {
                Op::Stitch(x, y) => {
                    out.extend_from_slice(&[byte(x - cur.0), byte(y - cur.1)]);
                    cur = (x, y);
                }
                Op::Jump(x, y) => {
                    out.extend_from_slice(&[ESC, CMD_JUMP, byte(x - cur.0), byte(y - cur.1)]);
                    cur = (x, y);
                }
                Op::Trim => {}
            }
        }
    }
    if out.len() > crate::common::MAX_INPUT_BYTES {
        return Err(parse_err("EXP output too large"));
    }
    Ok(out)
}

/// Heuristic EXP detection (EXP has no magic), used only after magic bytes and the file
/// extension: an even number of bytes that is not plain text, every escape uses a known command
/// and at least one command is present, at least two stitch records of which 80 % are short
/// (both offsets within ±10 mm, as in real designs; random bytes rarely are), and the simulated
/// design stays within ±1 m.
pub(crate) fn sniff(bytes: &[u8]) -> bool {
    if bytes.len() < 8 || !bytes.len().is_multiple_of(2) {
        return false;
    }
    let printable =
        bytes.iter().filter(|b| (0x20..0x7f).contains(*b) || matches!(b, b'\r' | b'\n' | b'\t')).count();
    if printable * 100 >= bytes.len() * 95 {
        return false;
    }
    const LIMIT: i64 = 10_000;
    const SHORT: i64 = 100;
    let mut stitches = 0usize;
    let mut short = 0usize;
    let (mut x, mut y) = (0i64, 0i64);
    let mut i = 0;
    let mut nonzero = false;
    let mut commands = 0;
    while i + 1 < bytes.len() {
        let (dx, dy) = if bytes[i] == ESC {
            if !matches!(bytes[i + 1], CMD_COLOR | CMD_STITCH | CMD_JUMP | CMD_TRIM) || i + 3 >= bytes.len() {
                return false;
            }
            commands += 1;
            i += 4;
            (bytes[i - 2] as i8 as i64, bytes[i - 1] as i8 as i64)
        } else {
            i += 2;
            let d = (bytes[i - 2] as i8 as i64, bytes[i - 1] as i8 as i64);
            stitches += 1;
            if d.0.abs() <= SHORT && d.1.abs() <= SHORT {
                short += 1;
            }
            d
        };
        nonzero |= dx != 0 || dy != 0;
        x += dx;
        y += dy;
        if x.abs() > LIMIT || y.abs() > LIMIT {
            return false;
        }
    }
    i == bytes.len() && nonzero && commands > 0 && stitches >= 2 && short * 10 >= stitches * 8
}
