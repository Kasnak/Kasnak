//! Hooping order sheet (D-58, HO-07 … HO-09): for a design sewn in several hoopings, a numbered
//! hoop map over the design picture, then per hooping its hoop, stitches, colours, time, file,
//! registration-mark positions (in the hoop's own frame) and the steps
//! "hoop → sew → re-hoop aligning the marks".

use crate::font::Weight;
use crate::i18n::fill;
use crate::layout::{
    ACCENT_SOFT, BODY, BODY_B, Ctx, INK, LABEL, MUTED, PANEL, RULE, SMALL, WHITE, swatch, text_panel,
};
use crate::pdf::{Color, Stroke, Style};
use crate::picture::{Placed, card_framed, fabric_or_default, guides};
use crate::types::HoopingSheetEntry;
use crate::{Input, Show};
use kasnak_core::{HoopShape, Point, Rect, Result};

/// Outline colours of the hoopings on the map (repeated after six).
const HOOP_COLORS: [Color; 6] = [
    Color::hex(0x0e7c6b),
    Color::hex(0xd9480f),
    Color::hex(0x6741d9),
    Color::hex(0x1971c2),
    Color::hex(0xc2255c),
    Color::hex(0x5c940d),
];
/// Largest map height (mm).
const MAP_MAX_H: f64 = 100.0;

fn hoop_color(i: usize) -> Color {
    HOOP_COLORS[i % HOOP_COLORS.len()]
}

/// (sin, cos) of a hooping's clockwise rotation.
fn rotation(e: &HoopingSheetEntry) -> (f64, f64) {
    let r = if e.rotation_deg.is_finite() { e.rotation_deg.to_radians() } else { 0.0 };
    r.sin_cos()
}

/// Hoop outline in design mm (rotated rectangle or ellipse), if the hoop is known.
pub(crate) fn hoop_outline(e: &HoopingSheetEntry) -> Option<Vec<Point>> {
    let h = e.hoop.as_ref()?;
    if !(h.width.is_finite()
        && h.height.is_finite()
        && h.width > 0.0
        && h.height > 0.0
        && e.center.is_finite())
    {
        return None;
    }
    let (hw, hh) = (h.width / 2.0, h.height / 2.0);
    let local: Vec<(f64, f64)> = match h.shape {
        HoopShape::Rect => vec![(-hw, -hh), (hw, -hh), (hw, hh), (-hw, hh)],
        HoopShape::Oval => (0..72)
            .map(|i| {
                let a = i as f64 / 72.0 * std::f64::consts::TAU;
                (hw * a.cos(), hh * a.sin())
            })
            .collect(),
    };
    Some(local.into_iter().map(|(x, y)| to_design(e, x, y)).collect())
}

/// Hoop frame → design mm (same convention as `kasnak_plan::Field`).
fn to_design(e: &HoopingSheetEntry, x: f64, y: f64) -> Point {
    let (sin, cos) = rotation(e);
    Point::new(e.center.x + cos * x - sin * y, e.center.y + sin * x + cos * y)
}

/// Design mm → the hoop's own frame (origin at the hoop centre, hoop axes, Y down).
pub(crate) fn to_hoop(e: &HoopingSheetEntry, p: Point) -> (f64, f64) {
    let (sin, cos) = rotation(e);
    let (dx, dy) = (p.x - e.center.x, p.y - e.center.y);
    (cos * dx + sin * dy, -sin * dx + cos * dy)
}

/// "42.0 mm right, 30.5 mm up" for a point in the hoop frame.
fn describe(ctx: &Ctx, (x, y): (f64, f64)) -> String {
    let l = ctx.l;
    let h = if x >= 0.0 { l.dir_right } else { l.dir_left };
    let v = if y > 0.0 { l.dir_down } else { l.dir_up };
    format!("{} {h}, {} {v}", ctx.f.len(x.abs()), ctx.f.len(y.abs()))
}

/// Everything the map must show (design mm).
fn map_frame(input: &Input) -> Rect {
    let mut r = Rect::EMPTY;
    for e in &input.stats.hoopings {
        for p in hoop_outline(e).unwrap_or_default() {
            r.include(p);
        }
        for p in e.marks_in.iter().chain(&e.marks_out).filter(|p| p.is_finite()) {
            r.include(*p);
        }
    }
    r
}

