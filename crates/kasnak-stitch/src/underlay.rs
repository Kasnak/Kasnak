//! Underlay (PLAN.md §6.6).
//!
//! `Underlay::Auto` picks layers from the object type, the column width and the fabric's
//! underlay strength; `Underlay::Manual` uses the given layers (at most 8); `None` none.
//!
//! | Object | Light | Standard | Strong |
//! |---|---|---|---|
//! | satin w < 1.5 | – | centre run | centre run |
//! | satin 1.5–4 | centre run | edge run (inset 0.35) | edge run + zig-zag |
//! | satin > 4 | edge run | edge run + zig-zag (2.0, inset 0.4) | edge run + double zig-zag |
//! | fill | tatami 3.5 | tatami +90°, 2.5, len 3.0, inset 0.5 | edge run + tatami 2.0 |
//! | contour | – | edge run (inset 0.5) | edge run + tatami 2.5 |
//!
//! Fills smaller than ~4 mm² or thinner than ~1.5 mm get no automatic underlay.
//!
//! Layer kinds on columns: centre run (pass), edge run (loop), zig-zag (pass), double
//! zig-zag (loop), tatami (= zig-zag). On areas: centre / edge run → run around the inset
//! outline, zig-zag / tatami → tatami fill at `top angle + angle_offset`, double zig-zag →
//! two tatami layers crossed at 90°.

use crate::common::{Env, Plan, num};
use crate::common::{FILL_EDGE_V2, FILL_ROW_LENGTH_V2, FILL_ROWS_V2, ZIGZAG_INSET_V2, ZIGZAG_SPACING_V2};
use crate::fill::{FillSpec, outline_run, outline_run_where, tatami};
use crate::run::run_points;
use crate::satin::{Column, SatinFx, SatinOpts, satin_stitches_fx};
use kasnak_core::{Point, Underlay, UnderlayKind, UnderlayLayer, UnderlayStrength};
use kasnak_geom::{JoinStyle, Polygon, PolygonIndex, offset_valid};

/// Maximum number of manual layers honoured.
const MAX_LAYERS: usize = 8;

/// Resolve the layers of an object.
pub(crate) fn resolve(u: &Underlay, auto: impl FnOnce() -> Vec<UnderlayLayer>) -> Vec<UnderlayLayer> {
    match u {
        Underlay::Auto => auto(),
        Underlay::None => Vec::new(),
        Underlay::Manual { layers } => layers.iter().take(MAX_LAYERS).cloned().collect(),
    }
}

/// True if a layer of this kind ends at the far end of an open column.
pub(crate) fn is_pass(kind: UnderlayKind) -> bool {
    matches!(kind, UnderlayKind::CenterRun | UnderlayKind::ZigZag | UnderlayKind::Tatami)
}

fn layer(kind: UnderlayKind, spacing: f64, stitch_length: f64, inset: f64) -> UnderlayLayer {
    UnderlayLayer { kind, spacing, stitch_length, inset, angle_offset_deg: 90.0, ..Default::default() }
}

/// Automatic layers for a satin column of the given (median) width. Defaults v2 (D-48):
/// zig-zags at 1.25 mm per stitch, inset 0.25 mm (reference: 1.21–1.24 mm, 0.45 mm from the
/// needle points).
pub(crate) fn auto_column(width: f64, strength: UnderlayStrength, v2: bool) -> Vec<UnderlayLayer> {
    use UnderlayKind::*;
    let center = layer(CenterRun, 2.0, 2.0, 0.0);
    let edge = layer(EdgeRun, 2.0, 2.0, 0.35);
    let edge4 = layer(EdgeRun, 2.0, 2.0, 0.4);
    let (zs, zi) = if v2 { (ZIGZAG_SPACING_V2, ZIGZAG_INSET_V2) } else { (2.0, 0.4) };
    let zig = layer(ZigZag, zs, 2.0, zi);
    let dzig = layer(DoubleZigZag, zs, 2.0, zi);
    match strength {
        UnderlayStrength::Light => {
            if width < 1.5 {
                vec![]
            } else if width <= 4.0 {
                vec![center]
            } else {
                vec![edge4]
            }
        }
        UnderlayStrength::Standard => {
            if width < 1.5 {
                vec![center]
            } else if width <= 4.0 {
                vec![edge]
            } else {
                vec![edge4, zig]
            }
        }
        UnderlayStrength::Strong => {
            if width < 1.5 {
                vec![center]
            } else if width <= 4.0 {
                vec![edge, zig]
            } else {
                vec![edge4, dzig]
            }
        }
    }
}

