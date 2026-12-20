# Lettering (`kasnak-text`)

Owner: text team. Code: `crates/kasnak-text`. Plan: `PLAN.md` §4.4, §6.6, §6.11.

`kasnak-text` turns a `Shape::Text` object into ordinary embroidery objects that
`kasnak-stitch` sews. It never produces stitches itself.

```rust
pub fn expand_text(object: &Object) -> Result<Vec<Object>>;   // frozen
pub fn system_font_families() -> Vec<String>;                 // frozen, empty on wasm32
pub fn builtin_font_names() -> Vec<String>;                   // frozen (wave 1), default first
pub fn builtin_font_chars(name: &str) -> Option<Vec<char>>;   // addition: coverage for UI pickers
pub fn expand_text_with(object: &Object, defaults_version: u32) -> Result<Vec<Object>>; // D-48
pub fn font_info(font: &FontRef) -> Result<FontInfo>;          // wave K4 (LT-15)
pub fn font_info_with_assets(font: &FontRef, assets: &dyn Fn(&str) -> Option<Arc<Vec<u8>>>)
    -> Result<FontInfo>;                                        // embedded fonts
pub struct FontInfo { name, min_height_mm, max_height_mm, chars: Vec<char>, kind: FontKind,
                      license: Option<String>,
                      category: Option<FontCategory> }          // serde = TS FontInfo
pub enum FontKind { Stroke, Outline }                           // "stroke" | "outline"
pub enum FontCategory { Script, Serif, Sans, Block, Small, Other } // "script" | … | "other"
pub fn letter_layout(object: &Object) -> Result<Vec<LetterPlacement>>; // LT-10 handles
pub fn letter_layout_with_assets(object, assets) -> Result<Vec<LetterPlacement>>;
pub struct LetterPlacement { index, centre: Point, base: Point, angle_deg: f64, bounds: Rect }
// D-64: GlyphStitch::Outline (hollow), JOIN_RUNS_VERSION, MAX_CROSSING_MM, BASELINE_BAND,
// hollow::outline_stitch_mm (internal)
// Tuning constants (public, documented in the crate):
// SATIN_WIDTH_RATIO, MAX_SATIN_WIDTH_RATIO, MIN/MAX_SATIN_WIDTH_MM, TINY_STROKE_TEXT_MM,
// TINY_OUTLINE_TEXT_MM, AUTO_SATIN_MAX_WIDTH_MM, GLYPH_FILL_ANGLE_DEG, MAX_TEXT_CHARS,
// wave K4: OUTLINE_COLUMNS_VERSION, VERTICAL_LETTER_STEP, MAX_LETTER_SCALE, MIN_COLUMN_MM,
// BORDER_SUFFIX, SHADOW_SUFFIX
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
  the routed order (see "Sewing route"). With the wave K4 fields: shadow objects first, then
  the letters grouped by thread (in `letter_order` inside a group), then the border (see
  "Wave K4").
- `thread` is the text object's, except with `alternate_threads`, `GlyphOverride::thread`,
  `TextBorder::thread` or `TextShadow::thread`: the engine must start a new colour block
  wherever consecutive glyph objects change thread.
- Objects are `Shape::Path`, or `Shape::Column` (explicit rails + rungs) for outline-font satin
  columns (LT-24) and converted fonts.
- **D-45:** a text that uses none of the K4 fields (`placeholder` does not count) expands
  bit-identically to wave K3 for defaults versions 1 and 2 (`regression_tests.rs`, golden
  fingerprints in `src/golden/expand_k3.txt`).
- Empty / white-space text → `Ok(vec![])` (even if the font cannot be resolved).
- Errors (`kasnak_core::Error`): not a text object, height outside (0, 2000] mm, weight
  outside (0, 10], non-finite spacing, more than 10 000 characters, invalid baseline
  (radius ≤ 0, empty path, a line that does not fit inside a circle), unknown built-in font,
  system font not installed, system fonts on the web (`Unsupported`), embedded font asset
  missing (`Invalid`) or unreadable (`Parse`; see "Fonts"). Nothing panics on bad input.

## Built-in stroke font `kasnak-sans`

Original design (AGPL like the rest of Kasnak; no third-party font data). A single-line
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

**Cyrillic (D-115):** the letters of Russian, Ukrainian, Belarusian, Bulgarian, Serbian, Macedonian and Kazakh
(U+0400–U+045F, Ґ Ғ Қ Ң Ү Ұ Һ Ә Ө and their lowercase) and №. Letters shaped like Latin ones are copies of them
(`А` is `A`, `у` is `y`) and kern like them; `И Я` are `N R` mirrored, `Ь` is `P` upside down (`Б Ъ Ы Љ Њ` are built
on it), `Э Є` are `C` with a bar, `Ю` a stem, a bar and a narrower `O`, `Ә ә` a turned `e`. Most lowercase letters are
small capitals (the capital at 0.8 × the width and the x-height; descenders keep their depth); `б д ф ђ ћ ү ұ` are
drawn. `Й Ў Ѓ Ќ Ѝ` are composed with the accents above. These are made in `sans::cyrillic` from the letters of each
style, so Kasnak Block gets them in its own shapes. Greek is not drawn yet.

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

### Joints from defaults v8 (D-105)

Up to v7 the pieces of a split glyph (see "Sewing route") were judged by the table above as if they were
strokes of their own. A crossing then looked like four strokes ending at one point, so each half of both
strokes ran `w/2` past it: four columns on one spot, up to 13 thread layers in a `t`. From v8
(`Glyph::ends`):

- the two halves of a cut stroke **just meet**: each runs 0.1 `w` (at most 0.25 mm) into the other, so
  push compensation opens no gap. A loose stub shorter than `w/2` fills no corner: that end keeps its v7
  extension;
- an end on another stroke's body is not extended when that body covers it: at least 0.8 as wide and
  running on by `w/2` both ways. On a thin serif the stem keeps its extension and makes the corner;
- at every end that meets another stroke, the **edge run and the double zig-zag stop short** of the joint
  by `w/2` plus the extension (`UnderlayLayer::clear_ends`); the centre run still reaches it. Left out
  when no more than the column's width would remain;
- hidden travel leaves out points nearer than 0.3 mm to the one before or to its end (`drop_hops`): the
  needle no longer steps on a joint and then 0.1 mm beside it.

Measured, single letters at 12 mm, worst of 16 grid positions (69 characters, letters at 9 layers or more
v7 → v8): sans 6 → 0, block 7 → 0, geometric 8 → 0, condensed 7 → 0, rounded 5 → 0, small 7 → 0, serif
23 → 10, slab 23 → 6, script 14 → 11, brush 18 → 11, hand 24 → 22. Default font: `t` 13.7 → 8.1, `x`
13.3 → 7.9, `H` 10.3 → 6.7. Stitches under 0.3 mm in run lettering: 67–805 per font → 0–20. Covered area
lost: about 0.1 % in the sans fonts, at most 1.2 % in the serif.

Still open: the converted serif, script, brush and hand fonts keep spots over 9 layers where several
joints lie close together (serif `ð`, brush `t`).

### Crossing strokes and moves from defaults v9 (D-113)

![Letters of the converted fonts before and after, sewn at 20 mm](../ux/crossing-strokes.png)

Two faults of the converted fonts (`.kasfont`, also those made with "Make embroidery font"). The Chinese, Japanese and
Korean fonts were made without them (D-112, below). `kasnak-sans` and `kasnak-block` have no rails to pair and sew as
before; the only letter in them with a move across open cloth is `Ĥ` (`builtin::glyph_sequence`, still open).

- **Strokes that cross themselves or come back to their own start** (`PAIRED_BY_RUNGS_VERSION`): the satin generator
  decided from the distances between the ends of the two rails, or from the sign of their areas, which way the second rail
  runs. For an `8` both mislead, and every stitch fanned out from one point over the holes. The columns now set
  `SatinParams::centre_line` and their rungs decide (`satin::from_rails`).
- **Moves between the parts of a letter** (`CUT_MOVES_VERSION`, `Scale::cut_moves`): when hidden travel followed such a
  move, the move was sewn as part of it, across open cloth (from the letter to its accent, between the feet of an `M`). It
  is now left to the planner, which hides it or cuts.

Measured with `kasfont_sewn` (every character at 20 mm, share of the thread outside the drawn columns): script `8` 41 → 0 %,
serif `ð` 43 → 0 %, bubble `ð` 30 → 0 %, script `y ý ŷ ÿ` 9 → 1 % or less. Area under more than 6 thread layers: 69 → 0, 63 → 6
and 50 → 7 mm². `kasnak census` over the 15 fonts at 8, 15 and 25 mm (letters, digits, accented letters, symbols; 9 741
samples): needle points outside the letter 4 136 → 129, visible thread 4 239 → 1 327 mm, cuts 4 319 → 4 723.

Still over 5 %, for another reason: short strokes whose centre line bends at its end in the font file, so that the drawn
column folds there (`" ' ′ ″` of `kasnak-geometric` 14–16 %, `× r ŕ` and the combining circumflex of `kasnak-small` 5–8 %, `2` of
`kasnak-condensed` 6 %). Pairing and moves make no difference to them.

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
punctuation keep the kasnak-sans shapes; `$ Ø ø` are rebuilt from the block letters. Cyrillic (D-115): the
letters made from Latin ones follow the block letters; `Г Д Л З Ч Ф Ђ Ћ Һ б ф ђ ћ` have squared forms of their own
(`З` is the block `3`), the diagonal ones keep the kasnak-sans shapes.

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
- `FontRef::Embedded` with TrueType / OpenType bytes is sewn by this same outline path on
  every target (desktop and web); `.kasfont` assets see "Fonts".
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