pub(crate) fn draw(ctx: &mut Ctx, input: &Input) -> Result<()> {
    let l = ctx.l;
    let hs = &input.stats.hoopings;
    let mut meta = Vec::new();
    if let Some(c) = input.req.customer.as_deref().map(str::trim).filter(|c| !c.is_empty()) {
        meta.push(format!("{}: {c}", l.customer));
    }
    if let Some(cw) = input.colorway_name() {
        meta.push(format!("{}: {cw}", l.colorway));
    }
    if !hs.is_empty() {
        meta.push(fill(l.hoopings_count, &[("n", &hs.len().to_string())]));
    }
    ctx.first_page(&meta);
    let (x0, width) = (ctx.x0(), ctx.width());
    let fabric = fabric_or_default(input.fabric_color);

    // ----- hoop map ----------------------------------------------------------------------
    let frame = map_frame(input);
    let mut ext = kasnak_render::needle_bounds(input.pattern);
    if !frame.is_empty() {
        ext.include(frame.min);
        ext.include(frame.max);
    }
    if input.show.picture || !hs.is_empty() {
        let aspect = if ext.is_empty() || ext.height() <= 0.0 {
            1.0
        } else {
            (ext.width() / ext.height()).clamp(0.2, 5.0)
        };
        let (mut w, mut h) = (width, width / aspect);
        if h > MAP_MAX_H {
            h = MAP_MAX_H;
            w = h * aspect;
        }
        let x = x0 + (width - w) / 2.0;
        let top = ctx.y;
        let placed = card_framed(
            ctx,
            &input.colored,
            fabric,
            (x, top, w, h),
            None,
            (!frame.is_empty()).then_some(frame),
        )?;
        if input.show.guides {
            guides(ctx, &placed, &input.stats.guides, fabric);
        }
        overlay(ctx, input, &placed, input.show);
        ctx.y = top + h + 5.0;
    }

    // ----- totals ------------------------------------------------------------------------
    let s = input.stats;
    let per_hoop_time: f64 =
        hs.iter().map(|e| e.estimated_seconds).filter(|t| t.is_finite() && *t > 0.0).sum();
    let time = if per_hoop_time > 0.0 { per_hoop_time } else { s.estimated_seconds };
    let mut facts =
        vec![(l.size, ctx.f.size(s.width_mm, s.height_mm)), (l.stitches, ctx.f.int(s.stitch_count as u64))];
    if !hs.is_empty() {
        facts.push((l.hoopings_label, fill(l.hoopings_count, &[("n", &hs.len().to_string())])));
    }
    if time.is_finite() && time > 0.0 {
        facts.push((l.time, ctx.f.duration(time)));
    }
    ctx.ensure(16.0);
    let y = ctx.y;
    let fw = width / facts.len() as f64;
    ctx.w.round_rect(x0, y, width, 14.0, 2.0, Some(PANEL), None);
    let value = Style::new(11.0, Weight::Bold, INK);
    for (i, (label, v)) in facts.iter().enumerate() {
        let fx = x0 + 4.0 + i as f64 * fw;
        ctx.w.text(fx, y + 5.0, LABEL, label);
        let v = ctx.w.fit(value, v, fw - 6.0);
        ctx.w.text(fx, y + 11.0, value, &v);
    }
    ctx.y = y + 14.0 + 5.0;

    if hs.is_empty() {
        text_panel(ctx, l.one_hooping);
    } else {
        flow(ctx);
        for (i, e) in hs.iter().enumerate() {
            hooping_panel(ctx, i, e);
        }
    }

    let notes = input.notes();
    if input.show.notes && !notes.is_empty() {
        ctx.section(l.notes, 10.0);
        text_panel(ctx, &notes);
    }
    Ok(())
}

