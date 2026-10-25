//! End-to-end tests of the providers and the assistant loop against local mock HTTP servers.
//! No real network calls and no real API keys.

use kasnak_ai::{
    AssistantTurn, ChatMessage, ProviderConfig, ProviderKind, Role, Usage, assistant_turn, list_models,
    suggest_regions, test_connection,
};
use kasnak_core::{Command, Design, FillParams, Object, ObjectId, Path, Point, RunParams, Shape, StitchKind};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::Duration;

// ----- mock server ------------------------------------------------------------------------

#[derive(Debug, Clone)]
struct Recorded {
    method: String,
    path: String,
    headers: HashMap<String, String>,
    body: Value,
}

struct Mock {
    url: String,
    requests: Arc<Mutex<Vec<Recorded>>>,
}

impl Mock {
    /// Serve the scripted `(status, body)` responses, one per connection, in order.
    fn start(responses: Vec<(u16, Value)>) -> Mock {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let requests = Arc::new(Mutex::new(Vec::new()));
        let rec = requests.clone();
        std::thread::spawn(move || {
            for (status, body) in responses {
                let Ok((mut stream, _)) = listener.accept() else { return };
                stream.set_read_timeout(Some(Duration::from_secs(10))).ok();
                if let Some(r) = read_request(&mut stream) {
                    rec.lock().unwrap().push(r);
                }
                let text = body.to_string();
                let resp = format!(
                    "HTTP/1.1 {status} Mock\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{text}",
                    text.len()
                );
                stream.write_all(resp.as_bytes()).ok();
                stream.flush().ok();
            }
        });
        Mock { url, requests }
    }

    fn requests(&self) -> Vec<Recorded> {
        self.requests.lock().unwrap().clone()
    }
}

fn read_request(stream: &mut TcpStream) -> Option<Recorded> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 8192];
    let header_end = loop {
        let n = stream.read(&mut chunk).ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(&chunk[..n]);
        if let Some(p) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break p + 4;
        }
    };
    let head = String::from_utf8_lossy(&buf[..header_end]).to_string();
    let mut lines = head.split("\r\n");
    let mut first = lines.next()?.split(' ');
    let method = first.next()?.to_string();
    let path = first.next()?.to_string();
    let headers: HashMap<String, String> = lines
        .filter_map(|l| l.split_once(':'))
        .map(|(k, v)| (k.trim().to_ascii_lowercase(), v.trim().to_string()))
        .collect();
    let len: usize = headers.get("content-length").and_then(|v| v.parse().ok()).unwrap_or(0);
    while buf.len() < header_end + len {
        let n = stream.read(&mut chunk).ok()?;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..n]);
    }
    let body = serde_json::from_slice(&buf[header_end..]).unwrap_or(Value::Null);
    Some(Recorded { method, path, headers, body })
}

// ----- fixtures ---------------------------------------------------------------------------

fn design() -> (Design, ObjectId, ObjectId) {
    let mut d = Design::new();
    let leaf = Object::new(
        Shape::Path { path: Path::rect(-10.0, -5.0, 20.0, 10.0) },
        StitchKind::Fill(FillParams::default()),
        4,
    )
    .with_name("Leaf 1");
    let stem = Object::new(
        Shape::Path { path: Path::polyline(&[Point::new(0.0, 5.0), Point::new(0.0, 25.0)], false) },
        StitchKind::Run(RunParams::default()),
        8,
    )
    .with_name("Stem");
    let ids = (leaf.id, stem.id);
    d.objects.push(leaf);
    d.objects.push(stem);
    (d, ids.0, ids.1)
}

fn config(kind: ProviderKind, url: &str, model: &str, local: bool) -> ProviderConfig {
    ProviderConfig {
        id: "test".into(),
        name: "Test AI".into(),
        kind,
        base_url: url.into(),
        model: model.into(),
        vision_model: None,
        local,
        consented: true,
    }
}

fn ask(text: &str) -> Vec<ChatMessage> {
    vec![ChatMessage { role: Role::User, content: text.into() }]
}

