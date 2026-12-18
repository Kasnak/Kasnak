//! How the built-in converted fonts are made (D-55): source font, conversion settings and
//! sewing style of each. Rebuild them (only when the converter or a recipe changes) with
//!
//! ```text
//! KASNAK_FONT_PKGS=<node_modules/@expo-google-fonts> \
//!   cargo test -p kasnak-text --release build_builtin_fonts -- --ignored --nocapture
//! ```
//!
//! `KASNAK_FONT=a,b` rebuilds only those fonts (the other rows of the README table stay). Check new
//! fonts with `kasfont_gate`, Chinese, Japanese and Korean ones with `kasfont_census`.
//!
//! A rebuild never changes a character the font already has (saved designs sew as before, D-31):
//! it adds the characters the file lacks ([`add_new_chars`]). Delete a font's file to build it anew.
//!
//! The source fonts are the original TrueType files of Google Fonts, all under the SIL Open
//! Font License 1.1, vendored by the npm packages `@expo-google-fonts/<package>` (fetched
//! with `pnpm add` into a scratch folder; never committed). The tool writes
//! `assets/fonts/<name>.kasfont`, the font's licence `assets/fonts/licenses/<name>.txt`
//! (the package's `LICENSE_FONT`: copyright line + OFL 1.1 text) and the provenance table
//! `assets/fonts/README.md`. Converted fonts get Kasnak names, so no Reserved Font Name is
//! used by a modified version (OFL condition 3).

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use crate::convert::strokify::Params;
use crate::convert::{Options, convert_with};
use crate::fonts::kasfont::{self, FontData, PRIVATE_BASE, Style};
use crate::fonts::latin;
use crate::info::FontCategory;

/// One built-in font.
pub(crate) struct Recipe {
    pub name: &'static str,
    /// What it is for (font list, README).
    pub category: &'static str,
    /// Picker category.
    pub kind: FontCategory,
    /// npm package `@expo-google-fonts/<package>` and the file inside it.
    pub package: &'static str,
    pub file: &'static str,
    /// Source family and style.
    pub family: &'static str,
    pub params: fn() -> Params,
    pub style: fn(Style) -> Style,
    /// Extra space added to every advance (font units).
    pub tracking: i32,
    /// Character sets of a Chinese, Japanese or Korean font, besides the Latin characters
    /// (empty for the other fonts).
    pub sets: &'static [&'static str],
}

impl Recipe {
    pub(crate) fn chars(&self) -> Vec<char> {
        let mut v = builtin_chars();
        v.extend(self.sets.iter().flat_map(|s| s.chars()).filter(|c| !c.is_control()));
        // Last, so the glyphs shared with the older characters keep the names they had.
        v.extend(more_scripts());
        v
    }
}

fn base() -> Params {
    Params { width_scale: 0.92, ..Params::default() }
}

fn same(s: Style) -> Style {
    s
}

