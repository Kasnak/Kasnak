//! Developer tool: inspect a machine embroidery file.
//!
//! ```text
//! cargo run -p kasnak-formats --example inspect -- design.vp3 [--png preview.png]
//! ```
//!
//! Prints the detected format, counts, bounds and threads. With `--png`, renders the stitches
//! (thread colors; jumps in light grey) and, for PES/PEC, the stored 48×38 thumbnails below
//! the design. The PNG encoder is a minimal uncompressed one (stored deflate blocks).

use kasnak_core::{CmdKind, StitchPattern};
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(path) = args.first() else {
        eprintln!("usage: inspect <file> [--png out.png]");
        return ExitCode::FAILURE;
    };
    let png = args.iter().position(|a| a == "--png").and_then(|i| args.get(i + 1));
    // Import options (IO-07): --lenient, --merge, --min-stitch <mm>, --chart <built-in id>.
    let options = kasnak_formats::MachineImportOptions {
        min_stitch: args
            .iter()
            .position(|a| a == "--min-stitch")
            .and_then(|i| args.get(i + 1))
            .and_then(|v| v.parse().ok())
            .unwrap_or(0.0),
        merge_same_color: args.iter().any(|a| a == "--merge"),
        thread_chart: args.iter().position(|a| a == "--chart").and_then(|i| args.get(i + 1)).cloned(),
        lenient: args.iter().any(|a| a == "--lenient"),
    };
    let chart = options.thread_chart.as_deref().and_then(|id| kasnak_threads::find_chart(id, &[]));
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("{path}: {e}");
            return ExitCode::FAILURE;
        }
    };
    let started = std::time::Instant::now();
    let imported = match kasnak_formats::read_any_with_options(&bytes, Some(path), &options, chart.as_ref()) {
        Ok(r) => r,
        Err(e) => {
            match kasnak_formats::unsupported_format(&bytes, Some(path)) {
                Some(u) => eprintln!("{path}: {}", u.reason),
                None => eprintln!("{path}: {e}"),
            }
            return ExitCode::FAILURE;
        }
    };
    let elapsed = started.elapsed();
    let (format, p) = (imported.format, imported.pattern);
    let b = p.bounds();
    println!(
        "format      {} ({} bytes, read in {:.2} ms)",
        format.display_name(),
        bytes.len(),
        elapsed.as_secs_f64() * 1e3
    );
    let r = &imported.report;
    if r.removed_stitches + r.merged_blocks + r.mapped_threads > 0 {
        println!(
            "options     removed {} short stitches, merged {} blocks, mapped {} threads (max ΔE00 {:.2})",
            r.removed_stitches, r.merged_blocks, r.mapped_threads, r.max_delta_e
        );
    }
    for w in &r.warnings {
        println!("warning     {w}");
    }
    println!("name        {:?}", p.name);
    println!(
        "commands    {} (stitches {}, jumps {}, trims {}, color changes {}, stops {})",
        p.commands.len(),
        p.stitch_count(),
        p.jump_count(),
        p.trim_count(),
        p.color_change_count(),
        p.stop_count()
    );
    println!("bounds      x {:.1} .. {:.1} mm, y {:.1} .. {:.1} mm", b.min.x, b.max.x, b.min.y, b.max.y);
    for (i, t) in p.threads.iter().enumerate() {
        println!(
            "thread {i:<3} {} {:?} brand={:?} code={:?}",
            t.color.to_hex(),
            t.name,
            t.brand.as_deref().unwrap_or(""),
            t.code.as_deref().unwrap_or("")
        );
    }
    if let Some(out) = png {
        let thumbs = if format == kasnak_formats::Format::Pes {
            kasnak_formats::pec_thumbnails(&bytes).unwrap_or_default()
        } else {
            Vec::new()
        };
        let img = render(&p, &thumbs);
        if let Err(e) = std::fs::write(out, img) {
            eprintln!("{out}: {e}");
            return ExitCode::FAILURE;
        }
        println!("wrote       {out}");
    }
    ExitCode::SUCCESS
}

const W: usize = 640;
const DESIGN_H: usize = 640;

