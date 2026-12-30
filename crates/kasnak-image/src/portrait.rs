//! Faceless portrait (`DigitizeStyle::Portrait`): from an ordinary photo of one or more people,
//! a low-detail design like the custom "faceless portrait" shirts — no background, hair as one
//! flat dark area, face and body skin as one flat skin colour without eyes, nose or mouth, each
//! garment its own flat colour, and a few thin running-stitch detail lines in a contrasting shade
//! (strong folds and seams, finger separation, an arm over the body, a few hair strands, the line
//! between two touching parts that ended on the same thread).
//!
//! 1. **Segment**: the person-segmentation model (`portrait_model`, feature `portrait-model`)
//!    classifies the photo, stretched to 256 × 256 as MediaPipe does, into background, hair, body
//!    skin, face skin, clothes and others. Face skin covers the eyes and the mouth, so faces come
//!    out featureless by construction. When the people fill less than about half of the photo,
//!    the model runs a second time on the crop around them (more model pixels per person).
//! 2. **Crop** to the people (components of the person mask at least 3 % of the largest, 25 %
//!    when cut off by the left, top or right edge of the photo: every person of a group, not
//!    stray blobs or a stranger at the edge; the same rule cleans the working image) and build
//!    the working image there, at the usual working resolution for the final size (bilateral
//!    denoise).
//! 3. **Upsample** the class probabilities to the working resolution by joint bilateral
//!    upsampling guided by the photo's colours, so hair and shoulders follow the photo's edges,
//!    not 256-px blocks; a small mode filter smooths the labels.
//! 4. **Glasses** ([`find_glasses`], module `glasses`): found again in the photo around each
//!    face at up to full resolution (the model sees frames only in fragments): two lens rims in
//!    their own shape, the bridge and the temple arms, and the colour of dark lenses, or nothing
//!    when no credible pair of rims is there.
//!    "Others" fragments on the head go ([`head_fragments`]): in the eye band they become face
//!    skin; of the hair's, the skin's or the wall's colour they join that part.
//! 5. **Regions**: prints the model calls "others" or skin become clothes
//!    ([`prints_to_clothes`]). Dark photos get their lightness stretched over the people first ([`level`]).
//!    Hair → one colour (its darker tones), beards included ([`beards`]: the model calls them
//!    face skin; a goatee and its moustache from detail level 3 as an accent on top of the
//!    skin, not a region), face and body skin → one colour (holes
//!    in the face filled: eyes, brows, glasses;
//!    a natural skin hue and chroma kept under colour casts), clothes → garments ([`garments`]: fine k-means colours in CIELAB as `quantize`,
//!    then touching areas merged while their mean colours are shades of each other — lightness
//!    counts half, shading is not a new garment — and small areas merged into their most
//!    similar neighbour), others → their own colours (tiny ones merge into the neighbour).
//!    Islands under the minimum area go, thin slivers merge. Touching colours closer than
//!    [`NEIGHBOUR_MIN_DE00`] are pushed apart in lightness, colours on one chart thread (or
//!    closer than ΔE00 8) merge, and at most [`AUTO_REGION_COLORS`] region colours stay. The
//!    skin keeps [`SKIN_MIN_DE00`] from what touches it and shares no thread with clothes.
//! 6. **Detail lines** (from detail level 3): Canny-style edges of the blurred lightness inside
//!    each region (never in or near the face, not near the region's own border), long and not
//!    wiggly (prints, lace),
//!    the strongest first within a length budget per region (∝ √area; shorter lines allowed in
//!    skin: fingers); plus every boundary between two touching parts that ended on the same
//!    thread. Each is a single running stitch in a contrasting shade of its region
//!    (lighter on dark colours, darker on light ones); a shade close to a colour of the design
//!    uses that thread, and over [`AUTO_THREADS`] threads the lines take their region's thread.
//! 7. **Stitching** (`build_objects`): tatami fills with underlay, one fill angle per colour (all
//!    pieces of the hair or the skin alike; touching colours differ), satin columns only for narrow garment strips (straps,
//!    belts),
//!    sewn clothes → skin → hair → accessories, then the facial-hair accent, the glasses (a
//!    triple run, a satin of the real width for frames that are thick at the design's size, dark
//!    lenses as small areas) and the detail lines, with the
//!    usual overlaps. The engine then applies the 6-layer cap.
//!
//! The detail level (`AutoDigitizeOptions::portrait_detail`, [`LEVELS`]) decides what is drawn:
//! 1 silhouettes only, 2 + glasses and full beards, 3 + small facial hair and the detail lines,
//! 4–5 more lines and smaller regions. The face never gets eyes, a nose or a mouth.

use crate::chart::ChartMatcher;
use crate::classify::{self, ClassParams, RegionClass};
use crate::color::{self, Lab, ciede2000};
use crate::lines::{self, LinePiece};
use crate::prepare::Working;
use crate::quantize::{self, BG, QuantParams};
use crate::segment::{self, Segmentation};
use crate::{
    Settings, Vectorize, assign_threads, build_objects, chain_line_objects, color_index_in, contour_objects,
    curve_run_length, guide_objects, lerp, merge_thin_regions, no_content, object_points, piece_object,
};
use kasnak_core::{
    Connector, Object, Path, Point, Result, RunParams, SatinParams, Shape, StitchKind, Thread,
};
use std::collections::{BTreeMap, BTreeSet};

// Model classes.
pub(crate) const C_BG: u8 = 0;
pub(crate) const C_HAIR: u8 = 1;
pub(crate) const C_BODY: u8 = 2;
pub(crate) const C_FACE: u8 = 3;
pub(crate) const C_CLOTHES: u8 = 4;
pub(crate) const C_OTHER: u8 = 5;

/// Touching region colours are pushed apart to at least this ΔE00 (skin, hair and dark clothes
/// stay distinct once stitched).
pub(crate) const NEIGHBOUR_MIN_DE00: f64 = 12.0;
/// ... and from the skin to at least this: a shirt of the skin's colour must not read as skin.
pub(crate) const SKIN_MIN_DE00: f64 = 15.0;
/// A piece of "others" with at least this share of its outline on clothes is a print or a badge:
/// part of the clothes. (A bouquet between two people is not: 0.5 joined it with the dress.)
const PRINT_BORDER: f64 = 0.8;
/// "Skin" is a print too when at least this share of its outline is on clothes and, of that, this
/// share shows no edge (ΔE00 across it below the third number): the model cut a print in two. A
/// real hand on a shirt has an edge all round.
const SKIN_PRINT: (f64, f64, f64) = (0.9, 0.5, 6.0);
/// Region colours kept with `max_colors` 0 (automatic).
pub(crate) const AUTO_REGION_COLORS: usize = 6;
/// Threads (regions and detail lines) with `max_colors` 0: more and the lines take their
/// region's thread.
pub(crate) const AUTO_THREADS: usize = 7;
/// Hair colour: this percentile of the hair's lightness (its darker tones: one dark thread).
const HAIR_L_PCT: f64 = 0.35;
/// Skin colour: this percentile of the skin's lightness (lit skin, not its shadows).
const SKIN_L_PCT: f64 = 0.7;
/// Two touching clothes areas whose mean colours are closer than this, with lightness counting
/// half, are shades of one garment and merge.
const SHADE_MERGE: f32 = 15.0;
/// Clothes areas smaller than this share of all clothes pixels merge into their most similar
/// clothes neighbour.
const GARMENT_MIN_SHARE: f64 = 0.015;
/// Shades of one garment farther apart than [`SHADE_MERGE`] (but closer than this) still merge
/// across a soft boundary: mean colour step under [`SOFT_EDGE`] ΔE76 per pixel (a lit and a
/// shaded half; a seam between two garments is a sharp step).
const SOFT_MERGE: f32 = 30.0;
const SOFT_EDGE: f64 = 3.5;
/// A garment area whose perimeter is at least this many times a disc's of the same area is
/// ragged (interleaved print colours, a frayed fringe) and joins its main neighbour.
const RAGGED: f64 = 3.5;
/// Two garment areas whose boundary is at least this many times as long as its box's diagonal
/// interleave (a print) and become one, unless it is more than [`ENCLOSED_SHARE`] of the smaller
/// area's outline (a detail inside a garment).
const INTERLEAVE: f64 = 3.0;
const ENCLOSED_SHARE: f64 = 0.7;
/// Ragged and interleaved areas only join a neighbour closer than this ([`shade_dist`]): shades
/// and print colours of one garment, not a white shirt inside a dark jacket.
const PIECE_MERGE: f32 = 25.0;
/// A garment made of ragged pieces takes the colour of the largest when it covers at least this
/// share, else the area-weighted mean.
const DOMINANT_SHARE: f32 = 0.6;
/// An accessory colour closer than this (ΔE00) to a region colour uses it.
const ACCESSORY_MERGE_DE00: f64 = 15.0;
/// The skin colour keeps its lightness but at least this chroma, its hue within
/// [`SKIN_HUE_DEG`] (a colour cast — blue light, a grey photo, a ginger beard in the skin —
/// would otherwise give a grey or mauve skin thread).
const SKIN_MIN_CHROMA: f32 = 16.0;
const SKIN_HUE_DEG: (f32, f32) = (35.0, 70.0);
/// Holes in the face up to this share of the face are filled (eyes, brows, glasses, mouth).
const FACE_HOLE_SHARE: f64 = 0.15;
/// Holes in body skin up to this size (mm²) are filled, unless clothes.
const BODY_HOLE_MM2: f64 = 4.0;
/// Beards (the model calls them face skin): in the face below this share of its height, pixels
/// at least [`BEARD_DL`] darker than the face's median lightness, in a blob of at least
/// [`BEARD_MIN_MM2`] and [`BEARD_MIN_SHARE`] of the face, become hair.
const BEARD_FROM: f64 = 0.45;
const BEARD_DL: f32 = 18.0;
const BEARD_MIN_MM2: f64 = 2.0;
const BEARD_MIN_SHARE: f64 = 0.2;
/// Lower-face pixels with less chroma than this share of the face's median chroma (greyish)
/// join a beard they touch (grey beards).
const BEARD_GREY_CHROMA: f32 = 0.5;
/// A grey or white patch in a full beard (a white chin; from level 3) gets a colour of its own:
/// at least this much lighter than the hair's colour, greyish like a grey beard, and at least
/// this large (mm², share of its beard). Smaller streaks stay part of the beard.
const GREY_PATCH_DL: f32 = 16.0;
const GREY_PATCH_MM2: f64 = 12.0;
const GREY_PATCH_SHARE: f64 = 0.08;
/// Its colour is its lighter tones (the gaps between the hairs are dark).
const GREY_PATCH_L_PCT: f64 = 0.7;
/// Gaps in a beard up to this size (mm) are closed; its outline is smoothed over the same radius.
const BEARD_CLOSE_MM: f64 = 0.6;
/// Dark photos: the people's lightness is stretched from its 2nd to its 98th percentile up to
/// this range, by at most [`LEVEL_MAX_GAIN`]; the darkest tone stays (black stays black).
const LEVEL_RANGE: f32 = 80.0;
const LEVEL_MAX_GAIN: f32 = 2.2;
/// A person-mask component smaller than this share of the largest is a stray blob; one that
/// touches the photo's left, top or right edge (a person cut off by the frame) must be at least
/// [`EDGE_PERSON_SHARE`] of it.
pub(crate) const STRAY_SHARE: f64 = 0.03;
pub(crate) const EDGE_PERSON_SHARE: f64 = 0.25;
/// Radius (mm) of the label mode filter.
const SMOOTH_MM: f64 = 0.25;
/// Detail-line edges: blur of the lightness (mm), weakest step that can make a line (ΔL*),
/// share of a region's edge pixels below the strong threshold, distance from the region's own
/// border (mm), and from the face (mm).
const EDGE_BLUR_MM: f64 = 0.35;
const EDGE_MIN_DL: f32 = 9.0;
const EDGE_PCT: f64 = 0.88;
const EDGE_INSET_MM: f64 = 0.6;
const EDGE_FACE_MM: f64 = 2.0;
/// Detail lines longer than this times their extent wiggle (lace, flowers, prints): dropped.
const MAX_TORTUOSITY: f64 = 2.2;
/// ... or turn more than this (degrees per mm, on the line simplified within 1.5 px): interior
/// lines are smooth and long.
const MAX_TURN_PER_MM: f64 = 12.0;
/// Regions where more than this share of the interior pixels are edge pixels (lace, prints) get
/// no interior detail lines (hair is exempt: its texture gives the strands).
const EDGE_DENSITY_MAX: f64 = 0.08;
/// Detail lines in skin may be this much shorter than elsewhere (finger separations).
const SKIN_LINE_SHARE: f64 = 0.6;
/// Running-stitch length of the detail lines (mm).
const DETAIL_RUN_MM: f64 = 2.0;
/// Shade steps (ΔL*): lighter on dark colours, darker on light ones.
const SHADE_UP: f32 = 30.0;
const SHADE_DOWN: f32 = 30.0;
/// A line shade closer than this (ΔE00) to a colour of the design uses that colour's thread.
const SHADE_REUSE_DE00: f64 = 15.0;
/// Small facial hair (a goatee, and a moustache with it) lies within this share of the face's
/// width above its chin (below the nose, under the eyes and the lower rims of glasses) with its
/// centre within [`SMALL_HAIR_CENTRE`] of the face's centre line; a goatee reaches within
/// [`CHIN_REACH`] of the chin, a moustache is at least [`MOUSTACHE_WIDTH`] wide and
/// [`MOUSTACHE_ASPECT`] times as wide as tall (all shares of the face width).
const MOUTH_ZONE: f64 = 0.6;
const SMALL_HAIR_CENTRE: f64 = 0.1;
const CHIN_REACH: f64 = 0.06;
/// A goatee runs from under the lower lip to the chin: at least this tall (share of the face
/// width; a shadow under the lip is flatter).
const GOATEE_HEIGHT: f64 = 0.2;
const MOUSTACHE_WIDTH: f64 = 0.25;
const MOUSTACHE_ASPECT: f64 = 1.5;
/// Small facial hair is no more colourful than this share of the skin's median chroma (measured:
/// hair 0.1–0.85 (a sparse moustache over skin the most), lips 1.15–1.45); lips are also at
/// least this much redder (hue, degrees) than the skin (measured: 29–33° against 45–54°).
const SMALL_HAIR_CHROMA: f32 = 0.9;
const LIP_HUE_DEG: f32 = 8.0;
/// Small facial hair is measured against the face's median lightness, or its median in each of
/// this many column bands where lighter.
const BEARD_BANDS: usize = 8;
/// A face whose eye band holds at least this share of the face's area in "others" pixels (the
/// model's fragments of a frame) needs less evidence for glasses.
const GLASSES_HINT_SHARE: f64 = 0.003;
/// Eye band of a face (shares of its height from the top): the lens centres lie in it, and
/// "others" pixels in it are glasses fragments (removed: the glasses are drawn from the photo).
const EYE_BAND: (f64, f64) = (0.15, 0.7);
/// Glasses: running-stitch length of wire frames (a triple run; short, so small rims stay
/// round). Thick frames of at least [`GLASSES_THICK_MM`] on the design are satin of their real
/// width, within these bounds and without pull compensation: a frame to scale is well under
/// 1 mm, so anything wider looks like a mask.
const GLASSES_RUN_MM: f64 = 0.9;
const GLASSES_THICK_MM: f64 = 0.45;
const GLASSES_SATIN_MM: (f64, f64) = (0.8, 2.5);
/// A satin frame leaves at least this share of the lens height open, so a lens never closes
/// into a bar; when even the narrowest satin cannot, the frame is a triple run. Lenses narrower
/// than [`GLASSES_MIN_LENS_MM`] are too small to sew; a bridge or an arm shorter than
/// [`GLASSES_PIECE_MIN_MM`] (or 1.5 satin widths) once trimmed would be a blob and is left out.
const GLASSES_OPENING: f64 = 0.7;
const GLASSES_MIN_LENS_MM: f64 = 3.0;
const GLASSES_PIECE_MIN_MM: f64 = 0.8;
/// Nodes per lens rim of the glasses' paths (their outline is a clean curve already).
const GLASSES_RIM_NODES: usize = 24;
/// Width (mm) a wire frame's triple run looks in the preview.
// Used only where the model runs; the unit tests build this module without it.
#[cfg_attr(not(feature = "portrait-model"), allow(dead_code))]
const GLASSES_WIRE_MM: f64 = 0.6;

/// Thresholds of a detail level (`AutoDigitizeOptions::portrait_detail`, 1–5); more detail
/// never means less content.
struct Level {
    /// Glasses found in the photo are sewn.
    glasses: bool,
    /// Beards: smallest share of the face (`None`: no facial hair).
    beard_share: Option<f64>,
    /// Small facial hair in the mouth area ([`MOUTH_ZONE`]): smallest share of the face.
    small_hair_share: Option<f64>,
    /// Detail lines: budget per region and shortest line relative to level 3 (0: no lines).
    line_budget: f64,
    line_len: f64,
    /// Regions with more edge pixels than this share get no interior lines.
    edge_density_max: f64,
    /// Smallest region (and accessory) relative to level 3.
    region_scale: f64,
}

const LEVELS: [Level; 5] = [
    // 1: silhouettes only: hair, skin, garments.
    Level {
        glasses: false,
        beard_share: None,
        small_hair_share: None,
        line_budget: 0.0,
        line_len: 1.0,
        edge_density_max: EDGE_DENSITY_MAX,
        region_scale: 2.0,
    },
    // 2: + glasses and full beards.
    Level {
        glasses: true,
        beard_share: Some(BEARD_MIN_SHARE),
        small_hair_share: None,
        line_budget: 0.0,
        line_len: 1.0,
        edge_density_max: EDGE_DENSITY_MAX,
        region_scale: 1.5,
    },
    // 3: + moustaches, goatees and the detail lines.
    Level {
        glasses: true,
        beard_share: Some(BEARD_MIN_SHARE),
        small_hair_share: Some(0.01),
        line_budget: 1.0,
        line_len: 1.0,
        edge_density_max: EDGE_DENSITY_MAX,
        region_scale: 1.0,
    },
    // 4–5: more and shorter lines (folds, collars, sleeve edges), in busier regions too, and
    // smaller accessories.
    Level {
        glasses: true,
        beard_share: Some(BEARD_MIN_SHARE),
        small_hair_share: Some(0.01),
        line_budget: 1.6,
        line_len: 0.75,
        edge_density_max: 0.11,
        region_scale: 0.7,
    },
    Level {
        glasses: true,
        beard_share: Some(BEARD_MIN_SHARE),
        small_hair_share: Some(0.01),
        line_budget: 2.4,
        line_len: 0.55,
        edge_density_max: 0.14,
        region_scale: 0.5,
    },
];

fn level_of(s: &Settings) -> &'static Level {
    &LEVELS[(s.portrait_detail.clamp(1, 5) - 1) as usize]
}

mod glasses;
pub(crate) use glasses::Crop;

/// Glasses of one face (working pixels): rims (closed), bridge and temple arms (open), with the
/// frame width; wire frames are sewn as a triple run, thick ones as a narrow satin.
pub(crate) struct Glasses {
    pub pieces: Vec<LinePiece>,
    pub thick: bool,
    pub color: Lab,
    /// Lens width and height.
    pub lens_px: (f64, f64),
    /// Colour of dark lenses (sunglasses): sewn as small areas inside the rims.
    pub tint: Option<Lab>,
}

