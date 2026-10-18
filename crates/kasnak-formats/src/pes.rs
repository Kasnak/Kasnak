//! Brother PES (version 1 container) with the embedded PEC block.
//!
//! Writing: a minimal `#PES0001` header (22 bytes, no PES design objects — only PE-Design
//! reads those; machines and other software read the PEC block) followed by a PEC block:
//! 512-byte header (label, thumbnail size, color count and PEC palette indices), a 20-byte
//! stitch-section header (graphics offset, size, origin offset), the stitch data and one
//! 48×38 1-bit thumbnail for the whole design plus one per color.
//!
//! PEC stitch data (0.1 mm, Y down): each coordinate is 1 byte (7-bit two's complement,
//! short form) or 2 bytes (bit 7 set; bits 6–4 flags: 0x20 trim, 0x10 jump; 12-bit two's
//! complement value). X then Y. `FE B0 xx` = color change, `FF` = end.
//!
//! Reading accepts any `#PESxxxx` version (via the PEC offset at byte 8) and standalone
//! `#PEC0001` files. See `docs/formats/pes.md`.

use crate::common::{
    Builder, Cursor, FormatSpec, Op, Prepared, ReadCtx, ascii_field, ascii_name, check_input_size,
    finish_pattern, parse_err, prepare,
};
use crate::{WriteOptions, palette_index};
use kasnak_core::{CmdKind, Error, MachineProfile, Result, Rgb, StitchPattern, Thread};

pub(crate) const SPEC: FormatSpec = FormatSpec {
    max_stitch_axis: 2047,
    max_jump_axis: 2047,
    y_up: false,
    native_trim: true,
    fallback_trim_jumps: 0,
};

/// Size of the minimal PES v1 header that precedes the PEC block.
pub(crate) const PES_V1_HEADER_LEN: usize = 22;
/// Offset of the stitch-section header inside the PEC block.
pub(crate) const PEC_SECTION2: usize = 512;
/// Offset of the stitch data inside the PEC block.
pub(crate) const PEC_STITCHES: usize = PEC_SECTION2 + 20;
/// Thumbnail size: 48 × 38 pixels, 6 bytes per row.
pub(crate) const THUMB_W: usize = 48;
pub(crate) const THUMB_H: usize = 38;
pub(crate) const THUMB_ROW_BYTES: usize = THUMB_W / 8;
pub(crate) const THUMB_BYTES: usize = THUMB_ROW_BYTES * THUMB_H;
/// Most colors the one-byte PEC color count can express (0xFF is reserved).
const MAX_COLORS: usize = 255;

const FLAG_TRIM: u8 = 0x20;
const FLAG_JUMP: u8 = 0x10;

// ---------------------------------------------------------------------------------------------
// Reading
// ---------------------------------------------------------------------------------------------

/// Read a PES (any version) or standalone PEC file.
pub(crate) fn read(bytes: &[u8], ctx: &mut ReadCtx) -> Result<StitchPattern> {
    check_input_size(bytes)?;
    let pec = if bytes.starts_with(b"#PEC0001") {
        8
    } else if bytes.starts_with(b"#PES") {
        let mut c = Cursor::at(bytes, 8)?;
        let off = c.u32_le()? as usize;
        if off < 12 || off >= bytes.len() {
            match find_pec_block(bytes).filter(|_| ctx.lenient) {
                Some(found) => {
                    ctx.warn(format!("PEC offset {off} is outside the file; found the PEC block at {found}"));
                    found
                }
                None => return Err(parse_err(format!("PES: PEC offset {off} is outside the file"))),
            }
        } else {
            off
        }
    } else {
        return Err(parse_err("not a PES/PEC file (missing #PES / #PEC magic)"));
    };
    let body_threads = if pec > 8 { pes_body_threads(bytes, pec) } else { None };
    read_pec(bytes, pec, body_threads.as_deref(), ctx)
}

/// Lenient fallback: the first `LA:` label after the PES header that leaves room for the PEC
/// headers (the PEC block starts with its label).
fn find_pec_block(bytes: &[u8]) -> Option<usize> {
    (12..bytes.len().saturating_sub(PEC_STITCHES)).find(|&i| &bytes[i..i + 3] == b"LA:")
}

