//! Integration tests for PDF / AI import (IO-02): faithfulness against the SVG import of the
//! same artwork, structure variants, and robustness against damaged or hostile files.

use kasnak_core::{Error, Object, Path, Rect, Shape, StitchKind, Thread};
use kasnak_svg::{SvgImportOptions, import_pdf, import_svg};

macro_rules! sample_bytes {
    ($name:literal) => {
        include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/samples/svg/", $name))
    };
}

const AS_IS: SvgImportOptions = SvgImportOptions { target_width_mm: None, center: false };

fn path(o: &Object) -> &Path {
    match &o.shape {
        Shape::Path { path } => path,
        other => panic!("expected a path: {other:?}"),
    }
}

fn bounds(objects: &[Object]) -> Rect {
    objects.iter().fold(Rect::EMPTY, |r, o| r.union(&path(o).bounds()))
}

/// Kind, parameters that matter, bounds and thread colour must agree.
fn assert_same(svg: &(Vec<Object>, Vec<Thread>), pdf: &(Vec<Object>, Vec<Thread>), tol: f64, label: &str) {
    let (so, st) = svg;
    let (po, pt) = pdf;
    let names =
        |o: &[Object]| o.iter().map(|o| format!("{} [{}]", o.name, o.stitch.name())).collect::<Vec<_>>();
    assert_eq!(names(so), names(po), "{label}: objects");
    for (a, b) in so.iter().zip(po) {
        match (&a.stitch, &b.stitch) {
            (StitchKind::Satin(x), StitchKind::Satin(y)) => {
                assert!(
                    (x.width - y.width).abs() <= 0.1 + 1e-9,
                    "{label} {}: satin width {} vs {}",
                    a.name,
                    x.width,
                    y.width
                );
                assert_eq!(x.centre_line, y.centre_line, "{label} {}", a.name);
            }
            (StitchKind::Fill(x), StitchKind::Fill(y)) => {
                assert_eq!(x.angle_deg, y.angle_deg, "{label} {}", a.name)
            }
            (StitchKind::Run(x), StitchKind::Run(y)) => {
                assert_eq!(x.repeats, y.repeats, "{label} {}", a.name)
            }
            (x, y) => assert_eq!(x.name(), y.name()),
        }
        let (ba, bb) = (path(a).bounds(), path(b).bounds());
        for (u, v) in [(ba.min.x, bb.min.x), (ba.min.y, bb.min.y), (ba.max.x, bb.max.x), (ba.max.y, bb.max.y)]
        {
            assert!((u - v).abs() <= tol, "{label} {}: bounds {ba:?} vs {bb:?}", a.name);
        }
        assert_eq!(path(a).subpaths.len(), path(b).subpaths.len(), "{label} {}: subpaths", a.name);
        assert_eq!(st[a.thread].color, pt[b.thread].color, "{label} {}: colour", a.name);
    }
    assert_eq!(st.len(), pt.len(), "{label}: threads");
}

#[test]
fn pdf_imports_like_the_svg_of_the_same_artwork() {
    let svg = import_svg(std::str::from_utf8(sample_bytes!("vector_logo.svg")).unwrap(), &AS_IS).unwrap();
    let kinds: Vec<String> = svg
        .0
        .iter()
        .map(|o| match &o.stitch {
            StitchKind::Run(r) => format!("run{}", r.repeats),
            StitchKind::Satin(s) => format!("satin{:.1}{}", s.width, if s.centre_line { "c" } else { "" }),
            other => other.name().to_string(),
        })
        .collect();
    assert_eq!(
        kinds,
        ["fill", "fill", "satin2.9", "satin2.5", "run1", "run3", "fill", "satin1.5c", "fill", "satin3.6"],
        "the sample exercises every classification"
    );
    let colors: Vec<String> = svg.1.iter().map(|t| t.color.to_hex()).collect();
    assert_eq!(colors[7], "#800080", "gradient average");
    let pdf = import_pdf(sample_bytes!("vector_logo.pdf"), &AS_IS).unwrap();
    assert_same(&svg, &pdf, 0.01, "plain PDF");
    // Illustrator-style file: points, compressed object and xref streams, Form XObject,
    // gradient as clip + sh, hidden layer, artboard clip.
    let ai = import_pdf(sample_bytes!("vector_logo.ai"), &AS_IS).unwrap();
    assert_same(&svg, &ai, 0.01, "AI");
    assert!(ai.0.iter().all(|o| !o.name.contains("clip")), "the artboard clip does not cut anything");

    // Same options behave the same: target width and centring.
    let opts = SvgImportOptions { target_width_mm: Some(50.0), center: true };
    let a = import_svg(std::str::from_utf8(sample_bytes!("vector_logo.svg")).unwrap(), &opts).unwrap();
    let b = import_pdf(sample_bytes!("vector_logo.ai"), &opts).unwrap();
    assert_same(&a, &b, 0.01, "scaled");
    let bb = bounds(&b.0);
    assert!(bb.center().x.abs() < 1.0 && bb.center().y.abs() < 1.0, "{bb:?}");
}

