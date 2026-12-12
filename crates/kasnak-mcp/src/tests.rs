//! In-process tests: protocol, stdio framing, HTTP security, bridge, callbacks.
//!
//! Tests that need real tools check `tools_available()` first, so they also pass against a
//! `kasnak-tools` stub (and print a note).

use crate::bridge::Bridge;
use crate::config::{read_connection_file_from, write_connection_file_to};
use crate::http::{authorized, constant_time_eq, host_allowed, origin_allowed};
use crate::protocol::{Core, LATEST_PROTOCOL_VERSION, code, tool_result, tool_to_mcp};
use crate::stdio::{LineRead, read_line_limited, serve_io};
use crate::time::format_rfc3339;
use crate::*;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use kasnak_core::{Command, Design, FillParams, Object, Path, Shape, StitchKind};
use kasnak_tools::{ToolDef, ToolOptions, ToolOutput};
use serde_json::{Value, json};
use std::sync::Mutex;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};

// ----- helpers ---------------------------------------------------------------------------

fn tools_available() -> bool {
    let ok = !kasnak_tools::definitions(&ToolOptions { vision: true, files: false }).is_empty();
    if !ok {
        eprintln!("note: kasnak-tools offers no tools yet; tool-dependent checks skipped");
    }
    ok
}

fn rect_object(name: &str) -> Object {
    let mut o = Object::new(
        Shape::Path { path: Path::rect(-10.0, -6.0, 20.0, 12.0) },
        StitchKind::Fill(FillParams::default()),
        0,
    );
    o.name = name.to_string();
    o
}

/// EngineAccess that records `changed()` calls.
#[derive(Default)]
struct FakeAccess {
    engine: Mutex<Engine>,
    changes: Mutex<Vec<(u64, Option<String>, String)>>,
    selection: Vec<ObjectId>,
}

impl FakeAccess {
    fn with_object() -> Self {
        let a = FakeAccess::default();
        a.engine
            .lock()
            .unwrap()
            .apply(Command::AddObject { object: rect_object("Box"), index: None })
            .unwrap();
        a
    }

    fn revision(&self) -> u64 {
        self.engine.lock().unwrap().revision()
    }

    fn changes(&self) -> Vec<(u64, Option<String>, String)> {
        self.changes.lock().unwrap().clone()
    }
}

impl EngineAccess for FakeAccess {
    fn with_engine(&self, f: &mut dyn FnMut(&mut Engine)) {
        // Must not be called while `changed` runs (would deadlock a real host).
        let mut e = self.engine.try_lock().expect("engine is free");
        f(&mut e);
    }

    fn selection(&self) -> Vec<ObjectId> {
        self.selection.clone()
    }

    fn changed(&self, revision: u64, label: Option<&str>, tool: &str) {
        // The engine must be released by now.
        assert!(self.engine.try_lock().is_ok(), "changed() called while the engine is held");
        self.changes.lock().unwrap().push((revision, label.map(str::to_string), tool.to_string()));
    }
}

fn request(id: i64, method: &str, params: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params})
}

async fn rpc(core: &Core, id: i64, method: &str, params: Value) -> Value {
    let reply = core.handle_value(request(id, method, params)).await.expect("a reply");
    assert_eq!(reply["id"], id, "{reply}");
    reply
}

async fn call_tool(core: &Core, id: i64, name: &str, args: Value) -> Value {
    let r = rpc(core, id, "tools/call", json!({"name": name, "arguments": args})).await;
    r["result"].clone()
}

