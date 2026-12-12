//! Stitch generation of one object, as the engine sews it (wave K4 additions).
//!
//! - **Guides** (OS-13, D-54) generate no stitches: they are never planned, exported,
//!   counted or checked for density; their outlines stay available for the canvas.
//! - **Envelopes** (LT-11, AR-21, D-54) warp the shape before generation ([`crate::envelope`]);
//!   text is warped glyph by glyph after expansion.
//! - **Text** expands with the design's defaults version and the design's assets (embedded
//!   fonts, LT-04), then every glyph object is generated and the glyph streams are joined with
//!   jumps. Glyphs may carry their own threads (alternating colours, per-letter colours,
//!   borders and shadows, LT-10 / LT-17): the result then records the **thread runs** — where
//!   each run of equal glyph threads starts — and the sewing view ([`crate::sewing`]) hands
//!   the planner one part per run, so the colour changes are planned like any other.
//! - **Tartan** and **multicolour satin** (FS-20, OS-15) sew one colour block per thread: the
//!   stitch generator reports the blocks (`kasnak_stitch::generate_blocks`) and they become
//!   thread runs the same way.
//!
//! Objects without the new fields generate bit for bit as before (D-45).

use crate::text_ops::{self, Assets};
use kasnak_core::{
    CmdKind, Design, Error, FabricProfile, MachineProfile, Motif, Object, ObjectStitches, Result, Shape,
    StitchCmd, StitchKind,
};

/// Where a run of equal glyph threads starts in a text object's stitches: `(index of its first
/// command, palette slot)`. Runs are in stitch order; the first starts at 0.
pub(crate) type ThreadRun = (usize, usize);

/// Everything one generation needs besides the object.
#[derive(Clone, Copy)]
pub(crate) struct GenEnv<'a> {
    pub machine: &'a MachineProfile,
    pub fabric: &'a FabricProfile,
    /// The design's `defaults_version` (D-31, D-48).
    pub version: u32,
    /// The engine's asset store (embedded fonts); `None` = no assets.
    pub assets: Option<&'a Assets>,
    /// The design's embedded motifs and fill patterns (D-60, `Design::motifs`).
    pub motifs: &'a [Motif],
    /// Fills: the later covers over the object (hidden edge runs, set by
    /// `overlaps::generate_cut`); `None` = nothing hides it.
    pub hidden: Option<&'a [kasnak_geom::Polygon]>,
}

/// A generated object: its stitches and, for objects sewn in other threads than the object's
/// (text, tartan, multicolour satin), the thread runs (`None` = the whole object in
/// `Object::thread`).
pub(crate) struct Gen {
    pub stitches: ObjectStitches,
    pub runs: Option<Vec<ThreadRun>>,
}

/// Generate one object (see the module docs).
pub(crate) fn generate(object: &Object, env: &GenEnv) -> Result<Gen> {
    #[cfg(test)]
    crate::tests::fault_injection(object)?;
    if object.guide {
        return Ok(Gen { stitches: ObjectStitches::new(object.id, Vec::new()), runs: None });
    }
    let ctx = kasnak_stitch::GenContext { fabric: env.fabric, machine: env.machine };
    let extras = kasnak_stitch::GenExtras { motifs: env.motifs, hidden: env.hidden };
    if let Shape::Text(_) = &object.shape {
        // Glyph parameters follow the design's defaults version too (old lettering stays as is).
        let glyphs = text_ops::expand(object, env.version, env.assets)?;
        let mut all: Vec<StitchCmd> = Vec::new();
        let mut runs: Vec<ThreadRun> = Vec::new();
        for g in &glyphs {
            if matches!(g.shape, Shape::Text(_)) {
                return Err(Error::Invalid("text glyph expanded to another text object".into()));
            }
            let s = kasnak_stitch::generate_full(g, &ctx, env.version, &extras)?;
            let start = all.len();
            if let Some(entry) = s.entry()
                && !all.is_empty()
            {
                all.push(StitchCmd::jump(entry));
            }
            if s.stitches.iter().any(|c| c.kind == CmdKind::Stitch)
                && runs.last().is_none_or(|r| r.1 != g.thread)
            {
                runs.push((if runs.is_empty() { 0 } else { start }, g.thread));
            }
            all.extend(s.stitches);
        }
        let multi = runs.len() > 1 || runs.first().is_some_and(|r| r.1 != object.thread);
        return Ok(Gen { stitches: ObjectStitches::new(object.id, all), runs: multi.then_some(runs) });
    }
    let sewn = crate::envelope::effective(object)?;
    let (mut s, runs) = kasnak_stitch::generate_blocks(&sewn, &ctx, env.version, &extras)?;
    s.object = object.id;
    // Tartan and multicolour satin (FS-20, OS-15) report their colour blocks like text does.
    let multi = runs.len() > 1 || runs.first().is_some_and(|r| r.1 != object.thread);
    Ok(Gen { stitches: s, runs: multi.then_some(runs) })
}

/// The design motifs an object refers to (motif runs / fills, textured fills), for its cache
/// key: `None` when it refers to none (built-in ids need no design data).
pub(crate) fn referenced_motifs(o: &Object, design: &Design) -> Option<Vec<Motif>> {
    let id = match &o.stitch {
        StitchKind::MotifRun(p) => Some(p.motif.as_str()),
        StitchKind::MotifFill(p) => Some(p.motif.as_str()),
        StitchKind::Fill(f) => f.texture.as_ref().map(|t| t.pattern.as_str()),
        _ => None,
    }?;
    if id.starts_with("builtin:") {
        return None;
    }
    Some(design.motifs.iter().filter(|m| m.id == id).cloned().collect())
}

/// The parts of a text object's stitches, one per thread run: `(palette slot, commands)`.
/// Parts after the first lose their leading jumps (the planner connects the parts).
pub(crate) fn split_runs<'a>(stitches: &'a [StitchCmd], runs: &[ThreadRun]) -> Vec<(usize, &'a [StitchCmd])> {
    let mut out = Vec::with_capacity(runs.len());
    for (k, &(start, thread)) in runs.iter().enumerate() {
        let end = runs.get(k + 1).map_or(stitches.len(), |r| r.0).min(stitches.len());
        let mut s = start.min(end);
        if k > 0 {
            while s < end && stitches[s].kind == CmdKind::Jump {
                s += 1;
            }
        }
        out.push((thread, &stitches[s..end]));
    }
    out
}
