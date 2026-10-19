//! # kasnak-geom
//!
//! Geometry toolkit for stitch generation (owned by the **stitch team**):
//! polygons with holes, booleans and offsets, arc-length resampling that keeps corners,
//! scanline intersection, skeleton / medial axis, simplification, spatial queries.
//!
//! Other crates (`kasnak-stitch`, `kasnak-text`, `kasnak-image`) may depend on it.
//! The public API is documented in `docs/engine/geometry.md`.
//!
//! ## Conventions
//! - Millimetres, Y axis down (like `kasnak-core`). Angles in radians unless named `_deg`;
//!   a positive angle rotates clockwise on screen.
//! - Rings never repeat their first point. Outer rings have a **positive** signed area
//!   (clockwise on screen), holes a negative one; every constructor normalises this.
//! - Functions never panic on degenerate input (empty, NaN, collinear, self-intersecting);
//!   they return empty or best-effort results instead. Coordinates beyond
//!   [`polygon::MAX_COORD`] are treated as invalid and dropped.

pub mod axis;
pub mod boolean;
pub mod fit;
pub mod index;
pub mod offset;
pub mod polygon;
pub mod polyline;
pub mod resample;
pub mod scan;
pub mod simplify;
pub mod skeleton;
pub mod stroke;
pub mod warp;

#[cfg(test)]
mod proptests;

pub use axis::{
    OrientedRect, PrincipalAxis, centroid, convex_hull, oriented_bounds, principal_axis, width_estimate,
};
pub use boolean::{BoolOp, FillRule, boolean, difference, intersection, simplify_polygons, union, xor};
pub use index::{PointGrid, SegmentIndex};
pub use offset::{JoinStyle, inset, offset, offset_polyline, offset_ring, offset_valid};
pub use polygon::{
    Polygon, PolygonIndex, point_in_ring, polygons_from_path, polygons_from_polylines, polygons_from_rings,
};
pub use polyline::{ArcPolyline, Projection};
pub use resample::{DEFAULT_CORNER_ANGLE_DEG, corner_flags, densify, resample};
pub use scan::{Frame, ScanRow, scan_rows, scan_rows_rotated};
pub use simplify::{simplify, simplify_ring};
pub use skeleton::{Skeleton, SkeletonOptions, SkeletonPath, skeleton};
