# kasnak-geom — geometry toolkit

Owner: **stitch team**. Used by `kasnak-stitch`; available to `kasnak-text`, `kasnak-image` and
anyone else in the engine chain. Pure Rust, compiles for `wasm32-unknown-unknown`, no threads.

## Conventions

- Millimetres, **Y axis down** (as `kasnak-core`). Angles in radians unless the name ends in
  `_deg`; a positive angle rotates **clockwise on screen**.
- A *ring* is a closed polyline whose first point is **not** repeated at the end.
- **Winding:** outer rings have a **positive** signed area (shoelace; clockwise on screen),
  holes a negative one. Every constructor in this crate normalises winding.
- **Robustness:** no function panics on degenerate input (empty, NaN, collinear,
  self-intersecting, huge). Points that are non-finite or beyond `polygon::MAX_COORD`
  (10⁷ mm) are dropped before they reach the overlay engine; results are empty or best-effort.

## Modules and main API

| Module | Items | Notes |
|---|---|---|
| `polyline` | `length`, `ring_length`, `signed_area`, `ring_centroid`, `bounds`, `closest_point_on_segment`, `dist_point_segment`, `project` → `Projection {point, dist, segment, t, s}`, `dist_point_polyline`, `turn_angle`, `segment_intersection`, `sanitize`, `rotate_ring`, `ring_start_near`, `ArcPolyline` | `ArcPolyline` caches cumulative lengths: `point_at(s)` and `locate` (binary search), `tangent_at`, `smooth_tangent_at(s, h)`, `project`, `sub_path(s0, s1)` (wraps for rings; O(log n + k)). |
| `resample` | `resample(points, closed, step, corner_deg)`, `corner_flags`, `densify`, `DEFAULT_CORNER_ANGLE_DEG = 30` | Splits at corners (turn > threshold; small turns within 0.4 mm are summed so filleted corners count) and divides each span into `round(len/step)` **equal** parts. Rings always keep vertex 0 (rotate first to choose the start). |
| `simplify` | `simplify` (Douglas–Peucker, iterative), `simplify_ring` | |
| `polygon` | `Polygon {outer, holes}` (+ `area`, `perimeter`, `bounds`, `contains`, `closest_boundary_point`, `boundary_distance`, `transformed`, `rotated`, `normalize_winding`), `PolygonIndex` (bounding-box grid: `contains(polys, p)`, `locate(polys, p)` → polygon index), `point_in_ring`, `polygons_from_rings` / `_polylines` / `_path` (**even-odd**), `contains`, `area`, `perimeter`, `bounds`, `boundary_distance`, `rotate_polygons`, `all_rings` | Building from rings resolves self-intersections: a bow-tie becomes two triangles; nested rings alternate outer/hole. `polygons_from_path` uses only closed subpaths. `PolygonIndex` answers point queries over thousands of pieces without a linear scan. |
| `boolean` | `union`, `intersection`, `difference`, `xor`, `boolean(a, b, BoolOp)`, `simplify_polygons` (merge overlaps, non-zero), `simplify_rings(rings, FillRule)` | Integer-robust overlay from `i_overlay` 9 (MIT/Apache-2.0). Pieces below 10⁻⁶ mm² are dropped. |
| `offset` | `offset(polys, delta, JoinStyle)` (+ grow / − shrink), `inset`, `offset_valid` (fast path for already valid input), `offset_polyline`, `offset_ring` | Polygon offsets are always valid (may split or vanish). `offset_valid` skips the cleaning passes for input that is already valid (e.g. overlay output): much faster on shapes with many holes. `JoinStyle::Miter` clips corners sharper than ~17° and is slow on shapes with hundreds of holes — prefer `Bevel` / `Round` there. `offset_polyline` / `offset_ring` keep **one point per input vertex** (mitre limited) — handy for satin rails and cheap contour insets; they may self-intersect on tight curves. |
| `scan` | `scan_rows(polys, spacing, phase)` → `ScanRow {index, y, spans}`, `scan_rows_rotated`, `scan_rows_at(polys, ys)`, `crossings_at_y`, `Frame` (`to_local` / `to_world`) | Rows at `y = (index + phase) · spacing` on a **global grid**; half-open edge rule so vertices on a row count once; even-odd spans. At most 2 million rows (else empty). `scan_rows_at` scans rows at given sorted positions (`index` = position in the list), e.g. for gradient density (FS-17). |
| `index` | `SegmentIndex` (uniform grid, CSR): `crossings(a, b)`, `crosses(a, b, eps)`, `ray_hit(origin, dir, min, max)`, `nearest(p, max_dist)`, `point_inside(p)`; `from_polygons`, `from_rings`. `PointGrid<T>`: `new(points with tags)`, `nearest_k(p, k, keep)`, `remove(p, tag)` | Grid ≤ 512×512 cells, DDA traversal. `ray_hit` walks the cells in order and stops at the first hit; `point_inside` is an even-odd ray test whose cost depends on the cells along the ray, not on the number of rings. `PointGrid` gives k-nearest queries with removal (greedy orderings in near-linear time). Used for routing, ray-cast rungs, fixed-angle satin lines and coverage tests. |
| `axis` | `principal_axis` (area moments, holes subtract) → `PrincipalAxis {centroid, angle, major, minor}`, `principal_axis_points`, `centroid`, `convex_hull`, `oriented_bounds` (minimum-area rectangle), `width_estimate` (`2·area/perimeter`) | |
| `fit` (engine-shaping) | `fit_cubics(points, t0, t1, tolerance)` → `Vec<Cubic>` (`Cubic = [Point; 4]`), `fit_cubics_within(…, max_pieces)` → `Option`, `straightness(&Cubic)` | Least-squares cubic Bézier fitting of densely sampled curves (Schneider's method from its published description: chord-length parameters, handle lengths along fixed end tangents, Newton re-parameterisation, split at the worst point with a shared tangent → G1 chains). Every sample within `tolerance`; `_within` gives up beyond `max_pieces` or a work budget (pathological noise). Used by the shaping commands to turn offsets / boolean results back into curves. |
| `stroke` (engine-shaping) | `offset_polygons(polys, delta, JoinStyle, tolerance)`, `stroke(lines, closed, width, JoinStyle, tolerance)`, `stroke_mixed(open, rings, width, join, tolerance)`, `arc_step(radius, tolerance)`, `MAX_STROKE` (10⁵ mm) | Polygon offsets and pen outlines of polylines whose round joins and caps stay within a chord `tolerance` (via `i_overlay`). Open lines get caps matching the join (round / square / butt); closed rings get no caps and keep their inside as a hole. Inputs are cleaned (non-finite and repeated points dropped), outputs are valid polygons with Kasnak's winding. Used by the engine's shaping commands (offset, outline of runs and satin lines). |
| `skeleton` | `skeleton(polys, &SkeletonOptions)` → `Skeleton {nodes, branches, cell}`; `Skeleton::longest_path()` → `SkeletonPath {points, radii}`, `total_length`, `max_radius` | Raster medial axis, see below. Radii = distance to the boundary (stroke width = 2 × radius). |

### Skeleton algorithm

1. Rasterise the polygons with scan rows at cell centres. Cell = `width_estimate / 8`
   (≥ 0.01 mm), grown until the grid has at most `max_cells` (default 300 000) cells.
2. Exact squared Euclidean distance transform (separable lower-envelope algorithm).
3. Zhang–Suen thinning, then removal of redundant "staircase" pixels (pixels whose
   neighbours stay 8-connected without them), giving a strictly 1-pixel-wide skeleton.
4. Graph extraction: pixels with ≠ 2 neighbours are node pixels (clustered); chains between
   them are branches; pure cycles get one artificial node.
5. Pruning: repeatedly remove the shortest leaf branch shorter than
   `prune_ratio (1.6) × junction radius + 2 cells`; merge degree-2 nodes; smooth branches
   (5-point moving average).
6. `longest_path`: double Dijkstra sweep (exact for trees, a good spine for graphs with
   cycles).

Accuracy is about one cell. Shapes thinner than a cell return an empty skeleton.

## Performance notes

All algorithms are O(n log n) or better in the number of vertices / rows except
`polyline::project` (linear per query; use `SegmentIndex` for many queries). Typical costs
(release): offset of a 1 000-vertex polygon ≈ 0.1–0.5 ms (a boolean offset has a fixed
overhead of ≈ 0.2 ms per call, so callers doing hundreds of small offsets should use a
vertex offset when it stays valid); skeleton of a 30 × 3 mm stroke < 1 ms; scan of a
100 × 100 mm square at 0.4 mm < 0.1 ms; `ray_hit` over a 10 mm reach ≈ 1 µs.

## Tests

`cargo test -p kasnak-geom`: unit tests per module plus property tests on deterministic
random polygons (`src/proptests.rs`): insets stay inside at distance ≥ d, outsets contain
the original, boolean area identities (|A∪B| = |A| + |B| − |A∩B|, |A\B| = |A| − |A∩B|),
scan rows measure the area within perimeter × spacing, resampling stays on the line, keeps
corners and never exceeds 1.5 × step. The distance transform is checked against brute force,
`SegmentIndex::nearest` against a linear scan, `PointGrid::nearest_k` against sorting,
`PolygonIndex` against linear `contains`, and `SegmentIndex::point_inside` against
`polygon::contains`.

## Known gaps

- The skeleton is raster-based (cell-size accuracy); a Voronoi-based medial axis would be
  more precise for very thin strokes.
- `offset_polyline` / `offset_ring` do not resolve self-intersections (by design: they keep
  vertex correspondence). Use `offset` when a valid polygon is required.
- Apart from `fit` (curve fitting of results), operations work on flattened polylines.
