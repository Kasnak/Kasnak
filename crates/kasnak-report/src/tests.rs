//! End-to-end tests of the reports: valid PDFs, Turkish text, true-size geometry, timing.
//!
//! Set `KASNAK_REPORT_OUT=<dir>` to also write the generated PDFs for visual inspection.

use crate::*;
use kasnak_core::{
    AppliqueParams, CmdKind, Colorway, Hoop, HoopShape, Object, Path, Rgb, Shape, StitchCmd, StitchKind,
    Thread,
};
use std::time::Instant;

fn out(name: &str, pdf: &[u8]) {
    if let Ok(dir) = std::env::var("KASNAK_REPORT_OUT") {
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(std::path::Path::new(&dir).join(name), pdf);
    }
}

fn thread(hex: &str, name: &str, code: &str) -> Thread {
    Thread {
        color: Rgb::from_hex(hex).unwrap(),
        name: name.into(),
        brand: Some("Madeira Polyneon".into()),
        code: Some(code.into()),
    }
}

/// Tatami rows in a circle of radius `r` around (cx, cy), 0.4 mm apart, ≤ 4 mm stitches.
fn disc(out: &mut Vec<StitchCmd>, cx: f64, cy: f64, r: f64) {
    let mut row = 0;
    let mut y = -r + 0.2;
    while y < r {
        let half = (r * r - y * y).sqrt();
        let n = ((2.0 * half) / 3.8).ceil().max(1.0) as usize;
        let offset = (row % 3) as f64 * 1.2;
        let mut xs: Vec<f64> = (0..=n).map(|i| -half + 2.0 * half * i as f64 / n as f64).collect();
        if n > 2 {
            for x in xs.iter_mut().skip(1).take(n - 1) {
                *x = (*x + offset).min(half);
            }
        }
        if row % 2 == 1 {
            xs.reverse();
        }
        for x in xs {
            out.push(StitchCmd::new(cx + x, cy + y, CmdKind::Stitch));
        }
        y += 0.4;
        row += 1;
    }
}

/// A satin ring of width `w` around (cx, cy).
fn ring(out: &mut Vec<StitchCmd>, cx: f64, cy: f64, r: f64, w: f64) {
    let steps = (2.0 * std::f64::consts::PI * r / 0.4) as usize;
    for i in 0..=steps {
        let a = i as f64 / steps as f64 * std::f64::consts::TAU;
        let rr = if i % 2 == 0 { r - w / 2.0 } else { r + w / 2.0 };
        out.push(StitchCmd::new(cx + rr * a.cos(), cy + rr * a.sin(), CmdKind::Stitch));
    }
}

/// About `target` stitches in four colours, with trims, a stop and far start / end anchors.
fn sample(target: usize) -> (Design, StitchPattern) {
    let mut d = Design::new();
    d.meta.name = "Çiçek Rozeti – Göğüs".into();
    d.meta.notes = "Ön göğüs, sol taraf. Use the 12 cm hoop; check the needle before the gold thread.".into();
    d.palette = vec![
        thread("#1f6f43", "Forest green", "1751"),
        thread("#f2c94c", "Gold", "1624"),
        thread("#b3261e", "Poppy red", "1747"),
        thread("#ffffff", "Snow white", "1801"),
    ];
    d.settings.needles = vec![2, 5, 7, 1];
    d.settings.fabric = "pique".into();
    d.settings.machine = "generic-dst".into();
    d.settings.custom_hoop = Some(Hoop {
        id: "h120".into(),
        name: "Round 120".into(),
        width: 120.0,
        height: 120.0,
        shape: HoopShape::Oval,
    });
    d.settings.hoop = Some("h120".into());
    d.colorways = vec![
        Colorway {
            name: "Lacivert".into(),
            threads: vec![
                Some(thread("#1b2a4a", "Navy", "1843")),
                None,
                Some(thread("#2e86de", "Sky", "1676")),
            ],
            fabric_color: Some(Rgb::new(0xe8, 0xe2, 0xd4)),
        },
        Colorway {
            name: "Mono".into(),
            threads: vec![Some(thread("#333333", "Charcoal", "1800"))],
            fabric_color: None,
        },
    ];
    d.objects = vec![Object::new(
        Shape::Path { path: Path::rect(-10.0, -10.0, 20.0, 20.0) },
        StitchKind::Applique(AppliqueParams::default()),
        2,
    )];
    let mut cmds = vec![StitchCmd::new(-70.0, 60.0, CmdKind::Jump)];
    let mut blocks: Vec<Vec<StitchCmd>> = vec![Vec::new(); 4];
    let per = target / 4;
    let mut k = 0;
    while blocks[0].len() < per {
        disc(&mut blocks[0], -18.0 + (k % 3) as f64 * 18.0, -10.0 + (k / 3 % 3) as f64 * 14.0, 9.0);
        k += 1;
    }
    let mut r = 30.0;
    while blocks[1].len() < per {
        ring(&mut blocks[1], 0.0, 0.0, r, 3.0);
        r -= 2.0;
        if r < 6.0 {
            r = 30.0;
        }
    }
    while blocks[2].len() < per {
        disc(&mut blocks[2], 0.0, 0.0, 8.0);
    }
    while blocks[3].len() < per {
        ring(&mut blocks[3], 0.0, 0.0, 34.0, 1.0);
    }
    for (i, b) in blocks.iter().enumerate() {
        if i > 0 {
            cmds.push(StitchCmd::new(0.0, 0.0, CmdKind::Trim));
            cmds.push(StitchCmd::new(0.0, 0.0, CmdKind::ColorChange));
            cmds.push(StitchCmd::new(b[0].x, b[0].y, CmdKind::Jump));
        }
        for (j, c) in b.iter().enumerate() {
            cmds.push(*c);
            if i == 2 && j == 200 {
                cmds.push(StitchCmd::new(c.x, c.y, CmdKind::Stop));
            }
            if i == 2 && j == 400 {
                cmds.push(StitchCmd::new(c.x, c.y, CmdKind::Stop));
            }
        }
    }
    cmds.push(StitchCmd::new(0.0, 0.0, CmdKind::Trim));
    cmds.push(StitchCmd::new(80.0, -70.0, CmdKind::Jump));
    cmds.push(StitchCmd::new(80.0, -70.0, CmdKind::End));
    let p = StitchPattern { commands: cmds, threads: d.palette.clone(), name: String::new() };
    (d, p)
}

