//! Tartan (FS-20) and multicolour satin lanes (OS-15) through the agent tools: the stitch type,
//! the list parameters (coerced, checked against the palette) and one undo step per call.

use kasnak_core::{Design, FillParams, Object, Path, Point, Rgb, SatinParams, Shape, StitchKind, Thread};
use kasnak_engine::Engine;
use kasnak_tools::{ToolOptions, ToolOutput, call};
use serde_json::{Value, json};

const OPTS: ToolOptions = ToolOptions { vision: true, files: false };

fn design() -> Design {
    let mut d = Design::new();
    d.palette = vec![
        Thread::new(Rgb::from_hex("#c8102e").unwrap(), "Red"),
        Thread::new(Rgb::from_hex("#0047ab").unwrap(), "Blue"),
        Thread::new(Rgb::from_hex("#ffcd00").unwrap(), "Yellow"),
    ];
    let rect = Object::new(
        Shape::Path { path: Path::rect(0.0, 0.0, 40.0, 30.0) },
        StitchKind::Fill(FillParams::default()),
        0,
    );
    let line = Path::polyline(&[Point::new(0.0, 40.0), Point::new(40.0, 40.0)], false);
    let satin = Object::new(
        Shape::Path { path: line },
        StitchKind::Satin(SatinParams { width: 6.0, ..Default::default() }),
        0,
    );
    d.objects = vec![rect.with_name("Patch"), satin.with_name("Band")];
    d
}

fn run(e: &mut Engine, name: &str, args: Value) -> kasnak_core::Result<ToolOutput> {
    call(e, &[], name, &args, &OPTS)
}

fn obj(e: &Engine, name: &str) -> Object {
    e.design().objects.iter().find(|o| o.name == name).cloned().unwrap()
}

/// The call succeeds as one undo step.
fn one_step(e: &mut Engine, name: &str, args: Value) {
    let rev = e.revision();
    run(e, name, args.clone()).unwrap_or_else(|err| panic!("{name} {args}: {err}"));
    assert_eq!(e.revision(), rev + 1, "{name}: exactly one apply");
}

#[test]
fn tartan_is_a_stitch_type_with_its_sett() {
    let mut e = Engine::with_design(design());
    one_step(
        &mut e,
        "set_stitch_type",
        json!({"ids": ["Patch"], "type": "tartan", "params": {"sett": [[4, 1], {"width": 2, "thread": 2}], "mirror": false, "angle_deg": 30}}),
    );
    let StitchKind::Tartan(p) = obj(&e, "Patch").stitch else { panic!("not tartan") };
    assert_eq!(p.sett.iter().map(|s| (s.width, s.thread)).collect::<Vec<_>>(), vec![(4.0, 1), (2.0, 2)]);
    assert!(!p.mirror);
    assert_eq!(p.angle_deg, 30.0);
    // Aliases and clamping like every other parameter.
    one_step(
        &mut e,
        "set_params",
        json!({"ids": ["Patch"], "params": {"stripes": [[0.1, 0]], "symmetric": true, "length": 4}}),
    );
    let StitchKind::Tartan(p) = obj(&e, "Patch").stitch else { panic!() };
    assert_eq!((p.sett[0].width, p.mirror, p.stitch_length), (0.5, true, 4.0));
    // A thread the palette lacks is refused and nothing changes.
    let before = e.design().clone();
    let err = run(&mut e, "set_params", json!({"ids": ["Patch"], "params": {"sett": [[3, 7]]}})).unwrap_err();
    assert!(err.to_string().contains("sett: thread 7"), "{err}");
    assert_eq!(e.design(), &before);
    // It sews: one colour block per thread.
    e.stitch_pattern().unwrap();
}

#[test]
fn satin_lanes_are_set_checked_and_cleared() {
    let mut e = Engine::with_design(design());
    // Plain thread numbers = equal lanes.
    one_step(&mut e, "set_params", json!({"ids": ["Band"], "params": {"lanes": [0, 2]}}));
    let StitchKind::Satin(p) = obj(&e, "Band").stitch else { panic!() };
    assert_eq!(p.lanes.iter().map(|l| (l.thread, l.fraction)).collect::<Vec<_>>(), vec![(0, 0.5), (2, 0.5)]);
    // Shares are normalised.
    one_step(
        &mut e,
        "set_params",
        json!({"ids": ["Band"], "params": {"multicolour": [{"thread": 1, "fraction": 3}, [2, 1]]}}),
    );
    let StitchKind::Satin(p) = obj(&e, "Band").stitch else { panic!() };
    assert_eq!(p.lanes.iter().map(|l| (l.thread, l.fraction)).collect::<Vec<_>>(), vec![(1, 0.5), (2, 0.5)]);
    one_step(
        &mut e,
        "set_params",
        json!({"ids": ["Band"], "params": {"lanes": [{"thread": 1, "fraction": 0.75}, [2, 0.25]]}}),
    );
    let StitchKind::Satin(p) = obj(&e, "Band").stitch else { panic!() };
    assert_eq!(p.lanes.iter().map(|l| l.fraction).collect::<Vec<_>>(), vec![0.75, 0.25]);
    e.stitch_pattern().unwrap();
    for bad in [json!([0]), json!([0, 1, 2, 0, 1]), json!([0, 9])] {
        assert!(
            run(&mut e, "set_params", json!({"ids": ["Band"], "params": {"lanes": bad}})).is_err(),
            "{bad}"
        );
    }
    one_step(&mut e, "set_params", json!({"ids": ["Band"], "params": {"lanes": []}}));
    let StitchKind::Satin(p) = obj(&e, "Band").stitch else { panic!() };
    assert!(p.lanes.is_empty());
    // Clearing again changes nothing.
    let rev = e.revision();
    let _ = run(&mut e, "set_params", json!({"ids": ["Band"], "params": {"lanes": null}}));
    assert_eq!(e.revision(), rev);
}
