//! Latin accented letters as base letter + combining mark (canonical decompositions of the
//! Latin-1 Supplement and Latin Extended-A letters, Unicode), used to
//! - compose a base letter + combining mark typed by the user into the precomposed glyph,
//! - kern accented letters like their base,
//! - build accented letters a font lacks from its own base and mark glyphs (converter).

/// Combining marks used below, with the spacing accent characters fonts often have instead.
pub(crate) const MARKS: &[(char, &[char])] = &[
    ('\u{0300}', &['`']),
    ('\u{0301}', &['\u{00B4}']),
    ('\u{0302}', &['\u{02C6}', '^']),
    ('\u{0303}', &['\u{02DC}', '~']),
    ('\u{0304}', &['\u{00AF}', '\u{02C9}']),
    ('\u{0306}', &['\u{02D8}']),
    ('\u{0307}', &['\u{02D9}']),
    ('\u{0308}', &['\u{00A8}']),
    ('\u{030A}', &['\u{02DA}', '\u{00B0}']),
    ('\u{030B}', &['\u{02DD}']),
    ('\u{030C}', &['\u{02C7}']),
    ('\u{0327}', &['\u{00B8}']),
    ('\u{0328}', &['\u{02DB}']),
];

/// True for marks drawn below the letter.
pub(crate) fn is_below(mark: char) -> bool {
    matches!(mark, '\u{0327}' | '\u{0328}')
}

