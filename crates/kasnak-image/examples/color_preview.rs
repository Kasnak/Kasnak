//! Color-reduction preview review and timing tool (outputs go to `target-image/`, never commit
//! them).
//!
//! ```text
//! cargo run -p kasnak-image --release --example color_preview -- <image>... [options]
//! options: --width MM  --colors N  --detail D  --keep-bg  --chart ID  --crop X,Y,W,H
//!          --brightness B  --contrast C  --sharpen S  --runs N  --sweep  --out DIR
//! ```
//! For every image: `preview_colors` is run `--runs` times (default 10; the first call decodes,
//! later calls reuse the cached intermediate results; `--sweep` changes the contrast by 0.01
//! per run like a slider drag so only the decode and raster caches help), min / median / max times are
//! printed with the palette, and `<name>.colors.png` is written.

use kasnak_image::{AutoDigitizeOptions, CropRect, preview_colors};
use std::path::PathBuf;
use std::time::Instant;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut o = AutoDigitizeOptions::default();
    let mut runs = 10;
    // Change the contrast a little on every run (like a slider drag), so the cached working
    // image cannot be reused.
    let mut sweep = false;
    let mut out_dir =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("target-image").join("preview");
    let mut images = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].clone();
        let mut val = || {
            i += 1;
            args.get(i).cloned().unwrap_or_default()
        };
        match arg.as_str() {
            "--width" => o.width_mm = val().parse().expect("width"),
            "--colors" => o.max_colors = val().parse().expect("colors"),
            "--detail" => o.detail = val().parse().expect("detail"),
            "--keep-bg" => o.remove_background = false,
            "--chart" => o.thread_chart = Some(val()),
            "--brightness" => o.brightness = val().parse().expect("brightness"),
            "--contrast" => o.contrast = val().parse().expect("contrast"),
            "--sharpen" => o.sharpen = val().parse().expect("sharpen"),
            "--crop" => {
                let v: Vec<f64> = val().split(',').map(|x| x.parse().expect("crop number")).collect();
                o.crop = Some(CropRect { x: v[0], y: v[1], width: v[2], height: v[3] });
            }
            "--runs" => runs = val().parse().expect("runs"),
            "--sweep" => sweep = true,
            "--out" => out_dir = PathBuf::from(val()),
            path => images.push(path.to_string()),
        }
        i += 1;
    }
    std::fs::create_dir_all(&out_dir).expect("output dir");
    for path in images {
        let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("read {path}: {e}"));
        let mut times = Vec::new();
        let mut last = None;
        for k in 0..runs.max(1) {
            let mut o = o.clone();
            if sweep {
                o.contrast += 0.01 * k as f64;
            }
            let t = Instant::now();
            let r = preview_colors(&bytes, &o);
            times.push(t.elapsed().as_secs_f64() * 1000.0);
            last = Some(r);
        }
        let first = times[0];
        let mut warm = times[1..].to_vec();
        warm.sort_by(f64::total_cmp);
        let stem =
            PathBuf::from(&path).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        match last.expect("one run") {
            Ok(p) => {
                print!("{stem}: {}x{} px, first {first:.1} ms", p.width_px, p.height_px);
                if !warm.is_empty() {
                    print!(
                        ", warm min {:.1} / median {:.1} / max {:.1} ms",
                        warm[0],
                        warm[warm.len() / 2],
                        warm[warm.len() - 1]
                    );
                }
                println!(", png {} KB", p.png.len() / 1024);
                println!("   palette {:?}", p.palette);
                if !p.thread_names.is_empty() {
                    println!("   threads {:?}", p.thread_names);
                }
                std::fs::write(out_dir.join(format!("{stem}.colors.png")), &p.png).expect("write png");
            }
            Err(e) => println!("{stem}: error {e} (first {first:.1} ms)"),
        }
    }
    println!("output: {}", out_dir.display());
}
