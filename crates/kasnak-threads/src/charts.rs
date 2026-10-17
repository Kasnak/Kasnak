//! Built-in thread charts and the fixed machine-format palettes.

use crate::ThreadChart;
use kasnak_core::{Rgb, Thread};

/// Chart id of the small starter palette (always the first built-in chart).
pub const CHART_BASIC: &str = "kasnak-basic";
/// Chart id of the extended Kasnak palette.
pub const CHART_EXTENDED: &str = "kasnak-extended";
/// Chart id of the fixed Brother PEC palette (64 entries).
pub const CHART_PEC: &str = "brother-pec";
/// Chart id of the fixed Janome JEF palette (78 entries).
pub const CHART_JEF: &str = "janome-jef";

/// `Thread::brand` value used for entries of the PEC palette chart. Writers recognise a thread
/// with this brand and a numeric `code` as an exact PEC palette index.
pub const PEC_BRAND: &str = "Brother PEC palette";
/// `Thread::brand` value used for entries of the JEF palette chart. Writers recognise a thread
/// with this brand and a numeric `code` as an exact JEF palette index.
pub const JEF_BRAND: &str = "Janome JEF palette";

/// The fixed 64-color palette referenced by index from Brother PEC data (PES files and
/// standalone PEC). Entry `k` is PEC palette index `k + 1`; index 0 is not a color.
///
/// Interoperability fact. Source: the public PEC format description on the EduTech Wiki
/// ("Embroidery format PEC", University of Geneva), thread table; names and RGB values as
/// listed there. Entries 62–64 are the applique markers.
const PEC_TABLE: [(&str, u32); 64] = [
    ("Prussian Blue", 0x1a0a94),
    ("Blue", 0x0f75ff),
    ("Teal Green", 0x00934c),
    ("Corn Flower Blue", 0xbabdfe),
    ("Red", 0xec0000),
    ("Reddish Brown", 0xe4995a),
    ("Magenta", 0xcc48ab),
    ("Light Lilac", 0xfdc4fa),
    ("Lilac", 0xdd84cd),
    ("Mint Green", 0x6bd38a),
    ("Deep Gold", 0xe4a945),
    ("Orange", 0xffbd42),
    ("Yellow", 0xffe600),
    ("Lime Green", 0x6cd900),
    ("Brass", 0xc1a941),
    ("Silver", 0xb5ad97),
    ("Russet Brown", 0xba9c5f),
    ("Cream Brown", 0xfaf59e),
    ("Pewter", 0x808080),
    ("Black", 0x000000),
    ("Ultramarine", 0x001cdf),
    ("Royal Purple", 0xdf00b8),
    ("Dark Gray", 0x626262),
    ("Dark Brown", 0x69260d),
    ("Deep Rose", 0xff0060),
    ("Light Brown", 0xbf8200),
    ("Salmon Pink", 0xf39178),
    ("Vermilion", 0xff6805),
    ("White", 0xf0f0f0),
    ("Violet", 0xc832cd),
    ("Seacrest", 0xb0bf9b),
    ("Sky Blue", 0x65bfeb),
    ("Pumpkin", 0xffba04),
    ("Cream Yellow", 0xfff06c),
    ("Khaki", 0xfeca15),
    ("Clay Brown", 0xf38101),
    ("Leaf Green", 0x37a923),
    ("Peacock Blue", 0x23465f),
    ("Gray", 0xa6a695),
    ("Warm Gray", 0xcebfa6),
    ("Dark Olive", 0x96aa02),
    ("Linen", 0xffe3c6),
    ("Pink", 0xff99d7),
    ("Deep Green", 0x007004),
    ("Lavender", 0xedccfb),
    ("Wisteria Violet", 0xc089d8),
    ("Beige", 0xe7d9b4),
    ("Carmine", 0xe90e86),
    ("Amber Red", 0xcf6829),
    ("Olive Green", 0x408615),
    ("Dark Fuchsia", 0xdb1797),
    ("Tangerine", 0xffa704),
    ("Light Blue", 0xb9ffff),
    ("Emerald Green", 0x228927),
    ("Purple", 0xb612cd),
    ("Moss Green", 0x00aa00),
    ("Flesh Pink", 0xfea9dc),
    ("Harvest Gold", 0xfed510),
    ("Electric Blue", 0x0097df),
    ("Lemon Yellow", 0xffff84),
    ("Fresh Green", 0xcfe774),
    ("Applique Material", 0xffc864),
    ("Applique Position", 0xffc8c8),
    ("Applique", 0xffc8c8),
];

