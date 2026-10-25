# Printable reports (`kasnak-report`)

Owner: **io** team. Decisions: PLAN.md D-50 (reports in Rust), D-49 (colorways), D-47 (quality
bar), D-37 (product mock-ups), D-35 / D-31 (thumbnails, `.kas` metadata). Catalogue rows: OU-04,
OU-05, OU-06, OU-07, HO-06, EF-19, CV-21, LB-04.

`kasnak-report` builds PDFs in pure Rust, so Kasnak desktop and Kasnak Web print exactly the same
pages. It compiles for `wasm32-unknown-unknown` (no threads, no file system, no clock).

## Public API

```rust
pub fn report(
    design: &Design,
    pattern: &StitchPattern,   // planned pattern, preferably for req.colorway (threads swapped)
    stats: &ReportStats,       // ReportStats::from_pattern + the engine's own numbers
    req: &ReportRequest,       // JSON = ReportRequest of @kasnak/engine-api
    logo: Option<&[u8]>,       // PNG or JPEG (OU-06)
    mockup: Option<&[u8]>,     // PNG or JPEG product mock-up rendered by the UI (D-37)
) -> Result<Vec<u8>>;

pub fn contact_sheet(entries: &[ContactEntry], options: &ContactOptions) -> Result<Vec<u8>>;

impl ReportStats {
    pub fn from_pattern(design: &Design, pattern: &StitchPattern, colorway: Option<usize>) -> ReportStats;
}
```

Wiring: `Engine::report(&ReportRequest, logo, mockup)` (kasnak-engine) fills the stats and
calls `report`; the desktop library (`HostApi.library.contactSheet`) maps its `LibraryEntry`
list to `ContactEntry` and calls `contact_sheet`. Binary data (`logo`, `mockup_png`,
thumbnails) never travels as JSON: `logo` / `mockup_png` members in the request JSON are ignored.

### `ReportRequest` (serde = TypeScript `ReportRequest`)

| Member | Default | Notes |
|---|---|---|
| `kind` | `worksheet` | `worksheet` · `approval` · `placement` · `hoopings` |
| `colorway` | `null` = main palette | index into `Design::colorways`; out of range = `Error::Invalid` |
| `page` | `a4` | `a4` (210 × 297 mm) · `letter` (8.5 × 11 in) |
| `units` | `mm` | `mm` (thread lengths in m) · `inch` (thread lengths in yd) |
| `language` | `en` | `en` · `tr` (labels; Turkish uses a decimal comma and a thousands dot) |
| `company`, `customer`, `notes` | none | header / meta line / notes panel |
| `sections` | kind defaults | `picture, colors, sequence, stops, fabric, hoop, needles, thread_usage, notes, roster, guides` |

Section defaults: worksheet = all on; approval = picture, colors, notes, guides; placement =
picture (the 1:1 stitches), hoop (outline + template grid), notes, guides; hoopings = picture,
colors, hoop, notes, guides.

### `ReportStats`

| Field | `from_pattern` fills | The engine overrides with |
|---|---|---|
| `width_mm`, `height_mm` | needle-drop bounds | – |
| `stitch_count`, `jump_count`, `trim_count`, `color_changes`, `stops` | pattern counts | – |
| `estimated_seconds` | 0 (line hidden) | `TimeModel` estimate |
| `palette` | `design.colorway_palette(colorway)` | same |
| `block_slots` | palette slot per colour block, by matching block threads | the planner's exact slots |
| `thread_usage` | empty (usage columns hidden) | CO-13 usage per palette slot |
| `machine`, `hoop`, `fabric` | resolved with the D-44 rules (custom profile when selected, else built-in) | the engine's resolution |
| `guides` | empty | guide-object outlines (D-54), design mm |
| `roster` | `None` (the design roster is used) | the resolved roster (D-56) |
| `hoopings` | empty | the hooping plan (D-58), see below |

### `ContactEntry` / `ContactOptions`

`ContactEntry { name, ext, thumbnail: Option<Vec<u8>> (PNG / JPEG, serde-skipped), width_mm,
height_mm, stitch_count, color_count, threads, error }`;
`ContactOptions { page, units, language, title, company, columns (2–6, default 4) }`.

## The reports

