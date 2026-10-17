//! End-to-end sewing checks: expand text, generate stitches with `kasnak-stitch` and plan
//! them with `kasnak-plan` exactly like `kasnak_engine::generate_object` does (glyph objects
//! concatenated with jumps inside one text object), then count trims.

use super::*;
use kasnak_core::{
    CmdKind, Design, FontRef, GlyphStitch, ObjectStitches, StitchCmd, StitchPattern, TextAlign, TextSpec,
    defaults::{fabric_by_id, machine_by_id},
};

/// Plan a text object on the default machine / fabric.
pub(crate) fn plan_text(spec: TextSpec) -> StitchPattern {
    let object = Object::new(Shape::Text(spec), StitchKind::default(), 0);
    let mut design = Design::new();
    design.objects.push(object.clone());
    let machine = machine_by_id(&design.settings.machine).expect("default machine");
    let fabric = fabric_by_id(&design.settings.fabric).expect("default fabric");
    let ctx = kasnak_stitch::GenContext { fabric: &fabric, machine: &machine };
    let mut all: Vec<StitchCmd> = Vec::new();
    for g in expand_text(&object).expect("expand_text") {
        let s = kasnak_stitch::generate(&g, &ctx).expect("generate glyph object");
        if let Some(entry) = s.entry()
            && !all.is_empty()
        {
            all.push(StitchCmd::jump(entry));
        }
        all.extend(s.stitches);
    }
    let os = ObjectStitches::new(object.id, all);
    kasnak_plan::plan(&design, &[&os], &kasnak_plan::PlanContext { machine: &machine, fabric: &fabric })
        .expect("plan")
}

/// Trims before the last needle drop (the final trim at the end does not count).
pub(crate) fn inner_trims(p: &StitchPattern) -> usize {
    let last = p.commands.iter().rposition(|c| c.kind == CmdKind::Stitch).unwrap_or(0);
    p.commands[..last].iter().filter(|c| c.kind == CmdKind::Trim).count()
}

pub(crate) fn trims(text: &str, h: f64, font: &str, stitch: GlyphStitch) -> usize {
    inner_trims(&plan_text(TextSpec {
        text: text.into(),
        height_mm: h,
        font: FontRef::Builtin { name: font.into() },
        glyph_stitch: stitch,
        align: TextAlign::Left,
        ..TextSpec::default()
    }))
}

/// Design aid: `cargo test -p kasnak-text report_trims -- --ignored --nocapture`.
#[test]
#[ignore]
fn report_trims() {
    for font in ["kasnak-sans", "kasnak-block"] {
        for h in [8.0, 10.0, 12.0, 25.0] {
            let t = trims("Kasnak Ağaç 2026", h, font, GlyphStitch::Auto);
            println!("{font} {h} mm \"Kasnak Ağaç 2026\": {t} trims");
        }
        let mut line = String::new();
        for c in "EMWüABHKğöiLTOÇŞ8%".chars() {
            let t = trims(&c.to_string(), 10.0, font, GlyphStitch::Auto);
            line.push_str(&format!("{c} {t}, "));
        }
        println!("{font} 10 mm single glyphs: {line}");
        let mut line = String::new();
        for c in "KasnkAğaç20263EMWHB".chars() {
            let t = trims(&c.to_string(), 25.0, font, GlyphStitch::Auto);
            if t > 0 {
                line.push_str(&format!("{c} {t}, "));
            }
        }
        println!("{font} 25 mm glyphs with trims: {line}");
    }
}

/// Design aid: object boundaries of one glyph after stitch generation.
#[test]
#[ignore]
fn report_glyph_joins() {
    let c = std::env::var("KASNAK_GLYPH").unwrap_or_else(|_| "H".into());
    let h: f64 = std::env::var("KASNAK_HEIGHT").ok().and_then(|v| v.parse().ok()).unwrap_or(25.0);
    let spec = TextSpec { text: c, height_mm: h, align: TextAlign::Left, ..TextSpec::default() };
    let object = Object::new(Shape::Text(spec), StitchKind::default(), 0);
    let design = Design::new();
    let machine = machine_by_id(&design.settings.machine).unwrap();
    let fabric = fabric_by_id(&design.settings.fabric).unwrap();
    let ctx = kasnak_stitch::GenContext { fabric: &fabric, machine: &machine };
    let mut prev: Option<kasnak_core::Point> = None;
    for g in expand_text(&object).unwrap() {
        let s = kasnak_stitch::generate(&g, &ctx).unwrap();
        let sub = match &g.shape {
            Shape::Path { path } => path.subpaths[0].clone(),
            _ => unreachable!(),
        };
        let (entry, exit) =
            (s.entry().unwrap(), s.stitches.iter().rev().find(|c| c.is_move()).unwrap().pos());
        println!(
            "{:<22} path {:?} -> {:?} | stitches {:?} -> {:?} | gap from previous {:.2}",
            g.name,
            sub.nodes[0].p,
            sub.nodes[sub.nodes.len() - 1].p,
            entry,
            exit,
            prev.map_or(0.0, |p| p.dist(entry))
        );
        prev = Some(exit);
    }
}

#[test]
fn connected_glyphs_sew_without_internal_trims() {
    for font in ["kasnak-sans", "kasnak-block"] {
        for h in [8.0, 12.0, 25.0] {
            for c in "AEHKMNWBRTXYZkmwxzf#".chars() {
                let t = trims(&c.to_string(), h, font, GlyphStitch::Auto);
                assert_eq!(t, 0, "{font} {c:?} at {h} mm: {t} internal trims");
            }
        }
        // Running-stitch lettering too.
        for c in "AEHKMW".chars() {
            assert_eq!(trims(&c.to_string(), 10.0, font, GlyphStitch::Run), 0, "{font} {c:?} run");
        }
        // Detached parts (accents, dots) cost at most one trim each.
        for (c, parts) in [("ğ", 2), ("ö", 3), ("ü", 3), ("i", 2), ("%", 3)] {
            let t = trims(c, 10.0, font, GlyphStitch::Auto);
            assert!(t < parts, "{font} {c}: {t} trims for {parts} parts");
        }
        // QA sentence: at most one trim per gap between letters (13) plus the breve of ğ.
        for h in [8.0, 12.0, 25.0] {
            let t = trims("Kasnak Ağaç 2026", h, font, GlyphStitch::Auto);
            assert!(t <= 14, "{font} at {h} mm: {t} trims");
        }
    }
}
