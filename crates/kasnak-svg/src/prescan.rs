//! A pass over the raw XML before `usvg` sees it: safety limits (nesting depth, `<use>`
//! expansion) and human-readable names (`inkscape:label`, `<title>`, `id`).

use kasnak_core::{Error, Result};
use std::collections::{HashMap, HashSet};
use usvg::roxmltree::{Document, Node, NodeId};

const INKSCAPE_NS: &str = "http://www.inkscape.org/namespaces/inkscape";
const XLINK_NS: &str = "http://www.w3.org/1999/xlink";

/// Maximum element nesting depth (deeper documents are rejected before conversion).
pub(crate) const MAX_DEPTH: usize = 256;
/// Maximum number of elements after expanding `<use>` references.
pub(crate) const MAX_EXPANDED_ELEMENTS: u64 = 1_000_000;

/// Element names by id.
#[derive(Debug, Default)]
pub(crate) struct Names {
    by_id: HashMap<String, String>,
    use_ids: HashSet<String>,
}

impl Names {
    /// Display name for the element with this id (`None` if unknown or empty).
    pub fn get(&self, id: &str) -> Option<&str> {
        if id.is_empty() { None } else { self.by_id.get(id).map(String::as_str) }
    }

    /// True if the id belongs to a `<use>` element.
    pub fn is_use(&self, id: &str) -> bool {
        !id.is_empty() && self.use_ids.contains(id)
    }
}

/// Cheap scan of the raw text for element nesting depth, run **before** XML parsing so a
/// hostile document (100 000 nested `<g>`) cannot overflow the stack of recursive parsers.
/// Comments, CDATA, processing instructions, the DOCTYPE and quoted attribute values are
/// skipped; the result is an upper bound good enough for a safety limit.
pub(crate) fn check_raw_depth(text: &str) -> Result<()> {
    let b = text.as_bytes();
    let find = |from: usize, pat: &[u8]| -> usize {
        b[from.min(b.len())..]
            .windows(pat.len())
            .position(|w| w == pat)
            .map_or(b.len(), |p| from + p + pat.len())
    };
    let (mut i, mut depth, mut max) = (0usize, 0usize, 0usize);
    while i < b.len() {
        if b[i] != b'<' {
            i += 1;
            continue;
        }
        let rest = &b[i..];
        if rest.starts_with(b"<!--") {
            i = find(i + 4, b"-->");
        } else if rest.starts_with(b"<![CDATA[") {
            i = find(i + 9, b"]]>");
        } else if rest.starts_with(b"<?") {
            i = find(i + 2, b"?>");
        } else if rest.starts_with(b"<!") {
            // DOCTYPE, possibly with an internal subset in brackets.
            let close = find(i + 2, b">");
            let bracket = find(i + 2, b"[");
            i = if bracket < close { find(bracket, b"]") } else { close };
        } else if rest.starts_with(b"</") {
            depth = depth.saturating_sub(1);
            i = find(i + 2, b">");
        } else {
            // Start tag: find its end, skipping quoted attribute values.
            let mut j = i + 1;
            let mut quote = 0u8;
            while j < b.len() {
                let c = b[j];
                if quote != 0 {
                    if c == quote {
                        quote = 0;
                    }
                } else if c == b'"' || c == b'\'' {
                    quote = c;
                } else if c == b'>' {
                    break;
                }
                j += 1;
            }
            if j < b.len() && b[j - 1] != b'/' {
                depth += 1;
                max = max.max(depth);
                if max > MAX_DEPTH {
                    return Err(Error::Invalid(format!(
                        "SVG elements are nested deeper than {MAX_DEPTH} levels"
                    )));
                }
            }
            i = j + 1;
        }
    }
    Ok(())
}

/// Check limits and collect names.
pub(crate) fn prescan(doc: &Document) -> Result<Names> {
    check_depth(doc)?;
    check_use_expansion(doc)?;
    Ok(collect_names(doc))
}

fn check_depth(doc: &Document) -> Result<()> {
    // Nodes come in document order, so a parent's depth is known before its children's.
    let mut depth: HashMap<NodeId, usize> = HashMap::new();
    for node in doc.root().descendants() {
        let d = node.parent().and_then(|p| depth.get(&p.id()).copied()).map_or(0, |d| d + 1);
        if d > MAX_DEPTH {
            return Err(Error::Invalid(format!("SVG elements are nested deeper than {MAX_DEPTH} levels")));
        }
        if node.is_element() {
            depth.insert(node.id(), d);
        }
    }
    Ok(())
}

fn href<'a>(node: &Node<'a, 'a>) -> Option<&'a str> {
    node.attribute((XLINK_NS, "href")).or_else(|| node.attribute("href")).and_then(|h| h.strip_prefix('#'))
}

/// Reject "use bombs": `<use>` chains that multiply into millions of elements.
fn check_use_expansion(doc: &Document) -> Result<()> {
    if !doc.descendants().any(|n| n.has_tag_name("use")) {
        return Ok(());
    }
    let ids: HashMap<&str, Node> = doc
        .descendants()
        .filter(|n| n.is_element())
        .filter_map(|n| n.attribute("id").map(|id| (id, n)))
        .collect();
    let mut memo: HashMap<NodeId, u64> = HashMap::new();
    let mut active: Vec<NodeId> = Vec::new();
    let total = expanded_size(doc.root_element(), &ids, &mut memo, &mut active, 0)?;
    if total > MAX_EXPANDED_ELEMENTS {
        return Err(too_complex());
    }
    Ok(())
}

fn too_complex() -> Error {
    Error::Invalid(format!(
        "SVG is too complex (more than {MAX_EXPANDED_ELEMENTS} elements after expanding <use>)"
    ))
}

