//! Shaping with the built-in stroke fonts: characters → clusters → glyph centre lines in
//! millimetres, with the stitch type chosen from `glyph_stitch`, height and weight.

use std::borrow::Cow;

use kasnak_core::{
    GlyphStitch, Path, RunParams, SatinParams, StitchKind, TextSpec, Underlay, UnderlayKind, UnderlayLayer,
};

use crate::builtin::{self, Glyph, Parity, Piece, StrokeFont, StrokeScale};
use crate::layout::{Part, ShapedGlyph, ShapedLine};

/// Satin column width as a fraction of the cap height (at weight 1.0).
pub const SATIN_WIDTH_RATIO: f64 = 0.13;
/// Upper limit of the satin width as a fraction of the cap height, whatever the weight
/// (heavier strokes would close the counters of a monoline design).
pub const MAX_SATIN_WIDTH_RATIO: f64 = 0.18;
/// Narrowest satin column used for lettering (mm).
pub const MIN_SATIN_WIDTH_MM: f64 = 1.0;
/// Widest satin column used for lettering (mm).
pub const MAX_SATIN_WIDTH_MM: f64 = 7.0;
/// Below this cap height (mm) `GlyphStitch::Auto` sews built-in fonts with a running stitch.
pub const TINY_STROKE_TEXT_MM: f64 = 5.0;
/// Shortest stroke (mm) in running-stitch mode; dots are lengthened to this.
const MIN_RUN_STROKE_MM: f64 = 0.6;
/// Stitch length of hidden travel runs between strokes (mm).
const TRAVEL_STITCH_MM: f64 = 1.5;

/// How the strokes of a built-in font are sewn.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum StrokeMode {
    Satin { width: f64 },
    Run { repeats: u8, length: f64 },
}

/// Running stitch length for lettering: short enough to follow small curves.
pub(crate) fn run_length(height_mm: f64) -> f64 {
    (height_mm * 0.15).clamp(1.0, 2.5)
}

pub(crate) fn stroke_mode(spec: &TextSpec) -> StrokeMode {
    let h = spec.height_mm;
    let weight = spec.weight;
    let satin = StrokeMode::Satin {
        width: (SATIN_WIDTH_RATIO * h * weight)
            .min(MAX_SATIN_WIDTH_RATIO * h)
            .clamp(MIN_SATIN_WIDTH_MM, MAX_SATIN_WIDTH_MM),
    };
    match spec.glyph_stitch {
        GlyphStitch::Auto if h < TINY_STROKE_TEXT_MM => {
            StrokeMode::Run { repeats: if weight >= 0.9 { 3 } else { 1 }, length: run_length(h) }
        }
        // Hollow outlines (D-64) are drawn around the satin columns (`hollow.rs`).
        GlyphStitch::Auto | GlyphStitch::Satin | GlyphStitch::Fill | GlyphStitch::Outline => satin,
        GlyphStitch::Run => {
            StrokeMode::Run { repeats: if weight > 1.2 { 3 } else { 1 }, length: run_length(h) }
        }
    }
}

impl StrokeMode {
    fn width(&self) -> f64 {
        match *self {
            StrokeMode::Satin { width } => width,
            StrokeMode::Run { .. } => 0.0,
        }
    }
}

/// Characters that produce nothing at all (format controls, zero-width spaces).
fn is_ignorable(c: char) -> bool {
    (c.is_control() && c != '\t')
        || matches!(c, '\u{200B}'..='\u{200F}' | '\u{2028}'..='\u{202E}' | '\u{2060}'..='\u{2064}' | '\u{FEFF}')
}

/// Characters drawn as a plain space.
fn is_space_like(c: char) -> bool {
    c.is_whitespace() || c == '\u{00A0}'
}

struct Cluster {
    base: char,
    marks: Vec<char>,
    text: String,
    /// Character indices in the line (base and marks).
    chars: std::ops::Range<usize>,
}

fn clusters(line: &str) -> Vec<Cluster> {
    let mut out: Vec<Cluster> = Vec::new();
    for (j, c) in line.chars().enumerate() {
        if is_ignorable(c) {
            continue;
        }
        if builtin::is_combining(c) {
            match out.last_mut() {
                Some(cl) if !is_space_like(cl.base) => {
                    cl.marks.push(c);
                    cl.text.push(c);
                    cl.chars.end = j + 1;
                }
                // A mark without a base letter: show it over a space-width box.
                _ => out.push(Cluster { base: ' ', marks: vec![c], text: c.to_string(), chars: j..j + 1 }),
            }
            continue;
        }
        out.push(Cluster { base: c, marks: Vec::new(), text: c.to_string(), chars: j..j + 1 });
    }
    out
}

