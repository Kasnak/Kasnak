//! User thread charts (CO-04 … CO-06, D-51): CSV and `.kasthreads` import, `.kasthreads`
//! export, and chart-to-chart conversion tables.
//!
//! Kasnak never bundles brand charts (D-18): users bring their own charts (a colour card typed
//! into a spreadsheet, a list exported from another program, their "stash") and the app keeps
//! them per user. Everything here works on bytes in memory (no filesystem; WebAssembly-safe).
//!
//! ## CSV
//! Tolerant by design, because real lists come from spreadsheets in many locales:
//! - encoding: UTF-8 (with or without BOM), UTF-16 LE/BE (BOM, or zero bytes that betray it),
//!   otherwise Windows-1252 in which the six Icelandic letters (Ð ð Ý ý Þ þ) are read as the
//!   Turkish letters of Windows-1254 at the same byte (Ğ ğ İ ı Ş ş) — Turkish names are far more
//!   likely in thread lists than Icelandic ones;
//! - separator: `,` `;` tab or `|`, whichever gives the most rows with the same number of
//!   columns (RFC 4180 quoting with `""` escapes is honoured);
//! - header: detected from column names in English, Turkish, German, French and Spanish
//!   (name, code / number, hex / colour, r g b, brand …); without a header the columns are
//!   recognised from their content (a hex column, or three adjacent 0–255 columns; the most
//!   "wordy" column is the name, a short code-like column the code, a column with one repeated
//!   value the brand);
//! - colours: `#rrggbb`, `rrggbb`, `#rgb`, `0xrrggbb`, separate r / g / b columns, or one cell
//!   holding `r,g,b` / `r g b` / `rgb(r, g, b)`;
//! - rows without a readable colour are skipped and listed in [`ImportedChart::skipped`].
//!
//! ## `.kasthreads` (JSON, UTF-8)
//! ```json
//! {
//!   "format": "kasnak-threads",
//!   "version": 1,
//!   "id": "user-my-stash",
//!   "name": "My stash",
//!   "brand": "Example Poly 40",
//!   "threads": [
//!     { "code": "1001", "name": "Snow", "color": "#fafafa" },
//!     { "code": "2040", "name": "Deep Red", "color": "#a01020", "brand": "Other Rayon 40",
//!       "weight": 40, "lab": [33.9, 54.8, 32.2] }
//!   ]
//! }
//! ```
//! `format`, `version`, `id` and `brand` are optional when reading (so the JSON of a plain
//! `ThreadChart` — `{id, name, threads}` — is accepted too); unknown fields are ignored and a
//! newer `version` is read as far as it is understood. A chart-level `brand` applies to every
//! thread without its own. `weight` and `lab` are informative (the colour is always `color`).

use crate::{ThreadChart, rgb_to_lab};
use kasnak_core::{Error, Result, Rgb, Thread};
use serde::{Deserialize, Serialize};

/// `format` value of `.kasthreads` files.
pub const KASTHREADS_FORMAT: &str = "kasnak-threads";
/// Current `.kasthreads` version.
pub const KASTHREADS_VERSION: u32 = 1;
/// Largest chart file accepted (8 MiB).
pub const MAX_CHART_BYTES: usize = 8 * 1024 * 1024;
/// Most threads read from one chart.
pub const MAX_CHART_THREADS: usize = 20_000;
/// Longest text kept per field (characters).
const MAX_FIELD_CHARS: usize = 200;
/// Most skipped-row notes listed.
const MAX_NOTES: usize = 100;

/// A chart read from a user file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ImportedChart {
    /// The chart; `id` is [`user_chart_id`] of the name unless the file stores one.
    pub chart: ThreadChart,
    /// The chart's brand when the file names one (`.kasthreads` `brand`, or a CSV brand column
    /// with a single value). Threads carry it in `Thread::brand` as well.
    pub brand: Option<String>,
    /// Rows or entries that were skipped, with the reason (line numbers are 1-based).
    pub skipped: Vec<String>,
}

