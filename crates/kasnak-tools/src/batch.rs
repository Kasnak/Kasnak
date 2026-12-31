//! Wave Z (D-66) agent conveniences: `terse` answers and the all-or-nothing `batch` tool.
//!
//! ## Batch references
//! A string argument of a step that is **exactly** `$N` or `$N.path` is replaced by (a part of)
//! the JSON result of step `N` (0 = the first step, only earlier steps): `path` is a list of
//! object keys and list positions separated by dots, e.g. `"$0.added.0"` = the first object
//! step 0 added, `"$1"` = step 1's whole result. Strings anywhere in the arguments are resolved
//! (also inside lists such as `ids`); other strings are left alone, and `"$$…"` is the literal
//! text `"$…"`. Every step that changes the design reports `added` (short ids, possibly empty).

use crate::ToolOptions;
use crate::defs::takes_terse;
use crate::diff::diff_commands;
use crate::exec::{Ctx, Outcome, error_text, issue_json, step_label};
use crate::params::boolean;
use crate::summary::{id_prefix_len, short_id, truncate};
use kasnak_core::{Command, ObjectId};
use kasnak_engine::{Engine, Warning};
use serde_json::{Map, Value, json};
use std::borrow::Cow;
use std::collections::HashSet;

/// Tools a batch cannot run: history moves, nested batches and whole-file operations.
const NOT_IN_BATCH: [&str; 5] = ["batch", "undo", "redo", "open_file", "save_design"];
/// Most steps in one batch.
pub(crate) const MAX_STEPS: usize = 100;

/// Split `terse` off the arguments of a tool that takes it (double-encoded arguments too).
pub(crate) fn take_terse<'a>(
    name: &str,
    args: &'a Value,
    options: &ToolOptions,
) -> Result<(Cow<'a, Value>, bool), String> {
    if !takes_terse(name, options) {
        return Ok((Cow::Borrowed(args), false));
    }
    let mut map = match args {
        Value::Object(m) if m.contains_key("terse") => m.clone(),
        Value::String(s) => match serde_json::from_str::<Value>(s) {
            Ok(Value::Object(m)) if m.contains_key("terse") => m,
            _ => return Ok((Cow::Borrowed(args), false)),
        },
        _ => return Ok((Cow::Borrowed(args), false)),
    };
    let terse = match map.remove("terse") {
        None | Some(Value::Null) => false,
        Some(v) => boolean(&v).ok_or("terse must be true or false")?,
    };
    Ok((Cow::Owned(Value::Object(map)), terse))
}

/// A validation problem across calls: code, object and position (0.1 mm).
type IssueKey = (String, Option<ObjectId>, Option<(i64, i64)>);

fn issue_key(w: &Warning) -> IssueKey {
    let pos = w.position.map(|p| ((p.x * 10.0).round() as i64, (p.y * 10.0).round() as i64));
    (w.code.clone(), w.object, pos)
}

/// What a terse answer compares against: the objects and problems before the call.
pub(crate) struct Snapshot {
    ids: HashSet<ObjectId>,
    issues: HashSet<IssueKey>,
    revision: u64,
}

impl Snapshot {
    pub(crate) fn take(engine: &mut Engine) -> Self {
        let issues = engine.validate().unwrap_or_default().iter().map(issue_key).collect();
        let ids = engine.design().objects.iter().map(|o| o.id).collect();
        Snapshot { ids, issues, revision: engine.revision() }
    }

    /// The terse answer: ok, the objects added and the problems that are new since the snapshot.
    pub(crate) fn terse(&self, engine: &mut Engine) -> Value {
        let len = id_prefix_len(engine.design());
        let (added, names): (Vec<String>, Vec<String>) = engine
            .design()
            .objects
            .iter()
            .filter(|o| !self.ids.contains(&o.id))
            .map(|o| (short_id(o.id, len), o.name.clone()))
            .unzip();
        let warnings = engine.validate().unwrap_or_default();
        let new: Vec<Value> = warnings
            .iter()
            .filter(|w| !w.hidden && !self.issues.contains(&issue_key(w)))
            .take(20)
            .map(|w| issue_json(w, len))
            .collect();
        json!({"ok": true, "changed": engine.revision() != self.revision, "added": added,
            "added_names": names, "new_issues": new})
    }
}

/// Resolve the references of a step's arguments (see the module docs).
pub(crate) fn resolve_refs(v: Value, results: &[Value]) -> Result<Value, String> {
    Ok(match v {
        Value::String(s) => match s.strip_prefix('$') {
            Some(rest) if rest.starts_with('$') => Value::String(rest.to_string()),
            Some(rest) if is_ref(rest) => lookup(rest, results)?,
            _ => Value::String(s),
        },
        Value::Array(a) => {
            Value::Array(a.into_iter().map(|x| resolve_refs(x, results)).collect::<Result<_, _>>()?)
        }
        Value::Object(m) => Value::Object(
            m.into_iter().map(|(k, x)| Ok((k, resolve_refs(x, results)?))).collect::<Result<_, String>>()?,
        ),
        other => other,
    })
}

