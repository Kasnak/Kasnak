# Engine facade (`kasnak-engine`)

Owner: engine team. Code: `crates/kasnak-engine`. Frozen API: `docs/contracts.md`.

The engine is the single entry point for the desktop app, the web worker, the AI assistant and
the CLI: the open document, commands with undo/redo, stitch generation with caching, planning,
validation, statistics, import/export and rendering.

## 1. Document and history

- The document is an immutable `Arc<Design>` snapshot. `apply(cmd)` clones the design, applies
  the command with `apply_command` and pushes the previous snapshot on the undo stack (max 200
  steps). A `Command::Batch` is one undo step; if any command in it fails, nothing changes.
- `revision()` increments on every change (apply, undo, redo, load, new design).
- Undo labels come from `Command::label()`; `auto_sequence()` uses "Auto-sequence".
- `upgrade_defaults()` ("Update to current defaults", D-31 / D-48 / D-53) applies
  `Design::defaults_upgrade_commands()` — the current `defaults_version` plus the new defaults
  for satin density / push compensation and lock stitches the user never changed — as one undo
  step "Update to current defaults"; a design that is already current gets no undo step. Every
  object regenerates (the version is part of the stitch cache key, §2).
- `Reorder` must list every object exactly once (unknown or repeated ids are rejected);
  `AddObject` rejects duplicate ids; `UpdateObject` rejects unknown ids.

## 2. Stitch generation and caches

- `generate_object` expands text with `kasnak_text::expand_text` and generates every glyph with
  `kasnak_stitch::generate`; glyphs are joined with jumps (the planner adds trims and locks for
  long jumps). Other shapes go straight to `kasnak_stitch::generate`.
- **Object cache** (per object id): an entry stores a copy of the object, the machine key (id
  plus `max_stitch`, `min_stitch` and `trim_threshold` — the values the generators read —
  because a user machine can be edited under the same id, OU-03), the fabric key (id plus
  spacing factor, pull compensation and underlay strength, because a user fabric can be edited
  under the same id), the design's `defaults_version` and the result (stitches or error). It is reused when
  the object is *equal* to the copy and the keys match — this covers everything that affects
  generation (shape, transform, stitch parameters, underlay, locks, entry/exit; machine;
  fabric) and is cheaper than hashing a JSON serialisation (no allocation, no collisions). Palette and metadata changes therefore do
  not regenerate anything. Entries of deleted objects are dropped on the next pattern build.
- Cache misses are generated **in parallel** with `rayon` on native targets (sequentially on
  wasm32).
- **Pattern cache:** the planned `StitchPattern` is cached per revision. A command that changes
  only the colorways (`SetColorways`, or a batch of them) keeps the cached pattern and its
  colour-block slots for the new revision (colorways never change stitches, D-49).
- **Colorway cache:** patterns planned for colorways with their block slots, per revision (§8c).
- **Outline cache:** outlines (used by hit-testing) are cached per object by equality.

## 3. Error policy

One failing object never fails the design:

- generation errors and generator **panics** (caught with `catch_unwind` on native targets) are
  stored in the cache as the object's result;
- `stitch_pattern()`, `stats()`, `export()`, `render_png()` plan the remaining objects;
- `validate()` reports each failed visible object as `Severity::Error`, code `object_failed`,
  with the object id, its outline centre as position and the error message;
- `failed_objects()` lists them; `object_stitches(id)` returns the error for that object;
- `object_bounds()`, `hit_test()` and `objects_in_rect()` fall back to the object's outline, so
  broken objects can still be selected and fixed;
- `save_kas()` never fails because of rendering (missing renderer, errors or panics): the
  preview image is simply left out.

## 4. Planning

`stitch_pattern()` plans the visible objects with `kasnak_plan::plan` (see
`docs/engine/planning.md`) using the design's machine and fabric profiles (unknown ids fall
back to the defaults).

### Machine, hoop and fabric lookup (D-44: user hoops HO-03, user fabrics EF-18, user machines OU-03)

- **Machine** (`Engine::machine()`, generation, planning limits, the time model, validation,
  hoops, export, the cache key): the design's own copy of a user machine,
  `settings.custom_machine`, when `settings.machine` equals its id; else the built-in profile
  with that id; else the first built-in one. A user machine's numbers are made safe by
  `sanitize_machine` (the ranges the stitch generators clamp to): `max_stitch` 1–50 mm (else
  7), `min_stitch` 0 – `max_stitch / 4` (else 0.3), `trim_threshold` 0.1–1000 mm (else 2),
  `max_jump` 1–1000 mm (else 12.1), `needles` ≥ 1; validation names the adjusted fields
  (`invalid_machine`). Its hoops are the machine hoops of §4 (hoop lookup below), its
  `needles` choose the time model (§6), its `trimmer` / `trim_mode` drive planning and the
  writers.
- **Fabric** (`Engine::fabric()`, generation, planning, the cache key): the design's own copy of
  a user fabric, `settings.custom_fabric`, when `settings.fabric` equals its id; else the
  built-in fabric with that id; else the default fabric. The stitch generators clamp the
  profile's values, so a hand-edited file cannot break generation.
- **Hoop** (validation): `settings.custom_hoop` when `settings.hoop` equals its id (it wins over
  a machine hoop with the same id); else the machine hoop with that id; else the machine's
  default hoop (`hoops[0]`). A custom hoop without a usable size (non-finite or ≤ 0) is
  reported as `unknown_hoop` and the default hoop is used. `Engine::hoop()` returns this hoop
  (reports print it). Hoops are rectangles or ovals
  (`HoopShape`): an oval sewing field is the ellipse inscribed in `width × height`, centred on
  the origin (hoop centre).

## 5. Editing helpers

