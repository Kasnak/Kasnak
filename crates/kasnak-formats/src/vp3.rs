//! Pfaff / Husqvarna Viking VP3.
//!
//! A big-endian file of nested, length-prefixed packets (3-byte tag + u32 length of the rest of
//! the packet):
//!
//! ```text
//! "%vsm%\0"  producer (N-WStr)
//! 00 02 00  embroidery summary: settings (N-WStr), extents right/top/left/bottom (µm, Y up),
//!           stitch count, color count, 0x0C, hoop count
//!   00 03 00  hoop: design centre (µm), 00 00 00, -w/2, +w/2, -h/2, +h/2, w, h (µm),
//!             settings (N-WStr), 100, 100, 4096, 0, 0, 4096, "xxPP" 01 00, producer, colors
//!     00 05 00  thread block (one per color slot): start position relative to the centre (µm,
//!               Y up), color table, thread type/weight, catalog code / name / brand (N-Str),
//!               displacement start → end (µm, Y up),
//!       00 01 00  stitch run: 0A F6 00, then `dx dy` signed bytes (0.1 mm, Y down);
//!                 `80 01 x16 y16 80 02` = long move (jump), `80 03` = end (last block only)
//!     00          end of thread block
//! ```
//!
//! N-WStr = u16 byte length + UTF-16BE; N-Str = u16 length + 8-bit characters.
//! Our writer follows the public reverse-engineered descriptions (KDE "Liberty" file-format
//! notes and the EduTech Wiki VP3 page); see `docs/formats/vp3.md` for the field list and the
//! decisions taken where they disagree.

use crate::WriteOptions;
use crate::common::{
    Builder, Cursor, FormatSpec, Op, check_input_size, finish_pattern, parse_err, prepare, transliterate,
};
use kasnak_core::{CmdKind, MachineProfile, Result, Rgb, StitchCmd, StitchPattern, Thread};

pub(crate) const SPEC: FormatSpec = FormatSpec {
    max_stitch_axis: 127,
    // Long moves are 16-bit; the machine profile's max_jump normally applies first.
    max_jump_axis: 32_000,
    y_up: false,
    // No documented trim code: trims are carried by the long-move jumps that follow them
    // (machines cut jump stitches according to their own setting).
    native_trim: false,
    fallback_trim_jumps: 0,
};

pub(crate) const MAGIC: &[u8; 6] = b"%vsm%\0";
const TAG_SUMMARY: [u8; 3] = [0, 2, 0];
const TAG_HOOP: [u8; 3] = [0, 3, 0];
const TAG_THREAD: [u8; 3] = [0, 5, 0];
const TAG_STITCHES: [u8; 3] = [0, 1, 0];
const PRODUCER: &str = "Produced by Kasnak";
/// Thread type code written for every color (5 = rayon in the public notes) and weight 40.
const THREAD_TYPE: u8 = 5;
const THREAD_WEIGHT: u8 = 40;
/// Longest string written into 8-bit string fields.
const MAX_STR: usize = 255;
/// Reader heuristic: a run of jumps (long moves) that directly follows a stitch and travels at least
/// this far (straight line from the last stitch to the end of the run, mm) is read as a trim
/// followed by the jump. VP3 has no documented trim code, but machines cut such jump stitches.
pub(crate) const VP3_TRIM_MIN_TRAVEL_MM: f64 = 3.0;

/// 0.1 mm units → µm.
fn um(v: i64) -> i64 {
    v * 100
}

fn to_i32(v: i64) -> i32 {
    v.clamp(i32::MIN as i64, i32::MAX as i64) as i32
}

// ---------------------------------------------------------------------------------------------
// Writing
// ---------------------------------------------------------------------------------------------

struct Out(Vec<u8>);

