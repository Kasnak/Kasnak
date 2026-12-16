//! `kasnak measure` and `kasnak census` (docs/quality/benchmark-method.md).

use crate::{Out, engine_error, ext_of, file_name, find_machine, group, load_input, read_file};
use anyhow::{Context, Result, anyhow, bail};
use kasnak_engine::Engine;
use kasnak_engine::core::{
    CmdKind, Command, Design, FontRef, GlyphStitch, MachineProfile, Object, ObjectId, Rect, SatinParams,
    Shape, StitchKind, StitchPattern, TextSpec,
};
use kasnak_measure::{CutInfo, CutReason, Layers, StitchMetrics};
use serde::Serialize;
use std::path::Path;

fn drop_bounds(p: &StitchPattern) -> Rect {
    Rect::from_points(p.commands.iter().filter(|c| c.kind == CmdKind::Stitch).map(|c| c.pos()))
}

/// `kasnak measure`.
pub fn measure(
    out: &Out,
    file: &Path,
    machine: Option<&str>,
    design_file: Option<&Path>,
    travel: bool,
    json: bool,
) -> Result<()> {
    let mut profile = machine.map(find_machine).transpose()?;
    let ext = ext_of(file);
    let mut shift = None;
    // The engine holding the design, for attributing travel to objects.
    let mut source: Option<Engine> = None;
    let (pattern, design, kind) = if ext == "kas" || ext == "svg" {
        let mut engine = Engine::new();
        load_input(&mut engine, file, None)?;
        if let Some(m) = &profile {
            let mut settings = engine.design().settings.clone();
            settings.machine = m.id.clone();
            engine.apply(Command::SetSettings { settings }).map_err(engine_error)?;
        }
        let pattern = (*engine.stitch_pattern().map_err(engine_error)?).clone();
        profile.get_or_insert_with(|| engine.machine());
        let kind = if ext == "kas" { "Kasnak design" } else { "SVG drawing" };
        let design = engine.design().clone();
        source = Some(engine);
        (pattern, Some(design), kind.to_string())
    } else {
        let bytes = read_file(file)?;
        let format = kasnak_formats::detect(&bytes, Some(&file_name(file))).ok_or_else(|| {
            anyhow!("{} is not a supported machine file, .kas design or .svg", file.display())
        })?;
        let mut pattern = kasnak_formats::read(format, &bytes)
            .map_err(engine_error)
            .with_context(|| format!("could not read {}", file.display()))?;
        let design = match design_file {
            None => None,
            Some(df) => {
                let mut engine = Engine::new();
                load_input(&mut engine, df, None)?;
                // Align the stream with Kasnak's own stitching of the design (centres of the
                // needle-drop boxes): files from other programs keep their own origin.
                let own = drop_bounds(&*engine.stitch_pattern().map_err(engine_error)?);
                let theirs = drop_bounds(&pattern);
                if !own.is_empty() && !theirs.is_empty() {
                    let d = own.center() - theirs.center();
                    pattern.translate(d.x, d.y);
                    shift = Some([d.x, d.y]);
                }
                let design = engine.design().clone();
                source = Some(engine);
                Some(design)
            }
        };
        (pattern, design, format.display_name().to_string())
    };
    let m = kasnak_measure::measure(&pattern, design.as_ref(), profile.as_ref());
    let cuts = kasnak_measure::cuts(&pattern, design.as_ref(), profile.as_ref());
    // Thread layers on the engine's own CV-23 grid (benchmark-method §2.6a).
    let grid = kasnak_engine::density_of(&pattern.commands, 1.0);
    let layers = kasnak_measure::layer_histogram(&grid.layers, grid.cell);
    let runs = match (travel, design.as_ref(), source.as_mut()) {
        (false, _, _) => None,
        (true, Some(d), Some(engine)) => {
            let ids: Vec<ObjectId> =
                d.objects.iter().filter(|o| o.visible && !o.guide).map(|o| o.id).collect();
            // Objects that fail to generate are not in the stream either.
            let stitches: Vec<_> = ids.into_iter().filter_map(|id| engine.object_stitches(id).ok()).collect();
            let refs: Vec<_> = stitches.iter().map(|s| s.as_ref()).collect();
            Some((
                kasnak_measure::travel_runs(&pattern, d, &refs),
                kasnak_measure::cut_objects(&pattern, &refs),
            ))
        }
        _ => bail!("--travel needs a design: a .kas or .svg file, or --design"),
    };
    if json {
        let mut v = serde_json::json!({
            "file": file.display().to_string(),
            "kind": kind,
            "machine": profile.as_ref().map(|m| m.id.clone()),
            "design": design_file.map(|d| d.display().to_string()),
            "design_shift_mm": shift,
            "metrics": m,
            "cuts": cuts,
            "layers": layers,
        });
        if let Some((r, c)) = &runs {
            v["travel_runs"] = serde_json::to_value(r)?;
            v["cut_objects"] = serde_json::to_value(c)?;
        }
        println!("{}", serde_json::to_string_pretty(&v)?);
        return Ok(());
    }
    out.line(format!("{} — {kind}", file.display()));
    if let Some([dx, dy]) = shift {
        out.line(format!("  Aligned with the design: moved by {dx:+.2}, {dy:+.2} mm"));
    }
    print_metrics(out, &m, &cuts);
    print_layers(out, &layers);
    if let (Some((r, c)), Some(d)) = (&runs, design.as_ref()) {
        print_travel(out, r, d);
        let inside = c.iter().filter(|c| c.from_object.is_some() && c.from_object == c.to_object).count();
        out.line(format!(
            "  Cuts in blocks:    {} between objects, {inside} inside an object",
            c.len() - inside
        ));
    }
    Ok(())
}

