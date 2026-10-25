//! Shared page furniture: theme, page geometry, headers, footers, section titles, tables and
//! thread swatches. All lengths in mm.

use crate::font::Weight;
use crate::i18n::{Fmt, Labels, fill, labels};
use crate::pdf::{Color, Stroke, Style, Writer};
use crate::types::{Language, PageSize, Units};
use kasnak_core::Result;

pub(crate) const INK: Color = Color::hex(0x1d2433);
pub(crate) const MUTED: Color = Color::hex(0x5b6474);
pub(crate) const FAINT: Color = Color::hex(0x8a93a3);
pub(crate) const RULE: Color = Color::hex(0xd5dae1);
pub(crate) const PANEL: Color = Color::hex(0xf4f6f8);
pub(crate) const ZEBRA: Color = Color::hex(0xf8f9fb);
pub(crate) const ACCENT: Color = Color::hex(0x0e7c6b);
pub(crate) const ACCENT_SOFT: Color = Color::hex(0xe4f3ef);
pub(crate) const WHITE: Color = Color::hex(0xffffff);

pub(crate) const TITLE: Style = Style::new(17.0, Weight::Bold, INK);
pub(crate) const H2: Style = Style::new(10.5, Weight::Bold, INK);
pub(crate) const BODY: Style = Style::new(9.0, Weight::Regular, INK);
pub(crate) const BODY_B: Style = Style::new(9.0, Weight::Bold, INK);
pub(crate) const SMALL: Style = Style::new(7.5, Weight::Regular, MUTED);
pub(crate) const SMALL_B: Style = Style::new(7.5, Weight::Bold, MUTED);
pub(crate) const LABEL: Style = Style::new(8.0, Weight::Regular, MUTED);
pub(crate) const CELL: Style = Style::new(8.5, Weight::Regular, INK);
pub(crate) const CELL_B: Style = Style::new(8.5, Weight::Bold, INK);

/// Left / right page margin.
pub(crate) const MARGIN_X: f64 = 14.0;
/// Top margin.
pub(crate) const MARGIN_TOP: f64 = 12.0;
/// Space kept free at the bottom for the footer.
pub(crate) const FOOTER_H: f64 = 16.0;

/// Common state of a report being drawn.
pub(crate) struct Ctx {
    pub(crate) w: Writer,
    pub(crate) l: &'static Labels,
    pub(crate) f: Fmt,
    /// Portrait page size.
    pub(crate) page_w: f64,
    pub(crate) page_h: f64,
    /// Current vertical position on the current page.
    pub(crate) y: f64,
    /// Report title (header) and design name.
    pub(crate) title: String,
    pub(crate) name: String,
    pub(crate) company: Option<String>,
    pub(crate) logo: Option<usize>,
    /// Appliqué fabric pieces under the stitches of design pictures (AP-07).
    pub(crate) fabrics: Vec<kasnak_render::FabricRegion>,
}

impl Ctx {
    pub(crate) fn new(page: PageSize, lang: Language, units: Units, title: &str, name: &str) -> Result<Ctx> {
        let (page_w, page_h) = page.size_mm();
        let doc_title = if name.is_empty() { title.to_string() } else { format!("{name} – {title}") };
        Ok(Ctx {
            w: Writer::new(&doc_title)?,
            l: labels(lang),
            f: Fmt::new(lang, units),
            page_w,
            page_h,
            y: MARGIN_TOP,
            title: title.to_string(),
            name: name.to_string(),
            company: None,
            logo: None,
            fabrics: Vec::new(),
        })
    }

    pub(crate) fn x0(&self) -> f64 {
        MARGIN_X
    }

    pub(crate) fn x1(&self) -> f64 {
        self.page_w - MARGIN_X
    }

    pub(crate) fn width(&self) -> f64 {
        self.page_w - 2.0 * MARGIN_X
    }

    /// Lowest y content may use.
    pub(crate) fn bottom(&self) -> f64 {
        self.page_h - FOOTER_H
    }

