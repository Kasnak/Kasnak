//! # kasnak-render
//!
//! Offscreen rendering of stitch patterns to PNG (owned by the **io team**): used by the CLI
//! preview, `.kas` thumbnails, production sheets and AI vision prompts. Flat mode draws
//! colored lines; realistic mode draws shaded thread.
//!
//! ## Design
//! - **Fit:** the image is exactly `width_px × height_px`. The needle penetrations
//!   ([`needle_bounds`]) are scaled uniformly to fit inside the area left by `padding_px` and
//!   centred, but never magnified beyond [`MAX_PX_PER_MM`] (tiny designs stay small in the
//!   middle of the image). Jumps never enlarge the frame, so moves to a far design start or
//!   end point (SQ-11) do not shrink the picture; shown jump lines that leave it are clipped.
//!   [`RgbaImage::px_per_mm`] / [`RgbaImage::origin_px`] report the mapping.
//! - **Stitches:** every stitch is an anti-aliased capsule (line with round caps) of thread
//!   width ([`FLAT_THREAD_WIDTH_MM`] / [`REALISTIC_THREAD_WIDTH_MM`], at least 1 px), drawn in
//!   command order so later stitches cover earlier ones. Colors follow
//!   `StitchPattern::threads` per color block (falls back to a fixed palette when the pattern
//!   has fewer threads than color blocks).
//! - **Realistic mode:** per stitch a soft drop shadow (offset away from the light), then the
//!   thread with cylinder shading: darker flanks, a diffuse gradient and a sheen highlight
//!   from one fixed light at the top-left (see the `shade` module), plus a faint twist
//!   texture when stitches are large enough on screen. Per color block (the stitches between
//!   two color changes) all drop shadows are drawn first, then the threads: a block's shadows
//!   fall on the fabric and on earlier blocks, never on its own threads (otherwise a fill
//!   section whose rows advance towards the light came out darker than the rest, a band).
//! - **Command semantics:** a stitch draws thread from the previous needle penetration. Jumps
//!   move without thread (shown as thin dashed lines when `show_jumps`); trims, color changes
//!   and the end break the thread, so the next stitch starts a new run. Stops do not break it.
//!   Commands with non-finite or absurd coordinates (|v| > 10 m) are skipped.
//! - **Output:** PNG via the `png` crate; RGB when the image is fully opaque, RGBA otherwise.
//!   Rendering is deterministic for a given input. [`encode_jpeg`] is a small built-in
//!   baseline JPEG encoder (written from ITU-T T.81; the available crates carry the IJG
//!   license, which is not on our license allow-list).
//! - **OS thumbnail** (PLAN.md D-35): [`render_thumbnail_rgba`] / [`render_thumbnail_jpeg`]
//!   draw 512 × 512 px, realistic, on an opaque light fabric background with a small margin.
//!
//! Limits: each side ≤ [`MAX_SIDE_PX`], total ≤ [`MAX_PIXELS`]; larger requests are errors.
//!
//! - **Fabric under the stitches** (AP-07): [`render_rgba_with_fabrics`] and friends fill
//!   [`FabricRegion`]s (appliqué pieces: plain colour with a woven texture, or a tiled photo)
//!   after the background and before the first stitch; see the `fabric` module. Without regions
//!   every render is byte-identical to the plain functions.
//!
//! ## Frozen public API (do not change signatures without the PM)
//! - [`RenderOptions`], [`render_png`]

#![warn(missing_docs)]

mod canvas;
mod fabric;
mod jpeg;
mod shade;

pub use fabric::{FABRIC_FALLBACK, FABRIC_TILE_MM, FabricFill, FabricRegion, FabricTile};
pub use jpeg::encode_jpeg;

use canvas::Canvas;
use kasnak_core::{CmdKind, Error, Point, Rect, Result, Rgb, StitchPattern};
use serde::{Deserialize, Serialize};
use shade::ThreadShade;

/// Options for PNG rendering.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RenderOptions {
    /// Image width in pixels. The design is scaled to fit, keeping its aspect ratio.
    pub width_px: u32,
    /// Image height in pixels.
    pub height_px: u32,
    /// Background color; `None` = transparent.
    pub background: Option<Rgb>,
    /// Shaded thread look instead of flat lines.
    pub realistic: bool,
    /// Draw jumps as thin dashed lines.
    pub show_jumps: bool,
    /// Empty margin around the design (pixels).
    pub padding_px: u32,
    /// Colorway to show (CO-08, D-49); `None` = the main palette. The renderer itself draws the
    /// threads of the pattern it is given: the engine reads this field and passes the pattern
    /// planned for that colorway.
    pub colorway: Option<usize>,
}

