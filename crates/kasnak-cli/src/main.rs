//! `kasnak` command-line tool (owned by the **engine team**). See `docs/cli.md`.
//!
//! Exit codes: `0` success, `1` failure (I/O, unsupported or invalid input, engine error),
//! `2` invalid command line (reported by clap).

use anyhow::{Context, Result, anyhow, bail};
use clap::{Args, Parser, Subcommand, ValueEnum};
use kasnak_engine::core::{
    Command, FontRef, GlyphStitch, MachineProfile, Object, SatinParams, Shape, StitchKind, TextSpec,
};
use kasnak_engine::{
    AutoDigitizeOptions, DigitizeStyle, Engine, Format, RenderOptions, Severity, SvgImportOptions,
};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

mod check;
mod measure;

#[derive(Parser, Debug)]
#[command(
    name = "kasnak",
    version,
    about = "Kasnak: free machine-embroidery design tool (command line)",
    long_about = "Kasnak: free machine-embroidery design tool (command line).\n\n\
        Convert machine files, turn SVG drawings, images and text into stitches, render \
        previews and inspect designs. Output formats are chosen by file extension: \
        .vp3 .dst .pes .jef .exp (machine files), .kas (Kasnak design), .png (preview).",
    after_help = "Examples:\n  kasnak convert flower.dst flower.vp3\n  kasnak stitch logo.svg -o logo.pes --width 80\n  \
        kasnak text \"Ayşe\" -o name.vp3 --height 15\n  kasnak info design.kas\n  kasnak list machines"
)]
struct Cli {
    /// Only print errors.
    #[arg(short, long, global = true)]
    quiet: bool,
    #[command(subcommand)]
    command: Cmd,
}

/// Machine / fabric / hoop selection for commands that build a design.
#[derive(Args, Debug, Default, Clone)]
struct DesignOpts {
    /// Machine profile id (see `kasnak list machines`). Default: the design's machine, or a
    /// generic machine for the output format.
    #[arg(long, value_name = "ID")]
    machine: Option<String>,
    /// Fabric profile id (see `kasnak list fabrics`).
    #[arg(long, value_name = "ID")]
    fabric: Option<String>,
    /// Hoop id of the machine (see `kasnak list machines`); enables the hoop-size check.
    #[arg(long, value_name = "ID")]
    hoop: Option<String>,
    /// Colorway of a .kas design for machine-file and PNG outputs: 1 = its first alternative
    /// colorway, 0 = the main palette (default).
    #[arg(long, value_name = "N", default_value_t = 0)]
    colorway: usize,
}

/// `--colorway N` (1-based, 0 = main) as the engine's colorway index.
fn colorway_index(n: usize) -> Option<usize> {
    n.checked_sub(1)
}

/// `--colors auto|N` as `max_colors` (0 = automatic).
fn parse_colors(s: &str) -> std::result::Result<usize, String> {
    if s.eq_ignore_ascii_case("auto") {
        return Ok(0);
    }
    match s.parse::<usize>() {
        Ok(n) if n >= 1 => Ok(n),
        _ => Err("expected \"auto\" or a number of colors of at least 1".into()),
    }
}

/// Machine-file import options (IO-07) for commands that read machine files.
#[derive(Args, Debug, Default, Clone)]
struct ImportOpts {
    /// Drop stitches shorter than this many mm from machine files.
    #[arg(long, value_name = "MM")]
    min_stitch: Option<f64>,
    /// Merge consecutive colour blocks of the same colour (and stops) in machine files.
    #[arg(long)]
    merge_colors: bool,
    /// Map machine-file colours to this thread chart id (see `kasnak list charts`).
    #[arg(long, value_name = "ID")]
    chart: Option<String>,
    /// Read past recoverable errors in damaged or unusual machine files.
    #[arg(long)]
    lenient: bool,
}

impl ImportOpts {
    fn options(&self) -> Result<kasnak_engine::MachineImportOptions> {
        if let Some(m) = self.min_stitch
            && !(m.is_finite() && m >= 0.0)
        {
            bail!("--min-stitch must be a number of millimetres (0 or more)");
        }
        if let Some(c) = &self.chart
            && kasnak_engine::find_chart(c, &[]).is_none()
        {
            let ids: Vec<String> = Engine::thread_charts().into_iter().map(|c| c.id).collect();
            bail!("unknown thread chart \"{c}\"; available: {}", ids.join(", "));
        }
        Ok(kasnak_engine::MachineImportOptions {
            min_stitch: self.min_stitch.unwrap_or(0.0),
            merge_same_color: self.merge_colors,
            thread_chart: self.chart.clone(),
            lenient: self.lenient,
        })
    }
}

#[derive(ValueEnum, Clone, Copy, Debug, PartialEq, Eq)]
enum ReportKindArg {
    Worksheet,
    Approval,
    Placement,
}

#[derive(ValueEnum, Clone, Copy, Debug, PartialEq, Eq)]
enum StyleArg {
    Auto,
    Logo,
    Illustration,
    Photo,
    /// Faceless portrait of the people in a photo.
    Portrait,
}

#[derive(ValueEnum, Clone, Copy, Debug, PartialEq, Eq)]
enum PageArg {
    A4,
    Letter,
}

#[derive(ValueEnum, Clone, Copy, Debug, PartialEq, Eq)]
enum UnitsArg {
    Mm,
    Inch,
}

#[derive(ValueEnum, Clone, Copy, Debug, PartialEq, Eq)]
enum LanguageArg {
    En,
    Tr,
}

#[derive(ValueEnum, Clone, Copy, Debug, PartialEq, Eq)]
enum ContentArg {
    Outlines,
    Stitches,
    AppliquePieces,
}

