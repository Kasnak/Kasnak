//! Tests of the shaping commands (`shaping`), `Engine::outline_of`, user hoops (oval sewing
//! fields included) and user fabrics. Property-style tests use a deterministic generator.

use super::*;
use crate::shaping::{
    BoolOp, JoinStyle, MIN_ISLAND_AREA, NODE_GAP, boolean, break_apart, divide, knife, offset, simplify,
};
use kasnak_core::fmath::KMath as _;
use kasnak_core::{
    Affine, FillParams, Hoop, HoopShape, NodeKind, Path, PathNode, RunParams, SatinParams, SubPath,
    UnderlayStrength,
};
use kasnak_geom::polyline::{dist_point_polyline, signed_area};

fn p(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

/// Even-odd area of a path (closed subpaths).
fn area_of(path: &Path) -> f64 {
    kasnak_geom::polygon::area(&kasnak_geom::polygons_from_path(path, 0.005))
}

fn total_area(paths: &[Path]) -> f64 {
    paths.iter().map(area_of).sum()
}

fn add(e: &mut Engine, o: Object) -> ObjectId {
    let id = o.id;
    e.apply(Command::AddObject { object: o, index: None }).unwrap();
    id
}

fn fill(path: Path) -> Object {
    Object::new(Shape::Path { path }, StitchKind::Fill(FillParams::default()), 0)
}

/// Every result of an area operation: closed corner-node rings, finite, at least three nodes,
/// no nodes closer than `NODE_GAP`.
fn assert_clean(path: &Path) {
    for sp in &path.subpaths {
        assert!(sp.closed, "area results are closed");
        assert!(sp.nodes.len() >= 3, "{} nodes", sp.nodes.len());
        let n = sp.nodes.len();
        for (i, node) in sp.nodes.iter().enumerate() {
            assert!(node.p.is_finite());
            assert!(node.h_in.is_none() && node.h_out.is_none() && node.kind == NodeKind::Corner);
            let next = sp.nodes[(i + 1) % n].p;
            assert!(node.p.dist(next) > NODE_GAP * 0.999, "near-duplicate nodes {:?} {:?}", node.p, next);
        }
    }
}

/// Outer rings positive (clockwise on screen), holes negative, by even-odd nesting depth.
fn assert_oriented(path: &Path) {
    let rings: Vec<Vec<Point>> =
        path.subpaths.iter().map(|s| s.nodes.iter().map(|n| n.p).collect()).collect();
    for (i, r) in rings.iter().enumerate() {
        // A point just inside ring i next to its first edge.
        let (a, b) = (r[0], r[1]);
        let probe = a.lerp(b, 0.5) + (b - a).normalized().perp() * (1e-4 * signed_area(r).signum());
        let depth =
            rings.iter().enumerate().filter(|(j, s)| *j != i && kasnak_geom::point_in_ring(s, probe)).count();
        assert_eq!(signed_area(r) > 0.0, depth % 2 == 0, "ring {i} orientation (depth {depth})");
    }
}

/// Largest distance from the flattened `a` to the flattened `b` (both ways).
fn hausdorff(a: &Path, b: &Path) -> f64 {
    let fa = a.flatten(0.005);
    let fb = b.flatten(0.005);
    let one_way = |x: &[Polyline], y: &[Polyline]| {
        x.iter()
            .flat_map(|l| l.points.iter())
            .map(|q| {
                y.iter().map(|l| dist_point_polyline(*q, &l.points, l.closed)).fold(f64::INFINITY, f64::min)
            })
            .fold(0.0, f64::max)
    };
    one_way(&fa, &fb).max(one_way(&fb, &fa))
}

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }

    fn range(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.next()
    }
}

/// Star-shaped polygon with `n` corners around `c`.
fn star(rng: &mut Rng, c: Point, base: f64, n: usize) -> Vec<Point> {
    (0..n)
        .map(|i| {
            let a = i as f64 / n as f64 * std::f64::consts::TAU;
            let r = base * rng.range(0.5, 1.0);
            Point::new(c.x + r * a.k_cos(), c.y + r * a.k_sin())
        })
        .collect()
}

/// A traced-looking outline: a smooth blob sampled at `n` corner nodes with small noise.
fn traced_blob(n: usize, noise: f64) -> Path {
    let mut rng = Rng(7);
    let pts: Vec<Point> = (0..n)
        .map(|i| {
            let a = i as f64 / n as f64 * std::f64::consts::TAU;
            let r = 20.0 + 3.0 * (3.0 * a).k_sin() + 1.5 * (5.0 * a).k_cos() + rng.range(-noise, noise);
            Point::new(r * a.k_cos(), r * a.k_sin())
        })
        .collect();
    Path::polyline(&pts, true)
}

/// Random, often hostile path: curves, self-intersections, NaN / huge nodes, open subpaths.
fn random_path(rng: &mut Rng) -> Path {
    let mut subpaths = Vec::new();
    for _ in 0..(1 + (rng.next() * 3.0) as usize) {
        let n = (rng.next() * 9.0) as usize;
        let mut nodes = Vec::new();
        for _ in 0..n {
            let mut q = p(rng.range(-30.0, 30.0), rng.range(-30.0, 30.0));
            let roll = rng.next();
            if roll < 0.03 {
                q.x = f64::NAN;
            } else if roll < 0.05 {
                q.y = 1e300;
            }
            let mut node = PathNode::corner(q);
            if rng.next() < 0.3 {
                node.h_in = Some(q + p(rng.range(-8.0, 8.0), rng.range(-8.0, 8.0)));
                node.h_out = Some(q + p(rng.range(-8.0, 8.0), rng.range(-8.0, 8.0)));
            }
            if rng.next() < 0.1 && !nodes.is_empty() {
                // Repeated node.
                nodes.push(node);
            }
            nodes.push(node);
        }
        subpaths.push(SubPath { nodes, closed: rng.next() < 0.75 });
    }
    Path { subpaths }
}

// ----- API shape ---------------------------------------------------------------------------

#[test]
fn enums_serialise_in_snake_case() {
    assert_eq!(serde_json::to_string(&BoolOp::Subtract).unwrap(), "\"subtract\"");
    assert_eq!(serde_json::to_string(&BoolOp::Xor).unwrap(), "\"xor\"");
    assert_eq!(serde_json::from_str::<BoolOp>("\"intersect\"").unwrap(), BoolOp::Intersect);
    assert_eq!(serde_json::to_string(&JoinStyle::Miter).unwrap(), "\"miter\"");
    assert_eq!(serde_json::from_str::<JoinStyle>("\"bevel\"").unwrap(), JoinStyle::Bevel);
    assert_eq!(JoinStyle::default(), JoinStyle::Round);
}