fn expanded_size<'a>(
    node: Node<'a, 'a>,
    ids: &HashMap<&str, Node<'a, 'a>>,
    memo: &mut HashMap<NodeId, u64>,
    active: &mut Vec<NodeId>,
    level: usize,
) -> Result<u64> {
    if let Some(&s) = memo.get(&node.id()) {
        return Ok(s);
    }
    if active.contains(&node.id()) {
        return Ok(0); // reference cycle: usvg skips it
    }
    if level > 4 * MAX_DEPTH {
        return Err(Error::Invalid("SVG <use> references are nested too deeply".into()));
    }
    active.push(node.id());
    let mut size: u64 = 1;
    for child in node.children().filter(|c| c.is_element()) {
        size = size.saturating_add(expanded_size(child, ids, memo, active, level + 1)?);
        if size > MAX_EXPANDED_ELEMENTS {
            return Err(too_complex());
        }
    }
    if node.has_tag_name("use")
        && let Some(target) = href(&node).and_then(|id| ids.get(id))
    {
        size = size.saturating_add(expanded_size(*target, ids, memo, active, level + 1)?);
    }
    active.pop();
    if size > MAX_EXPANDED_ELEMENTS {
        return Err(too_complex());
    }
    memo.insert(node.id(), size);
    Ok(size)
}

/// `inkscape:label`, then a `<title>` child, then the `id` itself.
fn collect_names(doc: &Document) -> Names {
    let mut by_id = HashMap::new();
    let mut use_ids = HashSet::new();
    for node in doc.descendants().filter(|n| n.is_element()) {
        let Some(id) = node.attribute("id") else { continue };
        if node.has_tag_name("use") {
            use_ids.insert(id.to_string());
        }
        let label = node
            .attribute((INKSCAPE_NS, "label"))
            .map(str::to_string)
            .or_else(|| {
                node.children()
                    .find(|c| c.has_tag_name("title"))
                    .and_then(|t| t.text())
                    .map(|t| t.split_whitespace().collect::<Vec<_>>().join(" "))
            })
            .filter(|l| !l.trim().is_empty())
            .unwrap_or_else(|| id.to_string());
        by_id.insert(id.to_string(), truncate(label.trim(), 120));
    }
    Names { by_id, use_ids }
}

fn truncate(s: &str, max_chars: usize) -> String {
    s.chars().take(max_chars).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use usvg::roxmltree::{Document, ParsingOptions};

    fn parse(s: &str) -> Document<'_> {
        Document::parse_with_options(s, ParsingOptions { allow_dtd: true, ..Default::default() }).unwrap()
    }

    #[test]
    fn names() {
        let doc = parse(
            r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:inkscape="http://www.inkscape.org/namespaces/inkscape">
                <path id="a" inkscape:label="Leaf  left" d="M0 0L1 1"/>
                <path id="b" d="M0 0L1 1"><title>  Stem
                   piece </title></path>
                <path id="c" d="M0 0L1 1"/>
                <path d="M0 0L1 1"/>
            </svg>"#,
        );
        let n = prescan(&doc).unwrap();
        assert_eq!(n.get("a"), Some("Leaf  left"));
        assert_eq!(n.get("b"), Some("Stem piece"));
        assert_eq!(n.get("c"), Some("c"));
        assert_eq!(n.get(""), None);
        assert_eq!(n.get("zzz"), None);
    }

    #[test]
    fn use_bomb_is_rejected() {
        let mut s = String::from(
            r##"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink"><defs><rect id="l0" width="1" height="1"/>"##,
        );
        for i in 1..12 {
            s.push_str(&format!(r##"<g id="l{i}">"##));
            for _ in 0..10 {
                s.push_str(&format!(r##"<use xlink:href="#l{}"/>"##, i - 1));
            }
            s.push_str("</g>");
        }
        s.push_str(r##"</defs><use href="#l11"/></svg>"##);
        let doc = parse(&s);
        let err = prescan(&doc).unwrap_err();
        assert!(err.to_string().contains("too complex"), "{err}");
    }

    #[test]
    fn use_cycles_and_small_uses_are_fine() {
        let doc = parse(
            r##"<svg xmlns="http://www.w3.org/2000/svg"><g id="a"><use href="#b"/></g><g id="b"><use href="#a"/></g>
                <use href="#missing"/><use href="#a"/></svg>"##,
        );
        assert!(prescan(&doc).is_ok());
    }

    #[test]
    fn deep_nesting_is_rejected() {
        let s = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg">{}{}</svg>"#,
            "<g>".repeat(MAX_DEPTH + 5),
            "</g>".repeat(MAX_DEPTH + 5)
        );
        assert!(prescan(&parse(&s)).is_err());
    }
}

#[cfg(test)]
mod raw_depth_tests {
    use super::*;

    #[test]
    fn raw_depth() {
        let ok = r#"<?xml version="1.0"?><!DOCTYPE svg [ <!ENTITY x "<g><g>"> ]><svg a="<g>" b='/>'><!-- <g><g> --><g/><g><![CDATA[<g><g>]]></g></svg>"#;
        assert!(check_raw_depth(ok).is_ok());
        let deep = format!("<svg>{}</svg>", "<g>".repeat(MAX_DEPTH + 1));
        assert!(check_raw_depth(&deep).is_err());
        let wide = format!("<svg>{}</svg>", "<g></g>".repeat(10_000));
        assert!(check_raw_depth(&wide).is_ok());
        for s in ["<", "<!--", "<![CDATA[", "<!", "</", "<a b=\"", "<?"] {
            assert!(check_raw_depth(s).is_ok());
        }
    }
}
