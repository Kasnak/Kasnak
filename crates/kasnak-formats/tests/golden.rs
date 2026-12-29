//! Golden checks of header fields and file structure, plus format detection.

mod common;

use common::*;
use kasnak_core::{CmdKind, StitchPattern};
use kasnak_formats::{Format, Timestamp, WriteOptions, detect, write, write_with_options};

fn design() -> StitchPattern {
    use CmdKind::*;
    let c = |k, x, y| cmd(k, x, y);
    StitchPattern {
        commands: vec![
            c(Jump, -10.0, -5.0),
            c(Stitch, -10.0, -5.0),
            c(Stitch, 10.0, -5.0),
            c(Stitch, 10.0, 5.0),
            c(Trim, 10.0, 5.0),
            c(ColorChange, 10.0, 5.0),
            c(Jump, -10.0, 5.0),
            c(Stitch, -10.0, 5.0),
            c(Stitch, -10.0, 7.5),
            c(End, -10.0, 7.5),
        ],
        threads: test_threads(2),
        name: "golden".into(),
    }
}

fn u16le(b: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([b[o], b[o + 1]])
}
fn u32le(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}
fn u32be(b: &[u8], o: usize) -> u32 {
    u32::from_be_bytes(b[o..o + 4].try_into().unwrap())
}
fn i32be(b: &[u8], o: usize) -> i32 {
    i32::from_be_bytes(b[o..o + 4].try_into().unwrap())
}
fn i32le(b: &[u8], o: usize) -> i32 {
    i32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}

#[test]
fn dst_header_layout() {
    let b = write(Format::Dst, &design(), &machine_for(Format::Dst)).unwrap();
    let h = std::str::from_utf8(&b[..124]).unwrap();
    let expected = [
        "LA:golden          \r",
        "ST:     13\r",
        "CO:  1\r",
        "+X:  102\r", // the 3 trim jumps wiggle 0.2 mm right of the last stitch
        "-X:  100\r",
        "+Y:   50\r",
        "-Y:   75\r",
        "AX:-  100\r",
        "AY:-   75\r",
        "MX:+    0\r",
        "MY:+    0\r",
        "PD:******\r",
    ]
    .concat();
    assert_eq!(h, expected);
    assert_eq!(b[124], 0x1A);
    assert!(b[125..512].iter().all(|&c| c == b' '));
    // Records: jump, stitch, 2 stitches (20 mm split), stitch, 3 trim jumps, color change,
    // 2 jumps (20 mm), stitch, stitch = 13, counted in ST without the END record.
    assert_eq!((b.len() - 512) % 3, 0);
    let records = (b.len() - 512) / 3 - 1;
    let st: usize = h[23..30].trim().parse().unwrap();
    assert_eq!(st, records);
    assert_eq!(&b[b.len() - 3..], &[0x00, 0x00, 0xF3]);
}

#[test]
fn pes_magic_pec_offset_and_pec_header() {
    let p = design();
    let b = write(Format::Pes, &p, &machine_for(Format::Pes)).unwrap();
    assert_eq!(&b[..8], b"#PES0001");
    let pec = u32le(&b, 8) as usize;
    assert_eq!(pec, 22);
    assert_eq!(&b[12..22], &[0; 10]); // hoop 100×100, no PES objects
    assert_eq!(&b[pec..pec + 3], b"LA:");
    assert_eq!(&b[pec + 3..pec + 19], b"golden          ");
    assert_eq!(b[pec + 19], 0x0D);
    assert_eq!(&b[pec + 32..pec + 36], &[0xFF, 0x00, 0x06, 0x26]);
    assert_eq!(b[pec + 48], 1); // two colors
    assert_eq!(&b[pec + 49..pec + 51], &[5, 2]); // PEC "Red", "Blue"
    assert!(b[pec + 51..pec + 512].iter().all(|&c| c == b' '));
    let s2 = pec + 512;
    assert_eq!(&b[s2..s2 + 2], &[0, 0]);
    let goff = u32::from_le_bytes([b[s2 + 2], b[s2 + 3], b[s2 + 4], 0]) as usize;
    assert_eq!(&b[s2 + 5..s2 + 8], &[0x31, 0xFF, 0xF0]);
    assert_eq!(u16le(&b, s2 + 8), 200); // width 20 mm
    assert_eq!(u16le(&b, s2 + 10), 125); // height 12.5 mm
    assert_eq!(u16le(&b, s2 + 12), 0x01E0);
    assert_eq!(u16le(&b, s2 + 14), 0x01B0);
    assert_eq!(&b[s2 + 16..s2 + 20], &[0x90, 100, 0x90, 50]); // start offset from top-left
    // Stitch data ends with FF right before the graphics; 3 thumbnails of 228 bytes.
    assert_eq!(b[s2 + goff - 1], 0xFF);
    assert_eq!(b.len(), s2 + goff + 3 * 228);
    // First record: a long-form jump with the jump flag (0x10) on X and Y.
    assert_eq!(b[s2 + 20] & 0xF0, 0x90);
}

