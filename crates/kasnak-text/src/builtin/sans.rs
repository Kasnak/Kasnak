//! **kasnak-sans** — the default built-in font: a geometric single-line sans serif designed
//! from scratch for satin lettering (original work, AGPL-3.0-or-later like the rest of Kasnak).
//!
//! Design grid (font units, Y up): cap height 700, x-height 500, ascender 740,
//! descender −220, round overshoot 10. Strokes are authored as centre lines; at the default
//! weight the stitched stroke is about 105 units wide, so counters are kept at least
//! ~140 units open. Bowls of b/d/p/q/a/g are one ellipse (rx 230, ry 260) cut by the stem
//! at ±40°, arches of n/m/h/u share one construction, and sharp corners are always split
//! into separate strokes so each satin column stays smooth. Stroke order follows sewing
//! order: mostly left to right with short (and preferably hidden) jumps.

use super::{FontBuilder, Glyph, Mark, Metrics, Stroke, StrokeFont};
use kasnak_core::Point;

pub(super) const METRICS: Metrics = Metrics {
    cap_height: 700.0,
    x_height: 500.0,
    ascender: 740.0,
    descender: -220.0,
    mark_zone_lower: 680.0,
    mark_zone_upper: 860.0,
    mark_scale_upper: 0.85,
};

/// Capital S; lowercase s and the dollar sign are derived from it.
const S_PATH: &str = "M 465,605 C 450,660 380,710 280,710 C 178,710 95,632 95,535 C 95,440 170,395 280,365 \
                      C 390,335 480,275 480,180 C 480,75 388,-10 275,-10 C 165,-10 90,45 75,100";

/// Question mark; the inverted question mark is derived from it.
const QUESTION_PATH: &str = "M 70,560 C 90,650 165,710 255,710 C 360,710 425,645 425,550 \
                             C 425,470 380,430 320,395 C 270,365 245,330 245,260 L 245,230 ; M 245,0 L 245,30";

/// Arch of n, m, h from the stem at `x0` to the right stem at `x1` (which it includes).
/// The shoulder curve meets the right stem at height `join`.
fn arch(x0: f64, x1: f64, join: f64) -> String {
    let d = x1 - x0;
    format!(
        "M {x0},400 C {:.1},465 {:.1},505 {:.1},505 C {:.1},505 {x1},{:.1} {x1},{join} L {x1},0",
        x0 + 0.106 * d,
        x0 + 0.27 * d,
        x0 + 0.53 * d,
        x0 + 0.79 * d,
        join + 0.552 * (505.0 - join),
    )
}

/// Bowl of u (mirror of the n arch) ending on the right stem at `x1`.
fn u_bowl(x0: f64, x1: f64) -> String {
    let d = x1 - x0;
    format!(
        "M {x0},500 L {x0},150 C {x0},64 {:.1},-5 {:.1},-5 C {:.1},-5 {:.1},35 {x1},100",
        x0 + 0.21 * d,
        x0 + 0.47 * d,
        x0 + 0.73 * d,
        x0 + 0.894 * d
    )
}

pub(super) fn build() -> StrokeFont {
    let mut b = FontBuilder::new(METRICS);
    glyphs(&mut b);
    // Accent anchors of the round letters (optical centres differ from the bounding box).
    b.anchors('C', None, Some(350.0));
    b.anchors('c', None, Some(280.0));
    b.anchors('a', Some(270.0), None);
    b.anchors('g', Some(275.0), None);
    b.anchors('J', Some(300.0), None);
    b.anchors('r', Some(170.0), None);
    finish(b)
}

