//! Janome JEF.
//!
//! Little-endian header: stitch offset (`0x74 + 8 × colors`), flags (0x14), 14-char date,
//! color count, point count (stitch bytes / 2), hoop code, design extents from the hoop
//! centre, four hoop-edge blocks, then per color a palette index (u32) and a thread type
//! (u32, 0x0D). Stitch data: `dx dy` signed bytes (0.1 mm, Y up, ±127); escape `0x80` + code:
//! `01` color change, `02` jump (a zero jump is a trim), `10` end. See `docs/formats/jef.md`.

use crate::common::{
    Bounds, Builder, Cursor, FormatSpec, Op, ReadCtx, check_input_size, finish_pattern, parse_err, prepare,
};
use crate::{Timestamp, WriteOptions, palette_index};
use kasnak_core::{CmdKind, MachineProfile, Result, StitchPattern, Thread};

pub(crate) const SPEC: FormatSpec = FormatSpec {
    max_stitch_axis: 127,
    max_jump_axis: 127,
    y_up: true,
    native_trim: true,
    fallback_trim_jumps: 0,
};

const HEADER_FIXED: usize = 0x74;
const ESC: u8 = 0x80;
const CMD_COLOR: u8 = 0x01;
const CMD_JUMP: u8 = 0x02;
const CMD_END: u8 = 0x10;
/// Thread type written for every color (value seen in all public descriptions).
const THREAD_TYPE: u32 = 0x0D;
/// Upper bound on the color count accepted by the reader.
const MAX_COLORS: u32 = 10_000;

/// JEF hoop codes with their sewing field (width, height) in 0.1 mm, smallest first.
const HOOPS: [(u32, i64, i64); 5] =
    [(1, 500, 500), (0, 1100, 1100), (3, 1260, 1100), (2, 1400, 2000), (4, 2000, 2000)];

/// Read a JEF file.
pub(crate) fn read(bytes: &[u8], ctx: &mut ReadCtx) -> Result<StitchPattern> {
    check_input_size(bytes)?;
    let mut c = Cursor::new(bytes);
    let mut stitch_offset = c.u32_le()? as usize;
    c.seek(0x18)?;
    let mut colors = c.u32_le()?;
    let offset_ok = |o: usize| (HEADER_FIXED..=bytes.len()).contains(&o);
    if colors > MAX_COLORS {
        if !(ctx.lenient && offset_ok(stitch_offset)) {
            return Err(parse_err(format!("JEF color count {colors} is implausible")));
        }
        let fit = ((stitch_offset - HEADER_FIXED) / 8) as u32;
        ctx.warn(format!("colour count {colors} is implausible; {fit} colours fit before the stitch data"));
        colors = fit;
    }
    if !offset_ok(stitch_offset) {
        let derived = HEADER_FIXED + 8 * colors as usize;
        if !(ctx.lenient && offset_ok(derived)) {
            return Err(parse_err(format!("JEF stitch offset {stitch_offset} is invalid")));
        }
        ctx.warn(format!(
            "stitch data offset {stitch_offset} is invalid; using {derived} from the colour count"
        ));
        stitch_offset = derived;
    }
    // Palette indices: as many as fit before the stitch data.
    let mut threads = Vec::new();
    c.seek(HEADER_FIXED)?;
    for _ in 0..colors {
        if c.pos() + 4 > stitch_offset {
            break;
        }
        let idx = c.u32_le()?;
        threads.push(jef_thread_or_unknown(idx));
    }

    let mut b = Builder::new(0.1, true);
    let records = read_records(bytes, stitch_offset, &mut b, ctx);
    ctx.recover(records, "stitch data cut short")?;
    ctx.push_end(&mut b)?;
    Ok(finish_pattern(b.into_commands(), Some(threads), String::new()))
}

