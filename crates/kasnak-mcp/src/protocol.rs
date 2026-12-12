//! MCP message handling shared by every transport (JSON-RPC 2.0 dispatch, tools, resources).

use crate::time::now_rfc3339;
use crate::{Activity, ActivityLog, EngineAccess};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use kasnak_engine::{Engine, RenderOptions};
use kasnak_tools::{ToolDef, ToolOptions, ToolOutput};
use serde_json::{Map, Value, json};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

/// Newest MCP specification revision this server implements.
pub const LATEST_PROTOCOL_VERSION: &str = "2025-11-25";

/// Every MCP revision this server accepts, newest first.
pub const SUPPORTED_PROTOCOL_VERSIONS: &[&str] = &["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

/// JSON-RPC / MCP error codes.
pub(crate) mod code {
    pub const PARSE_ERROR: i64 = -32700;
    pub const INVALID_REQUEST: i64 = -32600;
    pub const METHOD_NOT_FOUND: i64 = -32601;
    pub const INVALID_PARAMS: i64 = -32602;
    pub const INTERNAL_ERROR: i64 = -32603;
    /// Implementation-defined: the bridge cannot reach the Kasnak app.
    pub const SERVER_UNAVAILABLE: i64 = -32000;
    /// MCP: resource not found.
    pub const RESOURCE_NOT_FOUND: i64 = -32002;
}

/// URI of the design JSON resource.
pub(crate) const RES_DESIGN: &str = "kasnak://design";
/// URI of the design summary resource.
pub(crate) const RES_SUMMARY: &str = "kasnak://design/summary";
/// URI of the rendered preview resource.
pub(crate) const RES_PREVIEW: &str = "kasnak://design/preview.png";

/// Size of the preview resource image (pixels per side).
const PREVIEW_PX: u32 = 768;

/// Added to the tool-set instructions for MCP clients.
const MCP_NOTES: &str = "\n\n## Using Kasnak over MCP\n\
- Each tool call that changes the design is exactly one undo step. In the Kasnak app the user \
sees your changes live and can undo them.\n\
- Resources: `kasnak://design` (full design JSON), `kasnak://design/summary` (compact summary), \
`kasnak://design/preview.png` (rendered preview image).";

/// Used when the tool set provides no instructions.
const FALLBACK_INSTRUCTIONS: &str = "Kasnak is a machine-embroidery design tool. Units are \
millimetres, Y points down, the origin is the hoop centre. Inspect the design before changing it.";

/// A JSON-RPC error.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct RpcError {
    pub code: i64,
    pub message: String,
    pub data: Option<Value>,
}

impl RpcError {
    pub fn new(code: i64, message: impl Into<String>) -> Self {
        RpcError { code, message: message.into(), data: None }
    }

    fn invalid_params(message: impl Into<String>) -> Self {
        RpcError::new(code::INVALID_PARAMS, message)
    }
}

/// `{"jsonrpc":"2.0","id":…,"result":…}`.
pub(crate) fn result_response(id: Value, result: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "result": result})
}

/// `{"jsonrpc":"2.0","id":…,"error":{…}}`.
pub(crate) fn error_response(id: Value, code: i64, message: impl Into<String>) -> Value {
    rpc_error_response(id, RpcError::new(code, message))
}

fn rpc_error_response(id: Value, error: RpcError) -> Value {
    let mut e = json!({"code": error.code, "message": error.message});
    if let Some(data) = error.data {
        e["data"] = data;
    }
    json!({"jsonrpc": "2.0", "id": id, "error": e})
}

/// True for a single `initialize` request.
pub(crate) fn is_initialize_request(msg: &Value) -> bool {
    msg.get("method").and_then(Value::as_str) == Some("initialize") && msg.get("id").is_some()
}

/// The protocol version to answer for a client's requested version.
pub(crate) fn negotiate_version(requested: Option<&str>) -> &'static str {
    requested
        .and_then(|r| SUPPORTED_PROTOCOL_VERSIONS.iter().copied().find(|v| *v == r))
        .unwrap_or(LATEST_PROTOCOL_VERSION)
}

/// MCP tool description of a Kasnak tool.
pub(crate) fn tool_to_mcp(def: &ToolDef) -> Value {
    let mut schema = match &def.input_schema {
        Value::Object(m) => m.clone(),
        _ => Map::new(),
    };
    // MCP requires an object schema.
    schema.insert("type".into(), json!("object"));
    if !schema.contains_key("properties") {
        schema.insert("properties".into(), json!({}));
    }
    json!({
        "name": def.name,
        "title": def.title,
        "description": def.description,
        "inputSchema": Value::Object(schema),
        "annotations": {
            "title": def.title,
            "readOnlyHint": def.read_only,
            // MCP's default is `true`; state it for every tool.
            "destructiveHint": !def.read_only && def.destructive,
            "openWorldHint": false,
        },
    })
}

