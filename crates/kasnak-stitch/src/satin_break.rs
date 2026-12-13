//! "Break into columns" (MA-16): the satin columns a satin path object is sewn as, as
//! two-rail column objects (`Shape::Column`), in the order and direction they are sewn.
//!
//! Follows [`satin::generate`] step by step: the automatic columns (and centre-line columns of
//! open subpaths) in the order [`satin::sequence_columns`] sews them, then, from defaults v5,
//! the columns of areas sewn like outline-font lettering. Each column keeps the satin settings;
//! columns whose ends joined other columns get push compensation 0 (it only applies at free
//! ends). Lettering travel runs are dropped (the planner joins the objects); what is not a
//! column (tatami fallbacks, fixed-angle areas, leftovers) stays in one satin path object, sewn
//! last.

use crate::common::{Env, ObjFx, Plan, gap_link, num};
use crate::satin::{
    Column, columns_of, lettering_plan, push_free_ends, satin_style, sequence_columns_traced, top_opts,
};
use crate::shape::{Geo, Line};
use crate::underlay;
use kasnak_core::{Path, Point, Result, SatinParams, Shape, StitchKind, Underlay, UnderlayLayer};
use kasnak_geom::polyline::length;
use kasnak_geom::{simplify, simplify_ring};

/// Rails of broken columns are simplified to this tolerance (mm).
const RAIL_TOL: f64 = 0.005;
/// Rungs keep the pairing of the rails where it departs from a linear arc-length mapping by
/// more than this (mm).
const MAP_TOL: f64 = 0.02;

/// One part of a broken satin object.
pub(crate) struct Part {
    pub shape: Shape,
    /// `None` = the object's satin settings.
    pub stitch: Option<StitchKind>,
    /// `None` = the object's underlay.
    pub underlay: Option<Underlay>,
    /// The column's ends joined other columns: no push compensation.
    pub no_push: bool,
}

/// The column shape of a sewn column: its rails (simplified) and a rung wherever the pairing of
/// the rails bends (the column rebuilds piecewise linearly by arc length between rungs), so
/// it rebuilds with the same stitch directions.
fn column_shape(c: &Column) -> Shape {
    let rail = |v: &[Point]| {
        let pts = if c.closed { simplify_ring(v, RAIL_TOL) } else { simplify(v, RAIL_TOL) };
        Path::polyline(&pts, c.closed)
    };
    let along = |v: &[Point]| -> Vec<f64> {
        std::iter::once(0.0)
            .chain(v.windows(2).scan(0.0, |s, w| {
                *s += w[0].dist(w[1]);
                Some(*s)
            }))
            .collect()
    };
    let (sa, sb) = (along(&c.a), along(&c.b));
    // The pairing as a line in (arc length on A, arc length on B); its corners are the rungs.
    let map: Vec<Point> = sa.iter().zip(&sb).map(|(x, y)| Point::new(*x, *y)).collect();
    let corners = simplify(&map, MAP_TOL);
    let n = c.len();
    let mut rungs = Vec::new();
    let mut k = 0;
    for (i, m) in map.iter().enumerate().take(n) {
        if corners.get(k) == Some(m) {
            k += 1;
            // The ends of open rails pair up by themselves; a closed column starts at pair 0.
            if i > 0 && (c.closed || i + 1 < n) {
                rungs.push([c.a[i], c.b[i]]);
            }
        }
    }
    Shape::Column { rail_a: rail(&c.a), rail_b: rail(&c.b), rungs }
}

