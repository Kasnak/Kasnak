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
//! 4. **Line art** (illustrations): dark thin strokes are found with a black top-hat on
//!    lightness *before* color reduction (large dark areas and blobs such as pupils are not
//!    lines), in-painted with the neighbouring colors and later emitted as run / bean / satin
//!    lines sewn last. `style: auto` picks `illustration` when this layer is strong.
//! 5. **Color reduction**: k-means in CIELAB, k-means++ seeding with a fixed seed
//!    (deterministic), clusters closer than ΔE00 8 merged, clusters too small for one region
//!    dropped. Anti-aliased pixels are detected and take the color of a nearby pure pixel.
//! 6. **Segmentation**: 4-connected regions; regions below `min_region_mm2` merge into the
//!    neighbour sharing the longest border (or are dropped next to the background); small
//!    high-contrast details (eyes, buttons) are kept.
//! 7. **Classification** from distance-transform stroke widths: elongated lines ≤ 1.2 mm
//!    follow the skeleton (satin centre line of the real width from 0.8 mm, run below);
//!    stroke-like regions — including branched line-art networks with holes — become **satin
//!    columns** (`Shape::Column`, variable width, one per stroke, tapered tips, small fills
//!    under wide junctions; parts ≥ 7 mm wide in a tight turn are left to that fill, as a
//!    professional digitizer sews wide turning areas as tatami) unless their stitches would fan; the rest become fills with one
//!    design-wide angle.
//! 8. **Order**: color blocks on the overlap constraints (line art and satins on top of the
//!    fills they touch; small details preferably on top of the region around them); fills by
//!    depth (the color whose fills span the largest hull — a background circle — first); line
//!    art and contours last, chained to minimise jumps.
//! 9. **Vectorise**: every fill grows under the touching objects sewn after it (overlap; under
//!    a satin border about 0.9 mm once stitched, as in professional designs — PLAN D-48 — or up
//!    to the medial axis of a narrow line), is traced along pixel cracks with holes, simplified
//!    (Douglas–Peucker) and smoothed into cubic Bezier nodes. Outer rings run clockwise on
//!    screen, holes counter-clockwise.
//! 10. **Contours** (`outlines`): every visible region boundary once, in one contrasting
//!     thread, sewn last.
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
//!
//! Wave K1 (D-46): `AutoDigitizeOptions::{crop, brightness, contrast, sharpen, thread_chart,
//! region_mode}` ([`CropRect`], [`RegionMode`]; all `#[serde(default)]`, defaults leave the
//! output unchanged), [`preview_colors`] / [`ColorPreview`] (live color-reduction preview).
//! Crop is applied first; brightness / contrast / sharpen recolor the denoised working image
//! (line art, background and the automatic color count are decided on the colors before
//! them); a thread chart replaces the colors by the nearest chart threads while digitizing.
//! [`auto_digitize_with_chart`], [`digitize_region_with_chart`] and
//! [`preview_colors_with_chart`] take a resolved [`ThreadChart`] (a user chart, D-51) instead
//! of a built-in chart id.
//!
//! Portrait (faceless) style: [`DigitizeStyle::Portrait`] runs a person-segmentation model
//! (cargo feature `portrait-model`, enabled by the desktop app and the CLI) instead of steps 2–8;
//! see the `portrait` module; [`AutoDigitizeOptions::portrait_detail`] sets its level of detail
//! (1–5). [`AutoDigitizeOptions::height_mm`] sets the design height instead of the width (any
//! style).

mod adjust;
mod chart;
mod classify;
mod color;
mod columns;
mod distance;
mod lineart;
mod lines;
mod modes;
mod order;
#[cfg(any(feature = "portrait-model", test))]
mod portrait;
#[cfg(feature = "portrait-model")]
mod portrait_model;
mod prepare;
mod preview;
mod quantize;
mod raster;
mod region;
mod segment;
mod skeleton;
mod trace;

pub use kasnak_threads::ThreadChart;
pub use preview::{PREVIEW_MAX_PIXELS, PREVIEW_MAX_SIDE, preview_colors, preview_colors_with_chart};

use adjust::Adjust;
use chart::ChartMatcher;
use classify::{Class, ClassParams, Classification, RegionClass};
use distance::LocalMask;
use kasnak_core::{
    Error, FillParams, Object, Path, Point, Result, Rgb, RunParams, SatinParams, Shape, StitchKind, SubPath,
    Thread,
};
use order::{Item, LATE_DEPTH};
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
    /// Add a visible contour (cartoon outline) along every region boundary, sewn last in one
    /// contrasting thread (see `outline_color`, `outline_style`).
    pub outlines: bool,
    /// Kind of artwork; selects heuristics (line art, satin columns, small details).
    pub style: DigitizeStyle,
    /// Separate dark thin line art (anime / cartoon outlines) before color reduction and sew it
    /// last as run / bean / satin lines.
    pub line_art: LineArtMode,
    /// Contour thread color; `None` = automatic (the image's line-art color, else #1b1b1b).
    pub outline_color: Option<Rgb>,
    /// Contour stitch.
    pub outline_style: OutlineStyle,
    /// Contour width (mm) for `OutlineStyle::Satin`.
    pub outline_width_mm: f64,
    // ----- wave K1 image track (D-46). Defaults leave the image and the output unchanged. -----
    /// Crop in image pixels (after EXIF orientation), applied first; `None` = whole image
    /// (AD-03). Not used by [`digitize_region`] (the backdrop is used as it is).
    pub crop: Option<CropRect>,
    /// Brightness, -1..1, 0 = unchanged: a mid-tone curve (white and black stay) (AD-04).
    pub brightness: f64,
    /// Contrast around mid-grey, -1..1, 0 = unchanged (AD-04).
    pub contrast: f64,
    /// Sharpening, 0..1, 0 = off: unsharp mask at the analysis scale (AD-04).
    pub sharpen: f64,
    /// Match the digitized colors to this thread chart (`kasnak-threads` chart id) while
    /// digitizing; the returned threads are the chart's threads (brand, code, name). `None` =
    /// image colors (AD-05). Unknown ids are an error.
    pub thread_chart: Option<String>,
    /// [`digitize_region`] only (IN-20): what the clicked region becomes.
    pub region_mode: RegionMode,
    /// Trace only (AD-06): the same region shapes (and line-art centre lines) as smooth vector
    /// outlines, as guide objects (`Object::guide`, never stitched) in the region colors, to
    /// digitize by hand or export as SVG. `auto_digitize` only.
    pub outlines_only: bool,
    /// Final design height in mm; when set, `width_mm` is ignored and the width follows the
    /// aspect ratio. `None` = `width_mm` sets the size. `auto_digitize` only.
    pub height_mm: Option<f64>,
    /// Portrait style only: detail level 1–5. 1 = silhouettes (hair, skin, garments); 2 = +
    /// glasses and full beards; 3 = + small facial hair (moustache, goatee) and detail lines;
    /// 4–5 = more detail lines and smaller accessories. The face stays featureless at every
    /// level. `None` = 3; other values are an error.
    pub portrait_detail: Option<u8>,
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
            style: DigitizeStyle::Auto,
            line_art: LineArtMode::Auto,
            outline_color: None,
            outline_style: OutlineStyle::Bean,
            outline_width_mm: 0.9,
            crop: None,
            brightness: 0.0,
            contrast: 0.0,
            sharpen: 0.0,
            thread_chart: None,
            region_mode: RegionMode::Fill,
            outlines_only: false,
            height_mm: None,
            portrait_detail: None,
        }
    }
}

/// Crop rectangle in image pixels (`AutoDigitizeOptions::crop`): top-left corner and size,
/// after EXIF orientation. Fractional edges round outwards; parts outside the image are
/// ignored; an empty or fully outside rectangle is an error.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CropRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// What a clicked region becomes in [`digitize_region`] (`AutoDigitizeOptions::region_mode`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RegionMode {
    /// Automatic, as before the modes existed: fills, satin columns for strokes, run lines for
    /// hairlines.
    #[default]
    Fill,
    /// Satin: strokes become satin columns along their centre line with their own width (thin
    /// lines satin lines of at least 0.8 mm); a region up to 8 mm wide that cannot be split
    /// into columns becomes a closed-shape (automatic) satin. Wider regions are an error.
    Satin,
    /// Centre-line run: the skeleton of the region as smooth running stitch (bean from 0.5 mm
    /// stroke width).
    CentreRun,
    /// Outline run: the region boundary (outer edge and holes) as a smooth running stitch.
    OutlineRun,
}

/// The color-reduced image as [`auto_digitize`] sees it ([`preview_colors`]).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ColorPreview {
    /// PNG (RGBA, background transparent) of the whole cropped image, longest side ≤ 512 px.
    pub png: Vec<u8>,
    pub width_px: u32,
    pub height_px: u32,
    /// Final colors (`"#rrggbb"`), largest area first; thread colors when matched to a chart.
    /// The contour color (with `outlines`) comes last.
    pub palette: Vec<String>,
    /// Thread names in palette order when matched to a chart, else empty.
    pub thread_names: Vec<String>,
}

/// Kind of artwork (`AutoDigitizeOptions::style`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DigitizeStyle {
    /// Decide from the image: `illustration` when it has a strong dark thin-line layer, else
    /// `logo`.
    #[default]
    Auto,
    /// Flat-color logos and badges: satin columns for strokes, fills, line art only when
    /// clearly present.
    Logo,
    /// Cartoon / anime illustration: line art separated and sewn last, small high-contrast
    /// details (eyes, buttons) kept.
    Illustration,
    /// Photos and painterly images: color bands as fills only (no satin columns, no line art).
    Photo,
    /// Faceless portrait of the people in a photo (background removed, flat hair, skin and
    /// garment colours, no facial features, a few detail lines). Needs the person-segmentation
    /// model (cargo feature `portrait-model`); without it this style is an error.
    Portrait,
}