/// Every base glyph of kasnak-sans. Other built-in styles start from these and replace
/// the letters and digits.
pub(super) fn glyphs(b: &mut FontBuilder) {
    // ---- space and white space -------------------------------------------------------
    b.glyph(' ', 280.0, "");
    b.glyph('\u{00A0}', 280.0, "");

    // ---- capitals --------------------------------------------------------------------
    b.glyph('A', 640.0, "M 25,0 L 320,700 ; M 320,700 L 615,0 ; M 518,230 L 122,230");
    b.glyph(
        'B',
        550.0,
        "M 80,390 L 270,390 C 364,390 440,459 440,545 C 440,631 364,700 270,700 L 80,700 ; \
         M 80,700 L 80,0 ; \
         M 80,0 L 290,0 C 395,0 480,87 480,195 C 480,303 395,390 290,390",
    );
    b.glyph('C', 600.0, "A 350,350 290,360 50,310");
    b.glyph(
        'D',
        630.0,
        "M 80,0 L 80,700 ; M 80,700 L 300,700 C 462,700 570,560 570,350 C 570,140 462,0 300,0 L 80,0",
    );
    b.glyph('E', 520.0, "M 80,370 L 400,370 ; M 450,700 L 80,700 ; M 80,700 L 80,0 ; M 80,0 L 460,0");
    b.glyph('F', 490.0, "M 80,370 L 390,370 ; M 440,700 L 80,700 ; M 80,700 L 80,0");
    b.glyph('G', 720.0, "A 360,350 300,360 45,360 ; M 660,350 L 390,350");
    b.glyph('H', 620.0, "M 80,700 L 80,0 ; M 80,360 L 540,360 ; M 540,700 L 540,0");
    b.glyph('I', 160.0, "M 80,700 L 80,0");
    b.glyph('J', 460.0, "M 380,700 L 380,210 A 230,210 150,220 360,190");
    b.glyph('K', 580.0, "M 80,700 L 80,0 ; M 80,250 L 510,700 ; M 243,421 L 540,0");
    b.glyph('L', 480.0, "M 80,700 L 80,0 ; M 80,0 L 450,0");
    b.glyph('M', 760.0, "M 80,0 L 80,700 ; M 80,700 L 380,80 ; M 380,80 L 680,700 ; M 680,700 L 680,0");
    b.glyph('N', 640.0, "M 80,0 L 80,700 ; M 80,700 L 560,0 ; M 560,0 L 560,700");
    b.glyph('O', 720.0, "A 360,350 300,360 180,540");
    b.glyph(
        'P',
        530.0,
        "M 80,0 L 80,700 ; M 80,700 L 290,700 C 389,700 470,617 470,515 C 470,413 389,330 290,330 L 80,330",
    );
    b.glyph('Q', 720.0, "A 360,350 300,360 180,540 ; M 440,170 L 650,-50");
    b.glyph(
        'R',
        560.0,
        "M 80,0 L 80,700 ; M 80,700 L 290,700 C 389,700 470,617 470,515 C 470,413 389,330 290,330 L 80,330 ; \
         M 270,330 L 500,0",
    );
    b.glyph('S', 555.0, S_PATH);
    b.glyph('T', 560.0, "M 280,0 L 280,700 ; M 40,700 L 520,700");
    b.glyph('U', 620.0, "M 80,700 L 80,240 A 310,240 230,250 180,360 L 540,700");
    b.glyph('V', 620.0, "M 20,700 L 310,0 ; M 310,0 L 600,700");
    b.glyph('W', 900.0, "M 20,700 L 235,0 ; M 235,0 L 450,700 ; M 450,700 L 665,0 ; M 665,0 L 880,700");
    b.glyph('X', 600.0, "M 40,0 L 560,700 ; M 40,700 L 560,0");
    b.glyph('Y', 600.0, "M 30,700 L 300,330 ; M 300,330 L 570,700 ; M 300,330 L 300,0");
    b.glyph('Z', 560.0, "M 60,700 L 500,700 ; M 500,700 L 60,0 ; M 60,0 L 500,0");

    // ---- lowercase -------------------------------------------------------------------
    // Bowl ellipse rx 230 / ry 260 around y 250, cut by the stem at +-40 degrees.
    b.glyph('a', 536.0, "A 285,250 230,260 320,40 ; M 461,500 L 461,0");
    b.glyph('b', 536.0, "M 75,740 L 75,0 ; A 251,250 230,260 220,500");
    b.glyph('c', 490.0, "A 280,250 225,260 50,310");
    b.glyph('d', 536.0, "A 285,250 230,260 320,40 ; M 461,740 L 461,0");
    b.glyph('e', 520.0, "M 50,250 L 500,250 ; A 275,250 225,260 0,320");
    b.glyph('f', 320.0, "M 130,0 L 130,560 C 130,665 190,735 300,735 ; M 40,500 L 290,500");
    b.glyph('g', 536.0, "A 285,250 230,260 320,40 ; M 461,500 L 461,-20 A 280,-20 181,200 360,210");
    b.glyph('h', 480.0, &format!("M 75,0 L 75,740 ; {}", arch(75.0, 405.0, 350.0)));
    b.glyph('ı', 150.0, "M 75,500 L 75,0");
    b.glyph('ȷ', 190.0, "M 110,500 L 110,-70 C 110,-170 60,-220 -20,-220");
    b.glyph('k', 470.0, "M 390,500 L 75,190 ; M 75,740 L 75,0 ; M 201,314 L 410,0");
    b.glyph('l', 150.0, "M 75,740 L 75,0");
    // The first shoulder meets the middle stem at 400, where the second arch springs.
    b.glyph(
        'm',
        660.0,
        &format!("M 75,0 L 75,500 ; {} ; {}", arch(75.0, 330.0, 400.0), arch(330.0, 585.0, 350.0)),
    );
    b.glyph('n', 480.0, &format!("M 75,0 L 75,500 ; {}", arch(75.0, 405.0, 350.0)));
    b.glyph('o', 560.0, "A 280,250 225,260 180,540");
    b.glyph('p', 536.0, "A 251,250 230,260 140,-140 ; M 75,500 L 75,-220");
    b.glyph('q', 536.0, "A 285,250 230,260 320,40 ; M 461,500 L 461,-220");
    b.glyph('r', 330.0, "M 75,0 L 75,500 ; M 75,400 C 112,468 175,505 300,505");
    b.glyph_mapped('s', 450.0, S_PATH, |p| {
        Point::new(55.0 + (p.x - 75.0) * 0.85, -10.0 + (p.y + 10.0) * 0.7222)
    });
    b.glyph('t', 340.0, "M 40,500 L 300,500 ; M 140,650 L 140,120 C 140,40 180,0 250,0 L 290,0");
    b.glyph('u', 480.0, &format!("{} ; M 405,500 L 405,0", u_bowl(75.0, 405.0)));
    b.glyph('v', 500.0, "M 25,500 L 250,0 ; M 250,0 L 475,500");
    b.glyph('w', 760.0, "M 20,500 L 200,0 ; M 200,0 L 380,500 ; M 380,500 L 560,0 ; M 560,0 L 740,500");
    b.glyph('x', 480.0, "M 40,0 L 440,500 ; M 40,500 L 440,0");
    b.glyph('y', 500.0, "M 25,500 L 260,0 ; M 475,500 L 165,-220");
    b.glyph('z', 460.0, "M 50,500 L 410,500 ; M 410,500 L 50,0 ; M 50,0 L 420,0");
    b.glyph(
        'ß',
        530.0,
        "M 75,0 L 75,540 C 75,665 150,740 255,740 C 350,740 415,680 415,600 C 415,520 360,470 280,462 ; \
         M 280,462 C 395,450 465,370 465,240 C 465,95 380,-10 260,-10 C 210,-10 170,0 135,20",
    );

    // ---- digits (tabular, 560 wide) --------------------------------------------------
    b.glyph('0', 560.0, "A 280,350 210,360 180,540");
    b.glyph('1', 560.0, "M 140,560 L 310,700 ; M 310,700 L 310,0");
    b.glyph(
        '2',
        560.0,
        "M 95,555 C 110,650 190,710 285,710 C 390,710 465,640 465,535 C 465,455 425,400 360,335 L 75,0 ; \
         M 75,0 L 490,0",
    );
    b.glyph(
        '3',
        560.0,
        "M 100,700 L 450,700 ; M 450,700 L 245,425 ; \
         M 245,425 C 390,425 480,345 480,215 C 480,85 390,-10 270,-10 C 180,-10 115,30 80,95",
    );
    b.glyph('4', 560.0, "M 380,0 L 380,700 ; M 380,700 L 60,200 ; M 60,200 L 510,200");
    b.glyph(
        '5',
        560.0,
        "M 450,700 L 130,700 ; M 130,700 L 115,400 ; \
         M 115,400 C 165,440 225,455 285,455 C 405,455 480,365 480,225 C 480,85 395,-10 275,-10 \
         C 185,-10 120,30 85,95",
    );
    b.glyph('6', 560.0, "M 380,700 L 102.5,327.5 A 280,215 205,225 150,510");
    b.glyph('7', 560.0, "M 70,700 L 490,700 ; M 490,700 L 200,0");
    // Both loops start at the waist, so the 8 is one connected part.
    b.glyph('8', 560.0, "A 280,530 165,180 270,630 ; A 280,170 200,180 90,450");
    b.glyph('9', 560.0, "M 180,0 L 457.5,372.5 A 280,485 205,225 330,690");

    // ---- punctuation and symbols -----------------------------------------------------
    b.glyph('!', 220.0, "M 110,700 L 110,230 ; M 110,0 L 110,30");
    b.glyph('"', 370.0, "M 100,700 L 100,530 ; M 270,700 L 270,530");
    b.glyph('#', 580.0, "M 230,700 L 175,0 ; M 370,0 L 425,700 ; M 540,470 L 60,470 ; M 40,230 L 520,230");
    // The dollar's stubs end on the S at its top and bottom points (T-junctions).
    b.glyph('$', 560.0, "M 264.75,790 L 264.75,680");
    b.extend_mapped('$', S_PATH, |p| Point::new(70.0 + (p.x - 75.0) * 0.95, 30.0 + (p.y + 10.0) * 0.9028));
    b.extend('$', "M 260,30 L 260,-80");
    b.glyph('%', 760.0, "A 175,555 105,140 0,360 ; M 590,700 L 170,0 ; A 585,145 105,140 180,540");
    b.glyph(
        '&',
        680.0,
        "M 640,0 L 230,455 C 175,515 150,560 150,605 C 150,665 205,710 275,710 C 345,710 395,665 395,605 \
         C 395,535 335,490 250,440 C 140,375 80,300 80,205 C 80,80 175,-10 300,-10 C 420,-10 510,60 570,180 \
         L 605,260",
    );
    b.glyph('\'', 200.0, "M 100,700 L 100,530");
    b.glyph('(', 300.0, "A 380,310 260,520 125,235");
    b.glyph(')', 300.0, "A -80,310 260,520 55,-55");
    b.glyph('*', 440.0, "M 220,700 L 220,440 ; M 107,635 L 333,505 ; M 107,505 L 333,635");
    b.glyph('+', 560.0, "M 70,330 L 490,330 ; M 280,540 L 280,120");
    b.glyph(',', 200.0, "M 125,40 L 70,-110");
    b.glyph('-', 360.0, "M 70,280 L 290,280");
    b.glyph('.', 200.0, "M 100,0 L 100,30");
    b.glyph('/', 400.0, "M 50,-40 L 350,740");
    b.glyph(':', 200.0, "M 100,330 L 100,360 ; M 100,0 L 100,30");
    b.glyph(';', 200.0, "M 110,330 L 110,360 ; M 125,40 L 70,-110");
    b.glyph('<', 530.0, "M 450,590 L 80,340 ; M 80,340 L 450,90");
    b.glyph('=', 530.0, "M 80,430 L 450,430 ; M 450,250 L 80,250");
    b.glyph('>', 530.0, "M 80,590 L 450,340 ; M 450,340 L 80,90");
    b.glyph('?', 480.0, QUESTION_PATH);
    b.glyph(
        '@',
        860.0,
        "A 410,320 135,150 0,360 ; \
         M 545,470 L 545,200 C 545,135 585,100 640,100 C 735,100 800,200 800,330 C 800,540 630,705 425,705 \
         C 215,705 50,535 50,330 C 50,120 215,-45 425,-45 C 520,-45 595,-20 655,20",
    );
    b.glyph('[', 300.0, "M 240,760 L 110,760 ; M 110,760 L 110,-120 ; M 110,-120 L 240,-120");
    b.glyph('\\', 400.0, "M 50,740 L 350,-40");
    b.glyph(']', 300.0, "M 60,760 L 190,760 ; M 190,760 L 190,-120 ; M 190,-120 L 60,-120");
    b.glyph('^', 500.0, "M 80,430 L 250,700 ; M 250,700 L 420,430");
    b.glyph('_', 500.0, "M 30,-130 L 470,-130");
    b.glyph('`', 300.0, "M 95,775 L 195,670");
    b.glyph(
        '{',
        320.0,
        "M 250,760 C 175,760 150,725 150,650 L 150,430 C 150,365 125,335 70,320 ; \
         M 70,320 C 125,305 150,275 150,210 L 150,-10 C 150,-85 175,-120 250,-120",
    );
    b.glyph('|', 220.0, "M 110,760 L 110,-120");
    b.glyph(
        '}',
        320.0,
        "M 70,760 C 145,760 170,725 170,650 L 170,430 C 170,365 195,335 250,320 ; \
         M 250,320 C 195,305 170,275 170,210 L 170,-10 C 170,-85 145,-120 70,-120",
    );
    b.glyph_mapped('~', 520.0, Mark::Tilde.source(), |p| Point::new(260.0 + p.x * 1.4, 270.0 + p.y * 1.2));

    // ---- Latin-1 and common extras ---------------------------------------------------
    b.glyph_mapped('¡', 220.0, "M 110,700 L 110,230 ; M 110,0 L 110,30", |p| {
        Point::new(220.0 - p.x, 500.0 - p.y)
    });
    b.glyph_mapped('¿', 480.0, QUESTION_PATH, |p| Point::new(480.0 - p.x, 500.0 - p.y));
    b.glyph('°', 400.0, "A 200,600 90,100 270,630");
    b.glyph('·', 200.0, "M 100,300 L 100,330");
    b.glyph(
        '«',
        540.0,
        "M 270,420 L 110,250 ; M 110,250 L 270,80 ; M 450,420 L 290,250 ; M 290,250 L 450,80",
    );
    b.glyph('»', 540.0, "M 90,420 L 250,250 ; M 250,250 L 90,80 ; M 270,420 L 430,250 ; M 430,250 L 270,80");
    b.glyph('‹', 360.0, "M 270,420 L 110,250 ; M 110,250 L 270,80");
    b.glyph('›', 360.0, "M 90,420 L 250,250 ; M 250,250 L 90,80");
    b.glyph('–', 500.0, "M 60,280 L 440,280");
    b.glyph('—', 900.0, "M 60,280 L 840,280");
    b.glyph('‘', 200.0, "M 125,700 L 70,550");
    b.glyph('’', 200.0, "M 125,700 L 70,550");
    b.glyph('‚', 200.0, "M 125,40 L 70,-110");
    b.glyph('“', 370.0, "M 125,700 L 70,550 ; M 295,700 L 240,550");
    b.glyph('”', 370.0, "M 125,700 L 70,550 ; M 295,700 L 240,550");
    b.glyph('„', 370.0, "M 125,40 L 70,-110 ; M 295,40 L 240,-110");
    b.glyph('•', 340.0, "A 170,330 40,40 180,540");
    b.glyph('…', 600.0, "M 100,0 L 100,30 ; M 300,0 L 300,30 ; M 500,0 L 500,30");
    b.glyph('€', 620.0, "A 380,350 280,360 50,310 ; M 360,270 L 30,270 ; M 30,410 L 400,410");
    b.glyph(
        '£',
        520.0,
        "M 455,610 C 430,675 375,710 305,710 C 215,710 160,650 160,560 L 160,0 ; M 60,0 L 470,0 ; M 60,340 L 330,340",
    );
    b.glyph(
        '₺',
        580.0,
        "M 200,700 L 200,0 ; M 200,0 L 300,0 C 430,0 520,100 520,250 ; M 360,340 L 60,190 ; M 60,350 L 360,500",
    );
    b.glyph('Ø', 720.0, "A 360,350 300,360 180,540 ; M 120,-30 L 600,730");
    b.glyph('ø', 560.0, "A 280,250 225,260 180,540 ; M 90,-30 L 470,530");

    // ---- Cyrillic (D-115): letters of their own; the others are made in `cyrillic` -------
    b.glyph('Г', 490.0, "M 440,700 L 80,700 ; M 80,700 L 80,0");
    // Descenders stand a column width off the stems, so the two columns never pile up.
    b.glyph(
        'Д',
        675.0,
        "M 40,-150 L 40,0 ; M 40,0 L 635,0 ; M 635,0 L 635,-150 ; M 500,0 L 500,700 ; M 500,700 L 210,700 ; \
         M 210,700 L 210,380 C 210,200 195,80 175,0",
    );
    b.glyph(
        'Ж',
        800.0,
        "M 40,700 L 400,250 ; M 264,420 L 10,0 ; M 400,700 L 400,0 ; M 400,250 L 760,700 ; M 536,420 L 790,0",
    );
    b.glyph(
        'З',
        545.0,
        "M 90,610 C 125,675 195,710 270,710 C 370,710 440,650 440,555 C 440,455 365,395 260,395 L 200,395 ; \
         M 260,395 C 385,395 475,320 475,200 C 475,80 385,-10 265,-10 C 170,-10 100,35 70,110",
    );
    b.glyph(
        'Л',
        620.0,
        "M 50,0 C 140,40 200,170 200,380 L 200,700 ; M 200,700 L 540,700 ; M 540,700 L 540,0",
    );
    b.glyph('П', 620.0, "M 80,0 L 80,700 ; M 80,700 L 540,700 ; M 540,700 L 540,0");
    b.glyph('У', 630.0, "M 30,700 L 342,200 ; M 600,700 L 260,40 C 244,9 210,-5 160,-5 L 100,-5");
    b.glyph('Ф', 680.0, "A 340,370 280,230 0,360 ; M 340,700 L 340,0");
    b.glyph('Ц', 695.0, "M 80,700 L 80,0 ; M 80,0 L 655,0 ; M 655,0 L 655,-150 ; M 520,700 L 520,0");
    b.glyph('Ч', 560.0, "M 80,700 L 80,460 C 80,350 150,300 260,300 L 480,300 ; M 480,700 L 480,0");
    b.glyph('Ш', 840.0, "M 80,700 L 80,0 ; M 80,0 L 760,0 ; M 760,0 L 760,700 ; M 420,700 L 420,0");
    b.glyph(
        'Щ',
        935.0,
        "M 80,700 L 80,0 ; M 80,0 L 895,0 ; M 895,0 L 895,-150 ; M 420,700 L 420,0 ; M 760,700 L 760,0",
    );
    b.glyph('Џ', 620.0, "M 80,700 L 80,0 ; M 80,0 L 540,0 ; M 540,0 L 540,700 ; M 310,0 L 310,-150");
    b.glyph(
        'Ћ',
        640.0,
        "M 20,700 L 440,700 ; M 180,700 L 180,0 ; M 180,390 C 230,445 295,470 370,470 C 480,470 560,405 560,300 \
         L 560,0",
    );
    b.glyph(
        'Ђ',
        640.0,
        "M 20,700 L 440,700 ; M 180,700 L 180,0 ; M 180,390 C 230,445 295,470 370,470 C 480,470 560,405 560,300 \
         L 560,170 C 560,55 495,-10 390,-10",
    );
    b.glyph('Ґ', 480.0, "M 80,0 L 80,700 ; M 80,700 L 440,700 ; M 440,700 L 440,850");
    b.glyph('Ғ', 510.0, "M 120,0 L 120,700 ; M 120,700 L 480,700 ; M 20,340 L 330,340");
    b.glyph(
        'Қ',
        715.0,
        "M 80,700 L 80,0 ; M 80,250 L 510,700 ; M 243,421 L 540,0 ; M 540,0 L 675,0 ; M 675,0 L 675,-150",
    );
    b.glyph('Ұ', 600.0, "M 30,700 L 300,330 ; M 300,330 L 570,700 ; M 300,330 L 300,0 ; M 160,220 L 440,220");
    b.glyph(
        'Һ',
        600.0,
        "M 80,700 L 80,0 ; M 80,390 C 130,445 195,470 290,470 C 420,470 520,405 520,300 L 520,0",
    );
    b.glyph(
        '№',
        980.0,
        "M 80,0 L 80,700 ; M 80,700 L 560,0 ; M 560,0 L 560,700 ; A 780,480 120,170 180,540 ; M 650,210 L 910,210",
    );
    b.glyph(
        'б',
        560.0,
        "A 280,250 225,260 180,540 ; M 55,250 C 55,560 120,700 300,720 C 370,728 420,735 450,745",
    );
    b.glyph('ф', 600.0, "A 300,250 230,260 0,360 ; M 300,740 L 300,-220");
    b.glyph('ћ', 480.0, &format!("M 75,0 L 75,740 ; M 0,630 L 240,630 ; {}", arch(75.0, 405.0, 350.0)));
    let hook = arch(75.0, 405.0, 350.0).replace("L 405,0", "L 405,-60 C 405,-165 350,-220 260,-220");
    b.glyph('ђ', 480.0, &format!("M 75,0 L 75,740 ; M 0,630 L 240,630 ; {hook}"));
    b.glyph('ү', 500.0, "M 25,500 L 250,0 ; M 250,0 L 475,500 ; M 250,0 L 250,-220");
    b.glyph('ұ', 500.0, "M 25,500 L 250,0 ; M 250,0 L 475,500 ; M 250,0 L 250,-220 ; M 120,-90 L 380,-90");
}

