# `.kas` — Kasnak design file

Owner: **io team** (`crates/kasnak-file`). Schema of `design.json`: [`kas.schema.json`](kas.schema.json).
Decisions: PLAN.md D-07 (name), §8.1 (container), D-35 (OS thumbnail).

A `.kas` file stores the **editable design** (objects + stitch settings), never the stitches
themselves: stitches are always regenerated from objects. It is a zip archive:

```text
design.kas
├─ manifest.json     first entry, stored (uncompressed)
├─ thumbnail.jpg     OS thumbnail: 512 × 512 JPEG, second entry, stored (D-35)
├─ design.json       deflated; serde JSON of kasnak_core::Design
├─ preview.png       optional transparent preview, stored (PNG is already compressed)
├─ assets/…          reserved: images (by content hash), embedded font subsets
└─ cache/…           reserved for caches; never read, never written back
```

Units are millimetres, the Y axis points down and the design origin `(0, 0)` is the hoop
centre (see `kasnak-core`).

**Never stored in a `.kas`:** API keys, personal/app settings, absolute file paths.

## `manifest.json`

```json
{
  "format": "kasnak-design",
  "version": 1,
  "min_reader_version": 1,
  "app": "kasnak 0.1.0",
  "created": "2026-10-17T12:00:00Z",
  "metadata": {
    "title": "Rose", "author": "Ayşe", "machine": "generic-vp3", "hoop": "100x100",
    "fabric": "woven-cotton", "width_mm": 82.4, "height_mm": 61.0,
    "stitch_count": 12408, "color_count": 3, "trim_count": 5,
    "threads": [ { "color": "#c8102e", "name": "Poppy", "brand": "Isacord 40", "code": "1902" } ],
    "app_version": "0.1.0",
    "defaults_version": 1
  }
}
```

| Member | Type | Meaning |
|---|---|---|
| `format` | string | Always `"kasnak-design"`. Anything else is rejected. |
| `version` | integer ≥ 1 | Format version of `design.json` (current: **1**). |
| `min_reader_version` | integer, optional | Oldest reader that can open the file safely. Missing = `version`. |
| `app` | string | Writer and its version. Informational. |
| `created` | string, optional | RFC 3339 UTC time the file was written. Omitted when no clock is available (WebAssembly falls back to `meta.modified`). |
| `metadata` | object, optional | Design summary, see below. |

The manifest is the first zip entry and stored uncompressed, so file-type sniffers find
`"format": "kasnak-design"` within the first few hundred bytes (`PK\x03\x04` … `manifest.json` …).

Unknown manifest members are preserved on load → save (see *Forward compatibility*).

### `metadata` (design summary)

A summary that file browsers and a library view can show without parsing `design.json` or
regenerating stitches (`read_metadata()` decompresses only `manifest.json`). **Every member
is optional** — files written before it existed have no `metadata`, and readers must treat
missing members as unknown. `design.json` stays the source of truth; a member with a wrong
type is ignored (it never prevents opening the design).

| Member | Type | Source |
|---|---|---|
| `title`, `author` | string | `DesignMeta.name` / `.author` (omitted when empty) |
| `machine`, `hoop`, `fabric` | string | `DesignSettings` ids |
| `width_mm`, `height_mm` | number | stitched area: bounds of the needle penetrations up to the first `End` (`kasnak_render::needle_bounds`); jumps, including moves to a design start / end point (SQ-11), are excluded |
| `stitch_count`, `trim_count` | integer | planned stitch pattern |
| `color_count` | integer | color blocks = thread changes + 1 |
| `threads` | array of Thread | threads in sewing order, one per block (color, name, brand, code) |
| `app_version` | string | version of the Kasnak that wrote the file |
| `defaults_version` | integer ≥ 1 | generation of stitch defaults the design was made with |

Title, author, machine, hoop, fabric, `defaults_version` and `app_version` are always written
from the design and the writing build. The size, counts and thread list come from the
planned stitch pattern, which only the engine has: it passes
`KasMetadata::from_pattern(&pattern)` to `save_kas_with_metadata`; the plain `save_kas` /
`save_kas_with_extras` omit them.

