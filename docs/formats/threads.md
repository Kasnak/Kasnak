# Thread charts and color matching (`kasnak-threads`)

## API

```rust
pub struct ThreadChart { pub id: String, pub name: String, pub threads: Vec<Thread> }   // frozen
pub fn builtin_charts() -> Vec<ThreadChart>;                                            // frozen
pub fn ciede2000(a: Rgb, b: Rgb) -> f64;                                                // frozen
pub fn nearest_thread(color: Rgb, chart: &[Thread]) -> Option<usize>;                   // frozen

// Additions
pub struct Lab { pub l: f64, pub a: f64, pub b: f64 }
pub fn srgb_to_linear(c: u8) -> f64;
pub fn rgb_to_xyz(c: Rgb) -> [f64; 3];
pub fn xyz_to_lab(xyz: [f64; 3]) -> Lab;
pub fn rgb_to_lab(c: Rgb) -> Lab;
pub fn ciede2000_lab(a: Lab, b: Lab) -> f64;
pub fn ciede2000_lab_weighted(a: Lab, b: Lab, kl: f64, kc: f64, kh: f64) -> f64;
pub fn palette_distance(a: Rgb, b: Rgb) -> f64;          // fixed-palette metric (below)
pub fn palette_distance_lab(a: Lab, b: Lab) -> f64;
pub fn nearest_palette_thread(color: Rgb, chart: &[Thread]) -> Option<usize>;
pub const PALETTE_KL: f64 = 2.0;
pub fn nearest_color(color: Rgb, colors: impl IntoIterator<Item = Rgb>) -> Option<usize>;
pub fn chart_by_id(id: &str) -> Option<ThreadChart>;
pub fn extended_palette() -> Vec<Thread>;
pub fn pec_palette() -> Vec<Thread>;      // element k = PEC index k + 1
pub fn jef_palette() -> Vec<Thread>;      // element k = JEF index k + 1
pub fn pec_thread(index: u8) -> Option<Thread>;    // 1-based
pub fn jef_thread(index: u32) -> Option<Thread>;   // 1-based
pub fn default_threads(count: usize) -> Vec<Thread>;
pub const CHART_BASIC, CHART_EXTENDED, CHART_PEC, CHART_JEF, PEC_BRAND, JEF_BRAND, PEC_MATCHABLE;
```

## Color science

1. sRGB 8-bit → linear light with the IEC 61966-2-1 transfer function
   (`c ≤ 0.04045 ? c/12.92 : ((c+0.055)/1.055)^2.4`).
2. Linear RGB → CIE XYZ with the sRGB/D65 matrix; reference white
   X = 0.95047, Y = 1, Z = 1.08883 (the matrix row sums, so white maps exactly to L* = 100).
3. XYZ → CIELAB with the CIE `f(t)` (cube root above (6/29)³, linear below).
4. **CIEDE2000** (kL = kC = kH = 1) implemented from the published formula, including the
   G-adjusted a′, the hue-angle wrap rules, the mean-hue special cases (h̄′ = h1′ + h2′ when a
   chroma is zero), and the rotation term R_T. Verified against 22 test pairs from Sharma, Wu &
   Dalal (2005) to 1e-4, both argument orders.

`nearest_thread` converts the query once and returns the first index with the smallest ΔE00
(ties → lowest index). Use it for thread charts where a close match exists (brand charts).

### Fixed-palette mapping (PEC, JEF) — decision 2026-10-17

CIEDE2000 is calibrated for small differences, but the nearest entry of a 64/78-color machine
palette is often far away. Two artefacts showed up in QA:

- In the blue region the rotation term R_T can cancel most of a large distance: royal blue
  #0047ab was mapped to PEC "Peacock Blue" (#23465f, a dull teal) — R_T removed ≈ 250 of ≈ 370
  in the squared sum.
- With full lightness weight, dark or grey entries beat entries of the right hue (purple
  #6d2077 → PEC "Prussian Blue", hunter green → Black).

So the format writers (and the PES v5/v6 body-thread mapping) use `palette_distance`:
**CIEDE2000 with the textile parametric factor kL = 2** (CIE practice for textiles: lightness
differences count half, so hue and chroma weigh relatively more) **and without R_T**. For close
matches it ranks like ΔE00 (every palette color still maps to itself). Results: royal blue →
PEC "Blue" / JEF "Navy Blue", purple → PEC "Purple" / JEF "Royal Purple", hunter green → PEC
"Deep Green". Alternatives evaluated and rejected (compare with
`cargo run -p kasnak-threads --example palette_map`): plain ΔE00, ΔE00 plus a CIE76 hue term
(it favours neutral entries: olive → Dark Gray), ΔE00 without R_T only (purple still → Prussian
Blue), CIE76 (over-weights chroma: red → Deep Rose).

The second QA case, red #c8102e → Janome "Dark Brown", is **not** an error: that entry's RGB
(165, 42, 42) is a deep red of nearly the same hue, and every metric picks it; only the
published name is surprising.

## Built-in charts (`builtin_charts()`, in this order)

| id | Entries | Content |
|---|---|---|
| `kasnak-basic` | 10 | `kasnak_core::defaults::default_palette()` — always first |
| `kasnak-extended` | 60 | Kasnak's own selection of common embroidery colors (neutrals, reds/pinks, oranges/yellows, greens, blues, purples, browns); every pair differs by ΔE00 ≥ 5 (tested) |
| `brother-pec` | 64 | fixed PEC palette; `code` = PEC index, `brand` = `Brother PEC palette` |
| `janome-jef` | 78 | fixed JEF palette; `code` = JEF index, `brand` = `Janome JEF palette` |

The fixed palettes are interoperability facts copied as data (names and RGB values) from the
public format descriptions on the EduTech Wiki ("Embroidery format PEC" / "Embroidery format
JEF"); the source is named in `charts.rs`. Both tables were re-verified entry by entry (index ↔
name ↔ RGB) against the pages' raw wiki source on 2026-10-17: PEC is identical. In the JEF
table the RGB values are kept as published (the RGB value is what other software associates
with an index), but four published **names** contradict their colors and are corrected:

| JEF index | RGB | Published name | Kasnak name |
|---|---|---|---|
| 73 | 255, 229, 5 (yellow) | Ocean Blue | Yellow Ocher (swapped with 76) |
| 74 | 250, 122, 122 (light red) | Sepia (duplicate of 57) | Light Coral |
| 75 | 107, 224, 0 (green) | Royal Purple (duplicate of 41) | Bright Green |
| 76 | 56, 108, 174 (blue) | Yellow Ocher | Ocean Blue (swapped with 73) |

The source's "Nave Blue" (30) is a typo for "Navy Blue". A test (`chart_names_match_their_colors`)
checks every built-in chart: the head color word of a name (blue, yellow, green, red, pink,
purple/violet/lilac, brown, orange, gold, grey, white, black) must fit the entry's hue,
saturation and value. PEC entries 62–64 are applique markers and are excluded from automatic
matching (`PEC_MATCHABLE = 61`).

`default_threads(n)` gives threads for formats without colors (DST, EXP): the basic colors
ordered for contrast on a light background (Royal Blue, Red, Green, Orange, Purple, Black,
Yellow, Brown, Grey, White), then the extended palette, cycling; neighbours always differ.

## Not included (decision)

No brand charts (Madeira, Isacord, Robison-Anton, Sulky, …) yet. They must come from the
manufacturers' public color cards or community contributions — never from other software
installations — and will be added as separate data files later.