fn cluster_glyph<'f>(font: &'f StrokeFont, cl: &Cluster) -> Cow<'f, Glyph> {
    if cl.marks.is_empty() {
        if let Some(g) = font.glyph(cl.base) {
            return Cow::Borrowed(g);
        }
        if is_space_like(cl.base) {
            return Cow::Borrowed(font.glyph(' ').unwrap_or_else(|| font.notdef()));
        }
        return Cow::Borrowed(font.notdef());
    }
    Cow::Owned(font.cluster_glyph(cl.base, &cl.marks))
}

/// Join a running-stitch path to the previous one when it starts where that one ends, so a
/// glyph sews as few runs as possible. Returns false if they do not touch.
fn merge_into(prev: &mut Path, next: &Path) -> bool {
    if let Some(a) = prev.subpaths.last_mut()
        && let Some(b) = next.subpaths.first()
        && let (Some(end), Some(start)) = (a.nodes.last().copied(), b.nodes.first())
        && end.p.dist(start.p) < 1e-6
        && !a.closed
        && !b.closed
    {
        if let Some(last) = a.nodes.last_mut() {
            last.h_out = start.h_out;
        }
        a.nodes.extend(b.nodes.iter().skip(1).copied());
        return true;
    }
    false
}

fn layer(kind: UnderlayKind, inset: f64) -> UnderlayLayer {
    UnderlayLayer { kind, spacing: 2.0, stitch_length: 2.0, inset, angle_offset_deg: 90.0 }
}

/// Underlay of built-in satin columns and where their stitching ends.
///
/// `Underlay::Auto` is resolved here into lettering layers that start on the centre line and
/// end back at the column start (centre run below 1.5 mm, centre run + edge run up to 4 mm,
/// centre run + edge run + double zig-zag above), so the router knows where the needle is
/// after each stroke. Explicit
/// underlay is kept; its parity follows `kasnak-stitch`: every centre run / zig-zag /
/// tatami layer travels to the far end and back-and-forth layers return, then the top
/// stitches travel once more.
pub(crate) fn lettering_underlay(text: &Underlay, width: f64) -> (Option<Underlay>, Parity) {
    use UnderlayKind::*;
    match text {
        Underlay::Auto => {
            let layers = if width < 1.5 {
                vec![layer(CenterRun, 0.0)]
            } else if width <= 4.0 {
                vec![layer(CenterRun, 0.0), layer(EdgeRun, 0.35)]
            } else {
                vec![layer(CenterRun, 0.0), layer(EdgeRun, 0.4), layer(DoubleZigZag, 0.4)]
            };
            (Some(Underlay::Manual { layers }), Parity::Return)
        }
        Underlay::None => (None, Parity::Far),
        Underlay::Manual { layers } => {
            let passes = layers.iter().filter(|l| matches!(l.kind, CenterRun | ZigZag | Tatami)).count();
            (None, if (passes + 1) % 2 == 0 { Parity::Return } else { Parity::Far })
        }
    }
}

/// Objects of one glyph: strokes in routed order with hidden travel runs between them.
fn glyph_parts(glyph: &Glyph, sc: &StrokeScale, mode: StrokeMode, underlay: &Underlay) -> Vec<Part> {
    let (stroke_underlay, parity) = match mode {
        StrokeMode::Satin { width } => lettering_underlay(underlay, width),
        StrokeMode::Run { .. } => (None, Parity::Far),
    };
    let mut parts: Vec<Part> = Vec::new();
    for piece in builtin::glyph_sequence(glyph, sc, parity) {
        match piece {
            Piece::Travel { path } => parts.push(Part {
                path,
                stitch: StitchKind::Run(RunParams {
                    length: TRAVEL_STITCH_MM,
                    repeats: 1,
                    ..Default::default()
                }),
                underlay: Some(Underlay::None),
                travel: true,
                column: None,
                hollow: None,
            }),
            Piece::Stroke { path, closed_loop } => {
                let stitch = match mode {
                    StrokeMode::Satin { width } => StitchKind::Satin(SatinParams {
                        width,
                        centre_line: closed_loop,
                        ..SatinParams::default()
                    }),
                    StrokeMode::Run { repeats, length } => {
                        StitchKind::Run(RunParams { length, repeats, ..Default::default() })
                    }
                };
                if matches!(mode, StrokeMode::Run { .. })
                    && let Some(prev) = parts.last_mut()
                    && !prev.travel
                    && merge_into(&mut prev.path, &path)
                {
                    continue;
                }
                parts.push(Part {
                    path,
                    stitch,
                    underlay: stroke_underlay.clone(),
                    travel: false,
                    column: None,
                    hollow: None,
                });
            }
        }
    }
    parts
}