impl Out {
    fn u8(&mut self, v: u8) {
        self.0.push(v);
    }
    fn u16(&mut self, v: u16) {
        self.0.extend_from_slice(&v.to_be_bytes());
    }
    fn i32(&mut self, v: i64) {
        self.0.extend_from_slice(&to_i32(v).to_be_bytes());
    }
    fn u32(&mut self, v: u32) {
        self.0.extend_from_slice(&v.to_be_bytes());
    }
    fn bytes(&mut self, b: &[u8]) {
        self.0.extend_from_slice(b);
    }
    /// u16 byte length + UTF-16BE text.
    fn wstr(&mut self, s: &str) {
        let units: Vec<u16> = s.encode_utf16().take(MAX_STR).collect();
        self.u16((units.len() * 2) as u16);
        for u in units {
            self.u16(u);
        }
    }
    /// u16 length + 8-bit ASCII text (non-ASCII letters transliterated).
    fn nstr(&mut self, s: &str) {
        let mut a = String::new();
        for ch in s.chars() {
            for m in transliterate(ch).chars() {
                a.push(if (' '..='~').contains(&m) { m } else { '?' });
            }
        }
        let b = &a.as_bytes()[..a.len().min(MAX_STR)];
        self.u16(b.len() as u16);
        self.bytes(b);
    }
    /// Start a tagged packet; returns the position of its length field.
    fn open(&mut self, tag: [u8; 3]) -> usize {
        self.bytes(&tag);
        let at = self.0.len();
        self.u32(0);
        at
    }
    /// Patch the length field at `at` with the number of bytes written after it.
    fn close(&mut self, at: usize) {
        let len = (self.0.len() - at - 4) as u32;
        self.0[at..at + 4].copy_from_slice(&len.to_be_bytes());
    }
}

/// Write a VP3 file.
pub(crate) fn write(
    pattern: &StitchPattern,
    machine: &MachineProfile,
    _opts: &WriteOptions,
) -> Result<Vec<u8>> {
    let prep = prepare(pattern, machine, &SPEC)?;
    let b = prep.bounds(false).unwrap_or(crate::common::Bounds { min_x: 0, min_y: 0, max_x: 0, max_y: 0 });
    // Extents in µm with Y up.
    let (right, top, left, bottom) = (um(b.max_x), um(-b.min_y), um(b.min_x), um(-b.max_y));
    let (cx, cy) = ((left + right) / 2, (top + bottom) / 2);
    let (w, h) = (right - left, top - bottom);
    let n = prep.slots.len();
    if n > u16::MAX as usize {
        return Err(kasnak_core::Error::Unsupported("too many colors for VP3".into()));
    }

    let mut o = Out(Vec::new());
    o.bytes(MAGIC);
    o.wstr(PRODUCER);
    let summary = o.open(TAG_SUMMARY);
    o.wstr("");
    o.i32(right);
    o.i32(top);
    o.i32(left);
    o.i32(bottom);
    o.u32(prep.stitch_count().min(u32::MAX as usize) as u32);
    o.u16(n as u16);
    o.u8(0x0C);
    o.u16(1); // one hoop
    let hoop = o.open(TAG_HOOP);
    o.i32(cx);
    o.i32(cy);
    o.bytes(&[0, 0, 0]);
    o.i32(-w / 2);
    o.i32(w / 2);
    o.i32(-h / 2);
    o.i32(h / 2);
    o.i32(w);
    o.i32(h);
    o.wstr("");
    o.bytes(&[100, 100]);
    o.u32(4096);
    o.u32(0);
    o.u32(0);
    o.u32(4096);
    o.bytes(b"xxPP");
    o.bytes(&[1, 0]);
    o.wstr(PRODUCER);
    o.u16(n as u16);

    for (k, slot) in prep.slots.iter().enumerate() {
        let first = slot.ops.iter().position(|op| matches!(op, Op::Stitch(..))).unwrap_or(0);
        let start = match slot.ops.get(first) {
            Some(Op::Stitch(x, y)) => (*x, *y),
            _ => (0, 0),
        };
        // Stitch table.
        let mut table = Vec::new();
        let mut cur = start;
        for op in &slot.ops[first..] {
            match *op {
                Op::Stitch(x, y) => {
                    let (dx, dy) = (x - cur.0, y - cur.1);
                    debug_assert!(dx.abs() <= 127 && dy.abs() <= 127);
                    table.push(dx as i8 as u8);
                    table.push(dy as i8 as u8);
                    cur = (x, y);
                }
                Op::Jump(x, y) => {
                    let (dx, dy) = (x - cur.0, y - cur.1);
                    table.extend_from_slice(&[0x80, 0x01]);
                    table.extend_from_slice(&(dx.clamp(-32_000, 32_000) as i16).to_be_bytes());
                    table.extend_from_slice(&(dy.clamp(-32_000, 32_000) as i16).to_be_bytes());
                    table.extend_from_slice(&[0x80, 0x02]);
                    cur = (x, y);
                }
                Op::Trim => {}
            }
        }
        if k + 1 == n {
            table.extend_from_slice(&[0x80, 0x03]);
        }

        let t = &slot.thread;
        let block = o.open(TAG_THREAD);
        o.i32(um(start.0) - cx);
        o.i32(um(-start.1) - cy);
        o.u8(1); // colors in this thread
        o.bytes(&[0, t.color.r, t.color.g, t.color.b, 0, 0]);
        o.u8(0);
        o.u8(THREAD_TYPE);
        o.u8(THREAD_WEIGHT);
        o.nstr(t.code.as_deref().unwrap_or(""));
        o.nstr(&t.name);
        o.nstr(t.brand.as_deref().unwrap_or(""));
        o.i32(um(cur.0 - start.0));
        o.i32(um(-(cur.1 - start.1)));
        let run = o.open(TAG_STITCHES);
        o.bytes(&[0x0A, 0xF6, 0x00]);
        o.bytes(&table);
        o.close(run);
        o.u8(0);
        o.close(block);
    }
    o.close(hoop);
    o.close(summary);
    Ok(o.0)
}

