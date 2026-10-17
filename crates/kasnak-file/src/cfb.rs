//! A small, read-only reader for OLE2 Compound File Binary files (CFB, public spec
//! [MS-CFB]): header, DIFAT/FAT, directory, mini FAT and mini stream.
//!
//! Written for untrusted input: every offset is bounds-checked, a sector chain that visits a
//! sector twice is an error (so loops end), and stream sizes are capped by the caller. Only
//! what Kasnak needs is implemented (finding and reading streams).

use kasnak_core::{Error, Result};

/// The 8-byte CFB signature.
pub(crate) const SIGNATURE: [u8; 8] = [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1];

const ENDOFCHAIN: u32 = 0xFFFF_FFFE;
#[cfg(test)]
const FREESECT: u32 = 0xFFFF_FFFF;
const MAXREGSECT: u32 = 0xFFFF_FFFA;
const NOSTREAM: u32 = 0xFFFF_FFFF;
const HEADER_LEN: usize = 512;
const DIR_ENTRY_LEN: usize = 128;
/// Maximum number of directory entries read.
const MAX_DIR_ENTRIES: usize = 65_536;

fn bad(msg: &str) -> Error {
    Error::Parse(format!("corrupted compound file: {msg}"))
}

fn u16_at(b: &[u8], off: usize) -> Option<u16> {
    b.get(off..off.checked_add(2)?).map(|s| u16::from_le_bytes([s[0], s[1]]))
}

fn u32_at(b: &[u8], off: usize) -> Option<u32> {
    b.get(off..off.checked_add(4)?).map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

fn u64_at(b: &[u8], off: usize) -> Option<u64> {
    b.get(off..off.checked_add(8)?).map(|s| u64::from_le_bytes(s.try_into().expect("8 bytes")))
}

/// One directory entry.
#[derive(Debug, Clone)]
pub(crate) struct DirEntry {
    pub name: String,
    /// 1 = storage, 2 = stream, 5 = root.
    pub kind: u8,
    left: u32,
    right: u32,
    child: u32,
    start: u32,
    pub size: u64,
}

/// A parsed compound file (borrowing the bytes).
pub(crate) struct Cfb<'a> {
    bytes: &'a [u8],
    sector_size: usize,
    mini_sector_size: usize,
    mini_cutoff: u64,
    fat: Vec<u32>,
    minifat: Vec<u32>,
    dir: Vec<DirEntry>,
    /// The mini stream (root entry's data), read on first use.
    mini_stream: Option<Vec<u8>>,
}

