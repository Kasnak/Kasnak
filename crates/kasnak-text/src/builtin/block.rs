//! **kasnak-block** — second built-in style: a squared single-line sans with rounded
//! corners (a "techno" / sports look), original work like kasnak-sans.
//!
//! It shares the grid, punctuation, accents, kerning and fallback glyph with kasnak-sans and
//! replaces the letters and digits. Rounds are rounded rectangles (corner radius 140 for
//! capitals, 110 for lowercase, 130 for digits — always comfortably larger than half the
//! reference stroke so the inner rail of a satin column never folds). Letters with
//! diagonals (K M N V W X Y Z k v w x y z), 1 4 7 and most punctuation keep the
//! kasnak-sans shapes.

use super::{FontBuilder, StrokeFont, sans};
use kasnak_core::Point;

/// Capital S (two stacked rounded hooks); the dollar sign is derived from it.
const BLOCK_S: &str = "M 600,700 L 210,700 A 210,560 140,140 90,180 A 210,500 140,140 180,270 L 470,360 \
                       A 470,220 140,140 90,0 A 470,140 140,140 0,-90 L 60,0";

/// Digit 3, also the Cyrillic З.
const BLOCK_3: &str = "M 70,700 L 360,700 A 360,575 130,125 90,0 L 490,485 A 360,485 130,125 0,-90 L 180,360 ; \
                       M 360,360 A 360,230 130,130 90,0 L 490,130 A 360,130 130,130 0,-90 L 70,0";

/// Closed rounded rectangle, starting and ending at the middle of the left side, drawn
/// counter-clockwise (down the left side first).
fn rounded_box(x0: f64, y0: f64, x1: f64, y1: f64, r: f64) -> String {
    let ym = (y0 + y1) / 2.0;
    format!(
        "M {x0},{ym} A {a},{b} {r},{r} 180,270 A {c},{b} {r},{r} 270,360 A {c},{d} {r},{r} 0,90 \
         A {a},{d} {r},{r} 90,180 L {x0},{ym}",
        a = x0 + r,
        b = y0 + r,
        c = x1 - r,
        d = y1 - r,
    )
}

/// Open box (like a squared C): from the top-right `(x1, y1)` round the left side to the
/// bottom-right `(x1, y0)`.
fn open_box(x0: f64, y0: f64, x1: f64, y1: f64, r: f64) -> String {
    format!(
        "M {x1},{y1} L {a},{y1} A {a},{d} {r},{r} 90,180 L {x0},{b} A {a},{b} {r},{r} 180,270 L {x1},{y0}",
        a = x0 + r,
        b = y0 + r,
        d = y1 - r,
    )
}

/// Mirror of [`open_box`]: from `(x0, y0)` round the right side to `(x0, y1)`; goes up
/// when `y1 > y0` and down otherwise.
fn open_box_right(x0: f64, y0: f64, x1: f64, y1: f64, r: f64) -> String {
    let c = x1 - r;
    if y1 > y0 {
        format!(
            "M {x0},{y0} L {c},{y0} A {c},{b} {r},{r} 270,360 L {x1},{d} A {c},{d} {r},{r} 0,90 L {x0},{y1}",
            b = y0 + r,
            d = y1 - r,
        )
    } else {
        format!(
            "M {x0},{y0} L {c},{y0} A {c},{b} {r},{r} 90,0 L {x1},{d} A {c},{d} {r},{r} 0,-90 L {x0},{y1}",
            b = y0 - r,
            d = y1 + r,
        )
    }
}

