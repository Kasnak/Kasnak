//! Colorways (CO-08, D-49), thread usage per palette slot (CO-13) and needle numbers per
//! colour block (CO-14).
//!
//! The planned pattern's colour blocks are mapped back to **palette slots** with the planner's
//! own grouping ([`kasnak_plan::color_blocks`]): a block holds consecutive objects with equal
//! threads, usually of one slot (several slots only when they hold identical threads). The
//! mapping is cached per revision.
//!
//! A colorway changes threads, never stitches: the pattern of colorway `n` is the main pattern
//! with every block's thread replaced by `colorway_palette(n)[slot]` — same commands, same
//! colour changes, nothing regenerated or re-planned. Only when one block of the main pattern
//! holds slots that the colorway sews in *different* threads (two identical palette threads
//! split by the colorway) the colorway is re-planned from the cached object stitches, so it
//! gets the colour change it needs. Colorway patterns are cached per revision.

use crate::usage::{ThreadUsage, UsageModel};
use crate::{Engine, Format, current_timestamp};
use kasnak_core::{CmdKind, Design, Error, Object, ObjectStitches, Result, StitchPattern, Thread};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;

/// Palette slots of each colour block of a planned pattern: `(slot, stitches of the block's
/// objects of that slot)`, slots in order of first appearance in the block.
pub(crate) type BlockSlots = Vec<Vec<(usize, usize)>>;

/// A pattern planned for one colorway with the palette slots of its colour blocks.
pub(crate) type Planned = (Arc<StitchPattern>, Arc<BlockSlots>);

/// Machine-file export options (K3; `ExportOptions` in `@kasnak/engine-api`).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ExportOptions {
    /// Write colorway `n` (CO-08); `None` = the main palette. An index the design does not
    /// have is an error.
    pub colorway: Option<usize>,
}

/// Thread of palette slot `slot` in `palette` (black for slots out of range, as
/// `Design::thread_of`).
fn slot_thread(palette: &[Thread], slot: usize) -> Thread {
    palette.get(slot).cloned().unwrap_or_else(|| Thread::new(kasnak_core::Rgb::new(0, 0, 0), "Black"))
}

/// Colour blocks of `design` planned from the generated `objects` (visible objects in sewing
/// order, failed ones left out) as palette slots.
fn slots_of_blocks(design: &Design, objects: &[(&Object, &ObjectStitches)]) -> BlockSlots {
    let stitches: Vec<&ObjectStitches> = objects.iter().map(|(_, s)| *s).collect();
    kasnak_plan::color_blocks(design, &stitches)
        .into_iter()
        .map(|members| {
            let mut slots: Vec<(usize, usize)> = Vec::new();
            for i in members {
                let (o, s) = objects[i];
                let n = s.stitches.iter().filter(|c| c.kind == CmdKind::Stitch).count();
                match slots.iter_mut().find(|(slot, _)| *slot == o.thread) {
                    Some(e) => e.1 += n,
                    None => slots.push((o.thread, n)),
                }
            }
            slots
        })
        .collect()
}

impl Engine {
    /// Check a colorway index against the design (`None` = main palette, always valid).
    pub(crate) fn check_colorway(&self, colorway: Option<usize>) -> Result<()> {
        match colorway {
            Some(i) if i >= self.design.colorways.len() => Err(Error::Invalid(format!(
                "colorway {i} does not exist (the design has {} colorway{})",
                self.design.colorways.len(),
                if self.design.colorways.len() == 1 { "" } else { "s" }
            ))),
            _ => Ok(()),
        }
    }

    /// Palette slots of the colour blocks of the main planned pattern (cached per revision).
    fn block_slots(&mut self) -> Result<Arc<BlockSlots>> {
        if let Some((rev, b)) = &self.blocks
            && *rev == self.revision
        {
            return Ok(b.clone());
        }
        let (design, results) = self.visible_results();
        let ok: Vec<(&Object, &ObjectStitches)> = design
            .objects
            .iter()
            .filter(|o| o.visible)
            .zip(&results)
            .filter_map(|(o, r)| r.as_ref().ok().map(|s| (o, s.as_ref())))
            .collect();
        let blocks = Arc::new(slots_of_blocks(&design, &ok));
        self.blocks = Some((self.revision, blocks.clone()));
        Ok(blocks)
    }