/// Apply the proposal to the original design and check that the selected leaf became satin
/// and nothing else changed.
fn assert_leaf_satin(turn: &AssistantTurn, original: &Design, leaf: ObjectId) {
    let Some(Command::Batch { commands, label }) = &turn.proposal else {
        panic!("no batch proposal: {turn:?}")
    };
    assert!(label.starts_with("AI:"), "{label}");
    assert!(!commands.is_empty());
    let mut after = original.clone();
    kasnak_engine::apply_command(&mut after, turn.proposal.clone().unwrap()).unwrap();
    assert!(matches!(after.object(leaf).unwrap().stitch, StitchKind::Satin(_)));
    assert_eq!(after.objects.len(), original.objects.len());
    assert_eq!(after.objects[1], original.objects[1], "other objects untouched");
    assert_eq!(turn.changes, vec!["'Leaf 1': fill → satin".to_string()]);
}

fn openai_tool_call(id: &str, name: &str, args: Value) -> Value {
    json!({"choices": [{"message": {"role": "assistant", "content": null, "tool_calls": [
        {"id": id, "type": "function", "function": {"name": name, "arguments": args.to_string()}}
    ]}, "finish_reason": "tool_calls"}], "usage": {"prompt_tokens": 100, "completion_tokens": 10}})
}

fn openai_text(text: &str) -> Value {
    json!({"choices": [{"message": {"role": "assistant", "content": text}, "finish_reason": "stop"}],
        "usage": {"prompt_tokens": 120, "completion_tokens": 5}})
}

// ----- OpenAI-compatible ------------------------------------------------------------------

#[tokio::test]
async fn openai_tool_loop_makes_selected_object_satin() {
    let (d, leaf, _) = design();
    let mock = Mock::start(vec![
        (200, openai_tool_call("call_1", "set_stitch_type", json!({"type": "satin"}))),
        (200, openai_text("I changed the leaf to satin.")),
    ]);
    let cfg = config(ProviderKind::OpenAiCompatible, &format!("{}/v1", mock.url), "gpt-4o-test", false);
    let turn = assistant_turn(&cfg, Some("sk-test-123"), &ask("make the selected object satin"), &d, &[leaf])
        .await
        .unwrap();
    assert_eq!(turn.reply, "I changed the leaf to satin.");
    assert_leaf_satin(&turn, &d, leaf);
    assert_eq!(turn.usage, Some(Usage { input_tokens: 220, output_tokens: 15 }));

    // The desktop flow: apply the proposal to the user's document as ONE undo step.
    let mut engine = kasnak_engine::Engine::with_design(d.clone());
    engine.apply(turn.proposal.clone().unwrap()).unwrap();
    assert!(matches!(engine.design().object(leaf).unwrap().stitch, StitchKind::Satin(_)));
    assert_eq!(engine.undo_label(), Some("AI: 'Leaf 1': fill → satin"));
    assert!(engine.undo());
    assert_eq!(engine.design(), &d);
    assert!(!engine.can_undo());

    let reqs = mock.requests();
    assert_eq!(reqs.len(), 2);
    let r = &reqs[0];
    assert_eq!(r.method, "POST");
    assert_eq!(r.path, "/v1/chat/completions");
    assert_eq!(r.headers.get("authorization").map(String::as_str), Some("Bearer sk-test-123"));
    assert_eq!(r.body["model"], "gpt-4o-test");
    let system = r.body["messages"][0]["content"].as_str().unwrap();
    assert!(system.contains("Leaf 1") && system.contains("Selection"), "{system}");
    assert!(system.contains("hoop"), "units/origin explained");
    assert_eq!(r.body["messages"][1]["content"], "make the selected object satin");
    let tools = r.body["tools"].as_array().unwrap();
    let set_type = tools.iter().find(|t| t["function"]["name"] == "set_stitch_type").unwrap();
    assert_eq!(set_type["type"], "function");
    assert_eq!(set_type["function"]["parameters"]["type"], "object");
    // `type`, or `from` to copy another object's stitch settings (wave K1, SE-13).
    let props = &set_type["function"]["parameters"]["properties"];
    assert!(props["type"].is_object() && props["from"].is_object());
    assert!(tools.iter().any(|t| t["function"]["name"] == "render_preview"), "gpt-* is vision capable");

    let msgs = reqs[1].body["messages"].as_array().unwrap();
    assert_eq!(msgs[2]["tool_calls"][0]["id"], "call_1");
    assert_eq!(msgs[3]["role"], "tool");
    assert_eq!(msgs[3]["tool_call_id"], "call_1");
    assert!(msgs[3]["content"].as_str().unwrap().contains("fill → satin"));
}

