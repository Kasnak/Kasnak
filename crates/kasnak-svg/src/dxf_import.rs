//! DXF import (IO-03): ASCII DXF (R12 … current) to objects through the same placement and
//! classification steps as the SVG import. See `docs/formats/vector.md`.
//!
//! - **Entities:** `LINE`, `LWPOLYLINE` and 2-D `POLYLINE` (bulges = arcs, constant widths),
//!   `CIRCLE`, `ARC`, `ELLIPSE`, `SPLINE` (sampled), `SOLID`, `HATCH` (polyline, line, arc,
//!   ellipse and spline edges) and `INSERT` (blocks with scale, rotation, arrays; nested ≤ 16).
//!   Text, dimensions, images and 3-D entities are skipped.
//! - **Units:** `$INSUNITS` (unitless = mm); Y is flipped (DXF is Y up).
//! - **Colours:** true colour (420), else the AutoCAD colour index (62) or the layer's colour;
//!   index 7 (white / black) is black. Entities on layers that are off or frozen are skipped.
//! - **Shapes:** `HATCH` and `SOLID` are filled areas. Closed contours (closed polylines,
//!   circles, closed splines and chains of lines that meet) are filled areas too — grouped per
//!   layer and colour so holes stay holes — unless the file has hatches, in which case they
//!   are outlines. Open lines are chained end to end and become strokes; polylines with a
//!   constant width become strokes of that width (satin from 1 mm). Objects take the layer
//!   name (layer "0" = automatic names).

use crate::SvgImportOptions;
use crate::convert::{MAX_NODES, MAX_SHAPES, PaintKind, RawShape, classify_nodes};
use crate::dxf::aci_rgb;
use crate::geometry::{Ring, depths, islands, nesting};
use kasnak_core::{Affine, Error, NodeKind, Object, Path, PathNode, Point, Result, Rgb, SubPath, Thread};
use std::collections::HashMap;
use std::f64::consts::{PI, TAU};

/// Largest accepted DXF file (bytes).
pub const MAX_DXF_BYTES: usize = 64 * 1024 * 1024;
/// Most entities after expanding block references.
const MAX_PRIMS: usize = 200_000;
/// Deepest block nesting.
const MAX_INSERT_DEPTH: usize = 16;
/// Most copies of one `INSERT` array.
const MAX_ARRAY: i64 = 10_000;
/// Most entity expansions (block references included).
const MAX_EXPANSIONS: usize = 2_000_000;
/// Line ends closer than this (mm) are joined.
const JOIN_TOL_MM: f64 = 0.01;

#[derive(Debug, Clone, Copy)]
struct Pair<'a> {
    code: i32,
    value: &'a str,
}

impl Pair<'_> {
    fn f(&self) -> f64 {
        self.value.parse::<f64>().ok().filter(|v| v.is_finite()).unwrap_or(0.0)
    }

    fn i(&self) -> i64 {
        self.value
            .parse::<i64>()
            .ok()
            .or_else(|| self.value.parse::<f64>().ok().map(|v| v as i64))
            .unwrap_or(0)
    }
}

/// An entity: its type and its group codes (up to the next code 0); `POLYLINE` carries its
/// `VERTEX` records.
#[derive(Debug, Clone)]
struct Ent<'a> {
    kind: &'a str,
    pairs: &'a [Pair<'a>],
    vertices: Vec<&'a [Pair<'a>]>,
    /// Position in the file (sewing order).
    order: usize,
}

impl<'a> Ent<'a> {
    fn get(&self, code: i32) -> Option<Pair<'a>> {
        self.pairs.iter().find(|p| p.code == code).copied()
    }

    fn f(&self, code: i32, default: f64) -> f64 {
        self.get(code).map_or(default, |p| p.f())
    }

    fn layer(&self) -> &'a str {
        self.get(8).map_or("0", |p| p.value)
    }
}

#[derive(Debug, Clone, Copy)]
struct Layer {
    color: Rgb,
    visible: bool,
}

struct Block<'a> {
    base: Point,
    ents: Vec<Ent<'a>>,
}

/// A drawable primitive in DXF coordinates (Y up), before unit conversion.
#[derive(Debug, Clone)]
struct Prim {
    path: Path,
    /// Filled region (hatch / solid).
    region: bool,
    /// Constant line width (drawing units), 0 = none.
    width: f64,
    layer: String,
    color: Rgb,
    order: usize,
}

/// Convert an ASCII DXF document to objects, like [`crate::import_svg`].
pub fn import_dxf(bytes: &[u8], options: &SvgImportOptions) -> Result<(Vec<Object>, Vec<Thread>)> {
    if let Some(w) = options.target_width_mm
        && !(w.is_finite() && w > 0.0)
    {
        return Err(Error::Invalid(format!("target width must be a positive number of mm (got {w})")));
    }
    if bytes.len() > MAX_DXF_BYTES {
        return Err(Error::Invalid(format!(
            "DXF file is too large ({} MB; the limit is {} MB)",
            bytes.len().div_ceil(1024 * 1024),
            MAX_DXF_BYTES / (1024 * 1024)
        )));
    }
    if bytes.starts_with(b"AutoCAD Binary DXF") {
        return Err(Error::Unsupported(
            "binary DXF files are not supported; save the drawing as ASCII DXF".into(),
        ));
    }
    let text = String::from_utf8_lossy(bytes);
    let pairs = parse_pairs(&text)?;
    let doc = structure(&pairs)?;
    let mut prims = Vec::new();
    let mut calls = 0usize;
    for e in &doc.entities {
        expand(e, &doc, &Affine::IDENTITY, None, 0, &mut prims, &mut calls)?;
    }
    let units = doc.units;
    let to_mm = Affine([units, 0.0, 0.0, -units, 0.0, 0.0]);
    let shapes = to_shapes(prims, &to_mm, units)?;
    crate::place_and_classify(shapes, options, no_shapes)
}

