//! Sewing-time estimate.
//!
//! Model (documented in `docs/engine/engine.md`):
//! - stitches at a typical sustained speed: 650 stitches/min for single-needle home machines,
//!   900 stitches/min for multi-needle machines;
//! - each jump: 0.2 s plus the frame move at 80 mm/s;
//! - each trim: 6 s (home) / 2 s (multi-needle);
//! - each color change: 45 s on a home machine (stop + rethreading by hand), 5 s on a
//!   multi-needle machine (automatic needle change);
//! - each stop: 30 s (operator action, e.g. placing applique fabric).

use kasnak_core::{CmdKind, MachineProfile, Point, StitchPattern};

/// Time-model parameters for one machine class.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TimeModel {
    pub stitches_per_minute: f64,
    pub jump_seconds: f64,
    pub jump_mm_per_second: f64,
    pub trim_seconds: f64,
    pub color_change_seconds: f64,
    pub stop_seconds: f64,
}

impl TimeModel {
    /// The model for a machine profile (multi-needle when `needles > 1`).
    pub fn for_machine(machine: &MachineProfile) -> TimeModel {
        if machine.needles > 1 {
            TimeModel {
                stitches_per_minute: 900.0,
                jump_seconds: 0.2,
                jump_mm_per_second: 80.0,
                trim_seconds: 2.0,
                color_change_seconds: 5.0,
                stop_seconds: 30.0,
            }
        } else {
            TimeModel {
                stitches_per_minute: 650.0,
                jump_seconds: 0.2,
                jump_mm_per_second: 80.0,
                trim_seconds: 6.0,
                color_change_seconds: 45.0,
                stop_seconds: 30.0,
            }
        }
    }

    /// Estimated sewing time of a pattern in seconds.
    pub fn estimate(&self, pattern: &StitchPattern) -> f64 {
        let mut secs = 0.0;
        let mut pos = Point::ZERO;
        for c in &pattern.commands {
            match c.kind {
                CmdKind::Stitch => secs += 60.0 / self.stitches_per_minute,
                CmdKind::Jump => {
                    let d = pos.dist(c.pos());
                    if d.is_finite() {
                        secs += self.jump_seconds + d / self.jump_mm_per_second;
                    }
                }
                CmdKind::Trim => secs += self.trim_seconds,
                CmdKind::ColorChange => secs += self.color_change_seconds,
                CmdKind::Stop => secs += self.stop_seconds,
                CmdKind::End => {}
            }
            if c.is_move() {
                pos = c.pos();
            }
        }
        secs
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kasnak_core::StitchCmd;
    use kasnak_core::defaults::machine_by_id;

    #[test]
    fn estimate_counts_everything() {
        let home = TimeModel::for_machine(&machine_by_id("generic-vp3").unwrap());
        let multi = TimeModel::for_machine(&machine_by_id("generic-dst").unwrap());
        let mut cmds: Vec<StitchCmd> =
            (0..650).map(|i| StitchCmd::stitch(Point::new(i as f64 * 0.01, 0.0))).collect();
        let p = StitchPattern { commands: cmds.clone(), ..Default::default() };
        assert!((home.estimate(&p) - 60.0).abs() < 1e-6);
        cmds.push(StitchCmd::new(6.49, 0.0, CmdKind::Trim));
        cmds.push(StitchCmd::new(6.49, 0.0, CmdKind::ColorChange));
        let p = StitchPattern { commands: cmds, ..Default::default() };
        assert!((home.estimate(&p) - (60.0 + 6.0 + 45.0)).abs() < 1e-6);
        assert!(multi.estimate(&p) < home.estimate(&p));
    }
}
