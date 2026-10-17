//! JSON-in-text tool protocol for models without native tool calling.
//!
//! Protocol (described to the model in the system prompt, see [`instructions`]):
//! - To call tools the model answers with a JSON object in a ```` ```json ```` code block:
//!   `{"tool_calls": [{"name": "set_stitch_type", "arguments": {"type": "satin"}}]}`.
//! - Kasnak executes the calls and sends the results back as a user message containing a
//!   ```` ```json ```` block `[{"name": …, "result": …}]`.
//! - When done, the model answers in plain text without a JSON block.
//!
//! The parser is deliberately lenient because small local models improvise: it accepts
//! fenced blocks with any language tag, `<tool_call>…</tool_call>` tags (Hermes/Qwen style)
//! and bare JSON in the text; the shapes `{"tool_calls":[…]}`, `{"tool_call":{…}}`,
//! `{"name","arguments"}` (also `args`/`parameters`/`input`), `{"function":{…}}`,
//! `{"tool": name, …}` and arrays of those; arguments given as a JSON string; and trailing
//! commas. Only names of offered tools are accepted, so JSON the user asked to *see* is not
//! mistaken for a call.

use crate::wire::{ImageData, Part, ToolCall, ToolOutput, ToolSpec};
use serde_json::{Value, json};

/// System-prompt section describing the protocol and the tools.
pub(crate) fn instructions(tools: &[ToolSpec]) -> String {
    let mut s = String::from(
        "## How to use tools (text protocol)\n\
         You cannot call functions directly. To use tools, answer with ONLY a JSON object in a \
         ```json code block, like this:\n\
         ```json\n\
         {\"tool_calls\": [{\"name\": \"set_stitch_type\", \"arguments\": {\"ids\": [\"1a2b3c4d\"], \"type\": \"satin\"}}]}\n\
         ```\n\
         You may put several calls in the list. The results come back in the next message. \
         When you are finished, answer the user in plain text WITHOUT any JSON block.\n\n\
         Available tools (name: description; JSON schema of the arguments):\n",
    );
    for t in tools {
        s.push_str(&format!("- {}: {} Arguments schema: {}\n", t.name, t.description, t.parameters));
    }
    s
}

/// Format tool results as the next user message.
pub(crate) fn results_message(outputs: &[ToolOutput]) -> Vec<Part> {
    let list: Vec<Value> = outputs
        .iter()
        .map(|o| {
            if o.is_error {
                json!({"name": o.name, "error": o.content.get("error").cloned().unwrap_or_else(|| o.content.clone())})
            } else {
                json!({"name": o.name, "result": o.content})
            }
        })
        .collect();
    let mut parts = vec![Part::Text(format!(
        "Tool results:\n```json\n{}\n```\nContinue: call more tools with a JSON block, or answer the user in plain text if you are done.",
        Value::Array(list)
    ))];
    let images: Vec<&ImageData> = outputs.iter().filter_map(|o| o.image.as_ref()).collect();
    for img in images {
        parts.push(Part::Image(img.clone()));
    }
    parts
}

/// Tool calls found in a text answer plus the remaining text (with the JSON removed).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ParsedCalls {
    pub calls: Vec<ToolCall>,
    pub remaining_text: String,
}

/// Find tool calls written as text. `None` if there are none (a plain answer).
pub(crate) fn parse_tool_calls(text: &str, known_tools: &[&str]) -> Option<ParsedCalls> {
    let mut spans = fenced_blocks(text);
    spans.extend(tag_blocks(text));
    if spans.is_empty() {
        spans = bare_json_spans(text);
    }
    let mut calls = Vec::new();
    let mut used: Vec<(usize, usize)> = Vec::new();
    for (outer, inner) in spans {
        let Some(v) = parse_lenient(&text[inner.0..inner.1]) else { continue };
        let before = calls.len();
        collect_calls(&v, known_tools, &mut calls, 0);
        if calls.len() > before {
            used.push(outer);
        }
    }
    if calls.is_empty() {
        return None;
    }
    used.sort_unstable();
    let mut remaining = String::new();
    let mut pos = 0;
    for (s, e) in used {
        if s >= pos {
            remaining.push_str(&text[pos..s]);
            pos = e;
        }
    }
    remaining.push_str(&text[pos..]);
    Some(ParsedCalls { calls, remaining_text: remaining.trim().to_string() })
}

