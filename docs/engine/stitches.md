# kasnak-stitch — stitch generators

Owner: **stitch team**. Frozen API (see `docs/contracts.md`):

```rust
pub struct GenContext<'a> { pub fabric: &'a FabricProfile, pub machine: &'a MachineProfile }
pub fn generate(object: &Object, ctx: &GenContext) -> Result<ObjectStitches>;
// Wave K2 (D-48), additive:
pub fn generate_with(object: &Object, ctx: &GenContext, defaults_version: u32) -> Result<ObjectStitches>;
// Wave K5 (D-60), additive: design motifs for motif kinds and textures
pub fn generate_full(object: &Object, ctx: &GenContext, defaults_version: u32, extras: &GenExtras) -> Result<ObjectStitches>;
```

See "Motifs and patterned fills" at the end for the rest of the wave-K5 API.

`generate(o, ctx)` is `generate_with(o, ctx, 1)`. The engine passes the design's
`settings.defaults_version`: **1** (and 0) = exactly the generation of designs made before
D-48; **≥ 2** = the defaults tuned to the professional reference (see "Defaults v2" below);
**≥ 7** (D-103) = tatami fills without hidden lines or seams (*Hidden travel under rows* and
*Cells meet without seams* below). Designs saved at an older version sew byte-identically.

## Output contract

- Design coordinates (mm, Y down); `object.transform` is applied first.
- Commands: `Stitch`, `Jump`, `Trim`, and `Stop` (applique only). No lock stitches, no colour
  changes. The first command is a `Stitch` at the entry point, the last a `Stitch` at the
  exit point.
- Inside an object, separate pieces are connected by a direct stitch when the gap is
  ≤ 1 mm (or when a straight connection stays inside the shape and will be covered), else by
  `Jump` to the new point followed by a `Stitch` there; a `Trim` precedes the jump when the
  gap is ≥ `machine.trim_threshold`. The planner adds locks around trims and stops.
- Stitch lengths: everything longer than `machine.max_stitch` is split into equal parts;
  stitches shorter than `machine.min_stitch` are merged (corners, block ends and the first
  stitch after a jump are kept). Manual stitches are only de-duplicated; imported stitches
  are only split.
- `object.entry` / `object.exit` (design coordinates) are honoured where the stitch type
  allows (details per generator below).

### Errors

| Situation | Result |
|---|---|
| `Shape::Text` | `Error::Unsupported` (the engine expands text first) |
| empty path / no points / imported stitches without a needle drop | `Error::Invalid` |
| non-finite transform, coordinate beyond 10⁶ mm, shape larger than 10 m | `Error::Invalid` |
| closed outlines crossing themselves more than 120 000 times, or more than 5 000 separate pieces after resolving them | `Error::Invalid` ("shape is too complex", returned in milliseconds) |
| more than 3 million needle points needed | `Error::Invalid` |
| NaN / negative / absurd **parameters** | clamped to sane ranges or defaults — never an error |
| any other valid closed shape (incl. self-intersecting, tiny, thin) | always produces stitches |

## Pipeline

1. **Prepare** (`shape.rs`): transform, flatten Beziers (0.02 mm), drop non-finite and
   duplicate points. An open subpath whose ends are within **0.05 mm** is treated as closed
   (lettering loops that deliberately overlap their start stay open). A "closed" subpath
   with no area (collinear) is sewn as an open line. Closed subpaths become polygons with
   the **even-odd** rule (holes, self-intersections resolved). **Self-intersecting
   scribbles:** the crossings are counted first (stops at the limit); above 60 000 the
   **non-zero** rule is used directly (fewer, larger pieces); pieces smaller than 0.1 mm²
   are dropped (the largest piece is always kept); more than 5 000 pieces → retried with
   non-zero, then rejected.
2. **Resolve parameters:** object params → fabric (`spacing × spacing_factor` for satin,
   fill, contour and applique cover; `+ pull_comp_add` to every pull compensation) →
   machine limits (`stitch_length ∈ [max(min_stitch, 0.3), max_stitch]`).
3. **Plan:** underlay layers first, each ending near where the next layer / the top stitches
   start, then the top stitches (intermediate representation: paths of needle points linked
   by stitch or jump, plus stops). Underlay → underlay → top connections run hidden: a
   straight stitch when it stays inside the shape, else a walk along the outline, else a
   jump — never a straight line across a notch. **Defaults v7** (`fill::CROSS_ROWS_VERSION`):
   under straight top rows (tatami fill, satin's tatami fallback, fixed-angle satin without
   angle lines) hidden travel crosses the rows — see *Hidden travel under rows* below.
4. **Commands + post-processing** (`post.rs`).

### Density convention (PLAN D-33)

| Parameter | Meaning | Default 0.40 gives |
|---|---|---|
| `FillParams::spacing` | distance between rows sewn in the **same** direction | adjacent rows 0.20 mm apart |
| `SatinParams::spacing`, `AppliqueParams::cover_spacing` | distance between needle points on the **same** rail | consecutive stitches advance 0.20 mm |
| `ContourParams::spacing` | same convention as fill | adjacent rings 0.20 mm apart |
| `UnderlayLayer::spacing` | **adjacent** rows / consecutive zig-zag stitches (unchanged) | — |

Contour rings follow the fill convention so a contour and a tatami fill of the same
`spacing` lay the same thread per area. Measured on a 50 × 50 mm square (top stitches
only, before → after D-33): fill 2.57 → 5.06 mm thread/mm², satin 2.52 → 5.04, fixed-angle
satin 2.53 → 5.07, contour 2.50 → 5.00 (≈ 2×); with automatic underlay fill 3.01 → 5.50,
satin 3.11 → 5.63.

## Shape × stitch type matrix

| | `Path` closed | `Path` open | `Column` | `Points` | `Stitches` |
|---|---|---|---|---|---|
| Run | around (back to start) | along | around the column outline | along | along each jump-separated chunk |
| Satin | auto columns (`centre_line`: border loop of `width`) | centre line, `width` | rails + rungs | centre line | centre line |
| Fill / Contour / Applique | area | run fallback (2.5 mm) | column outline as area | run fallback | run fallback |
| Manual | vertices (loop) | vertices | rail vertices | the points | positions (jumps kept) |
| Imported | as Manual | as Manual | as Manual | as Manual | as-is |

Mixed paths (closed + open subpaths) sew the area part first, then runs along the open
subpaths.

## Running / bean stitch (`run.rs`)

- Resample every `length` mm (default 2.5) keeping corners > 30° as exact points; each span
  between corners is divided into equal stitches (`round(len / length)` parts).
- `repeats`: 1 = run, 3 = bean (forward, back, forward per segment), any odd count;
  0 → 1, even counts round up, capped at 9.
- Subpaths in drawing order; closed loops start at the vertex nearest the current
  position; open lines keep their direction (reversed only when that removes a jump).
- Entry: closed → start at the nearest point; open → reversed if the entry is nearer to the
  end. Exit (without entry): open → reversed if the exit is nearer to the start.

## Satin (`satin.rs`)

Every source becomes a **column**: a dense list of corresponding pairs `(a[i], b[i])`.

- **`Shape::Column`**: rails in any direction (reversed rails are detected), optional rungs
  projected onto the rails split the column into sections mapped by normalised arc length
  (rungs that break monotonicity are ignored). Closed rails form a closed column.
- **Open path** ("satin line", lettering strokes): the path is the centre line, the column
  is exactly `width` wide (plus pull compensation). Stitches are perpendicular to the centre
  line; ends are perpendicular (no caps). At corners sharper than 30° the stitches fan
  around the inner mitre point (corner zone `half_width · tan(θ/2)`); inner-rail points that
  would move backwards on curves tighter than half the width are clamped.
- **Closed path with `centre_line = true`** ("satin line" border loop): the closed path is
  the centre line of a closed column of `width` (same corner/curve handling, pull comp and
  underlay as open lines). The loop has an even number of stitches spaced evenly all
  round, so it ends exactly where it starts (no overlap, no gap). The loop starts at the
  path's **first node** (kasnak-text relies on this to hide travel; a pinned entry or the
  previous column's exit moves it to the nearest point).
- **Closed path** (default `centre_line = false`) — auto columns, per polygon, first match
  wins:
  1. **one hole** → ring column: outer ring vs hole, rungs from hole points to their nearest
     outer point (frames, letters like "O" drawn as filled outlines);
  2. **no hole, stroke-like** → skeleton column: longest skeleton path (spine) must be
     longer than the max radius and the remaining branches < 25 % of it; the spine is
     extended along its end tangents to the outline, the outline is split there into two
     rails, and rungs are ray-cast perpendicular to the spine (objects with more than 64
     pieces skip this step);
  3. **scan satin**: stitches perpendicular to the principal axis (then parallel to it),
     grouped into monotone cells (one column each).

  Every candidate must cover 85–115 % of the polygon area with < 5 % of its stitch
  midpoints outside, and must **not stitch along the shape**: a stitch longer than 2 × the
  shape's extent across it (the smallest of three probes at ¼, ½, ¾ of the stitch) runs
  along an arm; more than 3 % such stitches reject the candidate. Branched shapes where
  every candidate fails (letters E, A, T, Y drawn as filled outlines) are sewn as a
  **tatami fill** at 45° with the satin's spacing and pull compensation and fill underlay
  — never with lengthwise satin stitches.
- **Stitch placement:** samples every `spacing / 2` (D-33) along the column's *progress*,
  which is the centre-line length but at least 0.75 × the faster rail's advance across the
  stitch direction (keeps the outside of fans and tight turns dense; flat column ends
  opening up do not count). Needle points alternate A, B, A, …, so points on the same rail
  are `spacing` apart. Flat column ends resolve to the widest pair, so no zero-width
  stitches pile up at the ends.
- **Pull compensation** per side: `pull_comp + fabric.pull_comp_add + pull_comp_percent ×
  width / 2` (i.e. `pull_comp_percent` widens the column by that fraction in total), applied
  along each stitch's own direction; negative values pull each side in by at most 45 % of
  its width.
- **Short stitches** (`short_stitches`): where the same-side spacing on one rail is below
  0.6 × the other rail's, every other point on the crowded side stops at 60 % of the stitch;
  below 0.3 (fans around sharp inner corners) the remaining ones alternate 100 % / 80 %.