impl Default for RenderOptions {
    fn default() -> Self {
        RenderOptions {
            width_px: 800,
            height_px: 800,
            background: Some(Rgb::new(255, 255, 255)),
            realistic: true,
            show_jumps: false,
            padding_px: 16,
            colorway: None,
        }
    }
}

/// Thread width in flat mode (mm).
pub const FLAT_THREAD_WIDTH_MM: f64 = 0.35;
/// Thread width in realistic mode (mm).
pub const REALISTIC_THREAD_WIDTH_MM: f64 = 0.4;
/// Maximum image side (pixels).
pub const MAX_SIDE_PX: u32 = 16_384;
/// Maximum magnification (pixels per mm). Designs that would be magnified more (tiny
/// extents) are drawn at this scale, centred, with the output size unchanged; a thread is then
/// at most 20 px wide, which bounds the cost of every stitch.
pub const MAX_PX_PER_MM: f64 = 50.0;
/// Maximum number of pixels of one image.
pub const MAX_PIXELS: u64 = 64 * 1024 * 1024;

/// Coordinates beyond this (mm) are treated as corrupt and skipped.
const MAX_COORD_MM: f64 = 10_000.0;

/// Colors used when a pattern has fewer threads than color blocks.
const FALLBACK_COLORS: [Rgb; 8] = [
    Rgb::new(0x1b, 0x1b, 0x1b),
    Rgb::new(0xc8, 0x10, 0x2e),
    Rgb::new(0x00, 0x47, 0xab),
    Rgb::new(0x00, 0x84, 0x3d),
    Rgb::new(0xff, 0x82, 0x00),
    Rgb::new(0x6d, 0x20, 0x77),
    Rgb::new(0xff, 0xcd, 0x00),
    Rgb::new(0x8b, 0x5a, 0x2b),
];

/// A rendered image: straight (non-premultiplied) RGBA, 8 bits per channel, row-major.
#[derive(Debug, Clone, PartialEq)]
pub struct RgbaImage {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// `width * height * 4` bytes.
    pub data: Vec<u8>,
    /// Scale used: pixels per millimetre.
    pub px_per_mm: f64,
    /// Pixel position of the design origin `(0, 0)`: `px = origin + mm * px_per_mm`.
    pub origin_px: (f64, f64),
}

impl RgbaImage {
    /// RGBA of the pixel at `(x, y)`, if inside the image.
    pub fn pixel(&self, x: u32, y: u32) -> Option<[u8; 4]> {
        if x >= self.width || y >= self.height {
            return None;
        }
        let i = (y as usize * self.width as usize + x as usize) * 4;
        self.data.get(i..i + 4).map(|p| [p[0], p[1], p[2], p[3]])
    }

    /// Map a design point (mm) to pixel coordinates.
    pub fn to_px(&self, p: Point) -> (f64, f64) {
        (self.origin_px.0 + p.x * self.px_per_mm, self.origin_px.1 + p.y * self.px_per_mm)
    }
}

/// Render a pattern to PNG bytes.
pub fn render_png(pattern: &StitchPattern, options: &RenderOptions) -> Result<Vec<u8>> {
    encode_png(&render_rgba(pattern, options)?)
}

/// [`render_png`] with fabric regions (appliqué pieces, AP-07) under the stitches.
pub fn render_png_with_fabrics(
    pattern: &StitchPattern,
    options: &RenderOptions,
    fabrics: &[FabricRegion],
) -> Result<Vec<u8>> {
    encode_png(&render_rgba_with_fabrics(pattern, options, None, fabrics)?)
}

/// [`render_rgba`] (or [`render_rgba_framed`] when `frame` is given) with fabric regions
/// (appliqué pieces, AP-07) drawn after the background and before the stitches. The regions do
/// not change the framing.
pub fn render_rgba_with_fabrics(
    pattern: &StitchPattern,
    options: &RenderOptions,
    frame: Option<Rect>,
    fabrics: &[FabricRegion],
) -> Result<RgbaImage> {
    check_size(options)?;
    let bounds = match frame {
        Some(f) => framed_bounds(pattern, f),
        None => needle_bounds(pattern),
    };
    Ok(draw(pattern, options, bounds, fabrics))
}

