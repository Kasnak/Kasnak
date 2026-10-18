//! A small page-drawing layer over `pdf-writer`: millimetre coordinates with the origin at the
//! top-left corner of the page (Y down, like the design), text in the embedded fonts, images
//! and form XObjects. Everything is collected first and written by [`Writer::finish`], which
//! subsets the fonts to the glyphs used and deflates every stream.

use crate::font::{Font, Weight};
use crate::image::{ColorKind, PdfImage, deflate};
use kasnak_core::{Error, Result, Rgb};
use pdf_writer::types::{CidFontType, FontFlags, SystemInfo, UnicodeCmap};
use pdf_writer::{Content, Filter, Finish, Name, Pdf, Rect as PdfRect, Ref, Str, TextStr};
use std::collections::BTreeSet;

/// PostScript points per millimetre.
pub(crate) const PT: f64 = 72.0 / 25.4;

/// An RGB colour (0–1).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Color(pub f32, pub f32, pub f32);

impl Color {
    /// From `0xRRGGBB`.
    pub(crate) const fn hex(v: u32) -> Color {
        Color(((v >> 16) & 0xff) as f32 / 255.0, ((v >> 8) & 0xff) as f32 / 255.0, (v & 0xff) as f32 / 255.0)
    }

    pub(crate) fn rgb(c: Rgb) -> Color {
        Color(f32::from(c.r) / 255.0, f32::from(c.g) / 255.0, f32::from(c.b) / 255.0)
    }

    /// Relative luminance (sRGB approximation, 0–1).
    pub(crate) fn luma(self) -> f32 {
        0.2126 * self.0 + 0.7152 * self.1 + 0.0722 * self.2
    }
}

/// Text style: size in points.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Style {
    pub(crate) size: f64,
    pub(crate) weight: Weight,
    pub(crate) color: Color,
}

impl Style {
    pub(crate) const fn new(size: f64, weight: Weight, color: Color) -> Style {
        Style { size, weight, color }
    }

    /// Line height in mm (1.3 × size).
    pub(crate) fn line(&self) -> f64 {
        self.size * 1.3 / PT
    }
}

/// Stroke settings: colour, width (mm), optional dash (on, off in mm).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Stroke {
    pub(crate) color: Color,
    pub(crate) width: f64,
    pub(crate) dash: Option<(f64, f64)>,
}

impl Stroke {
    pub(crate) const fn new(color: Color, width: f64) -> Stroke {
        Stroke { color, width, dash: None }
    }

    pub(crate) const fn dashed(color: Color, width: f64, on: f64, off: f64) -> Stroke {
        Stroke { color, width, dash: Some((on, off)) }
    }
}

struct PageBuf {
    w: f64,
    h: f64,
    content: Content,
    images: BTreeSet<usize>,
    forms: BTreeSet<usize>,
}

/// A form XObject: drawing commands in their own coordinates, drawn on pages with a matrix.
struct FormBuf {
    content: Vec<u8>,
    bbox: [f64; 4],
}

/// Document under construction.
pub(crate) struct Writer {
    fonts: [Font; 2],
    images: Vec<PdfImage>,
    forms: Vec<FormBuf>,
    pages: Vec<PageBuf>,
    cur: usize,
    title: String,
}

const FONT_NAMES: [&[u8]; 2] = [b"F0", b"F1"];

fn font_index(w: Weight) -> usize {
    match w {
        Weight::Regular => 0,
        Weight::Bold => 1,
    }
}

impl Writer {
    pub(crate) fn new(title: &str) -> Result<Writer> {
        Ok(Writer {
            fonts: [Font::load(Weight::Regular)?, Font::load(Weight::Bold)?],
            images: Vec::new(),
            forms: Vec::new(),
            pages: Vec::new(),
            cur: 0,
            title: title.to_string(),
        })
    }

    // ----- pages ------------------------------------------------------------------------

    /// Start a new page (size in mm) and make it current.
    pub(crate) fn add_page(&mut self, w: f64, h: f64) {
        self.pages.push(PageBuf {
            w,
            h,
            content: Content::new(),
            images: BTreeSet::new(),
            forms: BTreeSet::new(),
        });
        self.cur = self.pages.len() - 1;
    }