impl Glasses {
    /// On a design of `px_mm` mm per working pixel: lenses wide enough to sew as glasses.
    fn sewn(&self, px_mm: f64) -> bool {
        self.lens_px.0 * px_mm >= GLASSES_MIN_LENS_MM
    }
    /// Satin width (mm) of thick frames; `None`: a triple run (wire frames, or lenses too small
    /// for the narrowest satin to leave them open).
    fn satin_mm(&self, px_mm: f64) -> Option<f64> {
        let w = self.pieces.first().map_or(0.0, |p| p.width_px) * px_mm;
        let open = (1.0 - GLASSES_OPENING) * self.lens_px.1 * px_mm;
        let satin = w.clamp(GLASSES_SATIN_MM.0, GLASSES_SATIN_MM.1).min(open);
        (self.thick && w >= GLASSES_THICK_MM && satin >= GLASSES_SATIN_MM.0).then_some(satin)
    }
}

/// What a colour is; also the sewing order of the regions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Part {
    Clothes,
    Skin,
    Hair,
    Other,
}

/// Colour analysis of a portrait, shared by auto-digitize and the live preview.
pub(crate) struct Analysis {
    pub seg: Segmentation,
    /// Region colours (`Region::color` indexes them); chart thread colours when matched.
    pub centers: Vec<Lab>,
    /// Part of every colour.
    pub parts: Vec<Part>,
    /// Detail lines (working pixels) and the colour of the region each lies in.
    pub lines: Vec<(usize, LinePiece)>,
    pub glasses: Vec<Glasses>,
    /// Small facial hair (working pixels) and its colour: sewn on top of the skin.
    pub facial_hair: Option<(Vec<usize>, Lab)>,
}

fn pct(v: &mut [f32], p: f64) -> f32 {
    if v.is_empty() {
        return 0.0;
    }
    v.sort_by(f32::total_cmp);
    v[((v.len() - 1) as f64 * p).round() as usize]
}

/// Lightness at percentile `l_pct` and median a*, b* of the selected pixels.
fn robust_color(lab: &[Lab], idx: impl Iterator<Item = usize>, l_pct: f64) -> Option<Lab> {
    let (mut l, mut a, mut b) = (Vec::new(), Vec::new(), Vec::new());
    for i in idx {
        l.push(lab[i].l);
        a.push(lab[i].a);
        b.push(lab[i].b);
    }
    (!l.is_empty()).then(|| Lab::new(pct(&mut l, l_pct), pct(&mut a, 0.5), pct(&mut b, 0.5)))
}

/// Most frequent class in a `(2r+1)²` window (ties keep the pixel's own class).
fn mode_filter(cls: &[u8], w: usize, h: usize, r: usize) -> Vec<u8> {
    mode_filter_n(cls, w, h, r, 6)
}

/// [`mode_filter`] for labels `0..k` (k ≤ 16).
fn mode_filter_n(cls: &[u8], w: usize, h: usize, r: usize, k: usize) -> Vec<u8> {
    let k = k.clamp(1, 16);
    let mut out = cls.to_vec();
    for y in 0..h {
        for x in 0..w {
            let mut count = [0u16; 16];
            for yy in y.saturating_sub(r)..=(y + r).min(h - 1) {
                for xx in x.saturating_sub(r)..=(x + r).min(w - 1) {
                    count[cls[yy * w + xx] as usize % k] += 1;
                }
            }
            let own = cls[y * w + x];
            let best = (0..k as u8).max_by_key(|&c| (count[c as usize], c == own)).unwrap_or(own);
            out[y * w + x] = best;
        }
    }
    out
}

/// Fill holes in the skin: a component of other classes inside the face (only face skin
/// around it, at most [`FACE_HOLE_SHARE`] of the face) becomes face skin — eyes, brows,
/// glasses, mouth; a small non-clothes hole in body skin becomes body skin. A beard reaches
/// the neck or the hair and stays.
fn fill_skin_holes(cls: &mut [u8], w: usize, h: usize, body_hole_px: usize) {
    let n = w * h;
    let skin = |c: u8| c == C_BODY || c == C_FACE;
    let face_px = cls.iter().filter(|&&c| c == C_FACE).count();
    let mut seen = vec![false; n];
    let mut comp = Vec::new();
    for start in 0..n {
        if seen[start] || skin(cls[start]) {
            continue;
        }
        comp.clear();
        comp.push(start);
        seen[start] = true;
        let (mut border, mut face_nb, mut body_nb, mut clothes) = (false, false, false, false);
        let mut k = 0;
        while k < comp.len() {
            let i = comp[k];
            k += 1;
            let (x, y) = (i % w, i / w);
            clothes |= cls[i] == C_CLOTHES;
            border |= x == 0 || y == 0 || x + 1 == w || y + 1 == h;
            for j in [
                (x > 0).then(|| i - 1),
                (x + 1 < w).then(|| i + 1),
                (y > 0).then(|| i - w),
                (y + 1 < h).then(|| i + w),
            ]
            .into_iter()
            .flatten()
            {
                match cls[j] {
                    C_FACE => face_nb = true,
                    C_BODY => body_nb = true,
                    _ if !seen[j] => {
                        seen[j] = true;
                        comp.push(j);
                    }
                    _ => {}
                }
            }
        }
        if border {
            continue;
        }
        let fill = if face_nb && !body_nb && comp.len() as f64 <= FACE_HOLE_SHARE * face_px as f64 {
            Some(C_FACE)
        } else {
            (!clothes && comp.len() <= body_hole_px).then_some(if face_nb { C_FACE } else { C_BODY })
        };
        if let Some(c) = fill {
            for &i in &comp {
                cls[i] = c;
            }
        }
    }
}

/// "Others" on the head that are no accessory: a piece touching a face or the hair that lies
/// mostly in `eyes` (glasses fragments: glasses are drawn from the photo) becomes face skin; one
/// of the hair's colour (closer than [`ACCESSORY_MERGE_DE00`]: a dark cap, a temple of the
/// glasses) becomes hair, of the skin's colour skin, of the wall's colour (stubble at the head's
/// edge) the head part around it. A hat or a hair clip of its own colour stays.
fn head_fragments(cls: &mut [u8], lab: &[Lab], w: usize, h: usize, eyes: &[bool]) {
    let n = w * h;
    let median = |pred: &dyn Fn(u8) -> bool| robust_color(lab, (0..n).filter(|&i| pred(cls[i])), 0.5);
    let hair = median(&|c| c == C_HAIR);
    let skin = median(&|c| c == C_FACE || c == C_BODY);
    let mut seen = vec![false; n];
    for start in 0..n {
        if seen[start] || cls[start] != C_OTHER {
            continue;
        }
        let mut comp = vec![start];
        seen[start] = true;
        let (mut votes, mut wall, mut on_head) = ([0usize; 6], Vec::new(), false);
        let mut k = 0;
        while k < comp.len() {
            let (x, y) = (comp[k] % w, comp[k] / w);
            k += 1;
            for (xx, yy) in [(x.wrapping_sub(1), y), (x + 1, y), (x, y.wrapping_sub(1)), (x, y + 1)] {
                if xx >= w || yy >= h {
                    continue;
                }
                let j = yy * w + xx;
                match cls[j] {
                    C_OTHER if !seen[j] => {
                        seen[j] = true;
                        comp.push(j);
                    }
                    C_OTHER => {}
                    C_BG => wall.push(j),
                    c => {
                        votes[c as usize] += 1;
                        on_head |= c == C_FACE || c == C_HAIR;
                    }
                }
            }
        }
        if !on_head {
            continue;
        }
        let Some(c) = robust_color(lab, comp.iter().copied(), 0.5) else { continue };
        let wall = robust_color(lab, wall.into_iter(), 0.5);
        let like = |o: Option<Lab>| o.is_some_and(|o| ciede2000(o, c) < ACCESSORY_MERGE_DE00);
        let skin_class = if votes[C_BODY as usize] > votes[C_FACE as usize] { C_BODY } else { C_FACE };
        let to = if 2 * comp.iter().filter(|&&i| eyes[i]).count() >= comp.len() {
            C_FACE
        } else if like(hair) {
            C_HAIR
        } else if like(skin) {
            skin_class
        } else if like(wall) {
            if votes[C_HAIR as usize] > votes[C_FACE as usize] + votes[C_BODY as usize] {
                C_HAIR
            } else {
                skin_class
            }
        } else {
            continue;
        };
        for &i in &comp {
            cls[i] = to;
        }
    }
}

/// Beards: the model labels a beard as face skin, but in this style it is dark like hair. In the
/// lower part of every face (below [`BEARD_FROM`] of its height) pixels at least [`BEARD_DL`]
/// darker than the face's median lightness seed the beard; it grows through the lower face's
/// greyish pixels (chroma under [`BEARD_GREY_CHROMA`] of the face's: grey beards); gaps up to
/// [`BEARD_CLOSE_MM`] are closed, every hole it encloses (the mouth, grey streaks) is filled and
/// the outline is smoothed, so it reads as one shape. A beard of at least `min_px` and the
/// level's share of the face becomes hair.
///
/// A second pass (levels with small facial hair) finds a goatee and its moustache and returns
/// them (working pixels) as an accent sewn on top of the skin, so they change neither the hair's
/// colour nor the skin's area. Seeds are darker than the lighter of the face's median and its
/// column band's (a face lit from one side) and, like the growth, no more colourful than
/// [`SMALL_HAIR_CHROMA`] of the skin; after the closing the lips (redder than the skin, by
/// [`LIP_HUE_DEG`]) are taken out and thin bridges at the mouth's corners cut, so the moustache
/// and the goatee stay apart around the mouth. A goatee (the level's small share, reaching the
/// chin) is kept, and with it a moustache (a wide bar, made symmetric about the face's centre
/// line); both centred, near the chin ([`MOUTH_ZONE`]). The upper face and `keep_out` (the
/// glasses' frames) are never touched, so shadows there never turn into hair.
#[allow(clippy::too_many_arguments)]
fn beards(
    cls: &mut [u8],
    lab: &[Lab],
    w: usize,
    h: usize,
    min_px: usize,
    px_mm: f64,
    lv: &Level,
    keep_out: &[bool],
) -> Vec<usize> {
    let mut accent = Vec::new();
    let Some(beard_share) = lv.beard_share else { return accent };
    let n = w * h;
    let r = ((BEARD_CLOSE_MM / px_mm).round() as usize).max(1);
    let mut seen = vec![false; n];
    for start in 0..n {
        if seen[start] || cls[start] != C_FACE {
            continue;
        }
        let mut face = vec![start];
        seen[start] = true;
        let mut k = 0;
        while k < face.len() {
            let (x, y) = (face[k] % w, face[k] / w);
            k += 1;
            for (xx, yy) in [(x.wrapping_sub(1), y), (x + 1, y), (x, y.wrapping_sub(1)), (x, y + 1)] {
                if xx < w && yy < h && !seen[yy * w + xx] && cls[yy * w + xx] == C_FACE {
                    seen[yy * w + xx] = true;
                    face.push(yy * w + xx);
                }
            }
        }
        // The face's box (plus room for the closing) as a local image.
        let (mut x0, mut y0, mut x1, mut y1) = (usize::MAX, usize::MAX, 0, 0);
        for &i in &face {
            (x0, y0, x1, y1) = (x0.min(i % w), y0.min(i / w), x1.max(i % w + 1), y1.max(i / w + 1));
        }
        let cut = y0 as f64 + BEARD_FROM * (y1 - y0) as f64;
        let (lx0, ly0) = (x0.saturating_sub(r), y0.saturating_sub(r));
        let (lw, lh) = ((x1 + r).min(w) - lx0, (y1 + r).min(h) - ly0);
        let local = |i: usize| (i / w - ly0) * lw + (i % w - lx0);
        let global = |j: usize| (j / lw + ly0) * w + j % lw + lx0;
        let mut in_face = vec![false; lw * lh];
        let mut lower = vec![false; lw * lh];
        for &i in &face {
            in_face[local(i)] = true;
            lower[local(i)] = (i / w) as f64 >= cut && !keep_out[i];
        }
        let mut l: Vec<f32> = face.iter().map(|&i| lab[i].l).collect();
        let mut c: Vec<f32> = face.iter().map(|&i| lab[i].chroma()).collect();
        let mut hue: Vec<f32> = face.iter().map(|&i| lab[i].b.atan2(lab[i].a).to_degrees()).collect();
        let (median_l, median_c, skin_hue) = (pct(&mut l, 0.5), pct(&mut c, 0.5), pct(&mut hue, 0.5));
        // Column-band reference of the second pass.
        let fw = x1 - x0;
        let mut bands: Vec<Vec<f32>> = vec![Vec::new(); BEARD_BANDS];
        for &i in &face {
            bands[((i % w - x0) * BEARD_BANDS / fw).min(BEARD_BANDS - 1)].push(lab[i].l);
        }
        let band_l: Vec<f32> = bands
            .iter_mut()
            .map(|v| if v.is_empty() { median_l } else { pct(v, 0.5).max(median_l) })
            .collect();
        let band_ref = |x: usize| {
            let t = (x.saturating_sub(x0) as f32 + 0.5) / fw as f32 * BEARD_BANDS as f32 - 0.5;
            let k = (t.floor().max(0.0) as usize).min(BEARD_BANDS - 1);
            band_l[k] + (band_l[(k + 1).min(BEARD_BANDS - 1)] - band_l[k]) * (t - k as f32).clamp(0.0, 1.0)
        };
        let lips: Vec<bool> = (0..lw * lh)
            .map(|j| {
                let p = lab[global(j)];
                lower[j]
                    && p.chroma() > SMALL_HAIR_CHROMA * median_c
                    && p.b.atan2(p.a).to_degrees() <= skin_hue - LIP_HUE_DEG
            })
            .collect();
        let (mouth_top, centre_x, f) =
            (y1 as f64 - MOUTH_ZONE * fw as f64, 0.5 * (x0 + x1) as f64, fw as f64);
        // Two passes: beards against the face's median; then (from level 3) the accent.
        let mut bearded = false;
        for small_pass in [false, true] {
            let Some(small_share) = (if small_pass { lv.small_hair_share } else { Some(0.0) }) else { break };
            // A full beard already holds the goatee and the moustache.
            if small_pass && bearded {
                break;
            }
            let hairlike = |j: usize| !small_pass || lab[global(j)].chroma() <= SMALL_HAIR_CHROMA * median_c;
            let reference = |j: usize| if small_pass { band_ref(global(j) % w) } else { median_l };
            let dark: Vec<bool> = (0..lw * lh)
                .map(|j| lower[j] && hairlike(j) && lab[global(j)].l <= reference(j) - BEARD_DL)
                .collect();
            let grey: Vec<bool> = (0..lw * lh)
                .map(|j| lower[j] && lab[global(j)].chroma() <= BEARD_GREY_CHROMA * median_c)
                .collect();
            // Seeds (dark, closed by a pixel), grown through dark and grey lower-face pixels.
            let seeds = crate::erode(&crate::dilate(&dark, lw, lh, 1), lw, lh, 1);
            let mut beard = vec![false; lw * lh];
            let mut stack: Vec<usize> = (0..lw * lh).filter(|&j| seeds[j] && lower[j]).collect();
            for &j in &stack {
                beard[j] = true;
            }
            while let Some(j) = stack.pop() {
                let (x, y) = (j % lw, j / lw);
                for (xx, yy) in [(x.wrapping_sub(1), y), (x + 1, y), (x, y.wrapping_sub(1)), (x, y + 1)] {
                    if xx >= lw || yy >= lh {
                        continue;
                    }
                    let q = yy * lw + xx;
                    if !beard[q] && lower[q] && (dark[q] || grey[q]) {
                        beard[q] = true;
                        stack.push(q);
                    }
                }
            }
            if !beard.iter().any(|&b| b) {
                continue;
            }
            // One shape: close the gaps, fill what it encloses, smooth the outline; lower face
            // only. The accent loses the lips and the thin bridges around the mouth first.
            let mut shape = crate::erode(&crate::dilate(&beard, lw, lh, r), lw, lh, r);
            fill_enclosed(&mut shape, lw, lh);
            if small_pass {
                let open = (r / 2).max(1);
                let no_lips: Vec<bool> = (0..lw * lh).map(|j| shape[j] && !lips[j]).collect();
                shape = crate::dilate(&crate::erode(&no_lips, lw, lh, open), lw, lh, open);
            }
            let smooth = mode_filter_n(&shape.iter().map(|&b| b as u8).collect::<Vec<u8>>(), lw, lh, r, 2);
            let shape: Vec<bool> =
                (0..lw * lh).map(|j| smooth[j] == 1 && lower[j] && !(small_pass && lips[j])).collect();
            // Separate pieces, each with its size in the face and its box.
            let describe = |blob: Vec<usize>| {
                let mut b = [usize::MAX, usize::MAX, 0, 0];
                for &j in &blob {
                    let (x, y) = (j % lw + lx0, j / lw + ly0);
                    b = [b[0].min(x), b[1].min(y), b[2].max(x + 1), b[3].max(y + 1)];
                }
                let in_face_px = blob.iter().filter(|&&j| in_face[j]).count();
                (blob, in_face_px, b)
            };
            let mut done = vec![false; lw * lh];
            let mut pieces: Vec<(Vec<usize>, usize, [usize; 4])> = Vec::new();
            for s0 in 0..lw * lh {
                if done[s0] || !shape[s0] {
                    continue;
                }
                let mut blob = vec![s0];
                done[s0] = true;
                let mut k = 0;
                while k < blob.len() {
                    let (x, y) = (blob[k] % lw, blob[k] / lw);
                    k += 1;
                    for (xx, yy) in [(x.wrapping_sub(1), y), (x + 1, y), (x, y.wrapping_sub(1)), (x, y + 1)] {
                        if xx >= lw || yy >= lh {
                            continue;
                        }
                        let q = yy * lw + xx;
                        if !done[q] && shape[q] {
                            done[q] = true;
                            blob.push(q);
                        }
                    }
                }
                pieces.push(describe(blob));
            }
            let share = |s: f64| min_px.max((s * face.len() as f64) as usize);
            if !small_pass {
                for (blob, _, _) in pieces.iter().filter(|p| p.1 >= share(beard_share)) {
                    bearded = true;
                    for &j in blob {
                        let i = global(j);
                        // Holes it fills may hold other classes (the mouth as "others"); never
                        // the background.
                        if cls[i] != C_BG {
                            cls[i] = C_HAIR;
                        }
                    }
                }
                continue;
            }
            // Small facial hair: centred, near the chin, not a beard's size.
            let small = |p: &(Vec<usize>, usize, [usize; 4])| {
                let b = p.2;
                p.1 >= min_px
                    && p.1 < share(beard_share)
                    && b[1] as f64 >= mouth_top
                    && (0.5 * (b[0] + b[2]) as f64 - centre_x).abs() <= SMALL_HAIR_CENTRE * f
            };
            let goatee = |p: &(Vec<usize>, usize, [usize; 4])| {
                small(p)
                    && p.1 >= share(small_share)
                    && p.2[3] as f64 >= y1 as f64 - CHIN_REACH * f
                    && (p.2[3] - p.2[1]) as f64 >= GOATEE_HEIGHT * f
            };
            // A moustache is symmetric: its half on a lit cheek, too light to seed, is completed
            // from the other half (about the face's centre line) when it reaches that line.
            let mirrored = |blob: &[usize]| {
                let mut both: BTreeSet<usize> = blob.iter().copied().collect();
                for &j in blob {
                    let xm = 2.0 * centre_x - (j % lw + lx0) as f64 - 1.0;
                    if xm >= lx0 as f64 && (xm as usize) < lx0 + lw && lower[j / lw * lw + xm as usize - lx0]
                    {
                        both.insert(j / lw * lw + xm as usize - lx0);
                    }
                }
                describe(both.into_iter().collect())
            };
            let Some(top) = pieces.iter().filter(|p| goatee(p)).map(|p| p.2[1]).min() else { continue };
            // ... a wide bar above the goatee, reaching the centre line.
            let moustache = |p: &(Vec<usize>, usize, [usize; 4])| {
                let b = p.2;
                let reaches = b[0] as f64 <= centre_x + SMALL_HAIR_CENTRE * f
                    && b[2] as f64 >= centre_x - SMALL_HAIR_CENTRE * f;
                let m = mirrored(&p.0);
                let (bw, bh) = ((m.2[2] - m.2[0]) as f64, (m.2[3] - m.2[1]) as f64);
                (reaches
                    && small(&m)
                    && m.2[3] <= top + 2
                    && bw >= MOUSTACHE_WIDTH * f
                    && bw >= MOUSTACHE_ASPECT * bh)
                    .then_some(m)
            };
            // The kept pieces, smoothed once more (the mirrored half brings its own edges).
            let mut kept = vec![0u8; lw * lh];
            for p in &pieces {
                let piece = if goatee(p) { Some(p.clone()) } else { moustache(p) };
                for &j in piece.iter().flat_map(|p| &p.0) {
                    kept[j] = 1;
                }
            }
            let kept = mode_filter_n(&kept, lw, lh, r, 2);
            let kept: Vec<u16> =
                (0..lw * lh).map(|j| if kept[j] == 1 && lower[j] && !lips[j] { 0 } else { BG }).collect();
            // Crumbs the smoothing cut off go.
            let parts = segment::segment(&kept, lw, lh);
            for j in 0..lw * lh {
                let region = &parts.regions[parts.id[j] as usize];
                if !region.is_bg()
                    && region.area as usize >= (share(small_share) / 2).max(min_px)
                    && cls[global(j)] != C_BG
                {
                    accent.push(global(j));
                }
            }
        }
    }
    accent
}

