//! OpenAI-compatible Chat Completions (`POST {base}/chat/completions`): OpenAI, Ollama,
//! LM Studio, llama.cpp server, vLLM, OpenRouter …
//!
//! - `Authorization: Bearer <key>` only when a key is given (local servers need none).
//! - Tools as `{"type":"function","function":{name,description,parameters}}`; tool calls
//!   come back in `choices[0].message.tool_calls` with JSON-string arguments.
//! - Images as data-URL `image_url` content parts. Tool messages cannot carry images, so an
//!   image returned by a tool is sent as an extra user message right after the tool results.
//! - No `max_tokens`/`temperature`: newer OpenAI models reject them and every server has
//!   sensible defaults.

use crate::http::{ApiError, Http, insert_secret, json_headers};
use crate::wire::{ChatRequest, ChatResponse, Msg, Part, ToolCall, content_string, strip_think};
use crate::{ProviderConfig, Usage};
use reqwest::header::HeaderMap;
use serde_json::{Value, json};

fn headers(api_key: Option<&str>) -> Result<HeaderMap, ApiError> {
    let mut h = json_headers();
    if let Some(k) = api_key {
        insert_secret(&mut h, "authorization", &format!("Bearer {k}"))?;
    }
    Ok(h)
}

/// Build the request body (public within the crate for tests).
pub(crate) fn request_body(req: &ChatRequest) -> Value {
    let mut messages = vec![json!({"role": "system", "content": req.system})];
    for m in &req.messages {
        match m {
            Msg::User(parts) => messages.push(user_message(parts)),
            Msg::Assistant { text, tool_calls, .. } => {
                let mut msg = json!({"role": "assistant"});
                if tool_calls.is_empty() {
                    msg["content"] = json!(text);
                } else {
                    msg["content"] = if text.is_empty() { Value::Null } else { json!(text) };
                    msg["tool_calls"] = tool_calls
                        .iter()
                        .enumerate()
                        .map(|(i, c)| {
                            json!({
                                "id": c.id.clone().unwrap_or_else(|| format!("call_{i}")),
                                "type": "function",
                                "function": {"name": c.name, "arguments": arguments_string(&c.arguments)},
                            })
                        })
                        .collect();
                }
                messages.push(msg);
            }
            Msg::ToolResults(outputs) => {
                let mut images = Vec::new();
                for (i, o) in outputs.iter().enumerate() {
                    messages.push(json!({
                        "role": "tool",
                        "tool_call_id": o.call_id.clone().unwrap_or_else(|| format!("call_{i}")),
                        "content": content_string(&o.content),
                    }));
                    if let Some(img) = &o.image {
                        images.push(Part::Text(format!("Image returned by {}:", o.name)));
                        images.push(Part::Image(img.clone()));
                    }
                }
                if !images.is_empty() {
                    messages.push(user_message(&images));
                }
            }
        }
    }
    let mut body = json!({"model": req.model, "messages": messages, "stream": false});
    if !req.tools.is_empty() {
        body["tools"] = req
            .tools
            .iter()
            .map(|t| {
                json!({"type": "function", "function": {
                    "name": t.name, "description": t.description, "parameters": t.parameters,
                }})
            })
            .collect();
    }
    body
}

fn arguments_string(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

fn user_message(parts: &[Part]) -> Value {
    if parts.iter().all(|p| matches!(p, Part::Text(_))) {
        let text: String = parts
            .iter()
            .map(|p| match p {
                Part::Text(t) => t.as_str(),
                Part::Image(_) => "",
            })
            .collect();
        return json!({"role": "user", "content": text});
    }
    let content: Vec<Value> = parts
        .iter()
        .map(|p| match p {
            Part::Text(t) => json!({"type": "text", "text": t}),
            Part::Image(img) => json!({"type": "image_url", "image_url": {"url": img.data_url()}}),
        })
        .collect();
    json!({"role": "user", "content": content})
}

/// Parse a chat-completions response.
pub(crate) fn parse_response(v: &Value) -> Result<ChatResponse, ApiError> {
    let message =
        v.pointer("/choices/0/message").ok_or_else(|| ApiError::Decode("no choices in the answer".into()))?;
    let text = match message.get("content") {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Array(parts)) => {
            parts.iter().filter_map(|p| p.get("text").and_then(Value::as_str)).collect::<Vec<_>>().join("")
        }
        _ => String::new(),
    };
    let mut tool_calls = Vec::new();
    if let Some(calls) = message.get("tool_calls").and_then(Value::as_array) {
        for (i, c) in calls.iter().enumerate() {
            let f = c.get("function").unwrap_or(c);
            let Some(name) = f.get("name").and_then(Value::as_str) else { continue };
            let arguments = match f.get("arguments") {
                Some(Value::String(s)) if s.trim().is_empty() => json!({}),
                Some(Value::String(s)) => {
                    serde_json::from_str(s).unwrap_or_else(|_| Value::String(s.clone()))
                }
                Some(other) => other.clone(),
                None => json!({}),
            };
            let id = c
                .get("id")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| format!("call_{i}"));
            tool_calls.push(ToolCall { id: Some(id), name: name.to_string(), arguments });
        }
    }
    let usage = v.get("usage").filter(|u| u.is_object()).map(|u| Usage {
        input_tokens: u.get("prompt_tokens").and_then(Value::as_u64).unwrap_or(0),
        output_tokens: u.get("completion_tokens").and_then(Value::as_u64).unwrap_or(0),
    });
    Ok(ChatResponse { text: strip_think(&text), tool_calls, usage, raw: None })
}

