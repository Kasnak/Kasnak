//! True-size placement print (OU-07, HO-06): the stitches at exactly 1:1 with the hoop centre
//! cross, hoop outline and template grid, alignment marks and a check ruler; tiled over several
//! sheets with shaded overlap bands and registration marks when larger than the paper.
//!
//! Geometry: 1 design mm = 72 / 25.4 pt on paper. The stitches are one form XObject in design
//! millimetres, drawn on every sheet with the matrix `[k 0 0 −k e f]` (k = 72 / 25.4) and
//! clipped to the sheet's drawing area.

use crate::Input;
use crate::font::Weight;
use crate::i18n::fill;
use crate::layout::{ACCENT, Ctx, FAINT, INK, MUTED, RULE, SMALL};
use crate::pdf::{Color, PT, Stroke, Style};
use crate::types::Units;
use kasnak_core::{CmdKind, HoopShape, Point, Rect, Result, StitchPattern};
use pdf_writer::Content;
use pdf_writer::types::{LineCapStyle, LineJoinStyle};

/// Sheet margin on every side.
const MARGIN: f64 = 10.0;
/// Header band (title, print instructions).
const HEADER: f64 = 14.0;
/// Band above the footer for the check ruler.
const RULER_BAND: f64 = 17.0;
/// Space of the standard footer (page numbers).
const FOOTER: f64 = 15.0;
/// Overlap between neighbouring tiles.
pub(crate) const OVERLAP: f64 = 12.0;
/// Arm length of the hoop centre cross.
const CROSS: f64 = 14.0;

const OVERLAP_FILL: Color = Color::hex(0xe9edf2);
const GRID: Color = Color::hex(0xdfe4ea);
const GRID_AXIS: Color = Color::hex(0xb5bdc8);

/// The tiling of a placement print.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Tiling {
    /// Sheet size (mm), already in the chosen orientation.
    pub(crate) sheet: (f64, f64),
    /// Drawing area on each sheet: x, y, w, h (mm).
    pub(crate) area: (f64, f64, f64, f64),
    pub(crate) cols: usize,
    pub(crate) rows: usize,
    /// Design coordinates of the top-left corner of tile (0, 0).
    pub(crate) start: (f64, f64),
    /// Distance between tile origins (area − overlap).
    pub(crate) step: (f64, f64),
}

impl Tiling {
    /// Design rectangle shown on tile (row, col): x0, y0, x1, y1.
    pub(crate) fn tile(&self, row: usize, col: usize) -> (f64, f64, f64, f64) {
        let x0 = self.start.0 + col as f64 * self.step.0;
        let y0 = self.start.1 + row as f64 * self.step.1;
        (x0, y0, x0 + self.area.2, y0 + self.area.3)
    }

    /// Sheet position (mm) of the design origin on tile (row, col).
    pub(crate) fn origin_on_sheet(&self, row: usize, col: usize) -> (f64, f64) {
        let (x0, y0, _, _) = self.tile(row, col);
        (self.area.0 - x0, self.area.1 - y0)
    }

    pub(crate) fn count(&self) -> usize {
        self.cols * self.rows
    }
}

fn tiles_along(extent: f64, area: f64) -> usize {
    if extent <= area { 1 } else { ((extent - area) / (area - OVERLAP)).ceil() as usize + 1 }
}

/// Choose the orientation with the fewest sheets (portrait on a tie) and centre the content.
pub(crate) fn tiling(page: (f64, f64), extent: Rect) -> Tiling {
    let plan = |sheet: (f64, f64)| {
        let top = MARGIN + HEADER;
        let area = (MARGIN, top, sheet.0 - 2.0 * MARGIN, sheet.1 - top - RULER_BAND - FOOTER);
        let (ew, eh) = (extent.width(), extent.height());
        let cols = tiles_along(ew, area.2);
        let rows = tiles_along(eh, area.3);
        let step = (area.2 - OVERLAP, area.3 - OVERLAP);
        // Centre: the tiles cover more than the extent; split the excess evenly.
        let covered = (area.2 + (cols - 1) as f64 * step.0, area.3 + (rows - 1) as f64 * step.1);
        let start = (extent.min.x - (covered.0 - ew) / 2.0, extent.min.y - (covered.1 - eh) / 2.0);
        Tiling { sheet, area, cols, rows, start, step }
    };
    let portrait = plan(page);
    let landscape = plan((page.1, page.0));
    if landscape.count() < portrait.count() { landscape } else { portrait }
}

