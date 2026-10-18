//! Integration tests for vector export (OU-11, AP-05): true size, round trips through our own
//! importers, colorways, stitch lines, appliqué pieces, mirror and DXF structure.

use kasnak_core::{
    Affine, AppliqueParams, CmdKind, Colorway, Design, Error, FillParams, Object, ObjectId, Path, Point,
    Polyline, Rect, Rgb, RunParams, SatinParams, Shape, StitchCmd, StitchKind, StitchPattern, TextSpec,
    Thread,
};
use kasnak_svg::{
    SvgImportOptions, VectorContent, VectorExportOptions, VectorFormat, export_vector, import_dxf, import_svg,
};

const AS_IS: SvgImportOptions = SvgImportOptions { target_width_mm: None, center: false };

fn p(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

fn thread(hex: &str, name: &str) -> Thread {
    Thread::new(Rgb::from_hex(hex).unwrap(), name)
}

fn design() -> Design {
    let mut d = Design::new();
    d.meta.name = "Test & <design>".into();
    d.palette = vec![thread("#c8102e", "Red"), thread("#1d4ed8", "Blue"), thread("#111111", "Black")];
    let mut ring = Path::ellipse(50.0, 40.0, 30.0, 30.0);
    let mut hole = Path::ellipse(50.0, 40.0, 22.0, 22.0);
    hole.subpaths[0].nodes.reverse();
    ring.subpaths.push(hole.subpaths.remove(0));
    d.objects = vec![
        Object::new(Shape::Path { path: ring }, StitchKind::Fill(FillParams::default()), 0).with_name("Ring"),
        Object::new(
            Shape::Path { path: Path::polyline(&[p(10.0, 10.0), p(10.0, 70.0)], false) },
            StitchKind::Satin(SatinParams { width: 2.5, ..Default::default() }),
            2,
        )
        .with_name("Satin line"),
        Object::new(
            Shape::Path { path: Path::polyline(&[p(90.0, 10.0), p(90.0, 70.0)], false) },
            StitchKind::Run(RunParams::default()),
            2,
        )
        .with_name("Run"),
        Object::new(
            Shape::Column {
                rail_a: Path::polyline(&[p(20.0, 75.0), p(80.0, 75.0)], false),
                rail_b: Path::polyline(&[p(20.0, 78.0), p(80.0, 78.0)], false),
                rungs: vec![],
            },
            StitchKind::Satin(SatinParams::default()),
            1,
        )
        .with_name("Column"),
        {
            let mut o = Object::new(
                Shape::Path { path: Path::rect(0.0, 0.0, 10.0, 10.0) },
                StitchKind::Applique(AppliqueParams::default()),
                1,
            )
            .with_name("Patch");
            o.transform = Affine::translate(40.0, 30.0);
            o
        },
        {
            let mut o = Object::new(
                Shape::Path { path: Path::rect(0.0, 0.0, 5.0, 5.0) },
                StitchKind::Fill(FillParams::default()),
                0,
            )
            .with_name("Hidden");
            o.visible = false;
            o
        },
    ];
    d
}

fn opts(format: VectorFormat, content: VectorContent) -> VectorExportOptions {
    VectorExportOptions { format, content, mirror: false, colorway: None }
}

fn svg_text(
    d: &Design,
    pattern: Option<&StitchPattern>,
    prepared: &[(ObjectId, Vec<Polyline>)],
    o: &VectorExportOptions,
) -> String {
    String::from_utf8(export_vector(d, pattern, prepared, o).unwrap()).unwrap()
}

fn attr<'a>(svg: &'a str, name: &str) -> &'a str {
    let key = format!(" {name}=\"");
    let start = svg.find(&key).unwrap_or_else(|| panic!("no {name}")) + key.len();
    &svg[start..start + svg[start..].find('"').unwrap()]
}

fn path_of(o: &Object) -> &Path {
    match &o.shape {
        Shape::Path { path } => path,
        other => panic!("{other:?}"),
    }
}

fn close(a: f64, b: f64, tol: f64) -> bool {
    (a - b).abs() <= tol
}

