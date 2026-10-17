//! stdio ↔ Streamable HTTP bridge (`kasnak-mcp --app`): lets stdio-only MCP clients (e.g.
//! Claude Desktop) use the MCP server of the running desktop app.
//!
//! Messages are forwarded unchanged, one at a time. The bridge keeps the client's `initialize`
//! request; when the app restarted or the token was regenerated (connection refused, 401, or
//! 404 for the session) it re-reads the connection file, opens a new session with that
//! request and retries once, so the client keeps working without a restart. Requests that
//! still fail are answered with JSON-RPC errors that explain what to do.

use crate::config::read_connection_file;
use crate::protocol::{code, error_response, is_initialize_request};
use crate::stdio::{LineRead, MAX_LINE, read_line_limited, write_message};
use bytes::Bytes;
use http_body_util::{BodyExt, Full, Limited};
use hyper::header;
use hyper::{Method, Request, StatusCode, Uri};
use hyper_util::client::legacy::Client;
use hyper_util::client::legacy::connect::HttpConnector;
use hyper_util::rt::TokioExecutor;
use kasnak_core::{Error, Result};
use serde_json::{Value, json};
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncWrite, BufReader};

/// Largest accepted response body (bytes; previews are base64 PNGs).
const MAX_RESPONSE: usize = 128 * 1024 * 1024;
/// Request id the bridge uses when it re-initializes on its own.
const REINIT_ID: &str = "kasnak-bridge-reinitialize";
/// Time allowed to open a TCP connection to the server.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);

/// Bridge stdin/stdout to the Streamable HTTP MCP server at `url` (only `http://`), sending
/// `Authorization: Bearer <token>`. Returns when stdin closes. Diagnostics go to stderr.
pub async fn bridge_stdio_to_http(url: &str, token: &str) -> Result<()> {
    let bridge = Bridge::new(url, token, false)?;
    bridge.run(tokio::io::stdin(), tokio::io::stdout()).await
}

/// Bridge stdin/stdout to the running desktop app, found through
/// [`crate::connection_file`]. Fails at once with a message for the user when the app is not
/// running or its MCP server is off.
pub async fn bridge_stdio_to_app() -> Result<()> {
    let bridge = Bridge::to_app().await?;
    bridge.run(tokio::io::stdin(), tokio::io::stdout()).await
}

/// Message for "cannot reach the app".
fn not_running(url: &str) -> String {
    format!(
        "Kasnak is not running, or its MCP server is off (cannot connect to {url}). Start Kasnak \
         and turn on \"Let AI apps use Kasnak (MCP)\" in its Settings, then try again."
    )
}

#[derive(Debug)]
enum BridgeError {
    Connect(String),
    Unauthorized,
    SessionExpired,
    Http(StatusCode, String),
    Invalid(String),
}

impl BridgeError {
    fn retryable(&self) -> bool {
        matches!(self, BridgeError::Connect(_) | BridgeError::Unauthorized | BridgeError::SessionExpired)
    }

    fn message(&self, url: &str) -> String {
        match self {
            BridgeError::Connect(_) => not_running(url),
            BridgeError::Unauthorized => "Kasnak rejected the access token (it may have been regenerated). \
                Copy the current configuration from Kasnak's MCP settings and restart this AI app."
                .to_string(),
            BridgeError::SessionExpired => {
                "The Kasnak MCP session expired; reconnect this AI app.".to_string()
            }
            BridgeError::Http(status, body) => format!("Kasnak MCP server answered HTTP {status}: {body}"),
            BridgeError::Invalid(m) => format!("Invalid answer from the Kasnak MCP server: {m}"),
        }
    }
}

/// Messages of one HTTP exchange.
struct Reply {
    messages: Vec<Value>,
    session: Option<String>,
}