/// The resources this server offers.
pub(crate) fn resource_list() -> Value {
    json!([
        {
            "uri": RES_DESIGN,
            "name": "design",
            "title": "Design (JSON)",
            "description": "The complete current design as Kasnak design JSON: objects, threads, settings.",
            "mimeType": "application/json",
        },
        {
            "uri": RES_SUMMARY,
            "name": "design-summary",
            "title": "Design summary",
            "description": "Compact description of the design (objects, threads, settings, selection) for the model.",
            "mimeType": "text/plain",
        },
        {
            "uri": RES_PREVIEW,
            "name": "design-preview",
            "title": "Design preview",
            "description": "The current design rendered as a PNG image.",
            "mimeType": "image/png",
        },
    ])
}

/// Outcome of one tool call.
#[derive(Debug)]
struct ToolRun {
    ok: bool,
    change: Option<String>,
    result: Value,
}

impl ToolRun {
    fn failed(message: impl Into<String>) -> Self {
        ToolRun { ok: false, change: None, result: tool_error_result(message) }
    }
}

/// `CallToolResult` with `isError: true`.
pub(crate) fn tool_error_result(message: impl Into<String>) -> Value {
    json!({"content": [{"type": "text", "text": message.into()}], "isError": true})
}

/// `CallToolResult` of a successful tool; a `terse` call (wave Z) gets only its own short answer.
pub(crate) fn tool_result(out: &ToolOutput, terse: bool) -> Value {
    let mut text = out.text.clone();
    let missing: Vec<&String> = out.changes.iter().filter(|c| !terse && !text.contains(c.as_str())).collect();
    if !missing.is_empty() {
        if !text.is_empty() {
            text.push_str("\n\n");
        }
        text.push_str("Changes:");
        for c in missing {
            text.push_str("\n- ");
            text.push_str(c);
        }
    }
    let mut content = Vec::new();
    if !text.is_empty() || out.image_png.is_none() {
        content.push(json!({"type": "text", "text": text}));
    }
    if let Some(png) = &out.image_png {
        content.push(json!({"type": "image", "data": BASE64.encode(png), "mimeType": "image/png"}));
    }
    json!({"content": content, "isError": false})
}

/// Text of a caught panic.
fn panic_message(payload: &(dyn std::any::Any + Send)) -> String {
    if let Some(s) = payload.downcast_ref::<&str>() {
        (*s).to_string()
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.clone()
    } else {
        "unknown panic".to_string()
    }
}

/// Run `f` on the engine, catching panics so the host's lock is never poisoned. `None` when
/// the host did not run the closure.
fn on_engine<T>(
    access: &dyn EngineAccess,
    mut f: impl FnMut(&mut Engine) -> Result<T, String>,
) -> Option<Result<T, String>> {
    let mut out = None;
    access.with_engine(&mut |engine| {
        let r = catch_unwind(AssertUnwindSafe(|| f(engine)));
        out = Some(r.unwrap_or_else(|p| Err(format!("internal error: {}", panic_message(p.as_ref())))));
    });
    out
}

/// Run one tool (blocking). Whenever the engine revision changed (a command was applied, or
/// undo/redo/open/new without a command) [`EngineAccess::changed`] is called after the engine
/// was released, with the command's undo label if there is one.
fn run_tool(
    access: &dyn EngineAccess,
    name: &str,
    title: &str,
    args: &Value,
    options: &ToolOptions,
) -> ToolRun {
    let selection = access.selection();
    let run = on_engine(access, |engine| {
        let before = engine.revision();
        let out = kasnak_tools::call(engine, &selection, name, args, options).map_err(|e| e.to_string());
        Ok((out, before, engine.revision()))
    });
    let (out, before, after) = match run {
        None => return ToolRun::failed("The Kasnak engine is not available."),
        Some(Err(message)) => return ToolRun::failed(message),
        Some(Ok(r)) => r,
    };
    let label = out.as_ref().ok().and_then(|o| o.command.as_ref()).map(|c| c.label());
    let changed = after != before;
    if changed {
        access.changed(after, label.as_deref(), name);
    }
    match out {
        Err(message) => ToolRun { ok: false, change: None, result: tool_error_result(message) },
        Ok(o) => {
            let change = changed.then(|| label.unwrap_or_else(|| title.to_string()));
            let terse = args.get("terse").and_then(Value::as_bool).unwrap_or(false);
            ToolRun { ok: true, change, result: tool_result(&o, terse) }
        }
    }
}

