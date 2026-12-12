//! # kasnak-stitch
//!
//! Stitch generators (owned by the **stitch team**): running / bean, satin (rails and
//! auto from closed shapes), tatami fill with routing, contour / spiral fill, applique,
//! manual and imported stitches, plus underlay, pull compensation, short stitches and
//! long-stitch splitting. See `PLAN.md` §6 and `docs/engine/stitches.md`.
//!
//! ## Frozen public API (do not change signatures without the PM)
//! - [`GenContext`]
//! - [`generate`]
//!
//! Additive: [`generate_with`] (D-48), [`generate_full`] / [`GenExtras`] (D-60: design motifs;
//! hidden edge runs: the later covers over a fill),
//! [`generate_blocks`] / [`ThreadBlocks`] (colour blocks of tartan and multicolour satin),
//! the motif library ([`builtin_motifs`], [`motif_from_object`], [`motif_from_paths`],
//! [`motif_refs`]) and the free-standing lace check ([`lace_unsupported_areas`]).
//!
//! ## Pipeline (per object)
//! 1. Shape preparation: apply `object.transform`, flatten Beziers (0.02 mm),
//!    drop non-finite points, close nearly-closed subpaths, reject empty / huge shapes.
//! 2. Resolve parameters: object params → fabric (`spacing × spacing_factor`,
//!    `pull comp + pull_comp_add`) → machine limits.
//! 3. Generate an intermediate plan (needle point paths linked by stitches or jumps, and
//!    stops): underlay first (ending near the top stitches' start), then the top stitches.
//! 4. Convert to commands (`Trim` before jumps ≥ the machine's trim threshold) and
//!    post-process: split stitches > `max_stitch`, merge stitches < `min_stitch` (corners
//!    kept), drop leading / trailing jumps and trims.
//!
//! ## Shape × stitch type matrix
//! | | `Path` closed | `Path` open | `Column` | `Points` | `Stitches` |
//! |---|---|---|---|---|---|
//! | Run | around | along | around the column outline | along | along (per jump-separated chunk) |
//! | Satin | auto columns | centre line, `width` | rails + rungs | centre line | centre line |
//! | Fill / Contour / Applique / Tartan | area | run fallback | column outline as area | run fallback | run fallback |
//! | Motif run | around | along | around the column outline | along | along |
//! | Motif fill | area (motif rows) | motif run | motifs scaled to the column | motif run | motif run |
//! | Manual | vertices (loop) | vertices | rail vertices | points | positions |
//! | Imported | like Manual | like Manual | like Manual | like Manual | as-is |
//!
//! `Shape::Text` always returns `Error::Unsupported` (the engine expands text first).

mod applique;
mod area;
mod common;
mod contour;
mod cross;
mod fill;
mod fill_k5;
mod lace;
pub mod lettering;
mod motif;
mod motif_fill;
mod motif_run;
mod nearest;
mod open_fill;
mod post;
mod rng;
mod run;
mod satin;
mod shape;
mod stipple;
mod tartan;
mod underlay;

use common::{Env, Link, MAX_POINTS, Plan};
use kasnak_core::{
    CmdKind, Error, FabricProfile, MachineProfile, Motif, MotifKind, Object, ObjectStitches, Point, Result,
    StitchCmd, StitchKind,
};
pub use lace::{LaceIssue, LaceIssueKind, lace_unsupported_areas};
pub use motif::{BUILTIN_PREFIX, MotifInfo, builtin_motifs, motif_from_object, motif_from_paths, motif_refs};
use post::PostMode;
use shape::Geo;

/// Everything a generator needs besides the object itself.
#[derive(Debug, Clone, Copy)]
pub struct GenContext<'a> {
    pub fabric: &'a FabricProfile,
    pub machine: &'a MachineProfile,
}

/// Generate the stitches of one object (underlay + top stitches) in **design coordinates**
/// (the object's `transform` is applied).
///
/// Output rules (see `ObjectStitches`):
/// - only `Stitch`, `Jump`, `Trim` and (applique only) `Stop` commands;
/// - no lock stitches (the planner adds them);
/// - the first command is a `Stitch` at the entry point, the last a `Stitch` at the exit;
/// - honour `object.entry` / `object.exit` when set (where the stitch type allows);
/// - every stitch length within `[machine.min_stitch, machine.max_stitch]` where possible.
///
/// Errors: `Error::Unsupported` for `Shape::Text` (expanded by the engine first);
/// `Error::Invalid` for empty shapes, non-finite transforms, coordinates beyond 10⁶ mm,
/// shapes larger than 10 m, or objects that would need more than 3 million stitches.
///
/// Uses the generation defaults of version 1 (see [`generate_with`]).
pub fn generate(object: &Object, ctx: &GenContext) -> Result<ObjectStitches> {
    generate_with(object, ctx, 1)
}

