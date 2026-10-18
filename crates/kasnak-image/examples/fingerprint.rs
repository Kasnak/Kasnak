//! Regression fingerprints of the digitizer output (developer tool, outputs never committed).
//!
//! Prints one line per image and option set: object / thread counts and an FNV-1a hash of
//! the full-precision JSON of the objects (ids removed) and threads. Run it before and after a
//! change to prove the output is unchanged (for example on private test images that must not
//! be added to the repository).
//!
//! ```text
//! cargo run -p kasnak-image --release --example fingerprint -- <image>... [--click X,Y ...]
//! ```
//! Every image is digitized with a fixed list of option sets (defaults, 12 colors at detail 1,
//! contours, logo / photo styles, kept background) and, for every `--click X,Y`, with
//! `digitize_region` at that pixel (0.1 mm per pixel; defaults and contour).

use kasnak_core::{Object, Thread};
use kasnak_image::{AutoDigitizeOptions, DigitizeStyle, auto_digitize, digitize_region};
use std::time::Instant;

fn fnv(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

fn fingerprint(objects: &[Object], threads: &[Thread]) -> u64 {
    let v: Vec<serde_json::Value> = objects
        .iter()
        .map(|o| {
            let mut j = serde_json::to_value(o).expect("object json");
            j.as_object_mut().expect("object").remove("id");
            j
        })
        .collect();
    let mut s = serde_json::to_string(&v).expect("json");
    s.push_str(&serde_json::to_string(threads).expect("json"));
    fnv(s.as_bytes())
}

fn option_sets() -> Vec<(&'static str, AutoDigitizeOptions)> {
    let d = AutoDigitizeOptions::default;
    vec![
        ("default", d()),
        ("w96.5 c12 d1", AutoDigitizeOptions { width_mm: 96.5, max_colors: 12, detail: 1.0, ..d() }),
        ("w92.5 c0", AutoDigitizeOptions { width_mm: 92.5, max_colors: 0, ..d() }),
        ("w70 outlines d0", AutoDigitizeOptions { width_mm: 70.0, outlines: true, detail: 0.0, ..d() }),
        ("logo c4", AutoDigitizeOptions { style: DigitizeStyle::Logo, max_colors: 4, ..d() }),
        (
            "photo keep-bg",
            AutoDigitizeOptions { style: DigitizeStyle::Photo, remove_background: false, ..d() },
        ),
    ]
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut images: Vec<String> = Vec::new();
    let mut clicks: Vec<(u32, u32)> = Vec::new();
    let mut i = 0;
    while i < args.len() {
        if args[i] == "--click" {
            i += 1;
            let (x, y) = args[i].split_once(',').expect("--click X,Y");
            clicks.push((x.parse().expect("x"), y.parse().expect("y")));
        } else {
            images.push(args[i].clone());
        }
        i += 1;
    }
    for path in images {
        let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("read {path}: {e}"));
        let name = std::path::Path::new(&path).file_name().map(|n| n.to_string_lossy().into_owned());
        let name = name.unwrap_or_default();
        for (label, o) in option_sets() {
            let t = Instant::now();
            let line = match auto_digitize(&bytes, &o) {
                Ok((objects, threads)) => format!(
                    "{} objects {} threads {:016x}",
                    objects.len(),
                    threads.len(),
                    fingerprint(&objects, &threads)
                ),
                Err(e) => format!("error {e}"),
            };
            println!("{name} | auto {label} | {line} | {:.0} ms", t.elapsed().as_secs_f64() * 1000.0);
        }
        for &c in &clicks {
            for (label, o) in [
                ("default", AutoDigitizeOptions::default()),
                ("outlines d1", AutoDigitizeOptions { outlines: true, detail: 1.0, ..Default::default() }),
            ] {
                let t = Instant::now();
                let line = match digitize_region(&bytes, c, 0.1, &o, 0.0) {
                    Ok((objects, threads)) => format!(
                        "{} objects {} threads {:016x}",
                        objects.len(),
                        threads.len(),
                        fingerprint(&objects, &threads)
                    ),
                    Err(e) => format!("error {e}"),
                };
                println!(
                    "{name} | region {},{} {label} | {line} | {:.0} ms",
                    c.0,
                    c.1,
                    t.elapsed().as_secs_f64() * 1000.0
                );
            }
        }
    }
}
