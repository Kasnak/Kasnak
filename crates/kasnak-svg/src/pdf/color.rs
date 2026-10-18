//! Colour spaces (ISO 32000-1 §8.6) and functions (§7.10) — just enough to turn every
//! colour a vector PDF can set into an sRGB thread colour.
//!
//! - Device, ICC-based (by component count), calibrated and Lab colours; indexed colours.
//! - Separation / DeviceN (spot colours) through their tint transform into the alternate
//!   space; functions of type 0 (sampled, nearest sample), 2 (exponential), 3 (stitching)
//!   and 4 (PostScript calculator) are evaluated.
//! - CMYK is converted naively (`r = (1 − c)(1 − k)`), without an ICC profile.
//! - Shadings (gradients) are reduced to the average colour of samples along their domain,
//!   like gradients in the SVG import.

use super::doc::Doc;
use super::parse::{Dict, Lexer, Obj, Tok};
use kasnak_core::{Error, Result, Rgb};

/// Deepest nesting of colour spaces / functions.
const MAX_DEPTH: usize = 8;
/// Largest sampled-function table (samples).
const MAX_SAMPLES: usize = 1 << 22;
/// Most PostScript calculator operators executed per evaluation.
const MAX_PS_STEPS: usize = 10_000;
/// Deepest PostScript calculator stack.
const MAX_PS_STACK: usize = 1000;

/// A colour space.
#[derive(Debug, Clone)]
pub(crate) enum ColorSpace {
    Gray,
    Rgb,
    Cmyk,
    Lab {
        white: [f64; 3],
        range: [f64; 4],
    },
    Indexed {
        base: Box<ColorSpace>,
        hival: usize,
        lookup: Vec<u8>,
    },
    /// Separation (`n == 1`) or DeviceN; `none` = the colorant `/None` (paints nothing).
    Tint {
        n: usize,
        alt: Box<ColorSpace>,
        func: Function,
        none: bool,
    },
    /// Pattern colour space; `base` for uncoloured patterns.
    Pattern {
        base: Option<Box<ColorSpace>>,
    },
}

impl ColorSpace {
    /// Number of colour components.
    pub fn components(&self) -> usize {
        match self {
            ColorSpace::Gray | ColorSpace::Indexed { .. } => 1,
            ColorSpace::Rgb | ColorSpace::Lab { .. } => 3,
            ColorSpace::Cmyk => 4,
            ColorSpace::Tint { n, .. } => *n,
            ColorSpace::Pattern { base } => base.as_ref().map_or(0, |b| b.components()),
        }
    }

    /// Initial colour after selecting this space (§8.6.8 table 74).
    pub fn initial(&self) -> Vec<f64> {
        match self {
            ColorSpace::Cmyk => vec![0.0, 0.0, 0.0, 1.0],
            ColorSpace::Lab { range, .. } => {
                vec![0.0, 0.0f64.clamp(range[0], range[1]), 0.0f64.clamp(range[2], range[3])]
            }
            ColorSpace::Tint { n, .. } => vec![1.0; *n],
            other => vec![0.0; other.components()],
        }
    }

    /// sRGB of a colour; `None` if it paints nothing (Separation `/None`, patterns).
    pub fn to_rgb(&self, c: &[f64]) -> Option<Rgb> {
        self.to_rgb_depth(c, 0)
    }

