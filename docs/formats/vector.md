# Vector export and PDF / AI / DXF import (`kasnak-svg`, wave K3)

Owner: **io** team (io-vector). Catalogue rows: OU-11 (export vector outlines), AP-05 (appliqué
cut files), IO-02 (PDF / AI vector import), IO-03 (DXF import). Everything here is written from
scratch from the public format specifications (ISO 32000-1 for PDF, the published DXF reference
for DXF, SVG 1.1); no PDF or DXF library is used (D-12). All code compiles for
`wasm32-unknown-unknown` (no threads, no file system).

## Public API

```rust
// Export (OU-11, AP-05)
pub fn export_vector(
    design: &Design,
    pattern: Option<&StitchPattern>,
    prepared: &[(ObjectId, Vec<Polyline>)],
    options: &VectorExportOptions,
) -> Result<Vec<u8>>;
pub struct VectorExportOptions { pub format: VectorFormat, pub content: VectorContent,
                                 pub mirror: bool, pub colorway: Option<usize> } // #[serde(default)]
pub enum VectorFormat { Svg, Dxf }                         // "svg" | "dxf"
pub enum VectorContent { Outlines, Stitches, AppliquePieces } // "outlines" | "stitches" | "applique_pieces"

// Import (IO-02, IO-03) — same contract and options as import_svg
pub fn import_pdf(bytes: &[u8], options: &SvgImportOptions) -> Result<(Vec<Object>, Vec<Thread>)>;
pub fn import_dxf(bytes: &[u8], options: &SvgImportOptions) -> Result<(Vec<Object>, Vec<Thread>)>;
pub const MAX_PDF_BYTES: usize; // 128 MB
pub const MAX_DXF_BYTES: usize; // 64 MB
```

The JSON shape of `VectorExportOptions` is the TypeScript `VectorExportOptions` of
`@kasnak/engine-api` (`mirror` and `colorway` may be missing).

### How the engine calls `export_vector`

- `pattern` is needed only for `stitches` (else `None`). Its threads are used as they are, so the
  caller passes the pattern planned **for the requested colorway** (the planner merges identical
  threads into one block, so a colorway must be applied before planning — exactly as for machine
  export). Asking for stitches without a pattern is `Error::Invalid`.
- `prepared` carries geometry this crate cannot build because it would need another crate:
  **text** objects. Recommended: for every visible `Shape::Text` object pass
  `(id, engine.outline_of(&[id])?.flatten(0.02))` — closed rings are written as filled glyph
  shapes (even-odd). Objects with an entry use it instead of their own shape. Text objects
  without an entry are left out.
- `colorway` is applied here to outline and piece colours (`Design::colorway_palette`); an index
  that does not exist is `Error::Invalid`.
- Only visible objects are exported. Empty results (`nothing to export`, `no appliqué objects`)
  are `Error::Invalid` so the UI can say so.

## SVG export

- **True size:** `width="…mm" height="…mm"` and a `viewBox` in millimetres equal to the drawing's
  bounds (stroke widths and round caps included). User units are design millimetres, so a
  reader that honours the physical size (Inkscape, Illustrator, browsers, Cricut Design Space,
  Silhouette Studio Designer Edition, Brother CanvasWorkspace) shows the design 1:1. SVG readers
  put the viewBox's top-left corner at the page origin, so positions are relative to the
  drawing's top-left.