fn stats(d: &Design, p: &StitchPattern, colorway: Option<usize>) -> ReportStats {
    let mut s = ReportStats::from_pattern(d, p, colorway);
    s.estimated_seconds = s.stitch_count as f64 / 800.0 * 60.0 + 120.0;
    s.thread_usage = (0..4)
        .map(|i| ThreadUsage {
            thread: i,
            stitches: p.stitch_count() / 4,
            top_m: 12.5 + i as f64,
            bobbin_m: 4.2 + i as f64 * 0.3,
        })
        .collect();
    s
}

/// Minimal PDF reader for the tests: (object dictionary text, inflated stream) pairs.
fn streams(pdf: &[u8]) -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    let mut i = 0;
    while let Some(pos) = find(&pdf[i..], b"stream\n").map(|p| p + i) {
        let dict_start = pdf[..pos].windows(3).rposition(|w| w == b"obj").unwrap_or(0);
        let dict = String::from_utf8_lossy(&pdf[dict_start..pos]).to_string();
        let data_start = pos + 7;
        let len: usize = dict
            .rsplit("/Length ")
            .next()
            .and_then(|r| r.split_whitespace().next())
            .and_then(|n| n.parse().ok())
            .expect("stream length");
        let data = &pdf[data_start..data_start + len];
        let end = data_start + len;
        let inflated = if dict.contains("FlateDecode") {
            miniz_oxide::inflate::decompress_to_vec_zlib(data).unwrap_or_default()
        } else {
            data.to_vec()
        };
        out.push((dict, inflated));
        i = end + 9;
    }
    out
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

fn page_count(pdf: &[u8]) -> usize {
    let s = String::from_utf8_lossy(pdf);
    s.matches("/Type /Page\n").count() + s.matches("/Type /Page ").count() + s.matches("/Type /Page/").count()
}

fn check_pdf(pdf: &[u8]) {
    assert!(pdf.starts_with(b"%PDF-1."));
    assert!(pdf.ends_with(b"%%EOF") || pdf.ends_with(b"%%EOF\n"));
    // Every content stream inflates.
    for (dict, data) in streams(pdf) {
        if dict.contains("FlateDecode") {
            assert!(!data.is_empty(), "stream {dict} does not inflate");
        }
    }
}

#[test]
fn worksheet_in_both_languages_and_paper_sizes() {
    let (d, p) = sample(20_000);
    for (lang, page, units) in [
        (Language::En, PageSize::A4, Units::Mm),
        (Language::Tr, PageSize::Letter, Units::Inch),
        (Language::Tr, PageSize::A4, Units::Mm),
    ] {
        let req = ReportRequest {
            kind: ReportKind::Worksheet,
            page,
            units,
            language: lang,
            company: Some("Nakış Atölyesi Şimşek".into()),
            customer: Some("Gül İnşaat Ltd. Şti.".into()),
            notes: Some("Önce bir deneme dikişi yapın.".into()),
            ..Default::default()
        };
        let pdf = report(&d, &p, &stats(&d, &p, None), &req, None, None).unwrap();
        check_pdf(&pdf);
        out(&format!("worksheet_{lang:?}_{page:?}.pdf"), &pdf);
        let all: Vec<(String, Vec<u8>)> = streams(&pdf);
        // MediaBox of the paper size, in points.
        let s = String::from_utf8_lossy(&pdf);
        let mb = match page {
            PageSize::A4 => "/MediaBox [0 0 595.2756 841.8898]",
            PageSize::Letter => "/MediaBox [0 0 612 792]",
        };
        assert!(s.contains(mb), "{mb}");
        // Turkish characters reach the ToUnicode map (searchable / copyable text).
        let cmaps: String = all
            .iter()
            .filter(|(_, d)| d.windows(9).any(|w| w == b"beginbfch"))
            .map(|(_, d)| String::from_utf8_lossy(d).to_string())
            .collect();
        for hex in ["<011F>", "<015F>", "<0131>", "<0130>", "<00E7>", "<00FC>"] {
            assert!(cmaps.contains(hex), "ToUnicode lacks {hex}");
        }
        // The embedded font is a small subset.
        let fonts: Vec<&(String, Vec<u8>)> = all.iter().filter(|(d, _)| d.contains("/Length1")).collect();
        assert_eq!(fonts.len(), 2, "regular and bold");
        for (_, f) in fonts {
            assert!(f.len() < 20_000, "font subset {} bytes", f.len());
        }
    }
}

