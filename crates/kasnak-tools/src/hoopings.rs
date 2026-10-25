//! `edit_hoopings`: multi-hooping (HO-07…HO-11, D-58) like the app's hooping panel
//! (`packages/ui/src/hooping/`): auto layout (the fewest hoopings covering every stitch, hoop
//! turned when that needs fewer), add / update / remove / clear / reorder, repeat for borders,
//! and the engine's plan (stitches per hooping, parts, uncovered areas, warnings). Every change
//! is one undo step (`SetHoopings`); placements are rounded to 0.01 mm / 0.01° as in the app.

use crate::exec::{Ctx, Outcome, error_text};
use crate::params::{PKind, coerce, number, point_arg};
use crate::summary::{bounds_json, current_hoop, fmt_num, hoop_text, round2, truncate};
use kasnak_core::{CmdKind, Command, GroupId, Hoop, HoopShape, Hooping, Point, Polyline, Rect};
use serde_json::{Map, Value, json};

/// Operations of `edit_hoopings`.
pub(crate) const HOOPING_OPS: &[&str] =
    &["auto", "add", "update", "remove", "clear", "repeat", "move_order", "plan"];
/// Extra field overlap of layouts on top of the split overlap (the app's `SPLIT_ROOM_MM`).
pub(crate) const SPLIT_ROOM_MM: f64 = 10.0;
/// Kept free inside the field edge by layouts (the app's `FIELD_MARGIN_MM`).
const FIELD_MARGIN_MM: f64 = 1.0;
/// Repeat count range (the app's `REPEAT_MIN` / `REPEAT_MAX`).
const REPEAT_RANGE: (f64, f64) = (2.0, 30.0);
/// Most hoopings a design may have from this tool.
const MAX_HOOPINGS: usize = 100;
/// Most stitch positions the auto layout looks at.
const MAX_LAYOUT_POINTS: usize = 20_000;

/// A cell of a layout: hoop centre and rotation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Cell {
    pub center: Point,
    pub rotation_deg: f64,
}

/// Usable rectangles of a hoop's field (the app's `usableTiles`).
pub(crate) fn usable_tiles(hoop: &Hoop, bw: f64, bh: f64, margin: f64) -> Vec<(f64, f64)> {
    let a = (hoop.width / 2.0 - margin).max(0.5);
    let b = (hoop.height / 2.0 - margin).max(0.5);
    if hoop.shape != HoopShape::Oval {
        return vec![(2.0 * a, 2.0 * b)];
    }
    let mut out: Vec<(f64, f64)> = Vec::new();
    let mut add = |t: f64| {
        let (w, h) = (2.0 * a * t.cos(), 2.0 * b * t.sin());
        if w > 1.0 && h > 1.0 && !out.iter().any(|o| (o.0 - w).abs() < 0.01 && (o.1 - h).abs() < 0.01) {
            out.push((w, h));
        }
    };
    add(std::f64::consts::FRAC_PI_4);
    for dim in [bh, bw] {
        if dim > 0.0 && dim < 2.0 * b {
            add(((dim + 0.01) / (2.0 * b)).min(1.0).asin());
        }
        if dim > 0.0 && dim < 2.0 * a {
            add(((dim + 0.01) / (2.0 * a)).min(1.0).acos());
        }
    }
    out
}

/// Tiles of size `tile` with overlap `ov` covering `len`: count and centre spacing (`gridAxis`).
pub(crate) fn grid_axis(len: f64, tile: f64, ov: f64) -> (usize, f64) {
    if len <= tile + 1e-9 {
        return (1, 0.0);
    }
    let o = ov.min(tile * 0.75);
    let n = ((len - o) / (tile - o) - 1e-9).ceil().max(2.0) as usize;
    (n, (len - tile) / (n as f64 - 1.0))
}

