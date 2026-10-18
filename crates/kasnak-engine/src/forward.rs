//! Wave K3 forwarding to the I/O crates: machine-file import options (IO-07, `kasnak-formats`),
//! printable reports (OU-04…OU-07, `kasnak-report`), vector export and PDF / AI import (OU-11,
//! AP-05, IO-02, `kasnak-svg`), batch conversion (LB-03) and user thread charts in
//! auto-digitizing (CO-05, D-51). See `docs/engine/engine.md` §8c.

use crate::profiles::{find_chart, sanitize_machine};
use crate::{EMB_UNSUPPORTED, Engine, Format, current_timestamp, file_stem};
use kasnak_core::{CmdKind, Error, Object, ObjectId, Polyline, Result, Shape, Thread};
use kasnak_image::{AutoDigitizeOptions, ColorPreview};
use kasnak_svg::SvgImportOptions;
use kasnak_threads::ThreadChart;

pub use kasnak_formats::{ImportReport, MachineImportOptions};
pub use kasnak_svg::VectorExportOptions;

/// Flattening tolerance of text outlines handed to the vector export (mm).
const VECTOR_FLATTEN_MM: f64 = 0.02;

/// The error for a file nobody can read: the formats crate's explanation for embroidery
/// formats Kasnak knows but cannot open (HUS, PCS, …), else "unknown file type".
fn unknown_file(name: &str, bytes: &[u8]) -> Error {
    match kasnak_formats::unsupported_format(bytes, Some(name)) {
        Some(u) => Error::Unsupported(u.reason),
        None => Error::Unsupported(format!("unknown file type: {name}")),
    }
}

/// Is this file a PDF or Adobe Illustrator file (by name or by its `%PDF` header)?
fn is_pdf_like(lower_name: &str, bytes: &[u8]) -> bool {
    lower_name.ends_with(".pdf") || lower_name.ends_with(".ai") || bytes.starts_with(b"%PDF")
}

impl Engine {
    /// [`Engine::import_file`] with machine-file import options (IO-07): `.kas` opens, `.svg`,
    /// `.pdf` and `.ai` are imported as vector artwork, machine files are read with `options`.
    pub fn import_file_with(
        &mut self,
        file_name: &str,
        bytes: &[u8],
        options: &MachineImportOptions,
    ) -> Result<Vec<ObjectId>> {
        self.import_report = None;
        let lower = file_name.to_ascii_lowercase();
        if lower.ends_with(".emb") || kasnak_file::is_emb(bytes) {
            return Err(Error::Unsupported(EMB_UNSUPPORTED.into()));
        }
        if lower.ends_with(".kas") {
            self.load_kas(bytes)?;
            return Ok(self.design.objects.iter().map(|o| o.id).collect());
        }
        if lower.ends_with(".svg") {
            let text = std::str::from_utf8(bytes).map_err(|e| Error::Parse(e.to_string()))?;
            return self.import_svg(text, &SvgImportOptions::default());
        }
        if is_pdf_like(&lower, bytes) || lower.ends_with(".dxf") {
            return self.import_vector(file_name, bytes, &SvgImportOptions::default());
        }
        if kasnak_formats::detect(bytes, Some(file_name)).is_some() {
            return self.import_machine_file_with(file_name, bytes, options);
        }
        Err(unknown_file(file_name, bytes))
    }

    /// Import a machine file with import options (IO-07): short stitches dropped, same-colour
    /// blocks merged, colours mapped to a thread chart (built-in or a user chart of this
    /// session; an unknown id keeps the colours, see [`Engine::last_import_report`]), lenient
    /// reading. Then as [`Engine::import_machine_file`] (one undo step).
    pub fn import_machine_file_with(
        &mut self,
        file_name: &str,
        bytes: &[u8],
        options: &MachineImportOptions,
    ) -> Result<Vec<ObjectId>> {
        self.import_report = None;
        let chart = options.thread_chart.as_deref().and_then(|id| self.thread_chart(id));
        let read = kasnak_formats::read_any_with_options(bytes, Some(file_name), options, chart.as_ref())
            .map_err(|e| match e {
                Error::Unsupported(_) => Error::Unsupported(format!("unknown machine format: {file_name}")),
                other => other,
            })?;
        let ids = self.add_machine_pattern(file_name, &read.pattern)?;
        self.import_report = Some(read.report);
        Ok(ids)
    }

