//! # kasnak-text
//!
//! Lettering (owned by the **text team**): turns a `Shape::Text` object into ordinary
//! embroidery objects (one per pen stroke or glyph outline) that `kasnak-stitch` sews.
//! See `PLAN.md` §6.11 and `docs/engine/lettering.md`.
//!
//! ## Fonts
//! - **Built-in stroke fonts** (`FontRef::Builtin`: `kasnak-sans` (default, geometric) and
//!   `kasnak-block` (squared)): original single-line designs shipped in the binary (AGPL,
//!   no third-party font data; ASCII, Turkish, Latin-1 and most Latin Extended-A). Every
//!   stroke becomes an **open** `Shape::Path` (the satin centre line) sewn as
//!   `StitchKind::Satin` with `SatinParams::width` derived from the height and weight, or
//!   as a running/bean stitch for tiny text. Available on every target, including the web.
//! - **System fonts** (`FontRef::System`, desktop only): discovered with `fontdb`, shaped
//!   with `rustybuzz` (kerning, ligatures, marks), outlines converted to **closed**
//!   `Shape::Path` objects (holes as subpaths) sewn as satin, fill or run. Fonts are read
//!   locally at runtime and never bundled or redistributed.
//! - **Converted embroidery fonts** (`FontRef::Builtin`, D-55): open fonts (SIL OFL) converted
//!   by [`convert_font`] into `.kasfont` (centre-line strokes with width profiles sewn as
//!   `Shape::Column` satin, see `fonts/`), shipped in `assets/fonts/` with their licences.
//! - **Embedded fonts** (`FontRef::Embedded { asset }`): a `.kasfont` or TrueType / OpenType
//!   file from the design assets, via [`expand_text_with_assets`]; every target.
//!
//! ## Layout
//! Lines split at `\n`, `line_spacing × height_mm` apart; `letter_spacing` (mm) between
//! clusters; `align` relative to the origin, which is the baseline anchor of the first line.
//! Baselines: straight, arc (anchor on the arc's apex), circle (centred on the origin) and
//! any path (glyphs placed by arc length and rotated to the local direction).
//!
//! ## Stitch angle
//! `TextSpec::angle_deg = Some(a)` sets fill rows to `a` and turns satin into fixed-angle
//! satin at `a`, both measured in each glyph's frame (so `a + glyph rotation` on curved
//! baselines) and normalised to [0, 180); runs are unaffected. `None` keeps automatic
//! satin and the default fill angle.
//!
//! ## Output
//! Glyph objects are in the text object's local coordinates and copy its `thread`,
//! `locks`, `underlay`, `visible` flag and `transform` (the stitch generator applies the
//! transform). They get fresh ids and names like `Text "A"`. Built-in glyphs are sewn in a
//! routed order: strokes are ordered and oriented so each starts where the needle is, with
//! hidden travel runs (`Text "A" (travel)`, no locks, no underlay) along strokes sewn later;
//! `Underlay::Auto` on their satin strokes becomes the lettering underlay, whose columns end
//! back at their start (see `docs/engine/lettering.md`, "Sewing route").
//!
//! ## Frozen public API (do not change signatures without the PM)
//! - [`expand_text`], [`system_font_families`], [`builtin_font_names`]

mod bidi;
mod builtin;
mod cache;
mod columns;
mod convert;
mod effects;
mod fonts;
mod hollow;
mod info;
mod join;
mod layout;
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
mod outline;
mod stroke;
#[cfg(not(target_arch = "wasm32"))]
mod system;

use kasnak_core::{Error, Object, Result, Shape, StitchKind, TextSpec};

pub use convert::{
    ConvertedFont, KASFONT_EXTENSION, LICENCE_NOTE, MAX_FONT_BYTES, convert_font, font_asset_name,
};
pub use effects::{
    BORDER_SUFFIX, JOIN_RUNS_VERSION, LetterPlacement, MAX_LETTER_SCALE, OUTLINE_COLUMNS_VERSION,
    SHADOW_SUFFIX,
};
pub use hollow::{OUTLINE_PASSES, outline_stitch_mm};
pub use info::{FontCategory, FontInfo, FontKind, MIN_COLUMN_MM, font_info, font_info_with_assets};
pub use join::{BASELINE_BAND, MAX_CROSSING_MM};
pub use layout::VERTICAL_LETTER_STEP;
pub use outline::{AUTO_SATIN_MAX_WIDTH_MM, GLYPH_FILL_ANGLE_DEG, TINY_OUTLINE_TEXT_MM};
pub use stroke::{
    MAX_SATIN_WIDTH_MM, MAX_SATIN_WIDTH_RATIO, MIN_SATIN_WIDTH_MM, SATIN_WIDTH_RATIO, TINY_STROKE_TEXT_MM,
};