fn read_pec(
    bytes: &[u8],
    start: usize,
    body_threads: Option<&[Thread]>,
    ctx: &mut ReadCtx,
) -> Result<StitchPattern> {
    let mut c = Cursor::at(bytes, start)?;
    let label = c.bytes(19)?;
    let name = if label.starts_with(b"LA:") { ascii_field(&label[3..]) } else { String::new() };
    c.seek(start + 48)?;
    let count = c.u8()?;
    let n_colors = if count == 0xFF { 0 } else { count as usize + 1 };
    let idx = c.bytes(n_colors)?;
    let threads: Vec<Thread> = match body_threads {
        Some(body) => map_body_threads(idx, body),
        None => idx.iter().map(|&i| pec_thread_or_unknown(i)).collect(),
    };

    let mut c = Cursor::at(bytes, start + PEC_STITCHES)?;
    let mut b = Builder::new(0.1, false);
    let records = read_records(&mut c, &mut b, ctx);
    ctx.recover(records, "stitch data cut short")?;
    ctx.push_end(&mut b)?;
    Ok(finish_pattern(b.into_commands(), Some(threads), name))
}

fn read_records(c: &mut Cursor, b: &mut Builder, ctx: &mut ReadCtx) -> Result<()> {
    let mut ended = false;
    while let Ok(b0) = c.u8() {
        if b0 == 0xFF {
            ended = true;
            break;
        }
        if b0 == 0xFE && c.peek(1) == Some(&[0xB0][..]) {
            c.skip(1)?;
            let _toggle = c.u8().unwrap_or(0);
            b.push(CmdKind::ColorChange)?;
            continue;
        }
        // A record cut off by the end of the data ends the design.
        let Ok((dx, fx)) = coord(b0, c) else { break };
        let Ok(b1) = c.u8() else { break };
        let Ok((dy, fy)) = coord(b1, c) else { break };
        let flags = fx | fy;
        if flags & FLAG_TRIM != 0 {
            b.push(CmdKind::Trim)?;
            if dx != 0 || dy != 0 {
                b.move_rel(dx, dy, CmdKind::Jump)?;
            }
        } else if flags & FLAG_JUMP != 0 {
            b.move_rel(dx, dy, CmdKind::Jump)?;
        } else {
            b.move_rel(dx, dy, CmdKind::Stitch)?;
        }
    }
    if !ended {
        ctx.warn("the stitch data has no end marker (the file may be truncated)");
    }
    Ok(())
}

/// Decode one PEC coordinate starting with byte `b0` (reads a second byte for the long form).
/// Returns the value and the flag bits (0x20 trim, 0x10 jump; 0 for the short form).
fn coord(b0: u8, c: &mut Cursor) -> Result<(i64, u8)> {
    if b0 & 0x80 == 0 {
        let v = (b0 & 0x7F) as i64;
        return Ok((if v >= 0x40 { v - 0x80 } else { v }, 0));
    }
    let lo = c.u8()?;
    let raw = (((b0 & 0x0F) as i64) << 8) | lo as i64;
    let v = if raw >= 0x800 { raw - 0x1000 } else { raw };
    Ok((v, b0 & 0x70))
}

/// The thread list stored in a PES v5 (`#PES0050`) or v6 (`#PES0060`) header, if it can be
/// reached: the header is walked field by field (description strings, design-page settings,
/// image path, affine transform) and given up on (→ `None`) when it contains programmable fill,
/// motif or feather patterns (their record sizes are undocumented) or anything looks wrong.
fn pes_body_threads(bytes: &[u8], pec: usize) -> Option<Vec<Thread>> {
    let settings_len = match bytes.get(4..8)? {
        b"0050" => 24,
        b"0060" => 36,
        _ => return None,
    };
    let header = bytes.get(..pec)?;
    let mut c = Cursor::at(header, 12).ok()?;
    let pstr = |c: &mut Cursor| -> Option<String> {
        let n = c.u8().ok()? as usize;
        let b = c.bytes(n).ok()?;
        let s = match std::str::from_utf8(b) {
            Ok(s) => s.to_string(),
            Err(_) => b.iter().map(|&x| x as char).collect(),
        };
        Some(s.chars().filter(|ch| !ch.is_control()).collect::<String>().trim().to_string())
    };
    c.skip(4).ok()?; // hoop size indicator, subversion
    for _ in 0..5 {
        pstr(&mut c)?; // design, category, author, keywords, comments
    }
    c.skip(settings_len).ok()?;
    pstr(&mut c)?; // image path
    c.skip(24).ok()?; // image affine transform
    for _ in 0..3 {
        // programmable fills, motifs, feather patterns
        if c.u16_le().ok()? != 0 {
            return None;
        }
    }
    let count = c.u16_le().ok()? as usize;
    if count == 0 || count > 1000 {
        return None;
    }
    let mut threads = Vec::new();
    for _ in 0..count {
        let code = pstr(&mut c)?;
        let rgb = c.bytes(4).ok()?;
        let _color_type = c.u32_le().ok()?;
        let name = pstr(&mut c)?;
        let brand = pstr(&mut c)?;
        let _chart = pstr(&mut c)?;
        threads.push(Thread {
            color: Rgb::new(rgb[0], rgb[1], rgb[2]),
            name,
            brand: (!brand.is_empty()).then_some(brand),
            code: (!code.is_empty()).then_some(code),
        });
    }
    Some(threads)
}

