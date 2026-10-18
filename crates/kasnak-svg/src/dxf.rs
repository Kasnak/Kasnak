//! DXF R12 (AC1009) ASCII writing for vector export. See `docs/formats/vector.md`.
//!
//! Layout: `HEADER` (`$ACADVER`, `$INSUNITS` = mm, `$MEASUREMENT` = metric, extents),
//! `TABLES` (`LTYPE` CONTINUOUS and one `LAYER` per exported group, coloured with the nearest
//! AutoCAD colour index) and `ENTITIES` with one `POLYLINE` / `VERTEX` / `SEQEND` per subpath
//! (curves flattened to 0.01 mm). Coordinates are millimetres with Y up and the origin at the
//! bottom-left corner of the drawing, so every coordinate is ≥ 0 (what cutter software expects).

use crate::export::{DXF_FLATTEN_TOLERANCE_MM, Group, num};
use kasnak_core::{Rect, Rgb};
use std::collections::HashSet;
use std::fmt::Write as _;

/// One group code / value pair.
fn pair(out: &mut String, code: i32, value: &str) {
    let _ = write!(out, "{code:>3}\n{value}\n");
}

/// Approximate RGB of an AutoCAD colour index (1..=255). Indices 1–9 are the standard
/// colours; 10–249 are 24 hues × 5 brightness levels × full / half saturation; 250–255
/// are greys. The values are an approximation (only used to pick a display colour).
pub(crate) fn aci_rgb(i: u8) -> Rgb {
    match i {
        1 => Rgb::new(255, 0, 0),
        2 => Rgb::new(255, 255, 0),
        3 => Rgb::new(0, 255, 0),
        4 => Rgb::new(0, 255, 255),
        5 => Rgb::new(0, 0, 255),
        6 => Rgb::new(255, 0, 255),
        0 | 7 => Rgb::new(255, 255, 255),
        8 => Rgb::new(128, 128, 128),
        9 => Rgb::new(192, 192, 192),
        250..=255 => {
            let v = [51u8, 91, 132, 173, 214, 255][usize::from(i - 250)];
            Rgb::new(v, v, v)
        }
        _ => {
            let k = usize::from(i - 10);
            let hue = (k / 10) as f64 * 15.0;
            let level = [1.0, 0.65, 0.5, 0.3, 0.15][(k % 10) / 2];
            let sat = if k.is_multiple_of(2) { 1.0 } else { 0.5 };
            hsv(hue, sat, level)
        }
    }
}

fn hsv(h: f64, s: f64, v: f64) -> Rgb {
    let c = v * s;
    let hp = (h / 60.0) % 6.0;
    let x = c * (1.0 - (hp % 2.0 - 1.0).abs());
    let (r, g, b) = match hp as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = v - c;
    let ch = |t: f64| ((t + m) * 255.0).round().clamp(0.0, 255.0) as u8;
    Rgb::new(ch(r), ch(g), ch(b))
}

/// Nearest AutoCAD colour index for a thread colour. Near-black maps to 7 (the foreground
/// colour, drawn black on white backgrounds).
pub(crate) fn nearest_aci(c: Rgb) -> u8 {
    if c.r.max(c.g).max(c.b) < 48 {
        return 7;
    }
    let d = |a: Rgb| {
        let dr = f64::from(a.r) - f64::from(c.r);
        let dg = f64::from(a.g) - f64::from(c.g);
        let db = f64::from(a.b) - f64::from(c.b);
        2.0 * dr * dr + 4.0 * dg * dg + 3.0 * db * db
    };
    (1..=255u8).filter(|&i| i != 7).min_by(|&a, &b| d(aci_rgb(a)).total_cmp(&d(aci_rgb(b)))).unwrap_or(7)
}

/// Layer name: `KEY_NAME` in upper case with only `A–Z 0–9 _ -`, at most 31 characters
/// (the R12 limit), unique among `used`.
fn layer_name(key: &str, name: &str, used: &mut HashSet<String>) -> String {
    let mut s = key.to_ascii_uppercase();
    let mut slug = String::new();
    for c in name.chars() {
        if c.is_ascii_alphanumeric() || c == '-' {
            slug.push(c.to_ascii_uppercase());
        } else if !slug.is_empty() && !slug.ends_with('_') {
            slug.push('_');
        }
    }
    let slug = slug.trim_end_matches('_');
    if !slug.is_empty() {
        s.push('_');
        s.push_str(slug);
    }
    s.truncate(31);
    let base = s.clone();
    let mut n = 1;
    while !used.insert(s.clone()) {
        n += 1;
        let suffix = format!("_{n}");
        s = base.chars().take(31 - suffix.len()).collect::<String>() + &suffix;
    }
    s
}

