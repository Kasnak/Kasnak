//! Tartan fill (FS-20): woven-looking stripes of several threads.
//!
//! The sett (stripes in order, optionally mirrored: A B C → A B C B A …) repeats across the
//! shape twice: as **warp** stripes, bands parallel to the row angle filled with rows along
//! them, and as **weft** stripes, the same bands turned 90° and filled with rows across. Each
//! layer is an open tatami (`TartanParams::spacing`, default twice as open as a solid fill), so
//! where two stripes cross both threads show, like a woven cloth.
//!
//! Every thread is **one colour block**: its warp stripes, then its weft stripes, threads in
//! the order they first appear in the sett. So where stripes cross, the later thread lies on
//! top; warp and weft overlap instead of alternating (alternating would need two colour blocks
//! per thread). Jumps between the stripes of one thread become travel under its own later
//! stitches (or on its own earlier ones) where such a route exists. The sett starts with the
//! middle of its first stripe on the centre of the shape's bounds. Underlay (automatic = the
//! fill underlay) is sewn under the whole shape at the start of the first block.

use crate::common::{Env, Link, Plan, gap_link, num};
use crate::fill::{FillSpec, append_hidden, hide_jumps, tatami};
use crate::shape::{Geo, open_lines, polygons_of};
use crate::underlay;
use kasnak_core::Rect;
use kasnak_core::fmath::KMath as _;
use kasnak_core::{FillParams, Point, Result, TartanParams, Underlay};
use kasnak_geom::Polygon;
use kasnak_geom::boolean::{intersection, union};
use kasnak_geom::polygon::bounds;

/// Stripe width limits (mm): narrower stripes would not get a row, wider ones are pointless.
const MIN_STRIPE: f64 = 0.5;
const MAX_STRIPE: f64 = 500.0;
/// Most stripe bands per direction (a 10 m shape with 0.5 mm stripes would need 20 000).
const MAX_BANDS: usize = 4000;
/// Longest jump between stripes of one thread replaced by travel (mm).
const MAX_TRAVEL_JUMP: f64 = 100.0;

/// The stripes of one repeat `(width, palette slot)`, mirrored when asked; `fallback` (the
/// object's thread) when the sett is empty.
pub(crate) fn repeat(p: &TartanParams, fallback: usize) -> Vec<(f64, usize)> {
    let mut s: Vec<(f64, usize)> =
        p.sett.iter().map(|st| (num(st.width, MIN_STRIPE, MAX_STRIPE, 3.0), st.thread)).collect();
    if s.is_empty() {
        s.push((10.0, fallback));
    }
    if p.mirror && s.len() > 2 {
        // A B C → A B C B (then A again): the end stripes are pivots, sewn once per half.
        let back: Vec<(f64, usize)> = s[1..s.len() - 1].iter().rev().copied().collect();
        s.extend(back);
    }
    s
}

/// Bands of `thread`'s stripes for rows at `angle`: rectangles parallel to the rows, the sett
/// laid out across them from `origin`, covering `b`.
fn bands(stripes: &[(f64, usize)], thread: usize, angle: f64, origin: Point, b: &Rect) -> Vec<Polygon> {
    let d = Point::new(angle.k_cos(), angle.k_sin());
    let n = d.perp();
    let corners = [b.min, Point::new(b.max.x, b.min.y), b.max, Point::new(b.min.x, b.max.y)];
    let (mut u0, mut u1, mut v0, mut v1) =
        (f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY);
    for c in corners {
        let q = c - origin;
        u0 = u0.min(q.dot(d));
        u1 = u1.max(q.dot(d));
        v0 = v0.min(q.dot(n));
        v1 = v1.max(q.dot(n));
    }
    let (u0, u1) = (u0 - 1.0, u1 + 1.0);
    let period: f64 = stripes.iter().map(|s| s.0).sum();
    // The first stripe is centred on the origin.
    let mut v = -stripes[0].0 / 2.0 + ((v0 + stripes[0].0 / 2.0) / period).floor() * period;
    let mut out = Vec::new();
    'outer: while v < v1 {
        for &(w, t) in stripes {
            if v >= v1 || out.len() >= MAX_BANDS {
                break 'outer;
            }
            if t == thread && v + w > v0 {
                let at = |u: f64, vv: f64| origin + d * u + n * vv;
                out.push(Polygon::from_ring(vec![at(u0, v), at(u1, v), at(u1, v + w), at(u0, v + w)]));
            }
            v += w;
        }
    }
    out
}