| Method | Behaviour |
|---|---|
| `object_outlines(id)` | Design coordinates, transform applied: path → flattened subpaths (0.05 mm); column → both rails; text → glyph shapes from `expand_text`, flattened; points → one open polyline; stitches → open polylines split at jumps / trims. |
| `object_bounds()` | Visible objects: bounds of generated stitches, or of the outline when generation failed; objects without geometry are omitted. |
| `hit_test(p, tol)` | Topmost (last sewn) visible, unlocked object. Area objects (closed paths with fill / satin / contour / applique, and columns) are hit by even-odd point-in-polygon of the transformed geometry, so **holes are hollow**; columns with closed rails (satin rings) are the even-odd area between the two rails, so the inside of a ring is hollow. Satin centre lines (open paths, and closed paths with `centre_line`) are hit within `tol + width/2` of the line and are hollow inside. Text is also hit inside closed glyph outlines (even-odd). Every object is hit within `tol` of its outline or of its stitch segments. Point-in-polygon and distances use `kasnak-geom`. |
| `objects_in_rect(r)` | Visible, unlocked objects whose bounds lie completely inside `r` (corners in any order). |
| `preview_pattern(cmd)` | Plans a scratch copy with `cmd` applied. Reads the object cache; misses go to a separate preview cache (≤ 256 entries) that is promoted to the main cache when the same objects are later applied. History, revision and the pattern cache are untouched. |
| `auto_sequence()` | Reorders with `kasnak_plan::auto_sequence`; one undo step, no step when already optimal. |
| `fonts()` | `{ builtin: kasnak_text::builtin_font_names(), system: kasnak_text::system_font_families() }`. |

## 5b. Shaping (PLAN D-46; AR-09…AR-16, IN-15, IN-16)

Pure functions in `kasnak_engine::shaping` plus `Engine::outline_of`. They change nothing: the
UI applies results with ordinary commands (one undo step per action). The bindings expose them
as `EngineApi.geometry` (`outline`, `boolean`, `offset`, `simplify`, `breakApart`, `divide`,
`knife`; see `packages/engine-api/src/api.ts`).

```rust
pub mod shaping {
    pub enum BoolOp { Union, Subtract, Intersect, Xor }   // serde: "union", "subtract", …
    pub enum JoinStyle { Round, Miter, Bevel }            // serde: "round", …; Default = Round
    pub fn boolean(op: BoolOp, a: &Path, b: &Path) -> Result<Path>;
    pub fn offset(path: &Path, distance: f64, join: JoinStyle) -> Result<Path>;
    pub fn simplify(path: &Path, tolerance: f64) -> Result<Path>;
    pub fn break_apart(path: &Path) -> Result<Vec<Path>>;
    pub fn divide(paths: &[Path], overlap: f64) -> Result<Vec<Path>>;
    pub fn knife(path: &Path, line: &[Point], overlap: f64) -> Result<Vec<Path>>;
}
impl Engine { pub fn outline_of(&mut self, ids: &[ObjectId]) -> Result<Path>; }
```

### Conventions
- Design mm. Closed subpaths are areas under the **even-odd** rule (holes are subpaths inside
  other subpaths); open subpaths are lines.
- Input clean-up: nodes with non-finite or out-of-range coordinates (beyond ±10⁷ mm) are
  dropped, invalid handles and handles on their node are removed, repeated nodes merged.
  Curves are flattened for the operations at `FLATTEN_TOLERANCE` = 0.05 mm (Wang's bound per
  cubic, at most 4096 pieces). A call whose input flattens to more than `MAX_POINTS` (2 M)
  points fails with `Error::Invalid`; so do invalid parameters. Empty input gives an empty
  result. Nothing panics (property test over hostile random paths).
- **Area results** (boolean, offset, divide, knife pieces, flattened break-apart islands,
  `outline_of`) are clean enough to digitize straight away (D-47): corner nodes only; nodes
  closer than `NODE_GAP` (0.01 mm) merged; nodes within 0.001 mm of the line through their
  neighbours removed; **islands and holes smaller than `MIN_ISLAND_AREA` (0.3 mm²) or thinner
  than `SLIVER_WIDTH` (mean width 2·area/perimeter < 0.1 mm) are dropped** (tiny holes are
  filled); outer rings clockwise on screen (positive signed area, like `Path::rect`), holes
  counter-clockwise, each island's outer ring followed by its holes.
- Booleans, offsets and strokes use the integer overlay engine of `i_overlay` through
  `kasnak-geom` (`boolean`, and the new `kasnak_geom::stroke`: polygon offsets and stroke
  outlines whose round joins / caps follow the 0.05 mm chord tolerance whatever the radius).

### Commands

| Call | Behaviour |
|---|---|
| `boolean(op, a, b)` | Areas of `a` and `b` (closed subpaths, even-odd) combined: union (weld), `a` minus `b`, intersection, xor. Open subpaths have no area and are ignored (offset or outline them first). |
| `offset(path, d, join)` | Areas grow (`d > 0`) or shrink (`d < 0`) by `d` mm with round / miter (corners sharper than ~17° clipped) / bevel joins; a shrink may split or remove areas. Open subpaths become stroke outlines `2·|d|` wide with caps matching the join (round, square, butt), merged with the areas. Before offsetting, rings and lines are simplified within 0.02 mm (Douglas–Peucker): the overlay cost of an offset grows quickly with many short edges, and 0.02 mm stays well inside the flattening tolerance. `d = 0` returns the cleaned areas. Errors: non-finite `d`, `|d|` > 1000 mm. |
| `simplify(path, tol)` | Fewer nodes within `tol` mm (IN-15), see below. Returns curves. |
| `break_apart(path)` | One path per outer outline with its own holes (even-odd nesting), in reading order (top, then left), then every open subpath as its own path (input order). When no two closed subpaths cross or touch (checked with a segment grid index), the **original nodes are kept** (curves included) and only re-oriented; otherwise islands come from the even-odd overlay of the flattened rings. Used for "remove holes" (keep `subpaths[0]`) and "fill hole" (a hole as a new object). |
| `divide(paths, overlap)` | `paths` in sewing order, **last on top**. `result[i]` = the part of `paths[i]` not covered by later paths, extended `overlap` mm under them: the union of the later paths is shrunk by `overlap` (miter) before it is cut away, so thin top parts narrower than `2·overlap` do not cut. Same length and order as the input; a path nothing covers keeps its original nodes (closed subpaths); a fully covered one is empty. Pieces may have several islands (break them apart in the UI if wanted). Open subpaths are ignored. Errors: `overlap` negative, non-finite or > 1000 mm. |
| `knife(path, line, overlap)` | Areas are split where the polyline `line` crosses them completely: the area minus a cutting band (half-width ε = max(10⁻⁴ mm, 10⁻⁶ × size), square ends) gives the parts; each part is grown back by exactly ε (miter: the cut edges return onto the knife line, slits of dead-end cuts close) plus `overlap / 2`, clipped to the original area. So with `overlap` = 0 the pieces adjoin exactly, otherwise they overlap by `overlap`. Open subpaths are split at every crossing (a crossing at a node splits once). One path per piece (island with holes, or line piece), areas first, reading order. A line that separates nothing returns the cleaned input unchanged (curves kept) as the only element. Errors: fewer than two distinct valid line points; bad `overlap`. |
| `Engine::outline_of(ids)` | The area covered by objects (visible or not), transforms applied, as one union: closed paths by their outline (any stitch type, so a closed run outline is its inside); columns by the area between the rails (rail B reversed first if drawn the other way; closed rails as an even-odd ring); satin lines (open paths, closed paths with `centre_line`) by a band of the satin width × the transform's scale, round ends; open run lines and other open paths, manual points and imported stitches by a 0.5 mm band (stem stitches: their band width if wider); text by its glyph areas (`kasnak_text::expand_text`). Unknown ids are an error; no ids give an empty path. |