/// Name suffix of hidden travel runs between the strokes of a glyph (`Text "E" (travel)`).
pub const TRAVEL_SUFFIX: &str = "(travel)";

/// Longest text accepted by [`expand_text`] (characters).
pub const MAX_TEXT_CHARS: usize = 10_000;

/// Expand a `Shape::Text` object into glyph objects.
///
/// Returned objects use the text object's `thread`, `locks` and `transform`, and are in the
/// text object's local coordinates (the transform is applied later by the stitch generator).
/// The text is laid out so its baseline anchor is at the origin.
///
/// Empty (or white-space only) text gives `Ok(vec![])`. Characters missing from a built-in
/// font are drawn as a box. Errors: not a text object, invalid sizes or baseline,
/// unknown built-in font, system font not installed (or not available on this platform),
/// embedded fonts (not supported yet).
///
/// Glyph stitch parameters follow generation defaults version 1 (D-31): use
/// [`expand_text_with`] to expand with the design's `settings.defaults_version`.
pub fn expand_text(object: &Object) -> Result<Vec<Object>> {
    expand_text_with(object, 1)
}

/// [`expand_text`] for a design made with generation defaults `defaults_version` (D-31, D-48).
/// Glyph satins use the satin defaults of that version: version 1 = fixed spacing and no push
/// compensation (exactly as before wave K2), version ≥ 2 = automatic spacing and push
/// compensation (`SatinParams::default()`). Everything else is identical across versions.
pub fn expand_text_with(object: &Object, defaults_version: u32) -> Result<Vec<Object>> {
    expand_text_with_assets(object, defaults_version, &|_| None)
}

/// [`expand_text_with`] for a design whose assets are available: `assets` maps an asset name
/// to its bytes. Needed for `FontRef::Embedded { asset }` (a `.kasfont` from
/// [`convert_font`] or a plain TrueType / OpenType file); every other font expands exactly
/// as with [`expand_text_with`]. A missing font asset is an `Error::Invalid`.
pub fn expand_text_with_assets(
    object: &Object,
    defaults_version: u32,
    assets: &dyn Fn(&str) -> Option<std::sync::Arc<Vec<u8>>>,
) -> Result<Vec<Object>> {
    // Portable maths for new designs (D-120), whoever calls.
    let _maths = kasnak_core::fmath::Scope::for_version(defaults_version);
    let mut glyphs = expand_text_v2(object, assets, defaults_version)?;
    if defaults_version < 2 {
        for g in &mut glyphs {
            if let kasnak_core::StitchKind::Satin(p) = &mut g.stitch {
                p.auto_spacing = false;
                p.push_comp = Some(0.0);
            }
        }
    }
    if defaults_version >= NO_HOPS_VERSION {
        drop_hops(&mut glyphs);
    }
    Ok(glyphs)
}

/// First defaults version in which the halves of a stroke cut at a crossing just meet.
pub const JOINED_STROKES_VERSION: u32 = 8;
/// First defaults version whose hidden travel inside letters makes no hops ([`drop_hops`]).
pub const NO_HOPS_VERSION: u32 = 8;
/// First defaults version in which the rungs of every converted font's columns say how the two rails pair:
/// a stroke that crosses itself or comes back to its own start (an `8`) is no longer sewn as a fan.
pub const PAIRED_BY_RUNGS_VERSION: u32 = 9;
/// First defaults version in which no converted font sews a move between the parts of a letter (to an
/// accent) across open cloth.
pub const CUT_MOVES_VERSION: u32 = 9;
/// Travel points closer than this (mm) to the one before or to the end are left out (the
/// shortest stitch of most machine profiles).
const MIN_HOP_MM: f64 = 0.3;