/// One thread of a `.kasthreads` file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KasThread {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    #[serde(default)]
    pub name: String,
    /// `"#rrggbb"`.
    pub color: Rgb,
    /// Overrides the chart brand for this thread.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub brand: Option<String>,
    /// Thread weight (e.g. 40), informative.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weight: Option<u32>,
    /// CIELAB (D65) as `[L, a, b]`, informative.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lab: Option<[f64; 3]>,
}

/// The `.kasthreads` document.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KasThreadsFile {
    #[serde(default = "default_format")]
    pub format: String,
    #[serde(default = "default_version")]
    pub version: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default)]
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub brand: Option<String>,
    pub threads: Vec<KasThread>,
}

fn default_format() -> String {
    KASTHREADS_FORMAT.into()
}

fn default_version() -> u32 {
    KASTHREADS_VERSION
}

/// A stable id for a user chart named `name`: `user-` + a lower-case ASCII slug (Turkish and
/// other common accented letters transliterated), e.g. `"Benim İpliklerim"` →
/// `"user-benim-ipliklerim"`.
pub fn user_chart_id(name: &str) -> String {
    let mut slug = String::new();
    for ch in fold(name).chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch);
        } else if !slug.is_empty() && !slug.ends_with('-') {
            slug.push('-');
        }
        if slug.len() >= 48 {
            break;
        }
    }
    let slug = slug.trim_end_matches('-');
    if slug.is_empty() { "user-chart".into() } else { format!("user-{slug}") }
}

/// A chart by id: the built-in charts first (built-in ids win on clashes, D-51), then the
/// user's charts.
pub fn find_chart(id: &str, user_charts: &[ThreadChart]) -> Option<ThreadChart> {
    crate::chart_by_id(id).or_else(|| user_charts.iter().find(|c| c.id == id).cloned())
}

/// Read a chart file: `.kasthreads` / `.json` as JSON, `.csv` / `.tsv` / `.txt` as CSV; other
/// names are sniffed (a document starting with `{` is JSON). The CSV chart name is the file
/// name without its extension.
pub fn parse_chart_file(file_name: &str, bytes: &[u8]) -> Result<ImportedChart> {
    let lower = file_name.to_ascii_lowercase();
    let stem = file_name.rsplit(['/', '\\']).next().unwrap_or(file_name);
    let stem = stem.rsplit_once('.').map_or(stem, |(s, _)| s);
    let json = if lower.ends_with(".kasthreads") || lower.ends_with(".json") {
        true
    } else if lower.ends_with(".csv") || lower.ends_with(".tsv") || lower.ends_with(".txt") {
        false
    } else {
        decode_text(bytes)?.trim_start().starts_with('{')
    };
    if json {
        let mut c = parse_kasthreads(bytes)?;
        if c.chart.name.trim().is_empty() {
            c.chart.name = stem.to_string();
            c.chart.id = user_chart_id(stem);
        }
        Ok(c)
    } else {
        parse_chart_csv(bytes, stem)
    }
}

// ---------------------------------------------------------------------------------------------
// .kasthreads
// ---------------------------------------------------------------------------------------------

