# @kasnak/elements

Original, reusable embroidery **elements** for Kasnak (PLAN.md D-57; tools LT-20, LT-21, LB-07,
LB-08, AR-17): ornaments, parametric frames and monogram layouts, as `.kas`-compatible design
fragments. The UI (`packages/ui/src/elements`, docs/ui.md §20) builds the element library, elements
on keys, "Add frame" and the monogram designer on top of it.

Source-only TypeScript package (`main: src/index.ts`) depending only on `@kasnak/engine-api`
(types and defaults); Vitest tests; a visual check page in `demo/`. Owner: **ui-elements**
(`packages/elements`, this file).

## 1. Catalogue

All sizes in millimetres (bounds of the artwork, satin line widths included). *Stitches / trims*
are the real engine's numbers (`kasnak info`, defaults v3, generic VP3 machine, woven cotton) at the
nominal size; every element sews without a quality warning.

### Ornaments (13)

| id | name (en / tr) | category | size | objects · threads | stitches · trims | how it is digitized | monogram role |
|---|---|---|---|---|---|---|---|
| `kasnak.flourish` | Flourish / Kıvrım süsü | ornaments | 71 × 21 | 4 · 1 | 897 · 2 | two tapering satin columns (one curl each, meeting at the thick middle), two veined leaves | below |
| `kasnak.scroll` | Scroll / Sarmal süs | ornaments | 59 × 13 | 4 · 1 | 569 · 4 | mirrored C-scroll columns ending in spirals, satin diamond and dot | below |
| `kasnak.corner-swirl` | Corner swirl / Köşe kıvrımı | ornaments | 39 × 39 | 4 · 1 | 749 · 2 | two arms along the corner's edges ending in curls, veined leaf, dot | — |
| `kasnak.divider` | Divider / Ayraç | ornaments | 86 × 6 | 5 · 1 | 475 · 4 | satin diamond, tapering satin lines, satin end dots | below |
| `kasnak.ribbon-banner` | Ribbon banner / Kurdele bant | ornaments | 95 × 23 | 6 · 2 | 3,147 · 4 | arched band and notched tails as tatami fills (rows along the band), darker folds, satin band edge | — |
| `kasnak.laurel-branch` | Laurel branch / Defne dalı | nature | 71 × 17 | 9 · 1 | 1,251 · 2 | 8 veined satin leaves, tapering satin stem sewn last | sides |
| `kasnak.laurel-wreath` | Laurel wreath / Defne çelengi | nature | 59 × 54 | 18 · 1 | 2,268 · 5 | two branches on a circle, stems crossing at the bottom | around |
| `kasnak.leaf-sprig` | Leaf sprig / Yaprak demeti | nature | 28 × 43 | 6 · 2 | 796 · 3 | 3 veined leaves, satin stem, 2 satin berries | — |
| `kasnak.flower` | Flower / Çiçek | nature | 22 × 22 | 6 · 2 | 531 · 2 | 5 rounded satin petals, satin centre | above |
| `kasnak.heart-wreath` | Heart wreath / Kalp çelengi | symbols | 59 × 53 | 12 · 2 | 2,032 · 5 | heart-shaped satin vine sewn first, 10 veined leaves, small filled heart | around |
| `kasnak.stars` | Stars / Yıldızlar | symbols | 42 × 26 | 4 · 2 | 1,139 · 4 | three filled stars, satin edge on the big one | above |
| `kasnak.crown` | Crown / Taç | symbols | 40 × 26 | 8 · 2 | 1,176 · 8 | filled body, satin band (stitched across), satin balls and jewels | above |
| `kasnak.heart` | Heart / Kalp | symbols | 24 × 22 | 2 · 2 | 919 · 2 | filled heart, satin edge | (couple layout) |

### Frames (8, parametric)

Library entries are each frame built around its sample content box (`kasnak.frame.<id>`).

| id | name (en / tr) | default border · margin | parts | fit |
|---|---|---|---|---|
| `circle` | Circle / Daire | 3 · 4 | satin border | smallest circle around the content points |
| `oval` | Oval / Oval | 3 · 4 | satin border | smallest ellipse with the box's proportions; offset checked numerically (≥ margin everywhere) |
| `double-ring` | Double ring / Çift halka | 3 · 3.5 | 1 mm inner ring + border | circle |
| `scalloped-circle` | Scalloped circle / Fistolu daire | 2.2 · 4 | scalloped satin border (one scallop per ≈ 8.5 mm) | circle |
| `rounded-badge` | Rounded badge / Yuvarlak köşeli rozet | 3 · 3.5 | 1 mm inner line + border | box; corners grown so the arcs keep the margin |
| `rectangle-corners` | Rectangle with corners / Köşeli dikdörtgen | 1.8 · 4 | border with inward quarter-circle notches + 4 satin corner dots | box; grown so the notches keep the margin |
| `diamond` | Diamond / Baklava | 2.6 · 3.5 | satin border | smallest rhombus with the box's proportions (exact edge offset) |
| `shield` | Shield / Kalkan | 3 · 4 | satin border | box with a curved bottom meeting in a point |