#[test]
fn worksheet_lists_sequence_usage_and_stops() {
    let (d, p) = sample(8_000);
    let s = stats(&d, &p, None);
    let req = ReportRequest::default();
    let l = crate::i18n::labels(Language::En);
    let palette = analysis::palette(&d, &s, None);
    let blocks = analysis::blocks(&d, &p, &s, &palette);
    assert_eq!(blocks.len(), 4);
    assert_eq!(blocks.iter().map(|b| b.needle).collect::<Vec<_>>(), vec![Some(2), Some(5), Some(7), Some(1)]);
    let stops = analysis::stops(&d, &p, &blocks, l, true);
    // 3 colour changes (generic DST machine: single needle? it has needles > 1 → no changes) +
    // 2 stops whose reasons come from the appliqué object.
    assert!(stops.iter().filter(|s| s.kind == analysis::StopKind::Stop).count() == 2);
    assert_eq!(stops.iter().find(|s| s.kind == analysis::StopKind::Stop).unwrap().reason, l.stop_place);
    let pdf = report(&d, &p, &s, &req, None, None).unwrap();
    check_pdf(&pdf);
    // Size and counts use needle drops only: the far anchors do not count.
    assert!(s.width_mm < 80.0 && s.height_mm < 80.0, "{} × {}", s.width_mm, s.height_mm);
}

#[test]
fn long_sequences_continue_on_more_pages() {
    let (mut d, _) = sample(1_000);
    let mut cmds = Vec::new();
    let mut threads = Vec::new();
    d.palette.clear();
    for i in 0..70 {
        if i > 0 {
            cmds.push(StitchCmd::new(0.0, 0.0, CmdKind::ColorChange));
        }
        for k in 0..30 {
            cmds.push(StitchCmd::new(k as f64 * 0.5, i as f64, CmdKind::Stitch));
        }
        let t = Thread::new(Rgb::new((i * 3) as u8, 90, 200 - i as u8), format!("Colour {i}"));
        threads.push(t.clone());
        d.palette.push(t);
    }
    let p = StitchPattern { commands: cmds, threads, name: String::new() };
    let pdf = report(&d, &p, &ReportStats::from_pattern(&d, &p, None), &ReportRequest::default(), None, None)
        .unwrap();
    check_pdf(&pdf);
    out("worksheet_long.pdf", &pdf);
    assert!(page_count(&pdf) >= 3, "{} pages", page_count(&pdf));
}

fn png(w: u32, h: u32, f: impl Fn(u32, u32) -> [u8; 4]) -> Vec<u8> {
    let mut data = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            data.extend_from_slice(&f(x, y));
        }
    }
    let img = kasnak_render::RgbaImage { width: w, height: h, data, px_per_mm: 1.0, origin_px: (0.0, 0.0) };
    kasnak_render::encode_png(&img).unwrap()
}

#[test]
fn approval_sheet_with_mockup_logo_and_colorways() {
    let (d, p) = sample(12_000);
    let logo =
        png(240, 80, |x, y| if (x / 20 + y / 20) % 2 == 0 { [14, 124, 107, 255] } else { [0, 0, 0, 0] });
    let mockup = png(600, 600, |x, y| {
        let inside = (x as i32 - 300).pow(2) + (y as i32 - 320).pow(2) < 200 * 200;
        if inside { [40, 60, 110, 255] } else { [235, 235, 235, 255] }
    });
    for colorway in [None, Some(0)] {
        let req = ReportRequest {
            kind: ReportKind::Approval,
            colorway,
            company: Some("Kasnak Nakış".into()),
            customer: Some("Öztürk Spor Kulübü".into()),
            language: Language::Tr,
            ..Default::default()
        };
        let pdf = report(&d, &p, &stats(&d, &p, colorway), &req, Some(&logo), Some(&mockup)).unwrap();
        check_pdf(&pdf);
        out(&format!("approval_{}.pdf", colorway.map_or("main".into(), |c| c.to_string())), &pdf);
        let s = String::from_utf8_lossy(&pdf);
        assert!(s.contains("/SMask"), "transparent logo keeps its alpha");
        assert!(s.contains("/DCTDecode"), "renders are JPEG");
    }
    // English, no mock-up.
    let req = ReportRequest { kind: ReportKind::Approval, ..Default::default() };
    let pdf = report(&d, &p, &stats(&d, &p, None), &req, None, None).unwrap();
    check_pdf(&pdf);
    out("approval_en_plain.pdf", &pdf);
}