    fn to_rgb_depth(&self, c: &[f64], depth: usize) -> Option<Rgb> {
        if depth > MAX_DEPTH {
            return None;
        }
        let at = |i: usize| c.get(i).copied().filter(|v| v.is_finite()).unwrap_or(0.0).clamp(0.0, 1.0);
        let ch = |v: f64| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        match self {
            ColorSpace::Gray => Some(Rgb::new(ch(at(0)), ch(at(0)), ch(at(0)))),
            ColorSpace::Rgb => Some(Rgb::new(ch(at(0)), ch(at(1)), ch(at(2)))),
            ColorSpace::Cmyk => {
                let k = 1.0 - at(3);
                Some(Rgb::new(ch((1.0 - at(0)) * k), ch((1.0 - at(1)) * k), ch((1.0 - at(2)) * k)))
            }
            ColorSpace::Lab { white, range } => {
                let l = c.first().copied().unwrap_or(0.0).clamp(0.0, 100.0);
                let a = c.get(1).copied().unwrap_or(0.0).clamp(range[0], range[1]);
                let b = c.get(2).copied().unwrap_or(0.0).clamp(range[2], range[3]);
                Some(lab_to_srgb(l, a, b, *white))
            }
            ColorSpace::Indexed { base, hival, lookup } => {
                let i = c.first().copied().unwrap_or(0.0);
                let i = if i.is_finite() { (i.round().max(0.0) as usize).min(*hival) } else { 0 };
                let n = base.components();
                let comps: Vec<f64> =
                    (0..n).map(|k| f64::from(lookup.get(i * n + k).copied().unwrap_or(0)) / 255.0).collect();
                // Lab lookups are scaled to their ranges.
                let comps = match base.as_ref() {
                    ColorSpace::Lab { range, .. } => vec![
                        comps[0] * 100.0,
                        range[0] + comps[1] * (range[1] - range[0]),
                        range[2] + comps[2] * (range[3] - range[2]),
                    ],
                    _ => comps,
                };
                base.to_rgb_depth(&comps, depth + 1)
            }
            ColorSpace::Tint { n, alt, func, none } => {
                if *none {
                    return None;
                }
                let input: Vec<f64> = (0..*n).map(at).collect();
                let out = func.eval(&input);
                alt.to_rgb_depth(&out, depth + 1)
            }
            ColorSpace::Pattern { .. } => None,
        }
    }
}

/// CIE L*a*b* (with the given white point) to sRGB (Bradford-free: XYZ scaled to D65 by
/// the white point ratio, which is close enough for thread matching).
fn lab_to_srgb(l: f64, a: f64, b: f64, white: [f64; 3]) -> Rgb {
    let fy = (l + 16.0) / 116.0;
    let fx = fy + a / 500.0;
    let fz = fy - b / 200.0;
    let g =
        |t: f64| if t > 6.0 / 29.0 { t * t * t } else { 3.0 * (6.0f64 / 29.0).powi(2) * (t - 4.0 / 29.0) };
    let d65 = [0.9505, 1.0, 1.089];
    let w = |i: usize| if white[i] > 0.0 && white[i].is_finite() { white[i] } else { d65[i] };
    // XYZ relative to D65.
    let x = g(fx) * w(0) * d65[0] / w(0);
    let y = g(fy) * w(1) * d65[1] / w(1);
    let z = g(fz) * w(2) * d65[2] / w(2);
    let r = 3.2406 * x - 1.5372 * y - 0.4986 * z;
    let gg = -0.9689 * x + 1.8758 * y + 0.0415 * z;
    let bb = 0.0557 * x - 0.2040 * y + 1.0570 * z;
    let enc = |v: f64| {
        let v = v.clamp(0.0, 1.0);
        let s = if v <= 0.003_130_8 { 12.92 * v } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 };
        (s * 255.0).round().clamp(0.0, 255.0) as u8
    };
    Rgb::new(enc(r), enc(gg), enc(bb))
}

fn nums(o: Option<&Obj>) -> Vec<f64> {
    o.and_then(|o| o.as_array())
        .map(|a| a.iter().map(|x| x.as_f64().unwrap_or(0.0)).collect())
        .unwrap_or_default()
}