pub(super) fn build() -> StrokeFont {
    let mut b = FontBuilder::new(sans::METRICS);
    sans::glyphs(&mut b);

    // ---- capitals (corner radius 140) -------------------------------------------------
    b.glyph(
        'A',
        660.0,
        "M 590,0 L 590,560 A 450,560 140,140 0,90 L 210,700 A 210,560 140,140 90,180 L 70,0 ; \
         M 70,280 L 590,280",
    );
    b.glyph(
        'B',
        650.0,
        "M 80,380 L 430,380 A 430,490 110,110 270,360 L 540,590 A 430,590 110,110 0,90 L 80,700 ; \
         M 80,700 L 80,0 ; \
         M 80,0 L 460,0 A 460,130 130,130 270,360 L 590,250 A 460,250 130,130 0,90 L 450,380",
    );
    b.glyph('C', 650.0, &open_box(70.0, 0.0, 590.0, 700.0, 140.0));
    b.glyph('D', 690.0, &format!("M 80,700 L 80,0 ; {}", open_box_right(80.0, 0.0, 610.0, 700.0, 140.0)));
    b.glyph('E', 590.0, "M 80,370 L 440,370 ; M 510,700 L 80,700 ; M 80,700 L 80,0 ; M 80,0 L 520,0");
    b.glyph('F', 560.0, "M 80,370 L 430,370 ; M 500,700 L 80,700 ; M 80,700 L 80,0");
    b.glyph(
        'G',
        690.0,
        "M 590,700 L 210,700 A 210,560 140,140 90,180 L 70,140 A 210,140 140,140 180,270 L 470,0 \
         A 470,140 140,140 270,360 L 610,330 ; M 610,330 L 380,330",
    );
    b.glyph('H', 660.0, "M 80,700 L 80,0 ; M 80,360 L 580,360 ; M 580,700 L 580,0");
    b.glyph(
        'J',
        600.0,
        "M 520,700 L 520,140 A 380,140 140,140 360,270 L 200,0 A 200,140 140,140 270,180 L 60,190",
    );
    b.glyph('L', 540.0, "M 80,700 L 80,0 ; M 80,0 L 500,0");
    b.glyph('O', 700.0, &rounded_box(70.0, 0.0, 630.0, 700.0, 150.0));
    b.glyph(
        'P',
        630.0,
        "M 80,0 L 80,700 ; M 80,700 L 450,700 A 450,580 120,120 90,0 L 570,450 A 450,450 120,120 0,-90 L 80,330",
    );
    b.glyph('Q', 700.0, &format!("{} ; M 450,170 L 660,-60", rounded_box(70.0, 0.0, 630.0, 700.0, 150.0)));
    b.glyph(
        'R',
        640.0,
        "M 80,0 L 80,700 ; M 80,700 L 450,700 A 450,580 120,120 90,0 L 570,450 A 450,450 120,120 0,-90 L 80,330 ; \
         M 380,330 L 590,0",
    );
    b.glyph('S', 670.0, BLOCK_S);
    // Dollar: the block S with stubs ending on its top and bottom bars.
    b.glyph('$', 560.0, "M 280,790 L 280,680");
    b.extend_mapped('$', BLOCK_S, |p| Point::new(70.0 + (p.x - 60.0) * 0.7636, 30.0 + p.y * 0.9286));
    b.extend('$', "M 280,30 L 280,-80");
    b.glyph('T', 600.0, "M 300,0 L 300,700 ; M 40,700 L 560,700");
    b.glyph(
        'U',
        700.0,
        "M 80,700 L 80,140 A 220,140 140,140 180,270 L 480,0 A 480,140 140,140 270,360 L 620,700",
    );

    // ---- lowercase (corner radius 110) ------------------------------------------------
    b.glyph(
        'a',
        550.0,
        "M 70,500 L 370,500 A 370,390 110,110 90,0 L 480,0 ; \
         M 480,280 L 170,280 A 170,180 100,100 90,180 L 70,100 A 170,100 100,100 180,270 L 480,0",
    );
    b.glyph('b', 560.0, &format!("{} ; M 60,740 L 60,0", open_box_right(60.0, 0.0, 500.0, 500.0, 110.0)));
    b.glyph('c', 540.0, &open_box(60.0, 0.0, 490.0, 500.0, 110.0));
    b.glyph('d', 560.0, &format!("{} ; M 500,740 L 500,0", open_box(60.0, 0.0, 500.0, 500.0, 110.0)));
    b.glyph(
        'e',
        550.0,
        "M 60,250 L 500,250 ; M 500,250 L 500,390 A 390,390 110,110 0,90 L 170,500 A 170,390 110,110 90,180 \
         L 60,110 A 170,110 110,110 180,270 L 480,0",
    );
    b.glyph('f', 360.0, "M 140,0 L 140,630 A 250,630 110,110 180,90 L 340,740 ; M 40,500 L 330,500");
    b.glyph(
        'g',
        560.0,
        &format!(
            "{} ; M 500,500 L 500,-110 A 390,-110 110,110 0,-90 L 70,-220",
            open_box(60.0, 0.0, 500.0, 500.0, 110.0)
        ),
    );
    b.glyph('h', 560.0, "M 500,0 L 500,390 A 390,390 110,110 0,90 L 60,500 ; M 60,740 L 60,0");
    b.glyph('ȷ', 190.0, "M 110,500 L 110,-110 A 0,-110 110,110 0,-90 L -40,-220");
    b.glyph(
        'm',
        620.0,
        "M 60,0 L 60,500 ; M 60,500 L 470,500 A 470,410 90,90 90,0 L 560,0 ; M 310,500 L 310,0",
    );
    b.glyph('n', 560.0, "M 60,0 L 60,500 ; M 60,500 L 390,500 A 390,390 110,110 90,0 L 500,0");
    b.glyph('o', 560.0, &rounded_box(60.0, 0.0, 500.0, 500.0, 120.0));
    b.glyph('p', 560.0, &format!("{} ; M 60,500 L 60,-220", open_box_right(60.0, 500.0, 500.0, 0.0, 110.0)));
    b.glyph('q', 560.0, &format!("{} ; M 500,500 L 500,-220", open_box(60.0, 0.0, 500.0, 500.0, 110.0)));
    b.glyph('r', 370.0, "M 60,0 L 60,500 ; M 60,500 L 250,500 A 250,410 90,90 90,20");
    b.glyph(
        's',
        550.0,
        "M 480,500 L 170,500 A 170,400 100,100 90,180 A 170,350 100,100 180,270 L 390,250 \
         A 390,150 100,100 90,0 A 390,100 100,100 0,-90 L 60,0",
    );
    b.glyph('t', 380.0, "M 40,500 L 330,500 ; M 140,650 L 140,110 A 250,110 110,110 180,270 L 330,0");
    b.glyph('u', 560.0, "M 60,500 L 60,110 A 170,110 110,110 180,270 L 500,0 ; M 500,500 L 500,0");

    // ---- digits (tabular 560, corner radius 130) --------------------------------------
    b.glyph('0', 560.0, &rounded_box(70.0, 0.0, 490.0, 700.0, 140.0));
    b.glyph(
        '2',
        560.0,
        "M 70,700 L 360,700 A 360,570 130,130 90,0 L 490,480 A 360,480 130,130 0,-90 L 200,350 \
         A 200,220 130,130 90,180 L 70,0 ; M 70,0 L 490,0",
    );
    b.glyph('3', 560.0, BLOCK_3);
    b.glyph(
        '5',
        560.0,
        "M 490,700 L 70,700 ; M 70,700 L 70,400 ; \
         M 70,400 L 360,400 A 360,270 130,130 90,0 L 490,130 A 360,130 130,130 0,-90 L 70,0",
    );
    b.glyph(
        '6',
        560.0,
        "M 470,700 L 200,700 A 200,570 130,130 90,180 L 70,130 A 200,130 130,130 180,270 L 360,0 \
         A 360,130 130,130 270,360 L 490,270 A 360,270 130,130 0,90 L 70,400",
    );
    b.glyph(
        '8',
        560.0,
        // Top: an arch whose legs end on the corner arcs of the lower box.
        &format!(
            "{} ; M 110,360 L 110,600 A 210,600 100,100 180,90 L 350,700 A 350,600 100,100 90,0 L 450,360",
            rounded_box(70.0, 0.0, 490.0, 380.0, 100.0)
        ),
    );
    b.glyph(
        '9',
        560.0,
        "M 90,0 L 360,0 A 360,130 130,130 270,360 L 490,570 A 360,570 130,130 0,90 L 200,700 \
         A 200,570 130,130 90,180 L 70,430 A 200,430 130,130 180,270 L 490,300",
    );

    // ---- Cyrillic (D-115): squared forms of the letters drawn for kasnak-sans -----------
    b.glyph('Г', 560.0, "M 500,700 L 80,700 ; M 80,700 L 80,0");
    b.glyph(
        'Д',
        695.0,
        "M 40,-150 L 40,0 ; M 40,0 L 655,0 ; M 655,0 L 655,-150 ; M 520,0 L 520,700 ; M 520,700 L 175,700 ; \
         M 175,700 L 175,0",
    );
    b.glyph(
        'Л',
        620.0,
        "M 40,0 A 40,140 140,140 270,360 L 180,700 ; M 180,700 L 540,700 ; M 540,700 L 540,0",
    );
    b.glyph('З', 560.0, BLOCK_3);
    b.glyph('Ч', 600.0, "M 80,700 L 80,440 A 220,440 140,140 180,270 L 520,300 ; M 520,700 L 520,0");
    b.glyph('Ф', 680.0, &format!("{} ; M 340,700 L 340,0", rounded_box(40.0, 130.0, 640.0, 610.0, 130.0)));
    b.glyph(
        'Ћ',
        640.0,
        "M 20,700 L 440,700 ; M 180,700 L 180,0 ; M 180,470 L 450,470 A 450,360 110,110 90,0 L 560,0",
    );
    b.glyph(
        'Ђ',
        640.0,
        "M 20,700 L 440,700 ; M 180,700 L 180,0 ; M 180,470 L 450,470 A 450,360 110,110 90,0 L 560,110 \
         A 450,110 110,110 0,-90 L 380,0",
    );
    b.glyph('Һ', 600.0, "M 80,700 L 80,0 ; M 80,470 L 410,470 A 410,360 110,110 90,0 L 520,0");
    b.glyph(
        'б',
        560.0,
        &format!(
            "{} ; M 60,250 L 60,620 A 180,620 120,120 180,90 L 470,740",
            rounded_box(60.0, 0.0, 500.0, 500.0, 120.0)
        ),
    );
    b.glyph('ф', 600.0, &format!("{} ; M 300,740 L 300,-220", rounded_box(40.0, 0.0, 560.0, 500.0, 120.0)));
    b.glyph(
        'ћ',
        560.0,
        "M 60,740 L 60,0 ; M 0,630 L 230,630 ; M 60,500 L 390,500 A 390,390 110,110 90,0 L 500,0",
    );
    b.glyph(
        'ђ',
        560.0,
        "M 60,740 L 60,0 ; M 0,630 L 230,630 ; M 60,500 L 390,500 A 390,390 110,110 90,0 L 500,-110 \
         A 390,-110 110,110 0,-90 L 280,-220",
    );

    // Derived shapes that must follow the new letters.
    b.glyph('Ø', 700.0, &format!("{} ; M 110,-30 L 590,730", rounded_box(70.0, 0.0, 630.0, 700.0, 150.0)));
    b.glyph('ø', 560.0, &format!("{} ; M 80,-30 L 480,530", rounded_box(60.0, 0.0, 500.0, 500.0, 120.0)));

    sans::finish(b)
}