fn no_shapes() -> Error {
    Error::Invalid("the DXF contains no lines or shapes to import (text and images are not imported)".into())
}

fn parse_pairs(text: &str) -> Result<Vec<Pair<'_>>> {
    let mut lines = text.lines();
    let mut out = Vec::new();
    let mut n = 0usize;
    while let Some(code) = lines.next() {
        n += 1;
        let code = code.trim();
        if code.is_empty() {
            continue;
        }
        let Some(value) = lines.next() else { break };
        n += 1;
        let code: i32 =
            code.parse().map_err(|_| Error::Parse(format!("invalid DXF: bad group code at line {n}")))?;
        out.push(Pair { code, value: value.trim() });
        if code == 0 && value.trim() == "EOF" {
            break;
        }
    }
    if out.is_empty() {
        return Err(Error::Parse("invalid DXF: no data".into()));
    }
    Ok(out)
}

struct Doc<'a> {
    units: f64,
    layers: HashMap<&'a str, Layer>,
    blocks: HashMap<&'a str, Block<'a>>,
    entities: Vec<Ent<'a>>,
}

/// Millimetres per drawing unit for `$INSUNITS`.
fn unit_mm(code: i64) -> f64 {
    match code {
        1 => 25.4,
        2 => 304.8,
        3 => 1_609_344.0,
        5 => 10.0,
        6 => 1000.0,
        7 => 1_000_000.0,
        8 => 0.000_025_4,
        9 => 0.0254,
        10 => 914.4,
        11 => 1e-7,
        12 => 1e-6,
        13 => 1e-3,
        14 => 100.0,
        15 => 10_000.0,
        16 => 100_000.0,
        _ => 1.0,
    }
}

fn color_of(pairs: &[Pair]) -> Option<(Option<Rgb>, i64)> {
    let aci = pairs.iter().find(|p| p.code == 62).map(|p| p.i());
    let tc = pairs.iter().find(|p| p.code == 420).map(|p| p.i());
    match (tc, aci) {
        (Some(t), _) if (0..=0xff_ffff).contains(&t) => {
            Some((Some(Rgb::new((t >> 16) as u8, (t >> 8) as u8, t as u8)), aci.unwrap_or(1)))
        }
        (_, Some(a)) => Some((None, a)),
        _ => None,
    }
}

fn aci_thread(a: i64) -> Rgb {
    let a = a.unsigned_abs();
    if a == 7 || a == 0 || a > 255 { Rgb::new(0, 0, 0) } else { aci_rgb(a as u8) }
}

/// Split the pairs into records and sections.
fn structure<'a>(pairs: &'a [Pair<'a>]) -> Result<Doc<'a>> {
    // Records: each starts with a code-0 pair.
    let mut records: Vec<(&'a str, &'a [Pair<'a>])> = Vec::new();
    let mut i = 0;
    while i < pairs.len() {
        if pairs[i].code != 0 {
            i += 1;
            continue;
        }
        let start = i + 1;
        let mut j = start;
        while j < pairs.len() && pairs[j].code != 0 {
            j += 1;
        }
        records.push((pairs[i].value, &pairs[start..j]));
        i = j;
    }
    let mut doc = Doc { units: 1.0, layers: HashMap::new(), blocks: HashMap::new(), entities: Vec::new() };
    let mut section = "";
    let mut block: Option<(&'a str, Block<'a>)> = None;
    let mut k = 0;
    while k < records.len() {
        let (kind, body) = records[k];
        k += 1;
        match kind {
            "SECTION" => {
                section = body.iter().find(|p| p.code == 2).map_or("", |p| p.value);
                if section == "HEADER" {
                    for w in body.windows(2) {
                        if w[0].code == 9 && w[0].value == "$INSUNITS" {
                            doc.units = unit_mm(w[1].i());
                        }
                    }
                }
                continue;
            }
            "ENDSEC" => {
                section = "";
                continue;
            }
            "EOF" => break,
            _ => {}
        }
        match section {
            "TABLES" if kind == "LAYER" => {
                let name = body.iter().find(|p| p.code == 2).map_or("0", |p| p.value);
                let (tc, aci) = color_of(body).unwrap_or((None, 7));
                let frozen = body.iter().find(|p| p.code == 70).is_some_and(|p| p.i() & 1 != 0);
                doc.layers.insert(
                    name,
                    Layer { color: tc.unwrap_or_else(|| aci_thread(aci)), visible: aci >= 0 && !frozen },
                );
            }
            "BLOCKS" => match kind {
                "BLOCK" => {
                    let name = body.iter().find(|p| p.code == 2).map_or("", |p| p.value);
                    let get = |c: i32| body.iter().find(|p| p.code == c).map_or(0.0, |p| p.f());
                    block = Some((name, Block { base: Point::new(get(10), get(20)), ents: Vec::new() }));
                }
                "ENDBLK" => {
                    if let Some((name, b)) = block.take() {
                        doc.blocks.insert(name, b);
                    }
                }
                _ => {
                    let (e, next) = entity(&records, k - 1);
                    k = next;
                    if let Some((_, b)) = block.as_mut() {
                        b.ents.push(e);
                    }
                }
            },
            "ENTITIES" => {
                let (e, next) = entity(&records, k - 1);
                k = next;
                doc.entities.push(e);
            }
            _ => {}
        }
    }
    Ok(doc)
}

/// The entity at record `at` (with the `VERTEX` records of a `POLYLINE`); returns the next
/// record index.
fn entity<'a>(records: &[(&'a str, &'a [Pair<'a>])], at: usize) -> (Ent<'a>, usize) {
    let (kind, pairs) = records[at];
    let mut e = Ent { kind, pairs, vertices: Vec::new(), order: at };
    let mut k = at + 1;
    if kind == "POLYLINE" {
        while k < records.len() && records[k].0 == "VERTEX" {
            e.vertices.push(records[k].1);
            k += 1;
        }
        if k < records.len() && records[k].0 == "SEQEND" {
            k += 1;
        }
    }
    (e, k)
}

