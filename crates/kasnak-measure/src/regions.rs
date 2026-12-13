//! The design's shapes as regions: polygons (even-odd) and paths with a half-width, with a
//! grid index of their edges for distance queries.

use crate::CutReason;
use kasnak_core::{Connector, Design, Object, PinKind, Point, Polyline, Rect, Shape, StitchKind};
use std::collections::HashMap;

const FLATTEN_MM: f64 = 0.05;
/// Edge index cell (mm).
const CELL_MM: f64 = 1.0;
/// Distance queries look this far (mm); farther answers are capped here.
pub(crate) const SEARCH_MM: f64 = 10.0;
/// A cut end belongs to a shape when it is this close to it (mm).
const ATTRIBUTE_MM: f64 = 1.0;
/// A trim pin applies to a cut whose last needle drop is this close to it (mm).
const PIN_MM: f64 = 2.0;

pub(crate) struct Region {
    /// Text object index and glyph number inside it (lettering only).
    pub glyph: Option<(usize, usize)>,
    /// Closed polygons, filled even-odd.
    pub rings: Vec<Vec<Point>>,
    /// Paths with `radius` (satin centre lines; runs have radius 0).
    pub lines: Vec<Polyline>,
    pub radius: f64,
    /// Fill or satin: thread should cover it.
    pub filled: bool,
    pub forced_trim: bool,
    pub trim_pins: Vec<Point>,
    edges: std::ops::Range<usize>,
}

impl Region {
    fn x_range(&self) -> (f64, f64) {
        let b = Rect::from_points(
            self.rings.iter().flatten().chain(self.lines.iter().flat_map(|l| &l.points)).copied(),
        );
        (b.min.x - self.radius, b.max.x + self.radius)
    }
}

pub(crate) struct Edge {
    pub a: Point,
    pub b: Point,
    pub r: f64,
}

pub(crate) struct Regions {
    pub list: Vec<Region>,
    pub edges: Vec<Edge>,
    index: HashMap<(i64, i64), Vec<usize>>,
    pub bounds: Rect,
}

fn cell(p: Point) -> (i64, i64) {
    ((p.x / CELL_MM).floor() as i64, (p.y / CELL_MM).floor() as i64)
}

pub(crate) fn dist_seg(p: Point, a: Point, b: Point) -> f64 {
    let d = b - a;
    let l2 = d.dot(d);
    let t = if l2 > 0.0 { ((p - a).dot(d) / l2).clamp(0.0, 1.0) } else { 0.0 };
    p.dist(a + d * t)
}

/// Even-odd point-in-polygon test over all rings.
pub(crate) fn inside_rings(rings: &[Vec<Point>], p: Point) -> bool {
    let mut inside = false;
    for ring in rings {
        let n = ring.len();
        for i in 0..n {
            let (a, b) = (ring[i], ring[(i + 1) % n]);
            if (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) * (b.x - a.x) / (b.y - a.y) {
                inside = !inside;
            }
        }
    }
    inside
}

