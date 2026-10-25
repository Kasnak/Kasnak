//! Outline fonts (TrueType / OpenType): shaping with `rustybuzz` and conversion of glyph
//! outlines into closed embroidery paths.
//!
//! This module only needs the font bytes, so it compiles on every target; on the web it is
//! currently unused (no system fonts, embedded fonts not supported yet).

use kasnak_core::{
    Error, FillParams, GlyphStitch, Path, PathNode, Point, Result, RunParams, SatinParams, StitchKind,
    SubPath, TextSpec,
};
use rustybuzz::ttf_parser::{GlyphId, OutlineBuilder};

use crate::layout::{Part, ShapedGlyph, ShapedLine};
use crate::stroke::run_length;

/// Below this cap height (mm) `GlyphStitch::Auto` sews outline glyphs as a running stitch.
pub const TINY_OUTLINE_TEXT_MM: f64 = 4.0;
/// `GlyphStitch::Auto` uses satin for glyphs whose estimated stroke width is at most this
/// (mm) and tatami fill above it.
pub const AUTO_SATIN_MAX_WIDTH_MM: f64 = 6.0;
/// Default fill angle of glyph fills relative to the glyph (degrees).
pub const GLYPH_FILL_ANGLE_DEG: f64 = 45.0;
/// Slant of synthetic italics (tan 12°).
const SYNTHETIC_ITALIC_SHEAR: f64 = 0.212_556_56;

/// Collects a glyph outline as closed subpaths, mapping font units to glyph-local mm.
struct Collector {
    map: Box<dyn Fn(f32, f32) -> Point>,
    subpaths: Vec<SubPath>,
    cur: Vec<PathNode>,
}

impl Collector {
    fn flush(&mut self) {
        let mut nodes = std::mem::take(&mut self.cur);
        // Drop an explicit closing point that duplicates the start (keep its handle).
        if nodes.len() > 1 {
            let (first, last) = (nodes[0], nodes[nodes.len() - 1]);
            if first.p.dist(last.p) < 1e-9 {
                nodes[0].h_in = last.h_in;
                nodes.pop();
            }
        }
        if nodes.len() >= 2 {
            self.subpaths.push(SubPath { nodes, closed: true });
        }
    }
}

impl OutlineBuilder for Collector {
    fn move_to(&mut self, x: f32, y: f32) {
        self.flush();
        self.cur.push(PathNode::corner((self.map)(x, y)));
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.cur.push(PathNode::corner((self.map)(x, y)));
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let Some(prev) = self.cur.last().map(|n| n.p) else { return };
        let q = (self.map)(x1, y1);
        let p = (self.map)(x, y);
        let c1 = prev + (q - prev) * (2.0 / 3.0);
        let c2 = p + (q - p) * (2.0 / 3.0);
        self.curve(c1, c2, p);
    }

    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let (c1, c2, p) = ((self.map)(x1, y1), (self.map)(x2, y2), (self.map)(x, y));
        self.curve(c1, c2, p);
    }

    fn close(&mut self) {
        self.flush();
    }
}

impl Collector {
    fn curve(&mut self, c1: Point, c2: Point, p: Point) {
        if let Some(last) = self.cur.last_mut() {
            last.h_out = Some(c1);
        }
        let mut n = PathNode::corner(p);
        n.h_in = Some(c2);
        self.cur.push(n);
    }
}

/// Outline of the glyph of `c` scaled so the face's cap height is `cap_mm` (glyph-local mm,
/// Y down), or `None` if the face has no (non-empty) glyph for it.
pub(crate) fn char_outline(face: &rustybuzz::Face, c: char, cap_mm: f64) -> Option<Path> {
    let gid = face.glyph_index(c)?;
    let scale = cap_mm / cap_height(face);
    let map = move |x: f32, y: f32| Point::new(f64::from(x) * scale, -f64::from(y) * scale);
    let mut collector = Collector { map: Box::new(map), subpaths: Vec::new(), cur: Vec::new() };
    face.outline_glyph(gid, &mut collector);
    collector.flush();
    let path = Path { subpaths: collector.subpaths };
    (!path.is_empty()).then_some(path)
}

