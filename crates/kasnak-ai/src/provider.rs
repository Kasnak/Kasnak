//! Provider dispatch and capabilities.

use crate::http::{self, ApiError, ErrorContext, Http};
use crate::wire::{ChatRequest, ChatResponse};
use crate::{ProviderConfig, ProviderKind, anthropic, gemini, openai};
use kasnak_core::Error;
use std::collections::HashSet;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

/// Normalized API key: `None` for missing or blank keys.
pub(crate) fn clean_key(api_key: Option<&str>) -> Option<&str> {
    api_key.map(str::trim).filter(|k| !k.is_empty())
}

/// Cloud providers that always need a key.
pub(crate) fn requires_key(config: &ProviderConfig) -> bool {
    match config.kind {
        ProviderKind::Anthropic | ProviderKind::Gemini => true,
        ProviderKind::OpenAiCompatible => {
            let u = config.base_url.to_ascii_lowercase();
            u.contains("api.openai.com") || u.contains("openrouter.ai")
        }
    }
}

/// Error when a required key is missing.
pub(crate) fn check_key(config: &ProviderConfig, api_key: Option<&str>) -> Result<(), Error> {
    if api_key.is_none() && requires_key(config) {
        return Err(Error::Other(format!(
            "{} needs an API key. Add your key in the AI settings.",
            config.name
        )));
    }
    Ok(())
}

/// Error when design data would go to a cloud provider without the one-time consent
/// (PLAN.md §11.4).
pub(crate) fn check_consent(config: &ProviderConfig) -> Result<(), Error> {
    if !config.local && !config.consented {
        return Err(Error::Other(format!(
            "{} is a cloud service. Please confirm the one-time consent to send your design to it (AI settings) and try again.",
            config.name
        )));
    }
    Ok(())
}

/// Chat timeout for this provider.
pub(crate) fn chat_timeout(config: &ProviderConfig) -> Duration {
    if config.local { http::LOCAL_CHAT_TIMEOUT } else { http::CLOUD_CHAT_TIMEOUT }
}

/// Whether the configured chat model can look at images.
///
/// Anthropic and Gemini chat models all accept images. For OpenAI-compatible servers the
/// model name decides (known vision families), or the config's `vision_model` equals the
/// chat model.
pub fn supports_vision(config: &ProviderConfig) -> bool {
    model_supports_vision(config, &config.model)
}

pub(crate) fn model_supports_vision(config: &ProviderConfig, model: &str) -> bool {
    match config.kind {
        ProviderKind::Anthropic | ProviderKind::Gemini => true,
        ProviderKind::OpenAiCompatible => {
            if config.vision_model.as_deref().is_some_and(|v| v.trim() == model.trim()) {
                return true;
            }
            let m = model.to_ascii_lowercase();
            let short = m.rsplit('/').next().unwrap_or(&m);
            if short.starts_with("o3") || short.starts_with("o4") {
                return true;
            }
            const VISION_HINTS: [&str; 20] = [
                "gpt-4o",
                "gpt-4.1",
                "gpt-4-turbo",
                "gpt-5",
                "vision",
                "-vl",
                "vl-",
                "llava",
                "bakllava",
                "minicpm-v",
                "moondream",
                "pixtral",
                "gemma3",
                "gemma-3",
                "llama4",
                "qwen2.5vl",
                "qwen3-vl",
                "mistral-small3",
                "claude",
                "gemini",
            ];
            VISION_HINTS.iter().any(|h| m.contains(h))
        }
    }
}

/// One chat request to the configured provider.
pub(crate) async fn chat(
    http: &Http,
    config: &ProviderConfig,
    api_key: Option<&str>,
    req: &ChatRequest,
) -> Result<ChatResponse, ApiError> {
    let base = http::base_url(config)?;
    match config.kind {
        ProviderKind::OpenAiCompatible => openai::chat(http, &base, api_key, req).await,
        ProviderKind::Anthropic => anthropic::chat(http, &base, api_key, req).await,
        ProviderKind::Gemini => gemini::chat(http, &base, api_key, req).await,
    }
}