/// First JSON object or array in a text answer: the whole text, then fenced blocks, then
/// bare `{…}` / `[…]` spans (lenient: trailing commas allowed).
pub(crate) fn extract_json(text: &str) -> Option<Value> {
    let structured = |v: &Value| v.is_object() || v.is_array();
    if let Some(v) = parse_lenient(text).filter(structured) {
        return Some(v);
    }
    fenced_blocks(text)
        .into_iter()
        .chain(bare_json_spans(text))
        .find_map(|(_, inner)| parse_lenient(&text[inner.0..inner.1]).filter(structured))
}

type Span = ((usize, usize), (usize, usize));

/// ```` ``` ```` fenced blocks: (outer span incl. fences, inner content span).
fn fenced_blocks(text: &str) -> Vec<Span> {
    let mut out = Vec::new();
    let mut search = 0;
    while let Some(rel) = text[search..].find("```") {
        let start = search + rel;
        let after_ticks = start + 3;
        // Skip the language tag up to the end of the line.
        let content_start = match text[after_ticks..].find('\n') {
            Some(nl) => after_ticks + nl + 1,
            None => break,
        };
        let Some(end_rel) = text[content_start..].find("```") else { break };
        let content_end = content_start + end_rel;
        out.push(((start, content_end + 3), (content_start, content_end)));
        search = content_end + 3;
    }
    out
}

/// `<tool_call>…</tool_call>` blocks.
fn tag_blocks(text: &str) -> Vec<Span> {
    let mut out = Vec::new();
    let mut search = 0;
    while let Some(rel) = text[search..].find("<tool_call>") {
        let start = search + rel;
        let content_start = start + "<tool_call>".len();
        let (content_end, outer_end) = match text[content_start..].find("</tool_call>") {
            Some(e) => (content_start + e, content_start + e + "</tool_call>".len()),
            None => (text.len(), text.len()),
        };
        out.push(((start, outer_end), (content_start, content_end)));
        search = outer_end;
        if search >= text.len() {
            break;
        }
    }
    out
}

/// Balanced top-level `{…}` / `[…]` spans outside of JSON strings.
fn bare_json_spans(text: &str) -> Vec<Span> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        let end = if b == b'{' || b == b'[' { matching_close(bytes, i) } else { None };
        match end {
            Some(end) => {
                out.push(((i, end + 1), (i, end + 1)));
                i = end + 1;
            }
            None => i += 1,
        }
    }
    out
}

fn matching_close(bytes: &[u8], start: usize) -> Option<usize> {
    let mut depth = 0usize;
    let mut in_str = false;
    let mut escaped = false;
    for (i, &b) in bytes.iter().enumerate().skip(start) {
        if in_str {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_str = false;
            }
            continue;
        }
        match b {
            b'"' => in_str = true,
            b'{' | b'[' => depth += 1,
            b'}' | b']' => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
    }
    None
}

/// Parse JSON, retrying with trailing commas removed.
fn parse_lenient(s: &str) -> Option<Value> {
    let s = s.trim();
    if s.is_empty() {
        return None;
    }
    if let Ok(v) = serde_json::from_str(s) {
        return Some(v);
    }
    let cleaned = remove_trailing_commas(s);
    serde_json::from_str(&cleaned).ok()
}

fn remove_trailing_commas(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    let mut in_str = false;
    let mut escaped = false;
    for (i, &c) in chars.iter().enumerate() {
        if in_str {
            out.push(c);
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                in_str = false;
            }
            continue;
        }
        if c == '"' {
            in_str = true;
        }
        if c == ',' {
            let next = chars[i + 1..].iter().find(|c| !c.is_whitespace());
            if matches!(next, Some('}') | Some(']')) {
                continue;
            }
        }
        out.push(c);
    }
    out
}