/// The parts of a satin path object ([`Part`], sewing order) and the lines sewn as before in
/// the object's settings (empty when everything is columns).
pub(crate) fn break_columns(
    geo: &Geo,
    p: &SatinParams,
    u: &Underlay,
    entry: Option<Point>,
    exit: Option<Point>,
    env: &Env,
    ofx: &ObjFx,
) -> Result<(Vec<Part>, Vec<Line>)> {
    let mut o = top_opts(p, env);
    let style = satin_style(p, env, ofx.seed);
    if style.along {
        o.angle = None;
    }
    let lines: &[[Point; 2]] = if p.centre_line || style.along { &[] } else { &ofx.angle_lines };
    let fixed = o.angle.is_some() || !lines.is_empty();
    let width = num(p.width, 0.1, 50.0, 3.0);
    let v5 = env.version >= 5;
    let mut parts = columns_of(geo, width, o.spacing, p.centre_line, fixed, p.corner, v5)?;
    let mut rest: Vec<Line> = Vec::new();
    // Defaults v5: areas sewn like outline-font lettering, with their plans (for the order).
    let mut lettered: Vec<(Plan, Vec<crate::lettering::LetterPart>)> = Vec::new();
    if v5 {
        let mut lettering = |poly: &kasnak_geom::Polygon| match lettering_plan(poly, p, u, env, ofx) {
            Some(pl) if !pl.is_empty() => {
                let pull = num(p.pull_comp, -2.0, 5.0, 0.2);
                match crate::lettering::lettering_columns(poly, pull, u) {
                    Some(lp) => {
                        lettered.push((pl, lp));
                        true
                    }
                    None => false,
                }
            }
            _ => false,
        };
        for (poly, cols, free) in std::mem::take(&mut parts.multi) {
            if !lettering(&poly) {
                for c in cols.into_iter().filter(|c| c.len() > 0) {
                    parts.ends.push([free && !c.closed; 2]);
                    parts.cols.push(c);
                }
            }
        }
        parts.fills.retain(|poly| !lettering(poly));
    }
    let drawn = parts.cols.clone();
    push_free_ends(&mut parts, p, env);
    let layers_for = |c: &Column| -> Vec<UnderlayLayer> {
        underlay::resolve(u, || underlay::auto_column(c.median_width(), env.strength, env.v2()))
    };
    let mut trace = Vec::new();
    let mut plan =
        sequence_columns_traced(&parts.cols, &layers_for, &o, &style, entry, exit, env, &mut trace);
    let mut out: Vec<Part> = Vec::new();
    for (i, rev, rot, swapped) in trace {
        let mut c = if rev { drawn[i].reversed() } else { drawn[i].clone() };
        if let Some(k) = rot {
            c = c.rotated(k);
        }
        if swapped {
            c = c.swapped();
        }
        let free = parts.ends[i] == [true, true];
        out.push(Part { shape: column_shape(&c), stitch: None, underlay: None, no_push: !c.closed && !free });
    }
    // Lettered areas, nearest first (as the satin generator sews them).
    while !lettered.is_empty() {
        let at = plan.end().or(entry);
        let i = (0..lettered.len())
            .min_by(|&i, &j| {
                let d = |k: usize| at.zip(lettered[k].0.start()).map_or(0.0, |(a, b)| a.dist(b));
                d(i).total_cmp(&d(j))
            })
            .unwrap_or(0);
        let (next, lparts) = lettered.swap_remove(i);
        let link = next.start().map_or(crate::common::Link::Jump, |b| gap_link(plan.end(), b));
        plan.append(next, link);
        for lp in lparts.into_iter().filter(|lp| !lp.travel) {
            match (&lp.column, &lp.stitch) {
                (Some(_), _) => {
                    let lu = match (u, &lp.underlay) {
                        (Underlay::Auto, Some(lu)) => Some(lu.clone()),
                        _ => None,
                    };
                    out.push(Part { shape: lp.shape(), stitch: None, underlay: lu, no_push: false });
                }
                (None, StitchKind::Run(_)) => {
                    out.push(Part {
                        shape: lp.shape(),
                        stitch: Some(lp.stitch),
                        underlay: None,
                        no_push: false,
                    });
                }
                // Wide pieces sewn as tatami stay in the satin path.
                _ => rest.extend(geo_lines(&lp.path)),
            }
        }
    }
    for poly in parts.fills.iter().chain(&parts.fixed) {
        rest.extend(poly.rings().map(|r| Line { points: r.to_vec(), closed: true }));
    }
    rest.extend(parts.leftovers);
    Ok((out, rest))
}

/// A lettering part's path as lines (already in design coordinates).
fn geo_lines(path: &Path) -> Vec<Line> {
    path.flatten(crate::common::FLATTEN_TOL)
        .into_iter()
        .filter(|pl| length(&pl.points) > 0.0)
        .map(|pl| Line { points: pl.points, closed: pl.closed })
        .collect()
}

#[cfg(test)]
mod tests {
    use crate::{GenContext, break_into_columns, generate_with};
    use kasnak_core::defaults::{builtin_fabrics, builtin_machines};
    use kasnak_core::{CmdKind, Object, Path, Point, SatinParams, Shape, StitchKind};

    fn p(x: f64, y: f64) -> Point {
        Point::new(x, y)
    }

