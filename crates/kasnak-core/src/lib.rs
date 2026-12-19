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
pub mod fmath;
pub mod geom;
pub mod object;
pub mod params;
pub mod path;
pub mod profile;
pub mod stitch;
pub mod thread;

pub use command::Command;
pub use design::{
    Anchor, Backdrop, Basting, BranchUnit, Colorway, Comment, CommentAuthor, CommentId,
    DESIGN_FORMAT_VERSION, Design, DesignMeta, DesignSettings, Group, GroupId, Guide, GuideOrientation,
    HiddenIssue, Hooping, HoopingSettings, Link, LinkKind, MirrorAxis, Motif, MotifKind, NamedStyle, Roster,
};
pub use error::{Error, Result};
pub use geom::{Affine, Point, Rect};
pub use object::{
    Baseline, BorderStitch, Connector, DEFAULT_BUILTIN_FONT, Envelope, FontRef, FunctionPin, GlyphOverride,
    GlyphStitch, LetterOrder, Object, ObjectId, PinKind, SMALL_TEXT_FONT, ShadowStitch, Shape, TextAlign,
    TextBorder, TextShadow, TextSpec,
};
pub use params::{
    AppliqueCover, AppliqueFabric, AppliqueParams, ContourParams, CornerStyle, CrossParams, DensityProfile,
    DensityStop, EdgeSides, FillParams, FillTexture, LockSettings, LockStyle, MotifFillParams,
    MotifRunParams, OpenFillParams, OpenPattern, RippleParams, RoughEdge, RunParams, RunStyle, SatinLane,
    SatinParams, SatinTop, SatinZigzag, StippleParams, StitchKind, TartanParams, TartanStripe, Underlay,
    UnderlayKind, UnderlayLayer,
};
pub use path::{NodeKind, Path, PathNode, Polyline, SubPath};
pub use profile::{
    CheckLimits, ColorChangeMode, FabricProfile, Hoop, HoopShape, MachineProfile, TrimMode, UnderlayStrength,
};
pub use stitch::{CmdKind, ObjectStitches, StitchCmd, StitchPattern};
pub use thread::{Rgb, Thread};