/// The recipes, in font-list order.
pub(crate) const RECIPES: &[Recipe] = &[
    Recipe {
        name: "kasnak-script",
        kind: FontCategory::Script,
        category: "script",
        package: "dancing-script",
        file: "700Bold/DancingScript_700Bold.ttf",
        family: "Dancing Script Bold",
        params: base,
        style: |s| Style { min_height_mm: 12.0, run_below_mm: 6.0, ..s },
        tracking: 0,
        sets: &[],
    },
    Recipe {
        name: "kasnak-brush",
        kind: FontCategory::Script,
        category: "bold script",
        package: "pacifico",
        file: "400Regular/Pacifico_400Regular.ttf",
        family: "Pacifico Regular",
        params: base,
        style: |s| Style { min_height_mm: 12.0, run_below_mm: 6.0, ..s },
        tracking: 0,
        sets: &[],
    },
    Recipe {
        name: "kasnak-serif",
        kind: FontCategory::Serif,
        category: "serif",
        package: "merriweather",
        file: "400Regular/Merriweather_400Regular.ttf",
        family: "Merriweather Regular",
        params: base,
        style: same,
        tracking: 0,
        sets: &[],
    },
    Recipe {
        name: "kasnak-slab",
        kind: FontCategory::Serif,
        category: "slab serif",
        package: "bitter",
        file: "600SemiBold/Bitter_600SemiBold.ttf",
        family: "Bitter SemiBold",
        params: base,
        style: same,
        tracking: 0,
        sets: &[],
    },
    Recipe {
        name: "kasnak-geometric",
        kind: FontCategory::Sans,
        category: "sans",
        package: "montserrat",
        file: "500Medium/Montserrat_500Medium.ttf",
        family: "Montserrat Medium",
        params: base,
        style: same,
        tracking: 0,
        sets: &[],
    },
    Recipe {
        name: "kasnak-condensed",
        kind: FontCategory::Block,
        category: "condensed sans",
        package: "oswald",
        file: "500Medium/Oswald_500Medium.ttf",
        family: "Oswald Medium",
        params: base,
        style: same,
        tracking: 0,
        sets: &[],
    },
    Recipe {
        name: "kasnak-rounded",
        kind: FontCategory::Sans,
        category: "rounded sans",
        package: "nunito",
        file: "600SemiBold/Nunito_600SemiBold.ttf",
        family: "Nunito SemiBold",
        params: base,
        style: same,
        tracking: 0,
        sets: &[],
    },
    Recipe {
        name: "kasnak-small",
        kind: FontCategory::Small,
        category: "small text (4–6 mm)",
        package: "atkinson-hyperlegible",
        file: "400Regular/AtkinsonHyperlegible_400Regular.ttf",
        family: "Atkinson Hyperlegible Regular",
        // One width for every stroke: about 0.65 mm at 5 mm capitals (narrow columns, little pull
        // compensation, so counters stay open at 4–6 mm).
        params: || Params { monoline: Some(90.0), ..Params::default() },
        style: |s| Style {
            min_height_mm: 4.0,
            max_height_mm: 14.0,
            min_width_mm: 0.65,
            run_below_mm: 3.5,
            pull_comp_mm: 0.05,
            ..s
        },
        tracking: 40,
        sets: &[],
    },
    // ---- LT-02: grown to 17 fonts (2026-12) ----
    Recipe {
        name: "kasnak-hand",
        kind: FontCategory::Script,
        category: "handwriting",
        package: "playpen-sans",
        file: "600SemiBold/PlaypenSans_600SemiBold.ttf",
        family: "Playpen Sans SemiBold",
        params: base,
        style: same,
        tracking: 0,
        sets: &[],
    },
    Recipe {
        name: "kasnak-bubble",
        kind: FontCategory::Sans,
        category: "soft rounded display",
        package: "fredoka",
        file: "500Medium/Fredoka_500Medium.ttf",
        family: "Fredoka Medium",
        params: base,
        style: same,
        tracking: 0,
        sets: &[],
    },
    Recipe {
        name: "kasnak-round-display",
        kind: FontCategory::Sans,
        category: "rounded geometric display",
        package: "comfortaa",
        file: "700Bold/Comfortaa_700Bold.ttf",
        family: "Comfortaa Bold",
        params: base,
        // The thin parts are short joints (bowl into stem): the derived minimum (19 mm) is far
        // too strict; the letters sew clean and open at 8 mm (kasfont_gate).
        style: |s| Style { min_height_mm: 8.0, ..s },
        tracking: 0,
        sets: &[],
    },
    Recipe {
        name: "kasnak-line",
        kind: FontCategory::Sans,
        category: "single-line rounded sans (running stitch: redwork, tiny text)",
        package: "quicksand",
        file: "300Light/Quicksand_300Light.ttf",
        family: "Quicksand Light",
        params: line_params,
        style: line_style,
        tracking: 0,
        sets: &[],
    },
    Recipe {
        name: "kasnak-line-geometric",
        kind: FontCategory::Sans,
        category: "single-line geometric sans (running stitch)",
        package: "montserrat",
        file: "100Thin/Montserrat_100Thin.ttf",
        family: "Montserrat Thin",
        params: line_params,
        style: line_style,
        tracking: 0,
        sets: &[],
    },
    Recipe {
        name: "kasnak-line-hand",
        kind: FontCategory::Script,
        category: "single-line handwriting (running stitch)",
        package: "playpen-sans",
        file: "100Thin/PlaypenSans_100Thin.ttf",
        family: "Playpen Sans Thin",
        params: line_params,
        style: line_style,
        tracking: 0,
        sets: &[],
    },
    Recipe {
        name: "kasnak-line-script",
        kind: FontCategory::Script,
        category: "single-line cursive (running stitch)",
        package: "playwrite-us-trad",
        file: "100Thin/PlaywriteUSTrad_100Thin.ttf",
        family: "Playwrite US Trad Thin",
        params: line_params,
        // Census: visible travel grows above ~12 mm (see the LT-02 report).
        style: |s| Style { max_height_mm: 12.0, ..line_style(s) },
        tracking: 0,
        sets: &[],
    },
    // ---- D-112: Chinese, Japanese and Korean ----
    // The plain font of each script is made from the centre lines of the thin weight, so no stroke
    // is lost in crowded characters; the others from the outlines of brush and serif faces.
    Recipe {
        name: "kasnak-chinese-simplified",
        kind: FontCategory::Sans,
        category: "Chinese (simplified), plain",
        package: "noto-sans-sc",
        file: "100Thin/NotoSansSC_100Thin.ttf",
        family: "Noto Sans SC Thin",
        params: || plain_params(62.0),
        style: plain_style,
        tracking: 0,
        sets: &[GB2312, HAN_NAMES, FULL_WIDTH],
    },
    Recipe {
        name: "kasnak-chinese-simplified-brush",
        kind: FontCategory::Script,
        category: "Chinese (simplified), brush",
        package: "ma-shan-zheng",
        file: "400Regular/MaShanZheng_400Regular.ttf",
        family: "Ma Shan Zheng Regular",
        params: brush_params,
        style: brush_style,
        tracking: 0,
        sets: &[GB2312, HAN_NAMES, FULL_WIDTH],
    },
    Recipe {
        name: "kasnak-chinese-traditional",
        kind: FontCategory::Sans,
        category: "Chinese (traditional), plain",
        package: "noto-sans-tc",
        file: "100Thin/NotoSansTC_100Thin.ttf",
        family: "Noto Sans TC Thin",
        params: || plain_params(62.0),
        style: plain_style,
        tracking: 0,
        sets: &[BIG5_1, HAN_NAMES, FULL_WIDTH, BOPOMOFO],
    },
    Recipe {
        name: "kasnak-chinese-traditional-kai",
        kind: FontCategory::Script,
        category: "Chinese (traditional), regular script (kai)",
        package: "lxgw-wenkai-tc",
        file: "700Bold/LXGWWenKaiTC_700Bold.ttf",
        family: "LXGW WenKai TC Bold",
        params: brush_params,
        style: brush_style,
        tracking: 0,
        sets: &[BIG5_1, HAN_NAMES, FULL_WIDTH, BOPOMOFO],
    },
    Recipe {
        name: "kasnak-japanese",
        kind: FontCategory::Sans,
        category: "Japanese, plain with round corners",
        package: "m-plus-rounded-1c",
        file: "100Thin/MPLUSRounded1c_100Thin.ttf",
        family: "M PLUS Rounded 1c Thin",
        params: || plain_params(62.0),
        style: plain_style,
        tracking: 0,
        sets: &[JIS_1, JIS_2, HAN_NAMES, FULL_WIDTH, KANA],
    },
    Recipe {
        name: "kasnak-japanese-brush",
        kind: FontCategory::Script,
        category: "Japanese, brush",
        package: "yuji-syuku",
        file: "400Regular/YujiSyuku_400Regular.ttf",
        family: "Yuji Syuku Regular",
        params: brush_params,
        style: brush_style,
        tracking: 0,
        sets: &[JIS_1, JIS_2, HAN_NAMES, FULL_WIDTH, KANA],
    },
    Recipe {
        name: "kasnak-korean",
        kind: FontCategory::Sans,
        category: "Korean, plain",
        package: "noto-sans-kr",
        file: "100Thin/NotoSansKR_100Thin.ttf",
        family: "Noto Sans KR Thin",
        params: || plain_params(66.0),
        style: |s| Style { min_height_mm: 10.0, run_below_mm: 8.0, ..plain_style(s) },
        tracking: 0,
        sets: &[KS_X_1001, FULL_WIDTH, JAMO],
    },
    Recipe {
        name: "kasnak-korean-serif",
        kind: FontCategory::Serif,
        category: "Korean, serif (batang)",
        package: "gowun-batang",
        file: "700Bold/GowunBatang_700Bold.ttf",
        family: "Gowun Batang Bold",
        params: brush_params,
        style: |s| Style { min_height_mm: 13.0, ..brush_style(s) },
        tracking: 0,
        sets: &[KS_X_1001, FULL_WIDTH, JAMO],
    },
    Recipe {
        name: "kasnak-korean-pen",
        kind: FontCategory::Script,
        category: "Korean, pen handwriting",
        package: "nanum-pen-script",
        file: "400Regular/NanumPenScript_400Regular.ttf",
        family: "Nanum Pen Script Regular",
        // Its rings are small: a thinner pen keeps them open.
        params: || Params { width_scale: 0.84, ..brush_params() },
        style: |s| Style { min_height_mm: 12.0, ..brush_style(s) },
        tracking: 0,
        sets: &[KS_X_1001, FULL_WIDTH, JAMO],
    },
    // ---- D-117: Arabic, Hebrew, Thai and Devanagari (the fonts keep their own shaping rules) ----
    Recipe {
        name: "kasnak-arabic",
        kind: FontCategory::Serif,
        category: "Arabic, Persian and Urdu, naskh",
        package: "noto-naskh-arabic",
        file: "500Medium/NotoNaskhArabic_500Medium.ttf",
        family: "Noto Naskh Arabic Medium",
        params: base,
        // Below 14 mm the three dots of پ چ ژ ش run into one another (kasfont_words).
        style: |s| Style { min_height_mm: 14.0, max_height_mm: 60.0, run_below_mm: 6.0, ..s },
        tracking: 0,
        sets: &[],
    },
    Recipe {
        name: "kasnak-arabic-kufi",
        kind: FontCategory::Sans,
        category: "Arabic, Persian and Urdu, kufi",
        package: "reem-kufi",
        file: "500Medium/ReemKufi_500Medium.ttf",
        family: "Reem Kufi Medium",
        params: base,
        // Its round dots stay apart down to 12 mm.
        style: |s| Style { min_height_mm: 12.0, max_height_mm: 60.0, run_below_mm: 6.0, ..s },
        tracking: 0,
        sets: &[],
    },
    Recipe {
        name: "kasnak-hebrew",
        kind: FontCategory::Sans,
        category: "Hebrew, sans",
        package: "noto-sans-hebrew",
        file: "500Medium/NotoSansHebrew_500Medium.ttf",
        family: "Noto Sans Hebrew Medium",
        params: base,
        // Vowel points stay apart from 10 mm; below, the dagesh runs into its letter.
        style: |s| Style { min_height_mm: 10.0, max_height_mm: 60.0, run_below_mm: 5.0, ..s },
        tracking: 0,
        sets: &[],
    },
    Recipe {
        name: "kasnak-hebrew-serif",
        kind: FontCategory::Serif,
        category: "Hebrew, serif",
        package: "frank-ruhl-libre",
        file: "500Medium/FrankRuhlLibre_500Medium.ttf",
        family: "Frank Ruhl Libre Medium",
        params: base,
        style: |s| Style { min_height_mm: 12.0, max_height_mm: 60.0, run_below_mm: 6.0, ..s },
        tracking: 0,
        sets: &[],
    },
    Recipe {
        name: "kasnak-thai",
        kind: FontCategory::Sans,
        category: "Thai, modern (no loops)",
        package: "noto-sans-thai",
        file: "500Medium/NotoSansThai_500Medium.ttf",
        family: "Noto Sans Thai Medium",
        params: base,
        style: |s| Style { min_height_mm: 10.0, max_height_mm: 60.0, run_below_mm: 6.0, ..s },
        tracking: 0,
        sets: &[],
    },
    Recipe {
        name: "kasnak-thai-looped",
        kind: FontCategory::Sans,
        category: "Thai, traditional with loops",
        package: "sarabun",
        file: "500Medium/Sarabun_500Medium.ttf",
        family: "Sarabun Medium",
        params: base,
        style: |s| Style { min_height_mm: 12.0, max_height_mm: 60.0, run_below_mm: 6.0, ..s },
        tracking: 0,
        sets: &[],
    },
    Recipe {
        name: "kasnak-hindi",
        kind: FontCategory::Sans,
        category: "Hindi, Marathi, Nepali, Sanskrit (Devanagari), sans",
        package: "noto-sans-devanagari",
        file: "500Medium/NotoSansDevanagari_500Medium.ttf",
        family: "Noto Sans Devanagari Medium",
        params: base,
        style: |s| Style { min_height_mm: 12.0, max_height_mm: 60.0, run_below_mm: 6.0, ..s },
        tracking: 0,
        sets: &[],
    },
    Recipe {
        name: "kasnak-hindi-bold",
        kind: FontCategory::Sans,
        category: "Hindi, Marathi, Nepali, Sanskrit (Devanagari), bold",
        package: "hind",
        file: "600SemiBold/Hind_600SemiBold.ttf",
        family: "Hind SemiBold",
        params: base,
        style: |s| Style { min_height_mm: 12.0, max_height_mm: 60.0, run_below_mm: 6.0, ..s },
        tracking: 0,
        sets: &[],
    },
];