// ----- boolean -------------------------------------------------------------------------------

#[test]
fn boolean_operations() {
    let a = Path::rect(0.0, 0.0, 10.0, 10.0);
    let b = Path::rect(5.0, 5.0, 10.0, 10.0);
    let cases =
        [(BoolOp::Union, 175.0), (BoolOp::Subtract, 75.0), (BoolOp::Intersect, 25.0), (BoolOp::Xor, 150.0)];
    for (op, expect) in cases {
        let r = boolean(op, &a, &b).unwrap();
        assert!((area_of(&r) - expect).abs() < 1e-6, "{op:?}: {}", area_of(&r));
        assert_clean(&r);
        assert_oriented(&r);
    }
    // The union is one ring of 8 corners (no extra nodes).
    let u = boolean(BoolOp::Union, &a, &b).unwrap();
    assert_eq!(u.subpaths.len(), 1);
    assert_eq!(u.subpaths[0].nodes.len(), 8);
    // Subtracting an inner square makes a hole, oriented counter-clockwise.
    let d = boolean(BoolOp::Subtract, &a, &Path::rect(3.0, 3.0, 4.0, 4.0)).unwrap();
    assert_eq!(d.subpaths.len(), 2);
    assert!((area_of(&d) - 84.0).abs() < 1e-6);
    assert_oriented(&d);
    // Curves are flattened within the tolerance.
    let c = boolean(BoolOp::Union, &Path::ellipse(0.0, 0.0, 10.0, 10.0), &Path::new()).unwrap();
    let true_area = std::f64::consts::PI * 100.0;
    assert!((area_of(&c) - true_area).abs() < true_area * 0.01, "{}", area_of(&c));
    assert!(hausdorff(&c, &Path::ellipse(0.0, 0.0, 10.0, 10.0)) <= shaping::FLATTEN_TOLERANCE + 1e-3);
    assert_clean(&c);
}

#[test]
fn boolean_edge_cases() {
    let a = Path::rect(0.0, 0.0, 10.0, 10.0);
    assert!(boolean(BoolOp::Union, &Path::new(), &Path::new()).unwrap().is_empty());
    assert!(boolean(BoolOp::Intersect, &a, &Path::new()).unwrap().is_empty());
    assert!((area_of(&boolean(BoolOp::Subtract, &a, &Path::new()).unwrap()) - 100.0).abs() < 1e-9);
    // Open subpaths have no area.
    let line = Path::polyline(&[p(0.0, 0.0), p(20.0, 20.0)], false);
    assert!((area_of(&boolean(BoolOp::Subtract, &a, &line).unwrap()) - 100.0).abs() < 1e-9);
    // A bow-tie is two triangles under even-odd.
    let bow = Path::polyline(&[p(0., 0.), p(10., 10.), p(10., 0.), p(0., 10.)], true);
    let r = boolean(BoolOp::Union, &bow, &Path::new()).unwrap();
    assert!((area_of(&r) - 50.0).abs() < 1e-6);
    assert_eq!(r.subpaths.len(), 2);
    // Sliver: two squares almost edge to edge leave no 0.05 mm strip behind.
    let r = boolean(BoolOp::Subtract, &a, &Path::rect(0.05, -1.0, 20.0, 12.0)).unwrap();
    assert!(r.is_empty(), "sliver kept: {r:?}");
    // Tiny islands (< 0.3 mm²) are dropped, tiny holes filled.
    let tiny = boolean(BoolOp::Xor, &a, &Path::rect(20.0, 0.0, 0.5, 0.5)).unwrap();
    assert_eq!(tiny.subpaths.len(), 1);
    let pin = boolean(BoolOp::Subtract, &a, &Path::rect(5.0, 5.0, 0.4, 0.4)).unwrap();
    assert_eq!(pin.subpaths.len(), 1, "pin hole filled");
    // Hostile values.
    let nan = Path::polyline(&[p(f64::NAN, 0.0), p(1e300, 1.0), p(f64::INFINITY, 2.0)], true);
    assert!(boolean(BoolOp::Union, &nan, &nan).unwrap().is_empty());
    let huge = Path::rect(-9.0e6, -9.0e6, 1.8e7, 1.8e7);
    let r = boolean(BoolOp::Intersect, &huge, &a).unwrap();
    assert!((area_of(&r) - 100.0).abs() < 1.0, "{}", area_of(&r));
}

// ----- offset --------------------------------------------------------------------------------

#[test]
fn offset_areas_and_lines() {
    let r = Path::rect(0.0, 0.0, 10.0, 6.0);
    let m = offset(&r, 1.0, JoinStyle::Miter).unwrap();
    assert!((area_of(&m) - 96.0).abs() < 1e-6, "{}", area_of(&m));
    assert_eq!(m.subpaths[0].nodes.len(), 4);
    let b = offset(&r, 1.0, JoinStyle::Bevel).unwrap();
    assert!((area_of(&b) - 94.0).abs() < 1e-6, "{}", area_of(&b));
    let round = offset(&r, 1.0, JoinStyle::Round).unwrap();
    // Arcs are chords within the 0.05 mm tolerance (area deficit ≤ 2/3 × 0.05 × 2π).
    assert!((area_of(&round) - (92.0 + std::f64::consts::PI)).abs() < 0.25, "{}", area_of(&round));
    assert_clean(&round);
    let shrunk = offset(&r, -1.0, JoinStyle::Miter).unwrap();
    assert!((area_of(&shrunk) - 32.0).abs() < 1e-6);
    assert!(offset(&r, -3.5, JoinStyle::Round).unwrap().is_empty());
    assert!((area_of(&offset(&r, 0.0, JoinStyle::Round).unwrap()) - 60.0).abs() < 1e-9);
    // Big round offsets stay within the flattening tolerance.
    let big = offset(&Path::rect(0.0, 0.0, 1.0, 1.0), 50.0, JoinStyle::Round).unwrap();
    let ring = &big.subpaths[0].nodes;
    for n in ring {
        let dx = (n.p.x - 0.5).abs() - 0.5;
        let dy = (n.p.y - 0.5).abs() - 0.5;
        let d = if dx > 0.0 && dy > 0.0 { dx.k_hypot(dy) } else { dx.max(dy) };
        assert!((d - 50.0).abs() <= shaping::FLATTEN_TOLERANCE + 1e-6, "{d}");
    }
    // Open lines become strokes (round caps for round joins).
    let line = Path::polyline(&[p(0.0, 0.0), p(10.0, 0.0)], false);
    let s = offset(&line, 1.0, JoinStyle::Round).unwrap();
    assert!((area_of(&s) - (20.0 + std::f64::consts::PI)).abs() < 0.25, "{}", area_of(&s));
    let s = offset(&line, -1.0, JoinStyle::Bevel).unwrap();
    assert!((area_of(&s) - 20.0).abs() < 1e-6, "negative distance strokes the same width");
    assert_oriented(&s);
    // Errors.
    assert!(offset(&r, f64::NAN, JoinStyle::Round).is_err());
    assert!(offset(&r, 5000.0, JoinStyle::Round).is_err());
}

