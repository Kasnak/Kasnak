//! Satin columns for outline fonts (LT-24) and for shadow areas (LT-17).
//!
//! The decomposition itself (skeleton → columns joined at junctions and split at corners →
//! rails → route with hidden travel) lives in [`kasnak_stitch::lettering`], where the satin
//! generator uses it for branched satin areas too (wave Z, D-66). This module applies it to
//! glyph outlines and shadow areas, with the lettering's style, caching and fallbacks:
//! plain strokes and rings (no junction: l I C S o O D) keep the closed-path auto satin of
//! the stitch generator, and an area the columns would not cover well falls back to the old
//! choice (fill / auto satin).

use std::collections::HashMap;
use std::hash::{Hash, Hasher};

use kasnak_core::{GlyphStitch, Path, SubPath, TextSpec, Underlay};
use kasnak_geom::Polygon;
use kasnak_stitch::lettering::{LetterPart, Style, area_skeleton, decompose, fill, satin};

use crate::layout::{Part, ShapedLine};
use crate::outline::{AUTO_SATIN_MAX_WIDTH_MM, GLYPH_FILL_ANGLE_DEG, TINY_OUTLINE_TEXT_MM};
use crate::stroke::run_length;

/// Shadow pieces narrower than this (mm) are dropped.
const MIN_PIECE_WIDTH: f64 = 0.3;

/// Column decompositions computed during one expansion, by outline and settings.
#[derive(Default)]
pub(crate) struct Cache {
    map: HashMap<u64, Vec<Part>>,
}

fn hash_path(h: &mut impl Hasher, path: &Path) {
    for s in &path.subpaths {
        s.closed.hash(h);
        for n in &s.nodes {
            for p in [Some(n.p), n.h_in, n.h_out].into_iter().flatten() {
                p.x.to_bits().hash(h);
                p.y.to_bits().hash(h);
            }
        }
    }
}

fn style_for<'a>(spec: &TextSpec, underlay: &'a Underlay, explicit_satin: bool) -> Style<'a> {
    Style {
        explicit_satin,
        pull_comp: (0.2 + 0.3 * (spec.weight - 1.0)).clamp(0.0, 1.0),
        run_length: run_length(spec.height_mm),
        fill_angle: GLYPH_FILL_ANGLE_DEG,
        underlay,
        keep_simple: true,
    }
}

/// Replace the parts of outline-font glyphs by satin columns (LT-24): `GlyphStitch::Auto`
/// at [`TINY_OUTLINE_TEXT_MM`] and above, and explicit `Satin`. Fill and run choices, tiny
/// text and stroke fonts are left alone.
pub(crate) fn apply(lines: &mut [ShapedLine], spec: &TextSpec, underlay: &Underlay, cache: &mut Cache) {
    let explicit = match spec.glyph_stitch {
        GlyphStitch::Auto if spec.height_mm >= TINY_OUTLINE_TEXT_MM => false,
        GlyphStitch::Satin => true,
        _ => return,
    };
    let style = style_for(spec, underlay, explicit);
    for glyph in lines.iter_mut().flatten() {
        let Some(outline) = &glyph.outline else { continue };
        let mut h = std::collections::hash_map::DefaultHasher::new();
        hash_path(&mut h, outline);
        spec.height_mm.to_bits().hash(&mut h);
        spec.weight.to_bits().hash(&mut h);
        explicit.hash(&mut h);
        format!("{underlay:?}").hash(&mut h);
        let key = h.finish();
        if let Some(parts) = cache.map.get(&key) {
            glyph.parts = parts.clone();
            continue;
        }
        let polys = kasnak_geom::polygons_from_path(outline, 0.02);
        let old = std::mem::take(&mut glyph.parts);
        let parts = area_parts_with(&polys, &style).unwrap_or(old);
        cache.map.insert(key, parts.clone());
        glyph.parts = parts;
    }
}

/// Sew an arbitrary area (shadows): satin columns for narrow pieces, tatami for wide ones,
/// running stitch for hairlines; pieces narrower than 0.3 mm are dropped.
pub(crate) fn area_parts(
    region: &[Polygon],
    spec: &TextSpec,
    underlay: &Underlay,
    _cache: &mut Cache,
) -> Vec<Part> {
    let mut style = style_for(spec, underlay, false);
    style.keep_simple = false;
    if let Some(a) = spec.angle_deg {
        style.fill_angle = a;
    }
    let pieces: Vec<Polygon> = region
        .iter()
        .filter(|p| {
            p.area() > 0.05 && kasnak_geom::width_estimate(std::slice::from_ref(*p)) >= MIN_PIECE_WIDTH
        })
        .cloned()
        .collect();
    area_parts_with(&pieces, &style).unwrap_or_default()
}

