# Happy TAP (`.tap`)

Happy Japan multi-needle machines. Read and write (wave K3, OU-02).

## Layout

A TAP file is the **stitch-record part of a DST file without its 512-byte header**: 3-byte
records, balanced ternary displacements of up to ±121 units (0.1 mm) per axis, Y up, the jump
bit (`0x80` in byte 3), jump + stop bits (`0xC0`) for a colour change / stop, and the two low
bits of byte 3 always set. `00 00 F3` ends the design. See [dst.md](dst.md) for the bit table.
TAP stores no name, extents, start point or colours. (Some software ships a separate `.MON`
header file next to it; Kasnak neither needs nor writes one.)

## Implementation

- Reading and writing reuse the DST record code (`dst::read_body`, `dst::encode_body`), so TAP
  behaves exactly like DST: a run of 3 or more jump records reads as a trim; trims in
  `TrimMode::Command` are written as 3 small cancelling jumps; moves are split at 12.1 mm (and
  the machine profile's `max_jump`). A TAP file equals the DST file of the same design minus
  its first 512 bytes (tested).
- Colours: none stored; the reader assigns distinct default threads (like DST).
- Detection (TAP has no magic): the `.tap` extension, or the structure — a multiple of 3 bytes,
  `00 00 F3` last, and the DST marker bits in ≥ 95 % of the records. A DST file never matches
  (its 512-byte header makes the length ≡ 2 mod 3).
- Machine profile: the generic DST profile fits Happy machines.
- SQ-11 start point: written as leading jump records (like DST).
- Needles (CO-14): not stored.

## Sample

`tests/samples/machine/kasnak-sample.tap` (golden, from the procedural flower).

## Open points

- No real-machine check yet (as for every format).
