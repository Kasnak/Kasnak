# Auto-digitize (`kasnak-image`)

Owner: **image team**. Turns a raster image (PNG, JPEG, WebP, BMP, GIF) into **normal editable
objects**: closed paths with `Fill` or `Satin`, and open or closed paths with `Run`.
It uses classic computer vision only (no AI provider, no heavy CV crates). Every algorithm is
written from scratch (clean room). See `PLAN.md` §6.13.

## API

```rust
pub struct AutoDigitizeOptions { width_mm, max_colors, remove_background, detail, min_region_mm2, outlines }
pub fn auto_digitize(image_bytes: &[u8], options: &AutoDigitizeOptions) -> Result<(Vec<Object>, Vec<Thread>)>;
// additions
pub struct ImageInfo { width_px, height_px, has_transparency, background: Option<Rgb>,
                       content_width_px, content_height_px, suggested_colors, palette: Vec<Rgb> }
pub fn analyze_image(image_bytes: &[u8]) -> Result<ImageInfo>;
pub const MAX_COLORS: usize = 32;       // max_colors is clamped to this
pub const AUTO_MAX_COLORS: usize = 12;  // max_colors = 0 means "automatic, up to 12"
```

The output:
- objects are **centred on the origin** (design origin = hoop centre) and the content is exactly
  `width_mm` wide (height follows the aspect ratio of the content after background removal);
- objects are in **sewing order**; `Object::thread` indexes the returned thread list, which is
  ordered by first use; one thread per color cluster, named descriptively ("Red", "Dark Blue",
  "Light Gray", duplicates get " 2", " 3");
- outer rings run **clockwise on screen** (positive `Polyline::signed_area`, Y down), holes
  counter-clockwise; outer ring first, then holes (largest first);
- nodes are corners or smooth Bezier nodes (`PathNode` handles), editable as usual;
- object ids are fresh random UUIDs; everything else is deterministic for the same bytes and
  options.

`analyze_image` is meant for the digitize dialog: image size, transparency, the background
color that `remove_background` would drop, the content size (to show the resulting height for a
given width) and a suggested `max_colors` with its palette (most frequent first).

Errors (`kasnak_core::Error`): undecodable / truncated data → `Parse`; unknown format →
`Unsupported`; too large, zero size, invalid `width_mm` (≤ 0, NaN, > 10 m) or an image without
foreground ("nothing to digitize") → `Invalid`. Out-of-range `detail` / `min_region_mm2` are
clamped, not errors. Library code never panics on hostile input.

## Pipeline

