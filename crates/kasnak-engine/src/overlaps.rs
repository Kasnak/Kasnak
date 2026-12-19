//! Overlap removal (EF-20, `Object::remove_overlaps`).
//!
//! An object with `remove_overlaps` loses its stitching where objects sewn **later** cover it.
//! The cut is made on the shape, before stitch generation, and never stored: the object's
//! shape stays as drawn and the cut is redone whenever the object or a later cover changes.
//!
//! 1. **Cover.** The areas of the later visible objects that hide what is under them: closed
//!    fills, contours and appliqués, satins (closed shapes, columns, and centre-line satins as a
//!    band of their width) and text glyphs that are satins or fills. Runs, manual and imported
//!    stitches and the light kinds (stipple, cross, open fill) do not cover. Only covers whose
//!    bounds touch the object's bounds count.
//! 2. **Cut.** The union of the covers is shrunk by [`OVERLAP_MM`] (so the object keeps
//!    stitching 0.4 mm under the cover's edge and no fabric shows after pull), parts of it
//!    narrower than `2 × OPENING_MM` are dropped (a morphological opening: cutting thin strokes
//!    out of a fill splits its rows and costs more stitches than it saves), and the rest is
//!    subtracted from the object's area. Leftover crumbs below [`MIN_PIECE_MM2`] are dropped
//!    (from defaults v6: scraps below [`MIN_SCRAP_MM2`], while a piece of the object the cover
//!    never reached is kept whatever its size).
//! 3. **Generate.** The result is mapped back into the object's own coordinates (the transform
//!    is kept, so stitch angles, angle lines, pinned entry / exit and seeds are unchanged) and
//!    generated as a closed path. The cut is kept only when it has **fewer stitches** than the
//!    whole object; otherwise the object is sewn whole. A fully covered object generates no
//!    stitches (it is skipped by the planner, not reported as failed); an object that nothing
//!    covers generates exactly as without the option.
//!
//! Only area kinds are cut: fill, contour, open fill, stipple and cross on closed paths or
//! columns, and satin on closed paths (auto columns). Runs, column satins, appliqués, text and
//! stitch-only objects keep all their stitches.
//!
//! **Hidden edge runs** (`Object::skip_hidden_edge_run`, set by auto-digitize). A fill leaves
//! the edge-run underlay out around the outline rings that lie mostly under later covers
//! ([`hidden_by`]: every cover counts, narrow ones too). That edge is hidden and the later
//! object brings its own foundation, so the run only piles thread on thread there; the tatami
//! underlay and the top stitching are unchanged (no cut unless `remove_overlaps` is set too).
//!
//! **Defaults v6** (`HIDDEN_STITCHING_VERSION`, owner rule: no spot over 6 thread layers). An
//! object that leaves `remove_overlaps` / `skip_hidden_edge_run` unset follows the design: off
//! before v6 (old designs sew byte for byte as before, D-45), on from v6 for every source
//! (drawn, imported, AI tools, auto-digitize), except shading ([`Object::shows_through`]:
//! gradient density, two-colour blends), which stays whole and from v6 covers nothing either.
//! An explicit `Some(false)` keeps an object whole (appliqué bases, shading under others).

use crate::generation::{Gen, GenEnv};
use crate::text_ops::Assets;
use kasnak_core::defaults::HIDDEN_STITCHING_VERSION;
use kasnak_core::fmath::KMath as _;
use kasnak_core::{
    Affine, Object, ObjectStitches, Path, PathNode, Point, Rect, Result, Shape, StitchKind, SubPath,
};
use kasnak_geom::{JoinStyle, Polygon};
use std::collections::HashMap;
use std::sync::Arc;

/// Stitching kept under the edge of a cover (mm).
pub const OVERLAP_MM: f64 = 0.4;
/// Pieces of the cut area smaller than this (mm²) are dropped: they would sew as a few
/// stitches with locks and trims around them.
pub const MIN_PIECE_MM2: f64 = 0.5;
/// From defaults v6: pieces the cut leaves smaller than this (mm²) are dropped (a speck sews as a
/// knot between two trims); pieces the cover never reached are kept whatever their size.
pub const MIN_SCRAP_MM2: f64 = 1.5;
/// Parts of the (shrunk) cover narrower than twice this (mm) do not cut.
pub const OPENING_MM: f64 = 0.75;
/// Flattening tolerance of the shapes (mm), as the stitch generators use.
const FLATTEN_MM: f64 = 0.02;