/// Parse a `.kasthreads` document (see the module docs).
pub fn parse_kasthreads(bytes: &[u8]) -> Result<ImportedChart> {
    if bytes.len() > MAX_CHART_BYTES {
        return Err(Error::Parse(format!("thread chart too large ({} bytes)", bytes.len())));
    }
    let text = decode_text(bytes)?;
    let file: KasThreadsFile = serde_json::from_str(text.trim_start_matches('\u{feff}'))
        .map_err(|e| Error::Parse(format!("not a valid .kasthreads file: {e}")))?;
    if file.format != KASTHREADS_FORMAT {
        return Err(Error::Parse(format!("not a .kasthreads file (format {:?})", file.format)));
    }
    let mut skipped = Vec::new();
    if file.version > KASTHREADS_VERSION {
        skipped.push(format!(
            "made by a newer Kasnak (version {}): only the fields this version knows were read",
            file.version
        ));
    }
    if file.threads.len() > MAX_CHART_THREADS {
        skipped
            .push(format!("only the first {MAX_CHART_THREADS} of {} threads were read", file.threads.len()));
    }
    let chart_brand = file.brand.as_deref().map(clean).filter(|b| !b.is_empty());
    let threads: Vec<Thread> = file
        .threads
        .iter()
        .take(MAX_CHART_THREADS)
        .map(|t| Thread {
            color: t.color,
            name: clean(&t.name),
            brand: t.brand.as_deref().map(clean).filter(|b| !b.is_empty()).or_else(|| chart_brand.clone()),
            code: t.code.as_deref().map(clean).filter(|c| !c.is_empty()),
        })
        .collect();
    if threads.is_empty() {
        return Err(Error::Parse("the thread chart has no threads".into()));
    }
    let name = clean(&file.name);
    let id = file.id.as_deref().map(clean).filter(|s| !s.is_empty()).unwrap_or_else(|| user_chart_id(&name));
    Ok(ImportedChart { chart: ThreadChart { id, name, threads }, brand: chart_brand, skipped })
}

/// The `.kasthreads` document for a chart. A brand shared by every thread is stored once at the
/// chart level; each thread gets its CIELAB value (informative).
pub fn chart_to_kasthreads(chart: &ThreadChart) -> KasThreadsFile {
    let first = chart.threads.first().and_then(|t| t.brand.clone());
    let shared = first.filter(|b| chart.threads.iter().all(|t| t.brand.as_deref() == Some(b.as_str())));
    let round = |v: f64| (v * 100.0).round() / 100.0;
    KasThreadsFile {
        format: KASTHREADS_FORMAT.into(),
        version: KASTHREADS_VERSION,
        id: Some(chart.id.clone()),
        name: chart.name.clone(),
        brand: shared.clone(),
        threads: chart
            .threads
            .iter()
            .map(|t| {
                let lab = rgb_to_lab(t.color);
                KasThread {
                    code: t.code.clone(),
                    name: t.name.clone(),
                    color: t.color,
                    brand: if shared.is_some() { None } else { t.brand.clone() },
                    weight: None,
                    lab: Some([round(lab.l), round(lab.a), round(lab.b)]),
                }
            })
            .collect(),
    }
}

/// Serialise a chart as a `.kasthreads` document (pretty-printed UTF-8 JSON, no BOM).
pub fn write_kasthreads(chart: &ThreadChart) -> String {
    serde_json::to_string_pretty(&chart_to_kasthreads(chart)).unwrap_or_else(|_| "{}".into())
}

// ---------------------------------------------------------------------------------------------
// CSV
// ---------------------------------------------------------------------------------------------

/// What a CSV column holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Col {
    Name,
    Code,
    Hex,
    R,
    G,
    B,
    /// One cell with all three components (`r,g,b`, `rgb(…)`).
    Rgb,
    Brand,
}