/// [`render_rgba_with_fabrics`] of one part of the design: exactly `region` (design mm) is fitted
/// into the picture; stitches that leave it are cut off. An empty or non-finite region is an error.
pub fn render_rgba_region(
    pattern: &StitchPattern,
    options: &RenderOptions,
    region: Rect,
    fabrics: &[FabricRegion],
) -> Result<RgbaImage> {
    check_size(options)?;
    if region.is_empty() || !valid(region.min.x, region.min.y) || !valid(region.max.x, region.max.y) {
        return Err(Error::Invalid("the region to show is empty or too far away".into()));
    }
    Ok(draw(pattern, options, region, fabrics))
}

/// [`render_thumbnail_jpeg`] with fabric regions (appliqué pieces, AP-07) under the stitches.
pub fn render_thumbnail_jpeg_with_fabrics(
    pattern: &StitchPattern,
    fabrics: &[FabricRegion],
) -> Result<Vec<u8>> {
    let img = draw(pattern, &thumbnail_options(), needle_bounds(pattern), fabrics);
    encode_jpeg(&img, THUMBNAIL_JPEG_QUALITY)
}

/// Render a pattern to an RGBA image (e.g. for production sheets or further compositing).
pub fn render_rgba(pattern: &StitchPattern, options: &RenderOptions) -> Result<RgbaImage> {
    check_size(options)?;
    Ok(draw(pattern, options, needle_bounds(pattern), &[]))
}

/// Like [`render_rgba`], but fit `frame` (design mm) as well as the needle drops, e.g. to show
/// hoop outlines that reach beyond the stitches. The union of both is fitted, so stitches are
/// never cut off; an empty or non-finite frame is ignored.
pub fn render_rgba_framed(
    pattern: &StitchPattern,
    options: &RenderOptions,
    frame: Rect,
) -> Result<RgbaImage> {
    check_size(options)?;
    Ok(draw(pattern, options, framed_bounds(pattern, frame), &[]))
}

/// Needle-drop bounds united with a valid, non-empty `frame`.
fn framed_bounds(pattern: &StitchPattern, frame: Rect) -> Rect {
    let mut bounds = needle_bounds(pattern);
    let finite = [frame.min.x, frame.min.y, frame.max.x, frame.max.y].iter().all(|v| valid(*v, 0.0));
    if !frame.is_empty() && finite {
        bounds.include(frame.min);
        bounds.include(frame.max);
    }
    bounds
}

fn check_size(options: &RenderOptions) -> Result<()> {
    let (w, h) = (options.width_px, options.height_px);
    if w == 0 || h == 0 {
        return Err(Error::Invalid(format!("render size must not be zero ({w}×{h})")));
    }
    if w > MAX_SIDE_PX || h > MAX_SIDE_PX || u64::from(w) * u64::from(h) > MAX_PIXELS {
        return Err(Error::Invalid(format!(
            "render size {w}×{h} is too large (max {MAX_SIDE_PX} px per side, {} Mpx)",
            MAX_PIXELS / (1024 * 1024)
        )));
    }
    Ok(())
}

/// Side of the square OS thumbnail stored in `.kas` files (PLAN.md D-35).
pub const THUMBNAIL_SIZE_PX: u32 = 512;
/// Light fabric color behind thumbnails (`#f4f1ea`).
pub const THUMBNAIL_BACKGROUND: Rgb = Rgb::new(0xf4, 0xf1, 0xea);
/// Margin around the design in thumbnails (pixels).
pub const THUMBNAIL_PADDING_PX: u32 = 20;
/// JPEG quality of thumbnails.
pub const THUMBNAIL_JPEG_QUALITY: u8 = 85;

/// Options of the OS thumbnail: 512 × 512, realistic, opaque light fabric background, small
/// margin, no jumps.
pub fn thumbnail_options() -> RenderOptions {
    RenderOptions {
        width_px: THUMBNAIL_SIZE_PX,
        height_px: THUMBNAIL_SIZE_PX,
        background: Some(THUMBNAIL_BACKGROUND),
        realistic: true,
        show_jumps: false,
        padding_px: THUMBNAIL_PADDING_PX,
        colorway: None,
    }
}

