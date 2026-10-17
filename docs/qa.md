# QA report — engine side

Owner: **qa** (wave 2). Scope: stitch quality, machine formats, robustness and performance of the
engine chain, driven through the `kasnak` CLI (release build). The desktop/web UI is covered by
`docs/qa-app.md`.

| | |
|---|---|
| Date | 2026-10-17 |
| Build | `cargo build --release -p kasnak-cli` (engine crates as of `fda258a`; no engine-crate changes after `8c4af41`) |
| Binary | `target-qa/release/kasnak.exe` (Windows 11) |
| Tools | Node 24 scripts in `tests/qa/` (independent JEF/DST/EXP/PES decoders, rasteriser, CIEDE2000), ffmpeg for crops |

All scripts are standalone (no workspace crate): they write designs, call the CLI and analyse the
machine files with QA's own decoders (written from `docs/formats/*.md`, no code shared with
`kasnak-formats`, so they double as a second opinion). Scratch output goes to `target-qa/out/`.

## How to run

```sh
node tests/qa/gen_designs.js          # writes tests/qa/designs/*.kas (legacy v0 bare-JSON .kas)
node tests/qa/gen_validation.js       # validation-rule designs (val_*.kas)
node tests/qa/run_designs.js [regex]  # stitch + info + JEF decode + 2400 px previews + outside check
node tests/qa/sweep_outside.js        # concave shapes x stitch types x angles: needle drops outside
node tests/qa/shape_coverage.js       # area covered by thread for single-object designs
node tests/qa/coverage.js <img> <jef> # auto-digitize: source foreground vs stitched coverage
node tests/qa/formats_roundtrip.js    # every format, info, every-to-every convert, header checks
node tests/qa/robustness.js           # ~800 hostile inputs (QA_SKIP=svg,machine,headers to skip parts)
node tests/qa/perf.js                 # 100k-stitch design end to end
node tests/qa/checks.js               # PASS/FAIL regression checks for the bug list below
node tests/qa/view.js f.jef out.png x0 y0 x1 y1 [px/mm] [seq|block]   # zoomed render, sequence colours
```

`view.js` draws stitches in sewing order with a blue→red hue (later on top), jumps dashed, trims as
X — this is how travel on top, underlay and sewing order were inspected.

Repro inputs for the bugs are in `tests/qa/inputs/` and `tests/qa/designs/`.

## Test matrix