## Wave K4 (D-54): per-letter overrides, effects, vertical text, letter order

Code: `effects.rs` (pipeline after shaping), `layout.rs` (vertical), `columns.rs` (LT-24),
`info.rs` (LT-15). A text with any K4 field takes this pipeline; others take the plain one.

### Letters and indices
A *letter* is a cluster (one glyph, a base + marks, a ligature). `GlyphOverride::index`
counts the characters of `TextSpec::text` without `\n` (`\r` counts but is never drawn);
a cluster answers to every character it shows (an override of its first character wins,
else the first listed).

### Per-letter overrides (LT-10)
Applied after layout, in the letter's own frame (x along the baseline, y down), so they work
on straight, arc, circle and path baselines and on vertical text:
`T = scale about the baseline centre (A/2, 0) → rotate about (A/2, −s·h/2) → offset → placement`
(`A` = cluster advance, `h` = cap height). A scaled letter (`scale` in (0, 20]) is
**re-shaped** at `h·s` (same font call with the scaled height) so satin widths, end
extensions, underlay and the automatic stitch choice match a letter of that size; neighbours
do not move. Up to 16 distinct scales are re-shaped per text; beyond that (or if the glyph
structure differs) the letter is scaled geometrically with satin widths × s (clamped).
The stitch angle frame turns with the override (`angle_deg` + glyph rotation + override
rotation). `thread` sets the letter's palette index.

`letter_layout(object)` gives the UI one `LetterPlacement` per letter that sews (reading order,
text-local mm, before the transform and envelope), with the override applied exactly as above:
`index` = the letter's first character, `centre` = rotation pivot `(A/2, −s·h/2)` and `base` = scale
pivot `(A/2, 0)` mapped by the letter's final transform, `angle_deg` = baseline rotation + override
rotation, `bounds` = ink box in the letter frame (origin `base`, x along `angle_deg`, y down).

### Alternating threads (LT-17)
`alternate_threads` is cycled over the letters that sew something (spaces skipped) in reading
order (line by line, logical order); an override's `thread` wins.

### Letter order (LT-14)
- `auto`: today's order (visual order per line), unchanged.
- `left_to_right`: per line, letters sorted by the x of their placed centre (y for vertical
  text), so letters moved by overrides are sewn where they are.
- `centre_out`: per line, the spatially middle letter (left-middle for even counts) first,
  then alternating left / right outwards (caps, stretchy fabric).
Then letters are grouped by thread in order of first appearance (one colour change per thread,
not per letter). Each letter keeps its routed objects and hidden travel runs.

### Vertical text (LT-19)
Every line is a column of upright letters, top to bottom, each cluster centred on the column
axis by its ink. Letter `k` has its baseline at `top + k·step + h` with
`step = VERTICAL_LETTER_STEP (1.3) · h + letter_spacing` (spaces take a step). `align`:
left = column top at the origin, center = column centred on the origin, right = column bottom
at the origin. Line `i` is the column at `x = i · line_spacing · h`. The baseline setting is
ignored for vertical text. The Chinese, Japanese and Korean fonts are set differently (D-112, below).

