# Design planning (`kasnak-plan`)

Owner: engine team. Code: `crates/kasnak-plan` (planner, locks, routing, auto-sequence) and, for
the wave K2 features that need the whole design, `crates/kasnak-engine/src/overlaps.rs` (overlap
removal, EF-20) and `crates/kasnak-engine/src/density.rs` (density grid, CV-23). Plan
references: `PLAN.md` §6.8–6.10, D-19, D-40, D-45, D-48.

The planner turns the generated stitches of each visible object (in sewing order) into the
final machine stream: it connects objects, adds lock stitches, trims, color changes and stops,
and it proposes an automatic sewing order.

```rust
pub struct PlanContext<'a> { pub machine: &'a MachineProfile, pub fabric: &'a FabricProfile }
pub fn plan(design: &Design, objects: &[&ObjectStitches], ctx: &PlanContext) -> Result<StitchPattern>;
pub fn auto_sequence(design: &Design, objects: &[&ObjectStitches]) -> Vec<ObjectId>;
// additions
pub fn plan_with(design, objects, ctx, options: &PlanOptions) -> Result<StitchPattern>;
pub struct PlanOptions { pub route_travel: bool, pub reorder_within_blocks: bool }
pub const DIRECT_STITCH_MAX: f64;   // 1.0 mm
pub const TRAVEL_STITCH_MAX: f64;   // 2.5 mm: default of settings.travel_length
pub fn trim_threshold(design: &Design, machine: &MachineProfile) -> f64;
pub fn travel_threshold(design: &Design) -> f64;
pub fn travel_length(design: &Design, machine: &MachineProfile) -> f64;   // SQ-07
// wave K3: the planner's colour blocks as indices into `objects` (one entry per
// `plan(..).threads[b]`); used by the engine to map blocks to palette slots (thread usage,
// colorways, needles)
pub fn color_blocks(design: &Design, objects: &[&ObjectStitches]) -> Vec<Vec<usize>>;
```

**Old designs plan exactly as before (D-45).** With `connector: Auto`, `start` / `end: Auto`,
`travel_length: 2.5` and the locks stored in pre-D-48 objects (back-and-forth 0.7 mm × 3, no
tie-off fields) the stream is bit-identical to the planner of commit `b03e2df`. Guards:
`tests_k2::defaults_plan_exactly_as_before_k2` (fingerprints of a design exercising every
planner path, five machine / setting variants) and the replay tool in
`crates/kasnak-engine/src/tests_plan.rs` (`capture_plan_baseline` / `replay_plan_capture`,
ignored tests driven by `KASNAK_PLAN_CAPTURE=<dir>`): 279 captured cases (every `.kas` under
`tests/qa`, the SVG / machine / e2e samples, synthetic text / appliqué / cap designs, each with
and without a trimmer and with a 1 mm minimum stitch; 1.45 M stitches) replay identically.

## 1. Input normalisation

Each `ObjectStitches` is normalised into **chunks** (runs of consecutive needle drops) and
**connectors** (the trims / stops between chunks; the jump to the next chunk is implicit):

- non-finite positions, `ColorChange` and `End` are dropped (the planner owns them);
- leading jumps / trims and trailing jumps / trims are dropped (the planner connects objects);
- zero-length stitches (< 0.01 mm) and jumps to the current position are dropped;
- `Stop`s are kept everywhere (leading, internal, trailing).

Objects with no needle drop are skipped (no color block, no locks). Stitches whose object id
is not in the design are still planned with the first palette thread and default locks.

## 2. Connections (same thread, connector `Auto`)

`gap` = distance from the current position to the next object's entry.

| gap | connection |
|---|---|
| ≤ 1.0 mm (`DIRECT_STITCH_MAX`) | direct stitch to the entry (skipped when shorter than `machine.min_stitch`) |
| ≤ `design.settings.travel_threshold` (default 2.0) | travel run: straight line, stitches ≤ travel length (§2a) |
| otherwise | hidden travel run if one exists (§2b); else jump, and if gap ≥ trim threshold: tie-off, **trim** (only if `machine.trimmer`), and a tie-in at the next object |

The trim threshold is `design.settings.trim_threshold` when set, else
`machine.trim_threshold` ([`trim_threshold`]). Without a trimmer, long jumps still get
tie-off/tie-in because the jump thread is cut by hand after sewing.