| Area | Inputs | How checked | Result |
|---|---|---|---|
| Tatami fill | rect with 2 holes, disc with 9 holes, 100×3 bars at 0/45/90°, sliver, 1 mm / 2 mm / 3 mm tiny, 150 mm disc, 150 mm square, comb, Bezier ellipse; sweep: L, C, U, star, comb, zigzag, ring, frame, spiral arm × 0/30/45/90/135° × cotton/knit | needle drops outside shape (tol. pull comp + 0.3 mm), uncovered area (0.1 mm grid, thread radius 0.25), uncovered non-row travel, trims, zoomed sequence renders | rows, density (0.4), pull comp, stagger, coverage OK (0 mm² uncovered on all fills); **B2** underlay outside, **B7** internal trims |
| Satin lines | S curve, r 2.5 arc, 90/60/30° corners, widths 1/3/6/9 | renders, stitch length, pile-ups (drops within 0.3 mm), widths from bounds | OK: width = w + 2·0.2; split satin ≤ 4.8 mm at w 9; ≤ 5 drops in 0.3 mm (locks) |
| Satin border loops (`centre_line`) | circle (polygon + Bezier), r 3 circle, rect, star | seam crops, corner crops, stitch count vs length | OK: seam clean, no overlap/gap, corners fan |
| Auto satin (closed) | ring, crescent, Y, 50×5, 50×12, 20 mm square, column with rails, A/E letter outlines | renders, coverage, max stitch | ring/crescent/rect OK; **B4** branched shapes stitched lengthwise |
| Contour / spiral | circle spiral, outward, ring (concentric), star | ring radii clustering, coverage | spiral OK; **B3** gap at medial line |
| Applique | circle, star | stage radii between stops, trims before stops | OK: placement r 25, tack-down 23.5–25, cover 23.4–26.6, trim + stop per stage |
| Run / bean / manual | spiral, bean star, manual points | stats | OK |
| Underlay / fabric | woven-cotton, knit, felt, leather | stitch counts, widths | OK (knit: +pull comp, ×1.1 spacing, strong underlay) |
| Planning | border before fill, fill + border, same colour spread, alternating colours, travel 1.5/1.8 mm | trims, colour blocks, travel | OK; `too_many_color_changes` raised correctly |
| Lettering | both fonts at 5/8/12/25 mm, arc cw/ccw, circle, multi-line, weight 2, Turkish, every glyph A–Z a–z 0–9 ğşçöüİ at 10 mm, Arial | trims per glyph, renders, centring, short stitches | glyph shapes/accents OK; **B6** trims, **B8** short stitch, **B9** not centred |
| Auto-digitize | all 10 `tests/samples/images/*` | objects, colours, trims, coverage vs source foreground | badge/heart/circles 0 % uncovered, logo 1.5 % (rim only); **B10** outline halo |
| SVG import | all 8 `tests/samples/svg/*` + 23 hostile SVGs | stats, renders, sizes vs declared units | OK: units (in/mm/px), holes, strokes→satin/ring, limits enforced |
| Validation | 10 `val_*.kas` designs | expected codes | all 10 rules fire as documented; no false positive on fill + border |
| Machine formats | 6 designs × DST/EXP/JEF/PES/VP3 + every-to-every convert + samples | `info --json` vs design, QA decoders, header fields | stitch counts, sizes, colour changes, centre identical everywhere; headers consistent (below) |
| Robustness | ~800 cases: truncated / bit-flipped / random machine files (all 5 formats), absurd header fields, 1M-record DST, hostile SVG (entity/use bombs, 5000-deep nesting, NaN, 1e300, 25k shapes), odd text (empty, emoji, CJK, RTL, 10 001 chars, height 0…1e300), digitize odd images, absurd `.kas` params | exit code ∈ {0,1,2}, no `panicked`, 60–120 s timeouts | **no panic, no crash**; 2 hangs → **B1**, **B5** |
| Performance | 100,161-stitch design (338 objects, 5 colours) | wall clock per CLI command | OK (below) |

## Bugs found

Severity: blocker / major / minor. Each has a PASS/FAIL check in `tests/qa/checks.js`.

**B1 — blocker — stitch: generation on self-intersecting closed paths explodes (hang).**
`kasnak info tests/qa/inputs/satin_selfintersect_400.kas` (auto satin, 400-vertex scribble) was
still running after 15 min (killed); 200 vertices take 25 s, 100 vertices 0.45 s, a non-self-intersecting 400-vertex
blob 0.4 s. Fill: 1000 vertices 15 s (`fill_selfintersect_1000.kas`); contour: 3000 vertices 42 s
(`contour_selfintersect_3000.kas`); SVG import of `svg_selfintersect_10000.svg` > 2 min. Expected:
any closed shape generates in < 1 s (or fails with an error); a freehand closed scribble with
satin freezes regeneration (no cancellation; web worker never returns).

**B2 — major — stitch: fill underlay travel leaves concave shapes.** `kasnak stitch
tests/qa/inputs/fill_L_underlay_outside.kas -o L.jef`: the tatami-underlay connection cuts the inner
corner of the L; needle drop at (−9.3, 4.5) is 0.7 mm outside the shape. `tests/qa/designs/fill_comb.kas`
(angle 0): underlay travel runs down the gaps between the teeth, drops up to 1.8 mm outside
(−33.3, −4.5), on bare fabric (never covered by the top rows). Expected: underlay travel inside the
inset shape.

**B3 — major — stitch: concentric contour leaves a gap where the inward and outward rings meet.**
`tests/qa/inputs/contour_ring_gap.kas` (ring r 20 / hole r 8, `spiral` off): ring radii …13.2,
13.6, **14.4**, 14.8… — the 14.0 ring is missing, 0.81 mm gap vs 0.4 spacing; a white ring is
visible in the render. Hole r 8.1/8.2/8.3 → gaps 0.72/0.62/0.51 mm. Expected ≤ spacing (add a centre
ring or redistribute).