/// Hidden travel passes the joint of two strokes and then the start of the next one, which can lie
/// 0.1 mm beside it: one tiny stitch. Keep the ends (the strokes' own needle points) and leave out
/// points nearer than a stitch; travel that is no longer than that goes (the planner joins it).
fn drop_hops(objects: &mut Vec<Object>) {
    objects.retain_mut(|o| {
        if !effects::is_travel(o) {
            return true;
        }
        let Shape::Path { path } = &mut o.shape else { return true };
        let [sub] = path.subpaths.as_mut_slice() else { return true };
        let (Some(first), Some(end)) = (sub.nodes.first().map(|n| n.p), sub.nodes.last().map(|n| n.p)) else {
            return true;
        };
        let (last, mut kept, mut i) = (sub.nodes.len() - 1, first, 0);
        sub.nodes.retain(|n| {
            let keep = i == 0 || i == last || (n.p.dist(kept) >= MIN_HOP_MM && n.p.dist(end) >= MIN_HOP_MM);
            if keep {
                kept = n.p;
            }
            i += 1;
            keep
        });
        sub.nodes.len() > 2 || first.dist(end) >= MIN_HOP_MM
    });
}

/// Where every letter of a text object sits, for the per-letter handles of the lettering UI
/// (LT-10): one [`LetterPlacement`] per letter that sews something, in reading order, in the
/// text object's local mm (before its transform and envelope), with the letter's
/// `GlyphOverride` applied exactly as [`expand_text`] applies it. Same errors as
/// [`expand_text`]; empty text gives `Ok(vec![])`.
pub fn letter_layout(object: &Object) -> Result<Vec<LetterPlacement>> {
    letter_layout_with_assets(object, &|_| None)
}

/// [`letter_layout`] with the design's assets (needed for `FontRef::Embedded`).
pub fn letter_layout_with_assets(
    object: &Object,
    assets: &dyn Fn(&str) -> Option<std::sync::Arc<Vec<u8>>>,
) -> Result<Vec<LetterPlacement>> {
    let Shape::Text(spec) = &object.shape else {
        return Err(Error::Invalid("letter_layout: the object is not a text object".into()));
    };
    validate(spec)?;
    let text: String = spec.text.chars().filter(|&c| c != '\r').collect();
    if text.trim().is_empty() {
        return Ok(Vec::new());
    }
    let version = kasnak_core::defaults::DEFAULTS_VERSION;
    let lines = fonts::shape(&spec.font, &text, spec, &object.underlay, assets, version)?;
    let shaper = |s: &TextSpec| fonts::shape(&s.font, &text, s, &object.underlay, assets, version);
    effects::letter_layout(object, spec, lines, &shaper)
}

/// Expansion with the current satin defaults (callers pick the version above; the version
/// only gates generator changes such as outline satin columns, LT-24).
fn expand_text_v2(object: &Object, assets: fonts::AssetLookup, defaults_version: u32) -> Result<Vec<Object>> {
    let Shape::Text(spec) = &object.shape else {
        return Err(Error::Invalid("expand_text: the object is not a text object".into()));
    };
    validate(spec)?;
    let text: String = spec.text.chars().filter(|&c| c != '\r').collect();
    if text.trim().is_empty() {
        return Ok(Vec::new());
    }
    let lines = fonts::shape(&spec.font, &text, spec, &object.underlay, assets, defaults_version)?;
    if !effects::is_plain(spec, &lines, defaults_version) {
        // Wave K4 features (overrides, effects, vertical text, letter order, outline columns).
        let shaper =
            |s: &TextSpec| fonts::shape(&s.font, &text, s, &object.underlay, assets, defaults_version);
        return effects::expand(object, spec, lines, &shaper, defaults_version);
    }
    let placements = layout::place_lines(&lines, spec)?;

    // Plain text: exactly the pre-K4 output (D-45).
    let mut out = Vec::new();
    for (line, placed) in lines.iter().zip(&placements) {
        for (glyph, pl) in line.iter().zip(placed) {
            for part in &glyph.parts {
                out.push(glyph_object(
                    object,
                    spec,
                    &glyph.label,
                    part,
                    &pl.transform,
                    pl.rotation.to_degrees(),
                ));
            }
        }
    }
    Ok(out)
}