- **Split satin:** stitches longer than `min(split_width, machine.max_stitch)` are divided
  into `n = ceil(len / split)` parts; even stitches split at `k/n`, odd ones at
  `(k − ½)/n`, so the splits are staggered.
- **Order:** several columns are sewn greedily (nearest start, with a one-step lookahead to
  the remaining columns), each in the best direction and starting on the side nearest the
  current position; with a pinned exit the column nearest the exit is sewn last.
- Lettering (kasnak-text): strokes arrive as open paths with `width`; no width overrides,
  no extra end caps; tight curves get short stitches (tested with S curves and overlapping
  loops at widths 1–6 mm).

### Fixed stitch angle (`SatinParams::angle_deg`)

`None` (default, also NaN / ±∞) = automatic as above. `Some(a)` = every top stitch line
runs at `a` degrees (same convention as fill angles: 0° horizontal, positive clockwise on
screen). The zig-zag between consecutive lines adds the usual slant of
`atan((spacing / 2) / stitch length)`.

- **Closed shapes** (`centre_line` off) → **fixed-angle scan satin**: the area is cut into
  rows `spacing / 2` apart along `a`; each monotone cell is one satin column whose stitches
  run from boundary to boundary; cells are routed like a tatami fill (travel hidden under
  unsewn rows, otherwise a jump). Holes and concavities just make more cells. There is no
  skew limit here — stitches follow `a` even where the shape is long and thin along `a`
  (split satin keeps them short).
- **Centre lines, closed border loops, `Shape::Column` rails** keep their column, re-sampled
  for the angle (`fixed_angle_column`):
  1. through every centre point a line along `a` is cast and clipped by the column outline
     (rails, and the end caps of open columns);
  2. **skew limit:** a stitch never comes closer than **20°** to the column direction
     (never more than 70° off perpendicular). Where the column runs within 20° of `a` the
     line is clamped to 20° on the side it leans to (so it deviates at most 20° from `a`);
     where the column turns *through* `a` the lean flips (3° hysteresis);
  3. a line much longer than it would be in a straight column of that width (it runs into a
     bend) is dropped; so is any line whose ends would go backwards along a rail — lines
     never cross;
  4. gaps between the kept lines are filled with pairs interpolated along the outline or,
     where those would leave the column, fan around one point or break the skew limit
     (tight curves turning through `a`, the lean flipping, sharp corners), with the
     column's own (perpendicular) pairs; the gap is widened step by step until that fits
     (bounded work). Open column ends get extra lines through the end caps so the corner
     triangle behind the first / beyond the last line is covered (fixed-angle cut ends).
  On curves much tighter than the stitch length at 20° (e.g. an S of radius 4 mm and
  width 3 mm) the column's own pairs take over more of the column; gentle curves keep `a`
  almost everywhere.
- **Short stitches** are not needed for a fixed angle (fans are widened away); only where a
  fan remains (sharp corners) every other stitch on the crowded side stops at 60 %.
- **Underlay:** centre / edge runs unchanged; zig-zag and double zig-zag layers use the same
  angle (on closed shapes: sparse fixed scans at `a` inside the inset outline).
- Pull compensation, split satin and `spacing` work as for automatic satin.

## Tatami fill (`fill.rs`)

1. Rotate the polygons by `−angle_deg` (rows horizontal; 0° = horizontal rows, positive =
   clockwise on screen).
2. Rows every `spacing / 2` (D-33; × fabric factor) at `y = (k + ½) · row spacing` on a
   global grid; spans shorter than `min_segment` are dropped.
3. **Cells** (boustrophedon decomposition): consecutive rows whose spans overlap one-to-one
   form a cell; splits and merges start new cells.
4. **Needle points:** global grid `x = m · length + (k mod stagger) · length / stagger`,
   plus the exact row ends extended by the pull compensation (never past the middle of the
   gap to a neighbouring span; negative compensation shortens rows by ≤ 25 % per side).
   Grid points closer than `max(min_stitch, length / 4)` to a row end are skipped. A
   row-to-row connection that would cut outside a concave outline (wide underlay rows) is
   replaced by a walk along the inset outline.
5. **Routing:** up to 24 cells: beam search over the whole cell order (width 32, 8
   candidates per state) — e.g. the arms of a star are chained so travel always runs under
   unsewn rows; more cells: greedy over (cell, entry corner) candidates (8 nearest, fewer
   for > 300 cells), each scored by the cheapest travel route plus 0.7 × a lookahead to the
   next cells. Travel routes: a straight line inside the shape; either way along the
   outline inset by `travel_inset` (same ring); between rings (outline ↔ hole) the ring
   walk plus one straight bridge inside the shape; where the inset splits the shape, a walk
   along the outline itself. Score = length + 4 × length lying on already-sewn cells
   (visible); a jump costs 60 + 3 × its length. Travel stitches are 3 mm long. **Quality
   rule (PLAN §6.4):** a route visible on top for more than 1 mm, or no route at all,
   becomes a jump (trim if ≥ trim threshold). Underlay fills are sewn before the top, so
   their travel is never penalised and they need no extra trims; from defaults v7 it crosses
   the top rows (*Hidden travel under rows*). **Defaults v7:** a top fill also scores seams
   (*Cells meet without seams*).
6. **Entry:** the fill starts exactly at the pinned entry (clamped into the shape) and
   travels to the first cell (hidden under the fill). **Exit:** the cell nearest the exit is
   sewn last in the orientation ending nearest it, then a short travel to the exit if it is
   still > 1 mm away (this last travel is on top).
7. No rows at all (shape thinner than the row spacing): a run around the outline.

## Contour / spiral fill (`contour.rs`)

- Rings `spacing / 2` apart (D-33). Ring 0 lies on the outline pushed out by the fabric pull
  comp; each further level insets every region of the previous level on its own (regions
  never interact, so shapes with hundreds of holes stay near-linear). A region without
  holes is inset by moving its vertices when the result is still a valid ring (no edge
  turned round, no self-intersection) — about 4× cheaper than the boolean offset, which is
  used otherwise (round joins). Rings are thinned (0.002 mm) between levels. When a region
  vanishes, a ring half a spacing in is added if it fits, so the band where rings meet is
  never wider than one ring spacing (largest gap 0.20–0.21 mm on the QA ring).
- **Work budget:** 60 000 offset vertices summed over all levels (vertex insets count a
  quarter); beyond that (e.g. self-intersecting scribbles merged into pieces with hundreds
  of holes) the shape is filled with tatami instead, reusing the resolved polygons (same
  spacing and stitch length; best effort, documented).
- **Spiral** (`spiral = true` and every level is one polygon without holes): ring 0 is sewn
  completely, then each turn blends ring `k` into ring `k+1`
  (`lerp(ring_k(t), match_k+1(t), t)`, matched by forward-only nearest-point search so it
  never jumps across narrow parts), the innermost ring is sewn completely; resampled every
  `stitch_length` keeping corners.
- **Concentric** otherwise: rings sewn as loops in depth-first order of their lineage (parent
  = nearest ring of the previous level), linked by short stitches when they stay inside,
  else jumps. Inner slivers shorter than `max(3 · ring spacing, 1.5 mm)` are skipped.
- `inward = false` reverses the whole sequence (centre outwards). Entry pins the start for
  inward, exit pins the end for outward contours.

## Applique (`applique.rs`)

Placement run (2.5 mm) around every ring → `Stop` → tack-down zig-zag of width
`tack_down_width` from the outline inwards (one stitch per 1.0 mm) → `Stop` (if `stops`) →
cover satin of width `cover_width` centred on the outline (`cover_spacing × fabric factor`
between needle points on the same rail, D-33; fabric pull comp, short stitches, split at
7 mm). Rings are visited nearest-first from the entry; each stage loops back to its start.
Automatic underlay: none (the tack-down holds the fabric); manual layers are sewn on the
cover column right before the cover satin.

## Underlay (`underlay.rs`)

`Underlay::Auto` (PLAN.md §6.6, adjusted by `fabric.underlay`):

| Object | Light | Standard | Strong |
|---|---|---|---|
| satin, median width < 1.5 | – | centre run (2.0) | centre run |
| satin 1.5–4.0 | centre run | edge run, inset 0.35 | edge run + zig-zag |
| satin > 4.0 | edge run (0.4) | edge run + zig-zag (2.0, inset 0.4) | edge run + double zig-zag |
| fill | tatami 3.5 | tatami +90°, spacing 2.5, length 3.0, inset 0.5 | edge run (0.5) + tatami 2.0 |
| contour | – | edge run, inset 0.5 | edge run + tatami 2.5 |
| run, manual, imported, applique | – | – | – |

Fills / contours smaller than 4 mm² or thinner than 1.5 mm (2·area/perimeter) get no
automatic underlay. The table is defaults v1; v2 (D-48) changes the satin zig-zags and the
fill underlay, see "Defaults v2" below. `Underlay::Manual { layers }` uses up to 8 layers in order (parameters
clamped: spacing 0.3–20, inset −2–20); on run objects manual layers are ignored. Underlay
spacing is the **adjacent** row / stitch distance (not affected by D-33).

Layer kinds on **columns**: centre run (ends at the far end), edge run (A forward, B back),
zig-zag (`spacing` per stitch, far end), double zig-zag (there and back, interleaved),
tatami (= zig-zag); with a fixed satin angle the zig-zags use that angle. The top satin
then starts where the underlay ended (direction chosen accordingly). On **areas**: centre /
edge run → run around the inset outline; zig-zag / tatami → tatami at
`top angle + angle_offset_deg`; double zig-zag → two tatami layers crossed at 90°. Area
layers are inset with bevel joins (exact, also in concave corners), generated
last-to-first so each ends near the start of the next and the last ends near the top
stitches' start; the hidden connections between them follow the outline where a straight
stitch would leave the shape (no needle drop outside an L or a comb).

### Hidden travel under rows (defaults v7)

