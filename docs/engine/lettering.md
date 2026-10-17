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
  `locks`, `underlay`, `visible` flag and `transform` (the generator applies the transform).
- Fresh ids, names `Text "A"` (the source cluster, e.g. `Text "fi"` for a ligature).
- Order = sewing order: line by line, glyph by glyph in visual order, strokes in the order
  the font designer chose.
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

Closed loops (O, 0, %, °, rings): in satin mode the centre line continues past its own
start by `clamp(w/2, 0.3, 1.5)` mm. The overlap hides the seam and keeps the path **open**:
`kasnak-stitch` treats an open path whose ends are closer than 0.05 mm as closed, i.e. as an
area to fill with auto satin. In running-stitch mode loops are left exactly closed, so the
stitch generator sews them around once.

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
- Satin objects: open `Shape::Path` + `StitchKind::Satin(SatinParams { width: w, ..default })`
  (default spacing 0.4, pull comp 0.2).
- Running stitch: length `clamp(0.15 · h, 1.0, 2.5)` mm; touching strokes of a glyph are
  merged into one path; strokes shorter than 0.6 mm (dots) are lengthened to 0.6 mm.
- Underlay is copied from the text (normally `Auto`): the stitch team picks it from the
  column width, which gives centre-run underlay below 1.5 mm — matching §6.6 "lettering
  < 6 mm: centre run only".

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
  - `auto`: `h < 4 mm` → `Run` along the outline; else estimated stroke width
    `2 · area / perimeter ≤ 6 mm` → `Satin` (closed path = auto satin, stitch team);
    wider → `Fill` (tatami);
  - `satin` / `fill` / `run`: as requested.
- Fill angle 45° relative to the glyph (rotated with the glyph on curved baselines).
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

## Specimen / visual review

`cargo run -p kasnak-text --example specimen [font] [out.svg]` writes an SVG sheet (default
`$CARGO_TARGET_DIR/specimen.svg`) with every glyph at 16 mm (satin drawn at its column width
with the computed end extensions, centre lines in red), sample sentences in English and
Turkish, weights 1.6 / 0.7, tiny bean text, running-stitch mode and all baselines. Never
commit the output. `cargo test -p kasnak-text report_sewing_jumps -- --ignored --nocapture`
lists the pen-up travel inside each glyph to help reorder strokes.

## Tests

`cargo test -p kasnak-text`: path language; end classification; for every built-in font:
every glyph inside the em box with finite points and non-empty strokes, ASCII / Turkish /
Latin-1 coverage, Turkish text without fallback boxes; fallback box;
combining marks; empty text; errors; copied object settings and unique ids; stitch choice by
size/weight/`glyph_stitch`; exact cap height; widths, letter spacing, kerning; alignment;
multi-line; arc (both directions) and circle radii and orientation; path baselines
(straight, vertical, centred); accent gaps at heavy weights; bevelled apexes; system font
outlines (cap height, holes, satin/fill/run choice, Turkish shaping, case-insensitive family,
bold/italic) — skipped when none of Arial / Segoe UI / DejaVu Sans / Liberation Sans /
Helvetica / Noto Sans is installed.

## Known gaps

- No script style yet; no per-letter adjustments (they need a new `TextSpec` field in
  `kasnak-core`, requested from the PM).
- Outline glyphs are not split into satin columns along a skeleton (PLAN §6.11); the stitch
  team's auto-satin on closed paths does that work. No satin/run border around fills unless
  weight > 1.
- No synthetic bold for system fonts; no vertical text; no text-on-path warping (glyphs
  are rigid), so very tight curves can make neighbours overlap.
- Glyphs are not routed with hidden travel runs: jumps inside letters are left to the
  planner (trim / travel thresholds).
- Missing system fonts are an error (the text is skipped and reported by `validate()`),
  not a silent fallback to `kasnak-sans`.
