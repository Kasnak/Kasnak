# kasnak-stitch — stitch generators

Owner: **stitch team**. Frozen API (see `docs/contracts.md`):

```rust
pub struct GenContext<'a> { pub fabric: &'a FabricProfile, pub machine: &'a MachineProfile }
pub fn generate(object: &Object, ctx: &GenContext) -> Result<ObjectStitches>;
```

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
| more than 3 million needle points needed | `Error::Invalid` |
| NaN / negative / absurd **parameters** | clamped to sane ranges or defaults — never an error |
| any valid closed shape (incl. self-intersecting, tiny, thin) | always produces stitches |

## Pipeline

1. **Prepare** (`shape.rs`): transform, flatten Beziers (0.02 mm), drop non-finite and
   duplicate points. An open subpath whose ends are within **0.05 mm** is treated as closed
   (lettering loops that deliberately overlap their start stay open). A "closed" subpath
   with no area (collinear) is sewn as an open line. Closed subpaths become polygons with
   the **even-odd** rule (holes, self-intersections resolved).
2. **Resolve parameters:** object params → fabric (`spacing × spacing_factor` for satin,
   fill, contour and applique cover; `+ pull_comp_add` to every pull compensation) →
   machine limits (`stitch_length ∈ [max(min_stitch, 0.3), max_stitch]`).
3. **Plan:** underlay layers first, each ending near where the next layer / the top stitches
   start, then the top stitches (intermediate representation: paths of needle points linked
   by stitch or jump, plus stops).
4. **Commands + post-processing** (`post.rs`).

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
  round, so it ends exactly where it starts (no overlap, no gap). The seam is moved off
  sharp corners to the middle of the longest segment (a pinned entry moves it to the
  nearest point).
- **Closed path** (default `centre_line = false`) — auto columns, per polygon, first match
  wins:
  1. **one hole** → ring column: outer ring vs hole, rungs from hole points to their nearest
     outer point (frames, letters like "O" drawn as filled outlines);
  2. **no hole, stroke-like** → skeleton column: longest skeleton path (spine) must be
     longer than the max radius and the remaining branches < 25 % of it; the spine is
     extended along its end tangents to the outline, the outline is split there into two
     rails, and rungs are ray-cast perpendicular to the spine every `max(2·spacing, 0.5)` mm;
  3. a candidate is accepted only if its quads cover 85–115 % of the polygon area and < 5 %
     of the stitch midpoints fall outside;
  4. otherwise **scan satin**: stitches perpendicular to the principal axis, grouped into
     monotone cells (one column each). Never fails for a shape with area.
- **Stitch placement:** samples every `spacing` along the column's *progress*, which is
  the centre-line length but at least 0.75 × the faster rail's advance across the stitch
  direction (keeps the outside of fans and tight turns dense; flat column ends opening up
  do not count). Needle points alternate A, B, A, … Flat column ends resolve to the widest
  pair, so no zero-width stitches pile up at the ends.
- **`spacing` semantics:** each stitch advances `spacing` along the centre line (needle
  points on the same side are `2 × spacing` apart), as in PLAN.md §6.3. To be confirmed in
  the Phase 9 sew-outs.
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

## Tatami fill (`fill.rs`)

1. Rotate the polygons by `−angle_deg` (rows horizontal; 0° = horizontal rows, positive =
   clockwise on screen).
2. Rows every `spacing` (× fabric factor) at `y = (k + ½) · spacing` on a global grid;
   spans shorter than `min_segment` are dropped.
3. **Cells** (boustrophedon decomposition): consecutive rows whose spans overlap one-to-one
   form a cell; splits and merges start new cells.
4. **Needle points:** global grid `x = m · length + (k mod stagger) · length / stagger`,
   plus the exact row ends extended by the pull compensation (never past the middle of the
   gap to a neighbouring span; negative compensation shortens rows by ≤ 25 % per side).
   Grid points closer than `max(min_stitch, length / 4)` to a row end are skipped.
5. **Routing:** greedy over (cell, entry corner) candidates (8 nearest), each scored by
   the cheapest travel route plus 0.7 × a one-step lookahead to the next cell. Travel
   routes: a straight line inside the shape; either way along the outline inset by
   `travel_inset` (same ring); or, between different rings (outline ↔ hole), the ring walk
   plus one straight bridge inside the shape. Score = length + 4 × length lying on
   already-sewn cells (visible). Travel stitches are 3 mm long. **Quality rule (PLAN §6.4):**
   a route that would stay visible on top for more than 1 mm, or no route at all, becomes a
   jump (trim if ≥ trim threshold). Underlay fills are sewn before the top, so their travel
   is never penalised (any inside route is fine) and they need no extra trims.
