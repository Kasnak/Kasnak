# Lettering (`kasnak-text`)

Owner: text team. Code: `crates/kasnak-text`. Plan: `PLAN.md` §4.4, §6.6, §6.11.

`kasnak-text` turns a `Shape::Text` object into ordinary embroidery objects that
`kasnak-stitch` sews. It never produces stitches itself.

```rust
pub fn expand_text(object: &Object) -> Result<Vec<Object>>;   // frozen
pub fn system_font_families() -> Vec<String>;                 // frozen, empty on wasm32
pub fn builtin_font_names() -> Vec<String>;                   // frozen (wave 1), default first
pub fn builtin_font_chars(name: &str) -> Option<Vec<char>>;   // addition: coverage for UI pickers
// Tuning constants (public, documented in the crate):
// SATIN_WIDTH_RATIO, MAX_SATIN_WIDTH_RATIO, MIN/MAX_SATIN_WIDTH_MM, TINY_STROKE_TEXT_MM,
// TINY_OUTLINE_TEXT_MM, AUTO_SATIN_MAX_WIDTH_MM, GLYPH_FILL_ANGLE_DEG, MAX_TEXT_CHARS
```

## Output contract

- Objects are in the text object's **local** coordinates (mm, Y down) and copy its `thread`,
  `locks`, `visible` flag and `transform` (the generator applies the transform), and its
  `underlay` — except that `Underlay::Auto` on built-in satin strokes is resolved to the
  lettering underlay (see "Sewing route").
- Fresh ids, names `Text "A"` (the source cluster, e.g. `Text "fi"` for a ligature). Hidden
  travel runs are named `Text "A" (travel)` (`TRAVEL_SUFFIX`): running stitch 1.5 mm,
  `Underlay::None`, `tie_in`/`tie_off` off.
- Order = sewing order: line by line, glyph by glyph in visual order; inside a built-in glyph
  the routed order (see "Sewing route").
- Empty / white-space text → `Ok(vec![])` (even if the font cannot be resolved).
- Errors (`kasnak_core::Error`): not a text object, height outside (0, 2000] mm, weight
  outside (0, 10], non-finite spacing, more than 10 000 characters, invalid baseline
  (radius ≤ 0, empty path, a line that does not fit inside a circle), unknown built-in font,
  system font not installed, system fonts on the web (`Unsupported`), embedded fonts
  (`Unsupported`, not implemented yet). Nothing panics on bad input.

## Built-in stroke font `kasnak-sans`

Original design (GPL like the rest of Kasnak; no third-party font data). A single-line
("centre-line") geometric sans in the spirit of classic embroidery satin lettering.

### Grid and metrics (font units, Y up, baseline 0)

| metric | value | notes |
|---|---|---|
| cap height | 700 | `height_mm` maps to the **stitched** cap height |
| x-height | 500 | visible x-height ≈ 0.75 of the caps at normal weight |
| ascender / descender | 740 / −220 | |
| overshoot | 10 | round letters |
| accent zones | 680 (lowercase), 860 (caps, ×0.85 flatter) | |
| reference stroke | 105 units | default satin width relative to the skeleton |

Construction: O/C/G/Q share one ellipse; bowls of a b d g p q are one ellipse (rx 230,
ry 260) cut by the stem at ±40°; n m h u share one arch construction; s is the S mapped
by an affine transform; ¿ ¡ are rotated ? !. Sharp corners are always split into separate
strokes so each satin column has a smooth centre line. Digits are tabular (560).

