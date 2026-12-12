//! The assistant's tool session: the shared `kasnak-tools` set run on a scratch engine.
//!
//! Every successful mutating call returns the one command it applied; the session records
//! these (batches flattened, consecutive updates of the same object collapsed) so the whole
//! turn can be replayed on the user's document as one proposed `Command::Batch`.

use crate::wire::{ImageData, ToolCall, ToolOutput, ToolSpec};
use kasnak_core::{Command, Design, Error, FontRef, ObjectId, Shape, StitchKind};
use kasnak_engine::Engine;
use kasnak_tools::ToolOptions;
use serde_json::{Value, json};
use std::sync::Arc;

/// Asset bytes of a document by name (embedded fonts, backdrop image, appliqué fabric photos).
pub type DocumentAssets = Vec<(String, Arc<Vec<u8>>)>;

/// Names of the assets `design` uses: the backdrop image, embedded fonts of text objects (D-55)
/// and appliqué fabric photos (AP-07).
pub(crate) fn used_assets(design: &Design) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut add = |name: &str| {
        if !name.is_empty() && !out.iter().any(|n| n == name) {
            out.push(name.to_string());
        }
    };
    if let Some(b) = &design.backdrop {
        add(&b.asset);
    }
    for o in &design.objects {
        if let Shape::Text(t) = &o.shape
            && let FontRef::Embedded { asset } = &t.font
        {
            add(asset);
        }
        if let StitchKind::Applique(p) = &o.stitch
            && let Some(image) = p.fabric.as_ref().and_then(|f| f.image.as_deref())
        {
            add(image);
        }
    }
    out
}

/// Store the assets the design uses in `engine` through its public asset API. Names are
/// content-addressed, so the engine stores each under the name the design refers to (an asset
/// another writer named differently stays unresolved, as in the app).
fn copy_assets(engine: &mut Engine, assets: &[(String, Arc<Vec<u8>>)]) {
    let used = used_assets(engine.design());
    for (name, bytes) in assets.iter().filter(|(n, _)| used.contains(n)) {
        let _ = if name.starts_with(kasnak_engine::FONT_ASSET_PREFIX) {
            engine.put_font_asset(bytes, name)
        } else {
            engine.put_asset(bytes, name)
        };
    }
}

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
        Self::with_assets(design, selection, vision, &[])
    }

    /// A session on a scratch copy of `design` with the document's `assets` (embedded fonts,
    /// backdrop and fabric images), so text with embedded fonts can be converted and measured.
    pub fn with_assets(
        design: &Design,
        selection: &[ObjectId],
        vision: bool,
        assets: &[(String, Arc<Vec<u8>>)],
    ) -> Self {
        let mut engine = Engine::with_design(design.clone());
        copy_assets(&mut engine, assets);
        ToolSession {
            engine,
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
        // A batch (wave Z) may not reach the tools the assistant is not offered either.
        let batched = (call.name == "batch")
            .then(|| call.arguments.get("steps").and_then(Value::as_array))
            .flatten()
            .and_then(|steps| {
                steps
                    .iter()
                    .filter_map(|s| s.get("tool").and_then(Value::as_str))
                    .find(|t| NOT_FOR_ASSISTANT.contains(t))
            });
        if let Some(tool) = batched {
            return error(format!(
                "the tool '{tool}' is not available in the assistant, also not inside batch"
            ));
        }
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
        let steps = json!({"steps": [{"tool": "get_design", "args": {}}]});
        let err = s.execute(&call("batch", steps));
        assert!(err.is_error && err.content["error"].as_str().unwrap().contains("inside batch"));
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
    fn embedded_fonts_reach_the_scratch_engine() {
        use kasnak_core::TextSpec;
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../kasnak-text/assets/fonts/kasnak-serif.kasfont");
        let bytes = std::fs::read(path).expect("bundled font");
        let mut engine = Engine::new();
        let asset = engine.put_font_asset(&bytes, "kasnak-serif.kasfont").unwrap();
        let spec = TextSpec {
            text: "AB".into(),
            height_mm: 15.0,
            font: FontRef::Embedded { asset: asset.clone() },
            ..Default::default()
        };
        let text = Object::new(Shape::Text(spec), StitchKind::Satin(Default::default()), 0).with_name("Word");
        engine.apply(Command::AddObject { object: text, index: None }).unwrap();
        let design = engine.design().clone();
        let assets = crate::document_assets(&engine);
        assert_eq!(assets.iter().map(|a| a.0.clone()).collect::<Vec<_>>(), vec![asset.clone()]);
        let convert = call("shape_objects", json!({"op": "text_to_objects", "ids": ["Word"]}));
        // Without the assets the scratch engine cannot read the font …
        let mut bare = ToolSession::new(&design, &[], false);
        assert!(bare.execute(&convert).is_error);
        // … with them, font facts and text to objects work as on the document.
        let mut s = ToolSession::with_assets(&design, &[], false, &assets);
        let info = s.execute(&call("list_catalog", json!({"kind": "fonts", "font": asset})));
        assert!(!info.is_error, "{:?}", info.content);
        assert!(info.content["height_mm"]["min"].as_f64().unwrap() > 0.0);
        let out = s.execute(&convert);
        assert!(!out.is_error, "{:?}", out.content);
        let (commands, changes, final_design) = s.into_parts();
        assert_eq!(changes.len(), 1, "{changes:?}");
        assert!(
            final_design.objects.len() >= 2
                && final_design.objects.iter().all(|o| !matches!(o.shape, Shape::Text(_)))
        );
        // The proposal replays on the user's document.
        let mut replay = design.clone();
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
