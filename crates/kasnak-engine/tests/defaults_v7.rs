//! Defaults v7 (PLAN.md D-103): designs saved at v6 sew byte-identically; "Update to current
//! defaults" brings them the v7 fills, which cross their rows with hidden travel and meet
//! without seams between cells.

use kasnak_core::CmdKind;
use kasnak_engine::Engine;

/// A QA design (a v1 file) loaded as if it had been saved at defaults `version`.
fn qa_at(name: &str, version: u32) -> Engine {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/qa/designs").join(name);
    let json = std::fs::read_to_string(path).unwrap();
    let json =
        json.replacen("\"settings\": {", &format!("\"settings\": {{ \"defaults_version\": {version},"), 1);
    let mut e = Engine::new();
    e.load_kas(json.as_bytes()).unwrap();
    assert_eq!(e.design().settings.defaults_version, version, "{name}");
    e
}

/// FNV-1a over the planned commands (kind and position to 0.1 µm).
fn digest(e: &mut Engine) -> (usize, u64) {
    let pattern = e.stitch_pattern().unwrap();
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut eat = |v: i64| {
        for b in v.to_le_bytes() {
            h = (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
        }
    };
    for c in &pattern.commands {
        eat(match c.kind {
            CmdKind::Stitch => 1,
            CmdKind::Jump => 2,
            CmdKind::Trim => 3,
            CmdKind::ColorChange => 4,
            CmdKind::Stop => 5,
            CmdKind::End => 6,
        });
        let p = c.pos();
        eat((p.x * 1e4).round() as i64);
        eat((p.y * 1e4).round() as i64);
    }
    (pattern.commands.iter().filter(|c| c.kind == CmdKind::Stitch).count(), h)
}

/// (file, stitches, digest) at defaults v6, captured on Windows before defaults v7. Each of these
/// designs sews differently at v7, so a v7 rule leaking into v6 designs shows here. Linux gives
/// slightly different floating-point results (`fill_9holes.kas`: 7747 stitches), so only
/// Windows compares with the pinned digests.
const V6: &[(&str, usize, u64)] = &[
    ("fill_9holes.kas", 7735, 0xdd59_4d43_f0ab_56de),
    ("fill_comb_45.kas", 4159, 0x3b55_0037_4836_2980),
    ("fill_holes.kas", 3891, 0x2df0_4eef_bdb0_0e64),
];

#[test]
fn v6_designs_sew_byte_identically() {
    for &(name, stitches, hash) in V6 {
        let v6 = digest(&mut qa_at(name, 6));
        if cfg!(windows) {
            assert_eq!(v6, (stitches, hash), "{name}");
        }
        assert_ne!(digest(&mut qa_at(name, 7)).1, v6.1, "{name}: v7 sews it differently");
    }
}

#[test]
fn update_to_current_defaults_brings_v7_fills() {
    for &(name, ..) in V6 {
        let mut e = qa_at(name, 6);
        e.upgrade_defaults().unwrap();
        assert_eq!(e.design().settings.defaults_version, kasnak_core::defaults::DEFAULTS_VERSION);
        // Updating sews as a design made at the current version (v7 fills, and since v10 the
        // portable maths of D-120).
        assert_eq!(
            digest(&mut e),
            digest(&mut qa_at(name, kasnak_core::defaults::DEFAULTS_VERSION)),
            "{name}"
        );
    }
}