### Simplify (IN-15)
1. Each subpath is flattened (polylines exactly; curves at `clamp(0.2 × tol, 0.001, 0.05)`
   mm) and densified so no segment is longer than `clamp(tol, 0.02, 1)` mm (original points
   are kept).
2. **Corners**: a point is a corner candidate when the chords to the points `support =
   max(3 × tol, 2 × spacing)` before and after it turn by more than 35°; in each run of
   candidates the sharpest point is the corner (plus any other point turning ≥ 60° at least
   `support` away). Noise and pixel steps smaller than the support are not corners; real
   corners stay sharp. Open subpaths keep their end points.
3. Each stretch between corners (a closed subpath without corners is one loop) becomes
   whichever needs fewer segments: a Douglas–Peucker polyline, or a chain of cubic Béziers
   fitted by least squares (Schneider's algorithm, Graphics Gems 1990, written from the
   paper: chord-length parameters, handle lengths along fixed end tangents, up to 16
   Newton–Raphson re-parameterisations, split at the worst point; new code in
   `kasnak_geom::fit`). The tangent shared at a split is the chord between the points
   2 × tol before and after it, so pixel steps do not tilt it. Nodes inside a chain are
   `Smooth` (collinear handles), corners are `Corner`; nearly straight cubics lose their
   handles.
4. The fit error is `0.95 × tol − flattening tolerance` (errors are measured at the samples;
   the margin covers the curve between them), so the result stays within `tol` of the input
   (checked by Hausdorff tests). A subpath that would not get fewer nodes is returned
   unchanged (e.g. an already clean ellipse); degenerate subpaths (no area / no length) are
   removed. `tol` is clamped to 0.001–50 mm; NaN or negative is an error. The fit gives up
   (and the polyline is used) when it would need more pieces than the polyline or its work
   exceeds ~400 × the samples (pathological noise), so the cost stays near-linear.
5. Results: a traced 500-node blob (0.02 mm noise) becomes **13 nodes** (mostly smooth) at
   `tol` = 0.1 mm; a raw 0.1 mm pixel staircase of a notched disc (793 nodes) becomes
   **19 nodes** at 0.15 mm with the 4 notch corners sharp; a rectangle with collinear points
   becomes its 4 corners; a "D" keeps its two corners.

### Timings
`cargo test -p kasnak-engine --release --lib shaping_timings -- --ignored --nocapture`
(2,000-node star polygons, 2,000-node traced outline, average of 5 runs; must stay < 50 ms so
the UI can preview while dragging):

Measured 2026-10-18 on the shared 6-core development machine while other builds were running
(so real numbers are lower). *Typical*: two overlapping traced-looking outlines of 2,000
corner nodes each (0.03 mm jitter). *Stress*: two random 2,000-spike stars (spikes 20 mm long
and 0.1 mm wide) crossing each other tens of thousands of times.

| Call | typical (ms) | stress (ms) |
|---|---|---|
| boolean union / subtract / intersect / xor | 3.6 / 3.6 / 3.4 / 4.0 | 35 / 35 / 35 / 40 |
| offset +2 mm round / −2 mm miter | 13.3 / 12.2 | 57 / 101 |
| simplify 0.1 mm | 2.7 | 31 |
| break apart (both outlines in one path) | 3.0 | 38 |
| divide, overlap 0.5 mm | 7.4 | 68 |
| knife, overlap 0.5 mm | 12.6 | 74 |
| `outline_of` 20 overlapping ellipses | 0.4 | – |

Every call on typical shapes is far below the 50 ms live-preview budget (D-47); only the
pathological stress shapes exceed it.

## 6. Statistics and time estimate

`stats()` counts commands of the planned pattern; `object_count` counts all objects of the
design (visible or not). `thread_count` is the number of **color blocks** in sewing order
(`StitchPattern::threads.len()`, = `color_changes + 1`; red, blue, red = 3) and `distinct_threads`
the number of **different threads** (spools) needed (red, blue, red = 2). `estimated_seconds` uses [`TimeModel`]:

| | home (1 needle) | multi-needle (`needles > 1`) |
|---|---|---|
| stitches | 650 stitches/min | 900 stitches/min |
| jump | 0.2 s + distance at 80 mm/s | same |
| trim | 6 s | 2 s |
| color change | 45 s (stop and rethread by hand) | 5 s (needle change) |
| stop | 30 s (operator action) | 30 s |

These are typical sustained speeds (machines rarely run at their nominal maximum, and slow
down for long stitches and after moves); tune them with real sew-outs in Phase 9.

`thread_usage` (CO-13; `#[serde(default)]`, so older JSON still loads) lists one
`ThreadUsage { thread, stitches, top_m, bobbin_m }` per **palette slot**, in order of first use
in the sewing order (§6b). The stitches add up to `stitch_count`. The other fields are unchanged
(regression-tested). `Engine::thread_usage()` / `thread_usage_for(colorway, model)` return the
list alone.

## 6b. Thread usage model (CO-13)