/// One glyph object: `part` placed by `transform`, stitch angle measured in a frame rotated
/// by `frame_rotation_deg`, settings copied from the text object (thread included; callers
/// change it for multi-colour lettering).
fn glyph_object(
    object: &Object,
    spec: &TextSpec,
    label: &str,
    part: &layout::Part,
    transform: &kasnak_core::Affine,
    frame_rotation_deg: f64,
) -> Object {
    let mut stitch = part.stitch.clone();
    apply_angle(&mut stitch, spec.angle_deg, frame_rotation_deg);
    let name =
        if part.travel { format!("Text \"{label}\" {TRAVEL_SUFFIX}") } else { format!("Text \"{label}\"") };
    let mut o = Object::new(part.shape(transform), stitch, object.thread).with_name(name);
    o.transform = object.transform;
    o.underlay = part.underlay.clone().unwrap_or_else(|| object.underlay.clone());
    o.locks = object.locks.clone();
    if part.travel {
        o.locks.tie_in = false;
        o.locks.tie_off = false;
    }
    o.visible = object.visible;
    o
}

#[cfg(not(target_arch = "wasm32"))]
fn shape_system(
    family: &str,
    bold: bool,
    italic: bool,
    text: &str,
    spec: &TextSpec,
) -> Result<Vec<layout::ShapedLine>> {
    let face = system::load(family, bold, italic)?;
    outline::shape_lines(&face.bytes, face.index, face.synthetic_italic, text, spec)
}

#[cfg(target_arch = "wasm32")]
fn shape_system(
    family: &str,
    _bold: bool,
    _italic: bool,
    _text: &str,
    _spec: &TextSpec,
) -> Result<Vec<layout::ShapedLine>> {
    Err(Error::Unsupported(format!(
        "system fonts are not available in the web edition (font \"{family}\"); use a built-in font"
    )))
}

fn validate(spec: &TextSpec) -> Result<()> {
    let finite_pos = |v: f64| v.is_finite() && v > 0.0;
    if !finite_pos(spec.height_mm) || spec.height_mm > 2000.0 {
        return Err(Error::Invalid(format!(
            "text height must be between 0 and 2000 mm, got {}",
            spec.height_mm
        )));
    }
    if !finite_pos(spec.weight) || spec.weight > 10.0 {
        return Err(Error::Invalid(format!("text weight must be between 0 and 10, got {}", spec.weight)));
    }
    if !spec.letter_spacing.is_finite() || !spec.line_spacing.is_finite() {
        return Err(Error::Invalid("letter and line spacing must be finite numbers".into()));
    }
    if spec.text.chars().count() > MAX_TEXT_CHARS {
        return Err(Error::Invalid(format!("text is longer than {MAX_TEXT_CHARS} characters")));
    }
    if spec.angle_deg.is_some_and(|a| !a.is_finite()) {
        return Err(Error::Invalid("text stitch angle must be a finite number".into()));
    }
    effects::validate(spec)
}

/// Stitch angles of one glyph object. `glyph_rotation_deg` is the glyph's rotation on its
/// baseline (clockwise positive), so angles are measured in the glyph's own frame.
///
/// - `angle = None` (automatic): fill rows keep their default angle relative to the glyph
///   (normalised to (-180, 180]); satin turns with the strokes (`SatinParams::angle_deg`
///   stays `None`).
/// - `angle = Some(a)`: fill rows at `a + rotation`, satin fixed at `a + rotation`, both
///   normalised to [0, 180).
///
/// Running stitches have no angle and are never changed.
fn apply_angle(stitch: &mut StitchKind, angle: Option<f64>, glyph_rotation_deg: f64) {
    match (stitch, angle) {
        (StitchKind::Fill(f), None) => f.angle_deg = normalize_degrees(f.angle_deg + glyph_rotation_deg),
        (StitchKind::Fill(f), Some(a)) => f.angle_deg = normalize_half_turn(a + glyph_rotation_deg),
        (StitchKind::Satin(s), Some(a)) => s.angle_deg = Some(normalize_half_turn(a + glyph_rotation_deg)),
        _ => {}
    }
}