    fn satin(path: Path) -> Object {
        Object::new(Shape::Path { path }, StitchKind::Satin(SatinParams::default()), 2)
    }

    fn needles(o: &Object, v: u32) -> Vec<Point> {
        let (f, m) = (builtin_fabrics().remove(0), builtin_machines().remove(0));
        let s = generate_with(o, &GenContext { fabric: &f, machine: &m }, v).unwrap();
        s.stitches.iter().filter(|c| c.kind == CmdKind::Stitch).map(|c| c.pos()).collect()
    }

    /// Stitch counts before / after and the share of the original needle points with a needle
    /// point of the broken columns within 0.15 mm.
    fn compare(o: &Object, v: u32) -> (usize, usize, f64, usize) {
        let (f, m) = (builtin_fabrics().remove(0), builtin_machines().remove(0));
        let parts = break_into_columns(o, &GenContext { fabric: &f, machine: &m }, v).unwrap();
        for part in &parts {
            assert_eq!(part.thread, o.thread);
            assert_ne!(part.id, o.id);
            if let (StitchKind::Satin(a), StitchKind::Satin(b)) = (&part.stitch, &o.stitch) {
                assert_eq!(SatinParams { push_comp: b.push_comp, ..a.clone() }, *b, "settings kept");
            }
        }
        let before = needles(o, v);
        let after: Vec<Point> = parts.iter().flat_map(|q| needles(q, v)).collect();
        let grid = kasnak_geom::PointGrid::new(after.iter().map(|q| (*q, ())).collect());
        let close =
            before.iter().filter(|q| grid.nearest_k(**q, 1, |_| true).first().is_some_and(|n| n.0 < 0.15));
        (before.len(), after.len(), close.count() as f64 / before.len() as f64, parts.len())
    }

    fn shapes() -> Vec<(&'static str, Path)> {
        let mut donut = Path::ellipse(0.0, 0.0, 20.0, 20.0);
        donut.subpaths.extend(Path::ellipse(0.0, 0.0, 15.0, 15.0).subpaths);
        let tee = Path::polyline(
            &[p(0., 0.), p(40., 0.), p(40., 6.), p(23., 6.), p(23., 40.), p(17., 40.), p(17., 6.), p(0., 6.)],
            true,
        );
        let bar = Path::polyline(&[p(0., 0.), p(50., 10.), p(52., 16.), p(2., 6.)], true);
        // A blob with a notch: several scan columns.
        let notch = Path::polyline(
            &[p(0., 0.), p(8., 0.), p(8., 6.), p(12., 6.), p(12., 0.), p(20., 0.), p(20., 12.), p(0., 12.)],
            true,
        );
        vec![("bar", bar), ("donut", donut), ("notch", notch), ("tee", tee)]
    }

    #[test]
    fn columns_sew_like_the_satin() {
        for v in [1, kasnak_core::defaults::DEFAULTS_VERSION] {
            for (name, path) in shapes() {
                if name == "tee" && v < 5 {
                    continue; // a branched area is sewn as tatami before defaults v5
                }
                let (b, a, close, n) = compare(&satin(path), v);
                println!("v{v} {name}: {n} parts, {b} → {a} stitches, {:.1} % within 0.15 mm", close * 100.0);
                let ratio = a as f64 / b as f64;
                assert!((0.97..=1.03).contains(&ratio), "v{v} {name}: {b} → {a}");
                assert!(close > 0.9, "v{v} {name}: {close}");
            }
        }
    }

    #[test]
    fn only_satin_paths_break() {
        let (f, m) = (builtin_fabrics().remove(0), builtin_machines().remove(0));
        let ctx = GenContext { fabric: &f, machine: &m };
        let mut fill = satin(Path::rect(0.0, 0.0, 10.0, 10.0));
        fill.stitch = StitchKind::Fill(Default::default());
        assert!(break_into_columns(&fill, &ctx, 5).is_err());
        let mut fixed = satin(Path::rect(0.0, 0.0, 10.0, 10.0));
        fixed.stitch = StitchKind::Satin(SatinParams { angle_deg: Some(30.0), ..Default::default() });
        assert!(break_into_columns(&fixed, &ctx, 5).is_err(), "fixed-angle areas are not columns");
        let parts = break_into_columns(&satin(Path::rect(0.0, 0.0, 30.0, 4.0)), &ctx, 5).unwrap();
        assert!(parts.iter().all(|o| matches!(o.shape, Shape::Column { .. })));
    }
}