`defaults_version` mirrors `design.json` → `settings.defaults_version` (the source of truth;
current generation `kasnak_core::defaults::DEFAULTS_VERSION` = 7). It records which
generation of default stitch parameters the design was made with, so that tuning the
defaults later applies to new designs only. A design written before the field existed is
loaded as the manifest summary's value, else generation 1 (never silently as the current
generation). Unknown members of a loaded summary are exposed (`KasMetadata::extra`) but not
written back, because a summary from a newer version would be stale after editing.

## `design.json`

The `serde_json` encoding of `kasnak_core::Design`, pretty-printed (2 spaces). Enums are
internally tagged: `"type"` for shapes, stitch kinds and baselines, `"mode"` for underlay,
`"source"` for fonts; names are snake_case; colors are `"#rrggbb"`. Every member except
`Object.id/thread/shape/stitch` (and the required members of points, paths and tagged
variants) has a default, so old or hand-written files may omit them.

```json
{
  "meta": { "name": "Rose", "author": "", "notes": "", "created": null, "modified": null },
  "settings": { "machine": "generic-vp3", "hoop": null, "fabric": "woven-cotton",
                "travel_threshold": 2.0, "trim_threshold": null, "thread_chart": null },
  "palette": [ { "color": "#c8102e", "name": "Red" } ],
  "objects": [
    {
      "id": "6f1b1c2e-8b7a-4c55-9f61-0c7a2c3f9e10",
      "name": "Petal",
      "thread": 0,
      "shape": { "type": "path", "path": { "subpaths": [ { "nodes": [
        { "p": { "x": 0, "y": 0 }, "kind": "corner" },
        { "p": { "x": 20, "y": 0 }, "kind": "corner" },
        { "p": { "x": 10, "y": 15 }, "kind": "corner" } ], "closed": true } ] } },
      "stitch": { "type": "fill", "angle_deg": 45.0, "spacing": 0.4, "stitch_length": 3.5,
                  "stagger": 4, "pull_comp": 0.2, "min_segment": 0.5, "travel_inset": 0.4 },
      "underlay": { "mode": "auto" },
      "locks": { "tie_in": true, "tie_off": true, "style": "back_and_forth", "length": 0.7, "count": 3 },
      "visible": true,
      "locked": false
    }
  ]
}
```

**Comments** (`comments`, omitted when empty, so files without them are unchanged) are notes
pinned on the canvas for the user and the AI assistant. They are never sewn, exported to
machine files, rendered (PNG, thumbnail, preview, reports) or counted in the statistics:

```json
"comments": [
  { "id": "0c1d6a2e-3f4b-4c5d-8e9f-a0b1c2d3e4f5", "at": { "x": 12.5, "y": -4 },
    "text": "make this brighter", "object": "6f1b1c2e-8b7a-4c55-9f61-0c7a2c3f9e10",
    "author": "user", "created": "2026-12-13T10:00:00Z" }
]
```

`at` is the pin position (mm); a pin's number on the canvas is its position in the list + 1.
`object` (optional) attaches the comment to an object: the pin follows the object's transform
changes, and deleting the object clears `object` (the pin stays where it was). `resolved`
(default false) and `created` (RFC 3339, optional) are omitted when unset; `author` is `user`
or `assistant`. One command (`set_comments`) replaces the list, one undo step per change.

Numbers are always finite: JSON has no NaN/infinity (serde writes them as `null`, which
cannot be read back), so `save_kas` refuses a design containing them instead of writing a
file that would not open.

The full structure (every shape, stitch type, parameter and default) is in
[`kas.schema.json`](kas.schema.json) (JSON Schema 2020-12; `$defs/Manifest` describes the
manifest). The schema allows unknown members. A test in `crates/kasnak-file/tests/schema.rs`
validates serialised designs against it in strict mode, so a field added to `kasnak-core`
without a schema update fails CI. `packages/engine-api/src/types.ts` mirrors the same JSON
for the front ends.

