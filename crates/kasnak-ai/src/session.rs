//! The assistant's tool session: the shared `kasnak-tools` set run on a scratch engine.
//!
//! Every successful mutating call returns the one command it applied; the session records
//! these (batches flattened, consecutive updates of the same object collapsed) so the whole
//! turn can be replayed on the user's document as one proposed `Command::Batch`.

use crate::wire::{ImageData, ToolCall, ToolOutput, ToolSpec};
use kasnak_core::{Command, Design, Error, ObjectId};
use kasnak_engine::Engine;
use kasnak_tools::ToolOptions;
use serde_json::{Value, json};

/// Maximum tool calls executed per model round.
pub(crate) const MAX_CALLS_PER_ROUND: usize = 24;

/// Shared tools the assistant does not offer: history and file/export tools (its changes are
/// a previewed proposal the user applies or discards) and the raw JSON tools (large, and
/// the specific tools are safer for chat models).
pub(crate) const NOT_FOR_ASSISTANT: [&str; 7] =
    ["undo", "redo", "export_design", "apply_command", "get_design", "open_file", "save_design"];

fn options(vision: bool) -> ToolOptions {
    ToolOptions { vision, files: false }
}

/// Tools offered to the model.
pub(crate) fn tool_specs(vision: bool) -> Vec<ToolSpec> {
    kasnak_tools::definitions(&options(vision))
        .into_iter()
        .filter(|d| !NOT_FOR_ASSISTANT.contains(&d.name.as_str()))
        .map(|d| ToolSpec { name: d.name, description: d.description, parameters: d.input_schema })
        .collect()
}

/// Executes tool calls on a scratch copy of the design and records the applied commands.
pub(crate) struct ToolSession {
    engine: Engine,
    commands: Vec<Command>,
    changes: Vec<String>,
    selection: Vec<ObjectId>,
    vision: bool,
}

impl ToolSession {
    pub fn new(design: &Design, selection: &[ObjectId], vision: bool) -> Self {
        ToolSession {
            engine: Engine::with_design(design.clone()),
            commands: Vec::new(),
            changes: Vec::new(),
            selection: selection.to_vec(),
            vision,
        }
    }

    /// The scratch design with the changes so far.
    pub fn design(&self) -> &Design {
        self.engine.design()
    }

    /// Recorded commands, change lines and the final scratch design.
    pub fn into_parts(self) -> (Vec<Command>, Vec<String>, Design) {
        let design = self.engine.design().clone();
        (self.commands, self.changes, design)
    }

    /// Execute one tool call; errors become `{"error": …}` results for the model.
    pub fn execute(&mut self, call: &ToolCall) -> ToolOutput {
        let error = |message: String| ToolOutput {
            call_id: call.id.clone(),
            name: call.name.clone(),
            content: json!({"error": message}),
            is_error: true,
            image: None,
        };
        if NOT_FOR_ASSISTANT.contains(&call.name.as_str()) {
            let names: Vec<String> = tool_specs(self.vision).into_iter().map(|t| t.name).collect();
            return error(format!(
                "the tool '{}' is not available in the assistant. Available tools: {}",
                call.name,
                names.join(", ")
            ));
        }
        let engine = &mut self.engine;
        self.selection.retain(|id| engine.design().object(*id).is_some());
        match kasnak_tools::call(engine, &self.selection, &call.name, &call.arguments, &options(self.vision))
        {
            Ok(out) => {
                if let Some(cmd) = out.command {
                    self.record(cmd);
                }
                self.changes.extend(out.changes);
                let content = serde_json::from_str::<Value>(&out.text).unwrap_or(Value::String(out.text));
                ToolOutput {
                    call_id: call.id.clone(),
                    name: call.name.clone(),
                    content,
                    is_error: false,
                    image: out.image_png.map(|png| ImageData::png(&png)),
                }
            }
            Err(Error::Invalid(message)) => error(message),
            Err(other) => error(other.to_string()),
        }
    }

    fn record(&mut self, cmd: Command) {
        if let Command::Batch { commands, .. } = cmd {
            for c in commands {
                self.record(c);
            }
            return;
        }
        // Consecutive edits of the same object collapse into one update.
        let same_object = matches!(
            (&cmd, self.commands.last()),
            (Command::UpdateObject { object }, Some(Command::UpdateObject { object: prev })) if prev.id == object.id
        );
        match self.commands.last_mut() {
            Some(last) if same_object => *last = cmd,
            _ => self.commands.push(cmd),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kasnak_core::{FillParams, Object, Path, Shape, StitchKind};

    fn call(name: &str, args: Value) -> ToolCall {
        ToolCall { id: Some("c".into()), name: name.into(), arguments: args }
    }

    #[test]
    fn records_flat_commands_that_replay_exactly() {
        let mut d = Design::new();
        let leaf = Object::new(
            Shape::Path { path: Path::rect(-10.0, -5.0, 20.0, 10.0) },
            StitchKind::Fill(FillParams::default()),
            4,
        )
        .with_name("Leaf 1");
        let id = leaf.id;
        d.objects.push(leaf);
        let mut s = ToolSession::new(&d, &[id], false);
        for (name, args) in [
            ("set_stitch_type", json!({"type": "satin"})),
            ("set_params", json!({"params": {"spacing": 0.3}})),
            ("set_thread", json!({"color": "#123456"})),
            ("add_shape", json!({"shape": "ellipse", "width": 10})),
        ] {
            let out = s.execute(&call(name, args));
            assert!(!out.is_error, "{name}: {:?}", out.content);
        }
        let err = s.execute(&call("undo", json!({})));
        assert!(err.is_error && err.content["error"].as_str().unwrap().contains("not available"));
        let err = s.execute(&call("set_params", json!({"params": {"bogus": 1}})));
        assert!(err.is_error && err.content["error"].as_str().unwrap().contains("unknown parameter"));
        assert!(matches!(s.design().object(id).unwrap().stitch, StitchKind::Satin(_)));
        let (commands, changes, final_design) = s.into_parts();
        assert!(!commands.iter().any(|c| matches!(c, Command::Batch { .. })), "flattened");
        assert_eq!(changes.len(), 5, "{changes:?}");
        let mut replay = d.clone();
        kasnak_engine::apply_command(&mut replay, Command::Batch { commands, label: String::new() }).unwrap();
        assert_eq!(replay, final_design);
    }

    #[test]
    fn assistant_tool_list() {
        let names: Vec<String> = tool_specs(true).into_iter().map(|t| t.name).collect();
        for n in ["set_stitch_type", "set_params", "import_svg", "render_preview", "list_catalog"] {
            assert!(names.iter().any(|x| x == n), "{n}");
        }
        for n in NOT_FOR_ASSISTANT {
            assert!(!names.iter().any(|x| x == n), "{n}");
        }
        assert!(!tool_specs(false).iter().any(|t| t.name == "render_preview"));
    }
}