#[test]
fn postscript_illustrator_files_are_refused_with_a_hint() {
    match import_pdf(sample_bytes!("postscript.ai"), &AS_IS) {
        Err(Error::Unsupported(m)) => assert!(m.contains("PDF Compatible"), "{m}"),
        other => panic!("{other:?}"),
    }
    assert!(matches!(import_pdf(b"hello", &AS_IS), Err(Error::Parse(_))));
    assert!(import_pdf(b"", &AS_IS).is_err());
    let bad = SvgImportOptions { target_width_mm: Some(-1.0), center: true };
    assert!(matches!(import_pdf(sample_bytes!("vector_logo.pdf"), &bad), Err(Error::Invalid(_))));
}

// ----- generated PDFs -------------------------------------------------------------------------

fn stream(dict: &str, data: &[u8]) -> Vec<u8> {
    let mut v = format!("<< {dict} /Length {} >>\nstream\n", data.len()).into_bytes();
    v.extend_from_slice(data);
    v.extend_from_slice(b"\nendstream");
    v
}

fn flate(data: &[u8]) -> Vec<u8> {
    miniz_oxide::deflate::compress_to_vec_zlib(data, 6)
}

/// A PDF with objects 1..=n (object 1 = catalog) and a classic xref table.
fn build(objects: &[Vec<u8>]) -> Vec<u8> {
    let mut out = b"%PDF-1.4\n%\xe2\xe3\xcf\xd3\n".to_vec();
    let mut offsets = Vec::new();
    for (i, body) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n", i + 1).as_bytes());
        out.extend_from_slice(body);
        out.extend_from_slice(b"\nendobj\n");
    }
    let xref = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes());
    for o in offsets {
        out.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(
        format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objects.len() + 1)
            .as_bytes(),
    );
    out
}

/// One page of 100 × 100 pt with `content`, page dictionary extras and resources; more
/// objects start at number 5.
fn page(content: &str, page_extra: &str, resources: &str, more: &[Vec<u8>]) -> Vec<u8> {
    let mut objs = vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
        format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] {page_extra} /Resources << {resources} >> /Contents 4 0 R >>"
        )
        .into_bytes(),
        stream("", content.as_bytes()),
    ];
    objs.extend(more.iter().cloned());
    build(&objs)
}

const PT: f64 = 25.4 / 72.0;

fn colors(r: &(Vec<Object>, Vec<Thread>)) -> Vec<String> {
    r.0.iter().map(|o| r.1[o.thread].color.to_hex()).collect()
}

