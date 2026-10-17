# Tajima DST (as implemented)

Source module: `crates/kasnak-formats/src/dst.rs`.

## Layout

A 512-byte ASCII header followed by 3-byte stitch records.

### Header

Each field is a two-letter key, a colon, a fixed-width value and a carriage return (0x0D):

| Offset | Field | Width | Written as |
|---|---|---|---|
| 0 | `LA:` label | 16 + CR | design name, ASCII (accents transliterated), max 8 chars, space padded; `Untitled` if empty |
| 20 | `ST:` records | 7 + CR | number of body records excluding the END record, right-aligned |
| 31 | `CO:` color changes | 3 + CR | number of color-change records |
| 38 | `+X:` | 5 + CR | largest X reached, 0.1 mm (origin included, so ≥ 0) |
| 47 | `-X:` | 5 + CR | magnitude of the smallest X |
| 56 | `+Y:` | 5 + CR | largest Y (file Y is **up**) |
| 65 | `-Y:` | 5 + CR | magnitude of the smallest Y |
| 74 | `AX:` | sign + 5 + CR | X of the last position relative to the start |
| 84 | `AY:` | sign + 5 + CR | Y of the last position |
| 94 | `MX:` / `MY:` | `+    0` | multi-volume offsets, always zero |
| 114 | `PD:` | `******` + CR | multi-volume marker |
| 124 | 0x1A | 1 | end-of-text byte |
| 125 | spaces | to 512 | padding |

The reader only uses `LA:` (as the pattern name); records start at offset 512.

### Records

Each record moves by up to ±121 units (0.1 mm) per axis, encoded in **balanced ternary** with
digits 1, 3, 9, 27, 81. Every digit is −1, 0 or +1 and has a "plus" and a "minus" bit:

| Byte | bit 7 | bit 6 | bit 5 | bit 4 | bit 3 | bit 2 | bit 1 | bit 0 |
|---|---|---|---|---|---|---|---|---|
| 0 | y +1 | y −1 | y +9 | y −9 | x −9 | x +9 | x −1 | x +1 |
| 1 | y +3 | y −3 | y +27 | y −27 | x −27 | x +27 | x −3 | x +3 |
| 2 | jump | stop | y +81 | y −81 | x −81 | x +81 | 1 | 1 |

Byte 2 control bits: `00` stitch, `10` jump, `11` color change (also used for stops),
`01` sequin mode (read as a plain jump). `00 00 F3` (both ±81 Y bits and both control bits set,
an impossible move) ends the design. A trailing partial record is ignored.

## Command mapping

| Kasnak | Written as | Read back |
|---|---|---|
| `Stitch` | stitch record(s), split at 12.1 mm per axis | `Stitch` |
| `Jump` | jump record(s), split at `max_jump` (≤ 12.1 mm per axis) | `Jump` (runs of ≥ 3 records: see trims) |
| `Trim` | `TrimMode::Jumps{n}`: n jump records with offsets `+0.2, −0.4, +0.2 …` mm diagonally, ending at the trim point; `Command` behaves like `Jumps{3}` (DST has no trim code); `None`: nothing | a run of **≥ 3 consecutive jump records** → `Trim` at the start of the run + one `Jump` to its end |
| `ColorChange`, `Stop` | color-change record (operator assigns the needle; a stop is the same needle) | `ColorChange` |
| `End` | `00 00 F3` | `End` |

DST stores no colors: the reader assigns distinct default threads
(`kasnak_threads::default_threads`, white last).

## Notes and decisions

- Trim threshold: most machines trim after a configurable number of consecutive jumps, often 3
  (sometimes up to 5). Kasnak's DST machine profile uses `Jumps { count: 3 }`; raise it in the
  profile for machines configured higher. A plain travel of 3+ records (> 24.2 mm with the
  default 12.1 mm `max_jump`) is also trimmed by such machines — the planner adds a trim for
  long travels anyway.
- No trailing 0x1A after the END record (some software adds one; readers ignore it).
- No optional `AU`/`CP`/`TC` header extensions are written.
