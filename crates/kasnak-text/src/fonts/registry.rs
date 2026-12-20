//! The built-in converted embroidery fonts (`assets/fonts/*.kasfont`, D-55): open fonts (SIL
//! Open Font License 1.1) converted with [`crate::convert`] and tuned for sewing. Each font's
//! licence and provenance is in `assets/fonts/<name>/` (see `assets/fonts/README.md`).
//!
//! By default the font files are compiled in. With the `external-fonts` feature (the web build,
//! D-63) they are not: the host loads the files ([`FONTS`] names them) and hands them over with
//! [`register`] before any text is laid out; a font that was not registered is missing.

use std::sync::{Mutex, OnceLock};

use super::model::KasFont;

/// One built-in converted font.
pub(crate) struct Builtin {
    /// Name used in `FontRef::Builtin { name }` (case-insensitive).
    pub name: &'static str,
    /// File name in `assets/fonts/`.
    pub file: &'static str,
    /// The compiled-in font file; empty with the `external-fonts` feature.
    pub bytes: &'static [u8],
    /// A large font (thousands of characters): with `external-fonts` the host loads it only when a
    /// text asks for it ([`take_wanted`]).
    pub on_demand: bool,
}

/// The bytes of `assets/fonts/<file>`, or nothing when the fonts are loaded at run time.
#[cfg(not(feature = "external-fonts"))]
macro_rules! bundled {
    ($file:literal) => {
        include_bytes!(concat!("../../assets/fonts/", $file))
    };
}
#[cfg(feature = "external-fonts")]
macro_rules! bundled {
    ($file:literal) => {
        &[]
    };
}

macro_rules! font {
    ($name:literal, $file:literal) => {
        Builtin { name: $name, file: $file, bytes: bundled!($file), on_demand: false }
    };
}
macro_rules! large_font {
    ($name:literal, $file:literal) => {
        Builtin { name: $name, file: $file, bytes: bundled!($file), on_demand: true }
    };
}

/// The converted built-in fonts, in the order the font list shows them (after the original
/// stroke fonts). A `static`: as a `const`, every part of the program that names it gets its own copy of
/// all font files.
pub(crate) static FONTS: &[Builtin] = &[
    font!("kasnak-script", "kasnak-script.kasfont"),
    font!("kasnak-brush", "kasnak-brush.kasfont"),
    font!("kasnak-serif", "kasnak-serif.kasfont"),
    font!("kasnak-slab", "kasnak-slab.kasfont"),
    font!("kasnak-geometric", "kasnak-geometric.kasfont"),
    font!("kasnak-condensed", "kasnak-condensed.kasfont"),
    font!("kasnak-rounded", "kasnak-rounded.kasfont"),
    font!("kasnak-small", "kasnak-small.kasfont"),
    font!("kasnak-hand", "kasnak-hand.kasfont"),
    font!("kasnak-bubble", "kasnak-bubble.kasfont"),
    font!("kasnak-round-display", "kasnak-round-display.kasfont"),
    font!("kasnak-line", "kasnak-line.kasfont"),
    font!("kasnak-line-geometric", "kasnak-line-geometric.kasfont"),
    font!("kasnak-line-hand", "kasnak-line-hand.kasfont"),
    font!("kasnak-line-script", "kasnak-line-script.kasfont"),
    large_font!("kasnak-chinese-simplified", "kasnak-chinese-simplified.kasfont"),
    large_font!("kasnak-chinese-simplified-brush", "kasnak-chinese-simplified-brush.kasfont"),
    large_font!("kasnak-chinese-traditional", "kasnak-chinese-traditional.kasfont"),
    large_font!("kasnak-chinese-traditional-kai", "kasnak-chinese-traditional-kai.kasfont"),
    large_font!("kasnak-japanese", "kasnak-japanese.kasfont"),
    large_font!("kasnak-japanese-brush", "kasnak-japanese-brush.kasfont"),
    large_font!("kasnak-korean", "kasnak-korean.kasfont"),
    large_font!("kasnak-korean-serif", "kasnak-korean-serif.kasfont"),
    large_font!("kasnak-korean-pen", "kasnak-korean-pen.kasfont"),
    large_font!("kasnak-arabic", "kasnak-arabic.kasfont"),
    large_font!("kasnak-arabic-kufi", "kasnak-arabic-kufi.kasfont"),
    large_font!("kasnak-hebrew", "kasnak-hebrew.kasfont"),
    large_font!("kasnak-hebrew-serif", "kasnak-hebrew-serif.kasfont"),
    large_font!("kasnak-thai", "kasnak-thai.kasfont"),
    large_font!("kasnak-thai-looped", "kasnak-thai-looped.kasfont"),
    large_font!("kasnak-hindi", "kasnak-hindi.kasfont"),
    large_font!("kasnak-hindi-bold", "kasnak-hindi-bold.kasfont"),
];

