//! Waves K1 / K2 calls (PLAN.md D-46): `EngineApi.geometry` (pure shaping operations) and
//! `EngineApi.densityGrid` (thread-layer coverage). Plain Rust, unit-tested natively.
//!
//! - Paths cross the boundary as JSON (the serde JSON of `kasnak_core::Path`, mirrored by
//!   `Path` in `@kasnak/engine-api`); results too. Engine errors keep their English message.
//! - The density grid is a binary frame ([`frame_density`]): its layers never travel as a JSON
//!   number array.

use crate::core::{EngineCore, WebError, WebResult, parse_id, to_json};
use kasnak_core::{ObjectId, Path, Point};
use kasnak_engine::DensityGrid;
use kasnak_engine::shaping::{self, BoolOp, JoinStyle};
use serde::Serialize;
use serde::de::DeserializeOwned;

fn parse<T: DeserializeOwned>(json: &str, what: &str) -> WebResult<T> {
    serde_json::from_str(json).map_err(|e| WebError::parse(what, e))
}

/// A plain enum name (`"union"`, `"round"`, …) through its serde (snake_case) form.
fn parse_name<T: DeserializeOwned>(name: &str, what: &str) -> WebResult<T> {
    serde_json::from_value(serde_json::Value::String(name.trim().to_string()))
        .map_err(|e| WebError::parse(what, e))
}

#[derive(Serialize)]
struct DensityHeader {
    origin: Point,
    cell: f64,
    cols: u32,
    rows: u32,
}

/// Frame a density grid for JS: `u32` LE length of the JSON header `{origin, cell, cols, rows}`,
/// the header, then the `cols × rows` layer bytes (row-major).
pub fn frame_density(grid: &DensityGrid) -> WebResult<Vec<u8>> {
    let cells = grid.cols as usize * grid.rows as usize;
    if grid.layers.len() != cells {
        return Err(WebError::new(
            "EngineError",
            format!("density grid has {} layers for {cells} cells", grid.layers.len()),
        ));
    }
    let header =
        to_json(&DensityHeader { origin: grid.origin, cell: grid.cell, cols: grid.cols, rows: grid.rows })?;
    let len =
        u32::try_from(header.len()).map_err(|_| WebError::new("EngineError", "density header too large"))?;
    let mut out = Vec::with_capacity(4 + header.len() + grid.layers.len());
    out.extend_from_slice(&len.to_le_bytes());
    out.extend_from_slice(header.as_bytes());
    out.extend_from_slice(&grid.layers);
    Ok(out)
}

impl EngineCore {
    /// `geometry.outline(ids)`: `ids` is a JSON array of object ids; returns `Path` JSON.
    pub fn geometry_outline(&mut self, ids: &str) -> WebResult<String> {
        let ids: Vec<String> = parse(ids, "object id list")?;
        let ids = ids.iter().map(|id| parse_id(id)).collect::<WebResult<Vec<ObjectId>>>()?;
        to_json(&self.engine.outline_of(&ids)?)
    }

    /// `geometry.boolean(op, a, b)`: `op` is `union` / `subtract` / `intersect` / `xor`.
    pub fn geometry_boolean(op: &str, a: &str, b: &str) -> WebResult<String> {
        let op: BoolOp = parse_name(op, "boolean operation")?;
        let (a, b): (Path, Path) = (parse(a, "path")?, parse(b, "path")?);
        to_json(&shaping::boolean(op, &a, &b)?)
    }

    /// `geometry.offset(path, distance, join)`: `join` is `round` / `miter` / `bevel`, or empty
    /// for the default (round).
    pub fn geometry_offset(path: &str, distance: f64, join: &str) -> WebResult<String> {
        let path: Path = parse(path, "path")?;
        let join: JoinStyle = match join.trim() {
            "" | "null" | "undefined" => JoinStyle::default(),
            name => parse_name(name, "join style")?,
        };
        to_json(&shaping::offset(&path, distance, join)?)
    }

    /// `geometry.simplify(path, tolerance)`.
    pub fn geometry_simplify(path: &str, tolerance: f64) -> WebResult<String> {
        let path: Path = parse(path, "path")?;
        to_json(&shaping::simplify(&path, tolerance)?)
    }

    /// `geometry.breakApart(path)`: `Path[]` JSON.
    pub fn geometry_break_apart(path: &str) -> WebResult<String> {
        let path: Path = parse(path, "path")?;
        to_json(&shaping::break_apart(&path)?)
    }

    /// `geometry.divide(paths, overlap)`: `paths` is a JSON array; `Path[]` JSON, same order.
    pub fn geometry_divide(paths: &str, overlap: f64) -> WebResult<String> {
        let paths: Vec<Path> = parse(paths, "path list")?;
        to_json(&shaping::divide(&paths, overlap)?)
    }

    /// `geometry.knife(path, line, overlap)`: `line` is a JSON array of points; `Path[]` JSON.
    pub fn geometry_knife(path: &str, line: &str, overlap: f64) -> WebResult<String> {
        let path: Path = parse(path, "path")?;
        let line: Vec<Point> = parse(line, "knife line")?;
        to_json(&shaping::knife(&path, &line, overlap)?)
    }

    /// `densityGrid(cell)` as a frame (see [`frame_density`]).
    pub fn density_grid(&mut self, cell: f64) -> WebResult<Vec<u8>> {
        let grid = self.engine.density_grid(cell)?;
        frame_density(&grid)
    }
}
