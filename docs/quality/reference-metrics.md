# Reference metrics (D-47, PLAN §13.2b)

Target numbers for "equal to or better than the reference suite", measured from the stitch
output of **three designs digitized by a professional with the reference suite: a goat
illustration, a Halloween motif and an 18 × 20 cm design**, and compared with Kasnak's own
digitization of the goat artwork. Only derived numbers are recorded here; the source files stay
private (PLAN §13.2b). Measured 2026-10-18.

| Label | Design | Size | Colour blocks | Needle drops | Style |
|---|---|---|---|---|---|
| **A** | goat illustration | 92.5 × 118.7 mm | 3 | 15 603 | classic logo: full-density fills + satin borders |
| **B** | Halloween motif | 195.6 × 198.0 mm | 10 | 40 365 | light, layered "sketch" style: open fills, many detail runs |
| **C** | 18 × 20 cm design | 181.0 × 200.0 mm | 7 (6 threads) | 49 702 | large full-density fills, light overlay fills, detail runs |
| K-old | Kasnak, goat, early build (before D-33) | 67.8 × 87.3 mm | 3 | 6 415 | other scale — per-area numbers only |
| K-D33 | Kasnak, goat, after the D-33 density fix (2026-10-17) | 92.7 × 119.5 mm | 3 | 15 615 | |
| **K-now** | the K-D33 objects re-planned with the current engine (2026-10-18) | 92.7 × 119.5 mm | 3 | 15 280 | objects predate wave K2, so satin auto-spacing is off |

A fourth file supplied with the references turned out to be a Kasnak export and was left out.

## Method and uncertainty

- Only the machine stitch stream (VP3) was read, as for D-33. The vendor design files were not
  opened (D-34).
- The stream was segmented automatically: chains between cuts / long moves; zig-zag "legs";
  satin (one stitch per leg, legs not parallel), tatami (parallel rows with a constant interior
  stitch length), turning fill, sparse zig-zag (underlay), runs, beans, lock stitches (needle
  holes revisited at chain ends); underlay = stitching covered by the top stitching that follows
  it in the same chain; hidden travel = stitching between parts that later stitching covers.
- **Spacing follows D-33**: satin = between needle points on the *same rail*; fill = between
  rows sewn in the *same direction* (adjacent rows are half of that). **Satin width = needle-to-
  needle stitch length**, so it includes the reference's pull compensation (typically
  0.2–0.4 mm in total).
- Coordinates in the file are quantised to 0.1 mm: a single gap is uncertain by ±0.07 mm;
  medians over windows of 4 same-rail steps are good to about ±0.02 mm.
- The classifier is heuristic. Satin vs. narrow turning fill and the attribution of an underlay
  to its object are the weakest steps (a few % of regions); values below come from consistent
  subsets and were checked visually on close-ups.
- Three designs in two styles are a small sample. Style-dependent values (density of light
  fills, satin spacing curve) are given as ranges per design, not as one number.
- Angles use Kasnak's convention (0° horizontal, positive clockwise on screen).

Confidence tags: **H** = consistent across designs / many samples; **M** = one design or
noisy; **L** = few samples or interpretation needed. The measuring scripts are throwaway tools
kept outside the repository with the private files; re-measure when more reference designs
arrive.

## 1. Production totals

Time = Kasnak's home-machine model (`kasnak-engine` stats: 650 stitches/min, 0.2 s + 80 mm/s
per move, 6 s per cut, 45 s per colour change). The reference writes connectors either as a
**cut code + one plain move** (short) or as a **long move without a cut code** (long, always
with locks on both sides — almost certainly cut by the machine's jump trim or the operator).
Sewing time: the first value counts only cut codes, the second also counts every locked long
move as a cut.

| | A | B | C | K-D33 | K-now |
|---|---|---|---|---|---|
| Needle drops | 15 603 | 40 365 | 49 702 | 15 615 | 15 280 |
| Needle drops / cm² of covered area | 220 | 250 | 210 | 219 | 214 |
| Colour changes / stops | 2 / 0 | 9 / 0 | 6 / 0 | 2 / 0 | 2 / 0 |
| Connectors inside colour blocks | **18** | 47 | 15 | **47** | **18** |
| — cut code + plain move (length) | 8 (4.3–10.2 mm) | 20 (4.0–13.2) | 7 (4.0–12.3) | 46 cuts (2.2–65.2) | 17 cuts (6.2–72.6) |
| — long move, locked, no cut code | 9 (16.3–53.4) | 25 (16.6–159) | 7 (15.5–35.8) | – | – |
| — plain stitch 12–15 mm, locked, no cut code | 1 | 2 | 1 | – | – |
| — uncut jump | – | – | – | 1 (0.2 mm) | 1 (1.9 mm) |
| Connectors per colour block | 6 / 0 / 12 | 0–12 (median 3) | 0–8 | 6 / 8 / 33 | 1 / 3 / 14 |
| Cut code before a colour change / at the end | no | no | no | yes (+3) | yes (+3) |
| Sewing time (min) | 26.4 / 27.3 | 71.5 / 74.0 | 81.8 / 82.5 | 30.5 | **26.9** |

Stitch mix (share of needle drops):

| | satin | fill | underlay | travel | detail runs | locks |
|---|---|---|---|---|---|---|
| A | 28 % | 52 % | 16 % | 3 % | 0 % | 1 % |
| B | 2 % | 50 % | 1 % | 3 % | 44 % | 1 % |
| C | 0.2 % | 76 % | 11 % | 1.5 % | 11 % | 0.3 % |
| K-now | 29 % | 57 % | 5 % | 8 % | 0 % | 1 % |

(The underlay / travel split of K-now is uncertain; their sum, 13.5 %, compares with 19 % in A.)

## 2. Satin

### 2.1 Width → spacing (target curve for satin auto-spacing, EF-09)

Same-rail spacing (mm), median [IQR] (n = stitch windows), near-straight column parts (inner /
outer rail spacing ≥ 0.8). Curved parts give the same medians at the centre line.

| Width (stitch length) | A | B | K-now (fixed 0.40) | Kasnak `AUTO_SPACING` today (0.40 × factor) | **Target** |
|---|---|---|---|---|---|
| ≤ 1 mm | 0.45 (n 3) | – | 0.40 | 0.30 | **0.45** |
| 1–2 | 0.44 [0.42–0.45] (71) | – | 0.40 | 0.30–0.33 | **0.44** |
| 2–3 | 0.40 [0.39–0.41] (386) | – | 0.40 | 0.33–0.36 | **0.40** |
| 3–4 | 0.37 [0.36–0.38] (1473) | 0.38 [0.37–0.39] (69) | 0.40 | 0.36–0.40 | **0.37** |
| 4–5 | 0.36 [0.36–0.37] (586) | 0.39 [0.38–0.41] (75) | 0.40 | 0.40–0.43 | **0.36** |
| 5–6 | 0.33 [0.33–0.33] (27) | 0.40 [0.38–0.42] (102) | 0.40 | 0.43–0.46 | **0.34** |
| 6–8 | 0.32 [0.31–0.32] (24) | 0.40 [0.40–0.41] (30) | 0.40 | 0.46–0.50 | **0.32** |
| 8–10 (split satin) | 0.31 [0.30–0.31] (141) | – | 0.40 | 0.50–0.52 | **0.31** |
| > 10 (split satin) | 0.31 [0.31–0.31] (26) | – | – | 0.52 | **0.31** |

- In A the spacing follows the width **inside single tapered columns** (e.g. one column:
  1 mm 0.45 → 2 mm 0.42 → 3 mm 0.38 → 4 mm 0.36 → 5 mm 0.33 → 6 mm 0.32), so this is an
  automatic width rule, not per-object settings. **Narrow columns are sewn more open, wide
  columns denser.** Fit: `s(w) = clamp(0.47 − 0.027·w, 0.31, 0.45)` mm. (H for 1–5 mm, M above.)
- B's satins (3–7 mm) are flat at 0.38–0.40 — the upper edge of the target range. C has no real
  satin (narrow areas are turning fills).
- Kasnak's current `AUTO_SPACING` table (new objects, default on) runs the **opposite way**:
  its spacing is 25–30 % smaller than the reference at 1–2 mm and up to 65 % larger at 8–10 mm.
- Adjacent stitches (zig-zag) are half the same-rail value (A: 0.16–0.22 mm). On near-straight
  parts the outer rail runs 5–10 % above the centre value; on curved parts (inner / outer rail
  spacing < 0.8) 18–25 % (outer / centre median 1.23 in A, 1.25 in B; corrected 2026-10-19, see
  §11).

### 2.2 Split satin

| | A | K-now |
|---|---|---|
| Longest unsplit stitch | 7.03 mm (6.5–7.0 mm: 2 of 42 split; 7.0–7.5: 52 of 55; ≥ 7.5: all) | 7.04 mm |
| Pieces | 2 (372 of 374 stitches up to 11.8 mm) | 2 and 3 alternately (96 / 94) |
| Longest piece | 6.9 mm (median 4.8) | 5.2 mm (median 4.0) |
| Split position | 37–48 % of the stitch (median 43 %), cycling through ~3 positions | 50 %, or 25 % + 75 % |

Threshold equal (7.0 mm, H). The reference almost never adds a third piece below 12 mm (2 of
374 stitches) and staggers the split point instead (M).

### 2.3 Short stitches, corners, column ends

- **Short stitches** only on the inner rail of tight curves: A uses them at 16 % of inner-rail
  points where inner / outer spacing < 0.5, 8 % at 0.5–0.7, none above (0.9 % of all rail
  points); B 35 % / 9 % / 0 (2 % on straight parts). The shortened stitch reaches
  **79 % [76–83 %]** of the full stitch (A and B). K-now: 3.7 % of rail points
  (6 % / 19 % / 5 % / 2 % straight), depth **59 %**. (M)
- **Corners**: at sharp inner corners the reference spreads the inner needle points over 2–3
  depths (alternating short stitches) instead of converging into one hole; a hole is reused at
  most twice (A: 13 pivots, B: 29, 2 penetrations, rarely 3–4). No mitred or capped corners were
  identified. (L — few sharp satin corners in the sample)
- **Column ends** taper down to 0.5–1 mm stitches; the narrow end keeps the open spacing of
  §2.1. (M)

## 3. Fill (tatami)

| | A | B (light style) | C | K-now |
|---|---|---|---|---|
| Adjacent row spacing, median [IQR] | 0.205 [0.17–0.23] | 0.54 [0.44–0.62] | 0.217 [0.17–0.23] | 0.200 [0.19–0.21] |
| Same-direction row spacing | 0.39 [0.37–0.43] | 1.02 [0.99–1.21] | 0.395 [0.36–0.44] | 0.40 [0.39–0.41] |
| Fill stitches in regions at 0.16–0.25 mm adjacent | 99 % | 1 % (50 % at 0.45–0.55) | 91 % (6 % at 0.40) | 98 % |
| Stitch length (fitted) | 3.99 (3.93–4.00) | 3.78 (3.7–3.8) | 4.00 (3.93–4.01) | 4.00 |
| Row-to-row needle offset | ¼ stitch per row (100 % of row pairs) | ¼ (96 %) | ¼ (98 %) | ¼ (99 %) |
| Same-direction rows | ½ stitch (99 %) | ½ (96 %) | ½ (95 %) | ½ (94 %) |
| Randomness | none (in-row grid coherence 1.00) | none | none | none |
| Angles | 18 of 19 regions at 120° | spread 0–175°, many turning fills | 32 of 54 at 115–125°, rest at 5–20°, 65°, 145–175° | 45° |
| Row first / last stitch: min, p05, median | 0.36, 0.40, 1.9 / 0.32, 0.42, 1.9 | 0.32, 0.45, 1.8 / 0.32, 0.41, 1.7 | 0.32, 0.40, 1.9 / 0.30, 0.40, 1.7 | 0.30, 0.40, 2.7 / 0.30, 0.41, 2.8 |
| Shortest row (min, p05) | 0.50, 3.5 | 0.32, 2.8 | 0.42, 2.8 | 0.54, 3.9 |
| Fill rows reach under a later satin border by | 0.92 [0.79–1.11] | 0.75 [0.52–1.09] | – | 1.50 [1.34–1.65] |

- **Full-density fills equal D-33 and Kasnak's defaults** (adjacent 0.20, same direction 0.40,
  length 4.0, offset ¼ = stagger 4, no randomness). (H)
- Light / overlay fills: B is sewn at 0.45–0.60 adjacent (0.9–1.2 same direction) throughout;
  C uses 0.40 adjacent for fills laid on top of other fills. (H for "lighter when layered", M for
  the value)
- About two thirds of B's fill stitches are turning fills or narrow zig-zag fills (row direction
  follows the shape; adjacent 0.47 mm). A and C use them only in narrow parts (4–7 % of their
  fill stitches, 0.20–0.26 adjacent).