/// Assign PES body threads to the PEC color slots. PEC slots only carry palette indices (the
/// palette entry nearest to the real thread), so each slot takes the body thread whose nearest
/// PEC entry is the slot's index, preferring the next one in list order; slots without a
/// matching body thread keep the palette color. The list holds the threads in order of use, so
/// slots sharing an index take the candidates in turn; once they are used up, a repeated index
/// stays on the previous thread (a pause is more common than alternating near-identical threads).
fn map_body_threads(indices: &[u8], body: &[Thread]) -> Vec<Thread> {
    let palette = kasnak_threads::pec_palette();
    let matchable = &palette[..kasnak_threads::PEC_MATCHABLE];
    let nearest: Vec<u8> = body
        .iter()
        .map(|t| kasnak_threads::nearest_palette_thread(t.color, matchable).map_or(0, |i| i as u8 + 1))
        .collect();
    let mut next = 0usize;
    let mut last: Option<usize> = None;
    indices
        .iter()
        .map(|&p| {
            let mut candidates = (0..body.len()).filter(|&j| nearest[j] == p);
            // Next unused candidate in list order; else repeat the previous thread (a pause);
            // else the first candidate.
            let pick = candidates
                .clone()
                .find(|&j| j >= next)
                .or_else(|| last.filter(|&l| nearest[l] == p))
                .or_else(|| candidates.next());
            match pick {
                Some(j) => {
                    next = next.max(j + 1);
                    last = Some(j);
                    body[j].clone()
                }
                None => pec_thread_or_unknown(p),
            }
        })
        .collect()
}

fn pec_thread_or_unknown(idx: u8) -> Thread {
    kasnak_threads::pec_thread(idx).unwrap_or_else(|| {
        let mut t = Thread::new(Rgb::new(0, 0, 0), format!("Unknown ({idx})"));
        t.brand = Some(kasnak_threads::PEC_BRAND.into());
        t.code = Some(idx.to_string());
        t
    })
}

// ---------------------------------------------------------------------------------------------
// Writing
// ---------------------------------------------------------------------------------------------

fn short_ok(v: i64) -> bool {
    (-63..=63).contains(&v)
}

fn push_long(out: &mut Vec<u8>, v: i64, flags: u8) {
    debug_assert!((-2048..=2047).contains(&v));
    let raw = (v & 0x0FFF) as u16;
    out.push(0x80 | flags | (raw >> 8) as u8);
    out.push((raw & 0xFF) as u8);
}

fn push_move(out: &mut Vec<u8>, dx: i64, dy: i64, flags: u8) {
    if flags == 0 && short_ok(dx) && short_ok(dy) {
        out.push((dx & 0x7F) as u8);
        out.push((dy & 0x7F) as u8);
    } else {
        // If either coordinate needs the long form, both use it.
        push_long(out, dx, flags);
        push_long(out, dy, flags);
    }
}