/// Strokes of glyph `c` mapped through `f` (none when the font lacks it).
fn strokes_of(b: &FontBuilder, c: char, f: impl Fn(Point) -> Point) -> Vec<Stroke> {
    b.glyphs.get(&c).map(|g| g.strokes.iter().map(|s| s.map(&f)).collect()).unwrap_or_default()
}

fn advance_of(b: &FontBuilder, c: char) -> f64 {
    b.glyphs.get(&c).map_or(0.0, |g| g.advance)
}

/// Smallest and largest x of a glyph's strokes.
fn x_range(b: &FontBuilder, c: char) -> (f64, f64) {
    strokes_of(b, c, |p| p)
        .iter()
        .flat_map(|s| s.flatten(2.0))
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| (lo.min(p.x), hi.max(p.x)))
}

/// Glyph `c` from strokes, plus strokes from path source.
fn put(b: &mut FontBuilder, c: char, advance: f64, mut strokes: Vec<Stroke>, src: &str) {
    strokes.extend(b.parse(c, src));
    b.glyphs.insert(c, Glyph::new(advance, strokes));
}

/// `c` is drawn like `from` (accent anchors included) and kerns like it.
fn copy(b: &mut FontBuilder, c: char, from: char) {
    match b.glyphs.get(&from).cloned() {
        Some(g) => {
            b.glyphs.insert(c, g);
            let kb = b.kern_base.get(&from).copied().unwrap_or(from);
            b.kern_base.insert(c, kb);
        }
        None => b.errors.push(format!("copy {c:?}: missing {from:?}")),
    }
}