/// Line-art handling (`AutoDigitizeOptions::line_art`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LineArtMode {
    /// On when the image has a strong layer of dark thin strokes (or the style is
    /// `illustration`), off for photos.
    #[default]
    Auto,
    On,
    Off,
}

/// Contour stitch (`AutoDigitizeOptions::outline_style`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OutlineStyle {
    /// Single running stitch.
    Run,
    /// Triple (bean) running stitch.
    #[default]
    Bean,
    /// Satin line of `outline_width_mm`.
    Satin,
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
/// Column parts at least this wide (mm) in a tight turn (inner rail shorter than 0.6 of the
/// outer one) are cut out of the column and sewn as the fill underneath: a professional
/// digitizer uses tatami for wide turning areas and satin only in gentle turns
/// (`docs/quality/reference-metrics.md` §11.2).
const WIDE_TIGHT_SATIN_MM: f64 = 7.0;
/// Stroke-like regions whose columns leave more than this fraction uncovered stay fills.
const MAX_UNCOVERED_FRACTION: f64 = 0.25;
/// ... or whose columns overlap on more than this fraction (strokes meeting in a wide core).
const MAX_MULTI_FRACTION: f64 = 0.12;
/// Layer rank of line-art networks (fills 0, satins 1, lines 2, outlines 3).
const LINE_ART_RANK: u8 = 2;
/// Stroke-like regions whose columns fan over more than this fraction of their length are
/// filled instead.
const MAX_FAN_FRACTION: f64 = 0.1;
/// A region at most this large (mm²) and at least [`DETAIL_AREA_RATIO`] times smaller than
/// a touching region of the same layer is a detail sewn on top of it.
const DETAIL_MAX_MM2: f64 = 25.0;
const DETAIL_AREA_RATIO: f64 = 2.0;
/// Holes up to this size (mm²) made only of regions sewn later are filled: the earlier fill
/// continues under the small detail (an iris under its pupil), so the ring around the detail
/// keeps its width when the detail's stitches spread.
const UNDER_HOLE_MM2: f64 = 6.0;
/// Margin (mm) a fill keeps from a small detail that had to be sewn before it (about the
/// fill's pull compensation).
const DETAIL_MARGIN_MM: f64 = 0.2;
/// How far the fill **shape** reaches under a satin border sewn after it (line art: satin
/// columns, satin lines, runs). The stitched rows reach further (pull compensation, row-end
/// placement): the reference designs tuck 0.9 mm (`docs/quality/reference-metrics.md` §3,
/// PLAN D-48); a 0.7 mm shape measured 1.05 mm stitched on the goat (§11), so the shape stops
/// at 0.55 mm. (Before D-48 fills reached the border's centre line, ≈ 1.5 mm.) Narrow borders
/// keep the rule "up to the medial axis plus a small underlap" when that reaches less.
const FILL_UNDER_BORDER_SHAPE_MM: f64 = 0.55;
/// A line sharing at least this share of its outline with one fill lies inside that fill (fill
/// on both sides): the fill stays continuous under it instead of tucking under a border.
const INSIDE_LINE_SHARE: f64 = 0.75;