#[test]
fn colour_spaces() {
    let content = "\
        1 0 0 0 k 0 0 10 10 re f\n\
        0.5 g 20 0 10 10 re f\n\
        /Spot cs 1 scn 40 0 10 10 re f\n\
        /Idx cs 1 sc 60 0 10 10 re f\n\
        /L cs 100 0 0 sc 80 0 10 10 re f\n\
        /DN cs 1 0 scn 0 20 10 10 re f\n\
        /Spot cs 0.5 scn 20 20 10 10 re f\n\
        /NoInk cs 1 scn 40 20 10 10 re f\n\
        /GS0 gs 1 0 0 rg 60 20 10 10 re f\n";
    let resources = "/ColorSpace << \
        /Spot [/Separation /PANTONE#20Red /DeviceCMYK << /FunctionType 2 /Domain [0 1] /C0 [0 0 0 0] /C1 [0 1 1 0] /N 1 >>] \
        /Idx [/Indexed /DeviceRGB 1 <00000000ff00>] \
        /L [/Lab << /WhitePoint [0.9505 1 1.089] >>] \
        /DN [/DeviceN [/A /B] /DeviceRGB 5 0 R] \
        /NoInk [/Separation /None /DeviceGray << /FunctionType 2 /Domain [0 1] /C0 [1] /C1 [0] /N 1 >>] >> \
        /ExtGState << /GS0 << /ca 0 >> >>";
    let calc =
        stream("/FunctionType 4 /Domain [0 1 0 1] /Range [0 1 0 1 0 1]", b"{ exch pop 0 exch 1 exch sub 0 }");
    let r = import_pdf(&page(content, "", resources, &[calc]), &AS_IS).unwrap();
    assert_eq!(
        colors(&r),
        ["#00ffff", "#808080", "#ff0000", "#00ff00", "#ffffff", "#00ff00", "#ff8080"],
        "CMYK, gray, spot, indexed, Lab, DeviceN (calculator), half tint; /None and zero opacity paint nothing"
    );
    // Rectangles in mm, top-left origin.
    let b = path(&r.0[0]).bounds();
    assert!((b.min.x).abs() < 1e-9 && (b.max.x - 10.0 * PT).abs() < 1e-9);
    assert!((b.min.y - 90.0 * PT).abs() < 1e-9 && (b.max.y - 100.0 * PT).abs() < 1e-9, "{b:?}");
}

#[test]
fn transforms_forms_rotation_and_curves() {
    // Nested cm inside q, a form inside a form with matrices, v / y curves, closing ops.
    let content = "q 2 0 0 2 0 0 cm q 1 0 0 1 5 5 cm 0 0 10 10 re f Q Q\n\
                   q 1 0 0 1 50 50 cm /F1 Do Q\n\
                   0 0 1 RG 3 w 10 80 m 20 90 30 80 v 40 70 50 80 y S\n\
                   1 0 0 rg 0 0 0 RG 1 w 70 70 m 90 70 l 90 90 l b*\n";
    let f2 = stream("/Type /XObject /Subtype /Form /BBox [0 0 10 10]", b"0 1 0 rg 0 0 10 10 re f");
    let f1 = stream(
        "/Type /XObject /Subtype /Form /BBox [-100 -100 100 100] /Matrix [1 0 0 1 10 0] /Resources << /XObject << /F2 6 0 R >> >>",
        b"q 0.5 0 0 0.5 0 0 cm /F2 Do Q",
    );
    let r = import_pdf(&page(content, "", "/XObject << /F1 5 0 R >>", &[f1, f2]), &AS_IS).unwrap();
    let kinds: Vec<&str> = r.0.iter().map(|o| o.stitch.name()).collect();
    assert_eq!(
        kinds,
        ["fill", "fill", "satin", "satin", "run"],
        "the small triangle is narrow enough for satin"
    );
    let b = path(&r.0[0]).bounds(); // (5..15) × 2 = 10..30 pt
    assert!((b.min.x - 10.0 * PT).abs() < 1e-9 && (b.max.x - 30.0 * PT).abs() < 1e-9, "{b:?}");
    let b = path(&r.0[1]).bounds(); // 50 + 10 + (0..5) pt
    assert!((b.min.x - 60.0 * PT).abs() < 1e-9 && (b.max.x - 65.0 * PT).abs() < 1e-9, "{b:?}");
    assert!((b.max.y - 50.0 * PT).abs() < 1e-9, "Y flipped: {b:?}");
    match &r.0[2].stitch {
        StitchKind::Satin(s) => assert!((s.width - 3.0 * PT).abs() < 0.051, "{}", s.width),
        other => panic!("{other:?}"),
    }
    assert!(path(&r.0[2]).subpaths[0].nodes.iter().any(|n| n.h_out.is_some()), "curves kept");
    assert!(path(&r.0[3]).is_closed() && path(&r.0[4]).is_closed(), "b* closes the path");

    // /Rotate 90: the shape at the bottom-left of the page moves to the top-left.
    let r = import_pdf(&page("0 0 10 10 re f", "/Rotate 90", "", &[]), &AS_IS).unwrap();
    let b = path(&r.0[0]).bounds();
    assert!((b.min.x).abs() < 1e-9 && (b.min.y).abs() < 1e-9 && (b.max.x - 10.0 * PT).abs() < 1e-9, "{b:?}");
    let r =
        import_pdf(&page("0 90 10 10 re f", "/Rotate 90 /CropBox [0 0 100 100]", "", &[]), &AS_IS).unwrap();
    let b = path(&r.0[0]).bounds();
    assert!((b.max.x - 100.0 * PT).abs() < 1e-9, "{b:?}");
}