    /// What the import options of the last machine-file import changed (removed stitches,
    /// merged blocks, mapped threads, largest ΔE) and what a lenient read skipped. `None` when
    /// the last file opened or imported was not a machine file (any other open, `.kas`, SVG,
    /// PDF, a failed import, or a new design clears it).
    pub fn last_import_report(&self) -> Option<ImportReport> {
        self.import_report.clone()
    }

    /// Read a user thread chart file (CO-05): `.kasthreads` / `.json` or CSV (see
    /// `kasnak_threads::parse_chart_file`). Pure; give the chart to [`Engine::set_user_charts`]
    /// to use it.
    pub fn parse_thread_chart(file_name: &str, bytes: &[u8]) -> Result<kasnak_threads::ImportedChart> {
        kasnak_threads::parse_chart_file(file_name, bytes)
    }

    /// Conversion table from chart `from_id` to chart `to_id` (CO-06): every thread of the first
    /// chart with its nearest thread of the second (CIEDE2000). Ids are looked up like every
    /// chart id (built-in charts first, then the user charts of this session); an unknown id is
    /// `Error::Invalid`.
    pub fn conversion_table(&self, from_id: &str, to_id: &str) -> Result<Vec<kasnak_threads::ConversionRow>> {
        let find = |id: &str| {
            self.thread_chart(id).ok_or_else(|| {
                let known: Vec<String> = self.all_thread_charts().into_iter().map(|c| c.id).collect();
                Error::Invalid(format!("unknown thread chart \"{id}\" (known: {})", known.join(", ")))
            })
        };
        let (from, to) = (find(from_id)?, find(to_id)?);
        Ok(kasnak_threads::conversion_table(&from, &to))
    }

    /// Import vector artwork like an SVG (one undo step): PDF and Adobe Illustrator (PDF-based)
    /// files (IO-02), DXF drawings (`.dxf`, IO-03) and SVG (`.svg`). Anything starting with
    /// `%PDF` is read as PDF whatever its name.
    pub fn import_vector(
        &mut self,
        file_name: &str,
        bytes: &[u8],
        options: &SvgImportOptions,
    ) -> Result<Vec<ObjectId>> {
        self.import_report = None;
        let lower = file_name.to_ascii_lowercase();
        if lower.ends_with(".svg") && !bytes.starts_with(b"%PDF") {
            let text = std::str::from_utf8(bytes).map_err(|e| Error::Parse(e.to_string()))?;
            return self.import_svg(text, options);
        }
        if lower.ends_with(".dxf") && !bytes.starts_with(b"%PDF") {
            let (objects, threads) = kasnak_svg::import_dxf(bytes, options)?;
            return self.add_imported(objects, &threads, "Import DXF");
        }
        let (objects, threads) = kasnak_svg::import_pdf(bytes, options)?;
        let label = if lower.ends_with(".ai") { "Import AI" } else { "Import PDF" };
        self.add_imported(objects, &threads, label)
    }

    /// SVG / DXF of object outlines, stitch lines or appliqué cut pieces (OU-11, AP-05), in the
    /// threads of `options.colorway`. Text objects are passed as their glyph outlines
    /// ([`Engine::outline_of`], flattened at 0.02 mm); text whose outline cannot be built is
    /// left out.
    pub fn export_vector(&mut self, options: &VectorExportOptions) -> Result<Vec<u8>> {
        self.check_colorway(options.colorway)?;
        let pattern = match options.content {
            crate::VectorContent::Stitches => Some(self.colorway_pattern(options.colorway)?),
            _ => None,
        };
        let design = self.design.clone();
        let mut prepared: Vec<(ObjectId, Vec<Polyline>)> = Vec::new();
        for o in design.objects.iter().filter(|o| o.visible && matches!(o.shape, Shape::Text(_))) {
            if let Ok(path) = self.outline_of(&[o.id]) {
                prepared.push((o.id, path.flatten(VECTOR_FLATTEN_MM)));
            }
        }
        kasnak_svg::export_vector(&design, pattern.as_deref(), &prepared, options)
    }