/// Tile name: row letter + column number ("A1", "B3").
fn tile_name(row: usize, col: usize) -> String {
    let mut r = String::new();
    let mut n = row;
    loop {
        r.insert(0, char::from(b'A' + (n % 26) as u8));
        if n < 26 {
            break;
        }
        n = n / 26 - 1;
    }
    format!("{r}{}", col + 1)
}

/// Stitch lines as form XObject content in design mm (Y down; the placing matrix flips it).
fn stitch_form(pattern: &StitchPattern) -> Content {
    let mut c = Content::new();
    c.set_line_cap(LineCapStyle::RoundCap);
    c.set_line_join(LineJoinStyle::RoundJoin);
    c.set_line_width(0.16);
    let r = |v: f64| ((v * 100.0).round() / 100.0) as f32;
    let color = |block: usize| {
        let t = pattern.threads.get(block).map(|t| Color::rgb(t.color)).unwrap_or(INK);
        // Very light threads would vanish on paper: darken them, keeping the hue.
        let y = t.luma();
        if y > 0.7 { Color(t.0 * 0.7 / y, t.1 * 0.7 / y, t.2 * 0.7 / y) } else { t }
    };
    let mut block = 0usize;
    let mut pen: Option<(f32, f32)> = None;
    let mut open = false;
    let mut segments = 0usize;
    let flush = |c: &mut Content, open: &mut bool, segments: &mut usize| {
        if *open && *segments > 0 {
            c.stroke();
        } else if *open {
            c.end_path();
        }
        *open = false;
        *segments = 0;
    };
    let set = |c: &mut Content, col: Color| {
        c.set_stroke_rgb(col.0, col.1, col.2);
    };
    set(&mut c, color(0));
    let valid = |x: f64, y: f64| x.is_finite() && y.is_finite() && x.abs() <= 10_000.0 && y.abs() <= 10_000.0;
    let mut jumped = false;
    for cmd in &pattern.commands {
        match cmd.kind {
            CmdKind::Stitch if valid(cmd.x, cmd.y) => {
                let p = (r(cmd.x), r(cmd.y));
                match pen {
                    Some(q) if !jumped => {
                        if !open {
                            c.move_to(q.0, q.1);
                            open = true;
                        }
                        if q != p {
                            c.line_to(p.0, p.1);
                            segments += 1;
                        }
                    }
                    _ => {
                        flush(&mut c, &mut open, &mut segments);
                    }
                }
                jumped = false;
                pen = Some(p);
            }
            CmdKind::Stitch => {
                flush(&mut c, &mut open, &mut segments);
                pen = None;
            }
            CmdKind::Jump => {
                flush(&mut c, &mut open, &mut segments);
                jumped = true;
            }
            CmdKind::Trim => {
                flush(&mut c, &mut open, &mut segments);
                pen = None;
            }
            CmdKind::ColorChange => {
                flush(&mut c, &mut open, &mut segments);
                pen = None;
                block += 1;
                set(&mut c, color(block));
            }
            CmdKind::Stop => {}
            CmdKind::End => break,
        }
        // Keep paths reasonably short for viewers.
        if segments >= 2000 {
            c.stroke();
            open = false;
            segments = 0;
        }
    }
    flush(&mut c, &mut open, &mut segments);
    c
}

/// Bounds of what the print must show (design coordinates).
fn extent(input: &Input, needle: Rect) -> Rect {
    let mut e = Rect::EMPTY;
    if !needle.is_empty() {
        e.include(Point::new(needle.min.x - 4.0, needle.min.y - 9.0));
        e.include(Point::new(needle.max.x + 4.0, needle.max.y + 4.0));
    }
    e.include(Point::new(-CROSS - 3.0, -CROSS - 3.0));
    e.include(Point::new(CROSS + 3.0, CROSS + 3.0));
    if input.show.hoop
        && let Some(h) = &input.stats.hoop
        && h.width.is_finite()
        && h.height.is_finite()
        && h.width > 0.0
        && h.height > 0.0
    {
        e.include(Point::new(-h.width / 2.0 - 7.0, -h.height / 2.0 - 7.0));
        e.include(Point::new(h.width / 2.0 + 7.0, h.height / 2.0 + 12.0));
    }
    e
}

