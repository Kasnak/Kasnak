//! The built-in converted embroidery fonts (`assets/fonts/*.kasfont`, D-55): open fonts (SIL
//! Open Font License 1.1) converted with [`crate::convert`] and tuned for sewing. Each font's
//! licence and provenance is in `assets/fonts/<name>/` (see `assets/fonts/README.md`).

use std::sync::OnceLock;

use super::model::KasFont;

/// One built-in converted font.
pub(crate) struct Builtin {
    /// Name used in `FontRef::Builtin { name }` (case-insensitive).
    pub name: &'static str,
    pub bytes: &'static [u8],
}

/// The converted built-in fonts, in the order the font list shows them (after the original
/// stroke fonts).
pub(crate) const FONTS: &[Builtin] = &[
    Builtin { name: "kasnak-script", bytes: include_bytes!("../../assets/fonts/kasnak-script.kasfont") },
    Builtin { name: "kasnak-brush", bytes: include_bytes!("../../assets/fonts/kasnak-brush.kasfont") },
    Builtin { name: "kasnak-serif", bytes: include_bytes!("../../assets/fonts/kasnak-serif.kasfont") },
    Builtin { name: "kasnak-slab", bytes: include_bytes!("../../assets/fonts/kasnak-slab.kasfont") },
    Builtin {
        name: "kasnak-geometric",
        bytes: include_bytes!("../../assets/fonts/kasnak-geometric.kasfont"),
    },
    Builtin {
        name: "kasnak-condensed",
        bytes: include_bytes!("../../assets/fonts/kasnak-condensed.kasfont"),
    },
    Builtin { name: "kasnak-rounded", bytes: include_bytes!("../../assets/fonts/kasnak-rounded.kasfont") },
    Builtin { name: "kasnak-small", bytes: include_bytes!("../../assets/fonts/kasnak-small.kasfont") },
];

static LOADED: OnceLock<Vec<OnceLock<Option<KasFont>>>> = OnceLock::new();

/// Look up a converted built-in font by name (case-insensitive); decoded on first use.
pub(crate) fn font(name: &str) -> Option<&'static KasFont> {
    let name = name.trim();
    let i = FONTS.iter().position(|f| f.name.eq_ignore_ascii_case(name))?;
    let slots = LOADED.get_or_init(|| FONTS.iter().map(|_| OnceLock::new()).collect());
    slots[i].get_or_init(|| KasFont::from_bytes(FONTS[i].bytes).ok()).as_ref()
}

/// Names of the converted built-in fonts.
pub(crate) fn names() -> impl Iterator<Item = &'static str> {
    FONTS.iter().map(|f| f.name)
}
