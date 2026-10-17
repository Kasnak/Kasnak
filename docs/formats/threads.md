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
(ties → lowest index). Note that CIEDE2000 is designed for small differences: when nothing in a
chart is close, it weighs lightness strongly and can pick a less saturated entry (e.g. a vivid
azure maps to Janome "Bright Blue"). That is the specified behaviour (PLAN.md §12.1).

## Built-in charts (`builtin_charts()`, in this order)

| id | Entries | Content |
|---|---|---|
| `kasnak-basic` | 10 | `kasnak_core::defaults::default_palette()` — always first |
| `kasnak-extended` | 60 | Kasnak's own selection of common embroidery colors (neutrals, reds/pinks, oranges/yellows, greens, blues, purples, browns); every pair differs by ΔE00 ≥ 5 (tested) |
| `brother-pec` | 64 | fixed PEC palette; `code` = PEC index, `brand` = `Brother PEC palette` |
| `janome-jef` | 78 | fixed JEF palette; `code` = JEF index, `brand` = `Janome JEF palette` |

The fixed palettes are interoperability facts copied as data (names and RGB values) from the
public format descriptions on the EduTech Wiki ("Embroidery format PEC" / "Embroidery format
JEF"); the source is named in `charts.rs`. In the public JEF table the names of entries 73–76
do not match their RGB values; they are kept verbatim because the RGB value is what defines the
index. PEC entries 62–64 are applique markers and are excluded from automatic matching
(`PEC_MATCHABLE = 61`).

`default_threads(n)` gives threads for formats without colors (DST, EXP): the basic colors
ordered for contrast on a light background (Royal Blue, Red, Green, Orange, Purple, Black,
Yellow, Brown, Grey, White), then the extended palette, cycling; neighbours always differ.

## Not included (decision)

No brand charts (Madeira, Isacord, Robison-Anton, Sulky, …) yet. They must come from the
manufacturers' public color cards or community contributions — never from other software
installations — and will be added as separate data files later.