Travel hidden under rows sewn later is tacked down only where those rows cross it. Run along
them, it lies between two rows and can peek out there, most of all on light thread (the case
that found it: a 33 mm run at 11° to the rows under a one-colour skin fill, the underlay's own
travel to its exit). From defaults v7 every hidden route under **straight** top rows — the
underlay's own travel between cells and to its exit, the joins underlay → underlay → top, and
the hidden passes of a fixed-angle satin — is checked leg by leg (`fill::cross_rows`): a leg
longer than 4 mm (`MAX_PARALLEL_LEG`) within 30° (`MIN_CROSS_DEG`) of the rows becomes a row
of teeth that cross them at 45° or more (`TOOTH_CROSS_DEG`), each leg at most one travel stitch
long. Each tooth goes to the side of the leg where it stays inside the shape (holes included);
a tooth that fits on neither side stays straight. Legs that already cross the rows and short
legs are unchanged. Curved rows (angle lines, guide curves), radial, contour, stipple,
cross-stitch, open, ripple and tartan tops keep the plain shortest route.

### Cells meet without seams (defaults v7)

Rows split by a hole or a notch form cells (step 3 above); two cells share a split line where
the last row of one lies next to the first row of the other, at the normal row spacing (there is
no gap). Each row sewn after its neighbour lies half on it, so normally only half of every row
shows. A cell sewn *towards* a split line whose other side is already sewn ends with a row that
nothing covers: it shows whole, as a light line along the rows across the fill (realistic
previews, and on fabric). From defaults v7 (`fill::SEAM_VERSION`) the top-fill router
(`route_cells`, beam search and greedy alike) adds `SEAM_WEIGHT` = 10 mm of cost per mm of split
line along which a cell would end beside finished rows, and tries such a cell the other way
round as well, so the cell sewn later starts at the split line and sews away from it. A seam
longer than 6 mm costs more than a trim; shorter ones, and seams that only a trim or visible
travel could avoid, stay. Row positions, row ends, pull compensation, outlines and holes are
unchanged; only the cell order and direction differ. Underlay, satin and radial routing are
unchanged.

**Measured** (92 designs at v7 against v6: the 69 QA designs, the 16 benchmark SVGs, 3
synthetic fills, 4 portraits): seams 65 → 20 and 1,250 → 311 mm in all; 29 hidden legs turned
into teeth in 12 designs; stitches 413,454 → 413,657 (+0.05 %); cuts 371 → 385 (portraits
+1 to +4 each, a rectangular frame and a rectangle with a hole +2 each, the comb and 9-hole QA
fills −1 each); no visible travel; the portraits keep at most 6 thread layers (`kasnak measure`).
The light lines on the portrait faces and shirts are gone.

**Not covered (weak spots):** travel inside a top fill that runs along its own later rows
(10 legs over 4 mm in `fill_comb` and the badge) keeps its route, since teeth there could show
on rows already sewn; jumps inside an object that the planner (`kasnak-plan`) turns into
hidden travel do not know the rows' direction either; seams under 6 mm that only a trim could
avoid, and seams of a cell sandwiched between two finished cells, stay.

## Wave K2 stitch-quality effects (D-45)

**Old designs sew exactly as before.** Every new field missing in an older file loads with its
old behaviour (`auto_spacing: false`, `push_comp: Some(0.0)`, `corner: Fan`, `layers: 1`,
`random_offset: 0`, no rough edge, no gradient, no angle lines); with those values the
generators take the legacy code paths, bit for bit. `tests.rs` proves it with fingerprints
recorded before the wave: 160 synthetic objects (every shape × satin / fill / contour
variants, columns, lettering strokes, border loops, manual underlay, pins, every built-in
fabric, a scribble, a transform; plus run / bean / appliqué / manual) and every object of the
69 QA designs in `tests/qa/designs` (`legacy_*_unchanged`). The exact hash is checked on the
recording platform (Windows x86_64); everywhere else positions rounded to 0.1 µm.
New objects get `SatinParams::default()` (automatic spacing and push compensation).

Random effects use a seed derived from the object id (`common::seed_of`, splitmix64), so the
same object always sews the same way; copies get new ids and new variations.

### Satin

- **Automatic spacing (EF-09, `auto_spacing`).** Per stitch, the spacing is
  `spacing × f(stitch length)`, `f` from the table `AUTO_SPACING` (below) — the reference
  curve: narrow columns more open, wide ones denser. The stitch length is needle to needle
  (rail width plus both pull compensations), as in the reference measurement. The sampler
  integrates `1 / local spacing` along the column progress, so tapered columns open up
  gradually; closed columns keep an even count. Fixed-angle closed shapes scan their rows
  twice as fine and sample them the same way.
- **Pull compensation per side (EF-07, `pull_comp_sides: Some([a, b])`)** replaces
  `pull_comp` (fabric `pull_comp_add` and `pull_comp_percent` still apply). Side **A** of a
  centre line / border loop is the right-hand side of the drawing direction (on screen), of
  `Shape::Column` rail A, of fixed-angle closed shapes the left end of the rows looking along
  the angle, of automatic columns the first rail found (ring: outer edge). The side is tracked
  through reversal and side swaps while sequencing.
- **Push compensation (EF-08, `push_comp`).** Open columns are shortened at their free ends
  (centre-line ends, `Shape::Column` ends, stroke-like skeleton columns — not the joins of
  scan cells or corner legs) by `push_comp` mm, or automatically by `AUTO_PUSH(median width)
  × (1 + fabric pull_comp_add)` when `None`; never more than 20 % of the column length per end.
  The trimmed column carries its underlay too. Closed loops have no ends.
- **Corner styles (EF-14, `corner`)** on centre lines and border loops, for corners turning
  30°–120° (mitre) or 30°–90° (cap / overlap) whose corner zone fits the neighbouring
  segments; other corners keep the fan:
  - `Fan` — legacy.
  - `Mitre` — one column; at the corner the stitches stay perpendicular to their leg and end
    on the mitre line from the inner to the outer corner point (sharp outer corner).
  - `Overlap` — one column per leg; the leg before the corner runs on to the outer corner
    point with a square end, the leg after it starts level with that point (both cover it).
  - `Cap` — like overlap, but at right angles (90° ± 1°) the leg before the corner stops
    where the other leg begins (butt joint, no double layer). Square ends cannot butt without
    a gap at other angles, so those overlap.
  The leg after a corner is sewn second and covers the join, so legs are joined by a direct
  stitch (≤ 1.6 × width), never a jump or trim. Turns sharper than 90° would make square
  ends stick out of the line, hence the limits (constants `CORNER_STYLE_MAX_DEG`, 90°).
- **Raised satin (OS-10, `layers`, 1–5):** `layers − 1` padding passes between underlay and
  top, each a satin pass at `RAISED_SPACING` × the spacing, without pull compensation, inset
  `RAISED_INSET` mm per side for every pass still to come (at most 30 % of the width per
  side), alternating direction. Fixed-angle closed shapes get inset fixed scans.
- **Rows along the column (OS-12, `along`):** instead of stitches across, rows follow the
  rails at fractions of the width, adjacent rows `spacing / 2` apart (D-33), sewn back and
  forth (closed columns: concentric loops), stitches of `ALONG_LENGTH` (3 mm) staggered by a
  third per row, corners kept. Ignores `angle_deg`, auto spacing, pull compensation and short
  stitches; a gradient runs across the rows (side A → B).
- **Long stitches (EF-13, `keep_long`):** satin is only split at `split_width` (not at the
  machine maximum) and post-processing does not split the object's stitches; the machine or
  the file writer splits them. Validation will report these stitches as long.
- **Rough edges (DE-01, `rough_edge`)** move edge needle points inward by
  `amount × ((1 − randomness) · saw + randomness · noise)`, saw = a 4-point saw tooth
  (`ROUGH_TEETH`), noise seeded per object / side / point; at most 40 % of the stitch per side.
  Short stitches keep their own depth.
- **Gradient density (FS-17, `density_profile`):** spacing × the profile factor (stops
  interpolated, factors clamped to 0.5–20). For columns the position is measured along the
  column **as drawn** (projected on its centre line), so sewing it backwards or re-sampling it
  for a fixed angle keeps the gradient in place; each automatic column has its own 0…1. For
  fixed-angle closed shapes it runs across the rows (first row = 0).

### Fill

- **Random offset (FS-02, `random_offset` 0–1):** each row's needle grid is shifted by
  `random_offset × (u − ½) × stitch length`, `u` seeded per row index, on top of the stagger
  pattern. 1 = row offsets fully random within a stitch length (rows themselves stay regular).
- **Rough edges (DE-01):** row ends are shortened like satin edges (side A = the row ends on
  the left looking along the row direction, B = right), indexed by the global row number; at
  most 40 % of the row per side.
- **Gradient density (FS-17):** rows are placed at non-uniform positions (adjacent spacing ×
  factor, integrated from the first row to the last; `scan_rows_at`); the travel coverage
  lookup handles non-uniform rows. Routing, pull compensation and underlay are unchanged.

### Angle lines (IN-09, `Object::angle_lines`)

Lines are given in shape coordinates (before `transform`) and only steer **closed** satin
shapes (auto columns, not centre lines or rails) and **fills**:

- **One line** = a fixed angle (fills: row direction; satin: fixed-angle scan satin), the
  same as setting `angle_deg` (bit-identical, tested).
- **Two or more lines** = a blended direction field. Each line's direction is oriented to
  agree with their length-weighted mean (so the field turns the short way and never flips),
  then blended by inverse distance squared (`blended_dir`). A parameterisation `(u, v)` of
  the shape straightens the field (`common::Warp`): on a grid of at most 40 × 40 cells
  (two P1 triangles each) covering the shape, `u` and `v` are the least-squares fit of
  `∇u = d`, `∇v = d⊥` (triangles within ~2 cells of a line weigh 21× so each line's direction
  holds where it is drawn), solved by Jacobi-preconditioned conjugate gradients started from a
  12 × 12 coarse solve. The shape is mapped to `(u, v)` (outline densified to half a cell,
  then simplified within 0.02 mm), the ordinary **tatami** (rows along `u`) or **fixed scan
  satin** is generated there, and the plan is mapped back: a straight segment in `(u, v)`
  becomes a curve, so needle points are added where the straight stitch would stray more than
  0.1 mm (fill) / 0.25 mm (satin) from it. Result: curved tatami rows and turning satin that
  stay inside concave shapes, with routing, underlay order, rough edges, random offset and
  gradient all working as usual.
- Rows of a turning field spread apart on one side (a fan); the row spacing in `(u, v)` is
  scaled so that 80 % of the shape is at least as dense as wanted (`row_scale`, 0.75–1.25).
  The rest sews up to ~25 % more open; more lines reduce the fan.
