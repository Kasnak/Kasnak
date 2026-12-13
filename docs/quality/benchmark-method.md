# Benchmark method: stitch-stream measurement (`kasnak-measure`)

How Kasnak measures a machine stitch stream, and how it runs head-to-head benchmarks against
other programs. The definitions below are **frozen**: they were fixed before the first
head-to-head (Zigzag 0.1.21, `reference-metrics.md` §14) and every result in that section uses
them. Change a definition only together with a note here saying what changed and from which
benchmark on.

The tool is the crate `crates/kasnak-measure` (`measure`, `cuts`) and the commands
`kasnak measure` and `kasnak census`. It reads the stitch stream through `kasnak-formats`, so a
VP3, DST, PES, JEF or EXP file from any program is measured the same way. It is a judge, not a
digitizer: it never looks at how a program meant its stitches, only at what the machine will
sew.

## 1. Input

- **Stream**: the commands `Stitch`, `Jump`, `Trim`, `ColorChange`, `Stop` (and `End`) at
  absolute positions in mm, Y down, as `kasnak-formats` reads them. Formats quantise positions
  to 0.1 mm.
- **Design** (optional): the Kasnak design the stream was sewn from. It enables the
  shape-aware numbers (§2.9). For a machine file from another program, `kasnak measure FILE
  --design SOURCE.svg|.kas` loads the source in Kasnak and moves the stream so the centre of
  its needle-drop box matches the centre of Kasnak's own stitching of that design (the move is
  printed). Programs keep their own origin; this alignment is exact for symmetric shapes and
  good to about 0.1 mm otherwise.
- **Machine** (optional): its longest stitch and cut threshold.

Units everywhere: mm, mm², s.

## 2. Definitions

### 2.1 Needle drops, blocks, chains, stitches

- **Needle drop**: every `Stitch` command (locks and connector landings included).
- **Colour block**: commands between colour changes or stops.
- **Chain**: consecutive needle drops with no jump, cut, colour change or stop between them, and
  no plain stitch longer than 12 mm.
- **Stitch**: two consecutive needle drops of the same chain. A stitch shorter than 0.05 mm is
  **zero-length** (the same hole; a lock idiom) and is left out of every length statistic.

### 2.2 Cuts, jumps, stops

- **Cuts** (trims): cut commands; several with no move between them count once. Cuts with no
  needle drop after them in the same block are **cuts at the block end** (before a colour change,
  a stop or the end).
- **Jumps**: `Jump` commands (a long move split into pieces counts each piece).

### 2.3 Connectors (reference-metrics §1)

A **connector** is a move inside a colour block from the last needle drop of one chain to the
first needle drop of the next: there is a cut, a jump, or a plain stitch over 12 mm between them.
Its length is the straight distance between the two needle drops.

| Kind | Rule |
|---|---|
| **cut + move** | a cut command between the two drops |
| **locked move** | no cut; a tie-off before it and a tie-in after it (a long move the machine's jump trim or the operator cuts) |
| **uncut jump** | no cut and not locked on both sides: thread is left lying on the fabric |

### 2.4 Locks

Walk away from the connector into the chain (backwards for the **tie-off**, forwards for the
**tie-in**), taking up to 6 needle drops while each stitch is at most 2.5 mm. There is a lock
when two of these drops are in the same hole (within 0.15 mm). This finds back-and-forth,
run-back and triangle locks and the zero-length stitch before a cut; it ignores satin and fill
starts (their same-rail / row steps are 0.3 mm or more).

A **cut is locked** when the chain before it has a tie-off and, if the thread goes on in the same
block, the chain after it has a tie-in.

### 2.5 Stitch lengths

Distribution of stitch lengths (zero-length left out): p10, p50, p90, min, max.
**Short stitches**: 0.05 to below 0.4 mm. **Long stitches**: plain stitches over 12 mm (also
connectors). **Over the machine's maximum**: stitches and long stitches longer than the machine
profile's `max_stitch`.

### 2.6 Density peaks

Needle drops counted in 1 × 1 mm cells of a fixed grid (cell edges on whole millimetres):
the largest count (per mm²) and the area of cells with more than 2.5 and more than 4 drops.
For orientation: a full-density fill gives 1.2–1.5 per mm², a satin rail 2–3.

### 2.6a Thread layers (added 2026-12-12)

How many layers of thread lie on the cloth, on the same grid the density map shows (CV-23,
`kasnak_engine::density_of`): every stitch between two needle drops is a strip 0.4 mm wide; a
cell's value is the thread area deposited on it divided by the cell area, rounded (jumps are
not thread; locks and travel are). Cells are 1 × 1 mm on whole millimetres. With the D-33
density one fill reads about 2, a fill with its underlay about 3, and a 1 mm cell on the seam
of two fills about 4–5 (both edges, their row turns and edge runs fall into it).