    /// A printable PDF (OU-04 worksheet, OU-05 approval sheet, OU-07 true-size placement print;
    /// D-50) of the design in `request.colorway`, with the engine's numbers: the colorway
    /// pattern, time estimate, thread usage per palette slot, the palette slot of each colour
    /// block and the resolved machine, hoop and fabric. `logo` (OU-06) and `mockup` (approval
    /// sheet, D-37) are PNG / JPEG bytes.
    pub fn report(
        &mut self,
        request: &kasnak_report::ReportRequest,
        logo: Option<&[u8]>,
        mockup: Option<&[u8]>,
    ) -> Result<Vec<u8>> {
        let colorway = request.colorway;
        self.check_colorway(colorway)?;
        let pattern = self.colorway_pattern(colorway)?;
        let design = self.design.clone();
        let mut stats = kasnak_report::ReportStats::from_pattern(&design, &pattern, colorway);
        stats.estimated_seconds = crate::TimeModel::for_machine(&self.machine()).estimate(&pattern);
        stats.thread_usage = self
            .thread_usage_for(colorway, &crate::UsageModel::default())?
            .into_iter()
            .map(|u| kasnak_report::ThreadUsage {
                thread: u.thread,
                stitches: u.stitches,
                top_m: u.top_m,
                bobbin_m: u.bobbin_m,
            })
            .collect();
        stats.block_slots = self.block_palette_slots_for(colorway)?;
        stats.palette = design.colorway_palette(colorway);
        stats.machine = Some(self.machine());
        stats.hoop = self.hoop();
        stats.fabric = Some(self.fabric());
        kasnak_report::report(&design, &pattern, &stats, request, logo, mockup)
    }

    /// Auto-digitize (or digitize a region, or preview colours) with `options`, finding
    /// `thread_chart` among the user's charts too (D-51). Built-in ids go straight to
    /// `kasnak-image`; for a user chart the image is digitized with the image colours and
    /// every thread is then replaced by its nearest chart thread (CIEDE2000), threads that
    /// land on the same chart thread are merged.
    pub(crate) fn with_user_chart<T>(
        &self,
        options: &AutoDigitizeOptions,
        run: impl FnOnce(&AutoDigitizeOptions) -> Result<T>,
        map: impl FnOnce(T, &ThreadChart) -> T,
    ) -> Result<T> {
        let user = options
            .thread_chart
            .as_deref()
            .map(str::trim)
            .filter(|id| !id.is_empty() && kasnak_threads::chart_by_id(id).is_none())
            .and_then(|id| self.user_charts.iter().find(|c| c.id == id));
        let Some(chart) = user else { return run(options) };
        if chart.threads.is_empty() {
            return Err(Error::Invalid(format!("thread chart \"{}\" has no threads", chart.id)));
        }
        let plain = AutoDigitizeOptions { thread_chart: None, ..options.clone() };
        Ok(map(run(&plain)?, chart))
    }

    /// [`Engine::preview_colors`] that also finds the user's charts of this session (D-51):
    /// with a user chart the palette and thread names come from the chart (the preview image
    /// keeps the reduced image colours).
    pub fn preview_colors_with_user_charts(
        &self,
        image: &[u8],
        options: &AutoDigitizeOptions,
    ) -> Result<ColorPreview> {
        self.with_user_chart(
            options,
            |o| kasnak_image::preview_colors(image, o),
            |mut p, chart| {
                let mut palette = Vec::with_capacity(p.palette.len());
                let mut names = Vec::with_capacity(p.palette.len());
                for hex in &p.palette {
                    let t = kasnak_core::Rgb::from_hex(hex)
                        .and_then(|c| kasnak_threads::nearest_thread(c, &chart.threads))
                        .and_then(|i| chart.threads.get(i));
                    match t {
                        Some(t) => {
                            palette.push(t.color.to_hex());
                            names.push(t.name.clone());
                        }
                        None => {
                            palette.push(hex.clone());
                            names.push(String::new());
                        }
                    }
                }
                p.palette = palette;
                p.thread_names = names;
                p
            },
        )
    }
}