/// Parse a CSV thread list (see the module docs). `name` names the chart (usually the file
/// name without extension).
pub fn parse_chart_csv(bytes: &[u8], name: &str) -> Result<ImportedChart> {
    if bytes.len() > MAX_CHART_BYTES {
        return Err(Error::Parse(format!("thread chart too large ({} bytes)", bytes.len())));
    }
    let text = decode_text(bytes)?;
    let sep = detect_separator(&text);
    let rows: Vec<(usize, Vec<String>)> = tokenize(&text, sep)
        .into_iter()
        .filter(|(_, cells)| cells.iter().any(|c| !c.trim().is_empty()))
        .filter(|(_, cells)| !cells[0].trim_start().starts_with("//"))
        .collect();
    if rows.is_empty() {
        return Err(Error::Parse("the thread list is empty".into()));
    }
    let width = rows.iter().map(|(_, c)| c.len()).max().unwrap_or(0);
    let (roles, data_start) = match header_roles(&rows[0].1) {
        Some(roles) => (roles, 1),
        None => (content_roles(&rows, width), 0),
    };
    let has_color = roles.iter().any(|r| matches!(r, Some(Col::Hex | Col::Rgb)))
        || [Col::R, Col::G, Col::B].iter().all(|c| roles.contains(&Some(*c)));
    if !has_color {
        return Err(Error::Parse(
            "no colour column found: the list needs a hex column (#rrggbb) or r, g, b columns".into(),
        ));
    }
    let col = |role: Col| roles.iter().position(|r| *r == Some(role));
    let cell = |cells: &[String], role: Col| col(role).and_then(|i| cells.get(i)).map(|s| clean(s));

    let mut threads = Vec::new();
    let mut skipped = Vec::new();
    let note = |skipped: &mut Vec<String>, msg: String| {
        if skipped.len() < MAX_NOTES {
            skipped.push(msg);
        } else if skipped.len() == MAX_NOTES {
            skipped.push("further skipped rows were not listed".into());
        }
    };
    for (line, cells) in &rows[data_start..] {
        if threads.len() >= MAX_CHART_THREADS {
            note(&mut skipped, format!("only the first {MAX_CHART_THREADS} threads were read"));
            break;
        }
        let color = cell(cells, Col::Hex)
            .and_then(|s| parse_hex(&s))
            .or_else(|| cell(cells, Col::Rgb).and_then(|s| parse_rgb_cell(&s)))
            .or_else(|| {
                let r = parse_byte(&cell(cells, Col::R)?)?;
                let g = parse_byte(&cell(cells, Col::G)?)?;
                let b = parse_byte(&cell(cells, Col::B)?)?;
                Some(Rgb::new(r, g, b))
            });
        let Some(color) = color else {
            let shown: String = cells.join(&sep.to_string()).chars().take(60).collect();
            note(&mut skipped, format!("line {line}: no readable colour ({shown})"));
            continue;
        };
        let code = cell(cells, Col::Code).filter(|s| !s.is_empty());
        let mut name = cell(cells, Col::Name).unwrap_or_default();
        if name.is_empty() {
            name = code.clone().unwrap_or_else(|| color.to_hex());
        }
        let brand = cell(cells, Col::Brand).filter(|s| !s.is_empty());
        threads.push(Thread { color, name, brand, code });
    }
    if threads.is_empty() {
        return Err(Error::Parse(match skipped.first() {
            Some(first) => format!("no threads could be read ({first})"),
            None => "no threads could be read".into(),
        }));
    }
    let first_brand = threads[0].brand.clone();
    let brand = first_brand.filter(|b| threads.iter().all(|t| t.brand.as_deref() == Some(b.as_str())));
    let name = clean(name);
    let name = if name.is_empty() { "My threads".to_string() } else { name };
    Ok(ImportedChart { chart: ThreadChart { id: user_chart_id(&name), name, threads }, brand, skipped })
}

/// Trim, drop control characters and limit the length.
fn clean(s: &str) -> String {
    s.chars().filter(|c| !c.is_control()).take(MAX_FIELD_CHARS).collect::<String>().trim().to_string()
}

/// Lower-case, Turkish / accented letters folded to ASCII.
fn fold(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        let m = match ch {
            'ç' | 'Ç' => "c",
            'ğ' | 'Ğ' => "g",
            'ı' | 'İ' | 'í' | 'ì' | 'î' | 'ï' | 'Í' | 'Ì' | 'Î' | 'Ï' => "i",
            'ö' | 'Ö' | 'ó' | 'ò' | 'ô' | 'õ' | 'Ó' | 'Ò' | 'Ô' | 'Õ' | 'ø' | 'Ø' => "o",
            'ş' | 'Ş' | 'ș' | 'Ș' => "s",
            'ü' | 'Ü' | 'ú' | 'ù' | 'û' | 'Ú' | 'Ù' | 'Û' => "u",
            'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' | 'Á' | 'À' | 'Â' | 'Ä' | 'Ã' | 'Å' => "a",
            'é' | 'è' | 'ê' | 'ë' | 'É' | 'È' | 'Ê' | 'Ë' => "e",
            'ñ' | 'Ñ' => "n",
            'ß' => "ss",
            _ => {
                for l in ch.to_lowercase() {
                    out.push(l);
                }
                continue;
            }
        };
        out.push_str(m);
    }
    out
}