### Border (LT-17)
The union of the letter areas (satin strokes stroked at their width with butt ends, runs
0.5 mm / beans 0.8 mm wide, fills and columns as areas) grown by `offset` (+ half the satin
width, so the satin's inner edge is `offset` from the letters), round joins. Every outer ring
and every counter wider than 2 border widths (run: 2 mm) in both directions becomes one closed
object, left to right: running stitch, bean (`repeats: 3`) or a seamless centre-line satin
loop of `width` (`SatinParams::centre_line`). Letters further apart than `2·offset` get their
own rings. Thread: `border.thread` or the object's. Sewn after the letters. Names
`Text "<text>" (border)`. Validation: offset in [0, 100] mm, satin width in (0, 20] mm.

### Shadow (LT-17)
`shifted(letters, offset) − letters`, sewn **before** the letters. `fill`: each piece through the
LT-24 area splitter (satin columns for narrow pieces, tatami above 6 mm, running stitch below
0.45 mm, pieces under 0.3 mm dropped), so a typical 1 mm shadow sews as satin, never as thin
tatami. `run`: every ring of the shadow area as a closed running stitch. Thread:
`shadow.thread` or the object's. Names `Text "<text>" (shadow)`.

Measured (release, Windows, 50 letters "The quick brown fox jumps over the lazy dog 012345",
12 mm kasnak-sans): plain 0.4 ms, border 15.6 ms, shadow 29.8 ms, border + shadow 42.5 ms
per expansion (budget 50 ms); debug builds are several times slower.

## Outline satin columns (LT-24)

Generation defaults `>= OUTLINE_COLUMNS_VERSION` (3) only, so older designs keep their
whole-glyph fill / auto satin (D-45). Applies to outline fonts (system and embedded TTF / OTF)
with `glyph_stitch` `auto` (≥ 4 mm) or `satin`; `fill` and `run` are unchanged.

1. Skeleton per connected area (`kasnak_geom::skeleton`, cell = width / 10, no generic
   pruning). Own pruning: leaf branches shorter than 1.6 × the junction radius are removed
   unless they are real arms (≥ 1.2 × the junction radius long and still ≥ 0.55 × its radius
   wide 40 % from the tip; spurs into convex corners narrow linearly to nothing) — keeps the
   cross-bars of t / f.
2. Joins: at a junction the two branches that continue each other best (≥ 110°) form one
   column through it; the others end at it, cut `r_J − min(0.35, 0.3·r_J)` from the junction
   centre so they tuck under the through column. Chains of joined branches are columns;
   closed chains are satin rings.
3. Corners: split where the centre turns > 55° within ±1.2 stroke radii and that turn is
   > 75 % of the turn over twice the window (bowls are not split). Both pieces extend along
   their direction to the outline (overlap at the corner).
4. Rails: centre resampled every ~r/2 (0.08–0.35 mm) and smoothed; at every sample rays
   perpendicular to the centre find the outline on both sides, capped at 1.3·r + cell (1.05·r
   inside junction zones, so through columns do not bulge and fan); median-of-3 filtered.
   Leaf ends extend to the outline. Rungs every ~1 mm (and at the ends).
5. Per column (median width): < 0.45 mm → running stitch along the centre; < 0.8 mm
   (`MIN_COLUMN_MM`) → widened to 0.8 mm; > 6 mm (`AUTO_SATIN_MAX_WIDTH_MM`) → tatami of the
   column area (unless satin is explicit); else `Shape::Column` satin (pull compensation from
   `weight` as before, v2 satin defaults).
6. Coverage: if the columns cover < 85 % of the area, the area falls back to the old choice.
   Plain strokes and rings without corners keep the closed-path auto satin (as before).
7. Route inside the letter: exact search over (sewn set, needle node) for ≤ 8 columns (greedy
   above): order, direction, and whether a column returns to its start (lettering underlay
   centre run out, satin back) or ends far (same underlay without the centre run). Between
   columns the needle travels hidden along centre lines of columns not sewn yet (travel runs
   `Text "A" (travel)`), else it jumps. Entry preferred bottom-left, exit bottom-right.
   Results are cached per outline within one expansion.

Measured on Arial (review images, `review_tests.rs`): "AKXYEBT kateyxR&4" at 12 mm — v2:
15 fills; v3: 31 columns, 0 fills, 16 trims (same as v2: one per letter gap); at 5 mm v3: 0
fills, columns ≥ 0.8 mm, 11 trims (v2: 16); at 30 mm 8 595 stitches (v2 fills: 10 664).

## Font info (LT-15)

`font_info(font)` → `FontInfo { name, min_height_mm, max_height_mm, chars, kind, license }`.
Size-range rule (`info.rs`), with `thin` / `thick` = thinnest / thickest stroke width as a
fraction of the cap height (weight 1) and `MIN_COLUMN_MM` = 0.8:

| kind | min | max |
|---|---|---|
| stroke | `max(5 mm, 0.8 / thin)` rounded up to 0.5 | `7 mm / thick` rounded down to 1 |
| outline | `max(4 mm, 0.8 / thin)` rounded up to 0.5 | `6 mm / thick` rounded down to 1 |

max ≥ min + 1. Built-in `kasnak-sans` / `kasnak-block`: one width (0.13) → 6.5–53 mm, licence
`AGPL-3.0-or-later`. Outline fonts: widths measured on the skeletons of `H I O o n l e i` at a
100 mm cap height (radii along the middle 60 % of each branch, length weighted; 10th / 90th
percentiles); chars from the Unicode cmap; name from the font's name table. Hairline serif
fonts get a larger minimum (measured: Arial 8.5–47 mm, Times New Roman 20–44 mm, ~25 ms per call). Converted built-ins and embedded fonts are
answered by `fonts::facts` (fonts-k4) with the same rule (`stroke_size_range`). Above the
maximum outline letters are filled (still fine); below the minimum the thinnest strokes are
narrower than 0.8 mm.

## Fonts: converted embroidery fonts, `.kasfont`, embedded fonts (D-55, LT-02, LT-04)

Owner of this section: fonts (wave K4). Code: `src/fonts/` (format, registry, sewing),
`src/convert.rs` + `src/convert/` (converter), font data in `assets/fonts/`.

```rust
pub fn expand_text_with_assets(object: &Object, defaults_version: u32,
    assets: &dyn Fn(&str) -> Option<Arc<Vec<u8>>>) -> Result<Vec<Object>>;   // embedded fonts
pub fn convert_font(file_name: &str, bytes: &[u8]) -> Result<ConvertedFont>;   // LT-04
pub struct ConvertedFont { pub kasfont: Vec<u8>, pub name: String, pub notes: Vec<String> }
pub fn font_asset_name(bytes: &[u8]) -> Option<String>;  // name of a .kasfont / TTF / OTF asset
pub const KASFONT_EXTENSION: &str = "kasfont";
pub const MAX_FONT_BYTES: usize;                         // 32 MB, convert_font input limit
pub const LICENCE_NOTE: &str;                            // first note of every user conversion
```

`expand_text` / `expand_text_with` call `expand_text_with_assets` with no assets, so every
font except `Embedded` expands exactly as before (D-45 golden test unchanged).

### Font resolution (`fonts::shape`)

| `FontRef` | font | sewn by |
|---|---|---|
| `Builtin` `kasnak-sans` / `kasnak-block` | original stroke fonts (unchanged) | `stroke.rs` |
| `Builtin` converted name | `.kasfont` from `assets/fonts/` (`fonts::registry`, decoded once) | `fonts/sew.rs` |
| `System` | installed TTF / OTF (desktop) | `outline.rs` |
| `Embedded { asset }` | asset bytes: a `.kasfont` (signature `KASFONT`) sews like the converted built-ins (decoded fonts cached, 8 most recent); anything else must be TrueType / OpenType and sews exactly like a system font (also on the web) | `fonts/sew.rs` / `outline.rs` |

Errors: missing asset → `Error::Invalid("font asset … is missing from the design")`; bytes that
are neither → `Error::Parse`; a `.kasfont` of a newer format version → `Error::Unsupported`.
The engine keeps font assets like backdrop images (`assets/<name>` in `.kas`); `font_info`
answers converted and embedded fonts through `fonts::facts` (kind `stroke` for `.kasfont`,
`outline` for TTF / OTF; licence `None` for user fonts).

### The `.kasfont` format (version 1)

A compact binary embroidery font. Units: cap height = 700, Y up, baseline 0 (the grid of the
original stroke fonts, so their joint analysis and router apply unchanged). Varints (LEB128),
signed values zigzag-encoded; every point is a delta from the previous point of the glyph.

```text
magic "KASFONT", version u8 (= 1)
name, licence ("" = user font), source (provenance)          strings: varint length + UTF-8
x_height, ascender, descender                                 zigzag
style: min_height, max_height (0.1 mm), pull_comp (0.01 mm), min_width (0.01 mm),
       run_below (0.1 mm), flags u8 (bits 0–2: picker category 1 script, 2 serif,
       3 sans, 4 block, 5 small, 6 other, 0 unknown; other bits reserved)
glyphs: count; per glyph sorted by code point:
  code point (delta), advance, n_components, n_strokes, n_areas
  components: code point, dx, dy                  (accented letter = base + mark)
  strokes:    flags (bit 0: accent, raised at heavy weights), ext start / end (u8 % of the
              end width, 255 = automatic joint), n_segs, segment kinds (1 bit each: line /
              cubic), start point, segment points, width knots (u8 position 0..255 along the
              stroke, varint width)
  areas:      rings (outer first, then holes), points
kerning: count; (left delta, right delta, value) sorted
kern base: count; (accented letter, base letter)
optional sections (D-64), each a tag byte and its data; a reader stops at an unknown tag,
and readers that predate a section ignore the trailing bytes:
  'R' sewing routes: count; per glyph (sorted) code point (delta), then the plan for
      parity Return and for parity Far: kind u8 (0 none, 1 authored order, 2 search over the
      whole strokes, 3 search over the strokes split at junctions, 4 depth-first walk over
      the split strokes) and, for kinds 2 / 3, the order: count, varint `stroke << 1 | reversed`
  'W' median stroke width of the letters (varint, font units; D-115). Accents are raised by the
      growth of a median stroke at heavy weights and small sizes, and the box for a missing
      character is that wide; a font that gains letters keeps the value it had. Without the
      section the reader measures the letters.
  'L' shaping rules (D-117, after 'W'): scale (varint, the bits of an f64: source units → .kasfont units),
      rise (zigzag), length and bytes of a TrueType file with only the tables `cmap GDEF GSUB
      GPOS head hhea hmtx maxp OS/2 kern` of the source; every glyph then sits at U+F0000 + its id
```

Unencoded helper glyphs (marks used only as components) take code points from U+F0000 and
are never listed as characters. The decoder bounds every count and coordinate and never
panics (truncated / flipped bytes are tested). Typical size: 28–57 KB per font of ~330
characters (17–38 KB gzip), of which the routes section is 2.6–3.7 KB (1–1.5 KB gzip).

**Stored routes.** The converter plans the sewing route of every glyph with three or more
strokes (fewer are trivial to search) for both parities and stores the *plan*: which search
won and the stroke order. On first use the route is rebuilt from the plan
(`builtin::route::replay`: the stroke network, the split pieces and the hidden travel are
recomputed exactly as the search computes them for that order), which gives exactly the
route the search would find (test `stored_routes_equal_searched_routes`: every glyph of
every built-in font, both parities). A plan that does not fit the glyph (a damaged file) is
ignored and the route searched. Files without the section (converted before D-64) are
routed at run time as before; user fonts get the section when they are converted again.

**Lazy glyphs.** Loading a font only decodes the file; the strokes, width profiles and stored
routes of a glyph are prepared on its first use. Width lookups along a stroke skip runs of 16
segments whose bounding box is farther than an upper bound of the nearest distance (exactly
the same result as checking every segment; test `pruned_width_lookup_is_exact`).

First use in a cold process (`kasfont_first_use`, release, "KASNAK EMBROIDERY 2026" at
10 mm: decoding + expansion + stitch generation; budget 50 ms):

| font | before: decode / expand / total (ms) | after |
|---|---|---|
| kasnak-script | 19.4 / 29.4 / 72.8 | 1.8 / 12.3 / 40.3 |
| kasnak-brush | 16.7 / 30.3 / 74.6 | 1.3 / 10.5 / 38.4 |
| kasnak-serif | 16.9 / 47.9 / 87.3 | 1.7 / 12.9 / 39.3 |
| kasnak-slab | 16.9 / 71.8 / 111.5 | 2.5 / 12.8 / 42.2 |
| kasnak-geometric | 12.3 / 23.4 / 54.9 | 1.1 / 8.5 / 29.2 |
| kasnak-condensed | 11.8 / 17.6 / 46.1 | 1.1 / 8.0 / 29.4 |
| kasnak-rounded | 15.9 / 25.6 / 64.3 | 0.9 / 8.2 / 27.2 |
| kasnak-small | 10.5 / 20.7 / 50.3 | 0.8 / 10.8 / 33.8 |

### Sewing a `.kasfont` (`fonts/sew.rs`)

- Strokes become `builtin::Stroke`s; end extensions are explicit for free ends (the
  converter already extended them to the outline) and automatic for joints (the rules of
  "End extensions (joints)"). The router of "Sewing route" orders them, adds hidden travel
  under later columns and splits strokes at junctions when that saves jumps
  (`Split::origin` keeps the width profile of each piece).
- Satin (default): each stroke becomes a `Shape::Column`: rails = centre line ± width / 2
  (resampled every 0.4 mm; rail points that would run backwards inside tight curves stay
  put, so rails never fold), rungs every 1 mm, closed loops as two closed rails (a ring).
  `SatinParams { pull_comp: style.pull_comp, ..default }`, lettering underlay chosen from the
  widest point of the column (`lettering_underlay`, same parity rules as the stroke fonts).
- Width at size `h`: `w_mm = w_units · h / 700`, plus weight growth
  `clamp((weight − 1) · w_mm, −w_mm / 2, 0.08 · h)`, at least `style.min_width` (0.8 mm):
  hairlines are widened at small sizes. Accents are raised by the growth of a median stroke.
- Running stitch when `glyph_stitch = run`, or `auto` and `h < style.run_below`: centre lines
  as runs (bean when weight ≥ 0.9 in auto, > 1.2 in run), touching runs merged, dots
  lengthened to 0.6 mm.
- Areas: tatami fill at 45° (+ glyph rotation), or their outline as a run in run mode.
- Combining marks: base + mark becomes the precomposed letter when the font has it
  (Latin-1 / Extended-A table in `fonts/latin.rs`), else the mark glyph follows the base;
  missing characters are a box. Kerning: pair table, accented letters kern like their base.
- `ShapedGlyph::chars` is filled like the stroke fonts (per-letter overrides work).

### Conversion (`convert_font`)

1. Characters: user fonts get ASCII, Latin-1, Latin Extended-A/B, Greek, Cyrillic,
   punctuation, currency signs and combining marks (those the font has). Outlines are scaled
   to the cap height (OS/2 value when it agrees with the top of `H` within 15 %, else the top
   of `H`).
2. **Overlaps removed**: contours flattened and merged (non-zero rule, `i_overlay`).
3. **Strokes** (`convert/strokify.rs`) per connected part: skeleton on a grid of 1/12 of the
   part's width estimate; spurs into corners pruned (leaf branches shorter than half a
   junction radius; shorter than one radius unless they end as wide as the junction, i.e. a
   real stub like the top of an M stem; shorter than 2.4 radii when they end in a point,
   tip radius < ¼ of the junction's); short bridges between two junctions (how thinning
   splits an X crossing) contracted into one junction; at every junction the two branches
   that continue each other best (≥ 120°) pass through, the others end on them (T-joints);
   chains smoothed (window 0.6 × width), widths = 2 × skeleton radius (median of 5 + moving
   average); **corners** split where the direction turns ≥ 52° within about one width while
   the line before and after is at least 2.2× straighter (round letters keep one stroke);
   **joint ends straightened** (an L, M or V ends where the straight centre lines cross, or
   at the middle of their projections when nearly parallel; T-joint ends continue with the
   stroke's own curvature into the other column, so arches flow into stems, and are then
   moved onto that column's centre line when within 0.6 × their width (at least 3 grid
   cells): the router only joins strokes whose ends lie on each other, and a joint left
   beside the other centre line costs a cut inside the letter); where the
   shape goes on well past a corner (more than 0.9 widths, the top of a splayed M) the
   stroke pointing into it is extended to the outline, stems (vertical / horizontal) first,
   keeping its centre line; **free ends extended** along their
   direction to the outline, measuring the width across the shape on the way (square, round
   and slanted terminals keep their shape); small blobs (dots) become one stroke across their
   principal axis (vertical when round).