fn print_travel(out: &Out, runs: &[kasnak_measure::TravelRun], design: &Design) {
    let name = |id: Option<ObjectId>| {
        id.and_then(|id| design.object_index(id)).map_or("?".to_string(), |i| {
            let o = &design.objects[i];
            if o.name.is_empty() { format!("#{}", i + 1) } else { format!("#{} {}", i + 1, o.name) }
        })
    };
    let mut by_stage: Vec<(kasnak_measure::TravelStage, f64, usize)> = Vec::new();
    for r in runs {
        match by_stage.iter_mut().find(|s| s.0 == r.stage) {
            Some(s) => {
                s.1 += r.length_mm;
                s.2 += 1;
            }
            None => by_stage.push((r.stage, r.length_mm, 1)),
        }
    }
    by_stage.sort_by(|a, b| b.1.total_cmp(&a.1));
    let parts: Vec<String> = by_stage.iter().map(|(s, mm, n)| format!("{s:?} {mm:.1} mm ({n})")).collect();
    out.line(format!(
        "  Travel by step:    {}",
        if parts.is_empty() { "none".into() } else { parts.join(", ") }
    ));
    for r in runs {
        out.line(format!(
            "    {:6.1} mm {:?} at ({:.1}, {:.1}) → ({:.1}, {:.1}): {} → {}",
            r.length_mm,
            r.stage,
            r.start.x,
            r.start.y,
            r.end.x,
            r.end.y,
            name(r.from_object),
            name(r.to_object)
        ));
    }
}

fn range(r: kasnak_measure::Range) -> String {
    format!("{:.1}–{:.1} mm", r.min, r.max)
}

fn print_layers(out: &Out, l: &Layers) {
    let bins: Vec<String> = l
        .area_mm2
        .iter()
        .enumerate()
        .map(|(i, a)| format!("{}{}: {a:.0}", if i == 7 { "≥" } else { "" }, i + 1))
        .collect();
    out.line(format!("  Thread layers:     {} mm² ({} mm cells)", bins.join(" · "), l.cell_mm));
    let share = |k: usize| if l.sewn_mm2 > 0.0 { 100.0 * l.area_at_least(k) / l.sewn_mm2 } else { 0.0 };
    out.line(format!(
        "                     p95 {}, p99 {}, max {}; 5 or more {:.2} %, 6 or more {:.2} % of {:.0} mm² sewn",
        l.p95,
        l.p99,
        l.max,
        share(5),
        share(6),
        l.sewn_mm2
    ));
}