/// Write the groups as a DXF R12 document. `bounds` = drawing bounds in design mm (Y down).
pub(crate) fn write(groups: &[Group], bounds: Rect) -> String {
    let (w, h) = (bounds.width(), bounds.height());
    let to_dxf = |p: kasnak_core::Point| (p.x - bounds.min.x, bounds.max.y - p.y);
    let mut used = HashSet::new();
    let layers: Vec<(String, u8)> =
        groups.iter().map(|g| (layer_name(&g.key, &g.name, &mut used), nearest_aci(g.color))).collect();

    let mut s = String::new();
    pair(&mut s, 0, "SECTION");
    pair(&mut s, 2, "HEADER");
    pair(&mut s, 9, "$ACADVER");
    pair(&mut s, 1, "AC1009");
    pair(&mut s, 9, "$INSUNITS");
    pair(&mut s, 70, "4");
    pair(&mut s, 9, "$MEASUREMENT");
    pair(&mut s, 70, "1");
    for (var, x, y) in [("$EXTMIN", 0.0, 0.0), ("$EXTMAX", w, h), ("$LIMMIN", 0.0, 0.0), ("$LIMMAX", w, h)] {
        pair(&mut s, 9, var);
        pair(&mut s, 10, &num(x));
        pair(&mut s, 20, &num(y));
        if var.starts_with("$EXT") {
            pair(&mut s, 30, "0");
        }
    }
    pair(&mut s, 0, "ENDSEC");

    pair(&mut s, 0, "SECTION");
    pair(&mut s, 2, "TABLES");
    pair(&mut s, 0, "TABLE");
    pair(&mut s, 2, "LTYPE");
    pair(&mut s, 70, "1");
    pair(&mut s, 0, "LTYPE");
    pair(&mut s, 2, "CONTINUOUS");
    pair(&mut s, 70, "0");
    pair(&mut s, 3, "Solid line");
    pair(&mut s, 72, "65");
    pair(&mut s, 73, "0");
    pair(&mut s, 40, "0");
    pair(&mut s, 0, "ENDTAB");
    pair(&mut s, 0, "TABLE");
    pair(&mut s, 2, "LAYER");
    pair(&mut s, 70, &(layers.len() + 1).to_string());
    for (name, color) in std::iter::once(&("0".to_string(), 7u8)).chain(layers.iter()) {
        pair(&mut s, 0, "LAYER");
        pair(&mut s, 2, name);
        pair(&mut s, 70, "0");
        pair(&mut s, 62, &color.to_string());
        pair(&mut s, 6, "CONTINUOUS");
    }
    pair(&mut s, 0, "ENDTAB");
    pair(&mut s, 0, "ENDSEC");

    pair(&mut s, 0, "SECTION");
    pair(&mut s, 2, "ENTITIES");
    for (g, (layer, _)) in groups.iter().zip(&layers) {
        for item in &g.items {
            for poly in item.path.flatten(DXF_FLATTEN_TOLERANCE_MM) {
                let closed = poly.closed && poly.points.len() >= 3;
                if poly.points.len() < 2 {
                    continue;
                }
                pair(&mut s, 0, "POLYLINE");
                pair(&mut s, 8, layer);
                pair(&mut s, 66, "1");
                pair(&mut s, 10, "0");
                pair(&mut s, 20, "0");
                pair(&mut s, 30, "0");
                pair(&mut s, 70, if closed { "1" } else { "0" });
                for p in &poly.points {
                    let (x, y) = to_dxf(*p);
                    pair(&mut s, 0, "VERTEX");
                    pair(&mut s, 8, layer);
                    pair(&mut s, 10, &num(x));
                    pair(&mut s, 20, &num(y));
                    pair(&mut s, 30, "0");
                }
                pair(&mut s, 0, "SEQEND");
                pair(&mut s, 8, layer);
            }
        }
    }
    pair(&mut s, 0, "ENDSEC");
    pair(&mut s, 0, "EOF");
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aci_colours() {
        assert_eq!(nearest_aci(Rgb::new(255, 0, 0)), 1);
        assert_eq!(nearest_aci(Rgb::new(0, 0, 250)), 5);
        assert_eq!(nearest_aci(Rgb::new(5, 5, 5)), 7);
        assert_eq!(nearest_aci(Rgb::new(255, 255, 255)), 255);
        assert_eq!(aci_rgb(10), Rgb::new(255, 0, 0));
        assert_eq!(aci_rgb(11), Rgb::new(255, 128, 128));
        for i in 1..=255u8 {
            let _ = aci_rgb(i);
        }
    }

    #[test]
    fn layer_names() {
        let mut used = HashSet::new();
        assert_eq!(layer_name("o1", "Leaf left", &mut used), "O1_LEAF_LEFT");
        let long = layer_name("o2", &"x".repeat(80), &mut used);
        assert_eq!(long.len(), 31);
        let again = layer_name("o2", &"x".repeat(80), &mut used);
        assert!(again.ends_with("_2") && again.len() == 31);
    }
}
