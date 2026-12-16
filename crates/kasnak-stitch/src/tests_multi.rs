//! Objects sewn in several threads: tartan (FS-20) and multicolour satin (OS-15).

use super::*;
use crate::satin::{from_rails, lane_column};
use crate::tartan::repeat;
use kasnak_core::defaults::{builtin_fabrics, builtin_machines};
use kasnak_core::{Path, SatinLane, SatinParams, Shape, TartanParams, TartanStripe, Underlay};

fn p(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

fn sew(obj: &Object) -> (ObjectStitches, ThreadBlocks) {
    let (f, m) = (builtin_fabrics().remove(0), builtin_machines().remove(0));
    generate_blocks(obj, &GenContext { fabric: &f, machine: &m }, 5, &GenExtras::default()).unwrap()
}

/// The commands of each block `(slot, commands)`.
fn blocks<'a>(s: &'a ObjectStitches, runs: &ThreadBlocks) -> Vec<(usize, &'a [StitchCmd])> {
    runs.iter()
        .enumerate()
        .map(|(k, &(start, t))| (t, &s.stitches[start..runs.get(k + 1).map_or(s.stitches.len(), |r| r.0)]))
        .collect()
}

fn needles(cmds: &[StitchCmd]) -> impl Iterator<Item = Point> + '_ {
    cmds.iter().filter(|c| c.kind == CmdKind::Stitch).map(|c| c.pos())
}

fn stripe(width: f64, thread: usize) -> TartanStripe {
    TartanStripe { width, thread }
}

/// A 40 × 30 mm rectangle (centre (20, 15)) sewn as tartan.
fn tartan(p: TartanParams, underlay: Underlay) -> Object {
    let mut o = Object::new(Shape::Path { path: Path::rect(0.0, 0.0, 40.0, 30.0) }, StitchKind::Tartan(p), 9);
    o.underlay = underlay;
    o
}

#[test]
fn tartan_repeat_mirrors_at_the_end_stripes() {
    let t = |sett: Vec<TartanStripe>, mirror: bool| {
        repeat(&TartanParams { sett, mirror, ..TartanParams::default() }, 7)
    };
    let abc = vec![stripe(6.0, 1), stripe(1.5, 2), stripe(3.0, 3)];
    assert_eq!(t(abc.clone(), false), vec![(6.0, 1), (1.5, 2), (3.0, 3)]);
    // A B C → A B C B, repeating: A B C B A B C B …
    assert_eq!(t(abc, true), vec![(6.0, 1), (1.5, 2), (3.0, 3), (1.5, 2)]);
    assert_eq!(t(vec![stripe(2.0, 1), stripe(3.0, 2)], true), vec![(2.0, 1), (3.0, 2)]);
    // Empty sett = one stripe in the object's thread; widths are clamped.
    assert_eq!(t(vec![], true), vec![(10.0, 7)]);
    assert_eq!(t(vec![stripe(0.0, 1), stripe(f64::NAN, 2)], false), vec![(0.5, 1), (3.0, 2)]);
}

/// Slot of the stripe at `v` across the rows (the generator's layout: first stripe centred on 0).
fn slot_at(stripes: &[(f64, usize)], v: f64) -> usize {
    let period: f64 = stripes.iter().map(|s| s.0).sum();
    let mut x = (v + stripes[0].0 / 2.0).rem_euclid(period);
    for &(w, t) in stripes {
        if x < w {
            return t;
        }
        x -= w;
    }
    stripes[stripes.len() - 1].1
}

/// Is `q` (relative to the shape centre) in a stripe of `t`, warp or weft, within `tol`? At
/// angle 0 the warp stripes are laid out along +y, the weft stripes (rows at 90°) along -x.
fn in_stripe(stripes: &[(f64, usize)], t: usize, q: Point, tol: f64) -> bool {
    [-tol, 0.0, tol].iter().any(|d| slot_at(stripes, q.y + d) == t || slot_at(stripes, -q.x + d) == t)
}

