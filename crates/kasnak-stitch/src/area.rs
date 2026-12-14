//! Shared frame of the wave-K2 area kinds (stipple, cross-stitch, open fill): resolve the
//! closed subpaths into polygons, generate the top stitches, add manual underlay layers
//! (`Underlay::Auto` means none for these light fills), honour entry / exit and sew open
//! subpaths as runs afterwards (like the other area kinds).

use crate::common::{Env, Link, Plan};
use crate::shape::{Geo, open_lines, polygons_of};
use kasnak_core::{Point, Result, Underlay};
use kasnak_geom::Polygon;

/// Generate an area kind. `top(polys, start)` sews the polygons starting near `start`; when
/// only an exit is pinned, the top stitches are generated from the exit and reversed so they
/// end there. `angle` (radians) orients manual tatami / zig-zag underlay layers.
pub(crate) fn generate(
    geo: &Geo,
    u: &Underlay,
    entry: Option<Point>,
    exit: Option<Point>,
    env: &Env,
    angle: f64,
    top: impl FnOnce(&[Polygon], Option<Point>) -> Result<Plan>,
) -> Result<Plan> {
    let lines = geo.as_lines();
    let polys = polygons_of(&lines)?;
    let open = open_lines(&lines);
    let mut plan = Plan::new();
    if !polys.is_empty() {
        let mut t = match (entry, exit) {
            (None, Some(x)) => top(&polys, Some(x))?.reversed(),
            _ => top(&polys, entry)?,
        };
        if t.is_empty() {
            // Nothing fitted (shape thinner than the pattern): run around the outline.
            t = crate::fill::outline_run(&polys, env.stitch_len(2.5, 2.5), entry, exit);
        }
        let layers = crate::underlay::resolve(u, Vec::new);
        let ul = if layers.is_empty() {
            Plan::new()
        } else {
            crate::underlay::area_layers(&polys, &layers, angle, entry, t.start(), env, None, None)
        };
        if ul.is_empty() {
            plan = t;
        } else {
            plan = ul;
            crate::fill::append_hidden(&mut plan, t, &polys, env.travel_len());
        }
    }
    if !open.is_empty() {
        let run = crate::run::run_lines(&open, env.stitch_len(2.5, 2.5), 1, plan.end().or(entry), None);
        plan.append(run, Link::Jump);
    }
    Ok(plan)
}
