//! PDF file structure (ISO 32000-1 §7.5): cross-reference tables and streams (incl. hybrid
//! files and `/Prev` chains), object streams, a recovery scan for files with a broken
//! cross-reference, stream decoding and the page tree. Objects are loaded lazily, so a
//! large Illustrator file only costs what its first page uses.

use super::filter::{self, Filter};
use super::parse::{Dict, Lexer, Obj, Parser, Tok, is_white};
use kasnak_core::{Error, Result};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

/// Total decompressed bytes allowed for one import.
pub(crate) const MAX_DECODED_BYTES: usize = 256 * 1024 * 1024;
/// Largest single decoded stream.
const MAX_STREAM_BYTES: usize = 128 * 1024 * 1024;
/// Most cross-reference sections followed through `/Prev`.
const MAX_XREF_SECTIONS: usize = 512;
/// Most objects in one object stream / one xref subsection.
const MAX_ENTRIES: i64 = 10_000_000;
/// Longest chain of references followed by `resolve`.
const MAX_REF_CHAIN: usize = 32;
/// Deepest page tree.
const MAX_PAGE_DEPTH: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Entry {
    Free,
    Offset(usize),
    Compressed { stream: u32, index: u32 },
}

/// A decoded object stream.
struct ObjStm {
    data: Vec<u8>,
    /// `(object number, offset in data)`.
    offsets: Vec<(u32, usize)>,
}

/// The first page, ready for content interpretation.
#[derive(Debug, Clone)]
pub(crate) struct Page {
    pub resources: Dict,
    /// Visible area in default user space: `[x0, y0, x1, y1]` (CropBox ∩ MediaBox).
    pub area: [f64; 4],
    /// Clockwise rotation in degrees (0, 90, 180, 270).
    pub rotate: i64,
    /// Size of a user space unit in 1/72 inch.
    pub user_unit: f64,
    pub contents: Vec<u8>,
}

/// A parsed PDF document.
pub(crate) struct Doc<'a> {
    pub data: &'a [u8],
    xref: HashMap<u32, Entry>,
    pub trailer: Dict,
    cache: HashMap<u32, Obj>,
    objstm: HashMap<u32, Rc<ObjStm>>,
    loading: Vec<u32>,
    /// Remaining decompression budget (bytes).
    budget: usize,
    reconstructed: bool,
}

