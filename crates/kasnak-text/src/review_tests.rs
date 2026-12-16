//! Visual review of wave K4 lettering (design aid, ignored tests):
//! `cargo test -p kasnak-text review_k4 -- --ignored --nocapture` writes PNG sew-out previews
//! to `$CARGO_TARGET_DIR/text-review/` (never commit them) and prints stitch / trim counts.

use super::*;
use kasnak_core::{
    BorderStitch, CmdKind, Design, FontRef, GlyphOverride, GlyphStitch, Point, ShadowStitch, StitchPattern,
    TextAlign, TextBorder, TextShadow,
    defaults::{fabric_by_id, machine_by_id},
};

/// Sew the expanded objects of a text as separate objects (threads kept) and plan them.
pub(crate) fn sew(spec: &TextSpec, version: u32) -> (Vec<Object>, StitchPattern) {
    let text = Object::new(Shape::Text(spec.clone()), StitchKind::default(), 0);
    let glyphs = expand_text_with(&text, version).expect("expand");
    let mut design = Design::new();
    design.settings.defaults_version = version;
    while design.palette.len() < 12 {
        let t = design.palette[design.palette.len() % 4].clone();
        design.palette.push(t);
    }
    design.objects = glyphs.clone();
    let machine = machine_by_id(&design.settings.machine).expect("machine");
    let fabric = fabric_by_id(&design.settings.fabric).expect("fabric");
    let ctx = kasnak_stitch::GenContext { fabric: &fabric, machine: &machine };
    let stitches: Vec<kasnak_core::ObjectStitches> =
        glyphs.iter().map(|g| kasnak_stitch::generate_with(g, &ctx, version).expect("generate")).collect();
    let refs: Vec<&kasnak_core::ObjectStitches> = stitches.iter().collect();
    let pattern =
        kasnak_plan::plan(&design, &refs, &kasnak_plan::PlanContext { machine: &machine, fabric: &fabric })
            .expect("plan");
    (glyphs, pattern)
}

fn write_png(name: &str, pattern: &StitchPattern, w: u32, h: u32) {
    let dir = std::path::Path::new(&std::env::var("CARGO_TARGET_DIR").unwrap_or_else(|_| "target".into()))
        .join("text-review");
    std::fs::create_dir_all(&dir).expect("mkdir");
    let opts =
        kasnak_render::RenderOptions { width_px: w, height_px: h, show_jumps: true, ..Default::default() };
    let png = kasnak_render::render_png(pattern, &opts).expect("render");
    std::fs::write(dir.join(format!("{name}.png")), png).expect("write png");
}

fn stats(name: &str, objects: &[Object], p: &StitchPattern) {
    let count = |k: CmdKind| p.commands.iter().filter(|c| c.kind == k).count();
    let cols = objects.iter().filter(|o| matches!(o.shape, Shape::Column { .. })).count();
    let fills = objects.iter().filter(|o| matches!(o.stitch, StitchKind::Fill(_))).count();
    println!(
        "{name}: {} objects ({cols} columns, {fills} fills), {} stitches, {} trims, {} jumps, {} colour changes",
        objects.len(),
        count(CmdKind::Stitch),
        count(CmdKind::Trim),
        count(CmdKind::Jump),
        count(CmdKind::ColorChange)
    );
}

fn review(name: &str, spec: TextSpec, version: u32, w: u32, h: u32) {
    let (objects, pattern) = sew(&spec, version);
    stats(name, &objects, &pattern);
    write_png(name, &pattern, w, h);
}

