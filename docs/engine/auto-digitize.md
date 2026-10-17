# Auto-digitize (`kasnak-image`)

Owner: **image team**. Turns a raster image (PNG, JPEG, WebP, BMP, GIF) into **normal editable
objects**: fills (closed paths), satin columns (`Shape::Column` with rails and rungs), satin
centre lines and run lines (paths). It uses classic computer vision only (no AI provider, no
heavy CV crates). Every algorithm is written from scratch (clean room). See `PLAN.md` §6.13.

## API

```rust
pub struct AutoDigitizeOptions { width_mm, max_colors, remove_background, detail, min_region_mm2, outlines }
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
design coordinates. Only `detail`, `min_region_mm2` and `outlines` of the options are used.
`tolerance` ≤ 0 or not finite means 12. One thread: the region's mean color.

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
| 6 | Color reduction | `quantize` | *Mixed* (anti-aliased) pixels are detected: the color lies on the Lab segment between two opposite neighbours 1 or 2 **source** pixels away (scaled with the enlargement factor) that differ by ≥ ΔE 10, between 2 % and 98 % of the way. Pure pixels are binned (2 ΔE Lab cells) and clustered with weighted k-means (k-means++ seeding, heaviest bin first, fixed-seed SplitMix64 → deterministic; ≤ 40 Lloyd iterations). Clusters closer than **ΔE00 8** are merged. Clusters with fewer pixels than one minimum region are dropped. Mixed pixels take the closest color among pure pixels within ±2 source pixels, the background included. |
| 7 | Segmentation | `segment` | 4-connected components per label. Regions below `min_region_mm2` merge into the neighbour sharing the longest border (smallest first); a foreground speck whose dominant neighbour is the background is dropped; enclosed background specks are filled; background touching the image border is never merged. **Fringe cleanup**: a thin region (area / border ≤ 1 source px) between two differently colored regions whose color is a blend of theirs merges into the closer one (a black outline between red and blue is not a blend and stays). |
| 8 | Classification | `classify` | Exact Euclidean distance transform to region boundaries; at ridge pixels the local stroke width is `2·(dt + ½)`. `typ` = 75th percentile, `line` = 90th percentile; elongation = `area / typ²`. Rules below. |
| 9 | Line art → columns | `columns`, `skeleton` | See *Satin columns*. |
| 10 | Order | `order` | See *Sewing order*. |
| 11 | Overlap | `distance::grow_region` | Each fill grows (geodesic 5×5 chamfer distance, within ~2 % of Euclidean) into the touching objects sewn **after** it: by the overlap distance under fills and satin shapes, and under line art (columns, satin lines, runs) **up to the line's medial axis plus an underlap** of `min(overlap, ¼ width)` — per pixel, `d ≤ dt + 1 + u` — so the satin covers the seam with margin and no fill shows outside it. Nothing grows into the background. |
| 12 | Vectorise | `trace` | Crack following along pixel edges (inside on the right, right turn first at saddles = 4-connectivity); vertices are pixel-edge **midpoints**. Corner-preserving smoothing (corners = local maxima of the turning angle over ±4 samples above 40°; other vertices get [1 2 1]/4 passes); points on the image frame stay put. Douglas–Peucker. Bezier: vertices turning more than `corner_deg` (and frame points) are corners, the others get Catmull-Rom tangents (handles ⅓ of the adjacent segment). |
| 13 | Lines | `skeleton` | Zhang–Suen thinning (candidate-list implementation: cost ∝ area, not area × width), redundant staircase pixels removed (Yokoi number = 1). Graph: node pixels (degree ≠ 2) clustered; spurs pruned (relative to the local stroke radius for line art); short edges between junction nodes contracted; pass-through nodes merged. **Satin lines** (0.8–1.2 mm) and **columns**: strokes without retracing — edge ends paired at each node by straightest continuation measured past the junction zone (bend < 60° at junctions). **Run lines** (< 0.8 mm): one Chinese-postman trail per component. Lines shorter than 1 mm are dropped. |

## Classification rules

| Result | Condition | Parameters set |
|---|---|---|
| Satin line (centre-line path, `centre_line = true`; rings closed) | `line` width ≤ **1.2 mm** and ≥ **0.8 mm** | `Satin` with `width` = measured width (+ ½ px estimate bias, rounded up to 0.1 mm) |
| `Run` (centre line) | `line` width < **0.8 mm** | length 2.0 mm; `repeats` 3 (bean) if ≥ 0.5 mm wide, else 1 |
| Satin columns | `typ` ≤ **6 mm**, `line` ≤ **10 mm**, elongation ≥ **3**, and the columns cover the region well: ≤ 25 % left uncovered, ≤ 12 % covered twice (a star, whose arms meet in a wide core, stays a fill), and either holes (a line-art network) or columns at least 3× as long as their widest point (a wedge stays a fill) | `Shape::Column` per stroke, `SatinParams { width: median width, ..default }` |
| `Fill` | everything else | one **design-wide angle**: 45°, or perpendicular to the principal axis of all fills together when the design is clearly elongated (axis ratio ≥ 1.5); a region keeps its own perpendicular angle only when it is clearly elongated (axis ratio ≥ 3). Spacing / stitch length: `FillParams` defaults (density convention per PLAN D-33) |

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
  separating ≥ 3 regions, satin lines, runs) → outlines (3).
- Between **touching** regions A, B with key `(rank, −area)` A < B, A is sewn first if the rank
  is lower, or A is ≥ 1.5× larger, or B touches only A (enclosed detail).
- When the thread must change, the next object is chosen by `(rank, depth, −area)`. For fills
  `depth = −(convex-hull area of all fills of that color)`: a background color shown in pieces
  around the subject (the red circle behind a goat head) spans the largest hull and goes first,
  the compact subject next, small details last. Otherwise the current thread is kept as long
  as the layering allows (nearest centroid first).
- An outline (when `outlines`) comes after its fill and every object touching that fill.

## Parameters

| Option | Effect |
|---|---|
| `width_mm` | Final content width. Also sets the working pixel size. |
| `max_colors` | Upper bound for k (background excluded). Fewer colors when the image has fewer. `0` = automatic (up to 12). Clamped to 32. |
| `remove_background` | Remove the dominant border color (flood fill + same-paint enclosed areas). Transparency is always background. With `false`, an opaque background becomes a (large, first) fill. |
| `detail` (0..1) | `px_target = lerp(0.18, 0.07)` mm, `max_side = lerp(700, 1200)` px, DP tolerance `lerp(0.18, 0.05)` mm (≥ 0.8 px), Bezier corner angle `lerp(65°, 45°)`, smoothing passes `lerp(6, 3)`. |
| `min_region_mm2` | Smaller regions are merged into their dominant neighbour or dropped; also the minimum cluster size. |
| `outlines` | Adds a run outline (same thread) around every fill, sewn after it and its neighbours. |

## Comparison with an expert digitization

Measured on a real logo (red circle, white goat head, black line art; 92.5 mm wide) against a
professional's version made in commercial software, with stitch statistics per color block
(PM scripts `analyze.js` / `rows.js`):

| | expert | before | after |
|---|---|---|---|
| order | red → white → black | black → red (white head lost) | red → white → black |
| black: direction coherence (1 = parallel) | 0.13 (satin) | 0.66 (tatami) | 0.16 (satin columns) |
| red covered | 1720 mm² | 1289 mm² | 2099 mm² (under the black satin) |
| white covered | 3319 mm² | — | 3355 mm² |
| fill angles | one (−60°) | 17° / 18° / 45° | one (45°) |
| fill row gap | 0.20–0.22 mm | 0.41 mm | 0.39 mm (stitch-team density convention D-33 pending) |

## Limits

- Input: ≤ 64 MP, ≤ 32 768 px per side, decoder allocations ≤ 512 MiB; working image ≤ 4 MP
  (in practice ≤ 1200 × 1200).
- Performance (release, 1000 × 1000 logo, detail 1): ≈ 0.6–0.9 s on a busy dev machine
  (ignored test `timing_1000px_logo_under_two_seconds`, budget 2 s).
- Single-threaded, no filesystem, compiles for `wasm32-unknown-unknown`.

## Known gaps / ideas

- Enclosed areas with exactly the background paint are dropped (letter counters); intentional
  details of exactly that color inside the design are dropped too (`remove_background = false`
  keeps them, but then the outer background is stitched as well).
- Columns at junctions overlap; junction blobs and very wide parts are filled under the
  columns. Columns wider than 7 mm are sewn as split satin by the stitch generator.
- Wedge-like satin pieces and stars stay fills; very short strokes between nearby junctions
  are left to the junction fill.
- Gradients and photos are posterised into bands; there is no photo mode.
- Thread colors are the cluster colors; mapping to a thread chart is left to the caller.

## Testing

- Unit tests per module (Lab/CIEDE2000, fast cube root, resampling, background mask, EDT,
  chamfer growth, crack tracing, DP, smoothing, thinning, stroke graph and Euler trails,
  k-means, segmentation, fringe cleanup, classification, columns (tapered horn, ring + horns),
  depth ordering, region selection).
- Integration tests (`tests/auto_digitize.rs`, `tests/digitize_region.rs`) on images drawn in
  code (`tests/support`): sizes and areas, holes, layering, no-gap coverage, satin columns and
  lines, outline coverage (QA regression), ring + curved horns → variable-width columns,
  background → subject → line art order with a white subject on an off-white page, underlap to
  the column centre, single fill angle, anti-aliasing, `max_colors`, determinism, hostile
  input, EXIF, `analyze_image`, click-to-digitize (pixel space, tolerance, line art, errors),
  every file in `tests/samples/images/`, and an ignored release timing test.
- Visual review tool (outputs go to `target-image/`, never commit them):

  ```sh
  cargo run -p kasnak-image --release --example digitize_preview -- <image> [--width MM] [--colors N] [--detail D] [--outlines] [--keep-bg] [--scale PX_PER_MM]
  cargo run -p kasnak-image --release --example digitize_preview -- --synthetic
  cargo run -p kasnak-image --release --example digitize_preview -- --stress
  ```

  It writes `<name>.svg`, `<name>.preview.png` (fills flat, satin hatched, columns with their
  stitch direction) and a copy of the source.