#[tokio::test]
async fn local_provider_sends_no_key_and_no_consent_needed() {
    let (d, leaf, _) = design();
    let mock = Mock::start(vec![(200, openai_text("Hello! Nothing to change."))]);
    let mut cfg = config(ProviderKind::OpenAiCompatible, &mock.url, "llama3.1", true);
    cfg.consented = false;
    let turn = assistant_turn(&cfg, None, &ask("merhaba"), &d, &[leaf]).await.unwrap();
    assert_eq!(turn.proposal, None);
    assert!(turn.changes.is_empty());
    let reqs = mock.requests();
    assert_eq!(reqs[0].path, "/v1/chat/completions", "/v1 added to a bare host");
    assert!(!reqs[0].headers.contains_key("authorization"));
    let tools = reqs[0].body["tools"].as_array().unwrap();
    assert!(!tools.iter().any(|t| t["function"]["name"] == "render_preview"), "llama3.1 has no vision");
}

#[tokio::test]
async fn invalid_tool_arguments_are_returned_to_the_model() {
    let (d, leaf, stem) = design();
    let mock = Mock::start(vec![
        (
            200,
            openai_tool_call(
                "c1",
                "set_params",
                json!({"ids": ["no-such-object"], "params": {"spacing": 0.3}}),
            ),
        ),
        (200, openai_tool_call("c2", "set_stitch_type", json!({"ids": [stem.to_string()], "type": "fill"}))),
        (
            200,
            openai_tool_call(
                "c3",
                "set_params",
                json!({"ids": [leaf.to_string()], "params": {"bogus": true}}),
            ),
        ),
        (
            200,
            openai_tool_call(
                "c4",
                "set_params",
                json!({"ids": [leaf.to_string()], "params": {"spacing": 0.3}}),
            ),
        ),
        (200, openai_text("Done.")),
    ]);
    let cfg = config(ProviderKind::OpenAiCompatible, &format!("{}/v1", mock.url), "gpt-test", false);
    let turn = assistant_turn(&cfg, Some("k"), &ask("denser leaf"), &d, &[]).await.unwrap();
    let reqs = mock.requests();
    assert_eq!(reqs.len(), 5);
    for (i, needle) in [(1, "unknown object"), (2, "closed shape"), (3, "unknown parameter")] {
        let msgs = reqs[i].body["messages"].as_array().unwrap();
        let tool_msg = msgs.last().unwrap();
        assert_eq!(tool_msg["role"], "tool");
        let content = tool_msg["content"].as_str().unwrap();
        assert!(content.contains("error") && content.contains(needle), "{content}");
    }
    assert_eq!(turn.changes, vec!["'Leaf 1': fill spacing 0.4 → 0.3".to_string()]);
    let mut after = d.clone();
    kasnak_engine::apply_command(&mut after, turn.proposal.unwrap()).unwrap();
    let StitchKind::Fill(p) = &after.object(leaf).unwrap().stitch else { panic!() };
    assert_eq!(p.spacing, 0.3);
    assert_eq!(after.object(stem), d.object(stem));
}

