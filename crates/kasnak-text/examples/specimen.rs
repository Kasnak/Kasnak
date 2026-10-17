//! Renders a specimen sheet of the built-in fonts to SVG for visual review.
//!
//! ```text
//! cargo run -p kasnak-text --example specimen [font-name] [output.svg]
//! ```
//! The default output is `$CARGO_TARGET_DIR/specimen.svg` (or `target/specimen.svg`).
//! Satin strokes are drawn at their column width with butt caps (the end extensions chosen
//! by the font are part of the path), the centre lines in red, running stitches as thin
//! dark lines. Guide lines show baseline, x-height and cap height.

use std::fmt::Write as _;

use kasnak_core::{
    Affine, Baseline, FontRef, GlyphStitch, Object, Path, Point, Shape, StitchKind, TextAlign, TextSpec,
};

struct Sheet {
    body: String,
    width: f64,
    y: f64,
}

impl Sheet {
    fn path_d(path: &Path, t: &Affine) -> String {
        let mut d = String::new();
        for poly in path.transform(t).flatten(0.02) {
            for (i, p) in poly.points.iter().enumerate() {
                let _ = write!(d, "{}{:.3},{:.3} ", if i == 0 { "M" } else { "L" }, p.x, p.y);
            }
            if poly.closed {
                d.push('Z');
            }
        }
        d
    }

    fn objects(&mut self, objects: &[Object], at: Point) {
        let t = Affine::translate(at.x, at.y);
        for o in objects {
            let Shape::Path { path } = &o.shape else { continue };
            let d = Self::path_d(path, &t);
            if o.name.ends_with(kasnak_text::TRAVEL_SUFFIX) {
                // Hidden travel runs: thin dashed orange (under the satin when sewn).
                let _ = writeln!(
                    self.body,
                    r##"<path d="{d}" fill="none" stroke="#f80" stroke-width="0.1" stroke-dasharray="0.4 0.3"/>"##
                );
                continue;
            }
            match &o.stitch {
                StitchKind::Satin(p) if !path.is_closed() || p.centre_line => {
                    let _ = writeln!(
                        self.body,
                        r##"<path d="{d}" fill="none" stroke="#1d4f91" stroke-opacity="0.78" stroke-width="{:.3}" stroke-linecap="butt" stroke-linejoin="round"/>"##,
                        p.width
                    );
                    let _ = writeln!(
                        self.body,
                        r##"<path d="{d}" fill="none" stroke="#e33" stroke-width="0.06"/>"##
                    );
                }
                StitchKind::Run(r) => {
                    let w = if r.repeats >= 3 { 0.35 } else { 0.18 };
                    let _ = writeln!(
                        self.body,
                        r##"<path d="{d}" fill="none" stroke="#222" stroke-width="{w}"/>"##
                    );
                }
                _ => {
                    let _ = writeln!(
                        self.body,
                        r##"<path d="{d}" fill="#1d4f91" fill-opacity="0.6" fill-rule="evenodd" stroke="#e33" stroke-width="0.06"/>"##
                    );
                }
            }
        }
    }

    fn guides(&mut self, y: f64, h: f64, x_height_ratio: f64) {
        for (gy, colour) in [(y, "#9c9"), (y - h, "#c99"), (y - h * x_height_ratio, "#ccc")] {
            let _ = writeln!(
                self.body,
                r##"<line x1="0" y1="{gy:.3}" x2="{:.3}" y2="{gy:.3}" stroke="{colour}" stroke-width="0.08"/>"##,
                self.width
            );
        }
    }

    fn label(&mut self, x: f64, y: f64, text: &str) {
        let text = text.replace('&', "&amp;").replace('<', "&lt;");
        let _ = writeln!(
            self.body,
            r##"<text x="{x:.2}" y="{y:.2}" font-size="3" font-family="sans-serif" fill="#666">{text}</text>"##
        );
    }
}

