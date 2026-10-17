# Pfaff / Husqvarna Viking VP3 (as implemented)

Source module: `crates/kasnak-formats/src/vp3.rs`. VP3 is the format of the project owner's
machine (Pfaff Creative 1.5), so the writer sticks to the most conservative reading of the public
descriptions.

**Sources (public, reverse-engineered notes; no vendor specification exists):** the KDE
"Liberty" file-format notes for Viking/Pfaff VP3 (packet structure with byte offsets) and the
EduTech Wiki "Embroidery format VP3" page. Where they disagree, the KDE notes (which give exact
offsets) were followed; the disagreements are listed below.

**Observed in files exported by other software (2026-10-17):** one VP3 file exported for the
owner's machine by commercial digitizing software was studied as a black box (byte layout and
decoded stitch stream only; the file is private and not part of the repository; test fixtures
are synthetic). It confirmed the layout below field for field and settled the open points
marked *observed* — most importantly the thread cut `80 03`.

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
    i32 ×2  design centre x, y (µm, Y up) = right − w/2, top − h/2 (halves rounded down in 0.1 mm)
    00 00 00
    i32 ×6  −w/2, +w/2, −h/2, +h/2, w, h (µm; all positions are whole 0.1 mm)
    N-WStr  settings ("")
    u8 ×2   100, 100
    i32 ×4  4096, 0, 0, 4096            (looks like an identity matrix in 1/4096 units)
    "xxPP" 01 00
    N-WStr  producer
    u16     number of color blocks
    00 05 00  u32 len (to end of this block, incl. trailing 00)   one per color slot
      i32 ×2  block start relative to the design centre (µm, Y up): block 0 = its first stitch;
              block k > 0 = where block k − 1 ended (blocks are chained, observed)
      u8      1 (colors in this thread)
      00 RR GG BB 00 00       color entry
      00                      unknown
      05                      thread type (rayon)
      28                      weight 40
      N-Str   catalog code    (Thread::code)
      N-Str   name            (Thread::name)
      N-Str   brand           (Thread::brand)
      i32 ×2  displacement start → end of block = sum of all offsets in the run (µm, Y up)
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
| `80 03` | **thread cut (trim)** — observed |
| other `80 xx` | read as no-ops |

## Command mapping

| Kasnak | Written as | Read back |
|---|---|---|
| `Stitch` | `dx dy`, split at ±12.7 mm per axis | `Stitch` |
| `Jump` | long move(s), split at `max_jump` (12.7 mm in the VP3 profiles) | `Jump` |
| `Trim` (`Command`) | `80 03`; the move after it is one plain `dx dy` record when it fits (± 12.7 mm), else long moves | `Trim` |
| `Trim` (`Jumps{n}` / `None`) | n small cancelling long moves / nothing | jumps / heuristic below |
| `ColorChange` | new thread block with the next thread | `ColorChange` |
| `Stop` | new thread block with the **same** thread (the machine stops between blocks) | `Stop` (identical thread) |
| `End` | nothing after the last stitch (observed) | `End` |

Block 0 starts at its first stitch. Every later block starts where the previous one ended, and
its travel to the first stitch is a long move inside the block — exactly as in the observed
file, whose block starts equal the previous start plus the previous displacement.

## Observed in files exported by other software

What the studied file showed (3 thread blocks, ≈15 600 stitches, codes `80 01`, `80 02`, `80 03`
only — no unknown codes or header fields):

- **`80 03` is a thread cut.** All eight occurrences sit in the middle of a run, each right
  after a tie-off ending in a zero-length stitch (`… 02 FD  FE 03  02 FD  00 00  80 03`) and
  right before **one** ordinary `dx dy` record of 4–10 mm to the next object followed by tie-in
  stitches. That is the trim → move → start-of-object pattern. Kasnak's writer reproduces it.
- **Untrimmed travel** uses a single long move `80 01 x16 y16 80 02` of up to 52 mm (never
  split); those travels were left untrimmed by the software (e.g. hidden under later stitching).
- **No `80 03` at the end** of the last block (the file simply ends after the last stitch and the
  block's trailing `00`). Kasnak no longer appends one.
- **Blocks are chained** (start of block k + displacement = start of block k + 1); displacement =
  sum of all offsets of the run, Y negated. This confirms the Y conventions above.
- **Geometry**: every position and extent is a whole number of 0.1 mm; the hoop values are
  −w/2, +w/2, −h/2, +h/2, w, h with halves rounded down; the centre is right − w/2,
  top − h/2. Kasnak now computes these the same way (its hoop values were byte-identical to the
  studied file's when re-exporting the same design).
- Thread entry `01 00 RR GG BB 00 00 00 05 28` + code / name / brand strings — exactly the layout
  Kasnak writes. The file's extents were 0.1 mm off its own block positions (a rounding
  inconsistency in that software); Kasnak writes the exact bounds.
- Not aligned on purpose: the producer string (the file has "Produced by     Software Ltd";
  Kasnak writes "Produced by Kasnak") and the summary's u32 "stitch count" (the file's value is
  slightly larger than its number of stitches and does not follow from the record counts; Kasnak
  writes the number of stitches).
- Long moves: the file never splits travel, while Kasnak splits jumps at the machine profile's
  `max_jump` (12.7 mm for the VP3 profiles). Both decode identically; raising `max_jump` for VP3
  profiles would match the observed output (request to PM).

## Decisions where sources disagree / open points

1. **Hoop packet extents**: KDE lists six values (left, right, bottom, top, width, height); the
   EduTech table shows four. Six are written — *observed*: six.
2. **Color entry**: KDE's single-color example is `01 | 00 RR GG BB 00 00 | 00 | 05 | 28`;
   EduTech's example has one more `00`. The KDE layout is written — *observed*: KDE layout.
3. **`80 03`**: KDE calls code 3 a deleted/null stitch, EduTech "end of stitches" —
   *observed*: a thread cut used mid-block. Written for every trim in `TrimMode::Command`.
4. **Block start**: relative to the design centre (EduTech) — *observed*: yes, and chained.
5. Producer string is "Produced by Kasnak" (machines are not known to check it).

## Reading trims

`80 03` is read as `Trim`. **Fallback** for files without any `80 03` (older or other writers):
a run of consecutive long moves (jumps) that directly follows a stitch and whose travel — the
straight-line distance from that stitch to the end of the run — is at least
`VP3_TRIM_MIN_TRAVEL_MM` = **3 mm** gets a `Trim` at the stitch, before the jumps. The
straight-line travel (not the summed jump lengths) is used because it is the length of thread
that would be left; it is the more conservative choice (an out-and-back route is not trimmed).
Jumps to a color block's start follow a color change and get no trim (the color change implies
the cut). When a file contains cuts, its untrimmed long moves stay plain `Jump`s (the observed
file deliberately left 10 long travels untrimmed).

## Reader robustness

Packets are located by tag + plausible length (fallback scanning inside the parent packet if a
header variant has a different size); every nested length is clamped to its parent; unknown
escape codes are ignored; multi-hoop files are read by concatenating their hoops.