/// Tartan blocks `(palette slot, plan)`, one per thread in sett order (see the module docs).
/// `fallback` = the object's thread (used when the sett is empty). Open subpaths are sewn as
/// runs at the end of the last block.
pub(crate) fn generate(
    geo: &Geo,
    p: &TartanParams,
    fallback: usize,
    u: &Underlay,
    entry: Option<Point>,
    exit: Option<Point>,
    env: &Env,
) -> Result<Vec<(usize, Plan)>> {
    let lines = geo.as_lines();
    let polys = polygons_of(&lines)?;
    let stripes = repeat(p, fallback);
    let mut threads: Vec<usize> = Vec::new();
    for &(_, t) in &stripes {
        if !threads.contains(&t) {
            threads.push(t);
        }
    }
    let fp = FillParams {
        angle_deg: p.angle_deg,
        spacing: p.spacing,
        stitch_length: p.stitch_length,
        ..FillParams::default()
    };
    let warp = FillSpec::top(&fp, env);
    let weft = FillSpec { angle: warp.angle + std::f64::consts::FRAC_PI_2, ..warp };
    let mut blocks: Vec<(usize, Plan)> = Vec::with_capacity(threads.len());
    if !polys.is_empty() {
        let area = kasnak_geom::polygon::area(&polys);
        if 2.0 * area / (warp.spacing * warp.length) > crate::common::MAX_POINTS {
            return Err(kasnak_core::Error::Invalid("tartan would need too many stitches".into()));
        }
        let b = bounds(&polys);
        let origin = b.center();
        let mut at = entry;
        for (k, &t) in threads.iter().enumerate() {
            let last = k + 1 == threads.len();
            let layers: Vec<(Vec<Polygon>, &FillSpec)> = [&warp, &weft]
                .into_iter()
                .map(|spec| (intersection(&polys, &bands(&stripes, t, spec.angle, origin, &b)), spec))
                .collect();
            let mut plan = Plan::new();
            for (i, (region, spec)) in layers.iter().enumerate() {
                if region.is_empty() {
                    continue;
                }
                let end = if last && i == 1 { exit } else { None };
                let part = tatami(region, spec, plan.end().or(at), end);
                if let Some(s) = part.start() {
                    plan.append(part, gap_link(plan.end(), s));
                }
            }
            // Jumps between this thread's stripes: travel inside its stripes, under its own later
            // stitches, else on its earlier ones (same thread, same direction as those rows).
            let lattice = union(&layers[0].0, &layers[1].0);
            let hide = |pl: Plan| {
                hide_jumps(pl, &lattice, warp.travel_inset, warp.travel_len, warp.spacing, MAX_TRAVEL_JUMP)
            };
            let plan = hide(hide(plan).reversed()).reversed();
            at = plan.end().or(at);
            blocks.push((t, plan));
        }
        let layers = underlay::resolve(u, || underlay::auto_fill(env.strength, &polys, env.v2(), false));
        if let Some((_, first)) = blocks.first_mut()
            && !layers.is_empty()
        {
            let mut ul =
                underlay::area_layers(&polys, &layers, warp.angle, entry, first.start(), env, None, None);
            if !ul.is_empty() {
                append_hidden(&mut ul, std::mem::take(first), &polys, env.travel_len());
                *first = ul;
            }
        }
    }
    let open = open_lines(&lines);
    if !open.is_empty() {
        if blocks.is_empty() {
            blocks.push((threads[0], Plan::new()));
        }
        if let Some((_, plan)) = blocks.last_mut() {
            let run = crate::run::run_lines(&open, env.stitch_len(2.5, 2.5), 1, plan.end().or(entry), None);
            plan.append(run, Link::Jump);
        }
    }
    Ok(blocks)
}