/// Shape all lines of `text` with a built-in stroke font. `underlay` is the text object's.
pub(crate) fn shape_lines(
    font: &StrokeFont,
    text: &str,
    spec: &TextSpec,
    underlay: &Underlay,
) -> Vec<ShapedLine> {
    let mode = stroke_mode(spec);
    let min_len = if matches!(mode, StrokeMode::Run { .. }) { MIN_RUN_STROKE_MM } else { 0.0 };
    let sc = StrokeScale::new(font, spec.height_mm, mode.width(), min_len);
    let tab = font.glyph(' ').map(|g| g.advance * 4.0).unwrap_or(1120.0);

    text.split('\n')
        .map(|line| {
            let cls = clusters(line);
            cls.iter()
                .enumerate()
                .map(|(k, cl)| {
                    let mut advance = if cl.base == '\t' && cl.marks.is_empty() {
                        sc.advance(tab)
                    } else {
                        sc.advance(cluster_glyph(font, cl).advance)
                    };
                    if let Some(next) = cls.get(k + 1) {
                        advance += font.kern(cl.base, next.base) * sc.scale;
                    }
                    let parts = if is_space_like(cl.base) && cl.marks.is_empty() {
                        Vec::new()
                    } else if spec.glyph_stitch == GlyphStitch::Outline {
                        // Outlining costs an area union: memoised per glyph and size (cache.rs).
                        let key = crate::cache::Key::new("stroke-outline")
                            .u(std::ptr::from_ref(font) as usize as u64)
                            .s(&cl.text)
                            .f(sc.scale)
                            .f(sc.width)
                            .f(sc.min_len)
                            .f(spec.height_mm)
                            .s(&format!("{underlay:?}"));
                        crate::cache::parts(&key, || {
                            let satin = glyph_parts(&cluster_glyph(font, cl), &sc, mode, underlay);
                            crate::hollow::from_parts(&satin, spec, crate::hollow::OUTLINE_PASSES)
                        })
                    } else {
                        glyph_parts(&cluster_glyph(font, cl), &sc, mode, underlay)
                    };
                    ShapedGlyph {
                        label: cl.text.clone(),
                        advance,
                        cluster_end: true,
                        parts,
                        chars: cl.chars.clone(),
                        outline: None,
                    }
                })
                .collect()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modes_follow_height_weight_and_choice() {
        let mut spec = TextSpec { height_mm: 10.0, ..TextSpec::default() };
        match stroke_mode(&spec) {
            StrokeMode::Satin { width } => assert!((width - 1.3).abs() < 1e-9),
            m => panic!("{m:?}"),
        }
        spec.height_mm = 4.0;
        assert!(matches!(stroke_mode(&spec), StrokeMode::Run { repeats: 3, .. }));
        spec.glyph_stitch = GlyphStitch::Satin;
        assert_eq!(stroke_mode(&spec), StrokeMode::Satin { width: MIN_SATIN_WIDTH_MM });
        spec.glyph_stitch = GlyphStitch::Run;
        assert!(matches!(stroke_mode(&spec), StrokeMode::Run { repeats: 1, .. }));
        spec.weight = 1.5;
        assert!(matches!(stroke_mode(&spec), StrokeMode::Run { repeats: 3, .. }));
        spec = TextSpec { height_mm: 100.0, weight: 2.0, ..TextSpec::default() };
        assert_eq!(stroke_mode(&spec), StrokeMode::Satin { width: MAX_SATIN_WIDTH_MM });
        spec.glyph_stitch = GlyphStitch::Fill;
        assert!(matches!(stroke_mode(&spec), StrokeMode::Satin { .. }));
    }

    #[test]
    fn clusters_attach_combining_marks() {
        let c = clusters("i\u{0307}a\u{0301} \u{0301}\u{200B}x");
        let texts: Vec<&str> = c.iter().map(|c| c.text.as_str()).collect();
        assert_eq!(texts, vec!["i\u{0307}", "a\u{0301}", " ", "\u{0301}", "x"]);
    }

    #[test]
    fn run_mode_merges_connected_strokes() {
        let font = builtin::font("kasnak-sans").unwrap();
        let spec = TextSpec { text: "Z".into(), glyph_stitch: GlyphStitch::Run, ..TextSpec::default() };
        let lines = shape_lines(font, "Z", &spec, &Underlay::Auto);
        assert_eq!(lines[0][0].parts.len(), 1, "Z is one continuous run");
        let spec = TextSpec { glyph_stitch: GlyphStitch::Satin, ..spec };
        let lines = shape_lines(font, "Z", &spec, &Underlay::Auto);
        let strokes = lines[0][0].parts.iter().filter(|p| !p.travel).count();
        assert_eq!(strokes, 3, "Z is three satin columns");
    }
}