fn expand(spec: TextSpec) -> Vec<Object> {
    let o = Object::new(Shape::Text(spec), StitchKind::default(), 0);
    kasnak_text::expand_text(&o).unwrap_or_else(|e| {
        eprintln!("expand_text failed: {e}");
        Vec::new()
    })
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let font_name = args.get(1).cloned().unwrap_or_else(|| kasnak_core::DEFAULT_BUILTIN_FONT.to_string());
    let out = args.get(2).cloned().unwrap_or_else(|| {
        let dir = std::env::var("CARGO_TARGET_DIR").unwrap_or_else(|_| "target".into());
        format!("{dir}/specimen.svg")
    });
    let Some(chars) = kasnak_text::builtin_font_chars(&font_name) else {
        eprintln!("unknown built-in font {font_name}");
        std::process::exit(1);
    };
    let font = FontRef::Builtin { name: font_name.clone() };
    let base = |text: &str, h: f64| TextSpec {
        text: text.into(),
        font: font.clone(),
        height_mm: h,
        align: TextAlign::Left,
        ..TextSpec::default()
    };

    let mut sheet = Sheet { body: String::new(), width: 400.0, y: 10.0 };
    sheet.label(5.0, sheet.y, &format!("{font_name} - {} glyphs - cap height 16 mm, satin", chars.len()));
    sheet.y += 8.0;

    // Glyph grid.
    let h = 16.0;
    let cell = 26.0;
    let per_row = 15;
    let glyphs: Vec<char> = chars.into_iter().filter(|c| !c.is_whitespace()).chain(['\u{2603}']).collect();
    for row in glyphs.chunks(per_row) {
        let baseline = sheet.y + h + 7.0;
        sheet.guides(baseline, h, 0.75);
        for (i, &c) in row.iter().enumerate() {
            let x = 5.0 + i as f64 * cell;
            let objects = expand(base(&c.to_string(), h));
            sheet.objects(&objects, Point::new(x, baseline));
            sheet.label(x, baseline + 8.0, &format!("{c} U+{:04X}", c as u32));
        }
        sheet.y = baseline + 12.0;
    }

    // Running text.
    let samples: &[(&str, f64, GlyphStitch, f64)] = &[
        ("Kasnak Nakış Atölyesi", 12.0, GlyphStitch::Auto, 1.0),
        ("Pijamalı hasta yağız şoföre çabucak güvendi.", 10.0, GlyphStitch::Auto, 1.0),
        ("ÇİĞDEM IŞIK ŞÜHEDA ÖZTÜRK İZMİR", 10.0, GlyphStitch::Auto, 1.0),
        ("The quick brown fox jumps over the lazy dog", 10.0, GlyphStitch::Auto, 1.0),
        ("AVATAR Today LTYW Typo 1234567890", 10.0, GlyphStitch::Auto, 1.0),
        ("Heavy weight 1.6: Bold Text", 12.0, GlyphStitch::Auto, 1.6),
        ("Light weight 0.7: light text", 12.0, GlyphStitch::Satin, 0.7),
        ("Tiny auto text 4 mm becomes a bean run - Küçük yazı", 4.0, GlyphStitch::Auto, 1.0),
        ("Running stitch mode: Merhaba dünya!", 10.0, GlyphStitch::Run, 1.0),
    ];
    for &(text, h, stitch, weight) in samples {
        let baseline = sheet.y + h + 4.0;
        sheet.guides(baseline, h, 0.75);
        let objects = expand(TextSpec { glyph_stitch: stitch, weight, ..base(text, h) });
        sheet.objects(&objects, Point::new(5.0, baseline));
        sheet.y = baseline + h * 0.45 + 4.0;
    }

    // Baselines.
    let top = sheet.y + 10.0;
    let arc = expand(TextSpec {
        baseline: Baseline::Arc { radius: 45.0, clockwise: true },
        align: TextAlign::Center,
        ..base("KASNAK NAKIŞ", 9.0)
    });
    sheet.objects(&arc, Point::new(70.0, top + 10.0));
    let arc_down = expand(TextSpec {
        baseline: Baseline::Arc { radius: 45.0, clockwise: false },
        align: TextAlign::Center,
        ..base("est. 2026", 7.0)
    });
    sheet.objects(&arc_down, Point::new(70.0, top + 75.0));
    let circle = expand(TextSpec {
        baseline: Baseline::Circle { radius: 30.0 },
        align: TextAlign::Center,
        ..base("ROUND AND ROUND WE GO • ", 7.0)
    });
    sheet.objects(&circle, Point::new(190.0, top + 42.0));
    let wave = Path {
        subpaths: vec![kasnak_core::SubPath {
            nodes: vec![
                kasnak_core::PathNode {
                    p: Point::new(0.0, 0.0),
                    h_in: None,
                    h_out: Some(Point::new(30.0, -40.0)),
                    kind: Default::default(),
                },
                kasnak_core::PathNode {
                    p: Point::new(70.0, 0.0),
                    h_in: Some(Point::new(40.0, 40.0)),
                    h_out: Some(Point::new(100.0, -40.0)),
                    kind: Default::default(),
                },
                kasnak_core::PathNode {
                    p: Point::new(140.0, 0.0),
                    h_in: Some(Point::new(110.0, 40.0)),
                    h_out: None,
                    kind: Default::default(),
                },
            ],
            closed: false,
        }],
    };
    let along = expand(TextSpec {
        baseline: Baseline::Path { path: wave },
        align: TextAlign::Center,
        ..base("Text on a wavy path, nakış", 7.0)
    });
    sheet.objects(&along, Point::new(240.0, top + 45.0));
    let multi = expand(TextSpec { align: TextAlign::Center, ..base("Two lines\ncentred text", 8.0) });
    sheet.objects(&multi, Point::new(330.0, top + 95.0));
    sheet.y = top + 120.0;

    let svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{w}mm" height="{h}mm" viewBox="0 0 {w} {h}"><rect width="100%" height="100%" fill="#fff"/>
{body}</svg>"##,
        w = sheet.width,
        h = sheet.y,
        body = sheet.body
    );
    if let Err(e) = std::fs::write(&out, svg) {
        eprintln!("could not write {out}: {e}");
        std::process::exit(1);
    }
    println!("wrote {out}");
}