#[derive(Subcommand, Debug)]
enum Cmd {
    /// Convert a machine embroidery file to another format (chosen by the output extension).
    ///
    /// Machine-to-machine conversion keeps the stitches as they are. An output ending in .kas
    /// or .png imports the file first.
    Convert {
        /// Input machine file (.dst, .vp3, .pes, .jef, .exp) or .kas design.
        input: PathBuf,
        /// Output file (.dst, .vp3, .pes, .jef, .exp, .kas or .png).
        output: PathBuf,
        /// Machine profile used by the writer (default: a generic machine for the format).
        #[arg(long, value_name = "ID")]
        machine: Option<String>,
        #[command(flatten)]
        import: ImportOpts,
    },
    /// Generate stitches from an SVG drawing, a .kas design or a machine file.
    Stitch {
        /// Input file (.svg, .kas, or a machine file).
        input: PathBuf,
        /// Output file (.vp3, .dst, .pes, .jef, .exp, .kas or .png).
        #[arg(short, long)]
        output: PathBuf,
        /// Scale the design to this width in mm (keeps the aspect ratio).
        #[arg(long, value_name = "MM")]
        width: Option<f64>,
        #[command(flatten)]
        design: DesignOpts,
    },
    /// Render a design or machine file to a PNG image.
    Preview {
        /// Input file (.kas, .svg or a machine file).
        input: PathBuf,
        /// Output PNG file.
        #[arg(short, long)]
        output: PathBuf,
        /// Maximum image width and height in pixels.
        #[arg(long, default_value_t = 800, value_name = "PX")]
        size: u32,
        /// Flat colored lines instead of the realistic thread look.
        #[arg(long)]
        flat: bool,
        /// Also draw jumps.
        #[arg(long)]
        jumps: bool,
        /// Colorway of a .kas design: 1 = its first alternative colorway, 0 = main palette.
        #[arg(long, value_name = "N", default_value_t = 0)]
        colorway: usize,
    },
    /// Print a PDF report of a design: production worksheet, customer approval sheet or
    /// true-size placement print.
    Report {
        /// Input file (.kas, .svg or a machine file).
        input: PathBuf,
        /// Output PDF file.
        #[arg(short, long)]
        output: PathBuf,
        /// Which report.
        #[arg(long, value_enum, default_value_t = ReportKindArg::Worksheet)]
        kind: ReportKindArg,
        /// Colorway of a .kas design: 1 = its first alternative colorway, 0 = main palette.
        #[arg(long, value_name = "N", default_value_t = 0)]
        colorway: usize,
        /// Paper size.
        #[arg(long, value_enum, default_value_t = PageArg::A4)]
        page: PageArg,
        /// Units of sizes and thread lengths.
        #[arg(long, value_enum, default_value_t = UnitsArg::Mm)]
        units: UnitsArg,
        /// Label language.
        #[arg(long, value_enum, default_value_t = LanguageArg::En)]
        language: LanguageArg,
        /// Company name for the header.
        #[arg(long, value_name = "NAME")]
        company: Option<String>,
        /// Company logo (PNG or JPEG).
        #[arg(long, value_name = "FILE")]
        logo: Option<PathBuf>,
        /// Customer name.
        #[arg(long, value_name = "NAME")]
        customer: Option<String>,
        /// Notes printed on the report.
        #[arg(long)]
        notes: Option<String>,
        /// Product mock-up for the approval sheet (PNG or JPEG).
        #[arg(long, value_name = "FILE")]
        mockup: Option<PathBuf>,
    },
    /// Export outlines, stitch lines or appliqué cut pieces as SVG or DXF (format by extension).
    Vector {
        /// Input file (.kas, .svg or a machine file).
        input: PathBuf,
        /// Output file (.svg or .dxf).
        #[arg(short, long)]
        output: PathBuf,
        /// What to export.
        #[arg(long, value_enum, default_value_t = ContentArg::Outlines)]
        content: ContentArg,
        /// Mirror horizontally (cutting from the back of the fabric).
        #[arg(long)]
        mirror: bool,
        /// Colorway of a .kas design: 1 = its first alternative colorway, 0 = main palette.
        #[arg(long, value_name = "N", default_value_t = 0)]
        colorway: usize,
    },
    /// Turn an image (PNG, JPEG, WebP, BMP) into an embroidery design.
    Digitize {
        /// Input image.
        image: PathBuf,
        /// Output file (.vp3, .dst, .pes, .jef, .exp, .kas or .png).
        #[arg(short, long)]
        output: PathBuf,
        /// Design width in mm [default: 80; portrait: 90 mm tall].
        #[arg(long, value_name = "MM", conflicts_with = "height")]
        width: Option<f64>,
        /// Design height in mm (the width follows the picture).
        #[arg(long, value_name = "MM")]
        height: Option<f64>,
        /// Kind of picture: portrait = faceless portrait of the people in a photo.
        #[arg(long, value_enum, default_value_t = StyleArg::Auto)]
        style: StyleArg,
        /// Number of thread colors: "auto" (the picture's own count, up to 12) or at most N.
        #[arg(long, default_value = "auto", value_name = "N|auto", value_parser = parse_colors)]
        colors: usize,
        /// Level of detail from 0.0 (simple shapes) to 1.0 (fine detail).
        #[arg(long, default_value_t = 0.5, value_name = "X")]
        detail: f64,
        /// Portrait detail level: 1 silhouettes, 2 + glasses and beards, 3 + moustaches and
        /// lines (default), 4–5 more lines.
        #[arg(long, value_name = "1-5", value_parser = clap::value_parser!(u8).range(1..=5))]
        portrait_detail: Option<u8>,
        /// Keep the image background instead of removing it.
        #[arg(long)]
        keep_background: bool,
        /// Add running-stitch outlines around fills.
        #[arg(long)]
        outlines: bool,
        #[command(flatten)]
        design: DesignOpts,
    },
    /// Create a lettering design. Use "\n" in the text for a new line.
    Text {
        /// The text to stitch.
        text: String,
        /// Output file (.vp3, .dst, .pes, .jef, .exp, .kas or .png).
        #[arg(short, long)]
        output: PathBuf,
        /// Height of capital letters in mm.
        #[arg(long, default_value_t = 10.0, value_name = "MM")]
        height: f64,
        /// Built-in font name or installed system font family (see `kasnak list fonts`).
        #[arg(long, value_name = "NAME")]
        font: Option<String>,
        /// How glyphs are stitched.
        #[arg(long, value_enum, default_value_t = StitchArg::Auto)]
        stitch: StitchArg,
        #[command(flatten)]
        design: DesignOpts,
    },
    /// Show statistics and quality warnings of a design or machine file.
    Info {
        /// Input file (.kas, .svg or a machine file).
        file: PathBuf,
        /// Print JSON instead of text.
        #[arg(long)]
        json: bool,
        #[command(flatten)]
        design: DesignOpts,
    },
    /// Write a PNG thumbnail (freedesktop thumbnailer contract: input, output, size).
    ///
    /// For `.kas` files the image stored in the file is scaled (fast, no stitch generation:
    /// `thumbnail.jpg`, else `preview.png`);
    /// other files, and `.kas` files without a stored image, are rendered.
    Thumbnail {
        /// Input file (.kas, .svg or a machine file).
        input: PathBuf,
        /// Output PNG file.
        output: PathBuf,
        /// Maximum width and height in pixels.
        #[arg(default_value_t = 256)]
        size: u32,
    },
    /// List machines (by brand and model), fabrics, formats, fonts or thread charts.
    List {
        #[arg(value_enum)]
        what: ListWhat,
        /// Machines only: those whose brand, model, id or class contains this text.
        search: Option<String>,
    },
    /// Measure the stitch stream of a machine file or design the same way for any program:
    /// cuts, connectors, locks, stitch lengths, density, travel, piles, sewing time
    /// (docs/quality/benchmark-method.md).
    Measure {
        /// Machine file (.vp3 .dst .pes .jef .exp …), .kas design or .svg drawing.
        file: PathBuf,
        /// Machine profile id (see `kasnak list machines`): also counts stitches over its
        /// longest stitch. Default for designs: the design's machine.
        #[arg(long, value_name = "ID")]
        machine: Option<String>,
        /// The design a machine file was sewn from (.kas or .svg), for needle points outside
        /// the outlines and bare cloth. The stream is moved so its needle drops are centred
        /// on Kasnak's own stitching of that design.
        #[arg(long, value_name = "FILE")]
        design: Option<PathBuf>,
        /// List each run of visible travel (needs a design: a .kas / .svg file or --design)
        /// with the objects it leaves and reaches and the step that laid it.
        #[arg(long)]
        travel: bool,
        /// Print JSON instead of text.
        #[arg(long)]
        json: bool,
    },
    /// Lettering census: set every letter and digit of built-in fonts as lettering with the
    /// default settings and count the faults per font (outside points, cuts inside letters,
    /// visible travel, bare cloth, short stitches, piled satin).
    Census {
        /// `all` or built-in font names separated by commas (see `kasnak list fonts`).
        #[arg(long, default_value = "all", value_name = "all|NAME")]
        fonts: String,
        /// Cap heights in mm, separated by commas.
        #[arg(long, value_delimiter = ',', default_value = "8,15", value_name = "MM")]
        sizes: Vec<f64>,
        /// Characters to check instead of the letters, digits and Turkish letters (for example
        /// Chinese, Japanese or Korean ones).
        #[arg(long, value_name = "TEXT")]
        chars: Option<String>,
        /// Print JSON (every letter) instead of the table.
        #[arg(long)]
        json: bool,
    },
    /// Check a design for problems before sewing (exit status 1 when errors or warnings remain).
    Check(check::CheckArgs),
}

