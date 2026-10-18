//! Applique (PLAN.md §6.12): [cut line → `Stop` →] placement run → `Stop` → tack-down
//! zig-zag → `Stop` (if `stops` and there is a cover) → cover along the outline.
//!
//! - Cut line (AP-04, `cut_line`): running stitch (2.0 mm) on the outline of every ring, sewn
//!   on the appliqué fabric hooped alone, followed by a `Stop` (always: the fabric is cut out
//!   and the background hooped). The stages after it are exactly the legacy ones.
//! - Placement: running stitch (2.5 mm) on the outline of every ring.
//! - Tack-down: zig-zag of width `tack_down_width` just **inside** the outline (from the
//!   outline inwards), one stitch every 1.0 mm along the line.
//! - Cover (AP-03, `cover`):
//!   - `Satin` (default, legacy): satin of width `cover_width` centred on the outline (covers
//!     the tack-down and the raw fabric edge), spacing `cover_spacing × fabric factor`, fabric
//!     pull comp, short stitches on curves;
//!   - `Blanket`: blanket / E-stitch with its base line on the outline and teeth of
//!     `cover_width` pointing into the appliqué (2.5 mm apart, base stitches ≤ 2.5 mm), teeth
//!     at every corner along the bisector;
//!   - `TripleRun`: bean (triple) run of 2.5 mm on the outline;
//!   - `None`: raw edge, nothing after the tack-down (and no stop before it).
//! - Underlay: `Auto` adds none (the tack-down holds the fabric); `Manual` layers are sewn on
//!   the cover column just before the cover satin (satin cover only).

use crate::common::{Env, Link, Plan, gap_link, num};
use crate::run::{bean, blanket, run_points};
use crate::satin::{Column, SatinOpts, column_sequence, from_centre_line, satin_stitches};
use crate::shape::{Geo, open_lines, polygons_of};
use kasnak_core::{AppliqueCover, AppliqueParams, Point, Result, Underlay, UnderlayLayer};
use kasnak_geom::offset_ring;
use kasnak_geom::polygon::all_rings;
use kasnak_geom::polyline::ring_start_near;

/// Advance of the tack-down zig-zag per stitch (mm).
const TACK_SPACING: f64 = 1.0;
/// Placement run stitch length (mm).
const PLACEMENT_LEN: f64 = 2.5;
/// Cut line stitch length (mm): a little shorter than the placement run so the scissors can
/// follow curves closely.
const CUT_LEN: f64 = 2.0;
/// Blanket cover: distance between teeth and maximum base stitch (mm).
const BLANKET_SPACING: f64 = 2.5;
/// Triple-run cover stitch length (mm).
const TRIPLE_LEN: f64 = 2.5;

fn rotate_column(col: Column, cur: Option<Point>) -> Column {
    match cur {
        Some(p) => {
            let i = col.nearest_pair(p);
            col.rotated(i)
        }
        None => col,
    }
}

