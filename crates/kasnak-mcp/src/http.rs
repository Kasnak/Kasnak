//! Streamable HTTP transport (MCP 2025-03-26 and later) on `127.0.0.1`.
//!
//! ## Security model
//! - Binds the IPv4 loopback address only; connections from other addresses are dropped.
//! - Every request needs `Authorization: Bearer <token>` (constant-time comparison) → else 401.
//! - A present `Origin` header must be a loopback origin (`http(s)://localhost|127.0.0.1|[::1]`
//!   with any port) → else 403. Requests without `Origin` (local tools) are fine. A present
//!   `Host` header must name a loopback host (DNS-rebinding defence) → else 403.
//! - No CORS headers at all: browsers cannot read responses or send the token cross-origin.
//! - Bodies over [`MAX_BODY`] → 413; at most [`MAX_CONNECTIONS`] connections and
//!   [`MAX_SESSIONS`] sessions; slow request headers time out.
//!
//! ## Protocol
//! Single endpoint `/mcp`. `POST` carries one JSON-RPC message (or batch) and is answered with
//! `application/json` (requests) or `202 Accepted` (notifications/responses only). `initialize`
//! creates a session (`Mcp-Session-Id` header); later requests must send it (missing → 400,
//! unknown/expired → 404). `DELETE` ends a session. `GET` (server-initiated SSE stream) is not
//! offered → 405.

use crate::protocol::{Core, SUPPORTED_PROTOCOL_VERSIONS, code, error_response, is_initialize_request};
use crate::{Activity, EngineAccess, generate_token};
use bytes::Bytes;
use http_body_util::{BodyExt, Full, LengthLimitError, Limited};
use hyper::body::Incoming;
use hyper::header::{self, HeaderMap, HeaderValue};
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper::{Method, Request, Response, StatusCode};
use hyper_util::rt::{TokioIo, TokioTimer};
use kasnak_core::{Error, Result};
use std::collections::HashMap;
use std::convert::Infallible;
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};
use tokio::net::TcpListener;
use tokio::sync::Semaphore;
use tokio::task::{JoinHandle, JoinSet};

/// Largest accepted request body (bytes).
pub const MAX_BODY: usize = 16 * 1024 * 1024;
/// Most simultaneous connections; further connections are closed at once.
pub const MAX_CONNECTIONS: usize = 32;
/// Most sessions kept; the least recently used one is dropped beyond this.
pub const MAX_SESSIONS: usize = 64;
/// Shortest accepted token (characters).
pub const MIN_TOKEN_LEN: usize = 16;
/// Path of the MCP endpoint.
pub const ENDPOINT_PATH: &str = "/mcp";

/// Time allowed for a client to send request headers.
const HEADER_TIMEOUT: Duration = Duration::from_secs(30);

const SESSION_HEADER: &str = "mcp-session-id";
const VERSION_HEADER: &str = "mcp-protocol-version";

/// Options of [`start_http`].
#[derive(Clone, PartialEq, Eq)]
pub struct HttpOptions {
    /// TCP port on 127.0.0.1; `0` = any free port (see [`HttpServer::url`]).
    pub port: u16,
    /// Bearer token clients must send (at least [`MIN_TOKEN_LEN`] characters; see
    /// [`generate_token`]).
    pub token: String,
    /// Offer the file-system tools (open/save/export by path).
    pub files: bool,
}

impl Default for HttpOptions {
    /// Any free port, a fresh token, no file tools.
    fn default() -> Self {
        HttpOptions { port: 0, token: generate_token(), files: false }
    }
}

impl std::fmt::Debug for HttpOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HttpOptions")
            .field("port", &self.port)
            .field("token", &"<redacted>")
            .field("files", &self.files)
            .finish()
    }
}

struct Session {
    last_used: Instant,
}

struct State {
    core: Core,
    token: RwLock<String>,
    sessions: Mutex<HashMap<String, Session>>,
}

