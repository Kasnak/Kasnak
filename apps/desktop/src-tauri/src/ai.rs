//! AI commands (`AiApi`): provider configs, keychain, assistant turns.
//!
//! Provider configs are persisted as JSON in `<app config>/ai-providers.json` and **never**
//! contain API keys; keys live in the OS keychain through `kasnak_ai::{store,load,delete}_api_key`
//! (account = provider id). Chat turns work on a clone of the current design; the engine lock
//! is held only while cloning, never across network I/O. Cloud providers require the one-time
//! consent flag (`consented`) before any design data is sent (PLAN.md §11.4).
//!
//! Network futures run via `block_on` on a blocking worker thread, so this crate does not
//! depend on `kasnak-ai` futures being `Send`.

use crate::host::{HostState, write_atomic};
use crate::session::{CmdResult, Documents, blocking, log_call};
use kasnak_ai::{AssistantTurn, ChatMessage, ProviderConfig};
use kasnak_core::ObjectId;
use serde::Serialize;
use std::fs;
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};
use std::time::Instant;
use tauri::{AppHandle, Manager};

/// Serialises read-modify-write of the provider file.
static PROVIDERS_LOCK: Mutex<()> = Mutex::new(());

/// `AiProvider` in `@kasnak/engine-api`: config plus whether a key is stored.
#[derive(Debug, Clone, Serialize)]
pub struct ProviderView {
    #[serde(flatten)]
    pub config: ProviderConfig,
    pub has_key: bool,
}

/// `{ ok, message }` result of a connection test.
#[derive(Debug, Clone, Serialize)]
pub struct TestResult {
    pub ok: bool,
    pub message: String,
}

fn providers_path(app: &AppHandle) -> PathBuf {
    app.state::<HostState>().config_dir().join("ai-providers.json")
}