/// Render the OS thumbnail (see [`thumbnail_options`]). An empty pattern gives a plain
/// fabric-colored image.
pub fn render_thumbnail_rgba(pattern: &StitchPattern) -> RgbaImage {
    draw(pattern, &thumbnail_options(), needle_bounds(pattern), &[])
}

/// Render the OS thumbnail and encode it as JPEG (quality [`THUMBNAIL_JPEG_QUALITY`]): the
/// bytes for the `thumbnail.jpg` entry of a `.kas` file.
pub fn render_thumbnail_jpeg(pattern: &StitchPattern) -> Result<Vec<u8>> {
    encode_jpeg(&render_thumbnail_rgba(pattern), THUMBNAIL_JPEG_QUALITY)
}

/// Draw with already validated options, fitting `bounds` (design mm) into the image.
fn draw(
    pattern: &StitchPattern,
    options: &RenderOptions,
    bounds: Rect,
    fabrics: &[FabricRegion],
) -> RgbaImage {
    let (w, h) = (options.width_px, options.height_px);
    let thread_mm = if options.realistic { REALISTIC_THREAD_WIDTH_MM } else { FLAT_THREAD_WIDTH_MM };
    // Callers fit the needle drops: jumps (shown or not) never enlarge the picture, so a far
    // start or end point (SQ-11) does not shrink the design; jump lines leaving it are clipped.
    let (scale, origin) = fit(bounds, thread_mm, w, h, options.padding_px);

    let bg = match options.background {
        Some(c) => [c.r, c.g, c.b, 255],
        None => [0, 0, 0, 0],
    };
    let mut canvas = Canvas::new(w as usize, h as usize, bg);
    if !fabrics.is_empty() {
        fabric::paint(&mut canvas, fabrics, scale, origin);
    }
    let mut painter = Painter::new(&mut canvas, scale, origin, thread_mm, options.realistic);
    let paint = |painter: &mut Painter, event: &Event| match *event {
        Event::Stitch { from, to, thread } => painter.stitch(from, to, thread_color(pattern, thread)),
        Event::Jump { from, to, thread } => {
            if options.show_jumps {
                painter.jump(from, to, thread_color(pattern, thread));
            }
        }
        Event::Break => painter.reset_dash(),
    };
    if options.realistic {
        // One color block at a time: its shadows, then its threads (and jumps) in order.
        let mut block: Vec<Event> = Vec::new();
        let mut block_thread = None;
        let flush = |painter: &mut Painter, block: &mut Vec<Event>| {
            for e in block.iter() {
                if let Event::Stitch { from, to, .. } = *e {
                    painter.shadow(from, to);
                }
            }
            for e in block.iter() {
                paint(painter, e);
            }
            block.clear();
        };
        walk(pattern, |event| {
            let thread = match event {
                Event::Stitch { thread, .. } | Event::Jump { thread, .. } => Some(thread),
                Event::Break => None,
            };
            if thread.is_some() && thread != block_thread {
                flush(&mut painter, &mut block);
                block_thread = thread;
            }
            block.push(event);
        });
        flush(&mut painter, &mut block);
    } else {
        walk(pattern, |event| paint(&mut painter, &event));
    }

    RgbaImage { width: w, height: h, data: canvas.into_straight_rgba(), px_per_mm: scale, origin_px: origin }
}

/// Encode an [`RgbaImage`] as PNG (RGB if every pixel is opaque, RGBA otherwise).
pub fn encode_png(image: &RgbaImage) -> Result<Vec<u8>> {
    let expected = image.width as usize * image.height as usize * 4;
    if image.width == 0 || image.height == 0 || image.data.len() != expected {
        return Err(Error::Invalid("image buffer does not match its size".into()));
    }
    let pixels = image.data.as_chunks::<4>().0;
    let opaque = pixels.iter().all(|p| p[3] == 255);
    let rgb: Vec<u8>;
    let (color, data) = if opaque {
        rgb = pixels.iter().flat_map(|p| [p[0], p[1], p[2]]).collect();
        (png::ColorType::Rgb, &rgb[..])
    } else {
        (png::ColorType::Rgba, &image.data[..])
    };
    let err = |e: png::EncodingError| Error::Other(format!("PNG encoding failed: {e}"));
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, image.width, image.height);
        enc.set_color(color);
        enc.set_depth(png::BitDepth::Eight);
        enc.set_compression(png::Compression::Fast);
        let mut writer = enc.write_header().map_err(err)?;
        writer.write_image_data(data).map_err(err)?;
        writer.finish().map_err(err)?;
    }
    Ok(out)
}