impl State {
    fn token(&self) -> String {
        self.token.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn new_session(&self) -> String {
        let id = generate_token()[..32].to_string();
        let mut sessions = self.sessions.lock().unwrap_or_else(|e| e.into_inner());
        while sessions.len() >= MAX_SESSIONS {
            let Some(oldest) = sessions.iter().min_by_key(|(_, s)| s.last_used).map(|(k, _)| k.clone())
            else {
                break;
            };
            sessions.remove(&oldest);
        }
        sessions.insert(id.clone(), Session { last_used: Instant::now() });
        id
    }

    /// Mark a session used; false when it does not exist.
    fn touch_session(&self, id: &str) -> bool {
        let mut sessions = self.sessions.lock().unwrap_or_else(|e| e.into_inner());
        match sessions.get_mut(id) {
            Some(s) => {
                s.last_used = Instant::now();
                true
            }
            None => false,
        }
    }

    fn end_session(&self, id: &str) -> bool {
        self.sessions.lock().unwrap_or_else(|e| e.into_inner()).remove(id).is_some()
    }
}

/// A running MCP HTTP server. Dropping it (or [`HttpServer::stop`]) stops it.
pub struct HttpServer {
    url: String,
    addr: SocketAddr,
    state: Arc<State>,
    task: Mutex<Option<JoinHandle<()>>>,
}

impl HttpServer {
    /// Endpoint URL, e.g. `http://127.0.0.1:47123/mcp`.
    pub fn url(&self) -> &str {
        &self.url
    }

    /// Bound address (always 127.0.0.1).
    pub fn local_addr(&self) -> SocketAddr {
        self.addr
    }

    /// Bound port.
    pub fn port(&self) -> u16 {
        self.addr.port()
    }

    /// Current bearer token.
    pub fn token(&self) -> String {
        self.state.token()
    }

    /// Replace the token (e.g. "regenerate token"): clients using the old one get 401 from now
    /// on, and all sessions end. Tokens shorter than [`MIN_TOKEN_LEN`] are rejected.
    pub fn set_token(&self, token: String) -> Result<()> {
        check_token(&token)?;
        *self.state.token.write().unwrap_or_else(|e| e.into_inner()) = token;
        self.state.sessions.lock().unwrap_or_else(|e| e.into_inner()).clear();
        Ok(())
    }

    /// Recent tool calls, newest first (at most [`crate::ACTIVITY_CAPACITY`]).
    pub fn activity(&self) -> Vec<Activity> {
        self.state.core.activity()
    }

    /// Number of open MCP sessions.
    pub fn session_count(&self) -> usize {
        self.state.sessions.lock().unwrap_or_else(|e| e.into_inner()).len()
    }

    /// Stop accepting connections and close open ones. Idempotent; does not wait (the port is
    /// released shortly after — use [`HttpServer::shutdown`] to wait for it).
    pub fn stop(&self) {
        if let Some(task) = self.task.lock().unwrap_or_else(|e| e.into_inner()).take() {
            task.abort();
        }
    }

    /// Stop and wait until the listening socket is closed (the port can be reused).
    pub async fn shutdown(self) {
        let task = self.task.lock().unwrap_or_else(|e| e.into_inner()).take();
        if let Some(task) = task {
            task.abort();
            let _ = task.await;
        }
    }
}

impl Drop for HttpServer {
    fn drop(&mut self) {
        self.stop();
    }
}

impl std::fmt::Debug for HttpServer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HttpServer").field("url", &self.url).finish_non_exhaustive()
    }
}

fn check_token(token: &str) -> Result<()> {
    if token.chars().count() < MIN_TOKEN_LEN || token.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(Error::Invalid(format!(
            "the MCP token must be at least {MIN_TOKEN_LEN} characters without spaces"
        )));
    }
    Ok(())
}

/// Start the MCP server on `127.0.0.1:<options.port>` serving `access`. Must be called inside a
/// tokio runtime; the server runs on it until stopped or dropped.
pub async fn start_http(access: Arc<dyn EngineAccess>, options: HttpOptions) -> Result<HttpServer> {
    check_token(&options.token)?;
    let listener = TcpListener::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, options.port)))
        .await
        .map_err(|e| Error::Io(format!("cannot listen on 127.0.0.1:{}: {e}", options.port)))?;
    let addr = listener.local_addr()?;
    let state = Arc::new(State {
        core: Core::new(access, options.files),
        token: RwLock::new(options.token),
        sessions: Mutex::new(HashMap::new()),
    });
    let task = tokio::spawn(accept_loop(listener, state.clone()));
    Ok(HttpServer {
        url: format!("http://127.0.0.1:{}{ENDPOINT_PATH}", addr.port()),
        addr,
        state,
        task: Mutex::new(Some(task)),
    })
}