- **Fallback:** a field whose map folds (more than 1 % of the grid triangles collapse) or
  whose mapped outline crosses itself (typically when the direction turns sharply across a
  narrow concave notch, e.g. between two star arms) is rejected; the object then uses the
  lines' mean direction (straight rows). Underlay uses the mean direction.

## Defaults v2 (D-48, `generate_with(…, 2)`)

Measured from the professional reference (`docs/quality/reference-metrics.md`):

| Item | v1 (designs before D-48) | v2 |
|---|---|---|
| Split satin | `n = ceil(len / split)` pieces at `k/n`, odd stitches at `(k − ½)/n` (2 and 3 pieces alternate) | `n = ceil(len / split)` pieces; split points shifted by `2·(f − ½)/n`, `f` cycling 0.37 / 0.425 / 0.48 (measured from the stitch start, so the side alternates), clamped so no piece exceeds `split` |
| Short stitches | every other inner point on tight curves at 60 % (sharp-corner extra step 80 %) | one inner point in four at 78 % (reference: 8–16 % of the inner points, 79 %), spread by error diffusion; fans (< 0.3) keep every other point (78 % / 90 %); trigger unchanged (same-rail spacing < 0.6 × the other rail) |
| Wide satin in tight turns | – | columns ≥ 6 mm whose inner rail spacing falls below 0.22 mm shorten a share `1 − spacing / 0.22` (≤ ½, ≥ ¼ on tight curves) of the inner points at 78 %, so the inner rail keeps ≈ 0.22–0.26 mm per hole (reference 0.25) |
| Outer rail of curves | progress ≥ 0.75 × the faster rail (outer rail up to 1.33 × the nominal spacing) | ≥ 0.8 × (outer rail up to 1.25 × the nominal spacing; reference on curves 18–25 % above the centre) |
| Longest stitch | machine maximum | machine maximum − 0.15 mm (`QUANT_MARGIN_V2`): formats round both ends to 0.1 mm, so exported stitches stay within the maximum and re-import adds no splits |
| Satin zig-zag underlay (auto, > 4 mm) | 2.0 mm per stitch, inset 0.4 | 1.25 mm per stitch, inset 0.25, legs split at 4.0 mm |
| Fill underlay (auto) | tatami +90° (light 3.5 / standard 2.5 / strong edge run + 2.0), stitch 3.0 | edge run (2.0 mm, 0.1 mm from the outline ≈ 0.3–0.5 mm inside the stitched row ends) **then** rows (0.5 mm in) +90° at 2.5 / 1.5 / 1.2 mm (light / standard / strong fabric), stitch 5.5 mm |
| Light fills (`spacing` ≥ 0.8) | same as other fills | edge run only (none on light fabric) |
| Travel stitch | 3.0 mm | 2.5 mm |

A lettering "O" (40 mm, weight 3 → 7 mm border loop): largest gap from a point inside the
band to the nearest stitch 0.24 mm (v1) → 0.23 mm (v2); the floor for this density on a
straight column is ≈ 0.16 mm (a 40-weight thread is ≈ 0.35 mm wide).

Appliqué covers use the version too (their satin goes through `column_sequence`). Satin
auto-spacing, push compensation etc. are parameters (D-45), not versioned.

## Wave K2 tuning tables

All curves and constants of the new effects live in one place, `src/common.rs` (section
"Wave K2 tuning tables"), for Phase 9 sew-out tuning. **All values are starting points.**

| Constant | Value | Meaning |
|---|---|---|
| `AUTO_SPACING` | (1.0, 1.12) (1.5, 1.10) (2.5, 1.00) (3.5, 0.93) (4.5, 0.90) (5.5, 0.83) (7.0, 0.80) (9.0, 0.78), held at the ends | spacing factor by needle-to-needle stitch length (mm); default 0.40 → 0.45 … 0.31 mm same rail |
| `AUTO_PUSH` | (1.5, 0) (2.0, 0.1) (4.0, 0.2) (8.0, 0.35), held above; × (1 + fabric pull add) | automatic push compensation per column end (mm) by median width; no reference data yet — conservative |
| `PUSH_MAX_FRACTION` | 0.2 | push never removes more than this share of the column per end |
| `ROUGH_TEETH`, `ROUGH_MAX_FRACTION` | 4, 0.4 | saw tooth length (points / rows), depth cap per side |
| `RAISED_INSET`, `RAISED_MAX_INSET`, `RAISED_SPACING`, `MAX_LAYERS` | 0.3 mm, 0.3 × width, 1.6, 5 | raised satin padding passes |
| `ALONG_LENGTH`, `ALONG_STAGGER` | 3.0 mm, 3 | rows along the column |
| `CORNER_STYLE_MAX_DEG` | 120° (mitre); caps / overlaps 90° | sharpest styled corner |
| `SPLIT_STAGGER_V2` | 0.37, 0.425, 0.48 | v2 split points |
| `SHORT_FRACTION_V2`, `SEVERE_FRACTION_V2` | 0.78, 0.9 | v2 short stitch depths (one inner point in four on tight curves) |
| `RAIL_PROGRESS_V2` | 0.8 | v2 satin progress vs the faster rail (outer rail ≤ 1.25 × nominal on curves) |
| `INNER_THIN_WIDTH`, `INNER_MIN_SPACING` | 6.0 mm, 0.22 mm | v2 wide satin: inner rail kept at ≥ ≈ 0.22 mm per hole |
| `QUANT_MARGIN_V2` | 0.15 mm | v2 stitches stay this far below the machine maximum |
| `ZIGZAG_SPACING_V2`, `ZIGZAG_INSET_V2`, `ZIGZAG_SPLIT_V2` | 1.25, 0.25, 4.0 mm | v2 satin zig-zag underlay |
| `FILL_EDGE_V2`, `FILL_ROWS_V2`, `FILL_ROW_LENGTH_V2` | (2.0, 0.1), [2.5, 1.5, 1.2], 5.5 mm | v2 fill underlay (edge run stitch / inset, rows per fabric strength, rows 0.5 mm in) |
| `LIGHT_FILL_SPACING` | 0.8 mm | v2: fills this open get no tatami underlay |
| `TRAVEL_LEN_V2` | 2.5 mm | v2 travel stitch |
| `WARP_CELLS`, `WARP_ROW_PERCENTILE` | 40, 0.2 | angle-line field grid, fan density compensation |

### Measured against the reference (D-47)

Same-rail spacing on straight columns with the default pull compensation (0.2 mm per side),
`k2_auto_spacing_follows_reference_curve`:

| Stitch length (mm) | 1.0 | 1.5 | 2.5 | 3.5 | 4.5 | 5.5 | 7.0 | 9.0 | 11.0 |
|---|---|---|---|---|---|---|---|---|---|
| Reference | 0.45 | 0.44 | 0.40 | 0.37 | 0.36 | 0.33 | 0.32 | 0.31 | 0.31 |
| Kasnak `auto_spacing` | 0.447 | 0.440 | 0.400 | 0.371 | 0.360 | 0.331 | 0.319 | 0.312 | 0.312 |
| Kasnak fixed (old files) | 0.40 | 0.40 | 0.40 | 0.40 | 0.40 | 0.40 | 0.40 | 0.40 | 0.40 |

Stitch counts (50 mm satin line, no underlay): 2 mm column 251 (fixed) → 248 (auto);
8 mm column 626 (fixed, v1) → 786 (auto, v1, reference density) → 629 (auto, v2 split
satin: always 2 pieces instead of 2 / 3). v2 underlay: 50 × 30 mm fill 2 277 → 2 361
stitches (edge run + denser, longer rows); 6 mm satin line 384 → 439 (denser zig-zag).

## Limits and performance

Release mode (`cargo test -p kasnak-stitch --release -- --ignored timing --nocapture`,
after D-33): 150 × 150 mm fill (32 000 stitches) ≈ 6 ms; 140 × 140 mm contour spiral
(39 000) ≈ 28 ms; 5-point star satin (43 000) ≈ 28 ms; fixed-angle (30°) star scan satin
(23 000) ≈ 48 ms, 1 m wavy satin line (6 700) ≈ 41 ms, 200 mm border loop (3 800) ≈ 9 ms.
Self-intersecting scribbles (200–5 000 vertices, every stitch type) and the QA inputs stay
below 1 s per object (worst ≈ 0.7 s: an 800-vertex scribble as contour → tatami;
`cargo test -p kasnak-stitch --release -- --ignored scribbles --nocapture`). Hard limits:
3 million needle points per object, 2 million scan rows, 300 000 skeleton cells, 120 000
self-intersections, 5 000 pieces.

Wave K2 (best of several runs; the machine was shared with other builds, so single runs vary
by ±50 %): with the new satin defaults (auto spacing) the fixed-angle star scan satin has
29 000 stitches in ≈ 58–62 ms (legacy parameters: 23 000 in ≈ 55 ms on the same machine) and
the wavy line 7 900 in ≈ 9–12 ms. `timing_k2_effects` (D-47 budget: objects up to 20 000
stitches below 50 ms): 100 × 70 mm fill with 3 angle lines + rough edges + random offset
(12 000 stitches) ≈ 13–22 ms; 150 mm 7-point star fill with 2 angle lines + rough edges
(14 000) ≈ 26–44 ms; 90 mm leaf satin with 3 angle lines + rough + gradient ≈ 7 ms; S-line
satin, 3 layers + rough + gradient + mitre ≈ 2 ms; along ≈ 4 ms; 100 × 70 mm gradient fill
≈ 2 ms. The angle-line field costs ≈ 5 ms (40 × 40 grid, coarse-to-fine conjugate
gradients). Fill routing memoises each candidate route's coverage profile per routing pass
(same results, ≈ 20–40 % less routing time on many-cell fills).

## Visual check