Reported (`layers` in the JSON): the sewn area (cells with at least one layer), the area at
exactly 1, 2, … 7 layers and at 8 or more (mm²), and over the sewn cells the 95th and 99th
percentile (nearest rank) and the maximum. The text adds the share of the sewn area at 5 or
more and 6 or more layers. Machine files and designs are measured the same way (a design is
planned first).

Professional envelope (the three reference designs of `reference-metrics.md`, measured
2026-12-12):

| | A goat | B Halloween | C 18 × 20 cm |
|---|---|---|---|
| Sewn area (mm²) | 7 068 | 17 234 | 23 888 |
| 5 or more layers | 9.9 % | 1.9 % | 3.3 % |
| 6 or more | 2.8 % | 0.3 % | 0.9 % |
| 7 or more | 0.6 % | 0.05 % | 0.2 % |
| p95 / p99 / max | 5 / 6 / 8 | 4 / 5 / 8 | 4 / 5 / 9 |

### 2.7 Visible travel

1. A stitch is **patterned** when another stitch of the same chain lies parallel to it
   (|cos| ≥ 0.85) at 0.08–0.9 mm sideways and overlaps it by at least 30 % of the shorter one:
   fill rows and satin legs are patterned, running stitches are not (a retrace in the same holes
   is 0 mm sideways, so it does not count).
2. A **travel candidate** is a stitch that is not patterned and is at least 1.2 mm long (lock
   stitches are shorter).
3. It is **covered later** when at least half of its points (sampled every 0.2 mm) lie under
   thread sewn later in the stream (any chain or colour). Thread is a 0.4 mm wide strip (radius
   0.2 mm) on a 0.1 mm raster.
4. **Visible travel** (mm) is the summed length of uncovered candidates that are
   - *with a design*: more than 0.35 mm from every outline and run path of the design (so a
     detail run or an outline on its own path is not travel, a run across a shape or across bare
     cloth is);
   - *without a design*: inside a run of non-patterned stitches that has patterned stitching
     before **and** after it in the same chain (a run between two satin / fill parts).
     Detail runs at the start or end of a chain are not counted; a detail run between two fills
     of the same chain is (a known over-count; reference designs A and C have none).

### 2.8 Satin piles

A **satin leg** is a stitch of at least 0.5 mm whose neighbour in the chain turns back
(cos ≤ −0.8) with a length within a factor 2. A **satin pass** is a run of at least 4
consecutive legs whose median same-rail step (drop *i* to *i* + 2, or *i* + 4 for split satin) is
0.1–0.8 mm (zig-zag underlay is more open; a back-and-forth in the same holes, as in bean
stitch or locks, is not satin). Each pass covers the 0.1 mm cells within 0.2 mm of its legs; the
**depth** of a cell is the number of passes covering it. Reported: passes, maximum depth, area
covered 3 or more deep (mm²).

### 2.8a Satin spacing and fill rows (reference-metrics §2.1, §3)

- **Satin spacing by width**: inside each satin pass the turning points are the needle points
  on the rails (split-satin pieces are joined). Width = distance between consecutive turning
  points (needle to needle, so pull compensation is included, as in §2.1); spacing = distance
  between turning points two apart (same rail). Median spacing per width bin of §2.1
  (≤ 1, 1–2, 2–3, 3–4, 4–5, 5–6, 6–8, 8–10, > 10 mm). Curved parts are included (§2.1 used
  near-straight parts only).
- **Fill rows**: a row is a run of consecutive stitches (each ≥ 0.3 mm) turning less than about
  8° (cos ≥ 0.99). Two rows sewn one after the other (at most 3 stitches apart in the chain), in
  opposite directions, overlapping by 30 % and 0.08–1.0 mm apart are **adjacent tatami rows**;
  their distance (middle of the second row to the line of the first) is the adjacent row
  spacing. Reported: median adjacent spacing, median length of the rows' interior stitches,
  stitches in such rows.

### 2.9 Shape-aware numbers (design given)

The design's visible, non-guide objects become regions (envelopes not applied; lettering is
expanded to its glyphs, travel parts left out):
- closed paths with fill, satin, contour, appliqué, stipple, cross, open fill or motif fill:
  their subpaths, filled even-odd;
- satin centre lines (open paths, or closed with `centre_line`): the path with half the column
  width, ending flat at the path ends (method changed 2026-12-13: before, round joins next to an
  end reached past it and wide satins read high, e.g. +41 mm² filled and bare on a 12 mm S-curve);