/// Cap height of a face in font units (OS/2 value, else the height of 'H', else 70 % em).
pub(crate) fn cap_height(face: &rustybuzz::Face) -> f64 {
    if let Some(h) = face.capital_height().filter(|&h| h > 0) {
        return f64::from(h);
    }
    if let Some(bb) = face.glyph_index('H').and_then(|g| face.glyph_bounding_box(g))
        && bb.y_max > 0
    {
        return f64::from(bb.y_max);
    }
    f64::from(face.units_per_em()) * 0.7
}

/// Estimated stroke width of a closed outline: `2 * area / perimeter` (mm).
pub(crate) fn estimate_stroke_width(path: &Path) -> f64 {
    let polys = path.flatten(0.05);
    let area: f64 = polys.iter().map(|p| p.signed_area()).sum::<f64>().abs();
    let perimeter: f64 = polys.iter().map(|p| p.length()).sum();
    if perimeter > 1e-9 { 2.0 * area / perimeter } else { 0.0 }
}

/// True if every part of a glyph outline is a plain satin column: a stroke without branches
/// (skeleton with two ends and no junction: l, I, C, S, L, V, N…) or a plain ring (one hole,
/// skeleton a single cycle: o, O, 0, D). Parts with no skeleton (small dots) are accepted.
/// Anything with junctions or several holes (A, E, K, T, a, e, k, B, 8…) is not: automatic
/// satin cannot follow branches, so `GlyphStitch::Auto` fills those glyphs instead.
pub(crate) fn is_simple_column(path: &Path) -> bool {
    let polys = kasnak_geom::polygons_from_path(path, 0.05);
    if polys.is_empty() {
        return false;
    }
    polys.iter().all(|poly| {
        if poly.holes.len() > 1 {
            return false;
        }
        let sk = kasnak_geom::skeleton(std::slice::from_ref(poly), &kasnak_geom::SkeletonOptions::default());
        if sk.is_empty() {
            return true;
        }
        let junctions = sk.nodes.iter().filter(|n| n.degree >= 3).count();
        let ends = sk.nodes.iter().filter(|n| n.degree == 1).count();
        junctions == 0 && ends == if poly.holes.is_empty() { 2 } else { 0 }
    })
}

/// Stitch objects for one glyph outline.
pub(crate) fn outline_parts(path: Path, spec: &TextSpec) -> Vec<Part> {
    let h = spec.height_mm;
    let weight = spec.weight;
    let pull_comp = (0.2 + 0.3 * (weight - 1.0)).clamp(0.0, 1.0);
    let run = || {
        StitchKind::Run(RunParams {
            length: run_length(h),
            repeats: if weight > 1.2 { 3 } else { 1 },
            ..Default::default()
        })
    };
    let satin = || StitchKind::Satin(SatinParams { pull_comp, ..SatinParams::default() });
    let fill = || {
        StitchKind::Fill(FillParams { angle_deg: GLYPH_FILL_ANGLE_DEG, pull_comp, ..FillParams::default() })
    };
    let choice = match spec.glyph_stitch {
        GlyphStitch::Auto => {
            if h < TINY_OUTLINE_TEXT_MM {
                GlyphStitch::Run
            } else if estimate_stroke_width(&path) <= AUTO_SATIN_MAX_WIDTH_MM && is_simple_column(&path) {
                GlyphStitch::Satin
            } else {
                GlyphStitch::Fill
            }
        }
        other => other,
    };
    match choice {
        GlyphStitch::Run => vec![Part::new(path, run())],
        // Hollow letters (D-64): the contours, twice in the same holes (`hollow.rs`).
        GlyphStitch::Outline => {
            crate::hollow::from_parts(&[Part::new(path, fill())], spec, crate::hollow::OUTLINE_PASSES)
        }
        GlyphStitch::Satin | GlyphStitch::Auto => vec![Part::new(path, satin())],
        GlyphStitch::Fill => {
            let mut parts = vec![Part::new(path.clone(), fill())];
            if weight > 1.0 {
                parts.push(Part::new(
                    path,
                    StitchKind::Run(RunParams { length: 2.0, repeats: 1, ..Default::default() }),
                ));
            }
            parts
        }
    }
}