#[test]
fn hairlines_text_clips_and_hidden_content() {
    // Zero-width strokes are runs; text is skipped; a clip that cuts a shape is noted.
    let content = "0 w 10 10 m 90 10 l S\n\
                   BT /F1 12 Tf 10 50 Td (Hello) Tj ET\n\
                   q 0 0 50 50 re W n 0 0 1 rg 40 40 30 30 re f 5 5 10 10 re f Q\n\
                   /OC /oc1 BDC 1 0 0 rg 0 60 10 10 re f EMC\n";
    let objs = vec![
        b"<< /Type /Catalog /Pages 2 0 R /OCProperties << /OCGs [5 0 R] /D << /OFF [5 0 R] >> >> >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] /Resources << /Properties << /oc1 5 0 R >> >> /Contents 4 0 R >>"
            .to_vec(),
        stream("", content.as_bytes()),
        b"<< /Type /OCG /Name (Off) >>".to_vec(),
    ];
    let r = import_pdf(&build(&objs), &AS_IS).unwrap();
    let names: Vec<&str> = r.0.iter().map(|o| o.name.as_str()).collect();
    assert_eq!(names, ["Run 1", "Fill 2 (clip ignored)", "Fill 3"]);

    // Only text: a helpful error.
    match import_pdf(&page("BT /F1 12 Tf (Hi) Tj ET", "", "", &[]), &AS_IS) {
        Err(Error::Invalid(m)) => assert!(m.contains("outlines"), "{m}"),
        other => panic!("{other:?}"),
    }
    assert!(matches!(import_pdf(&page("", "", "", &[]), &AS_IS), Err(Error::Invalid(_))));
}

#[test]
fn damaged_and_updated_files() {
    let good = page("0 0 1 rg 0 0 10 10 re f", "", "", &[]);
    assert_eq!(import_pdf(&good, &AS_IS).unwrap().0.len(), 1);
    let text = String::from_utf8_lossy(&good).to_string();
    let xref_at = text.find("xref\n").unwrap();

    // Wrong xref offsets: recovered by scanning.
    let mut broken = good.clone();
    for b in broken[xref_at..].iter_mut() {
        if *b == b'1' {
            *b = b'2';
        }
    }
    assert_eq!(import_pdf(&broken, &AS_IS).unwrap().0.len(), 1, "bad offsets");
    // No xref and no trailer at all.
    assert_eq!(import_pdf(&good[..xref_at], &AS_IS).unwrap().0.len(), 1, "no xref");
    // Junk before the header.
    let mut junk = b"garbage before the header\n".to_vec();
    junk.extend_from_slice(&good);
    assert_eq!(import_pdf(&junk, &AS_IS).unwrap().0.len(), 1, "junk prefix");

    // Incremental update: a new content stream replaces object 4.
    let mut updated = good.clone();
    let prev = xref_at;
    let new_obj_at = updated.len();
    updated.extend_from_slice(b"4 0 obj\n");
    updated.extend_from_slice(&stream("", b"1 0 0 rg 0 0 10 10 re f 20 20 10 10 re f"));
    updated.extend_from_slice(b"\nendobj\n");
    let xref2 = updated.len();
    updated.extend_from_slice(
        format!(
            "xref\n4 1\n{new_obj_at:010} 00000 n \ntrailer\n<< /Size 5 /Root 1 0 R /Prev {prev} >>\nstartxref\n{xref2}\n%%EOF\n"
        )
        .as_bytes(),
    );
    let r = import_pdf(&updated, &AS_IS).unwrap();
    assert_eq!(r.0.len(), 2, "the updated content is used");

    assert_eq!(r.1[0].color.to_hex(), "#ff0000");

    // Encrypted files are refused.
    let enc = text.replace("/Root 1 0 R", "/Root 1 0 R /Encrypt << /Filter /Standard >>");
    match import_pdf(enc.as_bytes(), &AS_IS) {
        Err(Error::Unsupported(m)) => assert!(m.contains("encrypted"), "{m}"),
        other => panic!("{other:?}"),
    }

    // Content split over several streams with different filters.
    let objs = vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] /Contents [4 0 R 5 0 R] >>".to_vec(),
        stream("/Filter /FlateDecode", &flate(b"0 1 0 rg 0 0 10 10 re f")),
        stream("/Filter [/ASCIIHexDecode]", b"302030207267203230203230203520352072652066>"),
    ];
    let r = import_pdf(&build(&objs), &AS_IS).unwrap();
    assert_eq!(colors(&r), ["#00ff00", "#00ff00"], "the graphics state carries over between content streams");
}