pub(crate) fn draw(ctx: &mut Ctx, input: &Input) -> Result<()> {
    let l = ctx.l;
    let needle = kasnak_render::needle_bounds(input.pattern);
    let ext = extent(input, needle);
    let t = tiling((ctx.page_w, ctx.page_h), ext);
    // Footers are drawn by `Ctx::finish` with the sheet's own width.
    ctx.page_w = t.sheet.0;
    ctx.page_h = t.sheet.1;

    let form = if input.show.picture && !needle.is_empty() {
        let bbox = [needle.min.x - 1.0, needle.min.y - 1.0, needle.max.x + 1.0, needle.max.y + 1.0];
        Some(ctx.w.add_form(stitch_form(&input.colored), bbox))
    } else {
        None
    };
    let (ax, ay, aw, ah) = t.area;
    let hoop = input
        .show
        .hoop
        .then_some(input.stats.hoop.as_ref())
        .flatten()
        .filter(|h| h.width > 0.0 && h.height > 0.0);
    let (grid_step, grid_label) = match ctx.f.units {
        Units::Mm => (10.0, "10 mm".to_string()),
        Units::Inch => (12.7, format!("{} in", ctx.f.dec(0.5, 1))),
    };

    for row in 0..t.rows {
        for col in 0..t.cols {
            ctx.w.add_page(t.sheet.0, t.sheet.1);
            let (ox, oy) = t.origin_on_sheet(row, col);
            let at = |x: f64, y: f64| (ox + x, oy + y);
            let (tx0, ty0, tx1, ty1) = t.tile(row, col);

            // ----- header ------------------------------------------------------------------
            let name = input.name();
            let mut head =
                format!("{}  ·  {}", l.placement, ctx.f.size(input.stats.width_mm, input.stats.height_mm));
            if !name.is_empty() {
                head = format!("{name}  ·  {head}");
            }
            let head = ctx.w.fit(Style::new(10.0, Weight::Bold, INK), &head, t.sheet.0 - 2.0 * MARGIN);
            ctx.w.text(MARGIN, MARGIN + 4.0, Style::new(10.0, Weight::Bold, INK), &head);
            ctx.w.text(MARGIN, MARGIN + 9.5, Style::new(8.0, Weight::Bold, ACCENT), l.print_100);

            // ----- drawing area ------------------------------------------------------------
            ctx.w.clip_rect(ax, ay, aw, ah);
            // Overlap bands shared with the neighbouring sheets.
            if col > 0 {
                ctx.w.rect(ax, ay, OVERLAP, ah, Some(OVERLAP_FILL), None);
            }
            if col + 1 < t.cols {
                ctx.w.rect(ax + aw - OVERLAP, ay, OVERLAP, ah, Some(OVERLAP_FILL), None);
            }
            if row > 0 {
                ctx.w.rect(ax, ay, aw, OVERLAP, Some(OVERLAP_FILL), None);
            }
            if row + 1 < t.rows {
                ctx.w.rect(ax, ay + ah - OVERLAP, aw, OVERLAP, Some(OVERLAP_FILL), None);
            }

            // Hoop template grid and outline (HO-06).
            if let Some(h) = hoop {
                let (hw, hh) = (h.width / 2.0, h.height / 2.0);
                let oval = h.shape == HoopShape::Oval;
                let n_x = (hw / grid_step).floor() as i64;
                let n_y = (hh / grid_step).floor() as i64;
                for i in -n_x..=n_x {
                    let x = i as f64 * grid_step;
                    let half = if oval { hh * (1.0 - (x / hw).powi(2)).max(0.0).sqrt() } else { hh };
                    let (a, b) = (at(x, -half), at(x, half));
                    let s = if i == 0 { Stroke::new(GRID_AXIS, 0.25) } else { Stroke::new(GRID, 0.15) };
                    ctx.w.line(a.0, a.1, b.0, b.1, s);
                }
                for j in -n_y..=n_y {
                    let y = j as f64 * grid_step;
                    let half = if oval { hw * (1.0 - (y / hh).powi(2)).max(0.0).sqrt() } else { hw };
                    let (a, b) = (at(-half, y), at(half, y));
                    let s = if j == 0 { Stroke::new(GRID_AXIS, 0.25) } else { Stroke::new(GRID, 0.15) };
                    ctx.w.line(a.0, a.1, b.0, b.1, s);
                }
                let outline = Stroke::dashed(MUTED, 0.35, 3.0, 1.5);
                let (c0, c1) = (at(-hw, -hh), at(hw, hh));
                if oval {
                    let c = at(0.0, 0.0);
                    ctx.w.ellipse(c.0, c.1, hw, hh, None, Some(outline));
                } else {
                    ctx.w.rect(c0.0, c0.1, c1.0 - c0.0, c1.1 - c0.1, None, Some(outline));
                }
                // Alignment marks on the centre lines at the hoop edge (where hoops and their
                // plastic templates have their notches).
                let mark = Stroke::new(INK, 0.4);
                for (x, y, dx, dy) in
                    [(0.0, -hh, 0.0, -1.0), (0.0, hh, 0.0, 1.0), (-hw, 0.0, -1.0, 0.0), (hw, 0.0, 1.0, 0.0)]
                {
                    let a = at(x - dx * 2.0, y - dy * 2.0);
                    let b = at(x + dx * 5.0, y + dy * 5.0);
                    ctx.w.line(a.0, a.1, b.0, b.1, mark);
                    let tri = [
                        at(x + dx * 5.0 + dy * 1.6, y + dy * 5.0 + dx * 1.6),
                        at(x + dx * 5.0 - dy * 1.6, y + dy * 5.0 - dx * 1.6),
                        at(x + dx * 2.2, y + dy * 2.2),
                    ];
                    ctx.w.polyline(&tri, true, Some(INK), None);
                }
                let label = format!(
                    "{} {} · {}",
                    l.hoop_outline,
                    ctx.f.size(h.width, h.height),
                    fill(l.grid, &[("g", &grid_label)])
                );
                let p = at(-hw, hh + 10.0);
                label_on_white(ctx, p.0, p.1, SMALL, &label);
            }

            // Stitches at 1:1.
            if let Some(form) = form {
                let h = t.sheet.1;
                ctx.w.form(form, [PT, 0.0, 0.0, -PT, ox * PT, (h - oy) * PT]);
            }

            // Guide objects (D-54): printed, never stitched.
            if input.show.guides {
                let stroke = Stroke::dashed(Color::hex(0x374151), 0.25, 1.6, 1.0);
                for g in &input.stats.guides {
                    if g.points.len() < 2 || !g.points.iter().all(|p| p.is_finite()) {
                        continue;
                    }
                    let pts: Vec<(f64, f64)> = g.points.iter().map(|p| at(p.x, p.y)).collect();
                    ctx.w.polyline(&pts, g.closed, None, Some(stroke));
                }
            }

            // Design bounds with its size, design centre and "top" marker.
            if !needle.is_empty() {
                let (b0, b1) = (at(needle.min.x, needle.min.y), at(needle.max.x, needle.max.y));
                ctx.w.rect(
                    b0.0,
                    b0.1,
                    b1.0 - b0.0,
                    b1.1 - b0.1,
                    None,
                    Some(Stroke::dashed(FAINT, 0.2, 1.2, 1.2)),
                );
                let size = ctx.f.size(needle.width(), needle.height());
                ctx.w.text(b0.0, b0.1 - 1.4, SMALL, &size);
                let c = needle.center();
                if c.x.hypot(c.y) > 1.0 {
                    let p = at(c.x, c.y);
                    let s = Stroke::new(MUTED, 0.25);
                    ctx.w.line(p.0 - 5.0, p.1, p.0 + 5.0, p.1, s);
                    ctx.w.line(p.0, p.1 - 5.0, p.0, p.1 + 5.0, s);
                    label_on_white(ctx, p.0 + 1.2, p.1 + 3.6, SMALL, l.design_centre);
                }
                // "Top" arrow above the design.
                let top = at(c.x, needle.min.y - 3.0);
                ctx.w.polyline(
                    &[(top.0 - 1.8, top.1 - 1.0), (top.0 + 1.8, top.1 - 1.0), (top.0, top.1 - 3.6)],
                    true,
                    Some(ACCENT),
                    None,
                );
                ctx.w.text(top.0 + 2.6, top.1 - 1.0, Style::new(7.0, Weight::Bold, ACCENT), l.top_marker);
            }

            // Hoop centre cross (the machine's reference point).
            let o = at(0.0, 0.0);
            let s = Stroke::new(ACCENT, 0.35);
            ctx.w.line(o.0 - CROSS, o.1, o.0 + CROSS, o.1, s);
            ctx.w.line(o.0, o.1 - CROSS, o.0, o.1 + CROSS, s);
            ctx.w.ellipse(o.0, o.1, 2.2, 2.2, None, Some(s));
            label_on_white(ctx, o.0 + 2.8, o.1 - 2.8, Style::new(7.0, Weight::Bold, ACCENT), l.hoop_centre);

            // Registration marks inside the overlap bands.
            if t.count() > 1 {
                let marks = registration_marks(&t);
                for (mx, my) in marks {
                    if mx >= tx0 && mx <= tx1 && my >= ty0 && my <= ty1 {
                        let p = at(mx, my);
                        let s = Stroke::new(INK, 0.25);
                        ctx.w.ellipse(p.0, p.1, 2.8, 2.8, None, Some(s));
                        ctx.w.line(p.0 - 4.5, p.1, p.0 + 4.5, p.1, s);
                        ctx.w.line(p.0, p.1 - 4.5, p.0, p.1 + 4.5, s);
                    }
                }
            }
            ctx.w.restore();
            ctx.w.rect(ax, ay, aw, ah, None, Some(Stroke::new(RULE, 0.2)));

            // ----- ruler and tile label --------------------------------------------------------
            let ry = ay + ah + 3.5;
            ruler(ctx, MARGIN, ry, t.count() > 1);
            if t.count() > 1 {
                let label = format!(
                    "{} · {}",
                    fill(l.tile, &[("t", &tile_name(row, col))]),
                    fill(
                        l.tile_row_col,
                        &[
                            ("r", &(row + 1).to_string()),
                            ("rs", &t.rows.to_string()),
                            ("c", &(col + 1).to_string()),
                            ("cs", &t.cols.to_string()),
                        ]
                    )
                );
                let right = t.sheet.0 - MARGIN;
                ctx.w.text_right(right, ry + 3.0, Style::new(8.5, Weight::Bold, INK), &label);
                let hint = ctx.w.fit(SMALL, l.overlap_hint, t.sheet.0 - 2.0 * MARGIN - 70.0);
                ctx.w.text_right(right, ry + 7.5, SMALL, &hint);
                let lw = ctx.w.text_width(Style::new(8.5, Weight::Bold, INK), &label);
                minimap(ctx, &t, row, col, right - lw - 3.0, ry - 1.5);
            }
        }
    }
    Ok(())
}