/// Set every hole of `mask` (unset pixels not connected to the image border).
fn fill_enclosed(mask: &mut [bool], w: usize, h: usize) {
    let mut outside = vec![false; w * h];
    let mut stack: Vec<usize> = (0..w * h)
        .filter(|&i| !mask[i] && (i % w == 0 || i / w == 0 || i % w + 1 == w || i / w + 1 == h))
        .collect();
    for &i in &stack {
        outside[i] = true;
    }
    while let Some(i) = stack.pop() {
        let (x, y) = (i % w, i / w);
        for (xx, yy) in [(x.wrapping_sub(1), y), (x + 1, y), (x, y.wrapping_sub(1)), (x, y + 1)] {
            if xx >= w || yy >= h {
                continue;
            }
            let q = yy * w + xx;
            if !mask[q] && !outside[q] {
                outside[q] = true;
                stack.push(q);
            }
        }
    }
    for (m, o) in mask.iter_mut().zip(&outside) {
        *m = *m || !o;
    }
}

/// Dark photos: the lightness stretched over the people (2nd to 98th percentile up to
/// [`LEVEL_RANGE`], gain at most [`LEVEL_MAX_GAIN`], the darkest tone fixed), so garments stay
/// apart; `None` when the photo needs no stretch (a normal photo is unchanged).
fn level(work: &Working, cls: &[u8]) -> Option<Working> {
    let mut l: Vec<f32> = (0..cls.len()).filter(|&i| cls[i] != C_BG).map(|i| work.lab[i].l).collect();
    if l.len() < 16 {
        return None;
    }
    let (lo, hi) = (pct(&mut l, 0.02), pct(&mut l, 0.98));
    let gain = (LEVEL_RANGE / (hi - lo).max(1.0)).min(LEVEL_MAX_GAIN);
    if gain <= 1.02 {
        return None;
    }
    let mut out = work.clone();
    for c in &mut out.lab {
        c.l = (lo + (c.l - lo) * gain).clamp(0.0, 100.0);
    }
    Some(out)
}

/// Whether a person-mask component of `area` pixels stays next to the largest one: at least
/// [`STRAY_SHARE`] of it, and [`EDGE_PERSON_SHARE`] when it touches the photo's left, top or
/// right edge (someone cut off by the frame; people are often cut at the bottom).
pub(crate) fn keep_person(area: usize, largest: usize, at_edge: bool) -> bool {
    let share = area as f64 / largest.max(1) as f64;
    share >= STRAY_SHARE && (!at_edge || share >= EDGE_PERSON_SHARE)
}

/// Clear the person-mask components (8-connected, not background) that [`keep_person`] drops.
/// `edges`: whether the left, top and right sides of the image are the photo's own edges.
pub(crate) fn drop_strays(cls: &mut [u8], w: usize, h: usize, edges: [bool; 3]) {
    let n = w * h;
    let mut seen = vec![false; n];
    let mut comps: Vec<(Vec<usize>, bool)> = Vec::new();
    for start in 0..n {
        if seen[start] || cls[start] == C_BG {
            continue;
        }
        let mut comp = vec![start];
        seen[start] = true;
        let mut at_edge = false;
        let mut k = 0;
        while k < comp.len() {
            let (x, y) = (comp[k] % w, comp[k] / w);
            k += 1;
            at_edge |= edges[0] && x == 0 || edges[1] && y == 0 || edges[2] && x + 1 == w;
            for yy in y.saturating_sub(1)..=(y + 1).min(h - 1) {
                for xx in x.saturating_sub(1)..=(x + 1).min(w - 1) {
                    let j = yy * w + xx;
                    if !seen[j] && cls[j] != C_BG {
                        seen[j] = true;
                        comp.push(j);
                    }
                }
            }
        }
        comps.push((comp, at_edge));
    }
    let largest = comps.iter().map(|c| c.0.len()).max().unwrap_or(0);
    for (comp, at_edge) in comps {
        if !keep_person(comp.len(), largest, at_edge) {
            for i in comp {
                cls[i] = C_BG;
            }
        }
    }
}

/// Prints on clothes: the model calls many of them "others" and some "skin". Such a piece,
/// together with the holes the model leaves in it, becomes clothes when most of its outline lies
/// on clothes ([`PRINT_BORDER`], [`SKIN_PRINT`]), so its colours are found with the garment's
/// ([`garments`]) and never taken for the skin's.
fn prints_to_clothes(cls: &mut [u8], lab: &[Lab], w: usize, h: usize) {
    let n = w * h;
    let nb = |i: usize| {
        let (x, y) = (i % w, i / w);
        [
            (x > 0).then(|| i - 1),
            (x + 1 < w).then(|| i + 1),
            (y > 0).then(|| i - w),
            (y + 1 < h).then(|| i + w),
        ]
    };
    // The background proper: what reaches the image's border.
    let mut outside = vec![false; n];
    let mut stack: Vec<usize> =
        (0..n).filter(|&i| cls[i] == C_BG && (i % w == 0 || i % w + 1 == w || i < w || i + w >= n)).collect();
    stack.iter().for_each(|&i| outside[i] = true);
    while let Some(i) = stack.pop() {
        for j in nb(i).into_iter().flatten() {
            if cls[j] == C_BG && !outside[j] {
                outside[j] = true;
                stack.push(j);
            }
        }
    }
    let mut seen = vec![false; n];
    for start in 0..n {
        let kind = cls[start];
        if seen[start] || !matches!(kind, C_OTHER | C_BODY) {
            continue;
        }
        seen[start] = true;
        let mut comp = vec![start];
        let (mut k, mut border, mut on_clothes, mut no_edge) = (0, 0.0, 0.0, 0.0);
        while k < comp.len() {
            let i = comp[k];
            for j in nb(i).into_iter().flatten() {
                if cls[j] == kind || cls[j] == C_BG && !outside[j] {
                    if !seen[j] {
                        seen[j] = true;
                        comp.push(j);
                    }
                } else {
                    border += 1.0;
                    if cls[j] == C_CLOTHES {
                        on_clothes += 1.0;
                        // Two pixels to either side of the outline, past its soft edge.
                        let step = 2 * (j as isize - i as isize);
                        let at = |k: usize, d: isize| k.checked_add_signed(d).and_then(|k| lab.get(k));
                        if let (Some(&a), Some(&b)) = (at(i, -step), at(j, step)) {
                            no_edge += f64::from(ciede2000(a, b) < SKIN_PRINT.2);
                        }
                    }
                }
            }
            k += 1;
        }
        let print = match kind {
            C_OTHER => on_clothes >= PRINT_BORDER * border,
            _ => on_clothes >= SKIN_PRINT.0 * border && no_edge >= SKIN_PRINT.1 * on_clothes,
        };
        if print && border > 0.0 {
            comp.iter().for_each(|&i| cls[i] = C_CLOTHES);
        }
    }
}

/// Push touching colours closer than [`NEIGHBOUR_MIN_DE00`] ([`SKIN_MIN_DE00`] from the skin)
/// apart in lightness (the darker darker, the lighter lighter), a few ΔL* at a time. Next to the
/// skin the other colour moves: the skin only does once that one is as light or dark as it gets.
fn push_contrast(centers: &mut [Lab], parts: &[Part], seg: &Segmentation) {
    let mut pairs = BTreeSet::new();
    for (r, adj) in seg.adj.iter().enumerate() {
        let a = seg.regions[r].color;
        for &q in adj.keys() {
            let b = seg.regions[q as usize].color;
            if a != BG && b != BG && a != b {
                pairs.insert((a.min(b) as usize, a.max(b) as usize));
            }
        }
    }
    for _ in 0..30 {
        let mut moved = false;
        for &(a, b) in &pairs {
            let skin = |i: usize| parts[i] == Part::Skin;
            let min = if skin(a) || skin(b) { SKIN_MIN_DE00 } else { NEIGHBOUR_MIN_DE00 };
            if ciede2000(centers[a], centers[b]) >= min {
                continue;
            }
            let (lo, hi) = if centers[a].l <= centers[b].l { (a, b) } else { (b, a) };
            let (l0, l1) = (centers[lo].l, centers[hi].l);
            if !(skin(lo) && l1 < 96.0) {
                centers[lo].l = (l0 - 1.5).max(4.0);
            }
            if !(skin(hi) && l0 > 4.0) {
                centers[hi].l = (l1 + 1.5).min(96.0);
            }
            moved |= centers[lo].l != l0 || centers[hi].l != l1;
        }
        if !moved {
            break;
        }
    }
}

/// Colour index (into `centers`) for every colour index: colours on the same chart thread, or
/// closer than ΔE00 8 without a chart, join the first of them; then the closest pairs join
/// until at most `cap` colours are left. Joined colours take the chart thread's colour. The skin
/// joins nothing else (a shirt or a print of its colour would melt into the arms) while there
/// is another pair to join, and no other colour takes its thread.
fn merge_colors(
    centers: &mut [Lab],
    parts: &[Part],
    used: &[bool],
    cap: usize,
    chart: Option<&ChartMatcher>,
) -> Vec<usize> {
    let n = centers.len();
    let mut to: Vec<usize> = (0..n).collect();
    let mixed = |i: usize, j: usize| (parts[i] == Part::Skin) != (parts[j] == Part::Skin);
    if let Some(m) = chart {
        let mut t: Vec<usize> = centers.iter().map(|&c| m.nearest(c)).collect();
        if let Some(k) = (0..n).find(|&i| used[i] && parts[i] == Part::Skin) {
            let skin = color::rgb8_to_lab(m.threads[t[k]].color);
            for i in (0..n).filter(|&i| mixed(i, k)) {
                if ciede2000(color::rgb8_to_lab(m.threads[t[i]].color), skin) < NEIGHBOUR_MIN_DE00 {
                    t[i] = m.nearest_apart(centers[i], skin, NEIGHBOUR_MIN_DE00).unwrap_or(t[i]);
                }
            }
        }
        for i in 0..n {
            centers[i] = color::rgb8_to_lab(m.threads[t[i]].color);
            to[i] = (0..i).find(|&j| used[j] && t[j] == t[i]).unwrap_or(i);
        }
    } else {
        for i in 0..n {
            to[i] = (0..i)
                .find(|&j| used[j] && to[j] == j && !mixed(i, j) && ciede2000(centers[j], centers[i]) < 8.0)
                .unwrap_or(i);
        }
    }
    loop {
        let alive: Vec<usize> = (0..n).filter(|&i| used[i] && to[i] == i).collect();
        if alive.len() <= cap.max(1) {
            break;
        }
        let mut best = ((true, f64::INFINITY), 0, 0);
        for (k, &a) in alive.iter().enumerate() {
            for &b in &alive[k + 1..] {
                let d = (mixed(a, b), ciede2000(centers[a], centers[b]));
                if d < best.0 {
                    best = (d, a, b);
                }
            }
        }
        let (_, a, b) = best;
        for t in to.iter_mut().filter(|t| **t == b) {
            *t = a;
        }
    }
    to
}

/// The boundary between two garment areas: summed colour step, length (pixel edges) and box.
#[derive(Clone, Copy)]
struct Boundary {
    step: f64,
    len: u32,
    x0: usize,
    y0: usize,
    x1: usize,
    y1: usize,
}

impl Boundary {
    fn empty() -> Boundary {
        Boundary { step: 0.0, len: 0, x0: usize::MAX, y0: usize::MAX, x1: 0, y1: 0 }
    }
    fn add(&mut self, step: f64, x: usize, y: usize) {
        self.step += step;
        self.len += 1;
        (self.x0, self.y0, self.x1, self.y1) =
            (self.x0.min(x), self.y0.min(y), self.x1.max(x + 1), self.y1.max(y + 1));
    }
    fn join(&mut self, o: &Boundary) {
        self.step += o.step;
        self.len += o.len;
        (self.x0, self.y0, self.x1, self.y1) =
            (self.x0.min(o.x0), self.y0.min(o.y0), self.x1.max(o.x1), self.y1.max(o.y1));
    }
    /// Length over the diagonal of its box: ≈ 1–1.4 for a straight seam, far more for colours
    /// interleaved along a ragged line.
    fn wiggle(&self) -> f64 {
        let d = ((self.x1.saturating_sub(self.x0)) as f64).hypot(self.y1.saturating_sub(self.y0) as f64);
        self.len as f64 / d.max(1.0)
    }
}

/// Distance of two colours with lightness counting half (shading is not a new garment).
fn shade_dist(a: Lab, b: Lab) -> f32 {
    ((0.5 * (a.l - b.l)).powi(2) + (a.a - b.a).powi(2) + (a.b - b.b).powi(2)).sqrt()
}

/// The clothes as flat, spatially coherent garment areas: fine k-means colours (`quantize`)
/// smoothed by a mode filter give the starting regions; touching regions merge while their mean
/// colours are shades of each other ([`SHADE_MERGE`], or [`SOFT_MERGE`] across a soft
/// boundary), every region under the garment minimum merges into its most similar clothes
/// neighbour, and ragged areas ([`RAGGED`]: prints, fringes) join their main neighbour. Returns
/// the garment index per pixel (`BG` elsewhere) and each garment's colour (median; for a
/// garment of ragged pieces the dominant piece's or the area-weighted mean).
fn garments(work: &Working, cls: &[u8], min_px: f64) -> (Vec<u16>, Vec<Lab>) {
    let (w, h) = (work.w, work.h);
    let n = w * h;
    let clothes_px = cls.iter().filter(|&&c| c == C_CLOTHES).count();
    if clothes_px == 0 {
        return (vec![BG; n], Vec::new());
    }
    let mut qw = work.clone();
    qw.fg = cls.iter().map(|&c| c == C_CLOTHES).collect();
    let q = quantize::quantize(
        &qw,
        &QuantParams { k: 10, cap: 10, auto: false, merge_de00: 6.0, min_cluster_px: min_px as usize },
    );
    drop(qw);
    let k = q.centers.len().max(1);
    // Smooth the fine labels inside the clothes (texture, prints).
    let fine: Vec<u8> =
        (0..n).map(|p| if q.labels[p] == BG { 0 } else { (q.labels[p] as usize % k) as u8 }).collect();
    let fine = mode_filter_n(&fine, w, h, 2, k);
    let labels: Vec<u16> = (0..n).map(|p| if cls[p] == C_CLOTHES { fine[p] as u16 } else { BG }).collect();
    let seg = segment::segment(&labels, w, h);
    let nr = seg.regions.len();
    let mut sum = vec![[0f64; 3]; nr];
    for p in 0..n {
        let c = work.lab[p];
        let s = &mut sum[seg.id[p] as usize];
        s[0] += c.l as f64;
        s[1] += c.a as f64;
        s[2] += c.b as f64;
    }
    let mut area: Vec<f64> = seg.regions.iter().map(|r| r.area as f64).collect();
    let mut alive: Vec<bool> = seg.regions.iter().map(|r| !r.is_bg()).collect();
    let mut adj: Vec<BTreeMap<u32, u32>> = seg.adj.clone();
    let mut parent: Vec<u32> = (0..nr as u32).collect();
    let mean = |s: &[f64; 3], a: f64| Lab::new((s[0] / a) as f32, (s[1] / a) as f32, (s[2] / a) as f32);
    let garment_min = (clothes_px as f64 * GARMENT_MIN_SHARE).max(2.0 * min_px);
    // Edge strength across each boundary between two regions (ΔE76 per pixel over a three-pixel
    // span, so a boundary drawn a pixel off still sees the whole step): low = a soft gradient
    // (light and shade on one garment), high = a seam between two garments.
    let key = |a: usize, b: usize| (a.min(b) as u32, a.max(b) as u32);
    let mut edge: BTreeMap<(u32, u32), Boundary> = BTreeMap::new();
    for y in 0..h {
        for x in 0..w {
            let p = y * w + x;
            for (q, before, after) in [
                (x + 1 < w)
                    .then(|| (p + 1, p.saturating_sub(usize::from(x > 0)), (p + 2).min(y * w + w - 1))),
                (y + 1 < h).then(|| {
                    (p + w, if y > 0 { p - w } else { p }, if y + 2 < h { p + 2 * w } else { p + w })
                }),
            ]
            .into_iter()
            .flatten()
            {
                let (ra, rb) = (seg.id[p] as usize, seg.id[q] as usize);
                if ra != rb && alive[ra] && alive[rb] {
                    let step = work.lab[before].dist(work.lab[after]) as f64 / 3.0;
                    edge.entry(key(ra, rb)).or_insert_with(Boundary::empty).add(step, x, y);
                }
            }
        }
    }
    let soft = |a: usize, b: usize, edge: &BTreeMap<(u32, u32), Boundary>| {
        edge.get(&key(a, b)).is_some_and(|e| e.len > 0 && e.step / (e.len as f64) < SOFT_EDGE)
    };
    let merge = |a: usize,
                 b: usize,
                 sum: &mut Vec<[f64; 3]>,
                 area: &mut Vec<f64>,
                 alive: &mut Vec<bool>,
                 parent: &mut Vec<u32>,
                 adj: &mut Vec<BTreeMap<u32, u32>>,
                 edge: &mut BTreeMap<(u32, u32), Boundary>| {
        let (sa, aa) = (sum[a], area[a]);
        sum[b] = [sum[b][0] + sa[0], sum[b][1] + sa[1], sum[b][2] + sa[2]];
        area[b] += aa;
        alive[a] = false;
        parent[a] = b as u32;
        for (q, len) in std::mem::take(&mut adj[a]) {
            adj[q as usize].remove(&(a as u32));
            let moved = edge.remove(&key(a, q as usize));
            if q as usize != b {
                *adj[q as usize].entry(b as u32).or_insert(0) += len;
                *adj[b].entry(q).or_insert(0) += len;
                if let Some(m) = moved {
                    edge.entry(key(b, q as usize)).or_insert_with(Boundary::empty).join(&m);
                }
            }
        }
    };
    loop {
        // The smallest region under the minimum into its most similar clothes neighbour, else
        // the closest pair of shades of one garment: close colours, or farther ones across a
        // soft boundary (light and shade).
        let small = (0..nr)
            .filter(|&r| alive[r] && area[r] < garment_min)
            .min_by(|&a, &b| area[a].total_cmp(&area[b]));
        let dist = |r: usize, q: usize| shade_dist(mean(&sum[r], area[r]), mean(&sum[q], area[q]));
        let pair = match small.and_then(|r| {
            adj[r]
                .keys()
                .map(|&q| q as usize)
                .filter(|&q| alive[q])
                .min_by(|&p, &q| dist(r, p).total_cmp(&dist(r, q)))
                .map(|q| (r, q))
        }) {
            Some(p) => Some(p),
            None => (0..nr)
                .filter(|&r| alive[r])
                .flat_map(|r| adj[r].keys().map(move |&q| (r, q as usize)))
                .filter(|&(r, q)| r < q && alive[q])
                .map(|(r, q)| (dist(r, q), r, q))
                .filter(|&(d, r, q)| d < SHADE_MERGE || d < SOFT_MERGE && soft(r, q, &edge))
                .min_by(|a, b| a.0.total_cmp(&b.0))
                .map(|(_, r, q)| (r, q)),
        };
        let Some((a, b)) = pair else {
            // A small region with no clothes neighbour stays as it is.
            match small {
                Some(r) => {
                    area[r] = area[r].max(garment_min);
                    continue;
                }
                None => break,
            }
        };
        merge(a, b, &mut sum, &mut area, &mut alive, &mut parent, &mut adj, &mut edge);
    }
    let root = |parent: &[u32], mut r: usize| {
        while parent[r] as usize != r {
            r = parent[r] as usize;
        }
        r
    };
    // Prints and fringes: a garment area with a ragged outline (perimeter at least RAGGED times
    // a disc's of its area: colours interleaved in fragments, a frayed fringe) joins the clothes
    // neighbour it shares the longest boundary with. Compact details (a bow tie) and straight
    // strips (a belt, a strap) are not ragged and stay.
    let first: Vec<usize> = (0..nr).map(|r| root(&parent, r)).collect();
    loop {
        let dist = |r: usize, q: usize| shade_dist(mean(&sum[r], area[r]), mean(&sum[q], area[q]));
        let ragged = (0..nr)
            .filter(|&r| alive[r])
            .filter(|&r| {
                let perimeter: u32 = adj[r].values().sum();
                perimeter as f64 >= RAGGED * 2.0 * (std::f64::consts::PI * area[r]).sqrt()
            })
            .filter_map(|r| {
                adj[r]
                    .iter()
                    .filter(|(q, _)| alive[**q as usize])
                    .max_by_key(|(q, len)| (**len, std::cmp::Reverse(**q)))
                    .map(|(&q, _)| (r, q as usize))
            })
            .filter(|&(r, q)| dist(r, q) < PIECE_MERGE)
            .min_by(|x, y| area[x.0].total_cmp(&area[y.0]));
        // Two areas whose colours interleave along a wiggly boundary (a print) become one; a
        // detail enclosed by a garment (a bow tie, a logo) never does.
        let interleaved = || {
            (0..nr)
                .filter(|&r| alive[r])
                .flat_map(|r| adj[r].keys().map(move |&q| (r, q as usize)))
                .filter(|&(r, q)| r < q && alive[q])
                .map(|(r, q)| if area[r] <= area[q] { (r, q) } else { (q, r) })
                .filter(|&(small, big)| dist(small, big) < PIECE_MERGE)
                .filter(|&(small, big)| {
                    let perimeter: u32 = adj[small].values().sum();
                    edge.get(&key(small, big)).is_some_and(|e| {
                        e.wiggle() >= INTERLEAVE && (e.len as f64) < ENCLOSED_SHARE * perimeter as f64
                    })
                })
                .min_by(|x, y| area[x.0].total_cmp(&area[y.0]))
        };
        let Some((a, b)) = ragged.or_else(interleaved) else { break };
        merge(a, b, &mut sum, &mut area, &mut alive, &mut parent, &mut adj, &mut edge);
    }
    // Pixels per garment and per constituent area before the ragged merges.
    let mut index = vec![BG; nr];
    let mut members: Vec<BTreeMap<usize, Vec<usize>>> = Vec::new();
    for p in (0..n).filter(|&p| labels[p] != BG) {
        let r = root(&parent, seg.id[p] as usize);
        if index[r] == BG {
            index[r] = members.len() as u16;
            members.push(BTreeMap::new());
        }
        members[index[r] as usize].entry(first[seg.id[p] as usize]).or_default().push(p);
    }
    // One colour per garment: the dominant constituent's, or the area-weighted mean.
    let colors = members
        .iter()
        .map(|parts| {
            let medians: Vec<(f32, Lab)> = parts
                .values()
                .map(|px| {
                    (px.len() as f32, robust_color(&work.lab, px.iter().copied(), 0.5).unwrap_or_default())
                })
                .collect();
            let total: f32 = medians.iter().map(|m| m.0).sum();
            let (big, c) =
                medians.iter().copied().max_by(|x, y| x.0.total_cmp(&y.0)).unwrap_or((0.0, Lab::default()));
            if big >= DOMINANT_SHARE * total {
                c
            } else {
                let mix =
                    |f: fn(&Lab) -> f32| medians.iter().map(|(a, c)| a * f(c)).sum::<f32>() / total.max(1.0);
                Lab::new(mix(|c| c.l), mix(|c| c.a), mix(|c| c.b))
            }
        })
        .collect();
    let out =
        (0..n).map(|p| if labels[p] == BG { BG } else { index[root(&parent, seg.id[p] as usize)] }).collect();
    (out, colors)
}