- columns: rail A followed by rail B reversed (two closed rails: a ring);
- everything else (runs, manual points, imported stitches): the path itself (zero width).

Numbers:
- **Pieces**: connected groups of the regions (areas, and run paths as 0.3 mm wide lines) on the
  0.1 mm raster. A design of *n* pieces needs at least *n* − 1 cuts or visible connections.
- **Needle points outside**: needle drops more than 0.5 mm outside every region (pull
  compensation stays inside this tolerance), and the farthest one (mm, searched up to 10 mm).
  The union of all regions is used, so a drop of one object inside another counts as inside.
- **Filled area**: area of the fill / satin / contour regions (mm², 0.1 mm raster).
- **Bare cloth**: cells of the filled area at least 0.2 mm inside its edge that no thread
  covers (thread = 0.4 mm strip of every stitch; mm²).

### 2.10 Sewing time

The home-machine model of reference-metrics §1 (the same as `kasnak-engine`'s `TimeModel`
for single-needle machines): 650 stitches/min, 0.2 s + distance / 80 mm/s per jump command,
6 s per cut command, 45 s per colour change, 30 s per stop. The second value adds 6 s for every
locked move without a cut code (reference-metrics §1 reports both).

### 2.11 Cut reasons (`cuts`)

Each cut gets a best-effort reason, first match wins:
1. **colour change** (the block ends with a colour change or a stop) or **end**;
2. with a design: **forced by object** (the object at the last drop before the cut has
   connector "trim", or a trim pin within 2 mm); **between letters** (the drops before and
   after belong to different glyphs of the same lettering object; drops are attributed to the
   nearest region within 1 mm);
3. **gap** (the straight gap is at least the cut threshold: the design's, else the machine's,
   else 2.0 mm) or **short gap** (below it: it could have been travelled).

### 2.12 Lettering census (`kasnak census`)

Every letter and digit `A–Z a–z 0–9 Ç Ğ İ Ö Ş Ü ç ğ ı ö ş ü` that a built-in font covers is set
alone as a lettering object with the defaults of `kasnak text` (automatic glyph stitch, new
design, default machine), at each cap height (default 8 and 15 mm), and measured with its
design. **Extra cuts** = cuts before the end minus (pieces − 1): a dotted i or an Ö may cut
between its pieces. A letter is **clean** when it has no needle point outside (§2.9), no extra
cut, no visible travel, at most 0.5 mm² bare cloth, no short stitch and at most 0.5 mm² of satin
piled 3 deep. The census is deterministic (fixed object id, one thread per font and size, fixed
output order).

## 3. Head-to-head protocol

1. **Versions pinned**: the other program's version string and Kasnak's `git rev-parse --short
   HEAD`; release builds.
2. **Corpus**: original drawings only (no third-party artwork), stored outside the repository.
   About 30 % is **held out** from any later tuning of Kasnak and named in the results; numbers
   on held-out files are the honest ones once tuning starts.
3. **Geometry gate**: both outputs' needle-drop boxes must agree within 0.2 mm in width and
   height; otherwise the pair is discarded from the tables and listed with the difference.
4. **Configurations**: (1) out-of-the-box defaults of each command-line tool; (2) density-matched
   as far as each command line allows (spacing, pull compensation, underlay, minimum stitch,
   machine and hoop), stating what could not be matched.