/// Decode a text file (see the module docs for the rules).
pub fn decode_text(bytes: &[u8]) -> Result<String> {
    if bytes.len() > MAX_CHART_BYTES {
        return Err(Error::Parse(format!("file too large ({} bytes)", bytes.len())));
    }
    let utf16 = |data: &[u8], le: bool| -> String {
        let units: Vec<u16> = data
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&c| if le { u16::from_le_bytes(c) } else { u16::from_be_bytes(c) })
            .collect();
        String::from_utf16_lossy(&units)
    };
    if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        return Ok(String::from_utf8_lossy(rest).into_owned());
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        return Ok(utf16(rest, true));
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        return Ok(utf16(rest, false));
    }
    // UTF-16 without BOM: many zero bytes on one side of mostly-ASCII text.
    if bytes.len() >= 4 {
        let n = bytes.len() / 2;
        let odd_zero = bytes.iter().skip(1).step_by(2).filter(|&&b| b == 0).count();
        let even_zero = bytes.iter().step_by(2).filter(|&&b| b == 0).count();
        if odd_zero * 10 >= n * 7 && even_zero * 10 < n {
            return Ok(utf16(bytes, true));
        }
        if even_zero * 10 >= n * 7 && odd_zero * 10 < n {
            return Ok(utf16(bytes, false));
        }
    }
    match std::str::from_utf8(bytes) {
        Ok(s) => Ok(s.to_string()),
        Err(_) => Ok(bytes.iter().map(|&b| cp1252_tr(b)).collect()),
    }
}

/// Windows-1252 with the Turkish letters of Windows-1254 in place of the Icelandic ones.
fn cp1252_tr(b: u8) -> char {
    const HIGH: [char; 32] = [
        '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž', '\u{8f}',
        '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}', 'ž', 'Ÿ',
    ];
    match b {
        0x80..=0x9F => HIGH[(b - 0x80) as usize],
        0xD0 => 'Ğ',
        0xDD => 'İ',
        0xDE => 'Ş',
        0xF0 => 'ğ',
        0xFD => 'ı',
        0xFE => 'ş',
        _ => b as char,
    }
}

/// Split `text` into rows of cells (RFC 4180 quoting). Returns `(1-based line, cells)`.
fn tokenize(text: &str, sep: char) -> Vec<(usize, Vec<String>)> {
    let mut rows = Vec::new();
    let mut cells: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    let mut at_cell_start = true;
    let mut line = 1usize;
    let mut row_line = 1usize;
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if quoted {
            if ch == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    cur.push('"');
                } else {
                    quoted = false;
                }
            } else {
                if ch == '\n' {
                    line += 1;
                }
                cur.push(ch);
            }
            continue;
        }
        match ch {
            '"' if at_cell_start => {
                quoted = true;
                at_cell_start = false;
            }
            c if c == sep => {
                cells.push(std::mem::take(&mut cur));
                at_cell_start = true;
            }
            '\r' | '\n' => {
                if ch == '\r' && chars.peek() == Some(&'\n') {
                    chars.next();
                }
                cells.push(std::mem::take(&mut cur));
                rows.push((row_line, std::mem::take(&mut cells)));
                line += 1;
                row_line = line;
                at_cell_start = true;
            }
            ' ' if at_cell_start => {} // leading blanks before a quote
            c => {
                cur.push(c);
                at_cell_start = false;
            }
        }
    }
    if !cur.is_empty() || !cells.is_empty() {
        cells.push(cur);
        rows.push((row_line, cells));
    }
    rows
}

