//! # kasnak-image
//!
//! Auto-digitizing (owned by the **image team**): turns a raster image (PNG/JPEG/WebP/BMP/GIF)
//! into editable embroidery objects with classic computer vision — no AI provider needed.
//! See `PLAN.md` §6.13 and `docs/engine/auto-digitize.md`.
//!
//! ## Pipeline
//! 1. **Decode** with hard limits (64 MP, 32768 px per side, 512 MiB decoder budget; the header
//!    is checked before pixels are allocated) and apply the EXIF orientation.
//! 2. **Background**: transparent pixels are always background; with `remove_background` the
//!    dominant border color (adaptive ΔE tolerance) is flood-filled from the image border.
//!    Enclosed areas of that color are background only when they have the *same paint*
//!    (letter counters); a slightly different near-background color (a white subject on an
//!    off-white page) is kept.
//! 3. **Auto-crop** to the content and resample to a bounded working resolution (longest side
//!    300–1200 px depending on `detail` and the final size); 5×5 bilateral denoise in CIELAB.
//! 4. **Color reduction**: k-means in CIELAB, k-means++ seeding with a fixed seed
//!    (deterministic), clusters closer than ΔE00 8 merged, clusters too small for one region
//!    dropped. Anti-aliased pixels are detected and take the color of a nearby pure pixel.
//! 5. **Segmentation**: 4-connected regions; regions below `min_region_mm2` merge into the
//!    neighbour sharing the longest border (or are dropped next to the background).
//! 6. **Classification** from distance-transform stroke widths: lines ≤ 1.2 mm follow the
//!    skeleton (satin centre line of the real width from 0.8 mm, run below); stroke-like
//!    regions — including branched line-art networks with holes — become **satin columns**
//!    (`Shape::Column`, variable width, one per stroke, tapered tips, small fills under wide
//!    junctions); the rest become fills with one design-wide angle.
//! 7. **Order**: fills by depth (the color whose fills span the largest hull — a background
//!    circle — first), then satins, then line art and run lines, then optional outlines;
//!    constraints only between touching objects; the current thread is kept whenever the
//!    layering allows.
//! 8. **Vectorise**: every fill grows under the touching objects sewn after it (overlap, and
//!    up to the medial axis of line art so the satin covers the seam), is traced along pixel
//!    cracks with holes, simplified (Douglas–Peucker) and smoothed into cubic Bezier nodes.
//!    Outer rings run clockwise on screen, holes counter-clockwise.
//!
//! The result is centred on the origin, `width_mm` wide, in sewing order; `Object::thread`
//! indexes the returned thread list (ordered by first use). Object ids are fresh random UUIDs;
//! everything else is deterministic for the same input and options.
//!
//! ## Frozen public API (do not change signatures without the PM)
//! - [`AutoDigitizeOptions`], [`auto_digitize`]
//!
//! Additions: [`analyze_image`], [`ImageInfo`], [`digitize_region`] (click-to-digitize on a
//! tracing backdrop, image pixel space).

mod classify;
mod color;
mod columns;
mod distance;
mod order;
mod prepare;
mod quantize;
mod raster;
mod region;
mod segment;
mod skeleton;
mod trace;

use classify::{Class, ClassParams, Classification, RegionClass};
use distance::LocalMask;
use kasnak_core::{
    Error, FillParams, Object, Path, Point, Result, Rgb, RunParams, SatinParams, Shape, StitchKind, SubPath,
    Thread,
};
use order::Item;
use prepare::{PREVIEW_SIDE, WorkParams};
use quantize::{BG, QuantParams};
use serde::{Deserialize, Serialize};

/// Options for auto-digitizing.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AutoDigitizeOptions {
    /// Final design width in mm (height follows the aspect ratio).
    pub width_mm: f64,
    /// Maximum number of thread colors (background excluded). `0` = automatic (up to 12).
    pub max_colors: usize,
    /// Detect and drop the background color.
    pub remove_background: bool,
    /// 0.0 = simple shapes, 1.0 = keep fine detail.
    pub detail: f64,
    /// Regions smaller than this (mm²) are merged into neighbours or dropped.
    pub min_region_mm2: f64,
    /// Add run-stitch outlines around fills.
    pub outlines: bool,
}

impl Default for AutoDigitizeOptions {
    fn default() -> Self {
        AutoDigitizeOptions {
            width_mm: 80.0,
            max_colors: 6,
            remove_background: true,
            detail: 0.5,
            min_region_mm2: 2.0,
            outlines: false,
        }
    }
}

/// Facts about an image for the auto-digitize dialog.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ImageInfo {
    /// Image size after EXIF orientation (pixels).
    pub width_px: u32,
    pub height_px: u32,
    /// The image has (partly) transparent pixels.
    pub has_transparency: bool,
    /// Detected background color (removed when `remove_background` is on), if any.
    pub background: Option<Rgb>,
    /// Size of the content after background removal (pixels, approximate). The digitized
    /// design is `width_mm` × `width_mm · content_height_px / content_width_px`.
    pub content_width_px: u32,
    pub content_height_px: u32,
    /// Suggested `max_colors`.
    pub suggested_colors: usize,
    /// Main colors, most frequent first (`suggested_colors` entries).
    pub palette: Vec<Rgb>,
}