// ----- geometry builders ----------------------------------------------------------------------

/// Path builder for DXF geometry (Y up, drawing units).
#[derive(Default)]
struct Pb {
    nodes: Vec<PathNode>,
}

impl Pb {
    fn start(p: Point) -> Self {
        Pb { nodes: vec![PathNode::corner(p)] }
    }

    fn last(&self) -> Option<Point> {
        self.nodes.last().map(|n| n.p)
    }

    fn line(&mut self, p: Point) {
        if self.last().is_some_and(|l| l.dist(p) < 1e-12) {
            return;
        }
        self.nodes.push(PathNode::corner(p));
    }

    fn cubic(&mut self, c1: Point, c2: Point, p: Point) {
        if let Some(l) = self.nodes.last_mut() {
            l.h_out = Some(c1);
        }
        self.nodes.push(PathNode { p, h_in: Some(c2), h_out: None, kind: NodeKind::Corner });
    }

    /// Circular arc around `c` with radius `r` from angle `a0` sweeping `sweep` (radians,
    /// positive = counter-clockwise in Y-up coordinates). Starts with a line to the arc start.
    fn arc(&mut self, c: Point, r: f64, a0: f64, sweep: f64) {
        self.elliptic(&Affine([r, 0.0, 0.0, r, c.x, c.y]), a0, sweep);
    }

    /// Arc of the unit circle mapped through `m` (ellipses).
    fn elliptic(&mut self, m: &Affine, a0: f64, sweep: f64) {
        if !(a0.is_finite() && sweep.is_finite()) {
            return;
        }
        let n = ((sweep.abs() / (PI / 2.0)).ceil() as usize).clamp(1, 64);
        let step = sweep / n as f64;
        let k = 4.0 / 3.0 * (step / 4.0).tan();
        let at = |a: f64| Point::new(a.cos(), a.sin());
        let start = m.apply(at(a0));
        if self.nodes.is_empty() {
            self.nodes.push(PathNode::corner(start));
        } else {
            self.line(start);
        }
        for i in 0..n {
            let (s, e) = (a0 + step * i as f64, a0 + step * (i + 1) as f64);
            let (p0, p1) = (at(s), at(e));
            let c1 = p0 + Point::new(-p0.y, p0.x) * k;
            let c2 = p1 - Point::new(-p1.y, p1.x) * k;
            self.cubic(m.apply(c1), m.apply(c2), m.apply(p1));
        }
    }

    /// Straight segment or bulge arc to `p`.
    fn bulge_to(&mut self, p: Point, bulge: f64) {
        let Some(p0) = self.last() else {
            self.nodes.push(PathNode::corner(p));
            return;
        };
        let chord = p0.dist(p);
        if bulge.abs() < 1e-9 || !bulge.is_finite() || chord < 1e-12 {
            self.line(p);
            return;
        }
        let sweep = 4.0 * bulge.atan();
        let left = Point::new(-(p.y - p0.y), p.x - p0.x) * (1.0 / chord);
        let d = chord / 2.0 * (1.0 - bulge * bulge) / (2.0 * bulge);
        let c = p0.lerp(p, 0.5) + left * d;
        let r = c.dist(p0);
        let a0 = (p0.y - c.y).atan2(p0.x - c.x);
        self.arc(c, r, a0, sweep);
        // Land exactly on the vertex.
        if let Some(l) = self.nodes.last_mut() {
            l.p = p;
        }
    }

    fn finish(mut self, closed: bool) -> Option<SubPath> {
        if closed && self.nodes.len() >= 2 {
            let first = self.nodes[0].p;
            if let Some(last) = self.nodes.pop_if(|l| l.p.dist(first) < 1e-9) {
                self.nodes[0].h_in = last.h_in;
            }
        }
        (self.nodes.len() >= 2).then_some(SubPath { nodes: self.nodes, closed })
    }
}

/// Uniform clamped knot vector.
fn clamped_knots(n: usize, degree: usize) -> Vec<f64> {
    let m = n + degree + 1;
    (0..m)
        .map(|i| {
            if i <= degree {
                0.0
            } else if i >= n {
                1.0
            } else {
                (i - degree) as f64 / (n - degree) as f64
            }
        })
        .collect()
}

/// Sample a (possibly rational) B-spline.
fn bspline(degree: usize, knots: &[f64], ctrl: &[Point], weights: &[f64]) -> Vec<Point> {
    let n = ctrl.len();
    let p = degree.clamp(1, 11).min(n.saturating_sub(1)).max(1);
    if n < 2 {
        return ctrl.to_vec();
    }
    let knots: Vec<f64> = if knots.len() == n + p + 1 && knots.windows(2).all(|w| w[1] >= w[0]) {
        knots.to_vec()
    } else {
        clamped_knots(n, p)
    };
    let w = |i: usize| weights.get(i).copied().filter(|w| *w > 0.0 && w.is_finite()).unwrap_or(1.0);
    let (t0, t1) = (knots[p], knots[n]);
    if !t0.is_finite() || !t1.is_finite() || t1 <= t0 {
        return ctrl.to_vec();
    }
    let samples = (n * 12).clamp(16, 20_000);
    (0..=samples)
        .map(|s| {
            let t = t0 + (t1 - t0) * s as f64 / samples as f64;
            // Knot span.
            let mut k = p;
            while k + 1 < n && knots[k + 1] <= t {
                k += 1;
            }
            // De Boor in homogeneous coordinates.
            let mut d: Vec<(f64, f64, f64)> = (0..=p)
                .map(|j| {
                    let i = (k + j).saturating_sub(p).min(n - 1);
                    let wi = w(i);
                    (ctrl[i].x * wi, ctrl[i].y * wi, wi)
                })
                .collect();
            for r in 1..=p {
                for j in (r..=p).rev() {
                    let i = k + j - p;
                    let den =
                        knots.get(i + p + 1 - r).copied().unwrap_or(t1) - knots.get(i).copied().unwrap_or(t0);
                    let a = if den.abs() < 1e-12 { 0.0 } else { (t - knots[i]) / den };
                    d[j] = (
                        (1.0 - a) * d[j - 1].0 + a * d[j].0,
                        (1.0 - a) * d[j - 1].1 + a * d[j].1,
                        (1.0 - a) * d[j - 1].2 + a * d[j].2,
                    );
                }
            }
            let (x, y, wt) = d[p];
            if wt.abs() < 1e-12 { Point::new(x, y) } else { Point::new(x / wt, y / wt) }
        })
        .collect()
}