fn tatami_layer(spacing: f64) -> UnderlayLayer {
    UnderlayLayer {
        kind: UnderlayKind::Tatami,
        spacing,
        stitch_length: 3.0,
        inset: 0.5,
        angle_offset_deg: 90.0,
        ..Default::default()
    }
}

fn too_small(polys: &[Polygon]) -> bool {
    kasnak_geom::polygon::area(polys) < 4.0 || kasnak_geom::width_estimate(polys) < 1.5
}

/// Automatic layers for a tatami fill. Defaults v2 (D-48): an edge run (2.0 mm, 0.1 mm in)
/// then rows (0.5 mm in) of 5.5 mm stitches, 1.5 mm apart (light fabric 2.5, strong 1.2); light fills
/// (`light`) get the edge run only (none on light fabric).
pub(crate) fn auto_fill(
    strength: UnderlayStrength,
    polys: &[Polygon],
    v2: bool,
    light: bool,
) -> Vec<UnderlayLayer> {
    if too_small(polys) {
        return Vec::new();
    }
    if v2 {
        let (len, inset) = FILL_EDGE_V2;
        let edge = layer(UnderlayKind::EdgeRun, 2.0, len, inset);
        let rows_inset = 0.5;
        let i = match strength {
            UnderlayStrength::Light => 0,
            UnderlayStrength::Standard => 1,
            UnderlayStrength::Strong => 2,
        };
        if light {
            return if i == 0 { Vec::new() } else { vec![edge] };
        }
        let rows = UnderlayLayer {
            kind: UnderlayKind::Tatami,
            spacing: FILL_ROWS_V2[i],
            stitch_length: FILL_ROW_LENGTH_V2,
            inset: rows_inset,
            angle_offset_deg: 90.0,
            ..Default::default()
        };
        return vec![edge, rows];
    }
    match strength {
        UnderlayStrength::Light => vec![tatami_layer(3.5)],
        UnderlayStrength::Standard => vec![tatami_layer(2.5)],
        UnderlayStrength::Strong => vec![layer(UnderlayKind::EdgeRun, 2.0, 2.5, 0.5), tatami_layer(2.0)],
    }
}

/// Automatic layers for a contour fill.
pub(crate) fn auto_contour(strength: UnderlayStrength, polys: &[Polygon]) -> Vec<UnderlayLayer> {
    if too_small(polys) {
        return Vec::new();
    }
    let edge = layer(UnderlayKind::EdgeRun, 2.0, 2.5, 0.5);
    match strength {
        UnderlayStrength::Light => vec![],
        UnderlayStrength::Standard => vec![edge],
        UnderlayStrength::Strong => vec![edge, tatami_layer(2.5)],
    }
}

/// The layer for the column sewn in the other direction.
pub(crate) fn turned(l: &UnderlayLayer) -> UnderlayLayer {
    UnderlayLayer { clear_ends: [l.clear_ends[1], l.clear_ends[0]], ..l.clone() }
}

