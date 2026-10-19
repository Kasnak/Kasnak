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