impl<'a> Doc<'a> {
    /// Read the document structure. Falls back to scanning the file when the
    /// cross-reference information is missing or wrong.
    pub fn open(data: &'a [u8]) -> Result<Doc<'a>> {
        let mut doc = Doc {
            data,
            xref: HashMap::new(),
            trailer: Dict::default(),
            cache: HashMap::new(),
            objstm: HashMap::new(),
            loading: Vec::new(),
            budget: MAX_DECODED_BYTES,
            reconstructed: false,
        };
        let ok = doc.read_xref_chain().is_ok() && doc.catalog().is_ok();
        if !ok {
            doc.reconstruct();
        }
        if doc.trailer.get(b"Encrypt").is_some_and(|e| *e != Obj::Null) {
            return Err(Error::Unsupported(
                "this PDF is encrypted or password-protected; save an unprotected copy first".into(),
            ));
        }
        Ok(doc)
    }

    // ----- cross-reference ----------------------------------------------------------------

    fn read_xref_chain(&mut self) -> Result<()> {
        let tail_start = self.data.len().saturating_sub(64 * 1024);
        let tail = &self.data[tail_start..];
        let pos = rfind(tail, b"startxref").ok_or_else(|| Error::Parse("no startxref".into()))?;
        let mut lex = Lexer::new(self.data, tail_start + pos + 9);
        let Some(Tok::Int(start)) = lex.next()? else { return Err(Error::Parse("bad startxref".into())) };
        let mut next = usize::try_from(start).ok();
        let mut visited = HashSet::new();
        let mut first = true;
        while let Some(off) = next {
            if off >= self.data.len() || !visited.insert(off) || visited.len() > MAX_XREF_SECTIONS {
                break;
            }
            let trailer = self.read_xref_section(off)?;
            // Hybrid files: a classic table plus an xref stream for compressed objects.
            if let Some(x) =
                trailer.get(b"XRefStm").and_then(|o| o.as_i64()).and_then(|x| usize::try_from(x).ok())
                && visited.insert(x)
            {
                let _ = self.read_xref_section(x);
            }
            next = trailer.get(b"Prev").and_then(|o| o.as_i64()).and_then(|x| usize::try_from(x).ok());
            if first {
                self.trailer = trailer;
                first = false;
            } else {
                // Keys only an older trailer has (e.g. a Root missing from a broken update).
                for (k, v) in trailer.0 {
                    if self.trailer.get(&k).is_none() {
                        self.trailer.0.push((k, v));
                    }
                }
            }
        }
        if first {
            return Err(Error::Parse("no cross-reference section".into()));
        }
        Ok(())
    }

    /// Read one section at `off` (classic table or xref stream); returns its trailer.
    fn read_xref_section(&mut self, off: usize) -> Result<Dict> {
        let mut lex = Lexer::new(self.data, off);
        lex.skip_ws();
        if self.data[lex.pos..].starts_with(b"xref") {
            lex.pos += 4;
            return self.read_xref_table(lex);
        }
        let (_, obj) = self.parse_indirect(off)?;
        let Obj::Stream(dict, _) = &obj else { return Err(Error::Parse("bad xref stream".into())) };
        let widths: Vec<usize> = dict
            .get(b"W")
            .and_then(|w| w.as_array())
            .map(|a| a.iter().map(|o| o.as_i64().unwrap_or(0).clamp(0, 8) as usize).collect())
            .unwrap_or_default();
        if widths.len() < 3 {
            return Err(Error::Parse("bad xref stream /W".into()));
        }
        let size = dict.get(b"Size").and_then(|o| o.as_i64()).unwrap_or(0).clamp(0, MAX_ENTRIES);
        let index: Vec<i64> = match dict.get(b"Index").and_then(|o| o.as_array()) {
            Some(a) => a.iter().map(|o| o.as_i64().unwrap_or(0)).collect(),
            None => vec![0, size],
        };
        let data = self.stream_data(&obj)?;
        let row = widths[0] + widths[1] + widths[2];
        if row == 0 {
            return Err(Error::Parse("bad xref stream /W".into()));
        }
        let field = |r: &[u8], from: usize, w: usize| {
            r[from..from + w].iter().fold(0u64, |a, &b| (a << 8) | u64::from(b))
        };
        let mut rows = data.chunks_exact(row);
        for pair in index.as_chunks::<2>().0 {
            let (start, count) = (pair[0], pair[1].clamp(0, MAX_ENTRIES));
            for k in 0..count {
                let Some(r) = rows.next() else { break };
                let Ok(num) = u32::try_from(start.saturating_add(k)) else { continue };
                let kind = if widths[0] == 0 { 1 } else { field(r, 0, widths[0]) };
                let f2 = field(r, widths[0], widths[1]);
                let f3 = field(r, widths[0] + widths[1], widths[2]);
                let entry = match kind {
                    0 => Entry::Free,
                    1 => Entry::Offset(usize::try_from(f2).unwrap_or(usize::MAX)),
                    2 => Entry::Compressed {
                        stream: u32::try_from(f2).unwrap_or(u32::MAX),
                        index: u32::try_from(f3).unwrap_or(u32::MAX),
                    },
                    _ => continue,
                };
                self.xref.entry(num).or_insert(entry);
            }
        }
        Ok(dict.clone())
    }

    fn read_xref_table(&mut self, mut lex: Lexer<'a>) -> Result<Dict> {
        loop {
            match lex.next()? {
                Some(Tok::Keyword(b"trailer")) => {
                    let mut p = Parser::new(self.data, lex.pos);
                    let t = p.object()?;
                    return t.as_dict().cloned().ok_or_else(|| Error::Parse("bad trailer".into()));
                }
                Some(Tok::Int(start)) => {
                    let Some(Tok::Int(count)) = lex.next()? else {
                        return Err(Error::Parse("bad xref".into()));
                    };
                    for k in 0..count.clamp(0, MAX_ENTRIES) {
                        let (Some(Tok::Int(off)), Some(Tok::Int(_gen)), Some(Tok::Keyword(kind))) =
                            (lex.next()?, lex.next()?, lex.next()?)
                        else {
                            return Err(Error::Parse("bad xref entry".into()));
                        };
                        let Ok(num) = u32::try_from(start.saturating_add(k)) else { continue };
                        let entry = match kind {
                            b"n" => Entry::Offset(usize::try_from(off).unwrap_or(usize::MAX)),
                            _ => Entry::Free,
                        };
                        // Object 0 is always free; some writers mislabel it.
                        if num != 0 {
                            self.xref.entry(num).or_insert(entry);
                        }
                    }
                }
                _ => return Err(Error::Parse("bad xref table".into())),
            }
        }
    }

    /// Rebuild the cross-reference by scanning for `n g obj` (damaged files, wrong offsets).
    fn reconstruct(&mut self) {
        if self.reconstructed {
            return;
        }
        self.reconstructed = true;
        let data = self.data;
        let mut found: HashMap<u32, usize> = HashMap::new();
        let mut i = 0usize;
        while let Some(p) = find(&data[i..], b"obj") {
            let at = i + p;
            i = at + 3;
            if data.get(at + 3).is_some_and(|&c| !is_white(c) && !super::parse::is_delim(c)) {
                continue;
            }
            if let Some((num, start)) = object_header_before(data, at) {
                found.insert(num, start); // the last definition wins (incremental updates)
            }
        }
        // Keep good entries from a partial table; replace offsets that do not hold the object.
        for (num, off) in &found {
            self.xref.insert(*num, Entry::Offset(*off));
        }
        self.cache.clear();
        // Trailer: the last `trailer` dictionary with a Root, else a catalog object.
        let mut j = data.len();
        while let Some(p) = rfind(&data[..j], b"trailer") {
            if let Ok(Obj::Dict(d)) = Parser::new(data, p + 7).object()
                && d.get(b"Root").is_some()
            {
                for (k, v) in d.0 {
                    if self.trailer.get(&k).is_none() || k == b"Root" {
                        self.trailer.0.retain(|(key, _)| *key != k);
                        self.trailer.0.push((k, v));
                    }
                }
                break;
            }
            j = p;
        }
        let mut nums: Vec<u32> = found.keys().copied().collect();
        nums.sort_unstable();
        let mut objstms = Vec::new();
        let mut catalog = None;
        for num in nums {
            let Ok(obj) = self.get(num) else { continue };
            let Some(d) = obj.as_dict() else { continue };
            match d.get(b"Type").and_then(|t| t.as_name()) {
                Some(b"ObjStm") => objstms.push(num),
                Some(b"Catalog") => catalog = Some(num),
                Some(b"XRef") if self.trailer.get(b"Root").is_none() => {
                    if let Some(r) = d.get(b"Root") {
                        self.trailer.0.push((b"Root".to_vec(), r.clone()));
                    }
                }
                _ => {}
            }
        }
        for s in objstms {
            if let Ok(stm) = self.load_objstm(s) {
                for (k, (num, _)) in stm.offsets.iter().enumerate() {
                    if !found.contains_key(num) {
                        self.xref.insert(*num, Entry::Compressed { stream: s, index: k as u32 });
                    }
                }
            }
        }
        if self.catalog().is_err() {
            // Look for a catalog among compressed objects too.
            let nums: Vec<u32> = self.xref.keys().copied().collect();
            for num in nums {
                if let Ok(Obj::Dict(d)) = self.get(num)
                    && d.get(b"Type").and_then(|t| t.as_name()) == Some(b"Catalog")
                {
                    catalog = Some(num);
                    break;
                }
            }
            if let Some(c) = catalog {
                self.trailer.0.retain(|(k, _)| k != b"Root");
                self.trailer.0.push((b"Root".to_vec(), Obj::Ref(c, 0)));
            }
        }
    }

    // ----- objects ------------------------------------------------------------------------

    /// Parse `n g obj … endobj` at `off`.
    fn parse_indirect(&mut self, off: usize) -> Result<(u32, Obj)> {
        let mut p = Parser::new(self.data, off);
        let (Some(Tok::Int(num)), Some(Tok::Int(_)), Some(Tok::Keyword(b"obj"))) =
            (p.lex.next()?, p.lex.next()?, p.lex.next()?)
        else {
            return Err(Error::Parse("no object at the expected offset".into()));
        };
        let num = u32::try_from(num).map_err(|_| Error::Parse("bad object number".into()))?;
        let obj = p.object()?;
        if let (Obj::Dict(d), Ok(Some(Tok::Keyword(b"stream")))) = (&obj, p.lex.next()) {
            let mut start = p.lex.pos;
            if self.data.get(start) == Some(&b'\r') {
                start += 1;
            }
            if self.data.get(start) == Some(&b'\n') {
                start += 1;
            }
            let d = d.clone();
            let declared = match d.get(b"Length") {
                Some(Obj::Ref(n, _)) if !self.loading.contains(n) => {
                    let n = *n;
                    self.loading.push(num);
                    let r = self.get(n);
                    self.loading.pop();
                    r.ok().and_then(|o| o.as_i64())
                }
                Some(o) => o.as_i64(),
                None => None,
            };
            let end = declared
                .and_then(|l| usize::try_from(l).ok())
                .and_then(|l| start.checked_add(l))
                .filter(|&e| e <= self.data.len() && followed_by_endstream(self.data, e))
                .or_else(|| {
                    find(&self.data[start..], b"endstream").map(|q| {
                        let mut e = start + q;
                        if e > start && self.data[e - 1] == b'\n' {
                            e -= 1;
                        }
                        if e > start && self.data[e - 1] == b'\r' {
                            e -= 1;
                        }
                        e
                    })
                })
                .unwrap_or(self.data.len());
            return Ok((num, Obj::Stream(d, start..end.max(start))));
        }
        Ok((num, obj))
    }

    fn load_objstm(&mut self, num: u32) -> Result<Rc<ObjStm>> {
        if let Some(s) = self.objstm.get(&num) {
            return Ok(s.clone());
        }
        let obj = self.get(num)?;
        let Obj::Stream(d, _) = &obj else { return Err(Error::Parse("bad object stream".into())) };
        let n = d.get(b"N").and_then(|o| o.as_i64()).unwrap_or(0).clamp(0, MAX_ENTRIES);
        let first = d.get(b"First").and_then(|o| o.as_i64()).unwrap_or(0).max(0) as usize;
        let data = self.stream_data(&obj)?;
        let mut lex = Lexer::new(&data[..first.min(data.len())], 0);
        let mut offsets = Vec::new();
        for _ in 0..n {
            let (Ok(Some(Tok::Int(o))), Ok(Some(Tok::Int(at)))) = (lex.next(), lex.next()) else { break };
            if let (Ok(o), Ok(at)) = (u32::try_from(o), usize::try_from(at)) {
                offsets.push((o, first.saturating_add(at)));
            }
        }
        let stm = Rc::new(ObjStm { data, offsets });
        self.objstm.insert(num, stm.clone());
        Ok(stm)
    }

    /// Object `num` (`Null` if it does not exist).
    pub fn get(&mut self, num: u32) -> Result<Obj> {
        if let Some(o) = self.cache.get(&num) {
            return Ok(o.clone());
        }
        if self.loading.contains(&num) || self.loading.len() > MAX_REF_CHAIN {
            return Ok(Obj::Null);
        }
        let Some(&entry) = self.xref.get(&num) else { return Ok(Obj::Null) };
        self.loading.push(num);
        let r = self.load(num, entry);
        self.loading.pop();
        let obj = match r {
            Ok(o) => o,
            // Limits (decompression budget) are never swallowed.
            Err(e @ Error::Invalid(_)) => return Err(e),
            Err(_) => {
                // Offsets of damaged files are often wrong: rebuild once and retry.
                if !self.reconstructed && matches!(entry, Entry::Offset(_)) {
                    self.reconstruct();
                    if let Some(&e2) = self.xref.get(&num)
                        && e2 != entry
                    {
                        self.loading.push(num);
                        let r = self.load(num, e2);
                        self.loading.pop();
                        match r {
                            Err(e @ Error::Invalid(_)) => return Err(e),
                            r => r.unwrap_or(Obj::Null),
                        }
                    } else {
                        Obj::Null
                    }
                } else {
                    Obj::Null
                }
            }
        };
        self.cache.insert(num, obj.clone());
        Ok(obj)
    }

    fn load(&mut self, num: u32, entry: Entry) -> Result<Obj> {
        match entry {
            Entry::Free => Ok(Obj::Null),
            Entry::Offset(off) => {
                if off >= self.data.len() {
                    return Err(Error::Parse("object offset outside the file".into()));
                }
                let (n, obj) = self.parse_indirect(off)?;
                if n != num {
                    return Err(Error::Parse("object number mismatch".into()));
                }
                Ok(obj)
            }
            Entry::Compressed { stream, index } => {
                let stm = self.load_objstm(stream)?;
                let at = stm
                    .offsets
                    .get(index as usize)
                    .filter(|(n, _)| *n == num)
                    .or_else(|| stm.offsets.iter().find(|(n, _)| *n == num))
                    .map(|(_, at)| *at);
                match at {
                    Some(at) if at < stm.data.len() => Parser::new(&stm.data, at).object(),
                    _ => Ok(Obj::Null),
                }
            }
        }
    }

    /// Follow references.
    pub fn resolve(&mut self, obj: &Obj) -> Result<Obj> {
        let mut cur = obj.clone();
        for _ in 0..MAX_REF_CHAIN {
            match cur {
                Obj::Ref(n, _) => cur = self.get(n)?,
                other => return Ok(other),
            }
        }
        Ok(Obj::Null)
    }

    /// Resolved value of `key` in `d` (`Null` if missing).
    pub fn get_key(&mut self, d: &Dict, key: &[u8]) -> Result<Obj> {
        match d.get(key) {
            Some(o) => self.resolve(o),
            None => Ok(Obj::Null),
        }
    }

    /// Resolved dictionary under `key` (empty if missing or not a dictionary).
    pub fn get_dict(&mut self, d: &Dict, key: &[u8]) -> Result<Dict> {
        Ok(self.get_key(d, key)?.as_dict().cloned().unwrap_or_default())
    }

    /// Decoded data of a stream object.
    pub fn stream_data(&mut self, obj: &Obj) -> Result<Vec<u8>> {
        let Obj::Stream(d, range) = obj else { return Ok(Vec::new()) };
        let raw = self.data.get(range.clone()).unwrap_or(&[]).to_vec();
        let names = match self.get_key(d, b"Filter")? {
            Obj::Name(n) => vec![n],
            Obj::Array(a) => {
                let mut v = Vec::new();
                for o in a.iter().take(8) {
                    if let Obj::Name(n) = self.resolve(o)? {
                        v.push(n);
                    }
                }
                v
            }
            _ => Vec::new(),
        };
        let params: Vec<Option<Dict>> = match self.get_key(d, b"DecodeParms")? {
            Obj::Dict(p) => vec![Some(p)],
            Obj::Array(a) => {
                let mut v = Vec::new();
                for o in a.iter().take(8) {
                    v.push(self.resolve(o)?.as_dict().cloned());
                }
                v
            }
            _ => Vec::new(),
        };
        let filters: Vec<Filter> = names
            .into_iter()
            .enumerate()
            .map(|(i, name)| Filter { name, params: params.get(i).cloned().flatten() })
            .collect();
        let limit = self.budget.min(MAX_STREAM_BYTES);
        let out = filter::decode(raw, &filters, limit)?;
        self.budget = self.budget.saturating_sub(out.len());
        Ok(out)
    }

    // ----- pages --------------------------------------------------------------------------

    fn catalog(&mut self) -> Result<Dict> {
        let root = self.trailer.get(b"Root").cloned().unwrap_or(Obj::Null);
        match self.resolve(&root)? {
            Obj::Dict(d) if d.get(b"Pages").is_some() => Ok(d),
            _ => Err(Error::Parse("the PDF has no document catalog".into())),
        }
    }

    /// Optional content groups that are off in the default configuration.
    pub fn hidden_layers(&mut self) -> Result<HashSet<u32>> {
        let cat = self.catalog()?;
        let props = self.get_dict(&cat, b"OCProperties")?;
        let d = self.get_dict(&props, b"D")?;
        let mut out = HashSet::new();
        if let Obj::Array(off) = self.get_key(&d, b"OFF")? {
            for o in off {
                if let Obj::Ref(n, _) = o {
                    out.insert(n);
                }
            }
        }
        Ok(out)
    }

    /// The first page with inherited attributes and its decoded content.
    pub fn first_page(&mut self) -> Result<Page> {
        let cat = self.catalog()?;
        let root = cat.get(b"Pages").cloned().unwrap_or(Obj::Null);
        let mut visited = HashSet::new();
        let inherited = Dict::default();
        let page = self
            .find_page(&root, &inherited, 0, &mut visited)?
            .ok_or_else(|| Error::Invalid("the PDF has no pages".into()))?;
        let rect = |o: Obj| -> Option<[f64; 4]> {
            let a = o.as_array()?;
            if a.len() < 4 {
                return None;
            }
            let v: Vec<f64> = a.iter().take(4).filter_map(|x| x.as_f64()).collect();
            (v.len() == 4).then(|| [v[0].min(v[2]), v[1].min(v[3]), v[0].max(v[2]), v[1].max(v[3])])
        };
        let media = rect(self.get_key(&page, b"MediaBox")?).unwrap_or([0.0, 0.0, 612.0, 792.0]);
        let area = match rect(self.get_key(&page, b"CropBox")?) {
            Some(c) => {
                let a = [c[0].max(media[0]), c[1].max(media[1]), c[2].min(media[2]), c[3].min(media[3])];
                if a[2] > a[0] && a[3] > a[1] { a } else { media }
            }
            None => media,
        };
        let rotate = self.get_key(&page, b"Rotate")?.as_i64().unwrap_or(0).rem_euclid(360) / 90 * 90;
        let user_unit =
            self.get_key(&page, b"UserUnit")?.as_f64().filter(|u| *u > 0.0 && *u < 1e4).unwrap_or(1.0);
        let resources = self.get_dict(&page, b"Resources")?;
        let mut contents = Vec::new();
        let streams = match self.get_key(&page, b"Contents")? {
            Obj::Array(a) => a,
            other => vec![other],
        };
        for s in streams.iter().take(10_000) {
            let s = self.resolve(s)?;
            let data = self.stream_data(&s)?;
            contents.extend_from_slice(&data);
            contents.push(b'\n');
        }
        Ok(Page { resources, area, rotate, user_unit, contents })
    }

    fn find_page(
        &mut self,
        node: &Obj,
        inherited: &Dict,
        depth: usize,
        visited: &mut HashSet<u32>,
    ) -> Result<Option<Dict>> {
        if depth > MAX_PAGE_DEPTH {
            return Ok(None);
        }
        if let Obj::Ref(n, _) = node
            && !visited.insert(*n)
        {
            return Ok(None);
        }
        let Some(d) = self.resolve(node)?.as_dict().cloned() else { return Ok(None) };
        // Inheritable attributes (ISO 32000-1 §7.7.3.4).
        let mut inh = inherited.clone();
        for key in [&b"Resources"[..], b"MediaBox", b"CropBox", b"Rotate"] {
            if let Some(v) = d.get(key) {
                inh.0.retain(|(k, _)| k != key);
                inh.0.push((key.to_vec(), v.clone()));
            }
        }
        let kids = self.get_key(&d, b"Kids")?;
        let is_pages = d.get(b"Type").and_then(|t| t.as_name()) == Some(b"Pages");
        match kids {
            Obj::Array(kids) if is_pages || d.get(b"Contents").is_none() => {
                for k in kids.iter().take(1_000_000) {
                    if let Some(p) = self.find_page(k, &inh, depth + 1, visited)? {
                        return Ok(Some(p));
                    }
                }
                Ok(None)
            }
            _ if is_pages => Ok(None),
            _ => {
                let mut page = d;
                for (k, v) in inh.0 {
                    if page.get(&k).is_none() {
                        page.0.push((k, v));
                    }
                }
                Ok(Some(page))
            }
        }
    }
}

/// `n g` immediately before the `obj` keyword at `at`: `(n, start of n)`.
fn object_header_before(data: &[u8], at: usize) -> Option<(u32, usize)> {
    let mut i = at;
    let skip_ws = |i: &mut usize| {
        while *i > 0 && is_white(data[*i - 1]) {
            *i -= 1;
        }
    };
    let digits = |i: &mut usize| {
        let end = *i;
        while *i > 0 && data[*i - 1].is_ascii_digit() && end - *i < 10 {
            *i -= 1;
        }
        (*i < end)
            .then(|| std::str::from_utf8(&data[*i..end]).ok().and_then(|s| s.parse::<u64>().ok()))
            .flatten()
    };
    let before = i;
    skip_ws(&mut i);
    if i == before {
        return None;
    }
    digits(&mut i)?;
    let before = i;
    skip_ws(&mut i);
    if i == before {
        return None;
    }
    let num = digits(&mut i)?;
    if i > 0 && !is_white(data[i - 1]) && !super::parse::is_delim(data[i - 1]) {
        return None;
    }
    Some((u32::try_from(num).ok()?, i))
}

fn followed_by_endstream(data: &[u8], at: usize) -> bool {
    let mut i = at;
    while i < data.len() && is_white(data[i]) {
        i += 1;
    }
    data[i.min(data.len())..].starts_with(b"endstream")
}

pub(crate) fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || hay.len() < needle.len() {
        return None;
    }
    let first = needle[0];
    let mut i = 0;
    while i + needle.len() <= hay.len() {
        i += hay[i..hay.len() - needle.len() + 1].iter().position(|&c| c == first)?;
        if &hay[i..i + needle.len()] == needle {
            return Some(i);
        }
        i += 1;
    }
    None
}

fn rfind(hay: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || hay.len() < needle.len() {
        return None;
    }
    (0..=hay.len() - needle.len()).rev().find(|&i| &hay[i..i + needle.len()] == needle)
}