/// Validated options plus derived tuning values.
#[derive(Clone)]
struct Settings {
    width_mm: f64,
    k: usize,
    /// `max_colors` 0: the color count is chosen from the image.
    auto_colors: bool,
    remove_background: bool,
    detail: f64,
    min_region_mm2: f64,
    outlines: bool,
    style: DigitizeStyle,
    line_art: LineArtMode,
    outline_color: Option<Rgb>,
    outline_style: OutlineStyle,
    outline_width_mm: f64,
    /// Design height (mm) instead of the width.
    height_mm: Option<f64>,
    /// Portrait detail level, 1–5.
    // Read only by the portrait module; builds without the model still validate it.
    #[cfg_attr(not(feature = "portrait-model"), allow(dead_code))]
    portrait_detail: u8,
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
        let outline_width_mm =
            if o.outline_width_mm.is_finite() { o.outline_width_mm.clamp(0.3, 10.0) } else { 0.9 };
        if let Some(hm) = o.height_mm
            && !(hm.is_finite() && hm > 0.0 && hm <= 10_000.0)
        {
            return Err(Error::Invalid(format!("height_mm must be between 0 and 10000 mm, got {hm}")));
        }
        if let Some(d) = o.portrait_detail
            && !(1..=5).contains(&d)
        {
            return Err(Error::Invalid(format!("portrait_detail must be between 1 and 5, got {d}")));
        }
        Ok(Settings {
            width_mm: o.width_mm,
            k,
            auto_colors: o.max_colors == 0,
            remove_background: o.remove_background,
            detail,
            min_region_mm2,
            outlines: o.outlines,
            style: o.style,
            line_art: o.line_art,
            outline_color: o.outline_color,
            outline_style: o.outline_style,
            outline_width_mm,
            height_mm: o.height_mm,
            portrait_detail: o.portrait_detail.unwrap_or(3),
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
    /// Small high-contrast regions (eyes, buttons) are kept down to this fraction of the
    /// minimum region area (illustrations keep smaller details).
    fn salient_factor(&self) -> f64 {
        let f = lerp(0.6, 0.1, self.detail);
        if self.style == DigitizeStyle::Illustration { f * 0.7 } else { f }
    }
    /// Line-art sensitivity: minimum darkness of a stroke against its surroundings (ΔL*).
    fn line_contrast(&self) -> f64 {
        lerp(26.0, 20.0, self.detail)
    }
    /// Satin columns allowed (not for photo-like images).
    fn columns(&self) -> bool {
        self.style != DigitizeStyle::Photo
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

/// The Portrait style in a build without the person-segmentation model.
#[cfg(not(feature = "portrait-model"))]
fn portrait_unavailable() -> Error {
    Error::Invalid(
        "the Portrait (faceless) style is not available in this build: it needs the Kasnak desktop app or the kasnak CLI"
            .into(),
    )
}

/// Convert an encoded image to objects (centered on the origin).
/// `Object::thread` indexes into the returned thread list.
pub fn auto_digitize(
    image_bytes: &[u8],
    options: &AutoDigitizeOptions,
) -> Result<(Vec<Object>, Vec<Thread>)> {
    auto_digitize_with_chart(image_bytes, options, None)
}

/// [`auto_digitize`] matching the colors to `chart` (a resolved chart, e.g. one of the user's
/// own) instead of the built-in chart named by `options.thread_chart`, which is then ignored.
/// `None` = as `auto_digitize`. The colors are matched while digitizing (colors on one thread
/// become one region), with CIEDE2000 (the palette metric for the ids `brother-pec` /
/// `janome-jef`); a chart without threads is an error.
pub fn auto_digitize_with_chart(
    image_bytes: &[u8],
    options: &AutoDigitizeOptions,
    chart: Option<&ThreadChart>,
) -> Result<(Vec<Object>, Vec<Thread>)> {
    let mut s = Settings::new(options)?;
    let chart = ChartMatcher::resolve(options.thread_chart.as_deref(), chart)?;
    let adjust = Adjust::new(options.brightness, options.contrast, options.sharpen);
    let mut img = raster::decode(image_bytes)?;
    if let Some(c) = &options.crop {
        img = adjust::crop(&img, adjust::crop_box(c, img.width, img.height)?);
    }
    if s.style == DigitizeStyle::Portrait {
        #[cfg(feature = "portrait-model")]
        return portrait::auto_digitize(&img, &s, adjust.as_ref(), chart.as_ref(), options.outlines_only);
        #[cfg(not(feature = "portrait-model"))]
        return Err(portrait_unavailable());
    }
    let (preview, factor) = prepare::preview(&img, PREVIEW_SIDE);
    let bg = prepare::detect_background(&preview, s.remove_background).bg;
    let bbox = prepare::content_bbox(&preview, bg.as_ref()).ok_or_else(no_content)?;
    drop(preview);
    let aspect = bbox.height() as f64 / bbox.width().max(1) as f64;
    if let Some(hm) = s.height_mm {
        // The working resolution follows the width; the final scale uses the height itself.
        s.width_mm = hm / aspect.max(1e-6);
    }
    let (work, raw) = prepare::build_working(
        &img,
        bbox,
        factor,
        bg,
        &WorkParams {
            long_mm: s.width_mm * aspect.max(1.0),
            px_mm: s.px_target_mm(),
            max_side: s.max_side(),
        },
        adjust.as_ref(),
    )?;
    drop(img);
    let a = analyze_colors(s, work, raw, None, aspect, chart.as_ref())?;
    let (seg, line_layer, w, h) = (a.seg, a.line_layer, a.w, a.h);
    s = a.s;

    // Final scale and centre from the cleaned-up foreground (and the line art).
    let (mut bx0, mut by0, mut bx1, mut by1) = (usize::MAX, usize::MAX, 0, 0);
    for r in seg.regions.iter().filter(|r| !r.is_bg()) {
        bx0 = bx0.min(r.x0);
        by0 = by0.min(r.y0);
        bx1 = bx1.max(r.x1);
        by1 = by1.max(r.y1);
    }
    if let Some(layer) = &line_layer {
        for i in (0..w * h).filter(|&i| layer.mask[i]) {
            let (x, y) = (i % w, i / w);
            bx0 = bx0.min(x);
            by0 = by0.min(y);
            bx1 = bx1.max(x + 1);
            by1 = by1.max(y + 1);
        }
    }
    if bx0 >= bx1 {
        return Err(no_content());
    }
    let px_mm = match s.height_mm {
        Some(hm) => hm / (by1 - by0) as f64,
        None => s.width_mm / (bx1 - bx0) as f64,
    };
    let (cx, cy) = ((bx0 + bx1) as f64 / 2.0, (by0 + by1) as f64 / 2.0);
    let to_mm = |p: &(f64, f64)| Point::new((p.0 - cx) * px_mm, (p.1 - cy) * px_mm);

    let classes = classify::classify(&seg, px_mm, &ClassParams::default());
    let mut centers = a.centers;
    if options.outlines_only {
        let objects = guide_objects(
            &s,
            &seg,
            &classes,
            line_layer.as_ref(),
            &mut centers,
            chart.as_ref(),
            px_mm,
            &to_mm,
        );
        if objects.is_empty() {
            return Err(no_content());
        }
        return Ok(assign_threads(objects, &centers, chart.as_ref()));
    }
    // Thread indices of the line art (per line color) and of the contour, decided before the
    // regions are ordered: regions of those colors go last and join the line block.
    let line_color_idx = line_color_indices(line_layer.as_ref(), &seg, &mut centers, s.k, chart.as_ref());
    let contour_idx = contour_index(&s, line_layer.as_ref(), &mut centers, chart.as_ref());
    let late: Vec<usize> = line_color_idx.iter().copied().chain(contour_idx).collect();
    let mut objects = build_objects(&s, &seg, &classes, &centers, px_mm, &to_mm, &late, None);
    let vec = Vectorize {
        tol_px: (s.tolerance_mm() / px_mm).max(0.8),
        corner_deg: s.corner_deg(),
        smooth_iterations: s.smooth_iterations(),
        frame: (w as f64, h as f64),
    };
    // Line art and contours: one block per color at the end, chained to minimise jumps.
    let mut line_objects = Vec::new();
    if let Some(layer) = &line_layer {
        for (k, &ci) in line_color_idx.iter().enumerate() {
            let sub: Vec<bool> = layer.labels.iter().map(|&l| l as usize == k).collect();
            line_objects.extend(line_art_objects(&s, &sub, w, h, px_mm, &vec, &to_mm, ci, &centers));
        }
    }
    if let Some(ci) = contour_idx {
        let near_line = line_layer.as_ref().map(|l| dilate(&l.mask, w, h, 2));
        line_objects.extend(contour_objects(
            &s,
            &seg,
            &classes,
            &centers,
            ci,
            near_line.as_deref(),
            px_mm,
            &vec,
            &to_mm,
        ));
    }
    // Continue with the thread the regions ended with. Region objects of the line colors
    // (sewn last anyway) join the line chain, so black fills and black lines are visited in
    // one nearest-neighbour tour.
    let line_threads: Vec<usize> = line_objects.iter().map(|o| o.thread).collect();
    let mut k = objects.len();
    while k > 0 && line_threads.contains(&objects[k - 1].thread) {
        k -= 1;
    }
    let tail = objects.split_off(k);
    let start = objects.last().and_then(|o| object_points(o).last().copied());
    let last_thread = tail.first().or(objects.last()).map(|o| o.thread);
    let chain: Vec<Object> = tail.into_iter().chain(line_objects).collect();
    objects.extend(chain_line_objects(chain, last_thread, start));
    if objects.is_empty() {
        return Err(no_content());
    }
    // Fills grow under the objects sewn after them: an edge-run underlay along that hidden
    // outline only piles thread on thread (the main source of deep thread stacks, 2026-12-12).
    for o in objects.iter_mut().filter(|o| matches!(o.stitch, StitchKind::Fill(_))) {
        o.skip_hidden_edge_run = Some(true);
    }
    Ok(assign_threads(objects, &centers, chart.as_ref()))
}

/// The color analysis of [`auto_digitize`], shared with [`preview_colors`]: line art,
/// color reduction (and chart matching) and the cleaned-up segmentation of a working image.
struct Analysis {
    /// Settings with the style resolved (`auto` → illustration or logo).
    s: Settings,
    seg: segment::Segmentation,
    /// Region colors (`Region::color` indexes them).
    centers: Vec<color::Lab>,
    line_layer: Option<lineart::LineArtLayer>,
    w: usize,
    h: usize,
}

/// Line art, color reduction and segmentation of `work` (`aspect` = content height / width).
/// `before`: the working colors before brightness / contrast / sharpen, when adjusted — the
/// line art and the automatic color count (`max_colors` 0) are decided on them, so an
/// adjustment recolors the artwork but does not change its structure. `lines`: a line-art
/// layer found elsewhere (the live preview detects it at a higher resolution), or `None` to
/// detect it here.
fn analyze_colors(
    mut s: Settings,
    mut work: prepare::Working,
    before: Option<prepare::Before>,
    lines: Option<Option<lineart::LineArtLayer>>,
    aspect: f64,
    chart: Option<&ChartMatcher>,
) -> Result<Analysis> {
    let (w, h) = (work.w, work.h);

    // Pixel size estimate from the foreground box (final scale is computed after cleanup).
    let fg_box = |fg: &[bool]| {
        let (mut x0, mut x1) = (usize::MAX, 0);
        for y in 0..h {
            for x in 0..w {
                if fg[y * w + x] {
                    x0 = x0.min(x);
                    x1 = x1.max(x + 1);
                }
            }
        }
        (x0 < x1).then_some(x1 - x0)
    };
    let fg_w = fg_box(&work.fg).ok_or_else(no_content)?;
    let px_est = s.width_mm / fg_w as f64;
    let min_px = (s.min_region_mm2 / (px_est * px_est)).max(1.0);

    let mut line_layer = match lines {
        Some(layer) => layer,
        None => match &before {
            // Detected on the colors before the adjustments.
            Some(b) => {
                let adjusted = std::mem::replace(&mut work.lab, b.lab.clone());
                let layer = detect_line_art(&s, &work, px_est, s.width_mm * (1.0 + aspect));
                work.lab = adjusted;
                layer
            }
            None => detect_line_art(&s, &work, px_est, s.width_mm * (1.0 + aspect)),
        },
    };
    // Line colors follow brightness / contrast.
    if let (Some(layer), Some(prepare::Before { tone: Some(t), .. })) = (&mut line_layer, &before) {
        for c in &mut layer.colors {
            *c = t.apply(*c);
        }
    }
    if s.style == DigitizeStyle::Auto {
        s.style = if line_layer.is_some() { DigitizeStyle::Illustration } else { DigitizeStyle::Logo };
    }
    if let Some(layer) = &line_layer {
        // The anti-aliasing halo is about one source pixel wide (more when upscaled).
        let halo = work.upscale.max(1.0).ceil() as usize;
        lineart::inpaint(&mut work, &layer.mask, halo);
    }

    let min_salient = (min_px * s.salient_factor()).max(1.0);
    let params = |cap, auto| QuantParams {
        k: AUTO_MAX_COLORS.max(cap),
        cap,
        auto,
        merge_de00: MERGE_DE00,
        min_cluster_px: min_salient.ceil() as usize,
    };
    // Every count is merged down from the automatic clusters, so the colors are the picture's own
    // (never a mean of two distant ones); the automatic count is found on the colors before the
    // adjustments.
    let (cap, auto) = match before {
        Some(b) if s.auto_colors => {
            let mut raw = work.clone();
            raw.lab = b.lab;
            if let Some(layer) = &line_layer {
                lineart::inpaint(&mut raw, &layer.mask, work.upscale.max(1.0).ceil() as usize);
            }
            (quantize::quantize(&raw, &params(s.k, true)).centers.len().max(1), false)
        }
        _ => (s.k, s.auto_colors),
    };
    let mut q = quantize::quantize(&work, &params(cap, auto));
    if q.centers.is_empty() {
        return Err(no_content());
    }
    // The automatic count is the budget the line art shares: a line color close to a region
    // color (black lines next to a black jacket) reuses it instead of adding a thread.
    if s.auto_colors {
        s.k = q.centers.len();
    }
    // Thread chart: clusters on the same thread become one color before segmentation.
    if let Some(m) = chart {
        m.merge_clusters(&mut q);
    }
    let bg_lab = work.bg.map(|b| b.lab);
    let color_of = |c: u16| if c == BG { bg_lab } else { q.centers.get(c as usize).copied() };
    let seg0 = segment::segment(&q.labels, w, h);
    let labels = segment::merge_small(&q.labels, &seg0, min_px, Some((&color_of, min_salient)));
    drop(seg0);
    let mut seg = segment::segment(&labels, w, h);
    // Anti-aliasing fringes between two colors (≈ 1–2 source pixels wide).
    let fringe_half_width = work.upscale.max(1.0);
    if let Some(l2) = segment::merge_fringes(&labels, &seg, &color_of, fringe_half_width) {
        let s2 = segment::segment(&l2, w, h);
        let l3 = segment::merge_small(&l2, &s2, min_px, Some((&color_of, min_salient)));
        seg = segment::segment(&l3, w, h);
    }
    // Thin color slivers (shading strokes thinner than a satin line, left-overs of anti-aliasing
    // around the removed line art) merge into their dominant neighbour; in logos and photos the
    // long thin lines of the picture stay.
    if let Some(l2) = merge_thin_regions(&seg, px_est, &color_of, s.style == DigitizeStyle::Illustration) {
        seg = segment::segment(&l2, w, h);
    }
    drop(work);
    Ok(Analysis { s, seg, centers: q.centers, line_layer, w, h })
}

/// Color index (into `centers`, extended as needed) of every line-art color. A line color that
/// would exceed `max_colors` (`k`) uses the closest region color instead when that is similar
/// enough (black outlines in a near-black navy).
fn line_color_indices(
    line_layer: Option<&lineart::LineArtLayer>,
    seg: &segment::Segmentation,
    centers: &mut Vec<color::Lab>,
    k: usize,
    chart: Option<&ChartMatcher>,
) -> Vec<usize> {
    let used_colors = {
        let mut used: Vec<u16> = seg.regions.iter().filter(|r| !r.is_bg()).map(|r| r.color).collect();
        used.sort_unstable();
        used.dedup();
        used
    };
    line_layer
        .map(|l| {
            let mut n_used = used_colors.len();
            l.colors
                .iter()
                .map(|&c| {
                    let nearest = used_colors.iter().map(|&u| u as usize).min_by(|&a, &b| {
                        color::ciede2000(centers[a], c).total_cmp(&color::ciede2000(centers[b], c))
                    });
                    match nearest {
                        Some(i) if n_used >= k && color::ciede2000(centers[i], c) < LINE_COLOR_SUBST_DE00 => {
                            i
                        }
                        _ => {
                            let before = centers.len();
                            let i = color_index_in(centers, c, chart);
                            if centers.len() > before {
                                n_used += 1;
                            }
                            i
                        }
                    }
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Color index of the contour thread (with `outlines`): `outline_color`, else the darkest
/// line-art color, else #1b1b1b.
fn contour_index(
    s: &Settings,
    line_layer: Option<&lineart::LineArtLayer>,
    centers: &mut Vec<color::Lab>,
    chart: Option<&ChartMatcher>,
) -> Option<usize> {
    // The darkest line color (outlines) is also the automatic contour color.
    let line_color = line_layer.and_then(|l| l.colors.iter().copied().min_by(|a, b| a.l.total_cmp(&b.l)));
    s.outlines.then(|| {
        let contour =
            s.outline_color.map(color::rgb8_to_lab).or(line_color).unwrap_or(color::rgb8_to_lab(CONTOUR_RGB));
        color_index_in(centers, contour, chart)
    })
}

/// [`color_index`], but with a thread chart a color matching the same thread as an existing
/// one reuses it.
fn color_index_in(centers: &mut Vec<color::Lab>, c: color::Lab, chart: Option<&ChartMatcher>) -> usize {
    if let Some(m) = chart {
        let t = m.nearest(c);
        if let Some(i) = (0..centers.len()).find(|&i| m.nearest(centers[i]) == t) {
            return i;
        }
    }
    color_index(centers, c)
}

/// Largest deviation (mm) of a traced guide outline from the region edge (AD-06).
const GUIDE_TOLERANCE_MM: f64 = 0.1;

/// Outlines only (AD-06): every region as a closed guide path along its exact edge (no growth
/// under neighbours, holes kept; regions sharing an edge share it within the tolerance), the
/// line art as open centre lines, all smoothed (no pixel staircase) and simplified within
/// [`GUIDE_TOLERANCE_MM`]. Larger regions come first, so smaller ones lie on top. Each
/// object keeps the stitch type auto-digitize would give it (fill for regions, run / satin
/// line for line art), so turning a guide into a stitched object sews sensibly.
#[allow(clippy::too_many_arguments)]
fn guide_objects(
    s: &Settings,
    seg: &segment::Segmentation,
    cls: &Classification,
    line_layer: Option<&lineart::LineArtLayer>,
    centers: &mut Vec<color::Lab>,
    chart: Option<&ChartMatcher>,
    px_mm: f64,
    to_mm: &dyn Fn(&(f64, f64)) -> Point,
) -> Vec<Object> {
    let vec = Vectorize {
        tol_px: (GUIDE_TOLERANCE_MM.min(s.tolerance_mm()) / px_mm).max(0.5),
        corner_deg: s.corner_deg(),
        smooth_iterations: s.smooth_iterations(),
        frame: (seg.w as f64, seg.h as f64),
    };
    let mut regions: Vec<u32> =
        (0..seg.regions.len() as u32).filter(|&r| cls.classes[r as usize].is_some()).collect();
    regions.sort_by_key(|&r| (std::cmp::Reverse(seg.regions[r as usize].area), r));
    let mut objects = Vec::new();
    for r in regions {
        let Some(c) = cls.classes[r as usize].as_ref() else { continue };
        let Some(path) = rings_to_path(&c.rings, &vec, to_mm) else { continue };
        let color = seg.regions[r as usize].color as usize;
        let name = color::color_name(centers[color]);
        let mut o = Object::new(Shape::Path { path }, StitchKind::Fill(FillParams::default()), color)
            .with_name(format!("{name} outline"));
        o.guide = true;
        objects.push(o);
    }
    if let Some(layer) = line_layer {
        let line_idx = line_color_indices(Some(layer), seg, centers, s.k, chart);
        for (k, &ci) in line_idx.iter().enumerate() {
            let sub: Vec<bool> = layer.labels.iter().map(|&l| l as usize == k).collect();
            for mut o in line_art_objects(s, &sub, seg.w, seg.h, px_mm, &vec, to_mm, ci, centers) {
                o.guide = true;
                objects.push(o);
            }
        }
    }
    objects
}

/// Widest stroke handled as line art (mm); wider dark strokes go through the region pipeline
/// (satin columns).
const LINE_ART_MAX_MM: f64 = 1.2;
/// Shortest line-art or contour piece kept (mm).
const LINE_MIN_LEN_MM: f64 = 1.5;
/// Line pieces whose ends are closer than this (mm) are joined into one line.
const LINE_BRIDGE_MM: f64 = 1.2;
/// Thin color regions contrasting at least this much (ΔE00) with their dominant neighbour are
/// kept as details in illustrations.
const THIN_DETAIL_DE00: f64 = 30.0;
/// Logos and photos: a thin region at least this many times as long as wide is a line of the
/// picture (the white zigzag in a band of a logo), not a sliver.
const REAL_LINE_RATIO: f64 = 30.0;
/// Line art is "strong" (auto mode) when its centre lines are at least this many times the
/// design's width + height long.
const LINE_ART_STRONG_FACTOR: f64 = 2.0;
/// A line color beyond `max_colors` is replaced by the closest region color within this ΔE00.
const LINE_COLOR_SUBST_DE00: f64 = 30.0;
/// Default contour color.
const CONTOUR_RGB: Rgb = Rgb::new(0x1b, 0x1b, 0x1b);

/// Detect the line-art layer according to the options (auto: only a strong layer).
fn detect_line_art(
    s: &Settings,
    work: &prepare::Working,
    px_mm: f64,
    w_plus_h_mm: f64,
) -> Option<lineart::LineArtLayer> {
    let wanted = match s.line_art {
        LineArtMode::Off => false,
        LineArtMode::On => true,
        LineArtMode::Auto => s.style != DigitizeStyle::Photo,
    };
    if !wanted {
        return None;
    }
    let p = lineart::LineArtParams {
        max_width_px: (LINE_ART_MAX_MM / px_mm).max(1.5),
        contrast: s.line_contrast() as f32,
        max_l: 50.0,
        blob_min_px: (0.2 / (px_mm * px_mm)).max(6.0),
        min_len_px: (LINE_MIN_LEN_MM / px_mm).max(3.0),
    };
    let layer = lineart::detect(work, &p)?;
    let strong = layer.length_px * px_mm >= LINE_ART_STRONG_FACTOR * w_plus_h_mm;
    let keep = match s.line_art {
        LineArtMode::On => true,
        _ => s.style == DigitizeStyle::Illustration || strong,
    };
    keep.then_some(layer)
}

/// Index of a center close to `c` (ΔE00 < merge threshold), or a new one.
fn color_index(centers: &mut Vec<color::Lab>, c: color::Lab) -> usize {
    if let Some(i) = (0..centers.len())
        .filter(|&i| color::ciede2000(centers[i], c) < MERGE_DE00)
        .min_by(|&a, &b| color::ciede2000(centers[a], c).total_cmp(&color::ciede2000(centers[b], c)))
    {
        return i;
    }
    centers.push(c);
    centers.len() - 1
}

/// Binary dilation by `r` pixels (square).
fn dilate(mask: &[bool], w: usize, h: usize, r: usize) -> Vec<bool> {
    let mut out = vec![false; w * h];
    for i in (0..w * h).filter(|&i| mask[i]) {
        let (x, y) = (i % w, i / w);
        for yy in y.saturating_sub(r)..=(y + r).min(h - 1) {
            for xx in x.saturating_sub(r)..=(x + r).min(w - 1) {
                out[yy * w + xx] = true;
            }
        }
    }
    out
}

/// Stitch for a line of `width_mm`: satin line from 0.8 mm, bean from 0.5 mm, else a run.
fn line_stitch(width_mm: f64, px_mm: f64, run_len: f64) -> (StitchKind, &'static str) {
    if width_mm >= SATIN_LINE_MIN_MM {
        let width = (((width_mm + 0.5 * px_mm) * 10.0).ceil() / 10.0).max(SATIN_LINE_MIN_MM);
        (StitchKind::Satin(SatinParams { width, centre_line: true, ..SatinParams::default() }), "satin line")
    } else if width_mm >= 0.5 {
        (StitchKind::Run(RunParams { length: run_len, repeats: 3, ..Default::default() }), "line")
    } else {
        (StitchKind::Run(RunParams { length: run_len, repeats: 1, ..Default::default() }), "line")
    }
}

/// Run stitch length for line art and contours (shorter for fine detail).
fn line_run_length(s: &Settings) -> f64 {
    lerp(2.5, 1.8, s.detail)
}

/// Running-stitch length for one line (mm): `base`, shortened on tight curves so a small
/// ring (an iris outline) stays round instead of becoming a polygon: √(0.8·R) keeps the
/// chord within 0.1 mm of a curve of radius R; at least 0.8 mm.
fn curve_run_length(pts: &[(f64, f64)], closed: bool, px_mm: f64, base: f64) -> f64 {
    let pts = trace::smooth_contour(pts, closed, 40.0, 4, &|_| false);
    let r_mm = lines::typical_radius_px(&pts, closed, 0.8 / px_mm) * px_mm;
    (0.8 * r_mm).sqrt().clamp(0.8, base.max(0.8))
}

fn piece_object(
    piece: &lines::LinePiece,
    stitch: StitchKind,
    vec: &Vectorize,
    to_mm: &dyn Fn(&(f64, f64)) -> Point,
    color: usize,
    name: String,
) -> Option<Object> {
    let closed = piece.closed && piece.pts.len() >= 4;
    let sp = match vec.subpath(&piece.pts, closed, to_mm) {
        Some((_, sp)) => sp,
        None if closed => vec.subpath(&piece.pts, false, to_mm)?.1,
        None => return None,
    };
    Some(Object::new(Shape::Path { path: Path { subpaths: vec![sp] } }, stitch, color).with_name(name))
}

/// Objects for the line-art layer.
#[allow(clippy::too_many_arguments)]
fn line_art_objects(
    s: &Settings,
    mask: &[bool],
    w: usize,
    h: usize,
    px_mm: f64,
    vec: &Vectorize,
    to_mm: &dyn Fn(&(f64, f64)) -> Point,
    color: usize,
    centers: &[color::Lab],
) -> Vec<Object> {
    let name = color::color_name(centers[color]);
    // Close 1-2 px gaps so broken outlines become continuous lines.
    let closed = erode(&dilate(mask, w, h, 1), w, h, 1);
    let pieces = lines::mask_lines(&closed, w, h, SATIN_LINE_MIN_MM / px_mm, line_min_len_mm(s) / px_mm);
    lines::bridge(pieces, LINE_BRIDGE_MM / px_mm, SATIN_LINE_MIN_MM / px_mm)
        .iter()
        .filter_map(|p| {
            let run_len = curve_run_length(&p.pts, p.closed, px_mm, line_run_length(s));
            let (stitch, label) = line_stitch(p.width_px * px_mm, px_mm, run_len);
            piece_object(p, stitch, vec, to_mm, color, format!("{name} {label}"))
        })
        .collect()
}

/// Contour objects: every visible region boundary once (shared edges between two regions
/// get one line, plus the outer silhouette), in the contour color. Boundaries along existing
/// line art, along thin line regions, or against a region as dark as the contour are skipped.
#[allow(clippy::too_many_arguments)]
fn contour_objects(
    s: &Settings,
    seg: &segment::Segmentation,
    cls: &Classification,
    centers: &[color::Lab],
    color: usize,
    near_line: Option<&[bool]>,
    px_mm: f64,
    vec: &Vectorize,
    to_mm: &dyn Fn(&(f64, f64)) -> Point,
) -> Vec<Object> {
    let contour = centers[color];
    let blocks = |r: u32| -> bool {
        // Regions that never get a contour drawn against them.
        if r == lines::OUTSIDE {
            return false;
        }
        let reg = &seg.regions[r as usize];
        if reg.is_bg() {
            return false;
        }
        let class = cls.classes[r as usize].as_ref().map(|c| c.class);
        class == Some(Class::Run)
            || centers.get(reg.color as usize).is_some_and(|&c| c.dist(contour) < CONTOUR_SAME_DE)
    };
    let is_bg = |r: u32| r == lines::OUTSIDE || seg.regions[r as usize].is_bg();
    let draw = |a: u32, pa: Option<usize>, b: u32, pb: Option<usize>| -> bool {
        if is_bg(a) && is_bg(b) || blocks(a) || blocks(b) {
            return false;
        }
        let near = |p: Option<usize>| p.is_some_and(|i| near_line.is_some_and(|m| m[i]));
        !(near(pa) || near(pb))
    };
    let (stitch, label) = match s.outline_style {
        OutlineStyle::Run => (
            StitchKind::Run(RunParams { length: line_run_length(s), repeats: 1, ..Default::default() }),
            "contour",
        ),
        OutlineStyle::Bean => (
            StitchKind::Run(RunParams { length: line_run_length(s), repeats: 3, ..Default::default() }),
            "contour",
        ),
        OutlineStyle::Satin => (
            StitchKind::Satin(SatinParams {
                width: s.outline_width_mm,
                centre_line: true,
                ..SatinParams::default()
            }),
            "contour",
        ),
    };
    let name = color::color_name(contour);
    let pieces = lines::boundary_lines(seg, &draw, line_min_len_mm(s) / px_mm);
    lines::bridge(pieces, LINE_BRIDGE_MM / px_mm, f64::INFINITY)
        .iter()
        .filter_map(|p| {
            let mut stitch = stitch.clone();
            if let StitchKind::Run(r) = &mut stitch {
                r.length = curve_run_length(&p.pts, p.closed, px_mm, r.length);
            }
            piece_object(p, stitch, vec, to_mm, color, format!("{name} {label}"))
        })
        .collect()
}

/// Contour is skipped against regions closer than this (ΔE76) to the contour color.
const CONTOUR_SAME_DE: f32 = 20.0;

/// Reverse an open subpath (handles swap sides).
fn reversed(sp: &SubPath) -> SubPath {
    SubPath {
        nodes: sp
            .nodes
            .iter()
            .rev()
            .map(|n| kasnak_core::PathNode { p: n.p, h_in: n.h_out, h_out: n.h_in, kind: n.kind })
            .collect(),
        closed: sp.closed,
    }
}

/// Outline points of an object (path nodes, or both rails of a column).
fn object_points(o: &Object) -> Vec<Point> {
    let nodes =
        |p: &Path| -> Vec<Point> { p.subpaths.iter().flat_map(|sp| sp.nodes.iter().map(|n| n.p)).collect() };
    match &o.shape {
        Shape::Path { path } => nodes(path),
        Shape::Column { rail_a, rail_b, .. } => {
            let mut v = nodes(rail_a);
            v.extend(nodes(rail_b));
            v
        }
        _ => Vec::new(),
    }
}

/// Order the objects of the line colors by nearest neighbour, grouped by thread (the one
/// the regions ended with first), starting near `start`. Open lines are entered at their
/// nearer end (reversed when needed) and left at the other; closed lines, fills and columns
/// are entered and left near their closest outline point.
fn chain_line_objects(
    mut objs: Vec<Object>,
    first_thread: Option<usize>,
    start: Option<Point>,
) -> Vec<Object> {
    // Entry distance from `at`, exit point and whether to reverse the line.
    let visit = |o: &Object, at: Option<Point>| -> (f64, Option<Point>, bool) {
        if let Shape::Path { path } = &o.shape
            && !matches!(o.stitch, StitchKind::Fill(_))
            && path.subpaths.len() == 1
            && !path.subpaths[0].closed
            && !path.subpaths[0].nodes.is_empty()
        {
            let sp = &path.subpaths[0];
            let (a, b) = (sp.nodes[0].p, sp.nodes[sp.nodes.len() - 1].p);
            let (da, db) = at.map_or((0.0, 0.0), |p| (p.dist(a), p.dist(b)));
            return if db < da { (db, Some(a), true) } else { (da, Some(b), false) };
        }
        let pts = object_points(o);
        match at {
            Some(p) => pts
                .iter()
                .map(|q| (p.dist(*q), *q))
                .min_by(|x, y| x.0.total_cmp(&y.0))
                .map_or((f64::MAX, Some(p), false), |(d, q)| (d, Some(q), false)),
            None => (0.0, pts.first().copied(), false),
        }
    };
    // Threads in order of first appearance, the one the regions ended with first.
    let mut threads: Vec<usize> =
        first_thread.filter(|t| objs.iter().any(|o| o.thread == *t)).into_iter().collect();
    for o in &objs {
        if !threads.contains(&o.thread) {
            threads.push(o.thread);
        }
    }
    let mut out = Vec::with_capacity(objs.len());
    let mut at: Option<Point> = start;
    for t in threads {
        let mut group: Vec<Object> = Vec::new();
        let mut rest = Vec::new();
        for o in objs.drain(..) {
            if o.thread == t { group.push(o) } else { rest.push(o) }
        }
        objs = rest;
        while !group.is_empty() {
            let (i, (_, exit, reverse)) = group
                .iter()
                .map(|o| visit(o, at))
                .enumerate()
                .min_by(|a, b| a.1.0.total_cmp(&b.1.0).then(a.0.cmp(&b.0)))
                .expect("non-empty group");
            let mut o = group.remove(i);
            if reverse && let Shape::Path { path } = &mut o.shape {
                path.subpaths[0] = reversed(&path.subpaths[0]);
            }
            at = exit.or(at);
            out.push(o);
        }
    }
    out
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
/// `options` only `detail`, `min_region_mm2`, the contour options (`outlines`,
/// `outline_color`, `outline_style`, `outline_width_mm`), `thread_chart` and `region_mode`
/// are used (no crop or adjustments: the backdrop is used as it is). `region_mode` decides what
/// the region becomes (see [`RegionMode`]); the contour is added in the `fill` and `satin`
/// modes. `tolerance` ≤ 0 or not finite means [`DEFAULT_REGION_TOLERANCE`]. Returns one
/// thread (the region's mean color, or its nearest chart thread), plus the contour thread.
pub fn digitize_region(
    image_bytes: &[u8],
    pixel: (u32, u32),
    mm_per_px: f64,
    options: &AutoDigitizeOptions,
    tolerance: f64,
) -> Result<(Vec<Object>, Vec<Thread>)> {
    digitize_region_with_chart(image_bytes, pixel, mm_per_px, options, tolerance, None)
}

/// [`digitize_region`] matching the region's thread to `chart` (a resolved chart, e.g. one of
/// the user's own) instead of the built-in chart named by `options.thread_chart`, which is then
/// ignored. `None` = as `digitize_region`.
pub fn digitize_region_with_chart(
    image_bytes: &[u8],
    pixel: (u32, u32),
    mm_per_px: f64,
    options: &AutoDigitizeOptions,
    tolerance: f64,
    chart: Option<&ThreadChart>,
) -> Result<(Vec<Object>, Vec<Thread>)> {
    if !mm_per_px.is_finite() || mm_per_px <= 0.0 || mm_per_px > 1000.0 {
        return Err(Error::Invalid(format!("mm_per_px must be a positive number, got {mm_per_px}")));
    }
    let tol = if tolerance.is_finite() && tolerance > 0.0 { tolerance } else { DEFAULT_REGION_TOLERANCE };
    let chart = ChartMatcher::resolve(options.thread_chart.as_deref(), chart)?;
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
    let labels = segment::merge_small(&labels, &seg0, min_px, None);
    let seg = segment::segment(&labels, ww, wh);
    let (ox, oy) = (crop.x0 as f64, crop.y0 as f64);
    let to_mm = |p: &(f64, f64)| Point::new((ox + p.0 * sx) * mm_per_px, (oy + p.1 * sy) * mm_per_px);
    let classes = classify::classify(&seg, px_mm, &ClassParams::default());
    let mut centers = vec![sel.color];
    // Contour: the region's boundary in the contour thread (skipped when the region itself
    // is as dark as the contour color).
    let contour_idx = s.outlines.then(|| {
        let c = color::rgb8_to_lab(s.outline_color.unwrap_or(CONTOUR_RGB));
        color_index_in(&mut centers, c, chart.as_ref())
    });
    let vec = Vectorize {
        tol_px: (s.tolerance_mm() / px_mm).max(0.8),
        corner_deg: s.corner_deg(),
        smooth_iterations: s.smooth_iterations(),
        frame: (ww as f64, wh as f64),
    };
    let mode = options.region_mode;
    let mut objects = match mode {
        RegionMode::Fill => build_objects(&s, &seg, &classes, &centers, px_mm, &to_mm, &[], None),
        _ => modes::region_objects(&s, mode, &seg, &classes, &centers, px_mm, &vec, &to_mm)?,
    };
    if let Some(ci) = contour_idx
        && !objects.is_empty()
        && matches!(mode, RegionMode::Fill | RegionMode::Satin)
    {
        objects.extend(contour_objects(&s, &seg, &classes, &centers, ci, None, px_mm, &vec, &to_mm));
    }
    if objects.is_empty() {
        return Err(Error::Invalid("the selected region is too small to digitize".into()));
    }
    Ok(assign_threads(objects, &centers, chart.as_ref()))
}

/// Satin-column decomposition parameters at `px_mm` (working pixel size).
fn column_params(s: &Settings, px_mm: f64) -> columns::ColumnParams {
    columns::ColumnParams {
        step_px: (0.4 / px_mm).max(1.0),
        rung_spacing_px: (2.5 / px_mm).max(3.0),
        max_half_px: COLUMN_MAX_MM * 0.5 / px_mm,
        min_len_px: (1.0 / px_mm).max(3.0),
        leftover_min_px: (0.25 / (px_mm * px_mm)).max(4.0),
        overlap_px: s.overlap_mm() / px_mm,
        wide_tight_px: WIDE_TIGHT_SATIN_MM / px_mm,
    }
}

/// What an ordered item produces.
#[derive(Clone, Copy)]
enum ItemKind {
    Region(u32),
}

/// Order the regions and build the objects (with color index in `Object::thread`).
/// `late_colors`: colors that also have line art sewn at the end; their regions go last so
/// they join the line block. `portrait_depth` (Portrait style): the sewing depth of every
/// color (clothes, skin, hair, accessories) instead of the hull-area depth, and every region
/// its own fill angle (`portrait::fill_angles`).
#[allow(clippy::too_many_arguments)]
fn build_objects(
    s: &Settings,
    seg: &segment::Segmentation,
    cls: &Classification,
    centers: &[color::Lab],
    px_mm: f64,
    to_mm: &dyn Fn(&(f64, f64)) -> Point,
    late_colors: &[usize],
    portrait_depth: Option<&[f64]>,
) -> Vec<Object> {
    let n = seg.regions.len();
    let column_params = column_params(s, px_mm);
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
        if c.class == Class::Satin && !s.columns() {
            c.class = Class::Fill;
        }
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
        // Columns whose stitches fan (tight turns for their width) look radial: fill instead.
        let fans = |la: &columns::LineArt| {
            let len: f64 = la.columns.iter().map(|c| c.length_px).sum();
            let fan: f64 = la.columns.iter().map(|c| c.length_px * c.fan_fraction).sum();
            fan > MAX_FAN_FRACTION * len
        };
        // A small piece cut into several columns (a shadow crescent in an eye) is a small fill.
        let fragmented = |la: &columns::LineArt| {
            la.columns.len() > 2 && la.area_px as f64 * px_mm * px_mm < DETAIL_MAX_MM2
        };
        match columns::decompose(seg, r as u32, &column_params) {
            Some(la)
                if (la.uncovered_px as f64) <= MAX_UNCOVERED_FRACTION * la.area_px as f64
                    && (la.multi_px as f64) <= MAX_MULTI_FRACTION * la.area_px as f64
                    && (holes || elongated(&la))
                    && !fans(&la)
                    && !fragmented(&la) =>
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
    // Region objects grown under their neighbours (fills and satin shapes; line-art networks are
    // sewn as columns).
    let grown_object: Vec<bool> = (0..n)
        .map(|r| {
            line_art[r].is_none()
                && classes[r].as_ref().is_some_and(|c| matches!(c.class, Class::Fill | Class::Satin))
        })
        .collect();
    let near = distance::nearest_other(seg);
    let fg: Vec<u32> = (0..n as u32).filter(|&r| classes[r as usize].is_some()).collect();
    let class_of = |r: u32| classes[r as usize].as_ref().map(|c| c.class);
    let color_depth = match portrait_depth {
        Some(d) => d.to_vec(),
        None => color_depths(seg, classes, centers.len()),
    };
    let design_angle = design_fill_angle(seg, classes);
    #[cfg(any(feature = "portrait-model", test))]
    let region_angles = portrait_depth.map(|d| portrait::fill_angles(seg, classes, d));
    #[cfg(not(any(feature = "portrait-model", test)))]
    let region_angles: Option<Vec<f64>> = None;
    // Illustrations and photos: outlines come from the line-art layer (or there are none);
    // colored lines are shading strokes sewn with their color (no on-top constraint, later
    // fills overlap their edges).
    let flat_lines = matches!(s.style, DigitizeStyle::Illustration | DigitizeStyle::Photo);
    let mut items: Vec<Item> = Vec::new();
    let mut kinds: Vec<ItemKind> = Vec::new();
    let mut item_of = vec![usize::MAX; n];
    for &r in &fg {
        let reg = &seg.regions[r as usize];
        let class = class_of(r).unwrap_or(Class::Fill);
        // Line art (an outline network framing other regions) is sewn on top of everything
        // it frames: after ordinary satins, with the run lines.
        item_of[r as usize] = items.len();
        let late = if late_colors.contains(&(reg.color as usize)) { LATE_DEPTH } else { 0.0 };
        let depth = if class == Class::Fill || !is_network[r as usize] {
            color_depth[reg.color as usize]
        } else {
            0.0
        } + late;
        items.push(Item {
            color: reg.color,
            // Satin pieces that are not line art share the fills' rank, so a color's fills
            // and satins can be one block.
            rank: if is_network[r as usize] && !flat_lines {
                LINE_ART_RANK
            } else if class == Class::Satin || (flat_lines && class == Class::Run) {
                0
            } else {
                class.rank()
            },
            area: reg.area as f64,
            depth,
            centroid: reg.centroid(),
            bbox: (reg.x0 as f64, reg.y0 as f64, reg.x1 as f64, reg.y1 as f64),
        });
        kinds.push(ItemKind::Region(r));
    }
    // Layering constraints between touching regions, always from the lower to the higher key.
    let key = |r: u32| (items[item_of[r as usize]].rank, -(seg.regions[r as usize].area as f64), r);
    let mut before = Vec::new();
    let mut prefer = Vec::new();
    for &a in &fg {
        for &b in seg.adj[a as usize].keys() {
            if b <= a || classes[b as usize].is_none() {
                continue;
            }
            let (lo, hi) =
                if key(a).partial_cmp(&key(b)) == Some(std::cmp::Ordering::Less) { (a, b) } else { (b, a) };
            let (il, ih) = (item_of[lo as usize], item_of[hi as usize]);
            // Only real overlaps force an order: line art and satins on top of the fills they
            // touch. Touching fills need none (the earlier one extends under the later one),
            // so each color can be sewn as one block.
            if items[il].rank < items[ih].rank {
                before.push((il, ih));
            } else if items[ih].area * DETAIL_AREA_RATIO <= items[il].area
                && items[ih].area * px_mm * px_mm <= DETAIL_MAX_MM2
            {
                // Small details (an eye white, an iris, a button) preferably go on top of the
                // much larger region around them: sewn first, the big fill's edge would cover
                // a millimetre-sized detail. Soft: it steers the color order only.
                prefer.push((il, ih));
            }
        }
    }
    let order = order::sequence(&items, &before, &prefer);
    let mut pos = vec![0usize; items.len()];
    for (p, &i) in order.iter().enumerate() {
        pos[i] = p;
    }
    // Does the object of region `a` grow under region `q`? Under everything sewn after it, and
    // under the edge of a satin (or, flat, a run line) sewn before it.
    let tucks_under = |a: u32, q: u32| -> bool {
        let (ia, iq) = (item_of.get(a as usize).copied(), item_of.get(q as usize).copied());
        let (Some(ia), Some(iq)) = (ia, iq) else { return false };
        if ia == usize::MAX || iq == usize::MAX || !grown_object[a as usize] {
            return false;
        }
        pos[iq] > pos[ia]
            || classes[q as usize]
                .as_ref()
                .is_some_and(|c| c.class == Class::Satin || (flat_lines && c.class == Class::Run))
    };

    let vec = Vectorize {
        tol_px: (s.tolerance_mm() / px_mm).max(0.8),
        corner_deg: s.corner_deg(),
        smooth_iterations: s.smooth_iterations(),
        frame: (seg.w as f64, seg.h as f64),
    };
    let overlap_px = (s.overlap_mm() / px_mm) as f32;
    // Wide borders: the fill tucks about 0.9 mm under them once stitched, not up to their
    // medial axis.
    let under_border_px = (FILL_UNDER_BORDER_SHAPE_MM / px_mm) as f32;
    // How far (px) a fill may reach past the medial axis of line art `qc` sewn on top of it.
    let underlap_px = |qc: &RegionClass| -> f32 {
        let w = if qc.class == Class::Run { qc.line_width_mm } else { qc.width_mm };
        (s.line_underlap_mm(w) / px_mm) as f32
    };
    let is_line = |qc: &RegionClass| matches!(qc.class, Class::Satin | Class::Run);
    // Typical half width of line art (px): fills never grow deeper than this under it (a
    // blob in a network is not a stroke).
    let half_px = |qc: &RegionClass| -> f32 {
        let w = if qc.class == Class::Run { qc.line_width_mm } else { qc.width_mm };
        (0.5 * w / px_mm) as f32
    };
    let fill_angle = |r: u32, c: &RegionClass| match &region_angles {
        Some(a) => a[r as usize],
        None if c.axis_ratio >= 3.0 => c.fill_angle_deg,
        None => design_angle,
    };
    let mut objects = Vec::new();
    for &it in &order {
        match kinds[it] {
            ItemKind::Region(r) => {
                let Some(c) = classes[r as usize].as_ref() else { continue };
                let color = seg.regions[r as usize].color;
                let name = color::color_name(centers[color as usize]);
                let fill_object = |path: Path| {
                    let fill = FillParams { angle_deg: fill_angle(r, c), ..FillParams::default() };
                    Object::new(Shape::Path { path }, StitchKind::Fill(fill), color as usize)
                        .with_name(format!("{name} fill"))
                };
                if c.class == Class::Satin
                    && let Some(la) = line_art[r as usize].take()
                {
                    // Line art: fills for what the columns leave uncovered, then the columns.
                    objects.extend(line_art_region_objects(
                        la,
                        &vec,
                        to_mm,
                        px_mm,
                        color,
                        &name,
                        fill_angle(r, c),
                    ));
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
                        // the line covers the seam and no fill shows outside it — at most
                        // FILL_UNDER_BORDER_SHAPE_MM under a border between this fill and
                        // something else. A line inside this fill (a smile across a face: the
                        // fill on both sides) keeps the fill continuous underneath.
                        let border_cap = |q: u32| -> f32 {
                            let total: u32 = seg.adj[q as usize].values().sum();
                            let shared = seg.adj[q as usize].get(&r).copied().unwrap_or(0);
                            if shared as f64 >= INSIDE_LINE_SHARE * total as f64 {
                                f32::INFINITY
                            } else {
                                under_border_px
                            }
                        };
                        let radius = |q: u32| -> Option<f32> {
                            // A fill sewn after a touching satin piece still overlaps its edge.
                            if later(q).is_none()
                                && classes.get(q as usize).and_then(|c| c.as_ref()).is_some_and(|c| {
                                    c.class == Class::Satin || (flat_lines && c.class == Class::Run)
                                })
                                && item_of[q as usize] != usize::MAX
                            {
                                return Some(overlap_px);
                            }
                            let qc = later(q)?;
                            Some(if is_line(qc) {
                                (qc.max_dt_px.min(half_px(qc)) + 1.0 + underlap_px(qc)).min(border_cap(q))
                            } else {
                                overlap_px
                            })
                        };
                        let limit = |q: u32, gi: usize| -> f32 {
                            // Where three or more colors meet, only the nearest of the fills
                            // that tuck under an object does so there: one tuck per spot (two
                            // fills on both sides of a line meet at its centre line).
                            let nearest = near[gi];
                            if nearest != r && tucks_under(nearest, q) {
                                return -1.0;
                            }
                            match later(q) {
                                Some(qc) if is_line(qc) => {
                                    (cls.dt[gi].min(half_px(qc)) + 1.0 + underlap_px(qc)).min(border_cap(q))
                                }
                                _ => f32::INFINITY,
                            }
                        };
                        let mut grown = distance::grow_region(seg, r, &radius, Some(&limit));
                        let max_hole = (UNDER_HOLE_MM2 / (px_mm * px_mm)) as usize;
                        // Only under later fills: lines and satins get the usual underlap.
                        fill_later_holes(
                            &mut grown,
                            seg,
                            &|q| later(q).is_some_and(|qc| qc.class == Class::Fill),
                            max_hole,
                        );
                        // A small detail sewn earlier (the color order could not put it on top)
                        // keeps a margin, so this fill's row ends do not cover it.
                        let area_r = seg.regions[r as usize].area as f64;
                        let earlier_detail = |q: u32| -> bool {
                            let qa = seg.regions[q as usize].area as f64;
                            classes.get(q as usize).is_some_and(|c| c.is_some())
                                && item_of[q as usize] != usize::MAX
                                && pos[item_of[q as usize]] < my
                                && qa * DETAIL_AREA_RATIO <= area_r
                                && qa * px_mm * px_mm <= DETAIL_MAX_MM2
                        };
                        carve_near(
                            &mut grown,
                            seg,
                            &earlier_detail,
                            (DETAIL_MARGIN_MM / px_mm).round() as usize,
                        );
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
                        // A satin line around a tight curve (an eye white around the iris)
                        // fans: such a region is a small fill instead.
                        let fans = |lines: &[(Vec<(f64, f64)>, bool)]| {
                            let half = 0.5 * lw / px_mm;
                            let (mut fan, mut total) = (0.0, 0.0);
                            for (pts, closed) in lines {
                                let l: f64 =
                                    pts.windows(2).map(|w| (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1)).sum();
                                fan += l * columns::line_fan_fraction(pts, *closed, half);
                                total += l;
                            }
                            fan > MAX_FAN_FRACTION * total
                        };
                        let lines = lines.filter(|l| !(satin_line && fans(l)));
                        let Some(lines) = lines else {
                            // Too branched to be a line (texture, hatching) or fanning: a small
                            // fill instead.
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
                                (
                                    StitchKind::Run(RunParams {
                                        length: curve_run_length(&pts, closed, px_mm, 2.0),
                                        repeats,
                                        ..Default::default()
                                    }),
                                    "line",
                                )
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

/// Objects of a region sewn as satin columns: all uncovered pieces (junction blobs, gaps) as one
/// fill under the columns, then the columns chained to minimise jumps. When wide tight turns were
/// cut out of the columns, each stroke is sewn as one chain — piece, the fill patch covering the
/// turn (entered where the piece ends, left where the next piece starts), piece — so the
/// outline is sewn without jumps or trims.
#[allow(clippy::too_many_arguments)]
fn line_art_region_objects(
    la: columns::LineArt,
    vec: &Vectorize,
    to_mm: &dyn Fn(&(f64, f64)) -> Point,
    px_mm: f64,
    color: u16,
    name: &str,
    fill_angle: f64,
) -> Vec<Object> {
    let fill = |masks: &[LocalMask]| -> Option<Object> {
        let rings: Vec<Vec<(f64, f64)>> = masks.iter().flat_map(trace::trace_rings).collect();
        let path = rings_to_path(&rings, vec, to_mm)?;
        let params = FillParams { angle_deg: fill_angle, ..FillParams::default() };
        Some(
            Object::new(Shape::Path { path }, StitchKind::Fill(params), color as usize)
                .with_name(format!("{name} fill")),
        )
    };
    let mut objects = Vec::new();
    let Some(sewn) = la.cut else {
        objects.extend(fill(&la.leftovers));
        for col in chain_columns(la.columns) {
            objects.extend(column_object(&col, vec, to_mm, px_mm, color, name));
        }
        return objects;
    };
    objects.extend(fill(&sewn.leftovers));
    for chain in chain_sew_chains(sewn.chains) {
        for (i, item) in chain.iter().enumerate() {
            match item {
                columns::SewItem::Column(col) => {
                    objects.extend(column_object(col, vec, to_mm, px_mm, color, name))
                }
                columns::SewItem::Patch(masks) => {
                    let Some(mut o) = fill(masks) else { continue };
                    if let Some(columns::SewItem::Column(prev)) = i.checked_sub(1).map(|k| &chain[k]) {
                        o.entry = Some(to_mm(&prev.end()));
                    }
                    if let Some(columns::SewItem::Column(next)) = chain.get(i + 1) {
                        o.exit = Some(to_mm(&next.start()));
                    }
                    objects.push(o);
                }
            }
        }
    }
    objects
}

/// Order sewing chains like [`chain_columns`]: the longest first, then always the chain with
/// the nearest end, reversed when its far end is nearer.
fn chain_sew_chains(mut chains: Vec<Vec<columns::SewItem>>) -> Vec<Vec<columns::SewItem>> {
    use columns::SewItem;
    let point = |item: &SewItem, first: bool| -> (f64, f64) {
        match item {
            SewItem::Column(c) => {
                if first {
                    c.start()
                } else {
                    c.end()
                }
            }
            SewItem::Patch(masks) => {
                let (mut sx, mut sy, mut n) = (0.0, 0.0, 0.0);
                for m in masks {
                    for (i, _) in m.data.iter().enumerate().filter(|(_, d)| **d) {
                        sx += (m.x0 + i % m.w) as f64 + 0.5;
                        sy += (m.y0 + i / m.w) as f64 + 0.5;
                        n += 1.0;
                    }
                }
                if n > 0.0 { (sx / n, sy / n) } else { (0.0, 0.0) }
            }
        }
    };
    let ends = |c: &[SewItem]| (point(&c[0], true), point(&c[c.len() - 1], false));
    let length = |c: &[SewItem]| -> f64 {
        c.iter().map(|it| if let SewItem::Column(col) = it { col.length_px } else { 0.0 }).sum()
    };
    let reverse = |c: Vec<SewItem>| -> Vec<SewItem> {
        c.into_iter()
            .rev()
            .map(|it| match it {
                SewItem::Column(col) => SewItem::Column(col.reversed()),
                patch => patch,
            })
            .collect()
    };
    let d = |p: (f64, f64), q: (f64, f64)| (p.0 - q.0).hypot(p.1 - q.1);
    let mut out = Vec::with_capacity(chains.len());
    if chains.is_empty() {
        return out;
    }
    let first = (0..chains.len())
        .max_by(|&i, &j| length(&chains[i]).total_cmp(&length(&chains[j])).then(j.cmp(&i)))
        .unwrap_or(0);
    let mut cur = chains.remove(first);
    let mut at = ends(&cur).1;
    out.push(cur);
    while !chains.is_empty() {
        let mut best = (f64::INFINITY, 0, false);
        for (i, c) in chains.iter().enumerate() {
            let (s, e) = ends(c);
            if d(at, s) < best.0 {
                best = (d(at, s), i, false);
            }
            if d(at, e) < best.0 {
                best = (d(at, e), i, true);
            }
        }
        cur = chains.remove(best.1);
        if best.2 {
            cur = reverse(cur);
        }
        at = ends(&cur).1;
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

/// Replace color indices by thread indices (threads ordered by first use). With a chart the
/// threads are the chart's threads nearest to the colors (colors on one thread share it).
fn assign_threads(
    mut objects: Vec<Object>,
    centers: &[color::Lab],
    chart: Option<&ChartMatcher>,
) -> (Vec<Object>, Vec<Thread>) {
    let mut map = vec![usize::MAX; centers.len()];
    let mut threads: Vec<Thread> = Vec::new();
    if let Some(m) = chart {
        let mut chart_of_thread: Vec<usize> = Vec::new();
        for o in &mut objects {
            let c = o.thread;
            if map[c] == usize::MAX {
                let t = m.nearest(centers[c]);
                map[c] = chart_of_thread.iter().position(|&x| x == t).unwrap_or_else(|| {
                    chart_of_thread.push(t);
                    threads.push(m.threads[t].clone());
                    threads.len() - 1
                });
            }
            o.thread = map[c];
        }
        return (objects, threads);
    }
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

/// Person-segmentation classes of a photo (0 background, 1 hair, 2 body skin, 3 face skin,
/// 4 clothes, 5 others) on the model's 256 × 256 grid (the whole photo, stretched), row-major.
/// For tests and benchmarks of the Portrait style (feature `portrait-model`).
#[cfg(feature = "portrait-model")]
#[doc(hidden)]
pub fn portrait_classes(image_bytes: &[u8]) -> Result<Vec<u8>> {
    portrait::classes_of(&raster::decode(image_bytes)?)
}

/// Decode PNG / JPEG / WebP / BMP / GIF bytes to straight RGBA8 with the same limits and EXIF
/// handling as auto-digitizing: `(width, height, rgba)`. Used for appliqué fabric photos
/// (AP-07) drawn under the stitches.
pub fn decode_rgba(image_bytes: &[u8]) -> Result<(u32, u32, Vec<u8>)> {
    let img = raster::decode(image_bytes)?;
    Ok((img.width as u32, img.height as u32, img.rgba))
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
    let (work, _) = prepare::build_working(
        &img,
        bbox,
        factor,
        info.bg,
        &WorkParams { long_mm: 360.0, px_mm: 1.0, max_side: 360.0 },
        None,
    )?;
    drop(img);
    let fg_count = work.fg.iter().filter(|&&f| f).count();
    let min_cluster_px = ((fg_count as f64) * 0.005).ceil().max(4.0) as usize;
    let q = quantize::quantize(
        &work,
        &QuantParams {
            k: AUTO_MAX_COLORS,
            cap: AUTO_MAX_COLORS,
            auto: true,
            merge_de00: MERGE_DE00,
            min_cluster_px,
        },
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

/// Labels with thin regions (stroke width below a satin line) merged into the neighbour
/// sharing the longest border, unless they contrast with it (ΔE00 ≥ [`THIN_DETAIL_DE00`]: an iris
/// band, a highlight). `illustration`: the background drops them (its line art is a layer of
/// its own); otherwise a thin region on the background or at least [`REAL_LINE_RATIO`] times as
/// long as wide is a line of the picture and stays. `None` when nothing changed.
fn merge_thin_regions(
    seg: &segment::Segmentation,
    px_mm: f64,
    color_of: &dyn Fn(u16) -> Option<color::Lab>,
    illustration: bool,
) -> Option<Vec<u16>> {
    let cls = classify::classify(seg, px_mm, &ClassParams::default());
    let mut target: Vec<Option<u16>> = vec![None; seg.regions.len()];
    let mut changed = false;
    for (r, c) in cls.classes.iter().enumerate() {
        let Some(c) = c else { continue };
        if c.class != Class::Run || c.line_width_mm >= SATIN_LINE_MIN_MM {
            continue;
        }
        let best = seg.adj[r].iter().max_by(|a, b| a.1.cmp(b.1).then(b.0.cmp(a.0)));
        if let Some((&nb, _)) = best {
            let length_mm = seg.regions[r].area as f64 * px_mm * px_mm / c.line_width_mm;
            if !illustration
                && (seg.regions[nb as usize].is_bg() || length_mm >= REAL_LINE_RATIO * c.line_width_mm)
            {
                continue;
            }
            let (c, cn) = (color_of(seg.regions[r].color), color_of(seg.regions[nb as usize].color));
            if let (Some(c), Some(cn)) = (c, cn)
                && color::ciede2000(c, cn) >= THIN_DETAIL_DE00
            {
                continue;
            }
            target[r] = Some(seg.regions[nb as usize].color);
            changed = true;
        }
    }
    changed.then(|| {
        seg.id.iter().map(|&id| target[id as usize].unwrap_or(seg.regions[id as usize].color)).collect()
    })
}

/// Binary erosion by `r` pixels (square); outside the image counts as set.
fn erode(mask: &[bool], w: usize, h: usize, r: usize) -> Vec<bool> {
    (0..w * h)
        .map(|i| {
            if !mask[i] {
                return false;
            }
            let (x, y) = (i % w, i / w);
            (y.saturating_sub(r)..=(y + r).min(h - 1))
                .all(|yy| (x.saturating_sub(r)..=(x + r).min(w - 1)).all(|xx| mask[yy * w + xx]))
        })
        .collect()
}

/// Shortest line-art / contour piece kept (mm): shorter fragments only add trims.
fn line_min_len_mm(s: &Settings) -> f64 {
    lerp(2.5, LINE_MIN_LEN_MM, s.detail)
}
/// Fill the holes of `m` (a grown region mask) that hold at most `max_px` pixels, all of
/// foreground regions for which `later` is true.
fn fill_later_holes(
    m: &mut LocalMask,
    seg: &segment::Segmentation,
    later: &dyn Fn(u32) -> bool,
    max_px: usize,
) {
    let (w, h) = (m.w, m.h);
    // Outside: unset pixels reachable from the mask border.
    let mut outside = vec![false; w * h];
    let mut stack: Vec<usize> = (0..w * h)
        .filter(|&i| {
            let (x, y) = (i % w, i / w);
            (x == 0 || y == 0 || x + 1 == w || y + 1 == h) && !m.data[i]
        })
        .collect();
    for &i in &stack {
        outside[i] = true;
    }
    let nb = |i: usize| -> [Option<usize>; 4] {
        let (x, y) = (i % w, i / w);
        [
            (x > 0).then(|| i - 1),
            (x + 1 < w).then(|| i + 1),
            (y > 0).then(|| i - w),
            (y + 1 < h).then(|| i + w),
        ]
    };
    while let Some(i) = stack.pop() {
        for j in nb(i).into_iter().flatten() {
            if !m.data[j] && !outside[j] {
                outside[j] = true;
                stack.push(j);
            }
        }
    }
    let mut seen = outside;
    for start in 0..w * h {
        if m.data[start] || seen[start] {
            continue;
        }
        let mut comp = vec![start];
        seen[start] = true;
        let mut k = 0;
        while k < comp.len() {
            for j in nb(comp[k]).into_iter().flatten() {
                if !m.data[j] && !seen[j] {
                    seen[j] = true;
                    comp.push(j);
                }
            }
            k += 1;
        }
        let ok = comp.len() <= max_px
            && comp.iter().all(|&i| {
                let (gx, gy) = (m.x0 + i % w, m.y0 + i / w);
                let id = seg.id[gy * seg.w + gx];
                !seg.regions[id as usize].is_bg() && later(id)
            });
        if ok {
            for i in comp {
                m.data[i] = true;
            }
        }
    }
}

/// Clear the pixels of `m` within `k` pixels (8-connected steps inside the mask) of a region
/// for which `near` is true.
fn carve_near(m: &mut LocalMask, seg: &segment::Segmentation, near: &dyn Fn(u32) -> bool, k: usize) {
    if k == 0 {
        return;
    }
    let (w, h) = (m.w, m.h);
    let global = |i: usize| -> (usize, usize) { (m.x0 + i % w, m.y0 + i / w) };
    let mut dist = vec![usize::MAX; w * h];
    let mut queue = std::collections::VecDeque::new();
    for i in (0..w * h).filter(|&i| m.data[i]) {
        let (gx, gy) = global(i);
        let touches = [(gx.wrapping_sub(1), gy), (gx + 1, gy), (gx, gy.wrapping_sub(1)), (gx, gy + 1)]
            .into_iter()
            .any(|(x, y)| x < seg.w && y < seg.h && near(seg.id[y * seg.w + x]));
        if touches {
            dist[i] = 1;
            queue.push_back(i);
        }
    }
    while let Some(i) = queue.pop_front() {
        if dist[i] >= k {
            continue;
        }
        let (x, y) = (i % w, i / w);
        for yy in y.saturating_sub(1)..=(y + 1).min(h - 1) {
            for xx in x.saturating_sub(1)..=(x + 1).min(w - 1) {
                let j = yy * w + xx;
                if m.data[j] && dist[j] == usize::MAX {
                    dist[j] = dist[i] + 1;
                    queue.push_back(j);
                }
            }
        }
    }
    for (v, d) in m.data.iter_mut().zip(&dist) {
        if *d != usize::MAX {
            *v = false;
        }
    }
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
        assert_eq!(Settings::new(&o).unwrap().portrait_detail, 3);
        for d in 1..=5 {
            o.portrait_detail = Some(d);
            assert_eq!(Settings::new(&o).unwrap().portrait_detail, d);
        }
        for d in [0, 6, 255] {
            o.portrait_detail = Some(d);
            assert!(matches!(Settings::new(&o), Err(Error::Invalid(_))), "{d}");
        }
    }
}
