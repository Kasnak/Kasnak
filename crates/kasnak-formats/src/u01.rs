//! Barudan U01 / FDR (Barudan multi-needle machines), read only.
//!
//! A 256-byte header — 128 ASCII `0` characters (`0x30`, the format's signature), then the
//! design extents (s16 little-endian: left, bottom, right, top, Y up), a record count and the
//! final position, zero padding — followed by 3-byte records from offset 0x100:
//!
//! ```text
//! byte 0  control: bit 7 always set, bit 6 = Y negative, bit 5 = X negative,
//!         bits 4..0 = function
//! byte 1  |dy| (0.1 mm, Y up)
//! byte 2  |dx| (0.1 mm)
//! ```
//!
//! Functions: 0 stitch, 1 jump, 2 / 3 fast stitch / jump, 4 / 5 slow stitch / jump, 6 and 7 trim
//! (T1 top thread, T2 the usual one), 8 stop (C00), 9..=17 select needle 1..9 (C01..C09: a colour
//! change when the needle differs), 18 end; 19..31 (groups, frame functions) carry no stitch
//! and are skipped. Function 24 is also accepted as the end. Each needle gets a distinct default
//! colour named "Needle n" (the format stores needles, not colours), so a needle used again
//! reads back with the same thread.
//!
//! The public description lists the record bytes once as control, X, Y and once (in its bit
//! diagram) as control, Y, X; the reader follows the bit diagram. Not written until a file is
//! checked on a machine (see `docs/formats/u01.md`).

use crate::common::{Builder, Cursor, ReadCtx, check_input_size, finish_pattern, parse_err};
use kasnak_core::{CmdKind, Result, StitchPattern, Thread};

/// Header size; records start here.
pub(crate) const HEADER_LEN: usize = 0x100;
/// Length of the `0` signature at the start of the header.
const SIGNATURE_LEN: usize = 0x80;
/// Most needles a U01 file can select (C01..C09).
pub(crate) const MAX_NEEDLES: u8 = 9;

/// True when the header starts with the 128-byte `0` signature.
pub(crate) fn sniff(bytes: &[u8]) -> bool {
    bytes.len() >= HEADER_LEN && bytes[..SIGNATURE_LEN].iter().all(|&b| b == b'0')
}

/// The thread shown for needle `n` (1-based; 0 = not selected in the file).
pub(crate) fn needle_thread(n: u8) -> Thread {
    let defaults = kasnak_threads::default_threads(MAX_NEEDLES as usize + 1);
    let mut t = defaults[n.min(MAX_NEEDLES) as usize].clone();
    if n > 0 {
        t.name = format!("Needle {n}");
    }
    t
}

/// Read a U01 file.
pub(crate) fn read(bytes: &[u8], ctx: &mut ReadCtx) -> Result<StitchPattern> {
    check_input_size(bytes)?;
    if bytes.len() < HEADER_LEN {
        return Err(parse_err("U01 file is shorter than its 256-byte header"));
    }
    let mut b = Builder::new(0.1, true);
    // Needle of every colour block (slot), in order.
    let mut needles: Vec<u8> = Vec::new();
    let records = read_records(bytes, &mut b, &mut needles, ctx);
    ctx.recover(records, "stitch data cut short")?;
    ctx.push_end(&mut b)?;
    if needles.is_empty() {
        needles.push(0);
    }
    let threads = needles.iter().map(|&n| needle_thread(n)).collect();
    Ok(finish_pattern(b.into_commands(), Some(threads), String::new()))
}

fn read_records(bytes: &[u8], b: &mut Builder, needles: &mut Vec<u8>, ctx: &mut ReadCtx) -> Result<()> {
    let mut c = Cursor::at(bytes, HEADER_LEN)?;
    let mut moved = false;
    let mut ended = false;
    while c.remaining() >= 3 {
        let ctrl = c.u8()?;
        let ay = c.u8()? as i64;
        let ax = c.u8()? as i64;
        let dy = if ctrl & 0x40 != 0 { -ay } else { ay };
        let dx = if ctrl & 0x20 != 0 { -ax } else { ax };
        let travel =
            |b: &mut Builder| if dx != 0 || dy != 0 { b.move_rel(dx, dy, CmdKind::Jump) } else { Ok(()) };
        match ctrl & 0x1F {
            0 | 2 | 4 => {
                b.move_rel(dx, dy, CmdKind::Stitch)?;
                moved = true;
            }
            1 | 3 | 5 => {
                b.move_rel(dx, dy, CmdKind::Jump)?;
                moved |= dx != 0 || dy != 0;
            }
            6 | 7 => {
                b.push(CmdKind::Trim)?;
                travel(b)?;
            }
            8 => {
                // Stop: a new block with the same needle (read back as `Stop`).
                if needles.is_empty() {
                    needles.push(0);
                }
                b.push(CmdKind::ColorChange)?;
                needles.push(*needles.last().unwrap_or(&0));
                travel(b)?;
            }
            f @ 9..=17 => {
                let n = f - 8;
                match needles.last() {
                    // The first needle selection names the first block's needle, unless the
                    // file sewed before selecting one.
                    None if !moved => needles.push(n),
                    Some(&cur) if cur == n => {}
                    last => {
                        if last.is_none() {
                            needles.push(0);
                        }
                        b.push(CmdKind::ColorChange)?;
                        needles.push(n);
                    }
                }
                travel(b)?;
            }
            18 | 24 => {
                ended = true;
                break;
            }
            f => {
                if (19..=23).contains(&f) || f == 31 {
                    // Groups, frame functions, rewind: no stitch.
                } else {
                    ctx.warn(format!("unknown function {f} at offset {} skipped", c.pos() - 3));
                }
                travel(b)?;
            }
        }
    }
    if !ended {
        if c.remaining() > 0 {
            ctx.warn(format!("the file ends inside a record ({} bytes ignored)", c.remaining()));
        }
        ctx.warn("the file has no end record (it may be truncated)");
    }
    Ok(())
}