- Row ends: no length limit beyond ≈ 0.3–0.4 mm in either (H). Pull-out against the outline
  cannot be measured without the outlines; the overlap under a later border is the measurable
  substitute (fill-to-border overlap: reference 0.9 mm, Kasnak 1.5 mm, M).

## 4. Underlay

### 4.1 Under satin

| Column width (median of the column) | A (objects) | B | K-now |
|---|---|---|---|
| < 3 mm | no usable samples | – | – |
| 3–4.6 mm | edge run (8 of 9; 1 none) | edge run (2 of 2) | edge run; one 3.5 mm column edge run + zig-zag |
| 4.6–7 mm | no samples | – | edge run + zig-zag (5.3 mm) |
| ≈ 7 mm (split satin) | edge run + zig-zag (2 of 2) | – | – |

| Parameter | Reference (A) | K-now |
|---|---|---|
| Edge run stitch length | 2.15 mm (n 12) | 1.98 |
| Edge run inset from the top stitch ends | 0.50 [0.49–0.52] mm | 0.58 |
| Zig-zag, per stitch (adjacent) | 1.21–1.24 mm | 1.68–1.80 |
| Zig-zag inset from the top stitch ends | 0.41–0.47 mm | 0.62–0.81 |
| Zig-zag stitch length | legs split into pieces of ~3.7 mm | 1.9–4.4 |

Edge-run underlay: equal (H). Zig-zag: the reference is ~40 % denser and wider (M; two columns).

### 4.2 Under fill

| Parameter | Reference (A, C) | Kasnak (Standard fabric) |
|---|---|---|
| Layers, in sewing order | edge run → zig-zag rows → top (cells linked by hidden travel) | tatami rows → top |
| Full-density fills with underlay | A 9 of 11 objects, C 9 of 11 | auto for every fill ≥ 4 mm², ≥ 1.5 mm thick |
| Edge run | 1.9–2.0 mm stitches, 0.50–0.58 mm inside the top's row ends | none |
| Row spacing (adjacent) | 1.45 mm (typ. 1.3–1.55) | 2.5 mm (doc), 1.2–2.2 measured |
| Row stitch length | 5.0–5.6 mm (rows split evenly, ≤ 5.8) | 3.0 mm |
| Row angle relative to the top | **0°** (21 of 29 row sets within 4°; rest 12–68°) | +90° |
| Row turns | true zig-zag: each row runs edge to edge offset by the spacing (consecutive rows 2–19° apart, no step along the outline) | tatami rows of the fill algorithm |
| Light / layered fills | mostly none (B: 74 of 88 none, 12 edge run only; C: 7 of 12 none) | same rule as full fills |
| Underlay share of needle drops | A 16 %, C 11 % | K-now ~5 % (+ travel) |

(Parallel rows were confirmed visually on A. M — measured on A and C only; B has almost no fill
underlay.)

## 5. Lock stitches

| | A | B | C | Kasnak (K-D33, K-now) |
|---|---|---|---|---|
| Tie-in after every cut / long move / colour change | 19 of 20 | 56 of 56 | 21 of 21 | all |
| Tie-in shape | **2 forward + 2 back** along the object's path, ending on the start point; the path then re-sews the same holes | same | same | back-and-forth A–anchor–A |
| Tie-in step / extent | 0.82 / **1.5 mm** (steps 0.4–1.0) | 0.81 / 1.4 | 0.94 / **1.9** | 0.71 / 0.71 |
| Tie-off before every connector | 21 of 21 | 56 of 57 | 22 of 22 | all |
| Tie-off shape | **1 back + 1 forward** (sometimes 3 stitches) | 2 back + 2 forward | 1 back + 1 forward | back-and-forth, 3 stitches |
| Tie-off step / extent | 0.5 / 0.5 mm | 0.8 / 1.4 | 0.5 / 0.5 | 0.71 / 0.71 |
| Zero-length stitch right before a cut code | 8 of 8 | 0 of 20 | 7 of 7 | 0 |

Locks everywhere: equal (H). Shapes differ: the reference ties in longer (two separate holes
1–2 mm along the path) and, in two of three designs, ties off smaller (one 0.5 mm stitch out and
back). (H for the shapes, M for the exact lengths)

## 6. Connectors, trims, travel

- **Every connector between objects is locked on both sides**; there is no visible (uncut,
  unlocked) travel in A or C. (H)
- Short connectors: **cut code + one plain move of 4.0–13.2 mm**. Longer ones: a single long
  move of 15.5–159 mm (never split). Four connectors of 12–15 mm are plain stitches with locks
  and no cut code. Shortest connector with a cut code: **4.0 mm** (three designs). Whether long
  moves are cut automatically is not visible in the file. (H for the pattern, L for the cut
  semantics of long moves)
- **Hidden travel** under unsewn parts of the same object (no cut): A 16 routes (straight
  distance median 12 mm, max 80 mm), C 33 (median 23 mm, max 127 mm); K-now 28 (median 11 mm,
  max 55 mm), K-D33 4. (H)
- Travel-run stitch length: A 2.2 mm (p90 3.0), C 2.26 (p90 2.5), B 1.7 (p90 2.8); K-now 2.26
  (p90 3.0), K-D33 2.97. (H)
- Locked connectors per colour block: A 6 / 0 / 12, B median 3 (max 12), C max 8. No cut code
  before a colour change.
- Jump (long move) lengths inside colour blocks: A median 21 mm, B 44 mm, C 18 mm.

## 7. Runs, beans, stitch-length limits

| | A | B | C | K-now |
|---|---|---|---|---|
| Detail (visible) run stitch | – (none) | 1.50 mm (p90 1.80) | 1.56 (p90 1.89) | default 2.5 |
| Detail-run holes reused (out-and-back along branches instead of cuts) | – | 26 % | 23 % | – |
| Underlay run stitch | 2.14 | 1.05 (small objects) | 2.0 | 2.05 |
| Bean stitch | none | ≤ 6 stitches | ≤ 2 | – |
| Stitch length p01 / median / p99 (no connectors, no locks) | 0.40 / 3.89 / 5.75 | 0.36 / 1.63 / 4.25 | 0.40 / 3.94 / 5.69 | 0.40 / 3.75 / 5.87 |
| Shortest / longest stitch | 0.14 / 7.03 | 0.30 / 6.55 | 0.10 / 7.03 | 0.22 / 7.04 |

## 8. Goat: reference vs Kasnak — gaps

| Measure | Reference (A) | K-D33 | K-now | Verdict for Kasnak |
|---|---|---|---|---|
| Needle drops | 15 603 | 15 615 | 15 280 | equal (−2 %) |
| Locked connectors in blocks | 18 (8 with cut code) | 47 cuts | 18 (17 cuts) | **K-now equal**; K-D33 was 2.6× worse |
| Cut codes in total | 8 (+9 locked long moves) | 49 | 20 | equal; Kasnak adds one before each colour change (+18 s) |
| Sewing time | 26.4–27.3 min | 30.5 | 26.9 | equal |
| Fill density / length / offset | 0.20 adj · 4.0 · ¼ | same | same | equal |
| Satin spacing vs width | 0.44 (1–2 mm) → 0.31 (≥ 8 mm) | 0.40 flat | 0.40 flat | **worse**: 10 % too dense at 1–2 mm, 8–11 % too open at 3–5 mm, 29 % too open on split satin; the new-object auto table makes it worse |
| Split satin | 2 pieces, staggered 37–48 % | 2 / 3 pieces at 50 % / 25–75 % | same | slightly worse (extra penetrations in the column centre) |
| Short stitches | 0.9 % of rail points, 79 % depth | 3.7 %, 59 % | same | worse (more and deeper notches on inner curves) |
| Satin edge-run underlay | 2.15 mm, 0.50 mm in | 1.98, 0.58 | same | equal |
| Satin zig-zag underlay | 1.2 mm per stitch, 0.45 mm in | 1.7–1.8, 0.6–0.8 | same | worse (lighter) |
| Fill underlay | edge run + rows at 0°, 1.45 mm, 5.5 mm stitches | rows at +90°, 2.5 mm, 3.0 mm, no edge run | same | worse / different (lighter, no edge run); sew-out needed for the angle |
| Underlay + travel share | 19 % | 12 % | 13.5 % | lighter foundation than the reference |
| Tie-in | 4 stitches, extent 1.5 mm | 3 × 0.7 mm | same | worse (short) |
| Tie-off | 2 stitches × 0.5 mm | 3 × 0.7 mm | same | worse (bulkier knot) |
| Fill under border | 0.9 mm | 1.5 mm | 1.5 mm | slightly worse (extra bulk under the border) |
| Hidden travel | up to 80 mm | 4 routes | up to 55 mm | equal |
| Travel stitch | 2.2 mm | 3.0 | 2.26 | equal now |
| Fill angle | 120° | 45° | 45° | style only |

K-old (other scale, before D-33): fills at 0.40 adjacent (0.80 same direction), length 3.5,
satin 0.80 same rail, 166 needle drops / cm², 36 uncut jumps — superseded by D-33.

## 9. Recommended defaults

**Stitch team** (`kasnak-stitch`, `kasnak-core` params):

1. **Satin auto-spacing (EF-09)**: replace `AUTO_SPACING` with the reference curve. As factors
   of the default 0.40 at the column width: `(1.0, 1.12), (1.5, 1.10), (2.5, 1.00), (3.5, 0.93),
   (4.5, 0.90), (5.5, 0.83), (7.0, 0.80), (9.0, 0.78)`, held at the ends — i.e. 0.45 → 0.31 mm
   same rail; or `clamp(0.47 − 0.027·w, 0.31, 0.45)`. The reference widths include pull
   compensation: evaluate at the stitch length, or shift the table ~0.3 mm narrower if it keeps
   using rail width. Keep fixed spacing for old files (as now).
2. **Split satin**: keep 7.0 mm; always `ceil(len / 7)` pieces; stagger the split point in a
   3-step cycle between ~37 % and ~48 % of the stitch (alternating from each side) instead of
   the 50 % / 25–75 % pattern.
3. **Short stitches**: stop the shortened stitch at **0.78** (was 0.60) of the stitch; trigger
   only where inner / outer rail spacing < ~0.6.
4. **Satin underlay (Standard)**: keep edge run (2.0 mm, inset 0.35 mm from the rails ≈ 0.5 from
   the needle points) and the > 4 mm rule for adding a zig-zag (the reference shows edge run
   only up to 4.6 mm and edge run + zig-zag at 7 mm; nothing was measured in between); zig-zag
   at **1.2–1.3 mm per stitch** (was 2.0), inset **0.25 mm** from the rails (≈ 0.45 from the
   needle points), legs split at ≤ 4 mm.
5. **Fill underlay (Standard)**: add an **edge run** (2.0 mm stitches, inset 0.5 mm) before the
   rows; rows at **1.5 mm** adjacent spacing, **5.5 mm** stitch length (≤ machine maximum),
   linked as a zig-zag. Angle offset: the reference uses **0°**; switch from +90° only after a
   sew-out A/B on the main fabrics (§13.3).
6. **Light fills**: no automatic tatami underlay when the fill spacing is ≥ 2× the default
   (0.8 mm same direction); at most an edge run.
7. **Fill**: keep spacing 0.40, length 4.0, stagger 4, randomness 0, `min_segment` 0.5. Fill
   travel stitch 3.0 → **2.5 mm**.
8. **Runs**: default run length for detail lines **2.0 mm** (reference 1.5–1.9 on curved detail
   lines).

**Planning team** (`kasnak-plan`):

9. **Locks**: separate tie-in and tie-off settings. Tie-in = "run-back" lock: **2 steps of
   1.0 mm forward along the path and back to the start** (4 stitches; shorter steps when the
   first segment is short, as the reference does with 0.4–0.5 mm). Tie-off = **one 0.5 mm
   stitch back along the path and forward** (2 stitches). Optional VP3 detail: a zero-length
   stitch right before the cut code (two of three references do this).
10. **Connectors**: the current hidden-travel planner reaches the reference (18 locked
    connectors on the goat, every one locked). Keep the 2.0 mm trim threshold (the reference
    never leaves visible travel; its shortest cut is 4.0 mm). Detail runs: prefer
    out-and-back over the same holes along branches to a cut (reference reuses 23–26 % of holes).
11. Cut before a colour change: the reference never writes one; dropping it saves ~6 s per
    colour change in the time model — check the owner's machine first (machine-dependent).

**Auto-digitize** (`kasnak-image`): fill-to-border overlap **0.9 mm** (now 1.5 mm).

## 10. Confidence summary