fn pt(e: &Ent, cx: i32, cy: i32) -> Point {
    Point::new(e.f(cx, 0.0), e.f(cy, 0.0))
}

/// Object coordinate system of 2-D entities: an extrusion of (0, 0, −1) mirrors X.
fn ocs(e: &Ent) -> Affine {
    if e.f(230, 1.0) < 0.0 { Affine::scale(-1.0, 1.0) } else { Affine::IDENTITY }
}

/// Subpaths of one entity (drawing units, Y up, before the insert transform); the region
/// flag and constant width.
fn entity_geometry(e: &Ent) -> (Vec<SubPath>, bool, f64) {
    let mut out = Vec::new();
    let mut region = false;
    let mut width = 0.0;
    match e.kind {
        "LINE" => {
            let mut b = Pb::start(pt(e, 10, 20));
            b.line(pt(e, 11, 21));
            out.extend(b.finish(false));
        }
        "LWPOLYLINE" => {
            let closed = e.get(70).is_some_and(|p| p.i() & 1 != 0);
            width = e.f(43, 0.0).abs();
            // Vertices: 10, 20 then optional 40 / 41 / 42 until the next 10.
            let mut verts: Vec<(Point, f64)> = Vec::new();
            let mut x: Option<f64> = None;
            for p in e.pairs {
                match p.code {
                    10 => x = Some(p.f()),
                    20 => {
                        if let Some(xv) = x.take() {
                            verts.push((Point::new(xv, p.f()), 0.0));
                        }
                    }
                    42 => {
                        if let Some(v) = verts.last_mut() {
                            v.1 = p.f();
                        }
                    }
                    _ => {}
                }
            }
            out.extend(bulge_path(&verts, closed));
        }
        "POLYLINE" => {
            let flags = e.get(70).map_or(0, |p| p.i());
            if flags & (16 | 64) == 0 {
                let closed = flags & 1 != 0;
                let w0 = e.f(40, 0.0).abs();
                let w1 = e.f(41, 0.0).abs();
                width = if (w0 - w1).abs() < 1e-9 { w0 } else { 0.0 };
                let verts: Vec<(Point, f64)> = e
                    .vertices
                    .iter()
                    .filter(|v| v.iter().find(|p| p.code == 70).map_or(0, |p| p.i()) & (16 | 128) == 0)
                    .map(|v| {
                        let get = |c: i32| v.iter().find(|p| p.code == c).map_or(0.0, |p| p.f());
                        (Point::new(get(10), get(20)), get(42))
                    })
                    .collect();
                out.extend(bulge_path(&verts, closed));
            }
        }
        "CIRCLE" => {
            let r = e.f(40, 0.0).abs();
            if r > 0.0 {
                let mut b = Pb::default();
                b.arc(pt(e, 10, 20), r, 0.0, TAU);
                out.extend(b.finish(true));
            }
        }
        "ARC" => {
            let r = e.f(40, 0.0).abs();
            let a0 = e.f(50, 0.0).to_radians();
            let mut a1 = e.f(51, 360.0).to_radians();
            while a1 <= a0 {
                a1 += TAU;
            }
            if r > 0.0 && a1 - a0 < 2.0 * TAU {
                let mut b = Pb::default();
                b.arc(pt(e, 10, 20), r, a0, a1 - a0);
                out.extend(b.finish(false));
            }
        }
        "ELLIPSE" => {
            let c = pt(e, 10, 20);
            let m = pt(e, 11, 21);
            let ratio = e.f(40, 1.0);
            let t0 = e.f(41, 0.0);
            let mut t1 = e.f(42, TAU);
            while t1 <= t0 {
                t1 += TAU;
            }
            if m.length() > 0.0 && t1 - t0 < 2.0 * TAU {
                let full = (t1 - t0 - TAU).abs() < 1e-6;
                let map = Affine([m.x, m.y, -ratio * m.y, ratio * m.x, c.x, c.y]);
                let mut b = Pb::default();
                b.elliptic(&map, t0, t1 - t0);
                out.extend(b.finish(full));
            }
        }
        "SPLINE" => {
            let flags = e.get(70).map_or(0, |p| p.i());
            let degree = e.get(71).map_or(3, |p| p.i()).clamp(1, 11) as usize;
            let knots: Vec<f64> = e.pairs.iter().filter(|p| p.code == 40).map(|p| p.f()).collect();
            let weights: Vec<f64> = e.pairs.iter().filter(|p| p.code == 41).map(|p| p.f()).collect();
            let ctrl = points_of(e.pairs, 10, 20);
            let fit = points_of(e.pairs, 11, 21);
            let pts = if ctrl.len() >= 2 { bspline(degree, &knots, &ctrl, &weights) } else { fit };
            let closed = flags & 1 != 0;
            if pts.len() >= 2 {
                let mut b = Pb::start(pts[0]);
                for q in &pts[1..] {
                    b.line(*q);
                }
                out.extend(b.finish(closed));
            }
        }
        "SOLID" | "TRACE" => {
            let (a, b2, c, d) = (pt(e, 10, 20), pt(e, 11, 21), pt(e, 12, 22), pt(e, 13, 23));
            let mut b = Pb::start(a);
            b.line(b2);
            b.line(d);
            b.line(c);
            out.extend(b.finish(true));
            region = true;
        }
        "HATCH" => {
            out.extend(hatch_boundaries(e.pairs));
            region = true;
        }
        _ => {}
    }
    (out, region, width)
}