// ----- simplify ------------------------------------------------------------------------------

#[test]
fn simplify_traced_outline_to_few_smooth_nodes() {
    // D-47 bar: a traced 500-node outline becomes a few dozen editable nodes within tolerance.
    let traced = traced_blob(500, 0.02);
    let tol = 0.1;
    let s = simplify(&traced, tol).unwrap();
    let nodes = s.subpaths[0].nodes.len();
    assert!(nodes <= 36, "{nodes} nodes");
    assert!(s.subpaths[0].closed);
    assert!(s.subpaths[0].nodes.iter().filter(|n| n.kind == NodeKind::Smooth).count() >= nodes / 2);
    let d = hausdorff(&s, &traced);
    assert!(d <= tol + 1e-3, "deviation {d}");
    // Smooth traced nodes (handles on every node, like the image tracer's output).
    let smooth = {
        let pts: Vec<Point> = traced.subpaths[0].nodes.iter().map(|n| n.p).collect();
        let n = pts.len();
        let nodes = (0..n)
            .map(|i| {
                let t = (pts[(i + 1) % n] - pts[(i + n - 1) % n]) * (1.0 / 6.0);
                PathNode {
                    p: pts[i],
                    h_in: Some(pts[i] - t),
                    h_out: Some(pts[i] + t),
                    kind: NodeKind::Smooth,
                }
            })
            .collect();
        Path { subpaths: vec![SubPath { nodes, closed: true }] }
    };
    let s2 = simplify(&smooth, tol).unwrap();
    assert!(s2.subpaths[0].nodes.len() <= 36, "{}", s2.subpaths[0].nodes.len());
    assert!(hausdorff(&s2, &smooth) <= tol + 1e-3);
}

/// The boundary of a pixel mask (0.1 mm pixels) of a disc of radius 10 mm plus a square
/// notch: a staircase of axis-parallel steps, like raw pixel tracing.
fn pixel_staircase() -> Path {
    let px = 0.1;
    let mut pts: Vec<Point> = Vec::new();
    for i in 0..4000 {
        let a = i as f64 / 4000.0 * std::f64::consts::TAU;
        let mut q = p(10.0 * a.k_cos(), 10.0 * a.k_sin());
        // Square notch on the right: x limited to 6 for |y| < 3.
        if q.y.abs() < 3.0 && q.x > 6.0 {
            q.x = 6.0;
        }
        let g = p((q.x / px).round() * px, (q.y / px).round() * px);
        if let Some(&last) = pts.last() {
            if last.dist(g) < 1e-9 {
                continue;
            }
            if (last.x - g.x).abs() > 1e-9 && (last.y - g.y).abs() > 1e-9 {
                pts.push(p(g.x, last.y));
            }
        }
        pts.push(g);
    }
    Path::polyline(&pts, true)
}

#[test]
fn simplify_pixel_staircase() {
    let stairs = pixel_staircase();
    let before = stairs.subpaths[0].nodes.len();
    let tol = 0.15;
    let s = simplify(&stairs, tol).unwrap();
    let nodes = &s.subpaths[0].nodes;
    assert!(before > 400 && nodes.len() <= 24, "{before} → {} nodes", nodes.len());
    assert!(hausdorff(&s, &stairs) <= tol + 1e-3, "{}", hausdorff(&s, &stairs));
    // The notch keeps sharp corners near (6, ±3) and (≈9.5, ±3).
    let corners = nodes.iter().filter(|n| n.kind == NodeKind::Corner).count();
    assert!(corners >= 4, "{corners} corners in {nodes:?}");
}

#[test]
fn simplify_keeps_corners_and_lines() {
    // A rectangle with many collinear points: four corners, straight edges.
    let mut pts = Vec::new();
    for i in 0..10 {
        pts.push(p(i as f64, 0.0));
    }
    for i in 0..5 {
        pts.push(p(10.0, i as f64));
    }
    for i in 0..10 {
        pts.push(p(10.0 - i as f64, 5.0));
    }
    for i in 0..5 {
        pts.push(p(0.0, 5.0 - i as f64));
    }
    let s = simplify(&Path::polyline(&pts, true), 0.05).unwrap();
    assert_eq!(s.subpaths[0].nodes.len(), 4, "{:?}", s.subpaths[0].nodes);
    assert!(s.subpaths[0].nodes.iter().all(|n| n.h_in.is_none() && n.h_out.is_none()));
    // A "D": straight back and a half circle; the two corners stay sharp.
    let mut d = vec![p(0.0, -10.0)];
    for i in 0..=200 {
        let a = -std::f64::consts::FRAC_PI_2 + i as f64 / 200.0 * std::f64::consts::PI;
        d.push(p(10.0 * a.k_cos(), 10.0 * a.k_sin()));
    }
    d.push(p(0.0, 0.0));
    let dp = Path::polyline(&d, true);
    let s = simplify(&dp, 0.05).unwrap();
    let nodes = &s.subpaths[0].nodes;
    assert!(nodes.len() <= 6, "{nodes:?}");
    assert!(nodes.iter().any(|n| n.p.dist(p(0.0, -10.0)) < 0.05 && n.kind == NodeKind::Corner));
    assert!(nodes.iter().any(|n| n.p.dist(p(0.0, 10.0)) < 0.05 && n.kind == NodeKind::Corner));
    assert!(hausdorff(&s, &dp) <= 0.05 + 1e-3);
    // Already clean curves are returned unchanged.
    let e = Path::ellipse(0.0, 0.0, 10.0, 6.0);
    assert_eq!(simplify(&e, 0.1).unwrap(), e);
    // Open noisy line.
    let wave: Vec<Point> = (0..400).map(|i| p(i as f64 * 0.1, 3.0 * (i as f64 * 0.05).k_sin())).collect();
    let wp = Path::polyline(&wave, false);
    let s = simplify(&wp, 0.05).unwrap();
    assert!(!s.subpaths[0].closed);
    assert!(s.subpaths[0].nodes.len() <= 12, "{}", s.subpaths[0].nodes.len());
    assert_eq!(s.subpaths[0].nodes[0].p, wave[0]);
    assert_eq!(s.subpaths[0].nodes.last().unwrap().p, wave[399]);
    assert!(hausdorff(&s, &wp) <= 0.05 + 1e-3);
}

