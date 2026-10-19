//! Visual review of wave K4 lettering (design aid, ignored tests):
//! `cargo test -p kasnak-text review_k4 -- --ignored --nocapture` writes PNG sew-out previews
//! to `$CARGO_TARGET_DIR/text-review/` (never commit them) and prints stitch / trim counts.

use super::*;
use kasnak_core::{
    BorderStitch, CmdKind, Design, FontRef, GlyphOverride, Point, ShadowStitch, StitchPattern, TextAlign,
    TextBorder, TextShadow,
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