/// Validate a server URL; `local` additionally requires a loopback host.
fn parse_url(url: &str, local: bool) -> Result<Uri> {
    let uri: Uri =
        url.trim().parse().map_err(|e| Error::Invalid(format!("invalid MCP server URL {url:?}: {e}")))?;
    if uri.scheme_str() != Some("http") || uri.host().is_none() {
        return Err(Error::Unsupported(format!("the bridge needs an http:// URL, got {url:?}")));
    }
    let host = uri.host().unwrap_or_default().to_ascii_lowercase();
    if local && !matches!(host.as_str(), "127.0.0.1" | "localhost" | "[::1]" | "::1") {
        return Err(Error::Invalid(format!("refusing to send the Kasnak token to a non-local URL: {url}")));
    }
    Ok(uri)
}

/// Parse a `text/event-stream` body into its JSON `data` messages.
fn parse_sse(body: &str) -> Vec<Value> {
    let mut out = Vec::new();
    let mut data = String::new();
    let flush = |data: &mut String, out: &mut Vec<Value>| {
        if !data.trim().is_empty()
            && let Ok(v) = serde_json::from_str(data)
        {
            out.push(v);
        }
        data.clear();
    };
    for line in body.lines() {
        if line.is_empty() {
            flush(&mut data, &mut out);
        } else if let Some(rest) = line.strip_prefix("data:") {
            if !data.is_empty() {
                data.push('\n');
            }
            data.push_str(rest.strip_prefix(' ').unwrap_or(rest));
        }
    }
    flush(&mut data, &mut out);
    out
}

/// JSON-RPC error replies for every request in `msg` (notifications and responses get none).
fn error_replies(msg: &Value, message: &str) -> Vec<Value> {
    let reply = |m: &Value| {
        if m.get("result").is_some() || m.get("error").is_some() {
            return None;
        }
        m.get("id").map(|id| error_response(id.clone(), code::SERVER_UNAVAILABLE, message))
    };
    match msg {
        Value::Array(items) => {
            let replies: Vec<Value> = items.iter().filter_map(reply).collect();
            if replies.is_empty() { Vec::new() } else { vec![Value::Array(replies)] }
        }
        m => reply(m).into_iter().collect(),
    }
}

pub(crate) struct Bridge {
    /// Re-read the app's connection file when the server is lost.
    app: bool,
    url: Uri,
    url_text: String,
    token: String,
    client: Client<HttpConnector, Full<Bytes>>,
    session: Option<String>,
    protocol_version: Option<String>,
    /// The client's `initialize` request (replayed to open a new session).
    init: Option<Value>,
}

impl Bridge {
    pub(crate) fn new(url: &str, token: &str, app: bool) -> Result<Self> {
        let uri = parse_url(url, app)?;
        let mut connector = HttpConnector::new();
        connector.set_connect_timeout(Some(CONNECT_TIMEOUT));
        connector.set_nodelay(true);
        Ok(Bridge {
            app,
            url: uri,
            url_text: url.trim().to_string(),
            token: token.to_string(),
            client: Client::builder(TokioExecutor::new()).build(connector),
            session: None,
            protocol_version: None,
            init: None,
        })
    }

    /// Bridge to the app named by the connection file; checks that it is reachable.
    pub(crate) async fn to_app() -> Result<Self> {
        let info = read_connection_file()?;
        let bridge = Bridge::new(&info.url, &info.token, true)?;
        let host = bridge.url.host().unwrap_or("127.0.0.1").trim_matches(['[', ']']).to_string();
        let port = bridge.url.port_u16().unwrap_or(80);
        let reachable =
            tokio::time::timeout(CONNECT_TIMEOUT, tokio::net::TcpStream::connect((host.as_str(), port)))
                .await;
        if !matches!(reachable, Ok(Ok(_))) {
            return Err(Error::Io(not_running(&bridge.url_text)));
        }
        Ok(bridge)
    }