impl<'a> Cfb<'a> {
    /// Parse header, FAT, directory and mini FAT.
    pub fn parse(bytes: &'a [u8]) -> Result<Cfb<'a>> {
        if bytes.len() < HEADER_LEN || bytes[..8] != SIGNATURE {
            return Err(Error::Parse("not a compound file (OLE2)".into()));
        }
        let h = &bytes[..HEADER_LEN];
        if u16_at(h, 28) != Some(0xFFFE) {
            return Err(bad("byte order mark"));
        }
        let sector_shift = u16_at(h, 30).unwrap_or(0);
        let mini_shift = u16_at(h, 32).unwrap_or(0);
        if !(sector_shift == 9 || sector_shift == 12) || mini_shift != 6 {
            return Err(bad("unsupported sector size"));
        }
        let sector_size = 1usize << sector_shift;
        let mini_sector_size = 1usize << mini_shift;
        let num_fat = u32_at(h, 44).unwrap_or(0) as usize;
        let first_dir = u32_at(h, 48).unwrap_or(ENDOFCHAIN);
        let mini_cutoff = u64::from(u32_at(h, 56).unwrap_or(4096));
        let first_minifat = u32_at(h, 60).unwrap_or(ENDOFCHAIN);
        let first_difat = u32_at(h, 68).unwrap_or(ENDOFCHAIN);
        let num_difat = u32_at(h, 72).unwrap_or(0) as usize;

        let mut cfb = Cfb {
            bytes,
            sector_size,
            mini_sector_size,
            mini_cutoff,
            fat: Vec::new(),
            minifat: Vec::new(),
            dir: Vec::new(),
            mini_stream: None,
        };
        let sectors = cfb.sector_count();

        // DIFAT: 109 entries in the header, then a chain of DIFAT sectors.
        let mut fat_sectors: Vec<u32> = (0..109).filter_map(|i| u32_at(h, 76 + 4 * i)).collect();
        let per_difat = sector_size / 4 - 1;
        let mut next = first_difat;
        let mut seen = 0usize;
        while next <= MAXREGSECT && seen < num_difat.min(sectors) {
            let s = cfb.sector(next).ok_or_else(|| bad("DIFAT sector out of range"))?;
            fat_sectors.extend((0..per_difat).filter_map(|i| u32_at(s, 4 * i)));
            next = u32_at(s, 4 * per_difat).unwrap_or(ENDOFCHAIN);
            seen += 1;
        }
        fat_sectors.retain(|&s| s <= MAXREGSECT);
        fat_sectors.truncate(num_fat.min(sectors));
        if fat_sectors.is_empty() {
            return Err(bad("no FAT"));
        }
        for &fs in &fat_sectors {
            let s = cfb.sector(fs).ok_or_else(|| bad("FAT sector out of range"))?;
            cfb.fat.extend((0..sector_size / 4).filter_map(|i| u32_at(s, 4 * i)));
        }

        // Directory.
        let dir_bytes = cfb.read_chain(first_dir, None)?;
        for chunk in dir_bytes.as_chunks::<DIR_ENTRY_LEN>().0.iter().take(MAX_DIR_ENTRIES) {
            let name_len = (u16_at(chunk, 64).unwrap_or(0) as usize).min(64);
            let units: Vec<u16> =
                (0..name_len / 2).filter_map(|i| u16_at(chunk, 2 * i)).take_while(|&c| c != 0).collect();
            let size = u64_at(chunk, 120).unwrap_or(0);
            cfb.dir.push(DirEntry {
                name: String::from_utf16_lossy(&units),
                kind: chunk[66],
                left: u32_at(chunk, 68).unwrap_or(NOSTREAM),
                right: u32_at(chunk, 72).unwrap_or(NOSTREAM),
                child: u32_at(chunk, 76).unwrap_or(NOSTREAM),
                start: u32_at(chunk, 116).unwrap_or(ENDOFCHAIN),
                // Version 3 files only use the low 32 bits.
                size: if sector_shift == 9 { size & 0xFFFF_FFFF } else { size },
            });
        }
        if cfb.dir.first().is_none_or(|r| r.kind != 5) {
            return Err(bad("missing root entry"));
        }

        // Mini FAT.
        if first_minifat <= MAXREGSECT {
            let mf = cfb.read_chain(first_minifat, None)?;
            cfb.minifat = (0..mf.len() / 4).filter_map(|i| u32_at(&mf, 4 * i)).collect();
        }
        Ok(cfb)
    }

    /// Number of (possibly partial) sectors after the header.
    fn sector_count(&self) -> usize {
        self.bytes.len().saturating_sub(self.sector_size).div_ceil(self.sector_size)
    }

    fn sector(&self, n: u32) -> Option<&'a [u8]> {
        let start = (n as usize).checked_add(1)?.checked_mul(self.sector_size)?;
        let end = start.checked_add(self.sector_size)?.min(self.bytes.len());
        // A truncated last sector is accepted; stream sizes are checked by the caller.
        (start < end).then(|| &self.bytes[start..end])
    }