4. **Check**: the columns must cover ≥ 72 % of the part and not overshoot it by more than
   28 %. Candidates in order, the best covering one wins (earlier ones on near-ties): the
   skeleton strokes; one stroke across the part (small parts, or when the skeleton fails);
   the skeleton on a finer (0.55×) and a coarser (1.6×) grid; the skeleton of the part
   turned by 22.5° (thinning on a grid can lose an arm of a diagonal crossing such as ×);
   the font's own overlapping contours one by one (fonts that keep crossing strokes as
   separate contours); the skeleton strokes plus columns for the sizeable leftovers they
   do not cover. If none passes, the part is kept as a fill area and named in the notes.
5. **Fit** (`convert/fit.rs`): cubic Béziers within 1.2 units, straight segments detected,
   width profile simplified to knots within 2 units.
6. **Accents**: TrueType composites that only move their components stay composites (base +
   mark); accented letters the font lacks are built from its base letter and mark glyph
   (combining mark, else spacing accent), centred over the top quarter of the base, the gap
   measured on é / É; ı and ȷ are made from i and j without the dot; Ĳ ĳ Ŀ ŀ from two glyphs.
7. **Kerning** measured by shaping every pair of letters, digits and common punctuation with
   `rustybuzz` (pairs ≥ 4 units kept); pairs the shaper substitutes are skipped.
8. **Style**: size range by the `info.rs` rule from the 10th / 90th percentile stroke width;
   pull comp 0.2 mm; minimum width 0.8 mm; running stitch below 0.7 × the minimum height
   (3–6 mm); picker category from the OS/2 table (`sFamilyClass`: serif classes → serif,
   sans → sans, scripts → script; else PANOSE: hand-written → script, latin text by serif
   style → sans / serif; otherwise `other`), stored in `Style::flags` bits 0–2.

Notes (`ConvertedFont::notes`) always start with `LICENCE_NOTE` (the licence of a user font is
the user's responsibility, D-55), then: letters built from marks, characters converted, parts
filled instead of satin (with their coverage), missing Latin characters, recommended size.
A 330 KB font with ~800 characters converts in about 2 s (release build).

### Built-in converted fonts (`assets/fonts/`)

Built by `cargo test -p kasnak-text --release build_builtin_fonts -- --ignored` with
`KASNAK_FONT_PKGS` = a scratch `node_modules/@expo-google-fonts` (recipes in
`src/fonts/recipes.rs`; the source TTFs are never committed). Each font's licence (copyright
line + OFL 1.1 text) is `assets/fonts/licenses/<name>.txt`; provenance in
`assets/fonts/README.md`. The Kasnak names avoid every Reserved Font Name.

| name | category | style | source (SIL OFL 1.1) | size range | notes |
|---|---|---|---|---|---|
| `kasnak-script` | script | connected script | Dancing Script Bold (RFN "Dancing Script", renamed) | 12–70 mm | running stitch below 6 mm |
| `kasnak-brush` | script | bold brush script | Pacifico Regular | 12–48 mm | Ĳ ĳ built |
| `kasnak-serif` | serif | serif | Merriweather Regular (RFN, renamed) | 15–58 mm | |
| `kasnak-slab` | serif | slab serif | Bitter SemiBold (RFN "Bitter Pro") | 10.5–46 mm | |
| `kasnak-geometric` | sans | geometric sans | Montserrat Medium | 10.5–53 mm | |
| `kasnak-condensed` | block | condensed sans | Oswald Medium | 12.5–45 mm | |
| `kasnak-rounded` | sans | rounded sans | Nunito SemiBold | 14.5–52 mm | |
| `kasnak-small` | small | small text 4–6 mm | Atkinson Hyperlegible Regular | 4–14 mm | one stroke width (90 units ≈ 0.64 mm at 5 mm, 0.65 mm minimum, pull comp 0.05 mm), +40 units tracking, running stitch below 3.5 mm; 37 Extended-A letters built from its marks; Ŋ ŋ Ŧ ŧ missing |

