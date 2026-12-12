# @kasnak/garments

Original, recolourable product artwork for the **product preview** (PLAN.md D-37): the user sees
their embroidery on a T-shirt, hoodie, cap, towel… at real size. The package holds the artwork
(SVG generated in TypeScript), real-world sizes and industry-typical embroidery placements. The ui
team builds the preview screen on top of it.

Source-only TypeScript package (`main: src/index.ts`), no runtime dependencies, Vitest tests,
visual check page in `demo/`. Owner: **visual** team (`packages/garments`, this file).

## 1. Catalogue

16 views of 14 products. Sizes are millimetres. *Artboard* = the SVG viewBox (item + a margin for
its soft shadow); *item* = the item's own bounding box (`itemBoundsMm`).

| id | name (en / tr) | category | artboard | item | real size it represents |
|---|---|---|---|---|---|
| `tshirt-front` | T-shirt (front) / Tişört (ön) | tops | 900×790 | 835×734 | adult M: chest 520, length 734 from HPS |
| `tshirt-back` | T-shirt (back) / Tişört (arka) | tops | 900×790 | 835×734 | same garment, back |
| `polo-front` | Polo shirt (front) / Polo yaka tişört (ön) | tops | 920×820 | 852×753 | adult M: chest 536, front length 727, drop-tail back |
| `sweatshirt-front` | Sweatshirt (front) / Sweatshirt (ön) | tops | 1320×765 | 1251×695 | adult M crew, raglan, chest 560 |
| `hoodie-front` | Hoodie (front) / Kapüşonlu sweatshirt (ön) | tops | 1330×1060 | 1264×995 | adult M, chest 568, length 695, hood laid flat |
| `hoodie-back` | Hoodie (back) / Kapüşonlu sweatshirt (arka) | tops | 1330×1060 | 1264×1000 | same garment, back |
| `jacket-back` | Jacket (back) / Mont (arka) | outerwear | 1150×725 | 1084×654 | adult M work/coach jacket, chest 580 |
| `dress-front` | Dress (front) / Elbise (ön) | dresses | 720×1022 | 656×966 | women's M A-line, bust 460, length 966 |
| `bodysuit-front` | Baby bodysuit (front) / Bebek badi (ön) | baby | 440×478 | 369×404 | 6–12 months, chest 230 |
| `cap-front` | Cap (front) / Kep şapka (ön) | headwear | 250×222 | 224×172 | adult structured six-panel cap |
| `beanie-front` | Beanie (front) / Bere (ön) | headwear | 260×286 | 218×237 | cuffed rib beanie, 78 mm cuff |
| `tote-front` | Tote bag / Bez çanta | bags | 440×772 | 384×698 | 380×420 body, 25 mm handles, 280 mm drop |
| `apron-front` | Apron / Önlük | home | 1000×1150 | 914×1079 | bib apron 700 wide, 850 long, ties and neck strap |
| `towel-corner` | Bath towel (corner) / Banyo havlusu (köşe) | home | 620×470 | 579×440 | close-up of a 70×140 cm towel's lower right corner |
| `cushion-front` | Cushion / Kırlent | home | 500×500 | 454×452 | 45×45 cm cushion |
| `napkin-front` | Handkerchief / napkin / Mendil / peçete | home | 340×346 | 301×301 | 30×30 cm |

### Placements (industry-typical maximum design sizes, mm)

| view | placements (`id` width×height, centre) |
|---|---|
| `tshirt-front` | `left-chest` 100×100 at (545, 214) · `centre-chest` 250×130 · `full-front` 280×330 · `left-sleeve` 80×70 rotated −60° |
| `tshirt-back` | `back-yoke` 260×80 · `full-back` 300×360 |
| `polo-front` | `left-chest` 100×90 · `right-chest` 100×90 · `left-sleeve` 75×60 rotated −62° |
| `sweatshirt-front` | `left-chest` 100×100 · `centre-chest` 250×130 · `full-front` 300×330 · `left-sleeve` 80×80 rotated −38° |
| `hoodie-front` | `left-chest` 100×100 · `centre-chest` 250×130 (between drawstrings and pocket) · `left-sleeve` 80×80 rotated −34° |
| `hoodie-back` | `back-yoke` 250×70 (below the hood) · `full-back` 300×330 |
| `jacket-back` | `back-yoke` 260×70 (between collar and yoke seam) · `full-back` 300×300 (between the panel seams) |
| `dress-front` | `left-chest` 80×80 · `neckline` 180×60 · `skirt` 260×260 · `hem-border` 380×70 |
| `bodysuit-front` | `chest` 100×90 · `left-chest` 50×50 · `tummy` 130×100 |
| `cap-front` | `cap-front` 110×55 (bottom ≈ 12 mm above the brim) |
| `beanie-front` | `cuff` 100×45 · `front` 110×70 (above the cuff) |
| `tote-front` | `tote-centre` 250×250 |
| `apron-front` | `apron-chest` 200×150 · `pocket-left` 160×90 · `pocket-right` 160×90 |
| `towel-corner` | `towel-corner` 150×120 (above the border, near the corner) · `towel-border` 260×44 (on the woven band) |
| `cushion-front` | `cushion-centre` 280×280 |
| `napkin-front` | `napkin-corner` 70×70 (monogram) · `napkin-centre` 150×150 |