fn points_of(pairs: &[Pair], cx: i32, cy: i32) -> Vec<Point> {
    let mut out = Vec::new();
    let mut x: Option<f64> = None;
    for p in pairs {
        if p.code == cx {
            x = Some(p.f());
        } else if p.code == cy
            && let Some(xv) = x.take()
        {
            out.push(Point::new(xv, p.f()));
        }
    }
    out
}

fn bulge_path(verts: &[(Point, f64)], closed: bool) -> Option<SubPath> {
    let first = verts.first()?;
    let mut b = Pb::start(first.0);
    for w in verts.windows(2) {
        b.bulge_to(w[1].0, w[0].1);
    }
    if closed && verts.len() >= 2 {
        let last = verts[verts.len() - 1];
        if last.1.abs() > 1e-9 {
            b.bulge_to(first.0, last.1);
        }
    }
    b.finish(closed)
}

/// Boundary loops of a `HATCH`.
fn hatch_boundaries(pairs: &[Pair]) -> Vec<SubPath> {
    let mut out = Vec::new();
    let Some(start) = pairs.iter().position(|p| p.code == 91) else { return out };
    let count = pairs[start].i().clamp(0, 100_000);
    let mut i = start + 1;
    let next = |i: &mut usize, code: i32| -> Option<Pair> {
        // The next pair with `code`, not crossing into the next boundary path.
        while *i < pairs.len() {
            let p = pairs[*i];
            *i += 1;
            if p.code == code {
                return Some(p);
            }
            if p.code == 92 && code != 92 {
                *i -= 1;
                return None;
            }
        }
        None
    };
    for _ in 0..count {
        let Some(flags) = next(&mut i, 92) else { break };
        if flags.i() & 2 != 0 {
            // Polyline boundary.
            let has_bulge = next(&mut i, 72).is_some_and(|p| p.i() != 0);
            let n = next(&mut i, 93).map_or(0, |p| p.i()).clamp(0, 1_000_000);
            let mut verts = Vec::new();
            for _ in 0..n {
                let (Some(x), Some(y)) = (next(&mut i, 10), next(&mut i, 20)) else { break };
                let bulge = if has_bulge && pairs.get(i).is_some_and(|p| p.code == 42) {
                    i += 1;
                    pairs[i - 1].f()
                } else {
                    0.0
                };
                verts.push((Point::new(x.f(), y.f()), bulge));
            }
            out.extend(bulge_path(&verts, true));
        } else {
            let n = next(&mut i, 93).map_or(0, |p| p.i()).clamp(0, 1_000_000);
            let mut b = Pb::default();
            for _ in 0..n {
                let Some(kind) = next(&mut i, 72) else { break };
                let f = |i: &mut usize, c: i32| next(i, c).map_or(0.0, |p| p.f());
                match kind.i() {
                    1 => {
                        let (x0, y0, x1, y1) = (f(&mut i, 10), f(&mut i, 20), f(&mut i, 11), f(&mut i, 21));
                        if b.nodes.is_empty() {
                            b.nodes.push(PathNode::corner(Point::new(x0, y0)));
                        } else {
                            b.line(Point::new(x0, y0));
                        }
                        b.line(Point::new(x1, y1));
                    }
                    2 => {
                        let c = Point::new(f(&mut i, 10), f(&mut i, 20));
                        let r = f(&mut i, 40);
                        let (s, e) = (f(&mut i, 50).to_radians(), f(&mut i, 51).to_radians());
                        let ccw = next(&mut i, 73).is_none_or(|p| p.i() != 0);
                        let (a0, sweep) = arc_sweep(s, e, ccw);
                        b.arc(c, r, a0, sweep);
                    }
                    3 => {
                        let c = Point::new(f(&mut i, 10), f(&mut i, 20));
                        let m = Point::new(f(&mut i, 11), f(&mut i, 21));
                        let ratio = f(&mut i, 40);
                        let (s, e) = (f(&mut i, 50).to_radians(), f(&mut i, 51).to_radians());
                        let ccw = next(&mut i, 73).is_none_or(|p| p.i() != 0);
                        let (a0, sweep) = arc_sweep(s, e, ccw);
                        b.elliptic(&Affine([m.x, m.y, -ratio * m.y, ratio * m.x, c.x, c.y]), a0, sweep);
                    }
                    4 => {
                        let degree = next(&mut i, 94).map_or(3, |p| p.i()).clamp(1, 11) as usize;
                        let nk = next(&mut i, 95).map_or(0, |p| p.i()).clamp(0, 100_000) as usize;
                        let nc = next(&mut i, 96).map_or(0, |p| p.i()).clamp(0, 100_000) as usize;
                        let knots: Vec<f64> = (0..nk).map(|_| f(&mut i, 40)).collect();
                        let ctrl: Vec<Point> =
                            (0..nc).map(|_| Point::new(f(&mut i, 10), f(&mut i, 20))).collect();
                        for q in bspline(degree, &knots, &ctrl, &[]) {
                            if b.nodes.is_empty() {
                                b.nodes.push(PathNode::corner(q));
                            } else {
                                b.line(q);
                            }
                        }
                    }
                    _ => break,
                }
            }
            out.extend(b.finish(true));
        }
    }
    out
}

/// Start angle and signed sweep of a hatch arc edge (clockwise edges store mirrored angles).
fn arc_sweep(s: f64, e: f64, ccw: bool) -> (f64, f64) {
    if ccw {
        let mut sweep = e - s;
        while sweep <= 0.0 {
            sweep += TAU;
        }
        (s, sweep.min(TAU))
    } else {
        let (s, e) = (-s, -e);
        let mut sweep = e - s;
        while sweep >= 0.0 {
            sweep -= TAU;
        }
        (s, sweep.max(-TAU))
    }
}