#[test]
fn hostile_files_fail_safely() {
    let deep_q = "q ".repeat(100_000);
    let deep_array = "[".repeat(100_000);
    let cases: Vec<Vec<u8>> = vec![
        // A form that draws itself.
        page(
            "/F Do",
            "",
            "/XObject << /F 5 0 R >>",
            &[stream(
                "/Type /XObject /Subtype /Form /BBox [0 0 10 10] /Resources << /XObject << /F 5 0 R >> >>",
                b"0 0 5 5 re f /F Do",
            )],
        ),
        page(&deep_q, "", "", &[]),
        page(&deep_array, "", "", &[]),
        // Page tree cycle.
        build(&[
            b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
            b"<< /Type /Pages /Kids [2 0 R 3 0 R] /Count 1 >>".to_vec(),
            b"<< /Type /Pages /Kids [2 0 R 3 0 R] >>".to_vec(),
        ]),
        // Absurd lengths, sizes and numbers.
        page("1e999 0 m 9999999999999999999999 0 l S 0 0 1 1 re f", "/Rotate -270 /UserUnit 1e300", "", &[]),
        build(&[
            b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
            b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
            b"<< /Type /Page /Contents 4 0 R >>".to_vec(),
            b"<< /Length 99999999999 /Filter /FlateDecode >>\nstream\nxx\nendstream".to_vec(),
        ]),
    ];
    for (i, c) in cases.iter().enumerate() {
        let t = std::time::Instant::now();
        let _ = import_pdf(c, &AS_IS);
        assert!(t.elapsed().as_secs() < 20, "case {i} took {:?}", t.elapsed());
    }
    // The self-drawing form is drawn only once (it is not entered again while active).
    let r = import_pdf(&cases[0], &AS_IS).unwrap();
    assert_eq!(r.0.len(), 1);
    assert!(import_pdf(&cases[1], &AS_IS).is_err(), "q nesting");

    // Exponential fan-out through forms (10^11 rectangles): stopped by the budgets.
    let mut objs = vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] /Resources << /XObject << /X 5 0 R >> >> /Contents 4 0 R >>"
            .to_vec(),
        stream("", b"/X Do"),
    ];
    for level in 0..12 {
        let next = 6 + level;
        let body = if level == 11 { "0 0 1 1 re f".to_string() } else { "/X Do ".repeat(10) };
        let res = if level == 11 {
            String::new()
        } else {
            format!("/Resources << /XObject << /X {next} 0 R >> >>")
        };
        objs.push(stream(
            &format!("/Type /XObject /Subtype /Form /BBox [0 0 100 100] {res}"),
            body.as_bytes(),
        ));
    }
    let t = std::time::Instant::now();
    assert!(import_pdf(&build(&objs), &AS_IS).is_err());
    assert!(t.elapsed().as_secs() < 30, "{:?}", t.elapsed());
}