## `thumbnail.jpg` (OS thumbnail, PLAN.md D-35)

Every `.kas` written by Kasnak carries a thumbnail for Windows Explorer, macOS Finder / Quick
Look and freedesktop thumbnailers:

- **Image:** 512 × 512 px baseline JPEG (JFIF, YCbCr 4:2:0, quality 85), realistic render on
  an opaque light fabric background `#f4f1ea` with a 20 px margin
  (`kasnak_render::render_thumbnail_jpeg`). The design is framed by its needle penetrations
  only, so a far design start / end point (SQ-11) never shrinks it.
- **Placement:** the **second** zip entry, right after `manifest.json`, **stored**
  (compression method 0, sizes in the local header). A shell extension can find it in the
  central directory (or as the second local header) and copy the bytes out without
  inflating anything; `design.json` never needs to be read.
- **Reading in Kasnak:** `read_thumbnail_jpeg(bytes)` reads only the central directory and
  this entry (≈ 0.5 ms on a 2 MB file whose full load takes ≈ 400 ms in a debug build).
- **Optional for readers:** older files have none; readers fall back to `preview.png` or a
  generic icon. Data that is not a JPEG is never written. The thumbnail is not carried over
  from a loaded file: the writer passes a fresh one on every save (an old one would be stale).

## `preview.png`

Optional transparent preview written by the engine on save (currently 256 × 256, realistic render,
white background). The writer only stores data that starts with the PNG signature and is at
most 16 MB; an invalid preview is silently left out, because a thumbnail must never prevent
saving a design. `kas_thumbnail()` returns it only if the `IHDR` chunk has sane dimensions
(1…16 384 px); it never decompresses `design.json`.

## `assets/` and `cache/`

`assets/` is reserved for embedded images and font subsets (`FontRef::Embedded { asset }`
names an entry here). Entries are kept verbatim on load → save through `KasExtras::entries`.
`cache/` is reserved for derived data (e.g. a stitch cache); it is never read and dropped on
save, so a stale cache can never be trusted.

## Versioning and migrations

- `manifest.version` is an integer. A file with `version` ≤ the reader's version is
  migrated step by step on the raw JSON (`v0 → v1 → …`, see `crates/kasnak-file/src/migrate.rs`)
  before it is deserialised, so migrations may rename or restructure anything.