/// Insert context: the referencing entity's colour and layer for BYBLOCK / layer 0.
#[derive(Clone, Copy)]
struct Inherit<'a> {
    color: Rgb,
    layer: &'a str,
}

fn expand<'a>(
    e: &Ent<'a>,
    doc: &Doc<'a>,
    t: &Affine,
    parent: Option<Inherit<'a>>,
    depth: usize,
    out: &mut Vec<Prim>,
    calls: &mut usize,
) -> Result<()> {
    *calls += 1;
    if *calls > MAX_EXPANSIONS {
        return Err(Error::Invalid("the DXF is too complex (block references expand too much)".into()));
    }
    // Invisible entities and paper-space entities (layouts, title blocks) are not part of the drawing.
    if e.get(60).is_some_and(|p| p.i() == 1) || e.get(67).is_some_and(|p| p.i() == 1) {
        return Ok(()); // invisible
    }
    let mut layer = e.layer();
    if layer == "0"
        && let Some(p) = parent
    {
        layer = p.layer;
    }
    let linfo = doc.layers.get(layer).copied().unwrap_or(Layer { color: Rgb::new(0, 0, 0), visible: true });
    if !linfo.visible {
        return Ok(());
    }
    let color = match color_of(e.pairs) {
        Some((Some(tc), _)) => tc,
        Some((None, 0)) => parent.map_or(Rgb::new(0, 0, 0), |p| p.color),
        Some((None, a)) if a > 0 && a < 256 => aci_thread(a),
        _ => linfo.color,
    };
    if e.kind == "INSERT" {
        if depth >= MAX_INSERT_DEPTH {
            return Ok(());
        }
        let Some(block) = e.get(2).and_then(|n| doc.blocks.get(n.value)) else { return Ok(()) };
        let ins = pt(e, 10, 20);
        let (sx, sy) = (e.f(41, 1.0), e.f(42, 1.0));
        let rot = e.f(50, 0.0).to_radians();
        let cols = e.get(70).map_or(1, |p| p.i()).clamp(1, MAX_ARRAY);
        let rows = e.get(71).map_or(1, |p| p.i()).clamp(1, MAX_ARRAY);
        if cols * rows > MAX_ARRAY {
            return Err(Error::Invalid("the DXF has a block array that is too large".into()));
        }
        let (dx, dy) = (e.f(44, 0.0), e.f(45, 0.0));
        let inherit = Inherit { color, layer };
        for r in 0..rows {
            for c in 0..cols {
                let local = Affine::translate(-block.base.x, -block.base.y)
                    .then(&Affine::scale(sx, sy))
                    .then(&Affine::translate(c as f64 * dx, r as f64 * dy))
                    .then(&Affine::rotate(rot))
                    .then(&Affine::translate(ins.x, ins.y))
                    .then(&ocs(e))
                    .then(t);
                for be in &block.ents {
                    let mut be = be.clone();
                    be.order = e.order;
                    expand(&be, doc, &local, Some(inherit), depth + 1, out, calls)?;
                }
            }
        }
        return Ok(());
    }
    let (subpaths, region, width) = entity_geometry(e);
    if subpaths.is_empty() {
        return Ok(());
    }
    let local = match e.kind {
        "LWPOLYLINE" | "POLYLINE" | "CIRCLE" | "ARC" | "SOLID" | "TRACE" | "HATCH" => ocs(e).then(t),
        _ => *t,
    };
    if out.len() >= MAX_PRIMS {
        return Err(Error::Invalid(format!("the DXF is too complex (more than {MAX_PRIMS} entities)")));
    }
    let scale = local.determinant().abs().sqrt();
    out.push(Prim {
        path: Path { subpaths }.transform(&local),
        region,
        width: width * scale,
        layer: layer.to_string(),
        color,
        order: e.order,
    });
    Ok(())
}

/// Join open subpaths whose ends meet (within `tol`), per call. Returns closed loops and
/// open chains.
fn chain(parts: Vec<SubPath>, tol: f64) -> Vec<SubPath> {
    let key = |p: Point| ((p.x / tol).round() as i64, (p.y / tol).round() as i64);
    let mut ends: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    for (i, s) in parts.iter().enumerate() {
        for p in [s.nodes[0].p, s.nodes[s.nodes.len() - 1].p] {
            ends.entry(key(p)).or_default().push(i);
        }
    }
    let mut used = vec![false; parts.len()];
    let mut out = Vec::new();
    let find = |p: Point, used: &[bool], ends: &HashMap<(i64, i64), Vec<usize>>| -> Option<usize> {
        let (kx, ky) = key(p);
        for dx in -1..=1 {
            for dy in -1..=1 {
                if let Some(v) = ends.get(&(kx.saturating_add(dx), ky.saturating_add(dy))) {
                    for &j in v {
                        let s = &parts[j];
                        if !used[j]
                            && (s.nodes[0].p.dist(p) <= tol || s.nodes[s.nodes.len() - 1].p.dist(p) <= tol)
                        {
                            return Some(j);
                        }
                    }
                }
            }
        }
        None
    };
    for i in 0..parts.len() {
        if used[i] {
            continue;
        }
        used[i] = true;
        let mut nodes = parts[i].nodes.clone();
        // Extend forward, then backward.
        for forward in [true, false] {
            loop {
                let end = if forward { nodes[nodes.len() - 1].p } else { nodes[0].p };
                let Some(j) = find(end, &used, &ends) else { break };
                used[j] = true;
                let mut next = parts[j].nodes.clone();
                let starts_here = next[0].p.dist(end) <= tol;
                if forward != starts_here {
                    next = next
                        .iter()
                        .rev()
                        .map(|n| PathNode { p: n.p, h_in: n.h_out, h_out: n.h_in, kind: n.kind })
                        .collect();
                }
                if forward {
                    let first = next.remove(0);
                    if let Some(l) = nodes.last_mut() {
                        l.h_out = first.h_out;
                    }
                    nodes.extend(next);
                } else {
                    let last = next.pop().expect("non-empty");
                    nodes[0].h_in = last.h_in;
                    next.extend(nodes);
                    nodes = next;
                }
            }
        }
        let closed = nodes.len() >= 3 && nodes[0].p.dist(nodes[nodes.len() - 1].p) <= tol;
        if closed {
            let last = nodes.pop().expect("len >= 3");
            nodes[0].h_in = last.h_in;
        }
        out.push(SubPath { nodes, closed });
    }
    out
}

