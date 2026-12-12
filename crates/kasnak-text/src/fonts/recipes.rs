//! How the built-in converted fonts are made (D-55): source font, conversion settings and
//! sewing style of each. Rebuild them (only when the converter or a recipe changes) with
//!
//! ```text
//! KASNAK_FONT_PKGS=<node_modules/@expo-google-fonts> \
//!   cargo test -p kasnak-text --release build_builtin_fonts -- --ignored --nocapture
//! ```
//!
//! `KASNAK_FONT=a,b` rebuilds only those fonts (the README table is always rewritten; it reads
//! every package, so fetch the exact versions it lists). Check new fonts with `kasfont_gate`.
//!
//! The source fonts are the original TrueType files of Google Fonts, all under the SIL Open
//! Font License 1.1, vendored by the npm packages `@expo-google-fonts/<package>` (fetched
//! with `pnpm add` into a scratch folder; never committed). The tool writes
//! `assets/fonts/<name>.kasfont`, the font's licence `assets/fonts/licenses/<name>.txt`
//! (the package's `LICENSE_FONT`: copyright line + OFL 1.1 text) and the provenance table
//! `assets/fonts/README.md`. Converted fonts get Kasnak names, so no Reserved Font Name is
//! used by a modified version (OFL condition 3).

use std::path::{Path, PathBuf};

use crate::convert::strokify::Params;
use crate::convert::{Options, convert_with};
use crate::fonts::kasfont::{self, Style};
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
    },
];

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
    let mut rows = Vec::new();
    for r in RECIPES {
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
        if only.as_deref().is_some_and(|o| !o.split(',').any(|n| n.trim() == r.name)) {
            continue;
        }
        let opts = Options {
            name: Some(r.name.to_string()),
            license: format!("SIL OFL 1.1 (converted from {})", r.family),
            source: Some(format!("{} {version}; {copyright}; via npm {npm}", r.family)),
            chars: builtin_chars(),
            params: (r.params)(),
            per_char: Default::default(),
            style: None,
            file_name: r.file.to_string(),
            user: false,
            category: Some(r.kind),
        };
        let t = std::time::Instant::now();
        let (mut data, notes) = convert_with(&bytes, &opts).expect("convert");
        data.style = (r.style)(data.style);
        for g in &mut data.glyphs {
            if g.advance > 0 {
                g.advance += r.tracking;
            }
        }
        crate::convert::add_routes(&mut data).expect("routes");
        let encoded = kasfont::encode(&data);
        println!("{}: {} bytes in {:.1} s", r.name, encoded.len(), t.elapsed().as_secs_f64());
        for n in &notes {
            println!("  - {n}");
        }
        std::fs::write(out.join(format!("{}.kasfont", r.name)), &encoded).unwrap();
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