Inside an object, plain jumps (no trim from the generator) of at least the trim threshold get
the same treatment (locks + trim), except for `StitchKind::Imported` objects, which are sewn
exactly as imported. Inside **text** objects (`Shape::Text`; the engine joins the glyph objects with
plain jumps), a plain jump no longer than `max(1 mm, travel_threshold)` is sewn instead — a direct
stitch, or a travel run — because it lies over the just-sewn satin of the same letter; so letters
get no trims inside, only between letters. Generator trims are kept and get locks around them.

Long jumps are **not** split here; format writers split them by `MachineProfile::max_jump`.

### 2a. Travel length (SQ-07)

Every travel run the planner sews — short straight runs, hidden travel runs, glyph joins inside
text and forced travel (`Connector::Travel`) — uses stitches of at most
`travel_length(design, machine)`: `design.settings.travel_length` (default 2.5 mm, the value
the planner always used; non-finite or ≤ 0 → 2.5) clamped to the machine's stitch range
(`min_stitch` but at least 0.1 mm, up to `max_stitch`; 0.3–7.0 mm for every built-in machine).
A run of length `d` is split into `ceil(d / travel_length)` equal stitches; routed runs keep their
corners (corners closer than `min_stitch` are dropped). The reference suite measures 2.2–2.26 mm
travel stitches (`docs/quality/reference-metrics.md` §6); ours average 2.26 on the goat.

## 2b. Hidden travel runs and reordering within color blocks

`plan` uses `PlanOptions::for_design(design)`; `plan_with` takes explicit options.

- **Hidden travel (`route_travel`, on).** A same-thread connection longer than the travel
  threshold, and a trim (or a plain jump ≥ trim threshold) *inside* a non-imported object, is sewn
  as a travel run when a path exists that stays inside areas that hide it:
  - areas of objects sewn **later** (any thread): their stitches cover the travel;
  - areas already sewn **in the current color block** (same thread), including the current
    object: the travel lies on thread of its own color.

  Coverage comes from the objects' own stitches: each stitch segment of an *area* object (fill,
  satin, contour, applique, text; not runs, manual or imported stitches, nor the light kinds
  stipple / cross / open fill) marks the cells of a 0.5 mm grid with the object's sewing index,
  and the grid keeps the largest index. Then "hidden for the block starting at item *s*" is
  `last_cover[cell] ≥ s`. The path must stay one cell (0.5 mm) inside the region; only the cells
  next to the entry and exit may lie on its edge.
  - A straight hidden path may be up to `MAX_STRAIGHT_MM` (50 mm) long.
  - A path with a detour is found with A* (8-connected, no corner cutting), straightened by
    line of sight, and must be at most `min(MAX_DETOUR (2.5) × straight distance,
    MAX_ROUTE_MM (25 mm))` long.

  Travel stitches are at most the travel length (§2a) and at least `min_stitch`, without lock
  stitches. Without such a path, the old rule applies (jump, plus trim at or above the
  threshold). The grid is built lazily, on the first connection that could be routed.
