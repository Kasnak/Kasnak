//! Google Gemini API (`POST {base}/v1beta/models/{model}:generateContent`).
//!
//! - Header `x-goog-api-key`.
//! - Tools as `tools[0].functionDeclarations` (OpenAPI-subset schemas: unsupported JSON-schema
//!   keywords are stripped); calls come back as `functionCall` parts, results go back as
//!   `functionResponse` parts in a user turn (images as extra `inlineData` parts).
//! - The model's parts are echoed back verbatim (they may carry thought signatures that
//!   newer models require on the next request).

use crate::http::{ApiError, Http, insert_secret, json_headers};
use crate::wire::{ChatRequest, ChatResponse, Msg, Part, ToolCall};
use crate::{ProviderConfig, Usage};
use reqwest::header::HeaderMap;
use serde_json::{Map, Value, json};

fn headers(api_key: Option<&str>) -> Result<HeaderMap, ApiError> {
    let mut h = json_headers();
    if let Some(k) = api_key {
        insert_secret(&mut h, "x-goog-api-key", k)?;
    }
    Ok(h)
}

/// Model id usable in the URL path (`models/` prefix removed, validated).
pub(crate) fn model_path(model: &str) -> Result<String, ApiError> {
    let m = model.trim().trim_start_matches("models/");
    if m.is_empty() || !m.chars().all(|c| c.is_ascii_alphanumeric() || "-_.@".contains(c)) {
        return Err(ApiError::Config(format!("'{model}' is not a valid Gemini model name.")));
    }
    Ok(m.to_string())
}

/// Keep only the JSON-schema keywords Gemini's function declarations accept.
pub(crate) fn sanitize_schema(v: &Value) -> Value {
    const KEEP: [&str; 11] = [
        "type",
        "description",
        "properties",
        "required",
        "items",
        "enum",
        "minimum",
        "maximum",
        "nullable",
        "minItems",
        "maxItems",
    ];
    match v {
        Value::Object(o) => {
            let mut out = Map::new();
            for (k, val) in o {
                if !KEEP.contains(&k.as_str()) {
                    continue;
                }
                let val = match k.as_str() {
                    "properties" => match val {
                        Value::Object(props) => Value::Object(
                            props.iter().map(|(name, s)| (name.clone(), sanitize_schema(s))).collect(),
                        ),
                        other => other.clone(),
                    },
                    "items" => sanitize_schema(val),
                    _ => val.clone(),
                };
                out.insert(k.clone(), val);
            }
            Value::Object(out)
        }
        other => other.clone(),
    }
}

fn response_object(content: &Value, is_error: bool) -> Value {
    if is_error {
        let msg = content.get("error").cloned().unwrap_or_else(|| content.clone());
        return json!({"error": msg});
    }
    match content {
        Value::Object(_) => content.clone(),
        other => json!({"result": other}),
    }
}