/// Upper bound for `max_colors`.
pub const MAX_COLORS: usize = 32;
/// Number of colors tried when `max_colors` is 0 (automatic).
pub const AUTO_MAX_COLORS: usize = 12;
/// Clusters closer than this (CIEDE2000) are merged.
const MERGE_DE00: f64 = 8.0;
/// Shortest run line kept (mm).
const MIN_RUN_LEN_MM: f64 = 1.0;
/// Lines at least this wide become satin centre lines of their real width (PLAN §6.3 minimum
/// column width); thinner lines are run / bean stitches.
const SATIN_LINE_MIN_MM: f64 = 0.8;
/// Widest satin column (mm); wider parts of line art are filled under the columns.
const COLUMN_MAX_MM: f64 = 10.0;
/// Stroke-like regions whose columns leave more than this fraction uncovered stay fills.
const MAX_UNCOVERED_FRACTION: f64 = 0.25;
/// ... or whose columns overlap on more than this fraction (strokes meeting in a wide core).
const MAX_MULTI_FRACTION: f64 = 0.12;
/// Layer rank of line-art networks (fills 0, satins 1, lines 2, outlines 3).
const LINE_ART_RANK: u8 = 2;

/// Validated options plus derived tuning values.
struct Settings {
    width_mm: f64,
    k: usize,
    remove_background: bool,
    detail: f64,
    min_region_mm2: f64,
    outlines: bool,
}

fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

impl Settings {
    fn new(o: &AutoDigitizeOptions) -> Result<Self> {
        if !o.width_mm.is_finite() || o.width_mm <= 0.0 || o.width_mm > 10_000.0 {
            return Err(Error::Invalid(format!(
                "width_mm must be between 0 and 10000 mm, got {}",
                o.width_mm
            )));
        }
        let k = if o.max_colors == 0 { AUTO_MAX_COLORS } else { o.max_colors.min(MAX_COLORS) };
        let detail = if o.detail.is_finite() { o.detail.clamp(0.0, 1.0) } else { 0.5 };
        let min_region_mm2 = if o.min_region_mm2.is_finite() { o.min_region_mm2.max(0.0) } else { 2.0 };
        Ok(Settings {
            width_mm: o.width_mm,
            k,
            remove_background: o.remove_background,
            detail,
            min_region_mm2,
            outlines: o.outlines,
        })
    }
    /// Target working pixel size (mm).
    fn px_target_mm(&self) -> f64 {
        lerp(0.18, 0.07, self.detail)
    }
    /// Maximum working resolution (longest side, px).
    fn max_side(&self) -> f64 {
        lerp(700.0, 1200.0, self.detail)
    }
    /// Douglas–Peucker tolerance (mm).
    fn tolerance_mm(&self) -> f64 {
        lerp(0.18, 0.05, self.detail)
    }
    /// Vertices turning more than this stay corners (degrees).
    fn corner_deg(&self) -> f64 {
        lerp(65.0, 45.0, self.detail)
    }
    /// How far a fill/satin extends under touching objects sewn after it (mm).
    fn overlap_mm(&self) -> f64 {
        (2.0 * self.tolerance_mm()).max(0.25)
    }
    /// How far a fill reaches past the centre of a line of width `w` sewn on top of it (mm):
    /// at most a quarter of the line width, so a satin line of width `w` hides it with margin.
    fn line_underlap_mm(&self, w: f64) -> f64 {
        self.overlap_mm().min(0.25 * w)
    }
    /// Contour smoothing passes (more for simpler output).
    fn smooth_iterations(&self) -> usize {
        lerp(6.0, 3.0, self.detail).round() as usize
    }
}

/// Contour-to-path settings in working pixels.
struct Vectorize {
    tol_px: f64,
    corner_deg: f64,
    smooth_iterations: usize,
    /// Working image size: contour points on its frame stay put and sharp (content cut by the
    /// image border keeps straight, exact edges).
    frame: (f64, f64),
}

impl Vectorize {
    /// Turning angle (degrees, over ±4 contour samples) that marks a corner while smoothing.
    const CONTOUR_CORNER_DEG: f64 = 40.0;

    fn on_frame(&self, p: (f64, f64)) -> bool {
        p.0 <= 0.5 || p.1 <= 0.5 || p.0 >= self.frame.0 - 0.5 || p.1 >= self.frame.1 - 0.5
    }

    /// Smooth, simplify and convert a traced contour / centre line to Bezier nodes in mm.
    fn subpath(
        &self,
        pts: &[(f64, f64)],
        closed: bool,
        to_mm: &dyn Fn(&(f64, f64)) -> Point,
    ) -> Option<(f64, SubPath)> {
        let pinned = |p: (f64, f64)| self.on_frame(p);
        let smooth =
            trace::smooth_contour(pts, closed, Self::CONTOUR_CORNER_DEG, self.smooth_iterations, &pinned);
        let simp = if closed {
            trace::simplify_closed(&smooth, self.tol_px)
        } else {
            trace::simplify_open(&smooth, self.tol_px)
        };
        let area = trace::signed_area(&simp);
        if closed && (simp.len() < 3 || area.abs() < 1.0) || simp.len() < 2 {
            return None;
        }
        let pins: Vec<bool> = simp.iter().map(|&p| self.on_frame(p)).collect();
        let mm: Vec<Point> = simp.iter().map(to_mm).collect();
        Some((area, trace::smooth_nodes(&mm, closed, self.corner_deg, &pins)))
    }
}