- **Reordering within color blocks (`reorder_within_blocks`, on except for fabric `cap`).**
  Objects of one color block (consecutive objects with the same thread) are reordered:
  - nearest neighbour + 2-opt from the previous block's exit, as in auto-sequence;
  - objects whose stitches overlap (0.5 mm grid, with a bounding-box prefilter) keep their
    relative order, so the look does not change;
  - **an object with an explicit connector (§2c) keeps its successor**: such chains move as one
    unit (entry of the first, exit of the last, never flipped), and when the block's last object
    has an explicit connector its unit stays last in the block (its successor is the next
    block's first object). Without explicit connectors every unit is one object and the order
    is exactly the D-40 one;
  - the new order is kept only if it shortens the block's travel.

  Caps keep the user's order, because their centre-out sewing order is deliberate.

Measured (release, `crates/kasnak-engine/tests/plan_bench.rs`):

| design | before (trims / jumps / time) | after | plan time |
|---|---|---|---|
| anime illustration, 189 objects, 12 blocks | 207 / 228 / 52.6 min | 111 / 132 / 42.1 min | 9 ms |
| goat logo (auto-digitized, 30 objects, 3 blocks) | 49 / 50 / 30.3 min | 20 / 21 / 27.2 min | 8 ms |
| 173k-stitch benchmark (72 objects, no routable hops) | 72 / 72 | 72 / 72 | 37 ms |

## 2c. Per-object connectors (SQ-06)

`Object::connector` says how the machine gets from the object to the **next planned object**
(objects without stitches are skipped; the last object's connector is ignored):

| connector | same thread | thread change |
|---|---|---|
| `Auto` | §2 / §2b (distance, hidden travel, trim threshold) | tie-off, trim, colour change (§3) |
| `Trim` | always tie-off + trim (trimmer only; without one the locks stay and the thread is cut by hand), jump, tie-in — even for a 0.5 mm gap | as `Auto` |
| `Travel` | never a trim or jump: direct stitch / straight run / **hidden run where one exists** (same rules and limits as §2b), otherwise a **visible straight run** of any length, split by the travel length | as `Auto` (the thread is cut for the colour change) |
| `Stop` | tie-off, trim (trimmer only), **`Stop`** (D-19: a pause, not a colour change), jump, tie-in | as `Auto`: the colour change pauses the machine already, and every writer drops a stop slot that has no stitches |

When the thread is already cut (after an appliqué stop with a trimmer) the next object is just
jumped to, whatever the connector. Auto connectors never add trims compared with the D-40 plan.

## 3. Thread changes, color blocks, start and end

Objects are grouped into color blocks by **thread equality** (`Thread` value, so two palette
entries with identical thread data share a block). On a change:

```
tie-off (previous object) → Trim (trimmer only) → ColorChange → Jump to entry → needle drop → tie-in
```

`ColorChange` is always used for thread changes (contracts, wave 1); `Stop` is only a pause.
`StitchPattern::threads` has one entry per block, so `threads.len() == color_changes + 1`.
The trim before a colour change stays (machine-dependent, D-48).

The pattern starts with a jump from the origin (hoop centre) to the first entry (omitted when
the entry is the origin) and ends with: tie-off → Trim (trimmer only) → `End`.

**Start and end anchors (SQ-11, `DesignSettings::{start, end}`).**

| setting | start | end |
|---|---|---|
| `Auto` | as above | after the final tie-off / trim, `End` at the last stitch |
| `Centre` | as above: the stream's origin **is** the hoop centre, so nothing changes | tie-off → Trim (trimmer only) → **Jump to (0, 0)** → `End` |
| `Point { at }` | **Jump to `at`**, then Jump to the first entry: two moves, the first never merged with the second | tie-off → Trim (trimmer only) → **Jump to `at`** → `End` |

Non-finite points are ignored (as `Auto`). Without a trimmer the final move follows the
tie-off (the jump thread is cut by hand). The moves add no stitches and no trims; the engine's
`DesignStats` width / height count needle drops only, so the anchors do not change the design
size, while validation's hoop check (planned-stream bounds) does see an anchor outside the hoop.

How formats see it (writers in `kasnak-formats`, unchanged): every writer starts at the file
origin = hoop centre and turns the first move into a jump from the centre, so `Auto` and
`Centre` starts are the same file. The **end move** is written by every format as trailing jump
record(s) after the trim (split by `max_jump`; DST also stores the end position in its header),
so the frame returns to the centre / point. The **start point** is visible in the planned stream,
the simulator and the stats, but the writers merge consecutive leading moves into one, so in
files a `Point` start currently reads as a single jump from the centre to the first stitch (see
Known gaps).

## 4. Stops (applique)

A generator `Stop` is kept. Before it: tie-off and a trim (trimmer only, unless the generator
already trimmed); after it: the next needle drop gets a tie-in. This secures the thread while
the operator places or trims applique fabric. `Connector::Stop` produces the same sequence
between two objects.

## 5. Lock stitches

Per object `LockSettings`: `tie_in` (after the start, a trim, a color change or a stop),
`tie_off` (before a trim, a color change, a stop or the end), `style`, `length`, `count`, and
(D-48) an optional separate tie-off shape `tie_off_style` / `tie_off_length` / `tie_off_count`
(`None` = the tie-in's; `LockSettings::tie_off_settings()` resolves them). New objects tie in with
a run-back of 2 × 1.0 mm and tie off with a 0.5 mm back-and-forth × 2 (the reference's knots,
`reference-metrics.md` §5); objects saved before keep back-and-forth 0.7 mm × 3 for both and
lock exactly as before.

Lock stitches are placed **on the object's own stitch path**: from the anchor (entry for a
tie-in, the last needle drop for a tie-off) the planner walks along the path (forward through
the first chunk for a tie-in, backward through the object's already emitted stitches for a
tie-off). Walking the path rather than one segment keeps locks inside the object even when the
first segment is shorter than the lock.

- `back_and_forth`: `count` stitches alternating between the point at `length` and the anchor
  (count 3: A, anchor, A).
- `run_back` (D-48): `count` steps of `length` forward **along the path**, then back over the
  same needle holes to the anchor (count 2: P1, P2, P1, anchor — four stitches, extent 2 mm;
  the object's own first stitch then re-sews the line). When the first segment is shorter than
  the lock, the steps shrink so the lock stays on it (down to 0.4 mm and `min_stitch`, as the
  reference does); otherwise the steps follow the path round the corner. A shorter last step is
  used where the path ends; a path too short for one step gets no lock.
- `triangle`: cycles A → C → anchor, where C is half a lock length forward and half a lock
  length to the side the path turns to (the interior of a satin column or fill). If the path
  does not turn within `max(4·length, 12 mm)` there is no interior side and back-and-forth is
  used (so locks never leave a running stitch line).
- `none`: no locks.

`length` is clamped to 0.1–5 mm (non-finite → 0.7) and raised to the machine's `min_stitch`
(triangle: `min_stitch / 0.7`, the length of its sides). Every lock stitch is at least
`min_stitch` long: the lock point moves further along the path when a sharp turn brings it
closer than that to the anchor, and a tie-in that ends on the lock point continues with the
first path point ahead of it that is at least `min_stitch` away (points covered by the lock are
skipped — no short or backward stitch after the lock). Paths that cannot hold such a lock get
none.

## 6. Entry / exit

Generators choose entry and exit points (and honour pinned `Object::entry/exit`). The planner
additionally **reverses open running-stitch objects** (`StitchKind::Run`, no pinned entry or
exit, no stops, entry ≠ exit) when that shortens `gap(previous exit, start) + gap(end, next
object)` (the next object counted with its best orientation if it is reversible too). A reversed
run uses the same needle holes and thread segments, so it looks identical.

The engine deliberately does **not** pin `entry` / `exit` on cloned objects before generating
(which generators would honour): each object's entry would then depend on the previous
object's exit, chaining generation sequentially, defeating parallel generation and making one
edit invalidate the cache of every following object.

## 7. Output guarantees

- No non-finite coordinates; no zero-length stitches or jumps (< 0.01 mm); consecutive jumps
  are merged (except the move to a `Point` start anchor, §3).
- `Trim`, `ColorChange`, `Stop`, `End` are at the current position.
- Exactly one `End`, last. Empty input → empty pattern (no commands, no threads).

## 8. Auto-sequence

`auto_sequence` proposes an order for the **visible objects with stitches**; invisible objects
and objects without generated stitches keep their index.

1. **Layering.** Stitch segments are rasterised on a 0.5 mm grid (sampled every 0.5 mm). Two
   objects overlap when they share a cell. Every overlapping pair keeps its current relative
   order — whatever the colors, so a same-colored satin border stays on top of its fill. This is
   a precedence DAG.
2. **Color blocks.** Greedy over the DAG: sew every available object of the current color
   (taking newly available ones of that color too). When none is left, switch to the color whose
   *closure* (objects of that color sewable in a row) is largest; ties go to the color with the
   earliest object in the current order.
3. **Travel.** Inside each block: nearest neighbour from the previous block's exit, then 2-opt
   (segment reversal, O(1) delta via prefix sums, precedence-safe segments only, reversible runs
   flipped inside a reversed segment). Blocks above 400 objects use a 60-object window.
4. **Guard.** The proposal is returned only if it has fewer color changes, or the same and less
   travel, than the current order; otherwise the current order is returned unchanged.

Complexity: rasterisation is linear in thread length; pairs are found by sorting (cell, object)
keys; NN is O(n²) per block, 2-opt O(n·window) per pass (≤ 50 passes, ≤ 20,000 moves).

## 9. Overlap removal (EF-20, `kasnak-engine/src/overlaps.rs`)

An object with `remove_overlaps` loses its stitching where objects sewn **later** cover it. It
is a generation step in the engine (the planner sees ordinary stitches), done on the shape and
never stored — the object's shape is unchanged and the cut is redone when needed.

- **Cut kinds:** fill, contour, open fill, stipple and cross on closed paths or columns, and satin
  on closed paths (auto columns). Runs, column / centre-line satins, appliqués, text and
  stitch-only objects are never cut.
- **Covers:** later *visible* objects that hide what is under them — closed fills, contours,
  appliqués, satins (closed shapes and columns as areas, centre-line satins as a band of their
  width), text glyphs that are satins or fills. Runs and the light kinds (stipple, cross, open
  fill) do not cover. Only covers whose conservative bounds touch the object count.
- **Cut:** `object area − open(union(covers) shrunk by OVERLAP_MM = 0.4 mm)`: the object keeps
  0.4 mm of stitching under every cover edge so no fabric shows after pull; the opening
  (shrink and grow by `OPENING_MM` = 0.75 mm) drops cover parts narrower than 1.5 mm, which would
  split fill rows for nothing. Pieces under `MIN_PIECE_MM2` (0.5 mm²) are dropped. All booleans
  are `kasnak-geom` (`simplify_polygons`, `offset`, `difference`) in design millimetres; the
  result is mapped back through the inverse transform and generated as a closed path with the
  object's own transform, so angles, angle lines, entry / exit and random seeds are unchanged.
- **Must save stitches:** the cut is kept only when it has fewer stitches than the whole object;
  otherwise the object is sewn whole (thin satin lettering over a fill: cutting the letters out
  splits the rows into more stitches than it hides). An object that nothing covers generates
  exactly as without the option; a fully hidden one generates no stitches (skipped by the
  planner, not reported as failed).
- **Cache:** the engine's object cache key gains `cover: Option<CoverKey>` — the later covers
  (shape, transform, satin width, or the text object without colour / locks / names) that touch
  the object, built only for objects with `remove_overlaps`. Other objects keep `None`, so a
  design without the option costs one scan per resolve; an edit to an earlier object, or to a
  later object that does not touch the cut object, reuses the cut.

Measured (tests `tests_plan::remove_overlaps_*`, defaults v1 / v2): a 40 × 40 mm fill under a
20 × 20 mm fill: background 2,425 → 2,042 stitches (v1; design −12.4 %), 2,508 → 2,182 (v2; design
−9.7 %), no bare 0.5 mm cell anywhere in the background; 120 × 50 mm fill under 40 mm bold satin
lettering: 8,910 → 7,869 stitches (v2); under 20 mm regular lettering: unchanged (guard).

**Hidden edge runs** (`Object::skip_hidden_edge_run`, fills only; auto-digitize sets it on every
fill). The same covers, but nothing is cut: the fill's **edge-run underlay** leaves out every
outline ring (outer ring or hole, inset like the run) of which more than half, sampled every
0.5 mm, lies inside the later covers (every cover counts, narrow satin lines too; not shrunk;
`overlaps::hidden_by`, passed to the generator as `GenExtras::hidden`; no polygon booleans).
That edge is under a later object, whose own underlay holds it; the run only piled thread on
thread there. The tatami underlay and the top stitching are unchanged. The flag joins the
cover key like `remove_overlaps`; designs without it sew exactly as before. Measured
2026-12-12 (`benchmark-method.md` §2.6a): auto-digitized Elric (122 × 140 mm) 11.7 % → 8.8 % of
the sewn area at 5 or more layers, 4.3 % → 2.8 % at 6 or more, −4.4 % stitches; the goat at
92.5 mm 9.1 % → 6.4 %, one cut less; travel and bare cloth unchanged. Auto-digitize then caps
every 1 mm cell at 6 layers (`layer_cap`, D-81, see `auto-digitize.md`).

**On by default from defaults v6** (owner rule: no spot over 6 thread layers, whatever made the
design). `remove_overlaps` and `skip_hidden_edge_run` are `Option<bool>`; unset follows the
design (`Object::removes_overlaps` / `skips_hidden_edge_run`, gate `HIDDEN_STITCHING_VERSION` = 6):

- `defaults_version` < 6 — unset is off, so every existing design sews byte for byte as before
  (D-45); "Update to current defaults" (D-31) moves a design to v6 and its unset objects with it.
- ≥ 6 (every new design: drawn, SVG / PDF / DXF import, AI tools, auto-digitize) — unset is on
  for the cut kinds above and the fill's hidden edge run, except **shading**
  (`Object::shows_through`: a fill or satin with a 2-stop gradient density, FS-17, so both
  halves of a two-colour blend, FS-18), which stays whole and, from v6, covers nothing either:
  what lies under it shows through. An explicit `false` keeps any object whole (appliqué bases,
  shading sewn under others on purpose); the properties switch shows the effective value and
  stores `true` / `false`.
- From v6 the cut drops scraps under `MIN_SCRAP_MM2` = 1.5 mm² (a speck sews as a knot between
  two trims) but keeps a piece of the object the cover never reached, whatever its size; before
  v6 the 0.5 mm² crumb rule stays.

The gates are `overlaps::keyed`, `overlaps::cover_source` and `overlaps::cut_area` (all
`version >= 6`), `Object::removes_overlaps` / `skips_hidden_edge_run`, and the layer cap's
overlap step, which leaves objects with an explicit value and shading alone.

Measured 2026-12-13 (`kasnak measure`, the hand-made models of the Zigzag comparison,
`D:\KasnakBench\deep\models\hidden\`): the sun-face illustration (fill, 12 rays under a face, satins
on top) at 7+ layers 678 → 0 mm², peak 11 → 6, needle drops 19 104 → 15 383 (−19.5 %), sewing
35.6 → 30.3 min, cuts 16 → 19, visible travel 0 → 1.4 mm (one ray), bare cloth 0.1 → 0.4 mm²; the
badge (navy fill, gold satin rim, star, arc lettering) drops 8 260 → 7 567, 16.0 → 14.9 min, cuts
and travel unchanged, 8 mm² at 7 layers left where the satin letters touch the rim (a cut under thin
letters saves no stitches, so the fill stays whole there) — "Reduce thread stacks" clears it
(the letters lose their underlay; 9 cuts, but 7 mm more visible travel). Old designs exported again
are byte-identical.

**Thread stacks for any design.** The validation check `thread_stack` reports the spots over 6
layers (the purple band; measured as the cap measures) and its fix, `Engine::reduce_thread_stacks`
(MCP `reduce_thread_stacks`), runs the layer cap (`auto-digitize.md`, *Layer cap*) over the
selected objects or the whole design as one undo step, so hand-made and older designs get the
same treatment as auto-digitized ones.

## 10. Density grid (CV-23, `kasnak-engine/src/density.rs`)

`Engine::density_grid(cell)` → `DensityGrid { origin, cell, cols, rows, layers }` (row-major,
`u8`, saturating at 255). Every thread segment of the planned stream (two consecutive needle
drops; jumps, trims and colour changes break the thread; locks and travel count) is a strip
`THREAD_WIDTH` = 0.4 mm wide, sampled along its centre line (every `max(cell / 4, 0.2 mm)`); each
sample deposits its thread area into the cells under a 0.4 × 0.4 mm box (split by overlap). A
cell's value is deposited area ÷ cell area, rounded: the **average number of thread layers** on
it. One D-33 fill reads about 2, a fill with underlay about 3, overlaps add up. `cell` is clamped
to 0.5–5 mm (non-finite → 1 mm) and grown until the grid has at most 1 M cells; the origin is a
multiple of the cell size, so the overlay does not shift while editing. Empty designs give an
empty grid. The validation density warning (`density_too_high`) is unchanged.

## 11. Performance

`cargo test -p kasnak-plan --release -- --ignored` runs a 100k-stitch / 200-object plan plus
auto-sequence; both finish in a few milliseconds (target: well under 1 s).
`cargo test -p kasnak-engine --release --lib tests_plan::perf -- --ignored --nocapture` builds
the 100k benchmark design (36 fills with satin borders), plans it and computes density grids:

| design (release, otherwise idle machine) | stitches | generate + plan | plan only | density grid 0.5 mm (570 × 570) | density grid 1 mm |
|---|---|---|---|---|---|
| benchmark, defaults v1 | 190,140 | 69 ms | 41 ms | 73 ms | 39 ms |
| same, every fill with `remove_overlaps` | 189,925 | 79 ms | 43 ms | 76 ms | 41 ms |
| benchmark, defaults v2 | 196,903 | 64 ms | 44 ms | 77 ms | 41 ms |
| same, every fill with `remove_overlaps` | 196,680 | 84 ms | 43 ms | 75 ms | 40 ms |

The density grid costs about 0.4 µs per stitch at 0.5 mm cells (≈ 40 ms for 100k stitches) and
half of that at 1 mm. On a machine busy with other builds the same runs took up to 4× longer.
The satin borders of the benchmark are too thin to cut the fills (opening + stitch guard), so
only 215–223 stitches are saved there; the cost of checking is ≈ 10–20 ms.

## 11b. Wave K5: basting, extras, pins, branch units, redwork, appliqué batches (D-58, D-61)

```rust
pub fn plan_with_extras(design, objects, ctx, options, extras: &PlanExtras) -> Result<StitchPattern>;
pub struct PlanExtras { pub lead: Vec<Vec<Point>>, pub tail: Vec<Vec<Point>>, pub basting: Option<BastingRun> }
pub struct BastingRun { pub when: Basting, pub ring: Vec<Point> }
pub fn basting_ring(bounds: Rect, margin: f64, stitch: f64, field: Option<&Field>) -> Vec<Point>;
pub fn crosshair(at: Point) -> Vec<Point>;
pub struct Field { center, rotation, half_w, half_h, oval, .. }   // hoop sewing field on the design
//   Field::new(&Hoop, center, rotation_deg), inset, local / design, contains, clip_segment, outline, at_origin
pub const BASTING_STITCH: f64 = 4.0, BASTING_MAX_RADIUS = 10.0, BASTING_FIELD_CLEARANCE = 1.0,
          MARK_ARM = 3.0, MARK_STITCH = 1.5, UNIT_ROUTE_MM = 60.0, UNIT_DETOUR = 4.0,
          JOIN_MM = 0.8, RUN_ROUTE_MAX_MM = 100.0, RUN_ROUTE_DETOUR = 4.0;
```

**D-45.** None of this runs for designs without basting, pins or branch units: the code paths
are guarded, and the replay of 291 cases captured with the planner of commit `d319a40`
(`tests_k5::replay_capture_k5`, 1.49 M stitches, every `.kas` under `tests/qa`, the samples,
synthetic designs, three machine variants each) and of the 279 pre-K2 cases is bit-identical,
also through `plan_with_extras` with empty extras.

### 11b.1 Basting (HO-10)
`settings.basting` on a single-hoop design: a rounded rectangle `basting_margin` mm (default 5)
outside the needle-drop bounds of all objects, corner radius = margin (≤ 10 mm), stitches ≤ 4 mm
(≤ the machine maximum), 2 mm chords on the arcs. It stays 1 mm inside the design's hoop (the
planner resolves the hoop like validation: custom hoop, machine hoop, first hoop): a rectangular
hoop pulls in only the sides without room, an oval shrinks the margin uniformly. The loop starts
and ends at its point nearest the first object's entry and uses default locks.
- `first`: sewn first in the first block's thread as a colour block of its own (tie-off, trim,
  colour change after it) — on a single-needle machine the operator can baste with another
  thread. `color_blocks` lists the members of the first block for it (same palette slot, so
  needles, colorways and thread usage map it).
- `before_first_stop`: sewn first in the first block's thread, then tie-off, trim and a **stop**
  (no colour change), so the fabric can be checked or smoothed before the design.
- Multi-hoop designs are basted per hooping by the engine (`engine.md` §8e), not here.

### 11b.2 Extras (multi-hoop export)
`plan_with_extras` adds `lead` runs (registration marks) before everything in the first block's
thread, then the basting run, the objects, and `tail` runs after the last object in its thread;
they are planner-made items (not objects): never reordered, default locks, connected by the
normal rules (marks far apart get trims). Empty extras plan exactly as `plan_with`; the design's
own `settings.basting` is not used when extras are given.

### 11b.3 Function pins (SM-03)
`Object::pins` are applied when the item is sewn (after a run was reversed or a redwork route
rooted): at the needle drop nearest each pin the chunk is split and a pin connector inserted —
`trim`: tie-off, trim (trimmer only), jump, tie-in, **never replaced by hidden travel**; `stop`:
tie-off, trim, `Stop`, tie-in; `tie_off`: tie-off stitches only, sewing continues with the next
needle drop (no trim, no jump). A pin at the object's last needle drop becomes its connection
(`trim` / `stop` like the connectors of §2c; `tie_off` ties off there and the next connection does
not tie off again). Pins survive regeneration because only the point is stored.

### 11b.4 Branch units and redwork (SQ-09, SQ-10)
1. Sub-units: members of one `BranchUnit` in the same colour block (planner blocks); other blocks
   get their own sub-unit — a unit never adds a colour change.
2. Gathering: each sub-unit moves to its first member's place unless a non-member between two
   members overlaps the later one (the layering would change): the sub-unit is split there.
   Members are ordered by nearest neighbour + 2-opt from the first member (overlapping members keep
   their order, open runs may turn round). With reordering on, the gathered run moves as one unit
   in §2b's block reordering (like connector chains); members' explicit connectors do not chain
   them to non-members.
3. Connections between consecutive members: the usual rules, then hidden travel through areas
   with the unit's limits (`UNIT_ROUTE_MM` 60 mm, `UNIT_DETOUR` 4×), then travel **along the
   unit's plain run lines** over their own needle holes (a graph of the runs' needle points with
   shared / touching ends, T-junctions within `JOIN_MM` and crossings; Dijkstra; at most
   `min(100, max(25, 4 × straight))` mm), else jump / trim as usual.
4. Redwork: the plain single-pass runs of a redwork sub-unit are replaced by one route item: the
   same line graph, odd junctions paired greedily by graph distance (their shortest paths are sewn
   twice over the same holes), and an Euler circuit (Hierholzer) per connected piece, so the route
   **ends where it started**. When sewn, pieces are taken nearest-first from the machine position,
   each rooted at its point nearest to it. One tie-in, one tie-off, no trims inside a piece.
5. Guard (D-47): a plan with units is kept only when `trims + 5 × stops` is not larger than
   planning the same objects separately (so branch units never add trims; appliqué batches may
   trade a trim for the stops they save).

Measured (tests): a comb of a spine and five teeth listed far end first: separate ≥ 3 trims →
unit: only the final trim; a "Y" plus a crossing bar as redwork: one closed route, one trim, every
needle drop on the lines; four corner-gapped run segments: never more trims than separately.

### 11b.5 Appliqué batches (AP-06)
A sub-unit whose members are all appliqués without pins and with the same number of stages
(stitches split at their stops) becomes one item: every member's stage 1 (placement lines), the
first member's stop, every stage 2 (tack-downs), the stop, every cover. In the cover stage, a
lower member's needle drops are dropped where a later member hides them — inside its placement
ring (even-odd) or within `cover_width / 2 − 0.3 mm` of it for satin covers — so only visible
edges get a cover; the gaps become jumps (or hidden travel / trims by the usual rules). The
engine command `batch_applique` makes such units and cuts the lower pieces (`engine.md` §8e).

## 12. Known gaps

- Hidden travel uses areas of later objects and of the current color block only; a connection
  whose way is covered only by earlier objects of other colors stays a jump + trim.
- Short travel runs (≤ `travel_threshold`) are still straight and not checked for cover.
- The overlap test is conservative: objects whose stitches merely touch (within one 0.5 mm cell)
  keep their order, which can limit color grouping of adjacent regions.
- Entry/exit optimisation only flips running stitches; other objects use the generator's entry
  and exit (generators pick them; the planner cannot re-route fills or satins).
- The fabric profile is not used by the planner yet.
- A `Point` start anchor is not visible in machine files yet: the writers merge the two leading
  moves (request to the formats team via the PM).
- Overlap removal counts every visible later cover, even one whose own generation fails (then
  the cut leaves a hole where that object should be).
- Detail runs are not yet sewn out-and-back over their own holes to avoid cuts (reference §9
  item 10, optional).
- K5: odd-junction pairing in redwork routes is greedy, not a minimum-weight matching (optimal for
  trees and simple line art, up to ~2× the doubled length in pathological graphs); unit travel along
  run lines uses plain runs only (not bean / styled runs); appliqué batches need members with the
  same stages (e.g. all with or all without cut lines and covers); members of one unit that lie
  in different colour blocks are routed per block.
