//! Stitch commands and stitch streams (generated output).

use crate::geom::{Point, Rect};
use crate::object::ObjectId;
use crate::thread::Thread;
use serde::{Deserialize, Serialize};

/// Kind of a stitch command.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CmdKind {
    /// Move to the position and drop the needle.
    Stitch,
    /// Move to the position without stitching.
    Jump,
    /// Cut the threads at the current position (position = current position).
    Trim,
    /// Switch to the next thread in `StitchPattern::threads` (position = current position).
    ColorChange,
    /// Pause the machine without changing thread (e.g. applique). Position = current position.
    Stop,
    /// End of design (position = current position).
    End,
}

/// One command at an **absolute** position in mm (Y down).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct StitchCmd {
    pub x: f64,
    pub y: f64,
    pub kind: CmdKind,
}

impl StitchCmd {
    pub const fn new(x: f64, y: f64, kind: CmdKind) -> Self {
        StitchCmd { x, y, kind }
    }

    pub const fn stitch(p: Point) -> Self {
        StitchCmd { x: p.x, y: p.y, kind: CmdKind::Stitch }
    }

    pub const fn jump(p: Point) -> Self {
        StitchCmd { x: p.x, y: p.y, kind: CmdKind::Jump }
    }

    pub fn pos(&self) -> Point {
        Point::new(self.x, self.y)
    }

    /// True for commands that move the frame (stitch or jump).
    pub fn is_move(&self) -> bool {
        matches!(self.kind, CmdKind::Stitch | CmdKind::Jump)
    }
}

/// Stitches generated for one object, before design-level planning.
///
/// Contains only `Stitch`, `Jump`, `Trim` and `Stop` commands (`Stop` is used by applique).
/// No color changes and no lock stitches: the planner adds those. The first move is the
/// entry point and the last move is the exit point.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ObjectStitches {
    pub object: ObjectId,
    pub stitches: Vec<StitchCmd>,
}

impl ObjectStitches {
    pub fn new(object: ObjectId, stitches: Vec<StitchCmd>) -> Self {
        ObjectStitches { object, stitches }
    }

    /// First position (entry point), if any.
    pub fn entry(&self) -> Option<Point> {
        self.stitches.iter().find(|c| c.is_move()).map(|c| c.pos())
    }

    /// Last position (exit point), if any.
    pub fn exit(&self) -> Option<Point> {
        self.stitches.iter().rev().find(|c| c.is_move()).map(|c| c.pos())
    }

    /// Number of needle penetrations.
    pub fn stitch_count(&self) -> usize {
        self.stitches.iter().filter(|c| c.kind == CmdKind::Stitch).count()
    }

    pub fn is_empty(&self) -> bool {
        self.stitches.is_empty()
    }

    pub fn bounds(&self) -> Rect {
        Rect::from_points(self.stitches.iter().filter(|c| c.is_move()).map(|c| c.pos()))
    }
}

/// A complete, planned stitch stream for a design: what goes to the machine.
///
/// Thread semantics: sewing starts with `threads[0]`; every `ColorChange` switches to the
/// next thread in the list. So `threads.len() == color_change_count + 1` for non-empty patterns.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct StitchPattern {
    pub commands: Vec<StitchCmd>,
    pub threads: Vec<Thread>,
    /// Optional design name (some formats store it).
    #[serde(default)]
    pub name: String,
}

impl StitchPattern {
    pub fn bounds(&self) -> Rect {
        Rect::from_points(self.commands.iter().filter(|c| c.is_move()).map(|c| c.pos()))
    }

    fn count(&self, k: CmdKind) -> usize {
        self.commands.iter().filter(|c| c.kind == k).count()
    }

    pub fn stitch_count(&self) -> usize {
        self.count(CmdKind::Stitch)
    }

    pub fn jump_count(&self) -> usize {
        self.count(CmdKind::Jump)
    }

    pub fn trim_count(&self) -> usize {
        self.count(CmdKind::Trim)
    }

    pub fn color_change_count(&self) -> usize {
        self.count(CmdKind::ColorChange)
    }

    pub fn stop_count(&self) -> usize {
        self.count(CmdKind::Stop)
    }

    /// Split into color blocks: `(thread index, commands)` for each block.
    pub fn color_blocks(&self) -> Vec<(usize, &[StitchCmd])> {
        let mut blocks = Vec::new();
        let mut start = 0;
        let mut thread = 0;
        for (i, c) in self.commands.iter().enumerate() {
            if c.kind == CmdKind::ColorChange {
                blocks.push((thread, &self.commands[start..i]));
                thread += 1;
                start = i + 1;
            }
        }
        blocks.push((thread, &self.commands[start..]));
        blocks.retain(|(_, cmds)| !cmds.is_empty());
        blocks
    }

    /// Move every command by `(dx, dy)`.
    pub fn translate(&mut self, dx: f64, dy: f64) {
        for c in &mut self.commands {
            c.x += dx;
            c.y += dy;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::thread::Rgb;

    #[test]
    fn color_blocks_split() {
        let p = StitchPattern {
            commands: vec![
                StitchCmd::new(0.0, 0.0, CmdKind::Stitch),
                StitchCmd::new(1.0, 0.0, CmdKind::Stitch),
                StitchCmd::new(1.0, 0.0, CmdKind::ColorChange),
                StitchCmd::new(2.0, 0.0, CmdKind::Stitch),
                StitchCmd::new(2.0, 0.0, CmdKind::End),
            ],
            threads: vec![Thread::new(Rgb::new(0, 0, 0), "a"), Thread::new(Rgb::new(255, 0, 0), "b")],
            name: String::new(),
        };
        let b = p.color_blocks();
        assert_eq!(b.len(), 2);
        assert_eq!(b[0].0, 0);
        assert_eq!(b[1].0, 1);
        assert_eq!(p.stitch_count(), 3);
    }
}
