# Design planning (`kasnak-plan`)

Owner: engine team. Code: `crates/kasnak-plan`. Plan references: `PLAN.md` §6.8–6.10.

The planner turns the generated stitches of each visible object (in sewing order) into the
final machine stream: it connects objects, adds lock stitches, trims, color changes and stops,
and it proposes an automatic sewing order.

```rust
pub struct PlanContext<'a> { pub machine: &'a MachineProfile, pub fabric: &'a FabricProfile }
pub fn plan(design: &Design, objects: &[&ObjectStitches], ctx: &PlanContext) -> Result<StitchPattern>;
pub fn auto_sequence(design: &Design, objects: &[&ObjectStitches]) -> Vec<ObjectId>;
// additions
pub const DIRECT_STITCH_MAX: f64;   // 1.0 mm
pub const TRAVEL_STITCH_MAX: f64;   // 3.0 mm
pub fn trim_threshold(design: &Design, machine: &MachineProfile) -> f64;
pub fn travel_threshold(design: &Design) -> f64;
```

## 1. Input normalisation

Each `ObjectStitches` is normalised into **chunks** (runs of consecutive needle drops) and
**connectors** (the trims / stops between chunks; the jump to the next chunk is implicit):

- non-finite positions, `ColorChange` and `End` are dropped (the planner owns them);
- leading jumps / trims and trailing jumps / trims are dropped (the planner connects objects);
- zero-length stitches (< 0.01 mm) and jumps to the current position are dropped;
- `Stop`s are kept everywhere (leading, internal, trailing).

Objects with no needle drop are skipped (no color block, no locks). Stitches whose object id
is not in the design are still planned with the first palette thread and default locks.

## 2. Connections (same thread)

`gap` = distance from the current position to the next object's entry.

| gap | connection |
|---|---|
| ≤ 1.0 mm (`DIRECT_STITCH_MAX`) | direct stitch to the entry (skipped when shorter than `machine.min_stitch`) |
| ≤ `design.settings.travel_threshold` (default 2.0) | travel run: straight line, stitches ≤ 2.5 mm |
| otherwise | hidden travel run if one exists (§2b); else jump, and if gap ≥ trim threshold: tie-off, **trim** (only if `machine.trimmer`), and a tie-in at the next object |

The trim threshold is `design.settings.trim_threshold` when set, else
`machine.trim_threshold` ([`trim_threshold`]). Without a trimmer, long jumps still get
tie-off/tie-in because the jump thread is cut by hand after sewing.

Inside an object, plain jumps (no trim from the generator) of at least the trim threshold get
the same treatment (locks + trim), except for `StitchKind::Imported` objects, which are sewn
exactly as imported. Inside **text** objects (`Shape::Text`; the engine joins the glyph objects with
plain jumps), a plain jump no longer than `max(1 mm, travel_threshold)` is sewn instead — a direct
stitch, or a travel run of stitches ≤ 3 mm — because it lies over the just-sewn satin of the same
letter; so letters get no trims inside, only between letters. Generator trims are kept and get locks around them.

Long jumps are **not** split here; format writers split them by `MachineProfile::max_jump`.

## 2b. Hidden travel runs and reordering within color blocks

`plan` uses `PlanOptions::for_design(design)`; `plan_with` takes explicit options.

- **Hidden travel (`route_travel`, on).** A same-thread connection longer than the travel
  threshold, and a trim (or a plain jump ≥ trim threshold) *inside* a non-imported object, is sewn
  as a travel run when a path exists that stays inside areas that hide it:
  - areas of objects sewn **later** (any thread): their stitches cover the travel;
  - areas already sewn **in the current color block** (same thread), including the current
    object: the travel lies on thread of its own color.

  Coverage comes from the objects' own stitches: each stitch segment of an *area* object (fill,
  satin, contour, applique, text; not runs, manual or imported stitches) marks the cells of a
  0.5 mm grid with the object's sewing index, and the grid keeps the largest index. Then "hidden
  for the block starting at item *s*" is `last_cover[cell] ≥ s`. The path must stay one cell
  (0.5 mm) inside the region; only the cells next to the entry and exit may lie on its edge.
  - A straight hidden path may be up to `MAX_STRAIGHT_MM` (50 mm) long.
  - A path with a detour is found with A* (8-connected, no corner cutting), straightened by
    line of sight, and must be at most `min(MAX_DETOUR (2.5) × straight distance,
    MAX_ROUTE_MM (25 mm))` long.

  Travel stitches are at most `TRAVEL_STITCH_MAX` (2.5 mm) and at least `min_stitch`, without
  lock stitches. Without such a path, the old rule applies (jump, plus trim at or above the
  threshold). The grid is built lazily, on the first connection that could be routed.
