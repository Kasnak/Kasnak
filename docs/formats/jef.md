# Janome JEF (as implemented)

Source module: `crates/kasnak-formats/src/jef.rs`. Source: the public EduTech Wiki page
"Embroidery format JEF" (header, hoop codes, commands, palette).

## Header (little-endian)

| Offset | Size | Value |
|---|---|---|
| 0x00 | u32 | stitch data offset = `0x74 + 8 × colors` |
| 0x04 | u32 | 0x14 |
| 0x08 | 14 | date `YYYYMMDDHHMMSS` (`WriteOptions::timestamp`, default 2026-01-01 00:00:00) |
| 0x16 | 2 | `00 00` |
| 0x18 | u32 | number of color slots |
| 0x1C | u32 | stitch data length / 2 (a 4-byte command counts 2) incl. the end marker |
| 0x20 | u32 | hoop code (below) |
| 0x24 | i32 ×4 | design extents from the hoop centre: left, top, right, bottom (0.1 mm, distances) |
| 0x34 | i32 ×4 | edge distances in the 110 × 110 hoop (`w/2 − left`, `h/2 − top`, …) or −1 ×4 if it does not fit |
| 0x44 | i32 ×4 | same for 50 × 50 |
| 0x54 | i32 ×4 | same for 140 × 200 |
| 0x64 | i32 ×4 | same for 200 × 200 |
| 0x74 | u32 × n | Janome palette index per color slot (1–78) |
| … | u32 × n | thread type, 0x0D |

Hoop codes (sewing field in mm): 0 = 110 × 110, 1 = 50 × 50, 2 = 140 × 200, 3 = 126 × 110,
4 = 200 × 200. The writer picks the smallest that holds the design around the centre
(50×50 → 110×110 → 126×110 → 140×200 → 200×200; 200×200 if nothing fits).

## Stitch data (0.1 mm, Y up)

| Bytes | Meaning |
|---|---|
| `dx dy` (`dx ≠ 0x80`) | stitch, ±12.7 mm |
| `80 01 dx dy` | color change (written with `00 00`) |
| `80 02 dx dy` | jump; `80 02 00 00` (zero jump) = trim |
| `80 10` | end |

| Kasnak | Written as | Read back |
|---|---|---|
| `Stitch` | `dx dy`, split at ±12.7 mm | `Stitch` |
| `Jump` | `80 02 dx dy`, split at `max_jump` | `Jump` |
| `Trim` (`Command`) | `80 02 00 00` (machines with "trim on jump" cut here) | `Trim` |
| `ColorChange` | `80 01 00 00` + next palette index | `ColorChange` |
| `Stop` | `80 01 00 00` + same palette index repeated | `Stop` |
| `End` | `80 10` | `End` |

Threads map to the 78-entry Janome palette with `kasnak_threads::palette_distance` (CIEDE2000
with kL = 2, no rotation term; see [threads.md](threads.md)) (a thread that is a `janome-jef`
chart entry keeps its index).

## Notes and decisions

- The fourth hoop-edge block is computed for 200 × 200 (the public description calls it
  "custom hoop" without a size).
- Bytes 0x16–0x17 are written as `00 00` (documented as written by Janome's own software).
- Newer Janome hoops (SQ14, RE20, RE28, …) have no documented codes here; their designs get the
  smallest listed code that fits, or 200 × 200.