/// Fonts that keep their source's shaping rules (D-117), and the letters whose height is the letter
/// height: the alef, Hebrew letters, Thai consonants, the Devanagari headline.
fn script_height(name: &str) -> Option<&'static str> {
    let prefix = |p: &str| name == p || name.starts_with(&format!("{p}-"));
    if prefix("kasnak-arabic") {
        Some("ا")
    } else if prefix("kasnak-hebrew") {
        Some("בהכמ")
    } else if prefix("kasnak-thai") {
        Some("กขคงจนมร")
    } else if prefix("kasnak-hindi") {
        Some("कनमपरस")
    } else {
        None
    }
}

// Character sets: the national standards (which characters a font of that country has).
/// Simplified Chinese: GB 2312, 6 763 characters.
const GB2312: &str = include_str!("charsets/gb2312.txt");
/// Traditional Chinese: Big5 level 1, 5 401 characters.
const BIG5_1: &str = include_str!("charsets/big5-1.txt");
/// Japanese: JIS X 0208 level 1 (2 965) and level 2 (3 390 characters).
const JIS_1: &str = include_str!("charsets/jis-1.txt");
const JIS_2: &str = include_str!("charsets/jis-2.txt");
/// Korean: the 2 350 syllables of KS X 1001.
const KS_X_1001: &str = include_str!("charsets/ksx1001.txt");
/// Characters common in names that the standards above leave out.
const HAN_NAMES: &str = "喆堃珺玥祎翀旻昇璟瑄燊垚犇淼焱彧玮琊甯昉暟曌祺禕筠綉珮峯恒晧晞曦烜煊煒熙燁玹珈珣珩琇琤瑀璿甡睿禛竑羿翊芃苡荞菀葳蒨薇蘅赟軒邠郢鈺鋆鑫锜镕閎霈霖靓韬頔颢馥騫髙﨑黛龑";
const FULL_WIDTH: &str = "　、。〃々〆〇〈〉《》「」『』〔〕〜・…—·“”‘’！？（），．：；＆％＋－＝／￥～○△□☆♡→←↑↓\
０１２３４５６７８９ＡＢＣＤＥＦＧＨＩＪＫＬＭＮＯＰＱＲＳＴＵＶＷＸＹＺａｂｃｄｅｆｇｈｉｊｋｌｍｎｏｐｑｒｓｔｕｖｗｘｙｚ";
const KANA: &str = "ぁあぃいぅうぇえぉおかがきぎくぐけげこごさざしじすずせぜそぞただちぢっつづてでとどなにぬねのはばぱひびぴふぶぷへべぺほぼぽまみむめもゃやゅゆょよらりるれろゎわゐゑをんゔゝゞ\
ァアィイゥウェエォオカガキギクグケゲコゴサザシジスズセゼソゾタダチヂッツヅテデトドナニヌネノハバパヒビピフブプヘベペホボポマミムメモャヤュユョヨラリルレロヮワヰヱヲンヴヵヶーヽヾ";
const BOPOMOFO: &str = "ㄅㄆㄇㄈㄉㄊㄋㄌㄍㄎㄏㄐㄑㄒㄓㄔㄕㄖㄗㄘㄙㄚㄛㄜㄝㄞㄟㄠㄡㄢㄣㄤㄥㄦㄧㄨㄩˊˇˋ˙";
const JAMO: &str =
    "ㄱㄲㄳㄴㄵㄶㄷㄸㄹㄺㄻㄼㄽㄾㄿㅀㅁㅂㅃㅄㅅㅆㅇㅈㅉㅊㅋㅌㅍㅎㅏㅐㅑㅒㅓㅔㅕㅖㅗㅘㅙㅚㅛㅜㅝㅞㅟㅠㅡㅢㅣ";