The original stroke fonts report `sans` (`kasnak-sans`) and `block` (`kasnak-block`); system
and embedded TrueType / OpenType fonts and user `.kasfont`s report the OS/2 guess above
(`other` when the font says nothing). `FontInfo::category` is `Option<FontCategory>`
(serialised only when set; TS `FontInfo.category`).

**Cuts inside letters** (`kasfont_cuts`, the 29-letter pangram of the K4 benchmark, each
letter planned on its own with the current defaults): every converted font now needs cuts
only for detached dots (i, j) — script 1 / 1 / 2 at 10 / 14 / 25 mm (was 1 / 4 / 5: its u, w
joints were 10 units beside the stem), the other fonts 0–2 as before; `kasnak-sans` /
`kasnak-block` 0 / 0 / 2. Test: `converted_letters_sew_without_inner_cuts`.

Widths are 0.92 × the measured widths (pull compensation makes satin columns sew slightly
heavier). Size cost: 342 KB of `.kasfont` data (about 234 KB gzip, of which about 10 KB gzip
are the stored routes); the web build loads the files separately (D-63).

### Chinese, Japanese and Korean (D-112)

![One text in each of the nine fonts, sewn at 20 mm](../ux/east-asian-lettering.png)

| name | style | source (SIL OFL 1.1) | characters |
|---|---|---|---|
| `kasnak-chinese-simplified` | plain | Noto Sans SC Thin | GB 2312 (6 763) |
| `kasnak-chinese-simplified-brush` | brush | Ma Shan Zheng Regular | GB 2312 |
| `kasnak-chinese-traditional` | plain | Noto Sans TC Thin | Big5 level 1 (5 401), bopomofo |
| `kasnak-chinese-traditional-kai` | regular script | LXGW WenKai TC Bold | Big5 level 1, bopomofo |
| `kasnak-japanese` | plain, round corners | M PLUS Rounded 1c Thin | 4 908 kanji of JIS X 0208, kana |
| `kasnak-japanese-brush` | brush | Yuji Syuku Regular | JIS X 0208 level 1 and 2, kana |
| `kasnak-korean` | plain | Noto Sans KR Thin | KS X 1001 (2 350 syllables), single letters |
| `kasnak-korean-serif` | serif (batang) | Gowun Batang Bold | KS X 1001 |
| `kasnak-korean-pen` | handwriting | Nanum Pen Script | KS X 1001 |

All have full-width punctuation, the Latin characters of their source, and about 90 characters that are common in
Chinese names but not in the standards (those the source has). The character sets are in `src/fonts/charsets/`.

- **Plain fonts from the thin weight** (`Params::monoline` + `Params::density`, `strokify::thin_to_satin`). The centre
  lines of a thin font are exact; those of a medium weight lose ticks and bend short corners. Each character then gets one
  column width: 0.52 × the distance between neighbouring parallel strokes (15th percentile; at most 0.62 × the 4th
  percentile), at most 62 units (66 Korean), so 鬱 sews thinner than 一 and stays open. Free ends run straight on to the
  outline, dots become squares, small rings keep a hole. `kasfont_census` compares centre lines and outline: 99.7 % or
  more in 99 % of the characters.
- **Brush and serif fonts from the outline** (`Params::crowded`): corners between short strokes are found on the raw
  centre line, ticks across a stroke are kept, the width of a tip is measured across the shape, and small rings keep a hole.
  Three more rules were tried and dropped because they made the overlap with the outline worse.
- **Letter height = character height** (`Options::east_asian`, `Source::fit_body`): the 20th to 80th percentile of the
  characters' bottom and top is put on 0…700, so a 20 mm text has 20 mm characters and Latin capitals about 16 mm.
- **Moves between the parts of a character** are left to the planner (`Scale::cut_moves`): cut, or hidden. The older
  fonts do so from defaults v9 (D-113).
- **Strokes that come back to themselves** (口 drawn in one go, the lower part of 言, an 8): the generator paired the two rails
  by the distances between their ends, or by the direction of their area, and got them the wrong way round; every stitch then
  fanned out from one corner. These fonts set `SatinParams::centre_line` on their columns, and the rungs decide
  (`satin::from_rails`). `kasfont_sewn` sews every character and measures the thread outside its columns: of 46 894
  characters at 20 mm only ! and ！ of the simplified brush font are over 5 % (11 %). The older fonts do so from defaults v9
  (D-113).
- **Underlay**: columns up to 2.5 mm get the centre run only (`LIGHT_UNDERLAY_MM`), because strokes cross so often.
- **Vertical text**: `Style::flags` bit 3 marks these fonts. Characters sit in square cells (`KasFont::cell`), full-width
  ones are centred by the cell and not by their ink, columns run from right to left, and punctuation, brackets, ー and
  small kana use the font's vertical forms (GSUB `vert`), stored at U+100000 + code point.
- `font_for_script(text)` picks a font: kana → Japanese, Korean letters → Korean, Chinese characters alone → the first
  of simplified, traditional and Japanese that has them all. `add_text` (AI tools, MCP) uses it when no font is given.
- **On the web** these fonts are not fetched at the start (`Builtin::on_demand`, `take_wanted_fonts`, `Engine::fonts_loaded`;
  docs/web.md).

Measured at 20 mm on about 50 common characters per font (`kasnak census --chars`): visible thread between parts in 12 of
474 characters, 1.4–2.3 cuts per character for 2.0–2.9 separate parts. Area under more than 6 thread layers at 25 mm:
plain 0.1–0.9 %, the others 0.4–2.2 % (`kasnak-serif` 1.7 %, `kasnak-script` 1.8 %).

Known limits: Korean text typed as single joining letters (Unicode NFD, for example copied from Mac file names) is not
put together; no ruby (furigana); "Make embroidery font" converts only the Latin, Greek and Cyrillic letters of a user's font; the plain Chinese and Korean fonts lack Ğ ğ and some Central European letters, as
their sources do (the text panel says so).

Rebuild: `KASNAK_FONT=kasnak-japanese KASNAK_FONT_PKGS=… cargo test -p kasnak-text --release build_builtin_fonts --
--ignored` (4–13 minutes per font, most of it the sewing routes; a rebuild that only adds characters takes 1–7 minutes,
see D-115).

### Cyrillic, Greek and Vietnamese (D-115)

![Words in Cyrillic, Greek and Vietnamese in eight built-in fonts, sewn at 12 mm](../ux/cyrillic-greek-vietnamese-lettering.png)

Every converted font got the letters its source has of: Cyrillic for Russian, Ukrainian, Belarusian, Bulgarian, Serbian,
Macedonian and Kazakh (U+0400–U+045F, Ґ Ғ Қ Ң Ү Ұ Һ Ә Ө and their lowercase, №: 115 characters), modern Greek with its
accents (72) and Vietnamese (Ơ ơ Ư ư, U+1EA0–U+1EF9, ₫: 95) (`recipes::more_scripts`). Kerning is now also measured
between Russian and Greek letters.

| font | Cyrillic | Greek | Vietnamese |
|---|---|---|---|
| `kasnak-script` | – (№ only) | – | all |
| `kasnak-line` | – (№ only) | 1 letter | all |
| `kasnak-brush`, `kasnak-serif`, `kasnak-slab`, `kasnak-geometric`, `kasnak-condensed`, `kasnak-rounded`, `kasnak-line-geometric` | all | 2–9 letters | all |
| `kasnak-hand`, `kasnak-round-display`, `kasnak-line-hand`, `kasnak-chinese-traditional-kai`, `kasnak-japanese` | all | all | all |
| `kasnak-line-script` | – | – | all but ₫ |
| `kasnak-small` | – | 4 letters | – |
| `kasnak-bubble`, `kasnak-chinese-simplified-brush` | – | – | – |
| `kasnak-chinese-simplified`, `kasnak-chinese-traditional`, `kasnak-korean` | Russian | without accents | all |
| `kasnak-japanese-brush` | Russian | without accents (no ς) | – |
| `kasnak-korean-serif` | – (№ only) | – | all |
| `kasnak-korean-pen` | – (№ only) | – | – |
| `kasnak-sans`, `kasnak-block` (drawn) | all | – | – |