/// `N` or `N.key.0…` (after the `$`).
fn is_ref(rest: &str) -> bool {
    let mut parts = rest.split('.');
    parts.next().is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
        && parts.all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'))
}

fn lookup(rest: &str, results: &[Value]) -> Result<Value, String> {
    let mut parts = rest.split('.');
    let step = parts.next().unwrap_or_default();
    let mut v = step.parse::<usize>().ok().and_then(|n| results.get(n)).ok_or_else(|| {
        format!(
            "\"${rest}\" refers to step {step}, which has not run yet (steps count from 0; write \"$$\" for a text starting with $)"
        )
    })?;
    for p in parts {
        v = match v {
            Value::Array(a) => p.parse::<usize>().ok().and_then(|i| a.get(i)),
            Value::Object(m) => m.get(p),
            _ => None,
        }
        .ok_or_else(|| format!("\"${rest}\": step {step}'s result has no `{p}` there"))?;
    }
    Ok(v.clone())
}

/// A private copy of the live document (for a batch, and for the web edition's limits): the design, the session's thread charts and
/// the assets (embedded fonts, images) its tools may read.
pub fn scratch_engine(live: &Engine) -> Engine {
    let mut e = Engine::with_design(live.design().clone());
    e.set_user_charts(live.user_charts().to_vec());
    for name in live.asset_names() {
        if let Some(bytes) = live.asset(&name) {
            let _ = if name.starts_with(kasnak_engine::FONT_ASSET_PREFIX) {
                e.put_font_asset(&bytes, &name)
            } else {
                e.put_asset(&bytes, &name)
            };
        }
    }
    e
}

impl Ctx<'_> {
    /// `batch`: the steps run on a private copy; only when every step succeeded is the difference
    /// applied to the document, as one exact command (one undo step).
    pub(crate) fn batch(&mut self, args: &Map<String, Value>) -> Outcome {
        let steps = match args.get("steps") {
            Some(Value::Array(s)) if !s.is_empty() => s,
            _ => return Err("steps is required: [{\"tool\": \"add_shape\", \"args\": {…}}, …]".into()),
        };
        if steps.len() > MAX_STEPS {
            return Err(format!("at most {MAX_STEPS} steps in one batch"));
        }
        let before = self.design().clone();
        let mut scratch = scratch_engine(self.engine);
        let mut results: Vec<Value> = Vec::with_capacity(steps.len());
        let mut changes = Vec::new();
        let mut image = None;
        for (i, step) in steps.iter().enumerate() {
            let step = step
                .as_object()
                .ok_or_else(|| format!("step {i} must be {{\"tool\": …, \"args\": {{…}}}}"))?;
            let tool = step.get("tool").and_then(Value::as_str).unwrap_or_default();
            let fail = |m: &str| format!("step {i} ({tool}) failed, nothing was applied: {m}");
            if tool.is_empty() {
                return Err(format!("step {i}: give the tool name in `tool`"));
            }
            if let Some(k) = step.keys().find(|k| !matches!(k.as_str(), "tool" | "args")) {
                return Err(fail(&format!("a step takes only `tool` and `args`, not `{k}`")));
            }
            if NOT_IN_BATCH.contains(&tool) {
                return Err(fail(&format!("{tool} cannot run inside batch")));
            }
            let args = resolve_refs(step.get("args").cloned().unwrap_or(Value::Null), &results)
                .map_err(|m| fail(&m))?;
            let ids: HashSet<ObjectId> = scratch.design().objects.iter().map(|o| o.id).collect();
            let out = crate::call(&mut scratch, &self.selection, tool, &args, &self.options)
                .map_err(|e| fail(&error_text(&e)))?;
            let mut value = serde_json::from_str::<Value>(&out.text).unwrap_or(Value::String(out.text));
            if out.command.is_some()
                && let Value::Object(m) = &mut value
                && !m.contains_key("added")
            {
                let len = id_prefix_len(scratch.design());
                let added: Vec<String> = scratch
                    .design()
                    .objects
                    .iter()
                    .filter(|o| !ids.contains(&o.id))
                    .map(|o| short_id(o.id, len))
                    .collect();
                m.insert("added".into(), json!(added));
            }
            changes.extend(out.changes);
            image = out.image_png.or(image);
            results.push(value);
        }
        // The exact difference: the same result as the steps one by one (links, followers …).
        let cmds = diff_commands(&before, scratch.design());
        if !cmds.is_empty() {
            let cmd = Command::Batch { commands: cmds, label: truncate(&step_label("batch", &changes), 80) };
            self.engine.apply(cmd.clone()).map_err(|e| error_text(&e))?;
            self.applied = Some(cmd);
            self.changes.extend(changes);
        }
        Ok((json!({"ok": true, "steps": results}), image))
    }
}