#[test]
fn vp3_magic_and_nested_lengths() {
    let p = design();
    let b = write(Format::Vp3, &p, &machine_for(Format::Vp3)).unwrap();
    assert_eq!(&b[..6], b"%vsm%\0");
    let prod_len = u16::from_be_bytes([b[6], b[7]]) as usize;
    let producer: Vec<u16> = b[8..8 + prod_len].chunks(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect();
    assert!(String::from_utf16(&producer).unwrap().starts_with("Produced by"));
    let s = 8 + prod_len;
    assert_eq!(&b[s..s + 3], &[0, 2, 0]);
    assert_eq!(u32be(&b, s + 3) as usize, b.len() - (s + 7)); // summary runs to EOF
    let mut o = s + 7;
    assert_eq!(&b[o..o + 2], &[0, 0]); // empty settings string
    o += 2;
    // Extents (µm, Y up): right, top, left, bottom.
    assert_eq!(
        [i32be(&b, o), i32be(&b, o + 4), i32be(&b, o + 8), i32be(&b, o + 12)],
        [10_000, 5_000, -10_000, -7_500]
    );
    o += 16;
    assert_eq!(u32be(&b, o), 6); // stitches (the 20 mm stitch is split in two)
    assert_eq!(u16::from_be_bytes([b[o + 4], b[o + 5]]), 2); // colors
    assert_eq!(b[o + 6], 0x0C);
    o += 9;
    assert_eq!(&b[o..o + 3], &[0, 3, 0]);
    assert_eq!(u32be(&b, o + 3) as usize, b.len() - (o + 7));
    o += 7;
    // Design centre (µm, Y up) = right − w/2, top − h/2 with halves rounded down in 0.1 mm.
    assert_eq!([i32be(&b, o), i32be(&b, o + 4)], [0, -1_200]);
    o += 8 + 3;
    let half: Vec<i32> = (0..6).map(|i| i32be(&b, o + 4 * i)).collect();
    assert_eq!(half, [-10_000, 10_000, -6_200, 6_200, 20_000, 12_500]);
    let xxpp = b.windows(4).position(|w| w == b"xxPP").unwrap();
    assert_eq!(&b[xxpp + 4..xxpp + 6], &[1, 0]);
    // Walk the thread blocks via their lengths: they must tile the rest of the file exactly.
    let mut at = b.windows(3).position(|w| w == [0, 5, 0]).unwrap();
    let mut blocks = 0;
    let mut runs: Vec<Vec<u8>> = Vec::new();
    let mut chain: Option<(i32, i32)> = None;
    while at < b.len() {
        assert_eq!(&b[at..at + 3], &[0, 5, 0]);
        let len = u32be(&b, at + 3) as usize;
        // Start position relative to the centre (µm, Y up).
        let (sx, sy) = (i32be(&b, at + 7), i32be(&b, at + 11));
        if blocks == 0 {
            assert_eq!((sx, sy), (-10_000, 5_000 + 1_200)); // first stitch
        }
        // Blocks are chained: each starts where the previous one ended (start + displacement).
        if let Some(expected) = chain {
            assert_eq!((sx, sy), expected, "block {blocks} start");
        }
        // Skip the thread description to the displacement and the stitch run.
        let mut q = at + 15 + 1 + 6 + 3;
        for _ in 0..3 {
            q += 2 + u16::from_be_bytes([b[q], b[q + 1]]) as usize;
        }
        let (dx, dy) = (i32be(&b, q), i32be(&b, q + 4));
        chain = Some((sx + dx, sy + dy));
        assert_eq!(&b[q + 8..q + 11], &[0, 1, 0]);
        let run_len = u32be(&b, q + 11) as usize;
        assert_eq!(&b[q + 15..q + 18], &[0x0A, 0xF6, 0x00]);
        runs.push(b[q + 18..q + 15 + run_len].to_vec());
        assert_eq!(b[at + 15], 1); // one color in the thread
        assert_eq!(b[at + 7 + len - 1], 0); // block ends with 00
        at += 7 + len;
        blocks += 1;
    }
    assert_eq!(at, b.len());
    assert_eq!(blocks, 2);
    // The trim before the color change is a thread cut 80 03 at the end of block 0; nothing is
    // appended after the last stitch (as in files from other software).
    assert_eq!(&runs[0][runs[0].len() - 2..], &[0x80, 0x03]);
    assert_eq!(&runs[1][runs[1].len() - 2..], &[0x00, 0x19]); // last stitch +2.5 mm (Y down)
    // Block 1 begins with the 20 mm travel as long moves (split at max_jump 12.7 mm).
    assert_eq!(&runs[1][..2], &[0x80, 0x01]);
}

#[test]
fn jef_header_fields() {
    let p = design();
    let opts = WriteOptions {
        timestamp: Some(Timestamp { year: 2026, month: 10, day: 17, hour: 12, minute: 30, second: 5 }),
        ..Default::default()
    };
    let b = write_with_options(Format::Jef, &p, &machine_for(Format::Jef), &opts).unwrap();
    let n = 2;
    assert_eq!(u32le(&b, 0) as usize, 0x74 + 8 * n);
    assert_eq!(u32le(&b, 4), 0x14);
    assert_eq!(&b[8..22], b"20261017123005");
    assert_eq!(u32le(&b, 0x18) as usize, n);
    assert_eq!(u32le(&b, 0x1C) as usize, (b.len() - (0x74 + 8 * n)) / 2);
    assert_eq!(u32le(&b, 0x20), 1); // fits the 50×50 hoop
    // Extents from the centre: left, top, right, bottom (0.1 mm).
    assert_eq!([i32le(&b, 0x24), i32le(&b, 0x28), i32le(&b, 0x2C), i32le(&b, 0x30)], [100, 50, 100, 75]);
    // 110×110 hoop edge distances.
    assert_eq!([i32le(&b, 0x34), i32le(&b, 0x38), i32le(&b, 0x3C), i32le(&b, 0x40)], [450, 500, 450, 475]);
    // Palette indices: CIEDE2000-nearest Janome entries.
    let pal = kasnak_threads::jef_palette();
    let idx =
        |t: &kasnak_core::Thread| kasnak_threads::nearest_palette_thread(t.color, &pal).unwrap() as u32 + 1;
    assert_eq!([u32le(&b, 0x74), u32le(&b, 0x78)], [idx(&p.threads[0]), idx(&p.threads[1])]);
    assert_eq!([u32le(&b, 0x7C), u32le(&b, 0x80)], [0x0D, 0x0D]);
    assert_eq!(&b[b.len() - 2..], &[0x80, 0x10]);
    // Trim = zero-length jump.
    assert!(b.windows(4).any(|w| w == [0x80, 0x02, 0x00, 0x00]));
}

#[test]
fn exp_structure() {
    let b = write(Format::Exp, &design(), &machine_for(Format::Exp)).unwrap();
    assert_eq!(b.len() % 2, 0);
    // First record: jump 80 04 to (-10, -5) mm in 0.1 mm, Y up → (-100, +50).
    assert_eq!(&b[..4], &[0x80, 0x04, (-100i8) as u8, 50]);
    assert!(b.windows(4).any(|w| w == [0x80, 0x01, 0x00, 0x00]));
    assert!(!b.windows(2).any(|w| w == [0x80, 0x80]), "no ambiguous 80 80 written");
}

#[test]
fn detection_by_magic_extension_and_heuristic() {
    let p = design();
    for f in writable() {
        let b = write(f, &p, &machine_for(f)).unwrap();
        assert_eq!(detect(&b, None), Some(f), "{f:?} by content");
        assert_eq!(detect(&b, Some("whatever.bin")), Some(f), "{f:?} with unknown extension");
        if !matches!(f, Format::Exp | Format::Tap) {
            // Magic beats a wrong extension (EXP and TAP have no magic: their extension wins).
            assert_eq!(detect(&b, Some("x.exp")), Some(f));
        }
    }
    assert_eq!(detect(b"", None), None);
    assert_eq!(detect(b"hello world, not embroidery!", None), None);
    assert_eq!(detect(b"garbage", Some("design.JEF")), Some(Format::Jef));
    for name in ["letter.dst", "letter.exp", "letter.tap"] {
        assert_eq!(detect("Dear Ada,\r\nthe roses are lovely. Gül\n".as_bytes(), Some(name)), None, "{name}");
        assert_eq!(detect(b"PK\x03\x04\x14\0\0\0", Some(name)), None, "a .kas named {name}");
    }
    assert_eq!(detect(b"garbage", Some("design.pec")), Some(Format::Pes));
    assert_eq!(detect(&[0u8; 100], None), None);
}

#[test]
fn exp_heuristic_never_claims_other_file_types() {
    let exp = write(Format::Exp, &design(), &machine_for(Format::Exp)).unwrap();
    assert_eq!(detect(&exp, None), Some(Format::Exp));
    // The same bytes under an image / document name are not treated as embroidery.
    for name in ["photo.png", "logo.SVG", "x.kas", "notes.txt", "pic.jpeg"] {
        assert_eq!(detect(&exp, Some(name)), None, "{name}");
    }
    // Random binary data is not EXP.
    let mut rng = Rng::new(9);
    let mut hits = 0;
    for _ in 0..2000 {
        let n = (200 + rng.below(4000) as usize) & !1;
        let buf: Vec<u8> = (0..n).map(|_| rng.byte()).collect();
        if detect(&buf, None).is_some() {
            hits += 1;
        }
    }
    assert_eq!(hits, 0);
}