fn text_of(result: &Value) -> String {
    result["content"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|c| c["type"] == "text")
        .filter_map(|c| c["text"].as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

// ----- protocol --------------------------------------------------------------------------

#[tokio::test]
async fn initialize_negotiates_version_and_describes_server() {
    let core = Core::new(Arc::new(SharedEngine::default()), false);
    let r = rpc(&core, 1, "initialize", json!({"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "t", "version": "1"}})).await;
    let res = &r["result"];
    assert_eq!(res["protocolVersion"], "2025-06-18");
    assert_eq!(res["serverInfo"]["name"], "kasnak");
    assert_eq!(res["capabilities"]["tools"]["listChanged"], false);
    assert_eq!(res["capabilities"]["resources"]["subscribe"], false);
    assert!(res["instructions"].as_str().is_some_and(|s| s.contains("kasnak://design")));
    for v in SUPPORTED_PROTOCOL_VERSIONS {
        let r = rpc(&core, 2, "initialize", json!({"protocolVersion": v})).await;
        assert_eq!(r["result"]["protocolVersion"], *v);
    }
    let r = rpc(&core, 3, "initialize", json!({"protocolVersion": "1999-01-01"})).await;
    assert_eq!(r["result"]["protocolVersion"], LATEST_PROTOCOL_VERSION);
}

#[tokio::test]
async fn json_rpc_edge_cases() {
    let core = Core::new(Arc::new(SharedEngine::default()), false);
    assert_eq!(rpc(&core, 1, "ping", json!({})).await["result"], json!({}));
    // Missing params are fine.
    let r = core.handle_value(json!({"jsonrpc": "2.0", "id": "s", "method": "ping"})).await.unwrap();
    assert_eq!(r["id"], "s");
    assert_eq!(rpc(&core, 2, "nope/nothing", json!({})).await["error"]["code"], code::METHOD_NOT_FOUND);
    assert_eq!(core.handle_bytes(b"{oops").await.unwrap()["error"]["code"], code::PARSE_ERROR);
    let r = core.handle_value(json!({"jsonrpc": "1.0", "id": 4, "method": "ping"})).await.unwrap();
    assert_eq!(r["error"]["code"], code::INVALID_REQUEST);
    assert_eq!(r["id"], 4);
    let r =
        core.handle_value(json!({"jsonrpc": "2.0", "id": 5, "method": "ping", "params": [1]})).await.unwrap();
    assert_eq!(r["error"]["code"], code::INVALID_PARAMS);
    let r = core.handle_value(json!({"jsonrpc": "2.0", "id": {"x": 1}, "method": "ping"})).await.unwrap();
    assert_eq!(r["error"]["code"], code::INVALID_REQUEST);
    assert_eq!(r["id"], Value::Null);
    // Notifications and client responses get no reply.
    assert!(
        core.handle_value(json!({"jsonrpc": "2.0", "method": "notifications/initialized"})).await.is_none()
    );
    assert!(core.handle_value(json!({"jsonrpc": "2.0", "id": 9, "result": {}})).await.is_none());
    // Batches.
    let batch = json!([request(10, "ping", json!({})), {"jsonrpc": "2.0", "method": "notifications/initialized"}, request(11, "tools/list", json!({}))]);
    let r = core.handle_value(batch).await.unwrap();
    let ids: Vec<&Value> = r.as_array().unwrap().iter().map(|m| &m["id"]).collect();
    assert_eq!(ids, [&json!(10), &json!(11)]);
    assert_eq!(core.handle_value(json!([])).await.unwrap()["error"]["code"], code::INVALID_REQUEST);
    assert_eq!(rpc(&core, 12, "prompts/list", json!({})).await["result"]["prompts"], json!([]));
    assert_eq!(
        rpc(&core, 13, "resources/templates/list", json!({})).await["result"]["resourceTemplates"],
        json!([])
    );
}

#[test]
fn tool_definitions_map_to_mcp_tools() {
    let def = ToolDef {
        name: "delete_objects".into(),
        title: "Delete objects".into(),
        description: "Delete.".into(),
        input_schema: json!({"properties": {"ids": {"type": "array"}}, "required": ["ids"]}),
        read_only: false,
        destructive: true,
    };
    let t = tool_to_mcp(&def);
    assert_eq!(t["name"], "delete_objects");
    assert_eq!(t["title"], "Delete objects");
    assert_eq!(t["inputSchema"]["type"], "object");
    assert_eq!(t["inputSchema"]["required"], json!(["ids"]));
    assert_eq!(t["annotations"]["readOnlyHint"], false);
    assert_eq!(t["annotations"]["destructiveHint"], true);
    let ro = ToolDef { read_only: true, destructive: false, input_schema: json!(null), ..def.clone() };
    let t = tool_to_mcp(&ro);
    assert_eq!(t["annotations"]["readOnlyHint"], true);
    assert_eq!(t["annotations"]["destructiveHint"], false);
    assert_eq!(t["inputSchema"], json!({"type": "object", "properties": {}}));
    let edit = ToolDef { read_only: false, destructive: false, ..def };
    assert_eq!(tool_to_mcp(&edit)["annotations"]["destructiveHint"], false);
}

#[test]
fn tool_results_carry_text_changes_and_images() {
    let out = ToolOutput {
        text: "{\"ok\":true}".into(),
        changes: vec!["'Box': fill → satin".into()],
        ..Default::default()
    };
    let r = tool_result(&out, false);
    assert_eq!(r["isError"], false);
    let text = text_of(&r);
    assert!(text.starts_with("{\"ok\":true}") && text.contains("- 'Box': fill → satin"), "{text}");
    assert_eq!(text_of(&tool_result(&out, true)), "{\"ok\":true}", "terse: no change lines");
    let out = ToolOutput { text: String::new(), image_png: Some(vec![1, 2, 3]), ..Default::default() };
    let r = tool_result(&out, false);
    assert_eq!(r["content"].as_array().unwrap().len(), 1);
    assert_eq!(r["content"][0]["type"], "image");
    assert_eq!(r["content"][0]["mimeType"], "image/png");
    assert_eq!(BASE64.decode(r["content"][0]["data"].as_str().unwrap()).unwrap(), vec![1, 2, 3]);
}

#[tokio::test]
async fn tools_list_matches_the_tool_set() {
    let core = Core::new(Arc::new(SharedEngine::default()), false);
    let r = rpc(&core, 1, "tools/list", json!({})).await;
    let tools = r["result"]["tools"].as_array().unwrap().clone();
    let defs = kasnak_tools::definitions(&ToolOptions { vision: true, files: false });
    assert_eq!(tools.len(), defs.len());
    for (t, d) in tools.iter().zip(&defs) {
        assert_eq!(t["name"], d.name);
        assert_eq!(t["inputSchema"]["type"], "object");
        assert_eq!(t["annotations"]["readOnlyHint"], d.read_only);
    }
    if tools_available() {
        let names: Vec<&str> = tools.iter().filter_map(|t| t["name"].as_str()).collect();
        assert!(names.contains(&"list_objects") && names.contains(&"render_preview"), "{names:?}");
        // File tools only when asked for.
        let with_files = Core::new(Arc::new(SharedEngine::default()), true);
        let r = rpc(&with_files, 2, "tools/list", json!({})).await;
        assert!(r["result"]["tools"].as_array().unwrap().len() > tools.len());
    }
}

#[tokio::test]
async fn unknown_tools_and_bad_arguments_are_protocol_errors() {
    let core = Core::new(Arc::new(SharedEngine::default()), false);
    let r = rpc(&core, 1, "tools/call", json!({"name": "no_such_tool", "arguments": {}})).await;
    assert_eq!(r["error"]["code"], code::INVALID_PARAMS);
    assert!(r["error"]["message"].as_str().unwrap().contains("no_such_tool"));
    let r = rpc(&core, 2, "tools/call", json!({"arguments": {}})).await;
    assert_eq!(r["error"]["code"], code::INVALID_PARAMS);
    let r = rpc(&core, 3, "tools/call", json!({"name": "list_objects", "arguments": [1]})).await;
    assert_eq!(r["error"]["code"], code::INVALID_PARAMS);
}

#[tokio::test]
async fn a_terse_batch_is_one_change_with_a_short_answer() {
    let access = Arc::new(FakeAccess::default());
    let core = Core::new(access.clone(), false);
    let steps = json!([
        {"tool": "add_shape", "args": {"shape": "rect", "width": 20}},
        {"tool": "set_thread", "args": {"ids": ["$0.added.0"], "color": "#123456"}}
    ]);
    let r = call_tool(&core, 1, "batch", json!({"steps": steps, "terse": true})).await;
    assert_eq!(r["isError"], false, "{r}");
    let v: Value = serde_json::from_str(&text_of(&r)).unwrap();
    assert_eq!(v["added"].as_array().unwrap().len(), 1, "{v}");
    assert_eq!(access.changes().len(), 1, "one host notification");
    let label = access.engine.lock().unwrap().undo_label().map(str::to_string);
    assert!(label.as_deref().is_some_and(|l| l.starts_with("Batch")), "{label:?}");
    // A misspelt argument is refused, not ignored.
    let r = call_tool(&core, 2, "add_shape", json!({"shape": "rect", "widht": 20})).await;
    assert_eq!(r["isError"], true);
    assert!(text_of(&r).contains("`widht`"), "{r}");
}

#[tokio::test]
async fn tool_calls_change_the_document_and_notify_the_host() {
    if !tools_available() {
        return;
    }
    let access = Arc::new(FakeAccess::default());
    let core = Core::new(access.clone(), false);
    let before = access.revision();

    // Read-only: no change, no callback.
    let r = call_tool(&core, 1, "list_objects", json!({})).await;
    assert_eq!(r["isError"], false, "{r}");
    assert!(access.changes().is_empty());

    // Mutating: one undo step, one callback with the label, after the engine was released.
    let r = call_tool(&core, 2, "add_shape", json!({"shape": "rect", "width": 20, "height": 10})).await;
    assert_eq!(r["isError"], false, "{r}");
    let changes = access.changes();
    assert_eq!(changes.len(), 1, "{changes:?}");
    let (revision, label, tool) = &changes[0];
    assert_eq!(*revision, access.revision());
    assert!(*revision > before);
    assert!(label.is_some());
    assert_eq!(tool, "add_shape");
    {
        let e = access.engine.lock().unwrap();
        assert_eq!(e.design().objects.len(), 1);
        assert_eq!(e.undo_label(), label.as_deref());
    }

    // Tool errors are results with isError, nothing applied, no callback.
    let rev = access.revision();
    let r = call_tool(&core, 3, "add_shape", json!({"shape": "hexagram-of-doom"})).await;
    assert_eq!(r["isError"], true, "{r}");
    assert!(!text_of(&r).is_empty());
    assert_eq!(access.revision(), rev);
    assert_eq!(access.changes().len(), 1);

    // Undo changes the revision without a command: still a callback.
    let r = call_tool(&core, 4, "undo", json!({})).await;
    assert_eq!(r["isError"], false, "{r}");
    let changes = access.changes();
    assert_eq!(changes.len(), 2, "{changes:?}");
    assert_eq!(changes[1].0, access.revision());
    assert_eq!(changes[1].2, "undo");
    assert_eq!(access.engine.lock().unwrap().design().objects.len(), 0);

    // Activity log, newest first.
    let log = core.activity();
    let tools: Vec<(&str, bool)> = log.iter().map(|a| (a.tool.as_str(), a.ok)).collect();
    assert_eq!(tools, [("undo", true), ("add_shape", false), ("add_shape", true), ("list_objects", true)]);
    assert!(log[2].change.is_some());
    assert!(log[0].change.is_some());
    assert!(log[3].change.is_none());
    assert!(log.iter().all(|a| a.at.ends_with('Z') && a.at.len() == 20));
}

#[tokio::test]
async fn render_preview_returns_an_image() {
    if !tools_available() {
        return;
    }
    let core = Core::new(Arc::new(FakeAccess::with_object()), false);
    let r = call_tool(&core, 1, "render_preview", json!({"size_px": 256})).await;
    assert_eq!(r["isError"], false, "{r}");
    let image =
        r["content"].as_array().unwrap().iter().find(|c| c["type"] == "image").expect("image content");
    let png = BASE64.decode(image["data"].as_str().unwrap()).unwrap();
    assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
}

#[tokio::test]
async fn resources_list_and_read() {
    let core = Core::new(Arc::new(FakeAccess::with_object()), false);
    let r = rpc(&core, 1, "resources/list", json!({})).await;
    let uris: Vec<&str> =
        r["result"]["resources"].as_array().unwrap().iter().filter_map(|x| x["uri"].as_str()).collect();
    assert_eq!(uris, ["kasnak://design", "kasnak://design/summary", "kasnak://design/preview.png"]);

    let r = rpc(&core, 2, "resources/read", json!({"uri": "kasnak://design"})).await;
    let c = &r["result"]["contents"][0];
    assert_eq!(c["mimeType"], "application/json");
    let design: Design = serde_json::from_str(c["text"].as_str().unwrap()).unwrap();
    assert_eq!(design.objects.len(), 1);

    let r = rpc(&core, 3, "resources/read", json!({"uri": "kasnak://design/summary"})).await;
    assert!(!r["result"]["contents"][0]["text"].as_str().unwrap().is_empty());

    let r = rpc(&core, 4, "resources/read", json!({"uri": "kasnak://design/preview.png"})).await;
    let c = &r["result"]["contents"][0];
    assert_eq!(c["mimeType"], "image/png");
    let png = BASE64.decode(c["blob"].as_str().unwrap()).unwrap();
    assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");

    let r = rpc(&core, 5, "resources/read", json!({"uri": "kasnak://nothing"})).await;
    assert_eq!(r["error"]["code"], code::RESOURCE_NOT_FOUND);
    let empty = Core::new(Arc::new(SharedEngine::default()), false);
    let r = rpc(&empty, 6, "resources/read", json!({"uri": "kasnak://design/preview.png"})).await;
    assert_eq!(r["error"]["code"], code::INTERNAL_ERROR);
    assert!(r["error"]["message"].as_str().unwrap().contains("empty"));
}

#[test]
fn shared_engine_hooks_and_selection() {
    let calls = Arc::new(Mutex::new(Vec::new()));
    let c = calls.clone();
    let shared = SharedEngine::new(Engine::new()).on_change(move |rev, label, tool| {
        c.lock().unwrap().push((rev, label.map(str::to_string), tool.to_string()));
    });
    let id = rect_object("x").id;
    shared.set_selection(vec![id]);
    assert_eq!(shared.selection(), vec![id]);
    let mut seen = 0;
    shared.with_engine(&mut |e| seen = e.revision());
    assert_eq!(seen, shared.engine().lock().unwrap().revision());
    shared.changed(7, Some("Add object"), "add_shape");
    assert_eq!(calls.lock().unwrap()[0], (7, Some("Add object".to_string()), "add_shape".to_string()));
}

#[test]
fn activity_log_is_a_ring_buffer_newest_first() {
    let log = ActivityLog::default();
    for i in 0..(ACTIVITY_CAPACITY + 10) {
        log.push(Activity { at: format_rfc3339(0), tool: format!("t{i}"), ok: true, change: None });
    }
    let s = log.snapshot();
    assert_eq!(s.len(), ACTIVITY_CAPACITY);
    assert_eq!(s[0].tool, format!("t{}", ACTIVITY_CAPACITY + 9));
    assert_eq!(s[ACTIVITY_CAPACITY - 1].tool, "t10");
    let json = serde_json::to_value(&s[0]).unwrap();
    assert_eq!(
        json,
        json!({"at": "1970-01-01T00:00:00Z", "tool": format!("t{}", ACTIVITY_CAPACITY + 9), "ok": true, "change": null})
    );
}

#[test]
fn rfc3339_formatting() {
    assert_eq!(format_rfc3339(0), "1970-01-01T00:00:00Z");
    assert_eq!(format_rfc3339(951_782_400), "2000-02-29T00:00:00Z");
    assert_eq!(format_rfc3339(1_792_240_496), "2026-10-17T12:34:56Z");
    assert_eq!(format_rfc3339(-1), "1969-12-31T23:59:59Z");
    assert_eq!(format_rfc3339(4_102_444_799), "2099-12-31T23:59:59Z");
}

// ----- stdio -----------------------------------------------------------------------------

#[tokio::test]
async fn stdio_uses_newline_delimited_json() {
    let core = Arc::new(Core::new(Arc::new(SharedEngine::default()), false));
    let (client, server) = tokio::io::duplex(1 << 16);
    let (server_read, server_write) = tokio::io::split(server);
    let serve = tokio::spawn(serve_io(core, server_read, server_write));
    let (client_read, mut client_write) = tokio::io::split(client);
    let input = concat!(
        "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\",\"params\":{\"protocolVersion\":\"2025-06-18\"}}\n",
        "\n",
        "{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\r\n",
        "{not json\n",
        "{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"tools/list\"}\n",
        "{\"jsonrpc\":\"2.0\",\"id\":3,\"method\":\"resources/read\",\"params\":{\"uri\":\"kasnak://design\"}}\n",
        "{\"jsonrpc\":\"2.0\",\"id\":4,\"method\":\"ping\"}",
    );
    client_write.write_all(input.as_bytes()).await.unwrap();
    client_write.shutdown().await.unwrap();
    drop(client_write);
    let mut lines = BufReader::new(client_read).lines();
    let mut replies = Vec::new();
    while let Some(line) = lines.next_line().await.unwrap() {
        assert!(!line.trim().is_empty());
        replies.push(serde_json::from_str::<Value>(&line).expect("each line is one JSON message"));
    }
    serve.await.unwrap().unwrap();
    assert_eq!(replies.len(), 5, "{replies:?}");
    let mut ids: Vec<String> = replies.iter().map(|r| r["id"].to_string()).collect();
    ids.sort();
    assert_eq!(ids, ["1", "2", "3", "4", "null"]);
    let parse_error = replies.iter().find(|r| r["id"].is_null()).unwrap();
    assert_eq!(parse_error["error"]["code"], code::PARSE_ERROR);
    // The design JSON (with its own newlines escaped) still fits on one line.
    let design = replies.iter().find(|r| r["id"] == 3).unwrap();
    assert!(design["result"]["contents"][0]["text"].as_str().unwrap().starts_with('{'));
}

#[tokio::test]
async fn stdio_runs_engine_requests_in_arrival_order() {
    if !tools_available() {
        return;
    }
    let core = Arc::new(Core::new(Arc::new(SharedEngine::default()), false));
    let (client, server) = tokio::io::duplex(1 << 20);
    let (server_read, server_write) = tokio::io::split(server);
    let serve = tokio::spawn(serve_io(core, server_read, server_write));
    let (client_read, mut client_write) = tokio::io::split(client);
    let mut input = String::new();
    for i in 0..5 {
        let call = request(
            i,
            "tools/call",
            json!({"name": "add_shape", "arguments": {"shape": "rect", "x": i * 5}}),
        );
        input.push_str(&format!("{call}\n"));
    }
    input.push_str(&format!("{}\n", request(10, "resources/read", json!({"uri": "kasnak://design"}))));
    client_write.write_all(input.as_bytes()).await.unwrap();
    client_write.shutdown().await.unwrap();
    let mut lines = BufReader::new(client_read).lines();
    let mut replies = Vec::new();
    while let Some(line) = lines.next_line().await.unwrap() {
        replies.push(serde_json::from_str::<Value>(&line).unwrap());
    }
    serve.await.unwrap().unwrap();
    let ids: Vec<i64> = replies.iter().filter_map(|r| r["id"].as_i64()).collect();
    assert_eq!(ids, [0, 1, 2, 3, 4, 10]);
    let design = replies.last().unwrap()["result"]["contents"][0]["text"].as_str().unwrap();
    let design: Design = serde_json::from_str(design).unwrap();
    assert_eq!(design.objects.len(), 5);
}

#[tokio::test]
async fn line_reader_limits_length() {
    let data = b"short\nthis line is far too long\nok\nlast";
    let mut r = BufReader::with_capacity(4, &data[..]);
    let mut buf = Vec::new();
    assert_eq!(read_line_limited(&mut r, &mut buf, 10).await.unwrap(), LineRead::Line);
    assert_eq!(buf, b"short");
    assert_eq!(read_line_limited(&mut r, &mut buf, 10).await.unwrap(), LineRead::TooLong);
    assert_eq!(read_line_limited(&mut r, &mut buf, 10).await.unwrap(), LineRead::Line);
    assert_eq!(buf, b"ok");
    assert_eq!(read_line_limited(&mut r, &mut buf, 10).await.unwrap(), LineRead::Line);
    assert_eq!(buf, b"last");
    assert_eq!(read_line_limited(&mut r, &mut buf, 10).await.unwrap(), LineRead::Eof);
}

// ----- HTTP ------------------------------------------------------------------------------

const TOKEN: &str = "test-token-0123456789abcdef";

/// One raw HTTP/1.1 exchange (`Connection: close`): (status, headers lower-cased, body).
async fn raw_http(
    port: u16,
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: &str,
) -> (u16, String, String) {
    let mut s = tokio::net::TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    let mut req = format!("{method} {path} HTTP/1.1\r\nConnection: close\r\n");
    if !headers.iter().any(|(k, _)| k.eq_ignore_ascii_case("host")) {
        req.push_str(&format!("Host: 127.0.0.1:{port}\r\n"));
    }
    for (k, v) in headers {
        req.push_str(&format!("{k}: {v}\r\n"));
    }
    if !headers.iter().any(|(k, _)| k.eq_ignore_ascii_case("content-length")) {
        req.push_str(&format!("Content-Length: {}\r\n", body.len()));
    }
    req.push_str("\r\n");
    req.push_str(body);
    s.write_all(req.as_bytes()).await.unwrap();
    let mut out = Vec::new();
    let _ = s.read_to_end(&mut out).await;
    let text = String::from_utf8_lossy(&out).into_owned();
    let (head, body) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
    let status = head.split_whitespace().nth(1).and_then(|s| s.parse().ok()).unwrap_or(0);
    (status, head.to_ascii_lowercase(), body.to_string())
}

fn header<'a>(head: &'a str, name: &str) -> Option<&'a str> {
    head.lines().find_map(|l| l.strip_prefix(&format!("{name}: ")))
}

async fn start(access: Arc<dyn EngineAccess>) -> HttpServer {
    start_http(access, HttpOptions { port: 0, token: TOKEN.into(), files: false }).await.unwrap()
}

const INIT: &str = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"test","version":"0"}}}"#;

