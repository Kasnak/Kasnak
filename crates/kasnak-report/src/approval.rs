//! Customer approval sheet (OU-05, OU-06): the design on the product, its size and colours,
//! every colour version, and boxes to sign.

use crate::Input;
use crate::analysis::{code_label, thread_label};
use crate::font::Weight;
use crate::layout::{
    ACCENT, BODY, BODY_B, Ctx, FAINT, INK, LABEL, MUTED, PANEL, RULE, SMALL, WHITE, swatch, text_panel,
};
use crate::pdf::{Color, Stroke, Style};
use crate::picture::{card, dimensions, fabric_or_default, guides, recolor};
use kasnak_core::{Result, Thread};

/// Colour versions shown as small pictures (more are listed as swatch rows only).
const MAX_VERSION_PICTURES: usize = 10;

pub(crate) fn draw(ctx: &mut Ctx, input: &Input, mockup: Option<usize>) -> Result<()> {
    let l = ctx.l;
    let mut meta = Vec::new();
    if let Some(c) = input.req.customer.as_deref().map(str::trim).filter(|c| !c.is_empty()) {
        meta.push(format!("{}: {c}", l.customer));
    }
    if let Some(cw) = input.colorway_name() {
        meta.push(format!("{}: {cw}", l.colorway));
    }
    ctx.first_page(&meta);
    let (x0, width) = (ctx.x0(), ctx.width());
    let top = ctx.y;
    let fabric = fabric_or_default(input.fabric_color);
    let bounds = kasnak_render::needle_bounds(input.pattern);

    // ----- key facts -----------------------------------------------------------------------
    let st = input.stats;
    let mut facts = vec![
        (l.size, ctx.f.size(st.width_mm, st.height_mm)),
        (l.stitches, ctx.f.int(st.stitch_count as u64)),
        (l.colours, input.spools.len().to_string()),
    ];
    if let Some(cw) = input.colorway_name() {
        facts.push((l.colorway, cw));
    }
    let value_style = Style::new(11.0, Weight::Bold, INK);

    // ----- mock-up, design picture and facts -----------------------------------------------
    // Left: the mock-up (or, without one, the design picture). Right: the design picture (when
    // the mock-up is on the left) and the facts in a 2 × 2 grid.
    let big = 86.0;
    let side_x = x0 + big + 12.0;
    let side_w = x0 + width - side_x;
    let mut fy = top;
    let mut left_bottom = top;
    match mockup {
        Some(m) => {
            ctx.w.round_rect(x0, top, big, big, 2.0, Some(WHITE), Some(Stroke::new(RULE, 0.25)));
            ctx.w.image_fit(m, x0 + 1.5, top + 1.5, big - 3.0, big - 3.0);
            ctx.w.text(x0, top + big + 4.5, LABEL, l.on_product);
            left_bottom = top + big + 7.0;
            if input.show.picture {
                let s = (side_w - 9.0).min(56.0);
                let placed = card(ctx, &input.colored, fabric, side_x, top, s, s, None)?;
                dimensions(ctx, &placed, bounds, (side_x, top, s, s));
                if input.show.guides {
                    guides(ctx, &placed, &input.stats.guides, fabric);
                }
                fy = top + s + 9.0;
            }
        }
        None if input.show.picture => {
            let placed = card(ctx, &input.colored, fabric, x0, top, big, big, None)?;
            dimensions(ctx, &placed, bounds, (x0, top, big, big));
            if input.show.guides {
                guides(ctx, &placed, &input.stats.guides, fabric);
            }
            left_bottom = top + big + 8.0;
        }
        None => {}
    }
    let cw = side_w / 2.0;
    for (i, (label, value)) in facts.iter().enumerate() {
        let fx = side_x + (i % 2) as f64 * cw;
        let y = fy + (i / 2) as f64 * 11.5;
        ctx.w.text(fx, y + 3.5, LABEL, label);
        let v = ctx.w.fit(value_style, value, cw - 3.0);
        ctx.w.text(fx, y + 8.8, value_style, &v);
    }
    let facts_bottom = fy + facts.len().div_ceil(2) as f64 * 11.5;
    ctx.y = left_bottom.max(facts_bottom) + 3.0;

    // ----- threads of the chosen colour version -------------------------------------------
    if input.show.colors && !input.spools.is_empty() {
        ctx.section(l.colours, 8.0);
        let note = ctx.w.fit(SMALL, l.colour_note, width - 40.0);
        ctx.w.text_right(x0 + width, ctx.y - 4.3, SMALL, &note);
        let col_w = (width - 6.0) / 2.0;
        let rows = input.spools.len().div_ceil(2);
        for r in 0..rows {
            ctx.ensure(7.0);
            for c in 0..2 {
                let Some(sp) = input.spools.get(r * 2 + c) else { continue };
                let x = x0 + c as f64 * (col_w + 6.0);
                swatch(&mut ctx.w, x, ctx.y + 0.6, 10.0, 5.0, Color::rgb(sp.thread.color));
                let name = thread_label(&Thread { brand: None, code: None, ..sp.thread.clone() }, sp.slot, l);
                let name = ctx.w.fit(BODY_B, &name, col_w * 0.55);
                let nw = ctx.w.text(x + 13.0, ctx.y + 4.6, BODY_B, &name);
                if let Some(code) = code_label(&sp.thread) {
                    let code = ctx.w.fit(BODY, &code, col_w - 16.0 - nw);
                    ctx.w.text(x + 15.0 + nw, ctx.y + 4.6, Style::new(9.0, Weight::Regular, MUTED), &code);
                }
            }
            ctx.y += 7.0;
        }
        ctx.y += 1.5;
    }

    // ----- every colour version -----------------------------------------------------------
    if input.show.colors && !input.design.colorways.is_empty() {
        versions(ctx, input)?;
    }

    // ----- notes --------------------------------------------------------------------------
    let notes = input.notes();
    if input.show.notes && !notes.is_empty() {
        ctx.section(l.notes, 10.0);
        text_panel(ctx, &notes);
    }

    approval_box(ctx);
    Ok(())
}