/// Encode the PEC stitch data of a prepared pattern (ends with `FF`).
fn encode_stitches(prep: &Prepared) -> Vec<u8> {
    let mut out = Vec::new();
    let mut cur = (0i64, 0i64);
    let mut toggle = 2u8;
    for (k, slot) in prep.slots.iter().enumerate() {
        if k > 0 {
            out.extend_from_slice(&[0xFE, 0xB0, toggle]);
            toggle = 3 - toggle;
        }
        let mut pending_trim = false;
        for op in &slot.ops {
            match *op {
                Op::Trim => {
                    if pending_trim {
                        push_move(&mut out, 0, 0, FLAG_TRIM);
                    }
                    pending_trim = true;
                }
                Op::Jump(x, y) => {
                    let flags = if pending_trim { FLAG_TRIM } else { FLAG_JUMP };
                    pending_trim = false;
                    push_move(&mut out, x - cur.0, y - cur.1, flags);
                    cur = (x, y);
                }
                Op::Stitch(x, y) => {
                    if pending_trim {
                        push_move(&mut out, 0, 0, FLAG_TRIM);
                        pending_trim = false;
                    }
                    push_move(&mut out, x - cur.0, y - cur.1, 0);
                    cur = (x, y);
                }
            }
        }
        if pending_trim {
            push_move(&mut out, 0, 0, FLAG_TRIM);
        }
    }
    out.push(0xFF);
    out
}

/// Build the PEC block (without any PES wrapper) for a prepared pattern.
fn build_pec(prep: &Prepared, name: &str) -> Result<Vec<u8>> {
    if prep.slots.len() > MAX_COLORS {
        return Err(Error::Unsupported(format!(
            "PES/PEC stores at most {MAX_COLORS} colors; this design has {}",
            prep.slots.len()
        )));
    }
    let palette = kasnak_threads::pec_palette();
    let mut indices: Vec<u8> = prep
        .slots
        .iter()
        .map(|s| {
            palette_index(&s.thread, &palette, kasnak_threads::PEC_BRAND, kasnak_threads::PEC_MATCHABLE) as u8
        })
        .collect();
    if indices.is_empty() {
        indices.push(20); // an empty design still lists one color (black)
    }
    let stitches = encode_stitches(prep);
    let bounds =
        prep.bounds(false).unwrap_or(crate::common::Bounds { min_x: 0, min_y: 0, max_x: 0, max_y: 0 });

    let mut out = Vec::with_capacity(PEC_STITCHES + stitches.len() + (indices.len() + 1) * THUMB_BYTES);
    // Section 1: label, thumbnail size, colors (512 bytes).
    let label = ascii_name(name, 8);
    let label = if label.is_empty() { "Untitled".to_string() } else { label };
    out.extend_from_slice(format!("LA:{label:<16}\r").as_bytes());
    out.extend_from_slice(&[b' '; 12]);
    out.extend_from_slice(&[0xFF, 0x00, THUMB_ROW_BYTES as u8, THUMB_H as u8]);
    out.extend_from_slice(&[b' '; 12]);
    debug_assert_eq!(out.len(), 48);
    out.push((indices.len() - 1) as u8);
    out.extend_from_slice(&indices);
    out.resize(PEC_SECTION2, b' ');
    // Section 2: stitch-section header (20 bytes).
    out.extend_from_slice(&[0x00, 0x00]);
    let graphics_offset = (20 + stitches.len()) as u32;
    if graphics_offset > 0x00FF_FFFF {
        return Err(Error::Unsupported("PEC stitch data larger than 16 MB".into()));
    }
    out.extend_from_slice(&graphics_offset.to_le_bytes()[..3]);
    out.extend_from_slice(&[0x31, 0xFF, 0xF0]);
    out.extend_from_slice(&(bounds.width().clamp(0, i16::MAX as i64) as i16).to_le_bytes());
    out.extend_from_slice(&(bounds.height().clamp(0, i16::MAX as i64) as i16).to_le_bytes());
    out.extend_from_slice(&0x01E0u16.to_le_bytes());
    out.extend_from_slice(&0x01B0u16.to_le_bytes());
    // Offset of the start point from the top-left corner, as a long-form jump (big-endian).
    out.extend_from_slice(&(0x9000u16 | ((-bounds.min_x) & 0x0FFF) as u16).to_be_bytes());
    out.extend_from_slice(&(0x9000u16 | ((-bounds.min_y) & 0x0FFF) as u16).to_be_bytes());
    debug_assert_eq!(out.len(), PEC_STITCHES);
    out.extend_from_slice(&stitches);
    out.extend_from_slice(&thumbnails(prep, indices.len()));
    Ok(out)
}

/// PES v1 hoop codes with their sewing field (width, height in 0.1 mm), smallest first. Version 1
/// only distinguishes these two (any non-zero code means 130 × 180).
const PES_V1_HOOPS: [(u16, i64, i64); 2] = [(0, 1000, 1000), (1, 1300, 1800)];