/// Large fonts a text asked for before the host loaded them.
static WANTED: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());

/// Whether the font files are compiled in.
pub(crate) const BUNDLED: bool = cfg!(not(feature = "external-fonts"));

static LOADED: OnceLock<Vec<OnceLock<Option<KasFont>>>> = OnceLock::new();

fn slots() -> &'static [OnceLock<Option<KasFont>>] {
    LOADED.get_or_init(|| FONTS.iter().map(|_| OnceLock::new()).collect())
}

fn index(name: &str) -> Option<usize> {
    let name = name.trim();
    FONTS.iter().position(|f| f.name.eq_ignore_ascii_case(name))
}

/// Look up a converted built-in font by name (case-insensitive); decoded on first use. `None`
/// for unknown names and, with `external-fonts`, for fonts not registered yet.
pub(crate) fn font(name: &str) -> Option<&'static KasFont> {
    let i = index(name)?;
    let slot = &slots()[i];
    if let Some(f) = slot.get() {
        return f.as_ref();
    }
    if FONTS[i].bytes.is_empty() {
        if FONTS[i].on_demand
            && let Ok(mut w) = WANTED.lock()
            && !w.contains(&FONTS[i].name)
        {
            w.push(FONTS[i].name);
        }
        return None; // not registered yet: never cache the absence
    }
    slot.get_or_init(|| KasFont::from_bytes(FONTS[i].bytes).ok()).as_ref()
}

/// Why [`font`] has no font called `name`.
pub(crate) fn not_available(name: &str) -> kasnak_core::Error {
    kasnak_core::Error::Invalid(if index(name).is_some() {
        format!("the built-in font \"{name}\" is not loaded (it is downloaded when first used)")
    } else {
        format!("unknown built-in font \"{name}\"")
    })
}

/// Hand over the file of built-in font `name` (see the module docs). The file is decoded now, so
/// a broken file is an error here and not later in a text. A font that is already available
/// (compiled in, or registered before) keeps its first version.
pub(crate) fn register(name: &str, bytes: &[u8]) -> kasnak_core::Result<()> {
    let i = index(name).ok_or_else(|| {
        let known: Vec<&str> = FONTS.iter().map(|f| f.name).collect();
        kasnak_core::Error::Invalid(format!("unknown built-in font \"{name}\" (known: {})", known.join(", ")))
    })?;
    if font(FONTS[i].name).is_some() {
        return Ok(()); // compiled in or registered before
    }
    let decoded = KasFont::from_bytes(bytes)?;
    let _ = slots()[i].set(Some(decoded));
    Ok(())
}

/// Built-in fonts the host must register at the start and has not (only with `external-fonts`).
pub(crate) fn missing() -> Vec<&'static str> {
    FONTS.iter().filter(|f| !f.on_demand && font(f.name).is_none()).map(|f| f.name).collect()
}

/// The large fonts asked for since the last call that are still not registered (only with
/// `external-fonts`): the host loads and registers them, then lays the text out again.
pub(crate) fn take_wanted() -> Vec<&'static str> {
    let wanted = WANTED.lock().map(|mut w| std::mem::take(&mut *w)).unwrap_or_default();
    wanted.into_iter().filter(|n| index(n).is_some_and(|i| slots()[i].get().is_none())).collect()
}

/// Names of the converted built-in fonts.
pub(crate) fn names() -> impl Iterator<Item = &'static str> {
    FONTS.iter().map(|f| f.name)
}