/// Initialize over HTTP; returns the session id.
async fn http_session(port: u16) -> String {
    let auth = format!("Bearer {TOKEN}");
    let (status, head, body) = raw_http(
        port,
        "POST",
        "/mcp",
        &[("Authorization", &auth), ("Content-Type", "application/json")],
        INIT,
    )
    .await;
    assert_eq!(status, 200, "{head}\n{body}");
    let reply: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(reply["result"]["protocolVersion"], "2025-06-18");
    header(&head, "mcp-session-id").expect("session header").to_string()
}

#[tokio::test]
async fn http_requires_token_session_and_local_origin() {
    let server = start(Arc::new(SharedEngine::default())).await;
    assert!(server.url().starts_with("http://127.0.0.1:") && server.url().ends_with("/mcp"));
    assert!(server.local_addr().ip().is_loopback());
    let port = server.port();
    let auth = format!("Bearer {TOKEN}");
    let json_ct = ("Content-Type", "application/json");
    let ping = r#"{"jsonrpc":"2.0","id":2,"method":"ping"}"#;

    // Token: missing / wrong / wrong scheme → 401.
    let (s, head, _) = raw_http(port, "POST", "/mcp", &[json_ct], INIT).await;
    assert_eq!(s, 401);
    assert!(header(&head, "www-authenticate").is_some_and(|v| v.starts_with("bearer")));
    assert_eq!(
        raw_http(port, "POST", "/mcp", &[json_ct, ("Authorization", "Bearer wrong-token-0123456789")], INIT)
            .await
            .0,
        401
    );
    assert_eq!(
        raw_http(port, "POST", "/mcp", &[json_ct, ("Authorization", &format!("Basic {TOKEN}"))], INIT)
            .await
            .0,
        401
    );
    assert_eq!(
        raw_http(port, "POST", "/mcp", &[json_ct, ("Authorization", &format!("Bearer {TOKEN}x"))], INIT)
            .await
            .0,
        401
    );

    // Origin: foreign → 403 even with the token; loopback origins are fine.
    for origin in [
        "https://evil.example",
        "null",
        "http://localhost.evil.example",
        "http://127.0.0.1.nip.io:80",
        "file://",
    ] {
        let (s, _, _) =
            raw_http(port, "POST", "/mcp", &[json_ct, ("Authorization", &auth), ("Origin", origin)], INIT)
                .await;
        assert_eq!(s, 403, "{origin}");
    }
    for origin in ["http://localhost:5173", "http://127.0.0.1", "https://[::1]:8443"] {
        let (s, _, _) =
            raw_http(port, "POST", "/mcp", &[json_ct, ("Authorization", &auth), ("Origin", origin)], INIT)
                .await;
        assert_eq!(s, 200, "{origin}");
    }
    // DNS rebinding: foreign Host → 403.
    let (s, _, _) = raw_http(
        port,
        "POST",
        "/mcp",
        &[json_ct, ("Authorization", &auth), ("Host", "evil.example:80")],
        INIT,
    )
    .await;
    assert_eq!(s, 403);
    // No CORS headers, ever.
    let (_, head, _) = raw_http(
        port,
        "POST",
        "/mcp",
        &[json_ct, ("Authorization", &auth), ("Origin", "http://localhost:3000")],
        INIT,
    )
    .await;
    assert!(!head.contains("access-control-"), "{head}");

    // Sessions.
    let sid = http_session(port).await;
    let with_session = [json_ct, ("Authorization", auth.as_str()), ("Mcp-Session-Id", sid.as_str())];
    let (s, _, body) = raw_http(port, "POST", "/mcp", &with_session, ping).await;
    assert_eq!(s, 200);
    assert_eq!(serde_json::from_str::<Value>(&body).unwrap()["id"], 2);
    let (s, _, body) =
        raw_http(port, "POST", "/mcp", &with_session, r#"{"jsonrpc":"2.0","id":3,"method":"tools/list"}"#)
            .await;
    assert_eq!(s, 200);
    assert!(serde_json::from_str::<Value>(&body).unwrap()["result"]["tools"].is_array());
    let (s, _, body) = raw_http(
        port,
        "POST",
        "/mcp",
        &with_session,
        r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
    )
    .await;
    assert_eq!((s, body.as_str()), (202, ""));
    assert_eq!(raw_http(port, "POST", "/mcp", &[json_ct, ("Authorization", &auth)], ping).await.0, 400);
    let unknown = [json_ct, ("Authorization", auth.as_str()), ("Mcp-Session-Id", "nope")];
    assert_eq!(raw_http(port, "POST", "/mcp", &unknown, ping).await.0, 404);

    // Other requests.
    assert_eq!(raw_http(port, "POST", "/mcp", &with_session, "{oops").await.0, 400);
    assert_eq!(raw_http(port, "POST", "/other", &with_session, ping).await.0, 404);
    let (s, head, _) = raw_http(port, "GET", "/mcp", &with_session, "").await;
    assert_eq!(s, 405);
    assert!(header(&head, "allow").is_some());
    let text_ct =
        [("Content-Type", "text/plain"), ("Authorization", auth.as_str()), ("Mcp-Session-Id", sid.as_str())];
    assert_eq!(raw_http(port, "POST", "/mcp", &text_ct, ping).await.0, 415);
    let bad_version = [
        json_ct,
        ("Authorization", auth.as_str()),
        ("Mcp-Session-Id", sid.as_str()),
        ("MCP-Protocol-Version", "1.0"),
    ];
    assert_eq!(raw_http(port, "POST", "/mcp", &bad_version, ping).await.0, 400);
    let good_version = [
        json_ct,
        ("Authorization", auth.as_str()),
        ("Mcp-Session-Id", sid.as_str()),
        ("MCP-Protocol-Version", "2025-06-18"),
    ];
    assert_eq!(raw_http(port, "POST", "/mcp", &good_version, ping).await.0, 200);
    let huge = [
        json_ct,
        ("Authorization", auth.as_str()),
        ("Mcp-Session-Id", sid.as_str()),
        ("Content-Length", "999999999"),
    ];
    assert_eq!(raw_http(port, "POST", "/mcp", &huge, "").await.0, 413);

    // DELETE ends the session.
    assert_eq!(raw_http(port, "DELETE", "/mcp", &with_session, "").await.0, 204);
    assert_eq!(raw_http(port, "POST", "/mcp", &with_session, ping).await.0, 404);

    // New token: the old one stops working, sessions end.
    let sid = http_session(port).await;
    assert!(server.set_token("short".into()).is_err());
    server.set_token("another-token-0123456789".into()).unwrap();
    assert_eq!(server.session_count(), 0);
    let old = [json_ct, ("Authorization", auth.as_str()), ("Mcp-Session-Id", sid.as_str())];
    assert_eq!(raw_http(port, "POST", "/mcp", &old, ping).await.0, 401);
    let (s, _, _) = raw_http(
        port,
        "POST",
        "/mcp",
        &[json_ct, ("Authorization", "Bearer another-token-0123456789")],
        INIT,
    )
    .await;
    assert_eq!(s, 200);

    // Stopping releases the port.
    server.shutdown().await;
    assert!(tokio::net::TcpStream::connect(("127.0.0.1", port)).await.is_err());
}

#[tokio::test]
async fn http_rejects_weak_tokens_and_listens_on_loopback_only() {
    let weak = start_http(
        Arc::new(SharedEngine::default()),
        HttpOptions { port: 0, token: "abc".into(), files: false },
    )
    .await;
    assert!(weak.is_err());
    let server = start(Arc::new(SharedEngine::default())).await;
    // A non-loopback address of this machine (if any) must not reach the server.
    let probe = std::net::UdpSocket::bind("0.0.0.0:0").and_then(|s| s.connect("192.0.2.1:9").map(|_| s));
    if let Ok(ip) = probe.and_then(|s| s.local_addr()).map(|a| a.ip())
        && !ip.is_loopback()
        && !ip.is_unspecified()
    {
        let r = tokio::time::timeout(
            std::time::Duration::from_secs(3),
            tokio::net::TcpStream::connect((ip, server.port())),
        )
        .await;
        assert!(!matches!(r, Ok(Ok(_))), "server reachable on {ip}");
    }
    // Debug output never shows the token.
    let options = HttpOptions { port: 1, token: TOKEN.into(), files: true };
    assert!(!format!("{options:?}").contains(TOKEN));
    assert!(HttpOptions::default().token.len() >= 64);
}

#[tokio::test]
async fn http_tool_calls_reach_the_host_and_the_activity_log() {
    if !tools_available() {
        return;
    }
    let access = Arc::new(FakeAccess::default());
    let server = start(access.clone()).await;
    let port = server.port();
    let sid = http_session(port).await;
    let auth = format!("Bearer {TOKEN}");
    let h = [
        ("Content-Type", "application/json"),
        ("Authorization", auth.as_str()),
        ("Mcp-Session-Id", sid.as_str()),
    ];
    let call = r#"{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"add_shape","arguments":{"shape":"ellipse","width":30}}}"#;
    let (s, _, body) = raw_http(port, "POST", "/mcp", &h, call).await;
    assert_eq!(s, 200);
    let reply: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(reply["result"]["isError"], false, "{reply}");
    assert_eq!(access.changes().len(), 1);
    let activity = server.activity();
    assert_eq!(activity.len(), 1);
    assert_eq!(activity[0].tool, "add_shape");
    assert!(activity[0].ok && activity[0].change.is_some());
}

#[test]
fn origin_host_and_token_checks() {
    for ok in ["http://localhost", "http://LOCALHOST:3000", "https://127.0.0.1:1", "http://[::1]:5173"] {
        assert!(origin_allowed(ok.as_bytes()), "{ok}");
    }
    for bad in [
        "null",
        "",
        "localhost",
        "http://evil.com",
        "http://localhost.evil.com",
        "http://127.0.0.1@evil.com",
        "http://localhost:3000/path",
        "chrome-extension://abc",
        "http://localhost:abc",
        "http://[::2]:80",
    ] {
        assert!(!origin_allowed(bad.as_bytes()), "{bad}");
    }
    assert!(host_allowed(b"127.0.0.1:4000") && host_allowed(b"localhost") && host_allowed(b"[::1]:9"));
    assert!(!host_allowed(b"evil.example:4000") && !host_allowed(b"127.0.0.1:x") && !host_allowed(b"\xff"));
    assert!(constant_time_eq(b"abc", b"abc"));
    assert!(!constant_time_eq(b"abc", b"abd") && !constant_time_eq(b"abc", b"abcd"));
    let mut h = hyper::HeaderMap::new();
    assert!(!authorized(&h, TOKEN));
    h.insert("authorization", format!("bearer  {TOKEN}").parse().unwrap());
    assert!(authorized(&h, TOKEN));
}

// ----- bridge ----------------------------------------------------------------------------

/// Run a bridge on in-memory pipes; returns (writer to the bridge, line reader from it).
fn spawn_bridge(
    bridge: Bridge,
) -> (
    tokio::io::WriteHalf<tokio::io::DuplexStream>,
    tokio::io::Lines<BufReader<tokio::io::ReadHalf<tokio::io::DuplexStream>>>,
) {
    let (client, side) = tokio::io::duplex(1 << 20);
    let (side_read, side_write) = tokio::io::split(side);
    tokio::spawn(async move { bridge.run(side_read, side_write).await });
    let (client_read, client_write) = tokio::io::split(client);
    (client_write, BufReader::new(client_read).lines())
}

async fn send_line(w: &mut tokio::io::WriteHalf<tokio::io::DuplexStream>, msg: &Value) {
    let mut line = serde_json::to_vec(msg).unwrap();
    line.push(b'\n');
    w.write_all(&line).await.unwrap();
}

async fn next_reply(
    lines: &mut tokio::io::Lines<BufReader<tokio::io::ReadHalf<tokio::io::DuplexStream>>>,
) -> Value {
    let line = tokio::time::timeout(std::time::Duration::from_secs(20), lines.next_line())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    serde_json::from_str(&line).unwrap()
}

#[tokio::test]
async fn bridge_forwards_stdio_to_http_and_recovers_sessions() {
    let server = start(Arc::new(FakeAccess::with_object())).await;
    let bridge = Bridge::new(server.url(), TOKEN, false).unwrap();
    let (mut w, mut lines) = spawn_bridge(bridge);

    send_line(&mut w, &request(1, "initialize", json!({"protocolVersion": "2025-06-18"}))).await;
    let r = next_reply(&mut lines).await;
    assert_eq!(r["id"], 1);
    assert_eq!(r["result"]["serverInfo"]["name"], "kasnak");
    assert_eq!(server.session_count(), 1);
    send_line(&mut w, &json!({"jsonrpc": "2.0", "method": "notifications/initialized"})).await;
    send_line(&mut w, &request(2, "tools/list", json!({}))).await;
    let r = next_reply(&mut lines).await;
    assert_eq!(r["id"], 2);
    assert!(r["result"]["tools"].is_array());
    send_line(&mut w, &request(3, "resources/read", json!({"uri": "kasnak://design/preview.png"}))).await;
    let r = next_reply(&mut lines).await;
    assert_eq!(r["result"]["contents"][0]["mimeType"], "image/png");

    // The server forgets the session (e.g. app restarted): the bridge re-initializes.
    server.set_token(TOKEN.into()).unwrap();
    assert_eq!(server.session_count(), 0);
    send_line(&mut w, &request(4, "ping", json!({}))).await;
    let r = next_reply(&mut lines).await;
    assert_eq!(r["id"], 4);
    assert_eq!(r["result"], json!({}));
    assert_eq!(server.session_count(), 1);

    // Ending stdin closes the session.
    w.shutdown().await.unwrap();
    drop(w);
    assert!(
        tokio::time::timeout(std::time::Duration::from_secs(10), lines.next_line())
            .await
            .unwrap()
            .unwrap()
            .is_none()
    );
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    assert_eq!(server.session_count(), 0);
}

#[tokio::test]
async fn bridge_reports_bad_tokens_and_missing_servers() {
    let server = start(Arc::new(SharedEngine::default())).await;
    let (mut w, mut lines) =
        spawn_bridge(Bridge::new(server.url(), "wrong-token-0123456789", false).unwrap());
    send_line(&mut w, &request(1, "initialize", json!({}))).await;
    let r = next_reply(&mut lines).await;
    assert_eq!(r["id"], 1);
    assert_eq!(r["error"]["code"], code::SERVER_UNAVAILABLE);
    assert!(r["error"]["message"].as_str().unwrap().contains("token"));
    send_line(&mut w, &json!({"jsonrpc": "2.0", "id": 2})).await; // garbage in → still one line out
    let r = next_reply(&mut lines).await;
    assert!(r.get("error").is_some());

    // Nothing listening.
    let port = server.port();
    server.shutdown().await;
    let url = format!("http://127.0.0.1:{port}/mcp");
    let (mut w, mut lines) = spawn_bridge(Bridge::new(&url, TOKEN, false).unwrap());
    send_line(&mut w, &request(7, "initialize", json!({}))).await;
    let r = next_reply(&mut lines).await;
    assert_eq!(r["id"], 7);
    assert!(r["error"]["message"].as_str().unwrap().contains("not running"), "{r}");
    send_line(&mut w, &request(8, "tools/list", json!({}))).await;
    assert_eq!(next_reply(&mut lines).await["id"], 8);
}

// ----- config ----------------------------------------------------------------------------

fn temp_path(name: &str) -> std::path::PathBuf {
    let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    std::env::temp_dir().join(format!("kasnak-mcp-test-{}-{n}", std::process::id())).join(name)
}

#[test]
fn connection_file_round_trip() {
    let path = temp_path("mcp.json");
    let missing = read_connection_file_from(&path).unwrap_err().to_string();
    assert!(missing.contains("not running"), "{missing}");
    let info = ConnectionInfo { url: "http://127.0.0.1:4000/mcp".into(), token: TOKEN.into(), pid: 42 };
    write_connection_file_to(&path, &info).unwrap();
    assert_eq!(read_connection_file_from(&path).unwrap(), info);
    let raw: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(raw, json!({"url": "http://127.0.0.1:4000/mcp", "token": TOKEN, "pid": 42}));
    // Overwrite in place.
    let info2 = ConnectionInfo { pid: 43, ..info };
    write_connection_file_to(&path, &info2).unwrap();
    assert_eq!(read_connection_file_from(&path).unwrap().pid, 43);
    std::fs::write(&path, "{broken").unwrap();
    assert!(read_connection_file_from(&path).is_err());
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
    let default = connection_file();
    if std::env::var_os(CONNECTION_FILE_ENV).is_none()
        && let Some(p) = default
    {
        assert!(p.ends_with(std::path::Path::new("org.kasnak.desktop").join("mcp.json")), "{}", p.display());
    }
}

#[test]
fn tokens_are_random_hex() {
    let a = generate_token();
    let b = generate_token();
    assert_eq!(a.len(), 64);
    assert!(a.bytes().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()));
    assert_ne!(a, b);
}