/// Satin from the thin weight of a font, strokes at most `width` units wide.
fn plain_params(width: f64) -> Params {
    Params { monoline: Some(width), density: Some(0.52), fit: 2.0, ..Params::default() }
}

/// Crowded characters need thin columns and little pull compensation to stay open; below 10 mm the
/// centre lines are sewn as a running stitch.
fn plain_style(s: Style) -> Style {
    Style {
        min_height_mm: 13.0,
        max_height_mm: 75.0,
        min_width_mm: 0.7,
        pull_comp_mm: 0.12,
        run_below_mm: 10.0,
        ..s
    }
}

fn brush_params() -> Params {
    Params { crowded: true, width_scale: 0.96, fit: 2.5, ..Params::default() }
}

fn brush_style(s: Style) -> Style {
    Style {
        min_height_mm: 18.0,
        max_height_mm: 60.0,
        min_width_mm: 0.7,
        pull_comp_mm: 0.15,
        run_below_mm: 10.0,
        ..s
    }
}

/// Single-line fonts: the centre lines of a thin monoline font, one width (as `kasnak-sans`
/// if sewn as satin).
fn line_params() -> Params {
    Params { monoline: Some(91.0), ..Params::default() }
}

/// Single-line fonts sew a running stitch (triple at the default weight) at every size with
/// `GlyphStitch::Auto`; satin stays available by choice.
fn line_style(s: Style) -> Style {
    // Below 5 mm the dot of i and j runs into the stem.
    Style { min_height_mm: 5.0, max_height_mm: 50.0, run_below_mm: 200.0, ..s }
}