Conventions used (best judgement from common embroidery/decoration practice, documented so they
can be tuned): **left chest** = the wearer's left, i.e. the viewer's right in a front view, centred
≈ 95–100 mm from the centre line and ≈ 190 mm below the high point of the shoulder (HPS), area up to
100×100 mm (4″×4″). **Centre chest** starts ≈ 75–100 mm below the front neck. **Full front/back**
≤ 300×360 mm (12″×14″, jumbo-hoop territory). **Back yoke** sits ≈ 50 mm below the back collar,
≤ 80 mm high. **Sleeve**: centred along the sleeve axis, rotated with the sleeve so the design's
"up" points to the shoulder (`rotationDeg` = sleeve angle − 90°). **Cap front**: 4.25–4.5″ × 2.25″,
bottom ≈ ½″ above the brim. **Tote centre** 250×250 on a 380×420 bag. **Towel**: monogram near the
corner above the dobby border, or text on the border.

## 2. Coordinate system

- **Item coordinates = SVG user units = millimetres**, origin at the artboard's top-left, **Y down**
  — the same convention as the engine and `@kasnak/renderer` (`docs/contracts.md`).
- `viewBox="0 0 W H"` with `W×H = sizeMm`; the root also has `width="Wmm" height="Hmm"`, so an
  `<img>` of it has its true physical size at 96 dpi. CSS can resize it freely.
