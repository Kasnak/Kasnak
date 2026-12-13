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
//! 4. **Regions**: dark photos get their lightness stretched over the people first ([`level`]).
//!    Hair → one colour (its darker tones), beards included ([`beards`]: the model calls them
//!    face skin), face and body skin → one colour (holes in the face filled: eyes, brows, glasses;
//!    a natural skin hue and chroma kept under colour casts), clothes → garments ([`garments`]: fine k-means colours in CIELAB as `quantize`,
//!    then touching areas merged while their mean colours are shades of each other — lightness
//!    counts half, shading is not a new garment — and small areas merged into their most
//!    similar neighbour), others → their own colours (tiny ones merge into the neighbour).
//!    Islands under the minimum area go, thin slivers merge. Touching colours closer than
//!    [`NEIGHBOUR_MIN_DE00`] are pushed apart in lightness, colours on one chart thread (or
//!    closer than ΔE00 8) merge, and at most [`AUTO_REGION_COLORS`] region colours stay.
//! 5. **Detail lines**: Canny-style edges of the blurred lightness inside each region (never in
//!    or near the face, not near the region's own border), long and not wiggly (prints, lace),
//!    the strongest first within a length budget per region (∝ √area; shorter lines allowed in
//!    skin: fingers); plus every boundary between two touching parts that ended on the same
//!    thread. Each is a single running stitch in a contrasting shade of its region
//!    (lighter on dark colours, darker on light ones); a shade close to a colour of the design
//!    uses that thread, and over [`AUTO_THREADS`] threads the lines take their region's thread.
//! 6. **Stitching** (`build_objects`): tatami fills with underlay, one fill angle per colour (all
//!    pieces of the hair or the skin alike; touching colours differ), satin columns only for narrow garment strips (straps,
//!    belts),
//!    sewn clothes → skin → hair → accessories, detail lines last, with the usual overlaps. The
//!    engine then applies the 6-layer cap.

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
use kasnak_core::{Object, Point, Result, RunParams, StitchKind, Thread};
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

/// Beards: the model labels a beard as face skin, but in this style it is dark like hair. In the
/// lower part of every face (below [`BEARD_FROM`] of its height) pixels at least [`BEARD_DL`]
/// darker than the face's median lightness seed the beard; it grows through the lower face's
/// greyish pixels (chroma under [`BEARD_GREY_CHROMA`] of the face's: grey beards); gaps up to
/// [`BEARD_CLOSE_MM`] are closed, every hole it encloses (the mouth, grey streaks) is filled and
/// the outline is smoothed, so it reads as one shape. A beard of at least `min_px` and
/// [`BEARD_MIN_SHARE`] of the face becomes hair. The upper face is never touched, so shadows
/// there never turn into hair.
fn beards(cls: &mut [u8], lab: &[Lab], w: usize, h: usize, min_px: usize, px_mm: f64) {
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
            lower[local(i)] = (i / w) as f64 >= cut;
        }
        let mut l: Vec<f32> = face.iter().map(|&i| lab[i].l).collect();
        let mut c: Vec<f32> = face.iter().map(|&i| lab[i].chroma()).collect();
        let (median_l, median_c) = (pct(&mut l, 0.5), pct(&mut c, 0.5));
        let dark: Vec<bool> =
            (0..lw * lh).map(|j| lower[j] && lab[global(j)].l <= median_l - BEARD_DL).collect();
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
        // One shape: close the gaps, fill what it encloses, smooth the outline; lower face only.
        let mut shape = crate::erode(&crate::dilate(&beard, lw, lh, r), lw, lh, r);
        fill_enclosed(&mut shape, lw, lh);
        let smooth = mode_filter_n(&shape.iter().map(|&b| b as u8).collect::<Vec<u8>>(), lw, lh, r, 2);
        let shape: Vec<bool> = (0..lw * lh).map(|j| smooth[j] == 1 && lower[j]).collect();
        // Each separate piece must be a beard of its own size.
        let mut done = vec![false; lw * lh];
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
            let in_face_px = blob.iter().filter(|&&j| in_face[j]).count();
            if in_face_px >= min_px.max((BEARD_MIN_SHARE * face.len() as f64) as usize) {
                for &j in &blob {
                    let i = global(j);
                    // Holes it fills may hold other classes (the mouth as "others"); never the background.
                    if cls[i] != C_BG {
                        cls[i] = C_HAIR;
                    }
                }
            }
        }
    }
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

