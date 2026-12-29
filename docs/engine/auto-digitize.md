# Auto-digitize (`kasnak-image`)

Owner: **image team**. Turns a raster image (PNG, JPEG, WebP, BMP, GIF) into **normal editable
objects**: fills (closed paths), satin columns (`Shape::Column` with rails and rungs), satin
centre lines and run lines (paths). It uses classic computer vision only (no AI provider, no
heavy CV crates). Every algorithm is written from scratch (clean room). See `PLAN.md` §6.13.
The one exception is the Portrait (faceless) style, which runs an embedded person-segmentation
model (see *Portrait (faceless)*).

## API

```rust
pub struct AutoDigitizeOptions {
    width_mm, max_colors, remove_background, detail, min_region_mm2,
    outlines, style, line_art, outline_color, outline_width_mm, outline_style,
    // wave K1 (D-46): defaults leave the output unchanged
    crop: Option<CropRect>, brightness, contrast, sharpen, thread_chart: Option<String>,
    region_mode: RegionMode,
    outlines_only: bool,          // wave K4 (AD-06): guide objects only
    height_mm: Option<f64>,       // design height instead of width_mm (None = width_mm)
}
pub enum DigitizeStyle { Auto, Logo, Illustration, Photo, Portrait } // Portrait: feature `portrait-model`
pub struct CropRect { x, y, width, height }            // image pixels, f64
pub enum RegionMode { Fill, Satin, CentreRun, OutlineRun } // "fill" | "satin" | "centre_run" | "outline_run"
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
// wave K1: live color-reduction preview (also Engine::preview_colors)
pub fn preview_colors(image_bytes: &[u8], options: &AutoDigitizeOptions) -> Result<ColorPreview>;
pub struct ColorPreview { png: Vec<u8>, width_px, height_px, palette: Vec<String>, thread_names: Vec<String> }
pub const PREVIEW_MAX_SIDE: usize = 512; pub const PREVIEW_MAX_PIXELS: usize = 200_000;
// a resolved chart (user charts, D-51) instead of options.thread_chart; None = the plain call
pub fn auto_digitize_with_chart(image_bytes: &[u8], options: &AutoDigitizeOptions,
                                chart: Option<&ThreadChart>) -> Result<(Vec<Object>, Vec<Thread>)>;
pub fn digitize_region_with_chart(image_bytes: &[u8], pixel: (u32, u32), mm_per_px: f64,
                                  options: &AutoDigitizeOptions, tolerance: f64,
                                  chart: Option<&ThreadChart>) -> Result<(Vec<Object>, Vec<Thread>)>;
pub fn preview_colors_with_chart(image_bytes: &[u8], options: &AutoDigitizeOptions,
                                 chart: Option<&ThreadChart>) -> Result<ColorPreview>;
pub use kasnak_threads::ThreadChart;
  ```

Options (serde: struct `#[serde(default)]`, so every field may be omitted; enums are
`snake_case` strings):