| Number | Confidence |
|---|---|
| Fill density 0.20 / 0.40, length 4.0, offset ¼, no randomness | H (two designs, thousands of rows; matches D-33) |
| Satin spacing curve 1–5 mm | H for design A (also inside single columns); B is flat 0.38–0.40, so the curve is one digitizer's setting |
| Satin spacing ≥ 6 mm | M (split satin from two columns) |
| Split threshold 7.0 mm, 2 pieces | H; stagger pattern M |
| Lock shapes (tie-in 2+2, tie-off 1+1 / 2+2) | H; lengths M |
| Connector pattern, locks on every connector, hidden travel | H; cut semantics of long moves L |
| Satin edge-run underlay 2.1 mm / 0.5 mm | H |
| Satin zig-zag 1.2 mm, inset 0.45 | M (two wide columns) |
| Fill underlay edge run + rows 1.45 mm / 5.5 mm | M; row angle 0° M–L |
| Short stitches 79 % depth | M (46 points) |
| Fill-to-border overlap 0.9 mm | M (one design) |
| Corner handling | L |
| Light / layered fill densities | M (style-dependent by nature) |

## 11. Benchmark after defaults v2 (2026-10-19)

Kasnak re-measured against reference A with the same method, after defaults v2 (PLAN D-48) and
the 0.9 mm fill-to-border overlap in auto-digitize. CLI: debug build of the K2 / D-48 engine
(built 2026-10-18 22:22); its v1 output of the K-now design is byte-identical to K-now, so v1
designs still sew exactly as before.

| Label | What was stitched |
|---|---|
| K-now | the goat design of §8 (`defaults_version` 1), unchanged |
| **K-v2u** | the same design after "Update to current defaults": only `settings.defaults_version` 1 → 2 (the update action changes nothing else; object parameters keep their stored v1 values) |
| **K-v2** | as K-v2u plus, on every object, the parameters a new object gets: `auto_spacing: true` on all 19 satins and the v2 locks (`run_back` 1.0 mm × 2, tie-off `back_and_forth` 0.5 mm × 2) on all 30 objects. A variant that also set automatic push compensation and `travel_length` 2.5 differed by < 0.3 % in every number. |
| **K-dig** | the goat artwork auto-digitized now with default options except `--width 92.5` (the reference's width; a new design, so all v2 defaults and the 0.9 mm overlap) |
| K-dig80 | the same with all default options (80 mm wide), for per-area numbers and the overlap |

The satin shapes of K-dig are the same as those of K-now (same source, same scale); its fills
differ by the new overlap.

### 11.1 Production efficiency (time model of §1)

| | A | K-now | K-v2u | K-v2 | **K-dig** | K-dig80 |
|---|---|---|---|---|---|---|
| Size (mm) | 92.5 × 118.7 | 92.7 × 119.5 | 92.7 × 119.5 | 92.7 × 119.5 | 92.5 × 119.4 | 79.9 × 103.3 |
| Needle drops | 15 603 | 15 280 | 16 172 | 16 688 | **15 525** | 12 373 |
| Needle drops / cm² covered | 220 | 214 | 227 | 234 | 218 | 230 |
| Colour changes | 2 | 2 | 2 | 2 | 2 | 2 |
| Connectors inside blocks (all locked) | 18 | 18 | 20 | 20 | **17** | 15 |
| Cut codes in total | 8 (+ 9 locked long moves, 1 plain) | 20 | 22 | 22 | 20 | 18 |
| Sewing time (min) | 26.4 / 27.3 | 26.9 | 28.5 | 29.3 | **27.3** | 22.2 |
| Underlay + travel share | 19 % | 13.5 % | 16.4 % | 16.0 % | 16.7 % | 16.7 % |

Kasnak's cut codes include one before each colour change and at the end (3; kept on purpose by
D-48). The old goat shapes carry the old 1.5 mm overlap, so v2's heavier underlay makes K-v2u /
K-v2 3.6–7 % heavier than the reference; re-digitized (K-dig) the totals match.

### 11.2 Sew-out quality

Satin same-rail spacing (mm), median, near-straight parts, n in brackets:

| Width | A | K-now | K-v2u | K-v2 | K-dig |
|---|---|---|---|---|---|
| ≤ 1 | 0.45 (3) | 0.40 | 0.40 | 0.41 (2) | 0.41 (2) |
| 1–2 | 0.44 (71) | 0.40 | 0.40 | 0.43 (80) | 0.43 (78) |
| 2–3 | 0.40 (386) | 0.40 | 0.40 | 0.39 (247) | 0.39 (242) |
| 3–4 | 0.37 (1473) | 0.40 | 0.40 | 0.37 (1541) | 0.37 (1544) |
| 4–5 | 0.36 (586) | 0.40 | 0.40 | 0.36 (345) | 0.36 (355) |
| 5–6 | 0.33 (27) | 0.40 | 0.40 | 0.33 (76) | 0.33 (64) |
| 6–8 | 0.32 (24) | 0.40 | 0.39 | 0.32 (70) | 0.32 (83) |
| 8–10 | 0.31 (141) | 0.40 (3) | 0.39 (10) | 0.27 (24) | 0.25 [0.16–0.29] (23) |

- **1–8 mm: within ±0.01 mm of the reference** (K-v2, K-dig). Curved 3–6 mm parts also match:
  centre 0.34, outer 0.42, inner 0.26–0.27 mm, outer / centre 1.25 (A 0.36 / 0.44 / 0.27,
  1.23; B 0.34 / 0.42 / 0.27, 1.25).
- **≥ 6 mm: denser.** 82 % of K-dig's wide satin lies in tight turns (median inner / outer
  0.51), against 56 % in gentler turns in A (0.70): the outer rail matches (0.36 mm), but the
  centre falls to 0.26 (A 0.30) and the inner rail to 0.19 (A 0.25). The reference digitizer
  uses tatami for wide turning areas; Kasnak's auto-digitize makes 6–10 mm satin columns there
  (the CLI warns "satin up to 10.2 mm wide"). The spacing rule itself behaves like the
  reference at equal curvature (previous bullet).
- K-v2u keeps fixed 0.40 spacing and the v1 locks: "Update to current defaults" does not
  switch the per-object parameters.

| Measure | A | K-now | K-v2 / K-dig | Verdict |
|---|---|---|---|---|
| Split satin | > 7.0 mm, 2 pieces, split at 37 / 43 / 48 % (p10 / p50 / p90), longest piece 6.9 mm | 2 / 3 pieces at 50 % / 25–75 % | > 6.9 mm, 2 pieces (519 of 521), 37 / 42 / 48 %, longest piece 6.9 mm | ✓ |
| Short stitches: depth | 79 % | 59 % | 77 % | ✓ |
| Short stitches: share of inner points, by inner / outer < 0.5 / 0.5–0.7 / 0.7–0.85 / straight | 16 / 8 / 0 / 0 % (B 35 / 9 / 0 / 2 %) | 6 / 19 / 5 / 2 % | 27 / 9–10 / 2 / 0 % | ✓ (within A–B) |
| Satin edge-run underlay | 2.15 mm stitches, 0.50 mm in | 1.98, 0.58 | 1.98–1.99, 0.57–0.58 | ✓ |
| Satin zig-zag underlay (≈ 6–7 mm columns) | 1.21–1.24 mm per stitch, 0.41–0.47 mm in, ~3.7 mm pieces | 1.68–1.80, 0.6–0.8 | 0.96–1.33, ~0.5 in, 2.8–3.2 mm pieces | ✓ |
| Fill underlay: layers | edge run → rows | rows | edge run → rows | ✓ |
| Fill underlay rows | 1.45 mm, 5.0–5.6 mm stitches, 0° to the top | 1.6–1.9, 3.0, +90° | 1.45–1.52, 5.4–5.5, +90° | ✓ spacing and length; ✗ angle (kept by D-48 until a sew-out) |
| Fill underlay edge run: distance inside the top's row ends | 0.50 mm | – | 0.9–1.0 mm | ✗ 0.4–0.5 mm too far in |
| Locks: tie-in | 2 forward + 2 back, step 0.82–0.94, extent 1.5–1.9 mm | 3 × 0.71 | 2 forward + 2 back, step 0.92, extent 1.91 | ✓ (K-v2u ✗: keeps v1) |
| Locks: tie-off | 1 back + 1 forward, 0.5 mm | 3 × 0.71 | 1 back + 1 forward, 0.50 mm | ✓ (K-v2u ✗) |
| Zero-length stitch before a cut code | 8 of 8 (B: 0 of 20) | no | no | optional |
| Fill density / length / offset | 0.205 / 0.39, 4.0, ¼ | 0.200 / 0.40, 4.0, ¼ | 0.200 / 0.40, 4.0, ¼ | ✓ |
| Fill rows under a later satin border | 0.92 [0.79–1.11] mm | 1.50 [1.34–1.65] | K-dig 1.05 [1.00–1.11] (K-dig80 the same); K-v2 1.51 (old shapes) | ✓ within the reference IQR, median 0.13 mm high |
| Travel | none on bare fabric; 2.2 mm stitches | same; 2.26 | none on bare fabric (2 routes lie half on already sewn fill of the same colour); 2.0 mm (p90 2.7) | ✓ |
| Longest stitch | 7.03 | 7.04 | 6.87 (machine maximum − 0.15) | ✓ |

### 11.3 Verdict per D-47 axis (new designs, K-dig vs A)

| Axis | Item | Verdict | Gap |
|---|---|---|---|
| Production | needle drops | ✓ | −0.5 % |
| Production | locked connectors / cut codes | ✓ | 17 vs 18 connectors; +3 cuts at colour changes and the end (deliberate) |
| Production | colour changes | ✓ | equal |
| Production | sewing time | ✓ | 27.3 vs 26.4–27.3 min |
| Production | old designs after "Update to current defaults" (K-v2u) | ✗ | +3.6 % stitches, +2 connectors, +4–8 % time (old 1.5 mm overlap shapes + heavier v2 underlay) |
| Quality | fill density, length, offsets | ✓ | – |
| Quality | satin spacing 1–8 mm | ✓ | ±0.01 mm |
| Quality | wide satin ≥ 8 mm (auto-digitized) | ✗ | centre 0.25–0.27 vs 0.31 mm (≈ 20 % denser); inner rail of wide turns 0.19 vs 0.25 mm |
| Quality | split satin, short stitches | ✓ | – |
| Quality | satin underlay | ✓ | – |
| Quality | fill underlay | ✗ (partly) | angle +90° vs 0° (sew-out pending, D-48); edge run 0.4–0.5 mm further inside |
| Quality | locks | ✓ | – (K-v2u ✗) |
| Quality | fill-to-border overlap | ✓ | 1.05 vs 0.92 mm (within the reference IQR) |
| Quality | travel | ✓ | – |

### 11.4 Remaining gaps and suggested fixes

1. **Wide satin in tight turns (auto-digitize)**: use a turning fill (or split the column) for
   columns wider than ~7 mm whose inner / outer rail ratio drops below ~0.6, as the reference
   digitizer does; failing that, thin the inner rail of wide columns (drop every other inner
   point where the inner spacing falls below ~0.22 mm). Owner: image team first, then stitch
   team.
2. **"Update to current defaults" is partial**: it should also set the D-45 / D-48 object
   parameters to the new defaults (satin `auto_spacing`, automatic push compensation, v2
   locks) — or offer that as an explicit option — otherwise updated designs keep fixed 0.40
   satin spacing and 0.7 mm × 3 locks. Owner: tools / core.
3. **Fill edge-run underlay**: inset ≈ 0.1 mm from the outline (`FILL_EDGE_V2` 0.5 → ~0.1), so
   that with the fill's pull compensation it lies ≈ 0.5 mm inside the stitched row ends like
   the reference. Owner: stitch team.
4. **Fill-to-border overlap**: measured 1.05 mm for a 0.9 mm target; reduce the growth under
   borders by ~0.15 mm (0.7 → 0.55 mm before pull compensation). Minor. Owner: image team.
5. **Fill underlay angle** (+90° vs 0°) and the **cut before a colour change**: unchanged by
   decision (D-48); settle them with the §13.3 sew-out.

Confidence: production numbers H; satin 1–8 mm H; wide-satin finding M (23 straight samples;
the cause is confirmed by splitting the samples by curvature); underlay parameters M;
overlap M.

## 12. Re-benchmark after the fixes (2026-10-19)

The fixes from §11.4 were measured again with the same method: wide tight satin handling in
the stitch generator (thinning of crowded inner points, outer rail up to 1.25 × the centre,
fill edge-run underlay 0.1 mm from the outline), wide satin columns in tight turns replaced by
fill in auto-digitize (fill reach under borders 0.55 mm), and the full "Update to current
defaults" (D-53). CLI: release build of the current tree (2026-10-19 02:48). Its v1 output of
the K-now design is still byte-identical to K-now.

| Label | What was stitched |
|---|---|
| **K-dig** | the goat artwork auto-digitized at 92.5 mm (as in §11) |
| **K-v2u** | the K-now goat design upgraded by the D-53 rules: 19 satins at fixed 0.4 spacing → `auto_spacing`, push compensation 0 → automatic; 30 objects with the old 0.7 mm × 3 locks → run-back 1.0 mm × 2 + tie-off 0.5 mm × 2; `defaults_version` 2. The shapes are the old ones (1.5 mm overlap, wide satin in tight turns). |
| K-dig80 | auto-digitized with all default options (80 mm) |