    /// The pattern planned for `colorway` with its block slots (see [`Engine::colorway_pattern`]).
    pub(crate) fn planned_for(&mut self, colorway: Option<usize>) -> Result<Planned> {
        self.check_colorway(colorway)?;
        let base = self.stitch_pattern()?;
        let main_blocks = self.block_slots()?;
        let Some(index) = colorway else { return Ok((base, main_blocks)) };
        if let Some((rev, map)) = &self.colorways
            && *rev == self.revision
            && let Some(p) = map.get(&index)
        {
            return Ok(p.clone());
        }
        let palette = self.design.colorway_palette(Some(index));
        let planned: Planned = if palette == self.design.palette {
            (base, main_blocks)
        } else {
            let mut threads: Vec<Thread> = Vec::with_capacity(main_blocks.len());
            let mut consistent = main_blocks.len() == base.threads.len();
            for slots in main_blocks.iter() {
                let first = slots.first().map(|s| slot_thread(&palette, s.0));
                match first {
                    Some(t) if slots.iter().all(|s| slot_thread(&palette, s.0) == t) => threads.push(t),
                    _ => {
                        consistent = false;
                        break;
                    }
                }
            }
            if consistent {
                let pattern =
                    StitchPattern { commands: base.commands.clone(), threads, name: base.name.clone() };
                (Arc::new(pattern), main_blocks)
            } else {
                // Two identical palette threads share a block but differ in this colorway:
                // re-plan with the colorway palette (object stitches come from the cache).
                let mut design = (*self.design).clone();
                design.palette = palette;
                let (_, results) = self.visible_results();
                let ok: Vec<(&Object, Arc<ObjectStitches>)> = design
                    .objects
                    .iter()
                    .filter(|o| o.visible)
                    .zip(results)
                    .filter_map(|(o, r)| r.ok().map(|s| (o, s)))
                    .collect();
                let stitches: Vec<Arc<ObjectStitches>> = ok.iter().map(|(_, s)| s.clone()).collect();
                let pattern = crate::plan_design(&design, &stitches)?;
                let refs: Vec<(&Object, &ObjectStitches)> =
                    ok.iter().map(|(o, s)| (*o, s.as_ref())).collect();
                let blocks = slots_of_blocks(&design, &refs);
                (Arc::new(pattern), Arc::new(blocks))
            }
        };
        let rev = self.revision;
        let entry = self.colorways.get_or_insert_with(|| (rev, HashMap::new()));
        if entry.0 != rev {
            *entry = (rev, HashMap::new());
        }
        entry.1.insert(index, planned.clone());
        Ok(planned)
    }

    /// The planned pattern sewn in colorway `colorway` (D-49; `None` = main palette, the same
    /// as [`Engine::stitch_pattern`]). Same stitches and colour changes as the main pattern,
    /// only the block threads differ (see the module docs); nothing is regenerated, and the
    /// result is cached per revision. An index the design does not have is an error.
    pub fn colorway_pattern(&mut self, colorway: Option<usize>) -> Result<Arc<StitchPattern>> {
        Ok(self.planned_for(colorway)?.0)
    }

    /// Palette slot of every colour block of the main planned pattern (the first slot when a
    /// block holds several identical palette threads).
    pub fn block_palette_slots(&mut self) -> Result<Vec<Option<usize>>> {
        self.block_palette_slots_for(None)
    }

    /// [`Engine::block_palette_slots`] of the pattern planned for `colorway`.
    pub fn block_palette_slots_for(&mut self, colorway: Option<usize>) -> Result<Vec<Option<usize>>> {
        let (pattern, blocks) = self.planned_for(colorway)?;
        let known = blocks.len() == pattern.threads.len();
        Ok((0..pattern.threads.len())
            .map(|b| if known { blocks[b].first().map(|s| s.0) } else { None })
            .collect())
    }