    /// Forward messages from `reader` to the server and its replies to `writer` until EOF.
    pub(crate) async fn run<R, W>(mut self, reader: R, mut writer: W) -> Result<()>
    where
        R: AsyncRead + Unpin,
        W: AsyncWrite + Unpin,
    {
        let mut reader = BufReader::new(reader);
        let mut line = Vec::new();
        loop {
            match read_line_limited(&mut reader, &mut line, MAX_LINE).await? {
                LineRead::Eof => break,
                LineRead::TooLong => {
                    let e = error_response(Value::Null, code::PARSE_ERROR, "Parse error: message too long");
                    write_message(&mut writer, &e).await?;
                    continue;
                }
                LineRead::Line => {}
            }
            let text = line.trim_ascii();
            if text.is_empty() {
                continue;
            }
            let msg: Value = match serde_json::from_slice(text) {
                Ok(v) => v,
                Err(e) => {
                    let e = error_response(Value::Null, code::PARSE_ERROR, format!("Parse error: {e}"));
                    write_message(&mut writer, &e).await?;
                    continue;
                }
            };
            for reply in self.forward(msg).await {
                write_message(&mut writer, &reply).await?;
            }
        }
        self.close().await;
        Ok(())
    }

    /// Send one message (or batch); returns what to write back to the client.
    async fn forward(&mut self, msg: Value) -> Vec<Value> {
        let init = is_initialize_request(&msg);
        if init {
            self.init = Some(msg.clone());
            self.session = None;
            self.protocol_version = None;
        }
        let mut retried = false;
        loop {
            let error = match self.post(&msg).await {
                Ok(reply) => {
                    if init {
                        self.adopt_session(&reply);
                    }
                    return reply.messages;
                }
                Err(e) => e,
            };
            if retried || !error.retryable() {
                return self.fail(&msg, &error);
            }
            retried = true;
            self.refresh_target();
            if !init && self.init.is_some() {
                // The app restarted or the token changed: open a new session first.
                if let Err(e) = self.reinitialize().await {
                    return self.fail(&msg, &e);
                }
            }
        }
    }

    fn fail(&self, msg: &Value, error: &BridgeError) -> Vec<Value> {
        let text = error.message(&self.url_text);
        match error {
            BridgeError::Connect(detail) => eprintln!("kasnak-mcp: {text} ({detail})"),
            _ => eprintln!("kasnak-mcp: {text}"),
        }
        error_replies(msg, &text)
    }

    fn adopt_session(&mut self, reply: &Reply) {
        self.session = reply.session.clone();
        self.protocol_version = reply
            .messages
            .iter()
            .find_map(|m| m.pointer("/result/protocolVersion").and_then(Value::as_str))
            .map(str::to_string);
    }

    /// Pick up a new URL/token from the app's connection file.
    fn refresh_target(&mut self) {
        if !self.app {
            return;
        }
        let Ok(info) = read_connection_file() else { return };
        if let Ok(url) = parse_url(&info.url, true) {
            self.url = url;
            self.url_text = info.url.trim().to_string();
            self.token = info.token;
        }
    }