// ---------------------------------------------------------------------------------------------
// Reading
// ---------------------------------------------------------------------------------------------

fn skip_wstr(c: &mut Cursor) -> Result<()> {
    let n = c.u16_be()? as usize;
    c.skip(n)
}

fn read_nstr(c: &mut Cursor) -> Result<String> {
    let n = c.u16_be()? as usize;
    let b = c.bytes(n)?;
    let s = match std::str::from_utf8(b) {
        Ok(s) => s.to_string(),
        Err(_) => b.iter().map(|&x| x as char).collect(), // Latin-1
    };
    Ok(s.chars().filter(|c| !c.is_control()).collect::<String>().trim().to_string())
}

/// Find `tag` followed by a plausible length (packet ends at or before `end`) at or after `from`.
fn find_tag(bytes: &[u8], from: usize, end: usize, tag: [u8; 3]) -> Option<usize> {
    let end = end.min(bytes.len());
    let mut i = from;
    while i + 7 <= end {
        if bytes[i..i + 3] == tag {
            let len = u32::from_be_bytes([bytes[i + 3], bytes[i + 4], bytes[i + 5], bytes[i + 6]]) as usize;
            if len > 0 && i + 7 + len <= end {
                return Some(i);
            }
        }
        i += 1;
    }
    None
}