### 12.1 Production efficiency (time model of §1)

| | A | K-dig §11 | **K-dig now** | **K-v2u now** | K-dig80 now |
|---|---|---|---|---|---|
| Needle drops | 15 603 | 15 525 | **14 951** | 16 435 | 12 166 |
| Needle drops / cm² covered | 220 | 218 | 210 | 230 | 227 |
| Colour changes | 2 | 2 | 2 | 2 | 2 |
| Connectors inside blocks (all locked) | 18 | 17 | **33** | 20 | 24 |
| Cut codes in total | 8 (+ 9 locked long moves, 1 plain) | 20 | 36 | 22 | 27 |
| Sewing time (min) | 26.4 / 27.3 | 27.3 | **28.2** | 28.9 | 22.9 |
| Satin share of needle drops | 28 % | 34 % | 26 % | 31 % | – |
| Underlay + travel share | 19 % | 16.7 % | 16.9 % | 16.4 % | – |

K-dig lost 4 % of its stitches, but its connectors almost doubled. Nearly all of the increase
is in the colour block of the outline satins: 15 → 27 connectors (median connector ≈ 30 mm, longest
109 mm). The cuts at the wide turns split those columns into more pieces and the covering fills
are separate objects; the longest hidden travel fell from 46 to 21 mm. K-v2u keeps the old shapes,
so it stays 5 % heavier than the reference.

### 12.2 Wide satin in tight turns: definition and result

**Definition (measured on the stitches, not on shapes):** every top satin stitch is one sample,
with a window of ±4 stitches on each rail (4 same-rail steps). *Width* = that stitch's
needle-to-needle length. *Curvature* = the window's inner / outer same-rail spacing ratio:
< 0.8 is "curved", < 0.6 is "tight". Shares count stitch windows, so long, densely stitched wide
parts weigh in proportion to their stitches. Measures per column, per outline length or per
area weight them differently and give different percentages. The "82 %" in §11.2 is the share
with ratio < 0.8 among windows ≥ 6 mm wide; the share below 0.6 was 52 %.

| | Share of satin windows ≥ 6 mm wide | of those: ratio < 0.8 / < 0.6 (median) | Spacing on curved wide parts: centre / outer / inner (p10 inner), mm |
|---|---|---|---|
| A | 11.5 % | 55 % / 7 % (0.79) | 0.30 / 0.36 / 0.25 (0.22) |
| K-dig §11 | 14.7 % | 82 % / 52 % (0.58) | 0.26 / 0.36 / 0.19 (0.08) |
| **K-dig now** | **1.9 %** | 48 % / 2 % (0.81) | **0.32 / 0.37 / 0.27 (0.25)** |
| K-v2 §11 (old shapes) | 14.6 % | 83 % / 52 % (0.60) | 0.27 / 0.37 / 0.20 (0.08) |
| **K-v2u now** (old shapes) | 13.7 % | 83 % / 47 % (0.63) | 0.30 / 0.40 / 0.23 (0.08) |

- **K-dig**: wide satin in tight turns is gone (2 % of the wide windows), and what remains sews
  like the reference (within 0.02 mm). ✓
- **K-v2u** (old shapes): the stitch fix brings the centre to the reference (0.30) and opens the
  inner rail (0.20 → 0.23). The outer rail now reaches 0.40 mm (1.25 × cap; reference 0.36).
  The tightest tenth of the windows still put inner holes 0.08 mm apart: these are fan cores at
  sharp turns, which the thinning does not reach. Minor, and only in designs digitized before
  the image fix.

### 12.3 Sew-out quality (K-dig now / K-v2u now vs A)

| Measure | A | K-dig now | K-v2u now | Verdict |
|---|---|---|---|---|
| Satin spacing 1–2 / 2–3 / 3–4 / 4–5 / 5–6 / 6–8 / 8–10 mm | 0.44 / 0.40 / 0.37 / 0.36 / 0.33 / 0.32 / 0.31 | 0.43 / 0.39 / 0.37 / 0.36 / 0.33 / 0.32 / – | 0.43 / 0.39 / 0.37 / 0.36 / 0.34 / 0.32 / 0.31 | ✓ both |
| Split satin | 2 pieces, 37 / 43 / 48 % | 2 pieces, 37 / 43 / 49 % (only 21 split stitches) | 2 pieces (462 of 464), 37 / 43 / 48 % | ✓ |
| Short stitches: depth; share by ratio < 0.5 / 0.5–0.7 / 0.7–0.85 / straight | 79 %; 16 / 8 / 0 / 0 % (B 35 / 9 / 0 / 2) | 76 %; 20 / 9 / 2 / 0 % | 77 %; 27 / 8 / 2 / 0 % | ✓ |
| Satin edge-run underlay | 2.15 mm, 0.50 mm in | 1.96 mm, 0.58 | 1.98 mm, 0.58 | ✓ |
| Satin zig-zag underlay | 1.21–1.24 mm per stitch, 0.41–0.47 in | 1.09–1.23, 0.48–0.50 | 1.00–1.14, 0.47–0.84 | ✓ |
| Fill underlay edge run: distance inside the row ends | 0.50 mm | 0.61 (K-dig80 0.60) | 0.71 | ✓ (was 0.9–1.0) |
| Fill underlay rows | 1.45 mm, 5.0–5.6 mm, 0° | 1.48–1.51, 5.5, +90° | 1.48–1.52, 5.4–5.5, +90° | ✓ spacing and length; angle kept by D-48 |
| Locks (tie-in extent / step; tie-off) | 1.5–1.9 mm / 0.82–0.94; 2 × 0.5 mm | 1.97 / 0.95; 2 × 0.50 | 1.90 / 0.94; 2 × 0.50 | ✓ both (K-v2u fixed by D-53) |
| Fill density / length / offset | 0.205 / 0.39, 4.0, ¼ | 0.200 / 0.40, 4.0, ¼ | 0.200 / 0.40, 4.0, ¼ | ✓ |
| Fill rows under a later satin border | 0.92 [0.79–1.11] mm | **0.91 [0.85–0.97]** (K-dig80 0.90) | 1.51 (old shapes) | ✓ K-dig on target; K-v2u keeps its shapes |
| Travel | none on bare fabric, 2.2 mm | none on bare fabric (one route half on own-colour fill), 2.0 mm | the same | ✓ |

### 12.4 Verdict per D-47 axis

| Axis | Item | K-dig (new designs) | K-v2u (upgraded old designs) |
|---|---|---|---|
| Production | needle drops | ✓ −4.2 % | ✗ +5.3 % (old 1.5 mm overlap shapes) |
| Production | connectors / cuts | **✗ 33 vs 18 (+15; was 17 in §11)** | ✗ 20 vs 18 (+2) |
| Production | colour changes | ✓ | ✓ |
| Production | sewing time | **✗ 28.2 vs 26.4–27.3 min (+3–7 %)** | ✗ 28.9 min (+6–10 %) |
| Quality | satin spacing incl. wide satin | ✓ | ✓ (outer rail of wide turns 0.40 vs 0.36; fan cores 0.08 mm) |
| Quality | split satin, short stitches | ✓ | ✓ |
| Quality | satin and fill underlay | ✓ (fill angle +90° kept by D-48) | ✓ (same) |
| Quality | locks | ✓ | ✓ (D-53) |
| Quality | fill density, travel | ✓ | ✓ |
| Quality | fill-to-border overlap | ✓ 0.91 mm | ✗ 1.51 mm (old shapes) |

### 12.5 Remaining gaps and suggested fixes

1. **Connectors after the wide-turn cut (image + planning)**: the cut pieces of an outline column
   and the fill patch covering the turn should be sewn consecutively, end to start (piece →
   patch → piece), so they join with a direct or hidden stitch instead of a cut. Ways to get
   there: one chain in the digitizer's sewing order, or a planner rule that keeps same-colour
   pieces sharing an endpoint adjacent and routes through the patch. Target: ≤ 18 connectors and
   ≤ 27.3 min on the goat, as in §11.
2. **Upgraded old designs** keep their old shapes (1.5 mm overlap, wide satin in tight turns):
   +5 % stitches and +6–10 % time against the reference. Suggest that the upgrade notice offer
   re-digitizing when the design came from auto-digitize; D-53 cannot change shapes.
3. **Fan cores on sharp turns of wide satin** (old shapes only): inner holes 0.08 mm apart in the
   tightest tenth of wide windows. Optional: extend the inner-point thinning to fans.
4. **Fill underlay angle** (+90° vs 0°) and the **cut before a colour change**: unchanged by D-48,
   still waiting for the §13.3 sew-out.

Confidence: production numbers H; wide-satin shares M (the stitch-window definition above);
other quality numbers as in §11.

### 12.6 Update 2026-10-19 (later): cut wide turns sewn as one chain

The image fix for §12.5 item 1 (each cut column is sewn piece → turn patch → piece, with pinned
entry and exit) was re-measured on K-dig with the release CLI rebuilt from that state. The v1
output of the K-now design is still byte-identical. Earlier rows are kept above for the record.

| | A | K-dig §12 | **K-dig now** |
|---|---|---|---|
| Needle drops | 15 603 | 14 951 | **14 886** (−4.6 %) |
| Connectors inside blocks (all locked) | 18 | 33 | **19** |
| — per colour block | 6 / 0 / 12 | 2 / 4 / 27 | 2 / 4 / 13 |
| Cut codes in total | 8 (+ 9 locked long moves, 1 plain) | 36 | 22 (19 + 3 at colour changes and the end) |
| Longest hidden travel (straight) | 80 mm | 21 mm | 26.5 mm |
| Sewing time (min) | 26.4 / 27.3 | 28.2 | **26.5** |
| Underlay + travel share | 19 % | 16.9 % | 16.9 % |
| Fill rows under a later satin border | 0.92 mm | 0.91 | 0.91 [0.85–0.97] |

No travel lies on bare fabric: at most 4 % of any run, at object edges. The share of wide satin
is unchanged (1.9 % of satin windows ≥ 6 mm).

Updated K-dig rows of the §12.4 verdict:

| Axis | Item | K-dig (new designs) |
|---|---|---|
| Production | needle drops | ✓ −4.6 % |
| Production | connectors / cuts | ✓ 19 vs 18 locked connectors (+1; −14 against §12); +3 cuts at colour changes and the end (deliberate, D-48) |
| Production | sewing time | ✓ 26.5 vs 26.4–27.3 min |

The quality rows of §12.4 are unchanged. §12.5 item 1 is resolved; items 2–4 remain.

## 13. Waves K4 / K5 (2026-10-25)

This section measures HEAD `61a3670` (K4 / K5 phases A and B committed) with the same method.
The tree was exported with `git archive` and built separately. The release profile was built
without LTO to save memory on the shared build machine. Its stitch output is byte-identical to
the earlier LTO builds (§13.1), but timings may run a little slower than a full release build.
Other builds were running at the same time, so treat timings as upper bounds.

**What the references contain:**
- **Lettering:** only design B has any, 14 serif capitals in two words on an arc, ~14 mm cap
  height. They are sewn as hollow outline lettering: each outline is a double-pass run with
  1.5 mm stitches, and 50 % of the needle holes are reused.
- **K5 features:** none of the three designs has a motif run or fill, a radial fill, a lattice,
  or more than one hooping.

Where there is no reference, the norm used is stated in the row: a value derived from §2–§7,
or the D-47 timing budgets of PLAN §13.2 and §13.2b.

### 13.1 Regression (K1–K3)

| Design | HEAD | Earlier measurement | Result |
|---|---|---|---|
| K-now (v1 legacy goat design) | byte-identical | §8 / §11 | unchanged ✓ |
| K-v2u (D-53 upgrade of the old design) | byte-identical | §12 | unchanged ✓ |
| K-dig (auto-digitized at 92.5 mm) | byte-identical: 14 886 drops, 19 connectors, 26.5 min, fill under border 0.91 mm | §12.6; A: 15 603, 18, 26.4–27.3, 0.92 | unchanged, still equal to A ✓ |
| K-dig80 (default options, 80 mm) | 12 065 drops, 17 connectors, 22.0 min, fill under border 0.91 mm | §12: 12 166, 24, 22.9 (measured before the §12.6 chain fix) | **moved, better** (the chain fix; not re-measured in §12.6) |

New designs still equal or beat the reference on every K1–K3 production and sew-out measure,
and legacy designs sew exactly as before.

### 13.2 Lettering (K4)

Test texts: a 29-letter pangram (7 words) at 10 and 25 mm; the same two words as B at 14 mm, in
satin and in running stitch; an "H" at 20 mm. Each was sewn in the 8 converted fonts,
`kasnak-sans`, `kasnak-block` and Arial (a system TrueType font, so the D-62 outline-column
path, defaults v3). Small text: the pangram in `kasnak-small` at 5, 6 and 8 mm, with
`kasnak-sans` and Arial at 5 and 6 mm for comparison. The time is the model of §1.

