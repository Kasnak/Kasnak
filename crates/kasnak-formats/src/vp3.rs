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
//!                 `80 01 x16 y16 80 02` = long move (jump), `80 03` = thread cut (trim)
//!     00          end of thread block
//! ```
//!
//! N-WStr = u16 byte length + UTF-16BE; N-Str = u16 length + 8-bit characters.
//! Our writer follows the public reverse-engineered descriptions (KDE "Liberty" file-format
//! notes and the EduTech Wiki VP3 page); see `docs/formats/vp3.md` for the field list and the
//! decisions taken where they disagree.

use crate::WriteOptions;
use crate::common::{
    Builder, Cursor, FormatSpec, Op, ReadCtx, check_input_size, finish_pattern, parse_err, prepare,
    transliterate,
};
use kasnak_core::fmath::KMath as _;
use kasnak_core::{CmdKind, MachineProfile, Result, Rgb, StitchCmd, StitchPattern, Thread};

pub(crate) const SPEC: FormatSpec = FormatSpec {
    max_stitch_axis: 127,
    // Long moves are 16-bit; the machine profile's max_jump normally applies first.
    max_jump_axis: 32_000,
    y_up: false,
    // `80 03` = thread cut, as observed in VP3 files exported by other software.
    native_trim: true,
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
/// Reader fallback for files without any thread cut (`80 03`): a run
/// of jumps (long moves) that directly follows a stitch and travels at least this far (straight
/// line from the last stitch to the end of the run, mm) is read as a trim followed by the jump.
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
    // Geometry in 0.1 mm units with Y up (as observed in VP3 files exported by other software:
    // every position is a whole number of 0.1 mm, half sizes are width / 2 rounded down and the
    // centre is right − width / 2, top − height / 2).
    let (right, top, left, bottom) = (b.max_x, -b.min_y, b.min_x, -b.max_y);
    let (w, h) = (right - left, top - bottom);
    let (half_w, half_h) = (w / 2, h / 2);
    let (cx, cy) = (right - half_w, top - half_h);
    let n = prep.slots.len();
    if n > u16::MAX as usize {
        return Err(kasnak_core::Error::Unsupported("too many colors for VP3".into()));
    }

    let mut o = Out(Vec::new());
    o.bytes(MAGIC);
    o.wstr(PRODUCER);
    let summary = o.open(TAG_SUMMARY);
    o.wstr("");
    o.i32(um(right));
    o.i32(um(top));
    o.i32(um(left));
    o.i32(um(bottom));
    o.u32(prep.stitch_count().min(u32::MAX as usize) as u32);
    o.u16(n as u16);
    o.u8(0x0C);
    o.u16(1); // one hoop
    let hoop = o.open(TAG_HOOP);
    o.i32(um(cx));
    o.i32(um(cy));
    o.bytes(&[0, 0, 0]);
    o.i32(um(-half_w));
    o.i32(um(half_w));
    o.i32(um(-half_h));
    o.i32(um(half_h));
    o.i32(um(w));
    o.i32(um(h));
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

    // Blocks are chained: block 0 starts at its first stitch; every later block starts where the
    // previous one ended and carries the travel to its first stitch as long moves (as observed).
    // With a start point (SQ-11, `prep.lead_in` > 0) block 0 starts there instead and travels
    // to its first stitch with long moves.
    let mut cur = (0i64, 0i64);
    for (k, slot) in prep.slots.iter().enumerate() {
        let first = match k {
            0 if prep.lead_in > 0 => prep.lead_in,
            0 => slot.ops.iter().position(|op| matches!(op, Op::Stitch(..))).unwrap_or(0),
            _ => 0,
        };
        if k == 0 && prep.lead_in > 0 {
            if let Some(Op::Jump(x, y)) = slot.ops.get(prep.lead_in - 1) {
                cur = (*x, *y);
            }
        } else if k == 0
            && let Some(Op::Stitch(x, y)) = slot.ops.get(first)
        {
            cur = (*x, *y);
        }
        let start = cur;
        let table = encode_run(&slot.ops[first..], &mut cur);

        let t = &slot.thread;
        let block = o.open(TAG_THREAD);
        o.i32(um(start.0 - cx));
        o.i32(um(-start.1 - cy));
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

/// Encode one block's stitch run starting at `cur` (updated to the end position).
///
/// `Trim` → `80 03`. As observed in files from other software, the move that follows a cut is a
/// plain short record when it fits (the jump and the first stitch of the next segment merge into
/// one "move and penetrate" record); otherwise jumps are long moves `80 01 x16 y16 80 02`.
fn encode_run(ops: &[Op], cur: &mut (i64, i64)) -> Vec<u8> {
    let short = |d: i64| (-127..=127).contains(&d);
    let mut table = Vec::new();
    let mut after_trim = false;
    let mut i = 0;
    while i < ops.len() {
        match ops[i] {
            Op::Stitch(x, y) => {
                let (dx, dy) = (x - cur.0, y - cur.1);
                debug_assert!(short(dx) && short(dy));
                table.push(dx as i8 as u8);
                table.push(dy as i8 as u8);
                *cur = (x, y);
                after_trim = false;
            }
            Op::Jump(x, y) => {
                let (dx, dy) = (x - cur.0, y - cur.1);
                if after_trim && short(dx) && short(dy) && ops.get(i + 1) == Some(&Op::Stitch(x, y)) {
                    table.push(dx as i8 as u8);
                    table.push(dy as i8 as u8);
                    i += 1; // the stitch at the jump target is this record
                } else {
                    table.extend_from_slice(&[0x80, 0x01]);
                    table.extend_from_slice(&(dx.clamp(-32_000, 32_000) as i16).to_be_bytes());
                    table.extend_from_slice(&(dy.clamp(-32_000, 32_000) as i16).to_be_bytes());
                    table.extend_from_slice(&[0x80, 0x02]);
                }
                *cur = (x, y);
                after_trim = false;
            }
            Op::Trim => {
                table.extend_from_slice(&[0x80, 0x03]);
                after_trim = true;
            }
        }
        i += 1;
    }
    table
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
pub(crate) fn read(bytes: &[u8], ctx: &mut ReadCtx) -> Result<StitchPattern> {
    check_input_size(bytes)?;
    if !bytes.starts_with(&MAGIC[..5]) {
        return Err(parse_err("not a VP3 file (missing %vsm% magic)"));
    }
    let mut c = Cursor::at(bytes, 6)?;
    skip_wstr(&mut c)?;
    let summary_at = find_tag(bytes, c.pos(), bytes.len(), TAG_SUMMARY)
        .or_else(|| ctx.tag_at(bytes, c.pos(), TAG_SUMMARY))
        .ok_or_else(|| parse_err("VP3: embroidery summary packet not found"))?;
    c.seek(summary_at + 3)?;
    let summary_len = c.u32_be()? as usize;
    if c.pos().saturating_add(summary_len) > bytes.len() {
        ctx.warn(format!(
            "the file is {} bytes shorter than its header says (truncated?)",
            c.pos().saturating_add(summary_len) - bytes.len()
        ));
    }
    let summary_end = (c.pos() + summary_len).min(bytes.len());
    skip_wstr(&mut c)?;
    c.skip(16 + 4 + 2 + 1 + 2)?;

    let mut st = ReadState { b: Builder::new(0.001, false), threads: Vec::new(), first_block: true, cuts: 0 };
    let hoops = read_hoops(bytes, c.pos(), summary_end, &mut st, ctx);
    ctx.recover(hoops, "stitch data cut short")?;
    ctx.push_end(&mut st.b)?;
    let cmds = st.b.into_commands();
    // Explicit cuts present: the file says where to trim. Otherwise infer them from long jumps.
    let cmds = if st.cuts > 0 { cmds } else { infer_trims(cmds) };
    Ok(finish_pattern(cmds, Some(st.threads), String::new()))
}

/// Read every hoop packet (and its thread blocks) between `pos` and `summary_end`.
fn read_hoops(
    bytes: &[u8],
    mut pos: usize,
    summary_end: usize,
    st: &mut ReadState,
    ctx: &mut ReadCtx,
) -> Result<()> {
    let mut first_hoop = true;
    while let Some(hoop_at) = find_tag(bytes, pos, summary_end, TAG_HOOP)
        .or_else(|| if first_hoop { ctx.tag_at(bytes, pos, TAG_HOOP) } else { None })
    {
        first_hoop = false;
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
        // Lenient: a block whose length runs past the end of the file (the last one of a
        // truncated file) is still read from its expected position.
        while let Some(at) =
            find_tag(bytes, bpos, hoop_end, TAG_THREAD).or_else(|| ctx.tag_at(bytes, bpos, TAG_THREAD))
        {
            let next = read_block(bytes, at, hoop_end, (cx, cy), st)?;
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
    Ok(())
}

/// Reader state shared by the thread blocks.
struct ReadState {
    /// Positions in µm, Y down.
    b: Builder,
    threads: Vec<Thread>,
    first_block: bool,
    /// Number of `80 03` thread cuts (explicit trims) seen.
    cuts: usize,
}

/// Parse one thread block at `at`; returns the position after the block.
fn read_block(bytes: &[u8], at: usize, end: usize, centre: (i64, i64), st: &mut ReadState) -> Result<usize> {
    let b = &mut st.b;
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

    if !st.first_block {
        b.push(CmdKind::ColorChange)?;
    }
    st.first_block = false;
    st.threads.push(thread);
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
        match y {
            0x01 => {
                if c.pos() + 4 > run_end {
                    break;
                }
                let dx = c.i16_be()? as i64;
                let dy = c.i16_be()? as i64;
                b.move_rel(dx * 100, dy * 100, CmdKind::Jump)?;
            }
            0x03 => {
                // Thread cut (explicit trim).
                b.push(CmdKind::Trim)?;
                st.cuts += 1;
            }
            // 0x02 (end of long move) and anything else: no movement.
            _ => {}
        }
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
            if (to.x - from.x).k_hypot(to.y - from.y) >= VP3_TRIM_MIN_TRAVEL_MM - 1e-9 {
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