    /// First page: company / logo band, report title, design name and a meta line.
    pub(crate) fn first_page(&mut self, meta: &[String]) {
        self.w.add_page(self.page_w, self.page_h);
        let (x0, x1) = (self.x0(), self.x1());
        let top = MARGIN_TOP;
        // Brand band: logo (max 36 × 13 mm) and company name.
        let mut bx = x0;
        if let Some(logo) = self.logo {
            let a = self.w.image_aspect(logo);
            let (lw, lh) = if 36.0 / 13.0 > a { (13.0 * a, 13.0) } else { (36.0, 36.0 / a) };
            self.w.image(logo, x0, top + (13.0 - lh) / 2.0, lw, lh);
            bx = x0 + lw + 3.5;
        }
        if let Some(company) = self.company.clone().filter(|c| !c.trim().is_empty()) {
            let max = (x1 - 70.0 - bx).max(20.0);
            let s = self.w.fit(Style::new(11.0, Weight::Bold, INK), company.trim(), max);
            self.w.text(bx, top + 8.2, Style::new(11.0, Weight::Bold, INK), &s);
        }
        let report = Style::new(10.0, Weight::Bold, ACCENT);
        self.w.text_right(x1, top + 5.5, report, &self.title.clone());
        // Design name and meta line.
        let name = if self.name.is_empty() { self.title.clone() } else { self.name.clone() };
        let name = self.w.fit(TITLE, &name, self.width());
        self.w.text(x0, top + 25.0, TITLE, &name);
        let meta = meta.iter().filter(|m| !m.is_empty()).cloned().collect::<Vec<_>>().join("   ·   ");
        if !meta.is_empty() {
            let meta = self.w.fit(BODY, &meta, self.width());
            self.w.text(x0, top + 31.5, Style::new(9.0, Weight::Regular, MUTED), &meta);
        }
        self.w.rect(x0, top + 35.0, self.width(), 0.6, Some(ACCENT), None);
        self.y = top + 41.0;
    }

    /// Following pages: compact header with the design name and "(continued)".
    pub(crate) fn next_page(&mut self) {
        self.w.add_page(self.page_w, self.page_h);
        let (x0, x1) = (self.x0(), self.x1());
        let top = MARGIN_TOP;
        let name = if self.name.is_empty() { self.title.clone() } else { self.name.clone() };
        let name = self.w.fit(BODY_B, &name, self.width() * 0.6);
        self.w.text(x0, top + 5.0, BODY_B, &name);
        let right = format!("{} ({})", self.title, self.l.continued);
        self.w.text_right(x1, top + 5.0, Style::new(9.0, Weight::Regular, MUTED), &right);
        self.w.rect(x0, top + 8.0, self.width(), 0.3, Some(RULE), None);
        self.y = top + 14.0;
    }

    /// Make sure `h` mm fit below the cursor; else start a new page. Returns `true` on a break.
    pub(crate) fn ensure(&mut self, h: f64) -> bool {
        if self.y + h > self.bottom() {
            self.next_page();
            true
        } else {
            false
        }
    }

    /// Section title with a thin rule.
    pub(crate) fn section(&mut self, title: &str, need_below: f64) {
        self.ensure(10.0 + need_below);
        let (x0, w) = (self.x0(), self.width());
        self.w.text(x0, self.y + 4.3, H2, title);
        self.w.rect(x0, self.y + 6.2, w, 0.25, Some(RULE), None);
        self.y += 8.6;
    }

    /// Footer on every page: "Made with Kasnak · name" and "Page n of m".
    pub(crate) fn footers(&mut self) {
        let n = self.w.page_count();
        for i in 0..n {
            self.w.select(i);
            let h = self.w.page_height();
            let (x0, x1) = (self.x0(), self.x1());
            self.w.rect(x0, h - 13.0, x1 - x0, 0.25, Some(RULE), None);
            let left = if self.name.is_empty() {
                self.l.generated.to_string()
            } else {
                format!("{}  ·  {}", self.l.generated, self.name)
            };
            let left = self.w.fit(SMALL, &left, (x1 - x0) * 0.7);
            self.w.text(x0, h - 8.5, SMALL, &left);
            let page = fill(self.l.page_of, &[("n", &(i + 1).to_string()), ("m", &n.to_string())]);
            self.w.text_right(x1, h - 8.5, SMALL, &page);
        }
    }

    pub(crate) fn finish(mut self) -> Result<Vec<u8>> {
        self.footers();
        self.w.finish()
    }
}

/// A thread colour chip with a thin darker border (white threads stay visible).
pub(crate) fn swatch(w: &mut Writer, x: f64, y: f64, sw: f64, sh: f64, color: Color) {
    let border = Color(color.0 * 0.7, color.1 * 0.7, color.2 * 0.7);
    let border = if color.luma() > 0.85 { Color::hex(0xb8bec8) } else { border };
    w.round_rect(x, y, sw, sh, 0.8, Some(color), Some(Stroke::new(border, 0.15)));
}

/// Alignment of a table column.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Align {
    Left,
    Right,
}

/// A table column.
#[derive(Debug, Clone)]
pub(crate) struct Col {
    pub(crate) title: String,
    pub(crate) width: f64,
    pub(crate) align: Align,
}

impl Col {
    pub(crate) fn left(title: &str, width: f64) -> Col {
        Col { title: title.to_string(), width, align: Align::Left }
    }

    pub(crate) fn right(title: &str, width: f64) -> Col {
        Col { title: title.to_string(), width, align: Align::Right }
    }
}