/// Cyrillic letters made from the letters of the style (D-115), before the accented ones.
fn cyrillic(b: &mut FontBuilder) {
    for (c, from) in [
        ('А', 'A'),
        ('В', 'B'),
        ('Е', 'E'),
        ('К', 'K'),
        ('М', 'M'),
        ('Н', 'H'),
        ('О', 'O'),
        ('Р', 'P'),
        ('С', 'C'),
        ('Т', 'T'),
        ('Х', 'X'),
        ('Ѕ', 'S'),
        ('І', 'I'),
        ('Ј', 'J'),
        ('Ү', 'Y'),
        ('а', 'a'),
        ('е', 'e'),
        ('о', 'o'),
        ('р', 'p'),
        ('с', 'c'),
        ('у', 'y'),
        ('х', 'x'),
        ('ѕ', 's'),
        ('һ', 'h'),
    ] {
        copy(b, c, from);
    }
    // И and Я are N and R mirrored, Ь is P upside down; Б, Ъ, Ы, Љ, Њ are built on Ь.
    let (n, r, p) = (advance_of(b, 'N'), advance_of(b, 'R'), advance_of(b, 'P'));
    let s = strokes_of(b, 'N', |q| Point::new(n - q.x, q.y));
    put(b, 'И', n, s, "");
    let s = strokes_of(b, 'R', |q| Point::new(r - q.x, q.y));
    put(b, 'Я', r, s, "");
    let s = strokes_of(b, 'P', |q| Point::new(q.x, 700.0 - q.y));
    put(b, 'Ь', p, s, "");
    let soft = strokes_of(b, 'Ь', |q| q);
    let mut s: Vec<Stroke> = strokes_of(b, 'E', |q| q).into_iter().skip(1).take(1).collect();
    s.extend(soft.iter().cloned());
    put(b, 'Б', p, s, "");
    let s = strokes_of(b, 'Ь', |q| q + Point::new(100.0, 0.0));
    put(b, 'Ъ', p + 100.0, s, "M 20,700 L 180,700");
    put(b, 'Ы', p + 160.0, soft.clone(), &format!("M {0},700 L {0},0", p + 80.0));
    let bowl: Vec<Stroke> = soft.iter().skip(1).cloned().collect();
    let shift =
        |s: &[Stroke], dx: f64| s.iter().map(|s| s.map(&|q| q + Point::new(dx, 0.0))).collect::<Vec<_>>();
    let mut s = strokes_of(b, 'Л', |q| q);
    s.extend(shift(&bowl, 460.0));
    put(b, 'Љ', p + 460.0, s, "");
    let h = advance_of(b, 'H');
    let mut s = strokes_of(b, 'H', |q| q);
    s.extend(shift(&bowl, h - 160.0));
    put(b, 'Њ', h - 160.0 + p, s, "");
    put(
        b,
        'Ң',
        h + 95.0,
        strokes_of(b, 'H', |q| q),
        &format!("M {0},0 L {1},0 ; M {1},0 L {1},-150", h - 80.0, h + 55.0),
    );
    // Э and Є are C (mirrored) with a bar; Ю is a stem, a bar and a narrower O; Ө and ө are O and o with a bar.
    let c = advance_of(b, 'C');
    let s = strokes_of(b, 'C', |q| Point::new(c - q.x, q.y));
    put(b, 'Э', c, s, "");
    let (lo, hi) = x_range(b, 'Э');
    put(b, 'Э', c, strokes_of(b, 'Э', |q| q), &format!("M {hi},350 L {},350", lo + 0.4 * (hi - lo)));
    let (lo, hi) = x_range(b, 'C');
    put(b, 'Є', c, strokes_of(b, 'C', |q| q), &format!("M {lo},350 L {},350", lo + 0.6 * (hi - lo)));
    let (lo, hi) = x_range(b, 'O');
    let s = strokes_of(b, 'O', |q| Point::new(230.0 + (q.x - lo) * 0.85, q.y));
    put(b, 'Ю', 290.0 + (hi - lo) * 0.85, s, "M 80,700 L 80,0 ; M 80,350 L 230,350");
    for (c, from, y) in [('Ө', 'O', 350.0), ('ө', 'o', 250.0)] {
        let (lo, hi) = x_range(b, from);
        put(b, c, advance_of(b, from), strokes_of(b, from, |q| q), &format!("M {lo},{y} L {hi},{y}"));
    }
    // Ә and ә: e turned round (and grown to capital height).
    let (lo, hi) = x_range(b, 'e');
    let s = strokes_of(b, 'e', |q| Point::new(lo + hi - q.x, 500.0 - q.y));
    put(b, 'ә', advance_of(b, 'e'), s, "");
    let s = strokes_of(b, 'e', |q| Point::new(60.0 + (hi - q.x) * 1.2, (500.0 - q.y) * 1.4));
    put(b, 'Ә', 120.0 + (hi - lo) * 1.2, s, "");
    // Most lowercase letters are small capitals; descenders keep their depth.
    let small =
        |q: Point| Point::new(75.0 + (q.x - 80.0) * 0.8, if q.y > 0.0 { q.y * 5.0 / 7.0 } else { q.y });
    for (c, from) in [
        ('в', 'В'),
        ('г', 'Г'),
        ('д', 'Д'),
        ('ж', 'Ж'),
        ('з', 'З'),
        ('и', 'И'),
        ('к', 'К'),
        ('л', 'Л'),
        ('м', 'М'),
        ('н', 'Н'),
        ('п', 'П'),
        ('т', 'Т'),
        ('ц', 'Ц'),
        ('ч', 'Ч'),
        ('ш', 'Ш'),
        ('щ', 'Щ'),
        ('ъ', 'Ъ'),
        ('ы', 'Ы'),
        ('ь', 'Ь'),
        ('э', 'Э'),
        ('ю', 'Ю'),
        ('я', 'Я'),
        ('є', 'Є'),
        ('љ', 'Љ'),
        ('њ', 'Њ'),
        ('џ', 'Џ'),
        ('ґ', 'Ґ'),
        ('ғ', 'Ғ'),
        ('қ', 'Қ'),
        ('ң', 'Ң'),
    ] {
        let s = strokes_of(b, from, small);
        put(b, c, advance_of(b, from) * 0.8 + 16.0, s, "");
    }
}

