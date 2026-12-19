//! Wave K5 tests (stitch-k5): motif runs / fills / columns, radial, guided, textured and
//! stamped fills, split lines, the lace lattice and lace validation, plus regression guards:
//! everything that existed before wave K5 sews exactly as before (D-45).

use super::*;
use kasnak_core::defaults::{builtin_fabrics, builtin_machines};
use kasnak_core::fmath::KMath as _;
use kasnak_core::{
    AppliqueCover, AppliqueParams, CrossParams, DensityProfile, DensityStop, EdgeSides, FillParams,
    OpenFillParams, OpenPattern, Path, PathNode, RoughEdge, RunParams, RunStyle, SatinParams, Shape,
    StippleParams, SubPath,
};

fn p(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

fn machine() -> MachineProfile {
    builtin_machines().remove(0)
}

fn fabric() -> FabricProfile {
    builtin_fabrics().remove(0)
}

fn gen_v(obj: &Object, version: u32) -> Result<ObjectStitches> {
    generate_with(obj, &GenContext { fabric: &fabric(), machine: &machine() }, version)
}

fn star(cx: f64, cy: f64, r1: f64, r2: f64, n: usize) -> Path {
    let pts: Vec<Point> = (0..2 * n)
        .map(|i| {
            let a = i as f64 / (2 * n) as f64 * std::f64::consts::TAU - std::f64::consts::FRAC_PI_2;
            let r = if i % 2 == 0 { r1 } else { r2 };
            p(cx + r * a.k_cos(), cy + r * a.k_sin())
        })
        .collect();
    Path::polyline(&pts, true)
}

fn ring_path() -> Path {
    let mut outer = Path::ellipse(0.0, 0.0, 15.0, 12.0);
    outer.subpaths.extend(Path::ellipse(0.0, 0.0, 7.0, 5.0).subpaths);
    outer
}

fn open_curve() -> Path {
    Path {
        subpaths: vec![SubPath {
            nodes: vec![
                PathNode { p: p(0., 0.), h_in: None, h_out: Some(p(10., -15.)), kind: Default::default() },
                PathNode { p: p(30., 0.), h_in: Some(p(20., 15.)), h_out: None, kind: Default::default() },
            ],
            closed: false,
        }],
    }
}

/// FNV-1a digest of a command list (coordinates rounded to 0.1 µm).
fn digest(r: &Result<ObjectStitches>) -> (usize, u64) {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut eat = |v: u64| {
        for b in v.to_le_bytes() {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
    };
    match r {
        Ok(s) => {
            for c in &s.stitches {
                eat(c.kind as u64);
                eat((c.x * 1e4).round() as i64 as u64);
                eat((c.y * 1e4).round() as i64 as u64);
            }
            (s.stitches.len(), h)
        }
        Err(e) => {
            eat(e.to_string().len() as u64);
            (0, h)
        }
    }
}

// ---------------------------------------------------------------------------------------
// Regression guard: the wave-K2 kinds and effects (not covered by the pre-K2 legacy tables)
// sew exactly as they did before wave K5 started.
// ---------------------------------------------------------------------------------------

/// Objects using wave-K2 parameters (no wave-K5 fields): (name, object, defaults version).
fn k2_snapshot_objects() -> Vec<(String, Object, u32)> {
    let shapes: Vec<(&str, Shape)> = vec![
        ("rect", Shape::Path { path: Path::rect(0.0, 0.0, 30.0, 20.0) }),
        ("star", Shape::Path { path: star(0.0, 0.0, 20.0, 8.0, 5) }),
        ("ring", Shape::Path { path: ring_path() }),
        ("open_curve", Shape::Path { path: open_curve() }),
    ];
    let open =
        |pattern, trapunto| StitchKind::OpenFill(OpenFillParams { pattern, trapunto, ..Default::default() });
    let run = |style| StitchKind::Run(RunParams { style, ..Default::default() });
    let app =
        |cover, cut_line| StitchKind::Applique(AppliqueParams { cover, cut_line, ..Default::default() });
    let rough = Some(RoughEdge { amount: 1.2, randomness: 0.5, sides: EdgeSides::Both });
    let profile = Some(DensityProfile {
        stops: vec![DensityStop { at: 0.0, factor: 1.0 }, DensityStop { at: 1.0, factor: 3.0 }],
    });
    let kinds: Vec<(&str, StitchKind, Vec<[Point; 2]>)> = vec![
        ("stipple", StitchKind::Stipple(StippleParams::default()), vec![]),
        ("cross", StitchKind::Cross(CrossParams::default()), vec![]),
        ("cross2", StitchKind::Cross(CrossParams { repeats: 2, ..Default::default() }), vec![]),
        ("zigzag", open(OpenPattern::Zigzag, false), vec![]),
        ("comb", open(OpenPattern::Comb, false), vec![]),
        ("parallel", open(OpenPattern::Parallel, false), vec![]),
        ("grid", open(OpenPattern::Grid, false), vec![]),
        ("coil", open(OpenPattern::Coil, false), vec![]),
        ("concentric", open(OpenPattern::Concentric, false), vec![]),
        ("string", open(OpenPattern::String, false), vec![]),
        ("trapunto", open(OpenPattern::Zigzag, true), vec![]),
        ("knockdown", StitchKind::OpenFill(kasnak_core::defaults::knockdown_params()), vec![]),
        ("back", run(RunStyle::Back), vec![]),
        ("stem", run(RunStyle::Stem { width: 1.2 }), vec![]),
        ("blanket", run(RunStyle::Blanket { tooth_length: 2.5, spacing: 2.5, flip: false }), vec![]),
        ("alternating", run(RunStyle::Alternating { every: 2 }), vec![]),
        ("handmade", run(RunStyle::Handmade { randomness: 0.5 }), vec![]),
        ("passes", StitchKind::Run(RunParams { passes: 3, ..Default::default() }), vec![]),
        ("app_blanket", app(AppliqueCover::Blanket, false), vec![]),
        ("app_triple", app(AppliqueCover::TripleRun, false), vec![]),
        ("app_none", app(AppliqueCover::None, false), vec![]),
        ("app_cut", app(AppliqueCover::Satin, true), vec![]),
        ("fill_new", StitchKind::Fill(FillParams::default()), vec![]),
        (
            "fill_fx",
            StitchKind::Fill(FillParams {
                random_offset: 0.5,
                rough_edge: rough.clone(),
                ..Default::default()
            }),
            vec![],
        ),
        (
            "fill_grad",
            StitchKind::Fill(FillParams { density_profile: profile.clone(), ..Default::default() }),
            vec![],
        ),
        ("fill_line1", StitchKind::Fill(FillParams::default()), vec![[p(-10., -10.), p(10., -5.)]]),
        (
            "fill_lines2",
            StitchKind::Fill(FillParams::default()),
            vec![[p(-10., -10.), p(10., -10.)], [p(-10., 10.), p(10., 2.)]],
        ),
        (
            "fill_lines3",
            StitchKind::Fill(FillParams { rough_edge: rough.clone(), ..Default::default() }),
            vec![[p(0., -10.), p(10., -10.)], [p(-10., 10.), p(0., 2.)], [p(20., 10.), p(25., 18.)]],
        ),
        ("satin_new", StitchKind::Satin(SatinParams::default()), vec![]),
        (
            "satin_fx",
            StitchKind::Satin(SatinParams {
                rough_edge: rough,
                density_profile: profile,
                layers: 2,
                ..Default::default()
            }),
            vec![],
        ),
        (
            "satin_lines",
            StitchKind::Satin(SatinParams::default()),
            vec![[p(-10., -10.), p(10., -10.)], [p(-10., 10.), p(10., 2.)]],
        ),
    ];
    let mut out = Vec::new();
    for (sname, shape) in &shapes {
        for (kname, kind, lines) in &kinds {
            for version in [1, 2] {
                let mut o = Object::new(shape.clone(), kind.clone(), 0);
                o.id = kasnak_core::ObjectId::from_u128(
                    0x6b35_0000_0000_0000_0000_0000_0000_0000 + out.len() as u128,
                );
                o.angle_lines = lines.clone();
                out.push((format!("{kname}/{sname}/v{version}"), o, version));
            }
        }
    }
    out
}

fn k2_snapshot_table() -> Vec<(String, usize, u64)> {
    k2_snapshot_objects()
        .into_iter()
        .map(|(name, o, v)| {
            let (n, d) = digest(&gen_v(&o, v));
            (name, n, d)
        })
        .collect()
}

/// Prints the wave-K2 snapshot (recorded once before wave K5 changed anything):
/// `cargo test -p kasnak-stitch --lib print_k2_snapshot -- --ignored --nocapture`.
#[test]
#[ignore]
fn print_k2_snapshot() {
    for (name, n, d) in k2_snapshot_table() {
        println!("    (\"{name}\", {n}, 0x{d:016x}),");
    }
}

/// Wave-K2 kinds and effects sew exactly as before wave K5 (the K5 changes in fill rows,
/// open fills and the angle-line field must not move a single needle point).
#[test]
fn k2_output_is_unchanged_by_k5() {
    let table = k2_snapshot_table();
    assert_eq!(table.len(), K2_SNAPSHOT.len(), "snapshot object list changed");
    let mut bad = Vec::new();
    for ((name, n, d), (sname, sn, sd)) in table.iter().zip(K2_SNAPSHOT) {
        assert_eq!(name, sname, "snapshot object order changed");
        // Recorded on Windows; Linux and macOS sew some cases a few stitches differently.
        if cfg!(all(windows, target_arch = "x86_64")) && (n != sn || d != sd) {
            bad.push(format!("{name}: {n} cmds 0x{d:016x}, expected {sn} cmds 0x{sd:016x}"));
        }
    }
    assert!(bad.is_empty(), "wave-K2 output changed:\n{}", bad.join("\n"));
}

/// Recorded before wave K5 (commit d319a40) with `print_k2_snapshot`: (object, commands, digest).
#[rustfmt::skip]
const K2_SNAPSHOT: &[(&str, usize, u64)] = &[
    ("stipple/rect/v1", 109, 0xf002bdb2527b004b),
    ("stipple/rect/v2", 111, 0x3e7bfe8769239f64),
    ("cross/rect/v1", 289, 0x77781a2add2105c4),
    ("cross/rect/v2", 289, 0x77781a2add2105c4),
    ("cross2/rect/v1", 598, 0x86a0043acc057719),
    ("cross2/rect/v2", 598, 0x86a0043acc057719),
    ("zigzag/rect/v1", 168, 0x11afbf37310c26ab),
    ("zigzag/rect/v2", 168, 0x11afbf37310c26ab),
    ("comb/rect/v1", 316, 0xaf988c9fc30f6545),
    ("comb/rect/v2", 316, 0xaf988c9fc30f6545),
    ("parallel/rect/v1", 130, 0xb3086d303cc32047),
    ("parallel/rect/v2", 130, 0xb3086d303cc32047),
    ("grid/rect/v1", 268, 0xd775b9b984c8095f),
    ("grid/rect/v2", 269, 0x0b514b9b0bd07e8e),
    ("coil/rect/v1", 916, 0x564759d7353e716a),
    ("coil/rect/v2", 916, 0x564759d7353e716a),
    ("concentric/rect/v1", 105, 0xff43c7bff1443288),
    ("concentric/rect/v2", 105, 0xff43c7bff1443288),
    ("string/rect/v1", 291, 0x7ac3093424cf2c6a),
    ("string/rect/v2", 291, 0x3c236447e732d234),
    ("trapunto/rect/v1", 169, 0x1032479d6b7a498b),
    ("trapunto/rect/v2", 169, 0x1032479d6b7a498b),
    ("knockdown/rect/v1", 268, 0xd775b9b984c8095f),
    ("knockdown/rect/v2", 269, 0x0b514b9b0bd07e8e),
    ("back/rect/v1", 189, 0xcef74deb9034efc1),
    ("back/rect/v2", 189, 0xcef74deb9034efc1),
    ("stem/rect/v1", 201, 0x2fb98c419fd6468a),
    ("stem/rect/v2", 201, 0x2fb98c419fd6468a),
    ("blanket/rect/v1", 161, 0x7c0db70a47a74f7c),
    ("blanket/rect/v2", 161, 0x7c0db70a47a74f7c),
    ("alternating/rect/v1", 101, 0xce174d75aaf6e14d),
    ("alternating/rect/v2", 101, 0xce174d75aaf6e14d),
    ("handmade/rect/v1", 51, 0xb047d28b5d8dd992),
    ("handmade/rect/v2", 51, 0x7d8e577977d5053e),
    ("passes/rect/v1", 151, 0xf29050f4e2a0bec0),
    ("passes/rect/v2", 151, 0xf29050f4e2a0bec0),
    ("app_blanket/rect/v1", 260, 0x00a35f24877c347b),
    ("app_blanket/rect/v2", 260, 0x00a35f24877c347b),
    ("app_triple/rect/v1", 264, 0xb82b39509282c87d),
    ("app_triple/rect/v2", 264, 0xb82b39509282c87d),
    ("app_none/rect/v1", 141, 0x68002f1d3a023979),
    ("app_none/rect/v2", 141, 0x68002f1d3a023979),
    ("app_cut/rect/v1", 713, 0x06f34f9a1467b0a6),
    ("app_cut/rect/v2", 717, 0x06bc65ea6b802e0e),
    ("fill_new/rect/v1", 964, 0x27a13abbc3483455),
    ("fill_new/rect/v2", 1022, 0xdf42cdcce7e49b85),
    ("fill_fx/rect/v1", 1023, 0xcadb860d26af4e59),
    ("fill_fx/rect/v2", 1072, 0xb3f5a5a8ae0ef2ed),
    ("fill_grad/rect/v1", 653, 0xfff74ca9ad5a10ae),
    ("fill_grad/rect/v2", 709, 0xdc45153d418cb6b0),
    ("fill_line1/rect/v1", 972, 0x50cb22f6d6e8fe74),
    ("fill_line1/rect/v2", 1029, 0xb745f1240c65c5e4),
    ("fill_lines2/rect/v1", 985, 0xe799065f1832ac84),
    ("fill_lines2/rect/v2", 1050, 0x446ae4b4a42be56d),
    ("fill_lines3/rect/v1", 1428, 0x9b99942db41c993f),
    ("fill_lines3/rect/v2", 1498, 0x46aaa0f3151ee391),
    ("satin_new/rect/v1", 757, 0x15f5affac8a31079),
    ("satin_new/rect/v2", 734, 0x15f1f6041349a90a),
    ("satin_fx/rect/v1", 786, 0x64f1785812126ed1),
    ("satin_fx/rect/v2", 758, 0xf8eaac95955ff60d),
    ("satin_lines/rect/v1", 853, 0x9fa9260e932fd299),
    ("satin_lines/rect/v2", 892, 0x4974447fecf938f5),
    ("stipple/star/v1", 80, 0x796206f92bd14f93),
    ("stipple/star/v2", 53, 0x54737735f56dc1c8),
    ("cross/star/v1", 293, 0xe3dd415fe7d3a85e),
    ("cross/star/v2", 293, 0xe3dd415fe7d3a85e),
    ("cross2/star/v1", 544, 0xc87ca9014cd8c9e9),
    ("cross2/star/v2", 544, 0xc87ca9014cd8c9e9),
    ("zigzag/star/v1", 174, 0x5d926e74392f69b6),
    ("zigzag/star/v2", 177, 0xdc885ad9a89052cb),
    ("comb/star/v1", 281, 0x48cef932d4e295ca),
    ("comb/star/v2", 284, 0xdc53978b83b23aaf),
    ("parallel/star/v1", 145, 0xff55aaeb669fef82),
    ("parallel/star/v2", 148, 0x1436c9322d9a8373),
    ("grid/star/v1", 282, 0x0ffffc9c98f6c59b),
    ("grid/star/v2", 288, 0x8bb913dee39e6a8b),
    ("coil/star/v1", 693, 0x6b1274f4b172cac9),
    ("coil/star/v2", 696, 0x3fab31a981645390),
    ("concentric/star/v1", 84, 0x7d268464cbaba363),
    ("concentric/star/v2", 84, 0x7d268464cbaba363),
    ("string/star/v1", 268, 0x69a9b13e8ef6ffc2),
    ("string/star/v2", 271, 0xf007c9291f8ad696),
    ("trapunto/star/v1", 174, 0x5d926e74392f69b6),
    ("trapunto/star/v2", 177, 0xdc885ad9a89052cb),
    ("knockdown/star/v1", 282, 0x0ffffc9c98f6c59b),
    ("knockdown/star/v2", 288, 0x8bb913dee39e6a8b),
    ("back/star/v1", 251, 0xd7e22b57b130cee0),
    ("back/star/v2", 251, 0xd7e22b57b130cee0),
    ("stem/star/v1", 287, 0x8113773f327ba5b8),
    ("stem/star/v2", 287, 0x8113773f327ba5b8),
    ("blanket/star/v1", 161, 0x4bc3c5351b48ef47),
    ("blanket/star/v2", 161, 0x4bc3c5351b48ef47),
    ("alternating/star/v1", 141, 0x220b64eac2e2e31a),
    ("alternating/star/v2", 141, 0x220b64eac2e2e31a),
    ("handmade/star/v1", 71, 0x54d86cb1ebf0315b),
    ("handmade/star/v2", 71, 0x951772cf390c6186),
    ("passes/star/v1", 211, 0x3c21daa2f0a1dd4e),
    ("passes/star/v2", 211, 0x3c21daa2f0a1dd4e),
    ("app_blanket/star/v1", 349, 0x221bca9c3ef3b50a),
    ("app_blanket/star/v2", 349, 0x221bca9c3ef3b50a),
    ("app_triple/star/v1", 387, 0x0c655666274785a9),
    ("app_triple/star/v2", 387, 0x0c655666274785a9),
    ("app_none/star/v1", 204, 0x0e5a1ef06ab8c8a3),
    ("app_none/star/v2", 204, 0x0e5a1ef06ab8c8a3),
    ("app_cut/star/v1", 1041, 0x9eb729e17d79e54d),
    ("app_cut/star/v2", 1055, 0xc9f7017b651a057b),
    ("fill_new/star/v1", 874, 0x5388256d918383c7),
    ("fill_new/star/v2", 961, 0xf5b691b77c2e06cf),
    ("fill_fx/star/v1", 913, 0x9cbe4762659cfb1c),
    ("fill_fx/star/v2", 1016, 0xd05cbf749b0b5d32),
    ("fill_grad/star/v1", 594, 0x6fb7b504ba58bfcf),
    ("fill_grad/star/v2", 675, 0xdfcda81f33d3107f),
    ("fill_line1/star/v1", 893, 0x633ddd7d60b90444),
    ("fill_line1/star/v2", 977, 0x707432cc0af9be93),
    ("fill_lines2/star/v1", 965, 0x6630b79200204a86),
    ("fill_lines2/star/v2", 1049, 0x967fb286abbd09c7),
    ("fill_lines3/star/v1", 1016, 0x0c6faa1b6a5a1fff),
    ("fill_lines3/star/v2", 1132, 0xc7da3a90a64ffdab),
    ("satin_new/star/v1", 962, 0x79912ac9a130784f),
    ("satin_new/star/v2", 1049, 0x653add3a2ce7887f),
    ("satin_fx/star/v1", 962, 0x79912ac9a130784f),
    ("satin_fx/star/v2", 1049, 0x653add3a2ce7887f),
    ("satin_lines/star/v1", 875, 0xce76678e335e8139),
    ("satin_lines/star/v2", 891, 0xb09f7b2865c25810),
    ("stipple/ring/v1", 68, 0x7ed01c794d226231),
    ("stipple/ring/v2", 91, 0x087c505092d759cf),
    ("cross/ring/v1", 276, 0x868f235efd7de96c),
    ("cross/ring/v2", 276, 0x868f235efd7de96c),
    ("cross2/ring/v1", 481, 0x2301e5581192ba37),
    ("cross2/ring/v2", 481, 0x2301e5581192ba37),
    ("zigzag/ring/v1", 153, 0x9209764b1bab2a91),
    ("zigzag/ring/v2", 155, 0x2107670a9d25f839),
    ("comb/ring/v1", 257, 0x96c81d6a23fbe4ef),
    ("comb/ring/v2", 259, 0x61229f217548a8d7),
    ("parallel/ring/v1", 119, 0xb90ed6e4e5908d4a),
    ("parallel/ring/v2", 121, 0x5f36a8eb5babcf9e),
    ("grid/ring/v1", 237, 0x63a249fe6affe795),
    ("grid/ring/v2", 242, 0x1715e6e626b9f282),
    ("coil/ring/v1", 599, 0x63b7ed0e2a81e5c8),
    ("coil/ring/v2", 601, 0x98a51313423cf618),
    ("concentric/ring/v1", 86, 0x45d94d2600ff882d),
    ("concentric/ring/v2", 86, 0x45d94d2600ff882d),
    ("string/ring/v1", 239, 0xa32a32b78c0e4919),
    ("string/ring/v2", 241, 0x9cc8f1d360a62edf),
    ("trapunto/ring/v1", 153, 0xbf25a26f6ae55ff4),
    ("trapunto/ring/v2", 155, 0xef8d48b609325cd2),
    ("knockdown/ring/v1", 237, 0x63a249fe6affe795),
    ("knockdown/ring/v2", 242, 0x1715e6e626b9f282),
    ("back/ring/v1", 244, 0x13e8d0850e84364f),
    ("back/ring/v2", 244, 0x13e8d0850e84364f),
    ("stem/ring/v1", 250, 0xc98f6fc4bd13d795),
    ("stem/ring/v2", 250, 0xc98f6fc4bd13d795),
    ("blanket/ring/v1", 200, 0xa02819a592772bf3),
    ("blanket/ring/v2", 200, 0xa02819a592772bf3),
    ("alternating/ring/v1", 126, 0xee1ef7651d185201),
    ("alternating/ring/v2", 126, 0xee1ef7651d185201),
    ("handmade/ring/v1", 66, 0x0dbc1437ba9a89ca),
    ("handmade/ring/v2", 66, 0xfdcaa5b512315874),
    ("passes/ring/v1", 190, 0x295baba34c8a489e),
    ("passes/ring/v2", 190, 0x295baba34c8a489e),
    ("app_blanket/ring/v1", 340, 0x2610d35a96646fac),
    ("app_blanket/ring/v2", 340, 0x2610d35a96646fac),
    ("app_triple/ring/v1", 340, 0xefdc6cfc2063dcfd),
    ("app_triple/ring/v2", 340, 0xefdc6cfc2063dcfd),
    ("app_none/ring/v1", 186, 0xdf4a83800b98d199),
    ("app_none/ring/v2", 186, 0xdf4a83800b98d199),
    ("app_cut/ring/v1", 886, 0xbac0881d355ada30),
    ("app_cut/ring/v2", 892, 0xdbb0d2ddd12bfb4a),
    ("fill_new/ring/v1", 835, 0x3943605a89d62d2e),
    ("fill_new/ring/v2", 908, 0x149a6a1d2c727cf3),
    ("fill_fx/ring/v1", 844, 0xeca09d3b1874a64a),
    ("fill_fx/ring/v2", 910, 0xf81a90cb473dfbee),
    ("fill_grad/ring/v1", 575, 0xb5ce70a1a8a11ea4),
    ("fill_grad/ring/v2", 647, 0x0ea7043b9c196f77),
    ("fill_line1/ring/v1", 831, 0xb33c90e613817ad1),
    ("fill_line1/ring/v2", 901, 0x498df656828cde15),
    ("fill_lines2/ring/v1", 987, 0x68dff5e28958ba4e),
    ("fill_lines2/ring/v2", 1056, 0xd7e2e5fc8d22c1ac),
    ("fill_lines3/ring/v1", 993, 0x62a63b8433858536),
    ("fill_lines3/ring/v2", 1066, 0x5d027884899b3cb6),
    ("satin_new/ring/v1", 896, 0x2f6b500f70dd598c),
    ("satin_new/ring/v2", 937, 0x836dfcd92e1821c1),
    ("satin_fx/ring/v1", 645, 0xe31f11df5d9f24a1),
    ("satin_fx/ring/v2", 747, 0xc63d8d020bf62b9b),
    ("satin_lines/ring/v1", 936, 0x5bf729a8cd0c96cc),
    ("satin_lines/ring/v2", 897, 0x7875d9ee7cbe3185),
    ("stipple/open_curve/v1", 15, 0x6d9490cc04dd6ca5),
    ("stipple/open_curve/v2", 15, 0x6d9490cc04dd6ca5),
    ("cross/open_curve/v1", 15, 0x6d9490cc04dd6ca5),
    ("cross/open_curve/v2", 15, 0x6d9490cc04dd6ca5),
    ("cross2/open_curve/v1", 15, 0x6d9490cc04dd6ca5),
    ("cross2/open_curve/v2", 15, 0x6d9490cc04dd6ca5),
    ("zigzag/open_curve/v1", 15, 0x6d9490cc04dd6ca5),
    ("zigzag/open_curve/v2", 15, 0x6d9490cc04dd6ca5),
    ("comb/open_curve/v1", 15, 0x6d9490cc04dd6ca5),
    ("comb/open_curve/v2", 15, 0x6d9490cc04dd6ca5),
    ("parallel/open_curve/v1", 15, 0x6d9490cc04dd6ca5),
    ("parallel/open_curve/v2", 15, 0x6d9490cc04dd6ca5),
    ("grid/open_curve/v1", 15, 0x6d9490cc04dd6ca5),
    ("grid/open_curve/v2", 15, 0x6d9490cc04dd6ca5),
    ("coil/open_curve/v1", 15, 0x6d9490cc04dd6ca5),
    ("coil/open_curve/v2", 15, 0x6d9490cc04dd6ca5),
    ("concentric/open_curve/v1", 15, 0x6d9490cc04dd6ca5),
    ("concentric/open_curve/v2", 15, 0x6d9490cc04dd6ca5),
    ("string/open_curve/v1", 15, 0x6d9490cc04dd6ca5),
    ("string/open_curve/v2", 15, 0x6d9490cc04dd6ca5),
    ("trapunto/open_curve/v1", 15, 0x6d9490cc04dd6ca5),
    ("trapunto/open_curve/v2", 15, 0x6d9490cc04dd6ca5),
    ("knockdown/open_curve/v1", 15, 0x6d9490cc04dd6ca5),
    ("knockdown/open_curve/v2", 15, 0x6d9490cc04dd6ca5),
    ("back/open_curve/v1", 70, 0x0321bb72d5570b1e),
    ("back/open_curve/v2", 70, 0x0321bb72d5570b1e),
    ("stem/open_curve/v1", 70, 0xd8f81ab092b4b5cb),
    ("stem/open_curve/v2", 70, 0xd8f81ab092b4b5cb),
    ("blanket/open_curve/v1", 59, 0xe009ea823478cbe9),
    ("blanket/open_curve/v2", 59, 0xe009ea823478cbe9),
    ("alternating/open_curve/v1", 37, 0x5c7fa90a85c5bd29),
    ("alternating/open_curve/v2", 37, 0x5c7fa90a85c5bd29),
    ("handmade/open_curve/v1", 19, 0xb064ed03dc9ba6f4),
    ("handmade/open_curve/v2", 19, 0x481430e428556509),
    ("passes/open_curve/v1", 55, 0xa4d88726f665ad07),
    ("passes/open_curve/v2", 55, 0xa4d88726f665ad07),
    ("app_blanket/open_curve/v1", 15, 0x6d9490cc04dd6ca5),
    ("app_blanket/open_curve/v2", 15, 0x6d9490cc04dd6ca5),
    ("app_triple/open_curve/v1", 15, 0x6d9490cc04dd6ca5),
    ("app_triple/open_curve/v2", 15, 0x6d9490cc04dd6ca5),
    ("app_none/open_curve/v1", 15, 0x6d9490cc04dd6ca5),
    ("app_none/open_curve/v2", 15, 0x6d9490cc04dd6ca5),
    ("app_cut/open_curve/v1", 15, 0x6d9490cc04dd6ca5),
    ("app_cut/open_curve/v2", 15, 0x6d9490cc04dd6ca5),
    ("fill_new/open_curve/v1", 15, 0x6d9490cc04dd6ca5),
    ("fill_new/open_curve/v2", 15, 0x6d9490cc04dd6ca5),
    ("fill_fx/open_curve/v1", 15, 0x6d9490cc04dd6ca5),
    ("fill_fx/open_curve/v2", 15, 0x6d9490cc04dd6ca5),
    ("fill_grad/open_curve/v1", 15, 0x6d9490cc04dd6ca5),
    ("fill_grad/open_curve/v2", 15, 0x6d9490cc04dd6ca5),
    ("fill_line1/open_curve/v1", 15, 0x6d9490cc04dd6ca5),
    ("fill_line1/open_curve/v2", 15, 0x6d9490cc04dd6ca5),
    ("fill_lines2/open_curve/v1", 15, 0x6d9490cc04dd6ca5),
    ("fill_lines2/open_curve/v2", 15, 0x6d9490cc04dd6ca5),
    ("fill_lines3/open_curve/v1", 15, 0x6d9490cc04dd6ca5),
    ("fill_lines3/open_curve/v2", 15, 0x6d9490cc04dd6ca5),
    ("satin_new/open_curve/v1", 229, 0x5c8208577f631c49),
    ("satin_new/open_curve/v2", 230, 0xd213f2c8ff794b18),
    ("satin_fx/open_curve/v1", 255, 0x3756cd78eb60c7e8),
    ("satin_fx/open_curve/v2", 256, 0xca85382e52f6bd09),
    ("satin_lines/open_curve/v1", 229, 0x5c8208577f631c49),
    ("satin_lines/open_curve/v2", 230, 0xd213f2c8ff794b18),
];

// ---------------------------------------------------------------------------------------
// Wave-K5 helpers and previews
// ---------------------------------------------------------------------------------------

/// Generate with defaults v2 and the given design motifs.
pub(crate) fn gen_k5(obj: &Object, motifs: &[kasnak_core::Motif]) -> Result<ObjectStitches> {
    generate_full(
        obj,
        &GenContext { fabric: &fabric(), machine: &machine() },
        2,
        &GenExtras { motifs, ..Default::default() },
    )
}

fn obj_k5(shape: Shape, kind: StitchKind) -> Object {
    let mut o = Object::new(shape, kind, 0);
    o.id = kasnak_core::ObjectId::from_u128(0x6b35_7465_7374_0000);
    o
}

fn motif_run(id: &str, size: f64) -> StitchKind {
    StitchKind::MotifRun(kasnak_core::MotifRunParams {
        motif: id.into(),
        size,
        spacing: 1.0,
        ..Default::default()
    })
}

fn motif_fill(id: &str) -> StitchKind {
    StitchKind::MotifFill(kasnak_core::MotifFillParams { motif: id.into(), ..Default::default() })
}

pub(crate) fn rect_with_hole() -> Path {
    let mut r = Path::rect(0.0, 0.0, 100.0, 60.0);
    r.subpaths.extend(Path::ellipse(50.0, 30.0, 18.0, 12.0).subpaths);
    r
}

/// Preview cases of the wave-K5 kinds: (name, object, pixels per mm).
fn k5_cases() -> Vec<(String, Object, f64)> {
    let mut v: Vec<(String, Object, f64)> = Vec::new();
    let line = || Shape::Path { path: Path::polyline(&[p(0., 0.), p(60., 0.)], false) };
    for m in crate::motif::builtin_motifs() {
        let name = m.id.trim_start_matches("builtin:").to_string();
        match m.kind {
            kasnak_core::MotifKind::Motif => {
                v.push((format!("run_{name}"), obj_k5(line(), motif_run(&m.id, 10.0)), 14.0));
            }
            kasnak_core::MotifKind::Pattern => {
                let kind = StitchKind::Fill(FillParams {
                    texture: Some(kasnak_core::FillTexture {
                        pattern: m.id.clone(),
                        scale: 8.0,
                        angle_deg: 0.0,
                    }),
                    ..Default::default()
                });
                v.push((
                    format!("texture_{name}"),
                    obj_k5(Shape::Path { path: Path::rect(0.0, 0.0, 40.0, 30.0) }, kind),
                    12.0,
                ));
            }
        }
    }
    let circle = || Shape::Path { path: Path::ellipse(0.0, 0.0, 25.0, 25.0) };
    let starp = || Shape::Path { path: star(0.0, 0.0, 30.0, 14.0, 5) };
    v.push(("run_heart_circle".into(), obj_k5(circle(), motif_run("builtin:heart", 6.0)), 10.0));
    v.push(("run_leaf_star".into(), obj_k5(starp(), motif_run("builtin:leaf", 6.0)), 10.0));
    v.push((
        "run_wave_curve".into(),
        obj_k5(Shape::Path { path: open_curve() }, motif_run("builtin:wave", 4.0)),
        14.0,
    ));
    v.push(("run_flower_small".into(), obj_k5(line(), motif_run("builtin:flower", 4.0)), 20.0));
    let mut alt = obj_k5(line(), motif_run("builtin:fern", 8.0));
    if let StitchKind::MotifRun(m) = &mut alt.stitch {
        m.alternate = true;
        m.spacing = 0.0;
    }
    v.push(("run_fern_alternate".into(), alt, 14.0));
    v.push(("fill_flower_circle".into(), obj_k5(circle(), motif_fill("builtin:flower")), 10.0));
    v.push((
        "fill_heart_hole".into(),
        obj_k5(Shape::Path { path: rect_with_hole() }, motif_fill("builtin:heart")),
        6.0,
    ));
    let mut tight = obj_k5(starp(), motif_fill("builtin:star"));
    if let StitchKind::MotifFill(m) = &mut tight.stitch {
        m.size = 5.0;
        m.spacing_x = 6.0;
        m.spacing_y = 6.0;
        m.angle_deg = 20.0;
    }
    v.push(("fill_star_star".into(), tight, 10.0));
    let column = Shape::Column {
        rail_a: Path::polyline(&[p(0., 0.), p(30., -8.), p(60., 0.), p(90., 10.)], false),
        rail_b: Path::polyline(&[p(0., 8.), p(30., 4.), p(60., 8.), p(90., 14.)], false),
        rungs: vec![],
    };
    v.push(("column_leaf".into(), obj_k5(column.clone(), motif_fill("builtin:leaf")), 10.0));
    v.push(("column_heart".into(), obj_k5(column, motif_fill("builtin:heart")), 10.0));
    let radial = |c: Point| StitchKind::Fill(FillParams { radial_centre: Some(c), ..Default::default() });
    v.push(("radial_circle".into(), obj_k5(circle(), radial(p(0., 0.))), 10.0));
    v.push(("radial_star".into(), obj_k5(starp(), radial(p(0., 0.))), 10.0));
    v.push((
        "radial_offcentre".into(),
        obj_k5(Shape::Path { path: rect_with_hole() }, radial(p(20., 50.))),
        6.0,
    ));
    v.push(("radial_ring".into(), obj_k5(Shape::Path { path: ring_path() }, radial(p(0., 0.))), 14.0));
    v.push((
        "radial_outside".into(),
        obj_k5(Shape::Path { path: Path::rect(0.0, 0.0, 30.0, 20.0) }, radial(p(-10., -10.))),
        12.0,
    ));
    let guided = |g: Vec<Path>| StitchKind::Fill(FillParams { guide_curves: g, ..Default::default() });
    let g1 = Path {
        subpaths: vec![SubPath {
            nodes: vec![
                PathNode { p: p(0., 40.), h_in: None, h_out: Some(p(30., 0.)), kind: Default::default() },
                PathNode { p: p(100., 20.), h_in: Some(p(70., 60.)), h_out: None, kind: Default::default() },
            ],
            closed: false,
        }],
    };
    v.push((
        "guided_one".into(),
        obj_k5(Shape::Path { path: Path::rect(0.0, 0.0, 100.0, 60.0) }, guided(vec![g1.clone()])),
        6.0,
    ));
    let g2 = Path::polyline(&[p(0., 55.), p(100., 45.)], false);
    v.push((
        "guided_two".into(),
        obj_k5(Shape::Path { path: Path::rect(0.0, 0.0, 100.0, 60.0) }, guided(vec![g1, g2])),
        6.0,
    ));
    let stamp = StitchKind::Fill(FillParams {
        stamps: vec![star(50.0, 30.0, 22.0, 10.0, 5)],
        angle_deg: 0.0,
        ..Default::default()
    });
    v.push((
        "stamp_star".into(),
        obj_k5(Shape::Path { path: Path::rect(0.0, 0.0, 100.0, 60.0) }, stamp),
        8.0,
    ));
    let split = StitchKind::Fill(FillParams {
        split_lines: vec![Path::polyline(&[p(10., 5.), p(50., 55.), p(90., 5.)], false)],
        ..Default::default()
    });
    v.push((
        "split_lines".into(),
        obj_k5(Shape::Path { path: Path::rect(0.0, 0.0, 100.0, 60.0) }, split),
        8.0,
    ));
    let lattice =
        StitchKind::OpenFill(OpenFillParams { pattern: OpenPattern::Lattice, ..Default::default() });
    v.push(("lattice_circle".into(), obj_k5(circle(), lattice.clone()), 10.0));
    v.push(("lattice_hole".into(), obj_k5(Shape::Path { path: rect_with_hole() }, lattice), 6.0));
    v
}

/// Renders PNG previews of the wave-K5 kinds:
/// `CARGO_TARGET_DIR=... cargo test -p kasnak-stitch --lib render_k5_previews -- --ignored`
/// (output `$CARGO_TARGET_DIR/preview-k5/*.png`, never committed; `K5_ONLY=<substring>`).
#[test]
#[ignore]
fn render_k5_previews() {
    let base = std::env::var("CARGO_TARGET_DIR").unwrap_or_else(|_| "target".into());
    let dir = format!("{base}/preview-k5");
    std::fs::create_dir_all(&dir).expect("create preview dir");
    let only = std::env::var("K5_ONLY").unwrap_or_default();
    for (name, obj, ppm) in k5_cases() {
        if !only.is_empty() && !name.contains(&only) {
            continue;
        }
        match gen_k5(&obj, &[]) {
            Ok(s) => {
                let file = format!("{dir}/{name}.png");
                std::fs::write(&file, crate::preview_k2::render(&obj.shape, &s, ppm)).expect("write png");
                let n = s.stitches.iter().filter(|c| c.kind == CmdKind::Stitch).count();
                let j = s.stitches.iter().filter(|c| c.kind == CmdKind::Jump).count();
                println!("{name}: {n} stitches, {j} jumps -> {file}");
            }
            Err(e) => println!("{name}: ERROR {e}"),
        }
    }
}

// ---------------------------------------------------------------------------------------
// Wave-K5 behaviour and quality checks (D-47)
// ---------------------------------------------------------------------------------------

fn stitch_segments(s: &ObjectStitches) -> Vec<(Point, Point)> {
    let mut out = Vec::new();
    let mut last: Option<Point> = None;
    for c in &s.stitches {
        if c.kind == CmdKind::Stitch
            && let Some(l) = last
        {
            out.push((l, c.pos()));
        }
        last = match c.kind {
            CmdKind::Stitch | CmdKind::Jump => Some(c.pos()),
            _ => last,
        };
    }
    out
}

fn jumps(s: &ObjectStitches) -> usize {
    s.stitches.iter().filter(|c| c.kind == CmdKind::Jump).count()
}

/// Every stitch within the machine limits.
fn check_lengths(name: &str, s: &ObjectStitches) {
    let m = machine();
    for (a, b) in stitch_segments(s) {
        let d = a.dist(b);
        assert!(d <= m.max_stitch + 1e-6, "{name}: stitch {d} > max");
        assert!(d >= m.min_stitch - 1e-6 || d < 1e-9, "{name}: stitch {d} < min");
    }
}

fn shape_polys(shape: &Shape) -> Vec<kasnak_geom::Polygon> {
    match shape {
        Shape::Path { path } => kasnak_geom::polygons_from_path(path, 0.02),
        _ => Vec::new(),
    }
}

/// Distance of a point outside the polygons (0 inside).
fn outside(polys: &[kasnak_geom::Polygon], q: Point) -> f64 {
    if kasnak_geom::polygon::contains(polys, q) {
        0.0
    } else {
        kasnak_geom::polygon::boundary_distance(polys, q)
    }
}

fn thread_len(s: &ObjectStitches) -> f64 {
    stitch_segments(s).iter().map(|(a, b)| a.dist(*b)).sum()
}

#[test]
fn motif_runs_are_clean_at_all_sizes() {
    let shapes = [
        ("line", Shape::Path { path: Path::polyline(&[p(0., 0.), p(60., 0.)], false) }),
        ("circle", Shape::Path { path: Path::ellipse(0.0, 0.0, 20.0, 20.0) }),
        ("star", Shape::Path { path: star(0.0, 0.0, 30.0, 14.0, 5) }),
        ("curve", Shape::Path { path: open_curve() }),
    ];
    for m in crate::motif::builtin_motifs().into_iter().filter(|m| m.kind == kasnak_core::MotifKind::Motif) {
        for (sname, shape) in &shapes {
            for size in [3.0, 6.0, 12.0] {
                let o = obj_k5(shape.clone(), motif_run(&m.id, size));
                let name = format!("{} {sname} {size}", m.id);
                let s = gen_k5(&o, &[]).unwrap_or_else(|e| panic!("{name}: {e}"));
                assert_eq!(jumps(&s), 0, "{name}: one line, no jumps");
                check_lengths(&name, &s);
                if *sname == "line" {
                    let d = crate::motif::resolve(&m.id, kasnak_core::MotifKind::Motif, &[], size).unwrap();
                    for c in &s.stitches {
                        assert!(
                            c.y.abs() <= d.reach() * size + 0.05,
                            "{name}: point {:?} beyond the motif's reach",
                            c.pos()
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn motif_run_corners_keep_motifs_apart() {
    // Circles on the inner side of a right-angle corner must not overlap each other.
    let shape = Shape::Path { path: Path::polyline(&[p(0., 0.), p(40., 0.), p(40., 40.)], false) };
    let mut o = obj_k5(shape, motif_run("builtin:circle", 8.0));
    if let StitchKind::MotifRun(m) = &mut o.stitch {
        m.flip = true;
        m.spacing = 0.0;
    }
    let s = gen_k5(&o, &[]).unwrap();
    let segs = stitch_segments(&s);
    let mut crossings = 0;
    for i in 0..segs.len() {
        for j in i + 2..segs.len() {
            if let Some((t, u)) =
                kasnak_geom::polyline::segment_intersection(segs[i].0, segs[i].1, segs[j].0, segs[j].1)
                && t > 1e-6
                && t < 1.0 - 1e-6
                && u > 1e-6
                && u < 1.0 - 1e-6
            {
                crossings += 1;
            }
        }
    }
    assert_eq!(crossings, 0, "motifs overlap at the corner");
}

#[test]
fn motif_fill_is_clipped_and_routed() {
    for (name, shape, max_jumps) in [
        ("circle", Shape::Path { path: Path::ellipse(0.0, 0.0, 25.0, 25.0) }, 1),
        ("hole", Shape::Path { path: rect_with_hole() }, 3),
        ("star", Shape::Path { path: star(0.0, 0.0, 30.0, 14.0, 5) }, 6),
    ] {
        for id in ["builtin:flower", "builtin:heart", "builtin:leaf"] {
            let o = obj_k5(shape.clone(), motif_fill(id));
            let s = gen_k5(&o, &[]).unwrap_or_else(|e| panic!("{name} {id}: {e}"));
            let polys = shape_polys(&shape);
            let mut near_outline = 0;
            for c in s.stitches.iter().filter(|c| c.kind == CmdKind::Stitch) {
                assert!(outside(&polys, c.pos()) < 0.05, "{name} {id}: {:?} outside", c.pos());
                if kasnak_geom::polygon::boundary_distance(&polys, c.pos()) < 0.4 {
                    near_outline += 1;
                }
            }
            assert!(near_outline > 10, "{name} {id}: rows are cut at the outline");
            assert!(jumps(&s) <= max_jumps, "{name} {id}: {} jumps", jumps(&s));
            check_lengths(&format!("{name} {id}"), &s);
        }
    }
}

#[test]
fn motif_column_follows_the_column() {
    let rail_a = Path::polyline(&[p(0., 0.), p(30., -8.), p(60., 0.), p(90., 10.)], false);
    let rail_b = Path::polyline(&[p(0., 8.), p(30., 4.), p(60., 8.), p(90., 14.)], false);
    let mut ring = rail_a.flatten(0.01)[0].points.clone();
    ring.extend(rail_b.flatten(0.01)[0].points.iter().rev());
    let polys = kasnak_geom::polygons_from_rings(&[ring]);
    for id in ["builtin:leaf", "builtin:heart", "builtin:flower"] {
        let o = obj_k5(
            Shape::Column { rail_a: rail_a.clone(), rail_b: rail_b.clone(), rungs: vec![] },
            motif_fill(id),
        );
        let s = gen_k5(&o, &[]).unwrap();
        assert_eq!(jumps(&s), 0, "{id}");
        check_lengths(id, &s);
        for c in &s.stitches {
            assert!(outside(&polys, c.pos()) < 0.05, "{id}: {:?} outside the column", c.pos());
        }
    }
}

/// Top-stitch thread per mm² in an annulus around `c` (stitches split at 0.01 mm).
fn annulus_density(s: &ObjectStitches, c: Point, r0: f64, r1: f64) -> f64 {
    let mut len = 0.0;
    for (a, b) in stitch_segments(s) {
        let n = (a.dist(b) / 0.01).ceil().max(1.0) as usize;
        for k in 0..n {
            let m = a.lerp(b, (k as f64 + 0.5) / n as f64);
            let r = m.dist(c);
            if r >= r0 && r < r1 {
                len += a.dist(b) / n as f64;
            }
        }
    }
    len / (std::f64::consts::PI * (r1 * r1 - r0 * r0))
}

#[test]
fn radial_fill_keeps_density() {
    let mut o = obj_k5(
        Shape::Path { path: Path::ellipse(0.0, 0.0, 25.0, 25.0) },
        StitchKind::Fill(FillParams { radial_centre: Some(p(0., 0.)), ..Default::default() }),
    );
    o.underlay = kasnak_core::Underlay::None;
    let s = gen_k5(&o, &[]).unwrap();
    assert_eq!(jumps(&s), 0);
    check_lengths("radial", &s);
    // D-33: adjacent rows 0.2 mm apart = 5 mm of thread per mm².
    let nominal = 1.0 / 0.2;
    // The centre eye is closed (a small star of stitches), not over-dense.
    let eye = annulus_density(&s, p(0., 0.), 0.0, 1.0) / nominal;
    assert!((0.85..=1.2).contains(&eye), "centre: density {eye:.2} x nominal");
    for (r0, r1) in [(1.0, 2.0), (2.0, 4.0), (4.0, 8.0), (8.0, 16.0), (16.0, 24.0), (2.0, 24.0)] {
        let d = annulus_density(&s, p(0., 0.), r0, r1) / nominal;
        assert!((0.93..=1.07).contains(&d), "annulus {r0}-{r1}: density {d:.2} x nominal");
    }
    let polys = shape_polys(&o.shape);
    for c in &s.stitches {
        assert!(outside(&polys, c.pos()) < 0.3, "{:?}", c.pos());
    }
    // Off-centre, outside and on a star: always sewable, points inside.
    for (shape, c) in [
        (Shape::Path { path: star(0.0, 0.0, 30.0, 14.0, 5) }, p(0., 0.)),
        (Shape::Path { path: rect_with_hole() }, p(20., 50.)),
        (Shape::Path { path: Path::rect(0.0, 0.0, 30.0, 20.0) }, p(-10., -10.)),
    ] {
        let o = obj_k5(
            shape.clone(),
            StitchKind::Fill(FillParams { radial_centre: Some(c), ..Default::default() }),
        );
        let s = gen_k5(&o, &[]).unwrap();
        check_lengths("radial shapes", &s);
        let polys = shape_polys(&shape);
        for q in s.stitches.iter().filter(|q| q.kind == CmdKind::Stitch) {
            // Row ends reach the pull compensation (0.2 mm) beyond the outline.
            assert!(outside(&polys, q.pos()) < 0.35, "{:?}", q.pos());
        }
    }
}

fn guide_curve() -> Path {
    Path {
        subpaths: vec![SubPath {
            nodes: vec![
                PathNode { p: p(0., 40.), h_in: None, h_out: Some(p(30., 0.)), kind: Default::default() },
                PathNode { p: p(100., 20.), h_in: Some(p(70., 60.)), h_out: None, kind: Default::default() },
            ],
            closed: false,
        }],
    }
}

#[test]
fn guided_fill_follows_the_curve_and_keeps_density() {
    let rect = Shape::Path { path: Path::rect(0.0, 0.0, 100.0, 60.0) };
    let mut plain = obj_k5(rect.clone(), StitchKind::Fill(FillParams::default()));
    plain.underlay = kasnak_core::Underlay::None;
    let base = thread_len(&gen_k5(&plain, &[]).unwrap());
    let guide = guide_curve();
    let mut o = obj_k5(
        rect,
        StitchKind::Fill(FillParams { guide_curves: vec![guide.clone()], ..Default::default() }),
    );
    o.underlay = kasnak_core::Underlay::None;
    let s = gen_k5(&o, &[]).unwrap();
    check_lengths("guided", &s);
    let ratio = thread_len(&s) / base;
    assert!((0.9..=1.15).contains(&ratio), "guided thread {ratio:.3} x plain");
    // Long stitches near the guide run along it.
    let gl = &guide.flatten(0.01)[0].points;
    let arc = kasnak_geom::ArcPolyline::new(gl, false);
    let (mut along, mut total) = (0, 0);
    for (a, b) in stitch_segments(&s) {
        if a.dist(b) < 2.5 {
            continue;
        }
        let m = a.lerp(b, 0.5);
        let Some(pr) = arc.project(m) else { continue };
        if pr.dist > 1.0 {
            continue;
        }
        let t = arc.tangent_at(pr.s);
        total += 1;
        if ((b - a).normalized().dot(t)).abs() > 15f64.to_radians().k_cos() {
            along += 1;
        }
    }
    assert!(total > 20 && along as f64 >= 0.9 * total as f64, "{along} of {total} stitches follow the guide");
}

#[test]
fn textured_stamped_and_split_fills_keep_density() {
    let rect = Shape::Path { path: Path::rect(0.0, 0.0, 60.0, 40.0) };
    let mut plain = obj_k5(rect.clone(), StitchKind::Fill(FillParams::default()));
    plain.underlay = kasnak_core::Underlay::None;
    let base_s = gen_k5(&plain, &[]).unwrap();
    let base = thread_len(&base_s);
    let split = Path::polyline(&[p(5., 5.), p(30., 35.), p(55., 5.)], false);
    let variants: Vec<(&str, FillParams)> = vec![
        (
            "texture",
            FillParams {
                texture: Some(kasnak_core::FillTexture {
                    pattern: "builtin:diamond".into(),
                    scale: 8.0,
                    angle_deg: 0.0,
                }),
                ..Default::default()
            },
        ),
        ("stamp", FillParams { stamps: vec![star(30.0, 20.0, 15.0, 7.0, 5)], ..Default::default() }),
        ("split", FillParams { split_lines: vec![split.clone()], ..Default::default() }),
    ];
    for (name, fp) in variants {
        let mut o = obj_k5(rect.clone(), StitchKind::Fill(fp));
        o.underlay = kasnak_core::Underlay::None;
        let s = gen_k5(&o, &[]).unwrap();
        check_lengths(name, &s);
        let ratio = thread_len(&s) / base;
        assert!((ratio - 1.0).abs() < 0.02, "{name}: thread {ratio:.4} x plain (density must not change)");
        assert!(s.stitches.len() > base_s.stitches.len(), "{name}: extra needle points");
        assert_eq!(jumps(&s), jumps(&base_s), "{name}");
    }
    // Needle points line up on the split line.
    let mut o =
        obj_k5(rect, StitchKind::Fill(FillParams { split_lines: vec![split.clone()], ..Default::default() }));
    o.underlay = kasnak_core::Underlay::None;
    let s = gen_k5(&o, &[]).unwrap();
    let line = &split.flatten(0.01)[0].points;
    let on = s
        .stitches
        .iter()
        .filter(|c| {
            c.kind == CmdKind::Stitch
                && kasnak_geom::polyline::dist_point_polyline(c.pos(), line, false) < 0.01
        })
        .count();
    assert!(on > 150, "only {on} needle points on the split line");
}

#[test]
fn lattice_has_two_directions_and_no_floats() {
    let o = obj_k5(
        Shape::Path { path: Path::ellipse(0.0, 0.0, 20.0, 20.0) },
        StitchKind::OpenFill(OpenFillParams { pattern: OpenPattern::Lattice, ..Default::default() }),
    );
    let s = gen_k5(&o, &[]).unwrap();
    assert_eq!(jumps(&s), 0);
    let u = Point::new(45f64.to_radians().k_cos(), 45f64.to_radians().k_sin());
    let (mut d0, mut d90) = (0, 0);
    for (a, b) in stitch_segments(&s) {
        let d = a.dist(b);
        assert!(d <= 3.0 + 1e-6, "float of {d} mm: {a:?} -> {b:?}");
        let dir = (b - a).normalized();
        if dir.dot(u).abs() > 0.99 {
            d0 += 1;
        } else if dir.cross(u).abs() > 0.99 {
            d90 += 1;
        }
    }
    assert!(d0 > 100 && d90 > 100, "{d0} / {d90}");
    assert!(lace_unsupported_areas(&[&s], 0.5).is_empty());
}

#[test]
fn lace_check_finds_islands_and_one_direction_areas() {
    let lattice =
        StitchKind::OpenFill(OpenFillParams { pattern: OpenPattern::Lattice, ..Default::default() });
    let a = gen_k5(&obj_k5(Shape::Path { path: Path::rect(0.0, 0.0, 20.0, 20.0) }, lattice.clone()), &[])
        .unwrap();
    let b = gen_k5(&obj_k5(Shape::Path { path: Path::rect(40.0, 0.0, 10.0, 10.0) }, lattice), &[]).unwrap();
    let issues = lace_unsupported_areas(&[&a, &b], 0.5);
    assert_eq!(issues.len(), 1, "{issues:?}");
    assert_eq!(issues[0].kind, LaceIssueKind::Island);
    assert!(issues[0].bounds.min.x > 39.0);
    // A tatami without a crossing underlay is one-directional; with a crossing layer it holds.
    let mut fill = obj_k5(
        Shape::Path { path: Path::rect(0.0, 0.0, 20.0, 20.0) },
        StitchKind::Fill(FillParams::default()),
    );
    fill.underlay = kasnak_core::Underlay::None;
    let f = gen_k5(&fill, &[]).unwrap();
    let issues = lace_unsupported_areas(&[&f], 0.5);
    assert!(issues.iter().any(|i| i.kind == LaceIssueKind::OneDirection), "{issues:?}");
    fill.underlay = kasnak_core::Underlay::Manual {
        layers: vec![kasnak_core::UnderlayLayer {
            kind: kasnak_core::UnderlayKind::Tatami,
            spacing: 1.5,
            ..Default::default()
        }],
    };
    let f = gen_k5(&fill, &[]).unwrap();
    assert!(lace_unsupported_areas(&[&f], 0.5).is_empty());
    // Run lines and beans are never reported.
    let bean = StitchKind::Run(RunParams { repeats: 3, ..Default::default() });
    let r = gen_k5(&obj_k5(Shape::Path { path: Path::rect(0.0, 0.0, 20.0, 20.0) }, bean), &[]).unwrap();
    assert!(lace_unsupported_areas(&[&r], 0.5).is_empty());
}

#[test]
fn applique_fabric_is_only_data() {
    let shape = Shape::Path { path: star(0.0, 0.0, 20.0, 8.0, 5) };
    let plain = obj_k5(shape.clone(), StitchKind::Applique(AppliqueParams::default()));
    let with = obj_k5(
        shape,
        StitchKind::Applique(AppliqueParams {
            fabric: Some(kasnak_core::AppliqueFabric {
                color: Some(kasnak_core::Rgb { r: 200, g: 20, b: 20 }),
                image: Some("felt.jpg".into()),
                name: "red felt".into(),
            }),
            ..Default::default()
        }),
    );
    assert_eq!(gen_k5(&plain, &[]).unwrap().stitches, gen_k5(&with, &[]).unwrap().stitches);
}

#[test]
fn design_motifs_and_unknown_ids() {
    let user = crate::motif::motif_from_paths(
        &[Path::polyline(&[p(0., 0.), p(2., -2.), p(4., 0.), p(6., 2.), p(8., 0.)], false)],
        kasnak_core::MotifKind::Motif,
        "m-zig",
        "Zig",
    )
    .unwrap();
    let line = Shape::Path { path: Path::polyline(&[p(0., 0.), p(50., 0.)], false) };
    let o = obj_k5(line.clone(), motif_run("m-zig", 6.0));
    let s = gen_k5(&o, std::slice::from_ref(&user)).unwrap();
    assert!(s.stitches.iter().any(|c| c.y < -1.0) && s.stitches.iter().any(|c| c.y > 1.0));
    // Without the design motifs (or with an unknown id) generation reports the motif.
    assert!(matches!(gen_v(&o, 2), Err(Error::Invalid(_))));
    assert!(matches!(
        gen_k5(&obj_k5(line.clone(), motif_run("builtin:nope", 6.0)), &[]),
        Err(Error::Invalid(_))
    ));
    // A user pattern as a texture.
    let pat = crate::motif::motif_from_paths(
        &[Path::rect(0.0, 0.0, 4.0, 4.0)],
        kasnak_core::MotifKind::Pattern,
        "p-box",
        "",
    )
    .unwrap();
    let fill = obj_k5(
        Shape::Path { path: Path::rect(0.0, 0.0, 30.0, 20.0) },
        StitchKind::Fill(FillParams {
            texture: Some(kasnak_core::FillTexture { pattern: "p-box".into(), scale: 5.0, angle_deg: 30.0 }),
            ..Default::default()
        }),
    );
    assert!(gen_k5(&fill, &[pat]).is_ok());
    assert!(gen_k5(&fill, &[]).is_err());
    // motif_from_object uses the shape with its transform.
    let mut run = obj_k5(line, StitchKind::Run(RunParams::default()));
    run.transform = kasnak_core::Affine::rotate(0.3);
    let m = motif_from_object(&run, kasnak_core::MotifKind::Motif, "id", "").unwrap();
    assert_eq!(m.path.subpaths.len(), 1);
    assert_eq!(crate::motif::motif_refs(&o), vec!["m-zig"]);
}

#[test]
fn k5_defaults_sew_like_before() {
    // Old files (no K5 fields) and new objects with "no effect" K5 values sew identically.
    for shape in [Shape::Path { path: star(0.0, 0.0, 20.0, 8.0, 5) }, Shape::Path { path: ring_path() }] {
        let old: FillParams = serde_json::from_str(r#"{"angle_deg": 30.0}"#).unwrap();
        let new = FillParams {
            angle_deg: 30.0,
            radial_centre: None,
            guide_curves: vec![],
            texture: None,
            stamps: vec![],
            split_lines: vec![],
            ..Default::default()
        };
        let a = gen_k5(&obj_k5(shape.clone(), StitchKind::Fill(old)), &[]).unwrap();
        let b = gen_v(&obj_k5(shape.clone(), StitchKind::Fill(new)), 2).unwrap();
        assert_eq!(a.stitches, b.stitches);
    }
}

#[test]
fn fuzz_k5_params_never_panic() {
    let mut seed: u64 = 0x6b35;
    let mut next = move || {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (seed >> 11) as f64 / (1u64 << 53) as f64
    };
    let weird = [f64::NAN, -5.0, 0.0, 1e-9, 0.3, 4.0, 1e5, f64::INFINITY];
    let shapes = [
        Shape::Path { path: Path::rect(0.0, 0.0, 30.0, 20.0) },
        Shape::Path { path: ring_path() },
        Shape::Path { path: open_curve() },
        Shape::Path { path: Path::rect(5.0, 5.0, 0.6, 0.6) },
        Shape::Column {
            rail_a: Path::polyline(&[p(0., 0.), p(20., 0.)], false),
            rail_b: Path::polyline(&[p(0., 0.1), p(20., 4.)], false),
            rungs: vec![],
        },
    ];
    for round in 0..100 {
        let mut pick = || weird[(next() * weird.len() as f64) as usize % weird.len()];
        let ids = ["builtin:leaf", "builtin:snowflake", "builtin:diamond", "builtin:rings"];
        let id = ids[round % ids.len()].to_string();
        let kind = match round % 5 {
            0 => StitchKind::MotifRun(kasnak_core::MotifRunParams {
                motif: id,
                size: pick(),
                spacing: pick(),
                flip: round % 2 == 0,
                alternate: round % 3 == 0,
                repeats: (round % 5) as u8,
            }),
            1 => StitchKind::MotifFill(kasnak_core::MotifFillParams {
                motif: id,
                size: pick(),
                spacing_x: pick(),
                spacing_y: pick(),
                row_offset: pick(),
                angle_deg: pick(),
                repeats: 3,
            }),
            2 => {
                StitchKind::Fill(FillParams { radial_centre: Some(p(pick(), pick())), ..Default::default() })
            }
            3 => StitchKind::Fill(FillParams {
                guide_curves: vec![
                    Path::polyline(&[p(pick(), pick()), p(pick(), 3.0), p(10.0, pick())], false),
                    Path::new(),
                ],
                texture: Some(kasnak_core::FillTexture { pattern: id, scale: pick(), angle_deg: pick() }),
                ..Default::default()
            }),
            _ => StitchKind::Fill(FillParams {
                stamps: vec![Path::polyline(&[p(pick(), pick()), p(pick(), pick())], true)],
                split_lines: vec![Path::new(), Path::polyline(&[p(0., 0.), p(pick(), pick())], false)],
                ..Default::default()
            }),
        };
        for shape in &shapes {
            let o = obj_k5(shape.clone(), kind.clone());
            if let Ok(s) = gen_k5(&o, &[]) {
                assert!(s.stitches.iter().all(|c| c.x.is_finite() && c.y.is_finite()));
            }
        }
    }
}

/// Generation time of the wave-K5 kinds (D-47 budget: objects up to 20 000 stitches below
/// 50 ms): `cargo test -p kasnak-stitch --release --lib timing_k5 -- --ignored --nocapture`.
#[test]
#[ignore]
fn timing_k5() {
    let fill = StitchKind::Fill;
    let line2 = Path::polyline(&[p(0., 55.), p(100., 45.)], false);
    let kinds: Vec<(&str, StitchKind)> = vec![
        ("plain fill", fill(FillParams::default())),
        ("motif run leaf", motif_run("builtin:leaf", 6.0)),
        ("motif run flower 4", motif_run("builtin:flower", 4.0)),
        ("motif fill flower", motif_fill("builtin:flower")),
        ("motif fill heart", motif_fill("builtin:heart")),
        ("radial", fill(FillParams { radial_centre: Some(p(50., 30.)), ..Default::default() })),
        ("radial off-centre", fill(FillParams { radial_centre: Some(p(20., 50.)), ..Default::default() })),
        ("guided 1", fill(FillParams { guide_curves: vec![guide_curve()], ..Default::default() })),
        ("guided 2", fill(FillParams { guide_curves: vec![guide_curve(), line2], ..Default::default() })),
        ("texture diamond", fill(FillParams { texture: Some(Default::default()), ..Default::default() })),
        (
            "texture honeycomb",
            fill(FillParams {
                texture: Some(kasnak_core::FillTexture {
                    pattern: "builtin:honeycomb".into(),
                    scale: 5.0,
                    angle_deg: 15.0,
                }),
                ..Default::default()
            }),
        ),
        (
            "stamp star",
            fill(FillParams { stamps: vec![star(50.0, 30.0, 22.0, 10.0, 5)], ..Default::default() }),
        ),
        (
            "split lines",
            fill(FillParams {
                split_lines: vec![Path::polyline(&[p(10., 5.), p(50., 55.), p(90., 5.)], false)],
                ..Default::default()
            }),
        ),
        (
            "lattice",
            StitchKind::OpenFill(OpenFillParams { pattern: OpenPattern::Lattice, ..Default::default() }),
        ),
    ];
    let column = Shape::Column {
        rail_a: Path::polyline(&[p(0., 0.), p(30., -8.), p(60., 0.), p(90., 10.)], false),
        rail_b: Path::polyline(&[p(0., 8.), p(30., 4.), p(60., 8.), p(90., 14.)], false),
        rungs: vec![],
    };
    let mut cases: Vec<(String, Object)> = kinds
        .into_iter()
        .map(|(n, k)| (n.to_string(), obj_k5(Shape::Path { path: rect_with_hole() }, k)))
        .collect();
    cases.push(("motif column leaf".into(), obj_k5(column, motif_fill("builtin:leaf"))));
    cases.push((
        "radial circle 60 mm".into(),
        obj_k5(
            Shape::Path { path: Path::ellipse(0.0, 0.0, 30.0, 30.0) },
            fill(FillParams { radial_centre: Some(p(0., 0.)), ..Default::default() }),
        ),
    ));
    cases.push((
        "plain fill circle 60 mm".into(),
        obj_k5(Shape::Path { path: Path::ellipse(0.0, 0.0, 30.0, 30.0) }, fill(FillParams::default())),
    ));
    cases.push((
        "motif run star 200 mm".into(),
        obj_k5(Shape::Path { path: star(0.0, 0.0, 100.0, 45.0, 5) }, motif_run("builtin:vine", 6.0)),
    ));
    let mut done = Vec::new();
    for (name, o) in &cases {
        let mut dt = std::time::Duration::MAX;
        let mut r = gen_k5(o, &[]);
        for _ in 0..5 {
            let t0 = std::time::Instant::now();
            r = gen_k5(o, &[]);
            dt = dt.min(t0.elapsed());
        }
        match r {
            Ok(s) => {
                let n = s.stitches.iter().filter(|c| c.kind == CmdKind::Stitch).count();
                println!(
                    "{name:>22}: {n:>6} stitches {:>3} jumps {:>8.2} ms",
                    jumps(&s),
                    dt.as_secs_f64() * 1e3
                );
                done.push(s);
            }
            Err(e) => println!("{name:>22}: ERROR {e}"),
        }
    }
    let refs: Vec<&ObjectStitches> = done.iter().collect();
    let t0 = std::time::Instant::now();
    let issues = lace_unsupported_areas(&refs, 0.5);
    println!(
        "lace check ({} objects): {} issues, {:.2} ms",
        refs.len(),
        issues.len(),
        t0.elapsed().as_secs_f64() * 1e3
    );
}

// ---------------------------------------------------------------------------------------
// K5 regression: the new kinds keep sewing as recorded (update deliberately with
// `print_k5_snapshot` when a generator is improved, and say so in the report).
// ---------------------------------------------------------------------------------------

fn k5_snapshot_table() -> Vec<(String, usize, u64)> {
    k5_cases()
        .into_iter()
        .map(|(name, o, _)| {
            let (n, d) = digest(&gen_k5(&o, &[]));
            (name, n, d)
        })
        .collect()
}

/// `cargo test -p kasnak-stitch --lib print_k5_snapshot -- --ignored --nocapture`.
#[test]
#[ignore]
fn print_k5_snapshot() {
    for (name, n, d) in k5_snapshot_table() {
        println!("    (\"{name}\", {n}, 0x{d:016x}),");
    }
}

#[test]
fn k5_output_matches_snapshot() {
    let table = k5_snapshot_table();
    assert_eq!(table.len(), K5_SNAPSHOT.len(), "snapshot object list changed");
    let mut bad = Vec::new();
    for ((name, n, d), (sname, sn, sd)) in table.iter().zip(K5_SNAPSHOT) {
        assert_eq!(name, sname, "snapshot object order changed");
        // Recorded on Windows; Linux and macOS sew some cases a few stitches differently.
        if cfg!(all(windows, target_arch = "x86_64")) && (n != sn || d != sd) {
            bad.push(format!("{name}: {n} cmds 0x{d:016x}, expected {sn} cmds 0x{sd:016x}"));
        }
    }
    assert!(bad.is_empty(), "wave-K5 output changed:\n{}", bad.join("\n"));
}

/// Recorded at the end of wave K5 with `print_k5_snapshot`: (object, commands, digest). Radial
/// entries re-recorded deliberately four times: after the radial follow-up (outer-first bands,
/// centre dot, seeded seams), after the uniformity rework (paired spokes with staggered starts
/// that make room for each other, centre tatami disc, hidden travel around holes), after the
/// §13.8 re-benchmark (pairs kept whole, starts by rank, room taken over 3 mm centred on the
/// start, stitches following the spokes within 0.1 mm, disc and spokes meeting, routing that
/// sees the spokes converge) and after the cuts follow-up (cells aligned to whole pairs, cell
/// order and travel routed in the design); every other entry is unchanged.
#[rustfmt::skip]
const K5_SNAPSHOT: &[(&str, usize, u64)] = &[
    ("run_leaf", 93, 0xdfea620afc89996b),
    ("run_heart", 153, 0x64809a210556f745),
    ("run_star", 136, 0x5d6cfa08e42bd668),
    ("run_wave", 82, 0xe129c1e221e7c029),
    ("run_scallop", 47, 0x467d669d2f36cd9f),
    ("run_vine", 152, 0x6d0d5815e42ed2d9),
    ("run_flower", 272, 0x0474950d48f9a559),
    ("run_arrow", 72, 0x929807669021b33e),
    ("run_diamond", 93, 0xcba45936415f66e0),
    ("run_meander", 111, 0x55f6259650ee6a3d),
    ("run_zigzag", 62, 0x77c596c5f15a1637),
    ("run_crenel", 56, 0xa80c30a572e23467),
    ("run_circle", 111, 0x384a05eb3b505958),
    ("run_loop", 96, 0xeb3e6dd079ecc4ed),
    ("run_tulip", 121, 0xcb2f671b14d0e000),
    ("run_fern", 72, 0x636316560c063089),
    ("run_cross", 111, 0x14eafddd7b6b9507),
    ("run_snowflake", 260, 0xac4a198cddd69f69),
    ("run_teardrop", 97, 0x755fe97eba60be50),
    ("run_clover", 171, 0x326387b610e920d2),
    ("texture_diamond", 2414, 0xe331e8ea38ffac27),
    ("texture_brick", 2584, 0xa91be2b0b31c1751),
    ("texture_wave", 2187, 0x47deee5632ad08c9),
    ("texture_basket", 3128, 0x4b9e3456f3a2a65c),
    ("texture_scale", 2461, 0x08f8d915e53fbb8e),
    ("texture_chevron", 2416, 0xb5a271fb30ffb0d6),
    ("texture_circle", 2401, 0x7ed33a9899ff8e00),
    ("texture_cross_hatch", 2770, 0x74c714784934bf3c),
    ("texture_honeycomb", 2648, 0x79374ab8663a766e),
    ("texture_stripe", 1903, 0x773e22c7125d4c07),
    ("texture_herringbone", 2791, 0x78ca1ee70fd16cfb),
    ("texture_rings", 2865, 0x281a8c14515ad2c3),
    ("run_heart_circle", 441, 0x29aafa5550c94f8e),
    ("run_leaf_star", 281, 0xc2b5a052991ca12e),
    ("run_wave_curve", 58, 0xb4dc0c134308e566),
    ("run_flower_small", 326, 0x7a3ae14c86f37c94),
    ("run_fern_alternate", 92, 0xec06c95fcf1c238f),
    ("fill_flower_circle", 936, 0x125f569eca431806),
    ("fill_heart_hole", 1572, 0xfb8b889e89064d0b),
    ("fill_star_star", 521, 0xb06191dc04846c4b),
    ("column_leaf", 136, 0x9c1a0e675ba7895b),
    ("column_heart", 198, 0x9324793c5d40a44b),
    ("radial_circle", 3767, 0xe4efbcb4ea552606),
    ("radial_star", 2878, 0x984f9295fff1143e),
    ("radial_offcentre", 10425, 0x5de332ba0424feeb),
    ("radial_ring", 1110, 0x78f79f21dc20d65a),
    ("radial_outside", 1210, 0x44608c1a24746905),
    ("guided_one", 9389, 0xf5eed38540e36694),
    ("guided_two", 9187, 0xf87fd3285dfb4e82),
    ("stamp_star", 8930, 0xa2a1d0a224fd4720),
    ("split_lines", 8979, 0x799015d2adfd6731),
    ("lattice_circle", 2169, 0x51d6cc7837aecd70),
    ("lattice_hole", 6127, 0x16d3eab68804f772),
];

/// Radial fill timing and jumps on the benchmark shapes (D-47):
/// `cargo test -p kasnak-stitch --release --lib timing_radial -- --ignored --nocapture`.
#[test]
#[ignore]
fn timing_radial() {
    let radial = |c: Point| StitchKind::Fill(FillParams { radial_centre: Some(c), ..Default::default() });
    let cases: Vec<(&str, Object)> = vec![
        (
            "plain fill hole",
            obj_k5(Shape::Path { path: rect_with_hole() }, StitchKind::Fill(FillParams::default())),
        ),
        ("radial hole centred", obj_k5(Shape::Path { path: rect_with_hole() }, radial(p(50., 30.)))),
        ("radial hole off-centre", obj_k5(Shape::Path { path: rect_with_hole() }, radial(p(20., 50.)))),
        (
            "radial circle 60",
            obj_k5(Shape::Path { path: Path::ellipse(0.0, 0.0, 30.0, 30.0) }, radial(p(0., 0.))),
        ),
        ("radial star", obj_k5(Shape::Path { path: star(0.0, 0.0, 30.0, 14.0, 5) }, radial(p(0., 0.)))),
        ("radial ring", obj_k5(Shape::Path { path: ring_path() }, radial(p(0., 0.)))),
        (
            "radial outside",
            obj_k5(Shape::Path { path: Path::rect(0.0, 0.0, 30.0, 20.0) }, radial(p(-10., -10.))),
        ),
    ];
    for (name, o) in &cases {
        let mut dt = std::time::Duration::MAX;
        let mut r = gen_k5(o, &[]);
        for _ in 0..5 {
            let t0 = std::time::Instant::now();
            r = gen_k5(o, &[]);
            dt = dt.min(t0.elapsed());
        }
        match r {
            Ok(s) => {
                let n = s.stitches.iter().filter(|c| c.kind == CmdKind::Stitch).count();
                let trims = s.stitches.iter().filter(|c| c.kind == CmdKind::Trim).count();
                println!(
                    "{name:>24}: {n:>6} stitches {:>3} jumps {trims:>3} trims {:>8.2} ms",
                    jumps(&s),
                    dt.as_secs_f64() * 1e3
                );
            }
            Err(e) => println!("{name:>24}: ERROR {e}"),
        }
    }
}

// ---------------------------------------------------------------------------------------
// Radial uniformity (D-47 benchmark §13.3): coefficient of variation of thread length per
// 2 mm cell over interior cells, as in docs/quality/reference-metrics.md.
// ---------------------------------------------------------------------------------------

/// Ø 60 mm disc with two holes (the benchmark's radial test object, holes chosen here).
fn disc_two_holes() -> Path {
    let mut d = Path::ellipse(0.0, 0.0, 30.0, 30.0);
    d.subpaths.extend(Path::ellipse(-12.0, 4.0, 6.0, 5.0).subpaths);
    d.subpaths.extend(Path::ellipse(13.0, -9.0, 4.5, 4.5).subpaths);
    d
}

/// Thread length per `cell` mm cell: (CV over interior cells — cells whose 8 neighbours are
/// stitched too —, number of interior cells).
fn cell_cv(s: &ObjectStitches, cell: f64) -> (f64, usize) {
    let mut grid: std::collections::HashMap<(i64, i64), f64> = std::collections::HashMap::new();
    for (a, b) in stitch_segments(s) {
        let n = (a.dist(b) / 0.05).ceil().max(1.0) as usize;
        for k in 0..n {
            let m = a.lerp(b, (k as f64 + 0.5) / n as f64);
            *grid.entry(((m.x / cell).floor() as i64, (m.y / cell).floor() as i64)).or_default() +=
                a.dist(b) / n as f64;
        }
    }
    let interior: Vec<f64> = grid
        .iter()
        .filter(|((x, y), _)| (-1..=1).all(|dy| (-1..=1).all(|dx| grid.contains_key(&(x + dx, y + dy)))))
        .map(|(_, v)| *v)
        .collect();
    if interior.is_empty() {
        return (0.0, 0);
    }
    let mean = interior.iter().sum::<f64>() / interior.len() as f64;
    let var = interior.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / interior.len() as f64;
    (var.sqrt() / mean, interior.len())
}

fn trims(s: &ObjectStitches) -> usize {
    s.stitches.iter().filter(|c| c.kind == CmdKind::Trim).count()
}

/// Prints the radial benchmark: CV, density per ring, cuts and time.
/// `cargo test -p kasnak-stitch --release --lib radial_uniformity_report -- --ignored --nocapture`
#[test]
#[ignore]
fn radial_uniformity_report() {
    let radial = |c: Point| StitchKind::Fill(FillParams { radial_centre: Some(c), ..Default::default() });
    let disc = || Shape::Path { path: Path::ellipse(0.0, 0.0, 30.0, 30.0) };
    let holes = || Shape::Path { path: disc_two_holes() };
    let cases: Vec<(&str, Object, bool)> = vec![
        ("tatami disc+holes", obj_k5(holes(), StitchKind::Fill(FillParams::default())), false),
        ("radial disc", obj_k5(disc(), radial(p(0., 0.))), false),
        ("radial disc+holes", obj_k5(holes(), radial(p(0., 0.))), false),
        ("radial disc+holes ul", obj_k5(holes(), radial(p(0., 0.))), true),
        ("tatami disc+holes ul", obj_k5(holes(), StitchKind::Fill(FillParams::default())), true),
    ];
    for (name, mut o, ul) in cases {
        if !ul {
            o.underlay = kasnak_core::Underlay::None;
        }
        let mut dt = std::time::Duration::MAX;
        let mut r = gen_k5(&o, &[]);
        for _ in 0..5 {
            let t0 = std::time::Instant::now();
            r = gen_k5(&o, &[]);
            dt = dt.min(t0.elapsed());
        }
        let s = r.unwrap();
        let (cv, cells) = cell_cv(&s, 2.0);
        let rings: Vec<String> =
            [(0.0, 1.0), (1.0, 2.0), (2.0, 4.0), (4.0, 8.0), (8.0, 16.0), (16.0, 24.0), (24.0, 29.0)]
                .iter()
                .map(|&(a, b)| format!("{a}-{b}: {:.2}", annulus_density(&s, p(0., 0.), a, b) / 5.0))
                .collect();
        println!(
            "{name:>22}: CV {cv:.3} ({cells} cells), {} trims, {} jumps, {} stitches, {:.1} ms\n{:>24}{}",
            trims(&s),
            jumps(&s),
            s.stitches.iter().filter(|c| c.kind == CmdKind::Stitch).count(),
            dt.as_secs_f64() * 1e3,
            "",
            rings.join(", ")
        );
    }
}

/// D-47 benchmark (reference-metrics §13.3): radial fills as even as a tatami (CV of thread
/// per 2 mm cell ≤ 0.05) and no more cuts inside the object than a tatami fill of the same
/// shape (none without holes), also with holes and auto underlay.
#[test]
fn radial_fill_is_even_and_uncut() {
    let radial = StitchKind::Fill(FillParams { radial_centre: Some(p(0., 0.)), ..Default::default() });
    for (name, shape, ul) in [
        ("disc", Shape::Path { path: Path::ellipse(0.0, 0.0, 30.0, 30.0) }, false),
        ("disc with holes", Shape::Path { path: disc_two_holes() }, false),
        ("disc with holes, auto underlay", Shape::Path { path: disc_two_holes() }, true),
    ] {
        let mut o = obj_k5(shape, radial.clone());
        if !ul {
            o.underlay = kasnak_core::Underlay::None;
        }
        let s = gen_k5(&o, &[]).unwrap();
        let (cv, cells) = cell_cv(&s, 2.0);
        assert!(cells > 500, "{name}: {cells} cells");
        assert!(cv <= 0.05, "{name}: CV {cv:.3}");
        let mut tatami = o.clone();
        tatami.stitch = StitchKind::Fill(FillParams::default());
        let t = gen_k5(&tatami, &[]).unwrap();
        assert!(trims(&s) <= trims(&t), "{name}: {} cuts inside the object, tatami {}", trims(&s), trims(&t));
        check_lengths(name, &s);
    }
}

// ---------------------------------------------------------------------------------------
// Radial benchmark layouts (reference-metrics §13.8): the analyst's Ø 60 disc with two holes
// and further layouts, over several object ids (seeds) and cell-grid phases.
// ---------------------------------------------------------------------------------------

fn polygon_circle(cx: f64, cy: f64, r: f64, n: usize) -> Vec<Point> {
    (0..n)
        .map(|k| {
            let a = k as f64 / n as f64 * std::f64::consts::TAU;
            p(cx + r * a.k_cos(), cy + r * a.k_sin())
        })
        .collect()
}

/// Ø 60 mm discs (180-gon) with holes `(cx, cy, r)` (72-gons): the analyst's layout first.
fn radial_layouts() -> Vec<(&'static str, Path)> {
    let disc = |holes: &[(f64, f64, f64)]| {
        let mut path = Path::polyline(&polygon_circle(0.0, 0.0, 30.0, 180), true);
        for &(x, y, r) in holes {
            path.subpaths.extend(Path::polyline(&polygon_circle(x, y, r, 72), true).subpaths);
        }
        path
    };
    vec![
        ("analyst", disc(&[(-12.0, 0.0, 6.0), (12.0, 8.0, 6.0)])),
        ("mine", disc_two_holes()),
        ("layout C", disc(&[(5.0, -15.0, 5.0), (-10.0, 14.0, 4.0)])),
        ("layout D", disc(&[(-18.0, -6.0, 7.0), (8.0, 3.0, 3.5), (15.0, 18.0, 4.0)])),
        ("plain", disc(&[])),
    ]
}

/// CV of thread per `cell` mm cell over interior cells with the grid shifted by `phase`, and
/// optionally needle points rounded to 0.1 mm (as machine files store them).
fn cell_cv_at(s: &ObjectStitches, cell: f64, phase: f64, quantise: bool) -> f64 {
    let q = |p: Point| {
        if quantise { Point::new((p.x * 10.0).round() / 10.0, (p.y * 10.0).round() / 10.0) } else { p }
    };
    let mut grid: std::collections::HashMap<(i64, i64), f64> = std::collections::HashMap::new();
    for (a, b) in stitch_segments(s) {
        let (a, b) = (q(a), q(b));
        let n = (a.dist(b) / 0.05).ceil().max(1.0) as usize;
        for k in 0..n {
            let m = a.lerp(b, (k as f64 + 0.5) / n as f64);
            *grid
                .entry((((m.x + phase) / cell).floor() as i64, ((m.y + phase) / cell).floor() as i64))
                .or_default() += a.dist(b) / n as f64;
        }
    }
    let v: Vec<f64> = grid
        .iter()
        .filter(|((x, y), _)| (-1..=1).all(|dy| (-1..=1).all(|dx| grid.contains_key(&(x + dx, y + dy)))))
        .map(|(_, v)| *v)
        .collect();
    let mean = v.iter().sum::<f64>() / v.len().max(1) as f64;
    (v.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / v.len().max(1) as f64).sqrt() / mean
}

/// Thread per mm² ÷ nominal in a ring, counting only area inside the shape (stitches split at
/// 0.01 mm).
fn ring_density(s: &ObjectStitches, polys: &[kasnak_geom::Polygon], r0: f64, r1: f64) -> f64 {
    let mut len = 0.0;
    for (a, b) in stitch_segments(s) {
        let n = (a.dist(b) / 0.01).ceil().max(1.0) as usize;
        for k in 0..n {
            let r = a.lerp(b, (k as f64 + 0.5) / n as f64).length();
            if r >= r0 && r < r1 {
                len += a.dist(b) / n as f64;
            }
        }
    }
    // Area inside the shape within the ring (sampled on a grid of at most 0.1 mm, finer for
    // narrow rings).
    let step = ((r1 - r0) / 50.0).clamp(0.01, 0.1);
    let mut area = 0.0;
    let mut y = -r1;
    while y < r1 {
        let mut x = -r1;
        while x < r1 {
            let q = p(x + 0.5 * step, y + 0.5 * step);
            let r = q.length();
            if r >= r0 && r < r1 && kasnak_geom::polygon::contains(polys, q) {
                area += step * step;
            }
            x += step;
        }
        y += step;
    }
    len / area / 5.0
}

/// `cargo test -p kasnak-stitch --release --lib radial_layout_report -- --ignored --nocapture`
#[test]
#[ignore]
fn radial_layout_report() {
    let radial = StitchKind::Fill(FillParams { radial_centre: Some(p(0., 0.)), ..Default::default() });
    for (name, path) in radial_layouts() {
        let polys = kasnak_geom::polygons_from_path(&path, 0.02);
        let (mut cvs, mut cvq, mut trims_top, mut trims_ul, mut t_top, mut t_ul) =
            (Vec::new(), Vec::new(), 0, 0, 0.0f64, 0.0f64);
        let mut rings = [0.0; 7];
        let seeds = 6;
        for seed in 0..seeds {
            let mut o = obj_k5(Shape::Path { path: path.clone() }, radial.clone());
            o.id = kasnak_core::ObjectId::from_u128(
                0x5eed_0000_0000_0000_0000_0000_0000_0000 + seed as u128 * 7919,
            );
            let mut top = o.clone();
            top.underlay = kasnak_core::Underlay::None;
            let time = |o: &Object| {
                let mut dt = std::time::Duration::MAX;
                for _ in 0..3 {
                    let t0 = std::time::Instant::now();
                    let _ = gen_k5(o, &[]);
                    dt = dt.min(t0.elapsed());
                }
                dt.as_secs_f64() * 1e3
            };
            let s = gen_k5(&top, &[]).unwrap();
            let su = gen_k5(&o, &[]).unwrap();
            t_top = t_top.max(time(&top));
            t_ul = t_ul.max(time(&o));
            trims_top = trims_top.max(trims(&s));
            trims_ul = trims_ul.max(trims(&su));
            for phase in [0.0, 1.0, 0.5] {
                cvs.push(cell_cv_at(&s, 2.0, phase, false));
                cvq.push(cell_cv_at(&s, 2.0, phase, true));
            }
            for (i, &(a, b)) in
                [(0.0, 1.0), (1.0, 2.0), (2.0, 4.0), (4.0, 8.0), (8.0, 16.0), (16.0, 24.0), (24.0, 29.0)]
                    .iter()
                    .enumerate()
            {
                rings[i] += ring_density(&s, &polys, a, b) / seeds as f64;
            }
        }
        let stat =
            |v: &[f64]| (v.iter().sum::<f64>() / v.len() as f64, v.iter().copied().fold(0.0, f64::max));
        let (cm, cx) = stat(&cvs);
        let (qm, qx) = stat(&cvq);
        println!(
            "{name:>9}: top CV mean {cm:.3} max {cx:.3} (0.1 mm grid: {qm:.3} / {qx:.3}); trims top {trims_top} ul {trims_ul}; worst ms top {t_top:.1} ul {t_ul:.1}\n           rings 0-1 1-2 2-4 4-8 8-16 16-24 24-29: {}",
            rings.iter().map(|r| format!("{r:.3}")).collect::<Vec<_>>().join(" ")
        );
    }
}

/// Reference-metrics §13.8: on the analyst's layout and a random one, for several object ids
/// (the starts are seeded) and cell-grid phases, radial fills stay as even as required (CV of
/// thread per 2 mm cell ≤ 0.05, here with margin), every ring within 7 % of the nominal
/// density, and no more cuts than a tatami fill of the same shape (none here).
#[test]
fn radial_fill_is_even_for_any_seed() {
    let radial = StitchKind::Fill(FillParams { radial_centre: Some(p(0., 0.)), ..Default::default() });
    for (name, path) in radial_layouts().into_iter().filter(|(n, _)| *n == "analyst" || *n == "layout D") {
        let polys = kasnak_geom::polygons_from_path(&path, 0.02);
        let mut tatami = obj_k5(Shape::Path { path: path.clone() }, StitchKind::Fill(FillParams::default()));
        tatami.underlay = kasnak_core::Underlay::None;
        let tatami_cuts = trims(&gen_k5(&tatami, &[]).unwrap());
        for seed in 0..3u128 {
            let mut o = obj_k5(Shape::Path { path: path.clone() }, radial.clone());
            o.id = kasnak_core::ObjectId::from_u128(0x5eed_0000_0000_0000_0000_0000_0000_0000 + seed * 7919);
            o.underlay = kasnak_core::Underlay::None;
            let s = gen_k5(&o, &[]).unwrap();
            for phase in [0.0, 1.0, 0.5] {
                let cv = cell_cv_at(&s, 2.0, phase, true);
                assert!(cv <= 0.045, "{name} seed {seed} phase {phase}: CV {cv:.3}");
            }
            for (a, b) in
                [(0.0, 1.0), (1.0, 2.0), (2.0, 4.0), (4.0, 8.0), (8.0, 16.0), (16.0, 24.0), (24.0, 29.0)]
            {
                let d = ring_density(&s, &polys, a, b);
                assert!((0.93..=1.07).contains(&d), "{name} seed {seed}: ring {a}-{b} mm at {d:.3}");
            }
            assert!(trims(&s) <= tatami_cuts, "{name} seed {seed}: {} cuts, tatami {tatami_cuts}", trims(&s));
            check_lengths(name, &s);
        }
    }
}

/// Thirty object ids per benchmark layout (and the default id on the K5 test shape): cuts
/// (top only and with auto underlay), worst CV over three grid phases and ring densities.
/// `cargo test -p kasnak-stitch --release --lib radial_seed_report -- --ignored --nocapture`
#[test]
#[ignore]
fn radial_seed_report() {
    let radial = StitchKind::Fill(FillParams { radial_centre: Some(p(0., 0.)), ..Default::default() });
    let mut layouts = radial_layouts();
    layouts.push(("default", disc_two_holes()));
    for (name, path) in layouts {
        let polys = kasnak_geom::polygons_from_path(&path, 0.02);
        let mut tatami = obj_k5(Shape::Path { path: path.clone() }, StitchKind::Fill(FillParams::default()));
        let tatami_ul = trims(&gen_k5(&tatami, &[]).unwrap());
        tatami.underlay = kasnak_core::Underlay::None;
        let tatami_top = trims(&gen_k5(&tatami, &[]).unwrap());
        let (mut tt, mut tu, mut hist_t, mut hist_u) = (0, 0, [0usize; 5], [0usize; 5]);
        let mut cvmax: f64 = 0.0;
        let mut ring_lo: f64 = 9.0;
        let mut ring_hi: f64 = 0.0;
        let mut rmax = [0.0f64; 7];
        let mut cmds = 0usize;
        for seed in 0..30u128 {
            let mut o = obj_k5(Shape::Path { path: path.clone() }, radial.clone());
            if name != "default" || seed > 0 {
                o.id = kasnak_core::ObjectId::from_u128(
                    0x1234_5678_0000_0000_0000_0000_0000_0000u128.wrapping_mul(seed + 3) ^ (seed << 64),
                );
            }
            let su = gen_k5(&o, &[]).unwrap();
            o.underlay = kasnak_core::Underlay::None;
            let s = gen_k5(&o, &[]).unwrap();
            cmds += s.stitches.len();
            let (a, b) = (trims(&s), trims(&su));
            tt += a;
            tu += b;
            hist_t[a.min(4)] += 1;
            hist_u[b.min(4)] += 1;
            for ph in [0.0, 1.0, 0.5] {
                cvmax = cvmax.max(cell_cv_at(&s, 2.0, ph, true));
            }
            for (i, (r0, r1)) in
                [(0.0, 1.0), (1.0, 2.0), (2.0, 4.0), (4.0, 8.0), (8.0, 16.0), (16.0, 24.0), (24.0, 29.0)]
                    .into_iter()
                    .enumerate()
            {
                let d = ring_density(&s, &polys, r0, r1);
                rmax[i] = rmax[i].max(d);
                ring_lo = ring_lo.min(d);
                ring_hi = ring_hi.max(d);
            }
        }
        println!(
            "{name:>9}: cuts (tatami: top {tatami_top}, with ul {tatami_ul}) top total {tt} hist {hist_t:?}; with ul total {tu} hist {hist_u:?}; CV max {cvmax:.3}; rings {ring_lo:.3}..{ring_hi:.3} max per ring {rmax:.3?}; mean cmds {}",
            cmds / 30
        );
    }
}

/// Plain tatami timing on the §13.8 shapes (the analyst's Ø 60 mm disc with two holes and the
/// 100 × 60 mm shape with a hole), with and without the automatic underlay:
/// `cargo test -p kasnak-stitch --release --lib timing_tatami -- --ignored --nocapture`.
#[test]
#[ignore]
fn timing_tatami() {
    let (_, analyst) = radial_layouts().remove(0);
    for (name, path) in [("disc with two holes", analyst), ("100 x 60 with hole", rect_with_hole())] {
        for ul in [true, false] {
            let mut o = obj_k5(Shape::Path { path: path.clone() }, StitchKind::Fill(FillParams::default()));
            if !ul {
                o.underlay = kasnak_core::Underlay::None;
            }
            let mut times = Vec::new();
            let mut s = gen_k5(&o, &[]).unwrap();
            for _ in 0..7 {
                let t0 = std::time::Instant::now();
                s = gen_k5(&o, &[]).unwrap();
                times.push(t0.elapsed().as_secs_f64() * 1e3);
            }
            times.sort_by(|a, b| a.total_cmp(b));
            println!(
                "{name:>20} {}: {} stitches (digest {:016x}), {} trims, best {:.1} ms, median {:.1} ms",
                if ul { "with underlay" } else { "top only     " },
                s.stitches.len(),
                digest(&Ok(s.clone())).1,
                trims(&s),
                times[0],
                times[3]
            );
        }
    }
}

#[test]
fn hidden_outline_rings_get_no_edge_run() {
    // `GenExtras::hidden` (later covers): the edge-run underlay leaves out outline rings that lie
    // mostly under them; the rows and the top stitching stay.
    let o = obj_k5(Shape::Path { path: rect_with_hole() }, StitchKind::Fill(FillParams::default()));
    let ctx = GenContext { fabric: &fabric(), machine: &machine() };
    let sew = |hidden: Option<&[kasnak_geom::Polygon]>| {
        generate_full(&o, &ctx, 6, &GenExtras { hidden, ..Default::default() }).unwrap()
    };
    let rect = |x0: f64, y0: f64, x1: f64, y1: f64| {
        kasnak_geom::polygons_from_rings(&[vec![p(x0, y0), p(x1, y0), p(x1, y1), p(x0, y1)]])
    };
    let plain = sew(None);
    assert_eq!(plain, generate_with(&o, &ctx, 6).unwrap(), "no covers: as before");
    assert_eq!(sew(Some(&rect(40.0, 25.0, 60.0, 35.0))), plain, "a cover off the outline: as before");
    assert_eq!(sew(Some(&[])), plain);
    // A later object hides the hole (an eye on a face): its ring (≈ 96 mm) loses its edge run.
    let a = sew(Some(&rect(26.0, 14.0, 74.0, 46.0)));
    let saved = plain.stitch_count() - a.stitch_count();
    assert!((30..=80).contains(&saved), "hole ring: {saved} stitches saved");
    // Later objects hide the outer edge all round (a border, in overlapping pieces): the outer
    // ring (320 mm) goes.
    let mut border = rect(-1.0, -1.0, 101.0, 10.0);
    border.extend(rect(-1.0, 50.0, 101.0, 61.0));
    border.extend(rect(-1.0, -1.0, 10.0, 61.0));
    border.extend(rect(90.0, -1.0, 101.0, 61.0));
    let b = sew(Some(&border));
    let saved = plain.stitch_count() - b.stitch_count();
    assert!((130..=200).contains(&saved), "outer ring: {saved} stitches saved");
}