/// The separator giving the most rows with the same number (≥ 2) of cells, among the first 40
/// non-empty lines. Ties prefer tab, then `;`, `,`, `|`.
fn detect_separator(text: &str) -> char {
    let sample: String =
        text.lines().filter(|l| !l.trim().is_empty()).take(40).collect::<Vec<_>>().join("\n");
    let mut best = (',', 0usize, 0usize);
    for sep in ['\t', ';', ',', '|'] {
        let rows = tokenize(&sample, sep);
        let mut counts = std::collections::BTreeMap::new();
        for (_, cells) in &rows {
            if cells.len() >= 2 {
                *counts.entry(cells.len()).or_insert(0usize) += 1;
            }
        }
        if let Some((&width, &n)) = counts.iter().max_by_key(|(w, n)| (**n, **w))
            && (n > best.1 || (n == best.1 && width > best.2))
        {
            best = (sep, n, width);
        }
    }
    best.0
}

/// Column roles from a header row, or `None` when the row does not look like a header.
fn header_roles(cells: &[String]) -> Option<Vec<Option<Col>>> {
    // A row with a colour value in it is data, not a header.
    if cells.iter().any(|c| parse_hex_strict(c).is_some()) {
        return None;
    }
    let roles: Vec<Option<Col>> = cells.iter().map(|c| header_word(c)).collect();
    let known = roles.iter().filter(|r| r.is_some()).count();
    if known == 0 {
        return None;
    }
    // Keep only the first column of each role.
    let mut seen: Vec<Col> = Vec::new();
    let roles = roles
        .into_iter()
        .map(|r| match r {
            Some(c) if !seen.contains(&c) => {
                seen.push(c);
                Some(c)
            }
            _ => None,
        })
        .collect();
    Some(roles)
}

fn header_word(cell: &str) -> Option<Col> {
    let w: String = fold(cell).chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    const NAME: &[&str] = &[
        "name",
        "names",
        "colorname",
        "colourname",
        "threadname",
        "description",
        "desc",
        "label",
        "title",
        "isim",
        "ad",
        "adi",
        "renkadi",
        "iplikadi",
        "aciklama",
        "bezeichnung",
        "nom",
        "nombre",
        "beschreibung",
    ];
    const CODE: &[&str] = &[
        "code",
        "codes",
        "number",
        "no",
        "nr",
        "num",
        "id",
        "ref",
        "sku",
        "art",
        "artnr",
        "article",
        "catalog",
        "catalogue",
        "catno",
        "threadnumber",
        "threadno",
        "threadcode",
        "colorcode",
        "colourcode",
        "colornumber",
        "colournumber",
        "kod",
        "kodu",
        "renkkodu",
        "numara",
        "renkno",
        "nummer",
        "farbnummer",
        "numero",
        "codigo",
        "reference",
    ];
    const HEX: &[&str] = &[
        "hex",
        "hexcode",
        "html",
        "web",
        "rgbhex",
        "hexrgb",
        "colorhex",
        "colourhex",
        "hexcolor",
        "hexcolour",
        "color",
        "colour",
        "renk",
        "farbe",
        "couleur",
        "value",
        "hexvalue",
    ];
    const RGB: &[&str] = &["rgb", "rgbvalue", "rgbvalues"];
    const R: &[&str] = &["r", "red", "kirmizi", "rot", "rouge", "rojo"];
    const G: &[&str] = &["g", "green", "yesil", "grun", "vert", "verde"];
    const B: &[&str] = &["b", "blue", "mavi", "blau", "bleu", "azul"];
    const BRAND: &[&str] = &[
        "brand",
        "manufacturer",
        "maker",
        "make",
        "marka",
        "uretici",
        "chart",
        "line",
        "series",
        "hersteller",
        "marque",
        "marca",
        "vendor",
    ];
    let is = |list: &[&str]| list.contains(&w.as_str());
    Some(if is(NAME) {
        Col::Name
    } else if is(CODE) {
        Col::Code
    } else if is(HEX) {
        Col::Hex
    } else if is(RGB) {
        Col::Rgb
    } else if is(R) {
        Col::R
    } else if is(G) {
        Col::G
    } else if is(B) {
        Col::B
    } else if is(BRAND) {
        Col::Brand
    } else {
        return None;
    })
}