#[derive(ValueEnum, Clone, Copy, Debug, PartialEq, Eq)]
enum StitchArg {
    Auto,
    Satin,
    Fill,
    Run,
}

#[derive(ValueEnum, Clone, Copy, Debug, PartialEq, Eq)]
enum ListWhat {
    Machines,
    Fabrics,
    Formats,
    Fonts,
    Charts,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e:#}");
            ExitCode::from(1)
        }
    }
}

/// Printer that respects `--quiet`.
struct Out {
    quiet: bool,
}

impl Out {
    fn line(&self, s: impl AsRef<str>) {
        if !self.quiet {
            println!("{}", s.as_ref());
        }
    }
}

fn run(cli: Cli) -> Result<()> {
    let out = Out { quiet: cli.quiet };
    match cli.command {
        Cmd::Convert { input, output, machine, import } => {
            convert(&out, &input, &output, machine.as_deref(), &import.options()?)
        }
        Cmd::Stitch { input, output, width, design } => {
            let mut engine = Engine::new();
            load_input(&mut engine, &input, width)?;
            apply_design_opts(&mut engine, &design, Some(&output))?;
            if let Some(w) = width
                && !is_svg(&input)
            {
                scale_to_width(&mut engine, w)?;
            }
            write_output(&out, &mut engine, &output, &design, PngOpts::default())
        }
        Cmd::Preview { input, output, size, flat, jumps, colorway } => {
            if ext_of(&output) != "png" {
                bail!("preview writes PNG images; use an output name ending in .png");
            }
            let mut engine = Engine::new();
            load_input(&mut engine, &input, None)?;
            let png = PngOpts { size, flat, jumps };
            write_output(&out, &mut engine, &output, &DesignOpts { colorway, ..Default::default() }, png)
        }
        Cmd::Report {
            input,
            output,
            kind,
            colorway,
            page,
            units,
            language,
            company,
            logo,
            customer,
            notes,
            mockup,
        } => {
            let mut engine = Engine::new();
            load_input(&mut engine, &input, None)?;
            let request = kasnak_engine::ReportRequest {
                kind: match kind {
                    ReportKindArg::Worksheet => kasnak_engine::ReportKind::Worksheet,
                    ReportKindArg::Approval => kasnak_engine::ReportKind::Approval,
                    ReportKindArg::Placement => kasnak_engine::ReportKind::Placement,
                },
                colorway: colorway_index(colorway),
                page: match page {
                    PageArg::A4 => kasnak_engine::PageSize::A4,
                    PageArg::Letter => kasnak_engine::PageSize::Letter,
                },
                units: match units {
                    UnitsArg::Mm => kasnak_engine::Units::Mm,
                    UnitsArg::Inch => kasnak_engine::Units::Inch,
                },
                language: match language {
                    LanguageArg::En => kasnak_engine::Language::En,
                    LanguageArg::Tr => kasnak_engine::Language::Tr,
                },
                company,
                customer,
                notes,
                ..Default::default()
            };
            let logo = logo.as_deref().map(read_file).transpose()?;
            let mockup = mockup.as_deref().map(read_file).transpose()?;
            let pdf = engine
                .report(&request, logo.as_deref(), mockup.as_deref())
                .map_err(engine_error)
                .context("could not build the report")?;
            write_file(&output, &pdf)?;
            out.line(format!(
                "Wrote {} ({:?} report, {} KB)",
                output.display(),
                kind,
                pdf.len().div_ceil(1024)
            ));
            Ok(())
        }
        Cmd::Vector { input, output, content, mirror, colorway } => {
            let format = match ext_of(&output).as_str() {
                "svg" => kasnak_engine::VectorFormat::Svg,
                "dxf" => kasnak_engine::VectorFormat::Dxf,
                _ => bail!("vector writes .svg or .dxf files; use an output name ending in one of them"),
            };
            let mut engine = Engine::new();
            load_input(&mut engine, &input, None)?;
            let options = kasnak_engine::VectorExportOptions {
                format,
                content: match content {
                    ContentArg::Outlines => kasnak_engine::VectorContent::Outlines,
                    ContentArg::Stitches => kasnak_engine::VectorContent::Stitches,
                    ContentArg::AppliquePieces => kasnak_engine::VectorContent::AppliquePieces,
                },
                mirror,
                colorway: colorway_index(colorway),
            };
            let bytes = engine
                .export_vector(&options)
                .map_err(engine_error)
                .context("could not export the vector file")?;
            write_file(&output, &bytes)?;
            out.line(format!("Wrote {} ({:?})", output.display(), content));
            Ok(())
        }
        Cmd::Digitize {
            image,
            output,
            width,
            height,
            style,
            colors,
            detail,
            portrait_detail,
            keep_background,
            outlines,
            design,
        } => {
            // A faceless portrait is a chest print: 90 mm tall unless a size is given.
            let height = height.or((width.is_none() && style == StyleArg::Portrait).then_some(90.0));
            let width = width.unwrap_or(80.0);
            if !(width.is_finite() && width > 0.0) {
                bail!("--width must be a positive number of millimetres");
            }
            if height.is_some_and(|h| !(h.is_finite() && h > 0.0)) {
                bail!("--height must be a positive number of millimetres");
            }
            let bytes = read_file(&image)?;
            let mut engine = Engine::new();
            apply_design_opts(&mut engine, &design, Some(&output))?;
            let options = AutoDigitizeOptions {
                width_mm: width,
                height_mm: height,
                style: match style {
                    StyleArg::Auto => DigitizeStyle::Auto,
                    StyleArg::Logo => DigitizeStyle::Logo,
                    StyleArg::Illustration => DigitizeStyle::Illustration,
                    StyleArg::Photo => DigitizeStyle::Photo,
                    StyleArg::Portrait => DigitizeStyle::Portrait,
                },
                max_colors: colors,
                detail: detail.clamp(0.0, 1.0),
                portrait_detail,
                remove_background: !keep_background,
                outlines,
                ..Default::default()
            };
            engine
                .auto_digitize(&bytes, &options)
                .map_err(engine_error)
                .with_context(|| format!("could not digitize {}", image.display()))?;
            write_output(&out, &mut engine, &output, &design, PngOpts::default())
        }
        Cmd::Text { text, output, height, font, stitch, design } => {
            if !(height.is_finite() && height > 0.0) {
                bail!("--height must be a positive number of millimetres");
            }
            let mut engine = Engine::new();
            apply_design_opts(&mut engine, &design, Some(&output))?;
            let font = match font {
                None => FontRef::default(),
                Some(name) if Engine::fonts().builtin.iter().any(|f| f.eq_ignore_ascii_case(&name)) => {
                    FontRef::Builtin { name: name.to_ascii_lowercase() }
                }
                Some(family) => FontRef::System { family, bold: false, italic: false },
            };
            let spec = TextSpec {
                text: text.replace("\\n", "\n"),
                font,
                height_mm: height,
                glyph_stitch: match stitch {
                    StitchArg::Auto => GlyphStitch::Auto,
                    StitchArg::Satin => GlyphStitch::Satin,
                    StitchArg::Fill => GlyphStitch::Fill,
                    StitchArg::Run => GlyphStitch::Run,
                },
                ..Default::default()
            };
            let object = Object::new(Shape::Text(spec), StitchKind::Satin(SatinParams::default()), 0)
                .with_name("Text");
            engine.apply(Command::AddObject { object, index: None }).map_err(engine_error)?;
            center_on_hoop(&mut engine)?;
            let title: String = text.replace("\\n", " ").chars().take(40).collect();
            let mut meta = engine.design().meta.clone();
            meta.name = title.trim().to_string();
            engine.apply(Command::SetMeta { meta }).map_err(engine_error)?;
            write_output(&out, &mut engine, &output, &design, PngOpts::default())
        }
        Cmd::Info { file, json, design } => info(&out, &file, json, &design),
        Cmd::Thumbnail { input, output, size } => thumbnail(&input, &output, size),
        Cmd::List { what, search } => {
            list(what, search.as_deref());
            Ok(())
        }
        Cmd::Measure { file, machine, design, travel, json } => {
            measure::measure(&out, &file, machine.as_deref(), design.as_deref(), travel, json)
        }
        Cmd::Census { fonts, sizes, chars, json } => {
            measure::census(&out, &fonts, &sizes, chars.as_deref(), json)
        }
        Cmd::Check(args) => check::run(args).map(|code| {
            if code != 0 {
                std::process::exit(code)
            }
        }),
    }
}