/// A table cell.
#[derive(Debug, Clone)]
pub(crate) enum Cell {
    Text(String),
    Bold(String),
    Muted(String),
    Swatch(Color),
    /// An empty tick box (to mark rows as done).
    Check,
    Empty,
}

/// Row height of tables.
pub(crate) const ROW_H: f64 = 6.0;

/// Scale column widths so they fill `total`.
pub(crate) fn fit_columns(cols: &mut [Col], total: f64) {
    let sum: f64 = cols.iter().map(|c| c.width).sum();
    if sum > 0.0 {
        for c in cols.iter_mut() {
            c.width *= total / sum;
        }
    }
}

fn table_header(ctx: &mut Ctx, cols: &[Col]) {
    let (x0, w) = (ctx.x0(), ctx.width());
    ctx.w.rect(x0, ctx.y, w, ROW_H, Some(PANEL), None);
    let mut x = x0;
    for c in cols {
        let s = ctx.w.fit(SMALL_B, &c.title, c.width - 2.0);
        match c.align {
            Align::Left => ctx.w.text(x + 1.5, ctx.y + 4.1, SMALL_B, &s),
            Align::Right => {
                ctx.w.text_right(x + c.width - 1.5, ctx.y + 4.1, SMALL_B, &s);
                0.0
            }
        };
        x += c.width;
    }
    ctx.y += ROW_H;
}

/// Draw a table, repeating the header after page breaks. `bold_last` draws the last row as a
/// totals row.
pub(crate) fn table(ctx: &mut Ctx, cols: &[Col], rows: &[Vec<Cell>], bold_last: bool) {
    ctx.ensure(ROW_H * 2.0);
    table_header(ctx, cols);
    let (x0, w) = (ctx.x0(), ctx.width());
    for (ri, row) in rows.iter().enumerate() {
        if ctx.ensure(ROW_H) {
            table_header(ctx, cols);
        }
        let total = bold_last && ri + 1 == rows.len();
        if total {
            ctx.w.rect(x0, ctx.y, w, 0.3, Some(RULE), None);
        } else if ri % 2 == 1 {
            ctx.w.rect(x0, ctx.y, w, ROW_H, Some(ZEBRA), None);
        }
        let mut x = x0;
        for (c, cell) in cols.iter().zip(row) {
            let base = ctx.y + 4.2;
            let (style, text) = match cell {
                Cell::Text(s) => (if total { CELL_B } else { CELL }, s.as_str()),
                Cell::Bold(s) => (CELL_B, s.as_str()),
                Cell::Muted(s) => (Style::new(8.5, Weight::Regular, MUTED), s.as_str()),
                Cell::Swatch(color) => {
                    swatch(&mut ctx.w, x + 1.5, ctx.y + 1.1, (c.width - 3.0).min(9.0), ROW_H - 2.2, *color);
                    x += c.width;
                    continue;
                }
                Cell::Check => {
                    let side = (ROW_H - 2.4).min(c.width - 3.0);
                    ctx.w.round_rect(
                        x + 1.5,
                        ctx.y + 1.2,
                        side,
                        side,
                        0.5,
                        None,
                        Some(Stroke::new(MUTED, 0.25)),
                    );
                    x += c.width;
                    continue;
                }
                Cell::Empty => {
                    x += c.width;
                    continue;
                }
            };
            let s = ctx.w.fit(style, text, c.width - 3.0);
            match c.align {
                Align::Left => {
                    ctx.w.text(x + 1.5, base, style, &s);
                }
                Align::Right => ctx.w.text_right(x + c.width - 1.5, base, style, &s),
            }
            x += c.width;
        }
        ctx.y += ROW_H;
    }
    ctx.w.rect(x0, ctx.y, w, 0.25, Some(RULE), None);
    ctx.y += 4.0;
}

/// Paragraphs of wrapped text in a light panel (notes).
pub(crate) fn text_panel(ctx: &mut Ctx, text: &str) {
    let lines = ctx.w.wrap(BODY, text, ctx.width() - 8.0);
    let lh = BODY.line();
    let mut i = 0;
    while i < lines.len() {
        ctx.ensure(lh + 6.0);
        let room = ((ctx.bottom() - ctx.y - 6.0) / lh).floor().max(1.0) as usize;
        let chunk = &lines[i..(i + room).min(lines.len())];
        let h = chunk.len() as f64 * lh + 5.0;
        let (x0, w) = (ctx.x0(), ctx.width());
        ctx.w.round_rect(x0, ctx.y, w, h, 1.5, Some(PANEL), None);
        let mut y = ctx.y + 2.5 + lh * 0.78;
        for line in chunk {
            ctx.w.text(x0 + 4.0, y, BODY, line);
            y += lh;
        }
        ctx.y += h + 4.0;
        i += chunk.len();
    }
}