#[test]
fn outlines_svg_is_true_size_and_round_trips() {
    let d = design();
    let svg = svg_text(&d, None, &[], &opts(VectorFormat::Svg, VectorContent::Outlines));
    // Bounds: ring 20..80 × 10..70, satin line ± 1.25 (round caps), run ± 0.175, column to 78.
    assert_eq!(attr(&svg, "width"), "81.425mm");
    assert_eq!(attr(&svg, "height"), "69.25mm");
    assert_eq!(attr(&svg, "viewBox"), "8.75 8.75 81.425 69.25");
    assert!(svg.contains("<title>Test &amp; &lt;design&gt; – outlines</title>"));
    assert!(svg.contains("id=\"o1-ring\"") && svg.contains("inkscape:label=\"Ring\""));
    assert!(!svg.contains("Hidden"), "hidden objects are not exported");
    assert!(svg.contains("<desc>Thread: Red</desc>"));

    // Our own SVG import reads it back as the same kinds of objects at the same place.
    let (objects, threads) = import_svg(&svg, &AS_IS).unwrap();
    let summary: Vec<(String, &str)> = objects.iter().map(|o| (o.name.clone(), o.stitch.name())).collect();
    assert_eq!(
        summary,
        [
            ("Ring".to_string(), "fill"),
            ("Satin line".to_string(), "satin"),
            ("Run".to_string(), "run"),
            ("Column".to_string(), "satin"),
            ("Patch".to_string(), "fill"),
        ]
    );
    let ring = path_of(&objects[0]);
    assert_eq!(ring.subpaths.len(), 2, "hole kept");
    let b = ring.bounds();
    // SVG readers put the viewBox corner (8.75, 8.75) at the page origin.
    assert!(
        close(b.min.x, 20.0 - 8.75, 1e-4)
            && close(b.max.x, 80.0 - 8.75, 1e-4)
            && close(b.min.y, 10.0 - 8.75, 1e-4),
        "{b:?}"
    );
    match &objects[1].stitch {
        StitchKind::Satin(s) => assert!(close(s.width, 2.5, 1e-9)),
        other => panic!("{other:?}"),
    }
    match &objects[3].stitch {
        StitchKind::Satin(s) => assert!(close(s.width, 3.0, 0.15), "column width {}", s.width),
        other => panic!("{other:?}"),
    }
    let patch = path_of(&objects[4]).bounds();
    assert!(
        close(patch.min.x, 40.0 - 8.75, 1e-4) && close(patch.max.y, 40.0 - 8.75, 1e-4),
        "transform applied: {patch:?}"
    );
    let hexes: Vec<String> = threads.iter().map(|t| t.color.to_hex()).collect();
    assert_eq!(hexes, ["#c8102e", "#111111", "#1d4ed8"]);
}

#[test]
fn colorways_prepared_text_and_errors() {
    let mut d = design();
    d.colorways = vec![Colorway {
        name: "Navy".into(),
        threads: vec![Some(thread("#000080", "Navy"))],
        fabric_color: None,
    }];
    let mut o = opts(VectorFormat::Svg, VectorContent::Outlines);
    o.colorway = Some(0);
    let svg = svg_text(&d, None, &[], &o);
    assert!(svg.contains("fill=\"#000080\"") && !svg.contains("#c8102e"), "colorway colours");
    o.colorway = Some(3);
    assert!(matches!(export_vector(&d, None, &[], &o), Err(Error::Invalid(_))));

    // Text objects use the prepared glyph outlines.
    let text = Object::new(
        Shape::Text(TextSpec { text: "A".into(), ..Default::default() }),
        StitchKind::Fill(FillParams::default()),
        1,
    )
    .with_name("Label");
    let id = text.id;
    d.objects.push(text);
    let glyph = vec![
        Polyline { points: vec![p(100.0, 0.0), p(110.0, 0.0), p(105.0, 8.0)], closed: true },
        Polyline { points: vec![p(100.0, 10.0), p(110.0, 10.0)], closed: false },
    ];
    let svg = svg_text(&d, None, &[(id, glyph)], &opts(VectorFormat::Svg, VectorContent::Outlines));
    assert!(svg.contains("inkscape:label=\"Label\""));
    assert!(svg.contains("M100 0 L110 0 105 8 Z"), "{svg}");
    assert!(svg.contains("M100 10 L110 10\""));
    // Without prepared outlines the text is left out (only its empty group would remain).
    let svg = svg_text(&d, None, &[], &opts(VectorFormat::Svg, VectorContent::Outlines));
    assert!(!svg.contains("Label"));

    assert!(matches!(
        export_vector(&d, None, &[], &opts(VectorFormat::Svg, VectorContent::Stitches)),
        Err(Error::Invalid(_))
    ));
    let mut empty = Design::new();
    assert!(matches!(
        export_vector(&empty, None, &[], &opts(VectorFormat::Svg, VectorContent::Outlines)),
        Err(Error::Invalid(_))
    ));
    empty.palette.push(thread("#000000", "Black"));
    empty.objects.push(Object::new(
        Shape::Path { path: Path::rect(0.0, 0.0, 5.0, 5.0) },
        StitchKind::Fill(FillParams::default()),
        0,
    ));
    assert!(matches!(
        export_vector(&empty, None, &[], &opts(VectorFormat::Dxf, VectorContent::AppliquePieces)),
        Err(Error::Invalid(_))
    ));
}