`cargo run -p kasnak-stitch --example preview -- target-stitch/preview` writes one SVG per
stitch type (all test shapes) plus `index.html`;
`... --example preview -- <dir> --png <kind> <shape> [px_per_mm] [x0 y0 x1 y1]` renders one
object to PNG (kinds include `satin_a30`, `satin_a30_loop`, `satin_a0_ul` for fixed
angles; shapes include `s_stroke`, `s_wide`, `column`, `letter_e`, `qa_star`). Wave-K2 kinds:
`satin_legacy`, `satin_rough`, `satin_rough_a`, `satin_grad`, `satin_mitre`, `satin_cap`,
`satin_overlap`, `satin_mitre_loop`, `satin_cap_loop`, `satin_raised`, `satin_along`,
`satin_pull_sides`, `satin_a30_grad`, `satin_lines`, `fill_random`, `fill_rough`, `fill_grad`,
`fill_lines`, `fill_lines_ul` (`*_lines*` get two angle lines, 20° and 110°). Outputs stay
in `target-stitch/` (never commit them).

## Known gaps / next steps

- Auto satin for branched shapes falls back to tatami (no lengthwise stitches); splitting
  the skeleton into per-branch columns would keep them in satin.
- Sharp corners in satin lines produce a fan with several penetrations at the inner corner
  (mitigated by short stitches). The text fonts avoid acute corners inside strokes.
- Fixed-angle satin on very tight curves falls back to the column's own pairs in places
  (see above); a curvature-dependent skew limit could keep more of the angle.
- Fill routing optimises the whole order only up to 24 cells (beam search); larger cell
  counts use greedy + lookahead. Travel to a pinned exit is sewn on top.
- Spiral contours only for shapes whose offsets never split or have holes; otherwise
  concentric rings.
- Stitch counts per object are not optimised for "lock stitch friendly" ends; the planner
  owns locks.
- All numbers are starting values to be tuned in Phase 9 sew-outs (short-stitch fractions,
  travel visibility threshold, fixed-angle skew limit, and every wave-K2 table above).
- Wave K2: angle-line fields that fold the map (direction turning sharply across a narrow
  concave notch) fall back to the mean direction; a domain-aware solver (decoupling the two
  sides of a notch) would keep curved rows there. Fans spread rows apart on one side (20 % of
  the shape may sew up to ~25 % more open); inserting short rows would keep the density.
- Corner styles: caps only butt cleanly at right angles (other corners overlap); turns above
  90° (caps / overlaps) or 120° (mitres) keep the fan; no per-corner override yet (Reshape).
- Automatic push compensation has no reference data (the reference files do not show it);
  `AUTO_PUSH` is conservative and needs sew-outs.
- `along` ignores pull compensation and short stitches; `keep_long` stitches are reported as
  long by validation.
- Lettering (`kasnak-text`) builds glyph satins from `SatinParams::default()`, so text in old
  designs picks up automatic spacing / push compensation when it is regenerated (see the
  stitch team report).

## Run styles and new fills (wave K2, D-45; stitch-b)

Files: `run.rs` (styles, passes), `applique.rs` (cover, cut line), `stipple.rs`, `cross.rs`,
`open_fill.rs`, `area.rs` (shared frame of the three new area kinds), `rng.rs` (seeds).
Random effects use `rng::Rng` seeded with `rng::seed_of(object.id)` (FNV-1a of the 16 id
bytes) and a salt per effect, so an object always sews the same way and moving it does not
change its look.

**Legacy rule (D-45).** `RunStyle::Plain` with one pass takes the old `run_lines` path
unchanged; appliqué with `cover: satin` and `cut_line: false` runs the old stages unchanged.
`tests_k2::legacy_output_is_unchanged` compares 240 legacy objects (runs, beans, appliqués on 12
shapes, plain and transformed with pinned entry / exit, built from old-format JSON) with
digests recorded before wave K2 (coordinates rounded to 0.1 µm).

### Run styles (`RunParams::style`) and passes

`length` is the base stitch length for every style (new objects 2.0 mm, D-48).

| Style | Needle pattern |
|---|---|
| `plain` | running stitch, `repeats` per stitch (bean) — the legacy path |
| `back` | points every `length / 2` (corners kept); on each span between corners the needle goes forward two points and back one (`q0, q2, q1, q3, q2, …`), so each stitch steps back over half of the previous one; corners are never cut |
| `stem { width }` | a band of `width` (0.2–10 mm) around the line (mitred pairs from the satin centre-line column): slanted stitches from one side at `s` to the other side at `s + length`, starting every `length / 2`, linked by short return stitches — overlapping slanted stitches forming a rope |
| `blanket { tooth_length, spacing, flip }` | base line split into stitches of at most ~1.2 × `length`, a tooth of `tooth_length` every `spacing` sewn out and back; teeth sit at every corner (along the corner bisector) and are spread evenly between corners. Default side: left of an open line's drawing direction (screen, Y down), inside a closed line whatever its direction; `flip` = other side. A tooth that would cross another tooth or the base line anywhere (spatial index, so narrow arms are handled) is shortened to 85 % of the crossing; one that would lose more than half its length is left out (sharp tips) |
| `alternating { every }` | stitch `k` is sewn `max(repeats, 3)` times when `(k + 1)` is a multiple of `every` (0 → 2, capped at 50), else once |
| `handmade { randomness }` | on each span between corners: `round(len / length)` stitches whose lengths vary ±60 % × randomness (weights normalised so the span ends exactly at its end), needle points wobble sideways up to `min(0.3, 0.12 × length) × randomness`; corners and line ends stay exact; randomness 0 = plain run |

Open lines are styled in their drawing direction and reversed afterwards when the entry /
exit ask for it, so the look (tooth side, hand-made variation) never depends on the sewing
direction. **`passes`** (1–9, 0 → 1): the styled line is repeated — open lines alternate
direction (an even count ends where it started), closed lines go round again; later passes
reuse the first pass's needle points exactly. Entry / exit and the joining of subpaths follow
the plain run rules (an exit is matched with the end of the last pass).

### Appliqué cover and cut line

- `cut_line`: a 2.0 mm run on every ring (sewn on the appliqué fabric hooped alone), then a
  `Stop` (always). The stages after it are exactly the legacy ones.
- `cover`: `satin` = legacy; `blanket` = blanket style on the outline, teeth of `cover_width`
  pointing into the fabric (rings run with the fabric on their right: outer rings clockwise,
  holes anticlockwise), teeth 2.5 mm apart; `triple_run` = bean run of 2.5 mm on the outline;
  `none` = raw edge (nothing after the tack-down, and no stop before the missing cover).
  Manual underlay layers only apply to the satin cover.

### Shared frame of the new area kinds (`area.rs`)

Closed subpaths → polygons (`polygons_of`), top stitches, then open subpaths as 2.5 mm runs
(like fill). `Underlay::Auto` = **no underlay** for stipple, cross-stitch and open fills
(knockdown included); `Manual` layers are sewn first (area layers at the fill angle) and joined
to the top by hidden travel. With only an exit pinned, stipple and open fills are generated
from the exit and reversed (they end there); cross-stitch only uses the pin as a start (a
reversed cross-stitch would put the bottom legs on top). Shapes too thin for the pattern get a
run around the outline. Parameters are not scaled by the fabric (they are pattern sizes).

### Stipple / meander (`stipple.rs`, FS-12)

`spacing` 0.8–50 (default 2.5), `stitch_length` (default 2.0), `repeats` (bean).

1. **Cells.** Square cells of `spacing` in a frame rotated by a random angle with a random
   offset. Usable cells: centre inside and ≥ 0.45 spacing from the outline (scan rows + segment
   index). The line runs from cell centre to cell centre, so neighbouring parts are one
   spacing apart.
2. **Tree loop.** 2 × 2 blocks of usable cells joined by a random spanning tree (Kruskal on
   shuffled adjacencies); the loop around the tree (spanning-tree coverage) visits every cell of
   every block once — closed and simple.
3. **Growth.** Dominoes (two free usable cells beside a loop edge) are inserted in random order
   until none fit; free 2 × 2 blocks start new loops that grow the same way.
4. **Joining.** Touching loops merge by exchanging two parallel edges (smaller loop reversed if
   needed). Loops behind a narrow neck are joined by a corridor of free cells (≥ 0.12 spacing
   from the outline, breadth-first, ≤ 30 cells, ≤ 64 per object) sewn out and back on the same
   points. Only true islands are joined by a jump (or a stitch when ≤ 1 mm / inside and short).
5. **Shape.** A smooth random warp (three plane waves, ≤ 0.25 spacing, faded out within one
   spacing of the outline, gradient < 0.8 so it is one-to-one), two corner-cutting passes (never
   across the outline), then **relaxation** (40 sweeps + 6 smoothing sweeps): sequential moves
   of at most 0.08 spacing from shrink-free (±) fairing, repulsion between parts closer than
   0.95 spacing, outline repulsion below 0.45 / attraction up to 1.0 spacing, a pull towards
   uncovered places within 1.5 spacings (a coarse "void" grid refreshed every 4 sweeps, so the
   line grows into arms the grid could not reach) and seeded noise; points are re-spaced every
   sweep (split above 0.6, merge below 0.25 spacing). **Every move and merge is checked to keep
   the line simple** (the new segments touch nothing and the swept triangles contain no other
   vertex; a vertex-distance shortcut skips the full test when nothing is within reach), and
   the result is checked once more; points stay ≥ 0.35 spacing from the outline (distance lower
   bounds tracked per point, exact queries only near it). Fixed points (start, corridors,
   joints) do not move.
6. The centre line is drawn through the run-style function in parts split at fixed points
   (plain / bean today; `StippleParams::style` can plug in later), so corridors get identical
   needle points both ways. The line starts at the cell nearest the entry (with a stitch from
   the entry when it is inside and within 3 spacings) and ends next to its start.

Measured (2.5 mm, 100 × 60 mm with an elliptical hole): mean distance from interior points to
the line 0.74 mm (ideal for 2.5 mm: 0.62), 95th percentile 1.6 mm, one line of ~1.8 m, no
jumps, no crossings (tested for 50 seeds × 5 shapes incl. a dumbbell neck, a star, a ring and a
bending band).

### Cross-stitch (`cross.rs`, FS-13)

`cell` 1–25 mm, `coverage` 0–1, `repeats` (1 = single legs, ≥ 2 = double legs),
`design_grid` (grid at the design origin) or the object's bounds.

- A cell gets an X when ≥ `coverage` of it is inside (exact span overlap on 8 scan lines per
  cell row; 0 = any overlap).
- **Leg order:** every X has "/" (bottom-left → top-right) under "\" (top-left →
  bottom-right).