`kasnak_engine::UsageModel` (module `usage.rs`). The planned stream is split into colour blocks;
each block is measured on its needle drops and given to its palette slot.

**Colour block → palette slot.** `kasnak_plan::color_blocks(design, objects)` returns the objects
of every block with the planner's own grouping rule (consecutive objects with equal threads
share a block), so the mapping is exact. A block normally holds one slot; when two slots hold
identical threads they share a block and the block is split between them by the stitches of
each slot's objects (exact integer split of the stitch count). Cached per revision.

**Per block.** Needle drops connected by sewn stitches (no jump / trim between them) form a
*run*. In a run, for every stitch (*span*, length `L`) and every needle hole:

| | top thread | bobbin thread |
|---|---|---|
| span | `L` (front) | `L − pull(start hole) − pull(end hole)` |
| hole | `take_up` + `pull` along the back of each adjacent span | – |
| untrimmed jump (thread carried across) | + jump length | + jump length |
| thread start (first stitch of a block, and after every trim) | + `start_top` | + `start_bobbin` |

`pull` is the loop of top thread that embroidery tension draws to the back:

- **satin-like hole** — the thread turns back by more than 120° (`cos < reversal_cos`): satin
  columns, zig-zag underlay, E-stitches. *One-third rule*: with correct embroidery tension the
  back of a satin column shows bobbin thread in the middle third and top thread in the outer
  thirds, so `pull = satin_pull × L = L / 3` (`L` = the shorter adjacent stitch). A satin
  stitch takes `5/3 L` of top and `1/3 L` of bobbin thread (top : bobbin = 5 : 1);
- **step hole** — fill rows and running stitches (the thread goes on in about the same
  direction): a short fixed loop, `step_pull` (at most a third of the shorter adjacent stitch).
  The bobbin share therefore grows with the stitch length (4 mm fill ≈ 0.85 of `L`, 2 mm run
  ≈ 0.7).

Thread is conserved: inside a run, top + bobbin = `2 Σ L + holes × take_up`, however the pull is
distributed. No stitch-type table is needed, so imported stitches, underlay, locks and travel
runs are measured the same way as generated objects.

**Constants (starting values for Phase 9):**