#[tokio::test]
async fn text_protocol_fallback_when_tools_are_unsupported() {
    let (d, leaf, _) = design();
    let call = format!(
        "Sure.\n```json\n{{\"tool_calls\": [{{\"name\": \"set_stitch_type\", \"arguments\": {{\"ids\": [\"{leaf}\"], \"type\": \"satin\"}}}}]}}\n```"
    );
    let mock = Mock::start(vec![
        (400, json!({"error": {"message": "registry.ollama.ai/library/tiny:1b does not support tools"}})),
        (200, openai_text(&call)),
        (200, openai_text("<think>ok</think>Yaprağı saten yaptım.")),
    ]);
    let cfg = config(ProviderKind::OpenAiCompatible, &format!("{}/v1", mock.url), "tiny:1b", true);
    let turn = assistant_turn(&cfg, None, &ask("yaprağı saten yap"), &d, &[]).await.unwrap();
    assert_eq!(turn.reply, "Yaprağı saten yaptım.");
    assert_leaf_satin(&turn, &d, leaf);
    let reqs = mock.requests();
    assert_eq!(reqs.len(), 3);
    assert!(reqs[0].body.get("tools").is_some());
    assert!(reqs[1].body.get("tools").is_none(), "retried without native tools");
    let system = reqs[1].body["messages"][0]["content"].as_str().unwrap();
    assert!(system.contains("text protocol") && system.contains("set_stitch_type"), "{system}");
    let msgs = reqs[2].body["messages"].as_array().unwrap();
    assert_eq!(msgs[2]["role"], "assistant");
    assert!(msgs[2]["content"].as_str().unwrap().contains("tool_calls"));
    assert_eq!(msgs[3]["role"], "user");
    assert!(msgs[3]["content"].as_str().unwrap().starts_with("Tool results:"));
}

#[tokio::test]
async fn loop_stops_after_max_rounds() {
    let (d, leaf, _) = design();
    let responses: Vec<(u16, Value)> = (0..kasnak_ai::MAX_TOOL_ROUNDS)
        .map(|i| (200, openai_tool_call(&format!("c{i}"), "list_objects", json!({}))))
        .collect();
    let mock = Mock::start(responses);
    let cfg = config(ProviderKind::OpenAiCompatible, &format!("{}/v1", mock.url), "gpt-test", false);
    let turn = assistant_turn(&cfg, Some("k"), &ask("loop forever"), &d, &[leaf]).await.unwrap();
    assert_eq!(mock.requests().len(), kasnak_ai::MAX_TOOL_ROUNDS);
    assert!(turn.reply.contains("allowed number of steps"), "{}", turn.reply);
    assert_eq!(turn.proposal, None);
}

// ----- Anthropic --------------------------------------------------------------------------

#[tokio::test]
async fn anthropic_tool_loop() {
    let (d, leaf, _) = design();
    let first = json!({"id": "msg_1", "type": "message", "role": "assistant", "content": [
        {"type": "text", "text": "Changing it."},
        {"type": "tool_use", "id": "toolu_1", "name": "set_stitch_type", "input": {"type": "satin"}}
    ], "stop_reason": "tool_use", "usage": {"input_tokens": 50, "output_tokens": 20}});
    let second = json!({"content": [{"type": "text", "text": "Done, the leaf is satin now."}],
        "stop_reason": "end_turn", "usage": {"input_tokens": 70, "output_tokens": 9}});
    let mock = Mock::start(vec![(200, first.clone()), (200, second)]);
    let cfg = config(ProviderKind::Anthropic, &format!("{}/v1/", mock.url), "claude-test", false);
    let turn = assistant_turn(&cfg, Some("sk-ant-test"), &ask("make this satin"), &d, &[leaf]).await.unwrap();
    assert_eq!(turn.reply, "Done, the leaf is satin now.");
    assert_leaf_satin(&turn, &d, leaf);
    assert_eq!(turn.usage, Some(Usage { input_tokens: 120, output_tokens: 29 }));

    let reqs = mock.requests();
    let r = &reqs[0];
    assert_eq!(r.path, "/v1/messages");
    assert_eq!(r.headers.get("x-api-key").map(String::as_str), Some("sk-ant-test"));
    assert_eq!(r.headers.get("anthropic-version").map(String::as_str), Some("2023-06-01"));
    assert!(!r.headers.contains_key("authorization"));
    assert_eq!(r.body["model"], "claude-test");
    assert!(r.body["max_tokens"].as_u64().unwrap() > 0);
    assert!(r.body["system"].as_str().unwrap().contains("Leaf 1"));
    let tool = r.body["tools"].as_array().unwrap().iter().find(|t| t["name"] == "set_params").unwrap();
    assert_eq!(tool["input_schema"]["type"], "object");
    assert!(tool["input_schema"]["properties"]["params"]["properties"]["spacing"].is_object());

    let msgs = reqs[1].body["messages"].as_array().unwrap();
    assert_eq!(msgs[1]["role"], "assistant");
    assert_eq!(msgs[1]["content"], first["content"], "assistant content echoed verbatim");
    assert_eq!(msgs[2]["role"], "user");
    assert_eq!(msgs[2]["content"][0]["type"], "tool_result");
    assert_eq!(msgs[2]["content"][0]["tool_use_id"], "toolu_1");
    assert!(msgs[2]["content"][0].get("is_error").is_none());
}