async fn accept_loop(listener: TcpListener, state: Arc<State>) {
    // Owned here: aborting this task drops the set, which aborts every connection.
    let mut connections = JoinSet::new();
    let slots = Arc::new(Semaphore::new(MAX_CONNECTIONS));
    loop {
        while connections.try_join_next().is_some() {}
        let (stream, peer) = match listener.accept().await {
            Ok(c) => c,
            Err(_) => {
                // E.g. out of file descriptors: back off instead of spinning.
                tokio::time::sleep(Duration::from_millis(50)).await;
                continue;
            }
        };
        if !peer.ip().is_loopback() {
            continue;
        }
        let Ok(permit) = slots.clone().try_acquire_owned() else {
            continue;
        };
        let state = state.clone();
        connections.spawn(async move {
            let _permit = permit;
            let service = service_fn(move |req| {
                let state = state.clone();
                async move { Ok::<_, Infallible>(handle(req, &state).await) }
            });
            let _ = http1::Builder::new()
                .timer(TokioTimer::new())
                .header_read_timeout(HEADER_TIMEOUT)
                .serve_connection(TokioIo::new(stream), service)
                .await;
        });
    }
}

type HttpResponse = Response<Full<Bytes>>;

fn plain(status: StatusCode, text: &str) -> HttpResponse {
    let mut r = Response::new(Full::new(Bytes::from(format!("{text}\n"))));
    *r.status_mut() = status;
    r.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static("text/plain; charset=utf-8"));
    r
}

fn json_response(status: StatusCode, value: &serde_json::Value) -> HttpResponse {
    let body = serde_json::to_vec(value).unwrap_or_default();
    let mut r = Response::new(Full::new(Bytes::from(body)));
    *r.status_mut() = status;
    r.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static("application/json"));
    r
}

fn empty(status: StatusCode) -> HttpResponse {
    let mut r = Response::new(Full::new(Bytes::new()));
    *r.status_mut() = status;
    r
}

/// `host[:port]` of an authority, lower-cased; `None` if malformed.
fn authority_host(authority: &str) -> Option<String> {
    let a = authority.trim().to_ascii_lowercase();
    let (host, port) = if let Some(rest) = a.strip_prefix('[') {
        let end = rest.find(']')?;
        (format!("[{}]", &rest[..end]), &rest[end + 1..])
    } else {
        match a.split_once(':') {
            Some((h, _)) => (h.to_string(), &a[h.len()..]),
            None => (a.clone(), ""),
        }
    };
    let port_ok = port.is_empty()
        || port
            .strip_prefix(':')
            .is_some_and(|p| !p.is_empty() && p.len() <= 5 && p.bytes().all(|b| b.is_ascii_digit()));
    (port_ok && !host.is_empty()).then_some(host)
}

fn is_loopback_host(host: &str) -> bool {
    matches!(host, "localhost" | "127.0.0.1" | "[::1]")
}

/// A browser `Origin` that may talk to the server: `http(s)://` + loopback host (any port).
pub(crate) fn origin_allowed(origin: &[u8]) -> bool {
    let Ok(origin) = std::str::from_utf8(origin) else { return false };
    let Some((scheme, rest)) = origin.trim().split_once("://") else { return false };
    if !scheme.eq_ignore_ascii_case("http") && !scheme.eq_ignore_ascii_case("https") {
        return false;
    }
    if rest.contains(['/', '?', '#', '@']) {
        return false;
    }
    authority_host(rest).is_some_and(|h| is_loopback_host(&h))
}

/// A `Host` header naming this machine.
pub(crate) fn host_allowed(host: &[u8]) -> bool {
    std::str::from_utf8(host).ok().and_then(authority_host).is_some_and(|h| is_loopback_host(&h))
}

/// Compare without early exit (the token length is not secret).
pub(crate) fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let diff = a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y));
    std::hint::black_box(diff) == 0
}

/// The request carries `Authorization: Bearer <token>`.
pub(crate) fn authorized(headers: &HeaderMap, token: &str) -> bool {
    let Some(value) = headers.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()) else {
        return false;
    };
    let value = value.trim();
    let Some((scheme, given)) = value.split_once(' ') else { return false };
    scheme.eq_ignore_ascii_case("bearer") && constant_time_eq(given.trim().as_bytes(), token.as_bytes())
}

