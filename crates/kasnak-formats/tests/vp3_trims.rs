//! VP3 thread cuts (`80 03`), block chaining and the trim-inference fallback, with synthetic data.
//! The encoding follows what was observed in VP3 files exported by other software (see
//! `docs/formats/vp3.md`): a cut is `80 03`, the move after it is a plain short record when it
//! fits, untrimmed travel is a long move `80 01 x16 y16 80 02`.

mod common;

use common::*;
use kasnak_core::{CmdKind, StitchPattern, TrimMode};
use kasnak_formats::{Format, read, write};

fn u32be(b: &[u8], o: usize) -> usize {
    u32::from_be_bytes(b[o..o + 4].try_into().unwrap()) as usize
}

/// The stitch-run records (after `0A F6 00`) of every thread block of a VP3 file.
fn runs(b: &[u8]) -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    let xxpp = b.windows(4).position(|w| w == b"xxPP").unwrap();
    let mut at = b[xxpp..].windows(3).position(|w| w == [0, 5, 0]).unwrap() + xxpp;
    while at + 7 <= b.len() {
        let len = u32be(b, at + 3);
        let mut q = at + 7 + 8 + 1 + 6 + 3;
        for _ in 0..3 {
            q += 2 + u16::from_be_bytes([b[q], b[q + 1]]) as usize;
        }
        q += 8;
        let run_len = u32be(b, q + 3);
        out.push(b[q + 10..q + 7 + run_len].to_vec());
        at += 7 + len;
    }
    out
}

fn wstr(o: &mut Vec<u8>, s: &str) {
    let u: Vec<u16> = s.encode_utf16().collect();
    o.extend_from_slice(&((u.len() * 2) as u16).to_be_bytes());
    for c in u {
        o.extend_from_slice(&c.to_be_bytes());
    }
}

fn open(o: &mut Vec<u8>, tag: [u8; 3]) -> usize {
    o.extend_from_slice(&tag);
    o.extend_from_slice(&[0; 4]);
    o.len() - 4
}

fn close(o: &mut [u8], at: usize) {
    let len = (o.len() - at - 4) as u32;
    o[at..at + 4].copy_from_slice(&len.to_be_bytes());
}

/// A minimal VP3 file (one hoop, one block) around a hand-made stitch run, built from the field
/// layout in docs/formats/vp3.md.
fn vp3_with_run(run: &[u8]) -> Vec<u8> {
    let mut o = b"%vsm%\0".to_vec();
    wstr(&mut o, "Produced by test");
    let s = open(&mut o, [0, 2, 0]);
    wstr(&mut o, "");
    for v in [50_000i32, 50_000, -50_000, -50_000] {
        o.extend_from_slice(&v.to_be_bytes());
    }
    o.extend_from_slice(&100u32.to_be_bytes());
    o.extend_from_slice(&[0, 1, 0x0C, 0, 1]);
    let h = open(&mut o, [0, 3, 0]);
    o.extend_from_slice(&[0; 8]); // centre (0, 0)
    o.extend_from_slice(&[0; 3]);
    for v in [-50_000i32, 50_000, -50_000, 50_000, 100_000, 100_000] {
        o.extend_from_slice(&v.to_be_bytes());
    }
    wstr(&mut o, "");
    o.extend_from_slice(&[100, 100]);
    for v in [4096u32, 0, 0, 4096] {
        o.extend_from_slice(&v.to_be_bytes());
    }
    o.extend_from_slice(b"xxPP\x01\x00");
    wstr(&mut o, "Produced by test");
    o.extend_from_slice(&1u16.to_be_bytes());
    let blk = open(&mut o, [0, 5, 0]);
    o.extend_from_slice(&[0; 8]); // start = centre
    o.extend_from_slice(&[1, 0, 200, 40, 30, 0, 0, 0, 5, 40]);
    for s in ["1", "Red", "Test 40"] {
        o.extend_from_slice(&(s.len() as u16).to_be_bytes());
        o.extend_from_slice(s.as_bytes());
    }
    o.extend_from_slice(&[0; 8]); // displacement (not used by the reader)
    let r = open(&mut o, [0, 1, 0]);
    o.extend_from_slice(&[0x0A, 0xF6, 0x00]);
    o.extend_from_slice(run);
    close(&mut o, r);
    o.push(0);
    close(&mut o, blk);
    close(&mut o, h);
    close(&mut o, s);
    o
}

fn kinds(p: &StitchPattern) -> Vec<CmdKind> {
    p.commands.iter().map(|c| c.kind).collect()
}

