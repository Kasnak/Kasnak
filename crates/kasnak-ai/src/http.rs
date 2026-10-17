//! HTTP plumbing shared by all providers: client construction, JSON requests, URL helpers
//! and the mapping of transport / HTTP errors to human-readable messages.
//!
//! Privacy: API keys are only ever put into request headers marked *sensitive* (hidden from
//! `Debug` output) and are scrubbed from any provider error text before it is shown.

use crate::{ProviderConfig, ProviderKind};
use kasnak_core::Error;
use reqwest::header::{HeaderMap, HeaderName, HeaderValue};
use serde_json::Value;
use std::time::Duration;

/// Connect timeout for every request.
pub(crate) const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// Total timeout of a chat request to a cloud provider.
pub(crate) const CLOUD_CHAT_TIMEOUT: Duration = Duration::from_secs(120);
/// Total timeout of a chat request to a local provider (CPU inference can be slow).
pub(crate) const LOCAL_CHAT_TIMEOUT: Duration = Duration::from_secs(300);
/// Total timeout of cheap requests (model list, connection test).
pub(crate) const QUICK_TIMEOUT: Duration = Duration::from_secs(30);
/// Maximum accepted response body size (bytes).
const MAX_BODY: usize = 32 * 1024 * 1024;

/// Low-level failure of one HTTP exchange (before it is turned into a user message).
#[derive(Debug)]
pub(crate) enum ApiError {
    /// Could not connect (refused, DNS failure, TLS failure …).
    Connect(String),
    /// The request took longer than the timeout.
    Timeout(Duration),
    /// The server answered with a non-success status.
    Status { status: u16, message: String },
    /// The response was not what we expected.
    Decode(String),
    /// Invalid configuration (bad URL, bad model id …); already human-readable.
    Config(String),
}

/// A JSON-over-HTTP client with a fixed timeout.
pub(crate) struct Http {
    client: reqwest::Client,
    timeout: Duration,
}