/// Hoop code for the PES v1 header: the smallest standard hoop the design (`width` × `height`,
/// 0.1 mm) fits in, or the largest one when none fits. Larger hoops (160 × 260, 200 × 300, …)
/// cannot be expressed in v1; the real design size is in the PEC header, which machines use.
pub(crate) fn pes_v1_hoop(width: i64, height: i64) -> u16 {
    PES_V1_HOOPS
        .iter()
        .find(|&&(_, hw, hh)| width <= hw && height <= hh)
        .map_or(PES_V1_HOOPS[PES_V1_HOOPS.len() - 1].0, |h| h.0)
}

/// Write a PES v1 file (minimal PES header + PEC block).
pub(crate) fn write(
    pattern: &StitchPattern,
    machine: &MachineProfile,
    opts: &WriteOptions,
) -> Result<Vec<u8>> {
    let prep = prepare(pattern, machine, &SPEC)?;
    let name = opts.name.as_deref().unwrap_or(&pattern.name);
    let pec = build_pec(&prep, name)?;
    let (w, h) = prep.bounds(false).map_or((0, 0), |b| (b.width(), b.height()));
    let mut out = Vec::with_capacity(PES_V1_HEADER_LEN + pec.len());
    out.extend_from_slice(b"#PES0001");
    out.extend_from_slice(&(PES_V1_HEADER_LEN as u32).to_le_bytes());
    out.extend_from_slice(&pes_v1_hoop(w, h).to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes()); // use existing design area colors
    out.extend_from_slice(&0u16.to_le_bytes()); // number of PES design objects: none
    out.extend_from_slice(&[0, 0, 0, 0]); // end of PES objects
    debug_assert_eq!(out.len(), PES_V1_HEADER_LEN);
    out.extend_from_slice(&pec);
    Ok(out)
}

/// Write a standalone PEC file (`#PEC0001` + PEC block). Not a [`crate::Format`]; exposed via
/// [`crate::write_pec`].
pub(crate) fn write_pec(
    pattern: &StitchPattern,
    machine: &MachineProfile,
    opts: &WriteOptions,
) -> Result<Vec<u8>> {
    let prep = prepare(pattern, machine, &SPEC)?;
    let name = opts.name.as_deref().unwrap_or(&pattern.name);
    let mut out = b"#PEC0001".to_vec();
    out.extend_from_slice(&build_pec(&prep, name)?);
    Ok(out)
}

pub(crate) fn sniff(bytes: &[u8]) -> bool {
    bytes.starts_with(b"#PES") || bytes.starts_with(b"#PEC0001")
}

// ---------------------------------------------------------------------------------------------
// Thumbnails
// ---------------------------------------------------------------------------------------------

/// A 48×38 1-bit image; bit 0 of each byte is the leftmost pixel.
struct Thumb([u8; THUMB_BYTES]);

impl Thumb {
    fn new() -> Self {
        let mut t = Thumb([0; THUMB_BYTES]);
        t.frame();
        t
    }

    fn set(&mut self, x: i64, y: i64) {
        if (0..THUMB_W as i64).contains(&x) && (0..THUMB_H as i64).contains(&y) {
            let (x, y) = (x as usize, y as usize);
            self.0[y * THUMB_ROW_BYTES + x / 8] |= 1 << (x % 8);
        }
    }

    /// A rounded rectangle border around the picture area.
    fn frame(&mut self) {
        for x in 4..=43 {
            self.set(x, 1);
            self.set(x, 36);
        }
        for y in 3..=34 {
            self.set(2, y);
            self.set(45, y);
        }
        for (x, y) in [(3, 2), (44, 2), (3, 35), (44, 35)] {
            self.set(x, y);
        }
    }

    fn line(&mut self, a: (i64, i64), b: (i64, i64)) {
        // Bresenham.
        let (mut x0, mut y0) = a;
        let (x1, y1) = b;
        let dx = (x1 - x0).abs();
        let dy = -(y1 - y0).abs();
        let sx = if x0 < x1 { 1 } else { -1 };
        let sy = if y0 < y1 { 1 } else { -1 };
        let mut err = dx + dy;
        loop {
            self.set(x0, y0);
            if x0 == x1 && y0 == y1 {
                break;
            }
            let e2 = 2 * err;
            if e2 >= dy {
                err += dy;
                x0 += sx;
            }
            if e2 <= dx {
                err += dx;
                y0 += sy;
            }
        }
    }
}