/// [`generate`] with the generation defaults of `defaults_version` (the design's
/// `settings.defaults_version`, D-31 / D-48):
/// - **1** (and 0): exactly the behaviour before D-48;
/// - **2 and later** (D-48, defaults tuned to the professional reference): split satin in
///   `ceil(len / split)` pieces with staggered split points, short stitches at 78 %, satin
///   zig-zag underlay 1.25 mm per stitch inset 0.25 mm, fill underlay = edge run + rows
///   1.5 mm / 5.5 mm, no tatami underlay under light fills, travel stitches 2.5 mm.
pub fn generate_with(object: &Object, ctx: &GenContext, defaults_version: u32) -> Result<ObjectStitches> {
    generate_full(object, ctx, defaults_version, &GenExtras::default())
}

/// Design data some generators need besides the object (D-60).
#[derive(Debug, Clone, Copy, Default)]
pub struct GenExtras<'a> {
    /// The design's embedded motifs and fill patterns (`Design::motifs`), looked up by the
    /// motif run / fill kinds and textured fills. Built-in ids (`"builtin:…"`) need nothing.
    pub motifs: &'a [Motif],
    /// Fills only (`Object::skip_hidden_edge_run`): the areas of the objects sewn later over the
    /// fill, in design coordinates (they may overlap). Outline rings of the fill that lie mostly
    /// inside them get no edge-run underlay (the edge is hidden; the later object brings its own
    /// foundation). `None` = nothing hides the fill.
    pub hidden: Option<&'a [kasnak_geom::Polygon]>,
}

/// [`generate_with`] with design data (D-60): motif runs, motif fills and textured fills
/// referencing the design's own motifs (`Design::motifs`) need `extras.motifs`; everything
/// else sews exactly as [`generate_with`]. An unknown motif id is `Error::Invalid`.
///
/// Objects sewn in several threads (tartan, multicolour satin) return all their colour blocks
/// joined by jumps; [`generate_blocks`] also says where each block starts.
pub fn generate_full(
    object: &Object,
    ctx: &GenContext,
    defaults_version: u32,
    extras: &GenExtras,
) -> Result<ObjectStitches> {
    generate_blocks(object, ctx, defaults_version, extras).map(|(s, _)| s)
}

/// Colour blocks of an object sewn in several threads: `(index of the block's first command,
/// palette slot)` in stitch order, the first at 0. Blocks after the first start with a jump to
/// their entry; consecutive blocks never share a slot.
pub type ThreadBlocks = Vec<(usize, usize)>;

/// [`generate_full`] with the colour blocks of objects sewn in several threads: tartan (one
/// block per sett thread, FS-20) and multicolour satin (one per lane thread, OS-15). Empty for
/// every other object, which is sewn in `object.thread`.
pub fn generate_blocks(
    object: &Object,
    ctx: &GenContext,
    defaults_version: u32,
    extras: &GenExtras,
) -> Result<(ObjectStitches, ThreadBlocks)> {
    let env = Env::new(ctx).with_version(defaults_version);
    let geo = shape::prepare(object)?;
    let entry = object.entry.filter(|p| p.is_finite());
    let exit = object.exit.filter(|p| p.is_finite());
    let (plan, mode) = match &object.stitch {
        StitchKind::Run(p) => (
            run::generate(&geo.as_lines(), p, entry, exit, &env, rng::seed_of(object.id)),
            PostMode::Generated,
        ),
        StitchKind::Satin(p) if p.lanes.len() >= 2 => {
            let ofx = common::ObjFx::of(object);
            let blocks = satin::lanes(&geo, p, &object.underlay, entry, exit, &env, &ofx)?;
            let post_env = if p.keep_long { Env { max_stitch: f64::INFINITY, ..env } } else { env };
            return finish_blocks(object, blocks, &env, &post_env);
        }
        StitchKind::Satin(p) => {
            let ofx = common::ObjFx::of(object);
            (satin::generate(&geo, p, &object.underlay, entry, exit, &env, &ofx)?, PostMode::Generated)
        }
        StitchKind::Tartan(p) => {
            let blocks = tartan::generate(&geo, p, object.thread, &object.underlay, entry, exit, &env)?;
            return finish_blocks(object, blocks, &env, &env);
        }
        StitchKind::Fill(p) => {
            let ofx = common::ObjFx::of(object);
            let mut k5 = fill_k5::FillK5::of(p, &object.transform, extras.motifs)?;
            k5.hidden = extras.hidden.map(<[_]>::to_vec);
            (fill::generate(&geo, p, &object.underlay, entry, exit, &env, &ofx, &k5)?, PostMode::Generated)
        }
        StitchKind::Contour(p) => {
            (contour::generate(&geo, p, &object.underlay, entry, exit, &env)?, PostMode::Generated)
        }
        StitchKind::Applique(p) => {
            (applique::generate(&geo, p, &object.underlay, entry, &env)?, PostMode::Generated)
        }
        StitchKind::Stipple(p) => (
            stipple::generate(&geo, p, &object.underlay, entry, exit, &env, rng::seed_of(object.id))?,
            PostMode::Generated,
        ),
        StitchKind::Cross(p) => {
            (cross::generate(&geo, p, &object.underlay, entry, exit, &env)?, PostMode::Generated)
        }
        StitchKind::OpenFill(p) => (
            open_fill::generate(&geo, p, &object.underlay, entry, exit, &env, rng::seed_of(object.id))?,
            PostMode::Generated,
        ),
        StitchKind::MotifRun(p) => {
            let spec = motif_run::RunSpec::new(p, &env);
            let drawing = motif::resolve(&p.motif, MotifKind::Motif, extras.motifs, spec.size)?;
            (motif_run::generate(&geo.as_lines(), &spec, &drawing, entry, exit), PostMode::Generated)
        }
        StitchKind::MotifFill(p) => {
            let drawing = motif::resolve(&p.motif, MotifKind::Motif, extras.motifs, p.size)?;
            (
                motif_fill::generate(&geo, p, &object.underlay, &drawing, entry, exit, &env)?,
                PostMode::Generated,
            )
        }
        StitchKind::Manual => (manual(&geo), PostMode::Manual),
        StitchKind::Imported => match &geo {
            Geo::Stitches(cmds) => {
                let out = post::finish(cmds.clone(), &env, PostMode::Imported);
                return finish(object, out).map(|s| (s, Vec::new()));
            }
            _ => (manual(&geo), PostMode::Manual),
        },
    };
    if plan.point_count() as f64 > MAX_POINTS {
        return Err(Error::Invalid("object would need too many stitches".into()));
    }
    // EF-13: satin with `keep_long` keeps stitches above the machine maximum (the machine or
    // the file writer splits them).
    let post_env = match &object.stitch {
        StitchKind::Satin(p) if p.keep_long => Env { max_stitch: f64::INFINITY, ..env },
        _ => env,
    };
    let cmds = post::finish(plan.to_cmds(env.trim_threshold), &post_env, mode);
    finish(object, cmds).map(|s| (s, Vec::new()))
}