fn no_content() -> Error {
    Error::Invalid("nothing to digitize: the image has no foreground after background removal".into())
}

/// Convert an encoded image to objects (centered on the origin).
/// `Object::thread` indexes into the returned thread list.
pub fn auto_digitize(
    image_bytes: &[u8],
    options: &AutoDigitizeOptions,
) -> Result<(Vec<Object>, Vec<Thread>)> {
    let s = Settings::new(options)?;
    let img = raster::decode(image_bytes)?;
    let (preview, factor) = prepare::preview(&img, PREVIEW_SIDE);
    let bg = prepare::detect_background(&preview, s.remove_background).bg;
    let bbox = prepare::content_bbox(&preview, bg.as_ref()).ok_or_else(no_content)?;
    drop(preview);
    let aspect = bbox.height() as f64 / bbox.width().max(1) as f64;
    let work = prepare::build_working(
        &img,
        bbox,
        factor,
        bg,
        &WorkParams {
            long_mm: s.width_mm * aspect.max(1.0),
            px_mm: s.px_target_mm(),
            max_side: s.max_side(),
        },
    )?;
    drop(img);
    let (w, h) = (work.w, work.h);

    // Pixel size estimate from the foreground box (final scale is computed after cleanup).
    let fg_w = {
        let (mut x0, mut x1) = (usize::MAX, 0);
        for y in 0..h {
            for x in 0..w {
                if work.fg[y * w + x] {
                    x0 = x0.min(x);
                    x1 = x1.max(x + 1);
                }
            }
        }
        if x0 >= x1 {
            return Err(no_content());
        }
        x1 - x0
    };
    let px_est = s.width_mm / fg_w as f64;
    let min_px = (s.min_region_mm2 / (px_est * px_est)).max(1.0);

    let q = quantize::quantize(
        &work,
        &QuantParams { k: s.k, merge_de00: MERGE_DE00, min_cluster_px: min_px.ceil() as usize },
    );
    if q.centers.is_empty() {
        return Err(no_content());
    }
    let seg0 = segment::segment(&q.labels, w, h);
    let labels = segment::merge_small(&q.labels, &seg0, min_px);
    drop(seg0);
    let mut seg = segment::segment(&labels, w, h);
    // Anti-aliasing fringes between two colors (≈ 1–2 source pixels wide).
    let bg_lab = work.bg.map(|b| b.lab);
    let color_of = |c: u16| if c == BG { bg_lab } else { q.centers.get(c as usize).copied() };
    let fringe_half_width = work.upscale.max(1.0);
    if let Some(l2) = segment::merge_fringes(&labels, &seg, &color_of, fringe_half_width) {
        let s2 = segment::segment(&l2, w, h);
        let l3 = segment::merge_small(&l2, &s2, min_px);
        seg = segment::segment(&l3, w, h);
    }
    drop(work);

    // Final scale and centre from the cleaned-up foreground.
    let (mut bx0, mut by0, mut bx1, mut by1) = (usize::MAX, usize::MAX, 0, 0);
    for r in seg.regions.iter().filter(|r| !r.is_bg()) {
        bx0 = bx0.min(r.x0);
        by0 = by0.min(r.y0);
        bx1 = bx1.max(r.x1);
        by1 = by1.max(r.y1);
    }
    if bx0 >= bx1 {
        return Err(no_content());
    }
    let px_mm = s.width_mm / (bx1 - bx0) as f64;
    let (cx, cy) = ((bx0 + bx1) as f64 / 2.0, (by0 + by1) as f64 / 2.0);
    let to_mm = |p: &(f64, f64)| Point::new((p.0 - cx) * px_mm, (p.1 - cy) * px_mm);

    let classes = classify::classify(&seg, px_mm, &ClassParams::default());
    let objects = build_objects(&s, &seg, &classes, &q.centers, px_mm, &to_mm);
    if objects.is_empty() {
        return Err(no_content());
    }
    Ok(assign_threads(objects, &q.centers))
}

/// Default ΔE76 color tolerance of [`digitize_region`].
pub const DEFAULT_REGION_TOLERANCE: f64 = 12.0;