- **Reordering within color blocks (`reorder_within_blocks`, on except for fabric `cap`).**
  Objects of one color block (consecutive objects with the same thread) are reordered:
  - nearest neighbour + 2-opt from the previous block's exit, as in auto-sequence;
  - objects whose stitches overlap (0.5 mm grid, with a bounding-box prefilter) keep their
    relative order, so the look does not change;
  - the new order is kept only if it shortens the block's travel.

  Caps keep the user's order, because their centre-out sewing order is deliberate.

Measured (release, `crates/kasnak-engine/tests/plan_bench.rs`):

| design | before (trims / jumps / time) | after | plan time |
|---|---|---|---|
| anime illustration, 189 objects, 12 blocks | 207 / 228 / 52.6 min | 111 / 132 / 42.1 min | 9 ms |
| goat logo (auto-digitized, 30 objects, 3 blocks) | 49 / 50 / 30.3 min | 20 / 21 / 27.2 min | 8 ms |
| 173k-stitch benchmark (72 objects, no routable hops) | 72 / 72 | 72 / 72 | 37 ms |

## 3. Thread changes and color blocks

Objects are grouped into color blocks by **thread equality** (`Thread` value, so two palette
entries with identical thread data share a block). On a change:

```
tie-off (previous object) → Trim (trimmer only) → ColorChange → Jump to entry → needle drop → tie-in
```

`ColorChange` is always used for thread changes (contracts, wave 1); `Stop` is only a pause.
`StitchPattern::threads` has one entry per block, so `threads.len() == color_changes + 1`.

The pattern starts with a jump from the origin (hoop centre) to the first entry (omitted when
the entry is the origin) and ends with: tie-off → Trim (trimmer only) → `End`.

## 4. Stops (applique)

A generator `Stop` is kept. Before it: tie-off and a trim (trimmer only, unless the generator
already trimmed); after it: the next needle drop gets a tie-in. This secures the thread while
the operator places or trims applique fabric.

## 5. Lock stitches

Per object `LockSettings`: `tie_in` (after the start, a trim, a color change or a stop),
`tie_off` (before a trim, a color change, a stop or the end), `style`, `length`, `count`.

Lock stitches are placed **on the object's own stitch path**: from the anchor (entry for a
tie-in, the last needle drop for a tie-off) the planner walks `length` mm along the path
(forward through the first chunk for a tie-in, backward through the object's already emitted
stitches for a tie-off). Walking the path rather than one segment keeps locks inside the object
even when the first segment is shorter than the lock.

- `back_and_forth`: `count` stitches alternating between the point at `length` and the anchor
  (count 3: A, anchor, A).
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
  are merged.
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

## 9. Performance

`cargo test -p kasnak-plan --release -- --ignored` runs a 100k-stitch / 200-object plan plus
auto-sequence; both finish in a few milliseconds (target: well under 1 s).

## 10. Known gaps

- Hidden travel uses areas of later objects and of the current color block only; a connection
  whose way is covered only by earlier objects of other colors stays a jump + trim.
- Short travel runs (≤ `travel_threshold`) are still straight and not checked for cover.
- The overlap test is conservative: objects whose stitches merely touch (within one 0.5 mm cell)
  keep their order, which can limit color grouping of adjacent regions.
- Entry/exit optimisation only flips running stitches; other objects use the generator's entry
  and exit (generators pick them; the planner cannot re-route fills or satins).
- The fabric profile is not used by the planner yet.