fn read_configs(app: &AppHandle) -> Vec<ProviderConfig> {
    fs::read(providers_path(app)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn write_configs(app: &AppHandle, configs: &[ProviderConfig]) -> CmdResult<()> {
    let json = serde_json::to_vec_pretty(configs).map_err(|e| e.to_string())?;
    write_atomic(&providers_path(app), &json).map_err(|e| format!("cannot save AI providers: {e}"))
}

fn views(configs: Vec<ProviderConfig>) -> Vec<ProviderView> {
    configs
        .into_iter()
        .map(|config| {
            let has_key = matches!(kasnak_ai::load_api_key(&config.id), Ok(Some(k)) if !k.is_empty());
            ProviderView { config, has_key }
        })
        .collect()
}

fn find(app: &AppHandle, id: &str) -> CmdResult<ProviderConfig> {
    read_configs(app).into_iter().find(|c| c.id == id).ok_or_else(|| format!("unknown AI provider '{id}'"))
}

fn validate_config(c: &ProviderConfig) -> CmdResult<()> {
    let id_ok = !c.id.is_empty()
        && c.id.len() <= 64
        && c.id.chars().all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.'));
    if !id_ok {
        return Err("provider id must be 1–64 characters of letters, digits, '-', '_' or '.'".into());
    }
    let url = c.base_url.to_ascii_lowercase();
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return Err("the provider URL must start with http:// or https://".into());
    }
    if c.name.trim().is_empty() {
        return Err("the provider needs a name".into());
    }
    Ok(())
}

/// Key from the keychain (`None` when absent or unavailable).
fn key_of(id: &str) -> Option<String> {
    kasnak_ai::load_api_key(id).ok().flatten().filter(|k| !k.is_empty())
}

/// Run an async `kasnak-ai` call to completion on a blocking worker thread.
async fn run_ai<R, Fut, F>(name: &'static str, make: F) -> CmdResult<R>
where
    R: Send + 'static,
    Fut: std::future::Future<Output = CmdResult<R>>,
    F: FnOnce() -> Fut + Send + 'static,
{
    tauri::async_runtime::spawn_blocking(move || {
        let started = Instant::now();
        let result = tauri::async_runtime::block_on(make());
        log_call(name, started, result.as_ref().err());
        result
    })
    .await
    .map_err(|e| format!("internal error: {e}"))?
}

// ----- commands --------------------------------------------------------------------------

#[tauri::command]
pub async fn ai_presets() -> CmdResult<Vec<ProviderConfig>> {
    Ok(kasnak_ai::default_providers())
}

#[tauri::command]
pub async fn ai_providers(app: AppHandle) -> CmdResult<Vec<ProviderView>> {
    blocking("ai_providers", move || Ok(views(read_configs(&app)))).await
}

/// Create or update a provider. `api_key`: non-empty = store, `""` = delete, `null` = keep.
#[tauri::command]
pub async fn ai_save_provider(
    app: AppHandle,
    config: ProviderConfig,
    api_key: Option<String>,
) -> CmdResult<Vec<ProviderView>> {
    validate_config(&config)?;
    blocking("ai_save_provider", move || {
        let _guard = PROVIDERS_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
        match api_key.as_deref().map(str::trim) {
            Some("") => kasnak_ai::delete_api_key(&config.id).map_err(|e| e.to_string())?,
            Some(key) => kasnak_ai::store_api_key(&config.id, key).map_err(|e| e.to_string())?,
            None => {}
        }
        let mut configs = read_configs(&app);
        match configs.iter_mut().find(|c| c.id == config.id) {
            Some(slot) => *slot = config,
            None => configs.push(config),
        }
        write_configs(&app, &configs)?;
        Ok(views(configs))
    })
    .await
}

#[tauri::command]
pub async fn ai_remove_provider(app: AppHandle, id: String) -> CmdResult<Vec<ProviderView>> {
    blocking("ai_remove_provider", move || {
        let _guard = PROVIDERS_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
        let mut configs = read_configs(&app);
        configs.retain(|c| c.id != id);
        write_configs(&app, &configs)?;
        // The key goes with the provider; a missing keychain entry is not an error.
        let _ = kasnak_ai::delete_api_key(&id);
        Ok(views(configs))
    })
    .await
}

#[tauri::command]
pub async fn ai_test_provider(app: AppHandle, id: String) -> CmdResult<TestResult> {
    let config = find(&app, &id)?;
    run_ai("ai_test_provider", move || async move {
        let key = key_of(&config.id);
        Ok(match kasnak_ai::test_connection(&config, key.as_deref()).await {
            Ok(message) => TestResult { ok: true, message },
            Err(e) => TestResult { ok: false, message: e.to_string() },
        })
    })
    .await
}

#[tauri::command]
pub async fn ai_list_models(app: AppHandle, id: String) -> CmdResult<Vec<String>> {
    let config = find(&app, &id)?;
    run_ai("ai_list_models", move || async move {
        let key = key_of(&config.id);
        kasnak_ai::list_models(&config, key.as_deref()).await.map_err(|e| e.to_string())
    })
    .await
}

/// One assistant turn on a copy of the current design (the document is not modified).
#[tauri::command]
pub async fn ai_chat(
    app: AppHandle,
    provider_id: String,
    messages: Vec<ChatMessage>,
    selection: Vec<ObjectId>,
) -> CmdResult<AssistantTurn> {
    let config = find(&app, &provider_id)?;
    if !config.local && !config.consented {
        return Err(format!(
            "'{}' is a cloud provider: accept the one-time consent before sending your design to it.",
            config.name
        ));
    }
    if messages.is_empty() {
        return Err("the conversation is empty".into());
    }
    // The assistant works on the active document (tab).
    let doc = app.state::<Documents>().active();
    run_ai("ai_chat", move || async move {
        // Snapshot under the lock, release it before any network I/O.
        // Embedded fonts and images go along so text in them works in the scratch engine.
        let (design, assets) = {
            let session = doc.session.lock().unwrap_or_else(PoisonError::into_inner);
            (session.engine.design_arc(), kasnak_ai::document_assets(&session.engine))
        };
        let key = key_of(&config.id);
        kasnak_ai::assistant_turn_with_assets(
            &config,
            key.as_deref(),
            &messages,
            &design,
            &selection,
            &assets,
        )
        .await
        .map_err(|e| e.to_string())
    })
    .await
}

/// The assistant answer of a region suggestion (AD-10): one line per suggestion with its reason,
/// the proposal built by `kasnak_ai::suggestions_to_command` (one batch, nothing applied).
pub fn suggestions_turn(design: &kasnak_core::Design, s: kasnak_ai::RegionSuggestions) -> AssistantTurn {
    let (proposal, changes) = kasnak_ai::suggestions_to_command(design, &s.suggestions);
    let mut lines: Vec<String> = Vec::new();
    for x in &s.suggestions {
        let name = design.object(x.id).map(|o| o.name.trim().to_string()).filter(|n| !n.is_empty());
        let reason = x.reason.trim();
        if !reason.is_empty() {
            lines.push(format!("- {}: {reason}", name.unwrap_or_else(|| "Region".into())));
        }
    }
    let reply = match (&proposal, lines.is_empty()) {
        (None, true) => "The regions look fine as they are.".to_string(),
        (None, false) => format!("The regions look fine as they are.\n{}", lines.join("\n")),
        (Some(_), true) => format!("I suggest {} change(s) to the regions.", changes.len()),
        (Some(_), false) => {
            format!("I suggest {} change(s) to the regions:\n{}", changes.len(), lines.join("\n"))
        }
    };
    AssistantTurn { reply, proposal, changes, usage: s.usage }
}

/// Ask a vision model to improve auto-digitized regions (`AiApi.suggestRegions`, AD-10): the
/// source image as the raw body, the provider id in `x-kasnak-name`, the region ids (JSON array)
/// in `x-kasnak-options`. Works on a copy of the active document's design; same consent and key
/// rules as chat. Nothing is applied.
#[tauri::command]
pub async fn ai_suggest_regions(
    app: AppHandle,
    request: tauri::ipc::Request<'_>,
) -> CmdResult<AssistantTurn> {
    let provider_id = crate::host::name_header(&request)?;
    let regions: Vec<ObjectId> = serde_json::from_value(crate::host::options_header(&request)?)
        .map_err(|e| format!("bad region list: {e}"))?;
    let image = crate::host::raw_body(&request)?;
    let config = find(&app, &provider_id)?;
    if !config.local && !config.consented {
        return Err(format!(
            "'{}' is a cloud provider: accept the one-time consent before sending your design to it.",
            config.name
        ));
    }
    let doc = app.state::<Documents>().active();
    run_ai("ai_suggest_regions", move || async move {
        let design = doc.session.lock().unwrap_or_else(PoisonError::into_inner).engine.design_arc();
        let key = key_of(&config.id);
        let s = kasnak_ai::suggest_regions(&config, key.as_deref(), &image, &design, &regions)
            .await
            .map_err(|e| e.to_string())?;
        Ok(suggestions_turn(&design, s))
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suggestions_become_one_proposal() {
        let mut design = kasnak_core::Design::default();
        let mut o = kasnak_core::Object::new(
            kasnak_core::Shape::Path { path: kasnak_core::Path::rect(0.0, 0.0, 10.0, 10.0) },
            kasnak_core::StitchKind::Fill(kasnak_core::FillParams::default()),
            0,
        );
        o.name = "Leaf".into();
        let id = o.id;
        design.objects.push(o);
        let s = kasnak_ai::RegionSuggestions {
            suggestions: vec![kasnak_ai::RegionSuggestion {
                id,
                stitch: None,
                angle_deg: Some(30.0),
                order: None,
                reason: "follow the leaf".into(),
            }],
            usage: None,
        };
        let turn = suggestions_turn(&design, s);
        assert!(turn.proposal.is_some(), "{turn:?}");
        assert!(turn.reply.contains("Leaf: follow the leaf"), "{}", turn.reply);
        let empty =
            suggestions_turn(&design, kasnak_ai::RegionSuggestions { suggestions: vec![], usage: None });
        assert!(empty.proposal.is_none() && empty.reply.starts_with("The regions look fine"));
        let v = serde_json::to_value(&turn).unwrap();
        assert!(v.get("reply").is_some() && v.get("changes").is_some() && v.get("usage").is_some());
    }

    #[test]
    fn provider_view_flattens_config() {
        let config = kasnak_ai::default_providers().remove(0);
        let v = serde_json::to_value(ProviderView { config, has_key: true }).unwrap();
        assert_eq!(v["has_key"], true);
        assert!(v.get("base_url").is_some());
        assert!(v.get("kind").is_some());
        assert!(v.get("config").is_none());
    }

    #[test]
    fn config_validation() {
        let mut c = kasnak_ai::default_providers().remove(0);
        assert!(validate_config(&c).is_ok());
        c.id = "bad id!".into();
        assert!(validate_config(&c).is_err());
        c.id = "ok".into();
        c.base_url = "file:///etc/passwd".into();
        assert!(validate_config(&c).is_err());
    }
}