/// Click-to-digitize on a tracing backdrop (PLAN D-36).
///
/// Flood-selects the 4-connected region of similar color around `pixel` (ΔE76 ≤
/// `tolerance` to the seed color; anti-aliased edge pixels that are more seed than
/// surroundings are included) and runs the normal vectorise / classify pipeline on that mask
/// only: fill, satin columns (line art) or run lines, holes kept (holes smaller than
/// `min_region_mm2` are filled), same smoothing and quality rules as [`auto_digitize`].
///
/// Coordinates are **image pixel space × `mm_per_px`**, with the image's top-left corner at
/// (0, 0) (after EXIF orientation); the caller maps them into design coordinates. From
/// `options` only `detail`, `min_region_mm2` and `outlines` are used. `tolerance` ≤ 0 or not
/// finite means [`DEFAULT_REGION_TOLERANCE`]. Returns one thread (the region's mean color).
pub fn digitize_region(
    image_bytes: &[u8],
    pixel: (u32, u32),
    mm_per_px: f64,
    options: &AutoDigitizeOptions,
    tolerance: f64,
) -> Result<(Vec<Object>, Vec<Thread>)> {
    if !mm_per_px.is_finite() || mm_per_px <= 0.0 || mm_per_px > 1000.0 {
        return Err(Error::Invalid(format!("mm_per_px must be a positive number, got {mm_per_px}")));
    }
    let tol = if tolerance.is_finite() && tolerance > 0.0 { tolerance } else { DEFAULT_REGION_TOLERANCE };
    let img = raster::decode(image_bytes)?;
    let sel = region::select(&img, (pixel.0 as usize, pixel.1 as usize), tol as f32)?;
    let bb = sel.bbox;
    let width_mm = (bb.width() as f64 * mm_per_px).clamp(1e-3, 10_000.0);
    let s = Settings::new(&AutoDigitizeOptions { width_mm, ..options.clone() })?;
    // Working resolution for the selection, as for a whole design of that size.
    let long_px = bb.width().max(bb.height()) as f64;
    let target = (long_px * mm_per_px / s.px_target_mm())
        .clamp(prepare::MIN_WORK_SIDE, s.max_side())
        .min(long_px * 8.0);
    let scale = target / long_px;
    let margin = ((2.0 / scale).ceil() as usize).max(1);
    let crop = raster::PxRect {
        x0: bb.x0.saturating_sub(margin),
        y0: bb.y0.saturating_sub(margin),
        x1: (bb.x1 + margin).min(img.width),
        y1: (bb.y1 + margin).min(img.height),
    };
    let (cw, ch) = (crop.width(), crop.height());
    // The selection as alpha, resampled like an image (anti-aliased mask edges).
    let mut rgba = vec![0u8; cw * ch * 4];
    for y in 0..ch {
        for x in 0..cw {
            if sel.mask[(y + crop.y0) * img.width + x + crop.x0] {
                rgba[(y * cw + x) * 4 + 3] = 255;
            }
        }
    }
    drop(img);
    let mask_img = raster::Decoded { width: cw, height: ch, rgba };
    let (ww, wh) =
        (((cw as f64 * scale).round() as usize).max(1), ((ch as f64 * scale).round() as usize).max(1));
    let g = ((1.0 / scale) / 2.0).floor().max(1.0) as usize;
    let reduced = raster::box_reduce(&mask_img, raster::PxRect { x0: 0, y0: 0, x1: cw, y1: ch }, g);
    let r = raster::resample(&reduced, ww, wh);
    let labels: Vec<u16> = r.px.iter().map(|p| if p[3] >= 0.5 { 0 } else { BG }).collect();
    let area_px = labels.iter().filter(|&&l| l == 0).count();
    if area_px == 0 {
        return Err(Error::Invalid("the selected region is too small to digitize".into()));
    }
    let (sx, sy) = (cw as f64 / ww as f64, ch as f64 / wh as f64);
    let px_mm = mm_per_px * 0.5 * (sx + sy);
    // Specks go, holes smaller than the minimum are filled; the clicked region always stays.
    let min_px = (s.min_region_mm2 / (px_mm * px_mm)).max(1.0).min(area_px as f64 * 0.5);
    let seg0 = segment::segment(&labels, ww, wh);
    let labels = segment::merge_small(&labels, &seg0, min_px);
    let seg = segment::segment(&labels, ww, wh);
    let (ox, oy) = (crop.x0 as f64, crop.y0 as f64);
    let to_mm = |p: &(f64, f64)| Point::new((ox + p.0 * sx) * mm_per_px, (oy + p.1 * sy) * mm_per_px);
    let classes = classify::classify(&seg, px_mm, &ClassParams::default());
    let centers = [sel.color];
    let objects = build_objects(&s, &seg, &classes, &centers, px_mm, &to_mm);
    if objects.is_empty() {
        return Err(Error::Invalid("the selected region is too small to digitize".into()));
    }
    Ok(assign_threads(objects, &centers))
}

/// What an ordered item produces.
#[derive(Clone, Copy)]
enum ItemKind {
    Region(u32),
    Outline(u32),
}

