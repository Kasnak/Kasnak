# Janome SEW (`.sew`)

Older Janome (and Elna / Kenmore) home machines. **Read only** (wave K3, OU-02).

Sources: the KDE "Liberty" file-format wiki (Janome page) and the EduTech Wiki JEF page for the
shared stitch encoding (prose descriptions only).

## Layout (little-endian)

| Offset | Size | Content |
|---|---|---|
| 0x00 | u16 | colour count (at most 12) |
| 0x02 | 12 × u16 | Janome thread codes (the same 1-based codes as JEF; unused slots 0) |
| 0x1A | 12 × u16 | unknown (8, 0 or 255 in known files) |
| 0x32 | 12 × u16 | stitches per colour (approximate) |
| 0x4A … | | monochrome machine previews (48×32, 24×22 per colour, 64×48, 64×48 per colour, one variable) at fixed offsets |
| 0x1D78 | | stitch data |

Stitch data = the JEF encoding: `dx dy` signed bytes (0.1 mm, ±12.7 mm, Y up); escape `0x80`:
`80 01` next colour, `80 02 dx dy` move (jump; `80 02 00 00` = trim), `80 10` end.

## Implementation

- Threads: each code is looked up in the Janome palette (`kasnak_threads::jef_thread`); an
  unknown code reads as black named "Unknown (n)". A colour change to the same thread reads
  back as `Stop` (as in JEF).
- `80 01`: the KDE page describes it as two bytes; JEF files write `80 01 00 00`. The reader
  takes the two-byte form and skips a following `00 00` — a zero-length stitch right after a
  colour change would be meaningless — so both forms read with consistent positions. If a
  real file carried a non-zero displacement after `80 01`, it would read as one stitch instead
  of a jump (positions stay correct).
- Other `80 xx` codes are read as moves with two displacement bytes (with a warning).
- Strict reading fails for more than 12 colours or a file shorter than 0x1D78 bytes; lenient
  reading (IO-07) uses the first 12 colours and recovers truncated stitch data.
- Detection: the `.sew` extension only (no magic).

## Why not written

The unknown table at 0x1A and the previews are not described well enough to produce files that
machines are known to accept. JEF is the modern Janome format and is written.

## Open points

- No real SEW file was available: the reader is tested with files built from the description
  (`tests/common::sew_file`: a JEF stitch section in a SEW container). A real file in the
  corpus test confirms the colour-change form and the 1-based codes.
