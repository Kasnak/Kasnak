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
//! ## Frozen public API (do not change signatures without the PM; additions are fine)
//! [`ProviderKind`], [`ProviderConfig`], [`Role`], [`ChatMessage`], [`Usage`],
//! [`AssistantTurn`], [`default_providers`], [`assistant_turn`], [`list_models`],
//! [`test_connection`], [`store_api_key`], [`load_api_key`], [`delete_api_key`].

use kasnak_core::{Command, Design, Error, ObjectId, Result};
use serde::{Deserialize, Serialize};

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
pub async fn assistant_turn(
    config: &ProviderConfig,
    api_key: Option<&str>,
    messages: &[ChatMessage],
    design: &Design,
    selection: &[ObjectId],
) -> Result<AssistantTurn> {
    let _ = (config, api_key, messages, design, selection);
    Err(Error::NotImplemented("kasnak-ai::assistant_turn"))
}

/// Models offered by the provider.
pub async fn list_models(config: &ProviderConfig, api_key: Option<&str>) -> Result<Vec<String>> {
    let _ = (config, api_key);
    Err(Error::NotImplemented("kasnak-ai::list_models"))
}

/// Check that the provider is reachable and the key works; returns a short status message.
pub async fn test_connection(config: &ProviderConfig, api_key: Option<&str>) -> Result<String> {
    let _ = (config, api_key);
    Err(Error::NotImplemented("kasnak-ai::test_connection"))
}

/// Store an API key in the OS keychain (service "kasnak", account = provider id).
pub fn store_api_key(provider_id: &str, key: &str) -> Result<()> {
    let _ = (provider_id, key);
    Err(Error::NotImplemented("kasnak-ai::store_api_key"))
}

/// Load an API key from the OS keychain; `Ok(None)` if there is none.
pub fn load_api_key(provider_id: &str) -> Result<Option<String>> {
    let _ = provider_id;
    Ok(None)
}

/// Remove an API key from the OS keychain (no error if absent).
pub fn delete_api_key(provider_id: &str) -> Result<()> {
    let _ = provider_id;
    Ok(())
}