- **Single legs** (island by island): the "/" legs line up into diagonal lines; the bottom
  layer is sewn as diagonal lines starting at an extreme diagonal, then the top layer along
  the other diagonal.
- **Double legs**, row by row: each run of neighbouring cells goes out sewing the bottom legs
  and back sewing the top legs; travel between legs runs through each cell's centre along its
  own arms, so every arm is sewn exactly twice and a run starts and ends at the same corner
  (top-left of its first or bottom-right of its last cell).
- **Hidden travel** between lines / rows: shortest path (Dijkstra over corners and cell
  centres) along leg positions that later stitches cover — half arms of cells whose top leg is
  not sewn yet, or the whole top leg of a finished cell (no needle in its centre); steps along
  the outer edge of the field only as a heavily penalised last resort; jumps only between
  islands (cells not touching even at a corner).

### Open fills and knockdown (`open_fill.rs`, FS-14 / FS-16 / DE-03)

`spacing` (adjacent rows, 0.5–50, default 2.0), `stitch_length` (default 3.0), `angle_deg`
(default 45°), `trapunto`.

- Row patterns: rows on a global grid at `angle_deg`, monotone cells (one-to-one span
  overlap), each cell sewn back and forth with the pattern drawn along each row between its
  two ends (on the outline), so row-to-row connections run along the edge. Patterns: `parallel`
  (run, alternate rows offset by half a stitch), `grid` (parallel at `angle` and `angle + 90°`),
  `zigzag` (±0.3 spacing, 0.7 × stitch length apart), `comb` (teeth of 0.5 spacing every stitch
  length, out and back), `coil` (loops of radius 0.4 spacing advancing 0.8 spacing, ~0.8 mm
  stitches), `string` (wave of amplitude 0.3 spacing, wavelength max(4 spacing, 3 × stitch),
  random phase per row from the object id). Wavy points that fall outside near a row end are
  pulled back onto the row line.
- Cells are chosen greedily by connection cost: a short stitch, a straight stitch inside the
  shape up to three spacings (**not with `trapunto`**), a walk along the outline (both ways),
  else a jump (cost 60 + 3 × distance). With `trapunto` every connection follows the outline,
  so nothing crosses the open area (tested).
- `concentric`: rings at (k + ½) × spacing inside the outline (round offsets), sewn
  depth-first (the next ring within 1.5 spacings, else the outermost unsewn ring); reached by a
  stitch inside the shape within 3 spacings (1.5 with `trapunto`), else a jump.
- **Knockdown** = `defaults::knockdown_params()` (grid, 45°, 2 mm, 3 mm stitches): a two-way
  grid of 2 mm lines whose edge connections outline the area; no underlay; the UI places it on
  an offset outline and sews it first.

### Performance (release, minimum of 5 runs, shared build machine at 70–85 % CPU load)

| 100 × 60 mm with a 36 × 24 mm elliptical hole | stitches | jumps / trims | time |
|---|---|---|---|
| stipple (2.5 mm) | 1 031 | 0 / 0 | 72 ms |
| cross (single / double) | 2 152 / 5 247 | 0 / 0 | 2.3 / 1.6 ms |
| open zigzag / comb / parallel / grid / coil | 1 409 / 2 747 / 1 041 / 2 078 / 9 089 | 0 / 0 | 0.8–3.2 ms |
| open concentric / string / trapunto / knockdown | 914 / 2 491 / 1 409 / 2 078 | 5, 0, 0, 0 | 1.1–1.7 ms |
| run back / stem / blanket / alternating / hand-made / 3 passes (outline + hole) | 817 / 832 / 666 / 418 / 210 / 626 | 1 / 1 (to the hole) | ≤ 0.3 ms |
| appliqué blanket / triple / cut line | 1 086 / 1 086 / 2 892 | 5 / 5, 7 / 7 (stages, rings) | ≤ 1 ms |

200 × 200 mm: stipple 8 300 stitches in 0.45–0.6 s (the relaxation, ~0.4 µs per point and
sweep); every other new kind ≤ 18 ms (coil: 73 000 stitches).

### Known gaps

- Stipple takes ~70 ms for 100 × 60 mm and ~0.5 s for 200 × 200 mm (relaxation); everything
  else is far below 50 ms. Thin arms narrower than about two spacings plus margins stay partly
  empty (the void pull grows tongues into them where they fit).
- Concentric open fill jumps between separate ring branches (e.g. 4–5 jumps around a hole in a
  rectangle).
- Cross-stitch: where no covered route exists (a row or line inset by two cells from finished
  ones) the travel steps along the field's outer edge (visible, short). An exit pin is used
  only as the start.
- Stipple, cross-stitch and open fills ignore the fabric spacing factor and pull compensation.

## Motifs and patterned fills (wave K5, D-60; stitch-k5)

Files: `motif.rs` (library, user motifs, lookup), `motif_run.rs` (OS-09 and the stitch tracer),
`motif_fill.rs` (FS-10, FS-11), `fill_k5.rs` (FS-05…FS-09), `open_fill.rs` (SP-02 lattice),
`lace.rs` (lace check). Every K5 field defaults to "no effect": objects without them sew
bit-identically to before (pre-K2 legacy tables, plus `tests_k5::k2_output_is_unchanged_by_k5`,
248 wave-K2 objects recorded before K5, and `k5_defaults_sew_like_before`).

### API (additive)

```rust
pub struct GenExtras<'a> { pub motifs: &'a [Motif] }            // Default = no design motifs
pub fn generate_full(object: &Object, ctx: &GenContext, defaults_version: u32,
                     extras: &GenExtras) -> Result<ObjectStitches>;   // generate_with delegates
pub type MotifInfo = kasnak_core::Motif;                         // JSON = TS MotifInfo
pub fn builtin_motifs() -> Vec<MotifInfo>;                       // EngineApi.builtinMotifs
pub fn motif_from_object(o: &Object, kind: MotifKind, id: &str, name: &str) -> Result<Motif>;
pub fn motif_from_paths(paths: &[Path], kind: MotifKind, id: &str, name: &str) -> Result<Motif>;
pub fn motif_refs(o: &Object) -> Vec<&str>;                      // ids an object uses (cache keys)
pub fn lace_unsupported_areas(objects: &[&ObjectStitches], cell: f64) -> Vec<LaceIssue>;
pub struct LaceIssue { kind: LaceIssueKind /* Island | OneDirection */, bounds: Rect, at: Point, area: f64 }
pub const BUILTIN_PREFIX: &str = "builtin:";
```

Motif ids: `"builtin:<name>"` resolve from the library; anything else is looked up in
`extras.motifs` (`Design::motifs`). An unknown id is `Error::Invalid("unknown motif '…'")`
(also for a design motif id through `generate` / `generate_with`, which pass no extras).

### Built-in library (original Kasnak artwork, drawn in `motif.rs`)

Run motifs are one continuous sewing line from `(0, 0)` to `(1, 0)` in a unit box (`x` along
the line, `y` across, negative = left of the sewing direction, `|y| ≤ 0.7`), so motifs chain
without jumps; closed shapes touch the line at one point or the line passes through them.

| Motifs (20) | | | | |
|---|---|---|---|---|
| leaf (with midrib) | heart (tip on the line) | star (five points, standing on the line) | wave | scallop |
| vine (leaf on each wave) | flower (six petals round a small ring) | arrow | diamond (on a string) | meander (square key) |
| zigzag | crenel | circle | loop | tulip |
| fern | cross (X) | snowflake (diamond-tipped arms) | teardrop | clover |

Fill patterns (12) are lines in one square tile that repeat seamlessly: diamond lattice, brick,
waves, basket weave, scales, chevron, circles, cross-hatch, honeycomb (15 % taller than
regular), stripes, herringbone, rings. `builtin:diamond`, `wave` and `circle` exist as motif
and pattern; lookups pick the kind the parameter needs (motif for runs / motif fills, pattern for
textures) and fall back to the other.

**User motifs** (`motif_from_object` / `motif_from_paths`): the lines are flattened (transform
applied; columns give both rails, imported stitches split at jumps), ordered left to right
(each line starts at the end nearest where the previous one stopped) and scaled uniformly —
motifs: `x` 0..1 (very tall drawings: height = 4 × length), `y` centred on 0; patterns: the
larger extent 0..1 from `(0, 0)`. Simplified within 1e-4 units; at most 20 000 points.

### Motif stitching (shared)

Drawings are flattened to 0.01 mm at the motif size and traced into needle points
(`motif_run::trace`): corners sharper than 30° are kept (sharpest first, never closer than the
minimum stitch); each stretch gets equal stitches when they stay within **0.1 mm** of the
drawing and ≤ **2.0 mm** (`MOTIF_STITCH`; reference detail runs 1.5–1.6 mm); otherwise the
stretch is split where it strays farthest from its chord (straight parts keep long stitches,
curves get short ones); no stitch is shorter than **max(0.5 mm, machine minimum)**.
`repeats` 3 = bean along everything.

### Motif run (OS-09, `StitchKind::MotifRun`)

`size` (1–500 mm, length along the line; height scales with it), `spacing` (smallest gap),
`flip` (mirror across the line), `alternate` (mirror every other motif), `repeats`. Any shape:
lines as drawn, closed paths around (closed rings start at their corner nearest the needle),
columns around the outline. Per line:
1. split at corners > 40° (`MOTIF_CORNER_DEG`); each span keeps a margin `h · cot(α/2)` next to a
   corner (`h` = motif reach across the line, `α` = inner angle) so motifs of neighbouring spans
   never cross the corner bisector (tested: circles on the inside of a right angle never
   overlap);
2. `n = ⌊(U + gap) / (size + gap)⌋` motifs per span, each centred in a slot `U / n` (closed lines
   without corners get perfectly even motifs); the rest of the slot is a plain run on the line;
3. motifs bend along the line (smoothed normal); where the line turns tighter than twice the
   motif's reach they are placed rigidly on the chord instead (no folding).
Open lines are reversed when the entry is nearer their end (the drawing never depends on the
sewing direction). Underlay: none.

### Motif fill (FS-10) and motif column (FS-11), `StitchKind::MotifFill`