/// Parts for a set of polygons (each sewn on its own, left to right). `None` if nothing
/// could be built for an area that needs columns (callers keep the old parts).
fn area_parts_with(polys: &[Polygon], style: &Style) -> Option<Vec<Part>> {
    let mut order: Vec<&Polygon> = polys.iter().filter(|p| p.area() > 1e-6).collect();
    order.sort_by(|a, b| a.bounds().min.x.total_cmp(&b.bounds().min.x));
    let mut parts = Vec::new();
    for poly in order {
        parts.extend(polygon_parts(poly, style));
    }
    if parts.is_empty() && !polys.is_empty() { None } else { Some(parts) }
}

fn polygon_path(poly: &Polygon) -> Path {
    let mut path = Path::default();
    for r in poly.rings() {
        path.subpaths.push(SubPath { nodes: Path::polyline(r, true).subpaths.remove(0).nodes, closed: true });
    }
    path
}

/// The old (pre-LT-24) choice for one area: auto satin for strokes up to the satin limit
/// (or explicit satin), fill otherwise.
fn fallback(poly: &Polygon, style: &Style) -> Vec<Part> {
    let path = polygon_path(poly);
    let w = kasnak_geom::width_estimate(std::slice::from_ref(poly));
    if style.explicit_satin || (style.keep_simple && w <= AUTO_SATIN_MAX_WIDTH_MM) {
        vec![Part::new(path, satin(style))]
    } else {
        vec![Part::new(path, fill(style))]
    }
}

/// Parts of one connected area.
fn polygon_parts(poly: &Polygon, style: &Style) -> Vec<Part> {
    let w_est = kasnak_geom::width_estimate(std::slice::from_ref(poly));
    if !(w_est.is_finite() && w_est > 0.0) {
        return Vec::new();
    }
    let (sk, simple) = area_skeleton(poly, w_est, style.keep_simple);
    if sk.is_empty() {
        // A dot: auto satin (glyphs) or a small fill (shadows).
        return if style.keep_simple {
            fallback(poly, style)
        } else {
            vec![Part::new(polygon_path(poly), fill(style))]
        };
    }
    // Plain strokes and rings keep the auto satin unless they turn a sharp corner (L, V).
    match decompose(poly, &sk, style, simple && style.keep_simple) {
        Some(parts) => parts.into_iter().map(Part::from).collect(),
        None if style.keep_simple => fallback(poly, style),
        None => vec![Part::new(polygon_path(poly), fill(style))],
    }
}

impl From<LetterPart> for Part {
    fn from(p: LetterPart) -> Part {
        Part {
            path: p.path,
            stitch: p.stitch,
            underlay: p.underlay,
            travel: p.travel,
            column: p.column,
            hollow: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kasnak_core::{Point, Shape};

    fn poly(pts: &[(f64, f64)]) -> Polygon {
        Polygon::from_ring(pts.iter().map(|&(x, y)| Point::new(x, y)).collect())
    }

    fn style(u: &Underlay) -> Style<'_> {
        Style {
            explicit_satin: false,
            pull_comp: 0.2,
            run_length: 2.0,
            fill_angle: 45.0,
            underlay: u,
            keep_simple: true,
        }
    }

    fn columns(parts: &[Part]) -> usize {
        parts.iter().filter(|p| p.column.is_some()).count()
    }

    #[test]
    fn t_becomes_two_columns() {
        // T: bar 20 x 2, stem 2 x 18.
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
        let u = Underlay::Auto;
        let parts = polygon_parts(&t, &style(&u));
        assert_eq!(columns(&parts), 2, "{parts:#?}");
        // Columns about 2 mm wide.
        for p in parts.iter().filter(|p| p.column.is_some()) {
            let c = p.column.as_ref().unwrap();
            let mut w: Vec<f64> = c.rungs.iter().map(|r| r[0].dist(r[1])).collect();
            w.sort_by(f64::total_cmp);
            assert!((w[w.len() / 2] - 2.0).abs() < 0.3, "{w:?}");
        }
        let _ = Shape::default();
    }

    #[test]
    fn x_becomes_two_crossing_columns() {
        let w = 1.0;
        let a: Vec<Point> = vec![Point::new(0.0, 0.0), Point::new(20.0, 20.0)];
        let b: Vec<Point> = vec![Point::new(20.0, 0.0), Point::new(0.0, 20.0)];
        let polys = kasnak_geom::stroke::stroke(&[a, b], false, 2.0 * w, kasnak_geom::JoinStyle::Bevel, 0.01);
        assert_eq!(polys.len(), 1);
        let u = Underlay::Auto;
        let parts = polygon_parts(&polys[0], &style(&u));
        assert_eq!(columns(&parts), 2, "{parts:#?}");
        // No jumps needed: hidden travel joins them.
        let travels = parts.iter().filter(|p| p.travel).count();
        assert!(travels <= 1);
    }
}