/// Parse a colour space object (already resolved at the top level).
pub(crate) fn parse_cs(doc: &mut Doc, obj: &Obj, depth: usize) -> Result<ColorSpace> {
    if depth > MAX_DEPTH {
        return Err(Error::Parse("PDF colour spaces are nested too deeply".into()));
    }
    let obj = doc.resolve(obj)?;
    let (family, args): (Vec<u8>, Vec<Obj>) = match &obj {
        Obj::Name(n) => (n.clone(), Vec::new()),
        Obj::Array(a) if !a.is_empty() => {
            let f = doc.resolve(&a[0])?.as_name().map(<[u8]>::to_vec).unwrap_or_default();
            (f, a[1..].to_vec())
        }
        _ => return Ok(ColorSpace::Gray),
    };
    Ok(match family.as_slice() {
        b"DeviceGray" | b"G" | b"CalGray" => ColorSpace::Gray,
        b"DeviceRGB" | b"RGB" | b"CalRGB" => ColorSpace::Rgb,
        b"DeviceCMYK" | b"CMYK" => ColorSpace::Cmyk,
        b"Lab" => {
            let d = match args.first() {
                Some(o) => doc.resolve(o)?.as_dict().cloned().unwrap_or_default(),
                None => Dict::default(),
            };
            let wp = nums(d.get(b"WhitePoint"));
            let r = nums(d.get(b"Range"));
            ColorSpace::Lab {
                white: if wp.len() == 3 { [wp[0], wp[1], wp[2]] } else { [0.9642, 1.0, 0.8249] },
                range: if r.len() == 4 { [r[0], r[1], r[2], r[3]] } else { [-100.0, 100.0, -100.0, 100.0] },
            }
        }
        b"ICCBased" => {
            let s = match args.first() {
                Some(o) => doc.resolve(o)?,
                None => Obj::Null,
            };
            let d = s.as_dict().cloned().unwrap_or_default();
            match d.get(b"N").and_then(|n| n.as_i64()) {
                Some(1) => ColorSpace::Gray,
                Some(4) => ColorSpace::Cmyk,
                Some(3) => ColorSpace::Rgb,
                _ => match d.get(b"Alternate") {
                    Some(alt) => parse_cs(doc, alt, depth + 1)?,
                    None => ColorSpace::Rgb,
                },
            }
        }
        b"Indexed" | b"I" => {
            let base = match args.first() {
                Some(b) => parse_cs(doc, b, depth + 1)?,
                None => ColorSpace::Rgb,
            };
            let hival = args.get(1).and_then(|h| h.as_i64()).unwrap_or(0).clamp(0, 255) as usize;
            let lookup = match args.get(2) {
                Some(l) => match doc.resolve(l)? {
                    Obj::Str(s) => s,
                    s @ Obj::Stream(..) => doc.stream_data(&s)?,
                    _ => Vec::new(),
                },
                None => Vec::new(),
            };
            ColorSpace::Indexed { base: Box::new(base), hival, lookup }
        }
        b"Separation" | b"DeviceN" => {
            let (n, none) = match doc.resolve(args.first().unwrap_or(&Obj::Null))? {
                Obj::Name(name) => (1, name == b"None"),
                Obj::Array(names) => {
                    let all_none = !names.is_empty() && names.iter().all(|x| x.as_name() == Some(b"None"));
                    (names.len().clamp(1, 32), all_none)
                }
                _ => (1, false),
            };
            let alt = parse_cs(doc, args.get(1).unwrap_or(&Obj::Null), depth + 1)?;
            let func = match args.get(2) {
                Some(f) => parse_function(doc, f, depth + 1)?,
                None => Function::Identity,
            };
            ColorSpace::Tint { n, alt: Box::new(alt), func, none }
        }
        b"Pattern" => {
            let base = match args.first() {
                Some(b) => Some(Box::new(parse_cs(doc, b, depth + 1)?)),
                None => None,
            };
            ColorSpace::Pattern { base }
        }
        _ => ColorSpace::Gray,
    })
}

// ----- functions ------------------------------------------------------------------------------

/// A PDF function (§7.10).
#[derive(Debug, Clone)]
pub(crate) enum Function {
    /// Input passed through (missing tint transform).
    Identity,
    Sampled {
        size: Vec<usize>,
        bps: u32,
        domain: Vec<f64>,
        range: Vec<f64>,
        encode: Vec<f64>,
        decode: Vec<f64>,
        samples: Vec<u8>,
    },
    Exponential {
        c0: Vec<f64>,
        c1: Vec<f64>,
        n: f64,
        domain: [f64; 2],
    },
    Stitching {
        funcs: Vec<Function>,
        bounds: Vec<f64>,
        encode: Vec<f64>,
        domain: [f64; 2],
    },
    PostScript {
        prog: Vec<Ps>,
        domain: Vec<f64>,
        range: Vec<f64>,
    },
    /// One single-output function per component (shadings may use an array).
    Array(Vec<Function>),
}

fn interp(x: f64, x0: f64, x1: f64, y0: f64, y1: f64) -> f64 {
    if (x1 - x0).abs() < 1e-12 { y0 } else { y0 + (x - x0) * (y1 - y0) / (x1 - x0) }
}