#[test]
fn simplify_edge_cases() {
    assert!(simplify(&Path::rect(0.0, 0.0, 1.0, 1.0), f64::NAN).is_err());
    assert!(simplify(&Path::rect(0.0, 0.0, 1.0, 1.0), -1.0).is_err());
    assert!(simplify(&Path::new(), 0.1).unwrap().is_empty());
    // Degenerate subpaths disappear.
    let flat = Path::polyline(&[p(0.0, 0.0), p(5.0, 0.0), p(10.0, 0.0)], true);
    assert!(simplify(&flat, 0.1).unwrap().is_empty());
    let dot = Path::polyline(&[p(1.0, 1.0), p(1.0, 1.0)], false);
    assert!(simplify(&dot, 0.1).unwrap().is_empty());
    // Duplicate nodes are removed even at tolerance 0.
    let dup = Path::polyline(&[p(0.0, 0.0), p(0.0, 0.0), p(5.0, 0.0), p(5.0, 5.0)], false);
    assert_eq!(simplify(&dup, 0.0).unwrap().subpaths[0].nodes.len(), 3);
}

// ----- break apart ---------------------------------------------------------------------------

#[test]
fn break_apart_islands_and_holes() {
    let mut path = Path::rect(20.0, 0.0, 10.0, 10.0);
    path.subpaths.extend(Path::rect(0.0, 0.0, 10.0, 10.0).subpaths);
    path.subpaths.extend(Path::rect(3.0, 3.0, 4.0, 4.0).subpaths);
    path.subpaths.extend(Path::rect(4.0, 4.0, 2.0, 2.0).subpaths); // island inside the hole
    path.subpaths.extend(Path::polyline(&[p(0.0, 20.0), p(10.0, 20.0)], false).subpaths);
    path.subpaths.extend(Path::rect(40.0, 0.0, 0.4, 0.4).subpaths); // tiny: dropped
    let parts = break_apart(&path).unwrap();
    assert_eq!(parts.len(), 4, "{parts:#?}");
    // Reading order (top, then left): the square with its hole, the other square, the
    // island inside the hole; then the open line.
    assert_eq!(parts[0].subpaths.len(), 2);
    assert!((area_of(&parts[0]) - 84.0).abs() < 1e-9);
    assert_oriented(&parts[0]);
    assert!((area_of(&parts[1]) - 100.0).abs() < 1e-9);
    assert!((area_of(&parts[2]) - 4.0).abs() < 1e-9);
    assert!(!parts[3].subpaths[0].closed);
    // Curves survive when nothing crosses.
    let mut rings = Path::ellipse(0.0, 0.0, 10.0, 10.0);
    rings.subpaths.extend(Path::ellipse(0.0, 0.0, 5.0, 5.0).subpaths);
    rings.subpaths.extend(Path::ellipse(30.0, 0.0, 5.0, 5.0).subpaths);
    let parts = break_apart(&rings).unwrap();
    assert_eq!(parts.len(), 2);
    assert_eq!(parts[0].subpaths.len(), 2);
    assert!(parts.iter().flat_map(|p| &p.subpaths).all(|s| s.nodes.len() == 4 && s.nodes[0].h_in.is_some()));
    // The hole is reversed to counter-clockwise; the outer ring keeps its direction.
    let flat = |s: &SubPath| Path { subpaths: vec![s.clone()] }.flatten(0.05)[0].signed_area();
    assert!(flat(&parts[0].subpaths[0]) > 0.0 && flat(&parts[0].subpaths[1]) < 0.0);
    // Crossing rings: even-odd islands, flattened.
    let mut cross = Path::rect(0.0, 0.0, 10.0, 10.0);
    cross.subpaths.extend(Path::rect(5.0, 5.0, 10.0, 10.0).subpaths);
    let parts = break_apart(&cross).unwrap();
    assert!((total_area(&parts) - 150.0).abs() < 1e-6);
    parts.iter().for_each(assert_clean);
    assert!(break_apart(&Path::new()).unwrap().is_empty());
}

// ----- divide --------------------------------------------------------------------------------

#[test]
fn divide_front_wins() {
    let back = Path::rect(0.0, 0.0, 10.0, 10.0);
    let front = Path::rect(5.0, 0.0, 10.0, 10.0);
    let apart = Path::ellipse(50.0, 50.0, 5.0, 5.0);
    let r = divide(&[back.clone(), front.clone(), apart.clone()], 0.0).unwrap();
    assert_eq!(r.len(), 3);
    assert!((area_of(&r[0]) - 50.0).abs() < 1e-9);
    assert_eq!(r[1], front, "the top piece is unchanged");
    assert_eq!(r[2], apart, "untouched paths keep their curves");
    assert_clean(&r[0]);
    // With overlap the back piece reaches 1 mm under the front one (front shrunk by 1 mm).
    let r = divide(&[back.clone(), front.clone()], 1.0).unwrap();
    assert!((area_of(&r[0]) - 68.0).abs() < 1e-6, "{}", area_of(&r[0]));
    // Fully covered → empty; no area → empty.
    let r = divide(&[Path::rect(2.0, 2.0, 2.0, 2.0), back.clone()], 0.0).unwrap();
    assert!(r[0].is_empty());
    let r = divide(&[Path::polyline(&[p(0.0, 0.0), p(5.0, 5.0)], false), back.clone()], 0.0).unwrap();
    assert!(r[0].is_empty());
    // A hole in the front lets the back show through.
    let mut ring = Path::rect(-5.0, -5.0, 20.0, 20.0);
    ring.subpaths.extend(Path::rect(0.0, 0.0, 10.0, 10.0).subpaths);
    let r = divide(&[Path::rect(-10.0, -10.0, 30.0, 30.0), ring], 0.0).unwrap();
    assert!((area_of(&r[0]) - (900.0 - 300.0)).abs() < 1e-6, "{}", area_of(&r[0]));
    assert_eq!(r[0].subpaths.len(), 3);
    assert_oriented(&r[0]);
    assert!(divide(&[], 0.0).unwrap().is_empty());
    assert!(divide(std::slice::from_ref(&back), -1.0).is_err());
    assert!(divide(&[back], f64::NAN).is_err());
}

