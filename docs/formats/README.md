# Machine formats (`kasnak-formats`)

Kasnak reads and writes five machine embroidery formats. All of them are implemented from
scratch from public format descriptions (clean room, `PLAN.md` §15.4); each per-format page
describes the byte layout **as implemented** and the decisions taken where the public sources
disagree.

| Format | Ecosystem | Read | Write | Page |
|---|---|---|---|---|
| DST | Tajima / commercial multi-needle | ✔ | ✔ | [dst.md](dst.md) |
| VP3 | Pfaff / Husqvarna Viking (owner's Pfaff Creative 1.5) | ✔ | ✔ | [vp3.md](vp3.md) |
| PES (+ PEC) | Brother / Baby Lock | ✔ (any version, also `#PEC0001`) | ✔ (v1 + PEC) | [pes.md](pes.md) |
| JEF | Janome | ✔ | ✔ | [jef.md](jef.md) |
| EXP | Melco / Bernina | ✔ | ✔ | [exp.md](exp.md) |

Thread colors and the fixed format palettes live in `kasnak-threads`: see [threads.md](threads.md).

## API

```rust
pub enum Format { Dst, Vp3, Pes, Jef, Exp }                // frozen
pub fn detect(bytes: &[u8], file_name: Option<&str>) -> Option<Format>;          // frozen
pub fn read(format: Format, bytes: &[u8]) -> Result<StitchPattern>;              // frozen
pub fn write(format: Format, pattern: &StitchPattern, machine: &MachineProfile) -> Result<Vec<u8>>; // frozen

// Additions
impl Format { pub fn stores_colors(&self) -> bool }
pub fn read_any(bytes: &[u8], file_name: Option<&str>) -> Result<(Format, StitchPattern)>;
pub struct WriteOptions { pub name: Option<String>, pub timestamp: Option<Timestamp> }
pub struct Timestamp { year, month, day, hour, minute, second }   // Timestamp::DEFAULT
pub fn write_with_options(format, pattern, machine, &WriteOptions) -> Result<Vec<u8>>;
pub fn write_pec(pattern, machine, &WriteOptions) -> Result<Vec<u8>>;   // standalone #PEC0001
pub fn pec_thumbnails(bytes: &[u8]) -> Result<Vec<Vec<Vec<bool>>>>;     // 48×38 machine previews
```

Library code has no clock and no filesystem access (it runs in WebAssembly); callers pass a
`Timestamp` if they want one recorded (only JEF stores a date).

## Coordinates

- `StitchPattern` uses **absolute millimetres, Y down**; `(0, 0)` is the hoop centre.
- Machines start at the origin. Writers keep coordinates relative to it — no re-centring — and
  round every *absolute* position to the 0.1 mm grid, so long runs of tiny stitches never drift.
- File units: 0.1 mm for all stitch data; VP3 positions/extents are µm. Y up in DST, EXP, JEF
  and in VP3 position fields; Y down in PEC and in VP3 stitch offsets.
- Readers return positions relative to the file's start point (VP3: its stored design centre
  plus each color block's start offset).

## Command mapping

| Kasnak | DST | VP3 | PES / PEC | JEF | EXP |
|---|---|---|---|---|---|
| `Stitch` | record, ±12.1 mm | `dx dy`, ±12.7 mm | short (±6.3 mm) or long (±204.7 mm) form | `dx dy`, ±12.7 mm | `dx dy`, ±12.7 mm |
| `Jump` | jump bit, ±12.1 mm | long move `80 01 x16 y16 80 02` | long form + jump flag `0x10` | `80 02 dx dy` | `80 04 dx dy` |
| `Trim` (`Command`) | 3 jumps that cancel out | `80 03` thread cut (observed in files from other software); the next move is one plain record when it fits | trim flag `0x20` on the next move (or a zero move) | `80 02 00 00` (zero jump) | none documented → dropped |
| `Trim` (`Jumps{n}`) | n cancelling jumps | n long moves | n jumps | n jumps | n jumps |
| `ColorChange` | jump+stop bits (`C3`) | new thread block | `FE B0 xx` + next palette index | `80 01 00 00` + next palette index | `80 01 00 00` |
| `Stop` | as color change | new block, same thread | `FE B0 xx`, same palette index repeated | `80 01 00 00`, same index repeated | as color change |
| `End` | `00 00 F3` | nothing after the last stitch | `FF` | `80 10` | end of file |

Reading reverses the table. Where a format stores colors (VP3, PES, JEF), a color change to an
**identical** thread is read back as `Stop` — that is how those formats express a pause. DST and
EXP cannot tell a stop from a color change: both read back as `ColorChange`, and the reader
assigns distinct default threads (`kasnak_threads::default_threads`). DST reads a run of
**3 or more consecutive jump records** as a trim (that is what the machines do) and returns
`Trim` + one jump to the end of the run. VP3 reads `80 03` as `Trim`; for VP3 files without
any `80 03` the reader falls back to inserting a `Trim` before a run of jumps that follows a
stitch and travels ≥ 3 mm (`VP3_TRIM_MIN_TRAVEL_MM`, see [vp3.md](vp3.md)).

## Writing pipeline

All writers share one preparation step (`common::prepare`):

1. **Validate** — finite coordinates, moves within ±3 m; otherwise `Error::Invalid`.
2. **Color slots** — split at `ColorChange` (next thread) and `Stop` (same thread). Everything
   after the first `End` is ignored. Slots without any stitch are dropped (their travel is
   recomputed). Missing threads fall back to default threads instead of failing.
3. **Normalise travel** — consecutive and zero-length jumps merge; a stitch that begins a new
   thread segment (pattern start, after a color change or a trim) away from the current
   position gets an explicit jump first, so no format ever sews a "stitch" across a travel;
   trims before the first stitch of a slot and repeated trims are dropped; a trim between
   jumps is emitted before the travel (cut first, then move).
4. **Trims** per `MachineProfile::trim_mode` — `Command`: the format's trim (see table);
   `Jumps { count }`: `count` jump records that wiggle ±0.2 mm and return to the trim point
   (deltas `+2, −4, +2, …` in 0.1 mm); `None`: dropped.
5. **Split moves** — jumps longer than `max_jump` (clamped to 1 mm … format limit) or the
   per-record limit become several equal jumps; stitches longer than the per-record limit
   become several equal stitches. Stitch *length* policy (`max_stitch`) is the planner's job.
6. **Palettes** — PEC and JEF map each thread to the nearest palette entry by
   `kasnak_threads::palette_distance` (CIEDE2000 with kL = 2 and without the rotation term, which
   keeps hue when no entry is close; see [threads.md](threads.md)) (a thread that *is* a palette entry — brand `Brother PEC palette` / `Janome JEF palette` and a numeric
   code — keeps its exact index; PEC applique entries 62–64 are never chosen automatically).

The round-trip tests compare patterns in this canonical form (see `tests/common/mod.rs`).

## Detection

`detect` checks magic bytes first: `#PES` / `#PEC0001` → PES, `%vsm%` → VP3, `LA:` with a
512-byte header → DST, a self-consistent JEF header (stitch offset = `0x74 + 8 × colors`, small
hoop code, digit date) → JEF. Then the file extension (`.pec` → PES). Finally a structural EXP
check (EXP has no magic): even length, not text, valid escapes with at least one command, ≥ 80 %
of stitch records within ±10 mm, extents within ±1 m. The EXP check is skipped when the name has
a known non-embroidery extension (images, SVG, `.kas`, documents), so such files are never
mistaken for EXP.

## Robustness and limits

- Readers accept at most 64 MiB of input and produce at most 4 million commands; every read is
  bounds-checked (`common::Cursor`), coordinates are accumulated in `i64`, nested lengths are
  clamped to their parent, and every loop advances. Tests feed truncated files, ~20 000 mutated
  files and 3 000 random buffers to every reader.
- Writers: PEC stores at most 255 colors; VP3 at most 65 535; coordinates ±3 m.

## Samples

`tests/samples/machine/kasnak-sample.{dst,exp,jef,pes,vp3}` are produced by the writer from a
small procedural flower (3 threads, trims, a stop). The test `tests/samples.rs` fails if the
writer output changes; regenerate intentionally with
`KASNAK_REGEN_SAMPLES=1 cargo test -p kasnak-formats --test samples`.

Inspect any file (counts, threads, PNG preview incl. PEC thumbnails):
`cargo run -p kasnak-formats --example inspect -- file.vp3 --png out.png`.

## Known gaps

- **Real-machine verification is still pending** for every format (PLAN.md §7.4). VP3 on the
  Pfaff Creative 1.5 is the first priority; see the open points in [vp3.md](vp3.md).
- EXP has no documented trim command (see exp.md); the VP3 thread cut `80 03` is known from an
  observed file, not from a public description (see vp3.md).
- PES is written as v1 with no PES design objects: PE-Design opens a blank document (all
  machines and other software read the PEC block). Thread RGB values stored in PES bodies
  are read for v5/v6 files when the header has no fill/motif/feather patterns; otherwise colors
  come from the PEC palette indices.
- Singer XXX (P2) is not implemented: the only public description found is a stub without the
  stitch encoding or color table layout.
- VP3 output is single-hoop; multi-hoop VP3 files are read by concatenating their hoops.
- No pyembroidery cross-check oracle in CI yet (PLAN.md §7.4).