- `itemBoundsMm` is the bounding box of `outline` (the item's silhouette) inside the artboard. For
  the cropped `towel-corner` view the towel continues beyond the left/top edges and fades out.
- Placements: `center` in item coordinates; `maxSize` is measured in the area's own frame, which is
  rotated clockwise by `rotationDeg` (SVG convention) around `center`.

## 3. API

```ts
import { GARMENTS, getGarment, productViews, placementTransform, placementCorners,
         CATEGORY_NAMES, FABRIC_COLORS, isFabricColor, normalizeColor } from '@kasnak/garments';

const tee = getGarment('tshirt-front')!;
const svg = tee.svg('#1f2b4a');                 // full SVG document string, transparent background
const t = placementTransform(tee, 'left-chest', designBoundsMm);
// t.scale === 1, t.translateMm, t.rotationDeg, t.fits, t.fitScale,
// t.matrix = [a, b, c, d, e, f] (design mm → item mm), t.svgTransform = 'matrix(...)'
```

- `GARMENTS: Garment[]` in display order; `getGarment(id)`; `productViews(productId)` (e.g. the
  front and back of `tshirt`); `CATEGORY_NAMES[category]` → `{ en, tr }`.
- `Garment`: `id`, `productId`, `name {en,tr}`, `category`, `view` (`front` | `back` | `corner`),
  `sizeMm`, `itemBoundsMm`, `outline` (SVG path data), `placements`, `defaultColors` (first = default),
  `svg(fabricColor, { idPrefix?, shadow? })`, `shadingMask(fabricColor?, options?)`.
- `svg()` accepts `#rgb`, `#rrggbb`, `#rrggbbaa` (alpha ignored) and `rgb()/rgba()`; anything else
  throws `TypeError` — validate user input with `isFabricColor` / `normalizeColor`.
- Every call uses a fresh id prefix, so many SVGs can be inlined in one page; pass `idPrefix` for
  deterministic output (caching, snapshots).
- `placementTransform(garment, placementId, designBoundsMm)`: the design's bounding-box centre goes
  onto the placement centre at real size, then rotates by the placement's `rotationDeg` around it.
  `fits` is false when the (unrotated) design is larger than `maxSize` in either direction;
  `fitScale` is the largest uniform scale ≤ 1 that would fit (for a "shrink to fit" hint).
  Unknown placement ids throw `RangeError`.
- `placementCorners(placement)` gives the four corners (item mm) to draw the area outline.
- `FABRIC_COLORS`: 18 generic blank-garment colours with en/tr names.

### Building the preview (for the ui team)

1. Draw `garment.svg(colour)` with a mm→px scale `zoom` (e.g. `<img>` or inline SVG sized
   `sizeMm × zoom`).
2. Draw the realistic stitch render on top with the same scale, transformed by
   `placementTransform(...).matrix` (item px = zoom × matrix × design mm). With the renderer's view
   math: `centerX/Y` in item mm and `zoom` in px/mm, using `matrix` to map the design first.
3. Optionally composite `garment.shadingMask(colour)` over the stitches only (e.g. 2D canvas
   `globalCompositeOperation = 'source-atop'` on the stitch layer, opacity 0.6–1) so the embroidery
   follows the fabric folds. The mask is black/white translucency only and is transparent outside
   the item.
4. Show the placement area with `placementCorners` and warn when `fits` is false.
5. Cache SVG strings per (garment, colour): generating one takes a few milliseconds.

## 4. How the artwork works

- `src/kit/geom.ts`, `path.ts`: vectors, path building (mirrored halves via `symPath`, `bend`,
  Catmull-Rom `smooth`, strap/cord bands) and flattening for bounds and point-in-outline tests.
- `src/kit/color.ts`: `tonesFor(colour)` derives inside/under/stitch/edge colours and the opacity of
  black shadow and white highlight layers from the fabric's perceptual lightness: shadows are
  stronger on light fabric, highlights stronger on dark fabric, so white, black and saturated
  colours all keep visible folds.
- `src/kit/render.ts`: drawing context with unique ids; shading vocabulary — drop shadow (ambient +
  contact), `volume` (lit centre, light from the top, soft rim where fabric turns down), `fold`
  (shadow streak + highlight ridge), fabric `grain` (fractal noise), `stitch`, `groove`, `ribs`.
- `src/kit/top.ts`: parametric flat-laid top (neck, shoulder, sleeve, cuff, underarm, custom lower
  part) shared by tees, polo, sweatshirt, hoodie, jacket, bodysuit and dress.
- `src/kit/parts.ts`: crew neck, back collar, cuffs, hem bands, buttons, eyelets, snaps, straps,
  drawstrings, bar tacks, sleeve placements.
- `src/kit/item.ts`: `makeGarment(def)` renders layers in a fixed order: shadow → edge → base fill →
  `base` (parts) → clipped grain + volume + `folds` → `details` (seams, ribs, hardware) → `over`.
  The shading mask reuses volume + folds.

### Adding an item

1. Create `src/items/<name>.ts`. Pick an artboard in mm: the real item size plus ≈ 2.5× the shadow
   size on each side (default shadow ≈ 1.4 % of the larger side).
2. Build the silhouette: for tops use `buildTop` (relative coordinates from the centre line and the
   HPS); otherwise `symPath` for symmetric items or `pathD` for others. Only M/L/Q/C/Z commands.
   Several subpaths are a union: keep them all clockwise (`symPath` and `bandD` do).
3. Export `makeGarment({ id, productId, name: {en, tr}, category, view, sizeMm, outline,
   placements, defaultColors, draw })`. `draw(ctx)` returns `{ base, folds, details, over }` strings
   built with the kit; use `ctx.t` tones, never fixed fabric colours. Optional: `rim` (which edges
   get the turning-down shade), `shadowPath`, `light`, `grain`, `mask`.
4. Add it to `GARMENTS` in `src/catalog.ts`, document it in the tables above.
5. Run the tests (placements must lie inside the outline, the SVG must parse) and look at it in
   the demo in white, black and a saturated colour, on a light and a dark page.

## 5. Visual check page

`pnpm --filter @kasnak/garments demo` → <http://localhost:5191>. Every item in three colours with
the placement areas; toolbar: item filter, custom colour, placements on/off, shading mask applied to
sample patches, dark page. URL parameters for scripted checks: `?item=<id>`, `&colors=%23hex,%23hex`,
`&placements=0`, `&mask=1`, `&dark=1`, `&crop=x,y,w,h` (mm, zoom into a detail).

## 6. Tests

`pnpm --filter @kasnak/garments test` (Vitest; the SVG parsing test runs in jsdom):
catalogue completeness and names; every SVG (16 views × 7 colours) parses as XML with
`viewBox = 0 0 sizeMm` and mm width/height; shading masks parse; transparent background and shadow;
fabric colour applied and stitch tones adapt (darker on white, lighter on black); invalid colours
rejected; ids unique per call and every `url(#…)` resolves; item bounds inside the artboard; every
placement rectangle (edges sampled every 2 mm, rotation included) lies inside the outline;
left-chest convention; `placementTransform` (real size, centring, rotation, `fits`, `fitScale`).

## 7. Licensing

All artwork in this package is **original work drawn for Kasnak** by the visual team, as code: no
mock-up library, stock photo, product photo or other software's artwork was copied, traced or used
as a template. Garment features (collars, plackets, cuffs, kangaroo pockets, dobby borders…) are
generic construction elements, drawn from scratch with our own proportions. No brand marks or
labels appear. The package is licensed like the rest of Kasnak, **AGPL-3.0-or-later**; the artwork
may be used and modified under that licence. Contributions must follow the same rule: draw new
items yourself; never trace or derive from third-party mock-ups or photos.