// ----- helpers ---------------------------------------------------------------------------------

/// Turn an engine error into a friendly message.
fn engine_error(e: kasnak_engine::core::Error) -> anyhow::Error {
    match e {
        kasnak_engine::core::Error::NotImplemented(what) => {
            anyhow!("this feature is not available in this build yet ({what})")
        }
        other => anyhow!("{other}"),
    }
}

fn ext_of(path: &Path) -> String {
    path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase()
}

fn is_svg(path: &Path) -> bool {
    ext_of(path) == "svg"
}

fn file_name(path: &Path) -> String {
    path.file_name().and_then(|n| n.to_str()).unwrap_or("input").to_string()
}

fn read_file(path: &Path) -> Result<Vec<u8>> {
    std::fs::read(path).with_context(|| format!("could not read {}", path.display()))
}

fn write_file(path: &Path, bytes: &[u8]) -> Result<()> {
    std::fs::write(path, bytes).with_context(|| format!("could not write {}", path.display()))
}

/// Load `.kas`, `.svg` or a machine file into `engine`.
fn load_input(engine: &mut Engine, path: &Path, svg_width: Option<f64>) -> Result<()> {
    if let Some(w) = svg_width
        && !(w.is_finite() && w > 0.0)
    {
        bail!("--width must be a positive number of millimetres");
    }
    let bytes = read_file(path)?;
    let name = file_name(path);
    match ext_of(path).as_str() {
        "emb" => {
            engine.import_file(&name, &bytes).map_err(engine_error)?;
        }
        "pdf" | "ai" | "dxf" => {
            engine
                .import_file(&name, &bytes)
                .map_err(engine_error)
                .with_context(|| format!("could not import {}", path.display()))?;
        }
        "kas" => engine
            .load_kas(&bytes)
            .map_err(engine_error)
            .with_context(|| format!("could not open {}", path.display()))?,
        "svg" => {
            let text =
                String::from_utf8(bytes).with_context(|| format!("{} is not UTF-8 text", path.display()))?;
            let options = SvgImportOptions { target_width_mm: svg_width, center: true };
            engine
                .import_svg(&text, &options)
                .map_err(engine_error)
                .with_context(|| format!("could not import {}", path.display()))?;
        }
        _ => {
            if kasnak_formats::detect(&bytes, Some(&name)).is_none() {
                bail!(
                    "{} is not a supported file (expected .kas, .svg or a machine file: {})",
                    path.display(),
                    machine_extensions()
                );
            }
            engine
                .import_machine_file(&name, &bytes)
                .map_err(engine_error)
                .with_context(|| format!("could not read {}", path.display()))?;
        }
    }
    Ok(())
}