/// Fallback summary when the tool set provides none.
fn basic_summary(engine: &Engine) -> String {
    let d = engine.design();
    let name = if d.meta.name.trim().is_empty() { "Untitled" } else { d.meta.name.as_str() };
    format!("Design \"{name}\": {} objects, {} threads.", d.objects.len(), d.palette.len())
}

/// Read one resource (blocking).
fn read_resource_blocking(access: &dyn EngineAccess, uri: &str) -> Result<Value, RpcError> {
    let selection = if uri == RES_SUMMARY { access.selection() } else { Vec::new() };
    let content = on_engine(access, |engine| match uri {
        RES_DESIGN => serde_json::to_string(engine.design())
            .map(|text| json!({"uri": uri, "mimeType": "application/json", "text": text}))
            .map_err(|e| e.to_string()),
        RES_SUMMARY => {
            let mut text = kasnak_tools::design_context(engine.design(), &selection);
            if text.trim().is_empty() {
                text = basic_summary(engine);
            }
            Ok(json!({"uri": uri, "mimeType": "text/plain", "text": text}))
        }
        RES_PREVIEW => {
            if engine.design().objects.is_empty() {
                return Err("The design is empty; there is nothing to preview yet.".to_string());
            }
            let options = RenderOptions { width_px: PREVIEW_PX, height_px: PREVIEW_PX, ..Default::default() };
            engine
                .render_png(&options)
                .map(|png| json!({"uri": uri, "mimeType": "image/png", "blob": BASE64.encode(png)}))
                .map_err(|e| format!("could not render the preview: {e}"))
        }
        _ => Err(format!("Resource not found: {uri}")),
    });
    match content {
        None => Err(RpcError::new(code::INTERNAL_ERROR, "The Kasnak engine is not available.")),
        Some(Err(message)) => Err(RpcError::new(code::INTERNAL_ERROR, message)),
        Some(Ok(c)) => Ok(json!({"contents": [c]})),
    }
}

/// The transport-independent MCP server.
pub(crate) struct Core {
    access: Arc<dyn EngineAccess>,
    tools: ToolOptions,
    activity: Arc<ActivityLog>,
}

impl Core {
    /// Server for `access`; `files` offers the file-system tools.
    pub fn new(access: Arc<dyn EngineAccess>, files: bool) -> Self {
        Core {
            access,
            tools: ToolOptions { vision: true, files },
            activity: Arc::new(ActivityLog::default()),
        }
    }

    /// The activity log (newest first).
    pub fn activity(&self) -> Vec<Activity> {
        self.activity.snapshot()
    }

    /// Handle one JSON text (a message or a batch). Returns the reply, if any.
    #[cfg(test)]
    pub async fn handle_bytes(&self, bytes: &[u8]) -> Option<Value> {
        match serde_json::from_slice::<Value>(bytes) {
            Ok(v) => self.handle_value(v).await,
            Err(e) => Some(error_response(Value::Null, code::PARSE_ERROR, format!("Parse error: {e}"))),
        }
    }

    /// Handle one parsed message or batch. Returns the reply, if any (none for notifications).
    pub async fn handle_value(&self, msg: Value) -> Option<Value> {
        match msg {
            Value::Array(items) => {
                if items.is_empty() {
                    return Some(error_response(
                        Value::Null,
                        code::INVALID_REQUEST,
                        "Invalid Request: empty batch",
                    ));
                }
                let mut replies = Vec::new();
                for item in items {
                    if let Some(r) = self.handle_message(item).await {
                        replies.push(r);
                    }
                }
                (!replies.is_empty()).then_some(Value::Array(replies))
            }
            other => self.handle_message(other).await,
        }
    }