/// Subpaths collected under a key, with the file position of the first one.
type Bucket<K> = (K, usize, Vec<SubPath>);

/// Group primitives into shapes for the classification step.
fn to_shapes(prims: Vec<Prim>, to_mm: &Affine, units: f64) -> Result<Vec<RawShape>> {
    let any_region = prims.iter().any(|p| p.region);
    let mut shapes: Vec<(usize, RawShape)> = Vec::new();
    let mut nodes = 0usize;
    let name = |layer: &str| {
        (layer != "0" && !layer.trim().is_empty()).then(|| layer.trim().chars().take(120).collect::<String>())
    };
    // Area groups (per layer + colour) and stroke groups (per layer + colour + width).
    let mut areas: Vec<Bucket<(String, Rgb)>> = Vec::new();
    let mut strokes: Vec<Bucket<(String, Rgb, u64)>> = Vec::new();
    for p in prims {
        let mut path = p.path.transform(to_mm);
        path.subpaths.retain(|s| {
            s.nodes.iter().all(|n| {
                n.p.is_finite()
                    && n.h_in.is_none_or(|h| h.is_finite())
                    && n.h_out.is_none_or(|h| h.is_finite())
            })
        });
        if path.subpaths.is_empty() {
            continue;
        }
        for sp in &mut path.subpaths {
            classify_nodes(sp);
        }
        nodes += path.subpaths.iter().map(|s| s.nodes.len()).sum::<usize>();
        if nodes > MAX_NODES {
            return Err(Error::Invalid(format!("DXF is too complex (more than {MAX_NODES} path nodes)")));
        }
        if p.region {
            shapes.push((
                p.order,
                RawShape {
                    name: name(&p.layer),
                    path,
                    kind: PaintKind::Fill { even_odd: true },
                    color: p.color,
                    clipped: false,
                    element: 0,
                },
            ));
            continue;
        }
        let width_mm = p.width * units;
        if width_mm <= 0.0 && !any_region {
            let key = (p.layer.clone(), p.color);
            match areas.iter_mut().find(|a| a.0 == key) {
                Some(a) => a.2.extend(path.subpaths),
                None => areas.push((key, p.order, path.subpaths)),
            }
        } else {
            let key = (p.layer.clone(), p.color, width_mm.to_bits());
            match strokes.iter_mut().find(|a| a.0 == key) {
                Some(a) => a.2.extend(path.subpaths),
                None => strokes.push((key, p.order, path.subpaths)),
            }
        }
    }
    // Areas: chain open pieces; closed loops become fills split into islands (holes kept),
    // the remaining open chains become hairline strokes.
    for ((layer, color), order, subpaths) in areas {
        let (closed, open): (Vec<SubPath>, Vec<SubPath>) = subpaths.into_iter().partition(|s| s.closed);
        let chained = chain(open, JOIN_TOL_MM);
        let (more_closed, still_open): (Vec<SubPath>, Vec<SubPath>) =
            chained.into_iter().partition(|s| s.closed);
        let loops: Vec<SubPath> = closed.into_iter().chain(more_closed).collect();
        for island in split_islands(loops) {
            shapes.push((
                order,
                RawShape {
                    name: name(&layer),
                    path: Path { subpaths: island },
                    kind: PaintKind::Fill { even_odd: true },
                    color,
                    clipped: false,
                    element: 0,
                },
            ));
        }
        if !still_open.is_empty() {
            strokes.push(((layer, color, 0.0f64.to_bits()), order, still_open));
        }
    }
    for ((layer, color, w), order, subpaths) in strokes {
        let (closed, open): (Vec<SubPath>, Vec<SubPath>) = subpaths.into_iter().partition(|s| s.closed);
        let mut all = closed;
        all.extend(chain(open, JOIN_TOL_MM));
        let w = f64::from_bits(w);
        shapes.push((
            order,
            RawShape {
                name: name(&layer),
                path: Path { subpaths: all },
                kind: PaintKind::Stroke { width_mm: if w > 0.0 { w } else { crate::pdf::HAIRLINE_MM } },
                color,
                clipped: false,
                element: 0,
            },
        ));
    }
    if shapes.len() > MAX_SHAPES {
        return Err(Error::Invalid(format!("DXF has too many shapes (more than {MAX_SHAPES})")));
    }
    shapes.sort_by_key(|(o, _)| *o);
    Ok(shapes
        .into_iter()
        .enumerate()
        .map(|(i, (_, mut s))| {
            s.element = i + 1;
            s
        })
        .collect())
}