/// Call `f` for every working pixel within `r` pixels of the polyline `pts`.
fn paint_line(w: usize, h: usize, pts: &[(f64, f64)], closed: bool, r: f64, mut f: impl FnMut(usize)) {
    let n = pts.len();
    let ri = r.ceil() as isize;
    for k in 0..if closed { n } else { n.saturating_sub(1) } {
        let (a, b) = (pts[k], pts[(k + 1) % n]);
        let steps = ((b.0 - a.0).hypot(b.1 - a.1).ceil() as usize).max(1);
        for j in 0..=steps {
            let t = j as f64 / steps as f64;
            let (x, y) = (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
            for dy in -ri..=ri {
                for dx in -ri..=ri {
                    let (xx, yy) = (x.floor() as isize + dx, y.floor() as isize + dy);
                    let (cx, cy) = (xx as f64 + 0.5 - x, yy as f64 + 0.5 - y);
                    if xx >= 0
                        && yy >= 0
                        && (xx as usize) < w
                        && (yy as usize) < h
                        && cx.hypot(cy) <= r.max(0.5)
                    {
                        f(yy as usize * w + xx as usize);
                    }
                }
            }
        }
    }
}

/// Call `f` for every working pixel inside the closed polyline `pts`.
fn paint_area(w: usize, h: usize, pts: &[(f64, f64)], mut f: impl FnMut(usize)) {
    let n = pts.len();
    for y in 0..h {
        let v = y as f64 + 0.5;
        let mut xs: Vec<f64> = (0..n)
            .filter_map(|k| {
                let (a, b) = (pts[k], pts[(k + 1) % n]);
                ((a.1 <= v) != (b.1 <= v)).then_some(a.0 + (b.0 - a.0) * (v - a.1) / (b.1 - a.1))
            })
            .collect();
        xs.sort_by(f64::total_cmp);
        for span in xs.as_chunks::<2>().0 {
            let (x0, x1) =
                ((span[0] - 0.5).ceil().max(0.0) as usize, (span[1] - 0.5).ceil().max(0.0) as usize);
            (x0..x1.min(w)).for_each(|x| f(y * w + x));
        }
    }
}

/// Glasses of every face (when the level sews them), searched in `hires` (the photo around a
/// working-pixel rectangle, for a face of the given width); fragments of a frame the model saw
/// in the face's eye band (in `raw`, the classes before smoothing, which keeps them) lower the
/// evidence needed. First the head's "others" fragments go ([`head_fragments`]; those in an eye
/// band are glasses fragments), so the arms end on the head as it will be sewn.
#[allow(clippy::too_many_arguments)]
fn find_glasses(
    cls: &mut [u8],
    raw: &[u8],
    lab: &[Lab],
    w: usize,
    h: usize,
    lv: &Level,
    hires: &dyn Fn([f64; 4], f64) -> Option<Crop>,
) -> Vec<Glasses> {
    let n = w * h;
    let mut eyes = vec![false; n];
    let mut found = Vec::new();
    let mut spots = Vec::new();
    let mut seen = vec![false; n];
    for start in 0..n {
        if seen[start] || cls[start] != C_FACE {
            continue;
        }
        let mut face = vec![start];
        seen[start] = true;
        let mut k = 0;
        while k < face.len() {
            let (x, y) = (face[k] % w, face[k] / w);
            k += 1;
            for (xx, yy) in [(x.wrapping_sub(1), y), (x + 1, y), (x, y.wrapping_sub(1)), (x, y + 1)] {
                if xx < w && yy < h && !seen[yy * w + xx] && cls[yy * w + xx] == C_FACE {
                    seen[yy * w + xx] = true;
                    face.push(yy * w + xx);
                }
            }
        }
        let (mut x0, mut y0, mut x1, mut y1) = (usize::MAX, usize::MAX, 0, 0);
        for &i in &face {
            (x0, y0, x1, y1) = (x0.min(i % w), y0.min(i / w), x1.max(i % w + 1), y1.max(i / w + 1));
        }
        let (fw, fh) = ((x1 - x0) as f64, (y1 - y0) as f64);
        if fw < 8.0 {
            continue;
        }
        let band = (y0 as f64 + EYE_BAND.0 * fh, y0 as f64 + EYE_BAND.1 * fh);
        let (bx0, bx1) =
            ((x0 as f64 - 0.15 * fw).max(0.0) as usize, ((x1 as f64 + 0.15 * fw) as usize).min(w));
        let (by0, by1) = (band.0 as usize, (band.1.ceil() as usize).min(h));
        let mut hint = 0;
        for y in by0..by1 {
            for x in bx0..bx1 {
                eyes[y * w + x] = true;
                hint += usize::from(raw[y * w + x] == C_OTHER);
            }
        }
        let in_band = face.iter().filter(|&&i| (by0..by1).contains(&(i / w)));
        let centre =
            in_band.clone().map(|&i| (i % w) as f64 + 0.5).sum::<f64>() / in_band.count().max(1) as f64;
        let hinted = hint as f64 >= GLASSES_HINT_SHARE * face.len() as f64;
        spots.push((fw, band, bx0, bx1, centre, hinted));
    }
    // Fragments go first, so the glasses' arms end on the head as it will be sewn.
    head_fragments(cls, lab, w, h, &eyes);
    if !lv.glasses {
        return found;
    }
    for (fw, band, bx0, bx1, centre, hinted) in spots {
        // The rims reach up to a lens height (≤ 0.3 face widths) beyond their centres.
        let rect = [bx0 as f64, (band.0 - 0.3 * fw).max(0.0), bx1 as f64, (band.1 + 0.3 * fw).min(h as f64)];
        let Some(crop) = hires(rect, fw) else { continue };
        let at_work = |i: usize| {
            let (x, y) = crop.to_work(((i % crop.w) as f64 + 0.5, (i / crop.w) as f64 + 0.5));
            (x.floor().clamp(0.0, (w - 1) as f64) as usize, y.floor().clamp(0.0, (h - 1) as f64) as usize)
        };
        let class_at = |i: usize| {
            let (x, y) = at_work(i);
            cls[y * w + x]
        };
        let mask: Vec<bool> =
            (0..crop.w * crop.h).map(|i| matches!(class_at(i), C_FACE | C_HAIR | C_OTHER)).collect();
        let head: Vec<bool> = (0..crop.w * crop.h).map(|i| matches!(class_at(i), C_FACE | C_HAIR)).collect();
        let to_crop = |v: f64, o: f64, s: f64| (v - o) / s;
        let spot = glasses::Face {
            mask: &mask,
            head: &head,
            centre_x: to_crop(centre, crop.origin.0, crop.step.0),
            width: fw / crop.step.0,
            band: (to_crop(band.0, crop.origin.1, crop.step.1), to_crop(band.1, crop.origin.1, crop.step.1)),
            hinted,
        };
        if let Some(g) = glasses::detect(&crop, &spot) {
            let pieces = g
                .pieces
                .into_iter()
                .map(|p| LinePiece {
                    pts: p.pts.iter().map(|&q| crop.to_work((q.0 + 0.5, q.1 + 0.5))).collect(),
                    closed: p.closed,
                    width_px: p.width_px * crop.step.0,
                })
                .collect();
            let lens_px = (g.lens_px.0 * crop.step.0, g.lens_px.1 * crop.step.1);
            found.push(Glasses { pieces, thick: g.thick, color: g.color, lens_px, tint: g.tint });
        }
    }
    found
}

/// Grey or white patches ([`GREY_PATCH_DL`]) of the full beards `beard`, as smooth shapes. Colours
/// are averaged over the beard's own pixels first: a patch is hairs of both colours.
fn grey_patches(
    beard: &[bool],
    lab: &[Lab],
    (hair, skin): (Lab, Lab),
    w: usize,
    h: usize,
    px_mm: f64,
) -> Vec<usize> {
    let r = ((BEARD_CLOSE_MM / px_mm).round() as usize).max(1);
    let mean = |f: &dyn Fn(Lab) -> f32| -> Vec<f32> {
        let v: Vec<f32> = beard.iter().zip(lab).map(|(&b, &c)| if b { f(c) } else { 0.0 }).collect();
        blur(&v, w, h, r as f32)
    };
    let (weight, l) = (mean(&|_| 1.0), mean(&|c| c.l));
    let (a, b) = (mean(&|c| c.a), mean(&|c| c.b));
    let light: Vec<u8> = (0..w * h)
        .map(|i| {
            let k = weight[i].max(1e-3);
            let grey = (a[i] / k).hypot(b[i] / k) <= BEARD_GREY_CHROMA * skin.chroma();
            u8::from(beard[i] && grey && l[i] / k >= hair.l + GREY_PATCH_DL)
        })
        .collect();
    let light = mode_filter_n(&light, w, h, r, 2);
    let labels: Vec<u16> = (0..w * h).map(|i| if beard[i] { light[i].into() } else { BG }).collect();
    let whole: Vec<u16> = beard.iter().map(|&b| if b { 0 } else { BG }).collect();
    let (seg, beards) = (segment::segment(&labels, w, h), segment::segment(&whole, w, h));
    let keep = |i: &usize| {
        let (patch, all) = (&seg.regions[seg.id[*i] as usize], &beards.regions[beards.id[*i] as usize]);
        let least = (GREY_PATCH_MM2 / (px_mm * px_mm)).max(GREY_PATCH_SHARE * all.area as f64);
        beard[*i] && patch.color == 1 && patch.area as f64 >= least
    };
    (0..w * h).filter(keep).collect()
}

/// Colour analysis of the working image `work` with model classes `cls` (`px_mm`: estimated
/// working pixel size; `hires`: the photo around a working-pixel rectangle for a face of the
/// given width, for glasses).
pub(crate) fn analyze(
    s: &Settings,
    work: &Working,
    mut cls: Vec<u8>,
    px_mm: f64,
    chart: Option<&ChartMatcher>,
    hires: &dyn Fn([f64; 4], f64) -> Option<Crop>,
) -> Result<Analysis> {
    let lv = level_of(s);
    let (w, h) = (work.w, work.h);
    let n = w * h;
    for (c, &o) in cls.iter_mut().zip(&work.opaque) {
        if !o {
            *c = C_BG;
        }
    }
    let r = ((SMOOTH_MM / px_mm).round() as usize).clamp(1, 4);
    let raw = std::mem::take(&mut cls);
    cls = mode_filter(&raw, w, h, r);
    let glasses = find_glasses(&mut cls, &raw, &work.lab, w, h, lv, hires);
    drop(raw);
    prints_to_clothes(&mut cls, &work.lab, w, h);
    fill_skin_holes(&mut cls, w, h, (BODY_HOLE_MM2 / (px_mm * px_mm)) as usize);
    let leveled = level(work, &cls);
    let work = leveled.as_ref().unwrap_or(work);
    let mut frames = vec![false; n];
    for p in glasses.iter().flat_map(|g| &g.pieces) {
        paint_line(w, h, &p.pts, p.closed, 0.5 * p.width_px + 1.0, |i| frames[i] = true);
    }
    let shaven = cls.clone();
    let accent =
        beards(&mut cls, &work.lab, w, h, (BEARD_MIN_MM2 / (px_mm * px_mm)) as usize, px_mm, lv, &frames);
    let facial_hair = robust_color(&work.lab, accent.iter().copied(), HAIR_L_PCT).map(|c| (accent, c));
    let min_px =
        (s.min_region_mm2.max(lerp(6.0, 1.5, s.detail)) * lv.region_scale / (px_mm * px_mm)).max(1.0);

    // Colours and the label image.
    let mut centers: Vec<Lab> = Vec::new();
    let mut parts: Vec<Part> = Vec::new();
    let mut labels = vec![BG; n];
    let mut add = |c: Lab, p: Part, centers: &mut Vec<Lab>| -> u16 {
        centers.push(c);
        parts.push(p);
        (centers.len() - 1) as u16
    };
    let lab = &work.lab;
    let skin = |c: u8| c == C_BODY || c == C_FACE;
    if let Some(mut c) = robust_color(lab, (0..n).filter(|&i| cls[i] == C_HAIR), HAIR_L_PCT) {
        let beard: Vec<bool> = (0..n).map(|i| cls[i] == C_HAIR && shaven[i] != C_HAIR).collect();
        let face = robust_color(lab, (0..n).filter(|&i| skin(cls[i])), SKIN_L_PCT);
        let patches = match face {
            Some(face) if lv.small_hair_share.is_some() && beard.contains(&true) => {
                grey_patches(&beard, lab, (c, face), w, h, px_mm)
            }
            _ => Vec::new(),
        };
        let mut grey = vec![false; n];
        patches.iter().for_each(|&i| grey[i] = true);
        c = robust_color(lab, (0..n).filter(|&i| cls[i] == C_HAIR && !grey[i]), HAIR_L_PCT).unwrap_or(c);
        let k = add(c, Part::Hair, &mut centers);
        (0..n).filter(|&i| cls[i] == C_HAIR).for_each(|i| labels[i] = k);
        if let Some(c) = robust_color(lab, patches.iter().copied(), GREY_PATCH_L_PCT) {
            let k = add(c, Part::Hair, &mut centers);
            patches.iter().for_each(|&i| labels[i] = k);
        }
    }
    let mut skin_color = None;
    if let Some(mut c) = robust_color(lab, (0..n).filter(|&i| skin(cls[i])), SKIN_L_PCT) {
        let hue = c.b.atan2(c.a).to_degrees().clamp(SKIN_HUE_DEG.0, SKIN_HUE_DEG.1).to_radians();
        let chroma = c.chroma().max(SKIN_MIN_CHROMA);
        (c.a, c.b) = (chroma * hue.cos(), chroma * hue.sin());
        let k = add(c, Part::Skin, &mut centers);
        (0..n).filter(|&i| skin(cls[i])).for_each(|i| labels[i] = k);
        skin_color = Some(k as usize);
    }
    let region_cap = if s.auto_colors { AUTO_REGION_COLORS } else { s.k };
    let (garment_of, garment_colors) = garments(work, &cls, min_px);
    let first = centers.len() as u16;
    for c in garment_colors {
        add(c, Part::Clothes, &mut centers);
    }
    for p in 0..n {
        if garment_of[p] != BG {
            labels[p] = first + garment_of[p];
        }
    }
    // Accessories: each piece its own colour (or a close region colour, the skin's only when it
    // lies more on skin than on clothes); tiny pieces get a colour of their own only to merge
    // into their neighbour below.
    let mut seen = vec![false; n];
    for start in 0..n {
        if seen[start] || cls[start] != C_OTHER {
            continue;
        }
        let mut comp = vec![start];
        seen[start] = true;
        let mut k = 0;
        let (mut on_skin, mut on_clothes) = (0, 0);
        while k < comp.len() {
            let (x, y) = (comp[k] % w, comp[k] / w);
            k += 1;
            for (xx, yy) in [(x.wrapping_sub(1), y), (x + 1, y), (x, y.wrapping_sub(1)), (x, y + 1)] {
                if xx >= w || yy >= h {
                    continue;
                }
                let j = yy * w + xx;
                on_skin += usize::from(skin(cls[j]));
                on_clothes += usize::from(cls[j] == C_CLOTHES);
                if !seen[j] && cls[j] == C_OTHER {
                    seen[j] = true;
                    comp.push(j);
                }
            }
        }
        let Some(c) = robust_color(lab, comp.iter().copied(), 0.5) else { continue };
        let near = (0..centers.len())
            .filter(|&j| Some(j) != skin_color || on_skin > on_clothes)
            .filter(|&j| ciede2000(centers[j], c) < ACCESSORY_MERGE_DE00)
            .min_by(|&a, &b| ciede2000(centers[a], c).total_cmp(&ciede2000(centers[b], c)));
        let k = match near {
            Some(j) if (comp.len() as f64) >= min_px => j as u16,
            _ => add(c, Part::Other, &mut centers),
        };
        for &i in &comp {
            labels[i] = k;
        }
    }
    if centers.is_empty() {
        return Err(no_person());
    }

    // Islands, thin slivers.
    let seg0 = segment::segment(&labels, w, h);
    let labels = segment::merge_small(&labels, &seg0, min_px, None);
    let mut seg = segment::segment(&labels, w, h);
    let color_of = |c: u16| centers.get(c as usize).copied();
    let labels = match merge_thin_regions(&seg, px_mm, &color_of, false) {
        Some(l) => {
            seg = segment::segment(&l, w, h);
            l
        }
        None => labels,
    };
    // Contrast between neighbours, then the threads.
    push_contrast(&mut centers, &parts, &seg);
    let mut used = vec![false; centers.len()];
    for r in seg.regions.iter().filter(|r| !r.is_bg()) {
        used[r.color as usize] = true;
    }
    if !used.iter().any(|&u| u) {
        return Err(no_person());
    }
    let to = merge_colors(&mut centers, &parts, &used, region_cap, chart);
    for i in 0..centers.len() {
        if to[i] != i {
            parts[to[i]] = parts[to[i]].min(parts[i]);
        }
    }
    let merged: Vec<u16> = labels.iter().map(|&l| if l == BG { BG } else { to[l as usize] as u16 }).collect();
    let parts_seg = seg;
    let seg = segment::segment(&merged, w, h);

    // Detail lines (none on the lowest levels): boundaries between parts that ended on one
    // thread, then edges.
    if lv.line_budget <= 0.0 {
        return Ok(Analysis { seg, centers, parts, lines: Vec::new(), glasses, facial_hair });
    }
    let to_ref = &to;
    let min_len_px = lerp(8.0, 4.0, s.detail) / px_mm * lv.line_len;
    let same_thread = |a: u32, b: u32| {
        let (ra, rb) = (a as usize, b as usize);
        a != lines::OUTSIDE
            && b != lines::OUTSIDE
            && !parts_seg.regions[ra].is_bg()
            && !parts_seg.regions[rb].is_bg()
            && to_ref[parts_seg.regions[ra].color as usize] == to_ref[parts_seg.regions[rb].color as usize]
    };
    let boundary = lines::boundary_lines(&parts_seg, &|a, _, b, _| same_thread(a, b), min_len_px);
    let mut near_boundary = vec![false; n];
    let reach = (EDGE_INSET_MM / px_mm).ceil() as isize;
    for p in &boundary {
        for &(x, y) in &p.pts {
            for dy in -reach..=reach {
                for dx in -reach..=reach {
                    let (xx, yy) = (x as isize + dx, y as isize + dy);
                    if xx >= 0 && yy >= 0 && (xx as usize) < w && (yy as usize) < h {
                        near_boundary[yy as usize * w + xx as usize] = true;
                    }
                }
            }
        }
    }
    let mut out: Vec<(usize, LinePiece)> = boundary
        .into_iter()
        .filter_map(|p| {
            let (x, y) = p.pts[p.pts.len() / 2];
            let i = (y.floor() as usize).min(h - 1) * w + (x.floor() as usize).min(w - 1);
            let r = &seg.regions[seg.id[i] as usize];
            (!r.is_bg()).then_some((r.color as usize, p))
        })
        .collect();
    // Beards are face here: no mouth line in a faceless portrait.
    let face: Vec<bool> = shaven.iter().map(|&c| c == C_FACE).collect();
    let face = crate::dilate(&face, w, h, (EDGE_FACE_MM / px_mm).ceil() as usize);
    let allowed: Vec<bool> = (0..n).map(|i| !face[i] && !near_boundary[i]).collect();
    // Finger and hand separations are short.
    let min_len_of = |c: u16| {
        if parts.get(c as usize) == Some(&Part::Skin) { SKIN_LINE_SHARE * min_len_px } else { min_len_px }
    };
    let hair = |c: u16| parts.get(c as usize) == Some(&Part::Hair);
    out.extend(edge_lines(s, lv, work, &seg, &allowed, px_mm, &min_len_of, &hair));
    Ok(Analysis { seg, centers, parts, lines: out, glasses, facial_hair })
}

/// Separable Gaussian blur.
fn blur(v: &[f32], w: usize, h: usize, sigma: f32) -> Vec<f32> {
    let r = (3.0 * sigma).ceil() as isize;
    let k: Vec<f32> = (-r..=r).map(|d| (-(d * d) as f32 / (2.0 * sigma * sigma)).exp()).collect();
    let pass = |src: &[f32], horizontal: bool| -> Vec<f32> {
        let mut out = vec![0f32; w * h];
        for y in 0..h {
            for x in 0..w {
                let (mut acc, mut ws) = (0f32, 0f32);
                for (j, &kw) in k.iter().enumerate() {
                    let d = j as isize - r;
                    let (xx, yy) =
                        if horizontal { (x as isize + d, y as isize) } else { (x as isize, y as isize + d) };
                    if xx >= 0 && yy >= 0 && (xx as usize) < w && (yy as usize) < h {
                        acc += kw * src[yy as usize * w + xx as usize];
                        ws += kw;
                    }
                }
                out[y * w + x] = acc / ws;
            }
        }
        out
    };
    pass(&pass(v, true), false)
}

/// Long strong edges of the lightness inside the regions, as running-stitch lines (with the
/// colour of the region each lies in): blur, Sobel, non-maximum suppression, hysteresis per
/// region (strong = the region's [`EDGE_PCT`] percentile, at least a step of [`EDGE_MIN_DL`]),
/// only at least [`EDGE_INSET_MM`] inside the region and where `allowed`; centre lines at least
/// `min_len_px(colour)` long, about as wide or tall and smooth (not a squiggle of a print), the
/// best (length × strength) first within a budget per region (scaled by the level). A region
/// dense with edges (lace, a print; the level's density, [`EDGE_DENSITY_MAX`] by default) gets
/// none, unless `textured(colour)` (hair: its strands).
#[allow(clippy::too_many_arguments)]
fn edge_lines(
    s: &Settings,
    lv: &Level,
    work: &Working,
    seg: &Segmentation,
    allowed: &[bool],
    px_mm: f64,
    min_len_px: &dyn Fn(u16) -> f64,
    textured: &dyn Fn(u16) -> bool,
) -> Vec<(usize, LinePiece)> {
    let (w, h) = (work.w, work.h);
    if w < 3 || h < 3 {
        return Vec::new();
    }
    let sigma = (EDGE_BLUR_MM / px_mm).max(1.0) as f32;
    let l: Vec<f32> = work.lab.iter().map(|c| c.l).collect();
    let l = blur(&l, w, h, sigma);
    let at = |x: usize, y: usize| l[y * w + x];
    let mut gx = vec![0f32; w * h];
    let mut gy = vec![0f32; w * h];
    let mut mag = vec![0f32; w * h];
    for y in 1..h - 1 {
        for x in 1..w - 1 {
            let i = y * w + x;
            gx[i] = (at(x + 1, y - 1) + 2.0 * at(x + 1, y) + at(x + 1, y + 1)
                - at(x - 1, y - 1)
                - 2.0 * at(x - 1, y)
                - at(x - 1, y + 1))
                / 8.0;
            gy[i] = (at(x - 1, y + 1) + 2.0 * at(x, y + 1) + at(x + 1, y + 1)
                - at(x - 1, y - 1)
                - 2.0 * at(x, y - 1)
                - at(x + 1, y - 1))
                / 8.0;
            mag[i] = gx[i].hypot(gy[i]);
        }
    }
    // Interior of the regions: distance to a region boundary.
    let boundary: Vec<bool> = (0..w * h)
        .map(|i| {
            let (x, y) = (i % w, i / w);
            let id = seg.id[i];
            x == 0
                || y == 0
                || x + 1 == w
                || y + 1 == h
                || seg.id[i - 1] != id
                || seg.id[i + 1] != id
                || seg.id[i - w] != id
                || seg.id[i + w] != id
        })
        .collect();
    let dt = crate::distance::edt(&boundary, w, h);
    let inset = (EDGE_INSET_MM / px_mm) as f32;
    let mut cand = vec![false; w * h];
    for y in 1..h - 1 {
        for x in 1..w - 1 {
            let i = y * w + x;
            if mag[i] <= 0.0 || !allowed[i] || dt[i] < inset || seg.regions[seg.id[i] as usize].is_bg() {
                continue;
            }
            // Non-maximum suppression along the gradient (4 directions).
            let a = gy[i].atan2(gx[i]).to_degrees().rem_euclid(180.0);
            let (d1, d2) = match a {
                a if !(22.5..157.5).contains(&a) => (i - 1, i + 1),
                a if a < 67.5 => (i - w - 1, i + w + 1),
                a if a < 112.5 => (i - w, i + w),
                _ => (i - w + 1, i + w - 1),
            };
            cand[i] = mag[i] >= mag[d1] && mag[i] >= mag[d2];
        }
    }
    // Per-region thresholds.
    let min_grad = EDGE_MIN_DL / (sigma * 2.5);
    let nreg = seg.regions.len();
    let mut per: Vec<Vec<f32>> = vec![Vec::new(); nreg];
    for i in (0..w * h).filter(|&i| cand[i]) {
        per[seg.id[i] as usize].push(mag[i]);
    }
    // Edge density: lace and prints have edges everywhere; their interior lines would only be
    // scribbles, so such a region gets none (its boundaries with other parts stay).
    let mut interior = vec![0usize; nreg];
    for i in 0..w * h {
        if allowed[i] && dt[i] >= inset && !seg.regions[seg.id[i] as usize].is_bg() {
            interior[seg.id[i] as usize] += 1;
        }
    }
    let busy: Vec<bool> = (0..nreg)
        .map(|r| {
            let strong = per[r].iter().filter(|&&m| m >= min_grad).count();
            !textured(seg.regions[r].color) && strong as f64 > lv.edge_density_max * interior[r].max(1) as f64
        })
        .collect();
    let high: Vec<f32> = per
        .iter_mut()
        .enumerate()
        .map(|(r, v)| if busy[r] { f32::INFINITY } else { pct(v, EDGE_PCT).max(min_grad) })
        .collect();
    let mut keep = vec![false; w * h];
    let mut stack: Vec<usize> =
        (0..w * h).filter(|&i| cand[i] && mag[i] >= high[seg.id[i] as usize]).collect();
    for &i in &stack {
        keep[i] = true;
    }
    while let Some(i) = stack.pop() {
        let (x, y) = (i % w, i / w);
        let low = 0.5 * high[seg.id[i] as usize];
        for yy in y.saturating_sub(1)..=(y + 1).min(h - 1) {
            for xx in x.saturating_sub(1)..=(x + 1).min(w - 1) {
                let j = yy * w + xx;
                if !keep[j] && cand[j] && seg.id[j] == seg.id[i] && mag[j] >= low {
                    keep[j] = true;
                    stack.push(j);
                }
            }
        }
    }
    // Centre lines; the best first within each region's budget.
    let shortest = (0..nreg).map(|r| min_len_px(seg.regions[r].color)).fold(f64::INFINITY, f64::min);
    let mut pieces: Vec<(u32, f64, f64, LinePiece)> = lines::mask_lines(&keep, w, h, 0.0, shortest)
        .into_iter()
        .filter_map(|p| {
            let (x, y) = p.pts[p.pts.len() / 2];
            let i = (y.floor() as usize).min(h - 1) * w + (x.floor() as usize).min(w - 1);
            let len: f64 = p.pts.windows(2).map(|q| (q[1].0 - q[0].0).hypot(q[1].1 - q[0].1)).sum();
            let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
            for &(x, y) in &p.pts {
                (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
            }
            let extent = (x1 - x0).hypot(y1 - y0);
            let min = min_len_px(seg.regions[seg.id[i] as usize].color);
            if len < min
                || extent < if p.closed { 2.0 * min } else { 0.75 * min }
                || len > MAX_TORTUOSITY * extent * if p.closed { 2.0 } else { 1.0 }
                || turning_deg(&p.pts, p.closed) > MAX_TURN_PER_MM * len * px_mm
            {
                return None;
            }
            let strength: f64 = p
                .pts
                .iter()
                .map(|&(x, y)| {
                    mag[(y.floor() as usize).min(h - 1) * w + (x.floor() as usize).min(w - 1)] as f64
                })
                .sum::<f64>()
                / p.pts.len() as f64;
            let r = seg.id[i];
            (!seg.regions[r as usize].is_bg()).then_some((r, len, len * strength, p))
        })
        .collect();
    pieces.sort_by(|a, b| b.2.total_cmp(&a.2));
    let budget_factor = lerp(0.8, 1.8, s.detail) * lv.line_budget;
    let mut spent = vec![0f64; nreg];
    let mut out = Vec::new();
    for (r, len, _, p) in pieces {
        let budget = budget_factor * (seg.regions[r as usize].area as f64).sqrt();
        if spent[r as usize] + len > budget {
            continue;
        }
        spent[r as usize] += len;
        out.push((seg.regions[r as usize].color as usize, p));
    }
    out
}

/// Total turning (degrees) of a line simplified within 1.5 px (the pixel staircase does not count).
fn turning_deg(pts: &[(f64, f64)], closed: bool) -> f64 {
    let p =
        if closed { crate::trace::simplify_closed(pts, 1.5) } else { crate::trace::simplify_open(pts, 1.5) };
    let n = p.len();
    let count = if closed { n } else { n.saturating_sub(2) };
    (0..count)
        .map(|i| {
            let (a, b, c) = (p[i % n], p[(i + 1) % n], p[(i + 2) % n]);
            let d = (c.1 - b.1).atan2(c.0 - b.0) - (b.1 - a.1).atan2(b.0 - a.0);
            (d + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI
        })
        .map(|d| d.abs().to_degrees())
        .sum()
}

/// Contrasting shade of a region colour for its detail lines.
fn line_shade(c: Lab) -> Lab {
    if c.l < 50.0 {
        Lab::new((c.l + SHADE_UP).min(80.0), c.a, c.b)
    } else {
        Lab::new((c.l - SHADE_DOWN).max(6.0), c.a * 1.2, c.b * 1.2)
    }
}

/// Thread (colour index, `centers` extended as needed) of the detail lines of every colour: its
/// shade, a design colour close to the shade, or — over `max_threads` threads — the colour itself.
pub(crate) fn line_colors(
    centers: &mut Vec<Lab>,
    seg: &Segmentation,
    lines: &[(usize, LinePiece)],
    max_threads: usize,
    chart: Option<&ChartMatcher>,
) -> Vec<usize> {
    let n = centers.len();
    let mut used: BTreeSet<usize> =
        seg.regions.iter().filter(|r| !r.is_bg()).map(|r| r.color as usize).collect();
    let mut out: Vec<usize> = (0..n).collect();
    let with_lines: BTreeSet<usize> = lines.iter().map(|l| l.0).collect();
    for &c in &with_lines {
        let shade = line_shade(centers[c]);
        let reuse = used
            .iter()
            .copied()
            .filter(|&u| u != c && ciede2000(centers[u], shade) < SHADE_REUSE_DE00)
            .min_by(|&a, &b| ciede2000(centers[a], shade).total_cmp(&ciede2000(centers[b], shade)));
        let i = match reuse {
            Some(u) => u,
            None => {
                let mut trial = centers.clone();
                let i = color_index_in(&mut trial, shade, chart);
                if used.contains(&i) || used.len() < max_threads {
                    *centers = trial;
                    i
                } else {
                    c
                }
            }
        };
        used.insert(i);
        out[c] = i;
    }
    out
}

/// `pts` without the length `cut` at each end that lies on one of the points `rims`.
fn trim_at_rims(pts: &[(f64, f64)], rims: &[(f64, f64)], cut: f64) -> Vec<(f64, f64)> {
    let on_rim = |p: (f64, f64)| rims.iter().any(|q| (q.0 - p.0).hypot(q.1 - p.1) <= 2.0);
    let from_start = |pts: &[(f64, f64)]| -> Vec<(f64, f64)> {
        let mut left = cut;
        for k in 1..pts.len() {
            let (a, b) = (pts[k - 1], pts[k]);
            let l = (b.0 - a.0).hypot(b.1 - a.1);
            if l > left {
                let t = left / l;
                let mut out = vec![(a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)];
                out.extend_from_slice(&pts[k..]);
                return out;
            }
            left -= l;
        }
        Vec::new()
    };
    let mut out = pts.to_vec();
    if out.first().is_some_and(|&p| on_rim(p)) {
        out = from_start(&out);
    }
    if out.last().is_some_and(|&p| on_rim(p)) {
        out.reverse();
        out = from_start(&out);
        out.reverse();
    }
    out
}

/// Colours of the accents on the faces, in the order of their threads: the facial hair, then for
/// each pair of glasses its frame and its lenses (clear ones: the frame again).
fn accent_colors<'a>(
    facial_hair: &Option<(Vec<usize>, Lab)>,
    glasses: impl Iterator<Item = &'a Glasses>,
) -> Vec<Lab> {
    let hair = facial_hair.iter().map(|f| f.1);
    hair.chain(glasses.flat_map(|g| [g.color, g.tint.unwrap_or(g.color)])).collect()
}

/// Thread of each accent on the face (facial hair, glasses; index into `centers`, extended as
/// needed) of the given colours, after the regions' and the detail lines' threads (`shade`, from
/// [`line_colors`]): the closest design colour within [`ACCESSORY_MERGE_DE00`] (the accessory
/// rule), else its own colour while under `max_threads`, else the closest design colour. Never
/// the skin's or one close to it (accents on the face must show): a colour that close becomes
/// the skin's line shade.
#[allow(clippy::too_many_arguments)]
fn accent_threads(
    centers: &mut Vec<Lab>,
    seg: &Segmentation,
    parts: &[Part],
    lines: &[(usize, LinePiece)],
    shade: &[usize],
    colors: &[Lab],
    max_threads: usize,
    chart: Option<&ChartMatcher>,
) -> Vec<usize> {
    let regions = || seg.regions.iter().filter(|r| !r.is_bg());
    let mut used: BTreeSet<usize> = regions().map(|r| r.color as usize).collect();
    used.extend(lines.iter().map(|(c, _)| shade[*c]));
    let skin = regions()
        .filter(|r| parts.get(r.color as usize) == Some(&Part::Skin))
        .max_by_key(|r| r.area)
        .map(|r| centers[r.color as usize]);
    let shows = |x: Lab| skin.is_none_or(|s| ciede2000(s, x) >= NEIGHBOUR_MIN_DE00);
    colors
        .iter()
        .map(|&color| {
            let c = match skin {
                Some(s) if !shows(color) => line_shade(s),
                _ => color,
            };
            let closest = |only_showing: bool, centers: &[Lab]| {
                used.iter()
                    .copied()
                    .filter(|&u| !only_showing || shows(centers[u]))
                    .min_by(|&a, &b| ciede2000(centers[a], c).total_cmp(&ciede2000(centers[b], c)))
            };
            let t = match closest(true, centers) {
                Some(u) if ciede2000(centers[u], c) < ACCESSORY_MERGE_DE00 => u,
                _ if used.len() < max_threads => color_index_in(centers, c, chart),
                Some(u) => u,
                None => closest(false, centers).unwrap_or_else(|| color_index_in(centers, c, chart)),
            };
            used.insert(t);
            t
        })
        .collect()
}

/// Sewing depth of a part's colours: clothes first, accessories last.
fn sewing_depth(p: Part) -> f64 {
    p as u8 as f64 * 1e9
}

/// Fill angle per region: one per colour, so all pieces of one colour (the hair on both sides of
/// a face, the skin of arms and hands) look like one fill; touching colours at least 30° apart
/// where possible (greedy, largest colour first), each as close as possible to the preferred angle
/// of its largest region (rows across elongated shapes).
pub(crate) fn fill_angles(seg: &Segmentation, classes: &[Option<RegionClass>], depth: &[f64]) -> Vec<f64> {
    const CANDIDATES: [f64; 6] = [0.0, 30.0, 60.0, 90.0, -60.0, -30.0];
    let diff = |a: f64, b: f64| {
        let d = (a - b).rem_euclid(180.0);
        d.min(180.0 - d)
    };
    let colored = |r: usize| classes[r].is_some() && !seg.regions[r].is_bg();
    let nc = (0..seg.regions.len())
        .filter(|&r| colored(r))
        .map(|r| seg.regions[r].color as usize + 1)
        .max()
        .unwrap_or(0);
    let mut area = vec![0u64; nc];
    let mut largest: Vec<Option<usize>> = vec![None; nc];
    let mut touch: Vec<BTreeSet<usize>> = vec![BTreeSet::new(); nc];
    for r in (0..seg.regions.len()).filter(|&r| colored(r)) {
        let c = seg.regions[r].color as usize;
        area[c] += seg.regions[r].area as u64;
        if largest[c].is_none_or(|l| seg.regions[l].area < seg.regions[r].area) {
            largest[c] = Some(r);
        }
        for &q in seg.adj[r].keys() {
            if colored(q as usize) && seg.regions[q as usize].color as usize != c {
                touch[c].insert(seg.regions[q as usize].color as usize);
            }
        }
    }
    // A grey patch counts with the hair, so it does not turn the rows of the face.
    let hair: Vec<usize> = (0..nc).filter(|&c| depth.get(c) == Some(&sewing_depth(Part::Hair))).collect();
    if let [first, patches @ ..] = hair.as_slice() {
        area[*first] += patches.iter().map(|&c| area[c]).sum::<u64>();
    }
    let mut order: Vec<usize> = (0..nc).filter(|&c| largest[c].is_some()).collect();
    order.sort_by_key(|&c| (std::cmp::Reverse(area[c]), c));
    let mut angle: Vec<Option<f64>> = vec![None; nc];
    for (k, &c) in order.iter().enumerate() {
        let rc = largest[c].and_then(|r| classes[r].as_ref()).expect("classified");
        // Roundish shapes: alternate between the diagonals and the axes in size order.
        let preferred =
            if rc.axis_ratio >= 1.5 { rc.fill_angle_deg } else { [45.0, -45.0, 15.0, -15.0][k % 4] };
        let nb: Vec<f64> = touch[c].iter().filter_map(|&q| angle[q]).collect();
        let sep_pref = nb.iter().map(|&b| diff(preferred, b)).fold(90.0, f64::min);
        let best = CANDIDATES
            .iter()
            .map(|&a| {
                let sep = nb.iter().map(|&b| diff(a, b)).fold(90.0, f64::min).min(30.0);
                (sep, -diff(a, preferred), a)
            })
            .max_by(|x, y| x.0.total_cmp(&y.0).then(x.1.total_cmp(&y.1)))
            .map_or(preferred, |x| x.2);
        angle[c] = Some(if sep_pref >= 30.0 { preferred } else { best });
    }
    (0..seg.regions.len())
        .map(|r| angle.get(seg.regions[r].color as usize).copied().flatten().unwrap_or(45.0))
        .collect()
}

/// Classification thresholds of the portrait: satin columns only for narrow strips (straps,
/// belts); arms and legs are tatami.
pub(crate) fn class_params() -> ClassParams {
    ClassParams { satin_typ_max_mm: 3.5, satin_max_mm: 5.0, ..ClassParams::default() }
}

/// Objects of an analysed portrait: regions in sewing order, then the detail lines (and the
/// contour with `outlines`), centred on the origin, `width_mm` wide or `height_mm` tall.
pub(crate) fn objects(
    s: &Settings,
    a: Analysis,
    chart: Option<&ChartMatcher>,
    outlines_only: bool,
) -> Result<(Vec<Object>, Vec<Thread>)> {
    let Analysis { seg, mut centers, parts, lines, glasses, facial_hair } = a;
    let (w, h) = (seg.w, seg.h);
    let (mut bx0, mut by0, mut bx1, mut by1) = (usize::MAX, usize::MAX, 0, 0);
    for r in seg.regions.iter().filter(|r| !r.is_bg()) {
        bx0 = bx0.min(r.x0);
        by0 = by0.min(r.y0);
        bx1 = bx1.max(r.x1);
        by1 = by1.max(r.y1);
    }
    if bx0 >= bx1 {
        return Err(no_person());
    }
    let px_mm = match s.height_mm {
        Some(hm) => hm / (by1 - by0) as f64,
        None => s.width_mm / (bx1 - bx0) as f64,
    };
    let (cx, cy) = ((bx0 + bx1) as f64 / 2.0, (by0 + by1) as f64 / 2.0);
    let to_mm = |p: &(f64, f64)| Point::new((p.0 - cx) * px_mm, (p.1 - cy) * px_mm);
    let mut classes = classify::classify(&seg, px_mm, &class_params());
    // Satin columns are for narrow garment strips (straps, belts); skin and hair are tatami.
    for (r, c) in classes.classes.iter_mut().enumerate() {
        if let Some(c) = c
            && c.class == classify::Class::Satin
            && matches!(parts.get(seg.regions[r].color as usize), Some(Part::Skin | Part::Hair))
        {
            c.class = classify::Class::Fill;
        }
    }
    if outlines_only {
        let objects = guide_objects(s, &seg, &classes, None, &mut centers, chart, px_mm, &to_mm);
        if objects.is_empty() {
            return Err(no_content());
        }
        return Ok(assign_threads(objects, &centers, chart));
    }
    let depth: Vec<f64> = parts.iter().map(|&p| sewing_depth(p)).collect();
    let mut objects = build_objects(s, &seg, &classes, &centers, px_mm, &to_mm, &[], Some(&depth));
    let vec = Vectorize {
        tol_px: (s.tolerance_mm() / px_mm).max(0.8),
        corner_deg: s.corner_deg(),
        smooth_iterations: s.smooth_iterations(),
        frame: (w as f64, h as f64),
    };
    let max_threads = if s.auto_colors { AUTO_THREADS } else { s.k + 1 };
    let shade = line_colors(&mut centers, &seg, &lines, max_threads, chart);
    let mut line_objects: Vec<Object> = lines
        .iter()
        .filter_map(|(c, p)| {
            let t = shade[*c];
            let run = RunParams {
                length: curve_run_length(&p.pts, p.closed, px_mm, DETAIL_RUN_MM),
                repeats: 1,
                ..Default::default()
            };
            let name = format!("{} detail line", color::color_name(centers[t]));
            piece_object(p, StitchKind::Run(run), &vec, &to_mm, t, name)
        })
        .collect();
    // Glasses on top of the face: wire frames a triple run, thick ones a narrow satin; smooth
    // paths through their points (no tracing: they are clean curves).
    let glasses: Vec<Glasses> = glasses.into_iter().filter(|g| g.sewn(px_mm)).collect();
    let colors = accent_colors(&facial_hair, glasses.iter());
    let accents = accent_threads(&mut centers, &seg, &parts, &lines, &shade, &colors, max_threads, chart);
    let (hair_thread, frame_threads) = accents.split_at(usize::from(facial_hair.is_some()));
    let frame_threads = frame_threads.as_chunks::<2>().0;
    // Small facial hair and dark lenses on top of the skin: their own little regions, stitched
    // like the others.
    let mut labels = vec![BG; w * h];
    if let (Some((px, _)), Some(&t)) = (&facial_hair, hair_thread.first()) {
        px.iter().for_each(|&i| labels[i] = t as u16);
    }
    for (g, t) in glasses.iter().zip(frame_threads).filter(|(g, _)| g.tint.is_some()) {
        for p in g.pieces.iter().filter(|p| p.closed) {
            paint_area(w, h, &p.pts, |i| labels[i] = t[1] as u16);
        }
    }
    if labels.iter().any(|&l| l != BG) {
        let accent = segment::segment(&labels, w, h);
        let accent_classes = classify::classify(&accent, px_mm, &class_params());
        objects.extend(build_objects(s, &accent, &accent_classes, &centers, px_mm, &to_mm, &[], None));
    }
    for (g, &[t, _]) in glasses.iter().zip(frame_threads) {
        let name = format!("{} glasses", color::color_name(centers[t]));
        let satin = g.satin_mm(px_mm);
        let rims: Vec<(f64, f64)> =
            g.pieces.iter().filter(|p| p.closed).flat_map(|p| p.pts.iter().copied()).collect();
        for p in &g.pieces {
            let stitch = match satin {
                Some(width) => StitchKind::Satin(SatinParams {
                    width,
                    centre_line: true,
                    pull_comp: 0.0,
                    ..SatinParams::default()
                }),
                None => {
                    let length = curve_run_length(&p.pts, p.closed, px_mm, GLASSES_RUN_MM);
                    StitchKind::Run(RunParams { length, repeats: 3, ..Default::default() })
                }
            };
            let every = if p.closed { (p.pts.len() / GLASSES_RIM_NODES).max(1) } else { 1 };
            // A satin bridge or arm stops at the rim's satin edge instead of piling onto it.
            let trimmed = match satin {
                Some(width) if !p.closed => trim_at_rims(&p.pts, &rims, 0.5 * width / px_mm),
                _ => p.pts.clone(),
            };
            // A short arm left after the trim would be a blob.
            let length: f64 = trimmed.windows(2).map(|q| (q[1].0 - q[0].0).hypot(q[1].1 - q[0].1)).sum();
            if trimmed.len() < 2
                || !p.closed && length * px_mm < satin.map_or(0.0, |w| 1.5 * w).max(GLASSES_PIECE_MIN_MM)
            {
                continue;
            }
            let pts: Vec<Point> = trimmed.iter().step_by(every).map(&to_mm).collect();
            let path = Path { subpaths: vec![crate::trace::smooth_nodes(&pts, p.closed, 180.0, &[])] };
            line_objects.push(Object::new(Shape::Path { path }, stitch, t).with_name(name.clone()));
        }
    }
    if s.outlines {
        let contour =
            s.outline_color.map(color::rgb8_to_lab).unwrap_or(color::rgb8_to_lab(crate::CONTOUR_RGB));
        let ci = color_index_in(&mut centers, contour, chart);
        line_objects.extend(contour_objects(s, &seg, &classes, &centers, ci, None, px_mm, &vec, &to_mm));
    }
    let start = objects.last().and_then(|o| object_points(o).last().copied());
    let last_thread = objects.last().map(|o| o.thread);
    objects.extend(chain_line_objects(line_objects, last_thread, start));
    for o in objects.iter_mut().filter(|o| matches!(o.stitch, StitchKind::Fill(_))) {
        o.skip_hidden_edge_run = Some(true);
    }
    // Everything on the facial hair's or the glasses' thread ends with a trim: no short
    // connecting stitch runs over the face onto them (the hair often ends a few millimetres away).
    for o in objects.iter_mut().filter(|o| accents.contains(&o.thread)) {
        o.connector = Connector::Trim;
    }
    Ok(assign_threads(objects, &centers, chart))
}

pub(crate) fn no_person() -> kasnak_core::Error {
    kasnak_core::Error::Invalid("no person found in the photo (Portrait style)".into())
}

#[cfg(feature = "portrait-model")]
pub(crate) use with_model::*;

/// The model half: segmentation of the photo, crop, upsampling, preview.
#[cfg(feature = "portrait-model")]
mod with_model {
    use super::*;
    use crate::portrait_model::{self, CLASSES, SIDE};
    use crate::preview::{PREVIEW_MAX_PIXELS, PREVIEW_MAX_SIDE, encode_png};
    use crate::raster::{Decoded, PxRect, box_reduce, resample};
    use crate::{Adjust, ColorPreview, prepare};
    use std::sync::{Arc, Mutex};

    /// A person-mask component smaller than this share of the largest is a speck, not a person.
    /// Joint bilateral upsampling: spatial σ (model pixels) and colour σ (ΔE76).
    const JBU_SIGMA_S: f32 = 1.0;
    const JBU_SIGMA_R: f32 = 10.0;

    /// The model's view of one source rectangle.
    pub(crate) struct Grid {
        /// The source rectangle (stretched to `SIDE × SIDE`).
        pub rect: PxRect,
        pub probs: Vec<[f32; CLASSES]>,
        /// The model input in CIELAB (the upsampling guide).
        pub lab: Vec<Lab>,
    }

    /// Model results of the last few inputs (the live preview and auto-digitize of one photo).
    static CACHE: Mutex<Vec<(u64, Arc<Grid>)>> = Mutex::new(Vec::new());

    /// Run the model on `rect` of `img` (cached on the model input).
    fn grid(img: &Decoded, rect: PxRect) -> Result<Arc<Grid>> {
        model_grid(img, rect, true)
    }

    fn model_grid(img: &Decoded, rect: PxRect, cached: bool) -> Result<Arc<Grid>> {
        let f = (rect.width().max(rect.height()) / (2 * SIDE)).max(1);
        let r = resample(&box_reduce(img, rect, f), SIDE, SIDE);
        // Transparent pixels show white (a cut-out is background anyway).
        let rgb: Vec<[f32; 3]> = (0..SIDE * SIDE)
            .map(|i| {
                let (c, a) = r.straight(i);
                c.map(|v| (v * a + 255.0 * (1.0 - a)) / 255.0)
            })
            .collect();
        let mut key = 0xcbf2_9ce4_8422_2325u64;
        for v in rgb.iter().flatten() {
            key = (key ^ v.to_bits() as u64).wrapping_mul(0x0100_0000_01b3);
        }
        if cached
            && let Some(g) =
                CACHE.lock().ok().and_then(|c| c.iter().find(|e| e.0 == key).map(|e| e.1.clone()))
        {
            return Ok(g);
        }
        let mut probs = portrait_model::run(&rgb)?;
        for (i, p) in probs.iter_mut().enumerate() {
            if r.px[i][3] < 0.5 {
                *p = [1.0, 0.0, 0.0, 0.0, 0.0, 0.0];
            }
        }
        let lab = rgb.iter().map(|c| color::rgb_to_lab(c[0] * 255.0, c[1] * 255.0, c[2] * 255.0)).collect();
        let g = Arc::new(Grid { rect, probs, lab });
        if cached && let Ok(mut c) = CACHE.lock() {
            c.insert(0, (key, g.clone()));
            c.truncate(3);
        }
        Ok(g)
    }

    /// The people's bounding box in source pixels (with a margin), from the grid of the whole
    /// photo: the person-mask components [`keep_person`] keeps.
    fn people_box(img: &Decoded, g: &Grid) -> Result<PxRect> {
        let person: Vec<bool> = g.probs.iter().map(|p| p[0] < 0.5).collect();
        let mut seen = vec![false; SIDE * SIDE];
        let mut comps: Vec<(usize, [usize; 4], bool)> = Vec::new();
        for start in 0..SIDE * SIDE {
            if seen[start] || !person[start] {
                continue;
            }
            let mut stack = vec![start];
            seen[start] = true;
            let (mut n, mut b) = (0, [usize::MAX, usize::MAX, 0, 0]);
            while let Some(i) = stack.pop() {
                n += 1;
                let (x, y) = (i % SIDE, i / SIDE);
                b = [b[0].min(x), b[1].min(y), b[2].max(x + 1), b[3].max(y + 1)];
                for yy in y.saturating_sub(1)..=(y + 1).min(SIDE - 1) {
                    for xx in x.saturating_sub(1)..=(x + 1).min(SIDE - 1) {
                        let j = yy * SIDE + xx;
                        if person[j] && !seen[j] {
                            seen[j] = true;
                            stack.push(j);
                        }
                    }
                }
            }
            comps.push((n, b, b[0] == 0 || b[1] == 0 || b[2] == SIDE));
        }
        let largest = comps.iter().map(|c| c.0).max().unwrap_or(0);
        let mut b = [usize::MAX, usize::MAX, 0, 0];
        for (_, cb, _) in comps.iter().filter(|c| c.0 >= 12 && keep_person(c.0, largest, c.2)) {
            b = [b[0].min(cb[0]), b[1].min(cb[1]), b[2].max(cb[2]), b[3].max(cb[3])];
        }
        if b[0] >= b[2] {
            return Err(no_person());
        }
        let (sx, sy) = (g.rect.width() as f64 / SIDE as f64, g.rect.height() as f64 / SIDE as f64);
        let (x0, y0) = (g.rect.x0 as f64 + b[0] as f64 * sx, g.rect.y0 as f64 + b[1] as f64 * sy);
        let (x1, y1) = (g.rect.x0 as f64 + b[2] as f64 * sx, g.rect.y0 as f64 + b[3] as f64 * sy);
        let m = 0.03 * (x1 - x0).max(y1 - y0);
        Ok(PxRect {
            x0: (x0 - m).max(0.0) as usize,
            y0: (y0 - m).max(0.0) as usize,
            x1: ((x1 + m).ceil() as usize).min(img.width),
            y1: ((y1 + m).ceil() as usize).min(img.height),
        })
    }

    /// Class per working pixel by joint bilateral upsampling of the grid's probabilities,
    /// guided by the working colours. `scale`: working pixels per source pixel; `origin`: the
    /// working image's top-left corner in source pixels.
    fn upsample(work: &Working, g: &Grid, origin: (f64, f64), scale: (f64, f64)) -> Vec<u8> {
        let (w, h) = (work.w, work.h);
        let (gw, gh) = (g.rect.width() as f64 / SIDE as f64, g.rect.height() as f64 / SIDE as f64);
        let (ks, kr) = (-0.5 / (JBU_SIGMA_S * JBU_SIGMA_S), -0.5 / (JBU_SIGMA_R * JBU_SIGMA_R));
        let mut out = vec![C_BG; w * h];
        for y in 0..h {
            let v = ((origin.1 + (y as f64 + 0.5) / scale.1 - g.rect.y0 as f64) / gh - 0.5) as f32;
            for x in 0..w {
                let i = y * w + x;
                if !work.opaque[i] {
                    continue;
                }
                let u = ((origin.0 + (x as f64 + 0.5) / scale.0 - g.rect.x0 as f64) / gw - 0.5) as f32;
                let (iu, iv) = (u.floor() as isize, v.floor() as isize);
                let mut acc = [0f32; CLASSES];
                let mut total = 0f32;
                for gy in (iv - 1).max(0)..=(iv + 2).min(SIDE as isize - 1) {
                    for gx in (iu - 1).max(0)..=(iu + 2).min(SIDE as isize - 1) {
                        let k = gy as usize * SIDE + gx as usize;
                        let ds2 = (gx as f32 - u).powi(2) + (gy as f32 - v).powi(2);
                        let wgt = (ks * ds2 + kr * work.lab[i].dist2(g.lab[k])).exp().max(1e-12);
                        for (a, p) in acc.iter_mut().zip(&g.probs[k]) {
                            *a += wgt * p;
                        }
                        total += wgt;
                    }
                }
                if total > 0.0 {
                    out[i] = (0..CLASSES).max_by(|&a, &b| acc[a].total_cmp(&acc[b])).unwrap_or(0) as u8;
                }
            }
        }
        out
    }

    /// The photo around a working-image rectangle (working pixels; `bbox` and `sc`: the working
    /// image's source rectangle and working pixels per source pixel), reduced so a face of
    /// `face_w` working pixels is at most twice [`glasses::FACE_PX`] wide; `None` for a face too
    /// small in the photo.
    fn photo_crop(img: &Decoded, bbox: PxRect, sc: (f64, f64), r: [f64; 4], face_w: f64) -> Option<Crop> {
        let face_src = face_w / sc.0;
        if face_src < glasses::MIN_FACE_PX {
            return None;
        }
        let f = ((face_src / glasses::FACE_PX).floor() as usize).max(1);
        let src =
            |v: f64, o: usize, s: f64, max: usize| ((o as f64 + v / s).round().max(0.0) as usize).min(max);
        let rect = PxRect {
            x0: src(r[0], bbox.x0, sc.0, img.width),
            y0: src(r[1], bbox.y0, sc.1, img.height),
            x1: src(r[2], bbox.x0, sc.0, img.width),
            y1: src(r[3], bbox.y0, sc.1, img.height),
        };
        if rect.width() < 8 || rect.height() < 8 {
            return None;
        }
        let px = box_reduce(img, rect, f);
        let lab = (0..px.w * px.h)
            .map(|i| {
                let (c, a) = px.straight(i);
                let c = c.map(|v| v * a + 255.0 * (1.0 - a));
                color::rgb_to_lab(c[0], c[1], c[2])
            })
            .collect();
        Some(Crop {
            w: px.w,
            h: px.h,
            lab,
            origin: ((rect.x0 - bbox.x0) as f64 * sc.0, (rect.y0 - bbox.y0) as f64 * sc.1),
            step: (f as f64 * sc.0, f as f64 * sc.1),
        })
    }

    /// The working image, its classes, the estimated pixel size, and the working image's source
    /// rectangle and scale (working pixels per source pixel).
    type Prepared = (Working, Vec<u8>, f64, PxRect, (f64, f64));

    /// Segmentation, crop and working image of a photo; `max_px` limits the working image
    /// (the preview).
    fn prepare_portrait(
        img: &Decoded,
        s: &Settings,
        adjust: Option<&Adjust>,
        max_px: Option<(usize, usize)>,
    ) -> Result<Prepared> {
        let full = PxRect { x0: 0, y0: 0, x1: img.width, y1: img.height };
        let whole = grid(img, full)?;
        let bbox = people_box(img, &whole)?;
        // People filling less than about half the photo: a second, closer look.
        let area = |r: &PxRect| r.width() as f64 * r.height() as f64;
        let g = if area(&bbox) < 0.45 * area(&full) { grid(img, bbox)? } else { whole };
        let (bw, bh) = (bbox.width().max(1) as f64, bbox.height().max(1) as f64);
        let aspect = bh / bw;
        let long_mm = match s.height_mm {
            Some(hm) => hm * (1.0 / aspect).max(1.0),
            None => s.width_mm * aspect.max(1.0),
        };
        let long_src = bw.max(bh);
        let mut target = (long_mm / s.px_target_mm())
            .clamp(prepare::MIN_WORK_SIDE, s.max_side())
            .min(long_src * prepare::MAX_UPSCALE);
        if let Some((side, pixels)) = max_px {
            target = target.min(side as f64).min((pixels as f64 / (bw * bh)).sqrt() * long_src);
        }
        let scale = target / long_src;
        let (work, _) = prepare::build_working_region(img, bbox, scale, None, adjust)?;
        let sc = (work.w as f64 / bw, work.h as f64 / bh);
        let mut cls = upsample(&work, &g, (bbox.x0 as f64, bbox.y0 as f64), sc);
        drop_strays(&mut cls, work.w, work.h, [bbox.x0 == 0, bbox.y0 == 0, bbox.x1 == img.width]);
        let px_mm = long_mm / (work.w.max(work.h) as f64);
        Ok((work, cls, px_mm, bbox, sc))
    }

    /// Portrait auto-digitize of a decoded (cropped) photo.
    pub(crate) fn auto_digitize(
        img: &Decoded,
        s: &Settings,
        adjust: Option<&Adjust>,
        chart: Option<&ChartMatcher>,
        outlines_only: bool,
    ) -> Result<(Vec<Object>, Vec<Thread>)> {
        let (work, cls, px_mm, bbox, sc) = prepare_portrait(img, s, adjust, None)?;
        let a = analyze(s, &work, cls, px_mm, chart, &|r, fw| photo_crop(img, bbox, sc, r, fw))?;
        drop(work);
        objects(s, a, chart, outlines_only)
    }

    /// Live preview of the portrait: every region in its colour, detail lines in their shade.
    pub(crate) fn preview(
        img: &Decoded,
        s: &Settings,
        adjust: Option<&Adjust>,
        chart: Option<&ChartMatcher>,
    ) -> Result<ColorPreview> {
        let (work, cls, px_mm, bbox, sc) =
            prepare_portrait(img, s, adjust, Some((PREVIEW_MAX_SIDE, PREVIEW_MAX_PIXELS)))?;
        let a = analyze(s, &work, cls, px_mm, chart, &|r, fw| photo_crop(img, bbox, sc, r, fw))?;
        let (w, h) = (work.w, work.h);
        drop(work);
        let mut centers = a.centers.clone();
        let max_threads = if s.auto_colors { AUTO_THREADS } else { s.k + 1 };
        let shade = line_colors(&mut centers, &a.seg, &a.lines, max_threads, chart);
        let mut color_at: Vec<Option<usize>> = a
            .seg
            .id
            .iter()
            .map(|&r| {
                let r = &a.seg.regions[r as usize];
                (!r.is_bg()).then_some(r.color as usize)
            })
            .collect();
        for (c, p) in &a.lines {
            for q in p.pts.windows(2) {
                let steps = ((q[1].0 - q[0].0).hypot(q[1].1 - q[0].1).ceil() as usize).max(1);
                for k in 0..=steps {
                    let t = k as f64 / steps as f64;
                    let (x, y) = (q[0].0 + (q[1].0 - q[0].0) * t, q[0].1 + (q[1].1 - q[0].1) * t);
                    let i = (y.floor() as usize).min(h - 1) * w + (x.floor() as usize).min(w - 1);
                    color_at[i] = Some(shade[*c]);
                }
            }
        }
        let glasses: Vec<&Glasses> = a.glasses.iter().filter(|g| g.sewn(px_mm)).collect();
        let colors = accent_colors(&a.facial_hair, glasses.iter().copied());
        let accents =
            accent_threads(&mut centers, &a.seg, &a.parts, &a.lines, &shade, &colors, max_threads, chart);
        let (hair_thread, frames) = accents.split_at(usize::from(a.facial_hair.is_some()));
        if let (Some((px, _)), Some(&t)) = (&a.facial_hair, hair_thread.first()) {
            for &i in px {
                color_at[i] = Some(t);
            }
        }
        for (g, &[t, lens]) in glasses.iter().zip(frames.as_chunks::<2>().0) {
            let r = 0.5 * g.satin_mm(px_mm).unwrap_or(GLASSES_WIRE_MM) / px_mm;
            for p in g.pieces.iter().filter(|p| p.closed && g.tint.is_some()) {
                paint_area(w, h, &p.pts, |i| color_at[i] = Some(lens));
            }
            for p in &g.pieces {
                paint_line(w, h, &p.pts, p.closed, r, |i| color_at[i] = Some(t));
            }
        }
        let mut rgba = vec![0u8; w * h * 4];
        let mut count = vec![0usize; centers.len()];
        for (px, c) in rgba.as_chunks_mut::<4>().0.iter_mut().zip(&color_at) {
            let Some(c) = *c else { continue };
            let rgb = color::lab_to_rgb(centers[c]);
            px.copy_from_slice(&[rgb.r, rgb.g, rgb.b, 255]);
            count[c] += 1;
        }
        let mut order: Vec<usize> = (0..centers.len()).filter(|&c| count[c] > 0).collect();
        if order.is_empty() {
            return Err(no_person());
        }
        order.sort_by_key(|&c| (std::cmp::Reverse(count[c]), c));
        let palette = order.iter().map(|&c| color::lab_to_rgb(centers[c]).to_hex()).collect();
        let thread_names = match chart {
            Some(m) => order.iter().map(|&c| m.threads[m.nearest(centers[c])].name.clone()).collect(),
            None => Vec::new(),
        };
        Ok(ColorPreview {
            png: encode_png(&rgba, w, h)?,
            width_px: w as u32,
            height_px: h as u32,
            palette,
            thread_names,
        })
    }

    /// Model classes of a photo on the 256 × 256 grid (the whole photo, stretched; never cached).
    pub(crate) fn classes_of(img: &Decoded) -> Result<Vec<u8>> {
        let full = PxRect { x0: 0, y0: 0, x1: img.width, y1: img.height };
        let g = model_grid(img, full, false)?;
        Ok(g.probs
            .iter()
            .map(|p| (0..CLASSES).max_by(|&a, &b| p[a].total_cmp(&p[b])).unwrap_or(0) as u8)
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AutoDigitizeOptions, DigitizeStyle};

    const W: usize = 240;
    const H: usize = 320;

    fn settings() -> Settings {
        level_settings(3)
    }

    fn level_settings(level: u8) -> Settings {
        Settings::new(&AutoDigitizeOptions {
            style: DigitizeStyle::Portrait,
            width_mm: 60.0,
            max_colors: 0,
            portrait_detail: Some(level),
            ..Default::default()
        })
        .unwrap()
    }

    /// The working image itself as the photo around a rectangle.
    fn work_crop(work: &Working) -> impl Fn([f64; 4], f64) -> Option<Crop> + '_ {
        move |r, _| {
            let (x0, y0) = (r[0].floor().max(0.0) as usize, r[1].floor().max(0.0) as usize);
            let (x1, y1) = ((r[2].ceil() as usize).min(work.w), (r[3].ceil() as usize).min(work.h));
            (x1 > x0 && y1 > y0).then(|| Crop {
                w: x1 - x0,
                h: y1 - y0,
                lab: (y0..y1).flat_map(|y| (x0..x1).map(move |x| work.lab[y * work.w + x])).collect(),
                origin: (x0 as f64, y0 as f64),
                step: (1.0, 1.0),
            })
        }
    }

    /// A synthetic photo and its class map: dark hair over a face (two "eyes" the model called
    /// hair), neck, a black shirt with a lighter fold, blue trousers, an arm across the body.
    fn scene() -> (Working, Vec<u8>) {
        let mut lab = vec![Lab::new(90.0, 0.0, 0.0); W * H];
        let mut cls = vec![C_BG; W * H];
        let mut put = |x: usize, y: usize, c: u8, l: Lab| {
            cls[y * W + x] = c;
            lab[y * W + x] = l;
        };
        let hair = Lab::new(22.0, 8.0, 12.0);
        let skin = Lab::new(72.0, 14.0, 18.0);
        let ell = |x: usize, y: usize, cx: f64, cy: f64, rx: f64, ry: f64| {
            ((x as f64 - cx) / rx).powi(2) + ((y as f64 - cy) / ry).powi(2) <= 1.0
        };
        for y in 0..H {
            for x in 0..W {
                if (60..180).contains(&x) && (130..250).contains(&y) {
                    let fold = (118..122).contains(&x) && (150..240).contains(&y);
                    put(x, y, C_CLOTHES, Lab::new(if fold { 34.0 } else { 12.0 }, 0.0, 0.0));
                }
                if (60..180).contains(&x) && (250..310).contains(&y) {
                    put(x, y, C_CLOTHES, Lab::new(38.0, 2.0, -32.0));
                }
                if (108..132).contains(&x) && (110..135).contains(&y) {
                    put(x, y, C_BODY, skin);
                }
                if ell(x, y, 120.0, 60.0, 42.0, 36.0) {
                    put(x, y, C_HAIR, hair);
                }
                if ell(x, y, 120.0, 88.0, 28.0, 30.0) {
                    let eye = ell(x, y, 110.0, 82.0, 3.0, 2.0) || ell(x, y, 130.0, 82.0, 3.0, 2.0);
                    put(x, y, if eye { C_HAIR } else { C_FACE }, if eye { hair } else { skin });
                }
                // An arm across the shirt.
                let d = (y as f64 - (225.0 - 0.2 * (x as f64 - 60.0))).abs();
                if (60..175).contains(&x) && d < 9.0 {
                    put(x, y, C_BODY, skin);
                }
            }
        }
        let n = W * H;
        let work =
            Working { w: W, h: H, lab, opaque: vec![true; n], fg: vec![true; n], bg: None, upscale: 1.0 };
        (work, cls)
    }

    #[test]
    fn regions_order_lines_and_angles() {
        let s = settings();
        let (work, cls) = scene();
        let px_mm = 60.0 / 120.0;
        let a = analyze(&s, &work, cls, px_mm, None, &work_crop(&work)).unwrap();
        // Hair, skin, black shirt, blue trousers.
        let used: BTreeSet<u16> = a.seg.regions.iter().filter(|r| !r.is_bg()).map(|r| r.color).collect();
        assert_eq!(used.len(), 4, "{:?}", a.centers);
        // The eyes were filled: nothing but skin inside the face.
        for (x, y) in [(110, 82), (130, 82)] {
            let r = &a.seg.regions[a.seg.id[y * W + x] as usize];
            assert_eq!(a.parts[r.color as usize], Part::Skin);
        }
        // The fold became a detail line inside the shirt, none in the face.
        assert!(!a.lines.is_empty());
        for (_, p) in &a.lines {
            for &(x, y) in &p.pts {
                assert!(
                    !(92.0..148.0).contains(&x) || !(58.0..118.0).contains(&y),
                    "line in the face at {x},{y}"
                );
            }
        }
        assert!(a.lines.iter().any(|(_, p)| p.pts.iter().all(|&(x, _)| (110.0..130.0).contains(&x))));

        let (objects, threads) = objects(&s, a, None, false).unwrap();
        assert!(threads.len() <= AUTO_THREADS, "{threads:?}");
        let first = |pred: &dyn Fn(&Object) -> bool| objects.iter().position(pred).unwrap();
        let fills: Vec<&Object> =
            objects.iter().filter(|o| matches!(o.stitch, StitchKind::Fill(_))).collect();
        assert!(fills.len() >= 4);
        // Clothes before skin before hair; detail lines last.
        let skin_rgb = |o: &Object| threads[o.thread].color.r > 150;
        let hair_at = first(&|o| matches!(o.stitch, StitchKind::Fill(_)) && o.name.contains("Brown"));
        let skin_at = first(&|o| matches!(o.stitch, StitchKind::Fill(_)) && skin_rgb(o));
        let shirt_at = first(&|o| matches!(o.stitch, StitchKind::Fill(_)) && o.name.contains("Black"));
        assert!(shirt_at < skin_at && skin_at < hair_at, "{shirt_at} {skin_at} {hair_at}");
        let runs: Vec<usize> =
            (0..objects.len()).filter(|&i| matches!(objects[i].stitch, StitchKind::Run(_))).collect();
        assert!(!runs.is_empty() && runs.iter().all(|&i| i > hair_at));
        // Every fill its own angle where they touch: not one design-wide angle.
        let angles: BTreeSet<i64> = fills
            .iter()
            .filter_map(|o| match &o.stitch {
                StitchKind::Fill(f) => Some(f.angle_deg.round() as i64),
                _ => None,
            })
            .collect();
        assert!(angles.len() >= 2, "{angles:?}");
    }

    #[test]
    fn face_holes_fill_but_a_beard_stays() {
        let (w, h) = (40, 40);
        let mut cls = vec![C_BG; w * h];
        for y in 5..35 {
            for x in 5..35 {
                cls[y * w + x] = if y < 25 { C_FACE } else { C_BODY };
            }
        }
        cls[10 * w + 12] = C_HAIR; // eye
        cls[10 * w + 13] = C_OTHER;
        for y in 20..30 {
            for x in 15..25 {
                cls[y * w + x] = C_HAIR; // beard: face above, neck below
            }
        }
        fill_skin_holes(&mut cls, w, h, 4);
        assert_eq!(cls[10 * w + 12], C_FACE);
        assert_eq!(cls[10 * w + 13], C_FACE);
        assert_eq!(cls[25 * w + 20], C_HAIR);
    }

    #[test]
    fn neighbours_are_pushed_apart_and_colors_capped() {
        let labels: Vec<u16> = (0..20 * 10).map(|i| if i % 20 < 10 { 0 } else { 1 }).collect();
        let seg = segment::segment(&labels, 20, 10);
        let mut c = vec![Lab::new(14.0, 0.0, 0.0), Lab::new(18.0, 2.0, 2.0)];
        push_contrast(&mut c, &[Part::Hair, Part::Clothes], &seg);
        assert!(ciede2000(c[0], c[1]) >= NEIGHBOUR_MIN_DE00, "{c:?}");
        assert!(c[0].l < 14.0 && c[1].l > 18.0);

        let mut c = vec![
            Lab::new(20.0, 0.0, 0.0),
            Lab::new(21.0, 0.0, 0.0),
            Lab::new(70.0, 20.0, 20.0),
            Lab::new(50.0, 60.0, 50.0),
        ];
        let to = merge_colors(&mut c, &[Part::Clothes; 4], &[true; 4], 2, None);
        assert_eq!(to[1], 0);
        let alive: BTreeSet<usize> = to.iter().copied().collect();
        assert_eq!(alive.len(), 2, "{to:?}");
    }

    #[test]
    fn a_shirt_of_the_skins_colour_never_becomes_skin() {
        let skin = Lab::new(70.0, 14.0, 18.0);
        let parts = [Part::Skin, Part::Clothes, Part::Clothes];
        let labels: Vec<u16> = (0..30 * 10).map(|i| (i % 30 / 10) as u16).collect();
        let seg = segment::segment(&labels, 30, 10);
        let mut c = vec![skin, Lab::new(71.0, 13.0, 17.0), Lab::new(30.0, 0.0, -20.0)];
        push_contrast(&mut c, &parts, &seg);
        assert_eq!(c[0].l, skin.l, "the shirt moves, not the skin");
        assert!(ciede2000(c[0], c[1]) >= SKIN_MIN_DE00, "{c:?}");

        // Over the cap the garments join each other before one joins the skin.
        let mut c = vec![skin, Lab::new(71.0, 13.0, 17.0), Lab::new(30.0, 0.0, -20.0)];
        assert_eq!(merge_colors(&mut c, &parts, &[true; 3], 2, None), [0, 1, 1]);
        // On a chart the shirt gets a thread of its own.
        let chart = ChartMatcher::from_id(Some("brother-pec")).unwrap();
        let mut c = vec![skin, Lab::new(71.0, 13.0, 17.0), Lab::new(30.0, 0.0, -20.0)];
        let to = merge_colors(&mut c, &parts, &[true; 3], 6, chart.as_ref());
        assert_eq!(to, [0, 1, 2]);
    }

    #[test]
    fn prints_belong_to_the_shirt_hands_and_bags_do_not() {
        let (w, h) = (100, 60);
        let (navy, beige) = (Lab::new(25.0, 2.0, -20.0), Lab::new(70.0, 14.0, 18.0));
        let (mut cls, mut lab) = (vec![C_BG; w * h], vec![Lab::new(92.0, 0.0, 0.0); w * h]);
        let mut put = |x: std::ops::Range<usize>, y: std::ops::Range<usize>, c: u8, l: Lab| {
            for i in y.flat_map(|y| x.clone().map(move |x| y * w + x)) {
                (cls[i], lab[i]) = (c, l);
            }
        };
        put(10..80, 5..55, C_CLOTHES, navy);
        put(15..25, 10..20, C_OTHER, beige); // a badge with a hole
        put(18..20, 14..16, C_BG, beige);
        put(30..50, 10..30, C_CLOTHES, beige); // a print, half of it called skin
        put(30..42, 14..26, C_BODY, beige);
        put(55..70, 30..40, C_BODY, beige); // a hand on the shirt
        put(80..95, 20..40, C_OTHER, beige); // a bag beside it
        prints_to_clothes(&mut cls, &lab, w, h);
        let at = |x: usize, y: usize| cls[y * w + x];
        assert_eq!([at(16, 11), at(19, 15), at(36, 20)], [C_CLOTHES; 3]);
        assert_eq!([at(60, 35), at(90, 30), at(2, 2)], [C_BODY, C_OTHER, C_BG]);
    }

    #[test]
    fn a_dark_lower_face_is_a_beard_but_upper_shadows_stay_skin() {
        let (w, h) = (40, 60);
        let mut cls = vec![C_BG; w * h];
        let mut lab = vec![Lab::new(70.0, 14.0, 18.0); w * h];
        for y in 5..55 {
            for x in 5..35 {
                cls[y * w + x] = C_FACE;
            }
        }
        // A dark beard on the chin, a dark shadow on the forehead, a faint one on the cheek.
        for y in 40..55 {
            for x in 8..32 {
                lab[y * w + x] = Lab::new(30.0, 6.0, 8.0);
            }
        }
        for y in 8..16 {
            for x in 10..30 {
                lab[y * w + x] = Lab::new(30.0, 6.0, 8.0);
            }
        }
        for y in 30..36 {
            for x in 8..14 {
                lab[y * w + x] = Lab::new(62.0, 12.0, 16.0);
            }
        }
        beards(&mut cls, &lab, w, h, 10, 0.5, &LEVELS[2], &vec![false; w * h]);
        assert_eq!(cls[47 * w + 20], C_HAIR);
        assert_eq!(cls[12 * w + 20], C_FACE);
        assert_eq!(cls[33 * w + 10], C_FACE);
    }

    #[test]
    fn a_beard_ring_becomes_one_shape_with_its_grey_streak_and_mouth() {
        let (w, h) = (60, 80);
        let skin = Lab::new(70.0, 14.0, 18.0);
        let mut cls = vec![C_BG; w * h];
        let mut lab = vec![skin; w * h];
        let e = |x: usize, y: usize, cx: f64, cy: f64, rx: f64, ry: f64| {
            ((x as f64 - cx) / rx).powi(2) + ((y as f64 - cy) / ry).powi(2) <= 1.0
        };
        for y in 0..h {
            for x in 0..w {
                if e(x, y, 30.0, 40.0, 26.0, 36.0) {
                    cls[y * w + x] = C_FACE;
                }
                // A dark ring around the mouth, a grey (low-chroma) streak in it, the mouth itself skin.
                if e(x, y, 30.0, 60.0, 20.0, 14.0) && !e(x, y, 30.0, 60.0, 9.0, 5.0) {
                    lab[y * w + x] = if (40..44).contains(&x) && y < 62 {
                        Lab::new(72.0, 2.0, 3.0)
                    } else {
                        Lab::new(28.0, 6.0, 8.0)
                    };
                }
            }
        }
        beards(&mut cls, &lab, w, h, 10, 0.5, &LEVELS[2], &vec![false; w * h]);
        assert_eq!(cls[50 * w + 30], C_HAIR, "the ring");
        assert_eq!(cls[60 * w + 41], C_HAIR, "the grey streak");
        assert_eq!(cls[60 * w + 30], C_HAIR, "the enclosed mouth");
        assert_eq!(cls[20 * w + 30], C_FACE, "the upper face");
    }

    #[test]
    fn a_white_chin_is_a_patch_but_streaks_lips_and_light_brown_are_not() {
        let (w, h) = (100, 60);
        let (hair, skin) = (Lab::new(20.0, 5.0, 7.0), Lab::new(74.0, 12.0, 18.0));
        let mut lab = vec![hair; w * h];
        let mut beard = vec![false; w * h];
        for y in 5..55 {
            for x in 5..95 {
                beard[y * w + x] = true;
                lab[y * w + x] = match (x, y) {
                    // The chin: white hairs with dark gaps between them.
                    (30..60, 35..55) if (x + y) % 3 > 0 => Lab::new(75.0, -2.0, 4.0),
                    (30..60, 15..20) => Lab::new(55.0, 28.0, 15.0), // lips
                    (70..73, 10..40) => Lab::new(75.0, -2.0, 4.0),  // a streak
                    (8..25, 30..50) => Lab::new(45.0, 10.0, 22.0),  // lit brown hairs
                    _ => hair,
                };
            }
        }
        let patch = grey_patches(&beard, &lab, (hair, skin), w, h, 0.5);
        let has = |x: usize, y: usize| patch.contains(&(y * w + x));
        assert!(has(45, 45) && has(33, 50), "the chin");
        assert!(!has(45, 17) && !has(71, 25) && !has(15, 40) && !has(50, 28), "nothing else");
        let c = robust_color(&lab, patch.iter().copied(), GREY_PATCH_L_PCT).unwrap();
        assert_eq!(c.l, 75.0, "the white of the hairs, not of the gaps");
    }

    fn garment_work(f: impl Fn(usize, usize) -> Option<Lab>) -> (Working, Vec<u8>) {
        let (w, h) = (120, 200);
        let mut lab = vec![Lab::new(95.0, 0.0, 0.0); w * h];
        let mut cls = vec![C_BG; w * h];
        for y in 0..h {
            for x in 0..w {
                if let Some(c) = f(x, y) {
                    lab[y * w + x] = c;
                    cls[y * w + x] = C_CLOTHES;
                }
            }
        }
        let n = w * h;
        (Working { w, h, lab, opaque: vec![true; n], fg: vec![true; n], bg: None, upscale: 1.0 }, cls)
    }

    #[test]
    fn interleaved_print_colours_become_one_garment_a_distinct_one_stays() {
        let purple = Lab::new(40.0, 15.0, -25.0);
        let dark = Lab::new(18.0, 3.0, -8.0);
        let jeans = Lab::new(38.0, 0.0, -38.0);
        // A top whose two colours meet along a sawtooth, jeans below a straight seam.
        let (work, cls) = garment_work(|x, y| {
            (10..110)
                .contains(&x)
                .then(|| {
                    let tooth = 50 + (x % 12) * 3;
                    if y < 120 && y < tooth {
                        purple
                    } else if y < 120 {
                        dark
                    } else {
                        jeans
                    }
                })
                .filter(|_| (10..190).contains(&y))
        });
        let (g, colors) = garments(&work, &cls, 20.0);
        let at = |x: usize, y: usize| g[y * work.w + x];
        assert_eq!(at(60, 20), at(60, 100), "one top");
        assert_ne!(at(60, 100), at(60, 160), "the jeans stay");
        assert_eq!(colors.len(), 2, "{colors:?}");
    }

    #[test]
    fn a_soft_light_and_shade_merges_a_sharp_seam_does_not() {
        let lit = Lab::new(72.0, 18.0, 22.0);
        let shade = Lab::new(34.0, 18.0, 22.0);
        let mix = |t: f32| Lab::new(lit.l + (shade.l - lit.l) * t, 18.0, 22.0);
        // Left: a garment going from lit to shaded over 40 px; right: the same two colours with
        // a sharp seam, a separate garment.
        let (work, cls) = garment_work(|x, y| match x {
            5..55 => Some(mix(((y as f32 - 70.0) / 40.0).clamp(0.0, 1.0))),
            65..115 => Some(if y < 90 { lit } else { shade }),
            _ => None,
        });
        let (g, _) = garments(&work, &cls, 20.0);
        let at = |x: usize, y: usize| g[y * work.w + x];
        assert_eq!(at(30, 20), at(30, 180), "soft: one garment");
        assert_ne!(at(90, 20), at(90, 180), "sharp: two");
    }

    #[test]
    fn dark_photos_are_leveled_normal_ones_not() {
        let (w, h) = (20, 20);
        let cls = vec![C_CLOTHES; w * h];
        let ramp = |lo: f32, hi: f32| -> Working {
            let lab = (0..w * h)
                .map(|i| Lab::new(lo + (hi - lo) * i as f32 / (w * h - 1) as f32, 0.0, 0.0))
                .collect();
            Working { w, h, lab, opaque: vec![true; w * h], fg: vec![true; w * h], bg: None, upscale: 1.0 }
        };
        assert!(level(&ramp(4.0, 92.0), &cls).is_none());
        let dark = level(&ramp(3.0, 38.0), &cls).unwrap();
        let (min, max) = dark.lab.iter().fold((f32::MAX, f32::MIN), |(a, b), c| (a.min(c.l), b.max(c.l)));
        assert!(min < 4.0 && max > 70.0, "{min} {max}");
    }

    #[test]
    fn stray_blobs_and_cut_off_strangers_go() {
        let (w, h) = (100, 60);
        let mut cls = vec![C_BG; w * h];
        let mut rect = |x0: usize, x1: usize, y0: usize, y1: usize, c: u8| {
            for y in y0..y1 {
                for x in x0..x1 {
                    cls[y * w + x] = c;
                }
            }
        };
        rect(30, 70, 5, 60, C_CLOTHES); // the person, cut at the bottom
        rect(80, 84, 10, 14, C_HAIR); // a stray blob (16 px < 3 %)
        rect(0, 6, 20, 40, C_CLOTHES); // a stranger cut off by the left edge (120 px < 25 %)
        rect(80, 100, 20, 60, C_OTHER); // a large piece at the right edge (800 px)
        drop_strays(&mut cls, w, h, [true, true, true]);
        assert_eq!(cls[30 * w + 50], C_CLOTHES);
        assert_eq!(cls[12 * w + 82], C_BG);
        assert_eq!(cls[30 * w + 2], C_BG);
        assert_eq!(cls[40 * w + 95], C_OTHER);
        assert!(
            keep_person(100, 1000, false) && !keep_person(20, 1000, false) && !keep_person(100, 1000, true)
        );
    }

    /// A face (200 px wide) on a light wall over a navy shirt, eyes and brows in it, the model's
    /// "others" fragments around the left eye and on the bridge, and with `frame` (px) two dark
    /// rings, a bridge and arms.
    fn glasses_scene(frame: Option<f64>) -> (Working, Vec<u8>) {
        let (w, h) = (300, 380);
        let skin = Lab::new(70.0, 14.0, 18.0);
        let mut lab = vec![Lab::new(92.0, 0.0, 0.0); w * h];
        let mut cls = vec![C_BG; w * h];
        let e = |x: f64, y: f64, cx: f64, cy: f64, rx: f64, ry: f64| {
            ((x - cx) / rx).powi(2) + ((y - cy) / ry).powi(2)
        };
        for y in 0..h {
            for x in 0..w {
                let (xf, yf, i) = (x as f64, y as f64, y * w + x);
                if y >= 320 {
                    (lab[i], cls[i]) = (Lab::new(25.0, 2.0, -20.0), C_CLOTHES);
                }
                if e(xf, yf, 150.0, 190.0, 100.0, 135.0) > 1.0 {
                    continue;
                }
                (lab[i], cls[i]) = (skin, C_FACE);
                if e(xf, yf, 106.0, 170.0, 12.0, 5.0) <= 1.0 || e(xf, yf, 194.0, 170.0, 12.0, 5.0) <= 1.0 {
                    lab[i] = Lab::new(25.0, 2.0, 2.0);
                }
                if e(xf, yf, 106.0, 136.0, 20.0, 4.0) <= 1.0 || e(xf, yf, 194.0, 136.0, 20.0, 4.0) <= 1.0 {
                    lab[i] = Lab::new(30.0, 6.0, 8.0);
                }
                let ring =
                    |cx: f64, t: f64| (e(xf, yf, cx, 170.0, 38.0, 25.0).sqrt() - 1.0).abs() * 31.0 <= 0.5 * t;
                let bridge = |t: f64| (138.0..162.0).contains(&xf) && (yf - 158.0).abs() <= 0.5 * t;
                let arm = |t: f64| (xf < 70.0 || xf > 230.0) && (yf - 160.0).abs() <= 0.5 * t;
                if let Some(t) = frame
                    && (ring(106.0, t) || ring(194.0, t) || bridge(t) || arm(t))
                {
                    lab[i] = Lab::new(15.0, 1.0, 1.0);
                }
                // The model's fragments: the left rim's outer half and the bridge.
                if ring(106.0, 4.0) && xf < 90.0 || bridge(4.0) {
                    cls[i] = C_OTHER;
                }
            }
        }
        let n = w * h;
        (Working { w, h, lab, opaque: vec![true; n], fg: vec![true; n], bg: None, upscale: 1.0 }, cls)
    }

    #[test]
    fn glasses_come_from_the_photo_and_no_fragment_is_left() {
        let px_mm = 0.1;
        let no_other = |a: &Analysis| {
            a.seg.regions.iter().filter(|r| !r.is_bg()).all(|r| a.parts[r.color as usize] != Part::Other)
        };
        for frame in [1.5, 6.0] {
            let (work, cls) = glasses_scene(Some(frame));
            let a = analyze(&level_settings(3), &work, cls.clone(), px_mm, None, &work_crop(&work)).unwrap();
            assert_eq!(a.glasses.len(), 1, "frame {frame}");
            let g = &a.glasses[0];
            assert_eq!(g.pieces.iter().filter(|p| p.closed).count(), 2);
            assert_eq!(g.thick, frame > 4.0);
            assert!(no_other(&a), "no fragment left");
            let s = level_settings(3);
            let (objects, threads) = objects(&s, a, None, false).unwrap();
            let frames: Vec<usize> =
                (0..objects.len()).filter(|&i| objects[i].name.contains("glasses")).collect();
            assert!(frames.len() >= 3, "rims and bridge");
            let last_fill = objects.iter().rposition(|o| matches!(o.stitch, StitchKind::Fill(_))).unwrap();
            assert!(frames.iter().all(|&i| i > last_fill), "on top of the face");
            assert!(threads[objects[frames[0]].thread].color.r < 100, "dark frames");
            for &i in &frames {
                assert_eq!(matches!(objects[i].stitch, StitchKind::Satin(_)), frame > 4.0);
            }
            // Level 1 sews no glasses; nor are they invented on the same face without rings.
            let a = analyze(&level_settings(1), &work, cls, px_mm, None, &work_crop(&work)).unwrap();
            assert!(a.glasses.is_empty() && no_other(&a));
        }
        let (work, cls) = glasses_scene(None);
        let a = analyze(&level_settings(3), &work, cls, px_mm, None, &work_crop(&work)).unwrap();
        assert!(a.glasses.is_empty() && no_other(&a));
    }

    #[test]
    fn head_fragments_take_the_head_class_a_hat_stays() {
        let (w, h) = (40, 40);
        let skin = Lab::new(70.0, 14.0, 18.0);
        let mut cls = vec![C_BG; w * h];
        let mut lab = vec![Lab::new(92.0, 0.0, 0.0); w * h];
        let mut eyes = vec![false; w * h];
        for y in 10..40 {
            for x in 10..30 {
                let i = y * w + x;
                (cls[i], lab[i]) = if y < 16 { (C_HAIR, Lab::new(20.0, 4.0, 6.0)) } else { (C_FACE, skin) };
                eyes[i] = (20..26).contains(&y);
            }
        }
        let mut put = |x0: usize, x1: usize, y0: usize, y1: usize, l: Lab| {
            for y in y0..y1 {
                for x in x0..x1 {
                    (cls[y * w + x], lab[y * w + x]) = (C_OTHER, l);
                }
            }
        };
        put(12, 18, 9, 11, Lab::new(91.0, 0.0, 1.0)); // stubble against the wall, wall-coloured
        put(20, 28, 8, 12, Lab::new(45.0, 60.0, 40.0)); // a red hair clip
        put(14, 17, 22, 24, Lab::new(50.0, 40.0, -30.0)); // a frame fragment in the eye band
        put(29, 31, 30, 32, Lab::new(50.0, 40.0, -30.0)); // an earring
        head_fragments(&mut cls, &lab, w, h, &eyes);
        assert_eq!(cls[10 * w + 15], C_HAIR);
        assert_eq!(cls[10 * w + 24], C_OTHER);
        assert_eq!(cls[23 * w + 15], C_FACE);
        assert_eq!(cls[31 * w + 30], C_OTHER);
    }

    #[test]
    fn a_goatee_and_moustache_from_level_3_without_lips_or_eyes() {
        let (w, h) = (120, 160);
        let skin = Lab::new(70.0, 14.0, 18.0);
        let mut cls = vec![C_BG; w * h];
        let mut lab = vec![skin; w * h];
        let hair = Lab::new(25.0, 5.0, 6.0);
        for y in 0..h {
            for x in 0..w {
                if ((x as f64 - 60.0) / 52.0).powi(2) + ((y as f64 - 80.0) / 72.0).powi(2) <= 1.0 {
                    cls[y * w + x] = C_FACE;
                }
                let at = |x0: usize, x1: usize, y0: usize, y1: usize| {
                    (x0..x1).contains(&x) && (y0..y1).contains(&y)
                };
                // A moustache over red lips, a goatee from under them to the chin; a dark eye
                // in the lower half of a tall (bald) face.
                if at(40, 80, 112, 119) || at(52, 68, 127, 160) || at(30, 40, 84, 88) {
                    lab[y * w + x] = hair;
                }
                if at(44, 76, 119, 127) {
                    lab[y * w + x] = Lab::new(45.0, 30.0, 15.0);
                }
            }
        }
        let run = |lv: &Level| {
            let mut c = cls.clone();
            let accent = beards(&mut c, &lab, w, h, 10, 0.5, lv, &vec![false; w * h]);
            assert!(c.iter().zip(&cls).all(|(a, b)| a == b), "the accent leaves the classes alone");
            let has = |x: usize, y: usize| accent.contains(&(y * w + x));
            (has(60, 115), has(60, 140), has(60, 123), has(35, 86))
        };
        assert_eq!(run(&LEVELS[0]), (false, false, false, false));
        assert_eq!(run(&LEVELS[1]), (false, false, false, false));
        assert_eq!(run(&LEVELS[2]), (true, true, false, false), "moustache, goatee, no lips, no eye");
        assert_eq!(run(&LEVELS[4]), (true, true, false, false));
    }

    #[test]
    fn more_detail_never_means_less() {
        let (work, cls) = scene();
        let mut last = (0usize, 0f64, 0usize);
        for level in 1..=5 {
            let s = level_settings(level);
            let a = analyze(&s, &work, cls.clone(), 0.5, None, &work_crop(&work)).unwrap();
            let length: f64 = a
                .lines
                .iter()
                .map(|(_, p)| p.pts.windows(2).map(|q| (q[1].0 - q[0].0).hypot(q[1].1 - q[0].1)).sum::<f64>())
                .sum();
            if level <= 2 {
                assert!(a.lines.is_empty(), "level {level}");
            }
            let n_lines = a.lines.len();
            let (objects, _) = objects(&s, a, None, false).unwrap();
            let now = (n_lines, length, objects.len());
            assert!(
                now.0 >= last.0 && now.1 >= last.1 - 1e-9 && now.2 >= last.2,
                "level {level}: {now:?} after {last:?}"
            );
            last = now;
        }
        assert!(last.0 > 0);
    }

    #[test]
    fn line_shades_contrast() {
        let dark = Lab::new(12.0, 0.0, 0.0);
        let light = Lab::new(72.0, 14.0, 18.0);
        assert!(line_shade(dark).l > dark.l + 15.0);
        assert!(line_shade(light).l < light.l - 15.0);
    }
}