fn print_metrics(out: &Out, m: &StitchMetrics, cuts: &[CutInfo]) {
    let c = &m.connectors;
    let l = &m.stitch_length;
    out.line(format!("  Size:              {:.1} × {:.1} mm", m.width_mm, m.height_mm));
    out.line(format!("  Needle drops:      {}", group(m.needle_drops)));
    out.line(format!("  Colour changes:    {} (stops {})", m.colour_changes, m.stops));
    out.line(format!(
        "  Cuts:              {} ({} before a colour change or at the end); jumps {}",
        m.trims, m.trims_at_block_end, m.jumps
    ));
    out.line(format!(
        "  Connectors:        {} in colour blocks: {} cut + move ({}), {} locked moves ({}), {} uncut ({})",
        c.total,
        c.cut_move,
        range(c.cut_move_mm),
        c.locked_move,
        range(c.locked_move_mm),
        c.uncut_jump,
        range(c.uncut_jump_mm)
    ));
    out.line(format!(
        "  Locks:             {} of {} connectors locked both sides; {} of {} cuts locked",
        m.locks.connectors_locked, c.total, m.locks.trims_locked, m.trims
    ));
    out.line(format!("  Visible travel:    {:.1} mm", m.visible_travel_mm));
    out.line(format!(
        "  Stitch length:     p10 {:.2} / p50 {:.2} / p90 {:.2} mm (min {:.2}, max {:.2}, {} stitches)",
        l.p10, l.p50, l.p90, l.min, l.max, l.count
    ));
    let over = match (m.over_machine_max, m.machine_max_stitch_mm) {
        (Some(n), Some(max)) => format!("; over the machine's {max:.1} mm: {n}"),
        _ => String::new(),
    };
    out.line(format!(
        "  Short / long:      {} under 0.4 mm ({} zero-length); {} over 12 mm{over}",
        m.short_stitches, m.zero_length_stitches, m.long_stitches
    ));
    out.line(format!(
        "  Density:           max {} / mm²; {:.0} mm² over 2.5 / mm², {:.0} mm² over 4 / mm²",
        m.density.max_per_mm2, m.density.area_over_2_5_mm2, m.density.area_over_4_mm2
    ));
    out.line(format!(
        "  Satin piles:       {} passes, up to {} deep, {:.1} mm² 3 or more deep",
        m.satin_pile.satin_passes, m.satin_pile.max_depth, m.satin_pile.area_3_deep_mm2
    ));
    out.line(format!(
        "  Sewing time:       {:.1} min ({:.1} min counting locked moves as cuts)",
        m.sewing_time_s / 60.0,
        m.sewing_time_locked_moves_cut_s / 60.0
    ));
    if let Some(s) = &m.shape {
        out.line(format!(
            "  Outside outlines:  {} needle points (farthest {:.2} mm); {} separate piece{}",
            s.outside_points,
            s.outside_max_mm,
            s.pieces,
            if s.pieces == 1 { "" } else { "s" }
        ));
        out.line(format!(
            "  Bare cloth:        {:.1} mm² of {:.1} mm² filled",
            s.bare_cloth_mm2, s.filled_area_mm2
        ));
    }
    if !cuts.is_empty() {
        let reasons = [
            (CutReason::ColourChange, "colour change"),
            (CutReason::End, "end"),
            (CutReason::ForcedByObject, "forced by object"),
            (CutReason::BetweenLetters, "between letters"),
            (CutReason::Gap, "gap"),
            (CutReason::ShortGap, "short gap"),
        ];
        let parts: Vec<String> = reasons
            .iter()
            .filter_map(|(r, name)| {
                let n = cuts.iter().filter(|c| c.reason == *r).count();
                (n > 0).then(|| format!("{name} {n}"))
            })
            .collect();
        out.line(format!("  Cut reasons:       {}", parts.join(", ")));
    }
}

// ----- census -----------------------------------------------------------------------------------

/// Letters and digits the census sets (each font: the ones it covers).
const CENSUS_CHARS: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789ÇĞİÖŞÜçğıöşü";
/// A clean letter has at most this much bare cloth and satin piled 3 deep (mm²).
const CLEAN_AREA_MM2: f64 = 0.5;

