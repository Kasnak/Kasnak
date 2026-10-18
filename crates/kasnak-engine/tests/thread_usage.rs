//! Thread usage (CO-13) against published rules of thumb (D-47 quality bar: within ~10 %).
//!
//! Public planning figures for 40 wt embroidery thread, per 1,000 stitches:
//! - Madeira (FAQ / digitizing density guide): top ≈ 5 m, bobbin ≈ 3 m (FAQ: 3–3.5 m), at
//!   "standard" stitch lengths; ≈ 200,000 stitches per 1,000 m at about 4 mm stitch length;
//! - Sign Warehouse (shop planning guide): top ≈ 5.5 m (5–6 m), bobbin ≈ 2–2.5 m.
//!
//! The table printed by `cargo test -p kasnak-engine --test thread_usage -- --nocapture` is
//! recorded in `docs/engine/engine.md` §6b.

use kasnak_engine::core::{
    CmdKind, Command, FillParams, Object, Path, Point, RunParams, SatinParams, Shape, StitchCmd, StitchKind,
    TextSpec,
};
use kasnak_engine::{Engine, SvgImportOptions};

fn root() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

struct Row {
    name: String,
    stitches: usize,
    avg_len: f64,
    top: f64,
    bobbin: f64,
}

fn measure(name: &str, e: &mut Engine) -> Row {
    let p = e.stitch_pattern().unwrap();
    let stats = e.stats().unwrap();
    let mut len = 0.0;
    let mut n = 0usize;
    let mut last: Option<Point> = None;
    for c in &p.commands {
        match c.kind {
            CmdKind::Stitch => {
                if let Some(q) = last {
                    len += q.dist(c.pos());
                    n += 1;
                }
                last = Some(c.pos());
            }
            CmdKind::Jump | CmdKind::Trim | CmdKind::ColorChange => last = None,
            _ => {}
        }
    }
    let top: f64 = stats.thread_usage.iter().map(|u| u.top_m).sum();
    let bobbin: f64 = stats.thread_usage.iter().map(|u| u.bobbin_m).sum();
    let k = stats.stitch_count as f64 / 1000.0;
    Row {
        name: name.into(),
        stitches: stats.stitch_count,
        avg_len: len / n.max(1) as f64,
        top: top / k,
        bobbin: bobbin / k,
    }
}

fn imported(stitches: Vec<StitchCmd>) -> Engine {
    let mut e = Engine::new();
    let o = Object::new(Shape::Stitches { stitches }, StitchKind::Imported, 0);
    e.apply(Command::AddObject { object: o, index: None }).unwrap();
    e
}

/// Tatami-like rows of 4 mm stitches (Madeira's reference length): 0.4 mm row spacing, rows
/// 196 mm long, needle points staggered by 1 mm from row to row.
fn tatami_4mm() -> Engine {
    let mut v = Vec::new();
    for r in 0..40 {
        let y = r as f64 * 0.4;
        let shift = (r % 4) as f64;
        let mut xs: Vec<f64> = (0..=49).map(|k| shift + k as f64 * 4.0).collect();
        if r % 2 == 1 {
            xs.reverse();
        }
        v.extend(xs.into_iter().map(|x| StitchCmd::stitch(Point::new(x, y))));
    }
    imported(v)
}

/// A 4 mm wide satin column, 0.4 mm spacing, 40 mm long.
fn satin_4mm() -> Engine {
    let v = (0..=200)
        .map(|i| StitchCmd::stitch(Point::new(if i % 2 == 0 { 0.0 } else { 4.0 }, i as f64 * 0.2)))
        .collect();
    imported(v)
}