#[test]
#[ignore]
fn review_k4() {
    let base = TextSpec { align: TextAlign::Left, ..TextSpec::default() };
    let family = ["Arial", "Segoe UI", "DejaVu Sans", "Liberation Sans"]
        .into_iter()
        .find(|f| system_font_families().iter().any(|g| g == f));
    if let Some(family) = family {
        let font = FontRef::System { family: family.into(), bold: false, italic: false };
        for (h, tag) in [(12.0, "12"), (5.0, "5"), (30.0, "30")] {
            let s = TextSpec {
                text: "AKXYEBT kateyxR&4".into(),
                font: font.clone(),
                height_mm: h,
                ..base.clone()
            };
            review(&format!("outline_{tag}mm_v2"), s.clone(), 2, 1600, 400);
            review(&format!("outline_{tag}mm_v3"), s, OUTLINE_COLUMNS_VERSION, 1600, 400);
        }
        for (i, group) in ["AKX", "YEB", "Rkae", "y&4t"].iter().enumerate() {
            let s = TextSpec { text: (*group).into(), font: font.clone(), height_mm: 30.0, ..base.clone() };
            review(&format!("zoom{i}_v3"), s, OUTLINE_COLUMNS_VERSION, 1600, 700);
        }
        let serif = FontRef::System { family: "Times New Roman".into(), bold: false, italic: false };
        if system_font_families().iter().any(|g| g == "Times New Roman") {
            let s = TextSpec { text: "AKXY abek".into(), font: serif, height_mm: 20.0, ..base.clone() };
            review("serif_20mm_v3", s, OUTLINE_COLUMNS_VERSION, 1600, 400);
        }
    }
    let effects = TextSpec {
        text: "Kasnak".into(),
        height_mm: 20.0,
        border: Some(TextBorder { stitch: BorderStitch::Satin, width: 1.5, offset: 1.0, thread: Some(1) }),
        shadow: Some(TextShadow {
            offset: Point::new(1.2, 1.2),
            stitch: ShadowStitch::Fill,
            thread: Some(2),
        }),
        alternate_threads: vec![3, 4],
        ..base.clone()
    };
    review("effects_sans", effects.clone(), 2, 1600, 600);
    let run_border = TextSpec {
        border: Some(TextBorder { stitch: BorderStitch::Run, width: 0.0, offset: 2.5, thread: Some(1) }),
        shadow: Some(TextShadow { offset: Point::new(1.5, 1.5), stitch: ShadowStitch::Run, thread: Some(2) }),
        ..effects
    };
    review("effects_run", run_border, 2, 1600, 600);
    let overrides = TextSpec {
        text: "Kasnak".into(),
        height_mm: 15.0,
        glyph_overrides: vec![
            GlyphOverride { index: 0, scale: 1.6, thread: Some(2), ..Default::default() },
            GlyphOverride {
                index: 3,
                rotation_deg: -20.0,
                offset: Point::new(0.0, -2.0),
                ..Default::default()
            },
        ],
        ..base.clone()
    };
    review("overrides", overrides, 2, 1600, 600);
    let vertical = TextSpec { text: "KASNAK".into(), height_mm: 12.0, vertical: true, ..base.clone() };
    review("vertical", vertical, 2, 400, 1600);
}

/// Design aid: skeleton and pieces of one outline glyph (`KASNAK_GLYPH`, default `t`).
#[test]
#[ignore]
fn review_skeleton() {
    let c = std::env::var("KASNAK_GLYPH").unwrap_or_else(|_| "t".into());
    let face = system::load("Arial", false, false).expect("Arial");
    let f = rustybuzz::Face::from_slice(&face.bytes, face.index).unwrap();
    let path = outline::char_outline(&f, c.chars().next().unwrap(), 30.0).unwrap();
    let polys = kasnak_geom::polygons_from_path(&path, 0.02);
    for p in &polys {
        let w = kasnak_geom::width_estimate(std::slice::from_ref(p));
        let opts = kasnak_geom::SkeletonOptions { cell: (w / 10.0).clamp(0.01, 1.0), ..Default::default() };
        let sk = kasnak_geom::skeleton(std::slice::from_ref(p), &opts);
        println!("polygon area {:.1} holes {} w_est {w:.2} cell {:.3}", p.area(), p.holes.len(), sk.cell);
        for (i, n) in sk.nodes.iter().enumerate() {
            println!("  node {i}: {:?} r {:.2} degree {}", n.pos, n.radius, n.degree);
        }
        for b in &sk.branches {
            println!("  branch {} -> {}: len {:.2}, {} pts", b.a, b.b, b.length(), b.points.len());
        }
    }
}

