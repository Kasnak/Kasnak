# Machine formats (`kasnak-formats`)

Kasnak reads eight machine embroidery formats and writes six of them. All of them are
implemented from scratch from public format descriptions (clean room, `PLAN.md` §15.4); each
per-format page describes the byte layout **as implemented** and the decisions taken where the
public sources disagree.

| Format | Ecosystem | Read | Write | Page |
|---|---|---|---|---|
| DST | Tajima / commercial multi-needle | ✔ | ✔ | [dst.md](dst.md) |
| VP3 | Pfaff / Husqvarna Viking (owner's Pfaff Creative 1.5) | ✔ | ✔ | [vp3.md](vp3.md) |
| PES (+ PEC) | Brother / Baby Lock | ✔ (any version, also `#PEC0001`) | ✔ (v1 + PEC) | [pes.md](pes.md) |
| JEF | Janome | ✔ | ✔ | [jef.md](jef.md) |
| EXP | Melco / Bernina | ✔ | ✔ | [exp.md](exp.md) |
| TAP | Happy (multi-needle) | ✔ | ✔ (wave K3) | [tap.md](tap.md) |
| SEW | Janome (older home machines) | ✔ (wave K3) | — | [sew.md](sew.md) |
| U01 | Barudan (multi-needle; stores needles) | ✔ (wave K3) | — | [u01.md](u01.md) |

`Format::ALL` lists the writable formats first; `Format::can_write()` is false for SEW and
U01 (`write` returns `Error::NotImplemented`), so export menus must filter on it. The serde /
JSON names are the extensions (`"tap"`, `"sew"`, `"u01"`).

**Recognised but not readable** (`unsupported_format(bytes, name)` returns a name and a
user-facing reason, so the app can say more than "unknown file type"): HUS and VIP (signature;
undocumented compression), SHV (signature; incomplete description), PCS / PCD / PCQ / PCM / KSM
(no public description), XXX (colour table undocumented), CSD (scrambled), ART (proprietary
container), PHC / PHB, DSB, DSZ, EMD, 10O, TBF, Z00 (incomplete or no description). See
"Format research" below.

Thread colors and the fixed format palettes live in `kasnak-threads`: see [threads.md](threads.md).

## API

```rust
pub enum Format { Dst, Vp3, Pes, Jef, Exp, Tap, Sew, U01 }  // frozen type; variants added in K3 (additive)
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

// Wave K3 (IO-07, CO-14) — what the engine calls
#[serde(default)]                                    // JSON = MachineImportOptions in engine-api
pub struct MachineImportOptions { pub min_stitch: f64, pub merge_same_color: bool,
                                  pub thread_chart: Option<String>, pub lenient: bool }
pub struct ImportReport { pub removed_stitches: usize, pub merged_blocks: usize,
                          pub mapped_threads: usize, pub max_delta_e: f64, pub warnings: Vec<String> }
pub struct MachineImport { pub format: Format, pub pattern: StitchPattern, pub report: ImportReport }
pub fn read_with_options(format: Format, bytes: &[u8], options: &MachineImportOptions,
                         chart: Option<&ThreadChart>) -> Result<MachineImport>;
pub fn read_any_with_options(bytes: &[u8], file_name: Option<&str>, options: &MachineImportOptions,
                             chart: Option<&ThreadChart>) -> Result<MachineImport>;   // detect + read
pub fn apply_import_options(pattern: StitchPattern, options: &MachineImportOptions,
                            chart: Option<&ThreadChart>, report: &mut ImportReport) -> StitchPattern;
pub const MERGE_TRIM_MIN_MM: f64 = 2.0;
impl Format { pub fn stores_needles(&self) -> bool }          // U01 only
pub struct UnsupportedFormat { pub extension: String, pub name: String, pub reason: String }
pub fn unsupported_format(bytes: &[u8], file_name: Option<&str>) -> Option<UnsupportedFormat>;
pub fn write_with_needles(format: Format, pattern: &StitchPattern, machine: &MachineProfile,
                          options: &WriteOptions, needles: &[u8]) -> Result<Vec<u8>>;
```

`chart` is the chart the **caller** resolved for `options.thread_chart` (the engine looks the id
up among the built-in charts first, then the session's user charts, D-51;
`kasnak_threads::find_chart(id, user_charts)` does the same). `needles[k]` is the needle
(1-based, 0 = unassigned) of colour block `k` = `pattern.threads[k]`.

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
   **Start point (SQ-11):** before the first stitch of the design, when there are several
   moves, the first one is the design's start point (`Anchor::Point`: the planner emits
   `Jump(start)`, `Jump(first stitch)`) and is kept as its own move — the frame goes to the
   start point, then to the first stitch. A design without a start point has a single leading
   move, so its files are byte for byte the same as before (golden samples unchanged; a start
   point at the origin or at the first stitch changes nothing either). Every format writes the
   start move as ordinary jump records; VP3 starts colour block 0 at the start point (its
   stored block start) and travels to the first stitch with long moves. DST reads a run of 3+
   jump records as a trim, so a far start point reads back as one move to the first stitch
   (the frame still passes the start point when sewing). The start point counts in the stored
   extents like every other frame position (as the end point already did).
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
hoop code, digit date) → JEF, 128 ASCII `0` characters → U01. Then the file extension (`.pec` →
PES, `.u00` … `.u99` → U01). Then the structure of Happy TAP, which has no magic: only 3-byte
records, `00 00 F3` last, and the two low bits of the third byte set in ≥ 95 % of the records
(as in every DST record). Finally a structural EXP
check (EXP has no magic): even length, not text, valid escapes with at least one command, ≥ 80 %
of stitch records within ±10 mm, extents within ±1 m. The EXP check is skipped when the name has
a known non-embroidery extension (images, SVG, `.kas`, documents), so such files are never
mistaken for EXP.