fn clip(x: f64, lo: f64, hi: f64) -> f64 {
    let x = if x.is_finite() { x } else { lo };
    if lo <= hi { x.clamp(lo, hi) } else { x }
}

impl Function {
    /// Evaluate; never panics, missing values count as 0.
    pub fn eval(&self, input: &[f64]) -> Vec<f64> {
        self.eval_depth(input, 0)
    }

    fn eval_depth(&self, input: &[f64], depth: usize) -> Vec<f64> {
        if depth > MAX_DEPTH {
            return vec![0.0];
        }
        let x0 = input.first().copied().unwrap_or(0.0);
        match self {
            Function::Identity => input.to_vec(),
            Function::Exponential { c0, c1, n, domain } => {
                let x = clip(x0, domain[0], domain[1]);
                let p = if *n == 1.0 { x } else { x.powf(*n) };
                let len = c0.len().max(c1.len()).max(1);
                (0..len)
                    .map(|i| {
                        let a = c0.get(i).copied().unwrap_or(0.0);
                        let b = c1.get(i).copied().unwrap_or(1.0);
                        let v = a + p * (b - a);
                        if v.is_finite() { v } else { 0.0 }
                    })
                    .collect()
            }
            Function::Stitching { funcs, bounds, encode, domain } => {
                let x = clip(x0, domain[0], domain[1]);
                let k = bounds.iter().take_while(|&&b| x >= b).count().min(funcs.len().saturating_sub(1));
                let lo = if k == 0 { domain[0] } else { bounds[k - 1] };
                let hi = bounds.get(k).copied().unwrap_or(domain[1]);
                let e0 = encode.get(2 * k).copied().unwrap_or(0.0);
                let e1 = encode.get(2 * k + 1).copied().unwrap_or(1.0);
                match funcs.get(k) {
                    Some(f) => f.eval_depth(&[interp(x, lo, hi, e0, e1)], depth + 1),
                    None => vec![0.0],
                }
            }
            Function::Array(fs) => {
                fs.iter().map(|f| f.eval_depth(input, depth + 1).first().copied().unwrap_or(0.0)).collect()
            }
            Function::Sampled { size, bps, domain, range, encode, decode, samples } => {
                let n = range.len() / 2;
                let mut index = 0usize;
                let mut stride = 1usize;
                for (i, &sz) in size.iter().enumerate() {
                    let x = clip(
                        input.get(i).copied().unwrap_or(0.0),
                        domain.get(2 * i).copied().unwrap_or(0.0),
                        domain.get(2 * i + 1).copied().unwrap_or(1.0),
                    );
                    let e = interp(
                        x,
                        domain.get(2 * i).copied().unwrap_or(0.0),
                        domain.get(2 * i + 1).copied().unwrap_or(1.0),
                        encode.get(2 * i).copied().unwrap_or(0.0),
                        encode.get(2 * i + 1).copied().unwrap_or(sz as f64 - 1.0),
                    );
                    let e = clip(e.round(), 0.0, sz as f64 - 1.0) as usize;
                    index += e * stride;
                    stride *= sz;
                }
                let max = if *bps >= 32 { f64::from(u32::MAX) } else { f64::from((1u32 << bps) - 1) };
                (0..n)
                    .map(|j| {
                        let bit = (index * n + j) * (*bps as usize);
                        let raw = read_bits(samples, bit, *bps) as f64;
                        let d0 = decode.get(2 * j).copied().unwrap_or(0.0);
                        let d1 = decode.get(2 * j + 1).copied().unwrap_or(1.0);
                        clip(interp(raw, 0.0, max, d0, d1), range[2 * j], range[2 * j + 1])
                    })
                    .collect()
            }
            Function::PostScript { prog, domain, range } => {
                let mut stack: Vec<f64> = (0..domain.len() / 2)
                    .map(|i| clip(input.get(i).copied().unwrap_or(0.0), domain[2 * i], domain[2 * i + 1]))
                    .collect();
                let mut steps = 0usize;
                if run_ps(prog, &mut stack, &mut steps, 0).is_err() {
                    return vec![0.0; (range.len() / 2).max(1)];
                }
                let n = range.len() / 2;
                let start = stack.len().saturating_sub(n);
                (0..n)
                    .map(|j| {
                        clip(stack.get(start + j).copied().unwrap_or(0.0), range[2 * j], range[2 * j + 1])
                    })
                    .collect()
            }
        }
    }
}