/// What a later object contributes to the cover: only the data that decides its area.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum CoverSource {
    /// A closed path or a column, filled.
    Area { shape: Box<Shape>, transform: Affine },
    /// A satin centre line: a band `width` wide (shape units) around the path.
    Band { path: Path, transform: Affine, width: f64 },
    /// A text object (its glyphs are expanded when the cut is made).
    Text(Box<Object>),
}

/// The later covers of one [`keyed`] object, in sewing order. Part of the
/// object's cache key: the object is regenerated when this changes.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct CoverKey {
    sources: Vec<Arc<CoverSource>>,
    /// The design's `defaults_version` (what covers and which scraps go).
    version: u32,
}

/// Does `o` depend on the objects sewn after it (overlap removal or hidden edge runs) in a design
/// of defaults `version`?
pub(crate) fn keyed(o: &Object, version: u32) -> bool {
    (o.removes_overlaps(version) || skips_edge_run(o, version)) && cuttable(o)
}

/// Does the fill `o` leave out its edge run under later covers?
fn skips_edge_run(o: &Object, version: u32) -> bool {
    matches!(o.stitch, StitchKind::Fill(_)) && o.skips_hidden_edge_run(version)
}

/// Is `o` cut by later objects when it removes overlaps ([`Object::removes_overlaps`])?
pub(crate) fn cuttable(o: &Object) -> bool {
    let fill_like = matches!(
        o.stitch,
        StitchKind::Fill(_)
            | StitchKind::Contour(_)
            | StitchKind::OpenFill(_)
            | StitchKind::Stipple(_)
            | StitchKind::Cross(_)
            | StitchKind::Tartan(_)
            | StitchKind::Ripple(_)
    );
    if o.guide {
        // Guides never sew (OS-13).
        return false;
    }
    match (&o.shape, &o.stitch) {
        (Shape::Path { path }, StitchKind::Satin(p)) => path.is_closed() && !p.centre_line,
        (Shape::Path { path }, _) => path.is_closed() && fill_like,
        (Shape::Column { .. }, _) => fill_like,
        _ => false,
    }
}

/// What `o` contributes to the cover of objects sewn before it, if anything. Guides cover
/// nothing (OS-13); envelopes (D-54) cover with their warped shape. From defaults v6 shading
/// ([`Object::shows_through`]) covers nothing either: what lies under it shows through.
fn cover_source(o: &Object, version: u32) -> Option<CoverSource> {
    if !o.visible || o.guide || (version >= HIDDEN_STITCHING_VERSION && o.shows_through()) {
        return None;
    }
    if crate::envelope::warps(o) && !matches!(o.shape, Shape::Text(_)) {
        return crate::envelope::warped(o).ok().flatten().and_then(|w| cover_source(&w, version));
    }
    let solid = matches!(
        o.stitch,
        StitchKind::Fill(_) | StitchKind::Contour(_) | StitchKind::Applique(_) | StitchKind::Satin(_)
    );
    let area = || CoverSource::Area { shape: Box::new(o.shape.clone()), transform: o.transform };
    match (&o.shape, &o.stitch) {
        (Shape::Text(spec), _) => (spec.glyph_stitch != kasnak_core::GlyphStitch::Run).then(|| {
            // Only what shapes the glyphs; colour, locks, names and connectors do not.
            let mut t = o.clone();
            t.name.clear();
            t.thread = 0;
            t.locks = Default::default();
            t.entry = None;
            t.exit = None;
            t.locked = false;
            t.remove_overlaps = None;
            t.skip_hidden_edge_run = None;
            t.connector = kasnak_core::Connector::Auto;
            CoverSource::Text(Box::new(t))
        }),
        (Shape::Path { path }, StitchKind::Satin(p)) if !path.is_closed() || p.centre_line => {
            let width = if p.width.is_finite() { p.width.max(0.0) } else { 0.0 };
            (width > 0.0).then(|| CoverSource::Band { path: path.clone(), transform: o.transform, width })
        }
        (Shape::Path { path }, _) => (solid && path.is_closed()).then(area),
        (Shape::Column { .. }, _) => solid.then(area),
        _ => None,
    }
}

/// Largest stretch of an affine transform (an upper bound of its singular values).
fn max_scale(t: &Affine) -> f64 {
    let [a, b, c, d, _, _] = t.0;
    let s = (a * a + b * b + c * c + d * d).sqrt();
    if s.is_finite() { s } else { 0.0 }
}