/// Read a VP3 file.
pub(crate) fn read(bytes: &[u8]) -> Result<StitchPattern> {
    check_input_size(bytes)?;
    if !bytes.starts_with(&MAGIC[..5]) {
        return Err(parse_err("not a VP3 file (missing %vsm% magic)"));
    }
    let mut c = Cursor::at(bytes, 6)?;
    skip_wstr(&mut c)?;
    let summary_at = find_tag(bytes, c.pos(), bytes.len(), TAG_SUMMARY)
        .ok_or_else(|| parse_err("VP3: embroidery summary packet not found"))?;
    c.seek(summary_at + 3)?;
    let summary_len = c.u32_be()? as usize;
    let summary_end = (c.pos() + summary_len).min(bytes.len());
    skip_wstr(&mut c)?;
    c.skip(16 + 4 + 2 + 1 + 2)?;

    let mut b = Builder::new(0.001, false); // µm, Y down
    let mut threads: Vec<Thread> = Vec::new();
    let mut first_block = true;
    let mut pos = c.pos();
    while let Some(hoop_at) = find_tag(bytes, pos, summary_end, TAG_HOOP) {
        let mut c = Cursor::at(bytes, hoop_at + 3)?;
        let hoop_len = c.u32_be()? as usize;
        let hoop_end = (c.pos() + hoop_len).min(summary_end);
        let cx = c.i32_be()? as i64;
        let cy = c.i32_be()? as i64;
        // Skip the rest of the hoop header; if its layout differs, search for the first block.
        let header_ok = (|| -> Result<usize> {
            c.skip(3 + 24)?;
            skip_wstr(&mut c)?;
            c.skip(2 + 16 + 6)?;
            skip_wstr(&mut c)?;
            c.skip(2)?;
            Ok(c.pos())
        })();
        let mut bpos = header_ok.unwrap_or(hoop_at + 7);
        while let Some(at) = find_tag(bytes, bpos, hoop_end, TAG_THREAD) {
            let next = read_block(bytes, at, hoop_end, (cx, cy), &mut b, &mut threads, &mut first_block)?;
            if next <= bpos {
                break; // no progress (cannot happen with a positive length; defensive)
            }
            bpos = next;
        }
        if hoop_end <= pos {
            break;
        }
        pos = hoop_end;
    }
    b.push(CmdKind::End)?;
    Ok(finish_pattern(infer_trims(b.into_commands()), Some(threads), String::new()))
}

/// Parse one thread block at `at`; returns the position after the block.
fn read_block(
    bytes: &[u8],
    at: usize,
    end: usize,
    centre: (i64, i64),
    b: &mut Builder,
    threads: &mut Vec<Thread>,
    first_block: &mut bool,
) -> Result<usize> {
    let mut c = Cursor::at(bytes, at + 3)?;
    let len = c.u32_be()? as usize;
    let block_end = (c.pos() + len).min(end);
    let sx = c.i32_be()? as i64;
    let sy = c.i32_be()? as i64;
    // Thread description.
    let thread = (|| -> Result<Thread> {
        let colors = c.u8()? as usize;
        let table = c.bytes(colors.max(1) * 6)?;
        let color = Rgb::new(table[1], table[2], table[3]);
        c.skip(3)?; // unknown, thread type, weight
        let code = read_nstr(&mut c)?;
        let name = read_nstr(&mut c)?;
        let brand = read_nstr(&mut c)?;
        c.skip(8)?; // displacement
        Ok(Thread {
            color,
            name,
            brand: (!brand.is_empty()).then_some(brand),
            code: (!code.is_empty()).then_some(code),
        })
    })()
    .unwrap_or_else(|_| Thread::new(Rgb::new(0, 0, 0), "Unknown"));
    let run_at = if c.peek(3) == Some(&TAG_STITCHES[..]) {
        Some(c.pos())
    } else {
        find_tag(bytes, at + 7, block_end, TAG_STITCHES)
    };
    let Some(run_at) = run_at else {
        return Ok(block_end.max(at + 7));
    };
    let mut c = Cursor::at(bytes, run_at + 3)?;
    let run_len = c.u32_be()? as usize;
    let run_end = (c.pos() + run_len).min(block_end);

    if !*first_block {
        b.push(CmdKind::ColorChange)?;
    }
    *first_block = false;
    threads.push(thread);
    // Block start: absolute µm, file Y up → Kasnak Y down.
    let start = (centre.0.saturating_add(sx), -(centre.1.saturating_add(sy)));
    if b.position() != start {
        b.move_abs(start.0, start.1, CmdKind::Jump)?;
    }
    c.skip(3.min(run_end.saturating_sub(c.pos())))?;
    while c.pos() + 2 <= run_end {
        let x = c.u8()?;
        let y = c.u8()?;
        if x != 0x80 {
            b.move_rel(x as i8 as i64 * 100, y as i8 as i64 * 100, CmdKind::Stitch)?;
            continue;
        }
        if y == 0x01 {
            if c.pos() + 4 > run_end {
                break;
            }
            let dx = c.i16_be()? as i64;
            let dy = c.i16_be()? as i64;
            b.move_rel(dx * 100, dy * 100, CmdKind::Jump)?;
        }
        // 0x02 (end of long move), 0x03 (end / null stitch), others: no movement.
    }
    Ok(block_end.max(at + 7))
}

