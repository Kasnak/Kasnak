# Stitches to objects (`kasnak-recognise`, D-118)

A machine file (DST, PES, VP3, JEF, EXP, …) holds only needle points. Imported, it becomes
`Shape::Stitches` objects that can be moved but not resized: scaling stretches the stitches and
their density. `Engine::convert_stitches` reads those needle points and finds what they were
digitized as, so an old design can be resized, recoloured and changed with correct density.

Pure Rust (`crates/kasnak-recognise`, only `kasnak-core` and `kasnak-geom`), so the web edition
has it too. Our own method (clean room, PLAN.md §15.4); no other embroidery program was used.

## What it finds

| found | in the needle points | becomes |
|---|---|---|
| satin column | stitches back and forth across a band, needle points on its two edges | `Shape::Column`: rails, rungs where the stitch angle must be kept, spacing; a fixed angle when every stitch is parallel |
| fill | parallel straight rows of several stitches, back and forth, one cell after another | closed `Shape::Path` (holes included), `FillParams` angle, spacing, stitch length |
| running line | stitches that go on along a line | `Shape::Path`, `RunParams` length (closed when it ends where it began) |
| triple (bean) run | each stitch forward, back and forward | `RunParams` with `repeats = 3` |
| underlay, travel | runs and open zig-zags or rows that stitching sewn after them covers | left out: Kasnak sews its own underlay and connections |
| tie-ins, tie-offs, lone connecting stitches | tiny back-and-forth, a few stitches out and back, single stitches | left out |
| anything else | | kept as stitches (`Shape::Stitches`), so nothing is lost |

## How

1. **Sequences.** The block is split at jumps and trims.
2. **Triple stitches** (a, b, a, b) fold into one stitch sewn three times.
3. **Passes.** Consecutive stitches join while each goes on within 20° of the line so far. Where
   a fill row turns at the edge, the needle point is shared by two rows and lies a little off
   both, so the first and last stitch of a row may be a few degrees off.