/// Push touching colours closer than [`NEIGHBOUR_MIN_DE00`] apart in lightness (the darker
/// darker, the lighter lighter), a few ΔL* at a time.
fn push_contrast(centers: &mut [Lab], seg: &Segmentation) {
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
            if ciede2000(centers[a], centers[b]) >= NEIGHBOUR_MIN_DE00 {
                continue;
            }
            let (lo, hi) = if centers[a].l <= centers[b].l { (a, b) } else { (b, a) };
            let (l0, l1) = (centers[lo].l, centers[hi].l);
            centers[lo].l = (l0 - 1.5).max(4.0);
            centers[hi].l = (l1 + 1.5).min(96.0);
            moved |= centers[lo].l != l0 || centers[hi].l != l1;
        }
        if !moved {
            break;
        }
    }
}

/// Colour index (into `centers`) for every colour index: colours on the same chart thread, or
/// closer than ΔE00 8 without a chart, join the first of them; then the closest pairs join
/// until at most `cap` colours are left. Joined colours take the chart thread's colour.
fn merge_colors(centers: &mut [Lab], used: &[bool], cap: usize, chart: Option<&ChartMatcher>) -> Vec<usize> {
    let n = centers.len();
    let mut to: Vec<usize> = (0..n).collect();
    if let Some(m) = chart {
        let t: Vec<usize> = centers.iter().map(|&c| m.nearest(c)).collect();
        for i in 0..n {
            centers[i] = color::rgb8_to_lab(m.threads[t[i]].color);
            to[i] = (0..i).find(|&j| used[j] && t[j] == t[i]).unwrap_or(i);
        }
    } else {
        for i in 0..n {
            to[i] = (0..i)
                .find(|&j| used[j] && to[j] == j && ciede2000(centers[j], centers[i]) < 8.0)
                .unwrap_or(i);
        }
    }
    loop {
        let alive: Vec<usize> = (0..n).filter(|&i| used[i] && to[i] == i).collect();
        if alive.len() <= cap.max(1) {
            break;
        }
        let mut best = (f64::INFINITY, 0, 0);
        for (k, &a) in alive.iter().enumerate() {
            for &b in &alive[k + 1..] {
                let d = ciede2000(centers[a], centers[b]);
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

/// Colour analysis of the working image `work` with model classes `cls` (`px_mm`: estimated
/// working pixel size).
pub(crate) fn analyze(
    s: &Settings,
    work: &Working,
    mut cls: Vec<u8>,
    px_mm: f64,
    chart: Option<&ChartMatcher>,
) -> Result<Analysis> {
    let (w, h) = (work.w, work.h);
    let n = w * h;
    for (c, &o) in cls.iter_mut().zip(&work.opaque) {
        if !o {
            *c = C_BG;
        }
    }
    let r = ((SMOOTH_MM / px_mm).round() as usize).clamp(1, 4);
    cls = mode_filter(&cls, w, h, r);
    fill_skin_holes(&mut cls, w, h, (BODY_HOLE_MM2 / (px_mm * px_mm)) as usize);
    let leveled = level(work, &cls);
    let work = leveled.as_ref().unwrap_or(work);
    beards(&mut cls, &work.lab, w, h, (BEARD_MIN_MM2 / (px_mm * px_mm)) as usize, px_mm);
    let min_px = (s.min_region_mm2.max(lerp(6.0, 1.5, s.detail)) / (px_mm * px_mm)).max(1.0);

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
    if let Some(c) = robust_color(lab, (0..n).filter(|&i| cls[i] == C_HAIR), HAIR_L_PCT) {
        let k = add(c, Part::Hair, &mut centers);
        (0..n).filter(|&i| cls[i] == C_HAIR).for_each(|i| labels[i] = k);
    }
    let skin = |c: u8| c == C_BODY || c == C_FACE;
    if let Some(mut c) = robust_color(lab, (0..n).filter(|&i| skin(cls[i])), SKIN_L_PCT) {
        let hue = c.b.atan2(c.a).to_degrees().clamp(SKIN_HUE_DEG.0, SKIN_HUE_DEG.1).to_radians();
        let chroma = c.chroma().max(SKIN_MIN_CHROMA);
        (c.a, c.b) = (chroma * hue.cos(), chroma * hue.sin());
        let k = add(c, Part::Skin, &mut centers);
        (0..n).filter(|&i| skin(cls[i])).for_each(|i| labels[i] = k);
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
    // Accessories: each piece its own colour (or a close region colour); tiny pieces get a
    // colour of their own only to merge into their neighbour below.
    let mut seen = vec![false; n];
    for start in 0..n {
        if seen[start] || cls[start] != C_OTHER {
            continue;
        }
        let mut comp = vec![start];
        seen[start] = true;
        let mut k = 0;
        while k < comp.len() {
            let (x, y) = (comp[k] % w, comp[k] / w);
            k += 1;
            for (xx, yy) in [(x.wrapping_sub(1), y), (x + 1, y), (x, y.wrapping_sub(1)), (x, y + 1)] {
                if xx < w && yy < h && !seen[yy * w + xx] && cls[yy * w + xx] == C_OTHER {
                    seen[yy * w + xx] = true;
                    comp.push(yy * w + xx);
                }
            }
        }
        let Some(c) = robust_color(lab, comp.iter().copied(), 0.5) else { continue };
        let near = (0..centers.len())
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
    push_contrast(&mut centers, &seg);
    let mut used = vec![false; centers.len()];
    for r in seg.regions.iter().filter(|r| !r.is_bg()) {
        used[r.color as usize] = true;
    }
    if !used.iter().any(|&u| u) {
        return Err(no_person());
    }
    let to = merge_colors(&mut centers, &used, region_cap, chart);
    for i in 0..centers.len() {
        if to[i] != i {
            parts[to[i]] = parts[to[i]].min(parts[i]);
        }
    }
    let merged: Vec<u16> = labels.iter().map(|&l| if l == BG { BG } else { to[l as usize] as u16 }).collect();
    let parts_seg = seg;
    let seg = segment::segment(&merged, w, h);

    // Detail lines: boundaries between parts that ended on one thread, then edges.
    let to_ref = &to;
    let min_len_px = lerp(8.0, 4.0, s.detail) / px_mm;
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
    let face: Vec<bool> = cls.iter().map(|&c| c == C_FACE).collect();
    let face = crate::dilate(&face, w, h, (EDGE_FACE_MM / px_mm).ceil() as usize);
    let allowed: Vec<bool> = (0..n).map(|i| !face[i] && !near_boundary[i]).collect();
    // Finger and hand separations are short.
    let min_len_of = |c: u16| {
        if parts.get(c as usize) == Some(&Part::Skin) { SKIN_LINE_SHARE * min_len_px } else { min_len_px }
    };
    let hair = |c: u16| parts.get(c as usize) == Some(&Part::Hair);
    out.extend(edge_lines(s, work, &seg, &allowed, px_mm, &min_len_of, &hair));
    Ok(Analysis { seg, centers, parts, lines: out })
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
/// best (length × strength) first within a budget per region. A region dense with edges (lace,
/// a print; [`EDGE_DENSITY_MAX`]) gets none, unless `textured(colour)` (hair: its strands).
#[allow(clippy::too_many_arguments)]
fn edge_lines(
    s: &Settings,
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
            !textured(seg.regions[r].color) && strong as f64 > EDGE_DENSITY_MAX * interior[r].max(1) as f64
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
    let budget_factor = lerp(0.8, 1.8, s.detail);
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

/// Fill angle per region: one per colour, so all pieces of one colour (the hair on both sides of
/// a face, the skin of arms and hands) look like one fill; touching colours at least 30° apart
/// where possible (greedy, largest colour first), each as close as possible to the preferred angle
/// of its largest region (rows across elongated shapes).
pub(crate) fn fill_angles(seg: &Segmentation, classes: &[Option<RegionClass>]) -> Vec<f64> {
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
    let Analysis { seg, mut centers, parts, lines } = a;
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
    let depth: Vec<f64> = parts.iter().map(|&p| p as u8 as f64 * 1e9).collect();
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

    /// Segmentation, crop and working image of a photo; `max_px` limits the working image
    /// (the preview). Returns the working image, its classes and the estimated pixel size.
    fn prepare_portrait(
        img: &Decoded,
        s: &Settings,
        adjust: Option<&Adjust>,
        max_px: Option<(usize, usize)>,
    ) -> Result<(Working, Vec<u8>, f64)> {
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
        Ok((work, cls, px_mm))
    }

    /// Portrait auto-digitize of a decoded (cropped) photo.
    pub(crate) fn auto_digitize(
        img: &Decoded,
        s: &Settings,
        adjust: Option<&Adjust>,
        chart: Option<&ChartMatcher>,
        outlines_only: bool,
    ) -> Result<(Vec<Object>, Vec<Thread>)> {
        let (work, cls, px_mm) = prepare_portrait(img, s, adjust, None)?;
        let a = analyze(s, &work, cls, px_mm, chart)?;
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
        let (work, cls, px_mm) =
            prepare_portrait(img, s, adjust, Some((PREVIEW_MAX_SIDE, PREVIEW_MAX_PIXELS)))?;
        let a = analyze(s, &work, cls, px_mm, chart)?;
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
        Settings::new(&AutoDigitizeOptions {
            style: DigitizeStyle::Portrait,
            width_mm: 60.0,
            max_colors: 0,
            ..Default::default()
        })
        .unwrap()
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
        let a = analyze(&s, &work, cls, px_mm, None).unwrap();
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
        push_contrast(&mut c, &seg);
        assert!(ciede2000(c[0], c[1]) >= NEIGHBOUR_MIN_DE00, "{c:?}");
        assert!(c[0].l < 14.0 && c[1].l > 18.0);

        let mut c = vec![
            Lab::new(20.0, 0.0, 0.0),
            Lab::new(21.0, 0.0, 0.0),
            Lab::new(70.0, 20.0, 20.0),
            Lab::new(50.0, 60.0, 50.0),
        ];
        let to = merge_colors(&mut c, &[true; 4], 2, None);
        assert_eq!(to[1], 0);
        let alive: BTreeSet<usize> = to.iter().copied().collect();
        assert_eq!(alive.len(), 2, "{to:?}");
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
        beards(&mut cls, &lab, w, h, 10, 0.5);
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
        beards(&mut cls, &lab, w, h, 10, 0.5);
        assert_eq!(cls[50 * w + 30], C_HAIR, "the ring");
        assert_eq!(cls[60 * w + 41], C_HAIR, "the grey streak");
        assert_eq!(cls[60 * w + 30], C_HAIR, "the enclosed mouth");
        assert_eq!(cls[20 * w + 30], C_FACE, "the upper face");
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

    #[test]
    fn line_shades_contrast() {
        let dark = Lab::new(12.0, 0.0, 0.0);
        let light = Lab::new(72.0, 14.0, 18.0);
        assert!(line_shade(dark).l > dark.l + 15.0);
        assert!(line_shade(light).l < light.l - 15.0);
    }
}