pub(crate) fn sniff(bytes: &[u8]) -> bool {
    bytes.starts_with(&MAGIC[..5])
}

/// Insert a `Trim` before every run of jumps that follows a stitch and travels at least
/// [`VP3_TRIM_MIN_TRAVEL_MM`] (see there). Jumps to a color block's start follow a color change,
/// not a stitch, and are left alone (the color change implies the cut).
fn infer_trims(cmds: Vec<StitchCmd>) -> Vec<StitchCmd> {
    let mut out = Vec::with_capacity(cmds.len() + cmds.len() / 32);
    let mut i = 0;
    while i < cmds.len() {
        if cmds[i].kind == CmdKind::Jump && i > 0 && cmds[i - 1].kind == CmdKind::Stitch {
            let from = cmds[i - 1];
            let mut j = i;
            while j < cmds.len() && cmds[j].kind == CmdKind::Jump {
                j += 1;
            }
            let to = cmds[j - 1];
            if (to.x - from.x).hypot(to.y - from.y) >= VP3_TRIM_MIN_TRAVEL_MM - 1e-9 {
                out.push(StitchCmd::new(from.x, from.y, CmdKind::Trim));
            }
            out.extend_from_slice(&cmds[i..j]);
            i = j;
        } else {
            out.push(cmds[i]);
            i += 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(k: CmdKind, x: f64, y: f64) -> StitchCmd {
        StitchCmd::new(x, y, k)
    }

    #[test]
    fn trims_are_inferred_before_long_travels_only() {
        use CmdKind::*;
        let cmds = vec![
            c(Jump, 5.0, 0.0), // from the origin: no preceding stitch
            c(Stitch, 5.0, 0.0),
            c(Stitch, 6.0, 0.0),
            c(Jump, 8.0, 0.0), // 2 mm: sewn as a jump stitch, no trim
            c(Stitch, 8.0, 0.0),
            c(Jump, 10.0, 0.0), // two pieces, 3 mm in total: trim
            c(Jump, 11.0, 0.0),
            c(Stitch, 11.0, 0.0),
            c(Jump, 20.0, 0.0), // out and back: travels 0 mm, no trim
            c(Jump, 11.0, 0.0),
            c(Stitch, 11.0, 0.0),
            c(ColorChange, 11.0, 0.0),
            c(Jump, 40.0, 0.0), // block start after a color change: no trim
            c(Stitch, 40.0, 0.0),
            c(End, 40.0, 0.0),
        ];
        let out = infer_trims(cmds.clone());
        let trims: Vec<usize> =
            out.iter().enumerate().filter(|(_, c)| c.kind == Trim).map(|(i, _)| i).collect();
        assert_eq!(trims, vec![5]);
        assert_eq!((out[5].x, out[5].y), (8.0, 0.0)); // at the last stitch
        assert_eq!(out.len(), cmds.len() + 1);
    }
}
