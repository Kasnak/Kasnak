# Auto-digitize (`kasnak-image`)

Owner: **image team**. Turns a raster image (PNG, JPEG, WebP, BMP, GIF) into **normal editable
objects**: fills (closed paths), satin columns (`Shape::Column` with rails and rungs), satin
centre lines and run lines (paths). It uses classic computer vision only (no AI provider, no
heavy CV crates). Every algorithm is written from scratch (clean room). See `PLAN.md` §6.13.

## API

```rust
pub struct AutoDigitizeOptions {
    width_mm, max_colors, remove_background, detail, min_region_mm2,
    outlines, style, line_art, outline_color, outline_width_mm, outline_style,
}
pub fn auto_digitize(image_bytes: &[u8], options: &AutoDigitizeOptions) -> Result<(Vec<Object>, Vec<Thread>)>;
// additions
pub struct ImageInfo { width_px, height_px, has_transparency, background: Option<Rgb>,
                       content_width_px, content_height_px, suggested_colors, palette: Vec<Rgb> }
pub fn analyze_image(image_bytes: &[u8]) -> Result<ImageInfo>;
pub fn digitize_region(image_bytes: &[u8], pixel: (u32, u32), mm_per_px: f64,
                       options: &AutoDigitizeOptions, tolerance: f64) -> Result<(Vec<Object>, Vec<Thread>)>;
pub const DEFAULT_REGION_TOLERANCE: f64 = 12.0;
pub const MAX_COLORS: usize = 32;       // max_colors is clamped to this
pub const AUTO_MAX_COLORS: usize = 12;  // max_colors = 0 means "automatic, up to 12"
```

Options (serde: struct `#[serde(default)]`, so every field may be omitted; enums are
`snake_case` strings):

| Field (JSON) | Type / values | Default | Meaning |
|---|---|---|---|
| `width_mm` | number | `80` | Final content width. |
| `max_colors` | integer | `6` | Thread colors (background excluded), `0` = automatic (≤ 12), clamped to 32. Line art shares this budget. |
| `remove_background` | bool | `true` | Drop the dominant border color. |
| `detail` | 0..1 | `0.5` | See *Parameters*. |
| `min_region_mm2` | number | `2` | Smaller regions merge into neighbours (salient details excepted). |
| `outlines` | bool | `false` | Contour ("Kontur ekle"): every visible region boundary once, sewn last in one contrasting thread. |
| `style` | `"auto"` \| `"logo"` \| `"illustration"` \| `"photo"` | `"auto"` | Kind of artwork. `auto` = `illustration` when the image has a strong dark thin-line layer, else `logo` (`photo` is never chosen automatically). |
| `line_art` | `"auto"` \| `"on"` \| `"off"` | `"auto"` | Separate dark thin strokes before color reduction. `auto`: on for illustrations / strong line layers, off for photos. |
| `outline_color` | `"#rrggbb"` or `null` | `null` | Contour thread. `null` = the image's darkest line-art color if it has line art, else `#1b1b1b`. |
| `outline_style` | `"run"` \| `"bean"` \| `"satin"` | `"bean"` | Contour stitch (bean = triple run). |
| `outline_width_mm` | number (0.3–10) | `0.9` | Contour width for `"satin"`. |

`auto_digitize` output:
- objects are **centred on the origin** (design origin = hoop centre) and the content is exactly
  `width_mm` wide (height follows the aspect ratio of the content after background removal);
- objects are in **sewing order**; `Object::thread` indexes the returned thread list, which is
  ordered by first use; one thread per color cluster, named descriptively ("Red", "Dark Blue",
  "Light Gray", duplicates get " 2", " 3");
- closed paths: outer rings run **clockwise on screen** (positive `Polyline::signed_area`,
  Y down), holes counter-clockwise; outer ring first, then holes (largest first);
- nodes are corners or smooth Bezier nodes (`PathNode` handles), editable as usual;
- object ids are fresh random UUIDs; everything else is deterministic for the same bytes and
  options.