fn render(p: &StitchPattern, thumbs: &[Vec<Vec<bool>>]) -> Vec<u8> {
    let thumb_scale = 3;
    let thumb_rows = if thumbs.is_empty() { 0 } else { (thumbs.len() * (48 * thumb_scale + 8)).div_ceil(W) };
    let h = DESIGN_H + thumb_rows * (38 * thumb_scale + 8);
    let mut px = vec![255u8; W * h * 3];
    let b = p.bounds();
    let (bw, bh) = ((b.max.x - b.min.x).max(1.0), (b.max.y - b.min.y).max(1.0));
    let scale = ((W - 40) as f64 / bw).min((DESIGN_H - 40) as f64 / bh);
    let map = |x: f64, y: f64| {
        (
            (20.0 + (x - b.min.x) * scale + ((W - 40) as f64 - bw * scale) / 2.0) as i64,
            (20.0 + (y - b.min.y) * scale + ((DESIGN_H - 40) as f64 - bh * scale) / 2.0) as i64,
        )
    };
    let set = |px: &mut Vec<u8>, x: i64, y: i64, c: [u8; 3]| {
        if x >= 0 && y >= 0 && (x as usize) < W && (y as usize) < h {
            let i = (y as usize * W + x as usize) * 3;
            px[i..i + 3].copy_from_slice(&c);
        }
    };
    let mut thread = 0usize;
    let mut prev: Option<(f64, f64)> = None;
    for c in &p.commands {
        match c.kind {
            CmdKind::ColorChange => thread += 1,
            CmdKind::Stitch | CmdKind::Jump => {
                if let Some(a) = prev {
                    let color = if c.kind == CmdKind::Jump {
                        [210, 210, 210]
                    } else {
                        let t = p.threads.get(thread).map(|t| t.color).unwrap_or_default();
                        [t.r, t.g, t.b]
                    };
                    let (x0, y0) = map(a.0, a.1);
                    let (x1, y1) = map(c.x, c.y);
                    let n = (x1 - x0).abs().max((y1 - y0).abs()).max(1);
                    for i in 0..=n {
                        set(&mut px, x0 + (x1 - x0) * i / n, y0 + (y1 - y0) * i / n, color);
                    }
                }
                prev = Some((c.x, c.y));
            }
            _ => {}
        }
    }
    let (mut tx, mut ty) = (8usize, DESIGN_H);
    for t in thumbs {
        if tx + 48 * thumb_scale > W {
            tx = 8;
            ty += 38 * thumb_scale + 8;
        }
        for (y, row) in t.iter().enumerate() {
            for (x, on) in row.iter().enumerate() {
                let c = if *on { [0, 0, 0] } else { [235, 235, 245] };
                for dy in 0..thumb_scale {
                    for dx in 0..thumb_scale {
                        set(
                            &mut px,
                            (tx + x * thumb_scale + dx) as i64,
                            (ty + y * thumb_scale + dy) as i64,
                            c,
                        );
                    }
                }
            }
        }
        tx += 48 * thumb_scale + 8;
    }
    png(W, h, &px)
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
        }
    }
    !crc
}

fn png(w: usize, h: usize, rgb: &[u8]) -> Vec<u8> {
    // Raw scanlines with filter byte 0.
    let mut raw = Vec::with_capacity(h * (w * 3 + 1));
    for y in 0..h {
        raw.push(0);
        raw.extend_from_slice(&rgb[y * w * 3..(y + 1) * w * 3]);
    }
    // zlib stream with stored (uncompressed) deflate blocks.
    let mut z = vec![0x78, 0x01];
    for (i, chunk) in raw.chunks(65_535).enumerate() {
        let last = (i + 1) * 65_535 >= raw.len();
        z.push(last as u8);
        z.extend_from_slice(&(chunk.len() as u16).to_le_bytes());
        z.extend_from_slice(&(!(chunk.len() as u16)).to_le_bytes());
        z.extend_from_slice(chunk);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for &x in &raw {
        a = (a + x as u32) % 65_521;
        b = (b + a) % 65_521;
    }
    z.extend_from_slice(&((b << 16) | a).to_be_bytes());

    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut chunk = |kind: &[u8], data: &[u8]| {
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        let mut c = kind.to_vec();
        c.extend_from_slice(data);
        out.extend_from_slice(&c);
        out.extend_from_slice(&crc32(&c).to_be_bytes());
    };
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&(w as u32).to_be_bytes());
    ihdr.extend_from_slice(&(h as u32).to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
    chunk(b"IHDR", &ihdr);
    chunk(b"IDAT", &z);
    chunk(b"IEND", &[]);
    out
}