/// Closed loops grouped into islands: each outer loop with the loops directly inside it.
fn split_islands(loops: Vec<SubPath>) -> Vec<Vec<SubPath>> {
    if loops.len() <= 1 || loops.len() > 2000 {
        return if loops.is_empty() { Vec::new() } else { vec![loops] };
    }
    let rings: Vec<Ring> = loops
        .iter()
        .map(|s| {
            let poly = Path { subpaths: vec![s.clone()] }.flatten(0.05);
            Ring::new(poly.into_iter().next().map(|p| p.points).unwrap_or_default())
        })
        .collect();
    if rings.iter().any(|r| r.pts.len() < 3) {
        return vec![loops];
    }
    let nest = nesting(&rings);
    let keep = vec![true; rings.len()];
    let depth = depths(&nest, &keep);
    islands(&rings, &nest, &keep, &depth)
        .into_iter()
        .map(|g| g.into_iter().map(|i| loops[i].clone()).collect())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dxf(entities: &str) -> String {
        format!("0\nSECTION\n2\nENTITIES\n{entities}0\nENDSEC\n0\nEOF\n")
    }

    #[test]
    fn bulge_is_a_half_circle() {
        let mut b = Pb::start(Point::new(1.0, 0.0));
        b.bulge_to(Point::new(-1.0, 0.0), 1.0);
        let sp = b.finish(false).unwrap();
        let poly = Path { subpaths: vec![sp] }.flatten(0.001);
        let top = poly[0].points.iter().map(|p| p.y).fold(f64::MIN, f64::max);
        assert!((top - 1.0).abs() < 1e-3, "counter-clockwise from (1,0) to (-1,0) passes (0,1): {top}");
    }

    #[test]
    fn spline_through_clamped_ends() {
        let ctrl = [Point::new(0.0, 0.0), Point::new(1.0, 2.0), Point::new(3.0, 2.0), Point::new(4.0, 0.0)];
        let pts = bspline(3, &[0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0], &ctrl, &[]);
        assert!(pts[0].dist(ctrl[0]) < 1e-9 && pts[pts.len() - 1].dist(ctrl[3]) < 1e-9);
        assert!((pts[pts.len() / 2].y - 1.5).abs() < 1e-6, "{:?}", pts[pts.len() / 2]);
    }

    #[test]
    fn entities_and_units() {
        let text = format!(
            "0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n5\n0\nENDSEC\n{}",
            dxf("0\nCIRCLE\n8\nLOGO\n62\n1\n10\n5\n20\n5\n40\n2\n0\nLINE\n10\n0\n20\n0\n11\n10\n21\n0\n")
        );
        let (objects, threads) =
            import_dxf(text.as_bytes(), &SvgImportOptions { target_width_mm: None, center: false }).unwrap();
        assert_eq!(objects.len(), 2);
        assert_eq!(objects[0].name, "LOGO");
        assert_eq!(objects[0].stitch.name(), "fill");
        assert_eq!(objects[1].stitch.name(), "run");
        assert_eq!(threads[0].color, Rgb::new(255, 0, 0));
        let b = match &objects[0].shape {
            kasnak_core::Shape::Path { path } => path.bounds(),
            _ => unreachable!(),
        };
        // Centimetres: circle of radius 20 mm around (50, −50).
        assert!((b.width() - 40.0).abs() < 1e-6 && (b.center().y + 50.0).abs() < 1e-6, "{b:?}");
    }

    #[test]
    fn lines_chain_into_closed_shapes_and_blocks_expand() {
        let square = "0\nLINE\n10\n0\n20\n0\n11\n10\n21\n0\n0\nLINE\n10\n10\n20\n10\n11\n10\n21\n0\n\
                      0\nLINE\n10\n10\n20\n10\n11\n0\n21\n10\n0\nLINE\n10\n0\n20\n10\n11\n0\n21\n0\n";
        let (o, _) = import_dxf(dxf(square).as_bytes(), &SvgImportOptions::default()).unwrap();
        assert_eq!(o.len(), 1);
        assert_eq!(o[0].stitch.name(), "fill", "four lines meeting = a closed shape");

        let blocks = format!(
            "0\nSECTION\n2\nBLOCKS\n0\nBLOCK\n2\nDOT\n10\n0\n20\n0\n0\nCIRCLE\n8\n0\n62\n0\n10\n0\n20\n0\n40\n1\n0\nENDBLK\n0\nENDSEC\n{}",
            dxf("0\nINSERT\n2\nDOT\n8\nDOTS\n62\n5\n10\n10\n20\n0\n70\n3\n44\n5\n0\nINSERT\n2\nMISSING\n")
        );
        let (o, t) =
            import_dxf(blocks.as_bytes(), &SvgImportOptions { target_width_mm: None, center: false })
                .unwrap();
        assert_eq!(o.len(), 3, "a 3 × 1 array of circles, one fill per island");
        assert!(o.iter().all(|x| x.name == "DOTS"), "layer 0 inherits the insert's layer");
        assert_eq!(t[0].color, Rgb::new(0, 0, 255), "BYBLOCK colour");
    }

    #[test]
    fn hostile_input() {
        assert!(import_dxf(b"", &SvgImportOptions::default()).is_err());
        assert!(import_dxf(b"x\ny\n", &SvgImportOptions::default()).is_err());
        assert!(import_dxf(b"AutoCAD Binary DXF\r\n\x1a\0", &SvgImportOptions::default()).is_err());
        // Self-referencing block.
        let rec = format!(
            "0\nSECTION\n2\nBLOCKS\n0\nBLOCK\n2\nA\n0\nINSERT\n2\nA\n0\nCIRCLE\n40\n1\n0\nENDBLK\n0\nENDSEC\n{}",
            dxf("0\nINSERT\n2\nA\n")
        );
        let r = import_dxf(rec.as_bytes(), &SvgImportOptions::default());
        assert!(r.is_ok() || r.is_err());
        let huge = dxf("0\nINSERT\n2\nA\n70\n100000\n71\n100000\n");
        let _ = import_dxf(huge.as_bytes(), &SvgImportOptions::default());
        let spline = dxf("0\nSPLINE\n71\n99\n40\nnan\n10\n0\n20\n0\n10\n1e308\n20\n1e308\n");
        let _ = import_dxf(spline.as_bytes(), &SvgImportOptions::default());
        let hatch = dxf("0\nHATCH\n91\n99999999\n92\n0\n93\n99999999\n72\n2\n");
        let _ = import_dxf(hatch.as_bytes(), &SvgImportOptions::default());
    }
}