**A rebuild never changes a character a font already has** (D-31): `build_builtin_fonts` merges the new conversion into
the old file (`recipes::add_new_chars`). Glyphs, kerning, metrics, style and stored routes of the old file stay byte for
byte; added are the characters it lacks, the helper glyphs they use (numbered after the old ones), the vertical forms of
added characters only, and kerning pairs with an added character; routes are planned only for added glyphs
(`convert::add_routes` keeps stored ones); the median stroke width is stored (`'W'`). Delete a font's file to build it
anew. `kasfont_kept` proves it against the old files (`KASNAK_OLD_FONTS`): it compares the decoded data and sews the
old characters with both files at 5 and 20 mm, weight 1 and 1.6. **Deliberate exception to D-31:** text that sewed empty
boxes for characters a font lacked now sews those letters (the text panel warned about them), with their own widths, so
the rest of such a line moves (test `letters_that_were_boxes_are_sewn_now`).

Today's converter gives every old glyph exactly for 22 fonts (the nine D-112 fonts included, which also shows the
sources are the files they were made from); for `kasnak-geometric` and `kasnak-line-geometric` 219 of 373, because
accent glyphs that new characters now name (Greek tonos) are referred to by those names. The kept glyphs are the old ones
either way.

Sewn and measured: `kasfont_sewn` (`KASNAK_CHARS` = only the new characters, 20 mm): none of the new characters of the
22 fonts that got some has more than 10 % of its thread outside its columns, one more than 5 % (`Э` of
`kasnak-condensed`, 8 %); their Latin letters: one over 5 % (`r` of `kasnak-small`, 6 %). `kasnak census` of the 114
Cyrillic letters of `kasnak-sans` / `kasnak-block`: nothing outside the letters, no extra cuts; clean 71–74 % (Latin
85–91 %), the rest is thread piled at joints like their `H X Y t f` (`Н Х Ү` are those letters; crossbars of `Ғ Ұ ђ ћ`),
short stitches and, at 20 mm, travel in `И М` like `N M`. Descenders (`Д Ц Щ Қ Ң`) stand a column width off the stems.
The font files grew from 17.96 to 18.52 MB.

**The app** (`packages/ui/src/lettering/scripts.ts`): a text with Cyrillic, Greek or Vietnamese letters finds the first
built-in font that has all its letters, the default font first, then `kasnak-geometric`, then the list (not the East
Asian fonts). New text in the default font changes font only when that font lacks a letter; other text keeps its font and
the text panel offers that font for the missing letters.

Known limits: Vietnamese typed with separate tone marks (U+0300, U+0301, U+0303, U+0309, U+0323 after the letter, as the
Windows Vietnamese keyboard types them) is not put together into the letters of the font; Greek is not drawn in
`kasnak-sans` / `kasnak-block` yet; no reader of these languages and no sew-out has checked the new letters.

### Arabic, Hebrew, Thai and Hindi (D-117)

![Bismillah and other words in the two Arabic fonts, sewn at 20 mm](../ux/arabic-lettering.png)

| name | style | source (SIL OFL 1.1) | letter height = | smallest size |
|---|---|---|---|---|
| `kasnak-arabic` | naskh | Noto Naskh Arabic Medium | the alef `ا` | 14 mm |
| `kasnak-arabic-kufi` | kufi | Reem Kufi Medium (RFN "Josefin Sans", renamed) | the alef `ا` | 12 mm |

Both cover Arabic, Persian and Urdu letters (پ چ ژ گ ک ی ٹ ڈ ڑ ں ہ ے…), the vowel marks, Arabic and Persian digits and
the digits 0–9. They are large fonts: the web app fetches them when a text first uses one.