/// Shape `text` (lines separated by `\n`) with an outline font given as raw bytes.
pub(crate) fn shape_lines(
    data: &[u8],
    index: u32,
    synthetic_italic: bool,
    text: &str,
    spec: &TextSpec,
) -> Result<Vec<ShapedLine>> {
    let face = rustybuzz::Face::from_slice(data, index)
        .ok_or_else(|| Error::Parse("the font file could not be parsed".into()))?;
    let scale = spec.height_mm / cap_height(&face);
    let shear = if synthetic_italic { SYNTHETIC_ITALIC_SHEAR } else { 0.0 };
    let mut lines = Vec::new();
    for original in text.split('\n') {
        let line = original.replace('\t', "    ");
        // Byte offset in `line` -> character index in the original line (tabs expanded).
        let mut char_at: Vec<usize> = Vec::with_capacity(line.len() + 1);
        for (j, c) in original.chars().enumerate() {
            let n = if c == '\t' { 4 } else { c.len_utf8() };
            char_at.extend(std::iter::repeat_n(j, n));
        }
        char_at.push(original.chars().count());
        if line.is_empty() {
            lines.push(Vec::new());
            continue;
        }
        let mut buffer = rustybuzz::UnicodeBuffer::new();
        buffer.push_str(&line);
        buffer.guess_segment_properties();
        let shaped = rustybuzz::shape(&face, &[], buffer);
        let infos = shaped.glyph_infos();
        let positions = shaped.glyph_positions();

        let mut starts: Vec<usize> = infos.iter().map(|i| i.cluster as usize).collect();
        starts.sort_unstable();
        starts.dedup();
        let end_of = |cluster: usize| starts.iter().copied().find(|&s| s > cluster).unwrap_or(line.len());
        let label_of =
            |cluster: usize| -> String { line.get(cluster..end_of(cluster)).unwrap_or("").to_string() };
        let chars_of = |cluster: usize| -> std::ops::Range<usize> {
            let last = char_at[char_at.len() - 1];
            let at = |b: usize| char_at.get(b).copied().unwrap_or(last);
            at(cluster)..at(end_of(cluster)).max(at(cluster) + 1)
        };

        let mut out = Vec::with_capacity(infos.len());
        for (k, (info, pos)) in infos.iter().zip(positions).enumerate() {
            let (dx, dy) = (f64::from(pos.x_offset), f64::from(pos.y_offset));
            let map = move |x: f32, y: f32| {
                let (x, y) = (f64::from(x) + dx, f64::from(y) + dy);
                Point::new((x + shear * y) * scale, -y * scale)
            };
            let mut collector = Collector { map: Box::new(map), subpaths: Vec::new(), cur: Vec::new() };
            let gid = u16::try_from(info.glyph_id).map(GlyphId).ok();
            if let Some(gid) = gid {
                face.outline_glyph(gid, &mut collector);
            }
            collector.flush();
            let path = Path { subpaths: collector.subpaths };
            let parts = if path.is_empty() {
                Vec::new()
            } else {
                // Memoised per outline and settings (cache.rs): the stitch choice runs a skeleton.
                let key = crate::cache::Key::new("outline")
                    .path(&path)
                    .f(spec.height_mm)
                    .f(spec.weight)
                    .s(&format!("{:?}", spec.glyph_stitch));
                crate::cache::parts(&key, || outline_parts(path.clone(), spec))
            };
            let cluster_end = infos.get(k + 1).is_none_or(|n| n.cluster != info.cluster);
            out.push(ShapedGlyph {
                label: label_of(info.cluster as usize),
                advance: f64::from(pos.x_advance) * scale,
                cluster_end,
                parts,
                chars: chars_of(info.cluster as usize),
                outline: (!path.is_empty()).then_some(path),
            });
        }
        lines.push(out);
    }
    Ok(lines)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stroke_width_estimate_of_a_bar() {
        // 20 x 2 mm bar: 2A/P = 80 / 44 ~ 1.8 mm.
        let w = estimate_stroke_width(&Path::rect(0.0, 0.0, 20.0, 2.0));
        assert!((w - 80.0 / 44.0).abs() < 1e-9);
        // A ring with a hole: outer 10 x 10 clockwise, inner 8 x 8 counter-clockwise.
        let mut ring = Path::rect(0.0, 0.0, 10.0, 10.0);
        let hole = Path::polyline(
            &[Point::new(1.0, 1.0), Point::new(1.0, 9.0), Point::new(9.0, 9.0), Point::new(9.0, 1.0)],
            true,
        );
        ring.subpaths.extend(hole.subpaths);
        let w = estimate_stroke_width(&ring);
        assert!((w - 2.0 * 36.0 / 72.0).abs() < 1e-9, "{w}");
    }

    fn poly(pts: &[(f64, f64)]) -> Path {
        Path::polyline(&pts.iter().map(|&(x, y)| Point::new(x, y)).collect::<Vec<_>>(), true)
    }

    #[test]
    fn simple_columns_and_branches() {
        // Bar, bent bar (L) and ring are single columns.
        assert!(is_simple_column(&Path::rect(0.0, 0.0, 20.0, 2.0)));
        let l = poly(&[(0.0, 0.0), (2.0, 0.0), (2.0, 18.0), (12.0, 18.0), (12.0, 20.0), (0.0, 20.0)]);
        assert!(is_simple_column(&l));
        let mut ring = Path::rect(0.0, 0.0, 20.0, 20.0);
        ring.subpaths.extend(poly(&[(2.0, 2.0), (2.0, 18.0), (18.0, 18.0), (18.0, 2.0)]).subpaths);
        assert!(is_simple_column(&ring));
        // T and E have junctions; a ring with a stem has one too.
        let t = poly(&[
            (0.0, 0.0),
            (20.0, 0.0),
            (20.0, 2.0),
            (11.0, 2.0),
            (11.0, 20.0),
            (9.0, 20.0),
            (9.0, 2.0),
            (0.0, 2.0),
        ]);
        assert!(!is_simple_column(&t));
        let e = poly(&[
            (0.0, 0.0),
            (12.0, 0.0),
            (12.0, 2.0),
            (2.0, 2.0),
            (2.0, 9.0),
            (10.0, 9.0),
            (10.0, 11.0),
            (2.0, 11.0),
            (2.0, 18.0),
            (12.0, 18.0),
            (12.0, 20.0),
            (0.0, 20.0),
        ]);
        assert!(!is_simple_column(&e));
        let spec = TextSpec { height_mm: 20.0, ..TextSpec::default() };
        assert!(matches!(outline_parts(e.clone(), &spec)[0].stitch, StitchKind::Fill(_)));
        // An explicit choice is honoured.
        let satin = TextSpec { glyph_stitch: GlyphStitch::Satin, ..spec };
        assert!(matches!(outline_parts(e, &satin)[0].stitch, StitchKind::Satin(_)));
    }

    #[test]
    fn auto_choice_by_size() {
        let bar = Path::rect(0.0, 0.0, 20.0, 2.0);
        let spec = TextSpec { height_mm: 20.0, ..TextSpec::default() };
        assert!(matches!(outline_parts(bar.clone(), &spec)[0].stitch, StitchKind::Satin(_)));
        let wide = Path::rect(0.0, 0.0, 40.0, 30.0);
        assert!(matches!(outline_parts(wide.clone(), &spec)[0].stitch, StitchKind::Fill(_)));
        let heavy = TextSpec { weight: 1.5, ..spec.clone() };
        let parts = outline_parts(wide, &heavy);
        assert_eq!(parts.len(), 2);
        assert!(matches!(parts[1].stitch, StitchKind::Run(_)));
        let tiny = TextSpec { height_mm: 3.0, ..TextSpec::default() };
        assert!(matches!(outline_parts(bar.clone(), &tiny)[0].stitch, StitchKind::Run(_)));
        let forced = TextSpec { glyph_stitch: GlyphStitch::Fill, ..spec };
        assert!(matches!(outline_parts(bar, &forced)[0].stitch, StitchKind::Fill(_)));
    }

    #[test]
    fn garbage_font_is_an_error() {
        let spec = TextSpec::default();
        assert!(shape_lines(&[0u8; 64], 0, false, "A", &spec).is_err());
        assert!(shape_lines(&[], 0, false, "A", &spec).is_err());
    }
}
