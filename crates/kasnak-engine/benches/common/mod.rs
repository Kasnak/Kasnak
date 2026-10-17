//! Shared design builder for the regeneration benchmark and the performance test.

use kasnak_engine::Engine;
use kasnak_engine::core::{Command, FillParams, Object, Path, Point, SatinParams, Shape, StitchKind};

/// About 100k stitches: a grid of tatami fills with satin borders, five colors.
pub fn build_100k(e: &mut Engine) {
    let mut commands = Vec::new();
    for k in 0..36 {
        let x = (k % 6) as f64 * 48.0 - 144.0;
        let y = (k / 6) as f64 * 48.0 - 144.0;
        let fill = Object::new(
            Shape::Path { path: Path::rect(x, y, 44.0, 44.0) },
            StitchKind::Fill(FillParams { angle_deg: (k * 15) as f64, ..Default::default() }),
            k % 5,
        );
        let pts = [
            Point::new(x, y),
            Point::new(x + 44.0, y),
            Point::new(x + 44.0, y + 44.0),
            Point::new(x, y + 44.0),
            Point::new(x, y),
        ];
        let border = Object::new(
            Shape::Path { path: Path::polyline(&pts, false) },
            StitchKind::Satin(SatinParams { width: 2.0, ..Default::default() }),
            (k + 1) % 5,
        );
        commands.push(Command::AddObject { object: fill, index: None });
        commands.push(Command::AddObject { object: border, index: None });
    }
    e.apply(Command::Batch { commands, label: "bench".into() }).unwrap();
}

/// Force regeneration of every object (fabric change) and time stitch_pattern().
pub fn regenerate(e: &mut Engine, fabric: &str) -> std::time::Duration {
    let mut settings = e.design().settings.clone();
    settings.fabric = fabric.into();
    e.apply(Command::SetSettings { settings }).unwrap();
    let t = std::time::Instant::now();
    let p = e.stitch_pattern().unwrap();
    let el = t.elapsed();
    assert!(p.stitch_count() > 0);
    el
}