/// Build the request body.
pub(crate) fn request_body(req: &ChatRequest) -> Value {
    let mut contents = Vec::new();
    for m in &req.messages {
        match m {
            Msg::User(parts) => {
                let parts: Vec<Value> = parts
                    .iter()
                    .filter(|p| !matches!(p, Part::Text(t) if t.is_empty()))
                    .map(|p| match p {
                        Part::Text(t) => json!({"text": t}),
                        Part::Image(img) => json!({"inlineData": {"mimeType": img.mime, "data": img.base64}}),
                    })
                    .collect();
                contents.push(json!({"role": "user", "parts": parts}));
            }
            Msg::Assistant { text, tool_calls, raw } => {
                let parts = match raw {
                    Some(raw) => raw.clone(),
                    None => {
                        let mut parts = Vec::new();
                        if !text.is_empty() {
                            parts.push(json!({"text": text}));
                        }
                        for c in tool_calls {
                            let args = if c.arguments.is_object() { c.arguments.clone() } else { json!({}) };
                            let mut fc = json!({"name": c.name, "args": args});
                            if let Some(id) = &c.id {
                                fc["id"] = json!(id);
                            }
                            parts.push(json!({"functionCall": fc}));
                        }
                        if parts.is_empty() {
                            parts.push(json!({"text": "…"}));
                        }
                        Value::Array(parts)
                    }
                };
                contents.push(json!({"role": "model", "parts": parts}));
            }
            Msg::ToolResults(outputs) => {
                let mut parts = Vec::new();
                for o in outputs {
                    let mut fr = json!({"name": o.name, "response": response_object(&o.content, o.is_error)});
                    if let Some(id) = &o.call_id {
                        fr["id"] = json!(id);
                    }
                    parts.push(json!({"functionResponse": fr}));
                }
                for o in outputs {
                    if let Some(img) = &o.image {
                        parts.push(json!({"inlineData": {"mimeType": img.mime, "data": img.base64}}));
                    }
                }
                contents.push(json!({"role": "user", "parts": parts}));
            }
        }
    }
    let mut body = json!({
        "systemInstruction": {"parts": [{"text": req.system}]},
        "contents": contents,
    });
    if !req.tools.is_empty() {
        let decls: Vec<Value> = req
            .tools
            .iter()
            .map(|t| {
                let mut d = json!({"name": t.name, "description": t.description});
                let has_props =
                    t.parameters.get("properties").and_then(Value::as_object).is_some_and(|p| !p.is_empty());
                if has_props {
                    d["parameters"] = sanitize_schema(&t.parameters);
                }
                d
            })
            .collect();
        body["tools"] = json!([{"functionDeclarations": decls}]);
    }
    if req.json_output {
        body["generationConfig"] = json!({"responseMimeType": "application/json"});
    }
    body
}

/// Parse a generateContent response.
pub(crate) fn parse_response(v: &Value) -> Result<ChatResponse, ApiError> {
    let candidate = match v.pointer("/candidates/0") {
        Some(c) => c,
        None => {
            let reason =
                v.pointer("/promptFeedback/blockReason").and_then(Value::as_str).unwrap_or("no answer");
            return Err(ApiError::Decode(format!("Gemini returned no answer ({reason}).")));
        }
    };
    let parts = candidate.pointer("/content/parts").and_then(Value::as_array).cloned().unwrap_or_default();
    let mut text = String::new();
    let mut tool_calls = Vec::new();
    for p in &parts {
        if p.get("thought").and_then(Value::as_bool) == Some(true) {
            continue;
        }
        if let Some(t) = p.get("text").and_then(Value::as_str) {
            text.push_str(t);
        }
        if let Some(fc) = p.get("functionCall") {
            let Some(name) = fc.get("name").and_then(Value::as_str) else { continue };
            tool_calls.push(ToolCall {
                id: fc.get("id").and_then(Value::as_str).map(str::to_string),
                name: name.to_string(),
                arguments: fc.get("args").cloned().unwrap_or_else(|| json!({})),
            });
        }
    }
    let stopped =
        candidate.get("finishReason").and_then(Value::as_str).filter(|r| parts.is_empty() && *r != "STOP");
    if let Some(reason) = stopped {
        text = format!("(The model stopped without an answer: {reason}.)");
    }
    let usage = v.get("usageMetadata").filter(|u| u.is_object()).map(|u| {
        let n = |k: &str| u.get(k).and_then(Value::as_u64).unwrap_or(0);
        Usage {
            input_tokens: n("promptTokenCount"),
            output_tokens: n("candidatesTokenCount") + n("thoughtsTokenCount"),
        }
    });
    let raw = if parts.is_empty() { None } else { Some(Value::Array(parts)) };
    Ok(ChatResponse { text: text.trim().to_string(), tool_calls, usage, raw })
}

pub(crate) async fn chat(
    http: &Http,
    base: &str,
    api_key: Option<&str>,
    req: &ChatRequest,
) -> Result<ChatResponse, ApiError> {
    let model = model_path(&req.model)?;
    let body = request_body(req);
    let v = http
        .post_json(&format!("{base}/v1beta/models/{model}:generateContent"), headers(api_key)?, &body)
        .await?;
    parse_response(&v)
}