    /// Read a regular-FAT chain, stopping after `limit` bytes if given.
    fn read_chain(&self, start: u32, limit: Option<u64>) -> Result<Vec<u8>> {
        let mut out = Vec::new();
        let mut cur = start;
        let mut visited = vec![false; self.sector_count()];
        while cur <= MAXREGSECT {
            if limit.is_some_and(|l| out.len() as u64 >= l) {
                break;
            }
            match visited.get_mut(cur as usize) {
                Some(v) if !*v => *v = true,
                Some(_) => return Err(bad("sector chain loops")),
                None => return Err(bad("sector out of range")),
            }
            let s = self.sector(cur).ok_or_else(|| bad("sector out of range"))?;
            out.extend_from_slice(s);
            cur = *self.fat.get(cur as usize).ok_or_else(|| bad("FAT index out of range"))?;
        }
        if let Some(l) = limit {
            out.truncate(l as usize);
        }
        Ok(out)
    }

    fn read_mini_chain(&mut self, start: u32, size: u64) -> Result<Vec<u8>> {
        if self.mini_stream.is_none() {
            let root = &self.dir[0];
            let data = self.read_chain(root.start, Some(root.size))?;
            self.mini_stream = Some(data);
        }
        let mini = self.mini_stream.as_deref().unwrap_or(&[]);
        let mut out = Vec::new();
        let mut cur = start;
        let mut visited = vec![false; self.minifat.len()];
        while cur <= MAXREGSECT && (out.len() as u64) < size {
            match visited.get_mut(cur as usize) {
                Some(v) if !*v => *v = true,
                Some(_) => return Err(bad("mini sector chain loops")),
                None => return Err(bad("mini FAT index out of range")),
            }
            let off = (cur as usize).checked_mul(self.mini_sector_size).ok_or_else(|| bad("mini sector"))?;
            let end = off.saturating_add(self.mini_sector_size).min(mini.len());
            if off >= end {
                return Err(bad("mini sector out of range"));
            }
            out.extend_from_slice(&mini[off..end]);
            cur = self.minifat[cur as usize];
        }
        out.truncate(size as usize);
        Ok(out)
    }

    /// Find a stream by name (case-insensitive): first among the root's children, then
    /// anywhere in the directory.
    pub fn find(&self, name: &str) -> Option<usize> {
        let eq = |e: &DirEntry| e.kind == 2 && e.name.eq_ignore_ascii_case(name);
        self.root_children().into_iter().find(|&i| eq(&self.dir[i])).or_else(|| self.dir.iter().position(eq))
    }

    /// Indices of the root storage's direct children (walks the sibling tree, loop-safe).
    fn root_children(&self) -> Vec<usize> {
        let mut out = Vec::new();
        let mut visited = vec![false; self.dir.len()];
        let mut stack = vec![self.dir[0].child];
        while let Some(id) = stack.pop() {
            let i = id as usize;
            if id == NOSTREAM || i >= self.dir.len() || visited[i] {
                continue;
            }
            visited[i] = true;
            out.push(i);
            stack.push(self.dir[i].left);
            stack.push(self.dir[i].right);
        }
        out
    }

    /// Read the stream at directory index `i` (streams larger than `max_bytes` are an
    /// error).
    pub fn read_stream(&mut self, i: usize, max_bytes: u64) -> Result<Vec<u8>> {
        let e = self.dir.get(i).ok_or_else(|| bad("no such stream"))?.clone();
        if e.size > max_bytes {
            return Err(Error::Invalid(format!("stream {} is too large ({} bytes)", e.name, e.size)));
        }
        let data = if e.size < self.mini_cutoff {
            self.read_mini_chain(e.start, e.size)?
        } else {
            self.read_chain(e.start, Some(e.size))?
        };
        if (data.len() as u64) < e.size {
            return Err(bad("stream shorter than its size"));
        }
        Ok(data)
    }

    /// Names of all streams (for diagnostics).
    #[cfg(test)]
    pub fn stream_names(&self) -> Vec<String> {
        self.dir.iter().filter(|e| e.kind == 2).map(|e| e.name.clone()).collect()
    }
}

/// Builds small compound files for tests (version 3, 512-byte sectors).
#[cfg(test)]
pub(crate) mod build {
    use super::{ENDOFCHAIN, FREESECT, SIGNATURE};

    const SS: usize = 512;