/// Design positions of registration marks: in the middle of every overlap band, at the centre
/// of each tile row / column, plus every band crossing.
pub(crate) fn registration_marks(t: &Tiling) -> Vec<(f64, f64)> {
    let mut out = Vec::new();
    for c in 0..t.cols.saturating_sub(1) {
        let x = t.tile(0, c).2 - OVERLAP / 2.0;
        for r in 0..t.rows {
            let (_, y0, _, y1) = t.tile(r, c);
            out.push((x, (y0 + y1) / 2.0));
        }
        for r in 0..t.rows.saturating_sub(1) {
            out.push((x, t.tile(r, 0).3 - OVERLAP / 2.0));
        }
    }
    for r in 0..t.rows.saturating_sub(1) {
        let y = t.tile(r, 0).3 - OVERLAP / 2.0;
        for c in 0..t.cols {
            let (x0, _, x1, _) = t.tile(r, c);
            out.push(((x0 + x1) / 2.0, y));
        }
    }
    out
}

/// Ruler of exactly 50 mm (mm units) or 2 in (inch units) with the check text.
fn ruler(ctx: &mut Ctx, x: f64, y: f64, below: bool) {
    let (len, minor, every_label, unit) = match ctx.f.units {
        Units::Mm => (50.0_f64, 1.0_f64, 10, "mm"),
        Units::Inch => (50.8, 25.4 / 8.0, 8, "in"),
    };
    let ticks = (len / minor).round() as usize;
    let s = Stroke::new(INK, 0.2);
    ctx.w.line(x, y + 5.0, x + len, y + 5.0, Stroke::new(INK, 0.3));
    for i in 0..=ticks {
        let tx = x + i as f64 * minor;
        let h = if i % every_label == 0 {
            3.4
        } else if i % (every_label / 2) == 0 {
            2.4
        } else {
            1.4
        };
        ctx.w.line(tx, y + 5.0 - h, tx, y + 5.0, s);
        if i % every_label == 0 {
            let v = match ctx.f.units {
                Units::Mm => (i as f64 * minor).round().to_string(),
                Units::Inch => (i / every_label).to_string(),
            };
            ctx.w.text_center(tx, y + 8.6, Style::new(6.5, Weight::Regular, MUTED), &v);
        }
    }
    ctx.w.text(x + len + 2.0, y + 8.6, Style::new(6.5, Weight::Regular, MUTED), unit);
    let what = match ctx.f.units {
        Units::Mm => "50 mm".to_string(),
        Units::Inch => "2 in".to_string(),
    };
    let text = fill(ctx.l.check_ruler, &[("len", &what)]);
    let style = Style::new(7.5, Weight::Bold, INK);
    if below {
        let text = ctx.w.fit(style, &text, 110.0);
        ctx.w.text(x, y + 12.6, style, &text);
    } else {
        let text = ctx.w.fit(style, &text, 120.0);
        ctx.w.text(x + len + 8.0, y + 4.8, style, &text);
    }
}