fn machine_extensions() -> String {
    Format::ALL.iter().map(|f| format!(".{}", f.extension())).collect::<Vec<_>>().join(" ")
}

fn find_machine(id: &str) -> Result<MachineProfile> {
    Engine::machines().into_iter().find(|m| m.id == id).ok_or_else(|| {
        // MA-01: hundreds of machines; name the ones like it, not all of them.
        let q = id.to_lowercase();
        let like: Vec<String> = Engine::machines()
            .into_iter()
            .filter(|m| format!("{} {} {}", m.id, m.brand, m.model).to_lowercase().contains(&q))
            .take(10)
            .map(|m| m.id)
            .collect();
        let hint =
            if like.is_empty() { String::new() } else { format!("; did you mean {}", like.join(", ")) };
        anyhow!("unknown machine \"{id}\"{hint}; `kasnak list machines [SEARCH]` lists the machines")
    })
}

/// Whether the selected hoop can stay with machine `m`: one of its hoops, or the design's own
/// custom hoop (D-44: kept in the design, valid with every machine).
fn hoop_available(settings: &kasnak_engine::core::DesignSettings, m: &MachineProfile) -> bool {
    settings.hoop.as_ref().is_none_or(|h| {
        m.hoops.iter().any(|x| &x.id == h) || settings.custom_hoop.as_ref().is_some_and(|c| &c.id == h)
    })
}

/// Name of the selected hoop: the design's custom hoop or a hoop of `machine` (else its id).
fn hoop_name(settings: &kasnak_engine::core::DesignSettings, machine: &MachineProfile) -> Option<String> {
    let id = settings.hoop.as_ref()?;
    if let Some(c) = settings.custom_hoop.as_ref().filter(|c| &c.id == id) {
        let oval = if c.shape == kasnak_engine::core::HoopShape::Oval { ", oval" } else { "" };
        return Some(format!("{} ({:.0} × {:.0} mm{oval}, custom)", c.name, c.width, c.height));
    }
    Some(machine.hoops.iter().find(|h| &h.id == id).map_or(id.clone(), |h| h.name.clone()))
}

/// Apply `--machine`, `--fabric` and `--hoop` to the design settings.
/// Without `--machine`, a machine-file `output` whose format the design's machine cannot write
/// selects the first built-in machine for that format first (so `--hoop` is checked against it).
fn apply_design_opts(engine: &mut Engine, opts: &DesignOpts, output: Option<&Path>) -> Result<()> {
    let mut settings = engine.design().settings.clone();
    if let Some(m) = &opts.machine {
        settings.machine = find_machine(m)?.id;
    } else if let Some(format) = output.and_then(|p| Format::from_extension(&ext_of(p))) {
        let ext = format.extension();
        let current = find_machine(&settings.machine).unwrap_or_else(|_| engine.machine());
        if !current.formats.iter().any(|f| f == ext)
            && let Some(m) = Engine::machines().into_iter().find(|m| m.formats.iter().any(|f| f == ext))
        {
            if !hoop_available(&settings, &m) {
                settings.hoop = None;
            }
            settings.machine = m.id;
        }
    }
    if let Some(f) = &opts.fabric {
        if !Engine::fabrics().iter().any(|x| &x.id == f) {
            let ids: Vec<String> = Engine::fabrics().into_iter().map(|x| x.id).collect();
            bail!("unknown fabric \"{f}\"; available: {}", ids.join(", "));
        }
        settings.fabric = f.clone();
    }
    if let Some(h) = &opts.hoop {
        let machine = find_machine(&settings.machine).unwrap_or_else(|_| engine.machine());
        // The design's own custom hoop (D-44) is valid with every machine.
        let custom = settings.custom_hoop.as_ref().is_some_and(|c| &c.id == h);
        if !custom && !machine.hoops.iter().any(|x| &x.id == h) {
            let mut ids: Vec<String> = machine.hoops.iter().map(|x| x.id.clone()).collect();
            if let Some(c) = &settings.custom_hoop {
                ids.push(format!("{} (the design's own hoop \"{}\")", c.id, c.name));
            }
            bail!("machine \"{}\" has no hoop \"{h}\"; available: {}", machine.id, ids.join(", "));
        }
        settings.hoop = Some(h.clone());
    }
    if settings != engine.design().settings {
        engine.apply(Command::SetSettings { settings }).map_err(engine_error)?;
    }
    Ok(())
}

/// Move every object so the stitched design is centred on the origin (the hoop centre).
fn center_on_hoop(engine: &mut Engine) -> Result<()> {
    let b = engine.stitch_pattern().map_err(engine_error)?.bounds();
    if b.is_empty() {
        return Ok(());
    }
    let c = b.center();
    if c.length() < 0.05 {
        return Ok(());
    }
    let t = kasnak_engine::core::Affine::translate(-c.x, -c.y);
    let commands = engine
        .design()
        .objects
        .iter()
        .map(|o| {
            let mut o = o.clone();
            o.transform = o.transform.then(&t);
            Command::UpdateObject { object: o }
        })
        .collect();
    engine.apply(Command::Batch { commands, label: "Center".into() }).map_err(engine_error)?;
    Ok(())
}