/// Order the regions and build the objects (with color index in `Object::thread`).
fn build_objects(
    s: &Settings,
    seg: &segment::Segmentation,
    cls: &Classification,
    centers: &[color::Lab],
    px_mm: f64,
    to_mm: &dyn Fn(&(f64, f64)) -> Point,
) -> Vec<Object> {
    let n = seg.regions.len();
    let column_params = columns::ColumnParams {
        step_px: (0.4 / px_mm).max(1.0),
        rung_spacing_px: (2.5 / px_mm).max(3.0),
        max_half_px: COLUMN_MAX_MM * 0.5 / px_mm,
        min_len_px: (1.0 / px_mm).max(3.0),
        leftover_min_px: (0.25 / (px_mm * px_mm)).max(4.0),
        overlap_px: s.overlap_mm() / px_mm,
    };
    // Stroke-like regions become satin columns when the columns cover most of them; a shape
    // with a big core (a star) stays a fill.
    // Holes: an outline network framing other regions.
    let has_holes = |r: usize| {
        cls.classes[r].as_ref().is_some_and(|c| c.rings.iter().any(|ring| trace::signed_area(ring) < 0.0))
    };
    let mut classes: Vec<Option<RegionClass>> = cls.classes.clone();
    let mut line_art: Vec<Option<columns::LineArt>> = (0..n).map(|_| None).collect();
    let mut is_network = vec![false; n];
    for (r, c) in classes.iter_mut().enumerate() {
        let Some(c) = c else { continue };
        if c.class != Class::Satin {
            continue;
        }
        let holes = has_holes(r);
        let many_neighbours = seg.adj[r].keys().filter(|&&q| cls.classes[q as usize].is_some()).count() >= 3;
        // A single (non-network) piece must be clearly elongated: columns at least 3x as long
        // as their widest point (a wedge would only give a fan of stitches).
        let elongated = |la: &columns::LineArt| {
            let len: f64 = la.columns.iter().map(|c| c.length_px).sum();
            let wmax = la.columns.iter().map(|c| c.max_width_px).fold(0.0, f64::max);
            len > 0.0 && len >= 3.0 * wmax
        };
        match columns::decompose(seg, r as u32, &column_params) {
            Some(la)
                if (la.uncovered_px as f64) <= MAX_UNCOVERED_FRACTION * la.area_px as f64
                    && (la.multi_px as f64) <= MAX_MULTI_FRACTION * la.area_px as f64
                    && (holes || elongated(&la)) =>
            {
                // Line art: a network with holes, or a long stroke separating three or more
                // regions (sewn on top of what it frames).
                is_network[r] = holes || (many_neighbours && elongated(&la));
                line_art[r] = Some(la);
            }
            _ => c.class = Class::Fill,
        }
    }
    let classes = &classes;
    let fg: Vec<u32> = (0..n as u32).filter(|&r| classes[r as usize].is_some()).collect();
    let class_of = |r: u32| classes[r as usize].as_ref().map(|c| c.class);
    let color_depth = color_depths(seg, classes, centers.len());
    let design_angle = design_fill_angle(seg, classes);
    let mut items: Vec<Item> = Vec::new();
    let mut kinds: Vec<ItemKind> = Vec::new();
    let mut item_of = vec![usize::MAX; n];
    for &r in &fg {
        let reg = &seg.regions[r as usize];
        let class = class_of(r).unwrap_or(Class::Fill);
        // Line art (an outline network framing other regions) is sewn on top of everything
        // it frames: after ordinary satins, with the run lines.
        item_of[r as usize] = items.len();
        let depth = if class == Class::Fill { color_depth[reg.color as usize] } else { 0.0 };
        items.push(Item {
            color: reg.color,
            rank: if is_network[r as usize] { LINE_ART_RANK } else { class.rank() },
            area: reg.area as f64,
            depth,
            centroid: reg.centroid(),
        });
        kinds.push(ItemKind::Region(r));
    }
    let mut outline_of = vec![usize::MAX; n];
    if s.outlines {
        for &r in &fg {
            if class_of(r) == Some(Class::Fill) {
                let reg = &seg.regions[r as usize];
                outline_of[r as usize] = items.len();
                items.push(Item {
                    color: reg.color,
                    rank: 3,
                    area: reg.area as f64,
                    depth: 0.0,
                    centroid: reg.centroid(),
                });
                kinds.push(ItemKind::Outline(r));
            }
        }
    }
    // Layering constraints between touching regions, always from the lower to the higher key.
    let key = |r: u32| (items[item_of[r as usize]].rank, -(seg.regions[r as usize].area as f64), r);
    let mut before = Vec::new();
    for &a in &fg {
        for &b in seg.adj[a as usize].keys() {
            if b <= a || classes[b as usize].is_none() {
                continue;
            }
            let (lo, hi) =
                if key(a).partial_cmp(&key(b)) == Some(std::cmp::Ordering::Less) { (a, b) } else { (b, a) };
            let (il, ih) = (item_of[lo as usize], item_of[hi as usize]);
            let enclosed = seg.adj[hi as usize].keys().all(|&k| k == lo);
            if items[il].rank < items[ih].rank || items[il].area >= 1.5 * items[ih].area || enclosed {
                before.push((il, ih));
            }
        }
        let o = outline_of[a as usize];
        if o != usize::MAX {
            before.push((item_of[a as usize], o));
            for &b in seg.adj[a as usize].keys() {
                if classes[b as usize].is_some() {
                    before.push((item_of[b as usize], o));
                }
            }
        }
    }
    let order = order::sequence(&items, &before);
    let mut pos = vec![0usize; items.len()];
    for (p, &i) in order.iter().enumerate() {
        pos[i] = p;
    }

    let vec = Vectorize {
        tol_px: (s.tolerance_mm() / px_mm).max(0.8),
        corner_deg: s.corner_deg(),
        smooth_iterations: s.smooth_iterations(),
        frame: (seg.w as f64, seg.h as f64),
    };
    let overlap_px = (s.overlap_mm() / px_mm) as f32;
    // How far (px) a fill may reach past the medial axis of line art `qc` sewn on top of it.
    let underlap_px = |qc: &RegionClass| -> f32 {
        let w = if qc.class == Class::Run { qc.line_width_mm } else { qc.width_mm };
        (s.line_underlap_mm(w) / px_mm) as f32
    };
    let is_line = |qc: &RegionClass| matches!(qc.class, Class::Satin | Class::Run);
    let fill_angle = |c: &RegionClass| if c.axis_ratio >= 3.0 { c.fill_angle_deg } else { design_angle };
    let mut objects = Vec::new();
    for &it in &order {
        match kinds[it] {
            ItemKind::Outline(r) => {
                let Some(c) = classes[r as usize].as_ref() else { continue };
                if let Some(path) = rings_to_path(&c.rings, &vec, to_mm) {
                    let color = seg.regions[r as usize].color;
                    objects.push(
                        Object::new(
                            Shape::Path { path },
                            StitchKind::Run(RunParams { length: 2.5, repeats: 1 }),
                            color as usize,
                        )
                        .with_name(format!("{} outline", color::color_name(centers[color as usize]))),
                    );
                }
            }
            ItemKind::Region(r) => {
                let Some(c) = classes[r as usize].as_ref() else { continue };
                let color = seg.regions[r as usize].color;
                let name = color::color_name(centers[color as usize]);
                let fill_object = |path: Path| {
                    let fill = FillParams { angle_deg: fill_angle(c), ..FillParams::default() };
                    Object::new(Shape::Path { path }, StitchKind::Fill(fill), color as usize)
                        .with_name(format!("{name} fill"))
                };
                if c.class == Class::Satin
                    && let Some(la) = line_art[r as usize].take()
                {
                    // Line art: fills for what the columns leave uncovered, then the columns.
                    // All uncovered pieces (junction blobs, gaps) as one fill under the columns.
                    let rings: Vec<Vec<(f64, f64)>> =
                        la.leftovers.iter().flat_map(trace::trace_rings).collect();
                    if let Some(path) = rings_to_path(&rings, &vec, to_mm) {
                        objects.push(fill_object(path));
                    }
                    for col in chain_columns(la.columns) {
                        if let Some(o) = column_object(&col, &vec, to_mm, px_mm, color, &name) {
                            objects.push(o);
                        }
                    }
                    continue;
                }
                match c.class {
                    Class::Fill | Class::Satin => {
                        let my = pos[it];
                        let later = |q: u32| -> Option<&RegionClass> {
                            let qc = classes.get(q as usize)?.as_ref()?;
                            let qi = item_of[q as usize];
                            (qi != usize::MAX && pos[qi] > my).then_some(qc)
                        };
                        // Under fills and satin shapes: the overlap. Under line art (columns,
                        // satin lines, runs): up to its medial axis plus a small underlap, so
                        // the line covers the seam and no fill shows outside it.
                        let radius = |q: u32| -> Option<f32> {
                            let qc = later(q)?;
                            Some(if is_line(qc) { qc.max_dt_px + 1.0 + underlap_px(qc) } else { overlap_px })
                        };
                        let limit = |q: u32, gi: usize| -> f32 {
                            match later(q) {
                                Some(qc) if is_line(qc) => cls.dt[gi] + 1.0 + underlap_px(qc),
                                _ => f32::INFINITY,
                            }
                        };
                        let grown = distance::grow_region(seg, r, &radius, Some(&limit));
                        let rings = trace::trace_rings(&grown);
                        let Some(path) = rings_to_path(&rings, &vec, to_mm) else { continue };
                        if c.class == Class::Fill {
                            objects.push(fill_object(path));
                        } else {
                            // Satin shape that could not be split into columns: automatic satin.
                            let width = ((c.width_mm * 10.0).round() / 10.0).max(1.0);
                            objects.push(
                                Object::new(
                                    Shape::Path { path },
                                    StitchKind::Satin(SatinParams { width, ..SatinParams::default() }),
                                    color as usize,
                                )
                                .with_name(format!("{name} satin")),
                            );
                        }
                    }
                    Class::Run => {
                        let mut m = LocalMask::of_region(seg, r, 1);
                        skeleton::thin(&mut m);
                        let lw = c.line_width_mm;
                        let spur = (1.5 * lw / px_mm).max(2.0);
                        // Lines wide enough for a column become satin centre lines of their
                        // real width (they cover the fill edge underneath); hairlines are runs.
                        let satin_line = lw >= SATIN_LINE_MIN_MM;
                        let lines =
                            if satin_line { skeleton::strokes(&m, spur) } else { skeleton::trails(&m, spur) };
                        let Some(lines) = lines else {
                            // Too branched to be a line (texture, hatching): a small fill instead.
                            if let Some(path) = rings_to_path(&c.rings, &vec, to_mm) {
                                objects.push(fill_object(path));
                            }
                            continue;
                        };
                        for (pts, closed) in lines {
                            let len: f64 =
                                pts.windows(2).map(|w| (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1)).sum::<f64>()
                                    * px_mm;
                            if len < MIN_RUN_LEN_MM {
                                continue;
                            }
                            let closed = closed && pts.len() >= 4;
                            let sp = match vec.subpath(&pts, closed, to_mm) {
                                Some((_, sp)) => sp,
                                None if closed => match vec.subpath(&pts, false, to_mm) {
                                    Some((_, sp)) => sp,
                                    None => continue,
                                },
                                None => continue,
                            };
                            let (stitch, label) = if satin_line {
                                // The ridge estimate is half a pixel narrow on average (even
                                // widths lose a pixel); correct for it and round up to 0.1 mm.
                                let width =
                                    (((lw + 0.5 * px_mm) * 10.0).ceil() / 10.0).max(SATIN_LINE_MIN_MM);
                                // `centre_line`: a closed stroke (ring) is a seamless satin border
                                // loop along the path, not an outline to fill with columns. Also
                                // set for open strokes (always centre lines) so an open stroke
                                // whose ends happen to meet is never taken for a shape.
                                (
                                    StitchKind::Satin(SatinParams {
                                        width,
                                        centre_line: true,
                                        ..SatinParams::default()
                                    }),
                                    "satin line",
                                )
                            } else {
                                let repeats = if lw >= 0.5 { 3 } else { 1 };
                                (StitchKind::Run(RunParams { length: 2.0, repeats }), "line")
                            };
                            objects.push(
                                Object::new(
                                    Shape::Path { path: Path { subpaths: vec![sp] } },
                                    stitch,
                                    color as usize,
                                )
                                .with_name(format!("{name} {label}")),
                            );
                        }
                    }
                }
            }
        }
    }
    objects
}