/// Design aid: where the time of a 20-letter regeneration goes, per font
/// (`cargo test -p kasnak-text --release report_regen_times -- --ignored --nocapture`).
#[test]
#[ignore]
fn report_regen_times() {
    use std::time::Instant;
    let mut fonts = builtin_font_names();
    fonts.push("system:Arial".into());
    for f in fonts {
        let font = match f.strip_prefix("system:") {
            Some(fam) => FontRef::System { family: fam.into(), bold: false, italic: false },
            None => FontRef::Builtin { name: f.clone() },
        };
        let h = if f == "kasnak-small" { 6.0 } else { 10.0 };
        let spec =
            TextSpec { text: "KASNAK EMBROIDERY 2026".into(), font, height_mm: h, ..TextSpec::default() };
        let object = Object::new(Shape::Text(spec.clone()), StitchKind::default(), 0);
        let t = Instant::now();
        let _ = fonts::registry::font(&f);
        let decode = t.elapsed().as_secs_f64() * 1e3;
        let t = Instant::now();
        let _ = font_info(&spec.font);
        let info_cold = t.elapsed().as_secs_f64() * 1e3;
        let t = Instant::now();
        let _ = font_info(&spec.font);
        let info_warm = t.elapsed().as_secs_f64() * 1e3;
        let t = Instant::now();
        let glyphs = expand_text_with(&object, 2).expect("expand");
        let first_expand = t.elapsed().as_secs_f64() * 1e3;
        let design = Design::new();
        let machine = machine_by_id(&design.settings.machine).expect("machine");
        let fabric = fabric_by_id(&design.settings.fabric).expect("fabric");
        let ctx = kasnak_stitch::GenContext { fabric: &fabric, machine: &machine };
        let mut ex = Vec::new();
        let mut gens = Vec::new();
        let mut pl = Vec::new();
        for k in 0..6 {
            let mut o = object.clone();
            if let Shape::Text(s) = &mut o.shape {
                s.text = format!("KASNAK EMBROIDERY 20{}", 26 + (k % 2));
            }
            let t = Instant::now();
            let glyphs = expand_text_with(&o, 2).expect("expand");
            ex.push(t.elapsed().as_secs_f64() * 1e3);
            let t = Instant::now();
            let mut all = Vec::new();
            for g in &glyphs {
                let s = kasnak_stitch::generate_with(g, &ctx, 2).expect("generate");
                if let Some(e) = s.entry()
                    && !all.is_empty()
                {
                    all.push(kasnak_core::StitchCmd::jump(e));
                }
                all.extend(s.stitches);
            }
            gens.push(t.elapsed().as_secs_f64() * 1e3);
            let t = Instant::now();
            let mut d = Design::new();
            d.objects.push(o.clone());
            let os = kasnak_core::ObjectStitches::new(o.id, all);
            kasnak_plan::plan(&d, &[&os], &kasnak_plan::PlanContext { machine: &machine, fabric: &fabric })
                .expect("plan");
            pl.push(t.elapsed().as_secs_f64() * 1e3);
        }
        let med = |v: &mut Vec<f64>| {
            v.sort_by(f64::total_cmp);
            v[v.len() / 2]
        };
        let t = Instant::now();
        let _ = letter_layout(&object);
        let lay = t.elapsed().as_secs_f64() * 1e3;
        println!(
            "{f:18} objects {:3}  font_info {info_cold:5.1}/{info_warm:4.2}  decode {decode:5.1}  first expand {first_expand:6.1}  expand {:5.1}  generate {:5.1}  plan {:5.1}  layout {lay:5.1} ms",
            glyphs.len(),
            med(&mut ex),
            med(&mut gens),
            med(&mut pl)
        );
    }
}

/// Plan a text object the way the engine does (glyph stitches joined with jumps in one object).
pub(crate) fn plan_like_engine(spec: &TextSpec, version: u32) -> (Vec<Object>, StitchPattern) {
    let object = Object::new(Shape::Text(spec.clone()), StitchKind::default(), 0);
    let glyphs = expand_text_with(&object, version).expect("expand");
    let mut design = Design::new();
    design.settings.defaults_version = version;
    design.objects.push(object.clone());
    let machine = machine_by_id(&design.settings.machine).expect("machine");
    let fabric = fabric_by_id(&design.settings.fabric).expect("fabric");
    let ctx = kasnak_stitch::GenContext { fabric: &fabric, machine: &machine };
    let mut all = Vec::new();
    for g in &glyphs {
        let s = kasnak_stitch::generate_with(g, &ctx, version).expect("generate");
        if let Some(e) = s.entry()
            && !all.is_empty()
        {
            all.push(kasnak_core::StitchCmd::jump(e));
        }
        all.extend(s.stitches);
    }
    let os = kasnak_core::ObjectStitches::new(object.id, all);
    let p =
        kasnak_plan::plan(&design, &[&os], &kasnak_plan::PlanContext { machine: &machine, fabric: &fabric })
            .expect("plan");
    (glyphs, p)
}