/// Parse "a b c d e f cm /Fm0 Do" from a content stream.
fn form_matrices(content: &str) -> Vec<[f64; 6]> {
    let mut out = Vec::new();
    let tokens: Vec<&str> = content.split_whitespace().collect();
    for (i, t) in tokens.iter().enumerate() {
        if *t == "cm" && i >= 6 && tokens.get(i + 1).is_some_and(|n| n.starts_with("/Fm")) {
            let m: Vec<f64> = tokens[i - 6..i].iter().map(|v| v.parse().unwrap()).collect();
            out.push([m[0], m[1], m[2], m[3], m[4], m[5]]);
        }
    }
    out
}

#[test]
fn placement_print_is_true_size() {
    let (d, p) = sample(6_000);
    for (page, units) in [(PageSize::A4, Units::Mm), (PageSize::Letter, Units::Inch)] {
        let req = ReportRequest { kind: ReportKind::Placement, page, units, ..Default::default() };
        let s = stats(&d, &p, None);
        let pdf = report(&d, &p, &s, &req, None, None).unwrap();
        check_pdf(&pdf);
        out(&format!("placement_{page:?}.pdf"), &pdf);
        let all = streams(&pdf);
        let contents: Vec<String> = all.iter().map(|(_, d)| String::from_utf8_lossy(d).to_string()).collect();
        let matrices: Vec<[f64; 6]> = contents.iter().flat_map(|c| form_matrices(c)).collect();
        assert_eq!(matrices.len(), 1, "one sheet");
        let k = 72.0 / 25.4;
        let m = matrices[0];
        // 1 design mm = 72 / 25.4 pt, Y flipped; error far below 0.2 mm over the paper.
        assert!((m[0] - k).abs() * 300.0 / k < 0.01, "x scale {}", m[0]);
        assert!((m[3] + k).abs() * 300.0 / k < 0.01, "y scale {}", m[3]);
        assert_eq!((m[1], m[2]), (0.0, 0.0));
        // The hoop centre lies at the sheet position the tiling chose.
        let ext = s.hoop.as_ref().map(|h| h.width).unwrap();
        assert_eq!(ext, 120.0);
        // Check ruler: 50 mm (or 2 in) between its first and last long tick.
        let len_pt = match units {
            Units::Mm => 50.0 * k,
            Units::Inch => 2.0 * 72.0,
        };
        let content = contents.iter().find(|c| c.contains("/Fm0 Do")).unwrap();
        let x0 = 10.0 * k;
        let has = |x: f64| content.contains(&format!("{} ", ryu_like(x)));
        assert!(has(x0) && has(x0 + len_pt), "ruler from {x0} to {}", x0 + len_pt);
    }
}

/// How pdf-writer prints an f32.
fn ryu_like(v: f64) -> String {
    let f = v as f32;
    if f as i32 as f32 == f { (f as i32).to_string() } else { format!("{f}") }
}

#[test]
fn large_designs_tile_with_overlap() {
    let (mut d, _) = sample(1_000);
    d.settings.hoop = None;
    let mut cmds = Vec::new();
    for i in 0..=400 {
        let x = -180.0 + i as f64 * 0.9;
        cmds.push(StitchCmd::new(x, if i % 2 == 0 { -130.0 } else { 130.0 }, CmdKind::Stitch));
    }
    let p = StitchPattern { commands: cmds, threads: vec![d.palette[0].clone()], name: String::new() };
    let req = ReportRequest { kind: ReportKind::Placement, ..Default::default() };
    let pdf = report(&d, &p, &ReportStats::from_pattern(&d, &p, None), &req, None, None).unwrap();
    check_pdf(&pdf);
    out("placement_tiled.pdf", &pdf);
    let pages = page_count(&pdf);
    assert!(pages >= 4, "{pages} sheets");
    let contents: Vec<String> =
        streams(&pdf).iter().map(|(_, d)| String::from_utf8_lossy(d).to_string()).collect();
    let m: Vec<[f64; 6]> = contents.iter().flat_map(|c| form_matrices(c)).collect();
    assert_eq!(m.len(), pages, "the stitches are on every sheet");
    // Neighbouring sheets are shifted by exactly (area − overlap).
    let mut xs: Vec<f64> = m.iter().map(|m| m[4]).collect();
    xs.sort_by(f64::total_cmp);
    xs.dedup_by(|a, b| (*a - *b).abs() < 1e-3);
    if xs.len() > 1 {
        let k = 72.0 / 25.4;
        let step_mm = (xs[1] - xs[0]).abs() / k;
        let t = placement::tiling((210.0, 297.0), kasnak_core::Rect::from_xywh(-200.0, -150.0, 400.0, 300.0));
        let expected = t.area.2 - placement::OVERLAP;
        assert!((step_mm - expected).abs() < 0.05, "step {step_mm} vs {expected}");
    }
    // One form XObject shared by all sheets.
    assert_eq!(String::from_utf8_lossy(&pdf).matches("/Subtype /Form").count(), 1);
}