4. **Spans.** Four or more passes of at least 0.7 mm that go back and forth side by side (within
   60° of opposite directions, overlapping by half), with at most two short passes (2 mm
   together) between them for the turn at a fill's edge. A span is split where its rows change
   between open and dense (a satin's zig-zag underlay sewn straight into its top stitching).
   Spans denser than 0.2 mm are a line sewn back over itself (running-stitch letters), not a
   satin or fill: their stitches go to the running lines.
5. **Measure each span:** the row gap (each row's position from the median of its needle points;
   for parallel rows the mean over the span), the mean row angle (doubled-angle mean weighted by
   length, between a row's inner points), whether all rows are parallel (within what 0.1 mm
   rounding and a shared turn point up to 0.35 mm off the row explain) and whether rows have
   several stitches.
6. **Classify.** Spacing (twice the row gap, PLAN D-33) above 1.2 mm: an open span, underlay when
   covered, else kept. Parallel rows of several stitches: a fill cell. Rows that turn with the
   band: a satin column. Parallel single stitches: a cell of a fill next to them, or else a satin
   at that fixed angle (a fill needs rows of several stitches).
7. **Satin columns.** Needle points alternate between the rails. Each stitch loses the pull
   compensation Kasnak will add (default 0.2 mm per side plus the fabric's), so the column sews
   where the file did; shortened stitches on the inside of curves (a dip in width against both
   neighbours on the same rail) are left out of the rail. Each stitch's place on the rails is
   known from the sewing order (no nearest-point search, which picks the wrong end where a
   column comes back over its own start), and the two stitches at a point of rail A, which lean
   forward and back by half the spacing, are averaged. **Rungs**: start with the rails' ends
   paired, add the point the pairing between rungs misses most (more than 0.3 mm or 8 % of the
   width along rail B), repeat; at least two, which tell Kasnak which way rail B runs
   (`centre_line`). Spacing is measured, `auto_spacing` off, push compensation 0 (the file's
   column ends already sit where the thread ends).
8. **Fill cells.** In a frame where rows run along x: each row's median y and its extent minus
   the pull compensation; the outline runs along the row ends, half a gap beyond the first and
   last row. Cells sewn one after another (only running lines or left-out pieces between) join
   when their angles differ by at most 2.5°, spacings by at most a third, and they come within
   1.5 row gaps, also through cells sewn later; the union, closed by half a gap, is the fill.
   Stitch length: median of whole stitches inside rows.
9. **Underlay and travel.** A run or open span is left out when 70 % of points every 0.5 mm
   along it lie inside stitching sewn after it, inside the stitching around it when more of it
   follows without a cut (travel over rows already sewn), or inside (or at the edge of) the span
   right before or after it. A few stitches out and back to where they began are a tie-in. The
   cover test samples at most 2,000 points per piece and checks bounding boxes first, so large
   or hostile files stay quick (100,000 stitches: about 15 ms; a zig-zag with 1 km stitches:
   about 25 ms).
10. **Objects.** Rails, outlines and lines are smoothed into curves within 0.1 mm
    (`shaping::simplify`), or kept as the needle points when that fails (too many points, a
    line with no area); an object that still cannot take every piece is not converted, so no
    piece is ever lost. Objects keep the original's thread and transform and get Kasnak's
    other defaults (underlay, locks, …). Fill and fixed satin angles are measured in the
    stitches' own coordinates and turned through the transform, as Kasnak reads them after it.
    Where the file cut the thread between two objects, the first one cuts too
    (`Connector::Trim`). Pieces kept as stitches are split wherever the file's stitching does
    not go on, and get Kasnak's tie-ins and tie-offs. Pins of the original go to the new
    object nearest to them. Guides are not converted.

## Limits

- A running line sewn on top of a fill or satin of the same thread, with more of that thread
  following without a cut, is taken for travel and left out.
- A straight split satin wider than the split width comes back as a fill across the band.
- Open zig-zags that nothing covers, and runs with stitches over 7 mm, stay stitches.
- Satin rings come back as columns that start and end at the same place, not as closed rails.
- Fills that follow curves, radial fills and patterned fills come back as stitches or pieces.

## Tests

- `crates/kasnak-recognise/src/tests.rs`: Kasnak's own objects sewn, rounded to 0.1 mm and read.
- `crates/kasnak-engine/src/tests_recognise.rs`: designs exported to DST and VP3, imported,
  converted and compared with the objects they came from; `measure_round_trips` (ignored) prints
  the table below and, with `KASNAK_D118_OUT=<folder>`, writes pictures.

## Measured (2026-12-18)

22 of Kasnak's own designs (the QA designs in `tests/qa/designs`, the logo, the Pfaff test design),
each exported to DST and to VP3, imported, converted and compared with the objects it was made
from. DST and VP3 give the same results.

| kind | designs | result |
|---|---|---|
| satin | columns, curves, corners, a tight arc, rings, three texts | rails within 0.00–0.14 mm of the originals (median 0.03); text comes back as satin columns only |
| fill | holes, nine holes, circle, ellipse, comb, thin bar, badge | one fill per object, holes kept; outline overlap 0.95–0.998; angle within 0.7°, spacing within 0.01 mm |
| run, triple run | spiral, star, travel plan | lines within 0.01–0.04 mm; the triple run comes back as a triple run |
| whole design | all | thread cover of the converted design against the original 0.92–0.998; 0–25 % of the needle drops left out (underlay, travel, tie-ins) |
| 150 % | all | the converted design sews more stitches, as the original does at that size (text: original 2,916, converted 3,389); a plain stretch keeps the 2,022 of 100 %, with gaps between the stitches |

*Thread cover*: share of 0.25 mm cells the thread covers in both designs (1 = the same). The
converted designs sew Kasnak's current underlay, so needle drops at 100 % differ by −6 % to +55 %.
Fill angle and spacing are those of the original fill a converted fill overlaps most; in the logo
and the Pfaff test design this pairs small fills with a neighbouring fill of another angle (89.7°,
56.7°), while every converted fill there has its original's angle. Rails and runs are compared only
with the original's satin columns and running lines, so the Pfaff test design's text in running
stitch has no meaningful row there. Kept as stitches: one piece of the Pfaff test design (its spiral
fill).

![The logo: original (left) and converted (right)](stitches-to-objects/kasnak-logo-before-after.jpg)

![Text at 150 %: stretched stitches (left), converted (right)](stitches-to-objects/text_multiline-150-stretch-vs-converted.jpg)