/// Column roles recognised from the content of headerless rows.
fn content_roles(rows: &[(usize, Vec<String>)], width: usize) -> Vec<Option<Col>> {
    let sample: Vec<&Vec<String>> = rows.iter().map(|(_, c)| c).take(200).collect();
    let n = sample.len().max(1);
    let frac = |col: usize, f: &dyn Fn(&str) -> bool| {
        sample.iter().filter(|r| r.get(col).is_some_and(|c| f(c.trim()))).count() as f64 / n as f64
    };
    let mut roles: Vec<Option<Col>> = vec![None; width];
    // Colour: a column of hex values (prefer one with '#' or letters a-f), else r, g, b columns,
    // else one column of "r,g,b" triples.
    let hex_cols: Vec<(usize, f64, bool)> = (0..width)
        .map(|i| {
            let f = frac(i, &|c| parse_hex(c).is_some());
            let marked = frac(i, &|c| {
                c.starts_with('#')
                    || c.to_ascii_lowercase().starts_with("0x")
                    || c.chars().any(|ch| ch.is_ascii_hexdigit() && ch.is_ascii_alphabetic())
            }) > 0.0;
            (i, f, marked)
        })
        .filter(|&(_, f, _)| f >= 0.8)
        .collect();
    let byte_cols: Vec<bool> = (0..width).map(|i| frac(i, &|c| parse_byte(c).is_some()) >= 0.9).collect();
    let triple = (0..width.saturating_sub(2)).find(|&i| byte_cols[i] && byte_cols[i + 1] && byte_cols[i + 2]);
    let marked_hex = hex_cols.iter().find(|h| h.2).map(|h| h.0);
    if let Some(i) = marked_hex {
        roles[i] = Some(Col::Hex);
    } else if let Some(i) = triple {
        roles[i] = Some(Col::R);
        roles[i + 1] = Some(Col::G);
        roles[i + 2] = Some(Col::B);
    } else if let Some(h) = hex_cols.first() {
        roles[h.0] = Some(Col::Hex);
    } else if let Some(i) = (0..width).find(|&i| frac(i, &|c| parse_rgb_cell(c).is_some()) >= 0.8) {
        roles[i] = Some(Col::Rgb);
    }
    // Text columns: the most letter-rich is the name; a column with digits and short cells is the
    // code; a column with a single repeated value is the brand.
    let free: Vec<usize> = (0..width).filter(|&i| roles[i].is_none()).collect();
    let letters = |i: usize| {
        sample
            .iter()
            .map(|r| r.get(i).map_or(0, |c| c.chars().filter(|c| c.is_alphabetic()).count()))
            .sum::<usize>()
    };
    let distinct = |i: usize| {
        let mut v: Vec<&str> = sample.iter().filter_map(|r| r.get(i).map(|c| c.trim())).collect();
        v.sort_unstable();
        v.dedup();
        v.len()
    };
    if let Some(&brand) = free.iter().find(|&&i| n >= 3 && distinct(i) == 1 && letters(i) > 0) {
        roles[brand] = Some(Col::Brand);
    }
    let free: Vec<usize> = (0..width).filter(|&i| roles[i].is_none()).collect();
    let code = free
        .iter()
        .copied()
        .filter(|&i| {
            frac(i, &|c| !c.is_empty() && c.len() <= 12 && c.chars().any(|ch| ch.is_ascii_digit())) >= 0.8
        })
        .min_by_key(|&i| letters(i));
    if let Some(i) = code {
        roles[i] = Some(Col::Code);
    }
    if let Some(i) = (0..width).filter(|&i| roles[i].is_none()).max_by_key(|&i| letters(i))
        && letters(i) > 0
    {
        roles[i] = Some(Col::Name);
    }
    roles
}

/// `#rrggbb`, `rrggbb`, `#rgb`, `0xrrggbb` (surrounding blanks allowed).
fn parse_hex(s: &str) -> Option<Rgb> {
    let t = s.trim();
    let t = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")).unwrap_or(t);
    let h = t.strip_prefix('#').unwrap_or(t);
    if !(h.len() == 6 || (h.len() == 3 && t.starts_with('#'))) || !h.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    Rgb::from_hex(h)
}

