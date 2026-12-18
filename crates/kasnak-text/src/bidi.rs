//! Right-to-left text (D-117): the order in which the parts of one line are drawn.
//!
//! A line is one paragraph of the Unicode Bidirectional Algorithm (UAX #9) without explicit
//! embeddings: its direction is that of its first strong letter, weak types (numbers and their
//! signs) and neutrals (spaces, punctuation) are resolved by rules W1–W7, N0–N2 (bracket pairs
//! `()`, `[]`, `{}`), levels by I1–I2, and the runs are reordered by L1–L2. Each run is then shaped on
//! its own in its direction (`rustybuzz` mirrors brackets in right-to-left runs).
//!
//! shortcut: no explicit embeddings (LRE, RLO, LRI… are ignored, LRM / RLM / ALM work) and only the
//! three ASCII bracket pairs; upgrade to the full algorithm if users report wrong orders around them.

use std::ops::Range;

/// Bidirectional character types (UAX #9, table 4) this module tells apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Class {
    L,
    R,
    Al,
    En,
    Es,
    Et,
    An,
    Cs,
    Nsm,
    Bn,
    S,
    Ws,
    On,
}

fn in_ranges(c: u32, ranges: &[(u32, u32)]) -> bool {
    ranges.iter().any(|&(a, b)| (a..=b).contains(&c))
}

/// Combining marks of the scripts Kasnak sews (general category Mn / Me).
const MARKS: &[(u32, u32)] = &[
    (0x0300, 0x036F),
    (0x0483, 0x0489),
    (0x0591, 0x05BD),
    (0x05BF, 0x05BF),
    (0x05C1, 0x05C2),
    (0x05C4, 0x05C5),
    (0x05C7, 0x05C7),
    (0x0610, 0x061A),
    (0x064B, 0x065F),
    (0x0670, 0x0670),
    (0x06D6, 0x06DC),
    (0x06DF, 0x06E4),
    (0x06E7, 0x06E8),
    (0x06EA, 0x06ED),
    (0x08D3, 0x08E1),
    (0x08E3, 0x08FF),
    (0x0900, 0x0902),
    (0x093A, 0x093A),
    (0x093C, 0x093C),
    (0x0941, 0x0948),
    (0x094D, 0x094D),
    (0x0951, 0x0957),
    (0x0962, 0x0963),
    (0x0E31, 0x0E31),
    (0x0E34, 0x0E3A),
    (0x0E47, 0x0E4E),
    (0x1AB0, 0x1AFF),
    (0x1DC0, 0x1DFF),
    (0x20D0, 0x20FF),
    (0xFB1E, 0xFB1E),
    (0xFE00, 0xFE0F),
    (0xFE20, 0xFE2F),
];

fn class(ch: char) -> Class {
    let c = ch as u32;
    match c {
        0x0030..=0x0039 | 0x00B2 | 0x00B3 | 0x00B9 | 0x06F0..=0x06F9 | 0x2070..=0x2079 | 0x2080..=0x2089 => {
            return Class::En;
        }
        0x0600..=0x0605 | 0x0660..=0x0669 | 0x066B | 0x066C | 0x06DD | 0x08E2 => return Class::An,
        0x002B | 0x002D | 0x207A | 0x207B | 0x208A | 0x208B | 0x2212 | 0xFB29 => return Class::Es,
        0x0023..=0x0025 | 0x00A2..=0x00A5 | 0x00B0 | 0x00B1 | 0x0609 | 0x060A | 0x066A | 0x2030..=0x2034 => {
            return Class::Et;
        }
        0x20A0..=0x20CF => return Class::Et,
        0x002C | 0x002E | 0x002F | 0x003A | 0x00A0 | 0x060C | 0x202F | 0x2044 => return Class::Cs,
        0x0009 | 0x000B | 0x001F => return Class::S,
        0x000C | 0x0020 | 0x1680 | 0x2000..=0x200A | 0x2028 | 0x205F | 0x3000 => return Class::Ws,
        0x200E => return Class::L,
        0x200F => return Class::R,
        0x061C => return Class::Al,
        0x00AD | 0x200B..=0x200D | 0x202A..=0x202E | 0x2060..=0x2069 | 0xFEFF => return Class::Bn,
        _ => {}
    }
    if ch.is_control() {
        return Class::Bn;
    }
    if in_ranges(c, MARKS) {
        return Class::Nsm;
    }
    if (0x0590..=0x05FF).contains(&c) || (0x07C0..=0x085F).contains(&c) || (0xFB1D..=0xFB4F).contains(&c) {
        return Class::R;
    }
    if (0x0600..=0x07BF).contains(&c)
        || (0x0860..=0x08FF).contains(&c)
        || (0xFB50..=0xFDFF).contains(&c)
        || (0xFE70..=0xFEFC).contains(&c)
    {
        return Class::Al;
    }
    if ch.is_whitespace() {
        return Class::Ws;
    }
    if ch.is_alphanumeric() {
        return Class::L;
    }
    Class::On
}