#[derive(Serialize)]
struct Letter {
    letter: char,
    needle_drops: usize,
    outside_points: usize,
    outside_max_mm: f64,
    /// Separate pieces of the letter (a dotted i has 2).
    pieces: usize,
    /// Cuts before the end (colour changes left out).
    cuts: usize,
    /// Cuts beyond one per extra piece.
    extra_cuts: usize,
    visible_travel_mm: f64,
    bare_cloth_mm2: f64,
    filled_area_mm2: f64,
    short_stitches: usize,
    pile_3_deep_mm2: f64,
    clean: bool,
}

#[derive(Serialize, Default)]
struct FontRow {
    font: String,
    cap_height_mm: f64,
    letters: usize,
    missing: String,
    failed: Vec<String>,
    outside: Vec<char>,
    extra_cuts: Vec<char>,
    extra_cuts_total: usize,
    travel: Vec<char>,
    travel_mm: f64,
    bare_cloth: Vec<char>,
    bare_cloth_mm2: f64,
    short: Vec<char>,
    short_stitches: usize,
    piled: Vec<char>,
    clean: usize,
    clean_rate: f64,
    detail: Vec<Letter>,
}

fn measure_letter(font: &str, size: f64, ch: char) -> Result<Letter> {
    let mut engine = Engine::new();
    let spec = TextSpec {
        text: ch.to_string(),
        font: FontRef::Builtin { name: font.to_string() },
        height_mm: size,
        glyph_stitch: GlyphStitch::Auto,
        ..Default::default()
    };
    let mut object =
        Object::new(Shape::Text(spec), StitchKind::Satin(SatinParams::default()), 0).with_name("Text");
    object.id = ObjectId::from_u128(1); // reproducible (random effects are seeded from the id)
    engine.apply(Command::AddObject { object, index: None }).map_err(engine_error)?;
    let pattern = engine.stitch_pattern().map_err(engine_error)?;
    if let Some((_, msg)) = engine.failed_objects().first() {
        bail!("{msg}");
    }
    let design: Design = engine.design().clone();
    let machine: MachineProfile = engine.machine();
    let m = kasnak_measure::measure(&pattern, Some(&design), Some(&machine));
    let cuts = kasnak_measure::cuts(&pattern, Some(&design), Some(&machine));
    let s = m.shape.unwrap_or_default();
    let inside =
        cuts.iter().filter(|c| !matches!(c.reason, CutReason::ColourChange | CutReason::End)).count();
    let extra_cuts = inside.saturating_sub(s.pieces.saturating_sub(1));
    let clean = s.outside_points == 0
        && extra_cuts == 0
        && m.visible_travel_mm == 0.0
        && s.bare_cloth_mm2 <= CLEAN_AREA_MM2
        && m.short_stitches == 0
        && m.satin_pile.area_3_deep_mm2 <= CLEAN_AREA_MM2;
    Ok(Letter {
        letter: ch,
        needle_drops: m.needle_drops,
        outside_points: s.outside_points,
        outside_max_mm: s.outside_max_mm,
        pieces: s.pieces,
        cuts: inside,
        extra_cuts,
        visible_travel_mm: m.visible_travel_mm,
        bare_cloth_mm2: s.bare_cloth_mm2,
        filled_area_mm2: s.filled_area_mm2,
        short_stitches: m.short_stitches,
        pile_3_deep_mm2: m.satin_pile.area_3_deep_mm2,
        clean,
    })
}