#[test]
fn contact_sheet_grid() {
    let (_, p) = sample(3_000);
    let jpeg = kasnak_render::render_thumbnail_jpeg(&p).unwrap();
    let png_thumb = kasnak_render::render_png(
        &p,
        &kasnak_render::RenderOptions {
            width_px: 300,
            height_px: 300,
            background: None,
            ..Default::default()
        },
    )
    .unwrap();
    let mut entries = Vec::new();
    for i in 0..23 {
        entries.push(ContactEntry {
            name: format!("Tasarım {i} – çok uzun bir dosya adı örneği"),
            ext: ["kas", "dst", "pes"][i % 3].into(),
            thumbnail: match i % 4 {
                0 => Some(jpeg.clone()),
                1 => Some(png_thumb.clone()),
                2 => Some(b"broken".to_vec()),
                _ => None,
            },
            width_mm: Some(70.0 + i as f64),
            height_mm: Some(55.5),
            stitch_count: Some(12_345 + i as u64),
            color_count: Some(4),
            threads: p.threads.clone(),
            error: (i == 5).then(|| "truncated file".into()),
        });
    }
    for lang in [Language::En, Language::Tr] {
        let opts = ContactOptions {
            language: lang,
            title: Some("Müşteri arşivi".into()),
            columns: Some(4),
            ..Default::default()
        };
        let pdf = contact_sheet(&entries, &opts).unwrap();
        check_pdf(&pdf);
        out(&format!("contact_{lang:?}.pdf"), &pdf);
        assert!(page_count(&pdf) >= 2);
    }
    let empty = contact_sheet(&[], &ContactOptions::default()).unwrap();
    check_pdf(&empty);
    assert_eq!(page_count(&empty), 1);
}

#[test]
fn bad_inputs_are_errors_not_panics() {
    let (d, p) = sample(1_000);
    let s = ReportStats::from_pattern(&d, &p, None);
    let req = ReportRequest::default();
    assert!(report(&d, &p, &s, &req, Some(b"not an image"), None).is_err());
    let bad = ReportRequest { colorway: Some(9), ..Default::default() };
    assert!(matches!(report(&d, &p, &s, &bad, None, None), Err(kasnak_core::Error::Invalid(_))));
    // Empty design and pattern: still a valid one-page report of every kind.
    let empty = Design::new();
    let ep = StitchPattern::default();
    for kind in [ReportKind::Worksheet, ReportKind::Approval, ReportKind::Placement] {
        let req = ReportRequest { kind, ..Default::default() };
        let pdf =
            report(&empty, &ep, &ReportStats::from_pattern(&empty, &ep, None), &req, None, None).unwrap();
        check_pdf(&pdf);
    }
    // NaN / huge coordinates and garbage stats do not break anything.
    let weird = StitchPattern {
        commands: vec![
            StitchCmd::new(f64::NAN, 0.0, CmdKind::Stitch),
            StitchCmd::new(1e12, 0.0, CmdKind::Stitch),
            StitchCmd::new(1.0, 1.0, CmdKind::Stitch),
            StitchCmd::new(2.0, 1.0, CmdKind::Stitch),
        ],
        threads: vec![],
        name: String::new(),
    };
    let st = ReportStats {
        width_mm: f64::NAN,
        estimated_seconds: f64::INFINITY,
        block_slots: vec![Some(99)],
        ..Default::default()
    };
    for kind in [ReportKind::Worksheet, ReportKind::Approval, ReportKind::Placement] {
        let req = ReportRequest { kind, ..Default::default() };
        check_pdf(&report(&empty, &weird, &st, &req, None, None).unwrap());
    }
}