/// Number of PEC palette entries that are real thread colors (1..=61); 62–64 are applique
/// markers and are never chosen by automatic color matching.
pub const PEC_MATCHABLE: usize = 61;

/// The fixed Janome palette referenced by index from JEF files. Entry `k` is JEF palette
/// index `k + 1` (index 0 means "unknown" in the files).
///
/// Interoperability fact. Source: the public JEF format description on the EduTech Wiki
/// ("Embroidery format JEF", University of Geneva), color table; names and RGB values as
/// listed there (verified against the page's raw source, 2026-10-17). The RGB value is what
/// machines and other software associate with an index, so all RGB values are kept as published.
/// In the published table four names contradict their RGB values; Kasnak corrects only the names:
/// - 73 (255, 229, 5) is listed as "Ocean Blue" and 76 (56, 108, 174) as "Yellow Ocher": the
///   two names are evidently swapped, so 73 = "Yellow Ocher", 76 = "Ocean Blue".
/// - 74 (250, 122, 122) is listed as "Sepia" (a duplicate of 57) and 75 (107, 224, 0) as
///   "Royal Purple" (a duplicate of 41); they get descriptive Kasnak names "Light Coral" and
///   "Bright Green".
/// - The published "Nave Blue" (30) is a typo for "Navy Blue".
const JEF_TABLE: [(&str, [u8; 3]); 78] = [
    ("Black", [0, 0, 0]),
    ("White", [255, 255, 255]),
    ("Sunflower", [255, 255, 23]),
    ("Hazel", [250, 160, 96]),
    ("Olive Green", [92, 118, 73]),
    ("Green", [64, 192, 48]),
    ("Sky", [101, 194, 200]),
    ("Purple", [172, 128, 190]),
    ("Pink", [245, 188, 203]),
    ("Red", [255, 0, 0]),
    ("Brown", [192, 128, 0]),
    ("Blue", [0, 0, 240]),
    ("Gold", [228, 195, 93]),
    ("Dark Brown", [165, 42, 42]),
    ("Pale Violet", [213, 176, 212]),
    ("Pale Yellow", [252, 242, 148]),
    ("Pale Pink", [240, 208, 192]),
    ("Peach", [255, 192, 0]),
    ("Beige", [201, 164, 128]),
    ("Wine Red", [155, 61, 75]),
    ("Pale Sky", [160, 184, 204]),
    ("Yellow Green", [127, 194, 28]),
    ("Silver Grey", [185, 185, 185]),
    ("Grey", [160, 160, 160]),
    ("Pale Aqua", [152, 214, 189]),
    ("Baby Blue", [184, 240, 240]),
    ("Powder Blue", [54, 139, 160]),
    ("Bright Blue", [79, 131, 171]),
    ("Slate Blue", [56, 106, 145]),
    ("Navy Blue", [0, 32, 107]),
    ("Salmon Pink", [229, 197, 202]),
    ("Coral", [249, 103, 107]),
    ("Burnt Orange", [227, 49, 31]),
    ("Cinnamon", [226, 161, 136]),
    ("Umber", [181, 148, 116]),
    ("Blonde", [228, 207, 153]),
    ("Sunflower", [225, 203, 0]),
    ("Orchid Pink", [225, 173, 212]),
    ("Peony Purple", [195, 0, 126]),
    ("Burgundy", [128, 0, 75]),
    ("Royal Purple", [160, 96, 176]),
    ("Cardinal Red", [192, 64, 32]),
    ("Opal Green", [202, 224, 192]),
    ("Moss Green", [137, 152, 86]),
    ("Meadow Green", [0, 170, 0]),
    ("Dark Green", [33, 138, 33]),
    ("Aquamarine", [93, 174, 148]),
    ("Emerald Green", [76, 191, 143]),
    ("Peacock Green", [0, 119, 114]),
    ("Dark Grey", [112, 112, 112]),
    ("Ivory White", [242, 255, 255]),
    ("Hazel", [177, 88, 24]),
    ("Toast", [203, 138, 7]),
    ("Salmon", [247, 146, 123]),
    ("Cocoa Brown", [152, 105, 45]),
    ("Sienna", [162, 113, 72]),
    ("Sepia", [123, 85, 74]),
    ("Dark Sepia", [79, 57, 70]),
    ("Violet Blue", [82, 58, 151]),
    ("Blue Ink", [0, 0, 160]),
    ("Solar Blue", [0, 150, 222]),
    ("Green Dust", [178, 221, 83]),
    ("Crimson", [250, 143, 187]),
    ("Floral Pink", [222, 100, 158]),
    ("Wine", [181, 80, 102]),
    ("Olive Drab", [94, 87, 71]),
    ("Meadow", [76, 136, 31]),
    ("Canary Yellow", [228, 220, 121]),
    ("Toast", [203, 138, 26]),
    ("Beige", [198, 170, 66]),
    ("Honey Dew", [236, 176, 44]),
    ("Tangerine", [248, 128, 64]),
    ("Yellow Ocher", [255, 229, 5]), // published as "Ocean Blue" (swapped with 76)
    ("Light Coral", [250, 122, 122]), // published as "Sepia"
    ("Bright Green", [107, 224, 0]), // published as "Royal Purple"
    ("Ocean Blue", [56, 108, 174]),  // published as "Yellow Ocher" (swapped with 73)
    ("Beige Grey", [208, 186, 176]),
    ("Bamboo", [227, 190, 129]),
];