5. **Formats**: VP3 (the owner's Pfaff) for every number; DST written too and read back as a
   cross-check.
6. **Judges side by side**: `kasnak measure` numbers and the other program's own
   statistics / check verdicts on **both** programs' outputs.
7. **Runtime and memory**: wall time and peak working set of each command-line run (Windows
   `GetProcessMemoryInfo`), one run per file on a shared machine (upper bounds); failures and
   crashes counted.
8. **Previews**: each program's own preview plus a neutral flat render of both by
   `kasnak preview --flat`, as blind A/B pairs (random left / right, key in a separate file).
9. **No tuning** of Kasnak during a benchmark; losses are stated plainly.

## 4. Validation against the reference designs (2026-12-12)

The three professional reference designs of `reference-metrics.md` (A goat, B Halloween motif,
C 18 × 20 cm design; VP3, read only) were measured with `kasnak measure` (Kasnak `b6b5cd2` plus
this crate) and compared with the published numbers.

| | A: §1 → measure | B: §1 → measure | C: §1 → measure |
|---|---|---|---|
| Needle drops | 15 603 → 15 604 (+0.01 %) | 40 365 → 40 330 (−0.09 %) | 49 702 → 49 719 (+0.03 %) |
| Colour changes / stops | 2 / 0 → 2 / 0 | 9 / 0 → 9 / 0 | 6 / 0 → 6 / 0 |
| Connectors in colour blocks | 18 → 18 | 47 → 47 | 15 → 15 |
| — cut + move (length, mm) | 8 (4.3–10.2) → 8 (4.3–10.2) | 20 (4.0–13.2) → 20 (4.0–13.2) | 7 (4.0–12.3) → 7 (4.0–12.3) |
| — locked, no cut code | 9 long moves + 1 plain long stitch → 10 | 25 + 2 → 27 | 7 + 1 → 8 |
| — uncut | 0 → 0 | 0 → 0 | 0 → 0 |
| Locked on both sides | all → 18 of 18 | all → 47 of 47 | all → 15 of 15 |
| Sewing time (min): cut codes only / locked moves as cuts | 26.4 / 27.3 → 26.4 / 27.4 | 71.5 / 74.0 → 71.3 / 74.0 | 81.8 / 82.5 → 81.8 / 82.6 |
| Fill: adjacent row spacing (§3, mm) | 0.205 → 0.190 | 0.54 → 0.50 | 0.217 → 0.206 |
| Fill: stitch length (§3, mm) | 3.99 → 4.03 | 3.78 → 3.80 | 4.00 → 4.03 |

Satin same-rail spacing of A by width (§2.1 → measure, mm): ≤ 1: 0.45 → 0.41; 1–2: 0.44 → 0.45;
2–3: 0.40 → 0.41; 3–4: 0.37 → 0.40; 4–5: 0.36 → 0.36; 5–6: 0.33 → 0.32; 6–8: 0.32 → 0.32;
8–10: 0.31 → 0.32; > 10: 0.31 → 0.32.

Differences over 2 %, explained:
- **Locked connectors** are one or two more per design: the plain long stitches (12–15 mm,
  locked, no cut code), a separate row in §1, count as locked connectors here. The second sewing
  time of A and C is 0.1 min higher for the same reason (§1 added a cut only for the long moves).
- **Fill row spacing** is 5–8 % below §3: this estimator takes the distance of every pair of
  consecutive opposite rows, turning and narrow fills included, where §3 fitted rows per region.
  Every value lies inside the interquartile range of §3 (A 0.17–0.23, B 0.44–0.62, C 0.17–0.23).
- **Satin spacing** ≤ 1 mm (37 stitches here against 3 in §2.1) and 3–4 mm (+8 %): curved
  column parts are included here (outer-rail steps are longer); §2.1 used near-straight parts.
- **Visible travel without a design** reads 0 mm for A but 3.2 m for B and 3.1 m for C: their
  detail runs (44 % and 11 % of the stitches, §1) lie between fills in the same chain, which the
  stream-only rule cannot tell from travel (§5). Use a design, or read the stream-only value only
  for designs without detail runs.

Everything else is within 2 % (B's time: −0.2 min, −0.3 %, from 35 fewer needle drops and the
reader's handling of B's moves).

Unit tests (`crates/kasnak-measure/src/tests.rs`) check hand-built streams with known answers:
a satin column (and the same column three deep), a tatami fill with and without a gap and with
points outside its square, a cut with and without locks, uncut and locked jumps and a 15 mm
plain stitch, tiny and zero-length stitches, the time model, travel between two satins (visible,
then sewn over), cut reasons, an empty stream, and the layer histogram (§2.6a: areas per layer
count, nearest-rank percentiles, cell size).

## 5. Known limits

- Without a design, visible travel cannot tell a detail run between two fills from travel
  (§2.7), and it misses travel at the start or end of a chain (after a cut, before a cut): read
  it as a lower bound and look at the flat render. With a design, a running stitch within
  0.35 mm of any outline is taken as that shape's own.
- The shape-aware numbers use **Kasnak's reading** of the source drawing as regions. Where
  Kasnak's import differs from the drawing (it clamps SVG strokes to 7 mm satin), another
  program that sews the drawing as drawn shows needle points "outside" (Zigzag's 8 mm stroke:
  777). Check the geometry gate before reading these numbers.
- Needle points outside are checked against the union of all shapes, not each stitch's own
  object (the stream does not say which object a stitch belongs to).
- Envelopes (warped shapes) and embedded fonts are not expanded into regions.
- Patterned / satin classification is geometric: a narrow tatami with one stitch per row counts
  as satin (it sews like one).
- Rasters use 0.1 mm cells; designs over about 400 × 400 mm use coarser cells (at most
  16 million cells).