#[test]
fn reader_decodes_cuts_in_the_observed_style() {
    use CmdKind::*;
    // Tie-off ending in a zero stitch, cut, one short move to the next object, tie-in, then an
    // untrimmed 20 mm long move, more stitches.
    let run = [
        0x05, 0x00, 0x02, 0xFD, 0xFE, 0x03, 0x00, 0x00, // stitches
        0x80, 0x03, // cut
        0x0F, 0xA6, // move (+1.5, -9.0) mm and penetrate
        0x00, 0xF6, 0x00, 0x0A, // tie-in
        0x80, 0x01, 0x00, 0xC8, 0x00, 0x00, 0x80, 0x02, // long move +20 mm
        0x02, 0x00, 0x02, 0x00,
    ];
    let p = read(Format::Vp3, &vp3_with_run(&run)).unwrap();
    assert_eq!(
        kinds(&p),
        [Stitch, Stitch, Stitch, Stitch, Trim, Stitch, Stitch, Stitch, Jump, Stitch, Stitch, End]
    );
    let after_cut = p.commands[5];
    assert!((after_cut.x - 2.0).abs() < 1e-9 && (after_cut.y + 9.0).abs() < 1e-9, "{after_cut:?}");
    // The file has an explicit cut, so the untrimmed 20 mm long move is NOT given a trim.
    assert_eq!(p.trim_count(), 1);
    assert_eq!(p.threads[0].name, "Red");
}

#[test]
fn without_cuts_the_reader_falls_back_to_the_jump_heuristic() {
    use CmdKind::*;
    let run =
        [0x05, 0x00, 0x05, 0x00, 0x80, 0x01, 0x00, 0x28, 0x00, 0x00, 0x80, 0x02, 0x00, 0x00, 0x05, 0x00];
    let p = read(Format::Vp3, &vp3_with_run(&run)).unwrap();
    assert_eq!(kinds(&p), [Stitch, Stitch, Trim, Jump, Stitch, Stitch, End]); // 4 mm >= 3 mm
}

fn design() -> StitchPattern {
    use CmdKind::*;
    let c = |k, x, y| cmd(k, x, y);
    StitchPattern {
        commands: vec![
            c(Stitch, 0.0, 0.0),
            c(Stitch, 2.0, 0.0),
            c(Trim, 2.0, 0.0),
            c(Jump, 8.0, 3.0), // short trimmed travel
            c(Stitch, 8.0, 3.0),
            c(Stitch, 9.0, 3.0),
            c(Trim, 9.0, 3.0),
            c(Jump, 40.0, 3.0), // long trimmed travel (31 mm)
            c(Stitch, 40.0, 3.0),
            c(Jump, 60.0, 3.0), // untrimmed travel
            c(Stitch, 60.0, 3.0),
            c(Stitch, 61.0, 3.0),
            c(ColorChange, 61.0, 3.0),
            c(Jump, 0.0, 10.0),
            c(Stitch, 0.0, 10.0),
            c(Stitch, 1.0, 10.0),
            c(End, 1.0, 10.0),
        ],
        threads: test_threads(2),
        name: "cuts".into(),
    }
}

#[test]
fn writer_emits_cuts_like_other_software() {
    let m = machine_for(Format::Vp3);
    let bytes = write(Format::Vp3, &design(), &m).unwrap();
    let r = runs(&bytes);
    assert_eq!(r.len(), 2);
    // Short trimmed travel: 80 03 then one plain record (+6.0, +3.0 mm), no long move.
    assert_eq!(&r[0][..8], &[0x00, 0x00, 0x14, 0x00, 0x80, 0x03, 0x3C, 0x1E]);
    // Long trimmed travel: 80 03 then long moves (split at max_jump) and the first stitch.
    let cut2 = r[0].windows(2).enumerate().filter(|(_, w)| *w == [0x80, 0x03]).nth(1).unwrap().0;
    assert_eq!(&r[0][cut2 + 2..cut2 + 4], &[0x80, 0x01]);
    // Exactly two cuts, none appended at the end of the design.
    let cuts: usize = r.iter().map(|run| run.windows(2).filter(|w| *w == [0x80, 0x03]).count()).sum();
    assert_eq!(cuts, 2);
    assert_ne!(&r[1][r[1].len() - 2..], &[0x80, 0x03]);
    // Read back: both trims, no inferred trim for the untrimmed 20 mm travel.
    let back = read(Format::Vp3, &bytes).unwrap();
    assert_eq!(back.trim_count(), 2);
    assert_equivalent(Format::Vp3, &m, &design(), &back);
    // TrimMode::None: no cuts written; the reader infers trims from the >= 3 mm travels instead.
    let none = write(Format::Vp3, &design(), &with_trim(m.clone(), TrimMode::None)).unwrap();
    assert!(runs(&none).iter().all(|run| !run.windows(2).any(|w| w == [0x80, 0x03])));
    assert_eq!(read(Format::Vp3, &none).unwrap().trim_count(), 3);
}

#[test]
fn blocks_are_chained_and_positions_survive() {
    let m = machine_for(Format::Vp3);
    let back = read(Format::Vp3, &write(Format::Vp3, &design(), &m).unwrap()).unwrap();
    // The second block starts where the first ended (61, 3): the travel to (0, 10) is inside
    // block 1 as long moves, right after the color change.
    let cc = back.commands.iter().position(|c| c.kind == CmdKind::ColorChange).unwrap();
    assert_eq!(back.commands[cc + 1].kind, CmdKind::Jump);
    let last = back.commands.iter().rev().find(|c| c.kind == CmdKind::Stitch).unwrap();
    assert!((last.x - 1.0).abs() < 1e-9 && (last.y - 10.0).abs() < 1e-9);
}