fn read_bits(data: &[u8], bit: usize, bps: u32) -> u64 {
    let mut v = 0u64;
    for k in 0..bps as usize {
        let b = bit + k;
        let byte = data.get(b / 8).copied().unwrap_or(0);
        v = (v << 1) | u64::from((byte >> (7 - (b % 8))) & 1);
    }
    v
}

/// Parse a function object (dictionary or stream).
pub(crate) fn parse_function(doc: &mut Doc, obj: &Obj, depth: usize) -> Result<Function> {
    if depth > MAX_DEPTH {
        return Err(Error::Parse("PDF functions are nested too deeply".into()));
    }
    let obj = doc.resolve(obj)?;
    if let Obj::Array(a) = &obj {
        let mut fs = Vec::new();
        for f in a.iter().take(32) {
            fs.push(parse_function(doc, f, depth + 1)?);
        }
        return Ok(Function::Array(fs));
    }
    if obj.as_name() == Some(b"Identity") {
        return Ok(Function::Identity);
    }
    let Some(d) = obj.as_dict().cloned() else { return Ok(Function::Identity) };
    let domain = nums(d.get(b"Domain"));
    let range = nums(d.get(b"Range"));
    let d2 = |v: &[f64]| if v.len() >= 2 { [v[0], v[1]] } else { [0.0, 1.0] };
    Ok(match d.get(b"FunctionType").and_then(|t| t.as_i64()) {
        Some(0) => {
            let size: Vec<usize> =
                nums(d.get(b"Size")).iter().map(|s| (s.max(1.0) as usize).min(MAX_SAMPLES)).collect();
            let bps = d.get(b"BitsPerSample").and_then(|b| b.as_i64()).unwrap_or(8);
            let bps = if [1, 2, 4, 8, 12, 16, 24, 32].contains(&bps) { bps as u32 } else { 8 };
            let total = size.iter().try_fold(1usize, |a, &s| a.checked_mul(s)).unwrap_or(usize::MAX);
            if size.is_empty() || range.len() < 2 || total > MAX_SAMPLES || domain.len() < 2 * size.len() {
                return Ok(Function::Identity);
            }
            let samples = doc.stream_data(&obj)?;
            let encode = nums(d.get(b"Encode"));
            let decode = {
                let v = nums(d.get(b"Decode"));
                if v.is_empty() { range.clone() } else { v }
            };
            Function::Sampled { size, bps, domain, range, encode, decode, samples }
        }
        Some(2) => Function::Exponential {
            c0: {
                let v = nums(d.get(b"C0"));
                if v.is_empty() { vec![0.0] } else { v }
            },
            c1: {
                let v = nums(d.get(b"C1"));
                if v.is_empty() { vec![1.0] } else { v }
            },
            n: d.get(b"N").and_then(|n| n.as_f64()).unwrap_or(1.0),
            domain: d2(&domain),
        },
        Some(3) => {
            let mut funcs = Vec::new();
            if let Obj::Array(fs) = doc.get_key(&d, b"Functions")? {
                for f in fs.iter().take(256) {
                    funcs.push(parse_function(doc, f, depth + 1)?);
                }
            }
            Function::Stitching {
                funcs,
                bounds: nums(d.get(b"Bounds")),
                encode: nums(d.get(b"Encode")),
                domain: d2(&domain),
            }
        }
        Some(4) => {
            let text = doc.stream_data(&obj)?;
            if text.len() > 64 * 1024 || domain.len() < 2 || range.len() < 2 {
                return Ok(Function::Identity);
            }
            match parse_ps(&text) {
                Some(prog) => Function::PostScript { prog, domain, range },
                None => Function::Identity,
            }
        }
        _ => Function::Identity,
    })
}

// ----- PostScript calculator (type 4) ---------------------------------------------------------

/// One calculator instruction.
#[derive(Debug, Clone)]
pub(crate) enum Ps {
    Num(f64),
    Op(Vec<u8>),
    If(Vec<Ps>),
    IfElse(Vec<Ps>, Vec<Ps>),
}