/// Connectors (trims before the last needle drop), stitches, minutes (single-needle model of
/// `kasnak_engine::TimeModel`) and the share of stitches that reuse a needle hole.
pub(crate) fn lettering_metrics(p: &StitchPattern) -> (usize, usize, f64, f64) {
    let last = p.commands.iter().rposition(|c| c.kind == CmdKind::Stitch).unwrap_or(0);
    let connectors = p.commands[..last].iter().filter(|c| c.kind == CmdKind::Trim).count();
    let mut secs = 0.0;
    let mut pos = Point::ZERO;
    let mut stitches = 0;
    let mut seen = std::collections::HashSet::new();
    let mut reused = 0usize;
    for c in &p.commands {
        match c.kind {
            CmdKind::Stitch => {
                secs += 60.0 / 650.0;
                stitches += 1;
                if !seen.insert(((c.x * 100.0).round() as i64, (c.y * 100.0).round() as i64)) {
                    reused += 1;
                }
            }
            CmdKind::Jump => secs += 0.2 + pos.dist(c.pos()) / 80.0,
            CmdKind::Trim => secs += 6.0,
            CmdKind::ColorChange => secs += 45.0,
            _ => {}
        }
        if c.is_move() {
            pos = c.pos();
        }
    }
    (connectors, stitches, secs / 60.0, reused as f64 / stitches.max(1) as f64)
}

/// D-64 numbers on the benchmark text (`cargo test -p kasnak-text --release report_d64 -- --ignored --nocapture`).
#[test]
#[ignore]
fn report_d64() {
    let mut fonts = builtin_font_names();
    fonts.push("system:Arial".into());
    let letters = 14.0;
    for f in fonts {
        let font = match f.strip_prefix("system:") {
            Some(fam) => FontRef::System { family: fam.into(), bold: false, italic: false },
            None => FontRef::Builtin { name: f.clone() },
        };
        let spec = |gs: GlyphStitch| TextSpec {
            text: "HAPPY HALLOWEEN".into(),
            font: font.clone(),
            height_mm: 14.0,
            glyph_stitch: gs,
            ..TextSpec::default()
        };
        let mut line = format!("{f:18}");
        for (tag, gs, v) in [
            ("run v3", GlyphStitch::Run, 3),
            ("run v4", GlyphStitch::Run, 4),
            ("outline", GlyphStitch::Outline, 4),
        ] {
            let (_, p) = plan_like_engine(&spec(gs), v);
            let (c, s, min, reuse) = lettering_metrics(&p);
            line.push_str(&format!(
                " | {tag}: {:.2} conn/letter, {:4} st/10, {:.1} min/10, reuse {:.0}%",
                c as f64 / letters,
                (s as f64 * 10.0 / letters) as usize,
                min * 10.0 / letters,
                reuse * 100.0
            ));
        }
        println!("{line}");
    }
}

/// D-64 previews: hollow-outline and joined run lettering (PNG, see the module docs).
#[test]
#[ignore]
fn review_d64() {
    for (f, tag) in [("kasnak-serif", "serif"), ("kasnak-sans", "sans"), ("system:Arial", "arial")] {
        let font = match f.strip_prefix("system:") {
            Some(fam) => FontRef::System { family: fam.into(), bold: false, italic: false },
            None => FontRef::Builtin { name: f.into() },
        };
        for (gs, g) in [(GlyphStitch::Outline, "outline"), (GlyphStitch::Run, "run")] {
            let spec = TextSpec {
                text: "HAPPY HALLOWEEN".into(),
                font: font.clone(),
                height_mm: 14.0,
                glyph_stitch: gs,
                ..TextSpec::default()
            };
            let (objects, p) = plan_like_engine(&spec, 4);
            stats(&format!("d64_{tag}_{g}"), &objects, &p);
            write_png(&format!("d64_{tag}_{g}"), &p, 1800, 300);
            if gs == GlyphStitch::Outline {
                let zoom = TextSpec { text: "HAP".into(), ..spec.clone() };
                let (_, zp) = plan_like_engine(&zoom, 4);
                write_png(&format!("d64_{tag}_{g}_zoom"), &zp, 1600, 700);
            }
        }
    }
}

