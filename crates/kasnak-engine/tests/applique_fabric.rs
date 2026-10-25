//! AP-07: appliqué fabric pieces under the stitches in every realistic picture the engine makes
//! (PNG export / product preview, `.kas` thumbnail, report pictures).

use kasnak_engine::core::{AppliqueFabric, AppliqueParams, Design, Object, Path, Rgb, Shape, StitchKind};
use kasnak_engine::{Engine, RenderOptions};

fn applique(x: f64, fabric: Option<AppliqueFabric>) -> Object {
    let params = AppliqueParams { fabric, ..AppliqueParams::default() };
    Object::new(
        Shape::Path { path: Path::rect(x - 15.0, -12.0, 30.0, 24.0) },
        StitchKind::Applique(params),
        0,
    )
}

fn felt() -> AppliqueFabric {
    AppliqueFabric { color: Some(Rgb::new(0xc8, 0x20, 0x30)), image: None, name: "red felt".into() }
}

fn engine(objects: Vec<Object>) -> Engine {
    let mut d = Design::new();
    d.objects = objects;
    Engine::with_design(d)
}

fn opts() -> RenderOptions {
    RenderOptions {
        width_px: 400,
        height_px: 300,
        background: Some(Rgb::new(255, 255, 255)),
        ..Default::default()
    }
}

/// Pixel (straight RGBA) of a PNG at the image centre.
fn centre_pixel(png: &[u8]) -> [u8; 4] {
    let (w, h, rgba) = kasnak_image::decode_rgba(png).unwrap();
    let i = ((h as usize / 2) * w as usize + w as usize / 2) * 4;
    [rgba[i], rgba[i + 1], rgba[i + 2], rgba[i + 3]]
}

#[test]
fn fabric_pieces_follow_the_appliques() {
    let mut e = engine(vec![applique(0.0, Some(felt())), applique(50.0, None)]);
    let regions = e.applique_fabrics();
    assert_eq!(regions.len(), 1, "only the appliqué with a fabric");
    assert_eq!(regions[0].rings.len(), 1);
    assert_eq!(regions[0].fill, kasnak_render::FabricFill::Color(Rgb::new(0xc8, 0x20, 0x30)));
    // Hidden objects and guides have no fabric piece.
    let mut hidden = applique(0.0, Some(felt()));
    hidden.visible = false;
    let mut guide = applique(0.0, Some(felt()));
    guide.guide = true;
    assert!(engine(vec![hidden, guide]).applique_fabrics().is_empty());
    // A fabric with neither colour nor photo is ignored.
    let empty = AppliqueFabric { color: None, image: None, name: "x".into() };
    assert!(engine(vec![applique(0.0, Some(empty))]).applique_fabrics().is_empty());
}

#[test]
fn render_png_shows_the_fabric_and_is_unchanged_without() {
    let mut with = engine(vec![applique(0.0, Some(felt()))]);
    let mut without = engine(vec![applique(0.0, None)]);
    let a = with.render_png(&opts()).unwrap();
    let b = without.render_png(&opts()).unwrap();
    assert_ne!(a, b);
    // The middle of the piece is felt-red with the fabric, white ground without.
    let p = centre_pixel(&a);
    assert!(p[0] > 150 && p[1] < 90, "fabric {p:?}");
    assert_eq!(centre_pixel(&b), [255, 255, 255, 255]);
    // Without fabrics the picture is exactly the plain render of the pattern.
    let pattern = without.stitch_pattern().unwrap();
    assert_eq!(b, kasnak_render::render_png(&pattern, &opts()).unwrap());
    // The .kas thumbnail carries the fabric too.
    let kas = with.save_kas().unwrap();
    let thumb = kasnak_file::read_thumbnail_jpeg(&kas).unwrap();
    assert_ne!(thumb, kasnak_render::render_thumbnail_jpeg(&with.stitch_pattern().unwrap()).unwrap());
}

#[test]
fn photo_fabrics_are_tiled_and_bad_photos_fall_back() {
    // A 2 × 2 checker photo (green / white).
    let mut rgba = Vec::new();
    for y in 0..2 {
        for x in 0..2 {
            rgba.extend_from_slice(&if (x + y) % 2 == 0 { [20, 140, 60, 255] } else { [250, 250, 250, 255] });
        }
    }
    let img =
        kasnak_render::RgbaImage { width: 2, height: 2, data: rgba, px_per_mm: 1.0, origin_px: (0.0, 0.0) };
    let png = kasnak_render::encode_png(&img).unwrap();
    let mut e = engine(vec![]);
    let name = e.put_asset(&png, "check.png").unwrap();
    let fabric = AppliqueFabric { color: Some(Rgb::new(1, 2, 3)), image: Some(name), name: "print".into() };
    e.apply(kasnak_engine::core::Command::AddObject {
        object: applique(0.0, Some(fabric.clone())),
        index: None,
    })
    .unwrap();
    let regions = e.applique_fabrics();
    match &regions[0].fill {
        kasnak_render::FabricFill::Tile { tile, size_mm } => {
            assert_eq!((tile.width, tile.height, *size_mm), (2, 2, kasnak_render::FABRIC_TILE_MM));
        }
        other => panic!("expected a tile, got {other:?}"),
    }
    // A missing photo falls back to the colour.
    let missing = AppliqueFabric { image: Some("backdrop-missing.png".into()), ..fabric };
    let mut e2 = engine(vec![applique(0.0, Some(missing))]);
    assert_eq!(e2.applique_fabrics()[0].fill, kasnak_render::FabricFill::Color(Rgb::new(1, 2, 3)));
}

#[test]
fn report_pictures_get_the_fabric() {
    let mut with = engine(vec![applique(0.0, Some(felt()))]);
    let mut without = engine(vec![applique(0.0, None)]);
    let req =
        kasnak_engine::ReportRequest { kind: kasnak_engine::ReportKind::Approval, ..Default::default() };
    assert_ne!(with.report(&req, None, None).unwrap(), without.report(&req, None, None).unwrap());
}