/// Depth key per color for ordering fills: minus the convex-hull area of all fill regions of
/// that color. A background color (a circle shown in pieces around the subject) spans a
/// large hull and is sewn first; compact subject colors and small details follow.
fn color_depths(seg: &segment::Segmentation, classes: &[Option<RegionClass>], ncolors: usize) -> Vec<f64> {
    let mut pts: Vec<Vec<(f64, f64)>> = vec![Vec::new(); ncolors];
    for (r, c) in seg.regions.iter().zip(classes) {
        let Some(c) = c else { continue };
        if c.class != Class::Fill || (r.color as usize) >= ncolors {
            continue;
        }
        if let Some(outer) = c.rings.iter().find(|ring| trace::signed_area(ring) > 0.0) {
            pts[r.color as usize].extend_from_slice(outer);
        }
    }
    pts.iter().map(|p| -hull_area(p)).collect()
}

/// Area of the convex hull of a point set (Andrew's monotone chain).
fn hull_area(points: &[(f64, f64)]) -> f64 {
    if points.len() < 3 {
        return 0.0;
    }
    let mut p = points.to_vec();
    p.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    p.dedup();
    let cross =
        |o: (f64, f64), a: (f64, f64), b: (f64, f64)| (a.0 - o.0) * (b.1 - o.1) - (a.1 - o.1) * (b.0 - o.0);
    let mut hull: Vec<(f64, f64)> = Vec::with_capacity(2 * p.len());
    for pass in 0..2 {
        let start = hull.len();
        let seq: Vec<(f64, f64)> = if pass == 0 { p.clone() } else { p.iter().rev().copied().collect() };
        for q in seq {
            while hull.len() >= start + 2 && cross(hull[hull.len() - 2], hull[hull.len() - 1], q) <= 0.0 {
                hull.pop();
            }
            hull.push(q);
        }
        hull.pop();
    }
    trace::signed_area(&hull).abs()
}