#[test]
fn client_snippets_are_ready_to_paste() {
    let url = "http://127.0.0.1:47123/mcp";
    let exe = std::path::Path::new(r"C:\Program Files\Kasnak\kasnak-mcp.exe");
    let snippets = client_snippets(url, TOKEN, Some(exe));
    let get = |name: &str| snippets.iter().find(|(c, _)| c == name).map(|(_, t)| t.clone()).unwrap();
    let claude: Value = serde_json::from_str(&get("Claude Desktop")).unwrap();
    assert_eq!(claude["mcpServers"]["kasnak"]["command"], exe.display().to_string());
    assert_eq!(claude["mcpServers"]["kasnak"]["args"], json!(["--app"]));
    let code = get("Claude Code");
    assert_eq!(
        code,
        format!("claude mcp add --transport http kasnak {url} --header \"Authorization: Bearer {TOKEN}\"")
    );
    assert_eq!(get("Claude Code (stdio)"), format!("claude mcp add kasnak -- \"{}\" --app", exe.display()));
    let cursor: Value = serde_json::from_str(&get("Cursor")).unwrap();
    assert_eq!(cursor["mcpServers"]["kasnak"]["url"], url);
    assert_eq!(cursor["mcpServers"]["kasnak"]["headers"]["Authorization"], format!("Bearer {TOKEN}"));
    let vscode: Value = serde_json::from_str(&get("VS Code")).unwrap();
    assert_eq!(vscode["servers"]["kasnak"]["type"], "http");
    let plain = client_snippets(url, TOKEN, None);
    assert!(plain.iter().any(|(_, t)| t.contains("\"command\": \"kasnak-mcp\"")));
}