    pub(crate) fn page_count(&self) -> usize {
        self.pages.len()
    }

    /// Make page `i` current again (e.g. to add page numbers at the end).
    pub(crate) fn select(&mut self, i: usize) {
        self.cur = i.min(self.pages.len().saturating_sub(1));
    }

    fn page(&mut self) -> &mut PageBuf {
        &mut self.pages[self.cur]
    }

    fn c(&mut self) -> &mut Content {
        &mut self.pages[self.cur].content
    }

    fn x(&self, mm: f64) -> f32 {
        (mm * PT) as f32
    }

    fn y(&self, mm: f64) -> f32 {
        ((self.pages[self.cur].h - mm) * PT) as f32
    }

    // ----- shapes -----------------------------------------------------------------------

    fn set_stroke(&mut self, s: Stroke) {
        let c = self.c();
        c.set_stroke_rgb(s.color.0, s.color.1, s.color.2);
        c.set_line_width((s.width * PT) as f32);
        match s.dash {
            Some((on, off)) => c.set_dash_pattern([(on * PT) as f32, (off * PT) as f32], 0.0),
            None => c.set_dash_pattern([], 0.0),
        };
    }

    fn paint(&mut self, fill: Option<Color>, stroke: Option<Stroke>) {
        if let Some(f) = fill {
            self.c().set_fill_rgb(f.0, f.1, f.2);
        }
        if let Some(s) = stroke {
            self.set_stroke(s);
        }
        let c = self.c();
        match (fill.is_some(), stroke.is_some()) {
            (true, true) => c.fill_nonzero_and_stroke(),
            (true, false) => c.fill_nonzero(),
            (false, true) => c.stroke(),
            (false, false) => c.end_path(),
        };
    }

    /// Rectangle (top-left corner, size in mm).
    pub(crate) fn rect(
        &mut self,
        x: f64,
        y: f64,
        w: f64,
        h: f64,
        fill: Option<Color>,
        stroke: Option<Stroke>,
    ) {
        let (px, py) = (self.x(x), self.y(y + h));
        self.c().rect(px, py, (w * PT) as f32, (h * PT) as f32);
        self.paint(fill, stroke);
    }

