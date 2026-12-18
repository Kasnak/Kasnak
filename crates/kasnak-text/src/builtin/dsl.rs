//! A tiny path language used to author the built-in stroke fonts.
//!
//! Coordinates are font units with the **Y axis up** and the baseline at `y = 0` (the usual
//! type-design convention); the layout code flips them into millimetres with Y down.
//!
//! ```text
//! M x y            start a new stroke at (x, y)
//! L x y [x y ...]  straight line(s)
//! H x / V y        horizontal / vertical line
//! Q cx cy x y      quadratic Bezier (stored as a cubic)
//! C x1 y1 x2 y2 x y  cubic Bezier
//! A cx cy rx ry a0 a1  elliptical arc around (cx, cy) from angle a0 to a1 (degrees,
//!                  counter-clockwise when a1 > a0). Starts a stroke if none is open,
//!                  otherwise a straight line joins the current point to the arc start.
//! X s e            explicit end extensions of the current stroke (fraction of the stroke
//!                  width; a negative value keeps the automatic choice)
//! ;                end the current stroke
//! ```
//! Commas are treated as white space.

use kasnak_core::Point;
use kasnak_core::fmath::KMath as _;

/// One drawing segment of a stroke (the start point is the previous segment's end).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Seg {
    Line(Point),
    Cubic(Point, Point, Point),
}

impl Seg {
    pub(crate) fn end(&self) -> Point {
        match *self {
            Seg::Line(p) | Seg::Cubic(_, _, p) => p,
        }
    }

    fn map(&self, f: &impl Fn(Point) -> Point) -> Seg {
        match *self {
            Seg::Line(p) => Seg::Line(f(p)),
            Seg::Cubic(a, b, c) => Seg::Cubic(f(a), f(b), f(c)),
        }
    }
}

/// A single pen stroke: the centre line of one satin column / run.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Stroke {
    pub start: Point,
    pub segs: Vec<Seg>,
    /// Explicit end extensions (fraction of the stroke width), `None` = automatic.
    pub ext: [Option<f64>; 2],
    /// Accent above the letter: raised when heavy strokes would close the gap to the letter.
    pub lift: bool,
}

impl Stroke {
    fn new(start: Point) -> Self {
        Stroke { start, segs: Vec::new(), ext: [None, None], lift: false }
    }

    /// Last point of the stroke.
    pub(crate) fn end(&self) -> Point {
        self.segs.last().map(Seg::end).unwrap_or(self.start)
    }

    /// Unit tangent at the start, pointing into the stroke.
    pub(crate) fn start_tangent(&self) -> Point {
        let Some(first) = self.segs.first() else { return Point::ZERO };
        let candidates: [Point; 3] = match *first {
            Seg::Line(p) => [p, p, p],
            Seg::Cubic(a, b, c) => [a, b, c],
        };
        candidates
            .iter()
            .map(|&q| q - self.start)
            .find(|d| d.length() > 1e-9)
            .map(Point::normalized)
            .unwrap_or(Point::ZERO)
    }

    /// Unit tangent at the end, pointing along the direction of travel.
    pub(crate) fn end_tangent(&self) -> Point {
        let n = self.segs.len();
        if n == 0 {
            return Point::ZERO;
        }
        let prev = if n >= 2 { self.segs[n - 2].end() } else { self.start };
        let end = self.end();
        let candidates: [Point; 3] = match self.segs[n - 1] {
            Seg::Line(_) => [prev, prev, prev],
            Seg::Cubic(a, b, _) => [b, a, prev],
        };
        candidates
            .iter()
            .map(|&q| end - q)
            .find(|d| d.length() > 1e-9)
            .map(Point::normalized)
            .unwrap_or(Point::ZERO)
    }

    /// True if the first (`at_end == false`) or last segment is a straight line.
    pub(crate) fn is_line_at(&self, at_end: bool) -> bool {
        let seg = if at_end { self.segs.last() } else { self.segs.first() };
        matches!(seg, Some(Seg::Line(_)))
    }