/// Clamp a layer's parameters into sane ranges.
pub(crate) fn sanitize(l: &UnderlayLayer, env: &Env) -> UnderlayLayer {
    UnderlayLayer {
        kind: l.kind,
        spacing: num(l.spacing, 0.3, 20.0, 2.0),
        stitch_length: env.stitch_len(l.stitch_length, 2.5),
        inset: num(l.inset, -2.0, 20.0, 0.4),
        angle_offset_deg: num(l.angle_offset_deg, -3600.0, 3600.0, 90.0),
        clear_ends: l.clear_ends.map(|v| num(v, 0.0, 100.0, 0.0)),
    }
}

/// One underlay layer on a column starting at pair 0. Returns the points and whether the
/// layer ends at the far end (open columns).
pub(crate) fn column_layer(
    col: &Column,
    layer: &UnderlayLayer,
    angle: Option<f64>,
    env: &Env,
) -> (Vec<Point>, bool) {
    let l = sanitize(layer, env);
    let len = l.stitch_length;
    let far = !col.closed;
    // Zig-zag layers follow a fixed top-stitch angle; runs follow the column as usual.
    let zig = |spacing: f64| SatinOpts { angle, ..SatinOpts::zigzag(spacing, env) };
    match l.kind {
        UnderlayKind::CenterRun => (run_points(&col.centre(), col.closed, len), far),
        UnderlayKind::EdgeRun => {
            let Some(c) = col.inset(l.inset).without_ends(l.clear_ends) else { return (Vec::new(), false) };
            if col.closed {
                let mut pts = run_points(&c.a, true, len);
                pts.extend(run_points(&c.b, true, len));
                (pts, false)
            } else {
                let mut pts = run_points(&c.a, false, len);
                let mut back = run_points(&c.b, false, len);
                back.reverse();
                pts.extend(back);
                (pts, false)
            }
        }
        UnderlayKind::ZigZag | UnderlayKind::Tatami => {
            let c = col.inset(l.inset);
            (satin_stitches_fx(&c, &zig(l.spacing), &SatinFx::plain(env)), far)
        }
        UnderlayKind::DoubleZigZag => {
            let Some(c) = col.inset(l.inset).without_ends(l.clear_ends) else { return (Vec::new(), false) };
            let mut pts = satin_stitches_fx(&c, &zig(l.spacing), &SatinFx::plain(env));
            let back = if col.closed { c.clone() } else { c.reversed() };
            pts.extend(satin_stitches_fx(
                &back,
                &SatinOpts { phase: 0.5, ..zig(l.spacing) },
                &SatinFx::plain(env),
            ));
            (pts, false)
        }
    }
}

/// Share of an outline ring under later covers above which the ring gets no edge run.
const HIDDEN_EDGE_SHARE: f64 = 0.5;

/// Does most of `ring` lie inside `covers` (sampled every 0.5 mm)?
fn mostly_hidden(ring: &[Point], covers: &[Polygon], index: &PolygonIndex) -> bool {
    let pts = kasnak_geom::densify(ring, true, 0.5);
    let hidden = pts.iter().filter(|&&p| index.contains(covers, p)).count();
    hidden as f64 > HIDDEN_EDGE_SHARE * pts.len() as f64
}

