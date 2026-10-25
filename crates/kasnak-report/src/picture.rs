//! Design pictures: realistic stitch renders on the fabric colour, placed in rounded cards.

use crate::image::from_render;
use crate::layout::{Ctx, FAINT, SMALL};
use crate::pdf::{Color, Stroke};
use kasnak_core::{Rect, Result, Rgb, StitchPattern};
use kasnak_render::{RenderOptions, THUMBNAIL_BACKGROUND, render_rgba, render_rgba_framed};

/// Print resolution of design pictures (pixels per inch).
const PICTURE_DPI: f64 = 200.0;
/// Longest side of a design picture (pixels).
const MAX_PICTURE_PX: f64 = 1400.0;

/// Where a rendered picture ended up on the page.
pub(crate) struct Placed {
    /// Page rectangle of the picture (x, y, w, h), for clipping overlays.
    pub(crate) rect: (f64, f64, f64, f64),
    /// Page mm per design mm.
    pub(crate) scale: f64,
    /// Page position of the design origin.
    pub(crate) origin: (f64, f64),
}

impl Placed {
    pub(crate) fn to_page(&self, x: f64, y: f64) -> (f64, f64) {
        (self.origin.0 + x * self.scale, self.origin.1 + y * self.scale)
    }
}

/// The fabric colour behind a picture (`None` = Kasnak's light fabric).
pub(crate) fn fabric_or_default(c: Option<Rgb>) -> Rgb {
    c.unwrap_or(THUMBNAIL_BACKGROUND)
}

/// Render `pattern` into a `w × h` mm card at (x, y) with a rounded fabric-coloured background.
#[allow(clippy::too_many_arguments)]
pub(crate) fn card(
    ctx: &mut Ctx,
    pattern: &StitchPattern,
    fabric: Rgb,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    dpi: Option<f64>,
) -> Result<Placed> {
    card_framed(ctx, pattern, fabric, (x, y, w, h), dpi, None)
}

/// [`card`] fitting `frame` (design mm) as well as the stitches (e.g. hoop outlines).
pub(crate) fn card_framed(
    ctx: &mut Ctx,
    pattern: &StitchPattern,
    fabric: Rgb,
    (x, y, w, h): (f64, f64, f64, f64),
    dpi: Option<f64>,
    frame: Option<Rect>,
) -> Result<Placed> {
    let bg = Color::rgb(fabric);
    let border = Color(bg.0 * 0.85, bg.1 * 0.85, bg.2 * 0.85);
    ctx.w.round_rect(x, y, w, h, 2.0, Some(bg), Some(Stroke::new(border, 0.2)));
    let inset = 1.5;
    let (iw, ih) = (w - 2.0 * inset, h - 2.0 * inset);
    let dpi = dpi.unwrap_or(PICTURE_DPI);
    let scale_px = (dpi / 25.4).min(MAX_PICTURE_PX / iw.max(ih));
    let (wp, hp) = ((iw * scale_px).round().max(16.0) as u32, (ih * scale_px).round().max(16.0) as u32);
    let options = RenderOptions {
        width_px: wp,
        height_px: hp,
        background: Some(fabric),
        // Small previews (colour versions) are drawn flat: shading is invisible at that size and
        // flat rendering is several times faster.
        realistic: dpi >= 150.0,
        show_jumps: false,
        padding_px: (wp.min(hp) / 24).max(4),
        colorway: None,
    };
    let img = match frame {
        Some(frame) => render_rgba_framed(pattern, &options, frame)?,
        None => render_rgba(pattern, &options)?,
    };
    let mm_per_px = iw / f64::from(wp);
    let placed = Placed {
        rect: (x + inset, y + inset, iw, ih),
        scale: img.px_per_mm * mm_per_px,
        origin: (x + inset + img.origin_px.0 * mm_per_px, y + inset + img.origin_px.1 * mm_per_px),
    };
    let id = ctx.w.add_image(from_render(&img)?);
    ctx.w.image(id, x + inset, y + inset, iw, ih);
    Ok(placed)
}

/// Thin dimension lines along the stitched area: width under the card, height on its right.
pub(crate) fn dimensions(ctx: &mut Ctx, placed: &Placed, bounds: Rect, card: (f64, f64, f64, f64)) {
    if bounds.is_empty() {
        return;
    }
    let (cx, cy, cw, ch) = card;
    let (l, t) = placed.to_page(bounds.min.x, bounds.min.y);
    let (r, b) = placed.to_page(bounds.max.x, bounds.max.y);
    let s = Stroke::new(FAINT, 0.2);
    // Width.
    let yd = cy + ch + 2.5;
    ctx.w.line(l, yd, r, yd, s);
    ctx.w.line(l, yd - 1.2, l, yd + 1.2, s);
    ctx.w.line(r, yd - 1.2, r, yd + 1.2, s);
    let wl = ctx.f.len(bounds.width());
    ctx.w.text_center((l + r) / 2.0, yd + 4.0, SMALL, &wl);
    // Height.
    let xd = cx + cw + 2.5;
    ctx.w.line(xd, t, xd, b, s);
    ctx.w.line(xd - 1.2, t, xd + 1.2, t, s);
    ctx.w.line(xd - 1.2, b, xd + 1.2, b, s);
    let hl = ctx.f.len(bounds.height());
    let hw = ctx.w.text_width(SMALL, &hl);
    ctx.w.text_up(xd + 4.2, (t + b) / 2.0 + hw / 2.0, SMALL, &hl);
}

/// A copy of `pattern` with block threads replaced by `palette[slot]` (colorway previews).
pub(crate) fn recolor(
    pattern: &StitchPattern,
    slots: &[Option<usize>],
    palette: &[kasnak_core::Thread],
) -> StitchPattern {
    let mut p = pattern.clone();
    for (i, t) in p.threads.iter_mut().enumerate() {
        if let Some(new) = slots.get(i).copied().flatten().and_then(|s| palette.get(s)) {
            *t = new.clone();
        }
    }
    p
}

/// Guide outlines (D-54) as thin dashed lines over a picture, clipped to it. Dark on light
/// fabric, light on dark fabric. Draws nothing for an empty list.
pub(crate) fn guides(ctx: &mut Ctx, placed: &Placed, guides: &[kasnak_core::Polyline], fabric: Rgb) {
    let visible: Vec<&kasnak_core::Polyline> =
        guides.iter().filter(|g| g.points.len() >= 2 && g.points.iter().all(|p| p.is_finite())).collect();
    if visible.is_empty() {
        return;
    }
    let dark = Color::rgb(fabric).luma() < 0.45;
    let color = if dark { Color::hex(0xe5e7eb) } else { Color::hex(0x374151) };
    let (rx, ry, rw, rh) = placed.rect;
    ctx.w.clip_rect(rx, ry, rw, rh);
    let stroke = Stroke::dashed(color, 0.25, 1.6, 1.0);
    for g in visible {
        let pts: Vec<(f64, f64)> = g.points.iter().map(|p| placed.to_page(p.x, p.y)).collect();
        ctx.w.polyline(&pts, g.closed, None, Some(stroke));
    }
    ctx.w.restore();
}