| Constant | Value | Reason |
|---|---|---|
| `take_up_mm` | 0.4 mm per penetration | the top thread passes the fabric twice (≈ 2 × 0.2 mm for garment fabrics) and wraps the bobbin thread |
| `step_pull_mm` | 0.3 mm | calibrated so 4 mm step stitches use 5.0 m top / 3.4 m bobbin per 1,000 stitches (Madeira's figures below) |
| `satin_pull` | 1/3 | the one-third rule |
| `reversal_cos` | −0.5 | a turn of more than 120° is a satin-like reversal |
| `start_top_mm` | 30 mm | needle-thread tail left on the back or cut off at every thread start (trimmer tails ≈ 2–4 cm) |
| `start_bobbin_mm` | 5 mm | bobbin tail cut by the under-trimmer |

**Public rules of thumb** (40 wt thread, per 1,000 stitches):

- Madeira (FAQ and digitizing density guide): top ≈ **5 m**, bobbin ≈ **3 m** (FAQ: 3–3.5 m) at
  standard stitch lengths; ≈ 200,000 stitches per 1,000 m of thread at about 4 mm stitch length.
  Also the source of the one-third rule (a third of the bobbin visible on the back).
- Sign Warehouse planning guide: top ≈ **5.5 m** (5–6 m depending on density and underlay),
  bobbin ≈ **2–2.5 m**.
- GiS BasePac 10 documentation ("Thread usage calculation"): the same structure — net stitch
  length weighted by the direction to the neighbouring stitches (satin vs step), material
  thickness added twice per stitch to the top thread, losses at start / end and per trim — as
  user-tunable settings; used only as a cross-check of the model's structure.

**Comparison** (`cargo test -p kasnak-engine --test thread_usage -- --nocapture`, measured 2026-10-19; per 1,000 stitches):

| Design | Stitches | Mean stitch (mm) | Top (m) | Bobbin (m) | Public figure |
|---|---|---|---|---|---|
| Tatami rows, 4 mm stitches (reference) | 2,006 | 3.94 | **4.96** | **3.34** | Madeira at ≈ 4 mm: 5 / 3–3.5 |
| Satin column 4 mm wide | 207 | 3.91 | 7.02 | 1.33 | one-third rule: bobbin ≈ 1/5 of top |
| Logo: tatami + satin border + satin text + bean line | 7,293 | 4.51 | 5.84 | 3.61 | 5–5.5 / 2–3.5 |
| `tests/e2e/logo.svg` (auto fills + run) | 2,018 | 3.42 | 4.59 | 2.70 | 5–5.5 / 2–3.5 |
| `tests/qa/designs/badge_fill_border.kas` | 5,868 | 3.26 | 4.56 | 2.37 | 5–5.5 / 2–3.5 |
| `tests/qa/designs/fill_circle150.kas` | 28,343 | 3.39 | 4.40 | 2.78 | 5–5.5 / 2–3.5 |
| `tests/qa/designs/auto_satin_letters_AE.kas` (small satin letters) | 742 | 2.21 | 3.51 | 1.40 | – |
| `tests/qa/designs/column_arch.kas` (satin column) | 393 | 3.95 | 6.88 | 1.49 | – |

The four typical production designs average **4.85 m top and 2.86 m bobbin per 1,000
stitches**: −3 % / −8 % against Madeira's 5 m and the 5.25 m midpoint of all published top
figures, and inside the published 2–3.5 m bobbin range (+4 % against its 2.75 m midpoint).
At Madeira's reference stitch length the model gives 4.96 / 3.34 m (Madeira: 5 / 3–3.5 m).
Designs with shorter stitches (underlay, small objects) use less thread per stitch, satin-heavy
ones more top and less bobbin thread — both follow from the geometry, which a flat
per-stitch rule of thumb cannot show.

The band the test enforces (D-47: within ~10 % of the published figures): the 4 mm step-stitch
reference within 10 % of 5 m top and in 2.7–3.85 m bobbin; the **mean** of the four typical
designs within 4.5–6.05 m top (5–5.5 m ± 10 %) and 1.8–3.85 m bobbin (2–3.5 m ± 10 %), each
of them within ± 15 %; a satin column's bobbin : top ratio 0.2 ± 0.03 (one-third rule).
Satin-heavy work legitimately uses more top and less bobbin thread per stitch than the
averages; long fill stitches use more of both.

Known limits: one fabric thickness and one tension for all designs (Phase 9 may make the
constants per fabric profile); thread weight is assumed 40 wt; specialty threads (metallic,
12 wt) are not modelled; untrimmed jumps count as fully consumed thread (they are cut by hand).

## 7. Validation

`validate()` returns findings sorted by severity (errors, warnings, infos). Codes are stable;
messages are English.

| Code | Severity | Rule |
|---|---|---|
| `object_failed` | Error | A visible object failed to generate (it is left out). Object + outline centre. |
| `hoop_too_small` | Error | The design cannot be placed in the sewing field of the selected hoop (user hoop included, §4) — or, with no hoop selected (or an unknown hoop id), the machine's **default hoop** (`hoops[0]`, the one the UI shows; the message says no hoop was chosen). Rectangles compare the bounding box of the planned needle positions (stitches and jumps); **ovals are exact**: the convex hull of the needle positions is scaled so the ellipse becomes a unit circle and its smallest enclosing circle (Welzl's algorithm) must have a radius ≤ 1 (a 69 mm square fits a 100 mm round hoop, an 80 mm square does not although its bounding box would). The message says if a 90° rotation fits and names the smallest hoop (by sewing area) that is large enough, among the machine's hoops and the design's user hoop. |
| `outside_hoop` | Warning | Fits the same hoop but extends beyond its sewing field around the origin (hoop centre): outside the rectangle, or for ovals any hull point outside the ellipse. |
| `unknown_machine` / `unknown_fabric` / `unknown_hoop` | Warning | Settings refer to ids that do not exist (neither built in nor the design's user machine / hoop / fabric), or the user hoop has no usable size; defaults are used. |
| `invalid_machine` | Warning | The selected user machine (`settings.custom_machine`, OU-03) has unusable values; the message lists the fields replaced by safe values (§4). |
| `satin_too_wide` | Warning | Satin wider than its `split_width`: columns by rail distance (65 samples; closed rails by the largest inscribed circle of the ring), centre-line satins (open paths, closed paths with `centre_line`) by `width` × transform scale, other closed paths by the largest inscribed circle (grid search). |
| `density_too_high` | Warning | Thread coverage above `DENSITY_LIMIT` = 20 mm of thread per mm² (about four layers at the D-33 spacing; professional designs measure 14–17 where layers overlap), averaged over 2 × 2 mm windows of a dense 1 mm grid (coarser for very large designs, ≤ 4M cells) built from every object's stitch segments. One layer at 0.2 mm spacing ≈ 5 + underlay. Dense windows are clustered (8-connected): with several clusters one summary warning (no object; count and worst value) comes first, then the worst 3 areas, each at its densest window naming the topmost contributing object. |
| `stitch_too_short` | Warning | Stitch segments of an object shorter than `machine.min_stitch` (≥ 0.01 mm). One per object with count, shortest length and position. |
| `stitch_too_long` | Warning | Stitch segments longer than `machine.max_stitch` + 0.1 mm. One per object. |
| `stitch_too_short` / `stitch_too_long` (no object) | Warning | The same rules on the **planned stream** for stitches added by planning (lock stitches, travel runs, direct connections) and not already reported for an object, so a design and its exported file report the same. |
| `tiny_object` | Warning | Stitches fit inside 1 × 1 mm (`TINY_OBJECT_MM`); not for imported stitches. |
| `empty_object` | Warning | Generation succeeded but produced no stitches. |
| `thread_out_of_range` | Warning | `Object::thread` ≥ palette length (sewn in black). Checked for all objects. |
| `backdrop_missing` | Warning | The design's backdrop refers to an asset the engine does not have (e.g. a file saved without it). |
| `too_many_color_changes` | Warning | Auto-sequence would give fewer color changes (message gives both counts). |
| `too_many_trims` | Info | Auto-sequence would save at least 3 trims and ≥ 20 % of them. |

## 8. Import / export

- `save_kas` writes through `kasnak_file::save_kas_with`: design, used assets, unknown data of
  the opened file, the design summary (`KasMetadata` from the planned pattern) and — when rendering
  works — `preview.png` and the 512 × 512 OS thumbnail `thumbnail.jpg`
  (`kasnak_render::render_thumbnail_jpeg`, PLAN D-35).
- `load_kas` / `save_kas` use `kasnak_file::load_kas_file` / `save_kas_with_extras`: data this
  version does not understand (unknown `design.json` and manifest members, extra zip entries) is
  kept on the engine and written back on save; it is reset by `new_design` and by opening
  another document.
- `import_file(name, bytes)` = `import_file_with(name, bytes, &MachineImportOptions::default())`:
  `.kas` opens the file (replaces the document, clears history); `.svg` imports with default
  options; `.pdf` / `.ai` (or any `%PDF` data) and `.dxf` go to `import_vector` (IO-02, IO-03); anything
  `kasnak_formats::detect` recognises is imported as a machine file, read with the import
  options (IO-07, §8c). One undo step per import. `.emb` files are refused with
  `Error::Unsupported(EMB_UNSUPPORTED)` (PLAN D-34: vendor-encrypted; export VP3, DST or PES
  instead). Other files: `Error::Unsupported` with `kasnak_formats::unsupported_format`'s
  explanation for embroidery formats Kasnak recognises but cannot open (HUS, PCS, …), else
  "unknown file type".
- `import_machine_file` (= `import_machine_file_with` default options): reads the file and converts it with `pattern_to_objects`: one
  `Shape::Stitches` / `StitchKind::Imported` object per color block (blocks are also split at
  `Stop`s) named `"<file stem> #n"`, with **lock stitches disabled** (the file has its own).
  Missing threads (formats without colors) are filled from the default palette. Opening a file
  into an **empty** design (no objects) replaces the starter palette with the file's threads and
  sets the design title from the file's label (or its file name). Threads are
  merged into the palette (identical threads only: color, name, brand and code), but consecutive objects never share a palette entry: the
  later one gets a renamed copy (`"Black (block 4)"`), so every color change and stop of the
  file survives as a color change (a pause on single-needle machines).
- `export(format)` = `export_with(format, &ExportOptions::default())` (main colorway) writes the
  planned pattern with `kasnak_formats::write_with_needles` and the design's machine profile
  (user machine included), passing the design name (formats with a label field), on native
  targets only the current UTC time (formats with a timestamp; wasm32 has no clock, so `None`),
  and the needle of every colour block (CO-14, §8c). With no needles assigned the bytes are
  those of `write_with_options` as before (regression-tested on six existing designs and every
  writable format). `ExportOptions { colorway }` (JSON `{ "colorway": n | null }`) writes a
  colorway (§8c).
- `render_png(options)` renders the planned pattern with `kasnak-render`, in the threads of
  `options.colorway` (`RenderOptions.colorway`, missing / null = main palette).
- Binary buffers for the front ends: `pattern_buffer()`, `object_buffer(id)`,
  `encode_commands` (12 bytes per command, see contracts).

## 8c. Wave K3: colorways, needles, reports, vector files, import options, batch conversion, user charts

```rust
// colorways (D-49) and needles (CO-14)
pub struct ExportOptions { pub colorway: Option<usize> }            // serde default
impl Engine {
    pub fn colorway_pattern(&mut self, colorway: Option<usize>) -> Result<Arc<StitchPattern>>;
    pub fn export_with(&mut self, format: Format, options: &ExportOptions) -> Result<Vec<u8>>;
    pub fn block_palette_slots(&mut self) -> Result<Vec<Option<usize>>>;   // main pattern
    pub fn block_palette_slots_for(&mut self, colorway: Option<usize>) -> Result<Vec<Option<usize>>>;
    pub fn block_needles(&mut self, colorway: Option<usize>) -> Result<Vec<u8>>;
    pub fn thread_usage(&mut self) -> Result<Vec<ThreadUsage>>;           // §6b
    pub fn thread_usage_for(&mut self, colorway: Option<usize>, model: &UsageModel) -> Result<Vec<ThreadUsage>>;
}
// user machines (OU-03), hoops
pub fn sanitize_machine(m: &MachineProfile) -> (MachineProfile, Vec<&'static str>);
impl Engine { pub fn hoop(&self) -> Option<Hoop>; }
// user thread charts (CO-05, D-51)
pub fn find_chart(id: &str, user: &[ThreadChart]) -> Option<ThreadChart>;  // built-ins first
impl Engine {
    pub fn set_user_charts(&mut self, charts: Vec<ThreadChart>);
    pub fn user_charts(&self) -> &[ThreadChart];
    pub fn thread_chart(&self, id: &str) -> Option<ThreadChart>;
    pub fn all_thread_charts(&self) -> Vec<ThreadChart>;                 // built-ins + user charts
    pub fn preview_colors_with_user_charts(&self, image: &[u8], options: &AutoDigitizeOptions) -> Result<ColorPreview>;
}
// forwarding (IO-07, OU-04…OU-07, OU-11, AP-05, IO-02, LB-03)
pub use kasnak_formats::{MachineImportOptions, ImportReport};
pub use kasnak_threads::{ImportedChart, ConversionRow, ThreadChart};
pub use kasnak_svg::{VectorExportOptions, VectorFormat, VectorContent};
pub use kasnak_report::{ReportRequest, ReportKind, PageSize, Units, Language, Sections};
impl Engine {
    pub fn import_file_with(&mut self, name: &str, bytes: &[u8], options: &MachineImportOptions) -> Result<Vec<ObjectId>>;
    pub fn import_machine_file_with(&mut self, name: &str, bytes: &[u8], options: &MachineImportOptions) -> Result<Vec<ObjectId>>;
    pub fn last_import_report(&self) -> Option<ImportReport>;
    pub fn parse_thread_chart(file_name: &str, bytes: &[u8]) -> Result<ImportedChart>;   // associated fn
    pub fn conversion_table(&self, from_id: &str, to_id: &str) -> Result<Vec<ConversionRow>>;
    pub fn import_vector(&mut self, name: &str, bytes: &[u8], options: &SvgImportOptions) -> Result<Vec<ObjectId>>;
    pub fn export_vector(&mut self, options: &VectorExportOptions) -> Result<Vec<u8>>;
    pub fn report(&mut self, request: &ReportRequest, logo: Option<&[u8]>, mockup: Option<&[u8]>) -> Result<Vec<u8>>;
}
pub fn convert_file(name: &str, bytes: &[u8], format: Format, machine: &MachineProfile, import: &MachineImportOptions) -> Result<Vec<u8>>;
pub fn convert_file_with(name, bytes, format, machine, import, user_charts: &[ThreadChart]) -> Result<Vec<u8>>;
```

**Colorways (D-49).** Objects keep palette indices, so a colorway changes threads, never
stitches. `colorway_pattern(n)` is the main pattern with each colour block's thread replaced by
`design.colorway_palette(n)[slot]` (slot of the block from `kasnak_plan::color_blocks`, §6b):
the same commands and colour changes, nothing regenerated or re-planned. Exception: when one
block of the main pattern holds two palette slots with identical threads that the colorway sews
in *different* threads, the colorway is re-planned from the cached object stitches (still no
regeneration) so it gets the colour change it needs. A colorway equal to the palette returns the
main pattern itself. Results are cached per revision; a command that changes only the colorways
keeps the main pattern and block cache (§2), so editing colorways never re-plans. Every call
that takes a colorway (render, export, reports, vector export, block slots, needles, usage)
rejects an index the design does not have with `Error::Invalid` (the same rule as
`kasnak-svg` and `kasnak-report`). Thread usage is per palette slot and the same in every
colorway (except the rare re-planned case, where the extra colour change and its trim are
counted).

**Needles (CO-14).** `block_needles(colorway)` maps `settings.needles[slot]` (1-based, 0 =
unassigned) to every colour block of the pattern; `export_with` passes it to
`kasnak_formats::write_with_needles` (formats that cannot store needles ignore it).

**User machines (OU-03).** See §4: `settings.custom_machine` is used when `settings.machine`
equals its id, for generation (cache key), planning, the time model, validation and its
hoops, export and reports.

**User thread charts (CO-05, D-51).** `set_user_charts` keeps the user's charts for the
session: not part of the design, not undoable, not saved, kept by `new_design` and when other
documents are opened. Every lookup by id goes through `find_chart`: the built-in chart with
that id wins, then the first user chart with it. Users of it:
- machine import `thread_chart` (`import_machine_file_with`, `convert_file_with`): the resolved
  chart is passed to `kasnak_formats::read_any_with_options`; an unknown id keeps the file's
  colours and adds a warning to `last_import_report()`;
- auto-digitize, `digitize_backdrop_region` and `preview_colors_with_user_charts`: built-in
  ids go to `kasnak-image` unchanged; for a user chart the image is digitized with its own
  colours and every thread is then replaced by its nearest chart thread (CIEDE2000), threads
  that land on the same chart thread merged (objects renumbered). The preview keeps the
  reduced image colours in its PNG; palette and names come from the chart. (`kasnak-image`
  merges clusters that map to the same thread *before* segmentation for built-in charts, so
  two touching regions of one user-chart thread stay two objects — see Known gaps.)
- `all_thread_charts()` lists built-ins then user charts (clashing or repeated ids left out);
  `Engine::thread_charts()` (built-ins only) is unchanged.

**Import options (IO-07).** `import_machine_file_with` reads with
`kasnak_formats::read_any_with_options` (lenient reading, chart mapping, merging same-colour
blocks, dropping short stitches — `docs/formats/`), then adds the objects exactly like
`import_machine_file` (one undo step). Default options read exactly as before.
`last_import_report()` (a copy of `kasnak_formats::ImportReport`; JSON `ImportReport` of
engine-api) tells what the options changed (removed stitches, merged blocks, mapped threads,
largest ΔE, warnings of a lenient read or an unknown chart id). It is `None` until a machine
file is imported and is cleared by every other open or import (`.kas`, SVG, PDF, DXF), by a
failed import and by `new_design`.

**Chart files and conversion tables (CO-05, CO-06).** `Engine::parse_thread_chart(name,
bytes)` forwards to `kasnak_threads::parse_chart_file` (`.kasthreads` / `.json`, CSV;
`ImportedChart { chart, brand, skipped }`); the UI keeps the charts and hands them to
`set_user_charts`. `conversion_table(from_id, to_id)` resolves both ids with the chart lookup
above (built-ins first, then user charts; an unknown id is `Error::Invalid` naming the known
ids) and returns `kasnak_threads::conversion_table` (`ConversionRow { from_index, from,
to_index, to, delta_e }`, nearest thread by CIEDE2000).

**Vector export (OU-11, AP-05).** `export_vector(options)` forwards to
`kasnak_svg::export_vector` with the design, the colorway pattern (content `stitches` only)
and, for every visible text object, its glyph outline (`outline_of(&[id])` flattened at
0.02 mm; text whose outline fails is left out). SVG true size in mm or DXF R12; appliqué
pieces without appliqué objects are `Error::Invalid`.

**Vector import (IO-02, IO-03).** `import_vector(name, bytes, options)` routes by name: `.svg`
→ `import_svg`; `.dxf` → `kasnak_svg::import_dxf`; everything else (and any data starting
with `%PDF`) → `kasnak_svg::import_pdf` (PDF and PDF-based Illustrator files). Objects are
added like an SVG import, one undo step ("Import SVG" / "Import DXF" / "Import PDF" /
"Import AI"). `import_file` sends `.pdf`, `.ai`, `.dxf` and `%PDF` data here with default
options.

**Reports (D-50; OU-04 worksheet, OU-05 approval sheet, OU-07 placement print).**
`report(request, logo, mockup)` builds `kasnak_report::ReportStats::from_pattern` from the
colorway pattern and overrides it with the engine's numbers: `estimated_seconds` (§6 time
model on the colorway pattern), `thread_usage` (§6b, per palette slot), `block_slots`
(exact, from the planner's blocks), `palette` (= `colorway_palette`), and the resolved
`machine`, `hoop` (`Engine::hoop()`: the chosen hoop, else the machine's default hoop) and
`fabric`; then `kasnak_report::report`. `logo` and `mockup` are PNG / JPEG bytes (never JSON).

**Batch conversion (LB-03).** `convert_file` / `convert_file_with` are pure (no engine
state): `.kas` designs are generated and planned **for the given machine** (its id and a
sanitized copy as `custom_machine`) and written like `export` (main colorway); machine files
are read with the import options (`thread_chart` from the built-in charts, then
`user_charts`) and written for the machine with their stitches unchanged (the writer applies
the machine's trim and jump limits); the file carries the design name, else the file's label,
else the file name. `.emb` → `EMB_UNSUPPORTED`; unknown files → `Error::Unsupported` (with the
formats crate's explanation where it has one); a file without stitches → `Error::Invalid`.
Formats that cannot be written (`!Format::can_write()`) give the writer's error.

## 8b. Assets and tracing backdrop (PLAN D-36)

- `put_asset(bytes, file_name) -> name`: accepts PNG, JPEG, WebP, BMP and GIF up to
  `MAX_ASSET_BYTES` (25 MB). The image header is checked (format and size after EXIF
  orientation, without decoding the pixels). The name is content-addressed:
  `backdrop-<16 hex digits of FNV-1a 64>.<ext>`, so the same bytes always get the same name.
  Storing is not an undo step; the store sits outside the document history, so assets survive
  undo / redo. `asset(name)` returns the bytes and `asset_names()` lists the store.
- The backdrop itself (`Design::backdrop`: asset, centre, size, rotation, opacity, visible,
  locked) is part of the design and changes through `Command::SetBackdrop` (undoable).
- `.kas`: on load, `assets/<name>` entries go to the store; other unknown entries stay in
  `KasExtras`. On save, only assets the design uses are written to `assets/`. Assets that
  neither the design nor any undo / redo step uses are dropped from the store. `new_design` and
  opening another document clear the store.
- `digitize_backdrop_region(point, options, tolerance)` maps the design point to backdrop pixels
  (inverse of: pixels → centred → scaled to `width × height` → rotated clockwise by
  `rotation_deg` → moved to `center`) and rejects points off the image. It calls
  `kasnak_image::digitize_region` with the seed pixel and `mm_per_px` = the mean displayed scale
  (√(width·height / (w_px·h_px))); the returned objects (image pixels × mm_per_px, top-left
  origin) get the transform `scale(1 / mm_per_px)` then the backdrop placement, so they land
  exactly on the drawn region (also for rotated or stretched backdrops). The region's thread is
  merged into the palette; everything is one undo step labelled "Digitize region".
- `read_emb(bytes)` (associated function) returns an EMB file's properties and preview JPEG
  through `kasnak_file::read_emb`. EMB design data cannot be opened (D-34).

## 9. Performance

- `cargo bench -p kasnak-engine --bench regenerate`: first generation, full regeneration (fabric
  change forces every object), re-planning with cached objects and validation of a ~100k-stitch
  design (36 tatami fills with satin borders, 5 colors).
- `cargo test -p kasnak-engine --release --test perf -- --ignored --nocapture` asserts full
  regeneration < 500 ms (PLAN §13.2) and a colorway switch < 20 ms on a 50k-stitch design
  (D-49, D-47). Measured 2026-10-19 (shared 6-core machine, other builds running), 49,256
  stitches: edit the colorways + show colorway 0 **0.33 ms**; switch to another colorway at
  the same revision (first use, threads swapped on a copy of the commands) **0.21 ms**; cached
  switch < 1 µs; thread usage of the cached pattern 1.2 ms; DST export of a colorway 5.7 ms.
  Full regeneration of the 100k benchmark design (now 197k stitches with defaults v2): 48 ms.

## 10. Tests

- Unit tests (`src/tests.rs`): commands, undo/redo/labels, batch atomicity, reorder validation,
  object and pattern cache invalidation, error policy (injected failure and panic), preview,
  auto-sequence, outlines, hit-testing, marquee, validation rules, stats, `.kas` round trip,
  `pattern_to_objects`, buffer encoding.
- Shaping, user hoops and fabrics (`src/tests_shaping.rs`): areas, node counts, orientation
  and clean-up of every command; curves kept where promised; slivers / tiny islands / pin
  holes removed; knife seams exact and overlaps exact; simplify within tolerance (Hausdorff)
  on traced blobs, pixel staircases, "D" shapes and open waves; `outline_of` for every shape
  kind with transforms; property tests on deterministic random input (hostile paths with NaN,
  huge values, repeated nodes, curves, self-intersections — nothing panics, results stay clean;
  area identities of the booleans, knife and divide on random polygons); custom rectangular and
  oval hoops (exact fit, outside, rotation hint, suggestions), the smallest enclosing circle
  against brute force; custom fabrics and their cache invalidation. Timings:
  `cargo test -p kasnak-engine --release --lib shaping_timings -- --ignored --nocapture`.
- Wave K3 (`src/tests_k3.rs`): thread usage per slot (order of first use, sums, satin vs
  fill ratio, JSON compatibility, identical slots split by stitches); colorways (same commands,
  swapped threads, no regeneration, no re-planning after colorway edits, caching, invalid
  indexes everywhere, VP3 export / PNG render in a colorway, re-planning when a colorway splits
  identical slots); needles per block; user machines (planning without trimmer, multi-needle
  time model, validation against their hoops, cache key on generator values, sanitizing and
  `invalid_machine`); user charts (lookup order, clashes, session lifetime, not saved;
  auto-digitize and colour preview with a user chart); machine import with a user chart and
  default options unchanged; `convert_file` for machine files, `.kas`, user charts and
  refusals; vector export (SVG outlines / stitches in a colorway, DXF appliqué pieces);
  reports (every kind is a PDF, invalid colorway); PDF / AI routing; DXF outlines exported and
  imported back (one undo step); the import report (JSON shape, kept until the next open,
  cleared by failed imports and new designs); chart files and conversion tables (JSON shapes,
  user charts, unknown ids). Usage tests in
  `src/usage.rs` (one-third rule, conservation, step pull, jumps / trims / tails, junk input).
- `tests/thread_usage.rs`: the rules-of-thumb comparison of §6b (prints the table).
- `tests/k3_regression.rs`: six existing `.kas` designs (defaults v1) keep every statistic
  (golden values) and their exports in every writable format (`export`, `export_with` default
  and the pre-K3 writer call give identical files).
- End-to-end (`tests/e2e.rs`, inputs in `tests/e2e/`): design built by commands → stats /
  validate → export every format → re-import → compare stitch counts (±1 % or 5), color changes
  and bounds (±0.5 mm); `.kas` save → load equality; SVG import → export; image auto-digitize →
  export; machine file import → recolor → export in another format.

## 11. Known gaps

- `Stop` commands inside imported machine files cannot be stored in `Shape::Stitches` (stitch /
  jump / trim only); they become a color change to a copy of the same thread, which is a pause
  on single-needle machines but a needle change on multi-needle machines.
- The density check counts thread length only; it does not model underlay vs. top stitches
  separately.
- Thread usage (§6b) uses one fabric thickness and tension for every design; the constants are
  starting values for Phase 9 sew-out measurements.
- User charts in auto-digitizing are matched after digitizing (`kasnak-image` only accepts
  built-in chart ids), so two touching regions that map to the same user-chart thread stay two
  objects of the same thread, and the colour-preview PNG shows the reduced image colours.
- `preview_colors` (associated function) knows only built-in charts; front ends that want user
  charts in the image dialog call `preview_colors_with_user_charts` on the engine instance.
- Previews regenerate changed objects on every call (no incremental generation inside an
  object).
- Shaping: area results are corner-node polygons (the contract); the UI can refit curves with
  `simplify` (e.g. 0.05 mm). Booleans, divide and knife flatten curved inputs even where the
  result follows an input outline unchanged. `divide` returns one (possibly multi-island)
  path per input; the UI breaks it apart if wanted. Arcs are inscribed chords (areas of round
  offsets are up to ⅔ × 0.05 mm × arc length smaller than the exact value).
- Pathological inputs (thousands of long, thin, mutually crossing spikes) take 35–100 ms per
  shaping call in release, above the 50 ms live-preview budget.