impl Regions {
    pub fn build(design: &Design) -> Regions {
        let mut list = Vec::new();
        for (oi, o) in design.objects.iter().enumerate() {
            if !o.visible || o.guide {
                continue;
            }
            let forced = o.connector == Connector::Trim;
            let pins: Vec<Point> =
                o.pins.iter().filter(|p| p.kind == PinKind::Trim).map(|p| o.transform.apply(p.at)).collect();
            let push = |mut r: Region, list: &mut Vec<Region>| {
                r.forced_trim = forced;
                r.trim_pins = pins.clone();
                list.push(r);
            };
            if matches!(o.shape, Shape::Text(_)) {
                // shortcut: no assets, so text in an embedded font is skipped; pass the design's
                // assets when the engine calls this.
                let Ok(glyphs) = kasnak_text::expand_text_with(o, design.settings.defaults_version) else {
                    continue;
                };
                let mut current: Option<(String, (f64, f64))> = None;
                let mut gid = 0;
                for g in glyphs.iter().filter(|g| !g.name.ends_with(kasnak_text::TRAVEL_SUFFIX)) {
                    let Some(mut r) = region_of(g) else { continue };
                    let xr = r.x_range();
                    match &mut current {
                        Some((label, cur)) if *label == g.name && xr.0 <= cur.1 && xr.1 >= cur.0 => {
                            *cur = (cur.0.min(xr.0), cur.1.max(xr.1));
                        }
                        _ => {
                            if current.is_some() {
                                gid += 1;
                            }
                            current = Some((g.name.clone(), xr));
                        }
                    }
                    r.glyph = Some((oi, gid));
                    push(r, &mut list);
                }
            } else if let Some(r) = region_of(o) {
                push(r, &mut list);
            }
        }
        let mut edges = Vec::new();
        for r in list.iter_mut() {
            let start = edges.len();
            for ring in &r.rings {
                let n = ring.len();
                for i in 0..n {
                    edges.push(Edge { a: ring[i], b: ring[(i + 1) % n], r: 0.0 });
                }
            }
            for l in &r.lines {
                let n = l.points.len();
                if n == 1 {
                    edges.push(Edge { a: l.points[0], b: l.points[0], r: r.radius });
                }
                let count = if l.closed && n > 2 { n } else { n.saturating_sub(1) };
                for i in 0..count {
                    edges.push(Edge { a: l.points[i], b: l.points[(i + 1) % n], r: r.radius });
                }
            }
            r.edges = start..edges.len();
        }
        let mut index: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
        let mut bounds = Rect::EMPTY;
        for (i, e) in edges.iter().enumerate() {
            let b = Rect::from_points([e.a, e.b]).inflate(e.r);
            bounds = bounds.union(&b);
            let (x0, y0) = cell(b.min);
            let (x1, y1) = cell(b.max);
            for x in x0..=x1 {
                for y in y0..=y1 {
                    index.entry((x, y)).or_default().push(i);
                }
            }
        }
        Regions { list, edges, index, bounds }
    }

    /// Smallest `metric(edge, distance to the edge's segment)` over edges near `p`, capped at
    /// [`SEARCH_MM`].
    pub fn nearest(&self, p: Point, metric: impl Fn(&Edge, f64) -> f64) -> f64 {
        let (cx, cy) = cell(p);
        let mut best = f64::INFINITY;
        let rings = (SEARCH_MM / CELL_MM).ceil() as i64;
        for k in 0..=rings {
            // Cells of ring k are at least (k - 1) cells away.
            if best <= (k - 1) as f64 * CELL_MM {
                break;
            }
            for x in cx - k..=cx + k {
                for y in cy - k..=cy + k {
                    if (x - cx).abs() != k && (y - cy).abs() != k {
                        continue;
                    }
                    if let Some(v) = self.index.get(&(x, y)) {
                        for &e in v {
                            let e = &self.edges[e];
                            best = best.min(metric(e, dist_seg(p, e.a, e.b)));
                        }
                    }
                }
            }
        }
        best.min(SEARCH_MM)
    }

    /// How far `p` is outside every region with an area or a path (mm, 0 inside).
    pub fn outside_distance(&self, p: Point) -> f64 {
        self.nearest(p, |e, d| (d - e.r).max(0.0))
    }

    /// How far `p` is from the nearest outline or path (mm).
    pub fn boundary_distance(&self, p: Point) -> f64 {
        self.nearest(p, |e, d| (d - e.r).abs())
    }

    /// Distance from `p` to region `ri` (0 inside).
    fn region_distance(&self, ri: usize, p: Point) -> f64 {
        let r = &self.list[ri];
        if inside_rings(&r.rings, p) {
            return 0.0;
        }
        self.edges[r.edges.clone()]
            .iter()
            .map(|e| (dist_seg(p, e.a, e.b) - e.r).max(0.0))
            .fold(f64::INFINITY, f64::min)
    }