| Field (JSON) | Type / values | Default | Meaning |
|---|---|---|---|
| `width_mm` | number | `80` | Final content width. |
| `max_colors` | integer | `6` | Thread colors (background excluded), `0` = automatic (≤ 12, the default of `kasnak digitize` and of the app), clamped to 32. Below the picture's own count the most important of its real colors are kept (stage 6). Line art shares this budget. |
| `remove_background` | bool | `true` | Drop the dominant border color. |
| `detail` | 0..1 | `0.5` | See *Parameters*. |
| `min_region_mm2` | number | `2` | Smaller regions merge into neighbours (salient details excepted). |
| `outlines` | bool | `false` | Contour ("Kontur ekle"): every visible region boundary once, sewn last in one contrasting thread. |
| `style` | `"auto"` \| `"logo"` \| `"illustration"` \| `"photo"` \| `"portrait"` | `"auto"` | Kind of artwork. `auto` = `illustration` when the image has a strong dark thin-line layer, else `logo` (`photo` and `portrait` are never chosen automatically). `portrait`: see *Portrait (faceless)*; an error in builds without the model. |
| `line_art` | `"auto"` \| `"on"` \| `"off"` | `"auto"` | Separate dark thin strokes before color reduction. `auto`: on for illustrations / strong line layers, off for photos. |
| `outline_color` | `"#rrggbb"` or `null` | `null` | Contour thread. `null` = the image's darkest line-art color if it has line art, else `#1b1b1b`. |
| `outline_style` | `"run"` \| `"bean"` \| `"satin"` | `"bean"` | Contour stitch (bean = triple run). |
| `outline_width_mm` | number (0.3–10) | `0.9` | Contour width for `"satin"`. |
| `crop` | `{x, y, width, height}` (image px) or `null` | `null` | Applied first (AD-03), after EXIF orientation; fractional edges round outwards, parts outside the image are ignored; empty / fully outside = error. Not used by `digitize_region`. |
| `brightness` | -1..1 | `0` | Mid-tone curve on L* (white and black stay), AD-04. See *Image adjustments*. |
| `contrast` | -1..1 | `0` | Lightness and chroma × `(1+c)/(1−c)` around the middle of the artwork's lightness range. |
| `sharpen` | 0..1 | `0` | Unsharp mask on the denoised working image (coring: noise is left alone). |
| `thread_chart` | chart id or `null` | `null` | Match the colors to that chart while digitizing (AD-05); the threads are the chart's (brand, code, name). Unknown id = error; `""` = none. |
| `region_mode` | `"fill"` | `"satin"` | `"centre_run"` | `"outline_run"` | `"fill"` | `digitize_region` only (IN-20). See *Click-to-digitize modes*. |
| `outlines_only` | bool | `false` | Trace only (AD-06): the region shapes as guide objects, never stitched. See *Outlines only*. |
| `height_mm` | number or `null` | `null` | Final content height; `width_mm` is then ignored and the width follows the aspect ratio. `auto_digitize` only (the working resolution follows the derived width). |
| `portrait_detail` | integer 1–5 or `null` | `null` (= 3) | Portrait style only: level of detail (see *Portrait (faceless)*, "Detail level"). Other values are an `Invalid` error. The app shows it as the Portrait "Detail" slider (and sends `detail` 0.5 then); the CLI as `--portrait-detail`. |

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
design coordinates. Only `detail`, `min_region_mm2`, the contour options (`outlines`,
`outline_color`, `outline_style`, `outline_width_mm`), `thread_chart` and `region_mode` are
used (no crop or adjustments: the backdrop is used as it is). `tolerance` ≤ 0 or not finite
means 12. One thread: the region's mean color (or its nearest chart thread), plus the contour
thread (default `#1b1b1b`) with `outlines` in the `fill` and `satin` modes (the region's
boundary; skipped when the region is as dark as the contour color). `region_mode`: see
*Click-to-digitize modes*.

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
| 6 | Color reduction | `quantize` | *Mixed* (anti-aliased) pixels are detected: the color lies on the Lab segment between two opposite neighbours 1 or 2 **source** pixels away (scaled with the enlargement factor) that differ by ≥ ΔE 10, between 2 % and 98 % of the way. Pure pixels are binned (2 ΔE Lab cells) and clustered with weighted k-means at **12** clusters (or `max_colors` when larger; k-means++ seeding, heaviest bin first, fixed-seed SplitMix64 → deterministic; ≤ 40 Lloyd iterations). Clusters closer than **ΔE00 8** are merged. Clusters with fewer pixels than one minimum region are dropped. **Merging down** (`merge_plan`): one at a time, the cluster whose loss shows least — its share of the pixels × ΔE00² to its nearest cluster, *shades* (ΔE00 < 20) before distinct colors — goes into that nearest cluster, which **keeps its own color**: with `max_colors` until that many remain (a capped palette is made of the picture's own colors, never a mean of two distant ones: the goat at 2 colors is white + black, not white + a brown between red and black; a small red accent on black outlives a second shade of brown); automatically (`max_colors` 0) while a near shade (ΔE00 < 12) costs less than 4 (4 % of the area at ΔE00 10): a second gold in the hair goes, the skin next to it and the white gloves stay (Edward: 10 colors with skin and white; before, `max_colors` 6 averaged the skin into the hair's gold). Mixed pixels take the closest color among pure pixels within ±2 source pixels, the background included. |
| 7 | Segmentation | `segment` | 4-connected components per label. Regions below `min_region_mm2` merge into the neighbour sharing the longest border (smallest first); a foreground speck whose dominant neighbour is the background is dropped; enclosed background specks are filled; background touching the image border is never merged. **Salient details** survive below the minimum: a region of at least `min_salient = min_region × lerp(0.6, 0.1, detail)` (× 0.7 for illustrations) whose color differs from its dominant neighbour by ΔE00 ≥ 20 (an eye, a button, a pupil) is kept. **Fringe cleanup**: a thin region (area / border ≤ 1 source px) between two differently colored regions whose color is a blend of theirs merges into the closer one (a black outline between red and blue is not a blend and stays). Thin color slivers (stroke width < 0.8 mm) merge into their dominant neighbour unless they contrast with it by ΔE00 ≥ 30 (an iris band, a highlight); in illustrations the background drops them (left-overs around the removed line art), in logos and photos a thin region next to the background or at least 30 times as long as wide is a line of the picture and stays (the white zigzag in a band of `complex_logo`). |
| 8 | Classification | `classify` | Exact Euclidean distance transform to region boundaries; at ridge pixels the local stroke width is `2·(dt + ½)`. `typ` = 75th percentile, `line` = 90th percentile; elongation = `area / typ²`. Rules below. |
| 9 | Line art → columns | `columns`, `skeleton` | See *Satin columns*. |
| 10 | Order | `order` | See *Sewing order*. |
| 11 | Overlap | `distance::grow_region` | Each fill grows (geodesic 5×5 chamfer distance, within ~2 % of Euclidean) into the touching objects sewn **after** it: by the overlap distance under fills and satin shapes, and under line art (columns, satin lines, runs) **up to the line's medial axis plus an underlap** of `min(overlap, ¼ width)` — per pixel, `d ≤ dt + 1 + u` — so the satin covers the seam with margin and no fill shows outside it, but **at most 0.55 mm** under a border between this fill and something else: stitched (pull compensation, row ends) that is about **0.9 mm**, as in the professional reference designs (`docs/quality/reference-metrics.md` §3, PLAN D-48; it was ≈ 1.5 mm; a 0.7 mm shape measured 1.05 mm stitched, §11). A line lying inside the fill (sharing ≥ 75 % of its outline with it, e.g. a smile across a face) keeps the old rule, so the fill stays continuous underneath instead of getting a slit. Under fills the growth stops at the typical half width of a line region (a blob in a network is not a stroke). **Small holes** (≤ 6 mm²) made only of fills sewn later are filled: the iris continues under its pupil, so the ring keeps its width when the pupil's stitches spread. A fill sewn after a small detail it surrounds (the color order could not put the detail on top) keeps a 0.2 mm margin from it (about its pull compensation). A fill sewn after a touching satin (or, in illustrations, a run line) still overlaps its edge by the overlap distance. Nothing grows into the background. **Junctions:** where three or more colors meet, a fill gets a tuck from only the nearest of the fills sewn before it (per pixel, the region nearest to it through its own region, `distance::nearest_other`), so no spot carries two tucks — two fills on both sides of a line meet at its centre line instead of overlapping 0.3 mm under it; the tuck between two colors is unchanged. Every fill gets `skip_hidden_edge_run`: its edge-run underlay leaves out the outline rings that the objects sewn after it mostly cover (planning.md, *Hidden edge runs*), the largest single cause of 5–7 thread layers on the seams (2026-12-12). |
| 12 | Vectorise | `trace` | Crack following along pixel edges (inside on the right, right turn first at saddles = 4-connectivity); vertices are pixel-edge **midpoints**. Corner-preserving smoothing (corners = local maxima of the turning angle over ±4 samples above 40°; other vertices get [1 2 1]/4 passes); points on the image frame stay put. Douglas–Peucker. Bezier: vertices turning more than `corner_deg` (and frame points) are corners, the others get Catmull-Rom tangents (handles ⅓ of the adjacent segment). |
| 13 | Lines | `skeleton` | Zhang–Suen thinning (candidate-list implementation: cost ∝ area, not area × width), redundant staircase pixels removed (Yokoi number = 1). Graph: node pixels (degree ≠ 2) clustered; spurs pruned (relative to the local stroke radius for line art); short edges between junction nodes contracted; pass-through nodes merged. **Satin lines** (0.8–1.2 mm) and **columns**: strokes without retracing — edge ends paired at each node by straightest continuation measured past the junction zone (bend < 60° at junctions). **Run lines** (< 0.8 mm): one Chinese-postman trail per component. Networks with more than 64 branch ends (a whole picture's boundaries, hatching) give strokes without a limit instead of nothing. Lines shorter than 1 mm are dropped. Running-stitch length follows the curve: `√(0.8 · R)` for the typical (20th percentile) radius of curvature R, between 0.8 mm and the base length, so a 2 mm iris ring stays round. |
| 13a | Line-art objects | `lines::mask_lines`, `lines::bridge` | Per line color: the mask is closed (dilate + erode 1 px) so 1–2 px breaks vanish, thinned and split into pieces per network — trails (runs) below 0.8 mm width, strokes (satin centre lines of the measured width, `centre_line = true`) from 0.8 mm. Stitch by width: **run** (< 0.5 mm), **bean** ×3 (0.5–0.8 mm), **satin line** (≥ 0.8 mm). Pieces shorter than `lerp(2.5, 1.5, detail)` mm are dropped; open ends closer than 1.2 mm are joined (same stitch class). |
| 13b | Contours (`outlines`) | `lines::boundary_lines` | Region boundary cracks drawn on a 2× grid, each crack once (a boundary shared by two regions is one line, plus the outer silhouette), thinned and traced as strokes, joined at ends < 1.2 mm, pieces < `lerp(2.5, 1.5, detail)` mm dropped. Not drawn: between two background areas, against run-line regions, against regions closer than ΔE76 20 to the contour color (a black fill gets no black contour), and within 2 px of line art (no duplicates of the line-art pass). |
| 14 | Line block | `lib::chain_line_objects` | Line art and contours are sewn **last**, one block per thread; region objects of those colors (black fills) join the same nearest-neighbour tour (open lines entered at the nearer end, closed shapes at their closest point), starting where the regions ended. |

**Layer cap** (`kasnak-engine` `layer_cap`, owner rule 2026-12-12: no 1 mm cell of the density
map at 7 thread layers or more, the view's purple band; D-80 capped at 7, D-81 at 6).
`Engine::auto_digitize` plans the result on a scratch engine before it enters the design and
fixes only the cells over 6.35 layers (measured on the stream rounded to the 0.1 mm grid of
machine files), in this order, one kind per round: satins with a layer there lose their underlay
(up to 4 mm wide; wider ones keep an edge run); a column piling 4.5 layers there by itself (a
tight turn) is cut and its turn piece (3.5 mm each way, or up to the end when the turn is that
close to one) becomes a small tatami patch with rows across the column; if the cell is still
over and no satin is left to change, fills with 1.5 layers there get a lighter underlay, one
step per round: small fills (at most 300 mm², or no 5 mm disc fits in them) sew without it;
larger ones keep their tatami rows and lose the edge run, then the rows open to the light-fabric
2.5 mm. A large fill never loses its whole underlay. Then (D-81) fills with 1.5 layers in a hot
cell get `remove_overlaps` (their stitches under later objects go, 0.4 mm kept under the edge),
and last an object whose tie-in or tie-off lies in a hot cell is pinned the other way round
(entry and exit swapped, once). Up to ten rounds; rounds can trade a cell for a neighbour (a
trimmed fill re-routes), so the cap keeps the objects of the round with the least summed excess.
The scratch engine's stitches and plan are kept, so nothing is generated twice. Lower density
(opens the cloth at a turn) was measured and left out.

Measured (D-81, 1 mm cells at 7+ / highest cell; the owner's images measured locally, never in
the repo): cartoon face, complex logo, badge stay at 0 (max 5–6); goat logo 18 / 8 with the
cap at 7 → 5 / 7; Edward illustration 24 / 10 → 5 / 7; Elric brothers 51 / 9 → 17 / 9. What
remains is where two strokes lie on each other (two columns crossing at a junction, two
highlights side by side): each is thin, both together reach 7, and neither underlay nor overlap
removal touches it (satins keep their stitches under later objects). Visible travel grows by
up to 13 % on the illustrations; bare cloth stays under 1 mm² per design.

**Defaults v6** (hidden stitching removed by default, `planning.md` §9): auto-digitize sets only
`skip_hidden_edge_run` (`Some(true)`) and leaves `remove_overlaps` unset, so in a new design
every fill drops what the objects sewn after it hide before the cap runs (an auto-digitized
image added to an older design keeps the D-81 behaviour). The same cap now also runs on any
design as "Reduce thread stacks", the fix of the `thread_stack` check. Measured 2026-12-13
(pfaff-creative-icon-2, the same image digitized into a v5 and a v6 design; 7+ mm² / highest
cell, cuts, visible travel mm): goat 92.5 mm, 3 colours 0 / 6 → 0 / 6, 20 → 19, 4.3 → 4.3; Edward
80 mm 1 / 7 → 0 / 6, 35 → 36, 55.5 → 49.7; Elric 122 mm, 12 colours, detail 1: 24 / 9 → 19 / 9,
141 → 140, 88.7 → 97.2; Elric 6 colours 6 / 7 → 2 / 7, 121 → 125, 133 → 139. Needle drops +1 to
+3 %, bare cloth unchanged (≤ 1.2 mm²).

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
4. **Wide tight turns** (reference-metrics §11.2): where a column is at least **7 mm** wide in a
   tight turn — the inner rail shorter than 0.6 of the outer one, measured from the centre
   line's turn rate against the half width (`c > 0.25`) or between two rungs — the column is
   cut (widened by half the local width on both sides) and that part is left to the fill
   underneath: a professional digitizer sews wide turning areas as tatami and only gentle turns
   as satin. The region is judged (columns or fill) on the whole columns as before; only what is
   sewn changes. Each stroke is sewn as one chain — piece, the fill patch covering the turn
   (its entry pinned where the piece ends, its exit where the next piece starts), piece — so the
   outline is sewn without jumps; the other uncovered parts (junction blobs) are one fill sewn
   first. Goat at 92.5 mm: column rail length 810 → 688 mm, rail length ≥ 6 mm wide
   10.8 % → 1.2 %, ≥ 7 mm 6.3 % → 0 % (the horn bases are fills, the horns satin); with the
   same planner, no cut / cut with separate patches / chained: 15 093 / 14 951 / 14 886
   stitches, 23 / 36 / 22 trims, 27:14 / 28:29 / 26:49 min.
5. Coverage: the columns are rasterised; uncovered parts of the region (wide junction blobs,
   a nose blob, gaps between columns) more than 1 px from any column are grown 1.5 px +
   overlap under the columns and emitted as **one fill object** (several outer rings) sewn
   just before the columns. Pieces under 0.25 mm² are ignored.
6. Columns are chained greedily by nearest end (reversed when the far end is closer),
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

## Wave K1: crop, adjustments, thread charts (AD-03, AD-04, AD-05)

**Defaults change nothing.** With `crop: null`, brightness / contrast / sharpen `0`,
`thread_chart: null` and `region_mode: "fill"` no new code runs; the output is bit-identical to
the code before these options (checked on 792 cases — the owner's anime and goat images, every
sample, six option sets, 60 clicks — against the previous version built from git, see
*Testing*). The deliberate output changes are the fill-to-border overlap (stage 11, D-48) and cutting
satin columns where they are ≥ 7 mm wide in a tight turn (*Satin columns*, reference-metrics
§11.2); with those two switched off the 792 cases are identical.

**Crop** (`adjust::crop`) cuts the decoded image before the background detection, so the
background, the content box and `width_mm` refer to the cropped part.

**Image adjustments** (`adjust.rs`) work in CIELAB on the *denoised* working image (after the
bilateral filter), so compression noise is smoothed before it could be amplified:

| Option | Operation |
|---|---|
| `brightness` b | `L' = 100 · (L/100)^(3^-b)` — mid-tones only, white and black stay |
| `contrast` c | `k = (1+c)/(1−c)`; `L' = p + (L − p)·k`, `a' = a·k`, `b' = b·k` around the pivot `p` = middle of the 5th–95th percentile of the artwork's L\* (chroma capped at 110) |
| `sharpen` s | unsharp mask on L\*, a\*, b\*, gain `2s`, σ = 1 working px (the enlargement for small images, ≤ 3), coring `min(1, |d|/4 ΔE)²` |

The adjustments **recolor** the artwork; its structure is decided on the colors before them:
the background and content box (on the original 1024 px raster), the line art and the
automatic color count (`max_colors` 0: k is found on the unadjusted colors, then the adjusted
colors are clustered with that k). Background and line-art colors follow the tone curve. So a
contrast slider fixes faded colors without splitting the artwork into extra colors or turning
JPEG blocks into line art.

Measured on "messy" artwork (synthetic logos faded 45 % towards grey paper, blurred, ±7 levels
of noise, JPEG q30; `tests/adjustments.rs`), with the color count set and `brightness −0.2,
contrast 0.3, sharpen 0.5`, against the digitization of the clean artwork:

| Artwork | Shapes agree (0.5 mm grid) | Thread color error ΔE00 (mean) | Objects |
|---|---|---|---|
| 4-color logo | 0.747 → 0.749 | **15.4 → 7.6** | 9 → 11 |
| 2-color badge | 0.996 → 0.980 | **25.7 → 11.6** | 2 → 4 |

Contrast alone (0.5) gives 15.4 → 8.5 and 25.7 → 12.3. Sharpening changes the shapes little on
these images (agreement ±0.01): the bilateral filter and the anti-aliasing logic already handle
soft edges; it narrows blurred borders on photos. Very strong contrast (≥ 0.5) on very noisy
images still adds small fragments — visible in the preview.

**Thread charts** (`chart.rs`): every color cluster is matched to the nearest thread of the
chart — CIEDE2000 for the Kasnak charts, the hue-keeping palette metric (CIEDE2000 with kL = 2
and no rotation term) for the fixed machine palettes PEC (first 61 entries) and JEF, exactly as
the PES/JEF writers map colors, so the file shows what the dialog showed. Clusters on the same
thread are merged **before** segmentation (one region, not two touching regions of one
thread); line-art and contour colors reuse a cluster on the same thread. The color heuristics
keep working on the image colors; only the returned threads (color, name, brand, code) come
from the chart, one per chart entry. `""` means no chart; an unknown id is an `Invalid` error
listing the known ids. User charts (D-51) live in the engine session: the `*_with_chart` entry
points take the resolved `ThreadChart` and ignore `thread_chart`, with the same
merge-before-segmentation quality (the plain functions call them with `None`).

## Color preview (`preview_colors`, AD-04)

The color half of `auto_digitize` (crop, adjustments, background removal, line art, color
reduction with `max_colors`, chart matching, small-region merging) on a working image of at
most 512 px per side and 200 000 px in all, painted with the final colors (line art in its
color, background transparent): `ColorPreview { png, width_px, height_px, palette (largest
area first, contour color last), thread_names (chart only) }`. The PNG covers the whole cropped
image (its aspect ratio), so it can be shown in place of the image.

- Same steps, lower resolution: background and content box exactly as auto-digitize (same
  1024 px raster); the working image is that raster resampled to the preview size (no second
  pass over the full image), denoised with σ scaled to the resolution; the thresholds are in
  millimetres. Line art is detected at up to the 1024 px resolution (strokes thinner than a
  preview pixel would vanish) and drawn at least one preview pixel wide.
- Cache (last image only, ≤ 12 MP): decoded image, 1024 px raster of the crop, background and
  content box, the denoised working image *before* adjustments, the high-resolution line art.
  A brightness / contrast / sharpen / colors / chart change only re-runs the adjustment and the
  color analysis.

Timings (release, this dev machine with 6 cores at 65–100 % load from other builds; wall clock,
median of 20 slider steps):

| Image | First call | Slider drag (contrast) | + sharpen 0.5 | 12 colors, detail 1, PEC chart |
|---|---|---|---|---|
| 2100 × 1950 PNG illustration (owner's) | 157–260 ms | **74 ms** | 88 ms | 94 ms |
| 1600 × 1600 JPEG logo (owner's) | 134–330 ms | **29–53 ms** | 96 ms | 46 ms |
| 2000 × 2000 JPEG (synthetic, ignored test) | 196 ms | **61 ms** (max 65) | | |

CPU time per slider step (process CPU, so other builds do not count): 55–85 ms. The first call
decodes (30–40 ms for these files) and builds the cached rasters. Not measured in WebAssembly
(expect roughly 1.5–2× native).

## Outlines only (`outlines_only`, AD-06)

The same analysis as auto-digitize (crop, adjustments, background, colors, chart, segmentation,
line art) but, instead of stitch objects, **guide objects** (`Object::guide`, D-54: shown,
printed and exported as vector outlines, never stitched) — clean editable shapes to digitize by
hand or to export as SVG:

- every region as one closed path along its **exact edge** (no growth under neighbours; holes
  kept; touching regions share their edge within the tolerance), named "<color> outline", with a
  default fill as its stitch type (so un-guiding it sews it);
- line art (illustrations) as open centre lines, named and typed as auto-digitize names them;
- smoothed like every Kasnak path (no pixel staircase) and simplified within **0.1 mm**
  (Douglas–Peucker); larger regions first, so smaller ones lie on top;
- threads: the region colors (or the chart threads); size and place as auto-digitize
  (`width_mm`, centred on the origin). Contours (`outlines`) are not traced.

A 30 mm circle traces within 0.1 mm of the true edge with 60 Bezier nodes and exactly 360° of
turning (`tests/outlines_only.rs`).

## Portrait (faceless)

`style: "portrait"` turns an ordinary photo of one or more people into a low-detail design like
the custom "faceless portrait" shirts: the background is gone, hair (and beard) is one flat dark
area, face and body skin are one flat skin colour **without eyes, nose or mouth**, every garment
is its own flat colour, and a few thin running-stitch detail lines in a contrasting shade show
the strongest folds and seams, fingers, an arm over the body, some hair strands and the line
between two touching parts of the same thread. Typically 4–7 threads; people read by their
silhouette (a face in profile reads from its outline). Module `portrait` (`src/portrait.rs`).

**Model.** Google MediaPipe *Selfie Multiclass* 256 × 256 (Apache-2.0, `crates/kasnak-image/models/NOTICE`
and `LICENSE`; model card: <https://huggingface.co/litert-community/MediaPipe-ImageSegmenter-Selfie-Multiclass>).
Classes per pixel: background, hair, body skin, face skin, clothes, others (accessories). Face
skin covers the eyes and the mouth, so faces are featureless by construction. It is converted at
dev time (`crates/kasnak-image/tools/portrait-model`, a standalone crate: `cargo run --release --
<model.tflite> <out.nnef.tar> [photos…]`) into tract's NNEF archive with **f16 weights**
(8,984,064 B; sha256 in `NOTICE`). tract-tflite 0.23 has no `TRANSPOSE_CONV`, so the converter cuts
the model's last two operators (a 2 × 2 stride-2 transposed convolution and the 1 × 1 class
convolution, linear) off the flatbuffer and rebuilds them with tract-core ops, checked against a
plain evaluation of the TFLite definitions (max error 1e-6). f16 vs f32 on four bench photos:
99.97–99.99 % of the pixels keep their class, largest probability change 0.03. At run time only
`tract-nnef` (no default features) loads the archive; the f16 weight files are cast to f32 as
they load, so the computation is f32. Input: the photo stretched to 256 × 256 (bilinear), values
`(c − 127.5) / 127.5`; output: 6 logits per pixel (softmax).

**Builds.** The archive is embedded with `include_bytes!` behind the cargo feature
`portrait-model` of `kasnak-image` (forwarded by `kasnak-engine`), enabled by `kasnak-desktop` and
`kasnak-cli` only — not by the MCP sidecar (`build-native.mjs` builds it alone, so the desktop's
feature does not unify into it) and not by wasm. No file is added to the install folder (the
updater replaces only the executables). Without the feature the style is an `Invalid` error
("not available in this build: it needs the Kasnak desktop app or the kasnak CLI"); the web UI
does not offer it. Load and optimise once per process ≈ 0.2 s; one inference ≈ 0.25 s on one
core (release; the tract crates are built with `opt-level = "s"` in the workspace's release
profile: 5.3 MB smaller, inference ≈ 25 % slower); results of the last three model inputs are
cached (the live preview and "Make embroidery" of one photo run the model once). Release size:
`kasnak-desktop.exe` 40,572,928 → 61,972,480 B (+20.4 MiB: the 9 MB archive and ≈ 12 MB of
tract code); `kasnak-mcp.exe` and the wasm do not get the model.

**Pipeline.**

1. **Segment** the whole photo; when the people fill less than ≈ 45 % of it, run the model
   again on the crop around them (more model pixels per person).
2. **Crop** to the people: person-mask components (8-connected, not background) at least 3 % of
   the largest, and 25 % when they touch the photo's left, top or right edge (stray blobs and a
   stranger cut off by the frame go; people are often cut at the bottom), plus 3 %; the same
   rule cleans the upsampled working image. The working image is built there at the usual resolution for the final size (`px_target_mm`, bilateral denoise);
   crop, brightness / contrast / sharpen apply as for every style (the model sees the
   unadjusted photo).
3. **Upsample** the class probabilities to the working resolution by joint bilateral upsampling
   (4 × 4 model pixels, spatial σ 1 model pixel, colour σ 10 ΔE76 against the model input's
   colours), so hair and shoulders follow the photo's edges; argmax; a mode filter of ≈ 0.25 mm.
4. **Glasses** (module `portrait::glasses`, from detail level 2). The model marks frames as
   "others" only in fragments (a frame is 1–2 of its 256 pixels wide), so they are found again
   in the photo. For every face (a face-skin component): the photo around its eye band (rows
   15–70 % of the face's height, the face's width + 15 % on each side, plus a lens height above
   and below) is cut from the **source photo**, box-reduced only so the face is 200–400 px wide
   (a thin wire frame stays ≈ 2 px). On its lightness, **ridges** (dark thin lines) at σ 0.8–6 px
   (up to 3 % of the face width): scale-normalised Hessian (σ²·λ, turned into ΔL\* by the gain of
   a dark bar at its best scale, 0.484; a dark spot, both eigenvalues positive, counts less), and
   both sides 2σ away must be lighter (a step edge — the face's own outline — gives nothing).
   **Rims** (D-121): two superellipse lens rims (exponent 1.6 to 8: ellipse to rounded rectangle) of
   one height on one line, rolled with the head. Each has its own half-width (9–30 % of the face
   width, height 0.4–1.2 × width, at most 2 : 1 between them) and the pair may lie up to 35 % of
   the face width off its centre: on a turned head the lenses are neither mirrored nor central.
   Unequal lenses and more than 5 % off the centre cost score, so on a face seen from the front a
   faint side (thin wire, a reflection) still follows the strong one. A rim sample is *supported*
   where a ridge of ≥ 8 ΔL\* runs along the rim (within 1 px, contrast × cos² of the angle between
   the ridge's and the rim's normals); the fit score counts contrast up to 20 ΔL\* (eyebrows count
   no more than a frame). Coarse search on a grid of ≤ 50 cells across the face (ridges pooled per
   cell in 16 directions; single-rim scores per shape and place, then pairs), the 12 best distinct
   pairs refined at full resolution by coordinate descent on all 8 parameters; the best by rims
   and bridge wins. **Shape**: the superellipse only finds the lenses. Their outline is then pulled
   onto the frame in the photo: a closed shortest path around the rim within 5 % of the face width,
   the same shift on both sides, smoothed (a square corner, a flat brow and a drop stay, eyebrows
   and shine leave no waves). **Dark lenses** (sunglasses): when no frame is found, the same search
   runs on steps from dark inside to light outside; both rims ≥ 75 % with every quarter ≥ 50 %,
   half-width ≥ 14 %, and the lens darker than the cheeks: its median by ≥ 14 L\*, 80 % of it by ≥
   7. A light frame's bridge does not show, so none is asked for. **Bridge**: the best-supported
   straight or arched line between the rims' inner sides in their upper half. **Arms**: from each
   rim's outer upper side outwards (≤ 50 % of the face width, straight, ±15°, straight back
   preferred) over the face, the hair or "others", and back to the last face-skin or hair pixel, so
   an arm ends at the head's silhouette, never over the background; an arm under 50 % support
   mirrors the other one or goes straight back, at most 15 % of the face width, except on the far
   side of a turned head. **Confidence**: the stronger rim ≥ 60 % supported with every quarter
   (outer, inner, top, bottom) ≥ 30 %, the weaker rim ≥ 35 %, the bridge ≥ 40 %; where the model saw
   no frame fragment in the eye band (< 0.3 % of the face) every share must be 15 points higher. An
   unusual pair (a lens under 14 % of the face width, unequal, or off the centre) needs both rims ≥
   60 % with every quarter and the bridge ≥ 75 %: eyes with make-up have rims all round but half a
   bridge (0.56; the older man's thick frames 1.0). Otherwise there are no glasses. **Thickness**
   (the dark run across each supporting pixel, half-depth) and **colour** (25th lightness
   percentile, median a\*, b\*) of the frame come from the supporting pixels: frames ≥ 1.05 % of the
   face width thick are *thick* (the owner's black plastic frames measured 1.2–1.3 %, metal wire
   0.7–0.9 %). "Others" fragments on the head (touching a face or the hair) then go: mostly in an
   eye band → face skin (found glasses or not, never a blob); of the hair's colour (ΔE00 < 15) →
   hair (a dark cap, an arm of the glasses); of the skin's → skin; of the wall's next to them → the
   head part around them (stubble against a light wall, which made a white patch on a buzz cut). A
   hat or a clip of its own colour stays an accessory.
5. **Regions.** First, **prints** (`prints_to_clothes`, D-121): the model calls many of them "others"
   and some skin. An "others" piece (with the holes the model leaves in it) becomes clothes when at
   least 80 % of its outline lies on clothes (a bouquet between two people stays an accessory); a
   body-skin piece when 90 % does and at least half of that shows no edge (ΔE00 under 6 across it:
   the model cut a print in two; a hand on a shirt has an edge all round). So a print gets a
   garment's colour, never the skin's. Dark photos next: the lightness over the people is stretched
   from its 2nd to its 98th percentile up to a range of 80 L\* (gain ≤ 2.2, the darkest tone fixed,
   so black stays black; a normal photo is not touched). **Beards**: the model calls a beard face
   skin, so in the face below 45 % of its height, pixels at least 18 L\* darker than the face's
   median seed a beard that grows through the lower face's greyish pixels (chroma under half the
   face's: grey beards); gaps up to 0.6 mm are closed, every hole it encloses (the mouth, grey
   streaks) is filled and the outline is smoothed over the same radius, so it reads as one shape. A
   beard of at least 2 mm² and 20 % of the face becomes hair (the upper face is never touched, so
   shadows there never turn into hair; on the bench, beards cover 22–29 % of the face, the largest
   false blob — a shadowed chin — 18 %). A **grey or white patch** in a full beard (a white chin;
   detail ≥ 3, `grey_patches`, D-121) gets a colour of its own, the lighter tones of its hairs:
   averaged over 0.6 mm, at least 16 L\* lighter than the hair's colour and under half the skin's
   chroma, ≥ 12 mm² and ≥ 8 % of its beard, so streaks, lips and lit brown hair stay beard. It
   counts with the hair when the fill angles are ranked (the face keeps its rows), and the whole
   beard counts as face for the detail lines (no mouth line). On the bench the one white chin is
   78 mm², 25 % of its beard; the other two full beards have no such pixel. **Small facial hair** (detail ≥ 3, faces without a full
   beard) is an **accent sewn on top of the skin**, like the glasses: it is not a region, so it
   changes neither the hair's colour nor the skin's area (an earlier version made it hair: the
   goatee darkened the pair photo's hair thread, two line shades then needed threads of their own,
   and the smaller skin area flipped the red shirt's rank-based fill angle from 15° to −45°). A
   second pass seeds against the lighter of the face's median and its median in the pixel's column
   band (8 across the face: a face lit from one side, whose moustache half on the lit side is not 18
   darker than the whole face's median); seeds and growth are no more colourful than 0.9 × the
   skin's median chroma (measured: hair 0.1–0.85, lips 1.15–1.45). After the closing the **lips**
   (that colourful and at least 8° redder in hue than the skin: 29–33° against 45–54°) are taken out
   and thin bridges at the mouth's corners cut (an opening of half the closing radius), so the
   moustache and the goatee stay apart around the mouth instead of forming a ring that reads as a
   mouth. Kept: a **goatee** of ≥ 1 % of the face, reaching within 6 % of the face width of the chin
   and at least 20 % of it tall (a shadow under the lip is flatter); with it, a **moustache** above
   it: a piece reaching the face's centre line, completed from its mirror image about that line (its
   half on a lit cheek was too light to seed), at least 25 % of the face width wide and 1.5 × as
   wide as tall. All within 60 % of the face width above the chin and centred (±10 %). The kept
   pieces are smoothed once more (mode filter over the closing radius) and crumbs under half the
   small share dropped. They are stitched as their own small regions (fill or satin by width) after
   every fill, in the closest design colour (the accessory rule; usually the hair's or a black
   garment's), and the skin under them is left to the engine's hidden-stitch removal. Pixels under
   found glasses frames never seed a beard. Hair → one colour (its 35th lightness percentile: the
   darker tones, median a\*, b\*). Face and body skin → one colour (70th lightness percentile; hue
   kept within 35–70° and chroma ≥ 16, so a colour cast or a ginger beard does not give a grey or
   mauve skin); holes in the face (only face skin around them, ≤ 15 % of the face: eyes, brows,
   glasses, mouth) and small non-clothes holes in body skin (≤ 4 mm²) are filled — a beard reaching
   the neck stays. Clothes → **garments**: fine k-means colours (`quantize`, 10 clusters), a mode
   filter, then region merging: touching areas merge while their mean colours are within 15 with
   lightness counting half (shading is not a new garment), or within 30 across a soft boundary (mean
   colour step under 3.5 ΔE76 per pixel over a three-pixel span: a lit and a shaded half; a seam
   between two garments measured 4.6–16 on the bench, the one soft merge 3.1); areas under 1.5 % of
   the clothes (≥ 2 × the minimum region) merge into their most similar clothes neighbour. Then
   **prints and fringes**: an area whose outline is ragged (perimeter ≥ 3.5 × a disc's of its area)
   joins the neighbour it shares the most boundary with, and two areas whose boundary is at least 3
   × as long as its box's diagonal (colours interleaved along a wiggly line) become one — both only
   between colours within 25 (shades and print colours of one garment, not a white shirt inside a
   dark jacket) and never for a detail enclosed by a garment (boundary over 70 % of its outline: a
   bow tie, a logo). Each garment takes its median colour; one made of such pieces takes the largest
   piece's when it covers ≥ 60 %, else the area-weighted mean. Others → each piece its own colour,
   or a region colour within ΔE00 15 (the skin's only when the piece lies more on skin than on
   clothes); tiny pieces merge into their neighbour. Islands under `max(min_region_mm2, lerp(6, 1.5,
   detail))` mm² × the level's region scale merge or go; thin slivers merge (`merge_thin_regions`).
   Touching colours closer than ΔE00 12 are pushed apart in lightness; colours on one chart thread
   (or closer than ΔE00 8) merge; at most 6 region colours with `max_colors` 0 (else `max_colors`).
   The **skin** stands apart (D-121): what touches it keeps ΔE00 15, and it is the other colour that
   moves; no shirt, print or hair merges with it (over the cap the other colours join each other
   first), and on a chart a colour whose thread is within ΔE00 12 of the skin's takes the nearest
   one that is not. A beige shirt on beige arms stays a shirt.
6. **Detail lines** (from detail level 3; budget, length and busy-region limit by level). (a) Every boundary between two touching parts that ended on the same thread.
   (b) Edges of the lightness blurred by 0.35 mm: Sobel, non-maximum suppression, hysteresis per
   region (strong = the region's 88th percentile, at least a 9 ΔL\* step; weak = half), only
   ≥ 0.6 mm inside the region, ≥ 2 mm from the face and away from the lines of (a); a region
   where more than 8 % of the interior is edge pixels (lace, prints; on the bench 12 % for the
   lace dress and the crescent print, at most 8 % for plain garments) gets no interior lines at
   all (hair is exempt: its texture gives the strands); centre lines at least
   `lerp(8, 4, detail)` mm long (60 % of that in skin: fingers), about as wide or tall as long
   (path ≤ 2.2 × extent, twice that for a closed loop) and smooth (at most 12° of turning per mm
   on the line simplified within 1.5 px); the strongest
   (length × gradient) first within `lerp(0.8, 1.8, detail) · √area` per region. Each line is a
   single running stitch (2 mm, shorter on tight curves) in a shade of its region: L\* + 30 on
   colours darker than 50, L\* − 30 (chroma × 1.2) on lighter ones; a shade within ΔE00 15 of a
   colour of the design uses that thread; over 7 threads (`max_colors` 0, else `max_colors` + 1)
   the lines take their region's own thread.
7. **Stitching** with the usual `build_objects`: tatami fills with underlay; one fill angle per
   colour (`portrait::fill_angles`: all pieces of the hair or the skin look like one fill;
   0/30/60/90/−60/−30°, touching colours ≥ 30° apart where possible, else the preferred angle of
   the colour's largest region); satin columns only for narrow garment strips (straps,
   belts: typical width ≤ 3.5 mm) — skin and hair are always tatami; sewn clothes → skin → hair →
   accessories (colour depth by part), then the glasses and the detail lines (`chain_line_objects`); the overlaps and
   the hidden-edge-run rule as for every style; `outlines` adds the usual contour. The engine
   then applies the 6-layer cap (`layer_cap`). Default size in the app and the CLI: **90 mm
   tall** (chest print; `height_mm`).

**Glasses, stitched.** Lenses narrower than 3 mm on the design are not sewn (too small to read).
A triple run, 0.9 mm stitches (shorter on tight curves), so a small rim stays round: about 0.4 mm
wide, close to a real frame at chest-print size (the owner's black plastic frame is 0.3 mm there).
A thick frame of at least 0.45 mm on the design is a centre-line satin of its real width,
0.8–2.5 mm without pull compensation, when that leaves at least 70 % of the lens height open. (Until
D-121 it was 1.5 × the frame, at least 1.0 mm + 0.4 mm compensation: a mask, not glasses.) A satin
bridge or arm stops at the rim satin's edge (no pile-up: the owner's pair photo had a 7-layer spot
there), and a bridge or arm shorter than 0.8 mm (1.5 satin widths) once trimmed is left out (a
blob). The paths are smooth Bezier paths through the fitted points (24 nodes per rim), not traced.
Clear lenses stay open: the skin fill under them is untouched. Dark ones are small areas in the lens
colour (at half its chroma: skin shines through the glass), sewn before the rims. Thread: the
closest design colour within ΔE00 15 of the frame colour (the accessory rule; usually the hair's),
else its own colour while under the thread cap (7 with `max_colors` 0), else the closest; never the
skin's or one within ΔE00 12 of it (frames that pale take the skin's line shade). Every object on
the facial hair's or the glasses' thread ends with a trim (`Connector::Trim`): a beard ending 2 mm
below a rim otherwise got a short connecting stitch across the face.

**Detail level** (`portrait_detail`, the app's Portrait "Detail" slider; `portrait::LEVELS`):

| level | glasses | facial hair | detail lines (budget × / shortest ×) | busy-region limit | region minimum × |
|---|---|---|---|---|---:|
| 1 | — | — | none | — | 2.0 |
| 2 | yes | beards ≥ 20 % of the face | none | — | 1.5 |
| 3 (default) | yes | + goatees (with their moustache) ≥ 1 %, on top of the skin | 1 / 1 (the D-101 lines) | 8 % | 1.0 |
| 4 | yes | as 3 | 1.6 / 0.75 | 11 % | 0.7 |
| 5 | yes | as 3 | 2.4 / 0.55 | 14 % | 0.5 |

The face never gets eyes, brows, a nose or a mouth at any level. The region minimum also sets
the smallest accessory kept.

`preview_colors` paints the same analysis at the preview resolution (regions in their colours,
detail lines in their shade, glasses in their thread at their stitched width, background
transparent). `outlines_only` traces the portrait's regions (no glasses, no lines).
`remove_background` and `line_art` do not apply.

**Bench** (12 Unsplash photos of one to two people, not in the repo: `KASNAK_PORTRAIT_BENCH=<dir>
cargo test -p kasnak-engine --features portrait-model --release --test portrait_bench -- --ignored
--nocapture` writes a stitch preview, the `.kas` and the model's classes per photo and a contact
sheet; `KASNAK_PORTRAIT_DETAIL=1,3,5` digitizes at each level into `<name>.d<level>.*` and
`contact.d<level>.png`, `KASNAK_PORTRAIT_OUT` picks the output folder). 90 mm tall, `max_colors` 0, through `Engine::auto_digitize` (layer cap included); model
load + first run 0.47 s:

| photo | inference ms | total ms | threads | stitches | layer max |
|---|---:|---:|---:|---:|---:|
| woman, brown shirt | 237 | 596 | 5 | 4,400 | 6 |
| woman, crescent-print top | 246 | 655 | 6 | 4,894 | 5 |
| wedding couple | 268 | 898 | 7 | 9,682 | 6 |
| man in the dark | 246 | 642 | 3 | 6,148 | 5 |
| older couple, street | 236 | 1,255 | 6 | 14,156 | 5 |
| couple at night | 226 | 1,014 | 4 | 15,150 | 6 |
| couple walking, alley | 237 | 1,122 | 7 | 7,185 | 6 |
| two friends, street | 244 | 1,067 | 7 | 7,580 | 6 |
| woman, studio | 249 | 623 | 4 | 5,323 | 6 |
| bearded man, hoodie | 235 | 731 | 3 | 8,068 | 5 |
| couple at the sea | 228 | 951 | 4 | 11,075 | 6 |
| man with cap, profile | 253 | 899 | 4 | 9,394 | 5 |

No cell over 6 layers (no purple spot) on any of them. With D-102 at detail 3 (the default) the
numbers are the same except the older couple (the man's round glasses, as a triple run: 7
threads, 14,057 stitches), the man with the cap (the black cap joins the hair's thread: 5,
9,403) and the woman in the studio (5,279); still no cell over 6 layers. With D-121 (same
machine, against the version before it): the older couple 6 threads, 14,403 stitches (was 5,
14,051: her sunglasses, his round frames and light collar), the man in the dark 6,069 (6,178: a stray
skin patch on his shirt is gone), the man with the cap 9,408 (9,391), the couple at night the same
stitches in a lighter brown jacket, the bearded man 4 threads, 8,292 (3, 8,067: his white chin),
the other seven picture for picture the same; no cell over 6 layers. Digitizing a photo takes 0.4–0.8 s longer (five photos, one at a time: 1.2–2.7 s
before, 1.7–3.4 s now).

**Weak / untested.** Dark or back-lit photos give dark silhouettes with few lines (the
levelling helps only so far); shadows can
still split a garment (a lit and a shaded half), and a garment's deep shadow can join the dark
trousers next to it (the walking couple: the man's jacket is a lit and a shaded area); patterned
clothes (prints, stripes, lace, bouquets) become one or two flat areas, sometimes with a stray
patch; two people of the same skin or the same black shirt that touch are one area unless the photo
has an edge between them; small people in a large photo get few model pixels (the second pass
helps); fingers at chest-print size rarely give lines; not yet sewn out. Glasses (D-102, D-121):
found on all four owner faces (two people, two photos), on the older man with thick round frames,
whose head is turned, and on the woman beside him with sunglasses; none invented on the other bench
photos (a woman with heavy eye make-up is the closest: see the bridge rule above). The bench woman
at the sea has lenses under 3 mm on the design (not sewn). Rimless or light frames with clear
lenses, lenses that mirror the sky, and faces under 60 px in the photo get none. A moustache without
a goatee is not drawn (a mouth or dark lips look the same to the rule); a moustache is made
symmetric about the face's box centre, which is off on a turned head. A light line along a face or a
garment in the realistic preview is the fill's own connection from the end of its underlay to the
start of its top rows (a hidden travel nearly parallel to the rows), not a portrait line:
`kasnak-stitch`'s `fill::append_hidden` takes the shortest route under the rows; see PLAN D-102.
Shirts in the skin's colour were tried with eight recoloured photos (D-121). A whole print of the
skin's colour that the model calls skin, with an edge all round, is still sewn as skin: it looks the
same as a hand on the shirt.

## Click-to-digitize modes (`region_mode`, IN-20)

| Mode | Result |
|---|---|
| `fill` (default) | As before: fill, satin columns for strokes, run lines for hairlines. |
| `satin` | Thin lines (≤ 1.2 mm, elongated) → satin lines along the centre, their measured width (≥ 0.8 mm). Strokes up to **8 mm** typical width → satin columns along the skeleton with their own variable width (columns ≤ 8 mm; uncovered junction blobs as one small fill underneath) when they cover the region well (≤ 25 % uncovered, ≤ 20 % double); otherwise one closed-shape satin (the stitch generator finds its columns). A region wider than 8 mm is refused (`Invalid`: "too wide for satin … use fill"). Contour as in `fill`. |
| `centre_run` | The skeleton as running stitch: one trail per stroke network (branches retraced), bean (×3) from 0.5 mm stroke width, stitch length from the curvature. The centre line is smoothed over about a quarter of the stroke width (`width²/8` [1 2 1] passes), so the pixel steps of the skeleton do not show; corners stay. A round blob has no centre line → `Invalid` ("use fill or outline run"). |
| `outline_run` | The region boundary (outer edge, then holes) as one running-stitch object, traced along the pixel cracks of the anti-aliased mask, smoothed and simplified like every other path; corners stay sharp. |

Measured (`tests/region_modes.rs`, 0.1 mm per px): outline run of a 10 mm circle — max radial
error 0.083 mm, total turning 360.0° (no back-and-forth); of a square ring — within 0.04 mm of
the edges with sharp corners; centre run of a 3 mm stroke at 27° — 2 nodes, 0.004 mm from the
true centre line, 0.00° turning; of a 2 mm ring (r 11 mm) — max radial error 0.086 mm, 360.0°
turning; a 3 mm curved stroke in satin mode → columns of 3.0 ± 0.4 mm.

## Parameters

| Option | Effect |
|---|---|
| `width_mm` | Final content width. Also sets the working pixel size. |
| `max_colors` | Upper bound for the colors (background excluded), merged down from the automatic clusters (stage 6). Fewer colors when the image has fewer. `0` = automatic (up to 12). Clamped to 32. A line-art color that would exceed it uses the closest region color within ΔE00 30 (black outlines in a near-black navy). |
| `remove_background` | Remove the dominant border color (flood fill + same-paint enclosed areas). Transparency is always background. With `false`, an opaque background becomes a (large, first) fill. |
| `detail` (0..1) | See the table below. |
| `min_region_mm2` | Smaller regions are merged into their dominant neighbour or dropped (salient details excepted); also the minimum cluster size. |
| `outlines` | Contour in one contrasting thread, sewn last (stage 13b): `outline_color` (auto = line-art color or `#1b1b1b`), `outline_style` run / bean (default) / satin of `outline_width_mm` (default 0.9). |
| `style` | `logo`: columns, line art only when strong. `illustration`: line art always (unless `line_art: off`), flat layer ranks, thinner salient details (× 0.7), thin slivers merged also next to the background. `photo`: fills (and thin shading lines) only, no line art, flat layer ranks (one block per color). `auto`: `illustration` or `logo` (stage 5b). |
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
- Single-threaded, no filesystem, compiles for `wasm32-unknown-unknown` (without the
  `portrait-model` feature). `preview_colors` keeps
  the last image (≤ 12 MP, ≈ 48 MB decoded plus ≤ 20 MB of rasters) in a process-wide cache.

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
- Without `thread_chart` the thread colors are the cluster colors.
- Preview vs. auto-digitize: the same analysis at a lower resolution, so details at the
  resolution limit can differ (a 0.8 mm white hairline on a colored bar stays a separate color in
  the preview, while auto-digitize at full resolution merges it into the page background).
- Adjustments do not rescue line art that is too faint for the line-art pass (it is detected on
  the colors before them); `line_art: "on"` still needs dark strokes.
- Satin mode measures width with the region's 75th-percentile stroke width; a region that is a
  narrow stroke with one wide blob may be refused or split into columns plus a fill.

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
- Wave K1: `tests/defaults_unchanged.rs` — golden output of every PNG sample (two option sets,
  three clicks) recorded before the K1 options (`tests/golden/defaults.txt`; counts exact,
  numbers ± 0.02 so platform math libraries cannot fail it; re-recorded once for the 0.9 mm
  overlap, which changed only fill outlines next to borders), the new fields spelled out with
  neutral values (and a whole-image crop, an empty chart id) give identical output, and the JSON
  names match `packages/engine-api/src/types.ts`. `tests/adjustments.rs` — crop, messy-artwork
  color restoration (numbers above), automatic color count unchanged by contrast, chart threads
  (all four charts, CIEDE2000-nearest), preview (size, transparency, palette = digitized
  colors, chart names, crop aspect, cache determinism, adjustments follow auto-digitize) and an
  ignored 2000 px timing test (median slider step < 150 ms), user charts through the
  `*_with_chart` entry points (two touching reds on one user thread become one region).
  `tests/auto_digitize.rs` also checks the wide-tight-turn cut on a horn-like bend (4 mm stroke
  swelling to 7.5 mm in a 10 mm-radius turn: the bend is a fill, the legs satin columns). `tests/region_modes.rs` — the four
  modes with the geometry numbers above, satin refusal over 8 mm, chart on a clicked region.
- Portrait: unit tests in `src/portrait.rs` on a synthetic class map (no model needed): eyes
  filled but a beard kept, a dark lower face turned into a beard but an upper-face shadow not,
  dark photos levelled and normal ones not, stray blobs and a cut-off stranger dropped, colours
  pushed apart and capped, shades, and a whole scene — hair, skin, a black shirt with a lighter
  fold, blue trousers, an arm across — giving four regions, a detail line on the fold and none in
  the face, clothes → skin → hair → lines, and more than one fill angle; glasses
  (`portrait::glasses` and `portrait`): a synthetic face with two dark rings, a bridge and arms
  gives two closed rims on the rings (centre and size), a bridge and both arms, wire (1.5 px) or
  thick (6 px), dark; the same face without rings (eyes and brows only) gives none, nor do eyes with
  a make-up line; square lenses keep their corners, a turned head its unequal round rims off the
  centre and the long near arm, dark lenses without a frame are sunglasses; a print and the half of
  it called skin become clothes, a hand and a bag do not; a skin-coloured shirt is pushed off the
  skin, never merged with it, and gets its own chart thread; through `analyze` the glasses are sewn
  after every fill (satin for thick frames), no "others" fragment is left, level 1 sews none; head
  fragments (wall-coloured stubble → hair, an eye-band fragment → face skin, a red clip and an
  earring stay); a moustache over red lips and a goatee under them become the accent from level 3
  (the classes untouched), never at levels 1–2, the lips and a dark eye in a bald face's lower half
  never; and more detail never less (lines, line length and objects non-decreasing over levels 1–5,
  none at 1–2). `tests/portrait.rs`: with the feature, the model on a generated head-and-shoulders
  picture (shape, classes, time) and the whole style (90 mm tall, ≤ 7 threads, preview); without it,
  the clear error. The bench is `crates/kasnak-engine/tests/portrait_bench.rs` (above).
- Full-precision regression check (developer tool, private images stay local):
  `cargo run -p kasnak-image --release --example fingerprint -- <images> --click X,Y …` prints an
  FNV hash of the complete output per image and option set; compare it with the same tool built
  from the previous version of the crate.
- Visual review tool (outputs go to `target-image/`, never commit them):

  ```sh
  cargo run -p kasnak-image --release --example digitize_preview -- <image> [--width MM] [--colors N] [--detail D] [--outlines] [--keep-bg] [--scale PX_PER_MM] [--line-art auto|on|off] [--style auto|logo|illustration|photo]
  cargo run -p kasnak-image --release --example digitize_preview -- --synthetic
  cargo run -p kasnak-image --release --example digitize_preview -- --stress
  cargo run -p kasnak-image --release --example digitize_preview -- --write-messy <dir>
  cargo run -p kasnak-image --release --example color_preview -- <image> [--colors N] [--contrast C] [--brightness B] [--sharpen S] [--chart ID] [--crop X,Y,W,H] [--runs N] [--sweep]
  ```

  It writes `<name>.svg`, `<name>.preview.png` (fills flat, satin hatched, columns with their
  stitch direction) and a copy of the source; `digitize_preview` also takes `--brightness`,
  `--contrast`, `--sharpen`, `--chart`. `color_preview` writes `<name>.colors.png` and prints
  preview timings (`--sweep` changes the contrast on every run, like a slider drag).
