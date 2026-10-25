//! The assistant tool loop (see [`crate::assistant_turn`]).

use crate::fallback;
use crate::http::Http;
use crate::prompt::assistant_system_prompt;
use crate::provider;
use crate::session::{MAX_CALLS_PER_ROUND, NOT_FOR_ASSISTANT, ToolSession, tool_specs};
use crate::wire::{ChatRequest, Msg, ToolOutput, add_usage, normalize_history};
use crate::{AssistantTurn, ChatMessage, ProviderConfig, Role, Usage};
use kasnak_core::{Command, Design, Error, ObjectId, Result};
use serde_json::json;

/// Maximum model requests per assistant turn.
pub const MAX_TOOL_ROUNDS: usize = 8;
/// Output token limit per request (Anthropic requires one).
const MAX_OUTPUT_TOKENS: u32 = 4096;

pub(crate) async fn run(
    config: &ProviderConfig,
    api_key: Option<&str>,
    messages: &[ChatMessage],
    design: &Design,
    selection: &[ObjectId],
    assets: &[(String, std::sync::Arc<Vec<u8>>)],
) -> Result<AssistantTurn> {
    let api_key = provider::clean_key(api_key);
    provider::check_consent(config)?;
    provider::check_key(config, api_key)?;
    let model = config.model.trim().to_string();
    if model.is_empty() {
        return Err(Error::Other(format!(
            "No model is set for {}. Pick one in the AI settings.",
            config.name
        )));
    }
    match messages.last() {
        Some(m) if m.role == Role::User && !m.content.trim().is_empty() => {}
        _ => return Err(Error::Invalid("the last chat message must be a non-empty user message".into())),
    }

    let http = Http::new(provider::chat_timeout(config))?;
    let errors = provider::error_context(config, &model, api_key);
    let vision = provider::supports_vision(config);
    let tools = tool_specs(vision);
    // Text-protocol parsing also recognises the tools the assistant does not offer, so that a
    // model calling one gets a clear error instead of having its JSON shown as the answer.
    let mut tool_names: Vec<&str> = tools.iter().map(|t| t.name.as_str()).collect();
    tool_names.extend(NOT_FOR_ASSISTANT);
    let mut session = ToolSession::with_assets(design, selection, vision, assets);
    let mut native = !provider::known_without_tools(config, &model);

    let mut history: Vec<Msg> = normalize_history(
        messages
            .iter()
            .filter(|m| !m.content.trim().is_empty())
            .map(|m| match m.role {
                Role::User => Msg::user_text(m.content.clone()),
                Role::Assistant => Msg::assistant_text(m.content.clone()),
            })
            .collect(),
    );
    let mut usage: Option<Usage> = None;
    let mut reply = String::new();
    let mut finished = false;
    let mut rounds = 0;
    let mut switched = false;

    while rounds < MAX_TOOL_ROUNDS {
        let system = assistant_system_prompt(design, selection, if native { None } else { Some(&tools) });
        let req = ChatRequest {
            model: model.clone(),
            system,
            messages: history.clone(),
            tools: if native { tools.clone() } else { Vec::new() },
            max_tokens: MAX_OUTPUT_TOKENS,
            json_output: false,
        };
        let resp = match provider::chat(&http, config, api_key, &req).await {
            Ok(r) => r,
            Err(e) if native && !switched && crate::http::is_tools_unsupported(&e) => {
                // The model/server has no native tool calling: retry with the text protocol.
                native = false;
                switched = true;
                provider::remember_without_tools(config, &model);
                continue;
            }
            Err(e) => return Err(errors.describe(e)),
        };
        rounds += 1;
        usage = add_usage(usage, resp.usage);

        let mut calls = resp.tool_calls;
        let mut text = resp.text;
        let mut native_exchange = !calls.is_empty();
        let raw_text = text.clone();
        if calls.is_empty() {
            // Models without native tools (or local models that ignore them) write calls as text.
            if let Some(parsed) = fallback::parse_tool_calls(&text, &tool_names) {
                calls = parsed.calls;
                text = parsed.remaining_text;
                native_exchange = false;
            }
        }
        if calls.is_empty() {
            reply = text;
            finished = true;
            break;
        }

        let mut outputs: Vec<ToolOutput> = Vec::with_capacity(calls.len());
        for (i, call) in calls.iter().enumerate() {
            if i >= MAX_CALLS_PER_ROUND {
                outputs.push(ToolOutput {
                    call_id: call.id.clone(),
                    name: call.name.clone(),
                    content: json!({"error": format!("too many tool calls in one step (max {MAX_CALLS_PER_ROUND})")}),
                    is_error: true,
                    image: None,
                });
                continue;
            }
            outputs.push(session.execute(call));
        }
        if native_exchange {
            history.push(Msg::Assistant { text: text.clone(), tool_calls: calls, raw: resp.raw });
            history.push(Msg::ToolResults(outputs));
        } else {
            history.push(Msg::assistant_text(raw_text));
            history.push(Msg::User(fallback::results_message(&outputs)));
        }
        reply = text;
    }

    let (commands, changes, final_design) = session.into_parts();
    if !finished {
        let note = if changes.is_empty() {
            "I could not finish this request in the allowed number of steps. Please try a simpler request."
        } else {
            "I stopped after the maximum number of steps; these are the changes I made so far."
        };
        reply =
            if reply.trim().is_empty() { note.to_string() } else { format!("{}\n\n{note}", reply.trim()) };
    }
    if reply.trim().is_empty() {
        reply = if changes.is_empty() { "Done.".into() } else { changes.join("\n") };
    }
    let (proposal, changes) = if commands.is_empty() || &final_design == design {
        (None, Vec::new())
    } else {
        let label = if changes.len() == 1 {
            format!("AI: {}", crate::http::truncate(&changes[0], 60))
        } else {
            format!("AI: {} changes", changes.len())
        };
        (Some(Command::Batch { commands, label }), changes)
    };
    Ok(AssistantTurn { reply: reply.trim().to_string(), proposal, changes, usage })
}