/// Kasnak's own extended palette: an original selection of well-spread, commonly used
/// embroidery colors with descriptive names (not a brand chart).
const EXTENDED_TABLE: &[(&str, u32)] = &[
    // Neutrals
    ("Snow White", 0xfafaf7),
    ("Ivory", 0xf2ead3),
    ("Cream", 0xeedfb0),
    ("Sand", 0xcdb48a),
    ("Taupe", 0x8c7b68),
    ("Light Grey", 0xc9c9c9),
    ("Silver", 0xa3a5a8),
    ("Slate Grey", 0x6f7378),
    ("Charcoal", 0x3b3d40),
    ("Jet Black", 0x111111),
    // Reds and pinks
    ("Blush", 0xf5cdd3),
    ("Baby Pink", 0xf2a7bd),
    ("Hot Pink", 0xe8418c),
    ("Fuchsia", 0xbd1277),
    ("Rose", 0xd14d6b),
    ("Coral", 0xf2735f),
    ("Scarlet", 0xd91e18),
    ("Cherry Red", 0xae1220),
    ("Burgundy", 0x6e1427),
    ("Maroon", 0x4f1514),
    // Oranges, yellows, golds
    ("Peach", 0xf8c49c),
    ("Apricot", 0xf4a259),
    ("Tangerine", 0xf47c20),
    ("Burnt Orange", 0xc2531b),
    ("Rust", 0x8f3b1e),
    ("Butter", 0xf9eea0),
    ("Lemon", 0xf6e33c),
    ("Sunflower", 0xf6be00),
    ("Gold", 0xd29b1f),
    ("Old Gold", 0x9f7f2a),
    // Greens
    ("Mint", 0xaee3c6),
    ("Lime", 0xa3cf3a),
    ("Spring Green", 0x4dbb52),
    ("Kelly Green", 0x16913b),
    ("Emerald", 0x007a5e),
    ("Forest Green", 0x205d34),
    ("Hunter Green", 0x1d3b26),
    ("Olive", 0x6b6f2b),
    ("Sage", 0x9db08a),
    ("Teal", 0x00777d),
    // Blues
    ("Ice Blue", 0xd3ebf5),
    ("Baby Blue", 0x9fcbe9),
    ("Sky Blue", 0x4fb1e3),
    ("Turquoise", 0x15b4c4),
    ("Cornflower", 0x6a8ad8),
    ("Royal Blue", 0x2554c7),
    ("Cobalt", 0x173f9c),
    ("Navy", 0x1b2650),
    ("Denim", 0x4c6b91),
    ("Peacock Blue", 0x0b5c78),
    // Purples
    ("Lavender", 0xcbb8e6),
    ("Lilac", 0xb08fd1),
    ("Orchid", 0xa4559f),
    ("Violet", 0x6f35a5),
    ("Plum", 0x6b2a5f),
    ("Aubergine", 0x3b1a3e),
    // Browns
    ("Tan", 0xc69b6d),
    ("Caramel", 0xa86a2f),
    ("Chocolate", 0x5b3520),
    ("Espresso", 0x3a2418),
];