fn normalize_degrees(a: f64) -> f64 {
    let a = a.rem_euclid(360.0);
    if a > 180.0 { a - 360.0 } else { a }
}

/// Stitch directions repeat every half turn: map to [0, 180).
fn normalize_half_turn(a: f64) -> f64 {
    let a = a.rem_euclid(180.0);
    // rem_euclid can round up to exactly 180 for tiny negative inputs.
    if a >= 180.0 { 0.0 } else { a }
}

/// Font family names available on this system, sorted and de-duplicated.
/// Always empty on `wasm32` (no system font access in browsers).
///
/// The first call scans the system font directories (can take a moment); the result is
/// cached for the life of the process.
pub fn system_font_families() -> Vec<String> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        system::families()
    }
    #[cfg(target_arch = "wasm32")]
    {
        Vec::new()
    }
}

/// Names of the built-in Kasnak fonts (`FontRef::Builtin { name }`), default first
/// (`kasnak_core::DEFAULT_BUILTIN_FONT`): the original stroke fonts, then the embroidery fonts
/// converted from open fonts (D-55, `assets/fonts/README.md`).
pub fn builtin_font_names() -> Vec<String> {
    builtin::FONT_NAMES.iter().copied().chain(fonts::registry::names()).map(|s| s.to_string()).collect()
}

/// Whether the converted built-in fonts are compiled in (default). With the `external-fonts`
/// feature (the web build, D-63) the host registers them with [`register_builtin_font`].
pub const BUILTIN_FONTS_BUNDLED: bool = fonts::registry::BUNDLED;

/// The converted built-in fonts as `(name, file name)`: the `.kasfont` files in
/// `crates/kasnak-text/assets/fonts/` a host must register when they are not compiled in.
pub fn builtin_font_files() -> Vec<(&'static str, &'static str)> {
    fonts::registry::FONTS.iter().filter(|f| !f.on_demand).map(|f| (f.name, f.file)).collect()
}

/// The large built-in fonts (Chinese, Japanese, Korean; D-112) as `(name, file name)`: a host that
/// does not compile them in registers one when a text asks for it ([`take_wanted_fonts`]).
pub fn on_demand_font_files() -> Vec<(&'static str, &'static str)> {
    fonts::registry::FONTS.iter().filter(|f| f.on_demand).map(|f| (f.name, f.file)).collect()
}

/// The large built-in fonts asked for since the last call that are not registered yet. The host
/// registers them and lays the text out again. Always empty in the default build.
pub fn take_wanted_fonts() -> Vec<&'static str> {
    fonts::registry::take_wanted()
}

fn is_han(c: char) -> bool {
    matches!(c, '\u{3400}'..='\u{9FFF}' | '\u{F900}'..='\u{FAFF}')
}

fn is_kana(c: char) -> bool {
    matches!(c, '\u{3041}'..='\u{30FF}')
}

fn is_korean(c: char) -> bool {
    matches!(c, '\u{AC00}'..='\u{D7A3}' | '\u{3131}'..='\u{318E}')
}

/// Does the text have Chinese, Japanese or Korean characters?
pub fn is_east_asian(text: &str) -> bool {
    text.chars().any(|c| is_han(c) || is_kana(c) || is_korean(c))
}