- **Structure:** `<title>` (design name and content), then one `<g>` per object / colour block /
  piece with `id` (ASCII, unique: `o3-leaf-left`, `c1-1-red`, `p2-patch`), `data-name`
  (Illustrator's object name), `inkscape:label` (Inkscape), a `<title>` with the name and a
  `<desc>` with the thread (name, brand, code). Each `<path>` carries the label too, so our own
  SVG import names the objects again.
- **Outline styles** (chosen so a re-import classifies the same way):

  | Object | SVG |
  |---|---|
  | fill, contour, stipple, cross, open fill, appliqué, satin with auto columns (closed path) | filled path, `fill-rule="evenodd"` (holes kept) |
  | satin centre line / border loop | stroke of the satin width (× object scale) |
  | satin column (two rails) | filled area between the rails (rail A, rail B reversed); closed rails = ring |
  | run | stroke 0.35 mm (bean: 0.8 mm) |
  | manual points, imported stitches | stroke polylines (0.35 / 0.3 mm) |
  | text | the `prepared` glyph outlines (closed = filled, open = 0.35 mm strokes) |

  Bézier curves are written as they are (`C` commands); numbers have at most 4 decimals.
- **Stitches:** one group per colour block (`1. Red (Madeira 1147)`), polylines of 0.3 mm in the
  thread colour. A line starts at the needle position and runs through consecutive stitches;
  jumps and trims start a new line; a new colour starts where the needle is.
- **Appliqué pieces:** one group per appliqué object with every closed ring of its placement
  shape (holes included) as a 0.1 mm hairline, no fill — what cutter software expects. The
  placement line is the cut line (the tack-down sits inside it, the cover satin covers the edge).
- **Mirror:** horizontal flip inside the same bounds (for cutting fabric from the back); applies
  to every content type.

## DXF export

- **R12 ASCII (`AC1009`)**, the version every cutter and CAD program reads. Entities are
  `POLYLINE` / `VERTEX` / `SEQEND` (R12 has no `LWPOLYLINE`), flag 1 = closed. Curves are
  flattened to 0.01 mm. Stroke widths and fills are not written (cutters cut centre lines).
- **Units:** millimetres; `$INSUNITS = 4` and `$MEASUREMENT = 1` in the header (readers that do
  not know these variables ignore them and should be set to mm). `$EXTMIN/$EXTMAX` and
  `$LIMMIN/$LIMMAX` are the drawing size.
- **Coordinates:** Y up, origin at the bottom-left corner of the drawing, so all coordinates are
  ≥ 0 (what cutter software expects).
- **Layers:** one per group, named `KEY_NAME` in upper case (`O1_LEAF_LEFT`, `C2_2_BLUE`,
  `P1_PATCH`; ≤ 31 characters, `A–Z 0–9 _ -`), coloured with the nearest AutoCAD colour index of
  the thread (approximate ACI table: 1–9 standard colours, 10–249 hue × brightness, 250–255 greys;
  near-black = 7). Entities use the layer colour (BYLAYER).

### Verification

- Automated (`tests/vector_export.rs`): the SVG is parsed back with our own `import_svg` (same
  objects, kinds, satin widths, holes, colours, positions, true size from `width` / `height` /
  `viewBox`); the DXF is checked group code by group code (version, units, layers, closed
  polylines, every coordinate ≥ 0) and read back with our own `import_dxf` (same size within
  0.01 mm, holes found again, layer names as object names). Mirror, colorways, text via
  `prepared`, errors and a DXF mutation fuzzer are covered too.
- Manual checklist before a release (not automatable here): open the SVG in Inkscape (Document
  Properties shows the size in mm), Illustrator and Cricut Design Space; open the DXF in LibreCAD
  (Drawing → Units = mm; the extents equal the design size) and in a cutter program
  (Silhouette Studio, ScanNCut Canvas) and measure a known dimension.

## PDF / Adobe Illustrator import (IO-02)

`import_pdf` reads the **first page** and hands its painted paths to the same placement and
classification steps as `import_svg` (`place_and_classify`), so the PDF of an artwork imports
like the SVG of the same artwork: fills → tatami fill (or auto satin when narrow and long), with
even-odd / nonzero holes resolved the same way; strokes → run (< 0.6 mm), bean (0.6–1 mm) or
satin (1–7 mm, wider clamped); a fill and stroke of one path → two objects; one thread per
colour in order of first use; `target_width_mm` and `center` work identically.

### Reader

- **File structure:** header search in the first 1 KB (junk before `%PDF-` is fine); classic
  cross-reference tables, cross-reference streams (W / Index / PNG predictors), hybrid files
  (`/XRefStm`), incremental updates (`/Prev` chains, newest wins), object streams. If the
  cross-reference is missing or wrong, the file is scanned for `n g obj` and the trailer /
  catalog rebuilt (also retried lazily when one object's offset is wrong). Objects are loaded
  lazily, so a big Illustrator file costs only what its first page uses.
- **Filters:** Flate (zlib or raw, partial data of truncated streams kept, PNG and TIFF
  predictors), LZW (early change), ASCIIHex, ASCII85, RunLength. Image-only filters are never
  needed for vector content.
- **Encryption:** refused with a clear message ("save an unprotected copy").
- **Adobe Illustrator:** `.ai` files saved with "Create PDF Compatible File" (the default) are
  PDFs; the private Illustrator data is ignored and the page content (the artboard) is read.
  PostScript-only `.ai` / `.eps` files (`%!PS`, DOS EPS header) are refused with a hint to re-save
  with PDF compatibility or export PDF / SVG.

### Content

- Graphics state: `q`/`Q` (nested), `cm` (nested, any affine), `w` (line width × the CTM's
  uniform scale; width 0 = 0.1 mm hairline run), `gs` (`/LW`, `/CA`, `/ca`: zero opacity paints
  nothing, like the SVG import).
- Paths: `m l c v y h re`; painting `S s f F f* B B* b b* n` (fills close open subpaths; `f*`
  keeps every contour, `f` resolves nonzero winding like the SVG import).
- Clipping `W` / `W*`: the clip geometry is not applied (like the SVG import); a shape reaching
  more than 0.5 mm outside the clip's bounding box gets "(clip ignored)" in its name, so an
  artboard clip around everything adds no notes.
- Colours: `g G rg RG k K cs CS sc scn SC SCN` in DeviceGray / RGB / CMYK, CalGray / CalRGB,
  ICCBased (by component count), Lab, Indexed, Separation and DeviceN (spot colours through their
  tint transform; function types 0, 2, 3 and 4 — the PostScript calculator — are evaluated;
  `/None` paints nothing) and Pattern. Shading patterns and `sh` gradients (Illustrator writes
  gradients as clip + `sh`) become the average colour of 17 samples along the gradient (like SVG
  gradients); a coloured tiling pattern takes the first colour it paints; an uncoloured one the
  colour given with `scn`. CMYK is converted without an ICC profile (`r = (1 − c)(1 − k)`).
- Form XObjects (`Do` with `/Matrix`, `/BBox` as clip, own or inherited resources, decoded once
  and reused), optional content (`/OC` and Illustrator's `/Layer` marked content and Form `/OC`
  entries: layers that are off in the default configuration are skipped; membership
  dictionaries with all four policies).
- Not imported: text (`Tj` etc.; if a page has only text the error says to convert text to
  outlines), images and inline images (skipped safely), annotations, pages after the first.
- Units: PDF points × `/UserUnit` → mm (25.4 / 72). Y is flipped; the crop box (∩ media box)
  top-left is the origin; `/Rotate` 90 / 180 / 270 is applied so the drawing looks like the page.

### Limits and robustness

Input ≤ 128 MB; ≤ 256 MB decompressed in total and ≤ 128 MB per stream; ≤ 20 000 000 content
operators (Form fan-out "bombs" stop here or at the shape limit); Form XObjects and tiling
patterns nested ≤ 32 and never re-entered while active; `q` nesting ≤ 4096; arrays /
dictionaries ≤ 64 deep; reference chains ≤ 32; page tree ≤ 64 deep with cycle detection;
colour spaces and functions ≤ 8 deep; PostScript calculator ≤ 10 000 steps and 1 000 stack
entries; plus the SVG import's 20 000 shapes, 2 000 000 nodes and 10 m drawing size. Every read
is bounds-checked; malformed numbers count as 0; nothing panics (unit tests with hostile inputs
and a deterministic mutation fuzzer: 1 500 mutations per debug run, 20 000 in release).

### Faithfulness and speed (D-47)

- `tests/samples/svg/vector_logo.svg`, `vector_logo.pdf` and `vector_logo.ai` are the same
  self-made artwork (holes, star, auto-satin band, satin / run / bean strokes, fill + stroke,
  gradient, transformed group, text, a hidden element). The PDF imports to exactly the SVG
  import's objects (kinds, satin widths and loop flags, fill angles, run repeats, subpath counts,
  colours) with bounds within 0.01 mm; the `.ai` variant (points, Flate, object stream, xref
  stream, Form XObject, clip + `sh` gradient, hidden layer, artboard clip, private data) too,
  also with `target_width_mm` + `center`.
- A generated "typical logo" (246 objects: 120 curved blobs, half with holes, 60 polygons, 60
  strokes of every width class, 6 gradients; ≈ 4 000 segments; 137 KB Flate PDF) imports to the
  same 246 objects as its SVG within 0.001 mm.
- Release build, Windows desktop: typical logo **48 ms** (SVG of the same artwork: 43 ms);
  `vector_logo.ai` 0.9 ms. Budget: < 300 ms. Run
  `cargo test -p kasnak-svg --release --test pdf_import -- --ignored --nocapture timing`.

## DXF import (IO-03)

`import_dxf` reads ASCII DXF of any version (binary DXF is refused) through the same pipeline.

- Entities: `LINE`, `LWPOLYLINE`, 2-D `POLYLINE` (bulges become circular arcs as Béziers;
  constant widths kept), `CIRCLE`, `ARC`, `ELLIPSE` (also partial), `SPLINE` (de Boor sampling,
  rational weights; fit points when there are no control points), `SOLID` / `TRACE`, `HATCH`
  (polyline boundaries with bulges; line, arc, ellipse and spline edges) and `INSERT` (block base
  point, scale, rotation, column / row arrays; nested ≤ 16; layer-0 entities and BYBLOCK colours
  inherit from the insert). 2-D entities honour an extrusion of (0, 0, −1) (mirrored X). Text,
  dimensions, images, 3-D meshes and invisible entities are skipped.
- Units from `$INSUNITS` (unitless = mm). Y is flipped.
- Colours: true colour (420) > colour index (62) > layer colour; index 7 = black. Layers that
  are off (negative colour) or frozen are skipped.
- Shapes: `HATCH` / `SOLID` → filled areas. Closed contours (closed polylines, circles, closed
  splines and ellipses, and chains of lines / arcs whose ends meet within 0.01 mm) are filled
  areas grouped per layer and colour and split into islands (outer contour + its holes) — unless
  the file has hatches, in which case contours are outlines (the hatch is the fill). Open lines
  are chained end to end and become strokes (hairline → run); polylines with a constant width
  become strokes of that width (satin from 1 mm). Objects are named after their layer (layer
  "0" → automatic names). Sewing order = order in the file.
- Limits: ≤ 64 MB, ≤ 200 000 entities after block expansion, ≤ 2 000 000 expansions, arrays
  ≤ 10 000 copies, plus the shared shape / node / size limits. Covered by unit tests and a
  mutation fuzzer.

## Known gaps

- PDF: only the first page; clip paths are not applied (noted in names); blend modes, soft masks
  and transparency groups are ignored; mesh shadings (types 4–7) use `/Background` or are
  skipped; CMYK and spot alternates without ICC colour management; encrypted files (even with an
  empty user password) are refused; text is never converted to shapes (fonts are not read).
- DXF: no `MTEXT` / `TEXT`, `DIMENSION`, `REGION`, `3DSOLID`; hatch pattern lines are not
  stitched (the hatch area becomes a fill); paper-space entities are skipped.
- Export: the DXF carries no stroke widths or fills (centre lines only); the ACI colour is the
  nearest of an approximate table; opening in third-party programs is a manual check (see above).
