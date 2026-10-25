//! Production worksheet (OU-04): everything the machine operator needs on one page, more pages
//! when the colour sequence is long.

use crate::Input;
use crate::advice::advice;
use crate::analysis::{StopKind, code_label, thread_label};
use crate::font::Weight;
use crate::i18n::fill;
use crate::layout::{
    ACCENT, ACCENT_SOFT, BODY, BODY_B, Cell, Col, Ctx, INK, LABEL, MUTED, PANEL, SMALL, fit_columns, table,
    text_panel,
};
use crate::pdf::{Color, Style};
use crate::picture::{card, dimensions, fabric_or_default, guides};
use kasnak_core::{Result, Roster, Thread};

/// Side of the design picture.
const PICTURE: f64 = 76.0;
/// Height of one key-facts line.
const FACT_LINE: f64 = 4.4;

/// Key facts: (label, value).
fn facts(ctx: &Ctx, input: &Input) -> Vec<(String, String)> {
    let (l, f, s) = (ctx.l, ctx.f, input.stats);
    let mut rows = vec![
        (l.size.to_string(), f.size(s.width_mm, s.height_mm)),
        (l.stitches.to_string(), f.int(s.stitch_count as u64)),
        (
            l.colours.to_string(),
            fill(
                l.colour_blocks,
                &[("n", &input.blocks.len().to_string()), ("m", &input.spools.len().to_string())],
            ),
        ),
        (l.colour_changes.to_string(), f.int(s.color_changes as u64)),
        (l.trims.to_string(), f.int(s.trim_count as u64)),
        (l.stops.to_string(), f.int(s.stops as u64)),
    ];
    if s.estimated_seconds.is_finite() && s.estimated_seconds > 0.0 {
        rows.push((l.time.to_string(), f.duration(s.estimated_seconds)));
    }
    if input.show.thread_usage && input.spools.iter().any(|sp| sp.top_m.is_some()) {
        let top: f64 = input.spools.iter().filter_map(|sp| sp.top_m).sum();
        let bobbin: f64 = input.spools.iter().filter_map(|sp| sp.bobbin_m).sum();
        rows.push((l.thread_total.to_string(), format!("{} / {}", f.thread(top), f.thread(bobbin))));
    }
    if let Some(m) = &s.machine {
        let needles = if m.needles > 1 {
            fill(l.needles_n, &[("n", &m.needles.to_string())])
        } else {
            l.single_needle.to_string()
        };
        let name = format!("{} {}", m.brand.trim(), m.model.trim());
        rows.push((l.machine.to_string(), format!("{} · {needles}", name.trim())));
    }
    if input.show.hoop {
        let v = match &s.hoop {
            Some(h) => format!("{} ({})", h.name.trim(), f.size(h.width, h.height)),
            None => l.not_set.to_string(),
        };
        rows.push((l.hoop.to_string(), v));
    }
    if input.show.fabric {
        let v = s.fabric.as_ref().map_or(l.not_set.to_string(), |fab| fab.name.trim().to_string());
        rows.push((l.fabric.to_string(), v));
    }
    rows
}

/// The key-facts panel at (x, y), `w` wide. Values wrap to two lines. Returns its bottom.
fn draw_facts(ctx: &mut Ctx, rows: &[(String, String)], x: f64, y: f64, w: f64) -> f64 {
    let lw = rows
        .iter()
        .map(|(label, _)| ctx.w.text_width(LABEL, label))
        .fold(0.0, f64::max)
        .clamp(20.0, w * 0.45)
        + 5.0;
    let mut y = y;
    for (i, (label, value)) in rows.iter().enumerate() {
        let mut lines = ctx.w.wrap(BODY_B, value, w - lw - 3.0);
        if lines.len() > 2 {
            let rest = lines[1..].join(" ");
            lines.truncate(1);
            lines.push(ctx.w.fit(BODY_B, &rest, w - lw - 3.0));
        }
        let h = 2.6 + FACT_LINE * lines.len().max(1) as f64;
        if i % 2 == 0 {
            ctx.w.rect(x, y, w, h, Some(PANEL), None);
        }
        ctx.w.text(x + 2.0, y + 4.6, LABEL, label);
        for (k, line) in lines.iter().enumerate() {
            ctx.w.text(x + lw, y + 4.6 + k as f64 * FACT_LINE, BODY_B, line);
        }
        y += h;
    }
    y
}