    /// Append `data` as a chain of sectors; returns its first sector.
    fn alloc(data: &[u8], sectors: &mut Vec<Vec<u8>>, fat: &mut Vec<u32>) -> u32 {
        if data.is_empty() {
            return ENDOFCHAIN;
        }
        let first = sectors.len() as u32;
        let chunks: Vec<&[u8]> = data.chunks(SS).collect();
        for (k, c) in chunks.iter().enumerate() {
            let mut s = c.to_vec();
            s.resize(SS, 0);
            sectors.push(s);
            fat.push(if k + 1 == chunks.len() { ENDOFCHAIN } else { first + k as u32 + 1 });
        }
        first
    }

    fn dir_entry(name: &str, kind: u8, right: u32, child: u32, start: u32, size: u64) -> Vec<u8> {
        let mut e = vec![0u8; 128];
        let units: Vec<u16> = name.encode_utf16().take(31).chain(std::iter::once(0)).collect();
        for (i, u) in units.iter().enumerate() {
            e[2 * i..2 * i + 2].copy_from_slice(&u.to_le_bytes());
        }
        e[64..66].copy_from_slice(&((units.len() * 2) as u16).to_le_bytes());
        e[66] = kind;
        e[67] = 1;
        e[68..72].copy_from_slice(&u32::MAX.to_le_bytes());
        e[72..76].copy_from_slice(&right.to_le_bytes());
        e[76..80].copy_from_slice(&child.to_le_bytes());
        e[116..120].copy_from_slice(&start.to_le_bytes());
        e[120..128].copy_from_slice(&size.to_le_bytes());
        e
    }