/// One layer. `hidden` (later covers): runs around the outline leave out rings that lie mostly
/// inside them. `cover`: see [`area_layers`].
#[allow(clippy::too_many_arguments)]
fn area_layer(
    polys: &[Polygon],
    l: &UnderlayLayer,
    top_angle: f64,
    entry: Option<Point>,
    exit: Option<Point>,
    env: &Env,
    hidden: Option<&[Polygon]>,
    cover: Option<f64>,
) -> Plan {
    // Input polygons are valid (resolved by the overlay): fast offset path.
    let shape =
        if l.inset.abs() > 1e-9 { offset_valid(polys, -l.inset, JoinStyle::Bevel) } else { polys.to_vec() };
    if shape.is_empty() {
        return Plan::new();
    }
    let spec = |angle_deg: f64| FillSpec {
        angle: top_angle + angle_deg.to_radians(),
        spacing: l.spacing,
        length: l.stitch_length,
        stagger: 2,
        pull_comp: 0.0,
        min_segment: 0.5,
        travel_inset: 0.4,
        min_stitch: env.min_stitch,
        travel_len: env.travel_len(),
        hidden: true,
        v5: env.version >= 5,
        cover,
        seams: false,
    };
    match l.kind {
        UnderlayKind::CenterRun | UnderlayKind::EdgeRun => match hidden {
            Some(v) => {
                let index = PolygonIndex::new(v);
                outline_run_where(&shape, l.stitch_length, entry, exit, &|r| !mostly_hidden(r, v, &index))
            }
            None => outline_run(&shape, l.stitch_length, entry, exit),
        },
        UnderlayKind::ZigZag | UnderlayKind::Tatami => tatami(&shape, &spec(l.angle_offset_deg), entry, exit),
        UnderlayKind::DoubleZigZag => {
            let second = tatami(&shape, &spec(l.angle_offset_deg + 90.0), None, exit);
            let mut first = tatami(&shape, &spec(l.angle_offset_deg), entry, second.start());
            crate::fill::append_under_rows(&mut first, second, &shape, env.travel_len(), cover);
            first
        }
    }
}

/// Underlay layers on an area. The first layer starts near `entry`, every layer ends near
/// the start of the next, and the last ends near `exit` (the top stitches' start). `hidden`: see
/// [`area_layer`] (`None` everywhere but fills with `Object::skip_hidden_edge_run`).
/// `cover`: direction (radians) of the straight top rows, when they have one; travel hidden
/// under them crosses them (`fill::cross_rows`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn area_layers(
    polys: &[Polygon],
    layers: &[UnderlayLayer],
    top_angle: f64,
    entry: Option<Point>,
    exit: Option<Point>,
    env: &Env,
    hidden: Option<&[Polygon]>,
    cover: Option<f64>,
) -> Plan {
    let mut plans: Vec<Plan> = Vec::new();
    let mut next_start = exit;
    for (i, layer) in layers.iter().enumerate().rev() {
        let l = sanitize(layer, env);
        let e = if i == 0 { entry } else { None };
        let p = area_layer(polys, &l, top_angle, e, next_start, env, hidden, cover);
        if !p.is_empty() {
            next_start = p.start();
            plans.push(p);
        }
    }
    plans.reverse();
    let mut out = Plan::new();
    for p in plans {
        if out.is_empty() {
            out = p;
        } else {
            crate::fill::append_under_rows(&mut out, p, polys, env.travel_len(), cover);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_rules() {
        use UnderlayKind::*;
        let kinds = |v: Vec<UnderlayLayer>| v.into_iter().map(|l| l.kind).collect::<Vec<_>>();
        assert_eq!(kinds(auto_column(1.0, UnderlayStrength::Standard, false)), vec![CenterRun]);
        assert_eq!(kinds(auto_column(3.0, UnderlayStrength::Standard, false)), vec![EdgeRun]);
        assert_eq!(kinds(auto_column(5.0, UnderlayStrength::Standard, false)), vec![EdgeRun, ZigZag]);
        assert_eq!(kinds(auto_column(5.0, UnderlayStrength::Strong, false)), vec![EdgeRun, DoubleZigZag]);
        assert!(auto_column(1.0, UnderlayStrength::Light, false).is_empty());
        // Defaults v2 (D-48): same layers, denser zig-zag closer to the rails.
        let v2 = auto_column(5.0, UnderlayStrength::Standard, true);
        assert_eq!(kinds(v2.clone()), vec![EdgeRun, ZigZag]);
        assert!((v2[1].spacing - 1.25).abs() < 1e-12 && (v2[1].inset - 0.25).abs() < 1e-12);
        assert!(is_pass(CenterRun) && !is_pass(EdgeRun) && !is_pass(DoubleZigZag));
    }
}