impl Http {
    pub fn new(timeout: Duration) -> Result<Http, Error> {
        let client = reqwest::Client::builder()
            .connect_timeout(CONNECT_TIMEOUT)
            .timeout(timeout)
            .user_agent(concat!("Kasnak/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|e| Error::Other(format!("Could not set up the network client: {e}")))?;
        Ok(Http { client, timeout })
    }

    pub async fn post_json(&self, url: &str, headers: HeaderMap, body: &Value) -> Result<Value, ApiError> {
        let req = self.client.post(url).headers(headers).json(body);
        self.send(req).await
    }

    pub async fn get_json(&self, url: &str, headers: HeaderMap) -> Result<Value, ApiError> {
        let req = self.client.get(url).headers(headers);
        self.send(req).await
    }

    async fn send(&self, req: reqwest::RequestBuilder) -> Result<Value, ApiError> {
        let resp = req.send().await.map_err(|e| self.transport_error(e))?;
        let status = resp.status();
        let bytes = resp.bytes().await.map_err(|e| self.transport_error(e))?;
        if bytes.len() > MAX_BODY {
            return Err(ApiError::Decode("response too large".into()));
        }
        if !status.is_success() {
            return Err(ApiError::Status { status: status.as_u16(), message: error_message(&bytes) });
        }
        serde_json::from_slice(&bytes).map_err(|e| ApiError::Decode(format!("invalid JSON ({e})")))
    }

    fn transport_error(&self, e: reqwest::Error) -> ApiError {
        if e.is_timeout() {
            ApiError::Timeout(self.timeout)
        } else if e.is_connect() || e.is_request() {
            ApiError::Connect(root_cause(&e))
        } else if e.is_decode() || e.is_body() {
            ApiError::Decode(root_cause(&e))
        } else {
            ApiError::Connect(root_cause(&e))
        }
    }
}

fn root_cause(e: &(dyn std::error::Error + 'static)) -> String {
    let mut cur: &dyn std::error::Error = e;
    while let Some(next) = cur.source() {
        cur = next;
    }
    cur.to_string()
}

/// Extract a provider error message from an error body (OpenAI, Ollama, Anthropic, Gemini
/// shapes), falling back to the raw text.
pub(crate) fn error_message(body: &[u8]) -> String {
    if let Ok(v) = serde_json::from_slice::<Value>(body) {
        let candidates = [
            v.pointer("/error/message"),
            v.pointer("/error"),
            v.pointer("/message"),
            v.pointer("/detail"),
            v.pointer("/0/error/message"),
        ];
        for c in candidates.into_iter().flatten() {
            if let Some(s) = c.as_str() {
                return truncate(s.trim(), 400);
            }
        }
    }
    truncate(String::from_utf8_lossy(body).trim(), 400)
}

pub(crate) fn truncate(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        s.to_string()
    } else {
        let mut t: String = s.chars().take(max_chars).collect();
        t.push('…');
        t
    }
}

/// Header map with JSON content type.
pub(crate) fn json_headers() -> HeaderMap {
    let mut h = HeaderMap::new();
    h.insert(reqwest::header::ACCEPT, HeaderValue::from_static("application/json"));
    h
}

/// Insert a header that carries a secret (hidden from `Debug`).
pub(crate) fn insert_secret(
    headers: &mut HeaderMap,
    name: &'static str,
    value: &str,
) -> Result<(), ApiError> {
    let mut v = HeaderValue::from_str(value)
        .map_err(|_| ApiError::Config("The API key contains characters that are not allowed.".into()))?;
    v.set_sensitive(true);
    headers.insert(HeaderName::from_static(name), v);
    Ok(())
}

/// Validated base URL without trailing slashes.
pub(crate) fn base_url(config: &ProviderConfig) -> Result<String, ApiError> {
    let raw = config.base_url.trim().trim_end_matches('/');
    let lower = raw.to_ascii_lowercase();
    let rest = if let Some(r) = lower.strip_prefix("http://") {
        r
    } else if let Some(r) = lower.strip_prefix("https://") {
        r
    } else {
        return Err(ApiError::Config(format!(
            "The base URL of {} must start with http:// or https:// (got \"{}\").",
            config.name,
            truncate(raw, 80)
        )));
    };
    if rest.is_empty() || rest.starts_with('/') || raw.chars().any(char::is_whitespace) {
        return Err(ApiError::Config(format!("The base URL of {} is not valid.", config.name)));
    }
    let has_path = rest.contains('/');
    let mut url = raw.to_string();
    match config.kind {
        // All common OpenAI-compatible servers serve under /v1; add it when only a host is given.
        ProviderKind::OpenAiCompatible => {
            if !has_path {
                url.push_str("/v1");
            }
        }
        ProviderKind::Anthropic => {
            if let Some(stripped) = url.strip_suffix("/v1") {
                url = stripped.to_string();
            }
        }
        ProviderKind::Gemini => {
            for suffix in ["/v1beta", "/v1"] {
                if let Some(stripped) = url.strip_suffix(suffix) {
                    url = stripped.to_string();
                    break;
                }
            }
        }
    }
    Ok(url)
}

/// Context needed to turn an [`ApiError`] into a message for the user.
pub(crate) struct ErrorContext<'a> {
    pub config: &'a ProviderConfig,
    pub model: &'a str,
    pub has_key: bool,
    pub api_key: Option<&'a str>,
}

impl ErrorContext<'_> {
    fn local_hint(&self) -> &'static str {
        let id = self.config.id.to_ascii_lowercase();
        let url = self.config.base_url.to_ascii_lowercase();
        let name = self.config.name.to_ascii_lowercase();
        if id.contains("ollama") || name.contains("ollama") || url.contains(":11434") {
            "Is Ollama running?"
        } else if id.contains("lmstudio") || name.contains("lm studio") || url.contains(":1234") {
            "Is LM Studio running with its local server started?"
        } else {
            "Is the local AI server running?"
        }
    }

    fn is_ollama(&self) -> bool {
        self.local_hint().contains("Ollama")
    }

    fn scrub(&self, s: &str) -> String {
        match self.api_key {
            Some(k) if k.len() >= 4 => s.replace(k, "***"),
            _ => s.to_string(),
        }
    }

    /// Turn a low-level failure into a short, human-readable error.
    pub fn describe(&self, err: ApiError) -> Error {
        let name = &self.config.name;
        let base = self.config.base_url.trim();
        let msg = match err {
            ApiError::Config(m) => m,
            ApiError::Connect(detail) => {
                if self.config.local || is_localhost(base) {
                    format!("Could not connect to {name} at {base}. {}", self.local_hint())
                } else {
                    format!(
                        "Could not reach {name} ({base}). Check your internet connection and the base URL. ({})",
                        truncate(&self.scrub(&detail), 160)
                    )
                }
            }
            ApiError::Timeout(t) => {
                let mut m = format!("{name} did not answer within {} seconds.", t.as_secs());
                if self.config.local {
                    m.push_str(" Local models can be slow: try a smaller model or try again.");
                } else {
                    m.push_str(" Try again later.");
                }
                m
            }
            ApiError::Decode(detail) => format!("Unexpected answer from {name}: {}", self.scrub(&detail)),
            ApiError::Status { status, message } => {
                let detail = self.scrub(&message);
                let lower = detail.to_ascii_lowercase();
                let model_missing = lower.contains("model")
                    && (lower.contains("not found")
                        || lower.contains("does not exist")
                        || lower.contains("not_found")
                        || lower.contains("unknown model")
                        || lower.contains("no such model"));
                match status {
                    401 | 403 if !self.has_key => {
                        format!("{name} needs an API key. Add your key in the AI settings.")
                    }
                    401 | 403 => {
                        format!(
                            "API key rejected by {name} (HTTP {status}). Check the key in the AI settings."
                        )
                    }
                    404 | 400 | 422 if model_missing => self.model_not_found(),
                    404 => format!(
                        "{name} answered \"not found\" (HTTP 404). Check the base URL ({base}) and the model name."
                    ),
                    429 => format!(
                        "Rate limit or quota reached at {name}. Wait a moment and try again. ({detail})"
                    ),
                    408 => format!("{name} timed out (HTTP 408). Try again."),
                    413 => format!("The request was too large for {name} (HTTP 413)."),
                    500..=599 => {
                        format!("{name} has a problem right now (HTTP {status}). Try again later. ({detail})")
                    }
                    _ => format!("{name} rejected the request (HTTP {status}): {detail}"),
                }
            }
        };
        Error::Other(msg)
    }

    fn model_not_found(&self) -> String {
        let name = &self.config.name;
        let model = self.model;
        if self.is_ollama() {
            format!("Model '{model}' was not found on {name}. Download it first with: ollama pull {model}")
        } else {
            format!("Model '{model}' was not found on {name}. Pick another model in the AI settings.")
        }
    }
}