/// Characters of the built-in fonts: ASCII, Latin-1, Latin Extended-A and common
/// typographic punctuation (those the source font has).
pub(crate) fn builtin_chars() -> Vec<char> {
    let mut v = latin::required_chars();
    v.extend("–—‘’‚“”„•…€₺‹›™′″".chars());
    v
}

/// D-115: Cyrillic (Russian, Ukrainian, Belarusian, Bulgarian, Serbian, Macedonian, Kazakh), modern
/// Greek and Vietnamese.
pub(crate) fn more_scripts() -> Vec<char> {
    const RANGES: &[(u32, u32)] = &[
        (0x0400, 0x045F), // Cyrillic letters of the Slavic languages
        (0x0490, 0x0493), // Ґ ґ Ғ ғ
        (0x049A, 0x049B), // Қ қ
        (0x04A2, 0x04A3), // Ң ң
        (0x04AE, 0x04B1), // Ү ү Ұ ұ
        (0x04BA, 0x04BB), // Һ һ
        (0x04D8, 0x04D9), // Ә ә
        (0x04E8, 0x04E9), // Ө ө
        (0x2116, 0x2116), // №
        (0x0384, 0x038A), // Greek: tonos, capitals with tonos
        (0x038C, 0x038C),
        (0x038E, 0x03A1),
        (0x03A3, 0x03CE),
        (0x01A0, 0x01A1), // Vietnamese: Ơ ơ
        (0x01AF, 0x01B0), // Ư ư
        (0x1EA0, 0x1EF9), // letters with tone marks
        (0x20AB, 0x20AB), // ₫
    ];
    RANGES.iter().flat_map(|&(a, b)| (a..=b).filter_map(char::from_u32)).collect()
}

/// A rebuilt font `new` merged into the font it replaces: everything in `old` stays exactly as it is
/// (glyphs, kerning, metrics, style, stored routes), and the median stroke width is fixed at the old
/// value, so text that sewed with `old` sews the same (D-31). Added: the characters `old` lacks, the
/// helper glyphs they use (renumbered after the old ones), and the kerning of pairs with a new character.
fn add_new_chars(old_bytes: &[u8], new: FontData) -> FontData {
    let mut old = kasfont::decode(old_bytes).expect("old font");
    let median = crate::fonts::model::KasFont::from_bytes(old_bytes).expect("old font").median_width;
    old.median_width = Some(median as u32);
    let helper = |c: char| (PRIVATE_BASE..0x10_0000).contains(&(c as u32));
    let have: HashSet<char> = old.glyphs.iter().map(|g| g.ch).collect();
    let by_char: HashMap<char, &kasfont::GlyphData> = new.glyphs.iter().map(|g| (g.ch, g)).collect();
    // Vertical forms (U+100000 + code point) only for added characters: an old one keeps its form.
    let old_vertical =
        |c: char| char::from_u32((c as u32).wrapping_sub(0x10_0000)).is_some_and(|b| have.contains(&b));
    let added: HashSet<char> =
        by_char.keys().copied().filter(|&c| !helper(c) && !have.contains(&c) && !old_vertical(c)).collect();
    // The helpers the added glyphs use, through components of components.
    let mut todo: Vec<char> = added.iter().copied().collect();
    let mut helpers: Vec<char> = Vec::new();
    while let Some(c) = todo.pop() {
        for &(k, _, _) in by_char.get(&c).map_or(&[][..], |g| &g.components[..]) {
            if helper(k) && !helpers.contains(&k) {
                helpers.push(k);
                todo.push(k);
            }
        }
    }
    helpers.sort_unstable();
    let first =
        old.glyphs.iter().filter(|g| helper(g.ch)).map(|g| g.ch as u32 + 1).max().unwrap_or(PRIVATE_BASE);
    let rename: HashMap<char, char> = helpers
        .iter()
        .zip(first..)
        .map(|(&h, n)| (h, char::from_u32(n).expect("helper code point")))
        .collect();
    let name = |c: char| rename.get(&c).copied().unwrap_or(c);
    for &c in added.iter().chain(&helpers) {
        let mut g = by_char[&c].clone();
        g.ch = name(c);
        for k in &mut g.components {
            k.0 = name(k.0);
        }
        old.glyphs.push(g);
    }
    old.glyphs.sort_by_key(|g| g.ch);
    let new_pair = |a: char, b: char| added.contains(&a) || added.contains(&b);
    old.kerning.extend(new.kerning.iter().filter(|k| new_pair(k.0, k.1)));
    old.kern_base.extend(new.kern_base.iter().filter(|k| added.contains(&k.0)));
    old.kern_base.sort_unstable();
    old
}