/// Scale every object uniformly about the design centre so the design is `width` mm wide.
fn scale_to_width(engine: &mut Engine, width: f64) -> Result<()> {
    if !(width.is_finite() && width > 0.0) {
        bail!("--width must be a positive number of millimetres");
    }
    let b = engine.stitch_pattern().map_err(engine_error)?.bounds();
    if b.is_empty() || b.width() <= 0.0 {
        bail!("the design has no stitches to scale");
    }
    let s = width / b.width();
    let c = b.center();
    let t = kasnak_engine::core::Affine::translate(-c.x, -c.y)
        .then(&kasnak_engine::core::Affine::scale(s, s))
        .then(&kasnak_engine::core::Affine::translate(c.x, c.y));
    let commands = engine
        .design()
        .objects
        .iter()
        .map(|o| {
            let mut o = o.clone();
            o.transform = o.transform.then(&t);
            Command::UpdateObject { object: o }
        })
        .collect();
    engine.apply(Command::Batch { commands, label: "Scale".into() }).map_err(engine_error)?;
    Ok(())
}

#[derive(Debug, Clone, Copy)]
struct PngOpts {
    size: u32,
    flat: bool,
    jumps: bool,
}

impl Default for PngOpts {
    fn default() -> Self {
        PngOpts { size: 800, flat: false, jumps: false }
    }
}

/// Make sure the selected machine can write `format` (unless the user chose the machine).
fn machine_for_format(engine: &mut Engine, format: Format, explicit: bool) -> Result<()> {
    let ext = format.extension();
    if explicit || engine.machine().formats.iter().any(|f| f == ext) {
        return Ok(());
    }
    if let Some(m) = Engine::machines().into_iter().find(|m| m.formats.iter().any(|f| f == ext)) {
        let mut settings = engine.design().settings.clone();
        if !hoop_available(&settings, &m) {
            settings.hoop = None;
        }
        settings.machine = m.id;
        engine.apply(Command::SetSettings { settings }).map_err(engine_error)?;
    }
    Ok(())
}

/// Write the engine's design to `path` (format by extension) and print a summary.
fn write_output(
    out: &Out,
    engine: &mut Engine,
    path: &Path,
    design: &DesignOpts,
    png: PngOpts,
) -> Result<()> {
    let ext = ext_of(path);
    let stats = engine.stats().map_err(engine_error)?;
    if stats.stitch_count == 0 {
        let failed = engine.failed_objects();
        if let Some((_, msg)) = failed.first() {
            bail!("the design has no stitches: {msg}");
        }
        bail!("the design has no stitches");
    }
    let what = match ext.as_str() {
        "kas" => {
            write_file(path, &engine.save_kas().map_err(engine_error)?)?;
            "Kasnak design".to_string()
        }
        "png" => {
            let options = RenderOptions {
                width_px: png.size.clamp(16, 8192),
                height_px: png.size.clamp(16, 8192),
                realistic: !png.flat,
                show_jumps: png.jumps,
                colorway: colorway_index(design.colorway),
                ..Default::default()
            };
            write_file(
                path,
                &engine.render_png(&options).map_err(engine_error).context("could not render the preview")?,
            )?;
            "PNG preview".to_string()
        }
        _ => {
            let format = Format::from_extension(&ext).ok_or_else(|| {
                anyhow!(
                    "unsupported output \"{}\"; use .kas, .png or {}",
                    path.display(),
                    machine_extensions()
                )
            })?;
            machine_for_format(engine, format, design.machine.is_some())?;
            let options = kasnak_engine::ExportOptions { colorway: colorway_index(design.colorway) };
            let bytes = engine
                .export_with(format, &options)
                .map_err(engine_error)
                .with_context(|| format!("could not write {}", format.display_name()))?;
            write_file(path, &bytes)?;
            let m = engine.machine();
            format!("{} for {} {}", format.display_name(), m.brand, m.model)
        }
    };
    let stats = engine.stats().map_err(engine_error)?;
    out.line(format!("Wrote {} ({what})", path.display()));
    out.line(format!("  {}", summary(&stats)));
    print_warnings(out, engine)?;
    Ok(())
}

fn summary(s: &kasnak_engine::DesignStats) -> String {
    format!(
        "{} stitches, {} thread{} in {} color block{}, {} trim{}, {:.1} × {:.1} mm, about {}",
        group(s.stitch_count),
        s.distinct_threads,
        if s.distinct_threads == 1 { "" } else { "s" },
        s.thread_count,
        if s.thread_count == 1 { "" } else { "s" },
        s.trim_count,
        if s.trim_count == 1 { "" } else { "s" },
        s.width_mm,
        s.height_mm,
        duration(s.estimated_seconds)
    )
}

fn print_warnings(out: &Out, engine: &mut Engine) -> Result<()> {
    let warnings = engine.validate().map_err(engine_error)?;
    for w in &warnings {
        let tag = match w.severity {
            Severity::Error => "error",
            Severity::Warning => "warning",
            Severity::Info => "note",
        };
        if w.severity == Severity::Error {
            eprintln!("  {tag} [{}]: {}", w.code, w.message);
        } else {
            out.line(format!("  {tag} [{}]: {}", w.code, w.message));
        }
    }
    Ok(())
}