/// One fill angle for the whole design: rows perpendicular to the principal axis of all fills
/// together when the design is clearly elongated, otherwise 45 degrees.
fn design_fill_angle(seg: &segment::Segmentation, classes: &[Option<RegionClass>]) -> f64 {
    let mut u = segment::Region {
        color: 0,
        area: 0,
        x0: 0,
        y0: 0,
        x1: 0,
        y1: 0,
        sx: 0.0,
        sy: 0.0,
        sxx: 0.0,
        syy: 0.0,
        sxy: 0.0,
        touches_edge: false,
    };
    for (r, c) in seg.regions.iter().zip(classes) {
        if c.as_ref().is_some_and(|c| c.class == Class::Fill) {
            u.area += r.area;
            u.sx += r.sx;
            u.sy += r.sy;
            u.sxx += r.sxx;
            u.syy += r.syy;
            u.sxy += r.sxy;
        }
    }
    if u.area == 0 {
        return 45.0;
    }
    let (axis, ratio) = u.principal_axis();
    if ratio >= 1.5 { classify::normalize_angle((axis.to_degrees() + 90.0).round()) } else { 45.0 }
}

/// Order columns to minimise jumps: greedy nearest neighbour on column ends, reversing a
/// column when its far end is closer.
fn chain_columns(mut cols: Vec<columns::ColumnGeom>) -> Vec<columns::ColumnGeom> {
    let d = |p: (f64, f64), q: (f64, f64)| (p.0 - q.0).hypot(p.1 - q.1);
    let mut out = Vec::with_capacity(cols.len());
    if cols.is_empty() {
        return out;
    }
    // Start with the longest column.
    let first =
        (0..cols.len()).max_by(|&i, &j| cols[i].a.len().cmp(&cols[j].a.len()).then(j.cmp(&i))).unwrap_or(0);
    let mut cur = cols.remove(first);
    let mut at = cur.end();
    out.push(cur);
    while !cols.is_empty() {
        let mut best = (f64::INFINITY, 0, false);
        for (i, c) in cols.iter().enumerate() {
            let (ds, de) = (d(at, c.start()), d(at, c.end()));
            if ds < best.0 {
                best = (ds, i, false);
            }
            if !c.closed && de < best.0 {
                best = (de, i, true);
            }
        }
        cur = cols.remove(best.1);
        if best.2 {
            cur = cur.reversed();
        }
        at = cur.end();
        out.push(cur);
    }
    out
}