#[tokio::test]
async fn scripted_turn_sets_satin_to_fixed_30_degrees() {
    let mut d = Design::new();
    let border = Object::new(
        Shape::Path { path: Path::rect(-20.0, -3.0, 40.0, 6.0) },
        StitchKind::Satin(kasnak_core::SatinParams::default()),
        0,
    )
    .with_name("Border");
    let id = border.id;
    d.objects.push(border);
    let first = json!({"content": [
        {"type": "tool_use", "id": "toolu_a", "name": "set_params", "input": {"params": {"angle_deg": 30}}}
    ], "stop_reason": "tool_use", "usage": {"input_tokens": 10, "output_tokens": 5}});
    let second = json!({"content": [{"type": "text", "text": "The satin now uses a fixed 30° angle."}],
        "usage": {"input_tokens": 12, "output_tokens": 6}});
    let mock = Mock::start(vec![(200, first), (200, second)]);
    let cfg = config(ProviderKind::Anthropic, &mock.url, "claude-test", false);
    let turn =
        assistant_turn(&cfg, Some("k"), &ask("set the satin to a fixed 30° angle"), &d, &[id]).await.unwrap();
    assert_eq!(turn.changes, vec!["'Border': satin angle_deg automatic → 30°".to_string()]);
    let mut after = d.clone();
    kasnak_engine::apply_command(&mut after, turn.proposal.unwrap()).unwrap();
    let StitchKind::Satin(p) = &after.object(id).unwrap().stitch else { panic!() };
    assert_eq!(p.angle_deg, Some(30.0));

    let reqs = mock.requests();
    let system = reqs[0].body["system"].as_str().unwrap();
    assert!(system.contains("FIXED angle") && system.contains("\"angle_deg\":\"auto\""), "{system}");
    let tool = reqs[0].body["tools"].as_array().unwrap().iter().find(|t| t["name"] == "set_params").unwrap();
    assert_eq!(tool["input_schema"]["properties"]["params"]["properties"]["angle_deg"]["nullable"], true);
    let result = &reqs[1].body["messages"][2]["content"][0];
    assert_eq!(result["tool_use_id"], "toolu_a");
    assert!(result["content"][0]["text"].as_str().unwrap().contains("automatic → 30°"));
}

// ----- Gemini -----------------------------------------------------------------------------