/// The characters `new` has and `old` lacks, by script, with those of each script the font still lacks.
fn added_by_script(old: &FontData, new: &FontData) -> String {
    let has = |f: &FontData, c: char| f.glyphs.iter().any(|g| g.ch == c);
    let script = |c: char| match c as u32 {
        0x370..=0x3FF => "Greek",
        0x400..=0x4FF | 0x2116 => "Cyrillic",
        _ => "Vietnamese",
    };
    let all = more_scripts();
    let mut parts = Vec::new();
    for name in ["Cyrillic", "Greek", "Vietnamese"] {
        let want: Vec<char> = all.iter().copied().filter(|&c| script(c) == name).collect();
        let got = want.iter().filter(|&&c| has(new, c) && !has(old, c)).count();
        let lacks: String = want.iter().filter(|&&c| !has(new, c)).collect();
        let lacks = if lacks.is_empty() || lacks.chars().count() > 30 {
            String::new()
        } else {
            format!(" lacks {lacks}")
        };
        parts.push(format!("{name} {got}/{}{lacks}", want.len()));
    }
    let other: String = new
        .glyphs
        .iter()
        .map(|g| g.ch)
        .filter(|&c| !kasfont::is_private(c) && !has(old, c) && !all.contains(&c))
        .collect();
    if !other.is_empty() {
        parts.push(format!("other {other}"));
    }
    parts.join(", ")
}

fn repo_assets() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("assets").join("fonts")
}

/// The copyright statement of a licence file: its first paragraph (some span two lines).
fn copyright_of(licence: &str) -> String {
    let text = licence.trim_start_matches('\u{feff}');
    let para: Vec<&str> = text.lines().map(str::trim).take_while(|l| !l.is_empty()).collect();
    para.join(" ")
}

/// The Reserved Font Names a copyright statement declares ("none" when it declares none).
fn reserved_of(copyright: &str) -> String {
    match copyright.split_once("Reserved Font Name") {
        Some((_, rest)) => rest.trim_start_matches('s').trim().trim_end_matches('.').to_string(),
        None => "none".into(),
    }
}

fn package_version(dir: &Path) -> String {
    let text = std::fs::read_to_string(dir.join("package.json")).unwrap_or_default();
    text.lines()
        .find(|l| l.trim_start().starts_with("\"version\""))
        .and_then(|l| l.split('"').nth(3))
        .unwrap_or("?")
        .to_string()
}