### Monogram layouts (6)

| id | name (en / tr) | letters | fonts preferred (first the engine has) | default ornament · frame |
|---|---|---|---|---|
| `classic` | Classic three letters / Klasik üç harf | 1–3, middle 1.6 × larger, accent colour | serif, slab, sans | flourish · — |
| `stacked` | Stacked / Üst üste | big letter + two stacked (0.44 ×) | slab, serif, block, sans | — · rounded badge |
| `circle` | Circle / Daire | 1–3 warped into one circle | geometric, block, slab, sans | — · double ring |
| `single` | Framed initial / Çerçeveli harf | 1 | script, serif, sans | laurel wreath · — |
| `interlocked` | Interlocked / İç içe | 2–3 overlapping by 30 %, front letter sews last, hidden stitching under it removed (`remove_overlaps`) | script, brush, serif, sans | — · diamond |
| `couple` | Couple with heart / Kalpli çift | 2 with the heart element between | script, serif, sans | — · oval |

## 2. Data: `.kas`-compatible fragments

```ts
interface ElementDef {
  id: string;                         // 'kasnak.laurel-wreath', user elements 'my.<uuid>'
  name: { en: string; tr: string };
  category: 'ornaments' | 'nature' | 'symbols' | 'frames' | 'monograms';
  tags: string[];                     // lower-case search words, EN + TR
  threads: Thread[];                  // object.thread indexes this list
  objects: KObject[];                 // kasnak-core Object JSON, sewing order, centred on (0, 0)
  size: { width: number; height: number };
  role?: 'around' | 'above' | 'below' | 'sides';   // monogram placement
  inner?: { width; height; dy? };     // 'around': free area inside
  frame?: string; layout?: MonogramLayoutId;
  license: 'AGPL-3.0-or-later';
}
```

- Objects are ordinary design objects (`Shape::Path` / `Shape::Column`, `StitchKind::Satin` /
  `Fill` / `Run`, `underlay: auto`, `defaultLocks()`), no transform, coordinates rounded to
  0.001 mm. Ids are **stable name-derived UUIDs** (`stableUuid`, FNV-1a, version nibble 8), so the
  data is deterministic and valid for kasnak-core; inserting always gives fresh ids.
- `elementDesign(el, lang)` returns a whole `design.json` (`Design`: meta with the licence note,
  default settings, `defaults_version` = current, palette, objects, one group). Tests check it is plain
  JSON; the scratch review wrote every element as a `.kas` (zip with `design.json`) and ran the real
  CLI (`kasnak info / preview`) on it.
- Threads are generic colours with English and Turkish names (`THREADS`, `localThreadName`); no brand
  codes (D-18 / D-51) — the user's chart matching applies after inserting.

## 3. API

```ts
import {
  ELEMENTS, getElement, CATEGORIES, CATEGORY_NAMES, searchElements, fold,      // catalogue
  ORNAMENTS, FRAMES, getFrame, MONOGRAM_LAYOUTS, getLayout, layoutFont,        // parts
  buildMonogram, estimateBox, placeElement, bezierThrough,                     // monograms
  previewSvg, previewBox, elementDesign, THREADS, localThreadName, plainThread,
  bakeAffine, objectBox, objectsBox, stableUuid,
} from '@kasnak/elements';

getFrame('oval')!.build({ width, height, centre, margin, border?, stitch?: 'satin' | 'bean' | 'run', points?, thread?, idPrefix? })
// → { objects, threads, bounds }
buildMonogram(input, { box: (font, ch) => Rect | null, element: getElement, id? })
// → { objects, threads, bounds, letterIds }
```

- `searchElements(list, query)`: every word must appear in the English or Turkish name or the tags;
  accents and the Turkish dotted / dotless i are folded ("cicek" finds "Çiçek").
- `previewSvg(objects, threads, { padding?, background?, title? })`: an SVG of any objects — fills
  and satin areas filled, satin lines stroked at their width, runs thin, text as SVG text — used for
  every library tile (instant, no engine call, desktop and web).
- `placeElement(el, matrix)` bakes a transform into the geometry (satin line widths are kept: a scaled
  frame border stays its width; mirrored fills mirror their angle).

## 4. How the artwork is made (`src/kit`, `src/ornaments.ts`)

Everything is generated from a few numbers — no clip-art, font outline, trace or third-party drawing
was used. Recipes:

- `taper(centre, width(s))`: a satin **column** along a centre line whose width varies with the
  relative arc length; rail nodes every ≈ 1.4–3 mm and **rungs** at (nearly) every node pair, so the
  stitches stay square to the stroke through tight curls. Strokes with curls at both ends are split
  into two columns (one curl each) so each column's rails stay close in length.
