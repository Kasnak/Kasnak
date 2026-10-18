//! Hostile-input tests: every reader is fed truncated files, mutated files and random byte
//! buffers (deterministic seeds). Each read must return `Err` or a well-formed pattern —
//! never panic, hang or allocate without bound.

mod common;

use common::*;
use kasnak_core::{CmdKind, StitchPattern};
use kasnak_formats::{Format, detect, read};
use std::time::Instant;

fn check(format: Format, bytes: &[u8]) {
    let _ = detect(bytes, None);
    let _ = detect(bytes, Some(format.extension()));
    if let Ok(p) = read(format, bytes) {
        well_formed(&p);
    }
}

fn well_formed(p: &StitchPattern) {
    assert!(p.commands.iter().all(|c| c.x.is_finite() && c.y.is_finite()));
    assert_eq!(p.commands.last().map(|c| c.kind), Some(CmdKind::End));
    if p.commands.iter().any(|c| c.is_move()) {
        assert_eq!(p.threads.len(), p.color_change_count() + 1);
    }
}

fn samples(format: Format) -> Vec<Vec<u8>> {
    (0..4)
        .map(|seed| test_file(format, &random_design(seed + 500, 30.0, true)))
        .chain(std::iter::once(test_file(format, &StitchPattern::default())))
        .collect()
}

#[test]
fn truncated_files_never_panic() {
    for format in Format::ALL {
        for file in samples(format) {
            let step = (file.len() / 1500).max(1);
            for n in (0..file.len()).step_by(step) {
                check(format, &file[..n]);
            }
            // Every prefix near the structural boundaries (headers).
            for n in 0..file.len().min(700) {
                check(format, &file[..n]);
            }
        }
    }
}

#[test]
fn mutated_files_never_panic() {
    let started = Instant::now();
    let mut rng = Rng::new(0xC0FFEE);
    for format in Format::ALL {
        let files = samples(format);
        for i in 0..4000 {
            let mut f = files[i % files.len()].clone();
            if f.is_empty() {
                continue;
            }
            match rng.below(5) {
                // Random byte replacements.
                0 | 1 => {
                    for _ in 0..1 + rng.below(8) {
                        let at = rng.below(f.len() as u64) as usize;
                        f[at] = rng.byte();
                    }
                }
                // Bit flips concentrated in the header region.
                2 => {
                    for _ in 0..1 + rng.below(4) {
                        let at = rng.below(f.len().min(600) as u64) as usize;
                        f[at] ^= 1 << rng.below(8);
                    }
                }
                // Huge length / offset / count fields.
                3 => {
                    let at = rng.below(f.len().saturating_sub(4).max(1) as u64) as usize;
                    for b in f.iter_mut().skip(at).take(4) {
                        *b = 0xFF;
                    }
                    if rng.below(2) == 0 && at + 1 < f.len() {
                        f[at + 1] = 0x7F;
                    }
                }
                // Insert or delete a chunk.
                _ => {
                    let at = rng.below(f.len() as u64) as usize;
                    if rng.below(2) == 0 {
                        let n = (rng.below(16) as usize).min(f.len() - at);
                        f.drain(at..at + n);
                    } else {
                        for _ in 0..rng.below(16) {
                            f.insert(at, rng.byte());
                        }
                    }
                }
            }
            check(format, &f);
        }
    }
    assert!(started.elapsed().as_secs() < 120, "readers are too slow on mutated input");
}

#[test]
fn random_buffers_never_panic() {
    let mut rng = Rng::new(42);
    let u01_signature = [b'0'; 0x80];
    let magics: [&[u8]; 7] = [
        b"",
        b"LA:",
        b"#PES0001\x16\x00\x00\x00",
        b"#PEC0001",
        b"%vsm%\x00",
        b"\x74\x00\x00\x00",
        &u01_signature,
    ];
    for i in 0..3000 {
        let len = rng.below(if i % 10 == 0 { 20_000 } else { 1_200 }) as usize;
        let magic = magics[i % magics.len()];
        let mut buf: Vec<u8> = magic.to_vec();
        buf.extend((0..len).map(|_| rng.byte()));
        for format in Format::ALL {
            check(format, &buf);
        }
    }
}

#[test]
fn structured_hostile_inputs() {
    // JEF claiming a huge color count / offsets.
    let mut jef = vec![0u8; 0x80];
    jef[0..4].copy_from_slice(&0xFFFF_FFF0u32.to_le_bytes());
    jef[0x18..0x1C].copy_from_slice(&0x7FFF_FFFFu32.to_le_bytes());
    assert!(read(Format::Jef, &jef).is_err());
    // PES with a PEC offset past the end, and one pointing at itself.
    let mut pes = b"#PES0001".to_vec();
    pes.extend_from_slice(&u32::MAX.to_le_bytes());
    assert!(read(Format::Pes, &pes).is_err());
    let mut pes = b"#PES0001".to_vec();
    pes.extend_from_slice(&8u32.to_le_bytes());
    assert!(read(Format::Pes, &pes).is_err());
    // VP3 with nested lengths pointing far outside the file.
    let mut vp3 = b"%vsm%\0\0\0\0\x02\0".to_vec();
    vp3.extend_from_slice(&u32::MAX.to_be_bytes());
    vp3.extend_from_slice(&[0, 3, 0, 0xFF, 0xFF, 0xFF, 0xFF, 0, 5, 0, 0xFF, 0xFF, 0xFF, 0xFF]);
    let _ = read(Format::Vp3, &vp3);
    // DST: header only, header + partial record, sequin records, END in the middle.
    let mut dst = vec![b' '; 512];
    dst[..3].copy_from_slice(b"LA:");
    assert_eq!(read(Format::Dst, &dst).unwrap().stitch_count(), 0);
    dst.extend_from_slice(&[0x01, 0x00, 0x43, 0x00, 0x00, 0xF3, 0x01, 0x00, 0x03, 0x01]);
    let p = read(Format::Dst, &dst).unwrap();
    assert_eq!(p.stitch_count(), 0);
    // A large but valid-looking PEC stream of short stitches is bounded by the input.
    let mut pes = b"#PES0001".to_vec();
    pes.extend_from_slice(&22u32.to_le_bytes());
    pes.resize(22, 0);
    let mut pec = vec![b' '; 532];
    pec[48] = 0;
    pec[49] = 5;
    pes.extend_from_slice(&pec);
    pes.extend(std::iter::repeat_n([0x01u8, 0x01u8], 200_000).flatten());
    let p = read(Format::Pes, &pes).unwrap();
    assert_eq!(p.stitch_count(), 200_000);
}
