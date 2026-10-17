# Brother PES / PEC (as implemented)

Source module: `crates/kasnak-formats/src/pes.rs`. Sources: the public EduTech Wiki pages
"Embroidery format PES" and "Embroidery format PEC" (layout, palette).

A PES file is a PE-Design container whose body describes editable objects, plus a **PEC block**
that holds the machine data (stitches, palette indices, thumbnails). Brother machines and all
non-Brother software read only the PEC block.

## PES wrapper (written: version 1, minimal)

| Offset | Size | Value |
|---|---|---|
| 0 | 8 | `#PES0001` |
| 8 | u32 LE | PEC offset = 22 |
| 12 | u16 LE | hoop: the smallest v1 hoop the design size fits — 0 = 100 × 100 mm, 1 = 130 × 180 mm — or 1 (the largest v1 can express) when neither fits |
| 14 | u16 | 0 (use existing design area colors) |
| 16 | u16 | 0 PES objects |
| 18 | 4 | `00 00 00 00` (end of objects) |
| 22 | … | PEC block |

This is the documented "blank document" v1 form: PE-Design opens it as an empty design, every
machine and other program reads the PEC block. **Reading** accepts any `#PESxxxx` version (the
PEC offset is always at byte 8) and standalone `#PEC0001` files.

**Hoop field:** version 1 can only say 100 × 100 (0) or 130 × 180 (any other value). Kasnak
writes the smallest of the two that the design size fits, else the largest (130 × 180) — a
150 mm design therefore says 130 × 180. Larger Brother hoops (160 × 260, 200 × 300, …) cannot be
expressed in v1; the true design width/height are in the PEC header (section 2), which is what
machines use to check and centre the design. Writing a v5/v6 header (which has an explicit hoop
size) would require PES design objects whose layout is not reliably documented (see Known gaps).

## PEC block

Offsets relative to the start of the PEC block.

### Section 1 (512 bytes)

| Offset | Size | Value |
|---|---|---|
| 0 | 3 + 16 + 1 | `LA:` + label (ASCII, max 8 chars, space padded) + CR |
| 20 | 12 | spaces |
| 32 | 4 | `FF 00 06 26` (thumbnail: 6 bytes × 38 rows) |
| 36 | 12 | spaces |
| 48 | 1 | number of colors − 1 (0xFF would mean none) |
| 49 | n | PEC palette index (1–64) per color slot |
| … | to 512 | spaces |

### Section 2 (20 bytes at 512)

| Offset | Size | Value |
|---|---|---|
| 512 | 2 | `00 00` |
| 514 | 3 LE | graphics offset relative to 512 (= 20 + stitch data length) |
| 517 | 3 | `31 FF F0` |
| 520 | i16 LE | design width (0.1 mm) |
| 522 | i16 LE | design height |
| 524 | u16 LE | 0x01E0 |
| 526 | u16 LE | 0x01B0 |
| 528 | u16 BE ×2 | `0x9000 | (−min_x & 0xFFF)`, `0x9000 | (−min_y & 0xFFF)` — the start point's offset from the top-left corner, encoded like a long-form jump |
| 532 | … | stitch data, then thumbnails |

### Stitch data (0.1 mm, Y down)

Each move is X then Y; each coordinate is

- **short form**, 1 byte, bit 7 clear: 7-bit two's complement (Kasnak writes −63…63), or
- **long form**, 2 bytes, bit 7 set: bits 6–4 of the first byte are flags (`0x20` trim,
  `0x10` jump), its low nibble and the second byte a 12-bit two's complement value (±2047).

If either coordinate needs the long form or carries a flag, both are written long. Commands:
`FE B0 xx` color change (`xx` alternates 2, 1, …), `FF` end.

| Kasnak | Written as | Read back |
|---|---|---|
| `Stitch` | short or long form without flags | `Stitch` |
| `Jump` | long form, jump flag | `Jump` |
| `Trim` (`Command`) | trim flag on the first move of the following travel; a zero move with the trim flag when no travel follows | `Trim` (+ `Jump` if the move is non-zero) |
| `ColorChange` | `FE B0 xx`, next palette index in section 1 | `ColorChange` |
| `Stop` | `FE B0 xx`, same palette index repeated | `Stop` |
| `End` | `FF` | `End` |

Threads are mapped to the 64-color PEC palette with `kasnak_threads::palette_distance` (CIEDE2000
with kL = 2, no rotation term; see [threads.md](threads.md)) (entries 62–64, the applique
markers, are only used when a thread is explicitly that palette entry). Two different threads
that map to the same palette color become a pause (read back as `Stop`).

### Thumbnails

After the stitch data: one 48 × 38 1-bit image of the whole design, then one per color slot
(228 bytes each, rows top to bottom, **bit 0 = leftmost pixel**). Kasnak draws a rounded frame
and the stitches (Bresenham lines between consecutive penetrations, jumps not drawn) scaled to
fit inside it. `pec_thumbnails()` decodes them.

## Reading thread colors from PES v5 / v6 bodies

PEC slots carry only palette indices. PES v5 (`#PES0050`) and v6 (`#PES0060`) files also store
the real threads in their header, which the reader uses when it can reach them:

1. Walk the documented header (little-endian): hoop indicator + subversion (4 bytes), five
   u8-length strings (design, category, author, keywords, comments), the design-page settings
   (24 bytes in v5, 36 in v6), the image path (u8-length string), a 6 × f32 affine transform,
   then three u16 counts (programmable fills, motifs, feather patterns).
2. If any of those counts is non-zero (their record sizes are undocumented) or anything is out of
   bounds, stop and keep the palette colors.
3. Read the u16 thread count and per thread: catalog code (u8-length string), R, G, B, one
   padding byte, a u32 color type, then name, brand and chart (u8-length strings).
4. Assign threads to PEC slots: each slot takes the listed thread whose nearest PEC palette entry
   (CIEDE2000) equals the slot's index, preferring the next one in list order; once those are
   used, a repeated index stays on the previous thread (a pause). Slots without a match keep the
   palette color.

Other versions (v1–v4, v5.5) always use the palette colors.

## Known gaps

- No PES object bodies (`CEmbOne`/`CSewSeg`), so PE-Design cannot edit the design (it shows a
  blank document). The public descriptions of those structures are contradictory (stitch type
  flags, block terminators), and writing them wrong could make PE-Design reject the file.
- The PES-body color mapping relies on Kasnak's palette matching agreeing with the software that
  wrote the file; slots where it does not keep the palette color.