/// Bounds of a path's nodes and handles after `t` (contains the curve).
fn path_bounds(path: &Path, t: &Affine, r: &mut Rect) {
    for sp in &path.subpaths {
        for n in &sp.nodes {
            for p in [Some(n.p), n.h_in, n.h_out].into_iter().flatten() {
                let q = t.apply(p);
                if q.is_finite() {
                    r.include(q);
                }
            }
        }
    }
}

/// Conservative bounds of a cover (`None` = unknown, e.g. text: always considered).
fn source_bounds(s: &CoverSource) -> Option<Rect> {
    let mut r = Rect::EMPTY;
    match s {
        CoverSource::Area { shape, transform } => match shape.as_ref() {
            Shape::Path { path } => path_bounds(path, transform, &mut r),
            Shape::Column { rail_a, rail_b, .. } => {
                path_bounds(rail_a, transform, &mut r);
                path_bounds(rail_b, transform, &mut r);
            }
            _ => {}
        },
        CoverSource::Band { path, transform, width } => {
            path_bounds(path, transform, &mut r);
            if !r.is_empty() {
                r = r.inflate(width * 0.5 * max_scale(transform));
            }
        }
        CoverSource::Text(_) => return None,
    }
    Some(r)
}

fn touches(a: &Rect, b: &Rect) -> bool {
    !a.is_empty()
        && !b.is_empty()
        && a.min.x <= b.max.x
        && b.min.x <= a.max.x
        && a.min.y <= b.max.y
        && b.min.y <= a.max.y
}

/// A design object's cover with its conservative bounds (`None` = unknown), computed lazily:
/// `None` = not computed yet, `Some(None)` = the object covers nothing.
type LazyCover = Option<Option<(Option<Rect>, Arc<CoverSource>)>>;

/// Cover keys for `objects` (all from `design`): `Some` for [`keyed`] objects that later objects
/// may cover, `None` otherwise. Designs without such objects pay one scan.
pub(crate) fn cover_keys(design: &kasnak_core::Design, objects: &[&Object]) -> Vec<Option<CoverKey>> {
    let mut keys: Vec<Option<CoverKey>> = vec![None; objects.len()];
    let version = design.settings.defaults_version;
    if !objects.iter().any(|o| keyed(o, version)) {
        return keys;
    }
    let index: HashMap<kasnak_core::ObjectId, usize> =
        design.objects.iter().enumerate().map(|(i, o)| (o.id, i)).collect();
    // Covers of the design objects, built once and shared between keys.
    let mut covers: Vec<LazyCover> = vec![None; design.objects.len()];
    for (k, o) in objects.iter().enumerate() {
        if !keyed(o, version) {
            continue;
        }
        let Some(&at) = index.get(&o.id) else { continue };
        let Ok(sewn) = crate::envelope::effective(o) else { continue };
        let own = match source_bounds(&CoverSource::Area {
            shape: Box::new(sewn.shape.clone()),
            transform: o.transform,
        }) {
            Some(b) if !b.is_empty() => b.inflate(OVERLAP_MM),
            _ => continue,
        };
        let mut sources = Vec::new();
        for (later, slot) in design.objects[at + 1..].iter().zip(&mut covers[at + 1..]) {
            let entry = slot.get_or_insert_with(|| {
                cover_source(later, version).map(|s| (source_bounds(&s), Arc::new(s)))
            });
            if let Some((bounds, s)) = entry
                && bounds.as_ref().is_none_or(|b| touches(b, &own))
            {
                sources.push(s.clone());
            }
        }
        if !sources.is_empty() {
            keys[k] = Some(CoverKey { sources, version });
        }
    }
    keys
}

/// Closed rings of a filled shape in design coordinates.
pub(crate) fn area_rings(shape: &Shape, t: &Affine) -> Vec<Vec<Point>> {
    let flat = |p: &Path| p.transform(t).flatten(FLATTEN_MM);
    match shape {
        Shape::Path { path } => flat(path).into_iter().filter(|l| l.closed).map(|l| l.points).collect(),
        Shape::Column { rail_a, rail_b, .. } => {
            let longest = |p: &Path| {
                flat(p)
                    .into_iter()
                    .max_by(|a, b| a.length().total_cmp(&b.length()))
                    .map(|l| (l.points, l.closed))
                    .unwrap_or_default()
            };
            let (a, ca) = longest(rail_a);
            let (b, cb) = longest(rail_b);
            if a.len() < 2 || b.len() < 2 {
                return Vec::new();
            }
            if ca && cb {
                return vec![a, b];
            }
            // Rails run the same way: rail A forward, rail B backward (as the generators do).
            let same = a[0].dist(b[0]) + a[a.len() - 1].dist(b[b.len() - 1]);
            let cross = a[0].dist(b[b.len() - 1]) + a[a.len() - 1].dist(b[0]);
            let mut ring = a;
            if same <= cross {
                ring.extend(b.iter().rev());
            } else {
                ring.extend(b.iter());
            }
            vec![ring]
        }
        _ => Vec::new(),
    }
}