fn thread_color(pattern: &StitchPattern, block: usize) -> Rgb {
    pattern.threads.get(block).map(|t| t.color).unwrap_or(FALLBACK_COLORS[block % FALLBACK_COLORS.len()])
}

/// Scale (px/mm) and pixel position of the design origin that fit `bounds` into the image.
fn fit(bounds: Rect, thread_mm: f64, w: u32, h: u32, padding: u32) -> (f64, (f64, f64)) {
    let (w, h) = (f64::from(w), f64::from(h));
    let pad = f64::from(padding);
    let avail_w = (w - 2.0 * pad).max(1.0);
    let avail_h = (h - 2.0 * pad).max(1.0);
    if bounds.is_empty() {
        return (1.0, (w / 2.0, h / 2.0));
    }
    // Include the thread itself so edge stitches are not clipped.
    let bw = bounds.width() + thread_mm;
    let bh = bounds.height() + thread_mm;
    let scale = (avail_w / bw).min(avail_h / bh);
    // Never magnify beyond MAX_PX_PER_MM: tiny designs would otherwise get threads hundreds of
    // pixels wide and every stitch would cost a large part of the image.
    let scale = if scale.is_finite() && scale > 0.0 { scale.min(MAX_PX_PER_MM) } else { 1.0 };
    let c = bounds.center();
    (scale, (w / 2.0 - c.x * scale, h / 2.0 - c.y * scale))
}

fn valid(x: f64, y: f64) -> bool {
    x.is_finite() && y.is_finite() && x.abs() <= MAX_COORD_MM && y.abs() <= MAX_COORD_MM
}

/// Bounds of the needle penetrations of a pattern: every valid `Stitch` command up to the
/// first `End` (commands with non-finite or absurd coordinates are skipped). Jumps, including
/// the moves to a design's start and end points (SQ-11), never count: they do not put thread
/// in the fabric. Renders, OS thumbnails, `.kas` metadata and report sizes all use these bounds.
pub fn needle_bounds(pattern: &StitchPattern) -> Rect {
    let mut r = Rect::EMPTY;
    for c in &pattern.commands {
        match c.kind {
            CmdKind::Stitch if valid(c.x, c.y) => r.include(c.pos()),
            CmdKind::End => break,
            _ => {}
        }
    }
    r
}

/// Geometry produced by walking the command stream.
#[derive(Clone, Copy)]
enum Event {
    /// Thread from `from` to `to` (two consecutive needle penetrations).
    Stitch { from: Point, to: Point, thread: usize },
    /// Frame movement without stitching.
    Jump { from: Point, to: Point, thread: usize },
    /// The thread was cut or changed (trim, color change, end, invalid command).
    Break,
}

/// Walk the commands and report stitches and jumps (see the crate docs for the semantics).
fn walk(pattern: &StitchPattern, mut f: impl FnMut(Event)) {
    let mut thread = 0usize;
    // Last needle penetration with the thread still attached.
    let mut pen: Option<Point> = None;
    // Current frame position.
    let mut pos: Option<Point> = None;
    let mut jumped = false;
    for c in &pattern.commands {
        match c.kind {
            CmdKind::Stitch | CmdKind::Jump if !valid(c.x, c.y) => {
                pen = None;
                pos = None;
                f(Event::Break);
            }
            CmdKind::Stitch => {
                let p = c.pos();
                if jumped {
                    if let Some(from) = pos.filter(|q| *q != p) {
                        f(Event::Jump { from, to: p, thread });
                    }
                    jumped = false;
                } else if let Some(from) = pen {
                    f(Event::Stitch { from, to: p, thread });
                }
                pen = Some(p);
                pos = Some(p);
            }
            CmdKind::Jump => {
                let p = c.pos();
                if let Some(from) = pos.filter(|q| *q != p) {
                    f(Event::Jump { from, to: p, thread });
                }
                jumped = true;
                pos = Some(p);
            }
            CmdKind::Trim => {
                pen = None;
                f(Event::Break);
            }
            CmdKind::ColorChange => {
                pen = None;
                thread += 1;
                f(Event::Break);
            }
            CmdKind::Stop => {}
            CmdKind::End => {
                f(Event::Break);
                break;
            }
        }
    }
}