/// Like [`parse_hex`] but only values that cannot be a header word or a plain number
/// (`#…` or six hex digits containing a letter).
fn parse_hex_strict(s: &str) -> Option<Rgb> {
    let t = s.trim();
    if t.starts_with('#')
        || t.chars().any(|c| c.is_ascii_hexdigit() && c.is_ascii_alphabetic()) && t.len() == 6
    {
        parse_hex(t)
    } else {
        None
    }
}

/// An integer 0..=255 (a trailing `.0` is accepted).
fn parse_byte(s: &str) -> Option<u8> {
    let t = s.trim();
    let t = t.strip_suffix(".0").unwrap_or(t);
    t.parse::<u16>().ok().filter(|&v| v <= 255).map(|v| v as u8)
}

/// `r,g,b`, `r;g;b`, `r g b`, `rgb(r, g, b)`.
fn parse_rgb_cell(s: &str) -> Option<Rgb> {
    let t = s.trim().to_ascii_lowercase();
    let t = t.strip_prefix("rgb").map(|r| r.trim_start_matches('(').trim_end_matches(')')).unwrap_or(&t);
    let parts: Vec<&str> = t.split([',', ';', ' ', '/']).filter(|p| !p.is_empty()).collect();
    if parts.len() != 3 {
        return None;
    }
    Some(Rgb::new(parse_byte(parts[0])?, parse_byte(parts[1])?, parse_byte(parts[2])?))
}

// ---------------------------------------------------------------------------------------------
// Matching across charts
// ---------------------------------------------------------------------------------------------

/// One row of a chart-to-chart conversion table.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConversionRow {
    /// Index of the thread in the source chart.
    pub from_index: usize,
    pub from: Thread,
    /// Index of the nearest thread in the target chart (`None` when it is empty).
    pub to_index: Option<usize>,
    pub to: Option<Thread>,
    /// CIEDE2000 difference between the two colours (`None` when there is no match).
    pub delta_e: Option<f64>,
}

/// The nearest thread of `chart` to `color` and its CIEDE2000 distance; ties resolve to the
/// lowest index. `None` for an empty chart.
pub fn nearest_thread_with_distance(color: Rgb, chart: &[Thread]) -> Option<(usize, f64)> {
    let lab = rgb_to_lab(color);
    let mut best: Option<(usize, f64)> = None;
    for (i, t) in chart.iter().enumerate() {
        let d = if t.color == color { 0.0 } else { crate::ciede2000_lab(lab, rgb_to_lab(t.color)) };
        if best.is_none_or(|(_, bd)| d < bd) {
            best = Some((i, d));
        }
    }
    best
}

/// Conversion table from chart `from` to chart `to`: every thread of `from`, in order, with the
/// nearest thread of `to` by CIEDE2000 (ΔE00 < 1 is indistinguishable, < 3 a close match,
/// > 6 a visibly different colour).
pub fn conversion_table(from: &ThreadChart, to: &ThreadChart) -> Vec<ConversionRow> {
    let labs: Vec<_> = to.threads.iter().map(|t| rgb_to_lab(t.color)).collect();
    from.threads
        .iter()
        .enumerate()
        .map(|(i, t)| {
            let lab = rgb_to_lab(t.color);
            let mut best: Option<(usize, f64)> = None;
            for (j, (u, ul)) in to.threads.iter().zip(&labs).enumerate() {
                let d = if u.color == t.color { 0.0 } else { crate::ciede2000_lab(lab, *ul) };
                if best.is_none_or(|(_, bd)| d < bd) {
                    best = Some((j, d));
                }
            }
            ConversionRow {
                from_index: i,
                from: t.clone(),
                to_index: best.map(|b| b.0),
                to: best.map(|b| to.threads[b.0].clone()),
                delta_e: best.map(|b| (b.1 * 100.0).round() / 100.0),
            }
        })
        .collect()
}