- `veinedLeaf(base, tip, width)`: one column that runs up the left half of the leaf (outline ↔
  midrib) and back down the right half, rungs slanted for a herringbone vein. It **starts and ends at
  the base**, so the next leaf is reached by travel hidden under the stem sewn afterwards: the laurel
  wreath went from 10 trims to 5 and the heart wreath from 11 to 5 (measured with the engine; single
  satin leaves end at their tips, which forces a trim or a visible travel run).
- `petal`, `dot` (two half circles stitched across), `diamond`, `spiral`, `starPoints`, `heartPoints`.
- Digitizing rules (D-47, D-48): satin ≤ 7 mm wide everywhere (tests check every rung and line
  width), fills only for large areas (band, crown body, hearts, stars) with angles chosen per shape,
  stems / vines wide enough (≥ 1.3 mm) for hidden travel, one or two threads per ornament, objects of
  one thread sewn together, nothing over 100 × 100 mm (fits a 4″ hoop).

## 5. Frames (`src/frames.ts`)

A frame is rebuilt for the content it surrounds; the border is never scaled. With `margin` m and
border width b the border's centre line sits m + b/2 outside the content (m + 0.4 for runs). Round
and diagonal frames fit the **content points** (the UI passes the objects' outlines), not only the
box: a round logo gets a circle hugging it, not one around its box corners. Ellipses are offset
numerically (sampled distance ≥ the offset), rhombuses by the exact edge offset, rounded / notched
rectangles grow so their arcs keep the margin at the content's corners. Borders are closed paths
sewn as satin borders (`centre_line`), so width and stitch type stay editable.

## 6. Monograms (`src/monograms.ts`)

Letters are separate text objects (`Shape::Text`, built-in or system fonts, `glyph_stitch: auto`) —
the letters stay editable lettering. Layout uses each letter's **ink box at 10 mm** (the UI measures
them in a scratch document; `estimateBox` is the fallback) and scales it linearly with the capital
height. Rows are centred vertically with a gap of 7 % of the height. The **circle** layout cuts the
circle (diameter = height) into slices, sizes each letter so its natural width fills its slice, and
gives it an envelope (D-54) whose top and bottom curves follow the circle (`bezierThrough`
interpolates the circle at ⅓ and ⅔) — the classic circle-monogram look built from ordinary fonts.
Ornaments are placed by role (around: scaled so the letters fit the inner area; above / below:
scaled to the letters' width; sides: an upright mirrored pair), then the frame is fitted around
letters and ornaments. Objects of one thread sew together except interlocked letters (their order is
their layering); threads are deduplicated.

## 7. Tests and checks

`pnpm --filter @kasnak/elements test` (Vitest, 35 tests): catalogue completeness, EN / TR names,
tags, licence; every object a valid UUID, threads in range, finite geometry, centred, size = bounds,
≤ 100 mm, ≤ 2 threads; satin ≤ 7 mm (every rung), rungs on their rails, closed fills; stable ids;
`elementDesign`; frames keep content inside and the margin + half border at every content corner for
four boxes × three margins, tight fit with points, options (width, bean / run, thread, ids), corner
dots, scallop count; every monogram layout (sizes, accent colour, no overlaps, stacking, envelopes,
interlocking and `remove_overlaps`, couple heart, ornaments by role, frame fit, colour grouping,
centre option, estimates); `bezierThrough`; previews parse as SVG; search folding.

Engine review (scratch, not in the repo): every element and sample monogram exported as `.kas`,
checked with `kasnak info` (numbers above; no warnings) and rendered with `kasnak preview`.

Visual check page: `pnpm --filter @kasnak/elements demo` → <http://localhost:5204> (every element,
frames fitted around a wide and a tall box, monogram samples; `?tr=1`, `&dark=1`).

## 8. Adding an element

1. Draw it in `src/ornaments.ts` with `defineElement({ id, name: {en, tr}, category, tags, role?,
   innerAt?, draw(b) { b.column / b.fill / b.satinLine / b.run … } })` using the kit recipes; use
   `THREADS` keys, never brand colours.
2. Add it to `ORNAMENTS`; run the tests; look at it in the demo and with the engine (`kasnak info`
   for warnings, trims and stitches).
3. Document it in the table above.

## 9. Licence and provenance

All artwork in this package is **original work made for Kasnak** by the ui-elements developer, as
code: shapes are computed from geometric primitives (arcs, spirals, Catmull-Rom curves, parametric
leaf / petal / heart profiles) with our own proportions. No clip-art, embroidery design, font,
monogram font, element library or other software's artwork was copied, traced or used as a template,
and no installed embroidery software was consulted (D-12). Generic motifs (laurel, crown, stars,
hearts, scrolls) are common decorative ideas drawn from scratch. Monogram letters come from Kasnak's
own built-in fonts (D-17, D-55) at run time; no letter shapes are stored here. The package is
licensed like the rest of Kasnak, **AGPL-3.0-or-later**; every element carries
`license: 'AGPL-3.0-or-later'` and its `.kas` form says so in its notes. Contributions must follow the
same rule.