#[allow(clippy::too_many_arguments)]
fn mark_cells(
    points: &[Point],
    nx: usize,
    ny: usize,
    x0: f64,
    y0: f64,
    sx: f64,
    sy: f64,
    tw: f64,
    th: f64,
) -> Option<Vec<bool>> {
    if points.is_empty() {
        return None;
    }
    let mut used = vec![false; nx * ny];
    let range = |v: f64, v0: f64, step: f64, n: usize, half: f64| -> Option<(usize, usize)> {
        if n == 1 {
            return ((v - v0).abs() <= half + 1e-6).then_some((0, 0));
        }
        let lo = ((v - half - v0) / step - 1e-9).ceil().max(0.0);
        let hi = ((v + half - v0) / step + 1e-9).floor().min(n as f64 - 1.0);
        (lo <= hi).then_some((lo as usize, hi as usize))
    };
    for p in points {
        let Some((c0, c1)) = range(p.x, x0, sx, nx, tw / 2.0) else { continue };
        let Some((r0, r1)) = range(p.y, y0, sy, ny, th / 2.0) else { continue };
        for r in r0..=r1 {
            for k in c0..=c1 {
                used[r * nx + k] = true;
            }
        }
    }
    Some(used)
}

/// The fewest hoopings covering the design box (the app's `autoLayout`): a grid of hoop fields
/// overlapping by `overlap`, spread evenly, cells without stitches dropped, the hoop tried at 0°
/// and 90° (and rectangles inside oval hoops). Ties: no rotation, then more slack. Cells are row
/// by row from the top left. Returns the cells and the rotation used.
pub(crate) fn auto_layout(bx: Rect, points: &[Point], hoop: &Hoop, overlap: f64) -> (Vec<Cell>, f64) {
    let bw = (bx.max.x - bx.min.x).max(0.0);
    let bh = (bx.max.y - bx.min.y).max(0.0);
    let mut best: Option<(f64, Vec<Cell>, f64)> = None;
    for rot in [0.0, 90.0] {
        let turned = rot == 90.0;
        let tiles = if turned {
            usable_tiles(hoop, bh, bw, FIELD_MARGIN_MM)
        } else {
            usable_tiles(hoop, bw, bh, FIELD_MARGIN_MM)
        };
        for (w, h) in tiles {
            let (tw, th) = if turned { (h, w) } else { (w, h) };
            let (nx, sx) = grid_axis(bw, tw, overlap);
            let (ny, sy) = grid_axis(bh, th, overlap);
            let x0 = if nx == 1 { (bx.min.x + bx.max.x) / 2.0 } else { bx.min.x + tw / 2.0 };
            let y0 = if ny == 1 { (bx.min.y + bx.max.y) / 2.0 } else { bx.min.y + th / 2.0 };
            let used = mark_cells(points, nx, ny, x0, y0, sx, sy, tw, th);
            let mut cells = Vec::new();
            for r in 0..ny {
                for k in 0..nx {
                    if used.as_ref().is_none_or(|u| u[r * nx + k]) {
                        cells.push(Cell {
                            center: Point::new(x0 + k as f64 * sx, y0 + r as f64 * sy),
                            rotation_deg: rot,
                        });
                    }
                }
            }
            if cells.is_empty() {
                cells.push(Cell { center: bx.center(), rotation_deg: rot });
            }
            let ox = if nx > 1 { tw - sx } else { tw - bw };
            let oy = if ny > 1 { th - sy } else { th - bh };
            let score = cells.len() as f64 * 1e6 + if rot == 0.0 { 0.0 } else { 1e5 } - ox.min(oy);
            if best.as_ref().is_none_or(|b| score < b.0) {
                best = Some((score, cells, rot));
            }
        }
    }
    let (_, cells, rot) = best.unwrap_or((0.0, vec![Cell { center: bx.center(), rotation_deg: 0.0 }], 0.0));
    (cells, rot)
}

/// Where a new hooping goes (the app's `nextPlacement`).
fn next_placement(existing: &[Hooping], hoop: &Hoop, design_box: Option<Rect>, overlap: f64) -> Cell {
    let Some(last) = existing.last() else {
        return Cell { center: design_box.map(|b| b.center()).unwrap_or(Point::ZERO), rotation_deg: 0.0 };
    };
    let r = last.rotation_deg.to_radians();
    let d = ((last.hoop.width + hoop.width) / 2.0 - overlap).max(10.0);
    Cell {
        center: Point::new(last.center.x + r.cos() * d, last.center.y + r.sin() * d),
        rotation_deg: last.rotation_deg,
    }
}