    /// Rectangle with rounded corners of radius `r`.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn round_rect(
        &mut self,
        x: f64,
        y: f64,
        w: f64,
        h: f64,
        r: f64,
        fill: Option<Color>,
        stroke: Option<Stroke>,
    ) {
        let r = r.min(w / 2.0).min(h / 2.0).max(0.0);
        let k = r * (1.0 - 0.552_284_8);
        let pts = |s: &Writer, a: f64, b: f64| (s.x(a), s.y(b));
        let (x1, y1, x2, y2) = (x, y, x + w, y + h);
        let p0 = pts(self, x1 + r, y1);
        let p1 = pts(self, x2 - r, y1);
        let c1 = (pts(self, x2 - k, y1), pts(self, x2, y1 + k), pts(self, x2, y1 + r));
        let p2 = pts(self, x2, y2 - r);
        let c2 = (pts(self, x2, y2 - k), pts(self, x2 - k, y2), pts(self, x2 - r, y2));
        let p3 = pts(self, x1 + r, y2);
        let c3 = (pts(self, x1 + k, y2), pts(self, x1, y2 - k), pts(self, x1, y2 - r));
        let p4 = pts(self, x1, y1 + r);
        let c4 = (pts(self, x1, y1 + k), pts(self, x1 + k, y1), p0);
        let c = self.c();
        c.move_to(p0.0, p0.1);
        c.line_to(p1.0, p1.1);
        c.cubic_to(c1.0.0, c1.0.1, c1.1.0, c1.1.1, c1.2.0, c1.2.1);
        c.line_to(p2.0, p2.1);
        c.cubic_to(c2.0.0, c2.0.1, c2.1.0, c2.1.1, c2.2.0, c2.2.1);
        c.line_to(p3.0, p3.1);
        c.cubic_to(c3.0.0, c3.0.1, c3.1.0, c3.1.1, c3.2.0, c3.2.1);
        c.line_to(p4.0, p4.1);
        c.cubic_to(c4.0.0, c4.0.1, c4.1.0, c4.1.1, c4.2.0, c4.2.1);
        c.close_path();
        self.paint(fill, stroke);
    }

    /// Straight line.
    pub(crate) fn line(&mut self, x1: f64, y1: f64, x2: f64, y2: f64, stroke: Stroke) {
        let (a, b, c2, d) = (self.x(x1), self.y(y1), self.x(x2), self.y(y2));
        let c = self.c();
        c.move_to(a, b);
        c.line_to(c2, d);
        self.paint(None, Some(stroke));
    }

    /// Open or closed polyline.
    pub(crate) fn polyline(
        &mut self,
        pts: &[(f64, f64)],
        closed: bool,
        fill: Option<Color>,
        stroke: Option<Stroke>,
    ) {
        if pts.len() < 2 {
            return;
        }
        let mapped: Vec<(f32, f32)> = pts.iter().map(|&(a, b)| (self.x(a), self.y(b))).collect();
        let c = self.c();
        c.move_to(mapped[0].0, mapped[0].1);
        for p in &mapped[1..] {
            c.line_to(p.0, p.1);
        }
        if closed {
            c.close_path();
        }
        self.paint(fill, stroke);
    }

    /// Ellipse centred on `(cx, cy)`.
    pub(crate) fn ellipse(
        &mut self,
        cx: f64,
        cy: f64,
        rx: f64,
        ry: f64,
        fill: Option<Color>,
        stroke: Option<Stroke>,
    ) {
        let k = 0.552_284_8;
        let (x0, y0) = (self.x(cx), self.y(cy));
        let (rx, ry) = ((rx * PT) as f32, (ry * PT) as f32);
        let (kx, ky) = (rx * k, ry * k);
        let c = self.c();
        c.move_to(x0 + rx, y0);
        c.cubic_to(x0 + rx, y0 + ky, x0 + kx, y0 + ry, x0, y0 + ry);
        c.cubic_to(x0 - kx, y0 + ry, x0 - rx, y0 + ky, x0 - rx, y0);
        c.cubic_to(x0 - rx, y0 - ky, x0 - kx, y0 - ry, x0, y0 - ry);
        c.cubic_to(x0 + kx, y0 - ry, x0 + rx, y0 - ky, x0 + rx, y0);
        c.close_path();
        self.paint(fill, stroke);
    }

    /// Clip everything until [`Writer::restore`] to a rectangle.
    pub(crate) fn clip_rect(&mut self, x: f64, y: f64, w: f64, h: f64) {
        let (px, py) = (self.x(x), self.y(y + h));
        let c = self.c();
        c.save_state();
        c.rect(px, py, (w * PT) as f32, (h * PT) as f32);
        c.clip_nonzero();
        c.end_path();
    }

    pub(crate) fn restore(&mut self) {
        self.c().restore_state();
    }

    // ----- text -------------------------------------------------------------------------

    /// Width of `s` in mm.
    pub(crate) fn text_width(&self, style: Style, s: &str) -> f64 {
        self.fonts[font_index(style.weight)].width_em(s) * style.size / PT
    }

    /// Draw `s` with its baseline at `y` starting at `x`. Returns the width (mm).
    pub(crate) fn text(&mut self, x: f64, y: f64, style: Style, s: &str) -> f64 {
        if s.is_empty() {
            return 0.0;
        }
        let fi = font_index(style.weight);
        let bytes = self.fonts[fi].encode(s);
        let (px, py) = (self.x(x), self.y(y));
        let col = style.color;
        let c = self.c();
        c.begin_text();
        c.set_fill_rgb(col.0, col.1, col.2);
        c.set_font(Name(FONT_NAMES[fi]), style.size as f32);
        c.next_line(px, py);
        c.show(Str(&bytes));
        c.end_text();
        self.text_width(style, s)
    }

    /// Text rotated 90° counter-clockwise (reading upwards), starting at (x, y).
    pub(crate) fn text_up(&mut self, x: f64, y: f64, style: Style, s: &str) {
        if s.is_empty() {
            return;
        }
        let fi = font_index(style.weight);
        let bytes = self.fonts[fi].encode(s);
        let (px, py) = (self.x(x), self.y(y));
        let col = style.color;
        let c = self.c();
        c.begin_text();
        c.set_fill_rgb(col.0, col.1, col.2);
        c.set_font(Name(FONT_NAMES[fi]), style.size as f32);
        c.set_text_matrix([0.0, 1.0, -1.0, 0.0, px, py]);
        c.show(Str(&bytes));
        c.end_text();
    }

    /// Right-aligned text ending at `x`.
    pub(crate) fn text_right(&mut self, x: f64, y: f64, style: Style, s: &str) {
        let w = self.text_width(style, s);
        self.text(x - w, y, style, s);
    }

    /// Centred text.
    pub(crate) fn text_center(&mut self, cx: f64, y: f64, style: Style, s: &str) {
        let w = self.text_width(style, s);
        self.text(cx - w / 2.0, y, style, s);
    }

    /// `s` shortened with "…" so it fits `max_w` mm.
    pub(crate) fn fit(&self, style: Style, s: &str, max_w: f64) -> String {
        if self.text_width(style, s) <= max_w {
            return s.to_string();
        }
        let mut out: String = String::new();
        for ch in s.chars() {
            let mut next = out.clone();
            next.push(ch);
            next.push('…');
            if self.text_width(style, &next) > max_w {
                break;
            }
            out.push(ch);
        }
        let mut out = out.trim_end().to_string();
        out.push('…');
        out
    }

    /// Break `s` into lines of at most `max_w` mm (on spaces; long words are split).
    pub(crate) fn wrap(&self, style: Style, s: &str, max_w: f64) -> Vec<String> {
        let mut lines = Vec::new();
        for para in s.lines() {
            let mut line = String::new();
            for word in para.split_whitespace() {
                let candidate = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
                if self.text_width(style, &candidate) <= max_w {
                    line = candidate;
                    continue;
                }
                if !line.is_empty() {
                    lines.push(std::mem::take(&mut line));
                }
                // A word longer than the line: split it.
                let mut part = String::new();
                for ch in word.chars() {
                    let mut next = part.clone();
                    next.push(ch);
                    if self.text_width(style, &next) > max_w && !part.is_empty() {
                        lines.push(std::mem::take(&mut part));
                        part.push(ch);
                    } else {
                        part = next;
                    }
                }
                line = part;
            }
            lines.push(line);
        }
        while lines.last().is_some_and(|l| l.is_empty()) {
            lines.pop();
        }
        lines
    }

    // ----- images and forms -------------------------------------------------------------

    /// Register an image; draw it with [`Writer::image`].
    pub(crate) fn add_image(&mut self, img: PdfImage) -> usize {
        // The same picture twice (e.g. one thumbnail for many library entries) is stored once.
        if let Some(i) = self.images.iter().position(|o| *o == img) {
            return i;
        }
        self.images.push(img);
        self.images.len() - 1
    }

    pub(crate) fn image_aspect(&self, id: usize) -> f64 {
        self.images[id].aspect()
    }

    /// Draw image `id` into the rectangle.
    pub(crate) fn image(&mut self, id: usize, x: f64, y: f64, w: f64, h: f64) {
        let (px, py) = (self.x(x), self.y(y + h));
        self.page().images.insert(id);
        let name = format!("Im{id}");
        let c = self.c();
        c.save_state();
        c.transform([(w * PT) as f32, 0.0, 0.0, (h * PT) as f32, px, py]);
        c.x_object(Name(name.as_bytes()));
        c.restore_state();
    }

    /// Draw image `id` as large as fits the box, centred. Returns the drawn rectangle.
    pub(crate) fn image_fit(&mut self, id: usize, x: f64, y: f64, w: f64, h: f64) -> (f64, f64, f64, f64) {
        let a = self.image_aspect(id);
        let (dw, dh) = if w / h > a { (h * a, h) } else { (w, w / a) };
        let (dx, dy) = (x + (w - dw) / 2.0, y + (h - dh) / 2.0);
        self.image(id, dx, dy, dw, dh);
        (dx, dy, dw, dh)
    }

    /// Register a form XObject from raw content (`bbox` in the form's own units).
    pub(crate) fn add_form(&mut self, content: Content, bbox: [f64; 4]) -> usize {
        self.forms.push(FormBuf { content: content.finish().into_vec(), bbox });
        self.forms.len() - 1
    }

    /// Draw form `id` with `matrix` (form units → page points, PDF convention: Y up).
    pub(crate) fn form(&mut self, id: usize, matrix: [f64; 6]) {
        self.page().forms.insert(id);
        let name = format!("Fm{id}");
        let c = self.c();
        c.save_state();
        c.transform(matrix.map(|v| v as f32));
        c.x_object(Name(name.as_bytes()));
        c.restore_state();
    }

    /// Page height (mm) of the current page.
    pub(crate) fn page_height(&self) -> f64 {
        self.pages[self.cur].h
    }

    // ----- output -----------------------------------------------------------------------

    /// Write the PDF.
    pub(crate) fn finish(self) -> Result<Vec<u8>> {
        if self.pages.is_empty() {
            return Err(Error::Invalid("a report needs at least one page".into()));
        }
        let mut next = 0;
        let mut alloc = || {
            next += 1;
            Ref::new(next)
        };
        let catalog = alloc();
        let tree = alloc();
        let info = alloc();
        let page_refs: Vec<(Ref, Ref)> = self.pages.iter().map(|_| (alloc(), alloc())).collect();
        let font_refs: Vec<[Ref; 5]> =
            (0..2).map(|_| [alloc(), alloc(), alloc(), alloc(), alloc()]).collect();
        let image_refs: Vec<(Ref, Ref)> = self.images.iter().map(|_| (alloc(), alloc())).collect();
        let form_refs: Vec<Ref> = self.forms.iter().map(|_| alloc()).collect();
        let used: Vec<bool> = self.fonts.iter().map(Font::used).collect();

        let mut pdf = Pdf::new();
        pdf.catalog(catalog).pages(tree);
        pdf.pages(tree).kids(page_refs.iter().map(|p| p.0)).count(page_refs.len() as i32);
        pdf.document_info(info)
            .title(TextStr(&self.title))
            .creator(TextStr("Kasnak"))
            .producer(TextStr(concat!("kasnak-report ", env!("CARGO_PKG_VERSION"))));

        for (page, &(page_ref, content_ref)) in self.pages.iter().zip(&page_refs) {
            let mut p = pdf.page(page_ref);
            p.parent(tree);
            p.media_box(PdfRect::new(0.0, 0.0, (page.w * PT) as f32, (page.h * PT) as f32));
            p.contents(content_ref);
            let mut res = p.resources();
            {
                let mut fonts = res.fonts();
                for (i, u) in used.iter().enumerate() {
                    if *u {
                        fonts.pair(Name(FONT_NAMES[i]), font_refs[i][0]);
                    }
                }
            }
            if !page.images.is_empty() || !page.forms.is_empty() {
                let mut xo = res.x_objects();
                for &i in &page.images {
                    let name = format!("Im{i}");
                    xo.pair(Name(name.as_bytes()), image_refs[i].0);
                }
                for &i in &page.forms {
                    let name = format!("Fm{i}");
                    xo.pair(Name(name.as_bytes()), form_refs[i]);
                }
            }
            res.finish();
            p.finish();
        }
        for (page, &(_, content_ref)) in self.pages.into_iter().zip(&page_refs) {
            let raw = page.content.finish();
            pdf.stream(content_ref, &deflate(&raw)).filter(Filter::FlateDecode);
        }

        for (i, font) in self.fonts.iter().enumerate() {
            if used[i] {
                write_font(&mut pdf, font, font_refs[i])?;
            }
        }

        for (img, &(id, mask_id)) in self.images.iter().zip(&image_refs) {
            let mut x = pdf.image_xobject(id, &img.data);
            x.filter(if img.jpeg { Filter::DctDecode } else { Filter::FlateDecode });
            x.width(img.width as i32);
            x.height(img.height as i32);
            match img.color {
                ColorKind::Gray => x.color_space().device_gray(),
                ColorKind::Rgb => x.color_space().device_rgb(),
                ColorKind::Cmyk => x.color_space().device_cmyk(),
            }
            if img.invert_cmyk {
                x.decode([1.0, 0.0, 1.0, 0.0, 1.0, 0.0, 1.0, 0.0]);
            }
            x.bits_per_component(8);
            x.interpolate(true);
            if img.alpha.is_some() {
                x.s_mask(mask_id);
            }
            x.finish();
            if let Some(alpha) = &img.alpha {
                let mut m = pdf.image_xobject(mask_id, alpha);
                m.filter(Filter::FlateDecode);
                m.width(img.width as i32);
                m.height(img.height as i32);
                m.color_space().device_gray();
                m.bits_per_component(8);
                m.finish();
            }
        }

        for (form, &id) in self.forms.iter().zip(&form_refs) {
            let data = deflate(&form.content);
            let mut f = pdf.form_xobject(id, &data);
            f.filter(Filter::FlateDecode);
            let b = form.bbox;
            f.bbox(PdfRect::new(b[0] as f32, b[1] as f32, b[2] as f32, b[3] as f32));
            f.finish();
        }
        Ok(pdf.finish())
    }
}