fn rgb_from_u32(v: u32) -> Rgb {
    Rgb::new((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

fn palette_thread(name: &str, color: Rgb, brand: &str, index: usize) -> Thread {
    Thread { color, name: name.into(), brand: Some(brand.into()), code: Some(index.to_string()) }
}

/// The 64-entry Brother PEC palette. Element `k` is PEC palette index `k + 1`; each thread has
/// `brand = Some(PEC_BRAND)` and `code = Some("<index>")`.
pub fn pec_palette() -> Vec<Thread> {
    PEC_TABLE
        .iter()
        .enumerate()
        .map(|(i, (name, rgb))| palette_thread(name, rgb_from_u32(*rgb), PEC_BRAND, i + 1))
        .collect()
}

/// The 78-entry Janome JEF palette. Element `k` is JEF palette index `k + 1`; each thread has
/// `brand = Some(JEF_BRAND)` and `code = Some("<index>")`.
pub fn jef_palette() -> Vec<Thread> {
    JEF_TABLE
        .iter()
        .enumerate()
        .map(|(i, (name, [r, g, b]))| palette_thread(name, Rgb::new(*r, *g, *b), JEF_BRAND, i + 1))
        .collect()
}

/// The PEC palette thread for a 1-based PEC index (`1..=64`), or `None`.
pub fn pec_thread(index: u8) -> Option<Thread> {
    let i = (index as usize).checked_sub(1)?;
    PEC_TABLE.get(i).map(|(name, rgb)| palette_thread(name, rgb_from_u32(*rgb), PEC_BRAND, i + 1))
}

/// The JEF palette thread for a 1-based JEF index (`1..=78`), or `None`.
pub fn jef_thread(index: u32) -> Option<Thread> {
    let i = (index as usize).checked_sub(1)?;
    JEF_TABLE.get(i).map(|(name, [r, g, b])| palette_thread(name, Rgb::new(*r, *g, *b), JEF_BRAND, i + 1))
}

/// Kasnak's extended palette (≈60 named colors).
pub fn extended_palette() -> Vec<Thread> {
    EXTENDED_TABLE
        .iter()
        .map(|(name, rgb)| Thread {
            color: rgb_from_u32(*rgb),
            name: (*name).into(),
            brand: Some("Kasnak".into()),
            code: None,
        })
        .collect()
}

/// All built-in charts, `kasnak-basic` first.
pub fn builtin_charts() -> Vec<ThreadChart> {
    vec![
        ThreadChart {
            id: CHART_BASIC.into(),
            name: "Kasnak basic".into(),
            threads: kasnak_core::defaults::default_palette(),
        },
        ThreadChart {
            id: CHART_EXTENDED.into(),
            name: "Kasnak extended".into(),
            threads: extended_palette(),
        },
        ThreadChart { id: CHART_PEC.into(), name: "Brother PEC palette".into(), threads: pec_palette() },
        ThreadChart { id: CHART_JEF.into(), name: "Janome JEF palette".into(), threads: jef_palette() },
    ]
}

/// A built-in chart by id.
pub fn chart_by_id(id: &str) -> Option<ThreadChart> {
    builtin_charts().into_iter().find(|c| c.id == id)
}

/// `count` default threads for patterns read from formats that store no colors (DST, EXP):
/// the `kasnak-basic` colors first (ordered for contrast on a light background, white last),
/// then the extended palette, cycling if more are needed. Consecutive threads always differ.
pub fn default_threads(count: usize) -> Vec<Thread> {
    let basic = kasnak_core::defaults::default_palette();
    // Strong, mutually distinct hues first; white (index 1 in kasnak-basic) last.
    let order = [3usize, 2, 4, 6, 7, 0, 5, 8, 9, 1];
    let mut pool: Vec<Thread> = order.iter().filter_map(|&i| basic.get(i).cloned()).collect();
    for t in basic {
        if !pool.iter().any(|p| p.color == t.color) {
            pool.push(t);
        }
    }
    for t in extended_palette() {
        if !pool.iter().any(|p| p.color == t.color) {
            pool.push(t);
        }
    }
    (0..count).map(|i| pool[i % pool.len()].clone()).collect()
}