/// The runs of one line (character ranges, `true` = right to left) in drawing order, left to right.
pub(crate) fn visual_runs(line: &[char]) -> Vec<(Range<usize>, bool)> {
    let n = line.len();
    if n == 0 {
        return Vec::new();
    }
    let mut t: Vec<Class> = line.iter().map(|&c| class(c)).collect();
    let para: u8 = u8::from(
        t.iter().find(|c| matches!(c, Class::L | Class::R | Class::Al)).is_some_and(|&c| c != Class::L),
    );
    let e = if para == 1 { Class::R } else { Class::L };
    // X9: boundary neutrals take no part; they get the level of the character before them.
    let idx: Vec<usize> = (0..n).filter(|&i| t[i] != Class::Bn).collect();
    // W1: marks take the type of the character before them.
    let mut prev = e;
    for &i in &idx {
        if t[i] == Class::Nsm {
            t[i] = prev;
        }
        prev = t[i];
    }
    // W2, W3: European numbers after Arabic letters are Arabic numbers; AL is R.
    let mut strong = e;
    for &i in &idx {
        match t[i] {
            Class::En if strong == Class::Al => t[i] = Class::An,
            c @ (Class::L | Class::R | Class::Al) => strong = c,
            _ => {}
        }
    }
    for &i in &idx {
        if t[i] == Class::Al {
            t[i] = Class::R;
        }
    }
    // W4: one separator between two numbers of the same kind joins them.
    for k in 1..idx.len().saturating_sub(1) {
        let (a, b, c) = (t[idx[k - 1]], t[idx[k]], t[idx[k + 1]]);
        if a == Class::En && c == Class::En && matches!(b, Class::Es | Class::Cs) {
            t[idx[k]] = Class::En;
        } else if a == Class::An && c == Class::An && b == Class::Cs {
            t[idx[k]] = Class::An;
        }
    }
    // W5: terminators next to European numbers are numbers.
    let mut k = 0;
    while k < idx.len() {
        if t[idx[k]] != Class::Et {
            k += 1;
            continue;
        }
        let start = k;
        while k < idx.len() && t[idx[k]] == Class::Et {
            k += 1;
        }
        let before = start > 0 && t[idx[start - 1]] == Class::En;
        let after = k < idx.len() && t[idx[k]] == Class::En;
        if before || after {
            for &i in &idx[start..k] {
                t[i] = Class::En;
            }
        }
    }
    // W6: other separators and terminators are neutral.
    for &i in &idx {
        if matches!(t[i], Class::Es | Class::Et | Class::Cs) {
            t[i] = Class::On;
        }
    }
    // W7: European numbers after left-to-right letters are left to right.
    let mut strong = e;
    for &i in &idx {
        match t[i] {
            Class::En if strong == Class::L => t[i] = Class::L,
            c @ (Class::L | Class::R) => strong = c,
            _ => {}
        }
    }
    let dir = |c: Class| match c {
        Class::L => Some(Class::L),
        Class::R | Class::En | Class::An => Some(Class::R),
        _ => None,
    };
    // N0: a bracket pair takes the paragraph's direction when it holds such a letter; else the other
    // direction when it holds one and the text before it runs that way too.
    let mut open: Vec<(char, usize)> = Vec::new();
    let mut pairs: Vec<(usize, usize)> = Vec::new();
    for (k, &i) in idx.iter().enumerate() {
        if t[i] != Class::On {
            continue;
        }
        match line[i] {
            '(' => open.push((')', k)),
            '[' => open.push((']', k)),
            '{' => open.push(('}', k)),
            c @ (')' | ']' | '}') => {
                if let Some(at) = open.iter().rposition(|o| o.0 == c) {
                    pairs.push((open[at].1, k));
                    open.truncate(at);
                }
            }
            _ => {}
        }
    }
    pairs.sort_unstable();
    for (o, c) in pairs {
        let inside: Vec<Class> = idx[o + 1..c].iter().filter_map(|&i| dir(t[i])).collect();
        let to = if inside.contains(&e) {
            Some(e)
        } else if let Some(&other) = inside.first() {
            let before = idx[..o].iter().rev().find_map(|&i| dir(t[i])).unwrap_or(e);
            Some(if before == other { other } else { e })
        } else {
            None
        };
        if let Some(to) = to {
            t[idx[o]] = to;
            t[idx[c]] = to;
        }
    }
    // N1, N2: neutrals between letters of one direction take it, others the paragraph's.
    let mut k = 0;
    while k < idx.len() {
        if dir(t[idx[k]]).is_some() {
            k += 1;
            continue;
        }
        let start = k;
        while k < idx.len() && dir(t[idx[k]]).is_none() {
            k += 1;
        }
        let before = if start == 0 { e } else { dir(t[idx[start - 1]]).unwrap_or(e) };
        let after = if k == idx.len() { e } else { dir(t[idx[k]]).unwrap_or(e) };
        let to = if before == after { before } else { e };
        for &i in &idx[start..k] {
            t[i] = to;
        }
    }
    // I1, I2: levels.
    let mut level = vec![para; n];
    for &i in &idx {
        level[i] = match (para, t[i]) {
            (0, Class::R) => 1,
            (0, Class::An | Class::En) => 2,
            (1, Class::L | Class::En | Class::An) => 2,
            _ => para,
        };
    }
    // L1: separators, and spaces before them and at the end, take the paragraph level.
    let mut trailing = true;
    for i in (0..n).rev() {
        match class(line[i]) {
            Class::S => {
                level[i] = para;
                trailing = true;
            }
            Class::Ws | Class::Bn if trailing => level[i] = para,
            _ => trailing = false,
        }
    }
    // Boundary neutrals: the level of the character before them.
    for (i, &c) in line.iter().enumerate() {
        if class(c) == Class::Bn {
            level[i] = if i > 0 { level[i - 1] } else { para };
        }
    }
    // Runs of one level, then L2: reverse every sequence of runs at or above each odd level.
    let mut runs: Vec<(Range<usize>, u8)> = Vec::new();
    for (i, &lv) in level.iter().enumerate() {
        match runs.last_mut() {
            Some((r, l)) if *l == lv => r.end = i + 1,
            _ => runs.push((i..i + 1, lv)),
        }
    }
    let max = runs.iter().map(|r| r.1).max().unwrap_or(0);
    let lowest_odd = runs.iter().map(|r| r.1).filter(|l| l % 2 == 1).min().unwrap_or(max + 1);
    for lvl in (lowest_odd..=max).rev() {
        let mut k = 0;
        while k < runs.len() {
            if runs[k].1 < lvl {
                k += 1;
                continue;
            }
            let start = k;
            while k < runs.len() && runs[k].1 >= lvl {
                k += 1;
            }
            runs[start..k].reverse();
        }
    }
    runs.into_iter().map(|(r, l)| (r, l % 2 == 1)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The line as drawn left to right (right-to-left runs reversed).
    fn visual(s: &str) -> String {
        let chars: Vec<char> = s.chars().collect();
        visual_runs(&chars)
            .into_iter()
            .flat_map(|(r, rtl)| {
                let part: Vec<char> = chars[r].to_vec();
                if rtl { part.into_iter().rev().collect::<Vec<_>>() } else { part }
            })
            .collect()
    }

    #[test]
    fn left_to_right_text_is_one_run() {
        assert_eq!(visual_runs(&"Kasnak 2026!".chars().collect::<Vec<_>>()), vec![(0..12, false)]);
        assert!(visual_runs(&[]).is_empty());
    }

    #[test]
    fn right_to_left_text_is_reversed() {
        assert_eq!(visual("שלום"), "םולש");
        assert_eq!(visual_runs(&"شكرا".chars().collect::<Vec<_>>()), vec![(0..4, true)]);
        // Marks stay with their letter.
        assert_eq!(visual("שָׁלוֹם").chars().next(), Some('ם'));
    }

    #[test]
    fn numbers_and_latin_words_keep_their_order_inside_right_to_left_text() {
        assert_eq!(visual("שלום abc"), "abc םולש");
        // Bracket pairs (N0): "تطريز (Kasnak) app" reads "app (Kasnak) تطريز" (the shaper mirrors the brackets of
        // right-to-left runs, which this helper does not).
        assert_eq!(visual("تطريز (Kasnak) app"), "app )Kasnak( زيرطت");
        assert_eq!(visual("Ali (שלום) Veli"), "Ali (םולש) Veli");
        assert_eq!(visual("בשנת 2026 היה"), "היה 2026 תנשב");
        assert_eq!(visual("سورة 2:255"), "2:255 ةروس");
        assert_eq!(visual("عدد ١٢٣"), "١٢٣ ددع");
        assert_eq!(visual("ב 3.5% ג"), "ג 3.5% ב");
        // After Arabic letters, Western digits are Arabic numbers: the sign stays on the left (as UAX #9 says).
        assert_eq!(visual("ب 3.5% ج"), "ج %3.5 ب");
        // A paragraph that starts left to right keeps right-to-left words as words.
        assert_eq!(visual("Ali שלום Veli"), "Ali םולש Veli");
        assert_eq!(visual("Hi שלום 12"), "Hi 12 םולש");
        // Trailing spaces stay at the end of the line in its direction.
        assert_eq!(visual_runs(&"אב ".chars().collect::<Vec<_>>()), vec![(0..3, true)]);
    }

    #[test]
    fn marks_and_controls() {
        // A right-to-left mark makes a neutral line right to left.
        assert_eq!(visual_runs(&"\u{200F}12".chars().collect::<Vec<_>>()), vec![(1..3, false), (0..1, true)]);
    }
}