/// Ring with a positive signed area (outer ring winding).
fn positive(mut ring: Vec<Point>) -> Vec<Point> {
    if kasnak_geom::polyline::signed_area(&ring) < 0.0 {
        ring.reverse();
    }
    ring
}

/// Polygons of a satin band: one quad per segment and an octagon at every inner vertex,
/// merged (an under-estimate at sharp outer corners, so nothing uncovered is cut).
fn band_polygons(path: &Path, t: &Affine, width: f64) -> Vec<Polygon> {
    let half = width * 0.5 * (t.determinant().abs().sqrt());
    if !(half.is_finite() && half > 0.0) {
        return Vec::new();
    }
    let mut rings: Vec<Vec<Point>> = Vec::new();
    for line in path.transform(t).flatten(FLATTEN_MM) {
        let mut pts = line.points.clone();
        if line.closed && pts.len() > 2 {
            pts.push(pts[0]);
        }
        for w in pts.windows(2) {
            let d = w[1] - w[0];
            let len = d.length();
            if !(len.is_finite() && len > 1e-9) {
                continue;
            }
            let n = d.perp() * (half / len);
            rings.push(positive(vec![w[0] + n, w[1] + n, w[1] - n, w[0] - n]));
        }
        let inner = if line.closed { 0..pts.len().saturating_sub(1) } else { 1..pts.len().saturating_sub(1) };
        for i in inner {
            let c = pts[i];
            rings.push(positive(
                (0..8)
                    .map(|k| {
                        let a = std::f64::consts::FRAC_PI_4 * k as f64;
                        c + Point::new(a.k_cos(), a.k_sin()) * half
                    })
                    .collect(),
            ));
        }
    }
    kasnak_geom::boolean::simplify_rings(&rings, kasnak_geom::FillRule::NonZero)
}

/// Polygons of one cover in design coordinates (text expanded with `assets`, envelope
/// applied).
fn source_polygons(
    s: &CoverSource,
    version: u32,
    assets: Option<&Assets>,
    out: &mut Vec<Polygon>,
) -> Result<()> {
    match s {
        CoverSource::Area { shape, transform } => {
            out.extend(kasnak_geom::polygons_from_rings(&area_rings(shape, transform)))
        }
        CoverSource::Band { path, transform, width } => out.extend(band_polygons(path, transform, *width)),
        CoverSource::Text(object) => {
            for glyph in crate::text_ops::expand(object, 1, assets)? {
                if let Some(g) = cover_source(&glyph, version).filter(|g| !matches!(g, CoverSource::Text(_)))
                {
                    source_polygons(&g, version, assets, out)?;
                }
            }
        }
    }
    Ok(())
}

/// The later covers whose bounds touch `own` (design coordinates, not merged).
fn cover_polygons(own: &[Polygon], key: &CoverKey, assets: Option<&Assets>) -> Result<Vec<Polygon>> {
    let own_bounds = kasnak_geom::polygon::bounds(own).inflate(OVERLAP_MM);
    let mut cover: Vec<Polygon> = Vec::new();
    for s in &key.sources {
        let mut polys = Vec::new();
        source_polygons(s, key.version, assets, &mut polys)?;
        cover.extend(polys.into_iter().filter(|p| touches(&p.bounds(), &own_bounds)));
    }
    Ok(cover)
}