// ----- knife ---------------------------------------------------------------------------------

#[test]
fn knife_cuts_areas() {
    let sq = Path::rect(0.0, 0.0, 10.0, 10.0);
    let line = [p(4.0, -5.0), p(4.0, 15.0)];
    let r = knife(&sq, &line, 0.0).unwrap();
    assert_eq!(r.len(), 2);
    assert!((area_of(&r[0]) - 40.0).abs() < 1e-3 && (area_of(&r[1]) - 60.0).abs() < 1e-3, "{r:?}");
    assert!(
        (area_of(&r[0]) + area_of(&r[1]) - 100.0).abs() < 1e-6,
        "{} {} {r:?}",
        area_of(&r[0]),
        area_of(&r[1])
    );
    r.iter().for_each(assert_clean);
    // Each piece is a clean rectangle (4 nodes) despite the cutting band.
    assert!(r.iter().all(|p| p.subpaths[0].nodes.len() == 4), "{r:?}");
    // Overlap: each piece reaches half the overlap past the cut.
    let r = knife(&sq, &line, 2.0).unwrap();
    assert!((area_of(&r[0]) - 50.0).abs() < 1e-3 && (area_of(&r[1]) - 70.0).abs() < 1e-3);
    // A ring cut across: two U shapes.
    let mut ring = sq.clone();
    ring.subpaths.extend(Path::rect(3.0, 3.0, 4.0, 4.0).subpaths);
    let r = knife(&ring, &[p(-1.0, 5.0), p(11.0, 5.0)], 0.0).unwrap();
    assert_eq!(r.len(), 2);
    assert!((total_area(&r) - 84.0).abs() < 1e-3);
    // A cut that continues into a dead end leaves no slit behind.
    let r = knife(&sq, &[p(5.0, -1.0), p(5.0, 11.0), p(8.0, 11.0), p(8.0, 5.0)], 0.0).unwrap();
    assert_eq!(r.len(), 2, "{r:?}");
    assert!((area_of(&r[0]) - 50.0).abs() < 1e-6 && (area_of(&r[1]) - 50.0).abs() < 1e-6, "{r:?}");
    assert!(r.iter().all(|p| p.subpaths.len() == 1 && p.subpaths[0].nodes.len() == 4), "{r:?}");
    // A zigzag knife cuts into three.
    let r = knife(&sq, &[p(2.0, -1.0), p(2.0, 11.0), p(6.0, 11.0), p(6.0, -1.0)], 0.0).unwrap();
    assert_eq!(r.len(), 3, "{r:?}");
    // Not cutting through: the input comes back unchanged (curves kept).
    let circle = Path::ellipse(0.0, 0.0, 10.0, 10.0);
    let r = knife(&circle, &[p(-20.0, 0.0), p(0.0, 0.0)], 0.0).unwrap();
    assert_eq!(r, vec![circle.clone()]);
    let r = knife(&circle, &[p(-20.0, 30.0), p(20.0, 30.0)], 0.0).unwrap();
    assert_eq!(r, vec![circle]);
    // Errors.
    assert!(knife(&sq, &[p(1.0, 1.0)], 0.0).is_err());
    assert!(knife(&sq, &[p(1.0, 1.0), p(f64::NAN, 2.0), p(1.0, 1.0)], 0.0).is_err());
    assert!(knife(&sq, &line, -1.0).is_err());
}

#[test]
fn knife_cuts_lines() {
    let path = Path::polyline(&[p(0.0, 0.0), p(5.0, 0.0), p(10.0, 0.0)], false);
    // Crossing exactly at a node gives two pieces, not three.
    let r = knife(&path, &[p(5.0, -1.0), p(5.0, 1.0)], 0.0).unwrap();
    assert_eq!(r.len(), 2, "{r:?}");
    let len = |p: &Path| p.flatten(0.01)[0].length();
    assert!((len(&r[0]) - 5.0).abs() < 1e-9 && (len(&r[1]) - 5.0).abs() < 1e-9);
    let r = knife(&path, &[p(3.0, -1.0), p(3.0, 1.0), p(7.0, 1.0), p(7.0, -1.0)], 0.0).unwrap();
    assert_eq!(r.len(), 3);
    // Missing the line: unchanged.
    assert_eq!(knife(&path, &[p(0.0, 5.0), p(10.0, 5.0)], 0.0).unwrap(), vec![path]);
}

// ----- properties ----------------------------------------------------------------------------

#[test]
fn hostile_input_never_panics() {
    let mut rng = Rng(42);
    for _ in 0..150 {
        let a = random_path(&mut rng);
        let b = random_path(&mut rng);
        for op in [BoolOp::Union, BoolOp::Subtract, BoolOp::Intersect, BoolOp::Xor] {
            assert_clean(&boolean(op, &a, &b).unwrap());
        }
        let join = [JoinStyle::Round, JoinStyle::Miter, JoinStyle::Bevel][(rng.next() * 3.0) as usize % 3];
        assert_clean(&offset(&a, rng.range(-5.0, 5.0), join).unwrap());
        let s = simplify(&a, rng.range(0.0, 2.0)).unwrap();
        assert!(s.subpaths.iter().all(|sp| sp.nodes.iter().all(|n| n.p.is_finite())));
        for part in break_apart(&a).unwrap() {
            assert!(!part.is_empty());
        }
        let d = divide(&[a.clone(), b.clone()], rng.range(0.0, 1.0)).unwrap();
        assert_eq!(d.len(), 2);
        let line: Vec<Point> = (0..2 + (rng.next() * 3.0) as usize)
            .map(|_| p(rng.range(-40.0, 40.0), rng.range(-40.0, 40.0)))
            .collect();
        let _ = knife(&a, &line, rng.range(0.0, 1.0)).unwrap();
    }
}