    /// Needle number (1-based, 0 = unassigned) of every colour block of the pattern planned for
    /// `colorway`, from `settings.needles` by the block's palette slot (CO-14).
    pub fn block_needles(&mut self, colorway: Option<usize>) -> Result<Vec<u8>> {
        let needles = self.design.settings.needles.clone();
        Ok(self
            .block_palette_slots_for(colorway)?
            .into_iter()
            .map(|s| s.and_then(|s| needles.get(s).copied()).unwrap_or(0))
            .collect())
    }

    /// Thread used per palette slot (CO-13), slots in order of first use, with the default
    /// [`UsageModel`] (main colorway; colorways sew the same slots).
    pub fn thread_usage(&mut self) -> Result<Vec<ThreadUsage>> {
        self.thread_usage_for(None, &UsageModel::default())
    }

    /// Thread usage of the pattern planned for `colorway` with explicit model constants. Each
    /// colour block is measured on the planned stream ([`UsageModel::block`]) and given to its
    /// palette slot; a block holding several identical palette threads is split by the
    /// stitches of each slot's objects.
    pub fn thread_usage_for(
        &mut self,
        colorway: Option<usize>,
        model: &UsageModel,
    ) -> Result<Vec<ThreadUsage>> {
        let (pattern, blocks) = self.planned_for(colorway)?;
        let known = blocks.len() == pattern.threads.len();
        let mut out: Vec<ThreadUsage> = Vec::new();
        let mut add = |slot: usize, stitches: usize, top: f64, bobbin: f64| {
            let i = match out.iter().position(|u| u.thread == slot) {
                Some(i) => i,
                None => {
                    out.push(ThreadUsage { thread: slot, ..Default::default() });
                    out.len() - 1
                }
            };
            out[i].stitches += stitches;
            out[i].top_m += top / 1000.0;
            out[i].bobbin_m += bobbin / 1000.0;
        };
        let cmds = &pattern.commands;
        let mut start = 0usize;
        let mut b = 0usize;
        for i in 0..=cmds.len() {
            if i < cmds.len() && cmds[i].kind != CmdKind::ColorChange {
                continue;
            }
            let u = model.block(&cmds[start..i]);
            start = i + 1;
            let slots: Vec<(usize, usize)> = match blocks.get(b) {
                Some(s) if known && !s.is_empty() => s.clone(),
                // Unknown mapping (should not happen): the first palette slot with this thread.
                _ => {
                    let t = pattern.threads.get(b);
                    vec![(self.design.palette.iter().position(|p| Some(p) == t).unwrap_or(0), 0)]
                }
            };
            b += 1;
            if u.stitches == 0 && u.top_mm == 0.0 {
                continue;
            }
            // Split the block by the stitches of each slot's objects (exact integer split).
            let weight: usize = slots.iter().map(|s| s.1).sum();
            if slots.len() == 1 || weight == 0 {
                add(slots[0].0, u.stitches, u.top_mm, u.bobbin_mm);
                continue;
            }
            let mut given = 0usize;
            for (k, (slot, w)) in slots.iter().enumerate() {
                let share = *w as f64 / weight as f64;
                let n = if k + 1 == slots.len() {
                    u.stitches - given
                } else {
                    ((u.stitches as f64 * share).round() as usize).min(u.stitches - given)
                };
                given += n;
                add(*slot, n, u.top_mm * share, u.bobbin_mm * share);
            }
        }
        Ok(out)
    }

    /// Export the design for the selected machine (see [`Engine::export`]) with options: the
    /// threads of a colorway (D-49; same stitches as the main colorway) and, for formats that
    /// store them, the needle of each colour block (CO-14).
    pub fn export_with(&mut self, format: Format, options: &ExportOptions) -> Result<Vec<u8>> {
        let pattern = self.colorway_pattern(options.colorway)?;
        let needles = self.block_needles(options.colorway)?;
        let write = kasnak_formats::WriteOptions {
            name: Some(self.design.meta.name.clone()).filter(|n| !n.trim().is_empty()),
            timestamp: current_timestamp(),
        };
        kasnak_formats::write_with_needles(format, &pattern, &self.machine(), &write, &needles)
    }
}