All pages share a header (logo up to 36 × 13 mm and company name; report title in the accent
colour; design name; a meta line with customer and colorway) and a footer ("Made with Kasnak ·
name", "Page n of m"). Following pages get a compact "(continued)" header. Tables repeat their
header row after page breaks.

### Worksheet (OU-04, EF-19, CV-21)
- **Picture** (76 mm): realistic render of the chosen colorway on its fabric colour, with
  dimension lines along the stitched area (width below, height on the right).
- **Key facts:** size, stitches, colours ("4 blocks, 3 threads"), colour changes, trims, stops,
  estimated time, total thread (top / bobbin), machine (+ needle count), hoop, fabric.
- **Fabric and stabiliser (EF-19):** backing, topping and hooping advice for the nine built-in
  fabrics in both languages; custom fabrics get advice by underlay strength plus the user's own
  notes; dense designs (> 60 stitches / cm² of the bounding box or > 40 000 stitches) get
  "add a second layer of backing".
- **Colour sequence:** one row per colour block: number, swatch, needle (CO-14; the column only
  appears when needles are assigned), thread name, brand and code (the hex colour when there is
  none), stitches; when every block has its own spool also top and bobbin length and a totals row.
- **Thread usage per spool:** only when a spool sews several blocks (or the sequence is off).
- **Machine stops:** stitch number, the colour that follows, and what to do. `Stop` commands get
  their reason from the design (appliqué: cut out / place fabric / trim fabric; `Stop`
  connectors: planned pause), matched in sewing order when the counts agree, else a generic
  reason. On single-needle machines every colour change is listed too ("Change thread to …").
- **Notes:** the request notes, then the design notes.

A typical design (≤ 6 colours, short notes) fits one A4 page; long sequences continue on more
pages.

### Approval sheet (OU-05, OU-06)
- Logo and company name, customer, colorway.
- Mock-up (86 mm, "On the product") with the design picture (56 mm, with dimensions) beside it,
  or the design picture alone (86 mm); size, stitches, colours and colorway in a 2 × 2 grid.
- **Colours:** the threads of the chosen colorway with brand codes and a note that printed
  colours are approximate.
- **Colour versions:** a small picture of the main palette and of every colorway (up to 10, the
  chosen one outlined) with their thread chips.
- Notes, then the approval panel at the bottom of the page: text, three check boxes (approved /
  approved with the changes noted / not approved) and name, signature and date lines.

### True-size placement print (OU-07, HO-06)
- **Scale:** 1 design mm = 72 / 25.4 pt exactly. The stitches are one form XObject in design
  millimetres drawn with the matrix `[k 0 0 −k e f]`, `k = 72 / 25.4`; page sizes are exact
  (A4 595.2756 × 841.8898 pt, Letter 612 × 792 pt). Tests read the matrix back from the PDF and
  check the ruler coordinates: the error is below 0.001 mm (f32 rounding), far inside the
  0.2 mm budget.
- **Content:** stitch lines in thread colours (light threads darkened so they show on paper),
  dashed design bounds with the size, a "TOP" arrow, the **hoop centre cross** (the machine's
  reference point), the design centre when it is more than 1 mm away from it, the hoop outline
  (rectangle or oval) with a **template grid** (10 mm or 0.5 in) and **alignment marks** on the
  centre lines at the hoop edge.
- **Check ruler:** 50 mm (or 2 in with ⅛ in ticks) with "Before use, check that this ruler
  measures exactly 50 mm"; header "Print at 100 % … turn off fit to page".
- **Tiling:** the drawing area per sheet is the paper minus 10 mm margins and the header /
  ruler / footer bands (A4 portrait 190 × 241 mm). When the design, the hoop and the centre
  cross do not fit, the content is tiled with 12 mm overlaps; portrait or landscape is chosen per
  print (fewest sheets, portrait on a tie) and the content is centred. Each sheet shades its
  overlap bands and carries registration marks (circled crosses) in the middle of every overlap
  band and at band crossings (each mark lies on exactly 2 or 4 sheets), a tile name ("B2 · row 2
  of 3, column 2 of 2") and a mini map of the sheets.

### Guides and team names (K4: D-54, D-56)
- **Guides** (`sections.guides`, default on): `ReportStats::guides` (design mm, filled by the
  engine from `Object::guide` objects) are drawn as thin dashed lines over the worksheet and
  approval pictures (clipped to the picture; dark on light fabric, light on dark fabric) and at
  true size on the placement print. They never enlarge pictures or the placement tiling.
- **Team names** (`sections.roster`, worksheet, default on): `ReportStats::roster`, else the
  design's own roster, as a compact table (number, tick box, one column per roster column) after
  the notes; it continues on more pages with the header row repeated. A roster without rows
  prints nothing.
- Empty guides and no roster leave every report byte-identical to the K3 output (tested against
  the K3 PDFs and by `empty_new_sections_change_nothing`).

### Hooping order sheet (`kind: "hoopings"`, D-58)
`ReportStats::hoopings: Vec<HoopingSheetEntry>` in sewing order:
`HoopingSheetEntry { name, hoop: Option<Hoop>, center (design mm), rotation_deg (clockwise),
stitch_count, threads (colour blocks), estimated_seconds, marks_in, marks_out (design mm),
outlines (parts sewn, design mm), file }`.
- **Hoop map:** the design picture framed to the union of the stitches, every hoop outline and
  every mark (`kasnak_render::render_rgba_framed`), with each hoop (rotated rectangle or oval)
  dashed in its own colour, the parts it sews outlined, registration marks as crosshairs and a
  numbered badge at each hoop centre; guides on top.
- Totals (size, stitches, number of hoopings, time) and the flow "1 Hoop ▸ 2 Sew ▸ 3 Re-hoop
  and align the marks ▸ 4 Repeat for every hooping".
- **Per hooping:** badge, name, hoop and rotation, stitches, colour chips, time, then numbered
  steps: hoop (first) or unhoop and re-hoop as the map shows; align with the registration marks
  sewn earlier, given in the hoop's own frame ("A 39.3 mm left, 30.9 mm up" from the hoop
  centre, same convention as `kasnak_plan::Field::local`); sew the file (name, stitches,
  colours); leave the marks sewn for the next hooping.
- With no hoopings the sheet shows the design and "This design is sewn in one hooping".
- Section defaults: picture, colors, hoop, notes, guides.

### Contact sheet (LB-04)
A grid of thumbnails (default 4 per row) with a format badge, name, size, stitch count, colour
count and up to 16 thread chips; unreadable files show their error, missing or broken thumbnails
a placeholder. Identical images are embedded once.

## Implementation

| Module | Role |
|---|---|
| `pdf` | page layer over `pdf-writer`: mm with a top-left origin, shapes, text, images, forms; writes fonts, images and deflated streams |
| `font` | embedded fonts, measuring, CID encoding, per-document subsets |
| `image` | JPEG pass-through, PNG decoding (8 bit, alpha soft mask, area-average downscale), renders as JPEG |
| `layout` | theme, header / footer, sections, tables with page breaks, swatches, note panels |
| `analysis` | colour blocks, palette slots, stops with reasons, spools, profile resolution, `ReportStats::from_pattern` |
| `advice` | backing / topping / hooping advice (EF-19) |
| `picture` | design pictures (kasnak-render) and dimension lines |
| `worksheet`, `approval`, `placement`, `hoopings`, `contact` | the layouts |

### Fonts
- **Noto Sans Regular 2.015 and Bold 2.008** by the Noto Project Authors / Google, **SIL Open
  Font License 1.1** (no Reserved Font Name); licence text in
  `crates/kasnak-report/assets/fonts/OFL.txt`. Source: the upstream builds vendored by the
  crates.io package `oxifont-bundled` 0.2.2 (name tables `2.015;GOOG;NotoSans-Regular` and
  `2.008;GOOG;NotoSans-Bold`).
- Reduced with `crates/kasnak-report/tools/subset-font.mjs` (node; renumbers glyphs, keeps a
  format 4 cmap, drops layout and hinting tables and glyph instructions) to Basic Latin,
  Latin-1, Latin Extended-A (Turkish ğ Ğ ş Ş ı İ ö ü ç …), Romanian ș ț, quotes, dashes, bullet,
  ellipsis, €, ₺, №, ™ and the arrows / math signs the font has: **24 KB + 26 KB** in the binary.
- Each PDF embeds a subset of only the glyphs it uses (`subsetter`, CID-keyed TrueType,
  Identity-H) plus a ToUnicode map, so text can be searched and copied: 5–8 KB per weight
  before compression. Characters outside the font (CJK, emoji) print as `?`.
- Regenerate: `node crates/kasnak-report/tools/subset-font.mjs <NotoSans-Regular.ttf>
  crates/kasnak-report/assets/fonts/NotoSans-Regular.ttf` (same for Bold), then run the crate
  tests (they check the Turkish coverage).

### Dependencies (all permissive)
`pdf-writer` 0.15 (MIT / Apache-2.0), `subsetter` 0.2 without default features (MIT /
Apache-2.0), `ttf-parser` 0.25 (MIT / Apache-2.0), `miniz_oxide` 0.9 (MIT / Zlib / Apache-2.0),
`png` 0.18 (MIT / Apache-2.0); `serde_json` as a dev-dependency.

### Robustness
Logos, mock-ups and thumbnails are untrusted: at most 40 MB of input and 192 MB of decoded PNG,
PNG / JPEG only (`Error::Invalid` otherwise); JPEG headers are bounds-checked; huge PNGs are
downscaled (logo 800 px, mock-up 1800 px, thumbnails 600 px). NaN or absurd stitch coordinates
are skipped, empty designs give valid one-page reports, unknown palette slots fall back to the
pattern's threads. The output is deterministic (no creation date).

## Needle-drop bounds (renders, thumbnails, `.kas` metadata)

`kasnak_render::needle_bounds(pattern)` = the bounds of every valid `Stitch` command up to the
first `End`. Jumps never count, including the moves to a design start / end point (SQ-11), so
renders (`render_png` / `render_rgba`, also with `show_jumps`), the 512 px OS thumbnail and the
`.kas` metadata size (`KasMetadata::from_pattern`, same rule implemented in kasnak-file) all
frame the stitched area only; shown jump lines that leave the frame are clipped. Designs without
anchors render exactly as before (their jumps start and end on needle drops). Regression tests:
`far_anchors_do_not_change_renders_or_thumbnails`, `needle_bounds_ignore_jumps_and_anchors`
(kasnak-render) and `metadata_and_thumbnail_ignore_anchor_moves` (kasnak-file).

`kasnak_render::render_rgba_framed(pattern, options, frame)` fits the union of the needle drops
and a given frame (the hoop map uses it); `render_rgba` is unchanged.

`kasnak_render::RenderOptions` also has `colorway: Option<usize>` (serde default `None`): the
renderer draws the pattern it is given; the engine reads the field and passes the colorway
pattern.

## Performance and sizes (release build, 50 830-stitch 4-colour test design, Windows)

| Report | Time | PDF |
|---|---|---|
| Worksheet (A4, picture 76 mm at 200 dpi) | 240–265 ms | 173 KB |
| Approval (no mock-up, 3 colour versions) | 340 ms | 220 KB |
| Placement (one sheet, vector stitches) | 30 ms | 85 KB |
| Hooping order sheet (3 hoopings, guides) | 122 ms | 79 KB |

Most of the time is the realistic stitch render; colour-version previews are drawn flat
(shading is invisible at that size). A 20 000-stitch worksheet is about 175 KB, a one-sheet
placement print of 6 000 stitches 31 KB, a 23-design contact sheet 180 KB. The D-47 budget (< 500 ms for 50k stitches) is
asserted by `fifty_thousand_stitches_in_time` in release builds.

## Known gaps
- No kerning or complex-script shaping; characters outside Latin / Latin Extended-A print as `?`.
- Stop reasons are matched from the design's appliqués and `Stop` connectors in sewing order;
  when the counts disagree (e.g. imported stitches with stops) the reason is generic.
- No print date on the PDF (no clock in wasm); the approval sheet has a date line to fill in.
- The placement print draws stitches, not object outlines.

## Appliqué fabric in pictures (AP-07)
`ReportStats::fabrics: Vec<kasnak_render::FabricRegion>` (never in JSON; the engine fills it with
`Engine::applique_fabrics()`) is drawn under the stitches of every design picture (worksheet,
approval sheet and its colour versions, hoop map); the placement print stays vector stitches only.
The fabric module of `kasnak-render` (`render_rgba_with_fabrics`, `render_png_with_fabrics`,
`render_thumbnail_jpeg_with_fabrics`) fills each region after the background: even-odd scanline
coverage with 4 sub-rows, a 0.08 mm soft edge, a 0.3 mm shadow offset 0.12 / 0.18 mm, a darker rim,
a plain-weave texture on plain colours (0.5 mm yarns, fading out below 2 px per yarn) and photos
tiled every 40 mm from their centre square (`FABRIC_TILE_MM`, as on the canvas). Without regions
every picture is byte-identical (checked against the saved K3 / K4 PNGs and PDFs). Cost: about
2 ms for three patches in a 600 px report picture, about 25 ms at 1400 × 1000 px.