    /// The region a cut end belongs to (nearest within [`ATTRIBUTE_MM`]).
    fn region_at(&self, p: Point) -> Option<usize> {
        (0..self.list.len())
            .map(|ri| (ri, self.region_distance(ri, p)))
            .filter(|(_, d)| *d <= ATTRIBUTE_MM)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(ri, _)| ri)
    }

    /// Shape-based reason for a cut between needle drops `before` and `after`, if any.
    pub fn cut_reason(&self, before: Point, after: Point) -> Option<CutReason> {
        let rb = self.region_at(before)?;
        let r = &self.list[rb];
        if r.forced_trim || r.trim_pins.iter().any(|q| q.dist(before) <= PIN_MM) {
            return Some(CutReason::ForcedByObject);
        }
        let ra = self.region_at(after)?;
        match (r.glyph, self.list[ra].glyph) {
            (Some((ta, ga)), Some((tb, gb))) if ta == tb && ga != gb => Some(CutReason::BetweenLetters),
            _ => None,
        }
    }
}

fn closed_rings(polys: Vec<Polyline>) -> Vec<Vec<Point>> {
    polys.into_iter().filter(|p| p.points.len() >= 3).map(|p| p.points).collect()
}

/// The region of one (non-text) object, in design coordinates.
// shortcut: envelopes (warps) are not applied; apply them when warped designs need shape numbers.
fn region_of(o: &Object) -> Option<Region> {
    let t = &o.transform;
    let mut r = Region {
        glyph: None,
        rings: Vec::new(),
        lines: Vec::new(),
        radius: 0.0,
        filled: false,
        forced_trim: false,
        trim_pins: Vec::new(),
        edges: 0..0,
    };
    let dense = matches!(
        o.stitch,
        StitchKind::Fill(_) | StitchKind::Satin(_) | StitchKind::Contour(_) | StitchKind::Tartan(_)
    );
    let area = dense
        || matches!(
            o.stitch,
            StitchKind::Applique(_)
                | StitchKind::Stipple(_)
                | StitchKind::Ripple(_)
                | StitchKind::Cross(_)
                | StitchKind::OpenFill(_)
                | StitchKind::MotifFill(_)
        );
    match &o.shape {
        Shape::Path { path } => {
            let polys = path.transform(t).flatten(FLATTEN_MM);
            match &o.stitch {
                StitchKind::Satin(s) if !path.is_closed() || s.centre_line => {
                    r.lines = polys;
                    r.radius = (s.width / 2.0).max(0.0);
                    r.filled = true;
                }
                _ if area => {
                    r.rings = closed_rings(polys);
                    r.filled = dense;
                }
                _ => r.lines = polys,
            }
        }
        Shape::Column { rail_a, rail_b, .. } => {
            let a = rail_a.transform(t).flatten(FLATTEN_MM);
            let b = rail_b.transform(t).flatten(FLATTEN_MM);
            let (Some(a0), Some(b0)) = (a.first(), b.first()) else { return None };
            if a0.closed && b0.closed {
                r.rings = vec![a0.points.clone(), b0.points.clone()];
            } else {
                let mut ring = a0.points.clone();
                ring.extend(b0.points.iter().rev());
                r.rings = vec![ring];
            }
            r.filled = dense;
        }
        Shape::Points { points } => {
            r.lines = vec![Polyline { points: points.iter().map(|p| t.apply(*p)).collect(), closed: false }];
        }
        Shape::Stitches { stitches } => {
            let mut cur = Vec::new();
            for c in stitches {
                if c.kind == kasnak_core::CmdKind::Stitch {
                    cur.push(t.apply(c.pos()));
                } else if !cur.is_empty() {
                    r.lines.push(Polyline { points: std::mem::take(&mut cur), closed: false });
                }
            }
            if !cur.is_empty() {
                r.lines.push(Polyline { points: cur, closed: false });
            }
        }
        Shape::Text(_) => return None,
    }
    (!r.rings.is_empty() || !r.lines.is_empty()).then_some(r)
}