pub(crate) async fn list_models(
    http: &Http,
    base: &str,
    _config: &ProviderConfig,
    api_key: Option<&str>,
) -> Result<Vec<String>, ApiError> {
    let mut out = Vec::new();
    let mut token: Option<String> = None;
    for _ in 0..10 {
        let mut url = format!("{base}/v1beta/models?pageSize=1000");
        if let Some(t) = &token {
            url.push_str("&pageToken=");
            url.push_str(&crate::anthropic::query_escape(t));
        }
        let v = http.get_json(&url, headers(api_key)?).await?;
        let models = v
            .get("models")
            .and_then(Value::as_array)
            .ok_or_else(|| ApiError::Decode("no model list".into()))?;
        for m in models {
            let supports_chat = m
                .get("supportedGenerationMethods")
                .and_then(Value::as_array)
                .is_none_or(|a| a.iter().any(|x| x.as_str() == Some("generateContent")));
            if !supports_chat {
                continue;
            }
            if let Some(name) = m.get("name").and_then(Value::as_str) {
                out.push(name.trim_start_matches("models/").to_string());
            }
        }
        token = v.get("nextPageToken").and_then(Value::as_str).filter(|t| !t.is_empty()).map(str::to_string);
        if token.is_none() {
            break;
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wire::{ToolOutput, ToolSpec};

    #[test]
    fn body_shape_and_schema_sanitizing() {
        let req = ChatRequest {
            model: "gemini-x".into(),
            system: "sys".into(),
            messages: vec![
                Msg::user_text("hi"),
                Msg::Assistant {
                    text: String::new(),
                    tool_calls: vec![ToolCall { id: None, name: "t".into(), arguments: json!({"a":1}) }],
                    raw: None,
                },
                Msg::ToolResults(vec![ToolOutput {
                    call_id: None,
                    name: "t".into(),
                    content: json!([1, 2]),
                    is_error: false,
                    image: None,
                }]),
            ],
            tools: vec![
                ToolSpec {
                    name: "t".into(),
                    description: "d".into(),
                    parameters: json!({"type":"object","additionalProperties":false,
                        "properties":{"a":{"type":"integer","default":3,"minimum":0}}}),
                },
                ToolSpec {
                    name: "u".into(),
                    description: "e".into(),
                    parameters: json!({"type":"object","properties":{}}),
                },
            ],
            max_tokens: 1000,
            json_output: true,
        };
        let b = request_body(&req);
        assert_eq!(b["systemInstruction"]["parts"][0]["text"], "sys");
        assert_eq!(b["contents"][1]["role"], "model");
        assert_eq!(b["contents"][1]["parts"][0]["functionCall"]["name"], "t");
        assert_eq!(b["contents"][2]["parts"][0]["functionResponse"]["response"]["result"], json!([1, 2]));
        let decl = &b["tools"][0]["functionDeclarations"][0];
        assert!(decl["parameters"].get("additionalProperties").is_none());
        assert!(decl["parameters"]["properties"]["a"].get("default").is_none());
        assert_eq!(decl["parameters"]["properties"]["a"]["minimum"], 0);
        assert!(b["tools"][0]["functionDeclarations"][1].get("parameters").is_none());
        assert_eq!(b["generationConfig"]["responseMimeType"], "application/json");
    }

    #[test]
    fn parse_parts() {
        let v = json!({"candidates":[{"content":{"role":"model","parts":[
            {"text":"thinking","thought":true},
            {"text":"Done"},
            {"functionCall":{"name":"get_stats","args":{}},"thoughtSignature":"sig"}]},"finishReason":"STOP"}],
            "usageMetadata":{"promptTokenCount":10,"candidatesTokenCount":3,"thoughtsTokenCount":2}});
        let r = parse_response(&v).unwrap();
        assert_eq!(r.text, "Done");
        assert_eq!(r.tool_calls.len(), 1);
        assert_eq!(r.usage, Some(Usage { input_tokens: 10, output_tokens: 5 }));
        assert_eq!(r.raw.unwrap()[2]["thoughtSignature"], "sig");
        assert!(parse_response(&json!({"promptFeedback":{"blockReason":"SAFETY"}})).is_err());
        assert!(model_path("models/gemini-2.5-flash").is_ok());
        assert!(model_path("../x").is_err());
    }
}
