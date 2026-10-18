//! Janome SEW (older Janome / Elna / Kenmore home machines), read only.
//!
//! Little-endian header: colour count (u16, at most 12) at 0, then 12 u16 Janome thread codes
//! (the same 1-based codes as JEF, zero-padded) at 2, 12 unknown u16 at 0x1A, 12 stitch counts
//! per colour at 0x32, monochrome machine previews from 0x4A, and the stitch data at the fixed
//! offset 0x1D78. The stitch data uses the JEF encoding: `dx dy` signed bytes (0.1 mm, Y up,
//! ±12.7 mm); `80 01` next colour, `80 02 dx dy` move (a zero move is a trim), `80 10` end.
//!
//! Public descriptions disagree on whether `80 01` carries a displacement (JEF writes
//! `80 01 00 00`): the reader takes the two-byte form and skips a following `00 00` (a
//! zero-length stitch right after a colour change would be meaningless), which reads both forms
//! with consistent positions. Not written: the previews and the unknown table are not
//! documented well enough to produce files machines are known to accept. See
//! `docs/formats/sew.md`.

use crate::common::{Builder, Cursor, ReadCtx, check_input_size, finish_pattern, parse_err};
use kasnak_core::{CmdKind, Result, StitchPattern, Thread};

/// Fixed offset of the stitch data.
pub(crate) const STITCH_OFFSET: usize = 0x1D78;
/// Colour slots in the header.
pub(crate) const MAX_COLORS: usize = 12;
const ESC: u8 = 0x80;

/// Read a SEW file.
pub(crate) fn read(bytes: &[u8], ctx: &mut ReadCtx) -> Result<StitchPattern> {
    check_input_size(bytes)?;
    let mut c = Cursor::new(bytes);
    let mut colors = c.u16_le()? as usize;
    if colors > MAX_COLORS {
        if !ctx.lenient {
            return Err(parse_err(format!("SEW colour count {colors} is more than {MAX_COLORS}")));
        }
        ctx.warn(format!(
            "colour count {colors} is more than {MAX_COLORS}; the first {MAX_COLORS} were used"
        ));
        colors = MAX_COLORS;
    }
    let mut threads: Vec<Thread> = Vec::with_capacity(colors);
    for _ in 0..colors {
        let code = c.u16_le()?;
        threads.push(crate::jef::jef_thread_or_unknown(code as u32));
    }
    if bytes.len() < STITCH_OFFSET {
        return Err(parse_err(format!(
            "SEW file has no stitch data (it is {} bytes; stitches start at {STITCH_OFFSET})",
            bytes.len()
        )));
    }
    let mut b = Builder::new(0.1, true);
    let records = read_records(bytes, &mut b, ctx);
    ctx.recover(records, "stitch data cut short")?;
    ctx.push_end(&mut b)?;
    Ok(finish_pattern(b.into_commands(), Some(threads), String::new()))
}

fn read_records(bytes: &[u8], b: &mut Builder, ctx: &mut ReadCtx) -> Result<()> {
    let mut c = Cursor::at(bytes, STITCH_OFFSET)?;
    let mut ended = false;
    while c.remaining() >= 2 {
        let x = c.u8()?;
        let y = c.u8()?;
        if x != ESC {
            b.move_rel(x as i8 as i64, y as i8 as i64, CmdKind::Stitch)?;
            continue;
        }
        match y {
            0x10 => {
                ended = true;
                break;
            }
            0x01 => {
                b.push(CmdKind::ColorChange)?;
                if c.peek(2) == Some(&[0, 0][..]) {
                    c.skip(2)?;
                }
            }
            _ => {
                let (px, py) = if c.remaining() >= 2 { (c.i8()? as i64, c.i8()? as i64) } else { break };
                if y != 0x02 {
                    ctx.warn(format!("unknown command 0x{y:02X} at offset {} read as a move", c.pos() - 4));
                }
                if y == 0x02 && px == 0 && py == 0 {
                    b.push(CmdKind::Trim)?;
                } else if px != 0 || py != 0 {
                    b.move_rel(px, py, CmdKind::Jump)?;
                }
            }
        }
    }
    if !ended {
        ctx.warn("the stitch data has no end marker (the file may be truncated)");
    }
    Ok(())
}