## Import options (IO-07)

`read_with_options` reads a file and then cleans it up (module `import`):

| Option | Effect |
|---|---|
| `lenient` | The reader recovers instead of failing: truncated stitch data, a stitch section without end marker, a cut-off last VP3 colour block (packets whose length runs past the end of the file are read from their expected position), a JEF stitch offset that does not fit (derived from the colour count), an absurd JEF colour count (as many as fit before the stitch data), a PES whose PEC offset points outside the file (the PEC block is found by its `LA:` label), more than 4 million commands (truncated). Everything skipped is listed in `ImportReport::warnings`; warnings are also collected for strict reads (e.g. "no end-of-design record"). |
| `thread_chart` | Every thread becomes the nearest thread (CIEDE2000) of the chart the caller resolved; `mapped_threads` and `max_delta_e` report it. An unknown chart keeps the colours with a warning. |
| `merge_same_color` | Colour changes between blocks of the **same colour** (after chart mapping) and stops are removed — VP3, PES and JEF write a pause as a change to the same thread, so the two cannot be told apart; leave it off for appliqué designs. A trim takes the removed change's place when no trim is there and the travel to the next stitch is ≥ `MERGE_TRIM_MIN_MM` (2 mm). |
| `min_stitch` | Stitches shorter than `min_stitch` mm (from the last kept needle drop) are removed. The first and last stitch of every run stay, so every jump still lands where it did and runs keep their end points (a short last stitch replaces the previous kept one; the shape moves by less than `min_stitch`). Jumps, trims and colour changes are never touched. |

Order: read → chart → merge → short stitches. **With default options the result is exactly
`read`** (tested on the samples, random designs and thousands of truncated / mutated files,
including identical error messages). Import of a 100k-stitch file with every option on takes
< 200 ms in release builds (tested; see the report numbers in the test).

## Needles (CO-14)

`write_with_needles` takes the needle of every colour block. **None of the formats Kasnak
writes stores needle numbers**, so all writers ignore it today:

| Format | Needles |
|---|---|
| U01 (read only) | yes — read: each needle becomes a colour block whose thread is named "Needle n"; not written yet |
| TAP | no — DST records |
| DST | no — a colour change is a plain stop/change record; the operator assigns needles on the machine |
| EXP | no — `80 01` colour change without a needle number |
| PES / PEC | no — palette indices only (single-needle home machines; multi-needle Brother machines assign needles themselves) |
| JEF | no — Janome palette indices only |
| VP3 | no — thread descriptions only |

## Robustness and limits

- Readers accept at most 64 MiB of input and produce at most 4 million commands; every read is
  bounds-checked (`common::Cursor`), coordinates are accumulated in `i64`, nested lengths are
  clamped to their parent, and every loop advances. Tests feed truncated files, ~20 000 mutated
  files and 3 000 random buffers to every reader, and the lenient path gets its own hostile
  input test (`tests/import_options.rs`).
- Writers: PEC stores at most 255 colors; VP3 at most 65 535; coordinates ±3 m.

## Samples

`tests/samples/machine/kasnak-sample.{dst,exp,jef,pes,vp3,tap}` are produced by the writer from a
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
- **SEW and U01 are verified only against files built from their public descriptions**
  (`tests/common`): no real SEW or U01 file was available. Their open points (SEW colour-change
  length, U01 byte order and end code) are listed on their pages; a real file in the corpus
  test settles them. TAP shares the verified DST record code.
- No writable format stores needle numbers, so `write_with_needles` has no effect yet (U01 is
  the first candidate once a real file confirms its layout).

## Format research (wave K3, OU-02)

Public descriptions were searched for every candidate (prose pages only: EduTech Wiki
"Embroidery format …" pages, the KDE "Liberty" file-format wiki, a 2006 HUS/VIP note by Jason
Weiler, PRONOM signatures, ArchiveTeam; no code of other projects was read). Outcome:

| Format | Public description | Decision |
|---|---|---|
| TAP (Happy) | complete (DST records without header) | read + write |
| SEW (Janome) | header, stitch offset and encoding (= JEF) described; previews and one table unknown | read only |
| U01 (Barudan) | header, record bits and function codes described, with internal conflicts (byte order, code table) | read only; needle numbers read |
| HUS / VIP (Viking) | header and commands described; the compression only as "ARJ-like" with a constant table, no bit-level description and no sample data | recognised, not read (needs real files to verify a decoder) |
| SHV (Viking) | partial (unknown summary bytes, colour changes by per-colour stitch counts) | recognised, not read |
| XXX (Singer) | stub (colour log layout and units unknown) | recognised by extension, not read |
| PCS / PCD / PCQ (Pfaff), KSM | none / one-line stub | recognised by extension, not read |
| DSB, DSZ, TBF, Z00, CSD, ART | capability notes only, or proprietary | recognised by extension, not read |

Formats that store **needle numbers** (CO-14): U01 (functions 9–17 = needle 1–9), and
according to vendor notes DSB, DSZ, XXX, KSM, TBF and ZSK — none of the latter is described
publicly. DST, EXP, PES, JEF, VP3 and TAP have no needle field.