/// The step that makes neighbouring fields overlap by `overlap` along `direction` (HO-11).
fn default_repeat_step(base: &Hooping, direction: &str, overlap: f64) -> f64 {
    let turned = (base.rotation_deg / 90.0).round().abs() as i64 % 2 == 1;
    let horizontal = matches!(direction, "right" | "left");
    let along = match (horizontal, turned) {
        (true, false) | (false, true) => base.hoop.width,
        _ => base.hoop.height,
    };
    (((along - overlap) * 10.0).round() / 10.0).max(10.0)
}

fn normalize_rotation(deg: f64) -> f64 {
    let mut d = deg % 360.0;
    if d <= -180.0 {
        d += 360.0;
    }
    if d > 180.0 {
        d -= 360.0;
    }
    if d.abs() < 1e-9 { 0.0 } else { d }
}

/// Placement rounded like the app (`roundPlacement`).
fn rounded(mut h: Hooping) -> Hooping {
    let r = |v: f64| (v * 100.0).round() / 100.0;
    h.center = Point::new(r(h.center.x), r(h.center.y));
    h.rotation_deg = r(normalize_rotation(h.rotation_deg));
    h
}

fn new_hooping(hoop: &Hoop, cell: Cell, name: String) -> Hooping {
    Hooping {
        id: GroupId::new_v4(),
        name,
        hoop: hoop.clone(),
        center: cell.center,
        rotation_deg: cell.rotation_deg,
    }
}

fn poly_bounds(polys: &[Polyline]) -> Rect {
    polys.iter().flat_map(|p| p.points.iter()).fold(Rect::EMPTY, |mut r, p| {
        r.include(*p);
        r
    })
}

fn hooping_name(h: &Hooping, i: usize) -> String {
    if h.name.trim().is_empty() { format!("Hooping {}", i + 1) } else { h.name.clone() }
}