| Font | 10 mm: stitches / 10 letters | min / 10 letters | connectors / letter | satin width p5–p95 (mm) | 25 mm: min / 10 letters | satin width p5–p95 | "H" at 20 mm |
|---|---|---|---|---|---|---|---|
| kasnak-sans | 1161 | 2.8 | 0.97 | 1.6–1.8 | 6.7 | 2.8–3.7 | 19.7 |
| kasnak-block | 1257 | 3.0 | 0.97 | 1.6–1.7 | 7.1 | 3.6–3.7 | 19.7 |
| kasnak-script | 1526 | 3.0 | 0.59 | 1.2–1.4 | 7.6 | 1.2–2.9 | 23.3 |
| kasnak-brush | 1721 | 2.9 | 0.28 | 1.2–1.8 | 8.5 | 2.2–3.9 | 21.5 |
| kasnak-serif | 1784 | 3.8 | 1.00 | 1.2–1.7 | 9.1 | 1.8–3.8 | 20.4 |
| kasnak-slab | 1891 | 3.9 | 0.97 | 1.3–1.9 | 9.3 | 2.4–4.2 | 20.3 |
| kasnak-geometric | 1289 | 3.0 | 0.97 | 1.3–1.7 | 7.2 | 2.6–3.6 | 19.7 |
| kasnak-condensed | 1235 | 2.9 | 0.97 | 1.2–1.9 | 6.2 | 2.2–4.2 | 19.6 |
| kasnak-rounded | 1190 | 2.8 | 0.93 | 1.2–1.8 | 6.7 | 2.2–3.8 | 20.1 |
| kasnak-small | 1257 | 3.0 | 0.97 | 1.3–1.5 | 7.1 | 2.9–3.4 | 19.7 |
| Arial (system, outline columns v3) | 1080 | 2.6 | 0.93 | 1.4–1.7 | 6.3 | 2.6–3.6 | 19.8 |

- **Density:** the median deviation of lettering satin from the §2.1 width → spacing curve is
  −3.6 % to +1.6 % across all 55 lettering files. Pull compensation is the satin default
  (0.2 mm per side, D-48); with no satin lettering in the references, it is not compared.
- **Cap height:** an "H" at 20 mm sews 19.6–20.4 mm. Script (23.3) and brush (21.5) are taller
  because of their swashes.
- **Column joins:** print fonts need 0–2 cuts inside letters per 29 letters (25 mm); script at
  25 mm needs 5. Between letters there is one cut per letter gap, except in connected script
  (0.28–0.59 connectors per letter at 10 mm).
- **Travel:** 3–20 % of the lettering stitches are hidden travel under later columns. At most 3
  short travel runs per 29 letters lie on satin of the same letter that is already sewn; none
  lie on bare fabric.
- **Against reference B (same two words, 14 mm):**

  | | Stitches / 10 letters | min / 10 letters | Connectors / letter |
  |---|---|---|---|
  | B (hollow outline, double-pass run) | 2 630 | 4.1–4.6 | 0.50 |
  | Kasnak satin, 11 fonts | 2 270–4 014 | 4.5–7.2 | 0.57–0.93 |
  | Kasnak running stitch | 257–449 | 1.4–2.0 | 0.93–1.21 |

  B gets between letters by running along the ring lines that frame the text, so only half
  of its letter gaps need a connector. Kasnak's running-stitch lettering follows the centre
  lines of the strokes (converted fonts) or sews a single-pass outline (TrueType fonts). It
  has no double-pass hollow-outline style like B's.
- **Small text (`kasnak-small`):**

  | Size | Columns (mm) | Stitches / 10 letters | min / 10 letters | Connectors / letter | Spacing vs §2.1 |
  |---|---|---|---|---|---|
  | 5 mm | 0.73–0.85 | 681 | 2.0 | 0.93 | −3 % |
  | 6 mm | 0.82–0.95 | 796 | 2.2 | 0.97 | −2 % |
  | 8 mm | 1.10–1.22 | 1 020 | 2.6 | 0.97 | 0 % |

  All of it is satin (3 % running stitch at 5 mm). For comparison at 5 mm: `kasnak-sans` sews
  1.35–1.48 mm columns (its 1.0 mm minimum width plus pull compensation) and Arial 0.94–1.27 mm.
  Norm: columns ≥ 0.65–0.8 mm, as in A's narrowest satin (0.5–1 mm at 0.44–0.45 mm spacing).

**Interactive timings** (20-letter line "KASNAK EMBROIDERY 2026"; 10 mm, `kasnak-small` at 6 mm;
budget 50 ms):

| Font | font_info cold / warm (ms) | First generation (ms) | glyph_layout (ms) | Regeneration after an edit, median / max (ms) |
|---|---|---|---|---|
| kasnak-sans | 3.2 / < 0.01 | 6 | 0.1 | 5 / 5 |
| kasnak-block | 3.4 / < 0.01 | 4 | 0.1 | 5 / 5 |
| kasnak-script | 16.0 / < 0.01 | 54 | 28.5 | **54 / 59** |
| kasnak-brush | 16.2 / < 0.01 | 61 | 23.0 | 49 / **56** |
| kasnak-serif | 15.0 / < 0.01 | 76 | 20.4 | 43 / 47 |
| kasnak-slab | 15.6 / < 0.01 | **111** | 20.5 | 45 / 46 |
| kasnak-geometric | 10.8 / < 0.01 | 47 | 22.8 | 41 / 45 |
| kasnak-condensed | 10.1 / < 0.01 | 39 | 15.4 | 32 / 34 |
| kasnak-rounded | 9.3 / < 0.01 | 39 | 18.8 | 37 / 41 |
| kasnak-small (6 mm) | 9.0 / < 0.01 | 38 | 20.1 | 33 / 35 |
| Arial (system) | 19.1 / **18.5** | 31 | 7.0 | 30 / 30 |

Regeneration means applying the edited text and planning the pattern again. For converted
fonts, `glyph_layout` and regeneration cost 15–55 ms, against ≤ 5 ms for the stroke fonts.
System fonts are not cached, so every `font_info` call costs 18.5 ms.

### 13.3 Decorative fills (K5)

Each object is a single design. Generation time is the median of 5 cold runs; sewing time uses
the model of §1. Uniformity is the coefficient of variation (CV) of thread length per cell over
interior cells (cells whose 8 neighbours are also stitched). The tatami norm is measured the
same way on the top fills of A and C.

| Object | Generation (ms) | Needle drops | Cuts inside the object | Sewing time | Uniformity (CV, cell size) | Norm |
|---|---|---|---|---|---|---|
| Motif run, 120 mm wave, built-in leaf 6 mm | 0.26 | 232 | 0 | 28 s | – | 0 cuts, < 50 ms |
| Motif fill 60 × 40 mm, built-in flower | 2.0 | 1 087 | 0 | 107 s | 0.000 (8 mm, one tile) | tile-periodic |
| Radial fill, Ø 60 mm, 2 holes, auto underlay | 47 | 5 066 | **1** | 481 s | 0.187 (2 mm) | CV ≤ 0.03, 0 cuts |
| the same without underlay | 15 | 4 531 | 0 | 425 s | **0.211** (2 mm); p05–p95 0.68–1.34 × mean | CV ≤ 0.03 |
| Tatami, same disc with holes, no underlay | 46 | 3 652 | 0 | 344 s | 0.020 (2 mm) | A 0.025, C 0.021 |
| Tatami 60 × 40 mm, no underlay | 1.0 | 3 209 | 0 | 303 s | 0.015 (2 mm) | A 0.025, C 0.021 |
| Lace lattice 60 × 40 mm (design set to lace) | 0.65 | 2 760 | 0 | 261 s | 0.049 (4 mm), 0.005 (8 mm); lace check: 0 warnings | uniform, held together |

The radial fill's density changes with the radius in steps where spokes start: 4.0–5.5 mm of
thread per mm² against 5.0 nominal, and 8.1 inside the central 1 mm. Plain tatami in the same
disc is as uniform as the reference.

### 13.4 Multi-hooping (K5)

Test design: 238 × 122 mm in two hoopings of 130 × 180 mm (centres ±55 mm), default hooping
settings (2 mm overlap, prefer edges, registration marks, basting). It has two fill blocks
that each fit one hoop, plus three objects that cross the split: a 4 mm satin bar, a motif-run
frame and a 22 mm serif text.

| Measure | Result | Norm |
|---|---|---|
| Generated needle drops sewn in no hooping | **0** (31 506 object drops; the 39 text drops the planner merges are missing from the single-hoop file too) | 0 |
| Drops sewn twice | 45, all inside the 2 mm overlap band; 0 outside it | only in the overlap |
| Overlap actually sewn | 1.8 mm (each side reaches 0.9 mm past the split) | 2.0 mm setting |
| Registration marks | 2 per later hooping, 170 mm apart, ±3 mm crosses inside the field, in the overlap band on bare fabric (≥ 4 mm from needle drops); sewn last in hooping 1 and first in hooping 2 at the same positions | ≥ 2, ≥ 4 mm clearance, far apart |
| Stitches per hooping | 15 872 / 16 095 (single-hoop file 31 510; +1.45 %: 214–235 extra drops per hooping for locks, marks, basting and cut points) | – |
| Cuts / colour changes / time | 12 + 9 / 4 + 4 / 28.8 + 28.9 min (single-hoop file: 10 / 4 / 52.7 min) | overhead of re-hooping |
| `hooping_plan` | 27.6 ms warm, 52 ms cold (first call); `export_hoopings` 27.6 ms | 50 ms |

### 13.5 Reports

| Report | Goat (K-dig) | Hooping test design | Norm |
|---|---|---|---|
| Worksheet | 49 ms | 53 ms | < 2 s (roster budget, §8d) |
| Approval sheet | 58 ms | 59 ms | < 2 s |
| Placement print | 20 ms | 31 ms | < 2 s |
| Hooping order sheet | – | 138 ms | < 2 s |

### 13.6 Verdict

