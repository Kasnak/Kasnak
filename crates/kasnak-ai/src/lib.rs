//! # kasnak-ai
//!
//! AI layer (owned by the **AI team**), desktop only (PLAN.md §11):
//! - provider abstraction: OpenAI-compatible (OpenAI, Ollama, LM Studio, llama.cpp, vLLM,
//!   OpenRouter), Anthropic and Google Gemini;
//! - API keys in the OS keychain;
//! - the assistant: chat with tool calling that edits the design through `kasnak-engine`
//!   commands (one undo step per assistant turn);
//! - vision suggestions for auto-digitized regions.
//!
//! ## How the desktop app uses this crate
//! The assistant never touches the user's document directly. [`assistant_turn`] runs the
//! model's tool calls against a *scratch copy* of the design and returns the result as one
//! proposed [`Command::Batch`] plus a human-readable change list. The app previews the
//! proposal (`Engine::preview_pattern`) and, when the user accepts, applies it with
//! `Engine::apply` — a single undo step.
//!
//! ## Design
//! - `wire`: provider-neutral conversation types; `openai`, `anthropic`, `gemini`: the three
//!   wire protocols (request building + response parsing, unit-tested without network);
//!   `http`: reqwest client, timeouts and the mapping of failures to human-readable
//!   messages ("API key rejected", "Is Ollama running?", rate limits, unknown model …).
//! - `session`: the shared `kasnak-tools` set (the same tools MCP and WebMCP agents use) run on
//!   a scratch `kasnak_engine::Engine`; every applied command is recorded and replayed as the
//!   proposal. History, raw-JSON and file/export tools are not offered in chat.
//! - `fallback`: a JSON-in-text tool protocol for models without native tool calling
//!   (used automatically when a server rejects `tools`, or when a model writes calls as text).
//! - `prompt`: the assistant rules + `kasnak_tools::instructions()` + design context.
//! - All async functions are `Send` and need a Tokio runtime (Tauri provides one).
//!
//! ## Privacy (PLAN.md §11.4)
//! Nothing is sent unless the app calls a function (on a user action). Keys are never
//! logged, never stored outside the OS keychain and are scrubbed from error messages.
//! [`assistant_turn`] and [`suggest_regions`] refuse to send design data to a cloud provider
//! whose `consented` flag is false.
//!
//! ## Frozen public API (do not change signatures without the PM; additions are fine)
//! [`ProviderKind`], [`ProviderConfig`], [`Role`], [`ChatMessage`], [`Usage`],
//! [`AssistantTurn`], [`default_providers`], [`assistant_turn`], [`list_models`],
//! [`test_connection`], [`store_api_key`], [`load_api_key`], [`delete_api_key`].
//!
//! Additions: [`supports_vision`], [`suggest_regions`], [`suggestions_to_command`],
//! [`RegionSuggestion`], [`RegionSuggestions`], [`MAX_TOOL_ROUNDS`], [`KEYCHAIN_SERVICE`].

mod anthropic;
mod assistant;
mod fallback;
mod gemini;
mod http;
mod keychain;
mod openai;
mod prompt;
mod provider;
mod suggest;

mod session;
mod wire;

use kasnak_core::{Command, Design, Error, ObjectId, Result};
use serde::{Deserialize, Serialize};

pub use assistant::MAX_TOOL_ROUNDS;
pub use keychain::KEYCHAIN_SERVICE;
pub use provider::supports_vision;
pub use session::DocumentAssets;
pub use suggest::{
    MAX_SUGGEST_IMAGE_BYTES, MAX_SUGGEST_REGIONS, RegionSuggestion, RegionSuggestions, suggest_regions,
    suggestions_to_command,
};

/// Which wire protocol a provider speaks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderKind {
    /// OpenAI chat-completions compatible: OpenAI, Ollama, LM Studio, llama.cpp, vLLM, OpenRouter.
    OpenAiCompatible,
    /// Anthropic Messages API (Claude).
    Anthropic,
    /// Google Gemini API.
    Gemini,
}