/// Stitch lengths (mm) between consecutive needle drops (moves after a jump or trim excluded):
/// (median, p10, p90).
pub(crate) fn stitch_length_stats(p: &StitchPattern) -> (f64, f64, f64) {
    let mut lens = Vec::new();
    let mut prev: Option<Point> = None;
    for c in &p.commands {
        match c.kind {
            CmdKind::Stitch => {
                if let Some(q) = prev {
                    let d = q.dist(c.pos());
                    if d > 1e-6 {
                        lens.push(d);
                    }
                }
                prev = Some(c.pos());
            }
            CmdKind::Jump | CmdKind::Trim | CmdKind::ColorChange => prev = None,
            _ => {}
        }
    }
    lens.sort_by(f64::total_cmp);
    let q = |f: f64| lens.get(((lens.len() as f64 - 1.0) * f).round() as usize).copied().unwrap_or(0.0);
    (q(0.5), q(0.1), q(0.9))
}

/// Outline lettering stitch lengths on the benchmark text
/// (`cargo test -p kasnak-text --release report_outline_lengths -- --ignored --nocapture`).
#[test]
#[ignore]
fn report_outline_lengths() {
    let mut fonts = builtin_font_names();
    fonts.push("system:Arial".into());
    for f in fonts {
        let font = match f.strip_prefix("system:") {
            Some(fam) => FontRef::System { family: fam.into(), bold: false, italic: false },
            None => FontRef::Builtin { name: f.clone() },
        };
        let spec = TextSpec {
            text: "HAPPY HALLOWEEN".into(),
            font,
            height_mm: 14.0,
            glyph_stitch: GlyphStitch::Outline,
            ..TextSpec::default()
        };
        let o = Object::new(Shape::Text(spec.clone()), StitchKind::default(), 0);
        let t = std::time::Instant::now();
        let _ = expand_text_with(&o, 4);
        let cold = t.elapsed().as_secs_f64() * 1e3;
        let t = std::time::Instant::now();
        let _ = expand_text_with(&o, 4);
        let warm = t.elapsed().as_secs_f64() * 1e3;
        let (_, p) = plan_like_engine(&spec, 4);
        let (med, p10, p90) = stitch_length_stats(&p);
        let (c, s, min, reuse) = lettering_metrics(&p);
        println!(
            "{f:18} expand {cold:5.1}/{warm:4.1} ms  median {med:.2}  p10 {p10:.2}  p90 {p90:.2}  | conn {c}  stitches {s}  {:.1} min/10  reuse {:.0}%",
            min * 10.0 / 14.0,
            reuse * 100.0
        );
    }
}

/// Design aid: short outline stitches of one letter (`KASNAK_FONT`, `KASNAK_GLYPH`).
#[test]
#[ignore]
fn report_short_outline_stitches() {
    let font = std::env::var("KASNAK_FONT").unwrap_or_else(|_| "kasnak-small".into());
    let text = std::env::var("KASNAK_GLYPH").unwrap_or_else(|_| "H".into());
    let spec = TextSpec {
        text,
        font: FontRef::Builtin { name: font },
        height_mm: 14.0,
        glyph_stitch: GlyphStitch::Outline,
        align: TextAlign::Left,
        ..TextSpec::default()
    };
    let o = Object::new(Shape::Text(spec), StitchKind::default(), 0);
    for g in expand_text_with(&o, 4).unwrap() {
        let Shape::Path { path } = &g.shape else { continue };
        let pts: Vec<Point> = path.subpaths.iter().flat_map(|s| s.nodes.iter().map(|n| n.p)).collect();
        let short: Vec<String> = pts
            .windows(2)
            .filter(|w| w[0].dist(w[1]) < 0.9)
            .map(|w| format!("({:.2},{:.2})-{:.2}", w[0].x, w[0].y, w[0].dist(w[1])))
            .collect();
        println!("{}: {} points, {} short: {}", g.name, pts.len(), short.len(), short.join(" "));
    }
}