| Measure | Kasnak (HEAD) | Reference or norm | Verdict |
|---|---|---|---|
| Legacy, upgraded and auto-digitized goat | byte-identical to §11–12.6 | unchanged | equal |
| Auto-digitize at default size | 12 065 drops, 17 connectors (§12: 24) | §12 | better |
| Lettering satin density | −3.6 % to +1.6 % from the §2.1 curve | ±5 % | equal |
| Lettering satin widths | 1.2–1.9 mm at 10 mm, ≤ 4.2 at 25 mm, 0.73–0.85 at 5 mm (`kasnak-small`) | ≥ 0.65–0.8 mm, ≤ 7 mm | equal |
| Cap height | 19.6–20.4 mm at 20 mm | ±0.5 mm | equal |
| Connectors between letters, satin | one per letter gap (0.93–1.0 / letter); script 0.28–0.59 | one per letter gap | equal |
| Connectors between letters, running stitch, B's text and size | 0.93–1.21 / letter | B 0.50 | **worse** |
| Hollow-outline lettering (B's style) | single-pass outline for TrueType fonts only | double-pass outline, 1.5 mm stitches | **worse** |
| Cuts inside letters | 0–2 per 29 letters (print fonts); script at 25 mm: 5 | 0 | equal / **worse (script, large)** |
| Travel in lettering | hidden; none on bare fabric | none visible | equal |
| Small text 5–8 mm | `kasnak-small` satin 0.73–1.22 mm, on the spacing curve | §2.1, ≥ 0.65 mm | equal |
| Time per 10 letters, 14 mm | satin 4.5–7.2 min; running stitch 1.4–2.0 | B 4.1–4.6 (hollow outline) | n/a (different style) |
| font_info | ≤ 19 ms (system fonts 18.5 ms on every call) | 50 ms | equal |
| glyph_layout | ≤ 28.5 ms | 50 ms | equal |
| Regeneration of a 20-letter line | 5 ms (stroke fonts), 30–47 ms (most converted), **54 / 59 ms script**, brush max 56 | 50 ms | **worse (script, brush)** |
| First generation with a converted font | 38–111 ms | 50 ms | **worse (first use)** |
| Motif run, motif fill, lattice | 0.3–2 ms, 0 cuts, uniform (CV ≤ 0.05) | < 50 ms, 0 cuts | equal |
| Radial fill uniformity | CV 0.19–0.21 (2 mm cells), centre 1.6 × | CV ≤ 0.03 (tatami in A and C) | **worse** |
| Radial fill with auto underlay and holes | 1 cut inside the object | 0 | **worse (minor)** |
| Generation of fills with holes | 46–47 ms | 50 ms | equal (tight) |
| Multi-hoop coverage | 0 lost, duplicates only in the overlap | 0 / overlap only | equal |
| Multi-hoop overlap and marks | 1.8 mm; 2 marks 170 mm apart on bare fabric | 2.0 mm; ≥ 2, ≥ 4 mm clearance | equal |
| `hooping_plan` / export | 27.6 ms warm, 52 ms cold / 27.6 ms | 50 ms | equal (cold at the limit) |
| Reports | 20–138 ms | < 2 s | equal |

### 13.7 Gaps and proposed fixes

1. **Connectors between running-stitch letters** (0.93–1.21 per letter vs 0.50). In run mode,
   connect neighbouring letters by running back along the last stroke to the baseline and on to
   the next letter's entry (or along a frame or baseline guide when there is one) instead of
   cutting; keep the cut only when the gap is > ~10 mm. Owner: text team.
2. **No hollow-outline lettering for converted fonts.** Add an outline glyph stitch: both edges
   of every stroke as one closed run, two passes (out and back over the same holes), stitch
   length `clamp(0.11·h, 1.2, 2.0)` mm (B: 1.5 mm at 14 mm). Owner: text team.
3. **Regeneration of converted-font text** (script 54 / 59 ms, brush 56 ms max; first use up to
   111 ms):
   - cache sewn glyphs by (font, glyph, size, weight, effects, defaults version), so an edit
     re-sews only the changed letters;
   - parse each `.kasfont` once per session;
   - reuse the last expansion for `glyph_layout`;
   - cache `font_info` for system fonts by family.

   Owner: text and engine teams.
4. **Radial fill uniformity** (CV 0.2 against 0.02–0.03 for tatami). Keep the arc spacing within
   0.85–1.15 × the target by starting and ending spokes in smaller staggered steps, and stop
   all rows at a 1–1.5 mm disc around the centre (now 1.6 × density there). Target CV ≤ 0.05
   on the Ø 60 mm test disc. Owner: stitch team.
5. **Radial fill + auto underlay with holes adds a cut.** Route the underlay around the holes
   the way the top rows are routed (hidden walk along the hole outline), or leave the edge run
   off around holes. Owner: stitch team.
6. **Script at 25 mm: 5 cuts inside letters.** Check the column joins of connected script at
   large sizes; target ≤ 1 per 29 letters as in the print fonts. Owner: text team.
7. **First `hooping_plan` call at 52 ms** (warm 28 ms). Generate the object stitches when the
   hoopings panel opens, so the first plan is warm. Minor. Owner: engine team.

The reference lettering (B) is one design in one style; the lettering norms rely on §2–§7 and
are therefore of medium confidence. The timings are from a non-LTO release build on a shared
machine.

### 13.8 After the D-64 fixes (2026-10-25)

Re-measured on HEAD `348a6df` (defaults version 4) with the same harness and the same build
settings as §13. "Before" is §13 (`61a3670`). The reference lettering is B's, the same two
words at ~14 mm. **Final round on `44fe1d5`** (2026-10-25): the Outline stitch length fix
(`ad8ecab`) and the radial fill fix (`44fe1d5`) were measured again, and the values from that
round appear last in each row. The radial fill depends on the object id, so it was measured
for a fixed id and for 20 random ids. **Confirmation round on `5c3b6b7`** (first switch to
Outline `cf47ac7`, radial cuts and tatami routing `5c3b6b7`) used the same 21 ids. The desktop
installer and WASM release builds were running on the machine at the same time, so these
timings are upper bounds.

| Measure | Kasnak before → after | Reference or norm | Verdict |
|---|---|---|---|
| Connectors between running-stitch letters, B's text at 14 mm | 0.93–1.21 → **0.07–0.36** per letter; 1.4–2.0 → 0.6–1.1 min per 10 letters | B 0.50 | **better** (was worse) |
| Hollow-outline lettering (`glyph_stitch: outline`) | converted fonts: none → every font | B's style | **equal** (was worse) |
| — connectors | → 0–3 per 14 letters (0.00–0.21 per letter) | B 7 (0.50 per letter) | better |
| — stitch length, median (p10 / p90) | → 0.80–0.90 mm (0.22–0.73 / 1.43–1.51) → **1.50–1.55 mm (0.91–1.40 / 1.61–1.70)** | B 1.53 (0.92 / 1.75) | **equal** (was worse) |
| — holes reused (double pass) | → 53–55 % | B 50 % | equal |
| — stitches / time per 10 letters | → 1 299–2 170 / 2.0–3.4 min → **884–1 369 / 1.4–2.2 min** | B 2 630 / 4.1–4.6 min | better |
| — closed outlines | → outlines closed; single-pass joins 2–3 % of the thread → **1.7–2.7 %**, the longest 8–10 mm across the word space; join ends that stop next to an outline 1–10 → **1–4** per text | B: closed outlines, 3 % single-pass thread in the letter band | equal |
| — first switch to Outline (fresh process, 20-letter line) | → 56–99 ms (`44fe1d5`) → **8.6–11.6 ms** in the converted fonts (`cf47ac7`, median of 3: script 11.6, brush 11.5, serif 11.0, small 10.3, slab 10.2, geometric 9.0, rounded 8.8, condensed 8.6); stroke fonts 13–14, Arial 9.0; same stitches as before | 50 ms | **equal** (was worse) |
| Cuts inside letters (connectors minus letter gaps, 29 letters) | 10 mm: 0–1 → 0–1; 14 mm: → 0–2; 25 mm: print fonts 2 → 2, **script 5 → 2** | 0 / as the print fonts | equal (script fixed) |
| Regenerating a 20-letter line, warm (median / max) | stroke fonts 5 → 4–5; converted fonts 32–54 / ≤ 59 → **14–30 / ≤ 41** (script 30 / 41, brush 28 / 29) | 50 ms | **equal** (was worse) |
| `glyph_layout` | ≤ 28.5 → **≤ 2.3 ms** | 50 ms | better |
| `font_info`, system font, repeated call | 18.5 → **0.001 ms** | – | better |
| Radial fill uniformity, Ø 60 disc with 2 holes (2 mm cells) | top only CV 0.211 → 0.061 → 0.035 (worst 0.042) → **0.035** (`5c3b6b7`, worst 0.039); with auto underlay 0.187 → 0.046 → 0.042 → **0.042** (worst 0.045) | §13.7 target ≤ 0.05; tatami of the same shape 0.020 / 0.029 with underlay; A 0.025, C 0.021 | **equal** (target met; tatami still 0.01–0.015 lower) |
| Radial fill centre density | 1.6 × → 1.05 × → **1.01 ×** inside 1 mm (1.09 × with underlay); rings beyond 2 mm 0.8–1.1 × → 0.99–1.14 × → **0.98–1.06 ×** (0.95–1.17 × with underlay; tatami with underlay 0.96–1.22 ×); unchanged on `5c3b6b7` | 1.0 × | equal |
| Radial fill with auto underlay: cuts inside | 1 → 0 → 0 for 17 of 21 ids, 1 for 4 → **0 for all 21 ids** (`5c3b6b7`) | accepted norm (D-47): no more cuts than a tatami fill of the same shape, which needs 1 here | **better** |
| Radial fill without underlay: cuts inside | → 0 for 18 of 21 ids, 1 for 2, 2 for 1 → **0 for all 21 ids** (`5c3b6b7`) | tatami of the same shape without underlay: 0 | **equal** (was worse) |
| Radial fill generation, with underlay | 47 → 51 → 27.6 → **20.9 ms** (median of 21 ids, max 29.7; 17 ms without underlay) | 50 ms | equal |
| Tatami fill of the same disc with 2 holes, auto underlay: generation | 84 ms (`44fe1d5`, first measured) → **31.8 ms** (`5c3b6b7`, median of 5; 19 ms without underlay); same stitches (4 200) | 50 ms | **equal** (was over the budget) |
| First use of a converted font (fresh process, 20-letter line) | 38–111 → 45–118 ms (`348a6df`) → **29–42 ms** with the sewing routes stored in the `.kasfont` (`469edce`, median of 3 fresh processes, slowest single run 44 ms; stroke fonts 10 ms, Arial 39 ms) | 50 ms | **equal** (was worse) |
| First `hooping_plan` call (engine) | 52 → 44 ms | 50 ms | **mitigated in the UI** (warmed when the hoopings panel opens) |
| `HoopingPlan` registration marks | – → `marks_in` / `marks_out` match the crosses found in the files: (−5.5, −85.5) and (4.5, 84.5) | – | equal |

**Regression spot-check (`348a6df`).** These are byte-identical to §13.1:
- the legacy goat design (v1);
- its D-53 upgrade;
- the goat auto-digitized at 92.5 mm (a new design, so defaults v4; v4 changes only lettering);
- the default-size auto-digitize.

The K1–K3 production numbers are therefore unchanged: K-dig has 14 886 drops, 19 connectors
and 26.5 min (A: 15 603, 18, 26.4–27.3). The motif run, motif fill, lattice and tatami rows of
§13.3 also match within timing noise, and the multi-hoop split is unchanged: 0 lost, 45
duplicates inside the overlap, the same marks.

**Regression spot-check (`44fe1d5`).** The legacy goat, its D-53 upgrade and both
auto-digitized goats are again byte-identical, so the K1–K3 production numbers are unchanged.
Satin and automatic lettering (62 test files) are byte-identical to `469edce`. Running-stitch
and outline lettering changed with `ad8ecab` (new splitting of joins and bridges), but the
running-stitch connectors are unchanged at 0.07–0.36 per letter.

**Regression spot-check (`5c3b6b7`).** The legacy goat and the auto-digitized goat at 92.5 mm
are byte-identical, and so are all 84 lettering test files compared with `44fe1d5`, Outline
lettering included.

**Final verdict (`5c3b6b7`).** Every row of §13.6 that was worse is now equal or better:
- running-stitch letter connectors;
- hollow-outline lettering and its stitch length;
- the first switch to Outline;
- cuts inside script letters;
- converted-font regeneration and first use;
- radial fill evenness, centre density and cuts, with and without underlay.

The first engine-level `hooping_plan` call (44 ms) is mitigated in the UI.

Only two items stay open, both waiting for the §13.3 sew-out on the owner's machine by
decision (D-48), not measured gaps:
1. the fill underlay angle (+90° against the reference's 0°);
2. the cut before a colour change.

All timings in this section are upper bounds, measured on a shared machine.

## 14. Head-to-head with Zigzag 0.1.21 (as found)

**Pinned:** Zigzag 0.1.21 (`zigzag-cli`, x86_64-windows release, used as a black box through its
command line only) against Kasnak `b6b5cd2` (release build of that commit plus the new
`kasnak-measure` crate, which does not change stitching). Measured 2026-12-12 on a shared
machine with the frozen method of [`benchmark-method.md`](benchmark-method.md). Inputs, outputs,
scripts, logs, previews and the blind A/B pairs are kept outside the repository; only derived
numbers are recorded here. No Kasnak tuning was done.

**Corpus (18 pairs, all original drawings):** 7 filled shapes (circle, star, rounded rectangle,
ring, frame with two holes, blob with two holes, heart), 5 satin strokes along one S-curve
(1, 2, 3, 5, 8 mm), 2 multi-colour badges (round badge, 4 colours; shield, 3 stripes and a 3 mm
border), outline lettering "Kasnak 2026" at 8 and 15 mm cap height in `kasnak-geometric`
(Montserrat Medium, OFL), exported as filled outlines by `kasnak vector` and given to both tools,
and native lettering of the same text in Arial (Kasnak `text --font Arial`; Zigzag SVG `<text>`).
**Held out from any later tuning:** star, frame, stroke 3 mm, shield, outline lettering 15 mm,
native lettering 15 mm (6 of 18).

**Configurations.** (1) **Defaults** of each command line. (2) **Density-matched** (a first run
with one global `--set "s=0.4 …"` sewed Zigzag's fills at half density and was replaced). Kasnak's
command line has no stitch settings, so Kasnak runs its defaults with `--machine
pfaff-creative-1.5 --hoop creative-240x150 --fabric denim` (stitches identical to (1); Kasnak
has no creative icon profile). Zigzag is set to Kasnak's defaults as measured: fill 0.20 mm
between adjacent rows and 4.0 mm stitches, satin 0.40 mm same rail, pull compensation 0.2 mm,
minimum stitch 0.3 mm, `--machine pfaff-creative-icon --hoop 200x260 --fabric standard`. Zigzag's
`s` is the adjacent-row distance for fills but the same-rail distance for satin, so one `--set`
cannot match both; the settings were given per object in the element ids (Zigzag's layer-name
syntax). Not matched: underlay (both automatic), locks (both default), Kasnak's satin spacing
curve (Zigzag has one value). Zigzag's measured defaults: fill 0.25 mm adjacent, 3.0 mm
stitches, minimum stitch 0.1 mm.

### 14.1 Geometry gate

Only **6 of 18 pairs pass** the 0.2 mm gate, in both configurations: badge, shield and the 1, 2,
3 and 5 mm strokes. Discarded:
- the 7 filled shapes, by 0.4–0.7 mm: Zigzag's horizontal rows reach 0.2 mm past the outline at
  the row ends and stop about 0.1 mm short at the first and last row (circle Ø 40: 40.4 × 39.8 mm);
  Kasnak's 45° rows come out 0.1 mm larger on every side (40.2 × 40.2). A pull-compensation
  difference, not a scale error;
- the 4 lettering pairs, by 0.3–0.8 mm in height (Kasnak's Arial lettering is 15.6 / 8.6 mm tall
  against Zigzag's 15.0–15.2 / 7.8–8.0);
- **stroke 8 mm, by 1.1 mm: Kasnak clamps SVG strokes to a 7 mm satin** and sews the drawing
  1 mm narrower than drawn; Zigzag sews the full 8 mm.

The 11 pairs 0.2–1.0 mm apart are reported separately (§14.3), for information only.

### 14.2 Gated pairs (6): totals

| Measure | Kasnak | Zigzag defaults | Zigzag matched |
|---|---|---|---|
| Needle drops | 16 421 | 16 336 | 16 593 |
| Cuts (of which before a colour change / at the end) | 12 (12) | 15 (12) | 13 (12) |
| Connectors in colour blocks (uncut) | 0 (0) | 3 (0) | 1 (0) |
| Cuts without a lock | 0 | 0 | 0 |
| Visible travel (mm) | 0 | 0 | 0 |
| **Stitches < 0.4 mm** | **216** | 1 341 | 1 759 |
| Stitches > 12 mm / > 7 mm | 0 / 0 | 0 / 0 | 0 / 0 |
| Area over 4 needle points / mm² (mm²) | 536 | 745 | 844 |
| Satin piled 3 deep (mm²) | 0 | 0 | 0 |
| Needle points > 0.5 mm outside the shapes | 6 | 6 | 8 |
| Bare cloth inside fills and satins (mm²) | 0.4 | 0.3 | 0.2 |
| Sewing time (min, §1 model) | 31.1 | 31.9 | 32.1 |

Per file: Kasnak has fewer cuts on the round badge (4 against 7 / 5: it travels hidden where
Zigzag cuts 3 / 1 times inside the colour blocks) and is otherwise equal on cuts. Neither sews the
1 mm stroke as satin: Kasnak makes a 2 mm bean stitch (triple run, 199 drops), Zigzag a single
2.5 mm running stitch (59 drops). With Kasnak's denser wide-satin curve its 5 mm stroke has 29 %
more needle drops than matched Zigzag (1 112 against 861). Both put 6 needle points 0.5–0.8 mm
outside the shield.

### 14.3 Not gated: the 11 pairs 0.2–1.0 mm apart (for information)

| Measure | Kasnak | Zigzag defaults | Zigzag matched |
|---|---|---|---|
| Needle drops | 24 255 | 28 368 | 29 368 |
| Cuts | 84 | 51 | 52 |
| Connectors in colour blocks (uncut) | 83 (10) | 40 (0) | 41 (0) |
| Visible travel (mm) | 34.9 | 6.9 | 6.1 |
| Stitches < 0.4 mm | 312 | 3 671 | 4 916 |
| Area over 4 / mm² (mm²) | 276 | 489 | 1 087 |
| Needle points > 0.5 mm outside | 9 | 0 | 0 |
| Bare cloth (mm²) | 1.0 | 0.4 | 0.0 |
| Sewing time (min) | 46.1 | 50.0 | 51.6 |

On the 7 filled shapes Kasnak needs 8–19 % fewer needle drops and 9–22 % less time than Zigzag at
the matched density, and has at least 7× fewer stitches under 0.4 mm. It cuts once more than
Zigzag on the ring and the frame (2 against 1), leaves a 0.3 mm uncut jump on the star and
6.6 mm of visible travel on the blob.

**Lettering** (pieces = separate parts of the outlines; "Kasnak 2026" has 10, so 9 connections
are needed):

| File (defaults) | Kasnak: drops · cuts · connectors (uncut) · travel · outside · time | Zigzag: the same |
|---|---|---|
| Outline lettering 8 mm | 950 · 17 · 22 (**6 uncut, 1.1–1.9 mm**) · 0 · 0 · 3.2 min | 1 202 · 11 · 10 (0) · 0 · 0 · 3.1 min |
| Outline lettering 15 mm (held out) | 2 786 · **38** · **40** (3 uncut) · **28.4 mm** · **9 (to 2.0 mm)** · **8.3 min** | 2 867 · 11 · 10 (0) · 0 · 0 · 5.7 min |
| Native lettering 8 mm | 977 · 9 · 8 (0) · 0 · – · 2.4 min | 1 233 · 11 · 10 (0) · 0 · – · 3.1 min |
| Native lettering 15 mm (held out) | 2 202 · 10 · 9 (0) · 0 · – · 4.4 min | 2 923 · 10 · 9 (0) · 6.9 mm · – · 5.6 min |

Kasnak's own lettering (`text`) is equal or better than Zigzag's (fewer drops, 10–12 stitches
under 0.4 mm against 428–776, 21–23 % less time). **Lettering that arrives as outlines in an SVG
is Kasnak's clear loss**: 4× Zigzag's connectors at 15 mm (2× at 8 mm), uncut jumps left lying at 8 mm,
28 mm of visible travel and needle points up to 2 mm outside the letters at 15 mm, and 46 % more
sewing time.

### 14.4 Goat: auto-digitize against reference A

Zigzag's command line cannot set the size or the colour count of a traced image (the whole
picture becomes 80 mm on its longest side, so the goat comes out 56.8 mm wide, in 2 colours).
Kasnak was therefore run at the reference's width with 3 colours, and again at Zigzag's width
with 2 colours for a same-size pair. **Auto colour count: Kasnak 3 (its default of up to 6
colours picks 3; identical to the 3-colour run), Zigzag 2.** No design is available, so visible
travel uses the stream-only rule (§2.7 of the method).

| | A (reference) | Kasnak 92.5 mm, 3 col. | Kasnak 56.7 mm, 2 col. | Zigzag (auto) | Zigzag matched |
|---|---|---|---|---|---|
| Size (mm) | 92.5 × 118.7 | 92.5 × 119.4 | 56.8 × 73.4 | 56.8 × 72.5 | 56.7 × 72.6 |
| Needle drops | 15 604 | 14 886 | 6 204 | 5 728 | 6 213 |
| Colour changes | 2 | 2 | 1 | 1 | 1 |
| Cuts (at block ends) | 8 (0) | 22 (3) | 18 (2) | 20 (2) | 27 (2) |
| Connectors: cut / locked / uncut | 8 / 10 / 0 | 19 / 0 / 0 | 16 / 0 / 1 | 18 / 0 / 0 | 25 / 0 / 0 |
| Visible travel, stream-only (mm) | 0 | 26.8 | 91.2 | 9.4 | 2.7 |
| Stitches < 0.4 mm | 165 | 189 | 161 | 1 088 | 1 501 |
| Satin same rail by width (mm): 2–3 / 3–4 / 4–5 / 5–6 | 0.41 / 0.40 / 0.36 / 0.32 | 0.41 / 0.40 / 0.36 / 0.36 | 0.42 / 0.51 (11 st.) / – / – | 8 satin stitches | 2 satin stitches |
| Fill: adjacent rows / stitch (mm) | 0.190 / 4.03 | 0.211 / 3.96 | 0.212 / 3.96 | 0.250 / 3.00 | 0.200 / 4.00 |
| Sewing time (min): cuts only / locked moves as cuts | 26.4 / 27.4 | 26.8 / 26.8 | 12.2 | 11.7 | 13.2 |

- **Against A** (§1, §2, §3, §6): Kasnak at 92.5 mm equals A on needle drops (−4.6 %), sewing
  time (26.8 against 26.4–27.4 min), satin spacing by width (the same to 0.01 mm up to 5 mm and at
  6–8 mm; 0.36 against 0.32 at 5–6 mm; no satin over 8 mm where A has 245 split-satin stitches)
  and fill density / length; it connects with cut codes where A uses locked long
  moves (22 cut codes against 8; D-48 keeps the cut before a colour change). It shows 26.8 mm of
  uncovered running stitch between parts; A shows none.
- **Same size, same colours, Kasnak against Zigzag:** Zigzag's goat is sewn almost entirely as
  fill (8 satin stitches) and has 7× Kasnak's stitches under 0.4 mm; Kasnak needs 8 % more needle drops and
  4 % more time (12.2 against 11.7 min) and leaves **91 mm of visible travel against Zigzag's
  9 mm**; the flat render shows Kasnak's brown travel lines across the white face. Both renders
  also show a few straight sewn lines across bare cloth; the stream-only rule misses runs that
  start or end a chain, so treat both travel figures as lower bounds.

### 14.5 Zigzag's own judges on both outputs

| | Kasnak's files | Zigzag's files |
|---|---|---|
| `check` verdict "outside the limits", corpus (default / matched) | 3 / 3 of 18 | 9 / 9 of 18 |
| — "stitch too long, over 12.1 mm" warnings | 19 / 19 | 20 / 14 |
| — "design larger than the hoop" (15 mm lettering in its default 100 mm hoop) | 2 / 2 | 2 / 2 |
| — "thread piles up" notes | 2 / 2 | 4 / 4 |
| `info` trims, corpus total (cut codes read by `kasnak measure`) | 9 (97) | 1 (67) |
| Goat: `check` | outside (hoop, 3 long-stitch warnings, 2 density notes) at 92.5 mm; 10 long-stitch warnings at 56.7 mm | 7 / 9 long-stitch warnings |
| Reference A: `check` | outside: hoop, 4 long-stitch warnings (7 stitches), 2 density notes | |

`kasnak measure` reads **no** stitch over 12 mm in any of these files: the "too long" positions
are moves (jump records, or the move after a cut), and Zigzag flags them in its own files and in
reference A as well. Zigzag's `info` also counts far fewer trims than the files' cut codes
(4 for A, which has 8). Its verdicts therefore track moves more than stitch quality; on that
basis it flags 3 of Kasnak's 18 files and 9 of its own.

### 14.6 Runtime, memory, failures

| Command-line run (one per file) | Kasnak | Zigzag |
|---|---|---|
| Corpus to VP3: median / mean / max (ms) | 38–42 / 78–123 / 322–1 021 | 37–49 / 54–59 / 148–155 |
| Corpus: peak memory median / max (MB) | 8.2 / 42.7 (Arial lettering) | 9.1–9.4 / 13.3 |
| Goat auto-digitize (s, MB) | 0.3–2.0, 57–70 | 0.9–1.5, 145 |
| Failures, crashes, empty outputs | none of 72 runs | none of 72 runs |

Timings are single runs on a shared build machine (upper bounds). Kasnak is as fast at the
median, slower on average with outliers up to 1 s, and peaks at 3× Zigzag's memory on Arial
lettering (43 MB against 13); on auto-digitizing it uses half of Zigzag's memory.

**DST cross-check:** needle drops read back from DST equal the VP3 for every Kasnak file;
Zigzag's DST holds 1–9 more needle drops than its VP3 of the same design. Cut counts are not
comparable in DST (no cut code; three or more jumps in a row read as a cut).

**Previews:** for every pair, each tool's own preview and a neutral flat render of both machine
files (`kasnak preview --flat`) are arranged as 19 blind A/B pairs (the 18 corpus pairs and the
same-size goat), left / right at random, with the key in a separate file, for the owner to
judge.

### 14.7 Verdict and gaps to close

Kasnak is **equal or better** on simple shapes, satin strokes up to 5 mm, multi-colour badges and
its own lettering: the same or fewer cuts, no uncut jumps, 6–16× fewer stitches under 0.4 mm,
fewer needle drops and less time on fills at the same density, and more of its files pass
Zigzag's own check. It is **worse** on lettering that arrives as SVG outlines, on visible travel
in auto-digitized designs, on wide strokes and on machine profiles.

Gaps, ranked by effect on a home embroiderer sewing on a Pfaff (every cut is a 6 s stop and a
tail to clip; a visible travel line or uncut jump spoils the piece or needs hand work):
1. **Lettering from SVG outlines** (held-out file included): 37 cut connectors and 3 uncut jumps
   for 10 letters at 15 mm where 9 connections are needed (Zigzag 10), 28 mm of visible travel,
   needle points up to 2 mm outside the letters, 46 % more sewing time. Treat imported glyph
   outlines like lettering: one piece per letter, satin columns joined inside the letter, no
   travel outside the letter.
2. **Uncut, unlocked short jumps** (1.1–1.9 mm, 6 in the 8 mm outline lettering; 0.3 mm on the
   star): thread left lying on the fabric. Cut and lock them, or travel hidden; Zigzag leaves none.
3. **Visible travel in auto-digitized designs:** 91 mm on the 2-colour goat at 57 mm (Zigzag
   9 mm), 27 mm at 92.5 mm (reference A 0): route travel under later stitching of the same colour
   or cut instead.
4. **Wide satin strokes are clamped to 7 mm**: an 8 mm SVG stroke is sewn 1 mm narrower than
   drawn. Sew wider strokes as split satin or a fill of the stroke outline.
5. **No Pfaff creative icon profile** (Zigzag lists 11 Pfaff and 7 Husqvarna Viking machines that
   read VP3, with their hoops); Kasnak's VP3 users choose between "Generic VP3" and "creative 1.5".
6. Smaller: peak memory on system-font lettering (43 MB against 13) and occasional 1 s outliers in
   command-line runs.

Not gaps: needle drops / density (equal at the matched density, fewer on fills), short stitches
(Kasnak 6–16× fewer), locks (all cuts locked in both), satin piles (none in either), bare cloth
(≤ 1 mm² in both, < 0.1 % of the filled area).

### 14.8 After wave Z (v5)

Re-run 2026-12-12 on the wave Z working tree: Kasnak 0.3.0, `DEFAULTS_VERSION` 5 (planner,
SVG-lettering, wide-stroke and fill-exit fixes), uncommitted on top of `b6b5cd2` (tree diff
hash `b577e897bf00`), release build. Same frozen method, same corpus (the outline-lettering SVGs
were **not** regenerated), same two configurations, same Zigzag 0.1.21 outputs and Zigzag
judgements; only Kasnak was re-run. Zigzag's files were re-measured with the new build too,
because the shape-aware numbers use Kasnak's reading of the drawing (§5 of the method): this
changes Zigzag's 8 mm stroke from 777 needle points "outside" to 0. Kasnak's density-matched run
again sews exactly its defaults, so (1) and (2) differ only on Zigzag's side; the totals below
are for the defaults, with the matched Zigzag value where it differs.

**Geometry gate:** 8 of 18 pairs pass (as found 6): the 8 mm stroke (Kasnak now sews it
81.7 × 45.4 mm, Zigzag 81.9 × 45.4) and the 15 mm outline lettering (Δ 0.2 mm) joined. The 7
filled shapes and the 8 mm / native lettering still differ by 0.3–0.8 mm (pull compensation).

Gated pairs, not held out (badge, strokes 1 / 2 / 5 / 8 mm):

| Measure | Kasnak as found | **Kasnak v5** | Zigzag default (matched) |
|---|---|---|---|
| Needle drops | 12 177 | **12 202** | 11 685 (11 678) |
| Cuts / connectors (uncut) | 8 / 0 (0) | **8 / 0 (0)** | 11 / 3 (0) (9 / 1) |
| Visible travel (mm) | 0 | **0** | 0 |
| Stitches < 0.4 mm | 51 | **51** | 749 (966) |
| Area over 4 / mm² (mm²) | 435 | **430** | 564 (576) |
| Needle points > 0.5 mm outside | 0 | **0** | 0 |
| Bare cloth (mm²) | 0.6 | **3.4** | 0.8 (1.1) |
| Sewing time (min) | 21.9 | **21.9** | 21.9 (21.7) |

Gated pairs, **held out** (shield, stroke 3 mm, outline lettering 15 mm):

| Measure | Kasnak as found | **Kasnak v5** | Zigzag default (matched) |
|---|---|---|---|
| Needle drops | 8 965 | **8 419** | 9 319 (9 777) |
| Cuts / connectors (uncut) | 43 / 40 (3) | **15 / 9 (0)** | 16 / 10 (0) (19 / 13) |
| Visible travel (mm) | 28.4 | **0** | 0 |
| Stitches < 0.4 mm | 284 | **181** | 1 332 (1 744) |
| Needle points > 0.5 mm outside | 15 | **6** | 6 (8) |
| Bare cloth (mm²) | 0.4 | **0.6** | 0.1 (0.0) |
| Sewing time (min) | 20.6 | **16.8** | 18.6 (19.6) |

Not gated (for information), not held out (blob, circle, heart, ring, rounded rectangle, outline
and native lettering 8 mm) / **held out** (frame, star, native lettering 15 mm):

| Measure | as found → **v5** | Zigzag default (matched) | held out: as found → **v5** | Zigzag |
|---|---|---|---|---|
| Needle drops | 15 066 → **15 147** | 17 709 (17 869) | 6 403 → **6 416** | 7 792 (8 316) |
| Cuts / connectors | 33 / 32 → **25 / 18** | 28 / 21 (26 / 19) | 13 / 11 → **12 / 9** | 12 / 9 |
| Uncut jumps | 6 → **0** | 0 | 1 → **0** | 0 |
| Visible travel (mm) | 6.6 → **0** | 0 (3.4) | 0 → **1.5** | 6.9 (0) |
| Stitches < 0.4 mm | 174 → **136** | 1 629 (2 197) | 19 → **19** | 1 305 (1 768) |
| Sewing time (min) | 26.6 → **25.9** | 30.8 (30.9) | 11.2 → **11.1** | 13.5 (14.3) |

Lettering (defaults; drops · cuts · connectors (uncut) · travel · points outside · time):

| File | Kasnak as found | **Kasnak v5** | Zigzag |
|---|---|---|---|
| Outline 8 mm | 950 · 17 · 22 (6) · 0 · 0 · 3.2 min | **1 003 · 10 · 9 (0) · 0 · 0 · 2.6 min** | 1 202 · 11 · 10 (0) · 0 · 0 · 3.1 min |
| Outline 15 mm (held out) | 2 786 · 38 · 40 (3) · 28.4 · 9 · 8.3 min | **2 242 · 10 · 9 (0) · 0 · 0 · 4.5 min** | 2 867 · 11 · 10 (0) · 0 · 0 · 5.7 min |
| Native 8 mm | 977 · 9 · 8 (0) · 0 · – · 2.4 min | **978 · 9 · 8 (0) · 0 · – · 2.4 min** | 1 233 · 11 · 10 (0) · 0 · – · 3.1 min |
| Native 15 mm (held out) | 2 202 · 10 · 9 (0) · 0 · – · 4.4 min | **unchanged** | 2 923 · 10 · 9 (0) · 6.9 mm · – · 5.6 min |

**Goat** (stream-only travel rule):

| | A | Kasnak 92.5 mm, 3 col.: as found → **v5** | Kasnak 56.7 mm, 2 col.: as found → **v5** | Zigzag (auto, 56.8 mm, 2 col.) |
|---|---|---|---|---|
| Needle drops | 15 604 | 14 886 → **15 034** | 6 204 → **6 151** | 5 728 |
| Cuts (at block ends) | 8 (0) | 22 (3) → **19 (3)** | 18 (2) → **21 (2)** | 20 (2) |
| Connectors: cut / locked / uncut | 8 / 10 / 0 | 19 / 0 / 0 → **16 / 0 / 0** | 16 / 0 / 1 → **19 / 0 / 0** | 18 / 0 / 0 |
| Visible travel (mm) | 0 | 26.8 → **6.6** | 91.2 → **4.5** | 9.4 |
| Stitches < 0.4 mm | 165 | 189 → **191** | 161 → **157** | 1 088 |
| Sewing time (min) | 26.4 / 27.4 | 26.8 → **26.7** | 12.2 → **12.5** | 11.7 |

Satin spacing by width and fill density / length of both Kasnak goats are unchanged. Auto colour
count unchanged (Kasnak 3, Zigzag 2). The 3-colour goat at 56.7 mm moved from 43.8 to 4.1 mm of
visible travel.

**Zigzag's `check`** still flags 3 of Kasnak's 18 files (the two 15 mm-wide-hoop errors and
"stitch too long" on moves; outline lettering 8 mm now 4 messages) against 9 of its own.
**Runtime:** median 45–99 ms per file, peak memory median 9.3–9.8 MB, no failures; the first
system-font (Arial) lettering run of a fresh process took 6.6 s (font directory scan), every other
run ≤ 0.3 s.

**The frame's 1.5 mm of visible travel (held out) is a measurement flip, not a visible
regression.** With `defaults_version` set back to 4 in the same design, Kasnak sews the as-found
stream exactly (2 642 drops, 2 cuts, 0 mm); with 5 it replaces the 46 mm cut between the two
holes' underlay by a hidden route along the bottom bar (−1 cut, +14 drops, fully covered later)
and re-splits a travel route inside the left bar. That route exists in both versions; its start
lies on top of the already-sewn fill for about 0.85 mm in both (v4: 36 % of a 2.41 mm stitch,
v5: 56 % of a 1.50 mm stitch). The v5 route first steps 1.5 mm straight to the inset outline,
which comes from the fill router's strict joins (`kasnak-stitch` `fill.rs`,
`Router::strict_joins`, set from `rs.v5`, D-66), and that stitch falls under the 50 % coverage
rule (§2.7 of the method) while v4's longer one did not.

**Verdict after wave Z.** The as-found gaps 1–4 are closed on this corpus, held-out files
included: SVG outline lettering now needs 9 connectors for 9 required connections (Zigzag 10),
with no uncut jump, no travel, no point outside and 16–21 % less time than Zigzag; no uncut
jumps anywhere; auto-digitized travel is down to 4.5–6.6 mm (Zigzag 9.4, A 0); the 8 mm stroke
is sewn at full width and passes the gate. Worse than as found: 3 more cuts and 0.3 min on the
2-colour goat (18 → 21; Zigzag 20) and the bare cloth of the now full-width 8 mm stroke (below);
everything else is equal or better.

Remaining gaps, ranked as in §14.7:
1. **Visible travel on the goat** (6.6 mm at 92.5 mm against A's 0): smaller, not gone.
2. **Bare cloth on the 8 mm split satin**: 3.2 mm² (Zigzag 0.6–1.0) where the wide stroke is now
   sewn in full; still under 0.5 % of its area.
3. **Pfaff profiles**: a creative icon 2 profile with its four included hoops was added in wave Z
   (the runs above keep the as-found machine settings for comparability); other current Pfaff and
   Husqvarna Viking models are still to come, once confirmed against the makers' specifications.
4. First system-font lettering run 6.6 s in a fresh process; peak memory 42 MB on Arial lettering
   (Zigzag 13).

Previews of the 10 changed pairs (blob, frame, native lettering 8 mm, ring, shield, star,
stroke 8 mm, outline lettering 8 and 15 mm, goat at 56.7 mm) are in a second set of blind A/B
pairs with a new key.

**Census after wave Z** (`kasnak census`, 17 fonts; clean letters at 8 / 15 mm; the 10 earlier
fonts are unchanged):

| Font | Clean 8 mm | Clean 15 mm | Main faults |
|---|---|---|---|
| kasnak-sans | 81 % | 88 % | short stitches (8 mm), satin 3 deep (H Q X Y f t x) |
| kasnak-block | 82 % | 91 % | as sans |
| kasnak-script | 22 % | 19 % | short stitches, piles, points outside (M 8) |
| kasnak-brush | 27 % | 16 % | short stitches, piles |
| kasnak-serif | 28 % | 20 % | short stitches, piles, Ç ç extra cut |
| kasnak-slab | 34 % | 15 % | short stitches, piles, M outside |
| kasnak-geometric | 59 % | 43 % | short stitches |
| kasnak-condensed | 49 % | 45 % | short stitches, piles |
| kasnak-rounded | 59 % | 41 % | short stitches |
| kasnak-small | 50 % | 59 % | short stitches, piles |
| kasnak-hand | 45 % | 15 % | short stitches, piles |
| kasnak-bubble | 57 % | 24 % | short stitches, piles |
| kasnak-round-display | 73 % | 61 % | short stitches, piles |
| kasnak-line | 74 % | 80 % | visible travel to dots and accents (Ö Ü ö ü; i j t İ ğ), short stitches |
| kasnak-line-geometric | 89 % | 89 % | visible travel to dots and accents, Ç / ç extra cut |
| kasnak-line-hand | 82 % | 82 % | visible travel to dots and accents, Ç / ç extra cut |
| kasnak-line-script | 61 % | 38 % | visible travel to dots at 8 mm; **in 40 letters at 15 mm**; short stitches |

### 14.9 Kasnak 0.4.3 against the same Zigzag (re-check)

Re-checked 2026-12-12 with Kasnak 0.4.3 (`847ef95`, release build of `kasnak-cli`). Nothing under
`crates/` changed between the §14.8 run and 0.4.3: 0.3.1–0.4.3 changed the desktop app, the
installer and the interface (D-68 to D-72), not the engine. All 76 Kasnak outputs of the §14.8
lists (`convert_k5`: 72 corpus conversions in both configurations, `goat_k5`: 4 auto-digitized
goats) were made again and are **byte-for-byte identical** to the §14.8 files
(`scripts/rerun_compare.js` in the private benchmark folder). Zigzag's latest release is still
0.1.21. Every number in §14.8 therefore holds for Kasnak 0.4.3 against Zigzag 0.1.21.