    /// Flatten into a polyline (font units).
    pub(crate) fn flatten(&self, tolerance: f64) -> Vec<Point> {
        let mut out = vec![self.start];
        let mut cur = self.start;
        for seg in &self.segs {
            match *seg {
                Seg::Line(p) => out.push(p),
                Seg::Cubic(a, b, c) => flatten_cubic(cur, a, b, c, tolerance, 0, &mut out),
            }
            cur = seg.end();
        }
        out
    }

    /// Apply a point mapping to every point of the stroke.
    pub(crate) fn map(&self, f: &impl Fn(Point) -> Point) -> Stroke {
        Stroke {
            start: f(self.start),
            segs: self.segs.iter().map(|s| s.map(f)).collect(),
            ext: self.ext,
            lift: self.lift,
        }
    }

    /// The same stroke drawn in the opposite direction.
    pub(crate) fn reversed(&self) -> Stroke {
        let mut pts = vec![self.start];
        pts.extend(self.segs.iter().map(Seg::end));
        let mut segs = Vec::with_capacity(self.segs.len());
        for i in (0..self.segs.len()).rev() {
            let from = pts[i];
            segs.push(match self.segs[i] {
                Seg::Line(_) => Seg::Line(from),
                Seg::Cubic(a, b, _) => Seg::Cubic(b, a, from),
            });
        }
        Stroke { start: self.end(), segs, ext: [self.ext[1], self.ext[0]], lift: self.lift }
    }

    /// Split the stroke at arc lengths `cuts` (measured on `flatten(1.0)`, ascending,
    /// interior). Cuts within 2 units of a segment boundary snap to it. Outer ends keep
    /// their explicit extensions; the new inner ends are automatic.
    pub(crate) fn split_at(&self, cuts: &[f64]) -> Vec<Stroke> {
        if cuts.is_empty() {
            return vec![self.clone()];
        }
        const SNAP: f64 = 2.0;
        let new_piece = |start: Point| Stroke { start, segs: Vec::new(), ext: [None, None], lift: self.lift };
        let mut pieces: Vec<Stroke> = Vec::new();
        let mut cur = Stroke { ext: [self.ext[0], None], ..new_piece(self.start) };
        let mut pos = self.start;
        let mut acc = 0.0;
        let mut ci = 0;
        for seg in &self.segs {
            let mut pts = vec![pos];
            match *seg {
                Seg::Line(p) => pts.push(p),
                Seg::Cubic(a, b, p) => flatten_cubic(pos, a, b, p, 1.0, 0, &mut pts),
            }
            let len: f64 = pts.windows(2).map(|w| w[0].dist(w[1])).sum();
            // Cuts at (or snapping to) the start of this segment.
            while ci < cuts.len() && cuts[ci] <= acc + SNAP {
                if !cur.segs.is_empty() {
                    pieces.push(std::mem::replace(&mut cur, new_piece(pos)));
                }
                ci += 1;
            }
            let mut rest = *seg;
            let mut rest_start = pos;
            let mut done = 0.0; // fraction of `seg` already cut off
            while ci < cuts.len() && cuts[ci] < acc + len - SNAP {
                let t_abs = ((cuts[ci] - acc) / len.max(1e-12)).clamp(0.0, 1.0);
                let t = ((t_abs - done) / (1.0 - done).max(1e-12)).clamp(0.0, 1.0);
                let (first, second) = split_seg(rest_start, rest, t);
                cur.segs.push(first);
                rest_start = first.end();
                pieces.push(std::mem::replace(&mut cur, new_piece(rest_start)));
                rest = second;
                done = t_abs;
                ci += 1;
            }
            cur.segs.push(rest);
            acc += len;
            pos = seg.end();
        }
        cur.ext[1] = self.ext[1];
        pieces.push(cur);
        pieces.retain(|p| !p.segs.is_empty());
        pieces
    }

    /// True if the stroke ends where it starts (O, 0, rings).
    pub(crate) fn is_loop(&self, tol: f64) -> bool {
        self.start.dist(self.end()) <= tol
            && self.flatten(1.0).windows(2).map(|w| w[0].dist(w[1])).sum::<f64>() > 4.0 * tol
    }
}