fn read_records(bytes: &[u8], stitch_offset: usize, b: &mut Builder, ctx: &mut ReadCtx) -> Result<()> {
    let mut c = Cursor::at(bytes, stitch_offset)?;
    let mut ended = false;
    while c.remaining() >= 2 {
        let x = c.u8()?;
        let y = c.u8()?;
        if x != ESC {
            b.move_rel(x as i8 as i64, y as i8 as i64, CmdKind::Stitch)?;
            continue;
        }
        if y == CMD_END {
            ended = true;
            break;
        }
        let (px, py) = if c.remaining() >= 2 { (c.i8()? as i64, c.i8()? as i64) } else { break };
        match y {
            CMD_COLOR => {
                b.push(CmdKind::ColorChange)?;
                if px != 0 || py != 0 {
                    b.move_rel(px, py, CmdKind::Jump)?;
                }
            }
            CMD_JUMP => {
                if px == 0 && py == 0 {
                    b.push(CmdKind::Trim)?;
                } else {
                    b.move_rel(px, py, CmdKind::Jump)?;
                }
            }
            other => {
                ctx.warn(format!("unknown command 0x{other:02X} at offset {} read as a move", c.pos() - 4));
                if px != 0 || py != 0 {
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

pub(crate) fn jef_thread_or_unknown(idx: u32) -> Thread {
    kasnak_threads::jef_thread(idx).unwrap_or_else(|| {
        let mut t = Thread::new(kasnak_core::Rgb::new(0, 0, 0), format!("Unknown ({idx})"));
        t.brand = Some(kasnak_threads::JEF_BRAND.into());
        t.code = Some(idx.to_string());
        t
    })
}

fn byte(v: i64) -> u8 {
    debug_assert!((-127..=127).contains(&v));
    v as i8 as u8
}

/// Design extents from the hoop centre (left, top, right, bottom), 0.1 mm, all measured as
/// distances from the centre (positive when the design extends to that side).
fn extents(b: &Bounds) -> [i64; 4] {
    // File units are Y up: top = max_y, bottom = -min_y.
    [-b.min_x, b.max_y, b.max_x, -b.min_y]
}

fn fits(ext: &[i64; 4], w: i64, h: i64) -> bool {
    ext[0] <= w / 2 && ext[2] <= w / 2 && ext[1] <= h / 2 && ext[3] <= h / 2
}

/// Hoop code for a design: the smallest standard hoop that holds it (the largest if none).
pub(crate) fn hoop_code(ext: &[i64; 4]) -> u32 {
    HOOPS.iter().find(|&&(_, w, h)| fits(ext, w, h)).map(|h| h.0).unwrap_or(4)
}

fn edge_block(ext: &[i64; 4], w: i64, h: i64) -> [i32; 4] {
    if fits(ext, w, h) {
        [(w / 2 - ext[0]) as i32, (h / 2 - ext[1]) as i32, (w / 2 - ext[2]) as i32, (h / 2 - ext[3]) as i32]
    } else {
        [-1; 4]
    }
}

/// Write a JEF file.
pub(crate) fn write(
    pattern: &StitchPattern,
    machine: &MachineProfile,
    opts: &WriteOptions,
) -> Result<Vec<u8>> {
    let prep = prepare(pattern, machine, &SPEC)?;
    let palette = kasnak_threads::jef_palette();

    // Stitch data.
    let mut data = Vec::new();
    let mut cur = (0i64, 0i64);
    for (k, slot) in prep.slots.iter().enumerate() {
        if k > 0 {
            data.extend_from_slice(&[ESC, CMD_COLOR, 0, 0]);
        }
        for op in &slot.ops {
            match *op {
                Op::Stitch(x, y) => {
                    data.extend_from_slice(&[byte(x - cur.0), byte(y - cur.1)]);
                    cur = (x, y);
                }
                Op::Jump(x, y) => {
                    data.extend_from_slice(&[ESC, CMD_JUMP, byte(x - cur.0), byte(y - cur.1)]);
                    cur = (x, y);
                }
                Op::Trim => data.extend_from_slice(&[ESC, CMD_JUMP, 0, 0]),
            }
        }
    }
    data.extend_from_slice(&[ESC, CMD_END]);

    let n = prep.slots.len();
    let bounds = prep.bounds(false).unwrap_or(Bounds { min_x: 0, min_y: 0, max_x: 0, max_y: 0 });
    let ext = extents(&bounds);
    let mut out = Vec::with_capacity(HEADER_FIXED + 8 * n + data.len());
    let push32 = |out: &mut Vec<u8>, v: u32| out.extend_from_slice(&v.to_le_bytes());
    push32(&mut out, (HEADER_FIXED + 8 * n) as u32);
    push32(&mut out, 0x14);
    let ts = opts.timestamp.unwrap_or(Timestamp::DEFAULT);
    out.extend_from_slice(ts.compact().as_bytes()); // 14 bytes YYYYMMDDHHMMSS
    out.extend_from_slice(&[0, 0]);
    push32(&mut out, n as u32);
    push32(&mut out, (data.len() / 2) as u32);
    push32(&mut out, hoop_code(&ext));
    for v in ext {
        push32(&mut out, v as i32 as u32);
    }
    // Hoop-edge blocks: 110×110 (code 0), 50×50 (code 1), 140×200 (code 2), 200×200.
    for (w, h) in [(1100, 1100), (500, 500), (1400, 2000), (2000, 2000)] {
        for v in edge_block(&ext, w, h) {
            push32(&mut out, v as u32);
        }
    }
    debug_assert_eq!(out.len(), HEADER_FIXED);
    for slot in &prep.slots {
        let idx = palette_index(&slot.thread, &palette, kasnak_threads::JEF_BRAND, palette.len());
        push32(&mut out, idx as u32);
    }
    for _ in 0..n {
        push32(&mut out, THREAD_TYPE);
    }
    out.extend_from_slice(&data);
    Ok(out)
}

/// JEF header sanity check: the stitch offset matches the color count and lies in the file,
/// the hoop code is small and the date field is digits (or zero).
pub(crate) fn sniff(bytes: &[u8]) -> bool {
    if bytes.len() < HEADER_FIXED {
        return false;
    }
    let u32_at = |o: usize| u32::from_le_bytes([bytes[o], bytes[o + 1], bytes[o + 2], bytes[o + 3]]);
    let offset = u32_at(0) as u64;
    let colors = u32_at(0x18) as u64;
    let hoop = u32_at(0x20);
    let date_ok = bytes[8..22].iter().all(|b| b.is_ascii_digit() || *b == 0 || *b == b' ');
    colors <= MAX_COLORS as u64
        && offset == HEADER_FIXED as u64 + 8 * colors
        && offset <= bytes.len() as u64
        && hoop <= 32
        && date_ok
}