fn is_localhost(url: &str) -> bool {
    let l = url.to_ascii_lowercase();
    l.contains("://localhost") || l.contains("://127.") || l.contains("://[::1]") || l.contains("://0.0.0.0")
}

/// True if an HTTP error says the model/server does not support native tool calling
/// (Ollama: "… does not support tools", llama.cpp without `--jinja`, …).
pub(crate) fn is_tools_unsupported(err: &ApiError) -> bool {
    let ApiError::Status { status, message } = err else { return false };
    if !(400..600).contains(status) {
        return false;
    }
    let m = message.to_ascii_lowercase();
    (m.contains("tool") || m.contains("function"))
        && (m.contains("not support")
            || m.contains("unsupported")
            || m.contains("jinja")
            || m.contains("not allowed")
            || m.contains("unrecognized")
            || m.contains("unknown field")
            || m.contains("not enabled"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg(kind: ProviderKind, url: &str) -> ProviderConfig {
        ProviderConfig {
            id: "x".into(),
            name: "X".into(),
            kind,
            base_url: url.into(),
            model: "m".into(),
            vision_model: None,
            local: false,
            consented: true,
        }
    }

    #[test]
    fn base_urls_are_normalized() {
        let ok = |k, u: &str| base_url(&cfg(k, u)).unwrap();
        assert_eq!(
            ok(ProviderKind::OpenAiCompatible, "http://localhost:11434/v1/"),
            "http://localhost:11434/v1"
        );
        assert_eq!(ok(ProviderKind::OpenAiCompatible, "http://localhost:11434"), "http://localhost:11434/v1");
        assert_eq!(
            ok(ProviderKind::OpenAiCompatible, "https://openrouter.ai/api/v1"),
            "https://openrouter.ai/api/v1"
        );
        assert_eq!(ok(ProviderKind::Anthropic, "https://api.anthropic.com/v1"), "https://api.anthropic.com");
        assert_eq!(
            ok(ProviderKind::Gemini, "https://generativelanguage.googleapis.com/v1beta/"),
            "https://generativelanguage.googleapis.com"
        );
        assert!(base_url(&cfg(ProviderKind::Anthropic, "api.anthropic.com")).is_err());
        assert!(base_url(&cfg(ProviderKind::Anthropic, "https://")).is_err());
        assert!(base_url(&cfg(ProviderKind::Anthropic, "https://a b")).is_err());
    }

    #[test]
    fn error_messages_are_extracted() {
        assert_eq!(error_message(br#"{"error":{"message":"bad key","type":"x"}}"#), "bad key");
        assert_eq!(error_message(br#"{"error":"model 'x' not found"}"#), "model 'x' not found");
        assert_eq!(error_message(b"plain text"), "plain text");
    }

    #[test]
    fn errors_are_human_readable() {
        let mut c = cfg(ProviderKind::OpenAiCompatible, "http://localhost:11434/v1");
        c.local = true;
        c.id = "ollama".into();
        c.name = "Ollama".into();
        let ctx = ErrorContext { config: &c, model: "llama3.1", has_key: false, api_key: None };
        let m = ctx.describe(ApiError::Connect("refused".into())).to_string();
        assert!(m.contains("Is Ollama running?"), "{m}");
        let m = ctx
            .describe(ApiError::Status {
                status: 404,
                message: "model \"llama3.1\" not found, try pulling it first".into(),
            })
            .to_string();
        assert!(m.contains("ollama pull llama3.1"), "{m}");

        let c = cfg(ProviderKind::Anthropic, "https://api.anthropic.com");
        let ctx = ErrorContext { config: &c, model: "m", has_key: true, api_key: Some("sk-secret-123") };
        let m =
            ctx.describe(ApiError::Status { status: 401, message: "invalid x-api-key".into() }).to_string();
        assert!(m.contains("API key rejected"), "{m}");
        let m = ctx
            .describe(ApiError::Status { status: 429, message: "slow down sk-secret-123".into() })
            .to_string();
        assert!(m.contains("Rate limit") && !m.contains("sk-secret-123"), "{m}");
        let m = ctx.describe(ApiError::Status { status: 529, message: "Overloaded".into() }).to_string();
        assert!(m.contains("HTTP 529"), "{m}");
        let m = ctx.describe(ApiError::Timeout(Duration::from_secs(5))).to_string();
        assert!(m.contains("5 seconds"), "{m}");
        let ctx = ErrorContext { config: &c, model: "m", has_key: false, api_key: None };
        let m = ctx.describe(ApiError::Status { status: 401, message: "x".into() }).to_string();
        assert!(m.contains("needs an API key"), "{m}");
    }

    #[test]
    fn tools_unsupported_is_detected() {
        let e = |m: &str| ApiError::Status { status: 400, message: m.into() };
        assert!(is_tools_unsupported(&e("registry.ollama.ai/library/gemma:2b does not support tools")));
        assert!(is_tools_unsupported(&e("tools param requires --jinja flag")));
        assert!(!is_tools_unsupported(&e("context length exceeded")));
        assert!(!is_tools_unsupported(&ApiError::Timeout(Duration::from_secs(1))));
    }
}