/// A satin column object from column geometry (rails smoothed and simplified, rungs kept).
fn column_object(
    col: &columns::ColumnGeom,
    vec: &Vectorize,
    to_mm: &dyn Fn(&(f64, f64)) -> Point,
    px_mm: f64,
    color: u16,
    name: &str,
) -> Option<Object> {
    let (_, sa) = vec.subpath(&col.a, col.closed, to_mm)?;
    let (_, sb) = vec.subpath(&col.b, col.closed, to_mm)?;
    let rungs: Vec<[Point; 2]> = col.rungs.iter().map(|r| [to_mm(&r[0]), to_mm(&r[1])]).collect();
    let width = ((col.width_px * px_mm * 10.0).round() / 10.0).max(SATIN_LINE_MIN_MM);
    Some(
        Object::new(
            Shape::Column { rail_a: Path { subpaths: vec![sa] }, rail_b: Path { subpaths: vec![sb] }, rungs },
            StitchKind::Satin(SatinParams { width, ..SatinParams::default() }),
            color as usize,
        )
        .with_name(format!("{name} column")),
    )
}

/// Smooth, simplify and convert traced rings into a path: outer rings first (clockwise on
/// screen), then holes (counter-clockwise). Degenerate rings are dropped.
fn rings_to_path(
    rings: &[Vec<(f64, f64)>],
    vec: &Vectorize,
    to_mm: &dyn Fn(&(f64, f64)) -> Point,
) -> Option<Path> {
    let mut outer: Vec<(f64, SubPath)> = Vec::new();
    let mut holes: Vec<(f64, SubPath)> = Vec::new();
    for ring in rings {
        let area = trace::signed_area(ring);
        let Some((_, sp)) = vec.subpath(ring, true, to_mm) else { continue };
        if area > 0.0 {
            outer.push((area, sp));
        } else {
            holes.push((-area, sp));
        }
    }
    if outer.is_empty() {
        return None;
    }
    outer.sort_by(|a, b| b.0.total_cmp(&a.0));
    holes.sort_by(|a, b| b.0.total_cmp(&a.0));
    Some(Path { subpaths: outer.into_iter().chain(holes).map(|(_, sp)| sp).collect() })
}

/// Replace color indices by thread indices (threads ordered by first use).
fn assign_threads(mut objects: Vec<Object>, centers: &[color::Lab]) -> (Vec<Object>, Vec<Thread>) {
    let mut map = vec![usize::MAX; centers.len()];
    let mut threads: Vec<Thread> = Vec::new();
    let mut used_names: Vec<String> = Vec::new();
    for o in &mut objects {
        let c = o.thread;
        if map[c] == usize::MAX {
            map[c] = threads.len();
            let base = color::color_name(centers[c]);
            let mut name = base.clone();
            let mut k = 2;
            while used_names.contains(&name) {
                name = format!("{base} {k}");
                k += 1;
            }
            used_names.push(name.clone());
            threads.push(Thread::new(color::lab_to_rgb(centers[c]), name));
        }
        o.thread = map[c];
    }
    (objects, threads)
}

/// Inspect an image for the auto-digitize dialog: size, transparency, background, content
/// size and a suggested color count with its palette.
pub fn analyze_image(image_bytes: &[u8]) -> Result<ImageInfo> {
    let img = raster::decode(image_bytes)?;
    let (preview, factor) = prepare::preview(&img, 512);
    let info = prepare::detect_background(&preview, true);
    let mut out = ImageInfo {
        width_px: img.width as u32,
        height_px: img.height as u32,
        has_transparency: info.has_transparency,
        background: info.bg.map(|b| b.rgb),
        content_width_px: 0,
        content_height_px: 0,
        suggested_colors: 1,
        palette: Vec::new(),
    };
    let Some(bbox) = prepare::content_bbox(&preview, info.bg.as_ref()) else {
        return Ok(out);
    };
    out.content_width_px = ((bbox.width() * factor) as u32).min(out.width_px);
    out.content_height_px = ((bbox.height() * factor) as u32).min(out.height_px);
    let work = prepare::build_working(
        &img,
        bbox,
        factor,
        info.bg,
        &WorkParams { long_mm: 360.0, px_mm: 1.0, max_side: 360.0 },
    )?;
    drop(img);
    let fg_count = work.fg.iter().filter(|&&f| f).count();
    let min_cluster_px = ((fg_count as f64) * 0.005).ceil().max(4.0) as usize;
    let q = quantize::quantize(
        &work,
        &QuantParams { k: AUTO_MAX_COLORS, merge_de00: MERGE_DE00, min_cluster_px },
    );
    let mut counts = vec![0usize; q.centers.len()];
    for &l in &q.labels {
        if l != BG {
            counts[l as usize] += 1;
        }
    }
    let mut order: Vec<usize> = (0..q.centers.len()).filter(|&i| counts[i] > 0).collect();
    order.sort_by_key(|&i| (std::cmp::Reverse(counts[i]), i));
    out.suggested_colors = order.len().max(1);
    out.palette = order.iter().map(|&i| color::lab_to_rgb(q.centers[i])).collect();
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_validation() {
        let mut o = AutoDigitizeOptions::default();
        assert!(Settings::new(&o).is_ok());
        o.width_mm = 0.0;
        assert!(Settings::new(&o).is_err());
        o.width_mm = f64::NAN;
        assert!(Settings::new(&o).is_err());
        o.width_mm = 50.0;
        o.detail = f64::NAN;
        o.max_colors = 0;
        o.min_region_mm2 = -3.0;
        let s = Settings::new(&o).unwrap();
        assert_eq!(s.detail, 0.5);
        assert_eq!(s.k, AUTO_MAX_COLORS);
        assert_eq!(s.min_region_mm2, 0.0);
        o.max_colors = 1000;
        assert_eq!(Settings::new(&o).unwrap().k, MAX_COLORS);
    }
}