Coverage (≈250 glyphs): printable ASCII; Turkish ç Ç ğ Ğ ı İ ö Ö ş Ş ü Ü; Latin-1 letters
(àáâãäå ç èéêë ìíîï ñ òóôõö ø ùúûü ýÿ ß and capitals, Ÿ); Latin Extended-A letters that are a
base plus an accent (ā ă ć ĉ ċ č ē ĕ ė ě ĝ ġ Ĥ ĩ ī ĭ ĵ ń ň ō ŏ ő ŕ ř ś ŝ š ũ ū ŭ ů ű ŵ ŷ ź ż ž and
capitals); dotless ı ȷ; € £ ₺ ° · • … – — ‘ ’ ‚ “ ” „ « » ‹ › ¡ ¿. Unicode combining accents
(U+0300 block: grave, acute, circumflex, tilde, macron, breve, dot, diaeresis, ring, double
acute, caron, cedilla) attach to the previous letter (`e` + U+0301 = `é`; `i` loses its dot
under an accent). Not covered (drawn as an empty box): Æ æ Œ œ Ð ð Þ þ ł đ ď ť ľ ķ ģ ą ę ţ,
© ® and everything else. Control and zero-width characters are ignored; tab = 4 spaces.

Accented letters are composed at font build time (base strokes + mark strokes). Each mark
is inserted into the base's stroke sequence where it adds the least pen-up travel.

### Authoring language (`builtin/dsl.rs`)

`M x y`, `L x y…`, `H x`, `V y`, `Q`, `C`, `A cx cy rx ry a0 a1` (elliptical arc in degrees,
counter-clockwise when a1 > a0), `X s e` (explicit end extensions), `;` ends a stroke.

### End extensions (joints)

A satin column built on a centre line ends with a flat cut at the end point. To make
columns meet cleanly and stems stop exactly on the baseline / cap line, every stroke end
gets an extension (fraction of the stroke width `w`), computed once when the font is built:

| end | extension |
|---|---|
| free straight end | `w/2` (square cap) |
| free curved end (terminal of c, s, j…) | 0 (radial cut) |
| lies on another stroke's body (T-junction) | 0 (the other column covers it) |
| corner, exactly one stroke horizontal/vertical | that one `w/2`, the other 0 (the square covers it) |
| corner, both axis-aligned or obtuse | mitre `0.5 / tan(φ/2)` (≤ `w/2`) |
| acute vertex between diagonals (A V W M) | bevel `0.5 (1 − sin(φ/2)) / cos(φ/2)` |
| 3+ ends at one point (Y) | axis-aligned ends `w/2`, others 0 |
| nearly straight continuation (φ ≥ 150°) | mitre (≈ 0) |

Closed loops (O, 0, %, °, rings) are emitted as **closed** paths without end extensions:
satin with `SatinParams::centre_line = true` (a seamless border loop, stitch team), or a
closed run in running-stitch mode. Every other stroke is an open path whose ends are apart
(`kasnak-stitch` would treat an open path with touching ends as closed).

### Sewing route (stroke order, direction, hidden travel)

Goal: no trims inside a connected letter, at most one per detached part (accent, dot).

- **Where a column ends.** Built-in satin strokes get the lettering underlay when the text's
  underlay is `Auto`: centre run (w < 1.5 mm), centre run + edge run (≤ 4 mm), centre run +
  edge run + double zig-zag (wider). Each starts on the centre line at the stroke start and
  the column comes **back** to its start (`Parity::Return`). Explicit underlay is kept; its
  parity follows `kasnak-stitch` (each centre run / zig-zag / tatami pass flips the end,
  then the top stitches flip once more). Runs end at the far end (`Parity::Far`); loops
  always return.