/// Text with a white backing so it stays readable over stitches and grid lines.
fn label_on_white(ctx: &mut Ctx, x: f64, y: f64, style: Style, s: &str) {
    let w = ctx.w.text_width(style, s);
    let h = style.size / PT;
    ctx.w.round_rect(x - 0.8, y - h * 0.82, w + 1.6, h * 1.08, 0.6, Some(Color::hex(0xffffff)), None);
    ctx.w.text(x, y, style, s);
}

/// Small map of the sheets with the current one highlighted.
fn minimap(ctx: &mut Ctx, t: &Tiling, row: usize, col: usize, right: f64, y: f64) {
    let cell = (6.0 / t.rows as f64).min(14.0 / t.cols as f64).clamp(1.0, 3.0);
    let x0 = right - cell * t.cols as f64;
    for r in 0..t.rows {
        for c in 0..t.cols {
            let fill = if (r, c) == (row, col) { Some(ACCENT) } else { None };
            ctx.w.rect(
                x0 + c as f64 * cell,
                y + r as f64 * cell,
                cell,
                cell,
                fill,
                Some(Stroke::new(MUTED, 0.15)),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Rect {
        let mut r = Rect::EMPTY;
        r.include(Point::new(x0, y0));
        r.include(Point::new(x1, y1));
        r
    }

    #[test]
    fn small_designs_fit_one_portrait_sheet() {
        let t = tiling((210.0, 297.0), rect(-50.0, -40.0, 50.0, 40.0));
        assert_eq!((t.cols, t.rows, t.sheet), (1, 1, (210.0, 297.0)));
        // The content is centred in the drawing area.
        let (ox, oy) = t.origin_on_sheet(0, 0);
        assert!((ox - (t.area.0 + t.area.2 / 2.0)).abs() < 1e-9);
        assert!((oy - (t.area.1 + t.area.3 / 2.0)).abs() < 1e-9);
    }

    #[test]
    fn wide_designs_turn_the_sheet_or_tile() {
        // 250 mm wide, 100 mm high: two portrait sheets, but one landscape sheet (277 mm wide).
        let t = tiling((210.0, 297.0), rect(-125.0, -50.0, 125.0, 50.0));
        assert_eq!(t.count(), 1, "landscape area {:?}", t.area);
        assert_eq!(t.sheet, (297.0, 210.0));
        let big = tiling((210.0, 297.0), rect(-200.0, -150.0, 200.0, 150.0));
        assert!(big.count() > 2);
        // Every point of the extent is on some tile, and neighbours overlap by OVERLAP.
        let (a, b) = (big.tile(0, 0), big.tile(0, 1));
        assert!((a.2 - b.0 - OVERLAP).abs() < 1e-9);
        let last = big.tile(big.rows - 1, big.cols - 1);
        assert!(a.0 <= -200.0 && a.1 <= -150.0 && last.2 >= 200.0 && last.3 >= 150.0);
        // Marks lie inside two (or four) tiles.
        for (mx, my) in registration_marks(&big) {
            let n = (0..big.rows)
                .flat_map(|r| (0..big.cols).map(move |c| (r, c)))
                .filter(|&(r, c)| {
                    let (x0, y0, x1, y1) = big.tile(r, c);
                    mx >= x0 && mx <= x1 && my >= y0 && my <= y1
                })
                .count();
            assert!(n == 2 || n == 4, "mark at ({mx}, {my}) on {n} tiles");
        }
    }

    #[test]
    fn tile_names() {
        assert_eq!(tile_name(0, 0), "A1");
        assert_eq!(tile_name(2, 4), "C5");
        assert_eq!(tile_name(26, 0), "AA1");
    }
}