`motif`, `size`, `spacing_x` (motif centres along a row, ≥ size / 2), `spacing_y` (rows),
`row_offset` (shift of every other row × spacing_x), `angle_deg`, `repeats`.
- **Closed shapes** (holes allowed): rows on a global lattice; each row is a motif run along a
  straight line (motifs joined by the base line). Rows are clipped to the shape inset by
  0.2 mm — parts outside are cut exactly at the outline, pieces shorter than
  `max(1.5 mm, size / 4)` are dropped — and the pieces are sewn greedily: direct stitch
  (≤ 1 mm), walk along the inset outline (≤ max(3 × spacing_y, 10 mm)), else a jump (cost
  60 + 3 × distance). Measured: circle 1 jump at most, 100 × 60 mm with a hole ≤ 3, star ≤ 6
  (`motif_fill_is_clipped_and_routed`). Open subpaths: motif runs. `Underlay::Auto` = none;
  manual layers first (shared light-area frame).
- **Columns** (`Shape::Column`): motifs follow the column one after another, each scaled
  uniformly so its drawing fills 88 % of the local width and bent with the rails (the motif's
  "above" goes to the column's left rail); gaps `max(0, spacing_x − size)` spread evenly; the
  base line runs along the column. Motifs where the column is narrower than ~1 mm are skipped.

### Radial fill (FS-05, `FillParams::radial_centre`)

Rows are spokes from the centre (shape coordinates), sewn as one tatami in a spoke frame
(`x` = distance from the centre, `y` = spoke index × spacing) with the usual cells, pull
compensation at the outline, routing and hidden travel (`fill_k5::radial`).

- **Spokes.** `N ≈ 2πR / s` spokes (`s` = adjacent row spacing, D-33; `R` = farthest outline
  point) give the nominal spacing at the outer edge. They come in neighbouring pairs that start
  at the same distance and are joined there by the pair's turn, so ending spokes adds no thread.
  The pairs are ordered by the base-2 radical inverse of their index, digitally shifted by the
  object's seed, and the pair of rank `i` starts at `(i + ½) · s / π`. So exactly `2π r / s`
  spokes (± one pair) cross every circle — the tatami's thread per area for every seed — and
  the starts are spread evenly over the area.
- **Pairs stay whole.** A spoke's part from the start is sewn only together with its partner's
  (a part shorter than the minimum segment is kept when the partner's is long enough; a part
  whose partner has none is dropped below 1 mm). Where a cell's spokes still stop alternating
  between the two of a pair (a lone spoke at a hole), the cell is split. Before, one spoke left
  out turned every later turn of that cell into a jump to the next pair's start: about one
  object id in ten came out ≈ 25 % too dense on one side (CV up to 0.25).
- **Spokes make room for each other.** At radius `r` a spoke lies at the angle of its share of
  the spokes present, each pair weighted by how far it has emerged (smoothstep from 0 to 1 over
  3 mm centred on its start: the room taken before the start balances the thread sewn closer
  than a spacing after it). A new pair opens like a narrow V and its neighbours shift by a
  fraction of a spacing, so there is never a gap waiting for the next pair. The angles are
  tabulated every 0.25 mm of radius (at most 400 radii and 4 million entries). Stitches along a
  spoke get extra needle points where the spoke leaves the straight stitch by more than
  0.1 mm, so the thread follows it (straight 4 mm chords across the bends alone raise the CV
  from ≈ 0.015 to ≈ 0.04).
- **Centre disc.** Spokes stop at `r_c = max(1.2 mm, 3 s)` (at most R/4). When the centre is at
  least `r_c + 0.3` mm inside the shape, a small tatami disc of radius `r_c` (the fill's
  spacing and angle, no pull compensation) is sewn first; disc and spokes meet (the thread's
  width closes the seam, an overlap thickens the 1–2 mm ring). The round then starts at the
  nearest suitable pair, reached by travel round the disc under the spokes' starts.
- **Cells and routing.**
  - Spans come from scanning the shape mapped into the spoke frame (outline densified to
    0.5 mm / 1°).
  - Cells are built along tracks: a spoke that exists only behind a hole does not split the
    spokes in front of it (up to 32 spokes are skipped).
  - A cell sews its first spoke inwards when it is the first of a pair, so every turn at the
    starts stays within a pair. A cell that would begin or end in the middle of a pair (its
    partner in the next cell, typically where a hole splits the spokes) takes the partner over,
    so every cell enters and leaves on the outer side of its spokes. Small cells whose spokes all
    begin on an outline, typically behind holes, may start on either side.
  - The round starts after the widest range of directions that miss the shape, else at a
    hole-free pair next to the disc.
  - The cells (up to 24) are ordered and joined in the design (`fill_k5::route_spokes`): a beam
    search over the cells' variants (128 states, the 8 nearest entries per state), each join
    routed inside the shape (straight, along an outline, bridged between outlines, or round the
    centre disc `r_c + 1` mm out — never across it) and judged by where the spokes really lie: a
    raster marks which cells' spokes lie within ≈ 0.4 mm of each point, and a join counts as
    hidden where a cell still to be sewn covers it (at most 1 mm may show, weighted 4×). Travel
    within `r_c + 1.5` mm of the centre counts 6× (every spoke passes there), and near the disc
    it is sewn in 0.6 mm stitches. In the spoke frame the way round the centre looks long and the
    spokes in front of holes look sparse, so the order searched there (still used for more than
    24 cells) left pieces behind holes to be reached by a jump. Straight travel may end up to the
    pull compensation + 0.05 mm beyond the outline, where row ends lie.
  - Afterwards, gaps of at most 1 mm inside the shape become stitches, and every remaining jump
    is replaced by travel that later spokes cover (within 0.35 mm) when such a route exists
    (`fill::hide_jumps`).
- **Underlay.** The automatic underlay of a radial fill is joined by hidden travel instead of
  jumps (`fill::rejoin_hidden`: edge runs around holes, separate row cells); the top covers it.
- A pinned entry is reached under the spokes. A pinned exit is honoured by the routing.
  `angle_deg` turns the spoke pattern. Gradient density is ignored; rough edges apply at the
  outline.

Measured: ⌀ 60 mm disc, and the same disc with two holes (holes at (−12, 4), 6 × 5 mm, and
(13, −9), ⌀ 9 mm). Uniformity is the coefficient of variation (CV) of thread per 2 mm cell over
interior cells, as in `docs/quality/reference-metrics.md` §13.3 (`radial_uniformity_report`,
release; `radial_fill_is_even_and_uncut` asserts CV ≤ 0.05 and no more cuts than the tatami).
Rings: thread per area ÷ nominal, stitches sampled every 0.01 mm (the earlier 0.1 mm sampling
read up to ±15 % in thin rings near the centre).

| | CV | cuts | thread ÷ tatami, ring 0–1 / 1–2 / 2–4 / 4–8 / 8–16 / 16–24 / 24–29 mm | time |
|---|---|---|---|---|
| tatami, disc with holes (reference) | 0.014 | 1 | 1.01 / 1.00 / 1.00 / 0.98 / 0.83* / 0.96 / 1.00 | 26–28 → 12 ms |
| radial (bands, first K5), disc | 0.191 | 0 | 1.56 / 1.03 / 0.98 / 0.96 / 0.94 / 0.82 / 1.04 | 13 ms |
| radial (bands), disc with holes | 0.207 | 1 | 1.56 / 1.03 / 0.98 / 0.93 / 0.78* / 0.87 / 1.05 | 18 ms |
| radial (paired spokes, 348a6df), disc | 0.036 | 0 | – | 8–10 ms |
| radial (348a6df), disc with holes | 0.038 | 0 | – | 14–16 ms |
| radial (348a6df), holes + auto underlay | 0.044 | 0 | – | 40–44 ms |
| radial (`44fe1d5`), disc with holes | 0.035 | 1 | 1.02 / 1.05 / 1.01 / 0.99 / 0.84* / 0.96 / 1.01 | 13–14 ms |
| radial (`44fe1d5`), holes + auto underlay | 0.042 | 1 | – | 20–23 ms |
| **radial now, disc** | **0.029** | 0 | 1.02 / 1.02 / 1.00 / 1.00 / 1.00 / 1.00 / 1.00 | 5 ms |
| **radial now, disc with holes** | **0.033** | **0** | – | 12 ms |
| **radial now, holes + auto underlay** | **0.042** | **0** | – | 17 ms |

\* The 8–16 mm ring contains the holes.

Re-benchmark (reference-metrics §13.8): the analyst's ⌀ 60 mm disc (180-gon) with holes
⌀ 12 mm at (−12, 0) and (12, 8), plus two further layouts (C: ⌀ 10 at (5, −15), ⌀ 8 at
(−10, 14); D: ⌀ 14 at (−18, −6), ⌀ 7 at (8, 3), ⌀ 8 at (15, 18)) and the holes above, over 30
object ids each (`radial_seed_report`; CV = worst of three grid phases, needle points rounded
to 0.1 mm; cuts = total over the 30 ids; time = worst of 6 ids, best of 3 runs, with auto
underlay, `radial_layout_report`; release, shared machine):

| layout | CV worst before → now | worst ring before → now | cuts before → now | time with underlay before → now |
|---|---|---|---|---|
| analyst | 0.246 → 0.040 | 1.291 → 1.069 (1–2 mm) | 38 → 35 | 59 → 27 ms |
| holes above | 0.068 → 0.040 | 1.204 → 1.063 | 31 → 24 | 51 → 22 ms |
| C | 0.279 → 0.044 | 1.370 → 1.066 | 26 → 25 | 43 → 21 ms |
| D | 0.248 → 0.040 | 1.269 → 1.047 | 64 → 53 | 77 → 31 ms |
| plain disc | 0.280 → 0.035 | 1.724 → 1.021 | 0 → 0 | – |

Rings beyond 2 mm stay within 1.04; the 1–2 mm ring is the fullest (hidden travel to the
parts in front of holes passes there). `radial_fill_is_even_for_any_seed` checks the analyst's
layout and D for three ids each: CV ≤ 0.045, every ring 0.93–1.07, no more cuts than a tatami
of the same shape.

Cuts follow-up (reference-metrics §13.8 final round: without underlay 3 of 21 ids needed 1–2
cuts where the tatami needs none), same 30 ids per layout, cells ordered in the design:

| layout | tatami cuts, top / with underlay | radial cuts over 30 ids, top only (with underlay) `44fe1d5` → now | CV worst | worst ring | time with underlay (worst of 6 ids) |
|---|---|---|---|---|---|
| analyst | 0 / 1 | 35 (35) → **0 (0)** | 0.040 | 1.054 | 27 → 21–29 ms |
| holes above | 1 / 2 | 24 (24) → **0 (0)** | 0.039 | 1.056 | 22 → 17–18 ms |
| C | 0 / 1 | 25 (25) → **0 (0)** | 0.040 | 1.040 | 21 → 16–18 ms |
| D | 1 / 3 | 53 (53) → **0 (0)** | 0.041 | 1.057 | 31 → 27 ms |
| plain disc | 0 / 0 | 0 (0) → 0 (0) | 0.035 | 1.023 | 6 ms |

(The ranges are runs at different machine loads; the underlay part also profits from the faster
routing below.)

Timings and trims with automatic underlay (`timing_radial`, release, best of 5, loaded machine;
plain tatami of the 100 × 60 mm shape with a hole: 26–30 ms in the same runs):

| shape | bands (first K5) | outer-first bands | paired spokes (348a6df) | now |
|---|---|---|---|---|
| 100 × 60 mm with hole, centred | 12 trims, 81 ms | 1, 28–34 ms | 0, 39–41 ms | 0, 14 ms |
| same, centre off to one side (20, 50) | 35, 115 ms | 4, 38–47 ms | 1, 41–46 ms | 0, 23 ms |
| ⌀ 60 mm circle | 0, 14 ms | 0, 15–19 ms | 0, 9–11 ms | 0, 6 ms |
| star | 8, 23 ms | 0, 11–13 ms | 0, 10–12 ms | 0, 6.5 ms |
| ring, centre in the hole | 20, 62 ms | 2, 15–18 ms | 0, 12–13 ms | 0, 6 ms |
| 30 × 20 mm rectangle, centre outside | 7, 84 ms | 1, 2.5 ms | 0, 3.6 ms | 0, 2.7 ms |

The underlay of a radial fill is routed greedily (no order search; its joins are hidden under
the top anyway) with one travel router for all joins: the underlay part fell from ≈ 35 to
≈ 8–13 ms on the layouts above.

Needle points: a radial fill has ≈ 1.27 × the tatami's on the same disc (spokes end inside
the shape, extra points where spokes bend; +6 % over 348a6df for the 0.1 mm following);
thread length matches the tatami.