/// `(letter, base, combining mark)`. Lowercase i / j under marks above use the dotless
/// forms (ı U+0131, ȷ U+0237).
pub(crate) const DECOMPOSITIONS: &[(char, char, char)] = &[
    ('À', 'A', '\u{0300}'),
    ('Á', 'A', '\u{0301}'),
    ('Â', 'A', '\u{0302}'),
    ('Ã', 'A', '\u{0303}'),
    ('Ä', 'A', '\u{0308}'),
    ('Å', 'A', '\u{030A}'),
    ('Ç', 'C', '\u{0327}'),
    ('È', 'E', '\u{0300}'),
    ('É', 'E', '\u{0301}'),
    ('Ê', 'E', '\u{0302}'),
    ('Ë', 'E', '\u{0308}'),
    ('Ì', 'I', '\u{0300}'),
    ('Í', 'I', '\u{0301}'),
    ('Î', 'I', '\u{0302}'),
    ('Ï', 'I', '\u{0308}'),
    ('Ñ', 'N', '\u{0303}'),
    ('Ò', 'O', '\u{0300}'),
    ('Ó', 'O', '\u{0301}'),
    ('Ô', 'O', '\u{0302}'),
    ('Õ', 'O', '\u{0303}'),
    ('Ö', 'O', '\u{0308}'),
    ('Ù', 'U', '\u{0300}'),
    ('Ú', 'U', '\u{0301}'),
    ('Û', 'U', '\u{0302}'),
    ('Ü', 'U', '\u{0308}'),
    ('Ý', 'Y', '\u{0301}'),
    ('à', 'a', '\u{0300}'),
    ('á', 'a', '\u{0301}'),
    ('â', 'a', '\u{0302}'),
    ('ã', 'a', '\u{0303}'),
    ('ä', 'a', '\u{0308}'),
    ('å', 'a', '\u{030A}'),
    ('ç', 'c', '\u{0327}'),
    ('è', 'e', '\u{0300}'),
    ('é', 'e', '\u{0301}'),
    ('ê', 'e', '\u{0302}'),
    ('ë', 'e', '\u{0308}'),
    ('ì', 'ı', '\u{0300}'),
    ('í', 'ı', '\u{0301}'),
    ('î', 'ı', '\u{0302}'),
    ('ï', 'ı', '\u{0308}'),
    ('ñ', 'n', '\u{0303}'),
    ('ò', 'o', '\u{0300}'),
    ('ó', 'o', '\u{0301}'),
    ('ô', 'o', '\u{0302}'),
    ('õ', 'o', '\u{0303}'),
    ('ö', 'o', '\u{0308}'),
    ('ù', 'u', '\u{0300}'),
    ('ú', 'u', '\u{0301}'),
    ('û', 'u', '\u{0302}'),
    ('ü', 'u', '\u{0308}'),
    ('ý', 'y', '\u{0301}'),
    ('ÿ', 'y', '\u{0308}'),
    ('Ā', 'A', '\u{0304}'),
    ('ā', 'a', '\u{0304}'),
    ('Ă', 'A', '\u{0306}'),
    ('ă', 'a', '\u{0306}'),
    ('Ą', 'A', '\u{0328}'),
    ('ą', 'a', '\u{0328}'),
    ('Ć', 'C', '\u{0301}'),
    ('ć', 'c', '\u{0301}'),
    ('Ĉ', 'C', '\u{0302}'),
    ('ĉ', 'c', '\u{0302}'),
    ('Ċ', 'C', '\u{0307}'),
    ('ċ', 'c', '\u{0307}'),
    ('Č', 'C', '\u{030C}'),
    ('č', 'c', '\u{030C}'),
    ('Ď', 'D', '\u{030C}'),
    ('Ē', 'E', '\u{0304}'),
    ('ē', 'e', '\u{0304}'),
    ('Ĕ', 'E', '\u{0306}'),
    ('ĕ', 'e', '\u{0306}'),
    ('Ė', 'E', '\u{0307}'),
    ('ė', 'e', '\u{0307}'),
    ('Ę', 'E', '\u{0328}'),
    ('ę', 'e', '\u{0328}'),
    ('Ě', 'E', '\u{030C}'),
    ('ě', 'e', '\u{030C}'),
    ('Ĝ', 'G', '\u{0302}'),
    ('ĝ', 'g', '\u{0302}'),
    ('Ğ', 'G', '\u{0306}'),
    ('ğ', 'g', '\u{0306}'),
    ('Ġ', 'G', '\u{0307}'),
    ('ġ', 'g', '\u{0307}'),
    ('Ģ', 'G', '\u{0327}'),
    ('Ĥ', 'H', '\u{0302}'),
    ('ĥ', 'h', '\u{0302}'),
    ('Ĩ', 'I', '\u{0303}'),
    ('ĩ', 'ı', '\u{0303}'),
    ('Ī', 'I', '\u{0304}'),
    ('ī', 'ı', '\u{0304}'),
    ('Ĭ', 'I', '\u{0306}'),
    ('ĭ', 'ı', '\u{0306}'),
    ('Į', 'I', '\u{0328}'),
    ('į', 'i', '\u{0328}'),
    ('İ', 'I', '\u{0307}'),
    ('Ĵ', 'J', '\u{0302}'),
    ('ĵ', 'ȷ', '\u{0302}'),
    ('Ķ', 'K', '\u{0327}'),
    ('ķ', 'k', '\u{0327}'),
    ('Ĺ', 'L', '\u{0301}'),
    ('ĺ', 'l', '\u{0301}'),
    ('Ļ', 'L', '\u{0327}'),
    ('ļ', 'l', '\u{0327}'),
    ('Ľ', 'L', '\u{030C}'),
    ('Ń', 'N', '\u{0301}'),
    ('ń', 'n', '\u{0301}'),
    ('Ņ', 'N', '\u{0327}'),
    ('ņ', 'n', '\u{0327}'),
    ('Ň', 'N', '\u{030C}'),
    ('ň', 'n', '\u{030C}'),
    ('Ō', 'O', '\u{0304}'),
    ('ō', 'o', '\u{0304}'),
    ('Ŏ', 'O', '\u{0306}'),
    ('ŏ', 'o', '\u{0306}'),
    ('Ő', 'O', '\u{030B}'),
    ('ő', 'o', '\u{030B}'),
    ('Ŕ', 'R', '\u{0301}'),
    ('ŕ', 'r', '\u{0301}'),
    ('Ŗ', 'R', '\u{0327}'),
    ('ŗ', 'r', '\u{0327}'),
    ('Ř', 'R', '\u{030C}'),
    ('ř', 'r', '\u{030C}'),
    ('Ś', 'S', '\u{0301}'),
    ('ś', 's', '\u{0301}'),
    ('Ŝ', 'S', '\u{0302}'),
    ('ŝ', 's', '\u{0302}'),
    ('Ş', 'S', '\u{0327}'),
    ('ş', 's', '\u{0327}'),
    ('Š', 'S', '\u{030C}'),
    ('š', 's', '\u{030C}'),
    ('Ţ', 'T', '\u{0327}'),
    ('ţ', 't', '\u{0327}'),
    ('Ť', 'T', '\u{030C}'),
    ('Ũ', 'U', '\u{0303}'),
    ('ũ', 'u', '\u{0303}'),
    ('Ū', 'U', '\u{0304}'),
    ('ū', 'u', '\u{0304}'),
    ('Ŭ', 'U', '\u{0306}'),
    ('ŭ', 'u', '\u{0306}'),
    ('Ů', 'U', '\u{030A}'),
    ('ů', 'u', '\u{030A}'),
    ('Ű', 'U', '\u{030B}'),
    ('ű', 'u', '\u{030B}'),
    ('Ų', 'U', '\u{0328}'),
    ('ų', 'u', '\u{0328}'),
    ('Ŵ', 'W', '\u{0302}'),
    ('ŵ', 'w', '\u{0302}'),
    ('Ŷ', 'Y', '\u{0302}'),
    ('ŷ', 'y', '\u{0302}'),
    ('Ÿ', 'Y', '\u{0308}'),
    ('Ź', 'Z', '\u{0301}'),
    ('ź', 'z', '\u{0301}'),
    ('Ż', 'Z', '\u{0307}'),
    ('ż', 'z', '\u{0307}'),
    ('Ž', 'Z', '\u{030C}'),
    ('ž', 'z', '\u{030C}'),
];