/// Six capital letters naming a font subset (PDF 9.6.4), derived from the glyphs it holds.
fn subset_tag(font: &Font) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for g in font.remapper.remapped_gids() {
        h ^= u64::from(g);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    (0..6)
        .map(|i| {
            let v = (h >> (i * 8)) % 26;
            char::from(b'A' + v as u8)
        })
        .collect()
}

/// Type 0 font + CID font (TrueType outlines, Identity-H, CID = subset glyph id) + descriptor +
/// subset font program + ToUnicode map.
fn write_font(pdf: &mut Pdf, font: &Font, refs: [Ref; 5]) -> Result<()> {
    let [type0, cid, descriptor, file, cmap] = refs;
    let base = format!("{}+{}", subset_tag(font), font.postscript_name);
    let base = Name(base.as_bytes());
    let system = SystemInfo { registry: Str(b"Adobe"), ordering: Str(b"Identity"), supplement: 0 };

    pdf.type0_font(type0)
        .base_font(base)
        .encoding_predefined(Name(b"Identity-H"))
        .descendant_font(cid)
        .to_unicode(cmap);

    let widths = font.subset_widths();
    let mut c = pdf.cid_font(cid);
    c.subtype(CidFontType::Type2);
    c.base_font(base);
    c.system_info(system);
    c.font_descriptor(descriptor);
    c.default_width(0.0);
    c.cid_to_gid_map_predefined(Name(b"Identity"));
    c.widths().consecutive(0, widths);
    c.finish();

    let (asc, desc, cap) = font.metrics_em();
    let b = font.bbox_em();
    let bold = font.postscript_name.ends_with("Bold");
    let mut d = pdf.font_descriptor(descriptor);
    d.name(base);
    d.flags(FontFlags::NON_SYMBOLIC);
    d.bbox(PdfRect::new(
        (b[0] * 1000.0) as f32,
        (b[1] * 1000.0) as f32,
        (b[2] * 1000.0) as f32,
        (b[3] * 1000.0) as f32,
    ));
    d.italic_angle(0.0);
    d.ascent((asc * 1000.0) as f32);
    d.descent((desc * 1000.0) as f32);
    d.cap_height((cap * 1000.0) as f32);
    d.stem_v(if bold { 140.0 } else { 80.0 });
    d.font_file2(file);
    d.finish();

    let program = font.subset()?;
    pdf.stream(file, &deflate(&program))
        .filter(Filter::FlateDecode)
        .pair(Name(b"Length1"), program.len() as i32);

    let info = SystemInfo { registry: Str(b"Adobe"), ordering: Str(b"UCS"), supplement: 0 };
    let mut map = UnicodeCmap::new(Name(b"Kasnak-UCS"), info);
    for (&g, &ch) in &font.unicode {
        map.pair(g, ch);
    }
    let data = map.finish();
    pdf.cmap(cmap, &deflate(&data)).filter(Filter::FlateDecode);
    Ok(())
}
