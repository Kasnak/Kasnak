//! Developer tool: how Kasnak colors map onto the fixed PEC / JEF palettes with plain CIEDE2000
//! versus the palette metric used by the writers (`cargo run -p kasnak-threads --example
//! palette_map`). Rows where the two disagree are marked with `*`.

use kasnak_core::Rgb;
use kasnak_threads::*;

fn main() {
    let pec = pec_palette();
    let pec = &pec[..PEC_MATCHABLE];
    let jef = jef_palette();
    let mut colors: Vec<(String, Rgb)> = Vec::new();
    for t in kasnak_core::defaults::default_palette().into_iter().chain(extended_palette()) {
        colors.push((t.name.clone(), t.color));
    }
    println!("{:<14} {:<8} | PEC: ΔE00 → palette metric        | JEF: ΔE00 → palette metric", "color", "hex");
    for (name, c) in colors {
        let p0 = &pec[nearest_thread(c, pec).unwrap()].name;
        let p1 = &pec[nearest_palette_thread(c, pec).unwrap()].name;
        let j0 = &jef[nearest_thread(c, &jef).unwrap()].name;
        let j1 = &jef[nearest_palette_thread(c, &jef).unwrap()].name;
        let mark = |a: &str, b: &str| if a == b { ' ' } else { '*' };
        println!(
            "{name:<14} {} | {p0:<16} {} {p1:<16} | {j0:<14} {} {j1:<14}",
            c.to_hex(),
            mark(p0, p1),
            mark(j0, j1)
        );
    }
}