/// Design aid: the satin parts of a converted-font glyph and the outline of their union.
#[test]
#[ignore]
fn report_glyph_union() {
    let font = std::env::var("KASNAK_FONT").unwrap_or_else(|_| "kasnak-small".into());
    let text = std::env::var("KASNAK_GLYPH").unwrap_or_else(|_| "A".into());
    let f = fonts::registry::font(&font).expect("font");
    let spec = TextSpec {
        text: text.clone(),
        height_mm: 14.0,
        glyph_stitch: GlyphStitch::Satin,
        ..TextSpec::default()
    };
    let lines = fonts::sew::shape_lines(
        f,
        &text,
        &spec,
        &kasnak_core::Underlay::Auto,
        kasnak_core::defaults::DEFAULTS_VERSION,
    );
    let parts = &lines[0][0].parts;
    for p in parts {
        let kind = if p.travel {
            "travel"
        } else if p.column.is_some() {
            "column"
        } else {
            "other"
        };
        println!("part {kind}: {} subpaths", p.path.subpaths.len());
    }
    let areas: Vec<kasnak_geom::Polygon> = parts
        .iter()
        .filter(|p| !p.travel)
        .flat_map(|p| {
            hollow::part_area(&p.path, &p.stitch, p.column.as_ref().map(|c| (&c.rail_a, &c.rail_b)), 0.03)
        })
        .collect();
    let union = kasnak_geom::simplify_polygons(&areas);
    for poly in &union {
        let r = &poly.outer;
        let segs: Vec<String> = r.iter().take(80).map(|p| format!("({:.2},{:.2})", p.x, p.y)).collect();
        println!("outer {} pts: {}", r.len(), segs.join(" "));
        let (before, after, spans) = hollow::ring_debug(r, 1.54);
        let sp: Vec<String> = spans.iter().map(|l| format!("{l:.2}")).collect();
        println!("corners {before} -> {after}; spans {}", sp.join(" "));
    }
}

/// Design aid: the first switch of a 20-letter line to Outline in a fresh process, split into
/// phases (`KASNAK_FONT`; run alone: `cargo test -p kasnak-text --release
/// profile_outline_first_use -- --ignored --nocapture`).
#[test]
#[ignore]
fn profile_outline_first_use() {
    use std::time::Instant;
    let f = std::env::var("KASNAK_FONT").unwrap_or_else(|_| "kasnak-small".into());
    let font = match f.strip_prefix("system:") {
        Some(fam) => FontRef::System { family: fam.into(), bold: false, italic: false },
        None => FontRef::Builtin { name: f.clone() },
    };
    let h = if f == "kasnak-small" { 6.0 } else { 10.0 };
    let auto = TextSpec { text: "KASNAK EMBROIDERY 2026".into(), font, height_mm: h, ..TextSpec::default() };
    let o = Object::new(Shape::Text(auto.clone()), StitchKind::default(), 0);
    let t = Instant::now();
    expand_text_with(&o, 4).expect("auto");
    let auto_ms = t.elapsed().as_secs_f64() * 1e3;
    let outline = Object::new(
        Shape::Text(TextSpec { glyph_stitch: GlyphStitch::Outline, ..auto }),
        StitchKind::default(),
        0,
    );
    let t = Instant::now();
    let objs = expand_text_with(&outline, 4).expect("outline");
    let total = t.elapsed().as_secs_f64() * 1e3;
    let (union, rings) = (hollow::prof::ms(0), hollow::prof::ms(1));
    println!(
        "{f:18} auto {auto_ms:6.1}  outline {total:6.1} ms = union {union:5.1} + rings {rings:5.1} + other {:5.1} ({} objects)",
        total - union - rings,
        objs.len()
    );
}

/// Design aid: like the benchmark's first switch to Outline — a fresh process, the 20-letter
/// line created directly in Outline, expanded, sewn and planned like the engine
/// (`KASNAK_FONT`; run alone in release).
#[test]
#[ignore]
fn profile_outline_fresh() {
    use std::time::Instant;
    let f = std::env::var("KASNAK_FONT").unwrap_or_else(|_| "kasnak-small".into());
    let font = match f.strip_prefix("system:") {
        Some(fam) => FontRef::System { family: fam.into(), bold: false, italic: false },
        None => FontRef::Builtin { name: f.clone() },
    };
    let h = if f == "kasnak-small" { 6.0 } else { 10.0 };
    let spec = TextSpec {
        text: "KASNAK EMBROIDERY 2026".into(),
        font,
        height_mm: h,
        glyph_stitch: GlyphStitch::Outline,
        ..TextSpec::default()
    };
    let t = Instant::now();
    let (objects, p) = plan_like_engine(&spec, 4);
    let ms = t.elapsed().as_secs_f64() * 1e3;
    let t = Instant::now();
    let _ = plan_like_engine(&TextSpec { text: "KASNAK EMBROIDERY 2027".into(), ..spec }, 4);
    let warm = t.elapsed().as_secs_f64() * 1e3;
    println!(
        "{f:18} first Outline (expand + sew + plan) {ms:6.1} ms, edit {warm:5.1} ms ({} objects, {} commands)",
        objects.len(),
        p.commands.len()
    );
}