/// Accented letters, kerning and the fallback glyph: shared by all built-in styles.
pub(super) fn finish(mut b: FontBuilder) -> StrokeFont {
    b.anchors('ȷ', Some(110.0), None);
    cyrillic(&mut b);

    // ---- accented letters ------------------------------------------------------------
    use Mark::*;
    let composites: &[(char, char, &[Mark])] = &[
        // Turkish
        ('i', 'ı', &[DotAbove]),
        ('j', 'ȷ', &[DotAbove]),
        ('İ', 'I', &[DotAbove]),
        ('Ç', 'C', &[Cedilla]),
        ('ç', 'c', &[Cedilla]),
        ('Ğ', 'G', &[Breve]),
        ('ğ', 'g', &[Breve]),
        ('Ö', 'O', &[Diaeresis]),
        ('ö', 'o', &[Diaeresis]),
        ('Ş', 'S', &[Cedilla]),
        ('ş', 's', &[Cedilla]),
        ('Ü', 'U', &[Diaeresis]),
        ('ü', 'u', &[Diaeresis]),
        // Latin-1
        ('À', 'A', &[Grave]),
        ('Á', 'A', &[Acute]),
        ('Â', 'A', &[Circumflex]),
        ('Ã', 'A', &[Tilde]),
        ('Ä', 'A', &[Diaeresis]),
        ('Å', 'A', &[Ring]),
        ('È', 'E', &[Grave]),
        ('É', 'E', &[Acute]),
        ('Ê', 'E', &[Circumflex]),
        ('Ë', 'E', &[Diaeresis]),
        ('Ì', 'I', &[Grave]),
        ('Í', 'I', &[Acute]),
        ('Î', 'I', &[Circumflex]),
        ('Ï', 'I', &[Diaeresis]),
        ('Ñ', 'N', &[Tilde]),
        ('Ò', 'O', &[Grave]),
        ('Ó', 'O', &[Acute]),
        ('Ô', 'O', &[Circumflex]),
        ('Õ', 'O', &[Tilde]),
        ('Ù', 'U', &[Grave]),
        ('Ú', 'U', &[Acute]),
        ('Û', 'U', &[Circumflex]),
        ('Ý', 'Y', &[Acute]),
        ('à', 'a', &[Grave]),
        ('á', 'a', &[Acute]),
        ('â', 'a', &[Circumflex]),
        ('ã', 'a', &[Tilde]),
        ('ä', 'a', &[Diaeresis]),
        ('å', 'a', &[Ring]),
        ('è', 'e', &[Grave]),
        ('é', 'e', &[Acute]),
        ('ê', 'e', &[Circumflex]),
        ('ë', 'e', &[Diaeresis]),
        ('ì', 'ı', &[Grave]),
        ('í', 'ı', &[Acute]),
        ('î', 'ı', &[Circumflex]),
        ('ï', 'ı', &[Diaeresis]),
        ('ñ', 'n', &[Tilde]),
        ('ò', 'o', &[Grave]),
        ('ó', 'o', &[Acute]),
        ('ô', 'o', &[Circumflex]),
        ('õ', 'o', &[Tilde]),
        ('ù', 'u', &[Grave]),
        ('ú', 'u', &[Acute]),
        ('û', 'u', &[Circumflex]),
        ('ý', 'y', &[Acute]),
        ('ÿ', 'y', &[Diaeresis]),
        ('Ÿ', 'Y', &[Diaeresis]),
        // Latin Extended-A (letters that are a base plus a mark)
        ('Ā', 'A', &[Macron]),
        ('ā', 'a', &[Macron]),
        ('Ă', 'A', &[Breve]),
        ('ă', 'a', &[Breve]),
        ('Ć', 'C', &[Acute]),
        ('ć', 'c', &[Acute]),
        ('Ĉ', 'C', &[Circumflex]),
        ('ĉ', 'c', &[Circumflex]),
        ('Ċ', 'C', &[DotAbove]),
        ('ċ', 'c', &[DotAbove]),
        ('Č', 'C', &[Caron]),
        ('č', 'c', &[Caron]),
        ('Ē', 'E', &[Macron]),
        ('ē', 'e', &[Macron]),
        ('Ĕ', 'E', &[Breve]),
        ('ĕ', 'e', &[Breve]),
        ('Ė', 'E', &[DotAbove]),
        ('ė', 'e', &[DotAbove]),
        ('Ě', 'E', &[Caron]),
        ('ě', 'e', &[Caron]),
        ('Ĝ', 'G', &[Circumflex]),
        ('ĝ', 'g', &[Circumflex]),
        ('Ġ', 'G', &[DotAbove]),
        ('ġ', 'g', &[DotAbove]),
        ('Ĥ', 'H', &[Circumflex]),
        ('Ĩ', 'I', &[Tilde]),
        ('ĩ', 'ı', &[Tilde]),
        ('Ī', 'I', &[Macron]),
        ('ī', 'ı', &[Macron]),
        ('Ĭ', 'I', &[Breve]),
        ('ĭ', 'ı', &[Breve]),
        ('Ĵ', 'J', &[Circumflex]),
        ('ĵ', 'ȷ', &[Circumflex]),
        ('Ń', 'N', &[Acute]),
        ('ń', 'n', &[Acute]),
        ('Ň', 'N', &[Caron]),
        ('ň', 'n', &[Caron]),
        ('Ō', 'O', &[Macron]),
        ('ō', 'o', &[Macron]),
        ('Ŏ', 'O', &[Breve]),
        ('ŏ', 'o', &[Breve]),
        ('Ő', 'O', &[DoubleAcute]),
        ('ő', 'o', &[DoubleAcute]),
        ('Ŕ', 'R', &[Acute]),
        ('ŕ', 'r', &[Acute]),
        ('Ř', 'R', &[Caron]),
        ('ř', 'r', &[Caron]),
        ('Ś', 'S', &[Acute]),
        ('ś', 's', &[Acute]),
        ('Ŝ', 'S', &[Circumflex]),
        ('ŝ', 's', &[Circumflex]),
        ('Š', 'S', &[Caron]),
        ('š', 's', &[Caron]),
        ('Ũ', 'U', &[Tilde]),
        ('ũ', 'u', &[Tilde]),
        ('Ū', 'U', &[Macron]),
        ('ū', 'u', &[Macron]),
        ('Ŭ', 'U', &[Breve]),
        ('ŭ', 'u', &[Breve]),
        ('Ů', 'U', &[Ring]),
        ('ů', 'u', &[Ring]),
        ('Ű', 'U', &[DoubleAcute]),
        ('ű', 'u', &[DoubleAcute]),
        ('Ŵ', 'W', &[Circumflex]),
        ('ŵ', 'w', &[Circumflex]),
        ('Ŷ', 'Y', &[Circumflex]),
        ('ŷ', 'y', &[Circumflex]),
        ('Ź', 'Z', &[Acute]),
        ('ź', 'z', &[Acute]),
        ('Ż', 'Z', &[DotAbove]),
        ('ż', 'z', &[DotAbove]),
        ('Ž', 'Z', &[Caron]),
        ('ž', 'z', &[Caron]),
        // Cyrillic (D-115)
        ('Й', 'И', &[Breve]),
        ('й', 'и', &[Breve]),
        ('Ў', 'У', &[Breve]),
        ('ў', 'у', &[Breve]),
        ('Ѓ', 'Г', &[Acute]),
        ('ѓ', 'г', &[Acute]),
        ('Ќ', 'К', &[Acute]),
        ('ќ', 'к', &[Acute]),
        ('Ѝ', 'И', &[Grave]),
        ('ѝ', 'и', &[Grave]),
    ];
    for &(c, base, marks) in composites {
        b.composite(c, base, marks);
    }
    b.kern_like('ı', 'i');
    b.kern_like('ȷ', 'j');
    for (c, from) in
        [('Ё', 'Ë'), ('ё', 'ë'), ('Ї', 'Ï'), ('ї', 'ï'), ('Ѐ', 'È'), ('ѐ', 'è'), ('і', 'i'), ('ј', 'j')]
    {
        copy(&mut b, c, from);
    }

    // ---- kerning (font units) --------------------------------------------------------
    b.kern("A", "VWY", -60.0);
    b.kern("A", "T", -50.0);
    b.kern("A", "vwy", -30.0);
    b.kern("A", "OQCG", -15.0);
    b.kern("VY", "A", -60.0);
    b.kern("W", "A", -40.0);
    b.kern("T", "A", -50.0);
    b.kern("L", "T", -70.0);
    b.kern("L", "V", -60.0);
    b.kern("L", "W", -40.0);
    b.kern("L", "Y", -70.0);
    b.kern("L", "y", -30.0);
    b.kern("L", "'\"’”", -80.0);
    b.kern("T", "aceogqsu", -70.0);
    b.kern("T", "rmnpwvxyz", -50.0);
    b.kern("T", ".,:;-–", -80.0);
    b.kern("V", "aceoqsu", -50.0);
    b.kern("V", ".,", -80.0);
    b.kern("W", "aceoqsu", -30.0);
    b.kern("W", ".,", -50.0);
    b.kern("Y", "aceogqs", -70.0);
    b.kern("Y", "umnpr", -50.0);
    b.kern("Y", ".,:;-–", -80.0);
    b.kern("F", ".,", -80.0);
    b.kern("F", "A", -40.0);
    b.kern("P", ".,", -90.0);
    b.kern("P", "A", -40.0);
    b.kern("R", "TVWY", -20.0);
    b.kern("K", "Oo", -20.0);
    b.kern("OQD", "AVWXY", -20.0);
    b.kern("r", ".,", -50.0);
    b.kern("vwy", ".,", -40.0);
    b.kern("f", ".,", -30.0);
    b.kern("'\"‘“", "A", -60.0);
    // Cyrillic (Latin-shaped letters kern like their Latin twins)
    b.kern("ГЃҐ", "A", -40.0);
    b.kern("ГЃҐ", "aceoxy", -60.0);
    b.kern("ГЃҐ", "вгджзиклмнптцчшщъыьэюяєљњџ", -40.0);
    b.kern("ГЃҐ", ".,", -80.0);
    b.kern("TГЃҐ", "ДЛЉ", -40.0);
    b.kern("УЎ", "A", -50.0);
    b.kern("УЎ", "aceo", -60.0);
    b.kern("УЎ", ".,", -70.0);

    b.build(560.0, "M 80,0 L 80,700 ; M 80,700 L 480,700 ; M 480,700 L 480,0 ; M 480,0 L 80,0")
}
