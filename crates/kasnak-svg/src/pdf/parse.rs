//! PDF syntax: lexer and object parser (ISO 32000-1 §7.2–7.3), written for untrusted input:
//! every read is bounds-checked, nesting is limited and nothing panics.

use kasnak_core::{Error, Result};
use std::ops::Range;

/// Deepest nesting of arrays / dictionaries accepted.
pub(crate) const MAX_NESTING: usize = 64;
/// Longest string or name accepted (bytes).
const MAX_TOKEN_BYTES: usize = 16 * 1024 * 1024;

/// A PDF dictionary (keys without the leading `/`), in file order.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Dict(pub Vec<(Vec<u8>, Obj)>);

impl Dict {
    /// Value of `key` (the last one if a key repeats).
    pub fn get(&self, key: &[u8]) -> Option<&Obj> {
        self.0.iter().rev().find(|(k, _)| k == key).map(|(_, v)| v)
    }
}

/// A PDF object. Streams keep their raw (still encoded) bytes as a range of the file.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Obj {
    Null,
    Bool(bool),
    Int(i64),
    Real(f64),
    Name(Vec<u8>),
    Str(Vec<u8>),
    Array(Vec<Obj>),
    Dict(Dict),
    Ref(u32, u16),
    Stream(Dict, Range<usize>),
}

impl Obj {
    pub fn as_f64(&self) -> Option<f64> {
        match *self {
            Obj::Int(i) => Some(i as f64),
            Obj::Real(r) if r.is_finite() => Some(r),
            _ => None,
        }
    }

    pub fn as_i64(&self) -> Option<i64> {
        match *self {
            Obj::Int(i) => Some(i),
            Obj::Real(r) if r.is_finite() && r.fract() == 0.0 && r.abs() < 9e15 => Some(r as i64),
            _ => None,
        }
    }

    pub fn as_name(&self) -> Option<&[u8]> {
        match self {
            Obj::Name(n) => Some(n),
            _ => None,
        }
    }

    pub fn as_array(&self) -> Option<&[Obj]> {
        match self {
            Obj::Array(a) => Some(a),
            _ => None,
        }
    }

    /// The dictionary of a dictionary or a stream.
    pub fn as_dict(&self) -> Option<&Dict> {
        match self {
            Obj::Dict(d) | Obj::Stream(d, _) => Some(d),
            _ => None,
        }
    }
}

/// Lexical token.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Tok<'a> {
    Int(i64),
    Real(f64),
    Name(Vec<u8>),
    Str(Vec<u8>),
    ArrayOpen,
    ArrayClose,
    DictOpen,
    DictClose,
    /// Any other run of regular characters: `obj`, `R`, `true`, content operators, ….
    Keyword(&'a [u8]),
}

pub(crate) fn is_white(c: u8) -> bool {
    matches!(c, b' ' | b'\t' | b'\n' | b'\r' | b'\x0c' | b'\0')
}

pub(crate) fn is_delim(c: u8) -> bool {
    matches!(c, b'(' | b')' | b'<' | b'>' | b'[' | b']' | b'{' | b'}' | b'/' | b'%')
}

fn hex_val(c: u8) -> Option<u8> {
    match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        b'A'..=b'F' => Some(c - b'A' + 10),
        _ => None,
    }
}

/// Byte-level lexer over a buffer.
#[derive(Debug, Clone)]
pub(crate) struct Lexer<'a> {
    pub data: &'a [u8],
    pub pos: usize,
}

impl<'a> Lexer<'a> {
    pub fn new(data: &'a [u8], pos: usize) -> Self {
        Lexer { data, pos: pos.min(data.len()) }
    }

    /// Skip white space and comments.
    pub fn skip_ws(&mut self) {
        while self.pos < self.data.len() {
            let c = self.data[self.pos];
            if is_white(c) {
                self.pos += 1;
            } else if c == b'%' {
                while self.pos < self.data.len() && !matches!(self.data[self.pos], b'\r' | b'\n') {
                    self.pos += 1;
                }
            } else {
                break;
            }
        }
    }