### Guided fill (FS-06, `FillParams::guide_curves`)

One or two guide curves (shape coordinates; more are ignored) steer the rows with the
angle-line machinery (`common::Warp`): each curve is thinned to ≤ 64 segments, oriented along
its drawing (the second curve turned to run like the first), and its segments become the
direction field (`Warp::new_oriented` — unlike angle lines, a curve may turn by more than 90°).
Rows follow the curves where they are drawn and blend between them; the straightened map's
row spacing keeps 80 % of the shape at least as dense as wanted (fans may open the rest by up
to ~25 %). A straight guide just sets the row angle; a field that folds falls back to the
guides' mean direction. Guides win over angle lines; a radial centre wins over both.
Measured (100 × 60 mm, one S-curve guide): 90 %+ of the long stitches within 1 mm of the guide
run within 15° of it; thread 0.9–1.15 × the plain fill (`guided_fill_follows_the_curve_and_keeps_density`).

### Textured fill, stamps and split lines (FS-07, FS-08, FS-09)

All three align needle points along lines while the rows (and so the density) stay exactly the
tatami's: every row crossing a line at more than 15° gets a needle point on it; grid points
closer than the row's minimum gap (`max(min stitch, length / 4)`) are dropped; of two crossings
closer than that gap only the first is kept. The penetrations of neighbouring rows line up and
show as a fine groove — the drawing appears pressed into the fill. Works with straight, guided
and radial fills (lines are mapped into the fill's frame), rough edges and random offsets.
- **Texture** (`FillTexture { pattern, scale, angle_deg }`): the pattern tile (`scale` mm,
  1–1000) repeated at `angle_deg`, anchored at the shape origin (moves with the object);
  more than 250 000 tiles → no texture.
- **Stamps**: any paths (shape coordinates; closed ones closed).
- **Split lines**: any paths.
Measured (60 × 40 mm): thread length within 2 % of the plain fill, same jumps; > 150 needle
points exactly on a 78 mm split line.

### Lace lattice (SP-02, `OpenPattern::Lattice`) and the lace check

`OpenFillParams` with `pattern: lattice` (spacing default 2 mm): a run around every ring first
(the anchor), then rows at `angle_deg` and at `angle_deg + 90°`, each row sewn out and back on
the same needle points, rows joined only along the outline (trapunto routing is forced: no
thread ever crosses the open area). Needle points along a row are `spacing / n` apart (`n` odd,
stitches ≤ `stitch_length`), so every crossing with the other direction lies in the middle of a
stitch: the threads lock around each other instead of being pierced. Longest stitch = the
stitch length (also along the outline).

`lace_unsupported_areas(objects, cell)` (engine validation when `settings.lace`): all stitches
(no jumps) are rasterised on a `cell` grid (0.5 mm recommended; 0.2–5, coarser above 4 million
cells) with 15° direction bins. **Islands** = stitched parts (8-connected) not connected to the
largest part; **one direction** = cells with ≥ 2 stitches whose stitches within 1 mm all run
within 30° of one direction, in areas at least 3 cells wide (a tatami or satin without a
crossing underlay or lattice; run lines and beans are never reported). Sorted by area.

### Appliqué fabric (AP-07)

`AppliqueParams::fabric` is data for renderers and reports only; the stitches are identical with
or without it (`applique_fabric_is_only_data`).

### Two-colour blending (FS-18)

Not a generator change: two fills with complementary `density_profile`s (FS-17) on the same
shape; nothing to add in kasnak-stitch.

### Performance (release, best of 5 runs, shared build machine)

`cargo test -p kasnak-stitch --release --lib timing_k5 -- --ignored --nocapture`; defaults v2,
automatic underlay. The machine was shared with other builds: the plain tatami of the same
shape took 24.6 ms in this run (earlier unloaded runs: a 150 × 150 mm fill in ≈ 6 ms), so read
the K5 rows relative to it.

| 100 × 60 mm with a 36 × 24 mm elliptical hole (unless noted) | stitches | jumps | time |
|---|---|---|---|
| plain tatami (reference in the same run) | 8 113 | 1 | 24.6 ms |
| motif run leaf 6 mm / flower 4 mm (outline + hole) | 712 / 2 149 | 1 | 0.5 / 1.9 ms |
| motif run vine 6 mm, 200 mm star outline | 1 501 | 0 | 1.1 ms |
| motif fill flower / heart | 2 403 / 1 570 | 3 / 1 | 3.7 / 2.2 ms |
| motif column leaf (90 mm column) | 136 | 0 | 0.07 ms |
| radial, centred (after the cuts follow-up) | 10 059 | 0 | 14 ms |
| radial, off-centre (20, 50) | 10 425 | 0 | 23 ms |
| radial, ⌀ 60 mm circle (plain tatami: 1.8 ms) | 5 465 | 0 | 6 ms |
| guided, one / two curves | 8 406 / 8 394 | 1 | 33 ms |
| texture diamond / honeycomb (5 mm, 15°) | 11 162 / 14 124 | 1 | 27 / 34 ms |
| stamp (star) / split lines | 8 234 / 8 248 | 1 | 23 ms |
| lace lattice | 6 123 | 2 | 1.1 ms |
| lace check over 18 objects (0.5 mm cells) | – | – | 27 ms |

Everything stays within the D-47 budget (objects up to 20 000 stitches below 50 ms) on this
loaded machine; radial fills cost ≈ 1–1.5 × a tatami of the same shape.

**Fill routing speed-up (§13.8 final round).** A plain tatami of the ⌀ 60 mm disc with two holes
took 84 ms with the automatic underlay (48 ms without) in the analyst's run. Profiled: ≈ 90 % in
the travel candidates of the cell-order search, nearly all of it in the nearest-point queries of
the bridges between outline rings (24 per bridge, each scanning the ring's grid from far away).
Those queries now use `nearest::NearestTree`: a tree of boxes over runs of consecutive ring
segments that returns exactly what `SegmentIndex::nearest` returns — the same distance from
the same arithmetic, and equally near segments ordered as the grid walk would meet them
(`nearest::tests::answers_exactly_as_the_segment_index`: 60 000 queries, bit for bit, ties
included). No stitch changes: the legacy tables, the K2 snapshot, the K5 snapshot (all but the
radial entries), the engine, image and lettering goldens are unchanged, and `timing_tatami`
prints the same digests before and after.

| plain tatami (`timing_tatami`, release, best of 7, same machine and run) | before | after |
|---|---|---|
| ⌀ 60 mm disc with two holes, automatic underlay | 72.5 ms | 24.9–28.0 ms |
| same, top only | 42.8 ms | 15.3–17.8 ms |
| 100 × 60 mm with a hole, automatic underlay | 24.1 ms | 8.8–10.7 ms |
| same, top only | 12.5 ms | 5.4–6.6 ms |

Other fills routed the same way gain alike (`timing_k5`: guided 33 → 21 ms, textures 27 / 34 →
14 / 21 ms, stamps and split lines 23 → 9–10 ms), with unchanged output.

### Known gaps (wave K5)

- Radial fills: about 1.27 × the tatami's needle points on the same shape. Shapes splitting the
  spokes into more than 24 cells are ordered in the spoke frame as before (pieces behind holes
  may then need a cut). The centre disc needs the centre ≥ `r_c + 0.3` mm inside the shape
  (else a ⌀ ≈ 2.4 mm eye stays open).
- Guided fills keep the angle-line fan behaviour (20 % of the shape may sew up to 25 % more
  open); inserting short rows in the straightened map would keep the density exactly.
- Motif fills join motifs with a visible base line along each row and walk along the outline
  between rows (like open fills); there is no "connect only through hidden travel" mode.
- Textures need lines that cross the rows steeply (lines within 15° of the row direction leave
  no groove); single-point "dots" in user patterns are ignored.
- OS-11 decorative open borders: covered by motif runs with `loop` (coil), `crenel` (square)
  or `wave` (string) and `spacing` 0; no separate generator.
- Lace check works on stitches only; it cannot tell a lattice that is too open (> 1 mm between
  crossings) from a supported one.