/// Draws stitches and jumps onto a canvas.
struct Painter<'a> {
    canvas: &'a mut Canvas,
    scale: f64,
    origin: (f64, f64),
    realistic: bool,
    /// Thread radius in pixels.
    radius: f32,
    /// Cached shading tables per thread color.
    shades: Vec<(Rgb, ThreadShade)>,
    /// Dash state for jump lines: distance into the current dash period.
    dash_phase: f32,
    /// Stitches shorter than this (pixels) are not drawn (needle in the same hole).
    min_len: f32,
}

impl<'a> Painter<'a> {
    fn new(canvas: &'a mut Canvas, scale: f64, origin: (f64, f64), thread_mm: f64, realistic: bool) -> Self {
        let radius = ((thread_mm * scale).max(1.0) * 0.5) as f32;
        Painter {
            canvas,
            scale,
            origin,
            realistic,
            radius,
            shades: Vec::new(),
            dash_phase: 0.0,
            min_len: (0.01 * scale) as f32,
        }
    }

    fn px(&self, p: Point) -> [f32; 2] {
        [(self.origin.0 + p.x * self.scale) as f32, (self.origin.1 + p.y * self.scale) as f32]
    }

    fn shade(&mut self, color: Rgb) -> usize {
        // Consecutive stitches almost always share the color: check the last one first.
        if self.shades.last().is_some_and(|(c, _)| *c == color) {
            return self.shades.len() - 1;
        }
        if let Some(i) = self.shades.iter().position(|(c, _)| *c == color) {
            let entry = self.shades.remove(i);
            self.shades.push(entry);
            return self.shades.len() - 1;
        }
        self.shades.push((color, ThreadShade::new(color)));
        self.shades.len() - 1
    }

    fn stitch(&mut self, from: Point, to: Point, color: Rgb) {
        let (a, b) = (self.px(from), self.px(to));
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let len = (dx * dx + dy * dy).sqrt();
        if len < self.min_len {
            return;
        }
        let r = self.radius;
        if !self.realistic {
            let rgb = [color.r, color.g, color.b].map(|c| c as f32 / 255.0);
            self.canvas.capsule(a, b, r, 1.0, |_, _| (rgb, 1.0));
            return;
        }
        let (ux, uy) = if len > 1e-6 { (dx / len, dy / len) } else { (1.0, 0.0) };
        let scale = self.scale as f32;

        // Thread body with cylinder shading and a faint twist texture (its drop shadow was drawn
        // with the color block's shadows, `shadow`).
        let si = self.shade(color);
        let row = self.shades[si].1.row(ux, uy);
        let twist_period = 0.45 * scale;
        let twist = twist_period >= 3.0;
        let inv_period = 1.0 / twist_period;
        let canvas = &mut *self.canvas;
        canvas.capsule(a, b, r, 1.0, |u, s| {
            let mut c = shade::sample(row, u);
            if twist {
                // Triangle wave along a diagonal: fibres twisted around the thread axis.
                let t = (s + u * r * 1.2) * inv_period;
                let tri = (t - t.floor() - 0.5).abs() * 2.0; // 0..1
                let k = 0.93 + 0.07 * tri;
                c = c.map(|v| v * k);
            }
            (c, 1.0)
        });
    }

    /// Realistic mode: the soft drop shadow of a stitch, offset away from the light (towards the
    /// bottom-right).
    fn shadow(&mut self, from: Point, to: Point) {
        let (a, b) = (self.px(from), self.px(to));
        if (b[0] - a[0]).hypot(b[1] - a[1]) < self.min_len {
            return;
        }
        let scale = self.scale as f32;
        let off = [(0.07 * scale).max(0.35), (0.1 * scale).max(0.5)];
        let soft = (0.12 * scale).max(1.0);
        self.canvas.capsule(
            [a[0] + off[0], a[1] + off[1]],
            [b[0] + off[0], b[1] + off[1]],
            self.radius,
            soft,
            |_, _| ([0.0; 3], 0.28),
        );
    }

