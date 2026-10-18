//! OU-02 formats: Happy TAP (read + write), Janome SEW and Barudan U01 (read only). SEW and U01
//! files are built by the test helpers in `common` from the public format descriptions.

mod common;

use common::*;
use kasnak_core::{CmdKind, Rgb, StitchPattern, Thread};
use kasnak_formats::{Format, detect, read, write};

#[test]
fn tap_is_dst_without_its_header() {
    for seed in 0..20 {
        let p = random_design(seed + 7000, 24.0, seed % 2 == 0);
        let m = machine_for(Format::Tap);
        let tap = write(Format::Tap, &p, &m).unwrap();
        let dst = write(Format::Dst, &p, &m).unwrap();
        assert_eq!(&dst[512..], &tap[..], "seed {seed}");
        assert_eq!(detect(&tap, None), Some(Format::Tap));
        assert_eq!(detect(&tap, Some("x.TAP")), Some(Format::Tap));
        let r = read(Format::Tap, &tap).unwrap();
        let mut from_dst = read(Format::Dst, &dst).unwrap();
        from_dst.name.clear();
        assert_eq!(r, from_dst);
        assert_equivalent(Format::Tap, &m, &p, &r);
    }
    // Not TAP: wrong length, missing end marker, records without the DST marker bits.
    assert_eq!(detect(&[0x00, 0x00, 0x03, 0x00, 0x00, 0xF3, 0x00], None), None);
    assert_eq!(detect(&[0x00, 0x00, 0x03, 0x00, 0x00, 0x03], None), None);
    assert_ne!(detect(&[0x10, 0x20, 0x30, 0x40, 0x50, 0x60, 0x00, 0x00, 0xF3], None), Some(Format::Tap));
    assert!(read(Format::Tap, &[0x00]).is_err());
}

#[test]
fn sew_reads_janome_codes_and_jef_stitches() {
    let m = machine_for(Format::Sew);
    for seed in 0..30 {
        let p = random_design(seed + 8000, 40.0, seed % 3 != 0);
        let sew = sew_file(&p);
        assert_eq!(detect(&sew, Some("design.SEW")), Some(Format::Sew));
        let r = read(Format::Sew, &sew).unwrap();
        // Same stitches, trims and colours as the JEF file the stitch data came from.
        let jef = read(Format::Jef, &write(Format::Jef, &p, &machine_for(Format::Jef)).unwrap()).unwrap();
        assert_eq!(r, jef, "seed {seed}");
        assert_equivalent(Format::Sew, &m, &p, &r);
    }
    // The 80 01 colour change without displacement (two-byte form) reads the same.
    let mut f = vec![0u8; 0x1D78];
    f[0] = 2;
    f[2] = 1; // Black
    f[4] = 10; // Red
    f.extend_from_slice(&[10, 0, 10, 0, 0x80, 0x01, 0xF6, 0xF6, 0x80, 0x10]);
    let r = read(Format::Sew, &f).unwrap();
    assert_eq!(r.threads.len(), 2);
    assert_eq!(r.threads[0].name, "Black");
    assert_eq!(r.threads[1].color, Rgb::new(255, 0, 0));
    let stitches: Vec<(f64, f64)> =
        r.commands.iter().filter(|c| c.kind == CmdKind::Stitch).map(|c| (c.x, c.y)).collect();
    assert_eq!(stitches, vec![(1.0, 0.0), (2.0, 0.0), (1.0, 1.0)]);
    // Too many colours / no stitch data.
    let mut bad = f.clone();
    bad[0] = 13;
    assert!(read(Format::Sew, &bad).is_err());
    assert!(read(Format::Sew, &f[..0x1000]).is_err());
}

#[test]
fn u01_reads_needles_stops_trims_and_signs() {
    let m = machine_for(Format::U01);
    for seed in 0..30 {
        let p = random_design(seed + 9000, 60.0, seed % 3 != 0);
        let u = u01_file(&p);
        assert_eq!(detect(&u, None), Some(Format::U01));
        assert_eq!(detect(&u, Some("job.U05")), Some(Format::U01));
        let r = read(Format::U01, &u).unwrap();
        assert_equivalent(Format::U01, &m, &p, &r);
    }
    // Hand-made records: needle 3, stitch +x/+y (Y up → Y down in Kasnak), stitch -x/-y,
    // trim, needle 5 (colour change), stop, needle 3 again (colour change), end.
    let mut f = vec![b'0'; 0x80];
    f.resize(0x100, 0);
    for rec in [
        [0x80 | 11, 0, 0],    // needle 3
        [0x80, 20, 10],       // stitch dx +10, dy +20 (up)
        [0x80 | 0x60, 5, 4],  // stitch dx -4, dy -5
        [0x80 | 7, 0, 0],     // trim
        [0x80 | 0x21, 0, 50], // jump dx -50
        [0x80 | 13, 0, 0],    // needle 5
        [0x80, 0, 1],         // stitch
        [0x80 | 8, 0, 0],     // stop
        [0x80, 0, 1],         // stitch
        [0x80 | 11, 0, 0],    // needle 3
        [0x80, 0, 1],         // stitch
        [0x80 | 18, 0, 0],    // end
        [0x80, 99, 99],       // ignored after the end
    ] {
        f.extend_from_slice(&rec);
    }
    let r = read(Format::U01, &f).unwrap();
    let kinds: Vec<CmdKind> = r.commands.iter().map(|c| c.kind).collect();
    use CmdKind::*;
    assert_eq!(
        kinds,
        vec![Stitch, Stitch, Trim, Jump, ColorChange, Stitch, Stop, Stitch, ColorChange, Stitch, End]
    );
    assert_eq!((r.commands[0].x, r.commands[0].y), (1.0, -2.0));
    assert!((r.commands[1].x - 0.6).abs() < 1e-9 && (r.commands[1].y + 1.5).abs() < 1e-9);
    assert!((r.commands[3].x + 4.4).abs() < 1e-9);
    let names: Vec<&str> = r.threads.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(names, vec!["Needle 3", "Needle 5", "Needle 3"]);
    assert_eq!(r.threads[0], r.threads[2]);
    // Header only / truncated header.
    assert_eq!(read(Format::U01, &f[..0x100]).unwrap().stitch_count(), 0);
    assert!(read(Format::U01, &f[..0xFF]).is_err());
}

#[test]
fn read_only_formats_refuse_to_write() {
    let p = StitchPattern {
        commands: vec![
            kasnak_core::StitchCmd::new(0.0, 0.0, CmdKind::Stitch),
            kasnak_core::StitchCmd::new(1.0, 0.0, CmdKind::Stitch),
        ],
        threads: vec![Thread::new(Rgb::new(1, 2, 3), "x")],
        name: String::new(),
    };
    for f in Format::ALL.into_iter().filter(|f| !f.can_write()) {
        let e = write(f, &p, &machine_for(f)).unwrap_err();
        assert!(matches!(e, kasnak_core::Error::NotImplemented(_)), "{f:?}: {e}");
    }
    assert!(Format::U01.stores_needles());
    assert!(Format::ALL.iter().filter(|f| f.can_write()).all(|f| !f.stores_needles()));
}
