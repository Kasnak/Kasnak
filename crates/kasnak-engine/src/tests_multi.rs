//! Tartan (FS-20) and multicolour satin (OS-15) through the engine: one colour block per thread,
//! planned like text sewn in several threads.

use super::*;
use kasnak_core::{FillParams, Path, SatinLane, SatinParams, TartanParams, TartanStripe};

fn add_all(e: &mut Engine, objects: Vec<Object>) {
    let commands = objects.into_iter().map(|object| Command::AddObject { object, index: None }).collect();
    e.apply(Command::Batch { commands, label: "test".into() }).unwrap();
}

fn tartan() -> Object {
    // Five stripes in three threads, mirrored: still three colour blocks.
    let s = |width: f64, thread: usize| TartanStripe { width, thread };
    let p = TartanParams {
        sett: vec![s(5.0, 3), s(1.5, 1), s(3.0, 4), s(1.0, 1), s(2.0, 3)],
        ..TartanParams::default()
    };
    Object::new(Shape::Path { path: Path::rect(-20.0, -15.0, 40.0, 30.0) }, StitchKind::Tartan(p), 0)
}

fn lanes_satin() -> Object {
    let rail = |y: f64| Path::polyline(&[Point::new(-20.0, y), Point::new(20.0, y)], false);
    let lanes = vec![SatinLane { thread: 2, fraction: 0.5 }, SatinLane { thread: 5, fraction: 0.5 }];
    Object::new(
        Shape::Column { rail_a: rail(20.0), rail_b: rail(26.0), rungs: vec![] },
        StitchKind::Satin(SatinParams { lanes, ..SatinParams::default() }),
        0,
    )
}

#[test]
fn tartan_and_multicolour_satin_get_one_colour_block_per_thread() {
    let mut e = Engine::new();
    add_all(&mut e, vec![tartan(), lanes_satin()]);
    let p = e.stitch_pattern().unwrap();
    assert_eq!(p.color_change_count(), 4, "{:?}", p.threads);
    let slots = e.block_palette_slots().unwrap();
    assert_eq!(slots, vec![Some(3), Some(1), Some(4), Some(2), Some(5)]);
    let usage = e.thread_usage().unwrap();
    for t in [1, 2, 3, 4, 5] {
        assert!(usage.iter().any(|u| u.thread == t && u.stitches > 0), "thread {t}: {usage:?}");
    }
    // The object's own stitches stay one stream.
    assert!(e.object_stitches(e.design().objects[0].id).unwrap().stitch_count() > 0);
}

#[test]
fn designs_without_the_new_fields_have_no_thread_runs() {
    let mut e = Engine::new();
    let fill = Object::new(
        Shape::Path { path: Path::rect(0.0, 0.0, 20.0, 20.0) },
        StitchKind::Fill(FillParams::default()),
        1,
    );
    let mut satin = lanes_satin();
    if let StitchKind::Satin(p) = &mut satin.stitch {
        p.lanes.clear();
    }
    add_all(&mut e, vec![fill, satin]);
    let p = e.stitch_pattern().unwrap();
    assert_eq!(p.color_change_count(), 1);
    assert_eq!(e.block_palette_slots().unwrap(), vec![Some(1), Some(0)]);
}