    /// Next token, `None` at the end of the data.
    pub fn next(&mut self) -> Result<Option<Tok<'a>>> {
        self.skip_ws();
        let Some(&c) = self.data.get(self.pos) else { return Ok(None) };
        let tok = match c {
            b'[' => {
                self.pos += 1;
                Tok::ArrayOpen
            }
            b']' => {
                self.pos += 1;
                Tok::ArrayClose
            }
            b'{' | b'}' => {
                // Only used in PostScript calculator functions; reported as keywords.
                self.pos += 1;
                Tok::Keyword(&self.data[self.pos - 1..self.pos])
            }
            b'<' if self.data.get(self.pos + 1) == Some(&b'<') => {
                self.pos += 2;
                Tok::DictOpen
            }
            b'>' if self.data.get(self.pos + 1) == Some(&b'>') => {
                self.pos += 2;
                Tok::DictClose
            }
            b'<' => Tok::Str(self.hex_string()),
            b'(' => Tok::Str(self.literal_string()?),
            b'/' => Tok::Name(self.name()?),
            b')' | b'>' => {
                // Stray delimiter: skip it as a one-byte keyword the parsers ignore.
                self.pos += 1;
                Tok::Keyword(&self.data[self.pos - 1..self.pos])
            }
            _ => {
                let start = self.pos;
                while self.pos < self.data.len()
                    && !is_white(self.data[self.pos])
                    && !is_delim(self.data[self.pos])
                {
                    self.pos += 1;
                }
                let word = &self.data[start..self.pos];
                number(word).unwrap_or(Tok::Keyword(word))
            }
        };
        Ok(Some(tok))
    }

    fn name(&mut self) -> Result<Vec<u8>> {
        self.pos += 1; // '/'
        let mut out = Vec::new();
        while let Some(&c) = self.data.get(self.pos) {
            if is_white(c) || is_delim(c) {
                break;
            }
            if c == b'#'
                && let (Some(h), Some(l)) = (
                    self.data.get(self.pos + 1).copied().and_then(hex_val),
                    self.data.get(self.pos + 2).copied().and_then(hex_val),
                )
            {
                out.push(h * 16 + l);
                self.pos += 3;
            } else {
                out.push(c);
                self.pos += 1;
            }
            if out.len() > MAX_TOKEN_BYTES {
                return Err(Error::Parse("PDF name is too long".into()));
            }
        }
        Ok(out)
    }

    fn hex_string(&mut self) -> Vec<u8> {
        self.pos += 1; // '<'
        let mut out = Vec::new();
        let mut hi: Option<u8> = None;
        while let Some(&c) = self.data.get(self.pos) {
            self.pos += 1;
            if c == b'>' {
                break;
            }
            if let Some(v) = hex_val(c) {
                match hi.take() {
                    Some(h) => out.push(h * 16 + v),
                    None => hi = Some(v),
                }
            }
        }
        if let Some(h) = hi {
            out.push(h * 16);
        }
        out
    }

    fn literal_string(&mut self) -> Result<Vec<u8>> {
        self.pos += 1; // '('
        let mut out = Vec::new();
        let mut depth = 1usize;
        while let Some(&c) = self.data.get(self.pos) {
            self.pos += 1;
            match c {
                b'(' => {
                    depth += 1;
                    out.push(c);
                }
                b')' => {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                    out.push(c);
                }
                b'\\' => {
                    let Some(&e) = self.data.get(self.pos) else { break };
                    self.pos += 1;
                    match e {
                        b'n' => out.push(b'\n'),
                        b'r' => out.push(b'\r'),
                        b't' => out.push(b'\t'),
                        b'b' => out.push(8),
                        b'f' => out.push(12),
                        b'0'..=b'7' => {
                            let mut v = u32::from(e - b'0');
                            for _ in 0..2 {
                                match self.data.get(self.pos) {
                                    Some(&d @ b'0'..=b'7') => {
                                        v = v * 8 + u32::from(d - b'0');
                                        self.pos += 1;
                                    }
                                    _ => break,
                                }
                            }
                            out.push((v & 0xff) as u8);
                        }
                        b'\r' => {
                            if self.data.get(self.pos) == Some(&b'\n') {
                                self.pos += 1;
                            }
                        }
                        b'\n' => {}
                        other => out.push(other),
                    }
                }
                _ => out.push(c),
            }
            if out.len() > MAX_TOKEN_BYTES {
                return Err(Error::Parse("PDF string is too long".into()));
            }
        }
        Ok(out)
    }
}

/// Parse a number token (`12`, `-3.5`, `.5`, `+4.`); `None` if the word is not a number.
fn number(word: &[u8]) -> Option<Tok<'_>> {
    let first = *word.first()?;
    if !(first.is_ascii_digit() || matches!(first, b'+' | b'-' | b'.')) {
        return None;
    }
    let s = std::str::from_utf8(word).ok()?;
    if !s.contains('.')
        && let Ok(i) = s.parse::<i64>()
    {
        return Some(Tok::Int(i));
    }
    if !s.bytes().all(|c| c.is_ascii_digit() || matches!(c, b'+' | b'-' | b'.')) {
        return None;
    }
    let neg = s.starts_with('-');
    let body = s.trim_start_matches(['+', '-']);
    // Well-formed: digits with at most one point. Anything else made of number characters
    // ("--5", "1.2.3", "4-") is garbage from broken writers and counts as 0.
    let ok = !body.is_empty()
        && body.bytes().all(|c| c.is_ascii_digit() || c == b'.')
        && body.matches('.').count() <= 1;
    let v = if ok && body != "." { body.parse::<f64>().unwrap_or(0.0) } else { 0.0 };
    Some(Tok::Real(if neg { -v } else { v }))
}

/// Object parser on top of [`Lexer`].
pub(crate) struct Parser<'a> {
    pub lex: Lexer<'a>,
    /// Recognise `n g R` references (off for content streams).
    pub refs: bool,
}

impl<'a> Parser<'a> {
    pub fn new(data: &'a [u8], pos: usize) -> Self {
        Parser { lex: Lexer::new(data, pos), refs: true }
    }