#[test]
fn boolean_identities_hold_on_random_polygons() {
    let mut rng = Rng(1234);
    for _ in 0..60 {
        let (ca, cb) = (p(rng.range(-5.0, 5.0), 0.0), p(rng.range(-5.0, 5.0), 5.0));
        let a = Path::polyline(&star(&mut rng, ca, 20.0, 40), true);
        let b = Path::polyline(&star(&mut rng, cb, 15.0, 40), true);
        let (aa, ab) = (area_of(&a), area_of(&b));
        let u = area_of(&boolean(BoolOp::Union, &a, &b).unwrap());
        let i = area_of(&boolean(BoolOp::Intersect, &a, &b).unwrap());
        let s = area_of(&boolean(BoolOp::Subtract, &a, &b).unwrap());
        let x = area_of(&boolean(BoolOp::Xor, &a, &b).unwrap());
        // Dropped slivers and tiny islands may cost a little area.
        let slack = 4.0 * MIN_ISLAND_AREA;
        assert!((u + i - aa - ab).abs() < slack, "{u} + {i} vs {aa} + {ab}");
        assert!((s + i - aa).abs() < slack);
        assert!((x - (u - i)).abs() < slack);
        // Knife pieces add up to the shape.
        let k = knife(&a, &[p(-40.0, rng.range(-10.0, 10.0)), p(40.0, rng.range(-10.0, 10.0))], 0.0).unwrap();
        assert!((total_area(&k) - aa).abs() < slack, "{} vs {aa}", total_area(&k));
        // Divide pieces cover the union exactly once.
        let d = divide(&[a.clone(), b.clone()], 0.0).unwrap();
        assert!((total_area(&d) - u).abs() < slack);
        for r in [boolean(BoolOp::Union, &a, &b).unwrap(), offset(&a, 1.0, JoinStyle::Round).unwrap()] {
            assert_clean(&r);
            assert_oriented(&r);
        }
    }
}

// ----- outline_of ----------------------------------------------------------------------------

#[test]
fn outline_of_objects() {
    let mut e = Engine::new();
    let mut moved = fill(Path::rect(0.0, 0.0, 10.0, 5.0));
    moved.transform = Affine::translate(100.0, 50.0);
    let rect = add(&mut e, moved);
    let o = e.outline_of(&[rect]).unwrap();
    let b = o.bounds();
    assert!((b.min.x - 100.0).abs() < 1e-9 && (b.max.y - 55.0).abs() < 1e-9);
    assert!((area_of(&o) - 50.0).abs() < 1e-9);

    // Open run line: a 0.5 mm band with round ends.
    let run = add(
        &mut e,
        Object::new(
            Shape::Path { path: Path::polyline(&[p(0.0, 0.0), p(10.0, 0.0)], false) },
            StitchKind::Run(RunParams::default()),
            0,
        ),
    );
    let o = e.outline_of(&[run]).unwrap();
    assert!((area_of(&o) - (5.0 + std::f64::consts::PI * 0.0625)).abs() < 0.04, "{}", area_of(&o));

    // Closed run: the area inside.
    let ring = add(
        &mut e,
        Object::new(
            Shape::Path { path: Path::rect(0.0, 20.0, 4.0, 4.0) },
            StitchKind::Run(RunParams::default()),
            0,
        ),
    );
    assert!((area_of(&e.outline_of(&[ring]).unwrap()) - 16.0).abs() < 1e-9);

    // Satin line, scaled ×2: width 3 mm → 6 mm band.
    let mut satin = Object::new(
        Shape::Path { path: Path::polyline(&[p(0.0, 40.0), p(10.0, 40.0)], false) },
        StitchKind::Satin(SatinParams { width: 3.0, ..Default::default() }),
        0,
    );
    satin.transform = Affine::scale(2.0, 2.0);
    let sid = add(&mut e, satin);
    let o = e.outline_of(&[sid]).unwrap();
    assert!((area_of(&o) - (20.0 * 6.0 + std::f64::consts::PI * 9.0)).abs() < 0.7, "{}", area_of(&o));

    // Column: the area between the rails (rail B drawn backwards).
    let col = add(
        &mut e,
        Object::new(
            Shape::Column {
                rail_a: Path::polyline(&[p(0.0, 60.0), p(20.0, 60.0)], false),
                rail_b: Path::polyline(&[p(20.0, 64.0), p(0.0, 64.0)], false),
                rungs: vec![],
            },
            StitchKind::Satin(SatinParams::default()),
            0,
        ),
    );
    assert!((area_of(&e.outline_of(&[col]).unwrap()) - 80.0).abs() < 1e-9);

    // Union of several objects; overlapping ones merge.
    let a = add(&mut e, fill(Path::rect(200.0, 0.0, 10.0, 10.0)));
    let b = add(&mut e, fill(Path::rect(205.0, 0.0, 10.0, 10.0)));
    let o = e.outline_of(&[a, b]).unwrap();
    assert_eq!(o.subpaths.len(), 1);
    assert!((area_of(&o) - 150.0).abs() < 1e-9);
    assert_clean(&o);

    // Manual points and imported stitches: 0.5 mm bands.
    let pts = add(
        &mut e,
        Object::new(Shape::Points { points: vec![p(0.0, 80.0), p(10.0, 80.0)] }, StitchKind::Manual, 0),
    );
    assert!(area_of(&e.outline_of(&[pts]).unwrap()) > 5.0);
    let imp = add(
        &mut e,
        Object::new(
            Shape::Stitches {
                stitches: vec![StitchCmd::stitch(p(0.0, 90.0)), StitchCmd::stitch(p(10.0, 90.0))],
            },
            StitchKind::Imported,
            0,
        ),
    );
    assert!(area_of(&e.outline_of(&[imp]).unwrap()) > 5.0);

    // Text: glyph areas (or a clear error where fonts are unavailable).
    let text = add(
        &mut e,
        Object::new(
            Shape::Text(kasnak_core::TextSpec { text: "Hi".into(), ..Default::default() }),
            StitchKind::Satin(SatinParams::default()),
            0,
        ),
    );
    match e.outline_of(&[text]) {
        Ok(o) => {
            assert!(area_of(&o) > 1.0);
            assert_clean(&o);
        }
        Err(err) => assert!(matches!(err, Error::NotImplemented(_) | Error::Unsupported(_)), "{err}"),
    }

    assert!(e.outline_of(&[]).unwrap().is_empty());
    assert!(e.outline_of(&[fill(Path::rect(0.0, 0.0, 1.0, 1.0)).id]).is_err());
}