`analyze_image` is meant for the digitize dialog: image size, transparency, the background
color that `remove_background` would drop, the content size (to show the resulting height for a
given width) and a suggested `max_colors` with its palette (most frequent first).

`digitize_region` is click-to-digitize on a tracing backdrop (PLAN D-36): it flood-selects the
4-connected region of similar color around `pixel` (ΔE76 ≤ `tolerance` to the mean color of
the clicked 3×3 neighbourhood; anti-aliased edge pixels that are more seed than surroundings
are added) and runs the same pipeline on that mask only — fill, satin columns or run lines,
holes kept (holes below `min_region_mm2` are filled). Coordinates are **image pixel space ×
`mm_per_px`**, image top-left at (0, 0), after EXIF orientation; the engine maps them into
design coordinates. Only `detail`, `min_region_mm2` and the contour options (`outlines`,
`outline_color`, `outline_style`, `outline_width_mm`) are used. `tolerance` ≤ 0 or not finite
means 12. One thread: the region's mean color, plus the contour thread (default `#1b1b1b`) with
`outlines` (the region's boundary; skipped when the region is as dark as the contour color).

Errors (`kasnak_core::Error`): undecodable / truncated data → `Parse`; unknown format →
`Unsupported`; too large, zero size, invalid `width_mm` (≤ 0, NaN, > 10 m), invalid
`mm_per_px`, a click outside the image or on a transparent pixel, or an image without
foreground ("nothing to digitize") → `Invalid`. Out-of-range `detail` / `min_region_mm2` are
clamped, not errors. Library code never panics on hostile input.

## Pipeline

| # | Stage | Module | Algorithm |
|---|---|---|---|
| 1 | Decode | `raster` | `image` crate (png, jpeg, webp, bmp, gif decoders only, no rayon). Header checked first: ≤ 32 768 px per side, ≤ 64 MP, decoder budget 512 MiB, so a hostile header fails before any pixel buffer exists. EXIF orientation applied. Converted to RGBA8. |
| 2 | Preview + background | `prepare` | Box-reduced preview (≤ 1024 px). Transparent pixels (α < ½) are always background. With `remove_background`, unless the border is mostly transparent, the most frequent border color (5-bit bins, refined by a ΔE 12 mean shift) is the background color if it covers ≥ 30 % of the border; tolerance adapts to the border noise σ: `ΔE76 = clamp(3σ + 7, 9, 20)`. |
| 3 | Background mask | `prepare::background_mask` | Pixels matching the background color are flood-filled from the image border. **Enclosed** matching areas are background only when they have the *same paint*: their mean color is within `max(1.2, 1.5σ)` ΔE of the border background (letter counters, the inside of a ring). A slightly different near-background color stays foreground — a white (#fff) goat head on an off-white (#f7f7f7) page is digitized, not dropped. |
| 4 | Auto-crop + working raster | `prepare`, `raster` | Content box from the preview, cut from the **full-resolution** image (+ 3 working px margin), integer box reduction then a separable tent resample (alpha-premultiplied). Working size: longest side = `long_mm / px_target`, clamped to `[300, max_side]`, never more than 8× the source. Small images are enlarged on purpose: anti-aliased edges then give sub-pixel-smooth contours. |
| 5 | Denoise | `prepare::bilateral` | 5×5 bilateral filter in CIELAB (σs 1.5 px, σr 5 ΔE; LUT weights; exact shortcut for uniform windows). |
| 5a | Line-art detection | `lineart::detect` | **Before color reduction.** Black top-hat on L\*: `closing(L) − L` with a square window a little wider than the widest line (1.2 mm; separable sliding max/min, O(n)). Candidates: darker than the closing by ≥ `line_contrast` ΔL\* and L\* ≤ 50; transparent / background pixels count as white so silhouette outlines are found. The stroke **core** (darkest candidate in 3×3) must be near-black (L\* ≤ 35, chroma ≤ 25): dark *colored* shading strokes (folds on a red coat) stay regions of their color. Connected candidates are line art when thin (ridge width ≤ 1.2 mm + 1 px) and elongated (length ≥ 3 × width, ≥ 1.5 mm). **Large dark areas** (a black shirt) are not filled by the closing and never become lines; **blobs** attached to strokes (pupils on an iris ring, shadow wedges) — thicker than 1.8 × the median stroke radius and ≥ 0.2 mm² — are cut out and stay regions. Line colors: per-pixel core color, clustered (k ≤ 3, ΔE 15), so anti-aliasing does not split black into black + gray. |
| 5b | Style | `lib` | `style: auto` becomes `illustration` when line art is *strong*: total centre-line length ≥ 2 × (width + height) of the design, else `logo`. |
| 5c | In-painting | `lineart::inpaint` | Line pixels plus an anti-aliasing halo (⌈enlargement⌉ px) take the color of the nearest pixel outside (multi-source BFS): each side of a line keeps its own color up to the line's centre, so the skin under a face outline is one complete region and the lines are emitted separately (stage 13a). |
| 6 | Color reduction | `quantize` | *Mixed* (anti-aliased) pixels are detected: the color lies on the Lab segment between two opposite neighbours 1 or 2 **source** pixels away (scaled with the enlargement factor) that differ by ≥ ΔE 10, between 2 % and 98 % of the way. Pure pixels are binned (2 ΔE Lab cells) and clustered with weighted k-means (k-means++ seeding, heaviest bin first, fixed-seed SplitMix64 → deterministic; ≤ 40 Lloyd iterations). Clusters closer than **ΔE00 8** are merged. Clusters with fewer pixels than one minimum region are dropped. Mixed pixels take the closest color among pure pixels within ±2 source pixels, the background included. |
| 7 | Segmentation | `segment` | 4-connected components per label. Regions below `min_region_mm2` merge into the neighbour sharing the longest border (smallest first); a foreground speck whose dominant neighbour is the background is dropped; enclosed background specks are filled; background touching the image border is never merged. **Salient details** survive below the minimum: a region of at least `min_salient = min_region × lerp(0.6, 0.1, detail)` (× 0.7 for illustrations) whose color differs from its dominant neighbour by ΔE00 ≥ 20 (an eye, a button, a pupil) is kept. **Fringe cleanup**: a thin region (area / border ≤ 1 source px) between two differently colored regions whose color is a blend of theirs merges into the closer one (a black outline between red and blue is not a blend and stays). Illustrations only: thin color slivers (stroke width < 0.8 mm) merge into their dominant neighbour unless they contrast with it by ΔE00 ≥ 30 (an iris band, a highlight). |
| 8 | Classification | `classify` | Exact Euclidean distance transform to region boundaries; at ridge pixels the local stroke width is `2·(dt + ½)`. `typ` = 75th percentile, `line` = 90th percentile; elongation = `area / typ²`. Rules below. |
| 9 | Line art → columns | `columns`, `skeleton` | See *Satin columns*. |
| 10 | Order | `order` | See *Sewing order*. |
| 11 | Overlap | `distance::grow_region` | Each fill grows (geodesic 5×5 chamfer distance, within ~2 % of Euclidean) into the touching objects sewn **after** it: by the overlap distance under fills and satin shapes, and under line art (columns, satin lines, runs) **up to the line's medial axis plus an underlap** of `min(overlap, ¼ width)` — per pixel, `d ≤ dt + 1 + u` — so the satin covers the seam with margin and no fill shows outside it. Under fills the growth stops at the typical half width of a line region (a blob in a network is not a stroke). **Small holes** (≤ 6 mm²) made only of fills sewn later are filled: the iris continues under its pupil, so the ring keeps its width when the pupil's stitches spread. A fill sewn after a small detail it surrounds (the color order could not put the detail on top) keeps a 0.2 mm margin from it (about its pull compensation). A fill sewn after a touching satin (or, in illustrations, a run line) still overlaps its edge by the overlap distance. Nothing grows into the background. |
| 12 | Vectorise | `trace` | Crack following along pixel edges (inside on the right, right turn first at saddles = 4-connectivity); vertices are pixel-edge **midpoints**. Corner-preserving smoothing (corners = local maxima of the turning angle over ±4 samples above 40°; other vertices get [1 2 1]/4 passes); points on the image frame stay put. Douglas–Peucker. Bezier: vertices turning more than `corner_deg` (and frame points) are corners, the others get Catmull-Rom tangents (handles ⅓ of the adjacent segment). |
| 13 | Lines | `skeleton` | Zhang–Suen thinning (candidate-list implementation: cost ∝ area, not area × width), redundant staircase pixels removed (Yokoi number = 1). Graph: node pixels (degree ≠ 2) clustered; spurs pruned (relative to the local stroke radius for line art); short edges between junction nodes contracted; pass-through nodes merged. **Satin lines** (0.8–1.2 mm) and **columns**: strokes without retracing — edge ends paired at each node by straightest continuation measured past the junction zone (bend < 60° at junctions). **Run lines** (< 0.8 mm): one Chinese-postman trail per component. Networks with more than 64 branch ends (a whole picture's boundaries, hatching) give strokes without a limit instead of nothing. Lines shorter than 1 mm are dropped. Running-stitch length follows the curve: `√(0.8 · R)` for the typical (20th percentile) radius of curvature R, between 0.8 mm and the base length, so a 2 mm iris ring stays round. |
| 13a | Line-art objects | `lines::mask_lines`, `lines::bridge` | Per line color: the mask is closed (dilate + erode 1 px) so 1–2 px breaks vanish, thinned and split into pieces per network — trails (runs) below 0.8 mm width, strokes (satin centre lines of the measured width, `centre_line = true`) from 0.8 mm. Stitch by width: **run** (< 0.5 mm), **bean** ×3 (0.5–0.8 mm), **satin line** (≥ 0.8 mm). Pieces shorter than `lerp(2.5, 1.5, detail)` mm are dropped; open ends closer than 1.2 mm are joined (same stitch class). |
| 13b | Contours (`outlines`) | `lines::boundary_lines` | Region boundary cracks drawn on a 2× grid, each crack once (a boundary shared by two regions is one line, plus the outer silhouette), thinned and traced as strokes, joined at ends < 1.2 mm, pieces < `lerp(2.5, 1.5, detail)` mm dropped. Not drawn: between two background areas, against run-line regions, against regions closer than ΔE76 20 to the contour color (a black fill gets no black contour), and within 2 px of line art (no duplicates of the line-art pass). |
| 14 | Line block | `lib::chain_line_objects` | Line art and contours are sewn **last**, one block per thread; region objects of those colors (black fills) join the same nearest-neighbour tour (open lines entered at the nearer end, closed shapes at their closest point), starting where the regions ended. |

## Classification rules

| Result | Condition | Parameters set |
|---|---|---|
| Satin line (centre-line path, `centre_line = true`; rings closed) | a *line*: `line` width ≤ **1.2 mm**, widest spot ≤ 3 mm, line elongation `area / line²` ≥ **4**, not a compact shape whose only holes are small details (an iris around its pupil, an "o": isoperimetric ratio ≥ 0.45, holes ≤ 2.9 mm²); and width ≥ **0.8 mm**. A satin line that fans (see below, threshold 0.3) over > 10 % of its length — an eye white around the iris — becomes a small fill | `Satin` with `width` = measured width (+ ½ px estimate bias, rounded up to 0.1 mm) |
| `Run` (centre line) | a line (as above) narrower than **0.8 mm** | length `√(0.8·R)` clamped to 0.8–2.0 mm (curvature); `repeats` 3 (bean) if ≥ 0.5 mm wide, else 1 |
| Satin columns | `typ` ≤ **6 mm**, `line` ≤ **10 mm**, elongation ≥ **3**, and the columns cover the region well: ≤ 25 % left uncovered, ≤ 12 % covered twice (a star, whose arms meet in a wide core, stays a fill), either holes (a line-art network) or columns at least 3× as long as their widest point (a wedge stays a fill), **no fanning** over more than 10 % of the length, and not a small piece (< 25 mm²) cut into more than two columns (a shadow crescent in an eye) | `Shape::Column` per stroke, `SatinParams { width: median width, ..default }` |
| `Fill` | everything else (compact dots such as pupils included) | one **design-wide angle**: 45°, or perpendicular to the principal axis of all fills together when the design is clearly elongated (axis ratio ≥ 1.5); a region keeps its own perpendicular angle only when it is clearly elongated (axis ratio ≥ 3). Spacing / stitch length: `FillParams` defaults (density convention per PLAN D-33) |

`style: photo` turns every satin candidate into a fill and disables line art.

**Fanning.** Where the stitch direction turns fast compared with the half width, the inner rail
collapses and the stitches fan out radially. Compression = (direction turn per px, measured
over one column width so pixel noise does not count) × half width. Columns (variable width,
following the shape — horns, curved outlines) fan above **0.5**; constant-width satin lines
above **0.3**. More than 10 % fanning length → fill.

A closed-path satin (automatic columns) is only a fallback when a stroke-like region cannot be
decomposed.

## Satin columns (line art)

`columns::decompose` turns a stroke-like region — a horn, an outline, a whole black line-art
network with branches and holes — into one satin column per stroke, the way a digitizer draws
line art:

1. Skeleton and strokes (above). Each horn, each outline arc is its own stroke; a ring is one
   closed stroke.
2. Per stroke: smooth centre line; **free ends extended to the tip** of the shape along the end
   direction; samples every 0.4 mm; at each sample both rails are found by **casting rays along
   the normal to the region boundary** (variable width; tapered tips come out naturally). Rays
   that escape into a junction or another branch (longer than 1.35 × the distance-transform
   half width + 1.5 px) fall back to that half width. Half widths are smoothed (±2 samples)
   and capped at 5 mm (10 mm columns). Rungs every 2.5 mm keep stitches perpendicular to the
   centre line through turns. Stubby pieces shorter than 1.2× their width are dropped.
3. Rails are smoothed, simplified and turned into Bezier nodes like every other path
   (`Shape::Column { rail_a, rail_b, rungs }`; closed rails for a ring).
4. Coverage: the columns are rasterised; uncovered parts of the region (wide junction blobs,
   a nose blob, gaps between columns) more than 1 px from any column are grown 1.5 px +
   overlap under the columns and emitted as **one fill object** (several outer rings) sewn
   just before the columns. Pieces under 0.25 mm² are ignored.
5. Columns are chained greedily by nearest end (reversed when the far end is closer),
   starting with the longest, to minimise jumps.

## Sewing order

- Layer rank: fills (0) → satin shapes (1) → **line art** (2: column regions with holes or
  separating ≥ 3 regions, satin lines, runs). In **illustrations** and **photos** every region
  is rank 0 (outlines come from the line-art layer; colored lines are shading strokes) so each
  color can be one block.
- **Hard constraints** between touching regions: the lower rank first (line art and satins on
  top of the fills they touch). Touching fills need none — the earlier one extends under the
  later one.
- **Soft constraints**: a small detail (≤ 25 mm² and at least 2× smaller than the touching
  region) preferably goes on top of it — eye white on skin, iris on eye white. Weighted by the
  detail's area, they steer the color order but never split a color.
- **Color blocks**: the color order is built greedily (fewest violated hard constraints, then
  `depth`, then larger area) and improved by moving single colors while that lowers
  `(hard violations, line colors not last, soft violations)`. For fills `depth = −(convex-hull
  area of all fills of that color)`: a background color shown in pieces around the subject (the
  red circle behind a goat head) goes first, small details last. The line-art and contour colors
  (and regions of those colors) always go last. Each color block takes every item whose
  predecessors are done (nearest bounding box first, so short jumps without trims); a color is
  split only when hard constraints force it.
- Line art and contours: see stage 14.

## Parameters

| Option | Effect |
|---|---|
| `width_mm` | Final content width. Also sets the working pixel size. |
| `max_colors` | Upper bound for k (background excluded). Fewer colors when the image has fewer. `0` = automatic (up to 12). Clamped to 32. A line-art color that would exceed it uses the closest region color within ΔE00 30 (black outlines in a near-black navy). |
| `remove_background` | Remove the dominant border color (flood fill + same-paint enclosed areas). Transparency is always background. With `false`, an opaque background becomes a (large, first) fill. |
| `detail` (0..1) | See the table below. |
| `min_region_mm2` | Smaller regions are merged into their dominant neighbour or dropped (salient details excepted); also the minimum cluster size. |
| `outlines` | Contour in one contrasting thread, sewn last (stage 13b): `outline_color` (auto = line-art color or `#1b1b1b`), `outline_style` run / bean (default) / satin of `outline_width_mm` (default 0.9). |
| `style` | `logo`: columns, line art only when strong. `illustration`: line art always (unless `line_art: off`), flat layer ranks, thinner salient details (× 0.7), thin slivers merged. `photo`: fills (and thin shading lines) only, no line art, flat layer ranks (one block per color). `auto`: `illustration` or `logo` (stage 5b). |
| `line_art` | `on` / `off` force the line-art pass; `auto` = on for `illustration` and strong line layers, off for `photo`. |

What `detail` controls (linear from 0 to 1):

| Quantity | detail 0 | detail 1 |
|---|---|---|
| working pixel size / longest side | 0.18 mm / ≤ 700 px | 0.07 mm / ≤ 1200 px |
| path tolerance (DP), corner angle, smoothing passes | 0.18 mm, 65°, 6 | 0.05 mm, 45°, 3 |
| smallest salient detail (× `min_region_mm2`; × 0.7 in illustrations) | 0.6 | 0.1 |
| line-art contrast (ΔL\* against the surroundings) | 26 | 20 |
| shortest line-art / contour piece | 2.5 mm | 1.5 mm |
| run stitch length of line art / contours (before curvature) | 2.5 mm | 1.8 mm |

Measured on the anime illustration (see *Illustrations*; 96.5 mm, 12 colors): detail 0 → 120
objects, 245 mm of lines, 152 trims, 45 min; 0.5 → 150 objects, 421 mm, 186 trims, 49 min;
1 → 189 objects, 606 mm, 207 trims, 53 min (always 12 color blocks).

## Comparison with an expert digitization

Measured on a real logo (red circle, white goat head, black line art; 92.5 mm wide) against a
professional's version made in commercial software, with stitch statistics per color block
(PM scripts `analyze.js` / `rows.js`):

| | expert | before | after | with line art / contours (current) |
|---|---|---|---|---|
| order | red → white → black | black → red (white head lost) | red → white → black | red → white → black |
| black: direction coherence (1 = parallel) | 0.13 (satin) | 0.66 (tatami) | 0.16 (satin columns) | 0.19 (satin columns) |
| red covered | 1720 mm² | 1289 mm² | 2099 mm² (under the black satin) | 2213 mm² |
| white covered | 3319 mm² | — | 3355 mm² | 3706 mm² |
| fill angles | one (−60°) | 17° / 18° / 45° | one (45°) | one (45°) |
| fill row gap | 0.20–0.22 mm | 0.41 mm | 0.39 mm (before D-33) | 0.20–0.21 mm |

The logo has no thin line layer (strokes of 2–5 mm), so `style: auto` stays `logo` and the black
line art stays satin columns.

## Illustrations (line art)

Anime illustration (2100 × 1950 px, transparent background), 12 colors, detail 1:

| | before (old pipeline, owner's file) | 96.5 mm | 150 mm | 96.5 mm, `line_art: off` |
|---|---|---|---|---|
| objects | 167 | 189 | 248 | 243 |
| color blocks (threads) | 34 (12) | **12** (12) | 12 (12) | 20 (12) |
| trims | 208 | 207 | 300 | 286 |
| stitches | 15 593 | 14 588 | 28 853 | 16 133 |
| sewing time | ≈ 71 min | ≈ 53 min | ≈ 85 min | ≈ 69 min |
| run / satin-line length | — | 606 mm | 856 mm | 678 mm |

Visual result: the skin is one complete fill under the black outlines; eyes keep their white,
gold iris and black pupil (sewn on top of the skin, the iris continuing under the pupil); the
outlines are black runs / bean lines sewn last; gloves, shirt, belt buckle and chain read. At
96.5 mm an iris is ≈ 1.5 mm wide, which is near what a fill can show; at 150 mm the eyes are
clear. With `outlines`, ≈ 820 mm of contours are added in the line-art color without
duplicating the line-art lines.

## Limits

- Input: ≤ 64 MP, ≤ 32 768 px per side, decoder allocations ≤ 512 MiB; working image ≤ 4 MP
  (in practice ≤ 1200 × 1200).
- Performance (release, 1000 × 1000 logo, detail 1): ≈ 0.6–1.2 s on a busy dev machine
  (ignored test `timing_1000px_logo_under_two_seconds`, budget 2 s); the 2100 px illustration
  above ≈ 1.2 s.
- Single-threaded, no filesystem, compiles for `wasm32-unknown-unknown`.

## Known gaps / ideas

- **Trims** on busy illustrations stay high (≈ 200 at 96.5 mm for the example: 58 separate
  line-art networks and 18 black fills in the last block alone, plus scattered shading pieces
  per color). Fewer would need travel runs hidden under later fills (stitch planner) or a
  coarser `detail`.
- `style: auto` never picks `photo`; painterly images (soft shading) give many small fills —
  choose `photo` and a lower `detail` for them.
- Enclosed areas with exactly the background paint are dropped (letter counters); intentional
  details of exactly that color inside the design are dropped too (`remove_background = false`
  keeps them, but then the outer background is stitched as well).
- Columns at junctions overlap; junction blobs and very wide parts are filled under the
  columns. Columns wider than 7 mm are sewn as split satin by the stitch generator.
- Wedge-like satin pieces and stars stay fills; very short strokes between nearby junctions
  are left to the junction fill.
- Light hair highlights close to the hair color merge into it at 12 colors.
- Thread colors are the cluster colors; mapping to a thread chart is left to the caller.

## Testing

- Unit tests per module (Lab/CIEDE2000, fast cube root, resampling, background mask, EDT,
  chamfer growth, crack tracing, DP, smoothing, thinning, stroke graph and Euler trails,
  k-means, segmentation, fringe cleanup, classification, columns (tapered horn, ring + horns,
  fanning of tight rings), line art (sliding max/min, thin lines vs blobs), line geometry
  (shared boundary once, stroke width, very branched networks, curvature radius), depth and
  soft-constraint ordering, region selection).
- Integration tests (`tests/auto_digitize.rs`, `tests/digitize_region.rs`,
  `tests/illustration.rs`) on images drawn in code (`tests/support`): sizes and areas, holes,
  layering, no-gap coverage, satin columns and lines, ring + curved horns → variable-width
  columns, background → subject → line art order with a white subject on an off-white page,
  underlap to the column centre, single fill angle, anti-aliasing, `max_colors`, determinism,
  hostile input, EXIF, `analyze_image`, click-to-digitize (pixel space, tolerance, line art,
  contour, errors), every file in `tests/samples/images/`, an ignored release timing test, and
  for illustrations: a cartoon face (thin black outlines → runs sewn last, the skin one fill
  reaching the outline centre), a big black blob next to thin black lines (blob = fill, lines
  = runs), auto style on a line-art picture, one color block per color for scattered details,
  small eye details on top (skin → white → iris → pupil, iris without a pupil hole), contours
  (one contrasting block, shared edge once, satin style and color, a brick wall with many
  junctions) and the option serde names.
- Visual review tool (outputs go to `target-image/`, never commit them):

  ```sh
  cargo run -p kasnak-image --release --example digitize_preview -- <image> [--width MM] [--colors N] [--detail D] [--outlines] [--keep-bg] [--scale PX_PER_MM] [--line-art auto|on|off] [--style auto|logo|illustration|photo]
  cargo run -p kasnak-image --release --example digitize_preview -- --synthetic
  cargo run -p kasnak-image --release --example digitize_preview -- --stress
  ```

  It writes `<name>.svg`, `<name>.preview.png` (fills flat, satin hatched, columns with their
  stitch direction) and a copy of the source.
