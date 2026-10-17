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
- `Reorder` must list every object exactly once (unknown or repeated ids are rejected);
  `AddObject` rejects duplicate ids; `UpdateObject` rejects unknown ids.

## 2. Stitch generation and caches

- `generate_object` expands text with `kasnak_text::expand_text` and generates every glyph with
  `kasnak_stitch::generate`; glyphs are joined with jumps (the planner adds trims and locks for
  long jumps). Other shapes go straight to `kasnak_stitch::generate`.
- **Object cache** (per object id): an entry stores a copy of the object, the machine id, the
  fabric id and the result (stitches or error). It is reused when the object is *equal* to the
  copy and the ids match — this covers everything that affects generation (shape, transform,
  stitch parameters, underlay, locks, entry/exit; machine; fabric) and is cheaper than hashing a
  JSON serialisation (no allocation, no collisions). Palette and metadata changes therefore do
  not regenerate anything. Entries of deleted objects are dropped on the next pattern build.
- Cache misses are generated **in parallel** with `rayon` on native targets (sequentially on
  wasm32).
- **Pattern cache:** the planned `StitchPattern` is cached per revision.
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

## 7. Validation

`validate()` returns findings sorted by severity (errors, warnings, infos). Codes are stable;
messages are English.

| Code | Severity | Rule |
|---|---|---|
| `object_failed` | Error | A visible object failed to generate (it is left out). Object + outline centre. |
| `hoop_too_small` | Error | Design larger than the selected hoop — or, with no hoop selected (or an unknown hoop id), the machine's **default hoop** (`hoops[0]`, the one the UI shows; the message says no hoop was chosen). The message says if a 90° rotation fits and names the smallest hoop of the machine that is large enough. |
| `outside_hoop` | Warning | Fits the same hoop (selected or default) but extends beyond its sewing field around the origin (hoop centre). |
| `unknown_machine` / `unknown_fabric` / `unknown_hoop` | Warning | Settings refer to ids that do not exist; defaults are used. |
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
- `import_file(name, bytes)`: `.kas` opens the file (replaces the document, clears history);
  `.svg` imports with default options; anything `kasnak_formats::detect` recognises is imported
  as a machine file. One undo step per import. `.emb` files are refused with
  `Error::Unsupported(EMB_UNSUPPORTED)` (PLAN D-34: vendor-encrypted; export VP3, DST or PES instead).
- `import_machine_file`: reads the file and converts it with `pattern_to_objects`: one
  `Shape::Stitches` / `StitchKind::Imported` object per color block (blocks are also split at
  `Stop`s) named `"<file stem> #n"`, with **lock stitches disabled** (the file has its own).
  Missing threads (formats without colors) are filled from the default palette. Opening a file
  into an **empty** design (no objects) replaces the starter palette with the file's threads and
  sets the design title from the file's label (or its file name). Threads are
  merged into the palette (identical threads only: color, name, brand and code), but consecutive objects never share a palette entry: the
  later one gets a renamed copy (`"Black (block 4)"`), so every color change and stop of the
  file survives as a color change (a pause on single-needle machines).
- `export(format)` writes the planned pattern with `kasnak_formats::write_with_options` and the
  design's machine profile, passing the design name (formats with a label field) and, on native
  targets only, the current UTC time (formats with a timestamp; wasm32 has no clock, so `None`).
  `render_png` renders the planned pattern with `kasnak-render`.
- Binary buffers for the front ends: `pattern_buffer()`, `object_buffer(id)`,
  `encode_commands` (12 bytes per command, see contracts).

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
  regeneration < 500 ms (PLAN §13.2).

## 10. Tests

- Unit tests (`src/tests.rs`): commands, undo/redo/labels, batch atomicity, reorder validation,
  object and pattern cache invalidation, error policy (injected failure and panic), preview,
  auto-sequence, outlines, hit-testing, marquee, validation rules, stats, `.kas` round trip,
  `pattern_to_objects`, buffer encoding.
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
- Previews regenerate changed objects on every call (no incremental generation inside an
  object).
