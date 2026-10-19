//! Wave K4 timings (D-47): envelope warp of a 50-letter text (budget 30 ms) and roster export of
//! 100 names (budget 2 s). Run with `cargo bench -p kasnak-engine --bench k4`.

use kasnak_engine::core::{
    Command, Envelope, FillParams, Object, Path, Point, Rect, Roster, SatinParams, Shape, StitchKind,
    TextSpec,
};
use kasnak_engine::{Engine, Format};
use kasnak_geom::warp::{EnvelopeMap, WARP_TOLERANCE_MM};
use std::time::{Duration, Instant};

fn arch() -> Envelope {
    Envelope {
        top: [
            Point::new(0.0, 0.0),
            Point::new(1.0 / 3.0, -0.5),
            Point::new(2.0 / 3.0, -0.5),
            Point::new(1.0, 0.0),
        ],
        bottom: [
            Point::new(0.0, 1.0),
            Point::new(1.0 / 3.0, 0.5),
            Point::new(2.0 / 3.0, 0.5),
            Point::new(1.0, 1.0),
        ],
        preset: "arch_up".into(),
    }
}

fn text(s: &str) -> Object {
    let spec = TextSpec { text: s.into(), height_mm: 10.0, ..TextSpec::default() };
    Object::new(Shape::Text(spec), StitchKind::Satin(SatinParams::default()), 0)
}

fn median(mut v: Vec<Duration>) -> (Duration, Duration) {
    v.sort();
    (v[0], v[v.len() / 2])
}

fn main() {
    // ---- envelope warp of a 50-letter text -------------------------------------------------
    let letters = "THE QUICK BROWN FOX JUMPS OVER THE LAZY DOG 1234567";
    assert_eq!(letters.chars().filter(|c| !c.is_whitespace()).count(), 42);
    let fifty = format!("{letters} ABCDEFGH");
    let o = text(&fifty);
    let glyphs = kasnak_text::expand_text_with(&o, 2).unwrap();
    let mut frame = Rect::EMPTY;
    for g in &glyphs {
        frame = frame.union(&kasnak_engine::shape_frame(&g.shape));
    }
    let env = arch();
    let mut warp_times = Vec::new();
    let mut nodes = 0;
    for _ in 0..30 {
        let t = Instant::now();
        let m = EnvelopeMap::new(env.top, env.bottom, frame).unwrap();
        nodes = 0;
        for g in &glyphs {
            if let Shape::Path { path } = &g.shape {
                let w: Path = m.warp_path(path, WARP_TOLERANCE_MM);
                nodes += w.subpaths.iter().map(|s| s.nodes.len()).sum::<usize>();
            }
        }
        warp_times.push(t.elapsed());
    }
    let (min, med) = median(warp_times);
    println!(
        "envelope warp, {} letters ({} glyph objects, {nodes} warped nodes): min {min:?}, median {med:?}",
        fifty.chars().filter(|c| !c.is_whitespace()).count(),
        glyphs.len()
    );
    // Whole generation with and without the envelope (expansion + warp + stitches).
    let mut warped = o.clone();
    warped.envelope = Some(arch());
    let machine = Engine::machines().remove(0);
    let fabric = Engine::fabrics().remove(0);
    for (label, obj) in [("plain", &o), ("enveloped", &warped)] {
        let mut v = Vec::new();
        for _ in 0..10 {
            let t = Instant::now();
            let s = kasnak_engine::generate_object_with(obj, &machine, &fabric, 2).unwrap();
            assert!(s.stitch_count() > 0);
            v.push(t.elapsed());
        }
        let (min, med) = median(v);
        println!("generate 50-letter text ({label}): min {min:?}, median {med:?}");
    }

    // ---- roster export of 100 names --------------------------------------------------------
    let mut e = Engine::new();
    let mut name = text("Name");
    if let Shape::Text(spec) = &mut name.shape {
        spec.placeholder = Some("name".into());
    }
    let bar = Object::new(
        Shape::Path { path: Path::rect(-40.0, 10.0, 80.0, 6.0) },
        StitchKind::Fill(FillParams::default()),
        1,
    );
    let commands = vec![
        Command::AddObject { object: bar, index: None },
        Command::AddObject { object: name, index: None },
    ];
    e.apply(Command::Batch { commands, label: "bench".into() }).unwrap();
    let first = ["Ece", "Ali", "Zeynep", "Mehmet", "Ayşe", "Can", "Elif", "Mustafa", "Deniz", "Selin"];
    let last = ["Yılmaz", "Kaya", "Demir", "Şahin", "Çelik", "Öztürk", "Aydın", "Arslan", "Doğan", "Koç"];
    let rows: Vec<Vec<String>> =
        (0..100).map(|i| vec![format!("{} {}", first[i % 10], last[(i / 10) % 10])]).collect();
    e.apply(Command::SetRoster { roster: Some(Roster { columns: vec!["name".into()], rows }) }).unwrap();
    e.stitch_pattern().unwrap();
    for combined in [false, true] {
        let mut v = Vec::new();
        for _ in 0..3 {
            let t = Instant::now();
            let files = e.export_roster(Format::Dst, combined, None).unwrap();
            assert_eq!(files.len(), if combined { 1 } else { 100 });
            v.push(t.elapsed());
        }
        let (min, med) = median(v);
        println!("roster export of 100 names (combined {combined}): min {min:?}, median {med:?}");
    }
}