6. **Entry:** the fill starts exactly at the pinned entry (clamped into the shape) and
   travels to the first cell (hidden under the fill). **Exit:** the cell nearest the exit is
   sewn last in the orientation ending nearest it, then a short travel to the exit if it is
   still > 1 mm away (this last travel is on top).
7. No rows at all (shape thinner than the spacing): a run around the outline.

## Contour / spiral fill (`contour.rs`)

- Rings = inward offsets (round joins) of the outline by `k · spacing`, always from the
  original outline; ring 0 lies on the outline pushed out by the fabric pull comp.
- **Spiral** (`spiral = true` and every level is one polygon without holes): ring 0 is sewn
  completely, then each turn blends ring `k` into ring `k+1`
  (`lerp(ring_k(t), match_k+1(t), t)`, matched by forward-only nearest-point search so it
  never jumps across narrow parts), the innermost ring is sewn completely; resampled every
  `stitch_length` keeping corners.
- **Concentric** otherwise: rings sewn as loops in depth-first order of their lineage (parent
  = nearest ring of the previous level), linked by short stitches when they stay inside,
  else jumps. Inner slivers shorter than `max(3 · spacing, 1.5 mm)` are skipped.
- `inward = false` reverses the whole sequence (centre outwards). Entry pins the start for
  inward, exit pins the end for outward contours.

## Applique (`applique.rs`)

Placement run (2.5 mm) around every ring → `Stop` → tack-down zig-zag of width
`tack_down_width` from the outline inwards (one stitch per 1.0 mm) → `Stop` (if `stops`) →
cover satin of width `cover_width` centred on the outline (spacing `cover_spacing × fabric
factor`, fabric pull comp, short stitches, split at 7 mm). Rings are visited nearest-first
from the entry; each stage loops back to its start. Automatic underlay: none (the tack-down
holds the fabric); manual layers are sewn on the cover column right before the cover satin.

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
automatic underlay. `Underlay::Manual { layers }` uses up to 8 layers in order (parameters
clamped: spacing 0.3–20, inset −2–20); on run objects manual layers are ignored.

Layer kinds on **columns**: centre run (ends at the far end), edge run (A forward, B back),
zig-zag (`spacing` per stitch, far end), double zig-zag (there and back, interleaved),
tatami (= zig-zag). The top satin then starts where the underlay ended (direction chosen
accordingly). On **areas**: centre / edge run → run around the inset outline; zig-zag /
tatami → tatami at `top angle + angle_offset_deg`; double zig-zag → two tatami layers
crossed at 90°. Area layers are generated last-to-first so each ends near the start of the
next and the last ends near the top stitches' start.

## Limits and performance

Release mode (`cargo test -p kasnak-stitch --release -- --ignored timing --nocapture`):
150 × 150 mm fill (20 000 stitches) ≈ 6 ms; 140 × 140 mm contour spiral (20 000) ≈ 27 ms warm
(≈ 45 ms cold); 5-point star satin (13 000) ≈ 7 ms. Hard limits: 3 million needle points per
object, 2 million scan rows, 300 000 skeleton cells.

## Visual check

`cargo run -p kasnak-stitch --example preview -- target-stitch/preview` writes one SVG per
stitch type (all test shapes) plus `index.html`;
`... --example preview -- <dir> --png <kind> <shape> [px_per_mm] [x0 y0 x1 y1]` renders one
object to PNG. Outputs stay in `target-stitch/` (never commit them).

## Known gaps / next steps

- Auto satin for **branching** shapes (Y, T, letters drawn as filled outlines with several
  strokes) falls back to scan satin (parallel stitches); splitting the skeleton into
  per-branch columns is the next step.
- Sharp corners in satin lines produce a fan with several penetrations at the inner corner
  (mitigated by short stitches). The text fonts avoid acute corners inside strokes.
- Scan-satin cells are connected by jumps, not by hidden travel (fill has travel routing).
- Fill routing is greedy with one-step lookahead (no global optimisation); travel to a
  pinned exit is sewn on top.
- Spiral contours only for shapes whose offsets never split or have holes; otherwise
  concentric rings.
- Stitch counts per object are not optimised for "lock stitch friendly" ends; the planner
  owns locks.
- All numbers are starting values to be tuned in Phase 9 sew-outs (notably satin spacing
  semantics, short-stitch fractions, travel visibility threshold).