fn collect_calls(v: &Value, known: &[&str], out: &mut Vec<ToolCall>, depth: u32) {
    if depth > 4 {
        return;
    }
    match v {
        Value::Array(items) => {
            for item in items {
                collect_calls(item, known, out, depth + 1);
            }
        }
        Value::Object(o) => {
            for key in ["tool_calls", "tool_call", "calls", "tools", "function_call"] {
                if let Some(inner) = o.get(key) {
                    collect_calls(inner, known, out, depth + 1);
                    return;
                }
            }
            if let Some(f) = o.get("function").filter(|f| f.is_object()) {
                collect_calls(f, known, out, depth + 1);
                return;
            }
            let name = o.get("name").or_else(|| o.get("tool")).and_then(Value::as_str);
            let Some(name) = name else { return };
            if !known.contains(&name) {
                return;
            }
            let args = ["arguments", "args", "parameters", "input", "params"].iter().find_map(|k| o.get(*k));
            let arguments = match args {
                Some(Value::String(s)) => parse_lenient(s).unwrap_or_else(|| json!({})),
                Some(v) if v.is_object() => v.clone(),
                Some(_) | None => {
                    // `{"tool": "x", "ids": [...]}`: the remaining keys are the arguments.
                    let rest: serde_json::Map<String, Value> = o
                        .iter()
                        .filter(|(k, _)| *k != "name" && *k != "tool")
                        .map(|(k, v)| (k.clone(), v.clone()))
                        .collect();
                    Value::Object(rest)
                }
            };
            out.push(ToolCall { id: None, name: name.to_string(), arguments });
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KNOWN: [&str; 3] = ["set_stitch_type", "get_stats", "list_objects"];

    #[test]
    fn fenced_block() {
        let t = "Sure, let me do that.\n```json\n{\"tool_calls\": [{\"name\": \"set_stitch_type\", \"arguments\": {\"type\": \"satin\"}}]}\n```";
        let p = parse_tool_calls(t, &KNOWN).unwrap();
        assert_eq!(p.calls.len(), 1);
        assert_eq!(p.calls[0].name, "set_stitch_type");
        assert_eq!(p.calls[0].arguments, json!({"type": "satin"}));
        assert_eq!(p.remaining_text, "Sure, let me do that.");
    }

    #[test]
    fn hermes_tags_and_string_arguments() {
        let t = "<tool_call>\n{\"name\": \"get_stats\", \"arguments\": \"{}\"}\n</tool_call>\n<tool_call>{\"name\":\"list_objects\"}</tool_call>";
        let p = parse_tool_calls(t, &KNOWN).unwrap();
        assert_eq!(p.calls.len(), 2);
        assert_eq!(p.calls[0].arguments, json!({}));
        assert_eq!(p.remaining_text, "");
    }

    #[test]
    fn bare_json_trailing_commas_and_aliases() {
        let t = "I'll call it: {\"tool\": \"set_stitch_type\", \"parameters\": {\"type\": \"fill\",},} ok";
        let p = parse_tool_calls(t, &KNOWN).unwrap();
        assert_eq!(p.calls[0].arguments, json!({"type": "fill"}));
        assert_eq!(p.remaining_text, "I'll call it:  ok");

        let t = "[{\"function\": {\"name\": \"get_stats\", \"arguments\": {}}}]";
        assert_eq!(parse_tool_calls(t, &KNOWN).unwrap().calls[0].name, "get_stats");

        let t = "{\"tool\": \"set_stitch_type\", \"type\": \"run\"}";
        assert_eq!(parse_tool_calls(t, &KNOWN).unwrap().calls[0].arguments, json!({"type": "run"}));
    }

    #[test]
    fn plain_answers_and_unknown_names_are_not_calls() {
        assert!(parse_tool_calls("I changed the leaf to satin.", &KNOWN).is_none());
        assert!(parse_tool_calls("Here is JSON: {\"name\": \"Leaf\", \"arguments\": {}}", &KNOWN).is_none());
        assert!(parse_tool_calls("```json\n{broken\n```", &KNOWN).is_none());
        assert!(parse_tool_calls("{ unbalanced", &KNOWN).is_none());
        assert!(parse_tool_calls("é ```", &KNOWN).is_none());
    }

    #[test]
    fn results_are_formatted() {
        let parts = results_message(&[ToolOutput {
            call_id: None,
            name: "get_stats".into(),
            content: json!({"stitch_count": 5}),
            is_error: false,
            image: None,
        }]);
        let Part::Text(t) = &parts[0] else { panic!() };
        assert!(t.contains("\"stitch_count\":5"));
    }
}