async fn handle(req: Request<Incoming>, state: &State) -> HttpResponse {
    let headers = req.headers();
    if let Some(origin) = headers.get(header::ORIGIN)
        && !origin_allowed(origin.as_bytes())
    {
        return plain(
            StatusCode::FORBIDDEN,
            "Forbidden: this server only accepts requests from this computer.",
        );
    }
    if let Some(host) = headers.get(header::HOST)
        && !host_allowed(host.as_bytes())
    {
        return plain(StatusCode::FORBIDDEN, "Forbidden: unexpected Host header.");
    }
    if req.uri().path() != ENDPOINT_PATH {
        return plain(StatusCode::NOT_FOUND, "Not found. The MCP endpoint is /mcp.");
    }
    if !authorized(headers, &state.token()) {
        let mut r = plain(
            StatusCode::UNAUTHORIZED,
            "Unauthorized: send the token shown in Kasnak's settings as `Authorization: Bearer <token>`.",
        );
        r.headers_mut().insert(header::WWW_AUTHENTICATE, HeaderValue::from_static("Bearer realm=\"kasnak\""));
        return r;
    }
    if let Some(v) = headers.get(VERSION_HEADER)
        && !v.to_str().is_ok_and(|v| SUPPORTED_PROTOCOL_VERSIONS.contains(&v.trim()))
    {
        return plain(StatusCode::BAD_REQUEST, "Bad Request: unsupported MCP-Protocol-Version.");
    }
    match *req.method() {
        Method::POST => post(req, state).await,
        Method::DELETE => delete(&req, state),
        _ => {
            let mut r = plain(
                StatusCode::METHOD_NOT_ALLOWED,
                "Method not allowed: use POST (or DELETE to end a session).",
            );
            r.headers_mut().insert(header::ALLOW, HeaderValue::from_static("POST, DELETE"));
            r
        }
    }
}

fn session_id(headers: &HeaderMap) -> Option<String> {
    headers.get(SESSION_HEADER).and_then(|v| v.to_str().ok()).map(|s| s.trim().to_string())
}

async fn post(req: Request<Incoming>, state: &State) -> HttpResponse {
    let headers = req.headers();
    if let Some(ct) = headers.get(header::CONTENT_TYPE) {
        let ct = ct.to_str().unwrap_or("").to_ascii_lowercase();
        if ct.split(';').next().map(str::trim) != Some("application/json") {
            return plain(
                StatusCode::UNSUPPORTED_MEDIA_TYPE,
                "Unsupported Media Type: send application/json.",
            );
        }
    }
    let declared =
        headers.get(header::CONTENT_LENGTH).and_then(|v| v.to_str().ok()).and_then(|v| v.parse::<u64>().ok());
    if declared.is_some_and(|n| n > MAX_BODY as u64) {
        return plain(StatusCode::PAYLOAD_TOO_LARGE, "Payload too large.");
    }
    let session = session_id(headers);
    let body = match Limited::new(req.into_body(), MAX_BODY).collect().await {
        Ok(b) => b.to_bytes(),
        Err(e) if e.downcast_ref::<LengthLimitError>().is_some() => {
            return plain(StatusCode::PAYLOAD_TOO_LARGE, "Payload too large.");
        }
        Err(_) => return plain(StatusCode::BAD_REQUEST, "Bad Request: could not read the body."),
    };
    let msg: serde_json::Value = match serde_json::from_slice(&body) {
        Ok(v) => v,
        Err(e) => {
            let reply =
                error_response(serde_json::Value::Null, code::PARSE_ERROR, format!("Parse error: {e}"));
            return json_response(StatusCode::BAD_REQUEST, &reply);
        }
    };
    let initialize = is_initialize_request(&msg);
    if !initialize {
        match session.as_deref() {
            None => {
                return plain(
                    StatusCode::BAD_REQUEST,
                    "Bad Request: missing Mcp-Session-Id header (send initialize first).",
                );
            }
            Some(id) if !state.touch_session(id) => {
                return plain(StatusCode::NOT_FOUND, "Session not found or expired: initialize again.");
            }
            Some(_) => {}
        }
    }
    match state.core.handle_value(msg).await {
        None => empty(StatusCode::ACCEPTED),
        Some(reply) => {
            let ok_init = initialize && reply.get("result").is_some();
            let mut r = json_response(StatusCode::OK, &reply);
            if ok_init && let Ok(v) = HeaderValue::from_str(&state.new_session()) {
                r.headers_mut().insert(SESSION_HEADER, v);
            }
            r
        }
    }
}

fn delete(req: &Request<Incoming>, state: &State) -> HttpResponse {
    match session_id(req.headers()) {
        None => plain(StatusCode::BAD_REQUEST, "Bad Request: missing Mcp-Session-Id header."),
        Some(id) if state.end_session(&id) => empty(StatusCode::NO_CONTENT),
        Some(_) => plain(StatusCode::NOT_FOUND, "Session not found."),
    }
}