/// Split one segment starting at `p0` at parameter `t` (de Casteljau for curves).
fn split_seg(p0: Point, seg: Seg, t: f64) -> (Seg, Seg) {
    match seg {
        Seg::Line(p) => (Seg::Line(p0.lerp(p, t)), Seg::Line(p)),
        Seg::Cubic(a, b, p) => {
            let ab = p0.lerp(a, t);
            let bc = a.lerp(b, t);
            let cd = b.lerp(p, t);
            let abc = ab.lerp(bc, t);
            let bcd = bc.lerp(cd, t);
            let m = abc.lerp(bcd, t);
            (Seg::Cubic(ab, abc, m), Seg::Cubic(bcd, cd, p))
        }
    }
}

fn flatten_cubic(p0: Point, c1: Point, c2: Point, p1: Point, tol: f64, depth: u32, out: &mut Vec<Point>) {
    let d = p1 - p0;
    let len = d.length();
    let flat = if len < 1e-12 {
        c1.dist(p0).max(c2.dist(p0))
    } else {
        (c1 - p0).cross(d).abs().max((c2 - p0).cross(d).abs()) / len
    };
    if flat <= tol || depth >= 16 {
        out.push(p1);
        return;
    }
    let p01 = p0.lerp(c1, 0.5);
    let p12 = c1.lerp(c2, 0.5);
    let p23 = c2.lerp(p1, 0.5);
    let p012 = p01.lerp(p12, 0.5);
    let p123 = p12.lerp(p23, 0.5);
    let mid = p012.lerp(p123, 0.5);
    flatten_cubic(p0, p01, p012, mid, tol, depth + 1, out);
    flatten_cubic(mid, p123, p23, p1, tol, depth + 1, out);
}

/// Cubic Bezier pieces (each at most 90 degrees) approximating an elliptical arc.
fn arc_segments(c: Point, rx: f64, ry: f64, a0: f64, a1: f64) -> (Point, Vec<Seg>) {
    let (t0, t1) = (a0.to_radians(), a1.to_radians());
    let sweep = t1 - t0;
    let n = ((sweep.abs() / std::f64::consts::FRAC_PI_2).ceil() as usize).max(1);
    let dt = sweep / n as f64;
    let k = 4.0 / 3.0 * (dt / 4.0).k_tan();
    let at = |t: f64| Point::new(c.x + rx * t.k_cos(), c.y + ry * t.k_sin());
    let deriv = |t: f64| Point::new(-rx * t.k_sin(), ry * t.k_cos());
    let mut segs = Vec::with_capacity(n);
    for i in 0..n {
        let ta = t0 + dt * i as f64;
        let tb = ta + dt;
        let (pa, pb) = (at(ta), at(tb));
        segs.push(Seg::Cubic(pa + deriv(ta) * k, pb - deriv(tb) * k, pb));
    }
    (at(t0), segs)
}

enum Tok {
    Cmd(char),
    Num(f64),
}

fn tokenize(src: &str) -> Result<Vec<Tok>, String> {
    let mut out = Vec::new();
    let chars: Vec<char> = src.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() || c == ',' {
            i += 1;
        } else if c == ';' || c.is_ascii_alphabetic() {
            out.push(Tok::Cmd(c));
            i += 1;
        } else if c == '-' || c == '+' || c == '.' || c.is_ascii_digit() {
            let start = i;
            i += 1;
            while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.') {
                i += 1;
            }
            let s: String = chars[start..i].iter().collect();
            out.push(Tok::Num(s.parse::<f64>().map_err(|_| format!("bad number '{s}'"))?));
        } else {
            return Err(format!("unexpected character '{c}'"));
        }
    }
    Ok(out)
}