    /// Parse one object (references `n g R` resolved syntactically, streams not handled).
    pub fn object(&mut self) -> Result<Obj> {
        let tok = self.lex.next()?.ok_or_else(|| Error::Parse("unexpected end of PDF data".into()))?;
        self.object_from(tok, 0)
    }

    pub fn object_from(&mut self, tok: Tok<'a>, depth: usize) -> Result<Obj> {
        if depth > MAX_NESTING {
            return Err(Error::Parse(format!("PDF objects are nested deeper than {MAX_NESTING} levels")));
        }
        Ok(match tok {
            Tok::Int(i) => {
                // `n g R`? (never in content streams)
                let save = self.lex.pos;
                if self.refs
                    && (0..=i64::from(u32::MAX)).contains(&i)
                    && let Ok(Some(Tok::Int(g))) = self.lex.next()
                    && (0..=i64::from(u16::MAX)).contains(&g)
                    && let Ok(Some(Tok::Keyword(b"R"))) = self.lex.next()
                {
                    return Ok(Obj::Ref(i as u32, g as u16));
                }
                self.lex.pos = save;
                Obj::Int(i)
            }
            Tok::Real(r) => Obj::Real(r),
            Tok::Name(n) => Obj::Name(n),
            Tok::Str(s) => Obj::Str(s),
            Tok::ArrayOpen => {
                let mut v = Vec::new();
                loop {
                    match self.lex.next()? {
                        None => break,
                        Some(Tok::ArrayClose) => break,
                        Some(t) => v.push(self.object_from(t, depth + 1)?),
                    }
                }
                Obj::Array(v)
            }
            Tok::DictOpen => Obj::Dict(self.dict_body(depth)?),
            Tok::Keyword(b"true") => Obj::Bool(true),
            Tok::Keyword(b"false") => Obj::Bool(false),
            Tok::Keyword(_) | Tok::ArrayClose | Tok::DictClose => Obj::Null,
        })
    }

    /// Dictionary entries up to `>>` (the `<<` is already consumed).
    pub fn dict_body(&mut self, depth: usize) -> Result<Dict> {
        let mut d = Vec::new();
        loop {
            match self.lex.next()? {
                None | Some(Tok::DictClose) => break,
                Some(Tok::Name(k)) => {
                    let save = self.lex.pos;
                    match self.lex.next()? {
                        None => break,
                        Some(Tok::DictClose) => {
                            d.push((k, Obj::Null));
                            break;
                        }
                        Some(Tok::Keyword(b"endobj" | b"stream")) => {
                            // Broken dictionary: stop before the keyword.
                            self.lex.pos = save;
                            break;
                        }
                        Some(t) => {
                            let v = self.object_from(t, depth + 1)?;
                            d.push((k, v));
                        }
                    }
                }
                Some(Tok::Keyword(b"endobj" | b"stream")) => break,
                Some(_) => {} // garbage between entries: skip
            }
        }
        Ok(Dict(d))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(s: &str) -> Obj {
        Parser::new(s.as_bytes(), 0).object().unwrap()
    }

    #[test]
    fn objects() {
        assert_eq!(parse("42"), Obj::Int(42));
        assert_eq!(parse("-.5"), Obj::Real(-0.5));
        assert_eq!(parse("+3."), Obj::Real(3.0));
        assert_eq!(parse("/A#20B"), Obj::Name(b"A B".to_vec()));
        assert_eq!(parse("(a\\(b\\)\\101\\\nc)"), Obj::Str(b"a(b)Ac".to_vec()));
        assert_eq!(parse("<48 65 6c6>"), Obj::Str(b"Hel`".to_vec()));
        assert_eq!(parse("12 0 R"), Obj::Ref(12, 0));
        assert_eq!(parse("[1 2 R 3]"), Obj::Array(vec![Obj::Ref(1, 2), Obj::Int(3)]));
        assert_eq!(parse("[1 2 3]"), Obj::Array(vec![Obj::Int(1), Obj::Int(2), Obj::Int(3)]));
        let d = parse("<< /Type /Page /Kids [1 0 R] /N null /F true % comment\n /X << /Y 1 >> >>");
        let d = d.as_dict().unwrap();
        assert_eq!(d.get(b"Type"), Some(&Obj::Name(b"Page".to_vec())));
        assert_eq!(d.get(b"N"), Some(&Obj::Null));
        assert_eq!(d.get(b"F"), Some(&Obj::Bool(true)));
        assert!(d.get(b"X").unwrap().as_dict().is_some());
    }

    #[test]
    fn hostile_nesting_is_an_error() {
        let deep = "[".repeat(10_000);
        assert!(Parser::new(deep.as_bytes(), 0).object().is_err());
        let deep = "<< /A ".repeat(10_000);
        assert!(Parser::new(deep.as_bytes(), 0).object().is_err());
    }

    #[test]
    fn truncated_input_does_not_panic() {
        for s in ["(abc", "<4", "<< /A", "[1 2", "/", "1 0", "(\\", "(\\1"] {
            let _ = Parser::new(s.as_bytes(), 0).object();
        }
    }
}