impl Ctx<'_> {
    pub(crate) fn edit_hoopings(&mut self, args: &Map<String, Value>) -> Outcome {
        let op = crate::arrange::op_arg(args, HOOPING_OPS)?;
        let mut notes = Vec::new();
        let cur = self.design().hoopings.clone();
        let overlap = self.design().settings.hooping.overlap.max(0.0) + SPLIT_ROOM_MM;
        let (next, label): (Vec<Hooping>, String) = match op.as_str() {
            "plan" | "preview" | "list" => return Ok((self.hooping_plan_json()?, None)),
            "auto" | "auto_layout" | "split" => {
                let hoop = self.hoop_arg(args)?;
                let (bx, points) = self.layout_input()?;
                let (cells, rot) = auto_layout(bx, &points, &hoop, overlap);
                let n = cells.len();
                if rot != 0.0 {
                    notes.push("the hoop is turned 90° (needs fewer hoopings)".to_string());
                }
                let next = cells.into_iter().map(|c| new_hooping(&hoop, c, String::new())).collect();
                (next, format!("Auto layout ({n} hooping{})", if n == 1 { "" } else { "s" }))
            }
            "add" => {
                if cur.len() >= MAX_HOOPINGS {
                    return Err(format!("at most {MAX_HOOPINGS} hoopings"));
                }
                let hoop = self.hoop_arg(args)?;
                let bx = self.layout_input().ok().map(|(b, _)| b);
                let mut cell = next_placement(&cur, &hoop, bx, overlap);
                if let Some(c) = args.get("center").filter(|v| !v.is_null()) {
                    cell.center = point_arg(c).ok_or("center must be [x, y] in mm")?;
                }
                if let Some(v) = args.get("rotation_deg").filter(|v| !v.is_null()) {
                    cell.rotation_deg = coerce("rotation_deg", PKind::F(-360.0, 360.0), v, &mut notes)?
                        .as_f64()
                        .unwrap_or(0.0);
                }
                let name = name_arg(args)?.unwrap_or_default();
                let mut next = cur.clone();
                next.push(new_hooping(&hoop, cell, name));
                (next, "Add hooping".to_string())
            }
            "update" | "move" | "rotate" | "rename" | "set_hoop" => {
                let i = self.hooping_index(args, &cur)?;
                let mut h = cur[i].clone();
                let mut what = Vec::new();
                if let Some(c) = args.get("center").filter(|v| !v.is_null()) {
                    h.center = point_arg(c).ok_or("center must be [x, y] in mm")?;
                    what.push("Move hooping");
                }
                let dx = args.get("dx").and_then(number).unwrap_or(0.0);
                let dy = args.get("dy").and_then(number).unwrap_or(0.0);
                if dx != 0.0 || dy != 0.0 {
                    h.center = Point::new(h.center.x + dx, h.center.y + dy);
                    what.push("Move hooping");
                }
                if let Some(v) = args.get("rotation_deg").filter(|v| !v.is_null()) {
                    h.rotation_deg = coerce("rotation_deg", PKind::F(-360.0, 360.0), v, &mut notes)?
                        .as_f64()
                        .unwrap_or(0.0);
                    what.push("Turn hooping");
                }
                if args.get("hoop").is_some_and(|v| !v.is_null()) {
                    h.hoop = self.hoop_arg(args)?;
                    what.push("Change the hooping’s hoop");
                }
                if let Some(n) = name_arg(args)? {
                    h.name = n;
                    what.push("Rename hooping");
                }
                if what.is_empty() {
                    return Err("update needs center, dx / dy, rotation_deg, hoop or name".into());
                }
                what.dedup();
                let label = if what.len() == 1 { what[0].to_string() } else { "Change hooping".to_string() };
                let mut next = cur.clone();
                next[i] = h;
                (next, label)
            }
            "remove" | "delete" => {
                let i = self.hooping_index(args, &cur)?;
                let mut next = cur.clone();
                next.remove(i);
                (next, "Remove hooping".to_string())
            }
            "clear" | "one_hoop" => (Vec::new(), "Back to one hoop".to_string()),
            "move_order" | "order" => {
                let i = self.hooping_index(args, &cur)?;
                let to = args
                    .get("to")
                    .and_then(number)
                    .filter(|n| *n >= 1.0 && n.fract() == 0.0 && (*n as usize) <= cur.len())
                    .ok_or_else(|| format!("to must be the new position 1–{}", cur.len()))?
                    as usize;
                let mut next = cur.clone();
                let h = next.remove(i);
                next.insert(to - 1, h);
                (next, "Change hooping order".to_string())
            }
            "repeat" => {
                let count = args
                    .get("count")
                    .map(|v| coerce("count", PKind::F(REPEAT_RANGE.0, REPEAT_RANGE.1), v, &mut notes))
                    .transpose()?;
                let count = count.and_then(|v| v.as_f64()).unwrap_or(3.0).round() as usize;
                let direction = match args
                    .get("direction")
                    .and_then(Value::as_str)
                    .map(|s| s.trim().to_ascii_lowercase())
                {
                    None => "right".to_string(),
                    Some(d) if matches!(d.as_str(), "right" | "down" | "left" | "up") => d,
                    Some(d) => return Err(format!("direction must be right, down, left or up (got {d})")),
                };
                let base = if cur.is_empty() {
                    let hoop = self.hoop_arg(args)?;
                    let bx = self.layout_input().ok().map(|(b, _)| b);
                    // Start at the left / top end of the design so the repeat runs along it.
                    let center = match bx {
                        Some(b) => Point::new(b.min.x + hoop.width / 2.0, (b.min.y + b.max.y) / 2.0),
                        None => Point::ZERO,
                    };
                    new_hooping(&hoop, Cell { center, rotation_deg: 0.0 }, String::new())
                } else {
                    let i = if args.get("hooping").is_some() { self.hooping_index(args, &cur)? } else { 0 };
                    cur[i].clone()
                };
                let step = match args.get("step").filter(|v| !v.is_null()) {
                    Some(v) => {
                        coerce("step", PKind::F(1.0, 2000.0), v, &mut notes)?.as_f64().unwrap_or(100.0)
                    }
                    None => default_repeat_step(&base, &direction, overlap),
                };
                let (vx, vy) = match direction.as_str() {
                    "right" => (step, 0.0),
                    "left" => (-step, 0.0),
                    "down" => (0.0, step),
                    _ => (0.0, -step),
                };
                let next: Vec<Hooping> = (0..count)
                    .map(|i| Hooping {
                        id: if i == 0 { base.id } else { GroupId::new_v4() },
                        name: if i == 0 { base.name.clone() } else { String::new() },
                        hoop: base.hoop.clone(),
                        center: Point::new(base.center.x + vx * i as f64, base.center.y + vy * i as f64),
                        rotation_deg: base.rotation_deg,
                    })
                    .collect();
                (next, format!("Repeat ({count} hoopings)"))
            }
            other => return Err(format!("unknown op '{other}'. Use one of: {}", HOOPING_OPS.join(", "))),
        };
        let next: Vec<Hooping> = next.into_iter().map(rounded).collect();
        if next == cur {
            return Ok((json!({"ok": true, "message": "nothing changed", "notes": notes}), None));
        }
        if next.len() > MAX_HOOPINGS {
            return Err(format!("at most {MAX_HOOPINGS} hoopings"));
        }
        // Labels with a count or "one hoop" say it all; the others get the new total.
        let change = if label.ends_with(')') || next.is_empty() {
            label.clone()
        } else {
            format!("{label} ({} hooping{})", next.len(), if next.len() == 1 { "" } else { "s" })
        };
        self.commit_labeled(vec![Command::SetHoopings { hoopings: next }], vec![change.clone()], label)?;
        let mut out = self.hooping_plan_json()?;
        out["ok"] = json!(true);
        out["changed"] = json!([change]);
        out["notes"] = json!(notes);
        Ok((out, None))
    }

    /// The hoop of `hoop` (a hoop id / name of the machine or the design's custom hoop), else
    /// the design's hoop, else 100 × 100 mm (the app's `hoopForNew`).
    fn hoop_arg(&self, args: &Map<String, Value>) -> Result<Hoop, String> {
        let settings = &self.design().settings;
        match args.get("hoop").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()) {
            Some(h) => crate::settings::find_hoop(settings, h),
            None => {
                Ok(current_hoop(settings)
                    .unwrap_or_else(|| Hoop::new("default", "100 × 100 mm", 100.0, 100.0)))
            }
        }
    }

    /// `hooping`: number (1 = sewn first) or name.
    fn hooping_index(&self, args: &Map<String, Value>, cur: &[Hooping]) -> Result<usize, String> {
        if cur.is_empty() {
            return Err("the design has no hoopings (op auto or add makes them)".into());
        }
        let v =
            args.get("hooping").ok_or_else(|| format!("hooping is required (1–{} or a name)", cur.len()))?;
        if let Some(n) = number(v)
            && n >= 1.0
            && n.fract() == 0.0
            && (n as usize) <= cur.len()
        {
            return Ok(n as usize - 1);
        }
        if let Some(s) = v.as_str() {
            let t = s.trim();
            if let Some(i) =
                cur.iter().enumerate().position(|(i, h)| hooping_name(h, i).eq_ignore_ascii_case(t))
            {
                return Ok(i);
            }
        }
        Err(format!("hooping must be 1–{} or a hooping name", cur.len()))
    }

    /// The design box (visible, stitched objects) and stitch positions inside the objects' boxes.
    fn layout_input(&mut self) -> Result<(Rect, Vec<Point>), String> {
        let d = self.design().clone();
        let bounds = self.engine.object_bounds().map_err(|e| error_text(&e))?;
        let rects: Vec<Rect> = bounds
            .into_iter()
            .filter(|(id, r)| !r.is_empty() && d.object(*id).is_some_and(|o| o.visible && !o.guide))
            .map(|(_, r)| r)
            .collect();
        let bx = rects.iter().fold(Rect::EMPTY, |a, r| a.union(r));
        if bx.is_empty() {
            return Err("the design has nothing to sew".into());
        }
        let pattern = self.engine.stitch_pattern().map_err(|e| error_text(&e))?;
        let stitches = pattern.commands.iter().filter(|c| c.kind == CmdKind::Stitch).count();
        let every = stitches.div_ceil(MAX_LAYOUT_POINTS).max(1);
        let points = pattern
            .commands
            .iter()
            .filter(|c| c.kind == CmdKind::Stitch)
            .step_by(every)
            .map(|c| c.pos())
            .filter(|p| {
                rects.iter().any(|r| {
                    p.x >= r.min.x - 0.5
                        && p.x <= r.max.x + 0.5
                        && p.y >= r.min.y - 0.5
                        && p.y <= r.max.y + 0.5
                })
            })
            .collect();
        Ok((bx, points))
    }

    /// The hoopings with the engine's plan (`hooping_plan`).
    pub(crate) fn hooping_plan_json(&mut self) -> Result<Value, String> {
        let d = self.design().clone();
        if d.hoopings.is_empty() {
            let hoop = current_hoop(&d.settings).map(|h| hoop_text(&h)).unwrap_or_else(|| "none".into());
            return Ok(
                json!({"hoopings": [], "message": format!("one hooping (the design's hoop: {hoop}); op auto splits a large design")}),
            );
        }
        let plan = self
            .engine
            .hooping_plan()
            .map_err(|e| format!("could not plan the hoopings: {}", error_text(&e)))?;
        let list: Vec<Value> = d
            .hoopings
            .iter()
            .enumerate()
            .map(|(i, h)| {
                let s = plan.hoopings.iter().find(|x| x.id == h.id);
                let mut v = json!({
                    "n": i + 1,
                    "name": hooping_name(h, i),
                    "hoop": hoop_text(&h.hoop),
                    "center": [round2(h.center.x), round2(h.center.y)],
                    "rotation_deg": round2(h.rotation_deg),
                    "stitches": s.map_or(0, |s| s.stitch_count),
                    "colors": s.map_or(0, |s| s.color_count),
                });
                if let Some(s) = s.filter(|s| !s.outlines.is_empty()) {
                    v["parts_bounds"] = bounds_json(&poly_bounds(&s.outlines));
                }
                v
            })
            .collect();
        let uncovered = poly_bounds(&plan.uncovered);
        let mut out = json!({
            "hoopings": list,
            "overlap_mm": fmt_num(d.settings.hooping.overlap),
            "uncovered_areas": plan.uncovered.len(),
            "warnings": plan.warnings.iter().take(20).map(|w| json!({"code": w.code, "message": truncate(&w.message, 200)})).collect::<Vec<_>>(),
        });
        if !plan.uncovered.is_empty() {
            out["uncovered_bounds"] = bounds_json(&uncovered);
            out["hint"] = json!(
                "parts of the design lie outside every hooping: add or move a hooping (export needs full coverage)"
            );
        }
        Ok(out)
    }
}