/// The object's area minus the later covers (shrunk by [`OVERLAP_MM`]), in design
/// coordinates. `None` when nothing is removed. `object` is the sewn (warped) object.
pub(crate) fn cut_area(
    object: &Object,
    key: &CoverKey,
    assets: Option<&Assets>,
) -> Result<Option<Vec<Polygon>>> {
    let own = kasnak_geom::polygons_from_rings(&area_rings(&object.shape, &object.transform));
    if own.is_empty() {
        return Ok(None);
    }
    let cover = cover_polygons(&own, key, assets)?;
    if cover.is_empty() {
        return Ok(None);
    }
    let cover = kasnak_geom::simplify_polygons(&cover);
    // Shrink by the overlap, then open (shrink and grow by OPENING_MM) to drop thin parts.
    let core = kasnak_geom::offset(&cover, -(OVERLAP_MM + OPENING_MM), JoinStyle::Round);
    if core.is_empty() {
        return Ok(None);
    }
    let shrunk = kasnak_geom::offset_valid(&core, OPENING_MM, JoinStyle::Round);
    if shrunk.is_empty() {
        return Ok(None);
    }
    if key.version >= HIDDEN_STITCHING_VERSION {
        // Defaults v6: scraps the cut leaves under MIN_SCRAP_MM2 go; a piece of the object the cover
        // never reached stays whatever its size.
        let reached = |p: &Polygon| {
            kasnak_geom::polygon::area(&kasnak_geom::intersection(std::slice::from_ref(p), &shrunk)) > 1e-6
        };
        let (touched, mut left): (Vec<Polygon>, Vec<Polygon>) = own.into_iter().partition(reached);
        if touched.is_empty() {
            return Ok(None);
        }
        left.extend(
            kasnak_geom::difference(&touched, &shrunk).into_iter().filter(|p| p.area() >= MIN_SCRAP_MM2),
        );
        return Ok(Some(left));
    }
    let before = kasnak_geom::polygon::area(&own);
    let mut left = kasnak_geom::difference(&own, &shrunk);
    if kasnak_geom::polygon::area(&left) >= before - 1e-6 {
        return Ok(None);
    }
    left.retain(|p| p.area() >= MIN_PIECE_MM2);
    Ok(Some(left))
}

/// The later covers over the object (design coordinates, not merged, not shrunk; narrow ones
/// included). `None` when none touches it. `object` is the sewn object.
pub(crate) fn hidden_by(
    object: &Object,
    key: &CoverKey,
    assets: Option<&Assets>,
) -> Result<Option<Vec<Polygon>>> {
    let own = kasnak_geom::polygons_from_rings(&area_rings(&object.shape, &object.transform));
    if own.is_empty() {
        return Ok(None);
    }
    let cover = cover_polygons(&own, key, assets)?;
    Ok((!cover.is_empty()).then_some(cover))
}

/// Generate a [`keyed`] object: cut by its later covers (`remove_overlaps`) and / or without the
/// edge run they hide (`skip_hidden_edge_run`); see the module docs.
pub(crate) fn generate_cut(object: &Object, key: Option<&CoverKey>, env: &GenEnv) -> Result<Gen> {
    let Some(key) = key else { return crate::generation::generate(object, env) };
    // Hidden edge runs: the fill learns what the later covers hide.
    let hidden = if skips_edge_run(object, env.version) {
        hidden_by(&*crate::envelope::effective(object)?, key, env.assets)?
    } else {
        None
    };
    let env = &GenEnv { hidden: hidden.as_deref(), ..*env };
    let generate = |o: &Object| crate::generation::generate(o, env);
    let Some(inverse) = object.transform.inverse().filter(|t| t.0.iter().all(|v| v.is_finite())) else {
        return generate(object);
    };
    if !object.removes_overlaps(env.version) {
        return generate(object);
    }
    // The cut works on the sewn shape (envelope applied, D-54).
    let sewn = crate::envelope::effective(object)?;
    let object: &Object = &sewn;
    let Some(left) = cut_area(object, key, env.assets)? else { return generate(object) };
    if left.is_empty() {
        // Completely hidden: nothing to sew.
        return Ok(Gen { stitches: ObjectStitches::new(object.id, Vec::new()), runs: None });
    }
    let local = |ring: &[Point]| SubPath {
        nodes: ring.iter().map(|p| PathNode::corner(inverse.apply(*p))).collect(),
        closed: true,
    };
    let path = Path { subpaths: left.iter().flat_map(|p| p.rings().map(local)).collect() };
    let mut cut = object.clone();
    cut.shape = Shape::Path { path };
    let cut = generate(&cut)?;
    // Keep the cut only when it saves stitches (many small holes can split fill rows into more
    // pieces than the hidden area saves).
    let whole = generate(object)?;
    Ok(if cut.stitches.stitch_count() < whole.stitches.stitch_count() { cut } else { whole })
}
