//! `run_validation` with `fixes: true`: the tool calls that clear the problems, tried out on a private
//! copy first. The same rule as the app's "Fix all": a fix stays only when its problem got rarer and the
//! design has no more problems than before.

use crate::batch::{MAX_STEPS, scratch_engine};
use crate::exec::{Ctx, error_text};
use crate::summary::short_id;
use kasnak_core::Shape;
use kasnak_engine::{Engine, Warning};
use serde_json::{Value, json};
use std::collections::HashSet;

/// A tool and its arguments.
type Call = (&'static str, Value);

/// The number after the last `before` in an engine message ("longer than 4.0 mm").
fn number_after(message: &str, before: &str) -> Option<f64> {
    let rest = &message[message.rfind(before)? + before.len()..];
    let end = rest.find(|c: char| !(c.is_ascii_digit() || matches!(c, '.' | '-'))).unwrap_or(rest.len());
    rest[..end].trim_end_matches('.').parse().ok()
}

/// The usual fixes of a problem, best first (as in the app's `fixes.ts`); those of an object without its
/// `ids`. Nothing that deletes, and nothing for a locked object.
fn candidates(w: &Warning, engine: &Engine) -> Vec<Call> {
    let one = |tool, args| vec![(tool, args)];
    let Some(object) = w.object.and_then(|id| engine.design().object(id)) else {
        return match w.code.as_str() {
            "outside_hoop" | "near_hoop_edge" | "hoop_too_small" => {
                let mut v = Vec::new();
                if w.code != "hoop_too_small" {
                    v.push(("transform", json!({"ids": ["all"], "center": true})));
                }
                // Another hoop of the machine, the smallest first.
                let mut hoops = engine.machine().hoops;
                hoops.sort_by(|a, b| (a.width * a.height).total_cmp(&(b.width * b.height)));
                v.extend(hoops.iter().map(|h| ("set_design_settings", json!({"hoop": h.id}))));
                v
            }
            "too_many_color_changes" | "too_many_trims" => one("auto_sequence", json!({})),
            "thread_stack" => one("reduce_thread_stacks", json!({"ids": ["all"]})),
            "jump_not_trimmed" => number_after(&w.message, "longer than ")
                .map(|mm| ("set_design_settings", json!({"trim_threshold": mm})))
                .into_iter()
                .collect(),
            _ => Vec::new(),
        };
    };
    if object.locked {
        return Vec::new();
    }
    let params = |key: &str, v: Value| one("set_params", json!({"params": {key: v}}));
    let to = |kind: &str| one("set_stitch_type", json!({"type": kind}));
    match w.code.as_str() {
        "satin_too_wide" => to("fill"),
        "satin_too_narrow" => to("run"),
        "fill_too_small" | "fill_too_narrow" => to("satin"),
        "piece_too_short" => params("connector", json!("travel")),
        "text_below_font_range" => params("font", json!(kasnak_core::SMALL_TEXT_FONT)),
        "fills_same_direction" => {
            number_after(&w.message, "\" to ").map(|a| params("angle_deg", json!(a))).unwrap_or_default()
        }
        "letters_too_small" => {
            // "… has 3.2 mm capitals; letters lower than 5.0 mm …"
            let (now, min) =
                (number_after(&w.message, " has "), number_after(&w.message, "letters lower than "));
            match (&object.shape, now, min) {
                (Shape::Text(t), Some(now), Some(min)) if now > 0.0 => {
                    params("height_mm", json!((t.height_mm * min / now * 10.0).ceil() / 10.0))
                }
                _ => Vec::new(),
            }
        }
        "thread_out_of_range" => one("set_thread", json!({"palette_index": 0})),
        _ => Vec::new(),
    }
}

impl Ctx<'_> {
    /// The calls that help, in order, and the problems left after them (without the hidden ones).
    ///
    /// One try per kind of problem, for all its objects together: a validation per object took a
    /// minute on a design with 60 problems.
    pub(crate) fn fixes(&self, warnings: &[Warning]) -> Result<(Vec<Value>, Vec<Warning>), String> {
        let mut scratch = scratch_engine(self.engine);
        let id_len = self.id_len();
        let run = |e: &mut Engine, tool: &str, args: &Value| {
            crate::call(e, &[], tool, args, &self.options).is_ok_and(|out| out.command.is_some())
        };
        let mut left: Vec<Warning> = warnings.iter().filter(|w| !w.hidden).cloned().collect();
        let mut steps: Vec<Value> = Vec::new();
        let mut tried = HashSet::new();
        // (A fix can bring up a problem of another kind, which gets its own try.)
        while let Some(code) = left.iter().map(|w| w.code.clone()).find(|c| !tried.contains(c)) {
            tried.insert(code.clone());
            let of_code: Vec<(Option<String>, Vec<Call>)> = left
                .iter()
                .filter(|w| w.code == code)
                .map(|w| (w.object.map(|id| short_id(id, id_len)), candidates(w, &scratch)))
                .collect();
            for choice in 0..of_code.iter().map(|(_, c)| c.len()).max().unwrap_or(0) {
                // The same call for several objects is one call.
                let mut calls: Vec<(Call, Vec<&String>)> = Vec::new();
                for (id, list) in &of_code {
                    let Some(call) = list.get(choice) else { continue };
                    match calls.iter_mut().find(|(c, _)| c == call) {
                        Some((_, ids)) => {
                            ids.extend(id.iter().filter(|id| !ids.contains(id)).collect::<Vec<_>>())
                        }
                        None => calls.push((call.clone(), id.iter().collect())),
                    }
                }
                let mut done = Vec::new();
                for ((tool, args), ids) in calls {
                    let on = |ids: &[&String]| {
                        let mut args = args.clone();
                        if !ids.is_empty() {
                            args["ids"] = json!(ids);
                        }
                        args
                    };
                    // One object that does not take it must not keep it from the others.
                    let tries = [vec![on(&ids)], ids.iter().map(|id| on(&[*id])).collect()];
                    for args in tries {
                        let worked: Vec<Value> =
                            args.into_iter().filter(|a| run(&mut scratch, tool, a)).collect();
                        if !worked.is_empty() {
                            done.extend(worked.into_iter().map(|args| json!({"tool": tool, "args": args})));
                            break;
                        }
                    }
                }
                if done.is_empty() {
                    continue;
                }
                let mut after =
                    scratch.validate().map_err(|e| format!("validation failed: {}", error_text(&e)))?;
                after.retain(|w| !w.hidden);
                let same = |l: &[Warning]| l.iter().filter(|w| w.code == code).count();
                // (Reducing stacks checks itself: it changes something only when the stacks get lower.)
                let helped = same(&after) < same(&left) || code == "thread_stack";
                if helped && after.len() <= left.len() && steps.len() + done.len() <= MAX_STEPS {
                    steps.extend(done);
                    left = after;
                    break;
                }
                for _ in done {
                    scratch.undo();
                }
            }
        }
        Ok((steps, left))
    }
}