**B4 — major — stitch (+ text): auto satin on branched closed shapes stitches arms lengthwise.**
`tests/qa/designs/auto_satin_letters_AE.kas`: the E middle arm and the A crossbar are sewn with
6.5–7 mm stitches *along* the arm (scan satin), 11 such stitches. With `kasnak text "KAsnEk 8"
--font Arial --height 20` (default `--stitch auto` → auto satin) the same happens to E and k, and
Arial "A" (one hole) becomes a ring column whose legs are long fans from the counter corners.
Documented as a stitch gap, but text routes every system-font glyph ≤ 6 mm stroke into it, so
ordinary system-font lettering looks broken. Expected: per-branch columns, or text/auto-satin fall
back to fill for shapes that are not one column.

**B5 — major — io (kasnak-render): rendering time explodes for designs with tiny extents.**
`kasnak preview tests/qa/inputs/tiny_extent_2k.dst -o t.png` (2,000 stitches within 0.2 mm): 31–35 s
realistic, 11 s flat; 20,000 such stitches > 2 min. `convert` of the 20k file to `.kas` takes
27.6 s (thumbnail). The scale has no cap, so every stitch is painted with a brush wider than the
image. Same machine-file size spread over 100 mm: 1M stitches in 0.7 s. Expected: cap px/mm (or
brush radius) so render time depends on stitch count only.

**B6 — major — text (+ plan): lettering produces ~2 trims per glyph.** `kasnak text "Kasnak Ağaç
2026" -o t.jef --height 8` → 29 trims for 14 glyphs (12 mm: 23, 25 mm: 29). Single glyphs at 10 mm
(internal trims): E 3, M 3, W 3, ü 3, A 2, B 2, H 2, K 2, ğ 2, ö 2 (kasnak-sans). Each trim adds
2 lock groups and ≈ 6 s on a home machine, or a jump thread to cut by hand on machines without a
trimmer. Expected: strokes of one glyph connected by hidden travel under later strokes; ≤ 1 trim
per gap between letters.

**B7 — minor — stitch: avoidable internal trims in simple fills.**
`tests/qa/inputs/fill_star_internal_trims.kas` (5-point star, 45°): 2 internal trims (30/90/135°: 1).
Disc with 9 holes: 10 internal trims (`tests/qa/designs/fill_9holes.kas`); comb 4–5; zigzag band
3–5; digitized badge star + disc 4. Expected: travel under unsewn rows (0 trims for a star).

**B8 — minor — plan: tie-in lock overshoots the first needle point → 0.1–0.2 mm backward stitch.**
`kasnak text "Kasnak Ağaç 2026" -o t5.jef --height 5`, then `kasnak info t5.jef` →
`stitch_too_short: 2 stitches shorter than 0.3 mm (shortest 0.10 mm)`. Stream: entry (10,−0.4),
lock A (9.9, 0.2), entry, A, then the object's first point (10, 0.2) 0.1 mm *behind* A. The 0.7 mm
lock walks past a first segment shorter than the lock and the object resumes at its first point.
`kasnak info` on the design itself shows no warning (validation checks object stitches, not the
planned stream). Expected: resume after the lock point, or shorten the lock.

**B9 — minor — engine (CLI `text`): lettering is not centred in the hoop.** `kasnak text "Anna" -o
anna.dst --height 20` → DST header +Y 201 / −Y 5: the whole name is above the hoop centre (centre
y −9.8 mm); machines that start at the origin sew it 10 mm high. `digitize` and SVG import centre
their output. Expected: centre the text bounds on (0,0).

**B10 — minor — image: dark outlines become a centre-line run with the fill showing outside it.**
`kasnak digitize tests/samples/images/cartoon_face.png -o face.jef`: the 1 mm black face outline
becomes one bean run on its centre line; the yellow fill grows "fully under run lines" to the
outline's outer edge, so a 0.3 mm yellow rim shows outside the black line (fill min x −39.8 vs
outline −39.5 at y≈0); at the 45° tangents the fill stops short and the outer half of the outline
area is bare (1.8 mm² each). Expected: the fill extends only to the line's centre (+ overlap) when
the line borders the background.

