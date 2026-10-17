//! Anthropic Messages API (`POST {base}/v1/messages`).
//!
//! - Headers `x-api-key` and `anthropic-version: 2023-06-01`.
//! - Tools as `{name, description, input_schema}`; the model answers with `tool_use` content
//!   blocks; results go back as `tool_result` blocks (which may contain image blocks).
//! - The assistant's content blocks are echoed back verbatim on the next round.

use crate::http::{ApiError, Http, insert_secret, json_headers};
use crate::wire::{ChatRequest, ChatResponse, ImageData, Msg, Part, ToolCall, content_string};
use crate::{ProviderConfig, Usage};
use reqwest::header::{HeaderMap, HeaderName, HeaderValue};
use serde_json::{Value, json};

/// API version header value.
pub(crate) const ANTHROPIC_VERSION: &str = "2023-06-01";

fn headers(api_key: Option<&str>) -> Result<HeaderMap, ApiError> {
    let mut h = json_headers();
    h.insert(HeaderName::from_static("anthropic-version"), HeaderValue::from_static(ANTHROPIC_VERSION));
    if let Some(k) = api_key {
        insert_secret(&mut h, "x-api-key", k)?;
    }
    Ok(h)
}

fn image_block(img: &ImageData) -> Value {
    json!({"type": "image", "source": {"type": "base64", "media_type": img.mime, "data": img.base64}})
}

/// Build the request body.
pub(crate) fn request_body(req: &ChatRequest) -> Value {
    let mut messages = Vec::new();
    for m in &req.messages {
        match m {
            Msg::User(parts) => {
                let content: Vec<Value> = parts
                    .iter()
                    .filter(|p| !matches!(p, Part::Text(t) if t.is_empty()))
                    .map(|p| match p {
                        Part::Text(t) => json!({"type": "text", "text": t}),
                        Part::Image(img) => image_block(img),
                    })
                    .collect();
                messages.push(json!({"role": "user", "content": content}));
            }
            Msg::Assistant { text, tool_calls, raw } => {
                let content = match raw {
                    Some(raw) => raw.clone(),
                    None => {
                        let mut blocks = Vec::new();
                        if !text.is_empty() {
                            blocks.push(json!({"type": "text", "text": text}));
                        }
                        for (i, c) in tool_calls.iter().enumerate() {
                            let input = if c.arguments.is_object() { c.arguments.clone() } else { json!({}) };
                            blocks.push(json!({
                                "type": "tool_use",
                                "id": c.id.clone().unwrap_or_else(|| format!("toolu_{i}")),
                                "name": c.name,
                                "input": input,
                            }));
                        }
                        if blocks.is_empty() {
                            blocks.push(json!({"type": "text", "text": "…"}));
                        }
                        Value::Array(blocks)
                    }
                };
                messages.push(json!({"role": "assistant", "content": content}));
            }
            Msg::ToolResults(outputs) => {
                let content: Vec<Value> = outputs
                    .iter()
                    .enumerate()
                    .map(|(i, o)| {
                        let mut inner = vec![json!({"type": "text", "text": content_string(&o.content)})];
                        if let Some(img) = &o.image {
                            inner.push(image_block(img));
                        }
                        let mut block = json!({
                            "type": "tool_result",
                            "tool_use_id": o.call_id.clone().unwrap_or_else(|| format!("toolu_{i}")),
                            "content": inner,
                        });
                        if o.is_error {
                            block["is_error"] = json!(true);
                        }
                        block
                    })
                    .collect();
                messages.push(json!({"role": "user", "content": content}));
            }
        }
    }
    let mut body = json!({
        "model": req.model,
        "max_tokens": req.max_tokens,
        "system": req.system,
        "messages": messages,
    });
    if !req.tools.is_empty() {
        body["tools"] = req
            .tools
            .iter()
            .map(|t| json!({"name": t.name, "description": t.description, "input_schema": t.parameters}))
            .collect();
    }
    body
}