/// A configured provider. Stored by the app as JSON; **never contains the API key**
/// (keys live in the OS keychain under the provider `id`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProviderConfig {
    /// Stable id chosen by the app (also the keychain account name).
    pub id: String,
    /// Display name ("Ollama on this computer").
    pub name: String,
    pub kind: ProviderKind,
    /// API base URL, e.g. `http://localhost:11434/v1`, `https://api.openai.com/v1`,
    /// `https://api.anthropic.com`, `https://generativelanguage.googleapis.com`.
    pub base_url: String,
    /// Chat model id.
    pub model: String,
    /// Model for vision requests; `None` = use `model`.
    #[serde(default)]
    pub vision_model: Option<String>,
    /// Runs on this computer (shown as "on this computer"; no cloud consent needed).
    #[serde(default)]
    pub local: bool,
    /// The user accepted the one-time cloud consent for this provider (PLAN.md §11.4).
    #[serde(default)]
    pub consented: bool,
}

/// Chat message author.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    User,
    Assistant,
}

/// One visible chat message (tool traffic is internal to [`assistant_turn`]).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChatMessage {
    pub role: Role,
    pub content: String,
}

/// Token usage reported by the provider.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Usage {
    pub input_tokens: u64,
    pub output_tokens: u64,
}

/// Result of one assistant turn.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AssistantTurn {
    /// The assistant's final text answer.
    pub reply: String,
    /// All design changes the assistant made, as one `Command::Batch`; `None` if it changed nothing.
    pub proposal: Option<Command>,
    /// Human-readable list of the changes ("Object 'Leaf 1': fill → satin").
    pub changes: Vec<String>,
    pub usage: Option<Usage>,
}

/// Provider presets shown in the "Add provider" dialog (Ollama, LM Studio, OpenAI,
/// Anthropic, Gemini). Models are suggestions; the user can change them.
pub fn default_providers() -> Vec<ProviderConfig> {
    let p = |id: &str, name: &str, kind, base_url: &str, model: &str, local| ProviderConfig {
        id: id.into(),
        name: name.into(),
        kind,
        base_url: base_url.into(),
        model: model.into(),
        vision_model: None,
        local,
        consented: false,
    };
    vec![
        p(
            "ollama",
            "Ollama (this computer)",
            ProviderKind::OpenAiCompatible,
            "http://localhost:11434/v1",
            "llama3.1",
            true,
        ),
        p(
            "lmstudio",
            "LM Studio (this computer)",
            ProviderKind::OpenAiCompatible,
            "http://localhost:1234/v1",
            "local-model",
            true,
        ),
        p(
            "openai",
            "OpenAI",
            ProviderKind::OpenAiCompatible,
            "https://api.openai.com/v1",
            "gpt-4o-mini",
            false,
        ),
        p(
            "anthropic",
            "Anthropic (Claude)",
            ProviderKind::Anthropic,
            "https://api.anthropic.com",
            "claude-sonnet-5-5",
            false,
        ),
        p(
            "gemini",
            "Google Gemini",
            ProviderKind::Gemini,
            "https://generativelanguage.googleapis.com",
            "gemini-2.5-flash",
            false,
        ),
    ]
}

/// Run one assistant turn: send `messages` (the visible conversation, last one from the
/// user) with the design context and Kasnak tools, execute tool calls on a scratch copy of
/// `design`, loop until the model answers, and return the reply plus the proposed changes.
/// `selection` = ids of the objects selected in the UI (context for "make *this* satin").
///
/// At most [`MAX_TOOL_ROUNDS`] model requests are made. Errors are human-readable
/// (`Error::Other` for provider problems, `Error::Invalid` for bad arguments).
pub async fn assistant_turn(
    config: &ProviderConfig,
    api_key: Option<&str>,
    messages: &[ChatMessage],
    design: &Design,
    selection: &[ObjectId],
) -> Result<AssistantTurn> {
    assistant::run(config, api_key, messages, design, selection, &[]).await
}