/// Deterministic mutation fuzzing: random byte edits of valid files must never panic.
#[test]
fn fuzz_mutations_never_panic() {
    let seeds: Vec<Vec<u8>> = vec![
        sample_bytes!("vector_logo.pdf").to_vec(),
        sample_bytes!("vector_logo.ai").to_vec(),
        page(
            "0 0 1 rg 0 0 10 10 re f /F Do",
            "",
            "/XObject << /F 5 0 R >>",
            &[stream(
                "/Type /XObject /Subtype /Form /BBox [0 0 10 10] /Filter /FlateDecode",
                &flate(b"q 1 0 0 1 5 5 cm 0 0 5 5 re f* Q"),
            )],
        ),
    ];
    let mut state: u64 = 0x9e37_79b9_7f4a_7c15;
    let mut rnd = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    let iterations = if cfg!(debug_assertions) { 1500 } else { 20_000 };
    let tokens: [&[u8]; 12] = [
        b" R ",
        b"<<",
        b">>",
        b"[",
        b"]",
        b" obj ",
        b"stream\n",
        b"endstream",
        b" 0 0 ",
        b"/Filter /FlateDecode",
        b" -1 ",
        b"q",
    ];
    for _ in 0..iterations {
        let seed = &seeds[(rnd() % seeds.len() as u64) as usize];
        let mut data = seed.clone();
        for _ in 0..1 + rnd() % 8 {
            if data.is_empty() {
                break;
            }
            let at = (rnd() % data.len() as u64) as usize;
            match rnd() % 5 {
                0 => data[at] = rnd() as u8,
                1 => data[at] ^= 1 << (rnd() % 8),
                2 => data.truncate(at.max(16)),
                3 => {
                    let t = tokens[(rnd() % tokens.len() as u64) as usize];
                    data.splice(at..at, t.iter().copied());
                }
                _ => {
                    let len = (rnd() % 64) as usize;
                    let end = (at + len).min(data.len());
                    let chunk = data[at..end].to_vec();
                    data.splice(at..at, chunk);
                }
            }
        }
        let _ = import_pdf(&data, &AS_IS);
    }
}

// ----- a typical logo: faithfulness at scale and timing ---------------------------------------