pub(crate) async fn chat(
    http: &Http,
    base: &str,
    api_key: Option<&str>,
    req: &ChatRequest,
) -> Result<ChatResponse, ApiError> {
    let body = request_body(req);
    let v = http.post_json(&format!("{base}/chat/completions"), headers(api_key)?, &body).await?;
    parse_response(&v)
}

pub(crate) async fn list_models(
    http: &Http,
    base: &str,
    _config: &ProviderConfig,
    api_key: Option<&str>,
) -> Result<Vec<String>, ApiError> {
    let v = http.get_json(&format!("{base}/models"), headers(api_key)?).await?;
    let data = v
        .get("data")
        .or_else(|| v.get("models"))
        .and_then(Value::as_array)
        .ok_or_else(|| ApiError::Decode("no model list in the answer".into()))?;
    Ok(data
        .iter()
        .filter_map(|m| m.get("id").or_else(|| m.get("name")).and_then(Value::as_str).map(str::to_string))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wire::{ImageData, ToolOutput, ToolSpec};

    #[test]
    fn body_shape() {
        let req = ChatRequest {
            model: "m".into(),
            system: "sys".into(),
            messages: vec![
                Msg::user_text("hi"),
                Msg::Assistant {
                    text: String::new(),
                    tool_calls: vec![ToolCall {
                        id: Some("c1".into()),
                        name: "t".into(),
                        arguments: json!({"a":1}),
                    }],
                    raw: None,
                },
                Msg::ToolResults(vec![ToolOutput {
                    call_id: Some("c1".into()),
                    name: "t".into(),
                    content: json!({"ok": true}),
                    is_error: false,
                    image: Some(ImageData { mime: "image/png".into(), base64: "AAA".into() }),
                }]),
            ],
            tools: vec![ToolSpec {
                name: "t".into(),
                description: "d".into(),
                parameters: json!({"type":"object"}),
            }],
            max_tokens: 100,
            json_output: false,
        };
        let b = request_body(&req);
        assert_eq!(b["messages"][0]["role"], "system");
        assert_eq!(b["messages"][1]["content"], "hi");
        assert_eq!(b["messages"][2]["content"], Value::Null);
        assert_eq!(b["messages"][2]["tool_calls"][0]["function"]["arguments"], "{\"a\":1}");
        assert_eq!(b["messages"][3]["role"], "tool");
        assert_eq!(b["messages"][3]["tool_call_id"], "c1");
        assert_eq!(b["messages"][4]["content"][1]["image_url"]["url"], "data:image/png;base64,AAA");
        assert_eq!(b["tools"][0]["function"]["name"], "t");
        assert!(b.get("max_tokens").is_none());
    }

    #[test]
    fn parse_tool_calls_and_usage() {
        let v = json!({"choices":[{"message":{"role":"assistant","content":null,"tool_calls":[
            {"id":"a","type":"function","function":{"name":"x","arguments":"{\"k\":2}"}},
            {"type":"function","function":{"name":"y","arguments":{"k":3}}},
            {"id":"c","type":"function","function":{"name":"z","arguments":"not json"}}
        ]}}],"usage":{"prompt_tokens":5,"completion_tokens":7}});
        let r = parse_response(&v).unwrap();
        assert_eq!(r.tool_calls.len(), 3);
        assert_eq!(r.tool_calls[0].arguments, json!({"k":2}));
        assert_eq!(r.tool_calls[1].id.as_deref(), Some("call_1"));
        assert_eq!(r.tool_calls[1].arguments, json!({"k":3}));
        assert_eq!(r.tool_calls[2].arguments, json!("not json"));
        assert_eq!(r.usage, Some(Usage { input_tokens: 5, output_tokens: 7 }));
        assert!(parse_response(&json!({})).is_err());
    }
}