/// Join per-thread plans into one stream with its [`ThreadBlocks`]. Consecutive plans of the
/// same slot are one block (joined like the parts of one plan); each block is post-processed on
/// its own, and empty ones are dropped.
fn finish_blocks(
    object: &Object,
    blocks: Vec<(usize, Plan)>,
    env: &Env,
    post_env: &Env,
) -> Result<(ObjectStitches, ThreadBlocks)> {
    if blocks.iter().map(|(_, p)| p.point_count()).sum::<usize>() as f64 > MAX_POINTS {
        return Err(Error::Invalid("object would need too many stitches".into()));
    }
    let mut merged: Vec<(usize, Plan)> = Vec::with_capacity(blocks.len());
    for (thread, plan) in blocks.into_iter().filter(|(_, p)| !p.is_empty()) {
        match merged.last_mut() {
            Some((t, prev)) if *t == thread => prev.append(plan, Link::Jump),
            _ => merged.push((thread, plan)),
        }
    }
    let mut cmds: Vec<StitchCmd> = Vec::new();
    let mut runs: ThreadBlocks = Vec::new();
    for (thread, plan) in merged {
        let block = post::finish(plan.to_cmds(env.trim_threshold), post_env, PostMode::Generated);
        let Some(entry) = block.iter().find(|c| c.kind == CmdKind::Stitch).map(StitchCmd::pos) else {
            continue;
        };
        let start = cmds.len();
        if !cmds.is_empty() {
            cmds.push(StitchCmd::jump(entry));
        }
        runs.push((start, thread));
        cmds.extend(block);
    }
    finish(object, cmds).map(|s| (s, runs))
}

fn finish(object: &Object, cmds: Vec<StitchCmd>) -> Result<ObjectStitches> {
    if !cmds.iter().any(|c| c.kind == CmdKind::Stitch) {
        return Err(Error::Invalid("no stitches generated".into()));
    }
    Ok(ObjectStitches::new(object.id, cmds))
}

/// Manual stitching: needle points exactly at the shape's points.
fn manual(geo: &Geo) -> Plan {
    let mut plan = Plan::new();
    match geo {
        Geo::Stitches(cmds) => {
            let mut cur: Vec<Point> = Vec::new();
            for c in cmds {
                match c.kind {
                    CmdKind::Stitch => cur.push(c.pos()),
                    _ => {
                        if !cur.is_empty() {
                            plan.push(Link::Jump, std::mem::take(&mut cur));
                        }
                        if c.kind == CmdKind::Jump {
                            cur.push(c.pos());
                        }
                    }
                }
            }
            plan.push(Link::Jump, cur);
        }
        _ => {
            for line in geo.as_lines() {
                let mut pts = line.points.clone();
                if line.closed && pts.len() > 1 {
                    pts.push(pts[0]);
                }
                plan.push(Link::Jump, pts);
            }
        }
    }
    plan
}

#[cfg(test)]
mod preview_k2;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_k2;
#[cfg(test)]
mod tests_k5;
#[cfg(test)]
mod tests_multi;
#[cfg(test)]
mod tests_z;
