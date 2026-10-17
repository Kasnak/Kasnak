# Pfaff / Husqvarna Viking VP3 (as implemented)

Source module: `crates/kasnak-formats/src/vp3.rs`. VP3 is the format of the project owner's
machine (Pfaff Creative 1.5), so the writer sticks to the most conservative reading of the public
descriptions.

**Sources (public, reverse-engineered notes; no vendor specification exists):** the KDE
"Liberty" file-format notes for Viking/Pfaff VP3 (packet structure with byte offsets) and the
EduTech Wiki "Embroidery format VP3" page. Where they disagree, the KDE notes (which give exact
offsets) were followed; the disagreements are listed below.

## Conventions

- All multi-byte integers are **big-endian**.
- `N-WStr` = u16 byte length + UTF-16BE text. `N-Str` = u16 byte length + 8-bit text (Kasnak
  writes ASCII: common accented/Turkish letters are transliterated, others become `?`; the
  reader accepts UTF-8 and falls back to Latin-1).
- Positions and extents are in **µm with Y up**; stitch offsets are in **0.1 mm with Y down**
  (the stitch-run header's Y scale is −10).
- Packets: 3-byte tag + u32 length of the rest of the packet.

## Layout

```
"%vsm%" 00                                   magic
N-WStr  producer ("Produced by Kasnak")
00 02 00  u32 len (to end of file)           embroidery summary
  N-WStr  settings ("")
  i32 ×4  extents right, top, left, bottom (µm, Y up)
  u32     stitch count
  u16     number of color blocks
  u8      0x0C
  u16     1 (hoop count)
  00 03 00  u32 len (to end of file)         hoop
    i32 ×2  design centre x, y (µm, Y up) = centre of the extents
    00 00 00
    i32 ×6  −w/2, +w/2, −h/2, +h/2, w, h (µm)
    N-WStr  settings ("")
    u8 ×2   100, 100
    i32 ×4  4096, 0, 0, 4096            (looks like an identity matrix in 1/4096 units)
    "xxPP" 01 00
    N-WStr  producer
    u16     number of color blocks
    00 05 00  u32 len (to end of this block, incl. trailing 00)   one per color slot
      i32 ×2  block start relative to the design centre (µm, Y up) = first stitch
      u8      1 (colors in this thread)
      00 RR GG BB 00 00       color entry
      00                      unknown
      05                      thread type (rayon)
      28                      weight 40
      N-Str   catalog code    (Thread::code)
      N-Str   name            (Thread::name)
      N-Str   brand           (Thread::brand)
      i32 ×2  displacement start → end of block (µm, Y up)
      00 01 00  u32 len        stitch run
        0A F6 00               scale x = 10, scale y = −10, 0
        records…
      00
```

### Stitch records

| Bytes | Meaning |
|---|---|
| `dx dy` (signed, `dx ≠ 0x80`) | stitch, 0.1 mm, Y down, ±12.7 mm |
| `80 01 x16 y16 80 02` | long move (jump), signed 16-bit offsets in 0.1 mm |
| `80 03` | written once, at the end of the **last** block's run |
| other `80 xx` | read as no-ops |

## Command mapping

| Kasnak | Written as | Read back |
|---|---|---|
| `Stitch` | `dx dy`, split at ±12.7 mm per axis | `Stitch` |
| `Jump` | long move(s), split at `max_jump` (12.7 mm in the VP3 profiles) | `Jump` |
| `Trim` | nothing extra: the travel after a trim is a long move (jump stitch); the machine cuts jump stitches according to its own setting | inferred: `Trim` before a run of long moves that follows a stitch and travels ≥ 3 mm (see below) |
| `ColorChange` | new thread block with the next thread | `ColorChange` |
| `Stop` | new thread block with the **same** thread (the machine stops between blocks) | `Stop` (identical thread) |
| `End` | `80 03` at the end of the last run | `End` |

Each block starts at its first stitch; leading travel of a block is not written because the
block's start position already moves the frame there (the machine moves while stopped for the
thread change). The reader inserts a `Jump` to each block start.

## Decisions where sources disagree / open points

1. **Hoop packet extents**: KDE lists six values (left, right, bottom, top, width, height); the
   EduTech table shows four. Six are written.
2. **Color entry**: KDE's single-color example is `01 | 00 RR GG BB 00 00 | 00 | 05 | 28`;
   EduTech's example has one more `00`. The KDE layout is written; the reader takes the color
   from bytes 1–3 of the first 6-byte entry.
3. **`80 03`**: KDE calls code 3 a deleted/null stitch, EduTech "end of stitches". Writing it
   anywhere but the very end could truncate a block under the second reading, so Kasnak writes
   it only once at the end of the final block (harmless under both readings).
4. **Trims**: neither source documents a trim code. Kasnak never writes an undocumented code;
   trims rely on the machine's jump-stitch trimming. **To verify on the Pfaff Creative 1.5**:
   whether jump stitches are cut automatically (and from which length).
5. **Block start**: EduTech says it is relative to the design centre; KDE only says "move
   needle". Kasnak writes it relative to the centre (and centres are usually ≈ 0 for designs
   placed in the hoop centre, so both readings agree in practice).
6. Producer string is "Produced by Kasnak" (machines are not known to check it).

## Reading trims (heuristic)

Because VP3 stores no trims, the reader infers them so that converting a VP3 file to DST, PES
or JEF keeps its cuts: a run of consecutive long moves (jumps) that directly follows a stitch
and whose travel — the straight-line distance from that stitch to the end of the run — is at
least `VP3_TRIM_MIN_TRAVEL_MM` = **3 mm** gets a `Trim` at the stitch, before the jumps. The
straight-line travel (not the summed jump lengths) is used because it is the length of thread
that would be left; it is the more conservative choice (an out-and-back route is not trimmed).
Jumps to a color block's start follow a color change and get no trim (the color change implies
the cut). 3 mm matches the common "trim jumps longer than about 3 mm" machine default. Shorter
jumps stay plain `Jump`s.

## Reader robustness

Packets are located by tag + plausible length (fallback scanning inside the parent packet if a
header variant has a different size); every nested length is clamped to its parent; unknown
escape codes are ignored; multi-hoop files are read by concatenating their hoops.