/// Applique generator entry point.
pub(crate) fn generate(
    geo: &Geo,
    p: &AppliqueParams,
    u: &Underlay,
    entry: Option<Point>,
    env: &Env,
) -> Result<Plan> {
    let lines = geo.as_lines();
    let polys = polygons_of(&lines)?;
    let open = open_lines(&lines);
    let mut plan = Plan::new();
    let rings: Vec<Vec<Point>> =
        all_rings(&polys).into_iter().filter(|r| r.len() >= 3).map(|r| r.to_vec()).collect();
    if !rings.is_empty() {
        let tw = num(p.tack_down_width, 0.0, 20.0, 1.5);
        let cw = num(p.cover_width, 0.3, 20.0, 3.0);
        // D-33: needle points on the same rail are `cover_spacing` apart.
        let cs = (num(p.cover_spacing, 0.1, 10.0, 0.4) * env.spacing_factor / 2.0).max(0.05);
        // Ring order: greedy nearest from the entry.
        let ring_refs: Vec<&[Point]> = rings.iter().map(|r| r.as_slice()).collect();
        let order = crate::common::order_rings(&ring_refs, entry);
        // 0. Cut line (AP-04): its own stage and stop; later stages start as without it.
        if p.cut_line {
            let mut c = entry;
            for &i in &order {
                let r = match c {
                    Some(q) => ring_start_near(&rings[i], q),
                    None => rings[i].clone(),
                };
                let pts = run_points(&r, true, env.stitch_len(CUT_LEN, CUT_LEN));
                let link = if plan.is_empty() { Link::Jump } else { gap_link(plan.end(), pts[0]) };
                c = pts.last().copied();
                plan.push(link, pts);
            }
            plan.push_stop();
        }
        let mut cur = entry;
        // 1. Placement lines.
        for &i in &order {
            let r = match cur {
                Some(c) => ring_start_near(&rings[i], c),
                None => rings[i].clone(),
            };
            let pts = run_points(&r, true, env.stitch_len(PLACEMENT_LEN, PLACEMENT_LEN));
            let link = if plan.is_empty() { Link::Jump } else { gap_link(plan.end(), pts[0]) };
            cur = pts.last().copied();
            plan.push(link, pts);
        }
        plan.push_stop();
        // 2. Tack-down.
        for &i in &order {
            let pts = if tw > 0.05 {
                let centre = offset_ring(&rings[i], tw / 2.0, 2.0);
                match from_centre_line(&centre, tw, true) {
                    Some(col) => {
                        satin_stitches(&rotate_column(col, cur), &SatinOpts::zigzag(TACK_SPACING, env))
                    }
                    None => Vec::new(),
                }
            } else {
                Vec::new()
            };
            let pts = if pts.is_empty() {
                let r = match cur {
                    Some(c) => ring_start_near(&rings[i], c),
                    None => rings[i].clone(),
                };
                run_points(&r, true, env.stitch_len(PLACEMENT_LEN, PLACEMENT_LEN))
            } else {
                pts
            };
            if pts.is_empty() {
                continue;
            }
            let link = gap_link(plan.end(), pts[0]);
            cur = pts.last().copied();
            plan.push(link, pts);
        }
        if p.stops && p.cover != AppliqueCover::None {
            plan.push_stop();
        }
        // 3. Cover.
        match p.cover {
            AppliqueCover::Satin => {
                let layers: Vec<UnderlayLayer> = match u {
                    Underlay::Manual { .. } => crate::underlay::resolve(u, Vec::new),
                    _ => Vec::new(),
                };
                let opts = SatinOpts {
                    spacing: cs,
                    pull_abs: env.pull_add,
                    short_stitches: true,
                    split_len: 7.0f64.min(env.max_stitch),
                    ..SatinOpts::zigzag(cs, env)
                };
                for &i in &order {
                    let Some(col) = from_centre_line(&rings[i], cw, true) else { continue };
                    let pts = column_sequence(&rotate_column(col, cur), &layers, &opts, None, env);
                    if pts.is_empty() {
                        continue;
                    }
                    let link = gap_link(plan.end(), pts[0]);
                    cur = pts.last().copied();
                    plan.push(link, pts);
                }
            }
            AppliqueCover::Blanket | AppliqueCover::TripleRun => {
                for &i in &order {
                    let r = match cur {
                        Some(c) => ring_start_near(&rings[i], c),
                        None => rings[i].clone(),
                    };
                    let pts = if p.cover == AppliqueCover::Blanket {
                        // Rings run with the fabric on their right (outer rings clockwise on
                        // screen, holes anticlockwise): teeth on the right point into it.
                        let len = env.stitch_len(BLANKET_SPACING, BLANKET_SPACING);
                        blanket(&r, true, cw, BLANKET_SPACING, len, -1.0, env.min_stitch)
                    } else {
                        bean(&run_points(&r, true, env.stitch_len(TRIPLE_LEN, TRIPLE_LEN)), 3)
                    };
                    if pts.is_empty() {
                        continue;
                    }
                    let link = gap_link(plan.end(), pts[0]);
                    cur = pts.last().copied();
                    plan.push(link, pts);
                }
            }
            AppliqueCover::None => {}
        }
    }
    if !open.is_empty() {
        let run = crate::run::run_lines(&open, env.stitch_len(2.5, 2.5), 1, plan.end().or(entry), None);
        plan.append(run, Link::Jump);
    }
    Ok(plan)
}