#[test]
#[ignore]
fn build_builtin_fonts() {
    let pkgs = PathBuf::from(std::env::var("KASNAK_FONT_PKGS").expect("set KASNAK_FONT_PKGS"));
    let only = std::env::var("KASNAK_FONT").ok();
    let out = repo_assets();
    std::fs::create_dir_all(out.join("licenses")).unwrap();
    let old_readme = std::fs::read_to_string(out.join("README.md")).unwrap_or_default();
    let mut rows = Vec::new();
    for r in RECIPES {
        let skip = only.as_deref().is_some_and(|o| !o.split(',').any(|n| n.trim() == r.name));
        if skip && let Some(row) = old_readme.lines().find(|l| l.starts_with(&format!("| `{}` |", r.name))) {
            rows.push(row.to_string());
            continue;
        }
        let dir = pkgs.join(r.package);
        let bytes = std::fs::read(dir.join(r.file)).expect("source font");
        let face = rustybuzz::ttf_parser::Face::parse(&bytes, 0).expect("face");
        let version =
            crate::fonts::name_entry(&face, rustybuzz::ttf_parser::name_id::VERSION).unwrap_or_default();
        let licence_text = std::fs::read_to_string(dir.join("LICENSE_FONT")).expect("LICENSE_FONT");
        assert!(licence_text.contains("SIL Open Font License, Version 1.1"), "{}: not OFL 1.1", r.package);
        let copyright = copyright_of(&licence_text);
        let npm = format!("@expo-google-fonts/{}@{}", r.package, package_version(&dir));
        let row = format!(
            "| `{}` | {} | {} ({}) | `{}` `{}` | SIL OFL 1.1 | {} | {} |",
            r.name,
            r.category,
            r.family,
            version,
            npm,
            r.file,
            reserved_of(&copyright).replace('|', "/"),
            copyright.replace('|', "/")
        );
        rows.push(row);
        if skip {
            continue;
        }
        let opts = Options {
            name: Some(r.name.to_string()),
            license: format!("SIL OFL 1.1 (converted from {})", r.family),
            source: Some(format!("{} {version}; {copyright}; via npm {npm}", r.family)),
            chars: r.chars(),
            params: (r.params)(),
            per_char: Default::default(),
            style: None,
            file_name: r.file.to_string(),
            user: false,
            category: Some(r.kind),
            east_asian: !r.sets.is_empty(),
            body: Vec::new(),
            layout: script_height(r.name).is_some(),
            height_of: script_height(r.name).unwrap_or_default().chars().collect(),
        };
        let t = std::time::Instant::now();
        let (mut data, notes) = convert_with(&bytes, &opts).expect("convert");
        data.style = (r.style)(data.style);
        for g in &mut data.glyphs {
            if g.advance > 0 {
                g.advance += r.tracking;
            }
        }
        let path = out.join(format!("{}.kasfont", r.name));
        if let Ok(old_bytes) = std::fs::read(&path) {
            let old = kasfont::decode(&old_bytes).expect("old font");
            let same = old.glyphs.iter().filter(|g| data.glyphs.contains(g)).count();
            println!(
                "  converter today gives {same} of the {} old glyphs exactly; all are kept",
                old.glyphs.len()
            );
            data = add_new_chars(&old_bytes, data);
            println!("  added: {}", added_by_script(&old, &data));
        }
        crate::convert::add_routes(&mut data).expect("routes");
        let encoded = kasfont::encode(&data);
        println!("{}: {} bytes in {:.1} s", r.name, encoded.len(), t.elapsed().as_secs_f64());
        for n in &notes {
            println!("  - {n}");
        }
        std::fs::write(&path, &encoded).unwrap();
        std::fs::write(out.join("licenses").join(format!("{}.txt", r.name)), &licence_text).unwrap();
    }
    let readme = format!(
        "# Built-in embroidery fonts (D-55)\n\n\
Converted from fonts under the SIL Open Font License 1.1 by Kasnak's font converter\n\
(`crates/kasnak-text/src/convert.rs`, recipes in `src/fonts/recipes.rs`) and tuned for sewing.\n\
Each `.kasfont` is a Modified Version of its source font under the OFL; its licence (copyright\n\
line and full licence text) is in `licenses/<name>.txt`. The converted fonts use Kasnak names,\n\
so no Reserved Font Name (listed per font below) is used. The source files were obtained only\n\
through the npm packages listed below (original Google Fonts TrueType files); they are not part\n\
of this repository. The single-line fonts (`kasnak-line*`) are the centre lines of thin monoline\n\
fonts: they sew a running stitch at every size unless satin is chosen.\n\n\
| Kasnak name | style | source font (version) | npm package and file | licence | reserved font names | copyright |\n\
|---|---|---|---|---|---|---|\n{}\n",
        rows.join("\n")
    );
    std::fs::write(out.join("README.md"), readme).unwrap();
}

/// Sample sheets of the built-in converted fonts (`KASNAK_FONT` = one font).
#[test]
#[ignore]
fn kasfont_sheets() {
    let only = std::env::var("KASNAK_FONT").ok();
    for r in RECIPES {
        if only.as_deref().is_some_and(|o| o != r.name) {
            continue;
        }
        super::tools::sheets(r.name, &kasnak_core::FontRef::Builtin { name: r.name.into() }, &|_| None);
    }
}

#[test]
fn a_rebuild_keeps_the_old_glyphs() {
    use kasfont::{GlyphData, SegData, StrokeData, VMetrics};
    let stem = |x: i32, w: u32| StrokeData {
        start: [x, 0],
        segs: vec![SegData::Line([x, 700])],
        widths: vec![(0, w)],
        ext: [None, None],
        lift: false,
    };
    let glyph = |ch, strokes, components| GlyphData { ch, advance: 300, components, strokes, areas: vec![] };
    let font = |glyphs, kerning| FontData {
        name: "T".into(),
        license: String::new(),
        source: String::new(),
        metrics: VMetrics::default(),
        style: Style::default(),
        glyphs,
        kerning,
        kern_base: vec![],
        routes: vec![],
        median_width: None,
        layout: None,
    };
    let old = font(
        vec![
            glyph('I', vec![stem(150, 90)], vec![]),
            glyph('\u{F0000}', vec![stem(0, 90)], vec![]),
            glyph('Ï', vec![], vec![('I', 0, 0), ('\u{F0000}', 150, 800)]),
        ],
        vec![('I', 'I', -20)],
    );
    // Today's converter draws I wider and numbers its helper glyphs anew.
    let new = font(
        vec![
            glyph('I', vec![stem(150, 120)], vec![]),
            glyph('\u{F0000}', vec![stem(0, 60)], vec![]),
            glyph('Ї', vec![], vec![('I', 0, 0), ('\u{F0000}', 150, 800)]),
            glyph('Б', vec![stem(80, 200), stem(300, 200)], vec![]),
        ],
        vec![('I', 'I', -30), ('Б', 'I', -10)],
    );
    let merged = add_new_chars(&kasfont::encode(&old), new);
    assert!(old.glyphs.iter().all(|g| merged.glyphs.contains(g)));
    let yi = merged.glyphs.iter().find(|g| g.ch == 'Ї').expect("Ї");
    assert_eq!(yi.components, vec![('I', 0, 0), ('\u{F0001}', 150, 800)]);
    let mark = merged.glyphs.iter().find(|g| g.ch == '\u{F0001}').expect("helper");
    assert_eq!(mark.strokes[0].widths, vec![(0, 60)]);
    assert_eq!(merged.glyphs.len(), 6);
    assert_eq!(merged.kerning, vec![('I', 'I', -20), ('Б', 'I', -10)]);
    assert_eq!(merged.median_width, Some(90));
}