/// The same generated artwork as SVG and as a Flate-compressed PDF (points, Y up): 120 filled
/// blobs (24 curves, half with a hole), 60 polygon "letters", 60 strokes of run / bean /
/// satin widths and 6 gradient fills — about 4 000 path segments.
fn typical_logo() -> (String, Vec<u8>) {
    let mut state: u64 = 0x2545_f491_4f6c_dd1d;
    let mut rnd = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state >> 11) as f64 / (1u64 << 53) as f64
    };
    let (w, h) = (200.0, 150.0);
    let pt = 72.0 / 25.4;
    let mut svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}mm\" height=\"{h}mm\" viewBox=\"0 0 {w} {h}\">\n\
         <defs><linearGradient id=\"g\"><stop offset=\"0\" stop-color=\"#ff0000\"/><stop offset=\"1\" stop-color=\"#0000ff\"/></linearGradient></defs>\n"
    );
    let mut pdf = String::new();
    let fx = |x: f64| x * pt;
    let fy = |y: f64| (h - y) * pt;
    let colors = ["#c8102e", "#1d4ed8", "#059669", "#facc15", "#7c3aed", "#111111", "#f97316", "#0ea5e9"];
    let rgb = |hex: &str| {
        let v = u32::from_str_radix(&hex[1..], 16).unwrap();
        format!(
            "{:.4} {:.4} {:.4}",
            f64::from(v >> 16) / 255.0,
            f64::from((v >> 8) & 255) / 255.0,
            f64::from(v & 255) / 255.0
        )
    };
    // Blob: closed curve of 24 cubic pieces around (cx, cy).
    let blob = |cx: f64, cy: f64, r: f64, wobble: &[f64], reverse: bool| -> Vec<[f64; 2]> {
        let n = 24;
        let mut pts = Vec::new();
        for i in 0..n {
            let k = if reverse { n - i } else { i };
            let a = std::f64::consts::TAU * k as f64 / n as f64;
            let rr = r * (1.0 + 0.15 * wobble[k % wobble.len()]);
            pts.push([cx + rr * a.cos(), cy + rr * a.sin()]);
        }
        pts
    };
    // Smooth closed path through points (Catmull-Rom to Bézier).
    let smooth = |pts: &[[f64; 2]], svg_d: &mut String, pdf_c: &mut String| {
        let n = pts.len();
        svg_d.push_str(&format!("M{:.4} {:.4}", pts[0][0], pts[0][1]));
        pdf_c.push_str(&format!("{:.4} {:.4} m\n", fx(pts[0][0]), fy(pts[0][1])));
        for i in 0..n {
            let (p0, p1, p2, p3) = (pts[(i + n - 1) % n], pts[i], pts[(i + 1) % n], pts[(i + 2) % n]);
            let c1 = [p1[0] + (p2[0] - p0[0]) / 6.0, p1[1] + (p2[1] - p0[1]) / 6.0];
            let c2 = [p2[0] - (p3[0] - p1[0]) / 6.0, p2[1] - (p3[1] - p1[1]) / 6.0];
            svg_d.push_str(&format!(
                " C{:.4} {:.4} {:.4} {:.4} {:.4} {:.4}",
                c1[0], c1[1], c2[0], c2[1], p2[0], p2[1]
            ));
            pdf_c.push_str(&format!(
                "{:.4} {:.4} {:.4} {:.4} {:.4} {:.4} c\n",
                fx(c1[0]),
                fy(c1[1]),
                fx(c2[0]),
                fy(c2[1]),
                fx(p2[0]),
                fy(p2[1])
            ));
        }
        svg_d.push_str(" Z");
        pdf_c.push_str("h\n");
    };
    for i in 0..120 {
        let (cx, cy, r) = (15.0 + rnd() * 170.0, 15.0 + rnd() * 120.0, 4.0 + rnd() * 8.0);
        let wob: Vec<f64> = (0..7).map(|_| rnd() * 2.0 - 1.0).collect();
        let c = colors[i % colors.len()];
        let (mut d, mut p) = (String::new(), String::new());
        smooth(&blob(cx, cy, r, &wob, false), &mut d, &mut p);
        if i % 2 == 0 {
            d.push(' ');
            smooth(&blob(cx, cy, r * 0.4, &wob, true), &mut d, &mut p);
        }
        svg.push_str(&format!("<path fill=\"{c}\" d=\"{d}\"/>\n"));
        pdf.push_str(&format!("{} rg\n{p}f\n", rgb(c)));
    }
    for i in 0..60 {
        let (cx, cy, r) = (10.0 + rnd() * 180.0, 10.0 + rnd() * 130.0, 3.0 + rnd() * 5.0);
        let c = colors[(i + 3) % colors.len()];
        let mut d = String::new();
        let mut p = String::new();
        for k in 0..40 {
            let a = std::f64::consts::TAU * k as f64 / 40.0;
            let rr = if k % 2 == 0 { r } else { r * 0.6 };
            let (x, y) = (cx + rr * a.cos(), cy + rr * a.sin());
            d.push_str(&format!("{}{x:.4} {y:.4}", if k == 0 { "M" } else { " L" }));
            p.push_str(&format!("{:.4} {:.4} {}\n", fx(x), fy(y), if k == 0 { "m" } else { "l" }));
        }
        svg.push_str(&format!("<path fill=\"{c}\" d=\"{d} Z\"/>\n"));
        pdf.push_str(&format!("{} rg\n{p}h f\n", rgb(c)));
    }
    let widths = [0.3, 0.8, 1.5, 2.5, 4.0];
    for i in 0..60 {
        let c = colors[(i + 5) % colors.len()];
        let wd = widths[i % widths.len()];
        let (x0, y0) = (10.0 + rnd() * 150.0, 10.0 + rnd() * 120.0);
        let mut d = format!("M{x0:.4} {y0:.4}");
        let mut p = format!("{:.4} {:.4} m\n", fx(x0), fy(y0));
        let (mut x, mut y) = (x0, y0);
        for _ in 0..10 {
            let (c1x, c1y, c2x, c2y) =
                (x + rnd() * 6.0, y + rnd() * 6.0 - 3.0, x + rnd() * 6.0, y + rnd() * 6.0 - 3.0);
            let (nx, ny) = (x + 3.0 + rnd() * 3.0, y + rnd() * 4.0 - 2.0);
            d.push_str(&format!(" C{c1x:.4} {c1y:.4} {c2x:.4} {c2y:.4} {nx:.4} {ny:.4}"));
            p.push_str(&format!(
                "{:.4} {:.4} {:.4} {:.4} {:.4} {:.4} c\n",
                fx(c1x),
                fy(c1y),
                fx(c2x),
                fy(c2y),
                fx(nx),
                fy(ny)
            ));
            (x, y) = (nx, ny);
        }
        svg.push_str(&format!("<path fill=\"none\" stroke=\"{c}\" stroke-width=\"{wd}\" d=\"{d}\"/>\n"));
        pdf.push_str(&format!("{} RG {:.6} w\n{p}S\n", rgb(c), wd * pt));
    }
    for _ in 0..6 {
        let (x, y) = (10.0 + rnd() * 170.0, 10.0 + rnd() * 120.0);
        svg.push_str(&format!(
            "<rect x=\"{x:.4}\" y=\"{y:.4}\" width=\"12\" height=\"8\" fill=\"url(#g)\"/>\n"
        ));
        pdf.push_str(&format!(
            "q {:.4} {:.4} {:.4} {:.4} re W n /Sh0 sh Q\n",
            fx(x),
            fy(y + 8.0),
            12.0 * pt,
            8.0 * pt
        ));
    }
    svg.push_str("</svg>\n");
    let objs = vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
        format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {:.4} {:.4}] /Resources << /Shading << /Sh0 << /ShadingType 2 /ColorSpace /DeviceRGB /Coords [0 0 1 0] /Function << /FunctionType 2 /Domain [0 1] /C0 [1 0 0] /C1 [0 0 1] /N 1 >> >> >> >> /Contents 4 0 R >>",
            w * pt,
            h * pt
        )
        .into_bytes(),
        stream("/Filter /FlateDecode", &flate(pdf.as_bytes())),
    ];
    (svg, build(&objs))
}