/// Base letter and mark of an accented letter.
pub(crate) fn decompose(c: char) -> Option<(char, char)> {
    DECOMPOSITIONS.iter().find(|d| d.0 == c).map(|d| (d.1, d.2))
}

/// Precomposed letter for a base letter + combining mark (dotted i / j accepted as bases).
pub(crate) fn compose(base: char, mark: char) -> Option<char> {
    let dotless = match base {
        'i' if !is_below(mark) => 'ı',
        'j' if !is_below(mark) => 'ȷ',
        other => other,
    };
    DECOMPOSITIONS.iter().find(|d| (d.1 == dotless || d.1 == base) && d.2 == mark).map(|d| d.0)
}

/// The letter whose kerning an accented letter uses (`Á` → `A`, `ı` → `i`).
pub(crate) fn kern_base(c: char) -> Option<char> {
    match c {
        'ı' => Some('i'),
        'ȷ' => Some('j'),
        _ => decompose(c).map(|(b, _)| match b {
            'ı' => 'i',
            'ȷ' => 'j',
            other => other,
        }),
    }
}

/// Characters every converted built-in font must cover: printable ASCII, Latin-1 and
/// Latin Extended-A (all Turkish letters), except the archaic ŉ ſ ĸ.
pub(crate) fn required_chars() -> Vec<char> {
    let mut v: Vec<char> = (0x20u32..=0x7E).filter_map(char::from_u32).collect();
    v.extend(
        (0xA0u32..=0x17F).filter_map(char::from_u32).filter(|c| !matches!(c, '\u{AD}' | 'ŉ' | 'ſ' | 'ĸ')),
    );
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decompositions_are_consistent() {
        for &(c, b, m) in DECOMPOSITIONS {
            assert!(MARKS.iter().any(|x| x.0 == m), "{c}: unknown mark");
            assert_ne!(c, b);
            assert_eq!(compose(b, m), Some(c), "{c}");
        }
        assert_eq!(compose('i', '\u{0301}'), Some('í'));
        assert_eq!(compose('I', '\u{0307}'), Some('İ'));
        assert_eq!(compose('s', '\u{0327}'), Some('ş'));
        assert_eq!(kern_base('ğ'), Some('g'));
        assert_eq!(kern_base('í'), Some('i'));
        assert_eq!(kern_base('x'), None);
        let req = required_chars();
        for c in "çÇğĞıİöÖşŞüÜ".chars() {
            assert!(req.contains(&c));
        }
    }
}