pub(crate) fn draw(ctx: &mut Ctx, input: &Input) -> Result<()> {
    let l = ctx.l;
    let mut meta = Vec::new();
    if let Some(c) = input.req.customer.as_deref().map(str::trim).filter(|c| !c.is_empty()) {
        meta.push(format!("{}: {c}", l.customer));
    }
    if let Some(cw) = input.colorway_name() {
        meta.push(format!("{}: {cw}", l.colorway));
    }
    ctx.first_page(&meta);

    // ----- picture + key facts ------------------------------------------------------------
    let (x0, width) = (ctx.x0(), ctx.width());
    let top = ctx.y;
    let facts_x = if input.show.picture { x0 + PICTURE + 13.0 } else { x0 };
    if input.show.picture {
        let fabric = fabric_or_default(input.fabric_color);
        let placed = card(ctx, &input.colored, fabric, x0, top, PICTURE, PICTURE, None)?;
        let bounds = kasnak_render::needle_bounds(input.pattern);
        dimensions(ctx, &placed, bounds, (x0, top, PICTURE, PICTURE));
        if input.show.guides {
            guides(ctx, &placed, &input.stats.guides, fabric);
        }
    }
    let rows = facts(ctx, input);
    let facts_bottom = draw_facts(ctx, &rows, facts_x, top, x0 + width - facts_x);
    let pic_bottom = if input.show.picture { top + PICTURE + 8.0 } else { top };
    ctx.y = facts_bottom.max(pic_bottom) + 4.0;

    // ----- fabric advice (EF-19) ----------------------------------------------------------
    if input.show.fabric
        && let Some(a) = advice(input.stats.fabric.as_ref(), input.stats, input.req.language)
    {
        let col_w = (width - 8.0) / 3.0;
        let entries =
            [(l.backing, a.backing.clone()), (l.topping, a.topping.clone()), (l.hooping, a.hooping.clone())];
        let wrapped: Vec<Vec<String>> =
            entries.iter().map(|(_, v)| ctx.w.wrap(BODY, v, col_w - 5.0)).collect();
        let lines = wrapped.iter().map(Vec::len).max().unwrap_or(1) as f64;
        let mut extra: Vec<String> = Vec::new();
        for e in [a.dense.clone(), a.notes.clone()].into_iter().flatten() {
            extra.extend(ctx.w.wrap(BODY_B, &e, width - 8.0));
        }
        let lh = BODY.line();
        let gap = if extra.is_empty() { 0.0 } else { 1.5 };
        let h = 11.0 + lines * lh + extra.len() as f64 * lh + gap + 1.0;
        ctx.ensure(h + 2.0);
        let y0 = ctx.y;
        ctx.w.round_rect(x0, y0, width, h, 2.0, Some(ACCENT_SOFT), None);
        ctx.w.text(x0 + 4.0, y0 + 5.3, Style::new(9.5, Weight::Bold, ACCENT), l.fabric_advice);
        if let Some(fab) = &input.stats.fabric {
            let name = ctx.w.fit(SMALL, fab.name.trim(), width / 2.0);
            ctx.w.text_right(x0 + width - 4.0, y0 + 5.3, SMALL, &name);
        }
        for (i, ((label, _), col_lines)) in entries.iter().zip(&wrapped).enumerate() {
            let cx = x0 + 4.0 + i as f64 * col_w;
            ctx.w.text(cx, y0 + 9.6, Style::new(7.5, Weight::Bold, MUTED), label);
            let mut ly = y0 + 9.6 + lh;
            for line in col_lines {
                ctx.w.text(cx, ly, BODY, line);
                ly += lh;
            }
        }
        let mut ly = y0 + 9.6 + (lines + 1.0) * lh + gap;
        for line in &extra {
            ctx.w.text(x0 + 4.0, ly, Style::new(9.0, Weight::Bold, INK), line);
            ly += lh;
        }
        ctx.y = y0 + h + 4.0;
    }

    // ----- colour sequence (with thread usage when every block has its own spool) ---------
    let has_needles = input.show.needles && input.blocks.iter().any(|b| b.needle.is_some());
    let with_len = input.show.thread_usage && input.spools.iter().any(|s| s.top_m.is_some());
    // One block per spool, in the same order: the usage fits in the sequence table.
    let merged = with_len
        && input.blocks.len() == input.spools.len()
        && input.blocks.iter().zip(&input.spools).all(|(b, s)| b.slot.is_some() && b.slot == s.slot);
    if input.show.sequence && !input.blocks.is_empty() {
        ctx.section(l.sequence, 14.0);
        let mut cols = vec![Col::left(l.col_no, 7.0), Col::left("", 12.0)];
        if has_needles {
            cols.push(Col::left(l.col_needle, 13.0));
        }
        cols.extend([
            Col::left(l.col_thread, 52.0),
            Col::left(l.col_code, 46.0),
            Col::right(l.col_stitches, 20.0),
        ]);
        if merged {
            cols.extend([Col::right(l.col_top, 18.0), Col::right(l.col_bobbin, 18.0)]);
        }
        fit_columns(&mut cols, width);
        let mut rows: Vec<Vec<Cell>> = input
            .blocks
            .iter()
            .enumerate()
            .map(|(i, b)| {
                let mut r = vec![Cell::Bold((i + 1).to_string()), Cell::Swatch(Color::rgb(b.thread.color))];
                if has_needles {
                    r.push(b.needle.map_or(Cell::Muted("–".into()), |n| Cell::Bold(n.to_string())));
                }
                let name = thread_label(&Thread { brand: None, code: None, ..b.thread.clone() }, b.slot, l);
                r.push(Cell::Text(name));
                r.push(code_label(&b.thread).map_or(Cell::Muted(b.thread.color.to_hex()), Cell::Text));
                r.push(Cell::Text(ctx.f.int(b.stitches as u64)));
                if merged {
                    let s = &input.spools[i];
                    r.push(Cell::Text(ctx.f.thread(s.top_m.unwrap_or(0.0))));
                    r.push(Cell::Text(ctx.f.thread(s.bobbin_m.unwrap_or(0.0))));
                }
                r
            })
            .collect();
        if merged {
            let mut total = vec![Cell::Empty, Cell::Empty];
            if has_needles {
                total.push(Cell::Empty);
            }
            total.push(Cell::Text(l.total.to_string()));
            total.push(Cell::Empty);
            total.push(Cell::Text(ctx.f.int(input.blocks.iter().map(|b| b.stitches as u64).sum())));
            total.push(Cell::Text(ctx.f.thread(input.spools.iter().filter_map(|s| s.top_m).sum())));
            total.push(Cell::Text(ctx.f.thread(input.spools.iter().filter_map(|s| s.bobbin_m).sum())));
            rows.push(total);
        }
        table(ctx, &cols, &rows, merged);
        if merged {
            usage_note(ctx);
        }
    }

    // ----- thread usage per spool (when spools repeat in the sequence) --------------------
    // Without lengths the table only helps when a spool sews several blocks.
    let spool_table = input.show.thread_usage
        && !input.spools.is_empty()
        && !(merged && input.show.sequence)
        && (with_len || input.spools.len() < input.blocks.len() || !input.show.sequence);
    if spool_table {
        ctx.section(l.thread_usage, 14.0);
        let mut cols = vec![Col::left("", 12.0)];
        if has_needles {
            cols.push(Col::left(l.col_needle, 13.0));
        }
        cols.push(Col::left(l.col_thread, 80.0));
        cols.push(Col::right(l.col_stitches, 24.0));
        if with_len {
            cols.extend([Col::right(l.col_top, 22.0), Col::right(l.col_bobbin, 22.0)]);
        }
        fit_columns(&mut cols, width);
        let mut rows: Vec<Vec<Cell>> = input
            .spools
            .iter()
            .map(|s| {
                let mut r = vec![Cell::Swatch(Color::rgb(s.thread.color))];
                if has_needles {
                    r.push(s.needle.map_or(Cell::Muted("–".into()), |n| Cell::Bold(n.to_string())));
                }
                r.push(Cell::Text(thread_label(&s.thread, s.slot, l)));
                r.push(Cell::Text(ctx.f.int(s.stitches as u64)));
                if with_len {
                    r.push(Cell::Text(ctx.f.thread(s.top_m.unwrap_or(0.0))));
                    r.push(Cell::Text(ctx.f.thread(s.bobbin_m.unwrap_or(0.0))));
                }
                r
            })
            .collect();
        let totals = input.spools.len() > 1;
        if totals {
            let mut total = vec![Cell::Empty];
            if has_needles {
                total.push(Cell::Empty);
            }
            total.push(Cell::Text(l.total.to_string()));
            total.push(Cell::Text(ctx.f.int(input.spools.iter().map(|s| s.stitches as u64).sum())));
            if with_len {
                total.push(Cell::Text(ctx.f.thread(input.spools.iter().filter_map(|s| s.top_m).sum())));
                total.push(Cell::Text(ctx.f.thread(input.spools.iter().filter_map(|s| s.bobbin_m).sum())));
            }
            rows.push(total);
        }
        table(ctx, &cols, &rows, totals);
        if with_len {
            usage_note(ctx);
        }
    }

    // ----- machine stops ------------------------------------------------------------------
    if input.show.stops {
        ctx.section(l.stops_title, 8.0);
        if input.stops.is_empty() {
            ctx.w.text(x0, ctx.y + 2.5, Style::new(9.0, Weight::Regular, MUTED), l.no_stops);
            ctx.y += 8.0;
        } else {
            let mut cols = vec![
                Col::left(l.col_no, 7.0),
                Col::right(l.col_after, 26.0),
                Col::left("", 13.0),
                Col::left(l.col_reason, 136.0),
            ];
            fit_columns(&mut cols, width);
            let rows: Vec<Vec<Cell>> = input
                .stops
                .iter()
                .enumerate()
                .map(|(i, s)| {
                    // The colour sewn after the stop.
                    let chip = input
                        .blocks
                        .get(s.next_block)
                        .map_or(Cell::Empty, |b| Cell::Swatch(Color::rgb(b.thread.color)));
                    let reason = match s.kind {
                        StopKind::ColorChange => Cell::Text(s.reason.clone()),
                        StopKind::Stop => Cell::Bold(s.reason.clone()),
                    };
                    vec![
                        Cell::Bold((i + 1).to_string()),
                        Cell::Text(ctx.f.int(s.after_stitch as u64)),
                        chip,
                        reason,
                    ]
                })
                .collect();
            table(ctx, &cols, &rows, false);
        }
    }

    // ----- notes --------------------------------------------------------------------------
    let notes = input.notes();
    if input.show.notes && !notes.is_empty() {
        ctx.section(l.notes, 10.0);
        text_panel(ctx, &notes);
    }

    // ----- team names (D-56) --------------------------------------------------------------
    if input.show.roster
        && let Some(r) = input.roster()
    {
        roster(ctx, r);
    }
    Ok(())
}

