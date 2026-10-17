//! Shaping with the built-in stroke fonts: characters → clusters → glyph centre lines in
//! millimetres, with the stitch type chosen from `glyph_stitch`, height and weight.

use std::borrow::Cow;

use kasnak_core::{GlyphStitch, Path, RunParams, SatinParams, StitchKind, TextSpec};

use crate::builtin::{self, Glyph, StrokeFont, StrokeScale};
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
        GlyphStitch::Auto | GlyphStitch::Satin | GlyphStitch::Fill => satin,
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

    fn stitch(&self) -> StitchKind {
        match *self {
            StrokeMode::Satin { width } => StitchKind::Satin(SatinParams { width, ..SatinParams::default() }),
            StrokeMode::Run { repeats, length } => StitchKind::Run(RunParams { length, repeats }),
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
}

fn clusters(line: &str) -> Vec<Cluster> {
    let mut out: Vec<Cluster> = Vec::new();
    for c in line.chars() {
        if is_ignorable(c) {
            continue;
        }
        if builtin::is_combining(c) {
            match out.last_mut() {
                Some(cl) if !is_space_like(cl.base) => {
                    cl.marks.push(c);
                    cl.text.push(c);
                }
                // A mark without a base letter: show it over a space-width box.
                _ => out.push(Cluster { base: ' ', marks: vec![c], text: c.to_string() }),
            }
            continue;
        }
        out.push(Cluster { base: c, marks: Vec::new(), text: c.to_string() });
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

/// Join running-stitch paths whose ends touch, so a glyph sews as few runs as possible.
fn merge_touching(paths: Vec<Path>) -> Vec<Path> {
    let mut out: Vec<Path> = Vec::new();
    for p in paths {
        if let Some(a) = out.last_mut().and_then(|prev| prev.subpaths.last_mut())
            && let Some(b) = p.subpaths.first()
            && let (Some(end), Some(start)) = (a.nodes.last().copied(), b.nodes.first())
            && end.p.dist(start.p) < 1e-6
            && !a.closed
            && !b.closed
        {
            if let Some(last) = a.nodes.last_mut() {
                last.h_out = start.h_out;
            }
            a.nodes.extend(b.nodes.iter().skip(1).copied());
            continue;
        }
        out.push(p);
    }
    out
}

/// Shape all lines of `text` with a built-in stroke font.
pub(crate) fn shape_lines(font: &StrokeFont, text: &str, spec: &TextSpec) -> Vec<ShapedLine> {
    let mode = stroke_mode(spec);
    let min_len = if matches!(mode, StrokeMode::Run { .. }) { MIN_RUN_STROKE_MM } else { 0.0 };
    let sc = StrokeScale::new(font, spec.height_mm, mode.width(), min_len);
    let stitch = mode.stitch();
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
                    } else {
                        let glyph = cluster_glyph(font, cl);
                        let mut paths = builtin::glyph_paths(&glyph, &sc);
                        if matches!(mode, StrokeMode::Run { .. }) {
                            paths = merge_touching(paths);
                        }
                        paths.into_iter().map(|path| Part { path, stitch: stitch.clone() }).collect()
                    };
                    ShapedGlyph { label: cl.text.clone(), advance, cluster_end: true, parts }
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
        let lines = shape_lines(font, "Z", &spec);
        assert_eq!(lines[0][0].parts.len(), 1, "Z is one continuous run");
        let spec = TextSpec { glyph_stitch: GlyphStitch::Satin, ..spec };
        let lines = shape_lines(font, "Z", &spec);
        assert_eq!(lines[0][0].parts.len(), 3, "Z is three satin columns");
    }
}