#[test]
fn tartan_sews_one_block_per_thread_in_sett_order_inside_the_shape() {
    for mirror in [false, true] {
        // Thread 2 has two stripes: still one block.
        let sett = vec![stripe(4.0, 2), stripe(2.0, 5), stripe(3.0, 2), stripe(1.5, 7)];
        let params = TartanParams { sett, mirror, ..TartanParams::default() };
        let (s, runs) = sew(&tartan(params.clone(), Underlay::None));
        let threads: Vec<usize> = runs.iter().map(|r| r.1).collect();
        assert_eq!(threads, vec![2, 5, 7], "mirror {mirror}");
        assert_eq!(runs[0].0, 0);
        assert!(runs.windows(2).all(|w| w[0].0 < w[1].0));
        let stripes = repeat(&params, 9);
        for (t, cmds) in blocks(&s, &runs) {
            let pts: Vec<Point> = needles(cmds).collect();
            assert!(pts.len() > 50, "thread {t}: {} needle points", pts.len());
            for q in pts {
                // Inside the rectangle (row ends reach out by the pull compensation)…
                assert!(q.x > -0.5 && q.x < 40.5 && q.y > -0.5 && q.y < 30.5, "thread {t} at {q:?}");
                // …and on a warp or weft stripe of its own thread.
                assert!(
                    in_stripe(&stripes, t, q - p(20.0, 15.0), 0.3),
                    "thread {t} off its stripes at {q:?} (mirror {mirror})"
                );
            }
        }
    }
}

#[test]
fn tartan_warp_follows_the_angle_and_weft_crosses_it() {
    let sett = vec![stripe(5.0, 1), stripe(5.0, 2)];
    for angle in [0.0, 90.0] {
        let params =
            TartanParams { sett: sett.clone(), mirror: false, angle_deg: angle, ..TartanParams::default() };
        let (s, runs) = sew(&tartan(params, Underlay::None));
        let (_, cmds) = blocks(&s, &runs)[0];
        let pts: Vec<Point> = needles(cmds).collect();
        let (mut along_x, mut along_y) = (0.0, 0.0);
        for w in pts.windows(2) {
            let d = w[1] - w[0];
            along_x += d.x.abs();
            along_y += d.y.abs();
        }
        // Both layers: rows run both ways, with about the same thread in each direction.
        let ratio = along_x / along_y;
        assert!(ratio > 0.4 && ratio < 2.5, "angle {angle}: x {along_x:.0} y {along_y:.0}");
    }
}

#[test]
fn tartan_underlay_is_in_the_first_block_and_one_thread_is_one_block() {
    let (s, runs) = sew(&tartan(TartanParams::default(), Underlay::Auto));
    let (s0, runs0) = sew(&tartan(TartanParams::default(), Underlay::None));
    assert_eq!(runs.iter().map(|r| r.1).collect::<Vec<_>>(), vec![0, 1, 2]);
    // The underlay only lengthens the first block.
    assert!(runs[1].0 > runs0[1].0);
    assert_eq!(s.stitches.len() - runs[1].0, s0.stitches.len() - runs0[1].0);
    // An empty sett sews the object's thread alone: one block (the engine does not split it).
    let (_, one) = sew(&tartan(TartanParams { sett: vec![], ..TartanParams::default() }, Underlay::Auto));
    assert_eq!(one, vec![(0, 9)]);
}

/// A straight 30 mm column, rail A at y = 0, rail B at y = 6.
fn column(lanes: Vec<SatinLane>, underlay: Underlay) -> Object {
    let rail = |y: f64| Path::polyline(&[p(0.0, y), p(30.0, y)], false);
    let shape = Shape::Column { rail_a: rail(0.0), rail_b: rail(6.0), rungs: vec![] };
    let params = SatinParams { lanes, push_comp: Some(0.0), ..SatinParams::default() };
    let mut o = Object::new(shape, StitchKind::Satin(params), 0);
    o.underlay = underlay;
    o
}

fn lane(thread: usize, fraction: f64) -> SatinLane {
    SatinLane { thread, fraction }
}