fn pattern() -> StitchPattern {
    let c = |x: f64, y: f64, k: CmdKind| StitchCmd::new(x, y, k);
    StitchPattern {
        commands: vec![
            c(0.0, 0.0, CmdKind::Jump),
            c(5.0, 0.0, CmdKind::Stitch),
            c(10.0, 0.0, CmdKind::Stitch),
            c(10.0, 0.0, CmdKind::Trim),
            c(20.0, 0.0, CmdKind::Jump),
            c(20.0, 5.0, CmdKind::Stitch),
            c(20.0, 5.0, CmdKind::ColorChange),
            c(30.0, 5.0, CmdKind::Stitch),
            c(30.0, 10.0, CmdKind::Stitch),
            c(30.0, 10.0, CmdKind::End),
        ],
        threads: vec![thread("#ff0000", "Red"), thread("#0000ff", "Blue")],
        name: "x".into(),
    }
}

#[test]
fn stitch_lines_per_colour_block() {
    let d = design();
    let pat = pattern();
    let svg = svg_text(&d, Some(&pat), &[], &opts(VectorFormat::Svg, VectorContent::Stitches));
    assert_eq!(svg.matches("<g ").count(), 2, "one group per colour block");
    assert!(svg.contains("id=\"c1-1-red\"") && svg.contains("id=\"c2-2-blue\""));
    assert!(svg.contains("d=\"M0 0 L5 0 10 0 M20 0 L20 5\""), "jumps and trims break lines: {svg}");
    assert!(svg.contains("d=\"M20 5 L30 5 30 10\""), "a new colour starts at the needle position");
    let (objects, threads) = import_svg(&svg, &AS_IS).unwrap();
    assert_eq!(objects.len(), 2);
    assert!(objects.iter().all(|o| o.stitch.name() == "run"));
    assert_eq!(threads[1].color.to_hex(), "#0000ff");
}

#[test]
fn applique_pieces_and_mirror() {
    let d = design();
    let mut o = opts(VectorFormat::Svg, VectorContent::AppliquePieces);
    let svg = svg_text(&d, None, &[], &o);
    assert_eq!(svg.matches("<g ").count(), 1);
    assert!(
        svg.contains("id=\"p1-patch\"")
            && svg.contains("stroke-width=\"0.1\"")
            && svg.contains("fill=\"none\"")
    );
    assert!(svg.contains("d=\"M40 30 L50 30 50 40 40 40 Z\""), "{svg}");
    o.mirror = true;
    let svg = svg_text(&d, None, &[], &o);
    assert!(svg.contains("d=\"M50 30 L40 30 40 40 50 40 Z\""), "mirrored in place: {svg}");

    // Mirrored outlines keep the drawing's bounds.
    let mut o = opts(VectorFormat::Svg, VectorContent::Outlines);
    let plain = svg_text(&d, None, &[], &o);
    o.mirror = true;
    let mirrored = svg_text(&d, None, &[], &o);
    assert_eq!(attr(&plain, "viewBox"), attr(&mirrored, "viewBox"));
    let (objs, _) = import_svg(&mirrored, &AS_IS).unwrap();
    let satin = path_of(&objs[1]).bounds();
    assert!(close(satin.min.x, 90.175 - 10.0, 1e-4), "x mirrored inside the same bounds: {satin:?}");
}

/// Group code / value pairs of a DXF file.
fn dxf_pairs(text: &str) -> Vec<(i32, String)> {
    let lines: Vec<&str> = text.lines().collect();
    lines.chunks(2).map(|c| (c[0].trim().parse().unwrap(), c[1].trim().to_string())).collect()
}

