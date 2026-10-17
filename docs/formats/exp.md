# Melco EXP (as implemented)

Source module: `crates/kasnak-formats/src/exp.rs`. Source: the public EduTech Wiki page
"Embroidery format EXP".

## Layout

No header and no colors. The file is a sequence of records (0.1 mm, **Y up**):

| Bytes | Meaning |
|---|---|
| `dx dy` (`dx ≠ 0x80`) | stitch, signed bytes, ±12.7 mm |
| `80 01 dx dy` | color change / stop (written with `00 00`) |
| `80 02 dx dy` | stitch (read only) |
| `80 04 dx dy` | jump |
| `80 80 dx dy` | read as a trim (never written, see below) |
| other `80 xx dx dy` | read as a plain move |

The design ends at the end of the file (no end marker is written).

| Kasnak | Written as | Read back |
|---|---|---|
| `Stitch` | `dx dy`, split at ±12.7 mm | `Stitch` |
| `Jump` | `80 04 dx dy`, split at `max_jump` | `Jump` |
| `Trim` (`Command`) | nothing (see below) | — |
| `Trim` (`Jumps{n}`) | n cancelling jumps | jumps |
| `ColorChange`, `Stop` | `80 01 00 00` | `ColorChange` |
| `End` | end of file | `End` |

## Decisions

- **Trims:** public descriptions disagree on `80 80` — described both as a trim and as the end
  of the design. Writing it mid-design could truncate the design on a machine that treats it as
  the end, so Kasnak never writes it: in `Command` mode trims are dropped (the following jump
  remains; many machines cut long jumps automatically). Use `TrimMode::Jumps` in a machine
  profile if a machine trims on consecutive jumps. The reader accepts `80 80` as a trim.
- EXP stores no colors; the reader assigns distinct default threads.
- Detection: EXP has no magic number, so `detect` recognises it by structure only after magic
  bytes and the file extension failed (see the README).