#[test]
fn typical_logo_imports_like_its_svg() {
    let (svg, pdf) = typical_logo();
    let a = import_svg(&svg, &AS_IS).unwrap();
    let b = import_pdf(&pdf, &AS_IS).unwrap();
    assert_eq!(a.0.len(), 246);
    // Coordinates are written with 4 decimals in points: within 0.001 mm.
    assert_same(&a, &b, 0.001, "typical logo");
}

/// `cargo test -p kasnak-svg --release --test pdf_import -- --ignored --nocapture timing`
#[test]
#[ignore]
fn timing_typical_logo() {
    let (svg, pdf) = typical_logo();
    let runs = 10;
    let time = |f: &dyn Fn()| {
        f();
        let t = std::time::Instant::now();
        for _ in 0..runs {
            f();
        }
        t.elapsed().as_secs_f64() * 1000.0 / runs as f64
    };
    let t_svg = time(&|| {
        import_svg(&svg, &AS_IS).unwrap();
    });
    let t_pdf = time(&|| {
        import_pdf(&pdf, &AS_IS).unwrap();
    });
    let ai = sample_bytes!("vector_logo.ai");
    let t_ai = time(&|| {
        import_pdf(ai, &AS_IS).unwrap();
    });
    println!(
        "typical logo ({} KB PDF, {} KB SVG): PDF {t_pdf:.1} ms, SVG {t_svg:.1} ms; vector_logo.ai {t_ai:.2} ms",
        pdf.len() / 1024,
        svg.len() / 1024
    );
    assert!(t_pdf < 300.0, "{t_pdf} ms");
}