#[test]
fn dxf_is_r12_in_mm_and_round_trips() {
    let d = design();
    let dxf = String::from_utf8(
        export_vector(&d, None, &[], &opts(VectorFormat::Dxf, VectorContent::Outlines)).unwrap(),
    )
    .unwrap();
    let pairs = dxf_pairs(&dxf);
    let after = |var: &str| pairs.iter().position(|(_, v)| v == var).map(|i| pairs[i + 1].clone()).unwrap();
    assert_eq!(after("$ACADVER"), (1, "AC1009".to_string()));
    assert_eq!(after("$INSUNITS"), (70, "4".to_string()));
    assert_eq!(pairs.last().unwrap(), &(0, "EOF".to_string()));
    assert!(!dxf.contains("LWPOLYLINE"), "R12 has no LWPOLYLINE");
    let polylines = pairs.iter().filter(|(c, v)| *c == 0 && v == "POLYLINE").count();
    assert_eq!(polylines, 2 + 1 + 1 + 1 + 1, "ring (2) + satin line + run + column + patch");
    assert_eq!(pairs.iter().filter(|(c, v)| *c == 0 && v == "SEQEND").count(), polylines);
    let layers: Vec<&str> =
        pairs.windows(2).filter(|w| w[0] == (0, "LAYER".into())).map(|w| w[1].1.as_str()).collect();
    assert_eq!(layers, ["0", "O1_RING", "O2_SATIN_LINE", "O3_RUN", "O4_COLUMN", "O5_PATCH"]);
    // Every coordinate is ≥ 0 (origin at the bottom-left of the drawing).
    for (c, v) in &pairs {
        if *c == 10 || *c == 20 {
            assert!(v.parse::<f64>().unwrap() >= 0.0, "{c} {v}");
        }
    }

    // Our own DXF import reads it back in the same place (Y flipped back, mm).
    let (objects, threads) = import_dxf(dxf.as_bytes(), &AS_IS).unwrap();
    let all = objects.iter().fold(Rect::EMPTY, |r, o| r.union(&path_of(o).bounds()));
    // DXF has no stroke widths: the bounds are the centre lines (y 10..78, x 10..90 → shifted).
    assert!(close(all.width(), 80.0, 0.01) && close(all.height(), 68.0, 0.01), "{all:?}");
    assert!(threads.iter().any(|t| t.color.to_hex() != "#000000"));
    let names: Vec<&str> = objects.iter().map(|o| o.name.as_str()).collect();
    assert!(names.contains(&"O1_RING") && names.contains(&"O5_PATCH"), "{names:?}");
    let ring = objects.iter().find(|o| o.name == "O1_RING").unwrap();
    assert_eq!(path_of(ring).subpaths.len(), 2, "hole found again");
}

/// Deterministic mutation fuzzing of the DXF reader: edits of exported files never panic.
#[test]
fn dxf_fuzz_mutations_never_panic() {
    let d = design();
    let mut seeds = vec![
        export_vector(&d, None, &[], &opts(VectorFormat::Dxf, VectorContent::Outlines)).unwrap(),
        export_vector(&d, Some(&pattern()), &[], &opts(VectorFormat::Dxf, VectorContent::Stitches)).unwrap(),
    ];
    seeds.push(
        b"0\nSECTION\n2\nBLOCKS\n0\nBLOCK\n2\nB\n10\n0\n20\n0\n0\nLWPOLYLINE\n90\n3\n70\n1\n10\n0\n20\n0\n42\n0.5\n10\n5\n20\n0\n10\n5\n20\n5\n\
          0\nENDBLK\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n0\nINSERT\n2\nB\n10\n1\n20\n1\n41\n2\n50\n30\n0\nHATCH\n91\n1\n92\n0\n93\n2\n\
          72\n1\n10\n0\n20\n0\n11\n9\n21\n0\n72\n2\n10\n4.5\n20\n0\n40\n4.5\n50\n0\n51\n180\n73\n1\n0\nSPLINE\n71\n3\n10\n0\n20\n0\n10\n1\n20\n2\n\
          10\n2\n20\n2\n10\n3\n20\n0\n0\nELLIPSE\n10\n0\n20\n0\n11\n5\n21\n0\n40\n0.5\n0\nENDSEC\n0\nEOF\n"
            .to_vec(),
    );
    let mut state: u64 = 0x1234_5678_9abc_def1;
    let mut rnd = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    let iterations = if cfg!(debug_assertions) { 1500 } else { 20_000 };
    let tokens: [&[u8]; 8] = [
        b"\n0\nINSERT\n2\nB\n",
        b"\n70\n99999\n",
        b"\n42\n1e300\n",
        b"\n40\n-1\n",
        b"\n0\n",
        b"\n10\nnan\n",
        b"\n91\n",
        b"\n",
    ];
    for _ in 0..iterations {
        let mut data = seeds[(rnd() % seeds.len() as u64) as usize].clone();
        for _ in 0..1 + rnd() % 6 {
            if data.is_empty() {
                break;
            }
            let at = (rnd() % data.len() as u64) as usize;
            match rnd() % 4 {
                0 => data[at] = rnd() as u8,
                1 => data.truncate(at),
                2 => {
                    let t = tokens[(rnd() % tokens.len() as u64) as usize];
                    data.splice(at..at, t.iter().copied());
                }
                _ => {
                    let end = (at + (rnd() % 200) as usize).min(data.len());
                    let chunk = data[at..end].to_vec();
                    data.splice(at..at, chunk);
                }
            }
        }
        let _ = import_dxf(&data, &AS_IS);
    }
}