/// Built-in font for text with Chinese, Japanese, Korean, Arabic, Hebrew, Thai or Devanagari characters, `None` for other text: kana →
/// Japanese, Korean letters → Korean, Arabic letters → Arabic, Hebrew → Hebrew, Thai → Thai, Devanagari → Hindi (D-117); Chinese characters alone → the first
/// of simplified, traditional and Japanese that has them all.
pub fn font_for_script(text: &str) -> Option<&'static str> {
    if text.chars().any(|c| matches!(c, '\u{0600}'..='\u{06FF}' | '\u{0750}'..='\u{077F}' | '\u{FB50}'..='\u{FDFF}' | '\u{FE70}'..='\u{FEFC}')) {
        return Some("kasnak-arabic");
    }
    if text.chars().any(|c| matches!(c, '\u{0590}'..='\u{05FF}' | '\u{FB1D}'..='\u{FB4F}')) {
        return Some("kasnak-hebrew");
    }
    if text.chars().any(|c| ('\u{0E00}'..='\u{0E7F}').contains(&c)) {
        return Some("kasnak-thai");
    }
    if text.chars().any(|c| ('\u{0900}'..='\u{097F}').contains(&c)) {
        return Some("kasnak-hindi");
    }
    if text.chars().any(is_kana) {
        return Some("kasnak-japanese");
    }
    if text.chars().any(is_korean) {
        return Some("kasnak-korean");
    }
    if !text.chars().any(is_han) {
        return None;
    }
    let covers = |name: &&&str| {
        fonts::registry::font(name)
            .is_some_and(|f| text.chars().filter(|&c| is_han(c)).all(|c| f.glyph(c).is_some()))
    };
    let fonts = ["kasnak-chinese-simplified", "kasnak-chinese-traditional", "kasnak-japanese"];
    Some(fonts.iter().find(covers).unwrap_or(&fonts[0]))
}

/// Line spacing new text in a built-in font of another writing gets: its marks above and below need the room
/// (D-117). `None`: the default.
pub fn script_line_spacing(font: &str) -> Option<f64> {
    if font.starts_with("kasnak-thai") {
        Some(2.4)
    } else if font.starts_with("kasnak-hebrew") {
        Some(1.7)
    } else {
        None
    }
}

/// Hand over the `.kasfont` file of the converted built-in font `name` (see
/// [`builtin_font_files`]). Register every file before laying out text; a font already
/// available (compiled in, or registered before) is kept. Errors: unknown name, broken file.
pub fn register_builtin_font(name: &str, bytes: &[u8]) -> Result<()> {
    fonts::registry::register(name, bytes)
}

/// Converted built-in fonts that are not available (not compiled in and not registered).
/// Always empty in the default build.
pub fn missing_builtin_fonts() -> Vec<&'static str> {
    fonts::registry::missing()
}

/// Characters covered by a built-in font (sorted), or `None` for an unknown font name.
/// Other characters are drawn as a box; combining accents (U+0300 block) are attached to
/// the preceding letter.
pub fn builtin_font_chars(name: &str) -> Option<Vec<char>> {
    match builtin::font(name) {
        Some(f) => Some(f.chars()),
        None => fonts::registry::font(name).map(|f| f.chars()),
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod d64_tests;
#[cfg(test)]
mod k4_tests;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod regression_k4_tests;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod regression_outline_tests;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod regression_tests;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod review_tests;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod sew_tests;
#[cfg(test)]
mod tests;

#[cfg(test)]
mod version_tests {
    use super::*;
    use kasnak_core::{GlyphStitch, StitchKind, TextSpec};

    fn satin_text() -> Object {
        let spec = TextSpec { text: "Ab".into(), glyph_stitch: GlyphStitch::Satin, ..TextSpec::default() };
        Object::new(Shape::Text(spec), StitchKind::Run(Default::default()), 0)
    }

    #[test]
    fn version_1_glyph_satins_keep_the_old_parameters() {
        let o = satin_text();
        let v1 = expand_text(&o).unwrap();
        let kinds = |gs: &[Object]| gs.iter().map(|g| g.stitch.clone()).collect::<Vec<_>>();
        assert_eq!(kinds(&v1), kinds(&expand_text_with(&o, 1).unwrap()));
        let v2 = expand_text_with(&o, 2).unwrap();
        let satins = |gs: &[Object]| -> Vec<kasnak_core::SatinParams> {
            gs.iter()
                .filter_map(|g| if let StitchKind::Satin(p) = &g.stitch { Some(p.clone()) } else { None })
                .collect()
        };
        let (s1, s2) = (satins(&v1), satins(&v2));
        assert!(!s1.is_empty() && s1.len() == s2.len());
        for (a, b) in s1.iter().zip(&s2) {
            assert!(!a.auto_spacing && a.push_comp == Some(0.0), "v1 = fixed spacing, push off");
            assert!(b.auto_spacing && b.push_comp.is_none(), "v2 = current defaults");
            let mut a2 = a.clone();
            a2.auto_spacing = true;
            a2.push_comp = None;
            assert_eq!(&a2, b, "only those two fields differ");
        }
    }
}
