//! # kasnak-report
//!
//! Printable PDF reports (PLAN.md D-50), built in pure Rust so Kasnak desktop and Kasnak Web
//! print exactly the same pages (the crate compiles for `wasm32-unknown-unknown`).
//!
//! | Kind | Catalogue | Content |
//! |---|---|---|
//! | [`ReportKind::Worksheet`] | OU-04, EF-19, CV-21 | design picture with dimensions, key facts (size, stitches, colours, changes, trims, stops, time, machine, hoop, fabric), fabric / backing / topping advice, colour sequence with needles and thread codes, thread usage per spool, machine stops with reasons, notes |
//! | [`ReportKind::Approval`] | OU-05, OU-06 | company logo and name, customer, product mock-up (supplied by the UI), design picture, size, threads of the chosen colorway, every colour version, notes, approval boxes and signature lines |
//! | [`ReportKind::Placement`] | OU-07, HO-06 | exact 1:1 stitch drawing with hoop centre cross, hoop outline and template grid, alignment marks, 50 mm / 2 in check ruler and print instructions; tiled over several sheets with overlap bands and registration marks when larger than the page |
//! | [`contact_sheet`] | LB-04 | grid of design thumbnails with name, format, size, stitches, colours |
//!
//! All reports: A4 or Letter, mm or inch, English or Turkish labels.
//!
//! ## Design
//! - **PDF writer:** [`pdf-writer`](https://crates.io/crates/pdf-writer) (MIT / Apache-2.0)
//!   with a thin page layer (`pdf` module: mm, top-left origin). Every stream is deflated
//!   (`miniz_oxide`). Output is deterministic (no clock: the PDF has no creation date).
//! - **Font:** Noto Sans Regular 2.015 and Bold 2.008 (SIL OFL 1.1, `assets/fonts/OFL.txt`),
//!   reduced by `tools/subset-font.mjs` to Latin, Latin-1, Latin Extended-A (Turkish) and
//!   common punctuation (24 KB + 26 KB). Each PDF embeds a further subset of only the glyphs
//!   it uses (`subsetter`, CID-keyed TrueType, Identity-H, with a ToUnicode map so text can be
//!   searched and copied). Characters outside the font print as `?`.
//! - **Pictures:** `kasnak-render` realistic renders (200 dpi at print size, at most
//!   1400 px) on the colorway's fabric colour, embedded as JPEG. Logos and mock-ups: JPEG
//!   pass-through, PNG decoded and deflated with an alpha soft mask (downscaled when huge).
//! - **Sizes** are needle-drop bounds (`kasnak_render::needle_bounds`), the same numbers as
//!   the engine's stats and `.kas` metadata.
//! - **True size:** placement prints map 1 design mm to exactly 72 / 25.4 pt; page sizes are
//!   exact (A4 595.28 × 841.89 pt, Letter 612 × 792 pt).
//!
//! ## Public API
//! - [`report`]`(design, pattern, stats, request, logo, mockup) -> Result<Vec<u8>>`
//! - [`contact_sheet`]`(entries, options) -> Result<Vec<u8>>`
//! - [`ReportStats::from_pattern`] fills the stats from the design and the planned pattern; the
//!   engine overrides time, thread usage, block slots and profiles with its own numbers.

#![warn(missing_docs)]

mod advice;
mod analysis;
mod approval;
mod contact;
mod font;
mod hoopings;
mod i18n;
mod image;
mod layout;
mod pdf;
mod picture;
mod placement;
mod types;
mod worksheet;

#[cfg(test)]
mod tests;

pub use types::{
    ContactEntry, ContactOptions, HoopingSheetEntry, Language, PageSize, ReportKind, ReportRequest,
    ReportStats, Sections, ThreadUsage, Units,
};

use analysis::{Block, Spool, StopRow};
use kasnak_core::{ColorChangeMode, Design, Error, Result, Rgb, StitchPattern};

/// Sections shown, after applying the kind's defaults.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Show {
    pub(crate) picture: bool,
    pub(crate) colors: bool,
    pub(crate) sequence: bool,
    pub(crate) stops: bool,
    pub(crate) fabric: bool,
    pub(crate) hoop: bool,
    pub(crate) needles: bool,
    pub(crate) thread_usage: bool,
    pub(crate) notes: bool,
    pub(crate) roster: bool,
    pub(crate) guides: bool,
}

impl Show {
    fn resolve(kind: ReportKind, s: &Sections) -> Show {
        let d = match kind {
            ReportKind::Worksheet => [true; 11],
            // picture, colors, sequence, stops, fabric, hoop, needles, thread_usage, notes, roster, guides
            ReportKind::Approval => [true, true, false, false, false, false, false, false, true, false, true],
            ReportKind::Placement => {
                [true, false, false, false, false, true, false, false, true, false, true]
            }
            ReportKind::Hoopings => [true, true, false, false, false, true, false, false, true, false, true],
        };
        Show {
            picture: s.picture.unwrap_or(d[0]),
            colors: s.colors.unwrap_or(d[1]),
            sequence: s.sequence.unwrap_or(d[2]),
            stops: s.stops.unwrap_or(d[3]),
            fabric: s.fabric.unwrap_or(d[4]),
            hoop: s.hoop.unwrap_or(d[5]),
            needles: s.needles.unwrap_or(d[6]),
            thread_usage: s.thread_usage.unwrap_or(d[7]),
            notes: s.notes.unwrap_or(d[8]),
            roster: s.roster.unwrap_or(d[9]),
            guides: s.guides.unwrap_or(d[10]),
        }
    }
}