fn parse_ps(text: &[u8]) -> Option<Vec<Ps>> {
    let mut lex = Lexer::new(text, 0);
    match lex.next().ok()?? {
        Tok::Keyword(b"{") => {}
        _ => return None,
    }
    parse_block(&mut lex, 0)
}

fn parse_block(lex: &mut Lexer, depth: usize) -> Option<Vec<Ps>> {
    if depth > 32 {
        return None;
    }
    let mut out: Vec<Ps> = Vec::new();
    let mut pending: Vec<Vec<Ps>> = Vec::new();
    loop {
        match lex.next().ok()?? {
            Tok::Keyword(b"}") => return Some(out),
            Tok::Keyword(b"{") => pending.push(parse_block(lex, depth + 1)?),
            Tok::Int(i) => out.push(Ps::Num(i as f64)),
            Tok::Real(r) => out.push(Ps::Num(r)),
            Tok::Keyword(b"if") => out.push(Ps::If(pending.pop()?)),
            Tok::Keyword(b"ifelse") => {
                let b = pending.pop()?;
                let a = pending.pop()?;
                out.push(Ps::IfElse(a, b));
            }
            Tok::Keyword(op) => out.push(Ps::Op(op.to_vec())),
            _ => return None,
        }
    }
}

fn run_ps(prog: &[Ps], st: &mut Vec<f64>, steps: &mut usize, depth: usize) -> std::result::Result<(), ()> {
    if depth > 32 {
        return Err(());
    }
    for ins in prog {
        *steps += 1;
        if *steps > MAX_PS_STEPS || st.len() > MAX_PS_STACK {
            return Err(());
        }
        match ins {
            Ps::Num(v) => st.push(*v),
            Ps::If(p) => {
                if st.pop().ok_or(())? != 0.0 {
                    run_ps(p, st, steps, depth + 1)?;
                }
            }
            Ps::IfElse(a, b) => {
                let c = st.pop().ok_or(())?;
                run_ps(if c != 0.0 { a } else { b }, st, steps, depth + 1)?;
            }
            Ps::Op(op) => ps_op(op, st)?,
        }
    }
    Ok(())
}

fn ps_op(op: &[u8], st: &mut Vec<f64>) -> std::result::Result<(), ()> {
    let b = |v: bool| if v { 1.0 } else { 0.0 };
    macro_rules! pop {
        () => {
            st.pop().ok_or(())?
        };
    }
    match op {
        b"true" => st.push(1.0),
        b"false" => st.push(0.0),
        b"abs" | b"neg" | b"ceiling" | b"floor" | b"round" | b"truncate" | b"sqrt" | b"sin" | b"cos"
        | b"exp" | b"ln" | b"log" | b"cvi" | b"cvr" | b"not" => {
            let x = pop!();
            st.push(match op {
                b"abs" => x.abs(),
                b"neg" => -x,
                b"ceiling" => x.ceil(),
                b"floor" => x.floor(),
                b"round" => (x + 0.5).floor(),
                b"truncate" | b"cvi" => x.trunc(),
                b"sqrt" => x.max(0.0).sqrt(),
                b"sin" => x.to_radians().sin(),
                b"cos" => x.to_radians().cos(),
                b"exp" => x.exp(),
                b"ln" => x.max(1e-300).ln(),
                b"log" => x.max(1e-300).log10(),
                b"not" => b(x == 0.0),
                _ => x,
            });
        }
        b"add" | b"sub" | b"mul" | b"div" | b"idiv" | b"mod" | b"atan" | b"eq" | b"ne" | b"gt" | b"ge"
        | b"lt" | b"le" | b"and" | b"or" | b"xor" | b"bitshift" => {
            let y = pop!();
            let x = pop!();
            let (xi, yi) = (x as i64, y as i64);
            st.push(match op {
                b"add" => x + y,
                b"sub" => x - y,
                b"mul" => x * y,
                b"div" => {
                    if y == 0.0 {
                        0.0
                    } else {
                        x / y
                    }
                }
                b"idiv" => {
                    if yi == 0 {
                        0.0
                    } else {
                        xi.wrapping_div(yi) as f64
                    }
                }
                b"mod" => {
                    if yi == 0 {
                        0.0
                    } else {
                        xi.wrapping_rem(yi) as f64
                    }
                }
                b"atan" => x.atan2(y).to_degrees().rem_euclid(360.0),
                b"eq" => b(x == y),
                b"ne" => b(x != y),
                b"gt" => b(x > y),
                b"ge" => b(x >= y),
                b"lt" => b(x < y),
                b"le" => b(x <= y),
                b"and" => (xi & yi) as f64,
                b"or" => (xi | yi) as f64,
                b"xor" => (xi ^ yi) as f64,
                b"bitshift" => {
                    let s = yi.clamp(-63, 63);
                    if s >= 0 {
                        xi.wrapping_shl(s as u32) as f64
                    } else {
                        xi.wrapping_shr((-s) as u32) as f64
                    }
                }
                _ => 0.0,
            });
        }
        b"dup" => {
            let x = *st.last().ok_or(())?;
            st.push(x);
        }
        b"pop" => {
            pop!();
        }
        b"exch" => {
            let y = pop!();
            let x = pop!();
            st.push(y);
            st.push(x);
        }
        b"copy" => {
            let n = pop!();
            if !(0.0..=st.len() as f64).contains(&n) {
                return Err(());
            }
            let n = n as usize;
            let start = st.len() - n;
            for i in start..start + n {
                st.push(st[i]);
            }
        }
        b"index" => {
            let n = pop!();
            if !(0.0..st.len() as f64).contains(&n) {
                return Err(());
            }
            let v = st[st.len() - 1 - n as usize];
            st.push(v);
        }
        b"roll" => {
            let j = pop!();
            let n = pop!();
            if !(0.0..=st.len() as f64).contains(&n) || !j.is_finite() {
                return Err(());
            }
            let n = n as usize;
            if n > 0 {
                let start = st.len() - n;
                let k = (j as i64).rem_euclid(n as i64) as usize;
                st[start..].rotate_right(k);
            }
        }
        _ => return Err(()),
    }
    Ok(())
}