/// The roster as a compact table with a tick box per name; continues on more pages.
fn roster(ctx: &mut Ctx, r: &Roster) {
    let l = ctx.l;
    let width = ctx.width();
    let n_cols = r.columns.len().max(r.rows.iter().map(Vec::len).max().unwrap_or(0)).max(1);
    let title =
        format!("{}  ·  {}", l.roster_title, fill(l.roster_rows, &[("n", &ctx.f.int(r.rows.len() as u64))]));
    ctx.section(&title, 14.0);
    let fixed = 9.0 + 15.0;
    let each = (width - fixed) / n_cols as f64;
    let mut cols = vec![Col::left(l.col_no, 9.0), Col::left(l.col_done, 15.0)];
    for c in 0..n_cols {
        let name = r
            .columns
            .get(c)
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| fill(l.column_n, &[("n", &(c + 1).to_string())]));
        cols.push(Col::left(&name, each));
    }
    let rows: Vec<Vec<Cell>> = r
        .rows
        .iter()
        .enumerate()
        .map(|(i, row)| {
            let mut cells = vec![Cell::Bold((i + 1).to_string()), Cell::Check];
            cells.extend(
                (0..n_cols).map(|c| Cell::Text(row.get(c).map(|v| v.trim().to_string()).unwrap_or_default())),
            );
            cells
        })
        .collect();
    table(ctx, &cols, &rows, false);
}

fn usage_note(ctx: &mut Ctx) {
    ctx.ensure(5.0);
    ctx.y -= 1.5;
    ctx.w.text(ctx.x0(), ctx.y + 1.5, SMALL, ctx.l.usage_note);
    ctx.y += 6.0;
}
