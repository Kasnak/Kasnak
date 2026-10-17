//! # kasnak-core
//!
//! The shared data model of Kasnak. Every other crate builds on these types.
//!
//! Conventions (see `PLAN.md` decision D-11):
//! - All coordinates are **millimetres** stored as `f64`.
//! - The Y axis points **down** (screen convention). Machine formats convert at the boundary.
//! - A [`Design`] stores *objects* (shapes + stitch settings). Stitches are always generated
//!   from objects and are never the source of truth.
//! - The order of [`Design::objects`] is the sewing order.
//!
//! This crate is owned by the project manager. Other crates must not modify it; request
//! changes instead (see `docs/TEAM.md`).

pub mod command;
pub mod defaults;
pub mod design;
pub mod error;
pub mod geom;
pub mod object;
pub mod params;
pub mod path;
pub mod profile;
pub mod stitch;
pub mod thread;

pub use command::Command;
pub use design::{Backdrop, DESIGN_FORMAT_VERSION, Design, DesignMeta, DesignSettings};
pub use error::{Error, Result};
pub use geom::{Affine, Point, Rect};
pub use object::{
    Baseline, DEFAULT_BUILTIN_FONT, FontRef, GlyphStitch, Object, ObjectId, Shape, TextAlign, TextSpec,
};
pub use params::{
    AppliqueParams, ContourParams, FillParams, LockSettings, LockStyle, RunParams, SatinParams, StitchKind,
    Underlay, UnderlayKind, UnderlayLayer,
};
pub use path::{NodeKind, Path, PathNode, Polyline, SubPath};
pub use profile::{ColorChangeMode, FabricProfile, Hoop, MachineProfile, TrimMode, UnderlayStrength};
pub use stitch::{CmdKind, ObjectStitches, StitchCmd, StitchPattern};
pub use thread::{Rgb, Thread};