#[test]
fn lanes_partition_the_column_width() {
    let col = from_rails(
        &[p(0., 0.), p(10., 2.), p(20., 0.)],
        &[p(0., 6.), p(10., 9.), p(20., 6.)],
        &[],
        false,
        false,
    )
    .unwrap();
    let cuts = [0.0, 0.2, 0.7, 1.0];
    let lanes: Vec<_> = cuts.windows(2).map(|w| lane_column(&col, w[0], w[1])).collect();
    assert_eq!(lanes[0].a, col.a);
    assert_eq!(lanes[2].b, col.b);
    for w in lanes.windows(2) {
        assert_eq!(w[0].b, w[1].a);
    }
    for (i, (a, b)) in col.a.iter().zip(&col.b).enumerate() {
        let sum: f64 = lanes.iter().map(|l| l.a[i].dist(l.b[i])).sum();
        assert!((sum - a.dist(*b)).abs() < 1e-9);
        assert!((lanes[1].a[i].dist(lanes[1].b[i]) - 0.5 * a.dist(*b)).abs() < 1e-9);
    }
}

#[test]
fn multicolour_satin_sews_each_lane_in_its_thread_between_its_rails() {
    // Shares are normalised: 1 : 2 : 1 → 0–1.5, 1.5–4.5, 4.5–6 mm across.
    let lanes = vec![lane(3, 1.0), lane(1, 2.0), lane(4, 1.0)];
    let (s, runs) = sew(&column(lanes, Underlay::None));
    assert_eq!(runs.iter().map(|r| r.1).collect::<Vec<_>>(), vec![3, 1, 4]);
    let pull = SatinParams::default().pull_comp + builtin_fabrics()[0].pull_comp_add.max(0.0) + 0.05;
    for ((t, cmds), (lo, hi)) in blocks(&s, &runs).into_iter().zip([(0.0, 1.5), (1.5, 4.5), (4.5, 6.0)]) {
        let pts: Vec<Point> = needles(cmds).collect();
        assert!(pts.len() > 40, "lane {t}");
        for q in &pts {
            assert!(q.y >= lo - pull && q.y <= hi + pull, "lane {t} at {q:?}");
            assert!(q.x > -0.5 && q.x < 30.5);
        }
        // Satin: the needle crosses the lane, hitting both of its sides.
        assert!(pts.iter().any(|q| q.y < lo + 0.3) && pts.iter().any(|q| q.y > hi - 0.3), "lane {t}");
    }
    // Two lanes of the same thread side by side are one colour block.
    let (_, runs) = sew(&column(vec![lane(2, 1.0), lane(2, 1.0), lane(5, 1.0)], Underlay::None));
    assert_eq!(runs.iter().map(|r| r.1).collect::<Vec<_>>(), vec![2, 5]);
}

#[test]
fn multicolour_satin_keeps_the_underlay_under_the_whole_column() {
    // Lane 0 covers y 0–1.5; the centre-run / zig-zag underlay of the whole column goes past it.
    let lanes = vec![lane(3, 1.0), lane(1, 3.0)];
    let (s, runs) = sew(&column(lanes.clone(), Underlay::Auto));
    let (s0, runs0) = sew(&column(lanes, Underlay::None));
    let first: Vec<Point> = needles(&s.stitches[..runs[1].0]).collect();
    assert!(first.iter().any(|q| q.y > 2.5), "no underlay across the column in the first block");
    // Later lanes carry no underlay of their own.
    assert_eq!(s.stitches.len() - runs[1].0, s0.stitches.len() - runs0[1].0);
}

#[test]
fn objects_without_the_new_fields_sew_as_before() {
    // One lane or none is plain satin; generate_full = the stitches of generate_blocks.
    let plain = column(vec![], Underlay::Auto);
    let (s, runs) = sew(&plain);
    assert!(runs.is_empty());
    assert_eq!(sew(&column(vec![lane(4, 1.0)], Underlay::Auto)).0.stitches, s.stitches);
    let (f, m) = (builtin_fabrics().remove(0), builtin_machines().remove(0));
    let ctx = GenContext { fabric: &f, machine: &m };
    assert_eq!(generate_with(&plain, &ctx, 5).unwrap().stitches, s.stitches);
    // Files written before the field: no `lanes`, and none written back.
    let old = r#"{"spacing":0.4,"pull_comp":0.2,"pull_comp_percent":0.0,"short_stitches":true,"split_width":7.0,"width":3.0,"centre_line":false,"angle_deg":null}"#;
    let sp: SatinParams = serde_json::from_str(old).unwrap();
    assert!(sp.lanes.is_empty());
    assert!(!serde_json::to_string(&sp).unwrap().contains("lanes"));
}