| # | Stage | Module | Algorithm |
|---|---|---|---|
| 1 | Decode | `raster` | `image` crate (png, jpeg, webp, bmp, gif decoders only, no rayon). Header checked first: ≤ 32 768 px per side, ≤ 64 MP, decoder budget 512 MiB, so a hostile header fails before any pixel buffer exists. EXIF orientation applied. Converted to RGBA8. |
| 2 | Preview + background | `prepare` | Box-reduced preview (≤ 1024 px). Transparent pixels (α < ½) are always background. With `remove_background`, unless the border is mostly transparent, the most frequent border color (5-bit bins, refined by a ΔE 12 mean shift) becomes the background if it covers ≥ 30 % of the border. Tolerance adapts to the border noise: `ΔE76 = clamp(3σ + 7, 9, 20)`. |
| 3 | Auto-crop + working raster | `prepare`, `raster` | Content box from the preview, cut from the **full-resolution** image (+ 3 working px margin), integer box reduction then a separable tent resample (area-like when shrinking, bilinear when enlarging, alpha-premultiplied). Working size: longest side = `long_mm / px_target`, clamped to `[300, max_side]`, never more than 8× the source. Small images are enlarged on purpose: anti-aliased edges then give sub-pixel-smooth contours. |
| 4 | Denoise | `prepare::bilateral` | 5×5 bilateral filter in CIELAB (σs 1.5 px, σr 5 ΔE; LUT weights; exact shortcut for uniform windows). Edges stay sharp, JPEG noise goes. |
| 5 | Background key | `prepare` | Pixels within the tolerance of the background color are background **everywhere** (also enclosed areas such as letter counters). |
| 6 | Color reduction | `quantize` | *Mixed* (anti-aliased) pixels are detected: the color lies on the Lab segment between two opposite neighbours 1 or 2 **source** pixels away (the distance scales with the enlargement factor) that differ by ≥ ΔE 10. Pure pixels are binned (2 ΔE Lab cells, mean color + count) and clustered with weighted k-means (k-means++ seeding, heaviest bin first, then D² sampling with a fixed-seed SplitMix64 → deterministic; ≤ 40 Lloyd iterations). Clusters closer than **ΔE00 8** (CIEDE2000) are merged (closest pair first, re-iterate). Clusters with fewer pixels than one minimum region are dropped. Mixed pixels take the closest color among pure pixels within ±2 source pixels, the background included — so a red/white fringe becomes red or background, never pink. |
| 7 | Segmentation | `segment` | 4-connected components per label. Regions smaller than `min_region_mm2` merge into the neighbour sharing the longest border (smallest first, priority queue); a foreground speck whose dominant neighbour is the background is dropped; enclosed background specks (holes) are filled; background touching the image border is never merged. Then **fringe cleanup**: a thin region (area / border ≤ 1 source px) lying between two differently colored regions whose color is a blend of theirs merges into the closer one (a black outline between red and blue is not a blend and stays). |
| 8 | Classification | `classify` | Exact Euclidean distance transform (separable lower envelope) to the region boundaries; at ridge pixels (local maxima ≈ medial axis) the local stroke width is `2·(dt + ½)`. `typ` = 75th percentile, `line` = 90th percentile, `max` = maximum; elongation = `area / typ²`. Rules below. |
| 9 | Order | `order` | Constraints only between touching objects; greedy topological sort that keeps the current thread whenever possible. Rules below. |
| 10 | Overlap | `distance::grow_region` | Each fill/satin grows (geodesic chamfer distance, two passes ×2) into the touching objects that are sewn **after** it: by the overlap distance under fills and satins, and under lines **up to the line centre plus an underlap** of `min(overlap, ¼ line width)`, so the line covers the fill edge and no fill shows outside it. Only the 4-connected part around the region is kept. |
| 11 | Vectorise | `trace` | Crack following along pixel edges (inside on the right, right turn first at saddles = 4-connectivity, matching the segmentation); vertices are pixel-edge **midpoints** (staircases become straight diagonals). Corner-preserving smoothing: corners = local maxima of the turning angle over ±4 samples above 40°; other vertices get `iterations` passes of a [1 2 1]/4 kernel. Points on the image frame stay put. Douglas–Peucker (closed rings split at the leftmost point and the point farthest from it). Bezier: vertices turning more than `corner_deg` (and frame points) are corner nodes, the others get Catmull-Rom tangents with handles ⅓ of the adjacent segment. Rings with < 3 points or < 1 px² are dropped. |
 12 | Lines | `skeleton` | | 12 | Lines | `skeleton` | Zhang–Suen thinning, then removal of redundant staircase pixels (simple points, Yokoi number = 1, ≥ 3 neighbours) → 8-thin skeleton. Graph: node pixels (degree ≠ 2) clustered, chains between them are edges; spurs shorter than 1.5 × line width and tiny loops are pruned. **Satin lines** (≥ 0.8 mm): the graph is split into *strokes* without retracing — at each node edge ends are paired by straightest continuation (bend < 60° at junctions), so a T gives bar + stem and a ring one stroke; each stroke is a centre line with `SatinParams::centre_line = true` — open strokes as open paths, rings as **closed** paths (first point not repeated), which the stitch generator sews as a seamless satin border loop instead of filling the shape with columns. **Run lines** (< 0.8 mm): one continuous trail per component (Chinese-postman style): odd nodes are paired greedily by shortest path (Dijkstra once per odd node), those paths are sewn twice, the remaining two odd nodes are start and end. Lines shorter than 1 mm are dropped. More than 64 branch ends → the region is not a line and becomes a small fill. |

## Classification rules

| Result | Condition | Parameters set |
|---|---|---|
| Satin line (centre-line path, `centre_line = true`; rings closed) | `line` width ≤ **1.2 mm** and ≥ **0.8 mm** (PLAN §6.3 minimum column width) | `Satin` with `width` = measured width (+ ½ px estimate bias, rounded up to 0.1 mm), so the column covers the line's real width and the fill edge under it |
| `Run` (centre line) | `line` width < **0.8 mm** | length 2.0 mm; `repeats` 3 (bean) if the line is ≥ 0.5 mm wide, else 1 |
| `Satin` (closed path, auto columns) | `typ` ≤ **6 mm**, `max` ≤ **8 mm**, elongation ≥ **3**, and no hole or exactly one *ring-like* hole (hole area ≥ ½ the region area) | `SatinParams::default()` with `width` = measured typical width (informative for closed paths) |
| `Fill` | everything else | `angle_deg`: rows **perpendicular to the principal axis** for elongated regions (axis ratio ≥ 1.3; short rows across the shape like a satin, stable on fabric); **45°** for roundish ones. Range (-90°, 90°], positive = clockwise on screen |

Letter-like strokes with several holes (A, B, 8) become fills, because an automatic satin with
several holes is rarely clean.

## Sewing order

- Layer rank: fills (0) → satins (1) → lines (2, satin lines and runs) → outlines (3).
- For two **touching** regions A, B with key `(rank, −area)` A < B, A must be sewn before B if
  the rank is lower, or A is ≥ 1.5× larger, or B touches only A (enclosed detail). Other pairs
  are free (the earlier one simply extends under the later one).
- An outline (when `outlines`) comes after its fill and after every object touching that fill.
- Greedy topological order: among available objects take one with the current thread (lowest
  rank, then nearest centroid); otherwise switch to the available object with the lowest rank
  and largest area. This minimises color changes as far as layering allows.

## Gaps between neighbours (overlap strategy)