/// Parse a glyph description into strokes.
pub(crate) fn parse(src: &str) -> Result<Vec<Stroke>, String> {
    let toks = tokenize(src)?;
    let mut strokes: Vec<Stroke> = Vec::new();
    let mut cur: Option<Stroke> = None;
    let mut i = 0;

    fn finish(cur: &mut Option<Stroke>, strokes: &mut Vec<Stroke>) {
        if let Some(s) = cur.take()
            && !s.segs.is_empty()
        {
            strokes.push(s);
        }
    }

    while i < toks.len() {
        let cmd = match toks[i] {
            Tok::Cmd(c) => c,
            Tok::Num(v) => return Err(format!("number {v} without a command")),
        };
        i += 1;
        // Collect the numbers following the command.
        let mut nums = Vec::new();
        while let Some(Tok::Num(v)) = toks.get(i) {
            nums.push(*v);
            i += 1;
        }
        let need = |n: usize| -> Result<(), String> {
            if nums.len() == n || (n > 0 && cmd == 'L' && nums.len() % 2 == 0 && !nums.is_empty()) {
                Ok(())
            } else {
                Err(format!("command '{cmd}' expects {n} numbers, got {}", nums.len()))
            }
        };
        let current = |cur: &Option<Stroke>| -> Result<Point, String> {
            cur.as_ref().map(Stroke::end).ok_or_else(|| format!("command '{cmd}' without a current point"))
        };
        match cmd {
            ';' => {
                need(0)?;
                finish(&mut cur, &mut strokes);
            }
            'M' => {
                need(2)?;
                finish(&mut cur, &mut strokes);
                cur = Some(Stroke::new(Point::new(nums[0], nums[1])));
            }
            'L' => {
                need(2)?;
                current(&cur)?;
                let s = cur.as_mut().expect("checked above");
                for pair in nums.chunks(2) {
                    s.segs.push(Seg::Line(Point::new(pair[0], pair[1])));
                }
            }
            'H' | 'V' => {
                need(1)?;
                let p = current(&cur)?;
                let q = if cmd == 'H' { Point::new(nums[0], p.y) } else { Point::new(p.x, nums[0]) };
                cur.as_mut().expect("checked above").segs.push(Seg::Line(q));
            }
            'Q' => {
                need(4)?;
                let p0 = current(&cur)?;
                let q = Point::new(nums[0], nums[1]);
                let p1 = Point::new(nums[2], nums[3]);
                let c1 = p0 + (q - p0) * (2.0 / 3.0);
                let c2 = p1 + (q - p1) * (2.0 / 3.0);
                cur.as_mut().expect("checked above").segs.push(Seg::Cubic(c1, c2, p1));
            }
            'C' => {
                need(6)?;
                current(&cur)?;
                cur.as_mut().expect("checked above").segs.push(Seg::Cubic(
                    Point::new(nums[0], nums[1]),
                    Point::new(nums[2], nums[3]),
                    Point::new(nums[4], nums[5]),
                ));
            }
            'A' => {
                need(6)?;
                if nums[2] <= 0.0 || nums[3] <= 0.0 {
                    return Err("arc radii must be positive".into());
                }
                let (start, segs) =
                    arc_segments(Point::new(nums[0], nums[1]), nums[2], nums[3], nums[4], nums[5]);
                match cur.as_mut() {
                    None => {
                        let mut s = Stroke::new(start);
                        s.segs = segs;
                        cur = Some(s);
                    }
                    Some(s) => {
                        if s.end().dist(start) > 0.5 {
                            s.segs.push(Seg::Line(start));
                        }
                        s.segs.extend(segs);
                    }
                }
            }
            'X' => {
                need(2)?;
                let s = cur.as_mut().ok_or("X without a stroke")?;
                let pick = |v: f64| if v < 0.0 { None } else { Some(v) };
                s.ext = [pick(nums[0]), pick(nums[1])];
            }
            other => return Err(format!("unknown command '{other}'")),
        }
    }
    finish(&mut cur, &mut strokes);
    Ok(strokes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_lines_and_strokes() {
        let s = parse("M 0,0 L 10,0 L 10 10; M 5 5 H 8 V 0").unwrap();
        assert_eq!(s.len(), 2);
        assert_eq!(s[0].segs.len(), 2);
        assert_eq!(s[0].end(), Point::new(10.0, 10.0));
        assert_eq!(s[1].end(), Point::new(8.0, 0.0));
        assert!(s[0].is_line_at(false) && s[0].is_line_at(true));
    }

    #[test]
    fn arc_is_on_the_ellipse() {
        let s = parse("A 0 0 100 50 0 270").unwrap();
        assert_eq!(s.len(), 1);
        assert_eq!(s[0].segs.len(), 3);
        assert!(s[0].start.dist(Point::new(100.0, 0.0)) < 1e-9);
        assert!(s[0].end().dist(Point::new(0.0, -50.0)) < 1e-9);
        for p in s[0].flatten(0.1) {
            let r = (p.x / 100.0).powi(2) + (p.y / 50.0).powi(2);
            assert!((r - 1.0).abs() < 0.01, "{p:?}");
        }
        // Counter-clockwise start tangent at angle 0 points up (+y).
        assert!(s[0].start_tangent().dist(Point::new(0.0, 1.0)) < 1e-9);
    }

    #[test]
    fn arc_after_line_connects() {
        let s = parse("M 0 0 L 0 10 A 10 10 10 10 180 360").unwrap();
        assert_eq!(s[0].segs.len(), 3); // line + two quarter arcs, no gap line
        let s = parse("M 0 0 A 10 0 5 5 180 360").unwrap();
        assert!(matches!(s[0].segs[0], Seg::Line(_)));
    }

    #[test]
    fn reversed_round_trips() {
        let s = parse("M 0 0 C 10 0 20 10 20 20 L 30 20").unwrap().remove(0);
        let r = s.reversed();
        assert_eq!(r.start, s.end());
        assert_eq!(r.end(), s.start);
        assert_eq!(r.reversed(), s);
    }

    #[test]
    fn errors_are_reported() {
        assert!(parse("L 1 2").is_err());
        assert!(parse("M 1").is_err());
        assert!(parse("M 1 2 Z").is_err());
        assert!(parse("M 1 2 L 3 # 4").is_err());
    }
}

#[cfg(test)]
mod loop_tests {
    use super::*;

    #[test]
    fn loops_are_detected() {
        let full = parse("A 0 0 50 50 0 360").unwrap().remove(0);
        assert!(full.is_loop(1.0));
        let open = parse("M 0 0 L 10 0 A 10 10 10 10 270 450").unwrap().remove(0);
        assert!(!open.is_loop(1.0));
        let dot = parse("M 0 0 L 0 1 L 0 0").unwrap().remove(0);
        assert!(!dot.is_loop(1.0), "too short to be a loop");
    }
}

#[cfg(test)]
mod split_tests {
    use super::*;

    #[test]
    fn split_keeps_the_shape() {
        let s = parse("M 0 0 L 0 400 A 100 400 100 100 180 360 L 200 0 X 0.1 0.2").unwrap().remove(0);
        let total: f64 = s.flatten(1.0).windows(2).map(|w| w[0].dist(w[1])).sum();
        let pieces = s.split_at(&[200.0, 400.0, total / 2.0 + 150.0]);
        assert_eq!(pieces.len(), 4, "{pieces:#?}");
        assert_eq!(pieces[0].start, s.start);
        assert_eq!(pieces[3].end(), s.end());
        for w in pieces.windows(2) {
            assert!(w[0].end().dist(w[1].start) < 1e-9);
        }
        // The cut at 400 snaps to the line / arc boundary.
        assert!(pieces[1].end().dist(Point::new(0.0, 400.0)) < 1e-9);
        // Every piece point lies on the original centre line.
        let orig = s.flatten(0.1);
        for p in pieces.iter().flat_map(|p| p.flatten(1.0)) {
            let d = orig
                .windows(2)
                .map(|w| {
                    let d = w[1] - w[0];
                    let t = ((p - w[0]).dot(d) / d.dot(d).max(1e-12)).clamp(0.0, 1.0);
                    (w[0] + d * t).dist(p)
                })
                .fold(f64::INFINITY, f64::min);
            assert!(d < 1.5, "{p:?} is {d} off");
        }
        assert_eq!(pieces[0].ext, [Some(0.1), None]);
        assert_eq!(pieces[3].ext, [None, Some(0.2)]);
        assert_eq!(s.split_at(&[]), vec![s.clone()]);
    }
}