/// Picture area inside the frame (inclusive pixel bounds).
const AREA_X0: i64 = 5;
const AREA_X1: i64 = 42;
const AREA_Y0: i64 = 4;
const AREA_Y1: i64 = 33;

/// The main thumbnail (all colors) followed by `color_images` per-color thumbnails (images
/// for colors without prepared slots stay empty frames).
fn thumbnails(prep: &Prepared, color_images: usize) -> Vec<u8> {
    // Bounds of stitched positions only.
    let mut min = (i64::MAX, i64::MAX);
    let mut max = (i64::MIN, i64::MIN);
    for op in prep.slots.iter().flat_map(|s| &s.ops) {
        if let Op::Stitch(x, y) = *op {
            min = (min.0.min(x), min.1.min(y));
            max = (max.0.max(x), max.1.max(y));
        }
    }
    let mut main = Thumb::new();
    let mut per_color: Vec<Thumb> = (0..color_images).map(|_| Thumb::new()).collect();
    if min.0 <= max.0 {
        let w = (max.0 - min.0).max(1) as f64;
        let h = (max.1 - min.1).max(1) as f64;
        let aw = (AREA_X1 - AREA_X0) as f64;
        let ah = (AREA_Y1 - AREA_Y0) as f64;
        let scale = (aw / w).min(ah / h);
        let ox = AREA_X0 as f64 + (aw - w * scale) / 2.0;
        let oy = AREA_Y0 as f64 + (ah - h * scale) / 2.0;
        let map = |x: i64, y: i64| {
            (
                (ox + (x - min.0) as f64 * scale).round() as i64,
                (oy + (y - min.1) as f64 * scale).round() as i64,
            )
        };
        for (k, slot) in prep.slots.iter().enumerate() {
            let mut prev: Option<(i64, i64)> = None;
            for op in &slot.ops {
                match *op {
                    Op::Stitch(x, y) => {
                        let p = map(x, y);
                        let a = prev.unwrap_or(p);
                        main.line(a, p);
                        if let Some(t) = per_color.get_mut(k) {
                            t.line(a, p);
                        }
                        prev = Some(p);
                    }
                    Op::Jump(..) | Op::Trim => prev = None,
                }
            }
        }
    }
    let mut out = Vec::with_capacity((color_images + 1) * THUMB_BYTES);
    out.extend_from_slice(&main.0);
    for t in per_color {
        out.extend_from_slice(&t.0);
    }
    out
}

/// Decode the thumbnails stored in a PEC block (main image first), as rows of booleans.
/// Exposed for tests and UIs that want to show the machine preview.
pub(crate) fn read_thumbnails(bytes: &[u8]) -> Result<Vec<Vec<Vec<bool>>>> {
    let pec = if bytes.starts_with(b"#PEC0001") {
        8
    } else {
        let mut c = Cursor::at(bytes, 8)?;
        c.u32_le()? as usize
    };
    let mut c = Cursor::at(bytes, pec)?;
    c.seek(pec + 48)?;
    let count = c.u8()?;
    let n = if count == 0xFF { 0 } else { count as usize + 1 };
    c.seek(pec + PEC_SECTION2 + 2)?;
    let goff = c.u24_le()? as usize;
    let gstart = pec + PEC_SECTION2 + goff;
    let mut c = Cursor::at(bytes, gstart)?;
    let mut images = Vec::new();
    for _ in 0..=n {
        let data = c.bytes(THUMB_BYTES)?;
        let img = (0..THUMB_H)
            .map(|y| (0..THUMB_W).map(|x| data[y * THUMB_ROW_BYTES + x / 8] & (1 << (x % 8)) != 0).collect())
            .collect();
        images.push(img);
    }
    Ok(images)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pes_v1_hoop_is_smallest_fitting_or_largest() {
        assert_eq!(pes_v1_hoop(0, 0), 0);
        assert_eq!(pes_v1_hoop(1000, 1000), 0);
        assert_eq!(pes_v1_hoop(1001, 500), 1);
        assert_eq!(pes_v1_hoop(1300, 1800), 1);
        // 150 mm does not fit any v1 hoop: the largest code (130 × 180) is used.
        assert_eq!(pes_v1_hoop(1500, 1000), 1);
        assert_eq!(pes_v1_hoop(2000, 3000), 1);
    }
}