    async fn handle_message(&self, msg: Value) -> Option<Value> {
        let Value::Object(obj) = msg else {
            return Some(error_response(
                Value::Null,
                code::INVALID_REQUEST,
                "Invalid Request: expected an object",
            ));
        };
        let id = obj.get("id").cloned();
        let valid_id = id.as_ref().is_none_or(|i| i.is_string() || i.is_number());
        if obj.get("jsonrpc").and_then(Value::as_str) != Some("2.0") || !valid_id {
            let id = id.filter(|_| valid_id).unwrap_or(Value::Null);
            return Some(error_response(id, code::INVALID_REQUEST, "Invalid Request: expected JSON-RPC 2.0"));
        }
        let Some(method) = obj.get("method").and_then(Value::as_str) else {
            // A response from the client (this server never sends requests): nothing to do.
            if obj.contains_key("result") || obj.contains_key("error") {
                return None;
            }
            return Some(error_response(
                id.unwrap_or(Value::Null),
                code::INVALID_REQUEST,
                "Invalid Request: no method",
            ));
        };
        // Notifications (no id) get no reply; none of them needs handling here.
        let id = id?;
        let params = match obj.get("params") {
            None | Some(Value::Null) => Value::Object(Map::new()),
            Some(p @ Value::Object(_)) => p.clone(),
            Some(_) => {
                return Some(error_response(id, code::INVALID_PARAMS, "Invalid params: expected an object"));
            }
        };
        Some(match self.dispatch(method, &params).await {
            Ok(result) => result_response(id, result),
            Err(e) => rpc_error_response(id, e),
        })
    }

    async fn dispatch(&self, method: &str, params: &Value) -> Result<Value, RpcError> {
        match method {
            "initialize" => Ok(self.initialize(params)),
            "ping" => Ok(json!({})),
            "tools/list" => Ok(json!({"tools": self.tool_list()})),
            "tools/call" => self.call_tool(params).await,
            "resources/list" => Ok(json!({"resources": resource_list()})),
            "resources/templates/list" => Ok(json!({"resourceTemplates": []})),
            "resources/read" => self.read_resource(params).await,
            "prompts/list" => Ok(json!({"prompts": []})),
            "logging/setLevel" => Ok(json!({})),
            _ => Err(RpcError::new(code::METHOD_NOT_FOUND, format!("Method not found: {method}"))),
        }
    }

    fn initialize(&self, params: &Value) -> Value {
        let version = negotiate_version(params.get("protocolVersion").and_then(Value::as_str));
        let mut instructions = kasnak_tools::instructions();
        if instructions.trim().is_empty() {
            instructions = FALLBACK_INSTRUCTIONS.to_string();
        }
        instructions.push_str(MCP_NOTES);
        json!({
            "protocolVersion": version,
            "capabilities": {
                "tools": {"listChanged": false},
                "resources": {"subscribe": false, "listChanged": false},
            },
            "serverInfo": {
                "name": "kasnak",
                "title": "Kasnak embroidery",
                "version": env!("CARGO_PKG_VERSION"),
            },
            "instructions": instructions,
        })
    }

    fn tool_list(&self) -> Vec<Value> {
        kasnak_tools::definitions(&self.tools).iter().map(tool_to_mcp).collect()
    }

    async fn call_tool(&self, params: &Value) -> Result<Value, RpcError> {
        let name = params
            .get("name")
            .and_then(Value::as_str)
            .ok_or_else(|| RpcError::invalid_params("tools/call needs a tool `name`"))?
            .to_string();
        let args = match params.get("arguments") {
            None | Some(Value::Null) => Value::Object(Map::new()),
            Some(a @ Value::Object(_)) => a.clone(),
            Some(_) => return Err(RpcError::invalid_params("tool `arguments` must be an object")),
        };
        let Some(title) =
            kasnak_tools::definitions(&self.tools).into_iter().find(|d| d.name == name).map(|d| d.title)
        else {
            return Err(RpcError::invalid_params(format!("Unknown tool: {name}")));
        };
        let access = self.access.clone();
        let options = self.tools;
        let tool = name.clone();
        let run =
            tokio::task::spawn_blocking(move || run_tool(access.as_ref(), &tool, &title, &args, &options))
                .await
                .unwrap_or_else(|e| ToolRun::failed(format!("internal error: {e}")));
        self.activity.push(Activity { at: now_rfc3339(), tool: name, ok: run.ok, change: run.change });
        Ok(run.result)
    }

    async fn read_resource(&self, params: &Value) -> Result<Value, RpcError> {
        let uri = params
            .get("uri")
            .and_then(Value::as_str)
            .ok_or_else(|| RpcError::invalid_params("resources/read needs a `uri`"))?
            .to_string();
        if ![RES_DESIGN, RES_SUMMARY, RES_PREVIEW].contains(&uri.as_str()) {
            let mut e = RpcError::new(code::RESOURCE_NOT_FOUND, format!("Resource not found: {uri}"));
            e.data = Some(json!({"uri": uri}));
            return Err(e);
        }
        let access = self.access.clone();
        tokio::task::spawn_blocking(move || read_resource_blocking(access.as_ref(), &uri))
            .await
            .unwrap_or_else(|e| Err(RpcError::new(code::INTERNAL_ERROR, format!("internal error: {e}"))))
    }
}