    fn jump(&mut self, from: Point, to: Point, color: Rgb) {
        let (a, b) = (self.px(from), self.px(to));
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let len = (dx * dx + dy * dy).sqrt();
        if len < 1e-3 {
            return;
        }
        let scale = self.scale as f32;
        let r = (0.12 * scale).max(1.0) * 0.5;
        let on = (1.0 * scale).max(4.0);
        let off = on * 0.75;
        let period = on + off;
        let rgb = [color.r, color.g, color.b].map(|c| c as f32 / 255.0 * 0.7);
        let (ux, uy) = (dx / len, dy / len);
        // Dashes are the intervals [k·period − phase, k·period − phase + on] along the segment;
        // the phase carries over to the next jump segment so dashes stay regular.
        let phase = self.dash_phase;
        let max_dashes = 100_000.0f32;
        let first = (phase / period).floor();
        let last = ((phase + len) / period).ceil().min(first + max_dashes);
        let mut k = first;
        while k <= last {
            let start = (k * period - phase).max(0.0);
            let end = (k * period - phase + on).min(len);
            if end > start {
                let p0 = [a[0] + ux * start, a[1] + uy * start];
                let p1 = [a[0] + ux * end, a[1] + uy * end];
                self.canvas.capsule(p0, p1, r, 1.0, |_, _| (rgb, 0.85));
            }
            k += 1.0;
        }
        self.dash_phase = (phase + len).rem_euclid(period);
    }

    fn reset_dash(&mut self) {
        self.dash_phase = 0.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kasnak_core::{StitchCmd, Thread};

    fn collect(p: &StitchPattern) -> Vec<String> {
        let mut out = Vec::new();
        walk(p, |e| {
            out.push(match e {
                Event::Stitch { from, to, thread } => {
                    format!("S{thread} {},{} {},{}", from.x, from.y, to.x, to.y)
                }
                Event::Jump { from, to, thread } => {
                    format!("J{thread} {},{} {},{}", from.x, from.y, to.x, to.y)
                }
                Event::Break => "B".into(),
            })
        });
        out
    }

    #[test]
    fn walk_semantics() {
        let p = StitchPattern {
            commands: vec![
                StitchCmd::new(0.0, 0.0, CmdKind::Jump),
                StitchCmd::new(0.0, 0.0, CmdKind::Stitch),
                StitchCmd::new(1.0, 0.0, CmdKind::Stitch),
                StitchCmd::new(1.0, 0.0, CmdKind::Trim),
                StitchCmd::new(5.0, 0.0, CmdKind::Jump),
                StitchCmd::new(5.0, 1.0, CmdKind::Stitch),
                StitchCmd::new(6.0, 1.0, CmdKind::Stitch),
                StitchCmd::new(6.0, 1.0, CmdKind::ColorChange),
                StitchCmd::new(7.0, 1.0, CmdKind::Stitch),
                StitchCmd::new(f64::NAN, 1.0, CmdKind::Stitch),
                StitchCmd::new(8.0, 1.0, CmdKind::Stitch),
                StitchCmd::new(8.0, 1.0, CmdKind::Stop),
                StitchCmd::new(9.0, 1.0, CmdKind::Stitch),
                StitchCmd::new(9.0, 1.0, CmdKind::End),
                StitchCmd::new(10.0, 1.0, CmdKind::Stitch),
            ],
            threads: vec![Thread::default(), Thread::default()],
            name: String::new(),
        };
        assert_eq!(
            collect(&p),
            vec![
                "S0 0,0 1,0", // the jump at the very start has no origin; first stitch is a penetration
                "B",
                "J0 1,0 5,0",
                "J0 5,0 5,1", // first stitch after a jump: frame move, no thread
                "S0 5,1 6,1",
                "B",
                "B", // NaN breaks
                "S1 8,1 9,1",
                "B",
            ]
        );
    }

    #[test]
    fn fit_keeps_aspect_and_centres() {
        let b = Rect::from_xywh(-10.0, -5.0, 20.0, 10.0);
        let (s, o) = fit(b, 0.0, 200, 200, 0);
        assert!((s - 10.0).abs() < 1e-9);
        assert_eq!(o, (100.0, 100.0));
        let (s, _) = fit(b, 0.0, 200, 200, 50);
        assert!((s - 5.0).abs() < 1e-9);
        // Degenerate: a single point.
        let (s, _) = fit(Rect::from_xywh(3.0, 3.0, 0.0, 0.0), 0.4, 100, 100, 10);
        assert_eq!(s, MAX_PX_PER_MM, "tiny extents are not magnified without bound");
        let (s, o) = fit(Rect::EMPTY, 0.4, 100, 50, 10);
        assert_eq!((s, o), (1.0, (50.0, 25.0)));
    }
}