// ----- hoops and fabrics ---------------------------------------------------------------------

fn codes(w: &[Warning]) -> Vec<&str> {
    w.iter().map(|w| w.code.as_str()).collect()
}

fn with_hoop(e: &mut Engine, hoop: Option<Hoop>, select: bool) {
    let mut s = e.design().settings.clone();
    s.hoop = if select { hoop.as_ref().map(|h| h.id.clone()) } else { None };
    s.custom_hoop = hoop;
    e.apply(Command::SetSettings { settings: s }).unwrap();
}

fn oval(id: &str, w: f64, h: f64) -> Hoop {
    Hoop { shape: HoopShape::Oval, ..Hoop::new(id, id, w, h) }
}

#[test]
fn custom_rect_hoop_is_used() {
    let mut e = Engine::new();
    add(&mut e, fill(Path::rect(-140.0, -10.0, 280.0, 20.0)));
    assert!(codes(&e.validate().unwrap()).contains(&"hoop_too_small"));
    with_hoop(&mut e, Some(Hoop::new("my-frame", "My frame", 300.0, 200.0)), true);
    let w = e.validate().unwrap();
    assert!(!codes(&w).contains(&"hoop_too_small") && !codes(&w).contains(&"unknown_hoop"), "{w:?}");
    // Defined but not chosen: suggested when it is the only hoop large enough.
    with_hoop(&mut e, Some(Hoop::new("my-frame", "My frame", 300.0, 200.0)), false);
    let w = e.validate().unwrap();
    let h = w.iter().find(|w| w.code == "hoop_too_small").expect("default hoop too small");
    assert!(h.message.contains("My frame"), "{}", h.message);
    // A custom hoop without a usable size is reported and the default hoop is used.
    with_hoop(&mut e, Some(Hoop::new("broken", "Broken", f64::NAN, 0.0)), true);
    let w = e.validate().unwrap();
    assert!(codes(&w).contains(&"unknown_hoop") && codes(&w).contains(&"hoop_too_small"));
    // The custom hoop wins over a machine hoop with the same id.
    let mut e = Engine::new();
    add(&mut e, fill(Path::rect(-60.0, -10.0, 120.0, 20.0)));
    with_hoop(&mut e, Some(Hoop::new("100x100", "Same id, bigger", 130.0, 130.0)), true);
    assert!(!codes(&e.validate().unwrap()).contains(&"hoop_too_small"));
}

#[test]
fn oval_hoops_validate_exactly() {
    // 80 × 80 square: its bounding box fits a 100 mm circle, its corners do not.
    let mut e = Engine::new();
    add(&mut e, fill(Path::rect(-40.0, -40.0, 80.0, 80.0)));
    with_hoop(&mut e, Some(oval("round", 100.0, 100.0)), true);
    let w = e.validate().unwrap();
    let h = w.iter().find(|w| w.code == "hoop_too_small").expect("corners outside the circle");
    assert!(h.message.contains("oval"), "{}", h.message);
    // 69 × 69 square: half-diagonal 48.8 < 50 → fits, and it is centred.
    let mut e = Engine::new();
    add(&mut e, fill(Path::rect(-34.5, -34.5, 69.0, 69.0)));
    with_hoop(&mut e, Some(oval("round", 100.0, 100.0)), true);
    let w = e.validate().unwrap();
    assert!(!codes(&w).contains(&"hoop_too_small") && !codes(&w).contains(&"outside_hoop"), "{w:?}");
    // A 98 mm disc fits exactly when centred …
    let mut e = Engine::new();
    add(&mut e, fill(Path::ellipse(0.0, 0.0, 49.0, 49.0)));
    with_hoop(&mut e, Some(oval("round", 100.0, 100.0)), true);
    let w = e.validate().unwrap();
    assert!(!codes(&w).contains(&"hoop_too_small") && !codes(&w).contains(&"outside_hoop"), "{w:?}");
    // … and a small disc off-centre is inside the rectangle around the oval but not the oval.
    let mut e = Engine::new();
    add(&mut e, fill(Path::ellipse(25.0, 25.0, 20.0, 20.0)));
    with_hoop(&mut e, Some(oval("round", 100.0, 100.0)), true);
    let w = e.validate().unwrap();
    assert!(!codes(&w).contains(&"hoop_too_small"), "{w:?}");
    assert!(codes(&w).contains(&"outside_hoop"), "{w:?}");
    // Rotation hint for a wide oval.
    let mut e = Engine::new();
    add(&mut e, fill(Path::rect(-30.0, -75.0, 60.0, 150.0)));
    with_hoop(&mut e, Some(oval("wide", 200.0, 100.0)), true);
    let w = e.validate().unwrap();
    let h = w.iter().find(|w| w.code == "hoop_too_small").expect("too tall");
    assert!(h.message.contains("rotated"), "{}", h.message);
}

#[test]
fn smallest_enclosing_circle_is_minimal() {
    let mut rng = Rng(99);
    for _ in 0..200 {
        let n = 1 + (rng.next() * 12.0) as usize;
        let pts: Vec<Point> = (0..n).map(|_| p(rng.range(-10.0, 10.0), rng.range(-10.0, 10.0))).collect();
        let (c, r) = validate::min_enclosing_circle(&pts);
        assert!(pts.iter().all(|q| q.dist(c) <= r + 1e-9));
        // Brute force over pairs and triples.
        let mut best = f64::INFINITY;
        let covers = |m: Point, rr: f64| pts.iter().all(|q| q.dist(m) <= rr + 1e-9);
        for i in 0..n {
            for j in i..n {
                let (m, rr) = (pts[i].lerp(pts[j], 0.5), pts[i].dist(pts[j]) / 2.0);
                if covers(m, rr) {
                    best = best.min(rr);
                }
                for k in j + 1..n {
                    let (a, b, cc) = (pts[i], pts[j], pts[k]);
                    let d = 2.0 * (a.x * (b.y - cc.y) + b.x * (cc.y - a.y) + cc.x * (a.y - b.y));
                    if d.abs() < 1e-12 {
                        continue;
                    }
                    let (a2, b2, c2) = (a.dot(a), b.dot(b), cc.dot(cc));
                    let m = p(
                        (a2 * (b.y - cc.y) + b2 * (cc.y - a.y) + c2 * (a.y - b.y)) / d,
                        (a2 * (cc.x - b.x) + b2 * (a.x - cc.x) + c2 * (b.x - a.x)) / d,
                    );
                    let rr = m.dist(a);
                    if covers(m, rr) {
                        best = best.min(rr);
                    }
                }
            }
        }
        assert!((r - best).abs() < 1e-6, "{r} vs {best}");
    }
}