#[tokio::test]
async fn gemini_tool_loop() {
    let (d, leaf, _) = design();
    let first = json!({"candidates": [{"content": {"role": "model", "parts": [
        {"functionCall": {"name": "set_stitch_type", "args": {"type": "satin"}}, "thoughtSignature": "sig-1"}
    ]}, "finishReason": "STOP"}], "usageMetadata": {"promptTokenCount": 40, "candidatesTokenCount": 6}});
    let second = json!({"candidates": [{"content": {"role": "model", "parts": [{"text": "Satin it is."}]},
        "finishReason": "STOP"}], "usageMetadata": {"promptTokenCount": 60, "candidatesTokenCount": 4}});
    let mock = Mock::start(vec![(200, first), (200, second)]);
    let cfg = config(ProviderKind::Gemini, &mock.url, "gemini-test", false);
    let turn = assistant_turn(&cfg, Some("AIza-test"), &ask("make this satin"), &d, &[leaf]).await.unwrap();
    assert_eq!(turn.reply, "Satin it is.");
    assert_leaf_satin(&turn, &d, leaf);
    assert_eq!(turn.usage, Some(Usage { input_tokens: 100, output_tokens: 10 }));

    let reqs = mock.requests();
    let r = &reqs[0];
    assert_eq!(r.path, "/v1beta/models/gemini-test:generateContent");
    assert_eq!(r.headers.get("x-goog-api-key").map(String::as_str), Some("AIza-test"));
    assert!(r.body["systemInstruction"]["parts"][0]["text"].as_str().unwrap().contains("Leaf 1"));
    let decls = r.body["tools"][0]["functionDeclarations"].as_array().unwrap();
    let set_type = decls.iter().find(|t| t["name"] == "set_stitch_type").unwrap();
    assert_eq!(set_type["parameters"]["properties"]["type"]["enum"][2], "satin");
    assert!(decls.iter().find(|t| t["name"] == "run_validation").unwrap().get("parameters").is_none());

    let contents = reqs[1].body["contents"].as_array().unwrap();
    assert_eq!(contents[1]["role"], "model");
    assert_eq!(contents[1]["parts"][0]["thoughtSignature"], "sig-1");
    let fr = &contents[2]["parts"][0]["functionResponse"];
    assert_eq!(fr["name"], "set_stitch_type");
    assert_eq!(fr["response"]["ok"], true);
}

// ----- errors -----------------------------------------------------------------------------

#[tokio::test]
async fn http_errors_are_human_readable() {
    let (d, leaf, _) = design();
    let cases: Vec<(u16, Value, &str)> = vec![
        (401, json!({"error": {"message": "Incorrect API key provided: sk-secret"}}), "API key rejected"),
        (429, json!({"error": {"message": "Rate limit reached"}}), "Rate limit"),
        (
            404,
            json!({"error": {"message": "The model `nope` does not exist"}}),
            "Model 'gpt-test' was not found",
        ),
        (500, json!({"error": "boom"}), "Try again later"),
    ];
    for (status, body, expected) in cases {
        let mock = Mock::start(vec![(status, body)]);
        let cfg = config(ProviderKind::OpenAiCompatible, &format!("{}/v1", mock.url), "gpt-test", false);
        let err =
            assistant_turn(&cfg, Some("sk-secret"), &ask("hi"), &d, &[leaf]).await.unwrap_err().to_string();
        assert!(err.contains(expected), "{status}: {err}");
        assert!(!err.contains("sk-secret"), "key leaked: {err}");
    }
}

#[tokio::test]
async fn connection_refused_on_local_provider_mentions_ollama() {
    let port = {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        l.local_addr().unwrap().port()
    };
    let mut cfg =
        config(ProviderKind::OpenAiCompatible, &format!("http://127.0.0.1:{port}/v1"), "llama3.1", true);
    cfg.id = "ollama".into();
    cfg.name = "Ollama (this computer)".into();
    let err = list_models(&cfg, None).await.unwrap_err().to_string();
    assert!(err.contains("Is Ollama running?"), "{err}");
}

#[tokio::test]
async fn cloud_without_consent_or_key_sends_nothing() {
    let (d, leaf, _) = design();
    let mock = Mock::start(vec![(200, openai_text("should not be called"))]);
    let mut cfg = config(ProviderKind::Anthropic, &mock.url, "claude-test", false);
    cfg.consented = false;
    let err = assistant_turn(&cfg, Some("k"), &ask("hi"), &d, &[leaf]).await.unwrap_err().to_string();
    assert!(err.contains("consent"), "{err}");
    cfg.consented = true;
    let err = assistant_turn(&cfg, None, &ask("hi"), &d, &[leaf]).await.unwrap_err().to_string();
    assert!(err.contains("needs an API key"), "{err}");
    let err = assistant_turn(&cfg, Some("k"), &[], &d, &[leaf]).await.unwrap_err().to_string();
    assert!(err.contains("user message"), "{err}");
    assert!(mock.requests().is_empty());
}