**B11 — minor — engine: importing a machine file replaces thread name/brand/code when the colour
equals a default-palette colour.** `kasnak stitch tests/qa/inputs/vp3_thread_names.kas -o n.vp3`
(threads Isacord 1902 "Poppy" #c8102e, Isacord 3810 "Cobalt" #0047ab), then `kasnak info n.vp3
--json` → "Red" and "Royal Blue", no brand/code; `convert n.vp3 n.kas` gives the same plus the 10
unused default threads in the palette. The VP3 bytes do contain Poppy/Isacord/1902 (machine→machine
`convert` keeps them); a non-default colour (#123456) keeps its metadata. Cause: the import merges
file threads into the new design's default palette by colour. Expected: imported threads keep their
data (start from an empty palette or merge by full thread equality).

## Verified OK

- **Formats:** for 6 designs (2–6 colours, 150 mm disc, 42-trim arc text, applique with 2 stops,
  open spiral) all five formats read back with identical stitch count, colour changes, width/height
  (±0.1 mm) and centre; every format-to-format `convert` keeps stitch count, colours and size.
  DST: all records have valid control bits, `ST` = record count, `CO`, `+X/-X/+Y/-Y`, `AX/AY` match
  the stream, label = first 8 chars of the design name, trims = 3 cancelling jumps. JEF: header
  length field = records, extents match, hoop code smallest that fits (50/110/126/200), palette
  indices per slot, stops = repeated index. PES: `#PES0001`, PEC label, colour count, palette
  indices, width/height, graphics offset = end of stitch data, short ≤ 63, long ≤ 2047. VP3: stitch
  count field, extents, block RGB and thread name/brand/code bytes exact (but see B11 on import). Palette matching (JEF/PEC) equals an independent
  CIEDE2000 ranking. >255 colours to PES fails with a clear error.
- **Robustness:** no panic or crash in ~800 hostile inputs; clear `error:` messages and exit 1/2;
  entity and `<use>` bombs, 5000-deep nesting, 25k shapes, 1e9 mm SVG, 60000² PNG header, 10 001
  chars, absurd/negative/NaN parameters (clamped), 1M-record DST (info 0.2 s, convert OK).
- **Validation:** all 10 rules (`density_too_high`, `tiny_object`, `outside_hoop`, `hoop_too_small`,
  `satin_too_wide`, `thread_out_of_range`, `stitch_too_short`, `too_many_color_changes`,
  `object_failed`, unknown ids) fire on purpose-built designs; no false positive on fill + border.
- **Stitch basics:** fill row spacing 0.4, pull comp at row ends, no uncovered area in any fill,
  satin width = w + 2·pull comp, split satin at > 7 mm, max stitch 7 mm everywhere, satin loop seam,
  applique stages, underlay per §6.6 (stitch counts match), fabric profiles change spacing/pull comp.
- **Performance** (release, Windows, process start included): 100,161 stitches / 338 objects:
  `info` 0.22 s, `stitch` → DST/VP3/PES/JEF/EXP 0.22 s each, `.kas` save 0.83 s, 2400 px preview
  0.93 s realistic / 0.52 s flat, `convert` 26 ms. Auto-digitize 0.19–1.3 s per sample image.

## Known gaps confirmed (documented, not filed)

- VP3 and EXP store no trims: the 42-trim arc text reads back with 1 trim (end) from VP3/EXP. VP3 on
  the Pfaff relies on the machine cutting jump stitches — still to verify on the machine.
- DST/EXP cannot distinguish stop from colour change; imported stops become colour changes to a copy
  of the thread (`info` on JEF/PES/VP3 also reports them as colour changes).
- Fill/satin entry and exit are chosen per object without the neighbours (adjacent same-colour
  squares 0.5 mm apart still get a trim + 20 mm jump: `plan_same_color_spread.kas`).
- White details inside a logo are removed with the background (`complex_logo.png`).

## Observations for the PM (not bugs)

- **Satin density (D-26):** with spacing = zig-to-zag advance, same-side needle points are 0.8 mm
  apart; the realistic preview of 3 mm satin and of 8 mm lettering shows fabric between stitches.
  Ink/Stitch's default is 0.4 mm peak-to-peak (twice as dense). Worth an early sew-out.
- JEF/PEC palette matching follows CIEDE2000 as specified, which maps `#c8102e` red → Janome "Dark
  Brown" and `#0047ab` blue → PEC "Peacock Blue" (a dull teal) on the machine screen.
- The PES hoop field is 1 (130×180) for designs that do not fit it (e.g. 150 mm).
