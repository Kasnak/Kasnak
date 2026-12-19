//! The stitching a finished piece shows (D-96), for the Final look view.
//!
//! Every visible object is generated as the engine sews it, but without underlay (text: without
//! its lettering underlay), in sewing order, and the objects are joined by jumps: no travel, lock
//! stitches, trims, basting or registration marks. A colour change goes wherever the next object's
//! thread differs. Drawing only: the result is never planned, exported or counted. The document,
//! the cache of its sewn stitches and its planned pattern stay as they are: the objects without
//! underlay go through the preview cache, as previews do.

use crate::{Engine, apply_command};
use kasnak_core::{CmdKind, Command, Result, StitchCmd, StitchPattern, Underlay};
use std::sync::Arc;

impl Engine {
    /// The top stitching of the design (see the module docs). `cmd` is applied to a scratch copy
    /// first, as in [`Engine::preview_pattern`] (e.g. the active colourway's palette).
    pub fn top_pattern(&mut self, cmd: Option<Command>) -> Result<StitchPattern> {
        let _maths = self.maths();
        let mut scratch = (*self.design).clone();
        if let Some(cmd) = cmd {
            apply_command(&mut scratch, cmd)?;
        }
        for o in &mut scratch.objects {
            o.underlay = Underlay::None;
        }
        let view = self.sewing_view_of(&Arc::new(scratch), true);
        let mut commands: Vec<StitchCmd> = Vec::new();
        let mut threads = Vec::new();
        for (o, s) in view.objects() {
            let Some(entry) = s.stitches.iter().find(|c| c.kind == CmdKind::Stitch).map(StitchCmd::pos)
            else {
                continue;
            };
            let thread = view.design.thread_of(o);
            if threads.last() != Some(&thread) {
                if let Some(at) = commands.last().map(StitchCmd::pos) {
                    commands.push(StitchCmd::new(at.x, at.y, CmdKind::ColorChange));
                }
                threads.push(thread);
            }
            if !commands.is_empty() {
                commands.push(StitchCmd::jump(entry));
            }
            commands.extend_from_slice(&s.stitches);
        }
        if let Some(at) = commands.last().map(StitchCmd::pos) {
            commands.push(StitchCmd::new(at.x, at.y, CmdKind::End));
        }
        Ok(StitchPattern { commands, threads, name: self.design.meta.name.clone() })
    }
}