- **Network.** Stroke centre lines form a graph: nodes at stroke ends, at T-junctions (an
  end on another stroke's body) and at crossings.
- **Search** (`builtin/route.rs`, cached per glyph and parity): an exact dynamic programme
  over (sewn set, last stroke, direction) minimises `1000 × jumps + 0.5 × travel length +`
  small preferences for entering bottom-left and leaving bottom-right. Between strokes the
  pen may travel along the centre lines of strokes **not sewn yet** (Dijkstra restricted to
  them), so the later satin covers the travel. If that still needs more pen-up moves than
  the glyph has separate parts minus one (an `H` of returning columns cannot be sewn in one
  go), the strokes are split at junctions/crossings and routed again (exactly for ≤ 9
  pieces, plus a depth-first walk that needs exactly one jump per part); the best route wins.
- **Output.** Travel becomes a small Run object between the strokes; where two strokes
  meet directly, a short connector run joins their extended ends through the shared node
  (under the next stroke). Inside a connected glyph every object starts where the
  previous one left the needle (up to the satin's rail offset, see below).
- Running-stitch mode: consecutive touching runs are merged into one path.
- Cedillas are snapped onto the lowest stroke of their letter so ç/ş are one part.

Measured (`kasnak-stitch` + `kasnak-plan` like `kasnak_engine::generate_object`, default
machine/fabric, inner trims): "Kasnak Ağaç 2026" 28 → 14 trims at 8–25 mm (13 letter gaps +
the breve of ğ); single glyphs at 10 mm before → after: E 3→0, M 3→0, W 3→0, ü 3→0, A 2→0,
B 2→0, H 2→0, K 2→0, ö 2→2 (two dots), ğ 2→1.

### Size, weight and stitch choice

- Satin width `w = clamp(min(0.13 · h · weight, 0.18 · h), 1.0, 7.0)` mm.
  The 18 % cap keeps counters open: weights above ≈ 1.4 stop getting bolder.
- The skeleton is scaled to `h − w` and shifted by `w/2`, so the **outer** edges of the
  stitched letters span exactly `h` (stems reach baseline and cap line through their
  `w/2` end extensions). Advances grow by `w`, so the gaps between letters stay constant.
- Accents above letters are raised by `max(0, w_units − 105)` so heavy weights never merge
  dots and accents into the letter.
- `glyph_stitch`:
  - `auto`: satin; running stitch when `h < 5 mm` (bean, `repeats: 3`, unless weight < 0.9);
  - `satin`: satin;
  - `fill`: satin (a stroke font has no areas to fill);
  - `run`: running stitch, bean (`repeats: 3`) when weight > 1.2.
- Satin objects: `Shape::Path` + `StitchKind::Satin(SatinParams { width: w, ..default })`
  (default spacing 0.4, pull comp 0.2; `centre_line` for closed loops).
- Running stitch: length `clamp(0.15 · h, 1.0, 2.5)` mm; touching strokes of a glyph are
  merged into one path; strokes shorter than 0.6 mm (dots) are lengthened to 0.6 mm.
- Underlay: see "Sewing route" (centre run below 1.5 mm matches §6.6 "lettering < 6 mm:
  centre run only").

### Kerning

Pair kerning in font units (A/V/W/Y/T/L/F/P/R/K/O against each other, lowercase and
punctuation). Accented letters kern like their base (`Á` like `A`).

## Second built-in style `kasnak-block`

A squared monoline with rounded corners ("techno" / sports look), also original work.
It is built from the kasnak-sans glyph set (`sans::glyphs`) with the letters and digits
replaced, then finished by the shared `sans::finish` (accented letters, kerning, box), so
coverage, metrics, accents and all rules above are identical. Rounds are rounded
rectangles: corner radius 140 (capitals), 110 (lowercase), 130 (digits) — all well above
half the reference stroke so the inner satin rail never folds. Double-storey `a`, squared
`m n h u`, arched `8`. Diagonal letters (K M N V W X Y Z k v w x y z), 1 4 7 and most
punctuation keep the kasnak-sans shapes; `$ Ø ø` are rebuilt from the block letters.

## System fonts (desktop)

- Discovery: `fontdb::Database::load_system_fonts()` once per process (`OnceLock`);
  families sorted case-insensitively and de-duplicated; names starting with `.` skipped.
- Resolution: family matched exactly, then case-insensitively; CSS-style best match for
  bold (700) / italic. Italic requested but missing → synthetic slant (shear tan 12°).
  Bold requested but missing → regular face (no synthetic bold; use `weight`).
- Font bytes are read once per (family, bold, italic) and cached (`Mutex<HashMap>`);
  faces are parsed from the cached bytes on every call (cheap).
- Shaping: `rustybuzz` (GSUB/GPOS: kerning, ligatures, marks, RTL in visual order).
  Clusters give the object names; letter spacing is added between clusters only.
- Outlines → closed `Shape::Path` (one object per glyph, holes as extra subpaths, quadratic
  curves converted to cubics), Y flipped, scaled so the font's **cap height** (OS/2, else
  the height of `H`, else 70 % of the em) equals `height_mm`.
- `glyph_stitch`:
  - `auto`: `h < 4 mm` → `Run` along the outline; `Satin` (closed path = auto satin,
    stitch team) only for **simple columns**: estimated stroke width
    `2 · area / perimeter ≤ 6 mm` and every part either a stroke without branches
    (`kasnak_geom::skeleton`: two ends, no junction — l I C S L V N…) or a plain ring (one
    hole, skeleton a single cycle — o O 0 D); parts without a skeleton (dots) are fine.
    Everything else (A E K T a e k B 8, more than one hole, wide strokes) → `Fill` (tatami),
    because auto satin cannot follow branches;
  - `satin` / `fill` / `run`: as requested (explicit satin is honoured even on branches).
- Fill angle 45° relative to the glyph (rotated with the glyph on curved baselines), or
  `TextSpec::angle_deg` when set (see "Stitch angle").
- `weight`: pull compensation `clamp(0.2 + 0.3 · (weight − 1), 0, 1)` mm for satin and fill;
  weight > 1 adds a running-stitch outline object after each fill glyph; run → bean when
  weight > 1.2.
- `FontRef::Embedded` → `Error::Unsupported` for now. The outline module only needs font
  bytes and compiles on every target, so embedded fonts (desktop and web) are a small step
  once the design asset API exists.
- Fonts are only read locally; nothing is bundled or redistributed.

## Layout

Common to both font kinds (`layout.rs`); glyph geometry arrives in glyph-local mm
(origin = pen on the baseline).

- Lines: split at `\n` (`\r` ignored). Line `i` is offset by `i · line_spacing · h`
  "down" in the glyph frame (empty lines count).
- Pen: `x_{k+1} = x_k + advance_k (+ letter_spacing between clusters)`; line width excludes
  trailing spacing. `align`: start at 0 / −W/2 / −W, so the first line's baseline anchor is
  the origin and centred text is centred on x = 0.
- Each glyph is placed rigidly with its baseline centre at arc length `u = pen + adv/2`:
  `T = translate(−adv/2, 0) · rotate(θ) · translate(P)`.

| baseline | P(u), θ for line offset d | notes |
|---|---|---|
| straight | (u, d), 0 | |
| arc, clockwise | centre (0, r); r' = r − d; φ = u/r'; P = (r' sin φ, r − r' cos φ); θ = φ | text on top, reads clockwise, glyphs point outwards; origin = top of the arc |
| arc, counter-clockwise | centre (0, −r); r' = r + d; φ = u/r'; P = (r' sin φ, −r + r' cos φ); θ = −φ | text along the bottom, reads left to right, glyph tops towards the centre |
| circle | centre = origin; r' = r − d; P = (r' sin φ, −r' cos φ); θ = φ | centred text is centred at 12 o'clock, reads clockwise |
| path | first non-empty subpath flattened (0.02 mm); P = point at `anchor + u` + normal·d; θ = chord direction across the glyph advance | anchor 0 / L/2 / L for left / center / right; closed paths wrap, open paths extend along their end segments |

`radius` is the baseline radius in every case. Lines that would have a radius ≤ 0 are an
error.

## Stitch angle (`TextSpec::angle_deg`)

Same convention as `FillParams::angle_deg`: degrees, 0 = horizontal, clockwise on screen
positive; it is the direction of the stitches (fill rows / satin stitches). The angle is
measured **in each glyph's own frame**, so on arc, circle and path baselines it turns with
the glyph: the object angle is `a + θ` (θ = glyph rotation from the table above, in degrees).

| `angle_deg` | fill glyphs (system fonts) | satin glyphs (built-in strokes and outline satin) | run glyphs |
|---|---|---|---|
| `None` (default) | rows at 45° + θ, normalised to (−180, 180] (unchanged behaviour) | `SatinParams::angle_deg = None`: automatic, stitches turn with each column | unchanged |
| `Some(a)` | rows at `a + θ` | `SatinParams::angle_deg = Some(a + θ)`: fixed-angle satin | unchanged (no angle) |

With `Some(a)` the angles are normalised to [0, 180) (a stitch direction repeats every half
turn). A non-finite angle is an `Error::Invalid`. Fixed-angle satin itself is generated by
`kasnak-stitch`.

## Specimen / visual review

`cargo run -p kasnak-text --example specimen [font] [out.svg]` writes an SVG sheet (default
`$CARGO_TARGET_DIR/specimen.svg`) with every glyph at 16 mm (satin drawn at its column width
with the computed end extensions, centre lines in red), sample sentences in English and
Turkish, weights 1.6 / 0.7, tiny bean text, running-stitch mode and all baselines. Never
commit the output. Hidden travel runs are drawn as thin dashed orange lines. Design aids
(ignored tests, run with `-- --ignored --nocapture`): `report_sewing_jumps` (authored pen-up
travel per glyph), `report_route_times`, `report_trims` (planned trims per size and glyph),
`report_glyph_joins` (`KASNAK_GLYPH`, `KASNAK_HEIGHT`: object entry/exit points).

## Tests

`cargo test -p kasnak-text`: path language; end classification; for every built-in font:
every glyph inside the em box with finite points and non-empty strokes, ASCII / Turkish /
Latin-1 coverage, Turkish text without fallback boxes; fallback box;
combining marks; empty text; errors; copied object settings and unique ids; stitch choice by
size/weight/`glyph_stitch`; exact cap height; widths, letter spacing, kerning; alignment;
multi-line; arc (both directions) and circle radii and orientation; path baselines
(straight, vertical, centred); accent gaps at heavy weights; bevelled apexes; system font
outlines (cap height, holes, satin/fill/run choice, Turkish shaping, case-insensitive family,
bold/italic, simple columns satin / branched letters fill) — skipped when none of Arial /
Segoe UI / DejaVu Sans / Liberation Sans / Helvetica / Noto Sans is installed. Routing: every
glyph of both fonts, both parities, uses every stroke once and needs fewer jumps than it has
parts; objects of connected glyphs chain without gaps; loops are closed centre lines.
End to end (dev-dependencies `kasnak-stitch` + `kasnak-plan`, `sew_tests.rs`): 0 inner trims
for A E H K M N W B R T X Y Z k m w x z f # at 8 / 12 / 25 mm (satin) and in running-stitch
mode, ≤ 1 per detached part, ≤ 14 for "Kasnak Ağaç 2026".

## Known gaps

- No script style yet; no per-letter adjustments (they need a new `TextSpec` field in
  `kasnak-core`, requested from the PM).
- Outline glyphs are not split into satin columns along a skeleton (PLAN §6.11): branched
  letters are filled in `auto`. No satin/run border around fills unless weight > 1.
  Outline glyphs are not routed (one object per glyph).
- No synthetic bold for system fonts; no vertical text; no text-on-path warping (glyphs
  are rigid), so very tight curves can make neighbours overlap.
- A satin column's last stitch lands on a rail, `w/2 + pull comp` from the centre line where
  the next object starts. `kasnak_engine::generate_object` joins glyph objects with jumps and
  the planner trims jumps ≥ the trim threshold (2 mm), so text with `w ≥ ≈ 3.6 mm`
  (≈ 28 mm caps at weight 1) still gets some inner trims. Fix belongs to the engine: join
  glyph objects of one text with a stitch when the gap is short (it lies on the last satin
  stitch).
- The route relies on `kasnak-stitch`'s underlay parity rules; if they change, routes stay
  valid but may need jumps again (caught by `sew_tests`).
- Missing system fonts are an error (the text is skipped and reported by `validate()`),
  not a silent fallback to `kasnak-sans`.