/// `12345` → `12,345`.
fn group(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// Seconds → `1 h 05 min`, `12 min 30 s` or `45 s`.
fn duration(secs: f64) -> String {
    let s = secs.max(0.0).round() as u64;
    if s >= 3600 {
        format!("{} h {:02} min", s / 3600, (s % 3600) / 60)
    } else if s >= 60 {
        format!("{} min {:02} s", s / 60, s % 60)
    } else {
        format!("{s} s")
    }
}

fn convert(
    out: &Out,
    input: &Path,
    output: &Path,
    machine: Option<&str>,
    import: &kasnak_engine::MachineImportOptions,
) -> Result<()> {
    let bytes = read_file(input)?;
    let name = file_name(input);
    let kas = ext_of(input) == "kas";
    let in_format = kasnak_formats::detect(&bytes, Some(&name));
    if in_format.is_none() && !kas {
        bail!(
            "{} is not a supported machine file or .kas design ({})",
            input.display(),
            machine_extensions()
        );
    }
    let ext = ext_of(output);
    let Some(out_format) = Format::from_extension(&ext) else {
        // .kas / .png: go through the engine.
        if ext != "kas" && ext != "png" {
            bail!("unsupported output \"{}\"; use .kas, .png or {}", output.display(), machine_extensions());
        }
        let mut engine = Engine::new();
        if kas {
            load_input(&mut engine, input, None)?;
        } else {
            engine
                .import_file_with(&name, &bytes, import)
                .map_err(engine_error)
                .with_context(|| format!("could not read {}", input.display()))?;
        }
        let opts = DesignOpts { machine: machine.map(str::to_string), ..Default::default() };
        apply_design_opts(&mut engine, &opts, Some(output))?;
        return write_output(out, &mut engine, output, &opts, PngOpts::default());
    };
    let profile = match machine {
        Some(id) => find_machine(id)?,
        None => Engine::machines()
            .into_iter()
            .find(|m| m.formats.iter().any(|f| f == out_format.extension()))
            .unwrap_or_else(|| Engine::machines().remove(0)),
    };
    // Batch-conversion helper (LB-03): .kas designs are planned for `profile`, machine files
    // are read with the import options and written as they are.
    let written = kasnak_engine::convert_file(&name, &bytes, out_format, &profile, import)
        .map_err(engine_error)
        .with_context(|| format!("could not convert {} to {}", input.display(), out_format.display_name()))?;
    write_file(output, &written)?;
    let pattern = kasnak_formats::read(out_format, &written).map_err(engine_error)?;
    let in_name = in_format.map_or("Kasnak design", |f| f.display_name());
    out.line(format!(
        "Converted {} ({}) → {} ({}): {} stitches, {} color{}",
        input.display(),
        in_name,
        output.display(),
        out_format.display_name(),
        group(pattern.stitch_count()),
        pattern.threads.len().max(pattern.color_change_count() + 1),
        if pattern.color_change_count() == 0 { "" } else { "s" }
    ));
    Ok(())
}

/// Scale an encoded image (PNG or JPEG) to fit `size` × `size` and encode it as PNG.
fn scale_to_png(encoded: &[u8], size: u32) -> Result<Vec<u8>> {
    let img = image::load_from_memory(encoded).context("the stored preview image is damaged")?;
    let img = if img.width() > size || img.height() > size {
        img.resize(size, size, image::imageops::FilterType::Triangle)
    } else {
        img
    };
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png).context("could not encode the thumbnail")?;
    Ok(out.into_inner())
}

/// `kasnak thumbnail`: stored image of a `.kas` file (scaled), otherwise a rendering.
fn thumbnail(input: &Path, output: &Path, size: u32) -> Result<()> {
    let size = size.clamp(16, 4096);
    if ext_of(input) == "kas" {
        let bytes = read_file(input)?;
        // Prefer the 512 × 512 OS thumbnail (D-35), then the transparent preview.
        for stored in [kasnak_file::read_thumbnail_jpeg(&bytes), kasnak_file::kas_thumbnail(&bytes)]
            .into_iter()
            .flatten()
        {
            if let Ok(png) = scale_to_png(&stored, size) {
                return write_file(output, &png);
            }
        }
    }
    let mut engine = Engine::new();
    load_input(&mut engine, input, None)?;
    let options = RenderOptions {
        width_px: size,
        height_px: size,
        padding_px: (size / 32).max(2),
        ..Default::default()
    };
    let png = engine.render_png(&options).map_err(engine_error).context("could not render the thumbnail")?;
    write_file(output, &png)
}

fn info(out: &Out, file: &Path, json: bool, design: &DesignOpts) -> Result<()> {
    let mut engine = Engine::new();
    load_input(&mut engine, file, None)?;
    apply_design_opts(&mut engine, design, None)?;
    let stats = engine.stats().map_err(engine_error)?;
    let warnings = engine.validate().map_err(engine_error)?;
    let pattern = engine.stitch_pattern().map_err(engine_error)?;
    let ext = ext_of(file);
    let kind = match ext.as_str() {
        "kas" => "Kasnak design".to_string(),
        "svg" => "SVG drawing".to_string(),
        _ => Format::from_extension(&ext)
            .map(|f| f.display_name().to_string())
            .unwrap_or_else(|| "machine file".into()),
    };
    let machine = engine.machine();
    if json {
        let v = serde_json::json!({
            "file": file.display().to_string(),
            "kind": kind,
            "title": engine.design().meta.name,
            "machine": machine.id,
            "machine_name": format!("{} {}", machine.brand, machine.model),
            "hoop": engine.design().settings.hoop,
            "hoop_name": hoop_name(&engine.design().settings, &machine),
            "defaults_version": engine.design().settings.defaults_version,
            "size_mm": [stats.width_mm, stats.height_mm],
            "bounds": pattern.bounds(),
            "stats": stats,
            "threads": pattern.threads,
            "warnings": warnings,
        });
        println!("{}", serde_json::to_string_pretty(&v)?);
        return Ok(());
    }
    out.line(format!("{} — {kind}", file.display()));
    out.line(format!("  Title:         {}", engine.design().meta.name));
    let hoop = hoop_name(&engine.design().settings, &machine).unwrap_or_else(|| "not selected".to_string());
    out.line(format!("  Hoop:          {hoop}"));
    out.line(format!("  Size:          {:.1} × {:.1} mm", stats.width_mm, stats.height_mm));
    out.line(format!("  Objects:       {}", stats.object_count));
    out.line(format!("  Stitches:      {}", group(stats.stitch_count)));
    out.line(format!("  Jumps:         {}", stats.jump_count));
    out.line(format!("  Trims:         {}", stats.trim_count));
    out.line(format!("  Color changes: {}", stats.color_changes));
    out.line(format!("  Stops:         {}", stats.stops));
    out.line(format!(
        "  Sewing time:   about {} ({} {})",
        duration(stats.estimated_seconds),
        machine.brand,
        machine.model
    ));
    out.line(format!(
        "  Threads:       {} ({} color block{} in sewing order)",
        stats.distinct_threads,
        stats.thread_count,
        if stats.thread_count == 1 { "" } else { "s" }
    ));
    for (i, t) in pattern.threads.iter().enumerate() {
        let code = match (&t.brand, &t.code) {
            (Some(b), Some(c)) => format!(" ({b} {c})"),
            (None, Some(c)) => format!(" ({c})"),
            _ => String::new(),
        };
        out.line(format!("    {:>2}. {} {}{code}", i + 1, t.color.to_hex(), t.name));
    }
    if !stats.thread_usage.is_empty() {
        let (top, bobbin) =
            stats.thread_usage.iter().fold((0.0, 0.0), |(a, b), u| (a + u.top_m, b + u.bobbin_m));
        out.line(format!("  Thread usage:  {top:.1} m top, {bobbin:.1} m bobbin (estimate)"));
        let palette = &engine.design().palette;
        for u in &stats.thread_usage {
            let t = palette.get(u.thread);
            out.line(format!(
                "    {} {:<20} {:>7} stitches  {:>7.1} m top  {:>6.1} m bobbin",
                t.map_or("#000000".to_string(), |t| t.color.to_hex()),
                t.map_or("(missing thread)", |t| t.name.as_str()),
                group(u.stitches),
                u.top_m,
                u.bobbin_m
            ));
        }
    }
    if warnings.is_empty() {
        out.line("  No warnings.");
    } else {
        out.line(format!("  Warnings:      {}", warnings.len()));
        print_warnings(out, &mut engine)?;
    }
    Ok(())
}

