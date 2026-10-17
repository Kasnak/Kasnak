//! Provider-neutral conversation types used inside the crate.
//!
//! Every provider module converts these to and from its own JSON wire format. Tool traffic
//! never leaves this crate: the app only sees [`crate::ChatMessage`]s.

use crate::Usage;
use serde_json::Value;

/// An inline image (base64, no data-URL prefix).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ImageData {
    pub mime: String,
    pub base64: String,
}

impl ImageData {
    pub fn png(bytes: &[u8]) -> Self {
        use base64::Engine as _;
        ImageData {
            mime: "image/png".into(),
            base64: base64::engine::general_purpose::STANDARD.encode(bytes),
        }
    }

    pub fn data_url(&self) -> String {
        format!("data:{};base64,{}", self.mime, self.base64)
    }
}

/// Part of a user message.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Part {
    Text(String),
    Image(ImageData),
}

/// A tool call requested by the model.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ToolCall {
    /// Provider call id (`None` when the provider did not give one, e.g. Gemini or the
    /// JSON-in-text fallback protocol).
    pub id: Option<String>,
    pub name: String,
    /// Arguments as a JSON object (invalid JSON from the model becomes `Value::String`).
    pub arguments: Value,
}

/// Result of executing one tool call.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ToolOutput {
    pub call_id: Option<String>,
    pub name: String,
    /// JSON result (or `{"error": "..."}`).
    pub content: Value,
    pub is_error: bool,
    /// Image returned by the tool (render_preview).
    pub image: Option<ImageData>,
}

/// One message of the internal conversation.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Msg {
    User(Vec<Part>),
    Assistant {
        text: String,
        tool_calls: Vec<ToolCall>,
        /// Provider-specific content to echo back verbatim (Anthropic content blocks,
        /// Gemini parts incl. thought signatures). `None` = rebuild from `text`/`tool_calls`.
        raw: Option<Value>,
    },
    ToolResults(Vec<ToolOutput>),
}

impl Msg {
    pub fn user_text(text: impl Into<String>) -> Msg {
        Msg::User(vec![Part::Text(text.into())])
    }

    pub fn assistant_text(text: impl Into<String>) -> Msg {
        Msg::Assistant { text: text.into(), tool_calls: Vec::new(), raw: None }
    }
}

/// A tool offered to the model.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ToolSpec {
    pub name: &'static str,
    pub description: &'static str,
    /// JSON schema of the arguments (`{"type":"object", ...}`).
    pub parameters: Value,
}

/// A provider-neutral chat request.
#[derive(Debug, Clone)]
pub(crate) struct ChatRequest {
    pub model: String,
    pub system: String,
    pub messages: Vec<Msg>,
    /// Native tools; empty = no tools (plain chat or the JSON-in-text fallback).
    pub tools: Vec<ToolSpec>,
    pub max_tokens: u32,
    /// Ask for a JSON answer where the provider supports it cheaply (Gemini).
    pub json_output: bool,
}

/// A provider-neutral chat response.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct ChatResponse {
    pub text: String,
    pub tool_calls: Vec<ToolCall>,
    pub usage: Option<Usage>,
    /// Provider-specific assistant content to echo back (see [`Msg::Assistant::raw`]).
    pub raw: Option<Value>,
}

/// Add two optional usages.
pub(crate) fn add_usage(total: Option<Usage>, more: Option<Usage>) -> Option<Usage> {
    match (total, more) {
        (None, None) => None,
        (Some(a), None) => Some(a),
        (None, Some(b)) => Some(b),
        (Some(a), Some(b)) => Some(Usage {
            input_tokens: a.input_tokens + b.input_tokens,
            output_tokens: a.output_tokens + b.output_tokens,
        }),
    }
}

/// Merge consecutive messages with the same role (some APIs require strict alternation)
/// and drop leading assistant messages (conversations must start with the user).
pub(crate) fn normalize_history(messages: Vec<Msg>) -> Vec<Msg> {
    let mut out: Vec<Msg> = Vec::with_capacity(messages.len());
    for m in messages {
        if out.is_empty() && matches!(m, Msg::Assistant { .. }) {
            continue;
        }
        match (out.last_mut(), m) {
            (Some(Msg::User(parts)), Msg::User(more)) => {
                parts.push(Part::Text("\n\n".into()));
                parts.extend(more);
            }
            (
                Some(Msg::Assistant { text, tool_calls, raw }),
                Msg::Assistant { text: t2, tool_calls: c2, raw: r2 },
            ) if tool_calls.is_empty() && c2.is_empty() && raw.is_none() && r2.is_none() => {
                if !text.is_empty() && !t2.is_empty() {
                    text.push_str("\n\n");
                }
                text.push_str(&t2);
            }
            (_, m) => out.push(m),
        }
    }
    // Join adjacent text parts that came from merging.
    for m in &mut out {
        if let Msg::User(parts) = m {
            let mut merged: Vec<Part> = Vec::with_capacity(parts.len());
            for p in parts.drain(..) {
                match (merged.last_mut(), p) {
                    (Some(Part::Text(a)), Part::Text(b)) => a.push_str(&b),
                    (_, p) => merged.push(p),
                }
            }
            *parts = merged;
        }
    }
    out
}

/// Text of a tool result as sent to providers that want a string.
pub(crate) fn content_string(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

/// Remove `<think>…</think>` reasoning blocks some local models put into their answer.
pub(crate) fn strip_think(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    loop {
        match rest.find("<think>") {
            Some(start) => {
                out.push_str(&rest[..start]);
                match rest[start..].find("</think>") {
                    Some(end) => rest = &rest[start + end + "</think>".len()..],
                    None => {
                        rest = "";
                    }
                }
            }
            None => {
                out.push_str(rest);
                break;
            }
        }
    }
    out.trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_merges_and_drops_leading_assistant() {
        let h = normalize_history(vec![
            Msg::assistant_text("Hi!"),
            Msg::user_text("a"),
            Msg::user_text("b"),
            Msg::assistant_text("x"),
            Msg::assistant_text("y"),
        ]);
        assert_eq!(h.len(), 2);
        assert_eq!(h[0], Msg::User(vec![Part::Text("a\n\nb".into())]));
        assert_eq!(h[1], Msg::assistant_text("x\n\ny"));
    }

    #[test]
    fn think_blocks_are_removed() {
        assert_eq!(strip_think("<think>hmm\nok</think>\nDone."), "Done.");
        assert_eq!(strip_think("A <think>x</think>B"), "A B");
        assert_eq!(strip_think("<think>unterminated"), "");
        assert_eq!(strip_think("plain"), "plain");
    }

    #[test]
    fn usage_adds() {
        let a = Some(Usage { input_tokens: 1, output_tokens: 2 });
        let b = Some(Usage { input_tokens: 10, output_tokens: 20 });
        assert_eq!(add_usage(a, b), Some(Usage { input_tokens: 11, output_tokens: 22 }));
        assert_eq!(add_usage(None, None), None);
        assert_eq!(add_usage(None, a), a);
    }
}