#[test]
fn custom_fabric_is_used_and_invalidates_the_cache() {
    let mut e = Engine::new();
    let id = add(&mut e, fill(Path::rect(0.0, 0.0, 30.0, 30.0)));
    let before = e.object_stitches(id).unwrap().stitch_count();
    let mut s = e.design().settings.clone();
    let mine = FabricProfile {
        id: "user-denim".into(),
        name: "My denim".into(),
        spacing_factor: 1.0,
        pull_comp_add: 0.1,
        underlay: UnderlayStrength::Strong,
        notes: String::new(),
        cap: false,
    };
    s.custom_fabric = Some(mine.clone());
    // Stored but not selected: the built-in fabric stays in use.
    e.apply(Command::SetSettings { settings: s.clone() }).unwrap();
    assert_eq!(e.fabric().id, "woven-cotton");
    s.fabric = "user-denim".into();
    e.apply(Command::SetSettings { settings: s.clone() }).unwrap();
    assert_eq!(e.fabric(), mine);
    assert!(!codes(&e.validate().unwrap()).contains(&"unknown_fabric"));
    let with_mine = e.object_stitches(id).unwrap().stitch_count();
    // Editing the user fabric under the same id regenerates (half the density).
    s.custom_fabric = Some(FabricProfile { spacing_factor: 2.0, ..mine });
    e.apply(Command::SetSettings { settings: s }).unwrap();
    let sparse = e.object_stitches(id).unwrap().stitch_count();
    assert!(sparse < with_mine, "{sparse} vs {with_mine} (before {before})");
}

// ----- performance (release: `cargo test -p kasnak-engine --release --lib shaping_timings -- --ignored --nocapture`)

/// A traced-looking 2,000-node outline (see [`traced_blob`]) moved and scaled.
fn blob_at(n: usize, dx: f64, dy: f64, scale: f64) -> Path {
    traced_blob(n, 0.03).transform(&Affine::scale(scale, scale).then(&Affine::translate(dx, dy)))
}

/// Runs every shaping call on `a` and `b`; returns the slowest average (ms).
fn timing_suite(label: &str, a: &Path, b: &Path) -> f64 {
    use std::time::Instant;
    let time = |name: &str, f: &mut dyn FnMut()| {
        f();
        let t = Instant::now();
        let runs = 5;
        for _ in 0..runs {
            f();
        }
        let ms = t.elapsed().as_secs_f64() * 1000.0 / runs as f64;
        eprintln!("{label:<8} {name:<36} {ms:8.2} ms");
        ms
    };
    let mut worst: f64 = 0.0;
    for op in [BoolOp::Union, BoolOp::Subtract, BoolOp::Intersect, BoolOp::Xor] {
        worst = worst.max(time(&format!("boolean {op:?}"), &mut || {
            boolean(op, a, b).unwrap();
        }));
    }
    worst = worst.max(time("offset +2 round", &mut || {
        offset(a, 2.0, JoinStyle::Round).unwrap();
    }));
    worst = worst.max(time("offset -2 miter", &mut || {
        offset(a, -2.0, JoinStyle::Miter).unwrap();
    }));
    worst = worst.max(time("simplify 0.1", &mut || {
        simplify(a, 0.1).unwrap();
    }));
    let mut both = a.clone();
    both.subpaths.extend(b.subpaths.clone());
    worst = worst.max(time("break apart (a + b)", &mut || {
        break_apart(&both).unwrap();
    }));
    worst = worst.max(time("divide overlap 0.5", &mut || {
        divide(&[a.clone(), b.clone()], 0.5).unwrap();
    }));
    worst = worst.max(time("knife overlap 0.5", &mut || {
        knife(a, &[p(-60.0, -5.0), p(0.0, 3.0), p(60.0, 8.0)], 0.5).unwrap();
    }));
    worst
}

#[test]
#[ignore]
fn shaping_timings() {
    // Typical shapes: traced-looking 2,000-node outlines that overlap.
    let a = blob_at(2000, 0.0, 0.0, 1.0);
    let b = blob_at(2000, 12.0, 6.0, 0.8);
    let traced = traced_blob(500, 0.02);
    let s = simplify(&traced, 0.1).unwrap();
    eprintln!("simplify: traced 500 nodes → {} nodes at 0.1 mm", s.subpaths[0].nodes.len());
    let stairs = pixel_staircase();
    let s = simplify(&stairs, 0.15).unwrap();
    eprintln!(
        "simplify: pixel staircase {} nodes → {} nodes at 0.15 mm",
        stairs.subpaths[0].nodes.len(),
        s.subpaths[0].nodes.len()
    );
    let typical = timing_suite("typical", &a, &b);
    let mut e = Engine::new();
    let ids: Vec<ObjectId> =
        (0..20).map(|i| add(&mut e, fill(Path::ellipse(i as f64 * 8.0, 0.0, 6.0, 6.0)))).collect();
    let t = std::time::Instant::now();
    e.outline_of(&ids).unwrap();
    eprintln!("outline_of 20 overlapping ellipses {:8.2} ms", t.elapsed().as_secs_f64() * 1000.0);
    // Stress: random 2,000-spike stars crossing each other tens of thousands of times.
    let mut rng = Rng(5);
    let sa = Path::polyline(&star(&mut rng, p(0.0, 0.0), 40.0, 2000), true);
    let sb = Path::polyline(&star(&mut rng, p(15.0, 10.0), 40.0, 2000), true);
    let stress = timing_suite("stress", &sa, &sb);
    eprintln!("worst: typical {typical:.2} ms, stress {stress:.2} ms");
    if !cfg!(debug_assertions) {
        assert!(typical < 50.0, "slowest shaping call on typical shapes took {typical:.1} ms");
    }
}