    /// Open a new session by replaying the client's `initialize`.
    async fn reinitialize(&mut self) -> std::result::Result<(), BridgeError> {
        let Some(mut init) = self.init.clone() else { return Err(BridgeError::SessionExpired) };
        init["id"] = json!(REINIT_ID);
        self.session = None;
        self.protocol_version = None;
        let reply = self.post(&init).await?;
        if !reply.messages.iter().any(|m| m.get("result").is_some()) {
            return Err(BridgeError::Invalid("re-initialization was refused".into()));
        }
        self.adopt_session(&reply);
        self.post(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"})).await?;
        Ok(())
    }

    fn request(&self, method: Method, body: Bytes) -> std::result::Result<Request<Full<Bytes>>, BridgeError> {
        let mut req = Request::builder()
            .method(method)
            .uri(self.url.clone())
            .header(header::CONTENT_TYPE, "application/json")
            .header(header::ACCEPT, "application/json, text/event-stream")
            .header(header::AUTHORIZATION, format!("Bearer {}", self.token));
        if let Some(s) = &self.session {
            req = req.header("mcp-session-id", s);
        }
        if let Some(v) = &self.protocol_version {
            req = req.header("mcp-protocol-version", v);
        }
        req.body(Full::new(body)).map_err(|e| BridgeError::Invalid(e.to_string()))
    }

    async fn post(&self, msg: &Value) -> std::result::Result<Reply, BridgeError> {
        let body = serde_json::to_vec(msg).map_err(|e| BridgeError::Invalid(e.to_string()))?;
        let req = self.request(Method::POST, Bytes::from(body))?;
        let resp = self.client.request(req).await.map_err(|e| BridgeError::Connect(e.to_string()))?;
        let status = resp.status();
        let session = resp.headers().get("mcp-session-id").and_then(|v| v.to_str().ok()).map(str::to_string);
        let sse = resp
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v.to_ascii_lowercase().starts_with("text/event-stream"));
        let body = Limited::new(resp.into_body(), MAX_RESPONSE)
            .collect()
            .await
            .map_err(|e| BridgeError::Invalid(format!("reading the answer failed: {e}")))?
            .to_bytes();
        match status {
            StatusCode::OK => {
                let messages = if sse {
                    parse_sse(&String::from_utf8_lossy(&body))
                } else {
                    vec![serde_json::from_slice(&body).map_err(|e| BridgeError::Invalid(e.to_string()))?]
                };
                Ok(Reply { messages, session })
            }
            StatusCode::ACCEPTED | StatusCode::NO_CONTENT => Ok(Reply { messages: Vec::new(), session }),
            StatusCode::UNAUTHORIZED => Err(BridgeError::Unauthorized),
            StatusCode::NOT_FOUND if self.session.is_some() => Err(BridgeError::SessionExpired),
            _ => {
                let text: String = String::from_utf8_lossy(&body).trim().chars().take(300).collect();
                Err(BridgeError::Http(status, text))
            }
        }
    }

    /// End the HTTP session (best effort).
    async fn close(&self) {
        if self.session.is_none() {
            return;
        }
        if let Ok(mut req) = self.request(Method::DELETE, Bytes::new()) {
            req.headers_mut().remove(header::CONTENT_TYPE);
            let _ = tokio::time::timeout(Duration::from_secs(2), self.client.request(req)).await;
        }
    }
}

#[cfg(test)]
mod unit {
    use super::*;

    #[test]
    fn sse_bodies_are_split_into_messages() {
        let body = "event: message\r\ndata: {\"a\":1}\r\n\r\nid: 2\ndata: {\"b\":\ndata: 2}\n\n: comment\n";
        assert_eq!(parse_sse(body), vec![json!({"a": 1}), json!({"b": 2})]);
    }

    #[test]
    fn error_replies_only_for_requests() {
        let req = json!({"jsonrpc": "2.0", "id": 7, "method": "tools/list"});
        let note = json!({"jsonrpc": "2.0", "method": "notifications/initialized"});
        let r = error_replies(&req, "down");
        assert_eq!(r.len(), 1);
        assert_eq!(r[0]["id"], 7);
        assert_eq!(r[0]["error"]["code"], code::SERVER_UNAVAILABLE);
        assert!(error_replies(&note, "down").is_empty());
        let batch = error_replies(&json!([req, note]), "down");
        assert_eq!(batch.len(), 1);
        assert_eq!(batch[0].as_array().map(Vec::len), Some(1));
    }

    #[test]
    fn app_urls_must_be_local_http() {
        assert!(parse_url("http://127.0.0.1:4000/mcp", true).is_ok());
        assert!(parse_url("http://localhost:4000/mcp", true).is_ok());
        assert!(parse_url("http://[::1]:4000/mcp", true).is_ok());
        assert!(parse_url("http://example.com/mcp", true).is_err());
        assert!(parse_url("https://127.0.0.1/mcp", true).is_err());
        assert!(parse_url("http://example.com/mcp", false).is_ok());
    }
}
