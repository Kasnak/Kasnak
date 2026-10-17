//! PES v5/v6 headers: the real thread colors stored in the PES body are used for the PEC color
//! slots when the header can be walked (documented layout, no fill/motif/feather patterns).

mod common;

use common::*;
use kasnak_core::{CmdKind, Rgb, StitchPattern, Thread};
use kasnak_formats::{Format, read, write_pec};

fn pstr(out: &mut Vec<u8>, s: &str) {
    out.push(s.len() as u8);
    out.extend_from_slice(s.as_bytes());
}

/// Build a PES file of `version` ("0050" / "0060") around a PEC block, with the given body
/// threads and pattern counts.
fn pes_with_body(version: &str, pec_block: &[u8], threads: &[Thread], patterns: u16) -> Vec<u8> {
    let mut h = format!("#PES{version}").into_bytes();
    h.extend_from_slice(&0u32.to_le_bytes()); // PEC offset, patched below
    h.extend_from_slice(&1u16.to_le_bytes()); // hoop size indicator
    h.extend_from_slice(b"02"); // subversion
    for s in ["Flower", "Nature", "Tester", "", "made by a test"] {
        pstr(&mut h, s);
    }
    let settings = if version == "0060" { 36 } else { 24 };
    h.extend(std::iter::repeat_n(0u8, settings));
    pstr(&mut h, ""); // image path
    for v in [1.0f32, 0.0, 0.0, 1.0, 0.0, 0.0] {
        h.extend_from_slice(&v.to_le_bytes());
    }
    h.extend_from_slice(&patterns.to_le_bytes()); // programmable fills
    h.extend_from_slice(&0u16.to_le_bytes()); // motifs
    h.extend_from_slice(&0u16.to_le_bytes()); // feather patterns
    h.extend_from_slice(&(threads.len() as u16).to_le_bytes());
    for t in threads {
        pstr(&mut h, t.code.as_deref().unwrap_or(""));
        h.extend_from_slice(&[t.color.r, t.color.g, t.color.b, 0]);
        h.extend_from_slice(&0xAu32.to_le_bytes());
        pstr(&mut h, &t.name);
        pstr(&mut h, t.brand.as_deref().unwrap_or(""));
        pstr(&mut h, "");
    }
    h.extend_from_slice(&1u16.to_le_bytes()); // object count
    h.extend_from_slice(&[0xFF, 0xFF, 0, 0, 7, 0]); // start of objects (not parsed)
    let off = h.len() as u32;
    h[8..12].copy_from_slice(&off.to_le_bytes());
    h.extend_from_slice(pec_block);
    h
}

fn thread(rgb: (u8, u8, u8), name: &str, brand: &str, code: &str) -> Thread {
    Thread {
        color: Rgb::new(rgb.0, rgb.1, rgb.2),
        name: name.into(),
        brand: Some(brand.into()),
        code: Some(code.into()),
    }
}

fn design(threads: Vec<Thread>, stop_between: bool) -> StitchPattern {
    use CmdKind::*;
    let mut cmds = vec![cmd(Stitch, 0.0, 0.0), cmd(Stitch, 2.0, 0.0)];
    for i in 1..threads.len() {
        cmds.push(cmd(if stop_between { Stop } else { ColorChange }, 2.0, 0.0));
        cmds.push(cmd(Stitch, 2.0 + i as f64, 1.0));
    }
    StitchPattern { commands: cmds, threads, name: "body".into() }
}

#[test]
fn v5_and_v6_body_threads_replace_palette_colors() {
    let body = vec![
        thread((200, 30, 40), "Cherry", "RA Polyester", "1800"),
        thread((20, 60, 200), "Royal", "RA Polyester", "1535"),
        thread((240, 200, 20), "Sun", "Madeira Rayon 40", "1024"),
    ];
    let p = design(body.clone(), false);
    let pec = write_pec(&p, &machine_for(Format::Pes), &Default::default()).unwrap();
    for version in ["0050", "0060"] {
        let file = pes_with_body(version, &pec[8..], &body, 0);
        let r = read(Format::Pes, &file).unwrap();
        assert_eq!(r.threads, body, "#PES{version}");
        assert_eq!(r.color_change_count(), 2);
        assert_eq!(r.stitch_count(), 4);
    }
}

#[test]
fn unparseable_bodies_fall_back_to_the_pec_palette() {
    let body = vec![thread((200, 30, 40), "Cherry", "RA", "1"), thread((20, 60, 200), "Royal", "RA", "2")];
    let p = design(body.clone(), false);
    let pec = write_pec(&p, &machine_for(Format::Pes), &Default::default()).unwrap();
    // Programmable fill patterns present: their size is undocumented → palette colors.
    let r = read(Format::Pes, &pes_with_body("0060", &pec[8..], &body, 2)).unwrap();
    assert_eq!(r.threads[0].brand.as_deref(), Some(kasnak_threads::PEC_BRAND));
    // Unknown version: palette colors.
    let r = read(Format::Pes, &pes_with_body("0040", &pec[8..], &body, 0)).unwrap();
    assert_eq!(r.threads[0].brand.as_deref(), Some(kasnak_threads::PEC_BRAND));
    // Truncated header (PEC offset points into the color list): palette colors, no error.
    let mut file = pes_with_body("0060", &pec[8..], &body, 0);
    let off = u32::from_le_bytes(file[8..12].try_into().unwrap()) as usize;
    file.drain(off - 30..off);
    file[8..12].copy_from_slice(&((off - 30) as u32).to_le_bytes());
    let r = read(Format::Pes, &file).unwrap();
    assert_eq!(r.threads.len(), 2);
}

#[test]
fn similar_body_threads_are_assigned_in_order_and_stops_survive() {
    // Two different reds that share the PEC palette entry, plus a pause on the second one.
    let body = vec![thread((236, 0, 0), "Red A", "X", "1"), thread((230, 5, 5), "Red B", "X", "2")];
    let mut p = design(body.clone(), false);
    p.commands.push(cmd(CmdKind::Stop, 3.0, 1.0));
    p.commands.push(cmd(CmdKind::Stitch, 4.0, 1.0));
    let pec = write_pec(&p, &machine_for(Format::Pes), &Default::default()).unwrap();
    let r = read(Format::Pes, &pes_with_body("0060", &pec[8..], &body, 0)).unwrap();
    assert_eq!(r.threads, body);
    assert_eq!((r.color_change_count(), r.stop_count()), (1, 1));
}

#[test]
fn mutated_v6_headers_never_panic() {
    let body = vec![thread((200, 30, 40), "Cherry", "RA", "1"), thread((20, 60, 200), "Royal", "RA", "2")];
    let p = design(body.clone(), false);
    let pec = write_pec(&p, &machine_for(Format::Pes), &Default::default()).unwrap();
    let file = pes_with_body("0060", &pec[8..], &body, 0);
    let off = u32::from_le_bytes(file[8..12].try_into().unwrap()) as usize;
    let mut rng = Rng::new(77);
    for _ in 0..5000 {
        let mut f = file.clone();
        for _ in 0..1 + rng.below(4) {
            // Mutate the PES header region (the PEC part is covered by robustness.rs).
            let at = 12 + rng.below((off - 12) as u64) as usize;
            f[at] = rng.byte();
        }
        if let Ok(r) = read(Format::Pes, &f) {
            assert_eq!(r.commands.last().map(|c| c.kind), Some(CmdKind::End));
        }
    }
    for n in 0..file.len() {
        let _ = read(Format::Pes, &file[..n]);
    }
}