**The design: the font's own shaping rules.** Arabic letters change shape by position, lam and alef become one letter,
and marks sit on anchors drawn for each letter; Thai stacks its marks and Devanagari forms conjuncts and moves vowel
signs. Rather than teach the engine each script, a converted font keeps the source font's shaping tables (`cmap GDEF
GSUB GPOS` and the metrics, no outlines and no names: section `L` of the `.kasfont`, `Options::layout`). Every glyph of
the source is converted and stored under its glyph id (U+F0000 + id); characters are only names for them. At layout
time `rustybuzz` shapes each run with these tables (`fonts/sew.rs`, `Shaper`) and the stitches come from the stored
glyphs. Fonts without the section shape character by character as before, so nothing changes for them.

- **Order of a line** (`bidi.rs`): one paragraph of the Unicode Bidirectional Algorithm without explicit embeddings
  (rules W1–W7, N1–N2, I1–I2, L1–L2; LRM, RLM and ALM work). The line takes the direction of its first letter; numbers
  and Latin words inside right-to-left text keep their own order; right-to-left runs are shaped right to left, which
  mirrors brackets. Bracket pairs follow rule N0 ("تطريز (Kasnak) app" reads "app (Kasnak) تطريز"), for `()`, `[]` and `{}`.
  Not done: explicit embeddings (LRE, RLI…).
- **Joined letters are one piece.** In writings whose letters connect (Arabic, and the headline scripts of India),
  where two glyphs meet (stroke ends within 50 units of each other at their common
  edge, both running across it; or an end that close to the other glyph's stroke), their strokes are put together in one
  glyph and the ends moved to one point (`KGlyph::joined`, `model::join_ends`). Never after a letter that joins
  only the one before it (ا د ر و…, Unicode joining type R) and never across a zero-width non-joiner, even where the
  font lets the letters touch. The router then sews the whole joined
  word in one go, with hidden travel under later columns: no cut and no thread over open cloth between connected
  letters. Such a group is one letter for per-letter changes and letter spacing, and is placed as one rigid piece on
  arcs and circles. Dots and vowel marks are sewn after the letters they belong to; the planner cuts or hides the moves.
- **Joining strokes are kept.** The converter drops short branches of the centre lines as spurs; a short branch that
  runs to the glyph's left or right edge is the stroke that joins the next letter and is kept (`Params::edges`).
- **Height** (`Options::height_of`): the alef is as tall as a capital in other fonts, so a 20 mm text has a 20 mm alef.
- **New text** typed in Arabic takes `kasnak-arabic` and keeps the centre alignment of new text (aligned right at the
  hoop centre it would reach out of the hoop on the left; Right is one click away); writings with marks far above and
  below also get a larger line spacing
  (`script_line_spacing`). The text field types and edits right to left (`dir="auto"`). `font_for_script` gives the
  same font to AI tools.

Measured at 20 mm (`kasfont_words`, sewn and planned as the app does; cuts include those between unjoined letters and
to dots):

| text | naskh: pieces / cuts / thread outside the columns | kufi |
|---|---|---|
| بسم الله الرحمن الرحيم | 9 / 12 / 0.1 % | 10 / 13 / 0.4 % |
| محمد | 1 / 0 / 0.0 % | 1 / 0 / 0.1 % |
| شكرا | 2 / 2 / 1.2 % | 2 / 3 / 0.7 % |
| بِسْمِ اللَّهِ (with vowel marks) | 3 / 8 / 0.1 % | 3 / 9 / 0.1 % |
| پچژگ یک | 3 / 8 / 0.4 % | 4 / 10 / 0.5 % |
| نقش 2026 | 5 / 8 / 0.4 % | 5 / 9 / 0.6 % |

`kasnak census --chars` (47 letters and digits, each alone, 14 and 20 mm): no needle points outside the letters, no extra
cuts and no bare cloth in either font; short stitches in 40–44 letters (naskh) and 18–24 (kufi), as many as in
`kasnak-serif`. The kufi letters with three dots (ث ش ة پ چ ژ) leave about 1.8 mm of thread between dots at 20 mm:
moves under 2 mm are not cut, as for the dot of i.

"Pieces" are the letters sewn on their own, in sewing order: in naskh exactly the groups the script joins (ا, ر, د, ژ…
never join the letter after them); kufi misses two joins (a final ن, پ before چ). Smallest size: at 10 mm the three dots of پ چ ژ ش run into one blob, at 12 mm they touch, at 14 mm
they are apart (naskh); the round kufi dots stay apart at 12 mm. Below 6 mm both sew a running stitch.

Known limits: in the kufi font a final ن after a joining letter keeps a small gap (about 0.8 mm at 40 mm), and an
initial پ before چ is sewn as its own piece although it touches; no reader of Arabic, Persian or Urdu and no sew-out has
checked the fonts yet; "Make embroidery font" does not keep shaping rules (user fonts stay Latin, Greek and Cyrillic);
system fonts still shape a mixed line as one run.

Rebuild: `KASNAK_FONT=kasnak-arabic,kasnak-arabic-kufi KASNAK_FONT_PKGS=… cargo test -p kasnak-text --release
build_builtin_fonts -- --ignored` (under a minute). Words: `KASNAK_FONT=… KASNAK_WORDS="محمد|شكرا" … kasfont_words`.

#### Hebrew

![Hebrew with and without vowel points, sewn at 20 mm](../ux/hebrew-lettering.png)

| name | style | source (SIL OFL 1.1) | letter height = | smallest size |
|---|---|---|---|---|
| `kasnak-hebrew` | sans | Noto Sans Hebrew Medium (also Latin letters, cantillation marks) | the letters (median of ב ה כ מ) | 10 mm |
| `kasnak-hebrew-serif` | serif | Frank Ruhl Libre Medium (also Latin letters) | the letters | 12 mm |

The same machinery as Arabic, without joins: the line reads from the right, vowel points and the shin and sin dots sit
where the font's `GPOS` puts them, final forms (ך ם ן ף ץ) are characters of their own, and brackets around a Latin word
are mirrored. New text typed in Hebrew takes `kasnak-hebrew`, stays centred and gets a line spacing of 1.7: ל
reaches 1.26 letter heights above the baseline, the final letters and qamats 0.36 below it, so lines 1.3 apart touch. Smallest size: below 10 mm
(sans) the dagesh runs into its letter and the points into each other; text without points sews clean at 8 mm.

Measured at 20 mm (`kasfont_words`; cuts are one per letter gap and per point):

| text | sans: cuts / thread outside the columns | serif |
|---|---|---|
| שלום | 3 / 1.6 % | 3 / 0.1 % |
| שָׁלוֹם | 6 / 1.5 % | 6 / 0.1 % |
| ירושלים | 6 / 1.5 % | 6 / 0.2 % |
| חג שמח 2026 | 8 / 1.0 % | 8 / 0.3 % |

`kasnak census --chars` (the 27 letters, 10 and 20 mm): no needle points outside the letters, no extra cuts, no visible
travel and no bare cloth in either font.

Known limits: no reader of Hebrew and no sew-out has checked the fonts; Frank Ruhl Libre has no cantillation marks
(טעמים, U+0591–05AF and U+05C4–05C6): in `kasnak-hebrew-serif` they are sewn as boxes (`kasnak-hebrew` has them, placed by
the font but not looked at).

#### Thai

![Thai in the modern and the looped style, sewn at 20 mm](../ux/thai-lettering.png)

| name | style | source (SIL OFL 1.1) | letter height = | smallest size |
|---|---|---|---|---|
| `kasnak-thai` | modern, without loops | Noto Sans Thai Medium | the consonants (median of ก ข ค ง จ น ม ร) | 10 mm |
| `kasnak-thai-looped` | traditional, with loops | Sarabun Medium (also Latin letters) | the consonants | 12 mm |

The shaper stacks the marks: a tone mark above an upper vowel, both moved aside from tall consonants (ป ฝ ฟ), sara am
split into its ring and tail, lower vowels clear of the descenders of ฎ ฏ ญ. A consonant with its marks is one letter.
The letter height is the height of the consonants, so marks stand out above and below like accents: multi-line text
needs room: the marks reach about 1.9 letter heights, so the default line spacing 1.3 lets them touch the next line, and new
Thai text gets 2.4 (`script_line_spacing`). Smallest
size: the loops of the looped style close up below 12 mm.

Measured at 20 mm (`kasfont_words`; Thai letters do not join, so cuts are one per letter gap and per mark):

| text | modern: cuts / thread outside the columns | looped |
|---|---|---|
| สวัสดี | 5 / 0.9 % | 5 / 0.3 % |
| ขอบคุณครับ | 9 / 0.7 % | 9 / 0.2 % |
| น้ำ ปี่ ฟ้า | 9 / 0.9 % | 9 / 0.4 % |
| ประเทศไทย 2026 | 13 / 0.3 % | 13 / 0.3 % |

`kasnak census --chars` (44 consonants and 10 Thai digits, 10 and 20 mm): no extra cuts and no bare cloth in either font;
visible travel in ผ ฝ (modern, 20 mm) and ญ ผ ฝ ห (looped); in the looped font a few needle points just outside ม (and ฏ at
20 mm). Short stitches in 29–40 of the 51 letters, as in the other fonts.

Known limits: no reader of Thai and no sew-out has checked the fonts; Thai has no spaces between words and the engine
never breaks lines by itself, so long lines are broken by hand; text whose font was chosen by hand keeps its line spacing.

#### Hindi (Devanagari)

![Hindi in the two Devanagari fonts, sewn at 20 mm](../ux/hindi-lettering.png)

| name | style | source (SIL OFL 1.1) | letter height = | smallest size |
|---|---|---|---|---|
| `kasnak-hindi` | sans | Noto Sans Devanagari Medium | the headline (median top of क न म प र स) | 12 mm |
| `kasnak-hindi-bold` | bold | Hind SemiBold (also Latin letters) | the headline | 12 mm |

For Hindi, Marathi, Nepali and Sanskrit. The shaper forms the conjuncts (क्ष त्र ज्ञ श्र, half forms, reph) and puts the vowel
sign ि before its consonant cluster; the headline joins the letters of a word, so a word is one piece routed and sewn
without a cut (`joins_script` covers the scripts of India). Matras above stand out like accents. Below 12 mm dense
conjuncts such as श्री close up.

Measured at 20 mm (`kasfont_words`):

| text | sans: pieces / cuts / thread outside the columns | bold |
|---|---|---|
| नमस्ते | 1 / 0 / 0.6 % | 1 / 0 / 1.1 % |
| हिन्दी | 1 / 0 / 0.3 % | 1 / 0 / 0.4 % |
| प्रेम | 1 / 0 / 0.4 % | 1 / 0 / 1.1 % |
| श्री कृष्ण | 2 / 1 / 0.4 % | 2 / 1 / 0.3 % |
| भारत 2026 | 4 / 4 / 0.8 % | 4 / 4 / 0.5 % |

`kasnak census --chars` (43 letters and 10 digits, 12 and 20 mm): no needle points outside the letters and no bare cloth in
either font; in `kasnak-hindi` the vowel letters ओ औ (and ऐ at 20 mm) get one cut more than their parts (the sign on top is
sewn as a part of its own) and ई ऐ show a little travel at 12 mm; `kasnak-hindi-bold` has neither.

Known limits: no reader of Hindi, Marathi, Nepali or Sanskrit and no sew-out has checked the fonts; a joined word is one
letter for per-letter changes and is placed as one rigid piece on arcs and circles; the Vedic marks were not looked at.

## D-64 (K4/K5 benchmark): joined run lettering, hollow outlines, regeneration speed

Code: `join.rs`, `hollow.rs`, `cache.rs`. Every output change for existing settings needs
generation defaults ≥ 4 (`JOIN_RUNS_VERSION`); `GlyphStitch::Outline` is new and works in every
version. Designs below v4 expand byte-identically: `regression_tests.rs` (K3 golden, v1/v2) and
`regression_k4_tests.rs` (936 K4 cases — overrides, borders, shadows, threads, vertical, letter
order, converted fonts, outline columns — at v1–v3, recorded from ffb3366).

### Joined running-stitch lettering (v4)
Between consecutive running-stitch letters of one thread (stroke fonts in run mode, converted
fonts in run mode, outline-font Run) and between the pieces of a hollow letter:
1. back along the letter just sewn (over its own stitches) to a point `P`;
2. across the gap to `Q` on the next letter — the only stitches on bare fabric;
3. along the next letter's lines (sewn over later) to its start, or a hollow piece simply
   starts at `Q`.

`P`, `Q` minimise `0.25 · (retrace + forward) + 2 · crossing + 1.0 · height above the baseline`,
and both must lie within `BASELINE_BAND` (12 %) of the cap height (≥ 0.6 mm) above the
baseline: letters are joined along the baseline, never across their middle. Crossings longer
than `MAX_CROSSING_MM` (10 mm) are left to the planner (cut). Travel is `StitchKind::Manual`
(`Text "A" (travel)`): retraces of hollow pieces reuse their needle points, travel along lines
uses 1.5 mm stitches, crossings the letter's stitch length. From v4 outline-font Run sews each
glyph's contours as one hollow piece (single pass, counters bridged), so letters have no cut
inside either.

### Hollow-outline lettering (`GlyphStitch::Outline`)
Every font kind: the letter area (stroke and converted fonts: their satin columns at the normal
satin width; TrueType / OpenType: the contours) is outlined. Each connected piece sews outer
edge → (bridge, counter twice, bridge back) for every counter → outer edge again, so every ring
is sewn twice in the same needle points and the piece ends where it started. Nominal stitch
length `clamp(0.11 · h, 1.2, 2.0)` mm (`hollow::outline_stitch_mm`, 1.54 mm at 14 mm). Pieces
join as above.

**Needle points of a ring** (D-64 follow-up): the area is flattened at 0.005 mm and measured on
a copy every 0.1 mm. Corners turning more than 100° within ±0.25 mm (serif tips, the apex of A)
get a needle point exactly; two such corners closer than 0.3 mm share one point half-way. Between
them a dynamic programme picks the needle points: every stitch at most 1.25 × nominal and within
0.145 mm of the flattened outline (≤ 0.15 mm of the true edge), minimising
`Σ ((length − nominal) / nominal)²`, so stitches are as long and even as the outline allows;
gentle curves are spread evenly and gentler corners (> 28°) attract a point. Spans between hard
corners shorter than 0.65 × nominal are merged when the outline allows. Bridges and crossings
are split into stitches of at most 1.25 × nominal.

Measured, "HAPPY HALLOWEEN" at 14 mm (`report_d64`, release; reference B: 0.50 connectors per
letter, 2 630 stitches and 4.1–4.6 min per 10 letters, 50 % of holes reused):

| | connectors / letter | stitches / 10 letters | min / 10 letters | holes reused |
|---|---|---|---|---|
| Run, v3 (before) | 0.93 (Arial 1.21) | 257–449 | 1.5–2.0 | 11–17 % |
| Run, v4 | 0.07–0.36 | 300–536 | 0.7–1.2 | 8–19 % |
| Outline (11 fonts) | 0.00–0.21 | 884–1 369 | 1.4–2.3 | 53–55 % |

Outline stitch length on the same text (`report_outline_lengths`): median 1.49–1.57 mm, p10
0.90–1.43, p90 1.61–1.68 (before the follow-up: 0.79–0.87 / 0.17–0.78 / 1.46–1.52; B: 1.53 /
0.92 / 1.75). The serif font's p10 (0.90) is set by its serif ends, 0.88 mm tall at 14 mm.
First use of Outline (D-64 follow-up 2): the needle-point programme decides fidelity on squared
distances (exact `hypot` only within 1e-9 of a bound) and skips chords lying on one straight
edge, and the shaper builds the hollow outlines of all new letters of a text side by side
(`cache::prefill`, up to 8 threads on the desktop, one after the other on the web) before
placing them. Output is byte-identical to ad8ecab (`regression_outline_tests.rs`, 198 cases).
A 20-letter line created in Outline in a fresh process (expand + sew + plan,
`profile_outline_fresh`, release): 9–16 ms for every built-in font (benchmark before: 56–99 ms
for converted fonts, 27–30 ms for stroke fonts); later edits 1.4–3.1 ms. On the web (no
threads) the hollow build costs about 30 ms for a converted-font line.

### Regeneration speed
- **Glyph memo** (`cache.rs`): the parts of a glyph (converted fonts: routed columns / runs;
  outline fonts: the stitch choice with its skeleton; hollow outlines: the area union) are kept
  per font, glyph and every setting that affects them (size, weight, stitch, underlay), in
  glyph-local mm, at most 8 192 glyphs. Editing a text re-sews only the letters that changed;
  a hit is identical to a fresh result.
- **font_info** of system fonts is measured once per (family, bold, italic).
- Converted fonts are decoded once per session (registry); routes are cached per glyph.

20-letter line "KASNAK EMBROIDERY 2026" (`report_regen_times`, release, ms):

| | expand (warm) | letter_layout | font_info warm | first expand |
|---|---|---|---|---|
| converted fonts, before | 15.6–29.1 | 17.4–28.2 | < 0.01 | 30–106 |
| converted fonts, after | 0.8–2.6 | 0.7–2.3 | < 0.01 | 17–73 (+ decode 10–16 once) |
| Arial, before / after | 7.8 / 0.3 | 9.1 / 0.3 | 18.5 / < 0.01 | — |

Stitch generation of the glyph objects (`kasnak-stitch`, 14–25 ms for converted fonts) and
planning (~1 ms) are unchanged, so a regeneration is about 17–30 ms. The first use of a
converted font still pays the route search of its glyphs (`builtin::route`).

## Specimen / visual review

`cargo run -p kasnak-text --example specimen [font] [out.svg]` writes an SVG sheet (default
`$CARGO_TARGET_DIR/specimen.svg`) with every glyph at 16 mm (satin drawn at its column width
with the computed end extensions, centre lines in red), sample sentences in English and
Turkish, weights 1.6 / 0.7, tiny bean text, running-stitch mode and all baselines. Never
commit the output. Hidden travel runs are drawn as thin dashed orange lines. Design aids
(ignored tests, run with `-- --ignored --nocapture`): `report_sewing_jumps` (authored pen-up
travel per glyph), `report_route_times`, `report_trims` (planned trims per size and glyph),
`report_glyph_joins` (`KASNAK_GLYPH`, `KASNAK_HEIGHT`: object entry/exit points),
`review_k4` (PNG sew-out previews of outline columns, effects, overrides and vertical text in
`$CARGO_TARGET_DIR/text-review/`, with stitch / trim counts), `review_skeleton`.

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
Wave K4 (`k4_tests.rs`, `effects.rs`, `info.rs`, `columns.rs`): overrides move / rotate / scale
(re-shaped satin width) / recolour only their letter, follow curved baselines, skip `\n` in
indices, neutral overrides change nothing, invalid ones are errors; alternating threads and
colour grouping; centre-out / left-to-right orders (also after overrides and vertically);
vertical stacking and alignment; border distance = offset (+ w/2) for run / bean / satin,
thread and order; shadow first, outside the letters, never thin tatami; 50-letter timing;
font info (built-in ranges, serde shape = TS, system fonts, serif > sans minimum); outline
columns for K X Y A T E H k x y (v3) while v2 keeps fills; 5 mm outline text without fills
or columns < 0.8 mm. **D-45 guard** (`regression_tests.rs`): 1 196 built-in cases (13 texts ×
23 settings × 2 fonts × 2 versions) plus system-font cases keyed by font-file hash, compared
with the K3 golden (exact hash on Windows, 1e-6-rounded hash everywhere).

## Known gaps

- No script style yet.
- Outline satin columns (LT-24) need generation defaults ≥ 3 (`OUTLINE_COLUMNS_VERSION`); until
  `DEFAULTS_VERSION` is raised, designs (v2) keep whole-glyph fills for branched letters.
  Junction areas show some fanned stitches where a column passes a junction; serifs shorter
  than the pruning limit are dropped; letters are routed inside, not across letters.
- Per-letter scaling does not re-flow neighbours (overlaps are the user's choice); more than 16
  distinct scales per text fall back to geometric scaling.
- Borders and shadows are computed on the unwarped letters; envelopes (engine) warp them with
  the letters. The border has no automatic satin underlay tuning beyond the text's underlay.
- Vertical text ignores the baseline (always a straight vertical axis).
- Chinese, Japanese and Korean system fonts are set vertically like Latin text (no cells, no vertical forms).
- No synthetic bold for system fonts; no text-on-path warping (glyphs are rigid), so very
  tight curves can make neighbours overlap.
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