fn census_font(font: &str, size: f64, chars: &str) -> FontRow {
    let covered = kasnak_text::builtin_font_chars(font).unwrap_or_default();
    let mut row = FontRow { font: font.to_string(), cap_height_mm: size, ..Default::default() };
    for ch in chars.chars() {
        if !covered.contains(&ch) {
            row.missing.push(ch);
            continue;
        }
        let l = match measure_letter(font, size, ch) {
            Ok(l) => l,
            Err(e) => {
                row.failed.push(format!("{ch}: {e:#}"));
                continue;
            }
        };
        row.letters += 1;
        let flag = |cond: bool, list: &mut Vec<char>| {
            if cond {
                list.push(ch);
            }
        };
        flag(l.outside_points > 0, &mut row.outside);
        flag(l.extra_cuts > 0, &mut row.extra_cuts);
        flag(l.visible_travel_mm > 0.0, &mut row.travel);
        flag(l.bare_cloth_mm2 > CLEAN_AREA_MM2, &mut row.bare_cloth);
        flag(l.short_stitches > 0, &mut row.short);
        flag(l.pile_3_deep_mm2 > CLEAN_AREA_MM2, &mut row.piled);
        row.extra_cuts_total += l.extra_cuts;
        row.travel_mm += l.visible_travel_mm;
        row.bare_cloth_mm2 += l.bare_cloth_mm2;
        row.short_stitches += l.short_stitches;
        row.clean += usize::from(l.clean);
        row.detail.push(l);
    }
    row.clean_rate = if row.letters == 0 { 0.0 } else { row.clean as f64 / row.letters as f64 };
    row
}

/// `kasnak census`.
pub fn census(out: &Out, fonts: &str, sizes: &[f64], chars: Option<&str>, json: bool) -> Result<()> {
    let chars = chars.unwrap_or(CENSUS_CHARS);
    let builtin = Engine::fonts().builtin;
    let fonts: Vec<String> = if fonts.eq_ignore_ascii_case("all") {
        builtin.clone()
    } else {
        fonts.split(',').map(|f| f.trim().to_ascii_lowercase()).collect()
    };
    if let Some(f) = fonts.iter().find(|f| !builtin.contains(f)) {
        bail!("unknown built-in font \"{f}\"; available: all, {}", builtin.join(", "));
    }
    if sizes.is_empty() || sizes.iter().any(|s| !(s.is_finite() && *s > 0.0)) {
        bail!("--sizes must be positive cap heights in mm, e.g. 8,15");
    }
    let jobs: Vec<(&str, f64)> =
        fonts.iter().flat_map(|f| sizes.iter().map(move |&s| (f.as_str(), s))).collect();
    // One thread per font and size; results kept in a fixed order (deterministic output).
    let rows: Vec<FontRow> = std::thread::scope(|scope| {
        let handles: Vec<_> =
            jobs.iter().map(|&(f, s)| scope.spawn(move || census_font(f, s, chars))).collect();
        handles.into_iter().map(|h| h.join().expect("census thread")).collect()
    });
    if json {
        println!("{}", serde_json::to_string_pretty(&rows)?);
        return Ok(());
    }
    out.line(format!(
        "{:<18} {:>4} {:>7} {:>7} {:>11} {:>7} {:>5} {:>5} {:>5} {:>14}",
        "Font", "mm", "letters", "outside", "extra cuts", "travel", "bare", "short", "piled", "clean"
    ));
    for r in &rows {
        out.line(format!(
            "{:<18} {:>4} {:>7} {:>7} {:>6} ({:>2}) {:>7} {:>5} {:>5} {:>5} {:>6} ({:>3.0} %)",
            r.font,
            r.cap_height_mm,
            r.letters,
            r.outside.len(),
            r.extra_cuts.len(),
            r.extra_cuts_total,
            r.travel.len(),
            r.bare_cloth.len(),
            r.short.len(),
            r.piled.len(),
            r.clean,
            r.clean_rate * 100.0
        ));
    }
    out.line("Letters per issue:");
    for r in &rows {
        let list = |name: &str, v: &[char]| {
            (!v.is_empty()).then(|| format!("{name}: {}", v.iter().collect::<String>()))
        };
        let parts: Vec<String> = [
            list("outside", &r.outside),
            list("extra cuts", &r.extra_cuts),
            list("travel", &r.travel),
            list("bare cloth", &r.bare_cloth),
            list("short", &r.short),
            list("piled", &r.piled),
        ]
        .into_iter()
        .flatten()
        .collect();
        if !parts.is_empty() || !r.failed.is_empty() {
            out.line(format!("  {} {} mm: {}", r.font, r.cap_height_mm, parts.join("; ")));
        }
        for f in &r.failed {
            out.line(format!("    failed {f}"));
        }
    }
    Ok(())
}