/// Model ids offered by the provider (raw, unsorted).
pub(crate) async fn models(
    http: &Http,
    config: &ProviderConfig,
    api_key: Option<&str>,
) -> Result<Vec<String>, ApiError> {
    let base = http::base_url(config)?;
    match config.kind {
        ProviderKind::OpenAiCompatible => openai::list_models(http, &base, config, api_key).await,
        ProviderKind::Anthropic => anthropic::list_models(http, &base, config, api_key).await,
        ProviderKind::Gemini => gemini::list_models(http, &base, config, api_key).await,
    }
}

pub(crate) fn error_context<'a>(
    config: &'a ProviderConfig,
    model: &'a str,
    api_key: Option<&'a str>,
) -> ErrorContext<'a> {
    ErrorContext { config, model, has_key: api_key.is_some(), api_key }
}

/// Providers/models seen to reject native tools in this process: use the text protocol
/// directly next time.
fn no_tools_registry() -> &'static Mutex<HashSet<String>> {
    static REG: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
    REG.get_or_init(|| Mutex::new(HashSet::new()))
}

fn registry_key(config: &ProviderConfig, model: &str) -> String {
    format!("{:?}|{}|{}", config.kind, config.base_url.trim(), model.trim())
}

pub(crate) fn known_without_tools(config: &ProviderConfig, model: &str) -> bool {
    no_tools_registry().lock().map(|s| s.contains(&registry_key(config, model))).unwrap_or(false)
}

pub(crate) fn remember_without_tools(config: &ProviderConfig, model: &str) {
    if let Ok(mut s) = no_tools_registry().lock() {
        s.insert(registry_key(config, model));
    }
}

/// Does `wanted` appear in a model list (Ollama `:latest` and Gemini `models/` aware)?
pub(crate) fn model_listed(models: &[String], wanted: &str) -> bool {
    let norm = |s: &str| {
        let s = s.trim().trim_start_matches("models/");
        s.strip_suffix(":latest").unwrap_or(s).to_string()
    };
    let w = norm(wanted);
    models.iter().any(|m| norm(m) == w)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg(kind: ProviderKind, model: &str) -> ProviderConfig {
        ProviderConfig {
            id: "p".into(),
            name: "P".into(),
            kind,
            base_url: "http://localhost:1".into(),
            model: model.into(),
            vision_model: None,
            local: true,
            consented: false,
        }
    }

    #[test]
    fn vision_detection() {
        assert!(supports_vision(&cfg(ProviderKind::Anthropic, "claude-x")));
        assert!(supports_vision(&cfg(ProviderKind::OpenAiCompatible, "gpt-4o-mini")));
        assert!(supports_vision(&cfg(ProviderKind::OpenAiCompatible, "llama3.2-vision:11b")));
        assert!(!supports_vision(&cfg(ProviderKind::OpenAiCompatible, "llama3.1")));
        let mut c = cfg(ProviderKind::OpenAiCompatible, "my-model");
        c.vision_model = Some("my-model".into());
        assert!(supports_vision(&c));
    }

    #[test]
    fn keys_and_consent() {
        let c = cfg(ProviderKind::Anthropic, "m");
        assert!(check_key(&c, None).is_err());
        assert!(check_key(&c, Some("k")).is_ok());
        assert!(check_key(&cfg(ProviderKind::OpenAiCompatible, "m"), None).is_ok());
        assert!(check_consent(&c).is_ok(), "local providers need no consent");
        let mut cloud = c.clone();
        cloud.local = false;
        assert!(check_consent(&cloud).is_err());
        cloud.consented = true;
        assert!(check_consent(&cloud).is_ok());
        assert_eq!(clean_key(Some("  ")), None);
        assert_eq!(clean_key(Some(" k ")), Some("k"));
    }

    #[test]
    fn model_matching() {
        let models = vec!["llama3.1:latest".to_string(), "models/gemini-2.5-flash".to_string()];
        assert!(model_listed(&models, "llama3.1"));
        assert!(model_listed(&models, "gemini-2.5-flash"));
        assert!(!model_listed(&models, "mistral"));
    }
}