/// Parse a Messages API response.
pub(crate) fn parse_response(v: &Value) -> Result<ChatResponse, ApiError> {
    let content = v
        .get("content")
        .and_then(Value::as_array)
        .ok_or_else(|| ApiError::Decode("no content in the answer".into()))?;
    let mut text = String::new();
    let mut tool_calls = Vec::new();
    for (i, block) in content.iter().enumerate() {
        match block.get("type").and_then(Value::as_str) {
            Some("text") => {
                if let Some(t) = block.get("text").and_then(Value::as_str) {
                    text.push_str(t);
                }
            }
            Some("tool_use") => {
                let Some(name) = block.get("name").and_then(Value::as_str) else { continue };
                let id = block
                    .get("id")
                    .and_then(Value::as_str)
                    .map(str::to_string)
                    .unwrap_or_else(|| format!("toolu_{i}"));
                let arguments = block.get("input").cloned().unwrap_or_else(|| json!({}));
                tool_calls.push(ToolCall { id: Some(id), name: name.to_string(), arguments });
            }
            _ => {}
        }
    }
    let usage = v.get("usage").filter(|u| u.is_object()).map(|u| {
        let n = |k: &str| u.get(k).and_then(Value::as_u64).unwrap_or(0);
        Usage {
            input_tokens: n("input_tokens") + n("cache_creation_input_tokens") + n("cache_read_input_tokens"),
            output_tokens: n("output_tokens"),
        }
    });
    Ok(ChatResponse {
        text: text.trim().to_string(),
        tool_calls,
        usage,
        raw: Some(Value::Array(content.clone())),
    })
}

pub(crate) async fn chat(
    http: &Http,
    base: &str,
    api_key: Option<&str>,
    req: &ChatRequest,
) -> Result<ChatResponse, ApiError> {
    let body = request_body(req);
    let v = http.post_json(&format!("{base}/v1/messages"), headers(api_key)?, &body).await?;
    parse_response(&v)
}

pub(crate) async fn list_models(
    http: &Http,
    base: &str,
    _config: &ProviderConfig,
    api_key: Option<&str>,
) -> Result<Vec<String>, ApiError> {
    let mut out = Vec::new();
    let mut after: Option<String> = None;
    for _ in 0..10 {
        let mut url = format!("{base}/v1/models?limit=1000");
        if let Some(a) = &after {
            url.push_str("&after_id=");
            url.push_str(&query_escape(a));
        }
        let v = http.get_json(&url, headers(api_key)?).await?;
        let data = v
            .get("data")
            .and_then(Value::as_array)
            .ok_or_else(|| ApiError::Decode("no model list".into()))?;
        out.extend(data.iter().filter_map(|m| m.get("id").and_then(Value::as_str).map(str::to_string)));
        let more = v.get("has_more").and_then(Value::as_bool).unwrap_or(false);
        after = v.get("last_id").and_then(Value::as_str).map(str::to_string);
        if !more || after.is_none() {
            break;
        }
    }
    Ok(out)
}

/// Minimal percent-encoding for query values.
pub(crate) fn query_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wire::{ToolOutput, ToolSpec};

    #[test]
    fn body_shape() {
        let req = ChatRequest {
            model: "claude".into(),
            system: "sys".into(),
            messages: vec![
                Msg::User(vec![
                    Part::Text("look".into()),
                    Part::Image(ImageData { mime: "image/png".into(), base64: "QQ==".into() }),
                ]),
                Msg::Assistant {
                    text: "ok".into(),
                    tool_calls: vec![ToolCall {
                        id: Some("tu1".into()),
                        name: "t".into(),
                        arguments: json!({"a":1}),
                    }],
                    raw: None,
                },
                Msg::ToolResults(vec![ToolOutput {
                    call_id: Some("tu1".into()),
                    name: "t".into(),
                    content: json!({"error": "bad"}),
                    is_error: true,
                    image: None,
                }]),
            ],
            tools: vec![ToolSpec {
                name: "t".into(),
                description: "d".into(),
                parameters: json!({"type":"object"}),
            }],
            max_tokens: 1000,
            json_output: false,
        };
        let b = request_body(&req);
        assert_eq!(b["system"], "sys");
        assert_eq!(b["max_tokens"], 1000);
        assert_eq!(b["messages"][0]["content"][1]["source"]["media_type"], "image/png");
        assert_eq!(b["messages"][1]["content"][1]["type"], "tool_use");
        assert_eq!(b["messages"][1]["content"][1]["input"]["a"], 1);
        assert_eq!(b["messages"][2]["content"][0]["type"], "tool_result");
        assert_eq!(b["messages"][2]["content"][0]["tool_use_id"], "tu1");
        assert_eq!(b["messages"][2]["content"][0]["is_error"], true);
        assert_eq!(b["tools"][0]["input_schema"]["type"], "object");
    }

    #[test]
    fn parse_blocks() {
        let v = json!({"content":[{"type":"text","text":"Sure."},
            {"type":"tool_use","id":"tu","name":"get_stats","input":{}}],
            "usage":{"input_tokens":3,"output_tokens":4,"cache_read_input_tokens":2}});
        let r = parse_response(&v).unwrap();
        assert_eq!(r.text, "Sure.");
        assert_eq!(r.tool_calls[0].name, "get_stats");
        assert_eq!(r.usage, Some(Usage { input_tokens: 5, output_tokens: 4 }));
        assert!(r.raw.is_some());
        assert_eq!(query_escape("a b/c"), "a%20b%2Fc");
    }
}