/// A left-chest style logo: tatami background, satin border and lettering, bean-stitch line.
fn logo() -> Engine {
    let mut e = Engine::new();
    let fill = Object::new(
        Shape::Path { path: Path::rect(-30.0, -20.0, 60.0, 40.0) },
        StitchKind::Fill(FillParams::default()),
        2,
    );
    let pts = [
        Point::new(-30.0, -20.0),
        Point::new(30.0, -20.0),
        Point::new(30.0, 20.0),
        Point::new(-30.0, 20.0),
        Point::new(-30.0, -20.0),
    ];
    let border = Object::new(
        Shape::Path { path: Path::polyline(&pts, false) },
        StitchKind::Satin(SatinParams { width: 2.5, ..Default::default() }),
        3,
    );
    let run = Object::new(
        Shape::Path { path: Path::polyline(&[Point::new(-25.0, 12.0), Point::new(25.0, 12.0)], false) },
        StitchKind::Run(RunParams { length: 2.5, repeats: 3, ..Default::default() }),
        0,
    );
    let text = Object::new(
        Shape::Text(TextSpec { text: "Kasnak".into(), height_mm: 9.0, ..Default::default() }),
        StitchKind::Satin(SatinParams::default()),
        1,
    );
    let commands = [fill, border, run, text]
        .into_iter()
        .map(|object| Command::AddObject { object, index: None })
        .collect();
    e.apply(Command::Batch { commands, label: "logo".into() }).unwrap();
    e
}

fn svg_logo() -> Engine {
    let mut e = Engine::new();
    let svg = std::fs::read_to_string(root().join("tests/e2e/logo.svg")).unwrap();
    e.import_svg(&svg, &SvgImportOptions::default()).unwrap();
    e
}

fn kas(name: &str) -> Option<Engine> {
    let bytes = std::fs::read(root().join("tests/qa/designs").join(name)).ok()?;
    let mut e = Engine::new();
    e.load_kas(&bytes).ok()?;
    Some(e)
}

#[test]
fn thread_usage_matches_rules_of_thumb() {
    let mut rows = vec![measure("tatami rows, 4 mm stitches", &mut tatami_4mm())];
    rows.push(measure("satin column 4 mm", &mut satin_4mm()));
    let typical_from = rows.len();
    rows.push(measure("logo: fill + satin border + text + bean", &mut logo()));
    rows.push(measure("logo.svg (auto fills + run)", &mut svg_logo()));
    for name in
        ["badge_fill_border.kas", "auto_satin_letters_AE.kas", "fill_circle150.kas", "column_arch.kas"]
    {
        if let Some(mut e) = kas(name) {
            rows.push(measure(name, &mut e));
        }
    }
    eprintln!("| design | stitches | mean stitch (mm) | top m / 1000 st | bobbin m / 1000 st |");
    eprintln!("|---|---|---|---|---|");
    for r in &rows {
        eprintln!("| {} | {} | {:.2} | {:.2} | {:.2} |", r.name, r.stitches, r.avg_len, r.top, r.bobbin);
    }
    // Madeira's reference (≈ 4 mm stitches): 5 m top, 3–3.5 m bobbin.
    let t = &rows[0];
    assert!((t.top - 5.0).abs() <= 0.5, "tatami top {:.2}", t.top);
    assert!((2.7..=3.85).contains(&t.bobbin), "tatami bobbin {:.2}", t.bobbin);
    // Satin: the one-third rule (bobbin ≈ 1/5 of the top thread).
    let s = &rows[1];
    assert!((s.bobbin / s.top - 0.2).abs() < 0.03, "satin ratio {:.3}", s.bobbin / s.top);
    // Typical production designs (fills with underlay, satin borders and lettering, runs):
    // on average within 10 % of 5–5.5 m top and of 2–3.5 m bobbin; each one within 15 %.
    let typical: Vec<&Row> = rows[typical_from..]
        .iter()
        .filter(|r| {
            ["logo:", "logo.svg", "badge_fill_border", "fill_circle150"].iter().any(|n| r.name.starts_with(n))
        })
        .collect();
    assert!(typical.len() >= 2);
    let n = typical.len() as f64;
    let (top, bobbin) = typical.iter().fold((0.0, 0.0), |(a, b), r| (a + r.top / n, b + r.bobbin / n));
    eprintln!("typical designs: mean top {top:.2} m, mean bobbin {bobbin:.2} m per 1000 stitches");
    assert!((4.5..=6.05).contains(&top), "mean top {top:.2}");
    assert!((1.8..=3.85).contains(&bobbin), "mean bobbin {bobbin:.2}");
    for r in &typical {
        assert!((4.25..=6.33).contains(&r.top), "{}: top {:.2}", r.name, r.top);
        assert!((1.7..=4.03).contains(&r.bobbin), "{}: bobbin {:.2}", r.name, r.bobbin);
    }
}
