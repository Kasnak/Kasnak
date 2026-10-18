//! Contact sheet (LB-04): a grid of design thumbnails with their key numbers.

use crate::font::Weight;
use crate::i18n::fill;
use crate::image::decode;
use crate::layout::{Ctx, FAINT, INK, MUTED, PANEL, RULE, SMALL, WHITE, swatch};
use crate::pdf::{Color, Stroke, Style};
use crate::types::{ContactEntry, ContactOptions};
use kasnak_core::Result;

/// Thumbnails are embedded at most this large (pixels).
const THUMB_MAX_PX: u32 = 600;
/// Thread chips drawn per design at most.
const MAX_CHIPS: usize = 16;

pub(crate) fn draw(entries: &[ContactEntry], options: &ContactOptions) -> Result<Vec<u8>> {
    let l = crate::i18n::labels(options.language);
    let title = options.title.as_deref().map(str::trim).filter(|t| !t.is_empty()).unwrap_or(l.catalogue);
    let mut ctx = Ctx::new(options.page, options.language, options.units, l.catalogue, title)?;
    ctx.company = options.company.clone().filter(|c| !c.trim().is_empty());
    let count = fill(l.designs, &[("n", &ctx.f.int(entries.len() as u64))]);
    ctx.first_page(&[count]);

    let cols = options.columns.unwrap_or(4).clamp(2, 6) as usize;
    let gap = 5.0;
    let (x0, width) = (ctx.x0(), ctx.width());
    let cw = (width - gap * (cols - 1) as f64) / cols as f64;
    let text_h = 20.0;
    let cell_h = cw + text_h;
    for (i, e) in entries.iter().enumerate() {
        let col = i % cols;
        if col == 0 {
            if i > 0 {
                ctx.y += cell_h + 4.0;
            }
            ctx.ensure(cell_h);
        }
        let x = x0 + col as f64 * (cw + gap);
        let y = ctx.y;
        cell(&mut ctx, e, x, y, cw);
    }
    ctx.finish()
}

fn cell(ctx: &mut Ctx, e: &ContactEntry, x: f64, y: f64, cw: f64) {
    let l = ctx.l;
    // Thumbnail.
    ctx.w.round_rect(x, y, cw, cw, 1.8, Some(PANEL), Some(Stroke::new(RULE, 0.2)));
    let thumb = e.thumbnail.as_deref().and_then(|b| decode(b, THUMB_MAX_PX).ok());
    match thumb {
        Some(img) => {
            let id = ctx.w.add_image(img);
            ctx.w.image_fit(id, x + 1.0, y + 1.0, cw - 2.0, cw - 2.0);
        }
        None => {
            let s = Stroke::dashed(FAINT, 0.2, 1.0, 1.0);
            ctx.w.line(x + cw * 0.3, y + cw * 0.3, x + cw * 0.7, y + cw * 0.7, s);
            ctx.w.line(x + cw * 0.7, y + cw * 0.3, x + cw * 0.3, y + cw * 0.7, s);
        }
    }
    // Format badge.
    let ext = e.ext.trim().to_uppercase();
    if !ext.is_empty() {
        let style = Style::new(6.5, Weight::Bold, WHITE);
        let ext = ctx.w.fit(style, &ext, cw / 2.0);
        let bw = ctx.w.text_width(style, &ext) + 3.0;
        ctx.w.round_rect(x + cw - bw - 1.5, y + 1.5, bw, 4.2, 1.0, Some(Color::hex(0x3b4452)), None);
        ctx.w.text(x + cw - bw, y + 4.6, style, &ext);
    }
    // Name and numbers.
    let name_style = Style::new(8.5, Weight::Bold, INK);
    let name = ctx.w.fit(name_style, e.name.trim(), cw);
    ctx.w.text(x, y + cw + 4.5, name_style, &name);
    if let Some(err) = e.error.as_deref().filter(|s| !s.trim().is_empty()) {
        let msg = format!("{}: {}", l.unreadable, err.trim());
        let lines = ctx.w.wrap(SMALL, &msg, cw);
        for (k, line) in lines.iter().take(2).enumerate() {
            ctx.w.text(
                x,
                y + cw + 8.5 + k as f64 * 3.4,
                Style::new(7.5, Weight::Regular, Color::hex(0xb42318)),
                line,
            );
        }
        return;
    }
    let mut line1 = Vec::new();
    if let (Some(w), Some(h)) = (e.width_mm, e.height_mm)
        && w.is_finite()
        && h.is_finite()
    {
        line1.push(ctx.f.size(w, h));
    }
    let mut line2 = Vec::new();
    if let Some(n) = e.stitch_count {
        line2.push(format!("{} {}", ctx.f.int(n), l.stitches_short));
    }
    if let Some(c) = e.color_count {
        line2.push(fill(l.colours_count, &[("n", &c.to_string())]));
    }
    let l1 = ctx.w.fit(SMALL, &line1.join(" · "), cw);
    ctx.w.text(x, y + cw + 8.3, Style::new(7.5, Weight::Regular, MUTED), &l1);
    let l2 = ctx.w.fit(SMALL, &line2.join(" · "), cw);
    ctx.w.text(x, y + cw + 11.8, Style::new(7.5, Weight::Regular, MUTED), &l2);
    // Thread chips.
    let chip = 3.4;
    let mut cx = x;
    for t in e.threads.iter().take(MAX_CHIPS) {
        if cx + chip > x + cw {
            break;
        }
        swatch(&mut ctx.w, cx, y + cw + 13.6, chip, chip, Color::rgb(t.color));
        cx += chip + 0.9;
    }
}