Neighbouring regions share pixel edges exactly, but simplification and fabric pull would open
gaps. Instead of a shared-edge topology, each fill/satin **extends under** the touching objects
sewn after it by `overlap = max(0.25 mm, 2 × DP tolerance)` — enough to cover the worst-case
deviation of both simplified outlines. Under a **line** (outline strokes of cartoons and
logos) a fill reaches exactly the line's centre plus an underlap of `min(overlap, ¼ width)`:
the satin line (± ½ width) hides the fill edge with margin, so no fill shows outside the
outline and there is no bare strip between them — also where tatami rows run tangent to a
curved edge (QA regression `outline_covers_fill_edge_without_gaps_or_overhang`). Hairline runs
(< 0.8 mm) sit on that centre too. Nothing extends into the background, so the outer size is
exact. Holes of earlier objects therefore shrink by the overlap (tested: a sample grid inside
the badge is fully covered).

## Parameters

| Option | Effect |
|---|---|
| `width_mm` | Final content width. Also sets the working pixel size. |
| `max_colors` | Upper bound for k (background excluded). Fewer colors when the image has fewer (merging ΔE00 < 8, dropping clusters smaller than one minimum region). `0` = automatic (up to 12). Clamped to 32. |
| `remove_background` | Color-key the dominant border color. Transparency is always background. With `false`, an opaque background becomes a (large, first) fill. |
| `detail` (0..1) | `px_target = lerp(0.22, 0.09)` mm, `max_side = lerp(600, 1000)` px, DP tolerance `lerp(0.18, 0.05)` mm (≥ 0.8 px), Bezier corner angle `lerp(65°, 45°)`, smoothing passes `lerp(6, 3)`. |
| `min_region_mm2` | Smaller regions are merged into their dominant neighbour or dropped. Also the minimum cluster size. |
| `outlines` | Adds a run outline (same thread) around every fill, sewn after it and its neighbours. |

## Limits

- Input: ≤ 64 MP, ≤ 32 768 px per side, decoder allocations ≤ 512 MiB; working image ≤ 4 MP
  (in practice ≤ 1000 × 1000).
- Memory: peak ≈ decoded RGBA8 (4 B/px) + preview + a few working-size buffers.
- Performance (release, 1000 × 1000 logo, detail 1): ≈ 0.4–0.9 s on a busy dev machine
  (ignored test `timing_1000px_logo_under_two_seconds`, budget 2 s). Busy photos are similar.
- Single-threaded, no filesystem, compiles for `wasm32-unknown-unknown` (the web lite edition
  does not expose auto-digitize, but the engine chain must build).

## Known gaps / ideas

- **Background keying is global**: enclosed areas of the background color (letter counters,
  but also intentionally white details inside a colored badge) are dropped. Users who need
  them set `remove_background = false` (then the outer background becomes a fill too). A
  per-color "keep" option would be better UX.
- Gradients and photos are posterised into bands; there is no special photo mode.
- No shared-edge topology: neighbouring outlines are simplified independently and made
  gap-free by overlap, so the earlier object carries a little hidden extra stitching.
- Satins are emitted as closed paths for the stitch team's auto columns; branched strokes
  (letters such as K, X) rely on that generator handling junctions. Splitting strokes into
  explicit `Shape::Column` rails is a possible improvement.
- Very small source images (< ~150 px) are enlarged up to 8×; 1-px features at that size are
  ambiguous (thin bands may merge with neighbours).
- Thread colors are the cluster colors; mapping to a thread chart (CIEDE2000 nearest) is left
  to the caller / thread-chart feature.
- The preview `analyze_image` count is a heuristic (clusters ≥ 0.5 % of the content).

## Testing

- Unit tests per module (Lab/CIEDE2000 reference pairs, fast cube root, resampling, EDT vs brute
  force, crack tracing winding/holes/saddles, DP, smoothing, Zhang–Suen + Euler trails, k-means
  determinism, segmentation merging, fringe cleanup, classification, ordering).
- Integration tests (`tests/auto_digitize.rs`) on images drawn in code (`tests/support`):
  circle size/area, ring hole, two-color layering, no-gap coverage, satin vs run lines,
  transparent PNG, anti-aliasing (PNG and JPEG) without extra colors, `max_colors`,
  determinism, garbage/truncated input, huge headers (crafted PNG/GIF), blank image, kept
  background, outlines, small-region merging, EXIF orientation, `analyze_image`, every file in
  `tests/samples/images/`, and an ignored release timing test.
- Visual review tool (outputs go to `target-image/auto-digitize/`, never commit them):

  ```sh
  cargo run -p kasnak-image --release --example digitize_preview -- <image> [--width MM] [--colors N] [--detail D] [--outlines] [--keep-bg]
  cargo run -p kasnak-image --release --example digitize_preview -- --synthetic   # built-in logos
  cargo run -p kasnak-image --release --example digitize_preview -- --stress      # photo-like image
  cargo run -p kasnak-image --release --example digitize_preview -- --write-samples tests/samples/images
  ```

  It writes `<name>.svg`, `<name>.preview.png` (fills flat, satins hatched, runs as lines) and a
  copy of the source.