/// Small pictures of the main palette and every colorway, the chosen one highlighted.
fn versions(ctx: &mut Ctx, input: &Input) -> Result<()> {
    let l = ctx.l;
    let (x0, width) = (ctx.x0(), ctx.width());
    let count = input.design.colorways.len() + 1;
    let per_row = 6usize;
    let gap = 4.0;
    let cw = (width - gap * (per_row - 1) as f64) / per_row as f64;
    let ch = cw * 0.75;
    let cell_h = ch + 11.0;
    ctx.section(l.colour_versions, cell_h);
    for i in 0..count.min(MAX_VERSION_PICTURES) {
        let col = i % per_row;
        if col == 0 && i > 0 {
            ctx.y += cell_h + 3.0;
        }
        if col == 0 {
            ctx.ensure(cell_h);
        }
        let x = x0 + col as f64 * (cw + gap);
        let index = i.checked_sub(1);
        let palette = input.design.colorway_palette(index);
        let fabric = fabric_or_default(input.design.colorway_fabric(index));
        let pattern = recolor(input.pattern, &input.slots, &palette);
        card(ctx, &pattern, fabric, x, ctx.y, cw, ch, Some(110.0))?;
        let selected = index == input.req.colorway;
        if selected {
            ctx.w.round_rect(
                x - 0.8,
                ctx.y - 0.8,
                cw + 1.6,
                ch + 1.6,
                2.6,
                None,
                Some(Stroke::new(ACCENT, 0.6)),
            );
        }
        let name = match index {
            None => l.main_colorway.to_string(),
            Some(k) => {
                let n = input.design.colorways[k].name.trim();
                if n.is_empty() { format!("#{}", k + 1) } else { n.to_string() }
            }
        };
        let style =
            if selected { Style::new(8.5, Weight::Bold, ACCENT) } else { Style::new(8.5, Weight::Bold, INK) };
        let name = ctx.w.fit(style, &name, cw);
        ctx.w.text(x, ctx.y + ch + 4.5, style, &name);
        // Thread chips of the slots this design uses, in order of first use.
        let mut seen: Vec<usize> = Vec::new();
        for s in input.slots.iter().flatten() {
            if !seen.contains(s) {
                seen.push(*s);
            }
        }
        let chip = 4.2;
        let mut cx = x;
        for s in seen {
            if cx + chip > x + cw {
                break;
            }
            if let Some(t) = palette.get(s) {
                swatch(&mut ctx.w, cx, ctx.y + ch + 6.5, chip, chip, Color::rgb(t.color));
            }
            cx += chip + 1.2;
        }
    }
    ctx.y += cell_h + 4.0;
    if count > MAX_VERSION_PICTURES {
        ctx.ensure(6.0);
        ctx.w.text(x0, ctx.y + 2.0, SMALL, &format!("+{}", count - MAX_VERSION_PICTURES));
        ctx.y += 6.0;
    }
    Ok(())
}

/// The approval panel: text, three check boxes and name / signature / date lines.
fn approval_box(ctx: &mut Ctx) {
    let l = ctx.l;
    let (x0, width) = (ctx.x0(), ctx.width());
    let text = ctx.w.wrap(BODY, l.approve_text, width - 10.0);
    let h = 29.5 + text.len() as f64 * BODY.line();
    ctx.ensure(h);
    // Keep the box at the bottom of the page when there is room.
    let y0 = (ctx.bottom() - h).max(ctx.y);
    ctx.w.round_rect(x0, y0, width, h, 2.0, Some(PANEL), Some(Stroke::new(RULE, 0.25)));
    ctx.w.text(x0 + 5.0, y0 + 6.0, Style::new(10.5, Weight::Bold, ACCENT), l.approve_title);
    let mut y = y0 + 6.0 + BODY.line() + 0.6;
    for line in &text {
        ctx.w.text(x0 + 5.0, y, BODY, line);
        y += BODY.line();
    }
    // Check boxes.
    y += 1.6;
    let mut x = x0 + 5.0;
    for label in [l.approved, l.approved_changes, l.not_approved] {
        ctx.w.round_rect(x, y - 3.4, 4.0, 4.0, 0.6, Some(WHITE), Some(Stroke::new(MUTED, 0.3)));
        let w = ctx.w.text(x + 6.0, y, BODY, label);
        x += 6.0 + w + 9.0;
    }
    // Signature lines.
    let ly = y + 11.0;
    let parts = [(l.name_field, 0.38), (l.signature, 0.34), (l.date, 0.28)];
    let mut x = x0 + 5.0;
    let usable = width - 10.0 - 2.0 * 6.0;
    for (label, frac) in parts {
        let w = usable * frac;
        ctx.w.line(x, ly, x + w, ly, Stroke::new(FAINT, 0.3));
        ctx.w.text(x, ly + 3.6, SMALL, label);
        x += w + 6.0;
    }
    ctx.y = y0 + h + 4.0;
}