- A **newer** file is refused with a clear error ("saved by a newer version of Kasnak …
  please update") unless its `min_reader_version` is ≤ the reader's version: writers set
  `min_reader_version` to the oldest version that can still read the file correctly, so
  purely additive changes (new optional members) keep older versions working.
- Version **0** is the legacy development format: a bare `Design` JSON document without a
  zip container (written by early placeholder builds). `load_kas` accepts it (an optional
  UTF-8 BOM and leading whitespace are allowed). It must contain at least one of `meta`,
  `settings`, `palette`, `objects`.
- A zip without `manifest.json` but with `design.json` (e.g. re-zipped by hand) is read as the
  current version.

To add version 2: bump `KAS_VERSION` and `kasnak_core::DESIGN_FORMAT_VERSION`, append
`v1_to_v2` to `MIGRATIONS`, add a v1 fixture test, set `min_reader_version` appropriately and
document the change below.

| Version | Change |
|---|---|
| 0 | Legacy bare JSON (development builds). |
| 1 | Zip container with manifest, design, preview, assets (this document). |

## Forward compatibility (unknown data)

`load_kas_file()` returns `KasFile { design, manifest, preview_png, extras, legacy_json }`.
`KasExtras` holds everything this version does not understand; `save_kas_with_extras()`
writes it back:

- **Unknown `design.json` members** at any depth. They are found by comparing the raw JSON
  with the JSON re-serialised from the parsed design and kept as a sparse tree. On save they
  are merged into the new JSON where the key is absent:
  - design objects are matched by `id`, so reordering, inserting and deleting objects keeps
    each object's unknown members (deleted objects lose theirs);
  - other arrays (palette, path nodes, …) are matched by position;
  - if a tagged enum changed (e.g. the stitch type went from `fill` to `satin`), the old
    unknown members of that subtree are dropped.
- **Unknown manifest members**, and **unknown zip entries** (anything except
  manifest/design/preview/`cache/`).

Not preserved: unknown *enum variants* (e.g. a future `"type": "cross_stitch"`) make the
design fail to deserialise — a writer that adds one must raise `min_reader_version`. The
frozen pair `load_kas` / `save_kas` has no place for extras and drops them; the engine keeps
them only if it uses the `*_file` / `*_with_extras` functions (requested from the engine team).

## Security limits (reading)

`.kas` files come from the internet. Reading never panics and enforces (`Limits`):

| Limit | Default |
|---|---|
| File size | 256 MB |
| Zip entries | 4 096 |
| `manifest.json` | 1 MB |
| `design.json` | 256 MB |
| `preview.png`, `thumbnail.jpg` | 16 MB each |
| Any other entry | 64 MB |
| Total decompressed | 512 MB |

Sizes are checked on the bytes actually decompressed (declared sizes in zip headers may lie),
so zip bombs stop at the limit. CRCs are verified. Encrypted entries are rejected. Entry names
with `..`, absolute paths or backslashes are not kept. JSON nesting is bounded by
`serde_json`'s recursion limit. `load_kas` decompresses only the manifest, the design and the
preview; `read_manifest` / `read_metadata` / `read_preview` / `kas_thumbnail` decompress only
what they return.

## Rust API (`kasnak-file`)

```rust
pub fn save_kas(design: &Design, preview_png: Option<&[u8]>) -> Result<Vec<u8>>;      // frozen
pub fn load_kas(bytes: &[u8]) -> Result<Design>;                                       // frozen
pub fn load_kas_file(bytes: &[u8]) -> Result<KasFile>;
pub fn load_kas_file_with_limits(bytes: &[u8], limits: &Limits) -> Result<KasFile>;
pub fn save_kas_with_extras(design: &Design, preview_png: Option<&[u8]>, extras: &KasExtras) -> Result<Vec<u8>>;
pub fn save_kas_with_metadata(design: &Design, preview_png: Option<&[u8]>, extras: &KasExtras,
                              metadata: &KasMetadata) -> Result<Vec<u8>>;
pub fn save_kas_with(design: &Design, options: &KasSave) -> Result<Vec<u8>>;  // all options
pub fn read_thumbnail_jpeg(bytes: &[u8]) -> Option<Vec<u8>>;          // central directory + entry only
pub fn read_manifest(bytes: &[u8]) -> Result<Manifest>;
pub fn read_metadata(bytes: &[u8]) -> Result<KasMetadata>;            // manifest.json only
pub fn read_preview(bytes: &[u8]) -> Option<Vec<u8>>;
pub fn kas_thumbnail(bytes: &[u8]) -> Option<Vec<u8>>;
```

Helpers: `KasMetadata::from_pattern(&StitchPattern)`, `KasFile::metadata()`,
`KasFile::defaults_version()`.
`KasSave { preview_png, thumbnail_jpeg, extras, metadata }` (all optional).
Constants: `FORMAT_ID`, `KAS_VERSION`, `DEFAULTS_VERSION`, `MANIFEST_ENTRY`, `THUMBNAIL_ENTRY`, `DESIGN_ENTRY`, `PREVIEW_ENTRY`,
`ASSETS_DIR`, `CACHE_DIR`. The crate builds for `wasm32-unknown-unknown` (pure-Rust deflate,
no wall clock on the web).

## Known gaps

- No asset API beyond raw `KasExtras::entries` (embedded fonts/images are not produced yet).
- `cache/stitches.bin` is not written (decided: not needed for 1.0).
- Zip entry timestamps use the save time on native builds and 1980-01-01 on the web.
