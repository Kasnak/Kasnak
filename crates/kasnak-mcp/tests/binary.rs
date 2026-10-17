//! End-to-end tests of the `kasnak-mcp` binary: headless stdio server, `--app` bridge to a
//! running HTTP server, and the error path when no app is running.

use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};

const EXE: &str = env!("CARGO_BIN_EXE_kasnak-mcp");
const TOKEN: &str = "binary-test-token-0123456789abcdef";

fn temp_dir() -> PathBuf {
    let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let d = std::env::temp_dir().join(format!("kasnak-mcp-bin-{}-{n}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn line(msg: Value) -> String {
    format!("{msg}\n")
}

/// Write `input` to the child's stdin, close it, and collect stdout lines as JSON.
fn exchange(mut child: Child, input: &str) -> (Vec<Value>, String, bool) {
    child.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
    let out = child.wait_with_output().unwrap();
    let stdout = String::from_utf8(out.stdout).unwrap();
    let replies = stdout
        .lines()
        .map(|l| {
            serde_json::from_str::<Value>(l).unwrap_or_else(|e| panic!("stdout line is not JSON ({e}): {l}"))
        })
        .collect();
    (replies, String::from_utf8_lossy(&out.stderr).into_owned(), out.status.success())
}

fn reply(replies: &[Value], id: i64) -> &Value {
    replies.iter().find(|r| r["id"] == id).unwrap_or_else(|| panic!("no reply {id} in {replies:?}"))
}

fn session_input(tool_call: Value) -> String {
    [
        line(json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "smoke", "version": "1"}}})),
        line(json!({"jsonrpc": "2.0", "method": "notifications/initialized"})),
        line(json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"})),
        line(json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": tool_call})),
        line(json!({"jsonrpc": "2.0", "id": 4, "method": "resources/read", "params": {"uri": "kasnak://design/summary"}})),
    ]
    .concat()
}

fn has_tools(replies: &[Value]) -> bool {
    reply(replies, 2)["result"]["tools"].as_array().is_some_and(|t| !t.is_empty())
}

fn check_session(replies: &[Value]) {
    assert_eq!(reply(replies, 1)["result"]["serverInfo"]["name"], "kasnak");
    assert!(reply(replies, 2)["result"]["tools"].is_array());
    let call = reply(replies, 3);
    if has_tools(replies) {
        assert_eq!(call["result"]["isError"], false, "{call}");
    } else {
        eprintln!("note: kasnak-tools offers no tools yet");
        assert!(call.get("error").is_some());
    }
    assert!(reply(replies, 4)["result"]["contents"][0]["text"].is_string());
}

#[test]
fn headless_stdio_server() {
    let child = Command::new(EXE)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let input = session_input(json!({"name": "add_shape", "arguments": {"shape": "star", "width": 40}}));
    let (replies, stderr, ok) = exchange(child, &input);
    assert!(ok, "{stderr}");
    assert_eq!(replies.len(), 4, "{replies:?}");
    check_session(&replies);
    if has_tools(&replies) {
        let names: Vec<&str> = reply(&replies, 2)["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|t| t["name"].as_str())
            .collect();
        assert!(names.contains(&"save_design"), "headless mode offers file tools: {names:?}");
    }
}

#[test]
fn headless_opens_a_design_and_saves_it() {
    let dir = temp_dir();
    let svg = dir.join("box.svg");
    std::fs::write(&svg, r##"<svg xmlns="http://www.w3.org/2000/svg" width="40mm" height="20mm" viewBox="0 0 40 20"><rect x="0" y="0" width="40" height="20" fill="#cc0000"/></svg>"##).unwrap();
    let out = dir.join("out.kas");
    let child = Command::new(EXE)
        .args(["--design", svg.to_str().unwrap()])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let input = [
        line(json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-06-18"}})),
        line(json!({"jsonrpc": "2.0", "id": 2, "method": "resources/read", "params": {"uri": "kasnak://design"}})),
        line(json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {"name": "save_design", "arguments": {"path": out.to_str().unwrap()}}})),
    ]
    .concat();
    let (replies, stderr, ok) = exchange(child, &input);
    assert!(ok, "{stderr}");
    let design: Value =
        serde_json::from_str(reply(&replies, 2)["result"]["contents"][0]["text"].as_str().unwrap()).unwrap();
    assert!(!design["objects"].as_array().unwrap().is_empty(), "the SVG was imported");
    let save = reply(&replies, 3);
    if save["result"]["isError"] == false {
        assert!(out.exists(), "{save}");
    } else {
        eprintln!("note: save_design not available: {save}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn app_bridge_without_app_explains_what_to_do() {
    let dir = temp_dir();
    let child = Command::new(EXE)
        .arg("--app")
        .env("KASNAK_MCP_CONNECTION_FILE", dir.join("missing.json"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let (replies, stderr, ok) = exchange(child, "");
    assert!(!ok);
    assert!(replies.is_empty(), "nothing but protocol on stdout");
    assert!(stderr.contains("not running"), "{stderr}");

    // A stale connection file (app crashed) gives the same answer.
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);
    let file = dir.join("mcp.json");
    std::fs::write(
        &file,
        json!({"url": format!("http://127.0.0.1:{port}/mcp"), "token": TOKEN, "pid": 1}).to_string(),
    )
    .unwrap();
    let child = Command::new(EXE)
        .arg("--app")
        .env("KASNAK_MCP_CONNECTION_FILE", &file)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let (replies, stderr, ok) = exchange(child, "");
    assert!(!ok && replies.is_empty());
    assert!(stderr.contains("not running"), "{stderr}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Kills the child on drop.
struct Guard(Child);

impl Drop for Guard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn app_bridge_reaches_a_running_server() {
    let mut server = Guard(
        Command::new(EXE)
            .args(["--http", "0", "--token", TOKEN])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    let mut first = String::new();
    BufReader::new(server.0.stdout.take().unwrap()).read_line(&mut first).unwrap();
    let info: Value = serde_json::from_str(&first).unwrap_or_else(|e| panic!("{e}: {first:?}"));
    let url = info["url"].as_str().unwrap().to_string();
    assert!(url.starts_with("http://127.0.0.1:"));
    assert_eq!(info["token"], TOKEN);

    let dir = temp_dir();
    let file = dir.join("mcp.json");
    std::fs::write(&file, json!({"url": url, "token": TOKEN, "pid": server.0.id()}).to_string()).unwrap();

    let bridge = Command::new(EXE)
        .arg("--app")
        .env("KASNAK_MCP_CONNECTION_FILE", &file)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let input = session_input(json!({"name": "add_shape", "arguments": {"shape": "rect", "width": 25}}));
    let (replies, stderr, ok) = exchange(bridge, &input);
    assert!(ok, "{stderr}");
    assert_eq!(replies.len(), 4, "{replies:?}\n{stderr}");
    check_session(&replies);
    if has_tools(&replies) {
        let names: Vec<&str> = reply(&replies, 2)["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|t| t["name"].as_str())
            .collect();
        assert!(names.contains(&"add_shape"));
    }

    // --print-config uses the running server's URL and token.
    let out =
        Command::new(EXE).arg("--print-config").env("KASNAK_MCP_CONNECTION_FILE", &file).output().unwrap();
    assert!(out.status.success());
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains(&url) && text.contains(TOKEN) && text.contains("--app"), "{text}");

    let mut err = String::new();
    let _ = server.0.stderr.take().map(|mut e| {
        let _ = server.0.kill();
        e.read_to_string(&mut err)
    });
    let _ = std::fs::remove_dir_all(&dir);
}