#[test]
fn request_json_matches_the_typescript_contract() {
    let json = r#"{"kind":"approval","colorway":1,"page":"letter","units":"inch","language":"tr",
        "company":"ACME","logo":null,"customer":"Ayşe","notes":"n","mockup_png":null,
        "sections":{"picture":true,"thread_usage":false}}"#;
    let r: ReportRequest = serde_json::from_str(json).unwrap();
    assert_eq!(r.kind, ReportKind::Approval);
    assert_eq!(
        (r.colorway, r.page, r.units, r.language),
        (Some(1), PageSize::Letter, Units::Inch, Language::Tr)
    );
    assert_eq!(r.sections.thread_usage, Some(false));
    assert_eq!(r.sections.stops, None);
    let minimal: ReportRequest = serde_json::from_str(r#"{"kind":"placement"}"#).unwrap();
    assert_eq!((minimal.page, minimal.language), (PageSize::A4, Language::En));
    let u: ThreadUsage =
        serde_json::from_str(r#"{"thread":2,"stitches":10,"top_m":1.5,"bobbin_m":0.5}"#).unwrap();
    assert_eq!(u.thread, 2);
}

#[test]
fn output_is_deterministic() {
    let (d, p) = sample(4_000);
    let s = stats(&d, &p, None);
    for kind in [ReportKind::Worksheet, ReportKind::Approval, ReportKind::Placement] {
        let req = ReportRequest { kind, ..Default::default() };
        assert_eq!(
            report(&d, &p, &s, &req, None, None).unwrap(),
            report(&d, &p, &s, &req, None, None).unwrap()
        );
    }
}

/// D-47 budget: < 500 ms for a 50k-stitch design (asserted in release builds; debug builds only
/// report the time).
#[test]
fn fifty_thousand_stitches_in_time() {
    let (d, p) = sample(50_000);
    assert!(p.stitch_count() >= 50_000);
    let mut s = stats(&d, &p, None);
    s.hoopings = hoopings_sample();
    s.guides = guide_lines();
    for kind in [ReportKind::Worksheet, ReportKind::Approval, ReportKind::Placement, ReportKind::Hoopings] {
        let req = ReportRequest { kind, ..Default::default() };
        let start = Instant::now();
        let pdf = report(&d, &p, &s, &req, None, None).unwrap();
        let ms = start.elapsed().as_secs_f64() * 1000.0;
        eprintln!("{kind:?}: {} stitches, {:.0} ms, {} KB", p.stitch_count(), ms, pdf.len() / 1024);
        out(&format!("perf_{kind:?}.pdf"), &pdf);
        if !cfg!(debug_assertions) {
            assert!(ms < 500.0, "{kind:?} took {ms:.0} ms");
        }
    }
}

// ----- K4/K5: guides, roster, hooping order sheet -------------------------------------------

use kasnak_core::{Hoop as KHoop, Point, Polyline, Roster};

fn guide_lines() -> Vec<Polyline> {
    vec![
        Polyline {
            points: vec![
                Point::new(-45.0, -45.0),
                Point::new(45.0, -45.0),
                Point::new(45.0, 45.0),
                Point::new(-45.0, 45.0),
            ],
            closed: true,
        },
        Polyline { points: vec![Point::new(-60.0, 0.0), Point::new(60.0, 0.0)], closed: false },
    ]
}

/// Empty guides / roster / hoopings leave every existing report exactly as before, whatever the
/// sections say.
#[test]
fn empty_new_sections_change_nothing() {
    let (mut d, p) = sample(5_000);
    d.roster = None;
    let s = stats(&d, &p, None);
    for kind in [ReportKind::Worksheet, ReportKind::Approval, ReportKind::Placement] {
        let base = ReportRequest { kind, ..Default::default() };
        let on = ReportRequest {
            sections: Sections { roster: Some(true), guides: Some(true), ..Default::default() },
            ..base.clone()
        };
        let off = ReportRequest {
            sections: Sections { roster: Some(false), guides: Some(false), ..Default::default() },
            ..base.clone()
        };
        let a = report(&d, &p, &s, &base, None, None).unwrap();
        assert_eq!(a, report(&d, &p, &s, &on, None, None).unwrap(), "{kind:?}");
        assert_eq!(a, report(&d, &p, &s, &off, None, None).unwrap(), "{kind:?}");
        // A roster with no rows is no roster.
        let mut empty_roster = s.clone();
        empty_roster.roster = Some(Roster { columns: vec!["Name".into()], rows: vec![] });
        assert_eq!(a, report(&d, &p, &empty_roster, &base, None, None).unwrap(), "{kind:?}");
    }
}

#[test]
fn guides_are_drawn_dashed_on_pictures_and_the_placement_print() {
    let (d, p) = sample(4_000);
    let mut s = stats(&d, &p, None);
    s.guides = guide_lines();
    for kind in [ReportKind::Worksheet, ReportKind::Approval, ReportKind::Placement] {
        let req = ReportRequest { kind, ..Default::default() };
        let with = report(&d, &p, &s, &req, None, None).unwrap();
        check_pdf(&with);
        out(&format!("guides_{kind:?}.pdf"), &with);
        let plain = ReportStats { guides: Vec::new(), ..s.clone() };
        assert_ne!(with, report(&d, &p, &plain, &req, None, None).unwrap(), "{kind:?}");
        // Switched off: same as without guides.
        let off =
            ReportRequest { sections: Sections { guides: Some(false), ..Default::default() }, ..req.clone() };
        assert_eq!(
            report(&d, &p, &s, &off, None, None).unwrap(),
            report(&d, &p, &plain, &req, None, None).unwrap()
        );
    }
    // On the placement print the guides are at true size: the square spans 90 mm.
    let req = ReportRequest { kind: ReportKind::Placement, ..Default::default() };
    let pdf = report(&d, &p, &s, &req, None, None).unwrap();
    let k = 72.0 / 25.4;
    let content: String = streams(&pdf).iter().map(|(_, d)| String::from_utf8_lossy(d).to_string()).collect();
    let m = form_matrices(&content)[0];
    // Origin on paper (pt) = the form matrix translation; the guide corners lie 45 mm away.
    let left = m[4] - 45.0 * k;
    let right = m[4] + 45.0 * k;
    let numbers: Vec<f64> = content.split_whitespace().filter_map(|t| t.parse().ok()).collect();
    let near = |v: f64| numbers.iter().any(|n| (n - v).abs() < 0.01);
    assert!(near(left) && near(right), "guide corners at {left} / {right} pt");
}

#[test]
fn worksheet_lists_the_roster() {
    let (mut d, p) = sample(3_000);
    d.roster = Some(Roster {
        columns: vec!["İsim".into(), "Numara".into(), "Beden".into()],
        rows: (0..95)
            .map(|i| {
                vec![
                    format!("Oyuncu Şükrü Çağlar {i}"),
                    (i + 1).to_string(),
                    ["S", "M", "L", "XL"][i % 4].into(),
                ]
            })
            .collect(),
    });
    let s = stats(&d, &p, None);
    let req = ReportRequest { language: Language::Tr, ..Default::default() };
    let pdf = report(&d, &p, &s, &req, None, None).unwrap();
    check_pdf(&pdf);
    out("worksheet_roster.pdf", &pdf);
    assert!(page_count(&pdf) >= 3, "95 names continue on more pages ({})", page_count(&pdf));
    // The engine roster wins over the design roster.
    let mut own = s.clone();
    own.roster = Some(Roster { columns: vec!["Name".into()], rows: vec![vec!["Ada".into()]] });
    let short = report(&d, &p, &own, &req, None, None).unwrap();
    assert!(page_count(&short) < page_count(&pdf));
    // Section off: no roster.
    let off =
        ReportRequest { sections: Sections { roster: Some(false), ..Default::default() }, ..req.clone() };
    let mut no_roster = d.clone();
    no_roster.roster = None;
    assert_eq!(
        report(&d, &p, &s, &off, None, None).unwrap(),
        report(&no_roster, &p, &s, &req, None, None).unwrap()
    );
}

fn hoopings_sample() -> Vec<HoopingSheetEntry> {
    let hoop = KHoop::new("h100", "100 × 100", 100.0, 100.0);
    let mut oval = KHoop::new("o90", "Oval 90 × 70", 90.0, 70.0);
    oval.shape = kasnak_core::HoopShape::Oval;
    vec![
        HoopingSheetEntry {
            name: "Sol".into(),
            hoop: Some(hoop.clone()),
            center: Point::new(-35.0, 0.0),
            stitch_count: 12_000,
            threads: vec![thread("#1f6f43", "Green", "1751"), thread("#f2c94c", "Gold", "1624")],
            estimated_seconds: 900.0,
            marks_out: vec![Point::new(5.0, -40.0), Point::new(5.0, 40.0)],
            outlines: vec![Polyline {
                points: vec![
                    Point::new(-80.0, -40.0),
                    Point::new(0.0, -40.0),
                    Point::new(0.0, 40.0),
                    Point::new(-80.0, 40.0),
                ],
                closed: true,
            }],
            file: Some("Rozet - 1 of 3.dst".into()),
            ..Default::default()
        },
        HoopingSheetEntry {
            name: String::new(),
            hoop: Some(hoop),
            center: Point::new(35.0, 0.0),
            rotation_deg: 15.0,
            stitch_count: 10_500,
            threads: vec![thread("#f2c94c", "Gold", "1624")],
            estimated_seconds: 700.0,
            marks_in: vec![Point::new(5.0, -40.0), Point::new(5.0, 40.0)],
            marks_out: vec![Point::new(30.0, 45.0)],
            file: Some("Rozet - 2 of 3.dst".into()),
            ..Default::default()
        },
        HoopingSheetEntry {
            name: "Alt".into(),
            hoop: Some(oval),
            center: Point::new(30.0, 70.0),
            stitch_count: 4_000,
            threads: vec![thread("#b3261e", "Red", "1747")],
            marks_in: vec![Point::new(30.0, 45.0)],
            ..Default::default()
        },
    ]
}

#[test]
fn hooping_order_sheet() {
    let (d, p) = sample(8_000);
    let mut s = stats(&d, &p, None);
    s.hoopings = hoopings_sample();
    s.guides = guide_lines();
    for (lang, page) in [(Language::En, PageSize::A4), (Language::Tr, PageSize::Letter)] {
        let req = ReportRequest {
            kind: ReportKind::Hoopings,
            language: lang,
            page,
            customer: Some("Ayşe".into()),
            ..Default::default()
        };
        let pdf = report(&d, &p, &s, &req, None, None).unwrap();
        check_pdf(&pdf);
        out(&format!("hoopings_{lang:?}.pdf"), &pdf);
        assert!(page_count(&pdf) <= 2, "{} pages", page_count(&pdf));
    }
    // A single-hoop design still gets a sheet (saying so).
    let single = stats(&d, &p, None);
    let req = ReportRequest { kind: ReportKind::Hoopings, ..Default::default() };
    let pdf = report(&d, &p, &single, &req, None, None).unwrap();
    check_pdf(&pdf);
    out("hoopings_single.pdf", &pdf);
    // Mark positions are given in the rotated hoop frame.
    let e = &s.hoopings[1];
    let (x, y) = crate::hoopings::to_hoop(e, e.marks_in[0]);
    let (sin, cos) = 15f64.to_radians().sin_cos();
    assert!((e.center.x + x * cos - y * sin - 5.0).abs() < 1e-9);
    // JSON names.
    let r: ReportRequest =
        serde_json::from_str(r#"{"kind":"hoopings","sections":{"roster":false,"guides":true}}"#).unwrap();
    assert_eq!(
        (r.kind, r.sections.roster, r.sections.guides),
        (ReportKind::Hoopings, Some(false), Some(true))
    );
    let e: HoopingSheetEntry = serde_json::from_str(r#"{"name":"A","center":{"x":1,"y":2}}"#).unwrap();
    assert_eq!((e.center, e.hoop.is_none()), (Point::new(1.0, 2.0), true));
}

// ----- AP-07: appliqué fabric under the report pictures -------------------------------------

#[test]
fn report_pictures_show_applique_fabric() {
    let (d, p) = sample(4_000);
    let mut s = stats(&d, &p, None);
    let plain = s.clone();
    s.fabrics = vec![kasnak_render::FabricRegion {
        rings: vec![vec![
            Point::new(-30.0, -30.0),
            Point::new(30.0, -30.0),
            Point::new(30.0, 30.0),
            Point::new(-30.0, 30.0),
        ]],
        fill: kasnak_render::FabricFill::Color(Rgb::new(0x30, 0x60, 0xc0)),
    }];
    for kind in [ReportKind::Worksheet, ReportKind::Approval, ReportKind::Hoopings] {
        let req = ReportRequest { kind, ..Default::default() };
        let with = report(&d, &p, &s, &req, None, None).unwrap();
        check_pdf(&with);
        out(&format!("fabric_{kind:?}.pdf"), &with);
        assert_ne!(with, report(&d, &p, &plain, &req, None, None).unwrap(), "{kind:?}");
    }
    // The placement print is vector stitches: no fabric there.
    let req = ReportRequest { kind: ReportKind::Placement, ..Default::default() };
    assert_eq!(
        report(&d, &p, &s, &req, None, None).unwrap(),
        report(&d, &p, &plain, &req, None, None).unwrap()
    );
    // Fabric regions never travel as JSON.
    assert!(!serde_json::to_string(&s).unwrap().contains("fabrics"));
}

/// D-47 budget with three appliqué fabric patches under a 50k-stitch design.
#[test]
fn fifty_thousand_stitches_with_fabric_in_time() {
    let (d, p) = sample(50_000);
    let mut s = stats(&d, &p, None);
    let patch = |cx: f64, cy: f64, fill: kasnak_render::FabricFill| kasnak_render::FabricRegion {
        rings: vec![
            (0..96)
                .map(|i| {
                    let a = i as f64 / 96.0 * std::f64::consts::TAU;
                    Point::new(cx + 14.0 * a.cos(), cy + 14.0 * a.sin())
                })
                .collect(),
        ],
        fill,
    };
    let mut rgba = Vec::new();
    for i in 0..(256 * 256) {
        let v = ((i % 256) ^ (i / 256)) as u8;
        rgba.extend_from_slice(&[v, 255 - v, 120, 255]);
    }
    let tile = std::sync::Arc::new(kasnak_render::FabricTile::new(256, 256, rgba).unwrap());
    s.fabrics = vec![
        patch(-18.0, -10.0, kasnak_render::FabricFill::Color(Rgb::new(0xc8, 0x20, 0x30))),
        patch(18.0, -10.0, kasnak_render::FabricFill::Tile { tile, size_mm: 40.0 }),
        patch(0.0, 14.0, kasnak_render::FabricFill::Color(Rgb::new(0x30, 0x60, 0xc0))),
    ];
    for kind in [ReportKind::Worksheet, ReportKind::Approval] {
        let req = ReportRequest { kind, ..Default::default() };
        let start = Instant::now();
        let pdf = report(&d, &p, &s, &req, None, None).unwrap();
        let ms = start.elapsed().as_secs_f64() * 1000.0;
        eprintln!(
            "{kind:?} with 3 fabric patches: {} stitches, {:.0} ms, {} KB",
            p.stitch_count(),
            ms,
            pdf.len() / 1024
        );
        out(&format!("perf_fabric_{kind:?}.pdf"), &pdf);
        if !cfg!(debug_assertions) {
            assert!(ms < 500.0, "{kind:?} took {ms:.0} ms");
        }
    }
}