/// Proof that a rebuild changed no character a font already had (D-31): compares every font with
/// its old file in `KASNAK_OLD_FONTS` (glyphs, kerning, metrics, style, routes, median width) and sews
/// the old characters with both files (sizes 5 and 20 mm, weights 1 and 1.6): the stitches must match.
#[test]
#[ignore]
fn kasfont_kept() {
    use kasnak_core::{FontRef, TextAlign, TextSpec};
    use std::sync::Arc;
    let old_dir = PathBuf::from(std::env::var("KASNAK_OLD_FONTS").expect("set KASNAK_OLD_FONTS"));
    let only = std::env::var("KASNAK_FONT").ok();
    for r in RECIPES {
        if only.as_deref().is_some_and(|o| !o.split(',').any(|n| n.trim() == r.name)) {
            continue;
        }
        let file = format!("{}.kasfont", r.name);
        let old_bytes = std::fs::read(old_dir.join(&file)).expect("old font");
        let new_bytes = std::fs::read(repo_assets().join(&file)).expect("new font");
        let (old, new) = (kasfont::decode(&old_bytes).unwrap(), kasfont::decode(&new_bytes).unwrap());
        assert_eq!((&old.name, &old.license, &old.source), (&new.name, &new.license, &new.source), "{file}");
        assert_eq!((old.metrics, old.style), (new.metrics, new.style), "{file}");
        let median = crate::fonts::model::KasFont::from_bytes(&old_bytes).unwrap().median_width;
        assert_eq!(new.median_width, Some(median as u32), "{file}: median width");
        let have: HashSet<char> = old.glyphs.iter().map(|g| g.ch).collect();
        let kept = old.glyphs.iter().filter(|g| new.glyphs.contains(g)).count();
        assert_eq!(kept, old.glyphs.len(), "{file}: changed glyphs");
        assert!(old.kerning.iter().all(|k| new.kerning.contains(k)), "{file}: kerning");
        let old_pairs = new.kerning.iter().filter(|k| have.contains(&k.0) && have.contains(&k.1)).count();
        assert_eq!(old_pairs, old.kerning.len(), "{file}: new kerning between old letters");
        assert!(old.kern_base.iter().all(|k| new.kern_base.contains(k)), "{file}: kern base");
        assert!(new.kern_base.iter().all(|k| !have.contains(&k.0) || old.kern_base.contains(k)), "{file}");
        assert!(old.routes.iter().all(|k| new.routes.contains(k)), "{file}: routes");
        // Sewn: the old characters (every n-th of a large font) and some accented words.
        let chars: Vec<char> = old
            .glyphs
            .iter()
            .map(|g| g.ch)
            .filter(|c| !kasfont::is_private(*c) && !c.is_whitespace())
            .collect();
        let step = (chars.len() / 300).max(1);
        let text: String = chars.iter().step_by(step).collect::<String>() + " Ağır İşçi Ölçü ÉÀÇ";
        let assets = |name: &str| match name {
            "old.kasfont" => Some(Arc::new(old_bytes.clone())),
            "new.kasfont" => Some(Arc::new(new_bytes.clone())),
            _ => None,
        };
        let mut sewn = 0;
        for (h, weight) in [(5.0, 1.0), (20.0, 1.0), (20.0, 1.6)] {
            let spec = |asset: &str| TextSpec {
                text: text.clone(),
                font: FontRef::Embedded { asset: asset.into() },
                height_mm: h,
                weight,
                align: TextAlign::Left,
                ..TextSpec::default()
            };
            let v = kasnak_core::Design::new().settings.defaults_version;
            let (a, _) = super::tools::stitch_text_v(spec("old.kasfont"), &assets, v);
            let (b, _) = super::tools::stitch_text_v(spec("new.kasfont"), &assets, v);
            assert_eq!(a.commands, b.commands, "{file}: stitches at {h} mm, weight {weight}");
            sewn += a.commands.len();
        }
        println!(
            "{}: {} old glyphs unchanged, {} added; {} kerning pairs kept, {} added; {} stitches compared",
            r.name,
            old.glyphs.len(),
            new.glyphs.len() - old.glyphs.len(),
            old.kerning.len(),
            new.kerning.len() - old.kerning.len(),
            sewn
        );
    }
}