/// [`assistant_turn`] with the document's assets ([`document_assets`]): they are copied into the
/// scratch engine, so text in embedded fonts (D-55) can be converted to objects and measured
/// and backdrop / fabric images resolve as in the document.
pub async fn assistant_turn_with_assets(
    config: &ProviderConfig,
    api_key: Option<&str>,
    messages: &[ChatMessage],
    design: &Design,
    selection: &[ObjectId],
    assets: &[(String, std::sync::Arc<Vec<u8>>)],
) -> Result<AssistantTurn> {
    assistant::run(config, api_key, messages, design, selection, assets).await
}

/// The assets `engine`'s design uses (embedded fonts, backdrop image, appliqué fabric photos),
/// shared, not copied — take them with the design snapshot, then call
/// [`assistant_turn_with_assets`].
pub fn document_assets(engine: &kasnak_engine::Engine) -> DocumentAssets {
    session::used_assets(engine.design())
        .into_iter()
        .filter_map(|name| engine.asset(&name).map(|bytes| (name, bytes)))
        .collect()
}

/// Models offered by the provider (sorted, de-duplicated).
pub async fn list_models(config: &ProviderConfig, api_key: Option<&str>) -> Result<Vec<String>> {
    let api_key = provider::clean_key(api_key);
    provider::check_key(config, api_key)?;
    let http = http::Http::new(http::QUICK_TIMEOUT)?;
    let mut models = provider::models(&http, config, api_key)
        .await
        .map_err(|e| provider::error_context(config, config.model.trim(), api_key).describe(e))?;
    models.sort();
    models.dedup();
    Ok(models)
}

/// Check that the provider is reachable and the key works; returns a short status message.
///
/// Uses the (free) model list; servers without one get a tiny chat request instead. A
/// configured model that the provider does not offer is reported as an error.
pub async fn test_connection(config: &ProviderConfig, api_key: Option<&str>) -> Result<String> {
    let api_key = provider::clean_key(api_key);
    provider::check_key(config, api_key)?;
    let name = &config.name;
    let model = config.model.trim();
    let ctx = provider::error_context(config, model, api_key);
    let http = http::Http::new(http::QUICK_TIMEOUT)?;
    match provider::models(&http, config, api_key).await {
        Ok(models) => {
            let n = models.len();
            let count = if n == 1 { "1 model".to_string() } else { format!("{n} models") };
            if models.is_empty() {
                Ok(format!("Connected to {name}."))
            } else if model.is_empty() {
                Ok(format!("Connected to {name}: {count} available. Pick one."))
            } else if provider::model_listed(&models, model) {
                Ok(format!("Connected to {name}. Model '{model}' is available ({count} in total)."))
            } else {
                let mut sorted = models.clone();
                sorted.sort();
                let some: Vec<&str> = sorted.iter().take(6).map(String::as_str).collect();
                let more = if n > some.len() { ", …" } else { "" };
                Err(Error::Other(format!(
                    "Connected to {name}, but the model '{model}' was not found. Available: {}{more}",
                    some.join(", ")
                )))
            }
        }
        Err(http::ApiError::Status { status: 404 | 405 | 501, .. }) if !model.is_empty() => {
            // No model-list endpoint: try a minimal chat request.
            let http = http::Http::new(provider::chat_timeout(config))?;
            let req = wire::ChatRequest {
                model: model.to_string(),
                system: "Reply with the single word OK.".into(),
                messages: vec![wire::Msg::user_text("ping")],
                tools: Vec::new(),
                max_tokens: 16,
                json_output: false,
            };
            provider::chat(&http, config, api_key, &req).await.map_err(|e| ctx.describe(e))?;
            Ok(format!("Connected to {name}. Model '{model}' answered."))
        }
        Err(e) => Err(ctx.describe(e)),
    }
}

/// Store an API key in the OS keychain (service "kasnak", account = provider id).
pub fn store_api_key(provider_id: &str, key: &str) -> Result<()> {
    keychain::store(provider_id, key)
}

/// Load an API key from the OS keychain; `Ok(None)` if there is none.
pub fn load_api_key(provider_id: &str) -> Result<Option<String>> {
    keychain::load(provider_id)
}

/// Remove an API key from the OS keychain (no error if absent).
pub fn delete_api_key(provider_id: &str) -> Result<()> {
    keychain::delete(provider_id)
}