fn name_arg(args: &Map<String, Value>) -> Result<Option<String>, String> {
    match args.get("name") {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(truncate(s.trim(), 60))),
        Some(_) => Err("name must be a string".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Rect {
        Rect::new(Point::new(x0, y0), Point::new(x1, y1))
    }

    #[test]
    fn auto_layout_matches_the_app() {
        // A tall design 90 × 380 in a 200 × 100 hoop: turned 90° needs 2 hoopings.
        let hoop = Hoop::new("w", "w", 200.0, 100.0);
        let (cells, rot) = auto_layout(rect(0.0, 0.0, 90.0, 380.0), &[], &hoop, 12.0);
        assert_eq!((cells.len(), rot), (2, 90.0));
        // An L-shaped design in a 100 × 100 hoop: 16 cells without points, 7 with.
        let hoop = Hoop::new("h", "h", 100.0, 100.0);
        let bx = rect(0.0, 0.0, 280.0, 280.0);
        let mut pts = Vec::new();
        let mut v = 0.0;
        while v <= 280.0 {
            pts.push(Point::new(5.0, v));
            pts.push(Point::new(v, 275.0));
            v += 2.0;
        }
        assert_eq!(auto_layout(bx, &[], &hoop, 12.0).0.len(), 16);
        assert_eq!(auto_layout(bx, &pts, &hoop, 12.0).0.len(), 7);
        // Oval hoops: a strip as tall as the design is one of the tiles.
        let oval = Hoop { shape: HoopShape::Oval, ..Hoop::new("o", "o", 200.0, 140.0) };
        assert!(usable_tiles(&oval, 400.0, 40.0, FIELD_MARGIN_MM).iter().any(|t| (t.1 - 40.0).abs() < 0.1));
        let base = Hooping {
            id: GroupId::new_v4(),
            name: String::new(),
            hoop: Hoop::new("x", "x", 100.0, 100.0),
            center: Point::ZERO,
            rotation_deg: 0.0,
        };
        assert_eq!(default_repeat_step(&base, "right", 12.0), 88.0);
    }
}