/// Everything a report needs, resolved once.
pub(crate) struct Input<'a> {
    pub(crate) design: &'a Design,
    pub(crate) pattern: &'a StitchPattern,
    pub(crate) stats: &'a ReportStats,
    pub(crate) req: &'a ReportRequest,
    pub(crate) show: Show,
    pub(crate) blocks: Vec<Block>,
    pub(crate) spools: Vec<Spool>,
    pub(crate) stops: Vec<StopRow>,
    /// Fabric colour of the chosen colorway (`None` = default light fabric).
    pub(crate) fabric_color: Option<Rgb>,
    /// Pattern with the chosen colorway's threads.
    pub(crate) colored: StitchPattern,
    /// Block → palette slot.
    pub(crate) slots: Vec<Option<usize>>,
}

impl Input<'_> {
    /// Name of the chosen colorway (`None` = main palette).
    pub(crate) fn colorway_name(&self) -> Option<String> {
        let i = self.req.colorway?;
        let cw = self.design.colorways.get(i)?;
        let name = cw.name.trim();
        Some(if name.is_empty() { format!("#{}", i + 1) } else { name.to_string() })
    }

    /// Notes to print: the request's, then the design's.
    pub(crate) fn notes(&self) -> String {
        [self.req.notes.as_deref().unwrap_or(""), self.design.meta.notes.as_str()]
            .iter()
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("\n\n")
    }

    /// The roster to print: the engine's, else the design's; `None` when it has no rows.
    pub(crate) fn roster(&self) -> Option<&kasnak_core::Roster> {
        self.stats.roster.as_ref().or(self.design.roster.as_ref()).filter(|r| !r.rows.is_empty())
    }

    pub(crate) fn name(&self) -> String {
        let n = self.design.meta.name.trim();
        if n.is_empty() { self.pattern.name.trim().to_string() } else { n.to_string() }
    }
}

/// Build a report PDF (OU-04 worksheet, OU-05 approval sheet, OU-07 placement print).
///
/// - `pattern`: the planned stitch pattern, preferably for the requested colorway (the engine
///   swaps the threads); block threads are taken from `stats.palette` by palette slot anyway.
/// - `stats`: numbers the engine knows ([`ReportStats::from_pattern`] fills the rest).
/// - `logo`: company logo, PNG or JPEG (OU-06). `mockup`: product mock-up PNG / JPEG rendered
///   by the UI (D-37), used by the approval sheet.
///
/// Errors: unreadable logo / mock-up images, rendering limits. The output is deterministic.
pub fn report(
    design: &Design,
    pattern: &StitchPattern,
    stats: &ReportStats,
    req: &ReportRequest,
    logo: Option<&[u8]>,
    mockup: Option<&[u8]>,
) -> Result<Vec<u8>> {
    if let Some(i) = req.colorway
        && i >= design.colorways.len()
    {
        return Err(Error::Invalid(format!("colorway {i} does not exist")));
    }
    let l = i18n::labels(req.language);
    let palette = analysis::palette(design, stats, req.colorway);
    let blocks = analysis::blocks(design, pattern, stats, &palette);
    let spools = analysis::spools(design, &blocks, &stats.thread_usage, &palette);
    let single_needle =
        stats.machine.as_ref().is_none_or(|m| m.color_change == ColorChangeMode::Stop || m.needles <= 1);
    let stops = analysis::stops(design, pattern, &blocks, l, single_needle);
    let slots = if stats.block_slots.is_empty() {
        analysis::match_block_slots(design, pattern, &palette)
    } else {
        stats.block_slots.clone()
    };
    let colored = picture::recolor(pattern, &slots, &palette);
    let input = Input {
        design,
        pattern,
        stats,
        req,
        show: Show::resolve(req.kind, &req.sections),
        blocks,
        spools,
        stops,
        fabric_color: design.colorway_fabric(req.colorway),
        colored,
        slots,
    };
    let title = match req.kind {
        ReportKind::Worksheet => l.worksheet,
        ReportKind::Approval => l.approval,
        ReportKind::Placement => l.placement,
        ReportKind::Hoopings => l.hoopings_title,
    };
    let mut ctx = layout::Ctx::new(req.page, req.language, req.units, title, &input.name())?;
    ctx.company = req.company.clone().filter(|c| !c.trim().is_empty());
    ctx.fabrics = stats.fabrics.clone();
    if let Some(bytes) = logo.filter(|b| !b.is_empty()) {
        let img = image::decode(bytes, 800)?;
        ctx.logo = Some(ctx.w.add_image(img));
    }
    match req.kind {
        ReportKind::Worksheet => worksheet::draw(&mut ctx, &input)?,
        ReportKind::Approval => {
            let mock = match mockup.filter(|b| !b.is_empty()) {
                Some(bytes) => Some(ctx.w.add_image(image::decode(bytes, 1800)?)),
                None => None,
            };
            approval::draw(&mut ctx, &input, mock)?
        }
        ReportKind::Placement => placement::draw(&mut ctx, &input)?,
        ReportKind::Hoopings => hoopings::draw(&mut ctx, &input)?,
    }
    ctx.finish()
}

/// Build a contact sheet PDF (LB-04): a grid of design thumbnails with name, format, size,
/// stitch count and thread colours. Unreadable thumbnails are drawn as empty boxes.
pub fn contact_sheet(entries: &[ContactEntry], options: &ContactOptions) -> Result<Vec<u8>> {
    contact::draw(entries, options)
}