/// Hoop outlines, part outlines, registration marks and numbered badges over the map.
fn overlay(ctx: &mut Ctx, input: &Input, placed: &Placed, show: Show) {
    let hs = &input.stats.hoopings;
    if hs.is_empty() {
        return;
    }
    let (rx, ry, rw, rh) = placed.rect;
    ctx.w.clip_rect(rx, ry, rw, rh);
    let page = |p: &Point| placed.to_page(p.x, p.y);
    for (i, e) in hs.iter().enumerate() {
        let c = hoop_color(i);
        for part in &e.outlines {
            if part.points.len() >= 2 && part.points.iter().all(|p| p.is_finite()) {
                let pts: Vec<(f64, f64)> = part.points.iter().map(page).collect();
                ctx.w.polyline(&pts, part.closed, None, Some(Stroke::new(c, 0.2)));
            }
        }
        if show.hoop
            && let Some(outline) = hoop_outline(e)
        {
            let pts: Vec<(f64, f64)> = outline.iter().map(page).collect();
            ctx.w.polyline(&pts, true, None, Some(Stroke::dashed(c, 0.5, 2.4, 1.2)));
        }
    }
    // Registration marks (each drawn once).
    let mut marks: Vec<Point> = Vec::new();
    for e in hs {
        for p in e.marks_out.iter().chain(&e.marks_in).filter(|p| p.is_finite()) {
            if !marks.iter().any(|m| (m.x - p.x).abs() < 0.05 && (m.y - p.y).abs() < 0.05) {
                marks.push(*p);
            }
        }
    }
    for m in &marks {
        let (x, y) = page(m);
        ctx.w.ellipse(x, y, 1.8, 1.8, Some(WHITE), Some(Stroke::new(INK, 0.25)));
        let s = Stroke::new(INK, 0.25);
        ctx.w.line(x - 3.0, y, x + 3.0, y, s);
        ctx.w.line(x, y - 3.0, x, y + 3.0, s);
    }
    // Numbered badges at the hoop centres.
    for (i, e) in hs.iter().enumerate() {
        if !e.center.is_finite() {
            continue;
        }
        let (x, y) = page(&e.center);
        badge(ctx, x, y, i);
    }
    ctx.w.restore();
}

/// A filled circle with the hooping number.
fn badge(ctx: &mut Ctx, x: f64, y: f64, i: usize) {
    ctx.w.ellipse(x, y, 3.0, 3.0, Some(hoop_color(i)), Some(Stroke::new(WHITE, 0.4)));
    ctx.w.text_center(x, y + 1.15, Style::new(8.5, Weight::Bold, WHITE), &(i + 1).to_string());
}

/// "1 Hoop → 2 Sew → 3 Re-hoop and align the marks → 4 Repeat for every hooping".
fn flow(ctx: &mut Ctx) {
    let l = ctx.l;
    ctx.ensure(12.0);
    let style = Style::new(8.5, Weight::Bold, INK);
    let steps = [l.flow_hoop, l.flow_sew, l.flow_rehoop, l.flow_repeat];
    let y = ctx.y;
    let mut x = ctx.x0();
    let max_x = ctx.x1();
    for (i, s) in steps.iter().enumerate() {
        let label = format!("{}  {s}", i + 1);
        let w = ctx.w.text_width(style, &label) + 8.0;
        if x + w > max_x {
            break;
        }
        ctx.w.round_rect(x, y, w, 8.0, 4.0, Some(ACCENT_SOFT), None);
        ctx.w.text(x + 4.0, y + 5.4, style, &label);
        x += w;
        if i + 1 < steps.len() {
            // Arrow.
            ctx.w.polyline(
                &[(x + 2.0, y + 2.6), (x + 5.0, y + 4.0), (x + 2.0, y + 5.4)],
                true,
                Some(MUTED),
                None,
            );
            x += 7.0;
        }
    }
    ctx.y = y + 13.0;
}