// ----- models and connection test ---------------------------------------------------------

#[tokio::test]
async fn list_models_for_each_provider() {
    let mock =
        Mock::start(vec![(200, json!({"object": "list", "data": [{"id": "b-model"}, {"id": "a-model"}]}))]);
    let cfg = config(ProviderKind::OpenAiCompatible, &format!("{}/v1", mock.url), "a-model", true);
    assert_eq!(list_models(&cfg, None).await.unwrap(), vec!["a-model", "b-model"]);
    assert_eq!(mock.requests()[0].path, "/v1/models");
    assert_eq!(mock.requests()[0].method, "GET");

    let mock = Mock::start(vec![
        (
            200,
            json!({"data": [{"id": "claude-a", "type": "model"}], "has_more": true, "last_id": "claude-a"}),
        ),
        (
            200,
            json!({"data": [{"id": "claude-b", "type": "model"}], "has_more": false, "last_id": "claude-b"}),
        ),
    ]);
    let cfg = config(ProviderKind::Anthropic, &mock.url, "claude-a", false);
    assert_eq!(list_models(&cfg, Some("k")).await.unwrap(), vec!["claude-a", "claude-b"]);
    let reqs = mock.requests();
    assert!(reqs[0].path.starts_with("/v1/models"));
    assert!(reqs[1].path.contains("after_id=claude-a"));
    assert_eq!(reqs[0].headers.get("x-api-key").map(String::as_str), Some("k"));

    let mock = Mock::start(vec![(
        200,
        json!({"models": [
            {"name": "models/gemini-x", "supportedGenerationMethods": ["generateContent", "countTokens"]},
            {"name": "models/embedding-y", "supportedGenerationMethods": ["embedContent"]}
        ]}),
    )]);
    let cfg = config(ProviderKind::Gemini, &mock.url, "gemini-x", false);
    assert_eq!(list_models(&cfg, Some("k")).await.unwrap(), vec!["gemini-x"]);
    assert!(mock.requests()[0].path.starts_with("/v1beta/models"));
}

#[tokio::test]
async fn connection_test_messages() {
    let mock = Mock::start(vec![(200, json!({"data": [{"id": "llama3.1:latest"}]}))]);
    let cfg = config(ProviderKind::OpenAiCompatible, &format!("{}/v1", mock.url), "llama3.1", true);
    let msg = test_connection(&cfg, None).await.unwrap();
    assert!(msg.contains("Connected") && msg.contains("llama3.1"), "{msg}");

    let mock = Mock::start(vec![(200, json!({"data": [{"id": "other"}]}))]);
    let cfg = config(ProviderKind::OpenAiCompatible, &format!("{}/v1", mock.url), "llama3.1", true);
    let err = test_connection(&cfg, None).await.unwrap_err().to_string();
    assert!(err.contains("not found") && err.contains("other"), "{err}");

    // No /models endpoint: falls back to a tiny chat request.
    let mock = Mock::start(vec![(404, json!({"error": "not found"})), (200, openai_text("OK"))]);
    let cfg = config(ProviderKind::OpenAiCompatible, &format!("{}/v1", mock.url), "m", true);
    let msg = test_connection(&cfg, None).await.unwrap();
    assert!(msg.contains("answered"), "{msg}");
    assert_eq!(mock.requests()[1].path, "/v1/chat/completions");

    let mock = Mock::start(vec![(
        401,
        json!({"error": {"type": "authentication_error", "message": "invalid x-api-key"}}),
    )]);
    let cfg = config(ProviderKind::Anthropic, &mock.url, "claude-test", false);
    let err = test_connection(&cfg, Some("bad")).await.unwrap_err().to_string();
    assert!(err.contains("API key rejected"), "{err}");
}

// ----- vision suggestions -----------------------------------------------------------------