fn list(what: ListWhat, search: Option<&str>) {
    match what {
        ListWhat::Machines => {
            // MA-01: by brand (generic profiles first, then A–Z), models in the data file's order.
            let q = search.unwrap_or("").trim().to_lowercase();
            let machines: Vec<MachineProfile> = Engine::machines()
                .into_iter()
                .filter(|m| {
                    let class = m.class.as_deref().unwrap_or("");
                    format!("{} {} {} {class}", m.brand, m.model, m.id).to_lowercase().contains(&q)
                })
                .collect();
            let mut brands: Vec<&str> = machines.iter().map(|m| m.brand.as_str()).collect();
            brands.sort_by_key(|b| (*b != "Generic", b.to_lowercase()));
            brands.dedup();
            for brand in brands {
                println!("{brand}");
                for m in machines.iter().filter(|m| m.brand == brand) {
                    println!(
                        "  {:<28} {}{} — formats: {}; {} needle{}; trimmer: {}",
                        m.id,
                        m.model,
                        m.class.as_ref().map(|c| format!(" ({c})")).unwrap_or_default(),
                        m.formats.join(", "),
                        m.needles,
                        if m.needles == 1 { "" } else { "s" },
                        if m.trimmer { "yes" } else { "no" }
                    );
                    for h in &m.hoops {
                        let oval =
                            if h.shape == kasnak_engine::core::HoopShape::Oval { ", oval" } else { "" };
                        let oval = match (h.legacy, h.included) {
                            (true, _) => format!("{oval}, older size kept for old designs"),
                            (false, Some(false)) => format!("{oval}, sold separately"),
                            _ => oval.to_string(),
                        };
                        println!(
                            "  {:<28}   hoop {:<18} {:.0} × {:.0} mm{oval}",
                            "", h.id, h.width, h.height
                        );
                    }
                }
            }
            if machines.is_empty() {
                println!("No machine matches \"{q}\".");
            }
        }
        ListWhat::Fabrics => {
            for f in Engine::fabrics() {
                println!("{:<14} {} — {}", f.id, f.name, f.notes);
            }
        }
        ListWhat::Formats => {
            for f in Format::ALL {
                let rw = match (f.can_read(), f.can_write()) {
                    (true, true) => "read/write",
                    (true, false) => "read",
                    (false, true) => "write",
                    _ => "-",
                };
                println!(".{:<5} {:<24} {rw}", f.extension(), f.display_name());
            }
            println!(".kas   Kasnak design            read/write");
            println!(".svg   SVG drawing              read (stitch, preview, info)");
            println!(".png   preview image            write");
        }
        ListWhat::Fonts => {
            let fonts = Engine::fonts();
            println!("Built-in fonts:");
            for f in &fonts.builtin {
                println!("  {f}");
            }
            println!("System fonts: {}", fonts.system.len());
            for f in &fonts.system {
                println!("  {f}");
            }
        }
        ListWhat::Charts => {
            for c in Engine::thread_charts() {
                println!("{:<24} {} ({} threads)", c.id, c.name, c.threads.len());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn cli_definition_is_valid() {
        Cli::command().debug_assert();
    }

    #[test]
    fn formatting_helpers() {
        assert_eq!(group(0), "0");
        assert_eq!(group(1234567), "1,234,567");
        assert_eq!(duration(45.0), "45 s");
        assert_eq!(duration(750.0), "12 min 30 s");
        assert_eq!(duration(3900.0), "1 h 05 min");
        assert_eq!(ext_of(Path::new("A/B.VP3")), "vp3");
    }

    #[test]
    fn parses_subcommands() {
        let cli = Cli::try_parse_from([
            "kasnak",
            "stitch",
            "a.svg",
            "-o",
            "b.vp3",
            "--width",
            "80",
            "--machine",
            "generic-pes",
        ])
        .unwrap();
        match cli.command {
            Cmd::Stitch { width, design, .. } => {
                assert_eq!(width, Some(80.0));
                assert_eq!(design.machine.as_deref(), Some("generic-pes"));
            }
            other => panic!("{other:?}"),
        }
        assert!(Cli::try_parse_from(["kasnak", "list", "nothing"]).is_err());
        let cli = Cli::try_parse_from(["kasnak", "text", "Hi", "-o", "x.pes", "--stitch", "run"]).unwrap();
        assert!(matches!(cli.command, Cmd::Text { stitch: StitchArg::Run, .. }));
        let cli =
            Cli::try_parse_from(["kasnak", "digitize", "me.jpg", "-o", "me.pes", "--style", "portrait"])
                .unwrap();
        assert!(matches!(
            cli.command,
            Cmd::Digitize { style: StyleArg::Portrait, width: None, height: None, .. }
        ));
        let cli = Cli::try_parse_from([
            "kasnak",
            "digitize",
            "me.jpg",
            "-o",
            "me.pes",
            "--style",
            "portrait",
            "--portrait-detail",
            "5",
        ])
        .unwrap();
        assert!(matches!(cli.command, Cmd::Digitize { portrait_detail: Some(5), .. }));
        for bad in ["0", "6", "2.5"] {
            assert!(
                Cli::try_parse_from(["kasnak", "digitize", "a.png", "-o", "a.pes", "--portrait-detail", bad])
                    .is_err()
            );
        }
        assert!(
            Cli::try_parse_from([
                "kasnak", "digitize", "a.png", "-o", "a.pes", "--width", "50", "--height", "60"
            ])
            .is_err()
        );
        let cli = Cli::try_parse_from(["kasnak", "census", "--sizes", "8,15"]).unwrap();
        assert!(matches!(cli.command, Cmd::Census { ref sizes, .. } if sizes == &[8.0, 15.0]));
        let cli = Cli::try_parse_from(["kasnak", "measure", "a.vp3", "--design", "a.svg", "--json"]).unwrap();
        assert!(matches!(cli.command, Cmd::Measure { json: true, design: Some(_), .. }));
    }
}