/// One hooping: header line, numbers, file, mark positions and numbered steps.
fn hooping_panel(ctx: &mut Ctx, i: usize, e: &HoopingSheetEntry) {
    let l = ctx.l;
    let f = ctx.f;
    let (x0, width) = (ctx.x0(), ctx.width());
    let n = (i + 1).to_string();
    let mut title = fill(l.hooping_n, &[("n", &n)]);
    // The engine names unnamed hoopings "Hooping k": that adds nothing to "Hooping k" here.
    let name = e.name.trim();
    let default_name = format!("Hooping {n}");
    if !name.is_empty() && name != default_name && name != title {
        title = format!("{title}  ·  {name}");
    }
    let mut hoop = e
        .hoop
        .as_ref()
        .map(|h| format!("{} ({})", h.name.trim(), f.size(h.width, h.height)))
        .unwrap_or_default();
    if e.rotation_deg.is_finite() && e.rotation_deg.abs() > 0.05 {
        let d =
            f.dec(e.rotation_deg, if (e.rotation_deg - e.rotation_deg.round()).abs() < 0.05 { 0 } else { 1 });
        hoop = format!("{hoop}  ·  {}", fill(l.rotated, &[("d", &d)]));
    }
    // Steps.
    let marks_in: Vec<String> = e
        .marks_in
        .iter()
        .filter(|p| p.is_finite())
        .enumerate()
        .map(|(k, p)| format!("{} {}", char::from(b'A' + (k % 26) as u8), describe(ctx, to_hoop(e, *p))))
        .collect();
    let mut steps =
        vec![if i == 0 { fill(l.step_hoop_first, &[("n", &n)]) } else { fill(l.step_rehoop, &[("n", &n)]) }];
    if i > 0 && !marks_in.is_empty() {
        steps.push(fill(l.step_align, &[("marks", &marks_in.join("; "))]));
    }
    let counts = [("n", f.int(e.stitch_count as u64)), ("c", e.threads.len().to_string())];
    let sew = match e.file.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(file) => fill(l.step_sew_file, &[("file", file), ("n", &counts[0].1), ("c", &counts[1].1)]),
        None => fill(l.step_sew, &[("n", &counts[0].1), ("c", &counts[1].1)]),
    };
    steps.push(sew);
    let n_out = e.marks_out.iter().filter(|p| p.is_finite()).count();
    if n_out > 0 {
        steps.push(fill(l.step_marks_out, &[("n", &n_out.to_string())]));
    }
    let text_w = width - 16.0;
    let wrapped: Vec<Vec<String>> = steps.iter().map(|s| ctx.w.wrap(BODY, s, text_w - 6.0)).collect();
    let lh = BODY.line();
    let lines: usize = wrapped.iter().map(Vec::len).sum();
    let h = 19.0 + lines as f64 * lh + 3.0;
    ctx.ensure(h + 3.0);
    let y0 = ctx.y;
    let c = hoop_color(i);
    ctx.w.round_rect(x0, y0, width, h, 2.0, None, Some(Stroke::new(RULE, 0.3)));
    ctx.w.rect(x0, y0 + 2.0, 1.2, h - 4.0, Some(c), None);
    badge(ctx, x0 + 7.5, y0 + 6.0, i);
    let title = ctx.w.fit(BODY_B, &title, width * 0.5);
    ctx.w.text(x0 + 13.0, y0 + 7.2, Style::new(10.0, Weight::Bold, INK), &title);
    if !hoop.is_empty() {
        let hoop = ctx.w.fit(SMALL, &hoop, width * 0.45);
        ctx.w.text_right(x0 + width - 4.0, y0 + 7.0, Style::new(8.0, Weight::Regular, MUTED), &hoop);
    }
    // Numbers line with colour chips.
    let mut x = x0 + 13.0;
    let ny = y0 + 13.5;
    let item = |ctx: &mut Ctx, label: &str, value: &str, x: &mut f64| {
        let lw = ctx.w.text(*x, ny, LABEL, label);
        let vw = ctx.w.text(*x + lw + 1.5, ny, BODY_B, value);
        *x += lw + vw + 6.0;
    };
    item(ctx, l.stitches, &f.int(e.stitch_count as u64), &mut x);
    item(ctx, l.colours, &e.threads.len().to_string(), &mut x);
    for t in e.threads.iter().take(12) {
        swatch(&mut ctx.w, x, ny - 3.2, 4.0, 4.0, Color::rgb(t.color));
        x += 5.0;
    }
    x += 2.0;
    if e.estimated_seconds.is_finite() && e.estimated_seconds > 0.0 {
        item(ctx, l.time, &f.duration(e.estimated_seconds), &mut x);
    }
    // Steps.
    let mut y = y0 + 19.0 + lh * 0.2;
    for (k, step) in wrapped.iter().enumerate() {
        ctx.w.text(x0 + 13.0, y + lh * 0.6, BODY_B, &format!("{}.", k + 1));
        for line in step {
            ctx.w.text(x0 + 19.0, y + lh * 0.6, BODY, line);
            y += lh;
        }
    }
    ctx.y = y0 + h + 4.0;
}

#[cfg(test)]
mod tests {
    use super::*;
    use kasnak_core::Hoop;

    #[test]
    fn hoop_frame_matches_the_planner_convention() {
        let e = HoopingSheetEntry {
            hoop: Some(Hoop::new("h", "H", 100.0, 60.0)),
            center: Point::new(10.0, 20.0),
            rotation_deg: 90.0,
            ..Default::default()
        };
        // Rotated 90° clockwise (Y down): the hoop's +x axis points down the design.
        let p = to_design(&e, 5.0, 0.0);
        assert!((p.x - 10.0).abs() < 1e-9 && (p.y - 25.0).abs() < 1e-9);
        let (x, y) = to_hoop(&e, p);
        assert!((x - 5.0).abs() < 1e-9 && y.abs() < 1e-9);
        let outline = hoop_outline(&e).unwrap();
        assert_eq!(outline.len(), 4);
        // Corner (−50, −30) of the hoop frame.
        assert!((outline[0].x - 40.0).abs() < 1e-9 && (outline[0].y + 30.0).abs() < 1e-9);
        assert!(hoop_outline(&HoopingSheetEntry::default()).is_none());
    }
}