    /// A compound file with the streams `(name, data)` under the root. Streams below 4096
    /// bytes go to the mini stream.
    pub fn compound_file(streams: &[(&str, &[u8])]) -> Vec<u8> {
        let mut sectors: Vec<Vec<u8>> = Vec::new();
        let mut fat: Vec<u32> = Vec::new();
        let mut mini = Vec::new();
        let mut minifat: Vec<u32> = Vec::new();
        let mut entries = Vec::new(); // (name, start, size)
        for (name, data) in streams {
            if data.is_empty() {
                entries.push((name.to_string(), ENDOFCHAIN, 0u64));
            } else if data.len() < 4096 {
                let first = (mini.len() / 64) as u32;
                let n = data.len().div_ceil(64);
                for k in 0..n {
                    minifat.push(if k + 1 == n { ENDOFCHAIN } else { first + k as u32 + 1 });
                }
                mini.extend_from_slice(data);
                mini.resize((first as usize + n) * 64, 0);
                entries.push((name.to_string(), first, data.len() as u64));
            } else {
                let start = alloc(data, &mut sectors, &mut fat);
                entries.push((name.to_string(), start, data.len() as u64));
            }
        }
        let mini_start = alloc(&mini, &mut sectors, &mut fat);
        let minifat_bytes: Vec<u8> = minifat.iter().flat_map(|v| v.to_le_bytes()).collect();
        let minifat_start = alloc(&minifat_bytes, &mut sectors, &mut fat);

        // Directory: root + streams as a right-leaning sibling chain.
        let n = entries.len() as u32;
        let child = if n > 0 { 1 } else { u32::MAX };
        let mut dir = dir_entry("Root Entry", 5, u32::MAX, child, mini_start, mini.len() as u64);
        for (k, (name, start, size)) in entries.iter().enumerate() {
            let right = if (k as u32) + 1 < n { k as u32 + 2 } else { u32::MAX };
            dir.extend(dir_entry(name, 2, right, u32::MAX, *start, *size));
        }
        let dir_start = alloc(&dir, &mut sectors, &mut fat);

        // FAT sectors: enough to cover every sector including themselves.
        let mut fat_count = 1;
        while sectors.len() + fat_count > fat_count * (SS / 4) {
            fat_count += 1;
        }
        let first_fat = sectors.len() as u32;
        fat.extend(std::iter::repeat_n(0xFFFF_FFFD, fat_count));
        fat.resize(fat_count * SS / 4, FREESECT);
        for k in 0..fat_count {
            sectors.push(fat[k * SS / 4..(k + 1) * SS / 4].iter().flat_map(|v| v.to_le_bytes()).collect());
        }

        let mut h = vec![0u8; 512];
        h[..8].copy_from_slice(&SIGNATURE);
        h[24..26].copy_from_slice(&0x3Eu16.to_le_bytes());
        h[26..28].copy_from_slice(&3u16.to_le_bytes());
        h[28..30].copy_from_slice(&0xFFFEu16.to_le_bytes());
        h[30..32].copy_from_slice(&9u16.to_le_bytes());
        h[32..34].copy_from_slice(&6u16.to_le_bytes());
        h[44..48].copy_from_slice(&(fat_count as u32).to_le_bytes());
        h[48..52].copy_from_slice(&dir_start.to_le_bytes());
        h[56..60].copy_from_slice(&4096u32.to_le_bytes());
        h[60..64].copy_from_slice(&minifat_start.to_le_bytes());
        h[64..68].copy_from_slice(&(minifat_bytes.len().div_ceil(SS) as u32).to_le_bytes());
        h[68..72].copy_from_slice(&ENDOFCHAIN.to_le_bytes());
        for i in 0..109 {
            let v = if i < fat_count { first_fat + i as u32 } else { FREESECT };
            h[76 + 4 * i..80 + 4 * i].copy_from_slice(&v.to_le_bytes());
        }
        let mut out = h;
        for s in sectors {
            out.extend(s);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_mini_and_regular_streams() {
        let small = b"hello mini stream".to_vec();
        let big: Vec<u8> = (0..10_000u32).map(|i| (i % 251) as u8).collect();
        let file = build::compound_file(&[("Small", &small), ("Big", &big), ("Empty", b"")]);
        let mut c = Cfb::parse(&file).unwrap();
        assert_eq!(c.stream_names(), vec!["Small", "Big", "Empty"]);
        let i = c.find("small").unwrap();
        assert_eq!(c.read_stream(i, 1 << 20).unwrap(), small);
        let i = c.find("Big").unwrap();
        assert_eq!(c.read_stream(i, 1 << 20).unwrap(), big);
        assert!(c.read_stream(i, 100).is_err(), "size limit");
        let i = c.find("Empty").unwrap();
        assert!(c.read_stream(i, 10).unwrap().is_empty());
        assert!(c.find("Missing").is_none());
    }

    #[test]
    fn hostile_files_do_not_panic() {
        assert!(Cfb::parse(b"").is_err());
        assert!(Cfb::parse(&SIGNATURE).is_err());
        let big: Vec<u8> = vec![7; 5000];
        let file = build::compound_file(&[("A", b"abc"), ("B", &big)]);
        for len in (0..file.len()).step_by(37) {
            if let Ok(mut c) = Cfb::parse(&file[..len]) {
                for i in 0..4 {
                    let _ = c.read_stream(i, 1 << 20);
                }
            }
        }
        let mut state: u64 = 0x9E37_79B9_7F4A_7C15;
        for _ in 0..3000 {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            let mut copy = file.clone();
            let pos = (state % copy.len() as u64) as usize;
            copy[pos] = (state >> 32) as u8;
            if let Ok(mut c) = Cfb::parse(&copy) {
                for i in 0..4 {
                    let _ = c.read_stream(i, 1 << 20);
                }
                let _ = c.find("B");
            }
        }
    }

    #[test]
    fn fat_loops_are_detected() {
        let big: Vec<u8> = vec![1; 5000];
        let mut file = build::compound_file(&[("Big", &big)]);
        // Make the stream's second sector point back to its first.
        let fat_sector = u32_at(&file, 76).unwrap() as usize;
        let fat_off = (fat_sector + 1) * 512;
        file[fat_off + 4..fat_off + 8].copy_from_slice(&0u32.to_le_bytes());
        let mut c = Cfb::parse(&file).unwrap();
        let i = c.find("Big").unwrap();
        assert!(c.read_stream(i, 1 << 20).is_err());
    }
}