/// Average sRGB of a shading (dictionary or stream), sampled along its domain; the
/// `/Background` (or `None`) for mesh shadings.
pub(crate) fn shading_rgb(doc: &mut Doc, obj: &Obj) -> Result<Option<Rgb>> {
    let obj = doc.resolve(obj)?;
    let Some(d) = obj.as_dict().cloned() else { return Ok(None) };
    let cs = parse_cs(doc, d.get(b"ColorSpace").unwrap_or(&Obj::Name(b"DeviceGray".to_vec())), 0)?;
    let kind = d.get(b"ShadingType").and_then(|t| t.as_i64()).unwrap_or(0);
    let background = || -> Option<Rgb> { cs.to_rgb(&nums(d.get(b"Background"))) };
    let Some(fobj) = d.get(b"Function") else { return Ok(background()) };
    let func = parse_function(doc, fobj, 0)?;
    let domain = nums(d.get(b"Domain"));
    let mut samples: Vec<Vec<f64>> = Vec::new();
    match kind {
        1 => {
            let dm = if domain.len() >= 4 { domain } else { vec![0.0, 1.0, 0.0, 1.0] };
            for i in 0..5 {
                for j in 0..5 {
                    let x = interp(i as f64, 0.0, 4.0, dm[0], dm[1]);
                    let y = interp(j as f64, 0.0, 4.0, dm[2], dm[3]);
                    samples.push(func.eval(&[x, y]));
                }
            }
        }
        2 | 3 => {
            let dm = if domain.len() >= 2 { [domain[0], domain[1]] } else { [0.0, 1.0] };
            for i in 0..=16 {
                samples.push(func.eval(&[interp(i as f64, 0.0, 16.0, dm[0], dm[1])]));
            }
        }
        _ => return Ok(background()),
    }
    let mut sum = [0.0f64; 3];
    let mut n = 0.0;
    for s in samples {
        if let Some(c) = cs.to_rgb(&s) {
            sum[0] += f64::from(c.r);
            sum[1] += f64::from(c.g);
            sum[2] += f64::from(c.b);
            n += 1.0;
        }
    }
    if n == 0.0 {
        return Ok(background());
    }
    let ch = |v: f64| (v / n).round().clamp(0.0, 255.0) as u8;
    Ok(Some(Rgb::new(ch(sum[0]), ch(sum[1]), ch(sum[2]))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn device_colours() {
        assert_eq!(ColorSpace::Gray.to_rgb(&[0.5]), Some(Rgb::new(128, 128, 128)));
        assert_eq!(ColorSpace::Cmyk.to_rgb(&[0.0, 1.0, 1.0, 0.0]), Some(Rgb::new(255, 0, 0)));
        assert_eq!(ColorSpace::Cmyk.to_rgb(&ColorSpace::Cmyk.initial()), Some(Rgb::new(0, 0, 0)));
        let lab = ColorSpace::Lab { white: [0.9505, 1.0, 1.089], range: [-100.0, 100.0, -100.0, 100.0] };
        assert_eq!(lab.to_rgb(&[100.0, 0.0, 0.0]), Some(Rgb::new(255, 255, 255)));
        let red = lab.to_rgb(&[53.24, 80.09, 67.2]).unwrap();
        assert!(red.r > 250 && red.g < 10 && red.b < 10, "{red:?}");
        let idx = ColorSpace::Indexed {
            base: Box::new(ColorSpace::Rgb),
            hival: 1,
            lookup: vec![0, 0, 0, 255, 0, 0],
        };
        assert_eq!(idx.to_rgb(&[1.0]), Some(Rgb::new(255, 0, 0)));
        assert_eq!(idx.to_rgb(&[7.0]), Some(Rgb::new(255, 0, 0)), "clamped to hival");
    }

    #[test]
    fn functions() {
        let f = Function::Exponential {
            c0: vec![0.0, 0.0, 0.0, 0.0],
            c1: vec![0.0, 0.8, 1.0, 0.0],
            n: 1.0,
            domain: [0.0, 1.0],
        };
        let spot = ColorSpace::Tint { n: 1, alt: Box::new(ColorSpace::Cmyk), func: f, none: false };
        assert_eq!(spot.to_rgb(&[1.0]), Some(Rgb::new(255, 51, 0)));
        assert_eq!(spot.to_rgb(&[0.0]), Some(Rgb::new(255, 255, 255)));

        let prog = parse_ps(b"{ dup 0.5 mul exch 0 exch dup 0.25 gt { pop 1 } { pop 0 } ifelse }").unwrap();
        let ps =
            Function::PostScript { prog, domain: vec![0.0, 1.0], range: vec![0.0, 1.0, 0.0, 1.0, 0.0, 1.0] };
        assert_eq!(ps.eval(&[0.8]), vec![0.4, 0.0, 1.0]);
        assert_eq!(ps.eval(&[0.1]), vec![0.05, 0.0, 0.0]);
        // Hostile programs fail safely.
        for p in
            [&b"{ pop pop pop }"[..], b"{ 1 1 1 roll 99 index }", b"{ 0 0 div 1 idiv }", b"{ { } }", b"{ 1"]
        {
            if let Some(prog) = parse_ps(p) {
                let f = Function::PostScript { prog, domain: vec![0.0, 1.0], range: vec![0.0, 1.0] };
                let _ = f.eval(&[0.5]);
            }
        }

        let st = Function::Stitching {
            funcs: vec![
                Function::Exponential { c0: vec![0.0], c1: vec![1.0], n: 1.0, domain: [0.0, 1.0] },
                Function::Exponential { c0: vec![1.0], c1: vec![0.0], n: 1.0, domain: [0.0, 1.0] },
            ],
            bounds: vec![0.5],
            encode: vec![0.0, 1.0, 0.0, 1.0],
            domain: [0.0, 1.0],
        };
        assert!((st.eval(&[0.25])[0] - 0.5).abs() < 1e-9);
        assert!((st.eval(&[0.75])[0] - 0.5).abs() < 1e-9);

        let sampled = Function::Sampled {
            size: vec![2],
            bps: 8,
            domain: vec![0.0, 1.0],
            range: vec![0.0, 1.0, 0.0, 1.0],
            encode: vec![],
            decode: vec![0.0, 1.0, 0.0, 1.0],
            samples: vec![0, 255, 255, 0],
        };
        assert_eq!(sampled.eval(&[0.0]), vec![0.0, 1.0]);
        assert_eq!(sampled.eval(&[1.0]), vec![1.0, 0.0]);
    }
}