/// Replace every thread by its nearest thread of `chart` (CIEDE2000) and merge threads that
/// land on the same chart thread; objects are renumbered.
pub(crate) fn map_to_chart(
    (mut objects, threads): (Vec<Object>, Vec<Thread>),
    chart: &ThreadChart,
) -> (Vec<Object>, Vec<Thread>) {
    let mut out: Vec<Thread> = Vec::new();
    let mut remap: Vec<usize> = Vec::with_capacity(threads.len());
    for t in &threads {
        let mapped = kasnak_threads::nearest_thread(t.color, &chart.threads)
            .and_then(|i| chart.threads.get(i))
            .cloned()
            .unwrap_or_else(|| t.clone());
        let k = match out.iter().position(|x| *x == mapped) {
            Some(k) => k,
            None => {
                out.push(mapped);
                out.len() - 1
            }
        };
        remap.push(k);
    }
    for o in &mut objects {
        o.thread = remap.get(o.thread).copied().unwrap_or(0);
    }
    (objects, out)
}

/// Convert a `.kas` design or a machine file to a machine file (LB-03 batch conversion; no
/// engine state). See [`convert_file_with`]; this variant knows only the built-in thread charts.
pub fn convert_file(
    name: &str,
    bytes: &[u8],
    format: Format,
    machine: &kasnak_core::MachineProfile,
    import: &MachineImportOptions,
) -> Result<Vec<u8>> {
    convert_file_with(name, bytes, format, machine, import, &[])
}

/// Convert one file for batch conversion (LB-03):
///
/// - `.kas`: the design is generated and planned **for `machine`** (its machine setting is
///   replaced by a copy of `machine`) and written like [`Engine::export`] (main colorway);
/// - machine files: read with the import options `import` (IO-07; `thread_chart` is looked up
///   among the built-in charts, then `user_charts`) and written for `machine` as they are
///   (stitches unchanged; the writer applies the machine's trim and jump limits);
/// - `.emb` is refused with [`EMB_UNSUPPORTED`], anything else is `Error::Unsupported`.
///
/// The written file carries the design name or the file's label (else the file name) and, on
/// native targets, the current time.
pub fn convert_file_with(
    name: &str,
    bytes: &[u8],
    format: Format,
    machine: &kasnak_core::MachineProfile,
    import: &MachineImportOptions,
    user_charts: &[ThreadChart],
) -> Result<Vec<u8>> {
    let lower = name.to_ascii_lowercase();
    if lower.ends_with(".emb") || kasnak_file::is_emb(bytes) {
        return Err(Error::Unsupported(EMB_UNSUPPORTED.into()));
    }
    let (machine, _) = sanitize_machine(machine);
    if lower.ends_with(".kas") {
        let file = kasnak_file::load_kas_file(bytes)?;
        let mut design = file.design;
        design.settings.machine = machine.id.clone();
        design.settings.custom_machine = Some(machine);
        let mut engine = Engine::with_design(design);
        if engine.stitch_pattern()?.stitch_count() == 0 {
            return Err(Error::Invalid(format!("{name} contains no stitches")));
        }
        return engine.export(format);
    }
    if kasnak_formats::detect(bytes, Some(name)).is_none() {
        return Err(unknown_file(name, bytes));
    }
    let chart = import.thread_chart.as_deref().and_then(|id| find_chart(id, user_charts));
    let read = kasnak_formats::read_any_with_options(bytes, Some(name), import, chart.as_ref())?;
    if !read.pattern.commands.iter().any(|c| c.kind == CmdKind::Stitch) {
        return Err(Error::Invalid(format!("{name} contains no stitches")));
    }
    let label = read.pattern.name.trim();
    let options = kasnak_formats::WriteOptions {
        name: Some(if label.is_empty() { file_stem(name).to_string() } else { label.to_string() }),
        timestamp: current_timestamp(),
    };
    kasnak_formats::write_with_options(format, &read.pattern, &machine, &options)
}