#[tokio::test]
async fn region_suggestions_send_the_image() {
    let (d, leaf, stem) = design();
    let answer = json!({"regions": [
        {"id": leaf.to_string(), "stitch": "fill", "angle_deg": 30, "order": 1, "reason": "large area"},
        {"id": stem.to_string(), "stitch": "satin", "order": 2, "reason": "thin stroke"}
    ]});
    let mock = Mock::start(vec![(200, openai_text(&answer.to_string()))]);
    let cfg = config(ProviderKind::OpenAiCompatible, &format!("{}/v1", mock.url), "llava", true);
    let png = b"\x89PNG\r\n\x1a\n0000";
    let s = suggest_regions(&cfg, None, png, &d, &[]).await.unwrap();
    assert_eq!(s.suggestions.len(), 2);
    assert_eq!(s.suggestions[0].angle_deg, Some(30.0));
    let content = &mock.requests()[0].body["messages"][1]["content"];
    assert!(content[1]["image_url"]["url"].as_str().unwrap().starts_with("data:image/png;base64,"));
    let (cmd, changes) = kasnak_ai::suggestions_to_command(&d, &s.suggestions);
    assert!(cmd.is_some());
    assert!(changes.iter().any(|c| c.contains("Stem") && c.contains("satin")), "{changes:?}");

    let cfg = config(ProviderKind::OpenAiCompatible, &format!("{}/v1", mock.url), "llama3.1", true);
    let err = suggest_regions(&cfg, None, png, &d, &[]).await.unwrap_err().to_string();
    assert!(err.contains("cannot look at images"), "{err}");
}

// ----- misc -------------------------------------------------------------------------------

#[test]
fn assistant_future_is_send() {
    fn assert_send<T: Send>(_: &T) {}
    let (d, _, _) = design();
    let cfg = kasnak_ai::default_providers().remove(0);
    let msgs = ask("hi");
    let fut = assistant_turn(&cfg, None, &msgs, &d, &[]);
    assert_send(&fut);
    let fut2 = test_connection(&cfg, None);
    assert_send(&fut2);
    let fut3 = suggest_regions(&cfg, None, b"", &d, &[]);
    assert_send(&fut3);
    let assets = kasnak_ai::document_assets(&kasnak_engine::Engine::with_design(d.clone()));
    let fut4 = kasnak_ai::assistant_turn_with_assets(&cfg, None, &msgs, &d, &[], &assets);
    assert_send(&fut4);
}

#[test]
fn presets_serialize_like_the_typescript_contract() {
    let presets = kasnak_ai::default_providers();
    assert_eq!(presets.len(), 5);
    let v = serde_json::to_value(&presets[0]).unwrap();
    assert_eq!(v["kind"], "open_ai_compatible");
    assert_eq!(v["vision_model"], Value::Null);
    let turn = AssistantTurn { reply: "x".into(), proposal: None, changes: vec![], usage: None };
    let v = serde_json::to_value(&turn).unwrap();
    assert!(v.get("proposal").is_some() && v.get("usage").is_some());
}

/// Touches the real OS keychain: run manually with `cargo test -p kasnak-ai -- --ignored`.
#[test]
#[ignore]
fn keychain_roundtrip() {
    let id = format!("kasnak-test-{}", ObjectId::new_v4().simple());
    assert_eq!(kasnak_ai::load_api_key(&id).unwrap(), None);
    kasnak_ai::store_api_key(&id, "test-key-not-real").unwrap();
    assert_eq!(kasnak_ai::load_api_key(&id).unwrap().as_deref(), Some("test-key-not-real"));
    kasnak_ai::delete_api_key(&id).unwrap();
    assert_eq!(kasnak_ai::load_api_key(&id).unwrap(), None);
    kasnak_ai::delete_api_key(&id).unwrap();
}

#[test]
fn keychain_rejects_bad_input_without_touching_the_keychain() {
    assert!(kasnak_ai::store_api_key("", "k").is_err());
    assert!(kasnak_ai::store_api_key("x", "   ").is_err());
}
