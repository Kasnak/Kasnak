//! Wave Z (D-66) tools: `review_design`, `simplify_design`, `make_swatches`, `hide_issue` /
//! `unhide_issue` and `set_check_limits`.

use crate::exec::{Ctx, Outcome, error_text, issue_json};
use crate::params::{PKind, boolean, coerce, number};
use crate::summary::{fmt_num, label, resolve_object, round1, short_id};
use kasnak_core::{CheckLimits, Command, HiddenIssue};
use kasnak_engine::{
    Severity, SimplifyOptions, SimplifyResult, SimplifyTotals, SwatchOptions, SwatchParam, Unite,
};
use serde_json::{Map, Value, json};

/// Check limits a tool may set: (name, lowest, highest).
const LIMITS: [(&str, f64, f64); 10] = [
    ("narrowest_satin", 0.0, 10.0),
    ("widest_satin", 1.0, 20.0),
    ("smallest_fill", 0.0, 50.0),
    ("narrowest_fill", 0.0, 20.0),
    ("smallest_letters", 0.0, 50.0),
    ("narrowest_gap", 0.0, 10.0),
    ("longest_uncut_jump", 0.0, 100.0),
    ("shortest_piece_between_cuts", 0.0, 50.0),
    ("density", 1.0, 100.0),
    ("hoop_margin", 0.0, 50.0),
];

fn limit_slot<'a>(l: &'a mut CheckLimits, key: &str) -> &'a mut Option<f64> {
    match key {
        "narrowest_satin" => &mut l.narrowest_satin,
        "widest_satin" => &mut l.widest_satin,
        "smallest_fill" => &mut l.smallest_fill,
        "narrowest_fill" => &mut l.narrowest_fill,
        "smallest_letters" => &mut l.smallest_letters,
        "narrowest_gap" => &mut l.narrowest_gap,
        "longest_uncut_jump" => &mut l.longest_uncut_jump,
        "shortest_piece_between_cuts" => &mut l.shortest_piece_between_cuts,
        "density" => &mut l.density,
        _ => &mut l.hoop_margin,
    }
}

/// Stitch metrics where less is better (JSON pointers into `StitchMetrics`), compared by
/// `measure_stitching before`.
const LOWER_IS_BETTER: [&str; 15] = [
    "/sewing_time_s",
    "/trims",
    "/colour_changes",
    "/jumps",
    "/connectors/uncut_jump",
    "/locks/missing_tie_off",
    "/locks/missing_tie_in",
    "/visible_travel_mm",
    "/short_stitches",
    "/long_stitches",
    "/over_machine_max",
    "/density/area_over_4_mm2",
    "/satin_pile/area_3_deep_mm2",
    "/shape/outside_points",
    "/shape/bare_cloth_mm2",
];
/// Most cuts `get_cuts` lists.
const MAX_CUTS: usize = 200;

/// "narrowest_satin 0.8, density 18", or "built-in" when nothing is set.
fn limits_text(l: &CheckLimits) -> String {
    let mut l = l.clone();
    let set: Vec<String> = LIMITS
        .iter()
        .filter_map(|(k, ..)| limit_slot(&mut l, k).map(|v| format!("{k} {}", fmt_num(v))))
        .collect();
    if set.is_empty() { "built-in".into() } else { set.join(", ") }
}

fn totals_json(t: &SimplifyTotals) -> Value {
    json!({"threads": t.threads, "color_changes": t.color_changes, "trims": t.trims,
        "stitches": t.stitches, "time_s": t.time_s.round()})
}

impl Ctx<'_> {
    fn simplify_options(
        &self,
        args: &Map<String, Value>,
        notes: &mut Vec<String>,
    ) -> Result<SimplifyOptions, String> {
        let mut num = |k: &str, kind: PKind| -> Result<Option<f64>, String> {
            match args.get(k).filter(|v| !v.is_null()) {
                None => Ok(None),
                Some(v) => Ok(coerce(k, kind, v, notes)?.as_f64()),
            }
        };
        let threads = num("threads", PKind::I(1, 255))?.map(|n| n as usize);
        let min_detail_mm = num("min_detail_mm", PKind::F(0.1, 100.0))?;
        let connect_mm = num("connect_mm", PKind::F(0.0, 10.0))?;
        let group_threads = match args.get("group_threads").filter(|v| !v.is_null()) {
            None => false,
            Some(v) => boolean(v).ok_or("group_threads must be true or false")?,
        };
        let unite = match args.get("unite").filter(|v| !v.is_null()) {
            None => Unite::None,
            Some(v) => {
                serde_json::from_value(v.clone()).map_err(|_| "unite must be none, same_type or all")?
            }
        };
        Ok(SimplifyOptions { threads, min_detail_mm, connect_mm, group_threads, unite })
    }

    pub(crate) fn simplify_design(&mut self, args: &Map<String, Value>) -> Outcome {
        let mut notes = Vec::new();
        let opts = self.simplify_options(args, &mut notes)?;
        if opts == SimplifyOptions::default() {
            return Err(
                "give at least one of threads, min_detail_mm, connect_mm, group_threads, unite".into()
            );
        }
        let dry_run = args.get("dry_run").and_then(boolean).unwrap_or(false);
        let SimplifyResult { before, after, commands } =
            self.engine.simplify_design(&opts).map_err(|e| error_text(&e))?;
        let mut out = json!({"ok": true, "before": totals_json(&before), "after": totals_json(&after),
            "saves_s": (before.time_s - after.time_s).round(), "notes": notes});
        if commands.is_empty() {
            out["message"] = json!("nothing to simplify with these options");
        } else if dry_run {
            out["dry_run"] = json!(true);
        } else {
            let change = format!(
                "Simplified the design: {} → {} threads, {} → {} trims, {} → {} min",
                before.threads,
                after.threads,
                before.trims,
                after.trims,
                fmt_num(round1(before.time_s / 60.0)),
                fmt_num(round1(after.time_s / 60.0))
            );
            self.commit_labeled(commands, vec![change.clone()], "Simplify design".into())?;
            out["changed"] = json!([change]);
        }
        Ok((out, None))
    }

    pub(crate) fn make_swatches(&mut self, args: &Map<String, Value>) -> Outcome {
        let id = *self.ids_arg(args)?.first().ok_or("give the object to make swatches of")?;
        let param: SwatchParam = serde_json::from_value(args.get("param").cloned().unwrap_or(Value::Null))
            .map_err(|_| "param must be spacing, stitch_length, pull_comp, width, angle or lean")?;
        let req = |k: &str| args.get(k).and_then(number).ok_or_else(|| format!("{k} must be a number"));
        let (from, to) = (req("from")?, req("to")?);
        let whole = |k: &str| -> Result<Option<u32>, String> {
            match args.get(k).filter(|v| !v.is_null()) {
                None => Ok(None),
                Some(v) => number(v)
                    .filter(|n| n.fract() == 0.0 && (0.0..=1000.0).contains(n))
                    .map(|n| Some(n as u32))
                    .ok_or_else(|| format!("{k} must be a whole number")),
            }
        };
        let steps = whole("steps")?.ok_or("steps is required (2–25)")?;
        let columns = whole("columns")?;
        let gap_mm = args
            .get("gap_mm")
            .filter(|v| !v.is_null())
            .map(|v| number(v).ok_or("gap_mm must be a number"))
            .transpose()?;
        let labels = args
            .get("labels")
            .filter(|v| !v.is_null())
            .map(|v| boolean(v).ok_or("labels must be true or false"))
            .transpose()?;
        let opts = SwatchOptions { param, from, to, steps, columns, gap_mm, labels };
        let cmds = self.engine.make_swatches(id, opts).map_err(|e| error_text(&e))?;
        let ids: Vec<_> = cmds
            .iter()
            .filter_map(|c| match c {
                Command::AddObject { object, .. } => Some(object.id),
                _ => None,
            })
            .collect();
        let name = label(self.design(), &self.object(id)?);
        let p = args.get("param").and_then(Value::as_str).unwrap_or_default();
        let change = format!("{steps} test swatches of {name}: {p} {} → {}", fmt_num(from), fmt_num(to));
        self.commit_labeled(cmds, vec![change.clone()], "Make swatches".into())?;
        let added: Vec<String> = ids.into_iter().map(|id| self.sid(id)).collect();
        Ok((json!({"ok": true, "added": added, "changed": [change]}), None))
    }

    /// `hide_issue` (`hide`) / `unhide_issue`.
    pub(crate) fn hide_issue(&mut self, args: &Map<String, Value>, hide: bool) -> Outcome {
        let code = args
            .get("code")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|c| !c.is_empty())
            .ok_or("code is required (the problem's code from run_validation)")?
            .to_string();
        let object = match args.get("object").filter(|v| !v.is_null()) {
            None => None,
            Some(v) => Some(resolve_object(self.design(), v.as_str().ok_or("object must be an object id")?)?),
        };
        let issue = HiddenIssue { code: code.clone(), object };
        let about = object.map(|id| format!(" on {}", self.sid(id))).unwrap_or_default();
        let mut hidden = self.design().hidden_issues.clone();
        if hide {
            if hidden.contains(&issue) {
                return Ok((json!({"ok": true, "message": "already hidden"}), None));
            }
            let warnings = self.engine.validate().map_err(|e| format!("validation failed: {e}"))?;
            if !warnings.iter().any(|w| w.code == code && w.object == object) {
                let len = self.id_len();
                let open: Vec<String> = warnings
                    .iter()
                    .filter(|w| !w.hidden)
                    .take(20)
                    .map(|w| match w.object {
                        Some(id) => format!("{} on {}", w.code, short_id(id, len)),
                        None => w.code.clone(),
                    })
                    .collect();
                return Err(format!(
                    "there is no problem {code}{about} now; current problems: {}",
                    if open.is_empty() { "none".into() } else { open.join(", ") }
                ));
            }
            hidden.push(issue);
        } else {
            if !hidden.contains(&issue) {
                return Err(format!("{code}{about} is not hidden"));
            }
            hidden.retain(|h| h != &issue);
        }
        let change = format!("{} problem {code}{about}", if hide { "Hid" } else { "Showed again" });
        let label = if hide { "Hide issue" } else { "Show issue" };
        self.commit_labeled(vec![Command::SetHiddenIssues { hidden }], vec![change.clone()], label.into())?;
        Ok((json!({"ok": true, "changed": [change]}), None))
    }

    pub(crate) fn set_check_limits(&mut self, args: &Map<String, Value>) -> Outcome {
        let mut settings = self.design().settings.clone();
        let own = settings.custom_machine.clone().filter(|m| m.id == settings.machine);
        let mut machine = own.clone().unwrap_or_else(|| self.engine.machine());
        let old = machine.check_limits.clone().unwrap_or_default();
        if !LIMITS.iter().any(|(k, ..)| args.contains_key(*k)) {
            return Err(format!(
                "give at least one limit (null = built-in value); now: {}",
                limits_text(&old)
            ));
        }
        let mut limits = old.clone();
        let mut notes = Vec::new();
        for (k, lo, hi) in LIMITS {
            match args.get(k) {
                None => {}
                Some(Value::Null) => *limit_slot(&mut limits, k) = None,
                Some(v) => *limit_slot(&mut limits, k) = coerce(k, PKind::F(lo, hi), v, &mut notes)?.as_f64(),
            }
        }
        if limits == old {
            return Ok((json!({"ok": true, "message": "the limits were already set", "notes": notes}), None));
        }
        machine.check_limits = (limits != CheckLimits::default()).then(|| limits.clone());
        let mut changes =
            vec![format!("Check limits of {} {}: {}", machine.brand, machine.model, limits_text(&limits))];
        if own.is_none() {
            // Built-in profiles are fixed: the limits live on a copy kept in the design.
            if let Some(prev) = &settings.custom_machine {
                changes.push(format!(
                    "replaced the design's unused custom machine '{} {}'",
                    prev.brand, prev.model
                ));
            }
            machine.id = crate::settings::user_id(None)?;
            machine.model = format!("{} (custom)", machine.model);
            notes.push(format!(
                "the built-in machine was copied as '{} {}' to keep the limits",
                machine.brand, machine.model
            ));
            settings.machine = machine.id.clone();
        }
        settings.custom_machine = Some(machine);
        let changed = changes.clone();
        self.commit_labeled(vec![Command::SetSettings { settings }], changes, "Check limits".into())?;
        Ok((json!({"ok": true, "changed": changed, "notes": notes}), None))
    }

    /// Stitch metrics of the planned stitches, with the design and machine (kasnak-measure).
    fn metrics(&mut self) -> Result<Value, String> {
        let p = self
            .engine
            .stitch_pattern()
            .map_err(|e| format!("could not plan the stitches: {}", error_text(&e)))?;
        let m = kasnak_measure::measure(&p, Some(self.design()), Some(&self.engine.machine()));
        serde_json::to_value(m).map_err(|e| e.to_string())
    }

    pub(crate) fn measure_stitching(&mut self, args: &Map<String, Value>) -> Outcome {
        let now = self.metrics()?;
        let mut out = json!({"metrics": now});
        let Some(before) = args.get("before").filter(|v| !v.is_null()) else { return Ok((out, None)) };
        let before = match before {
            Value::String(s) => {
                serde_json::from_str(s).map_err(|_| "before must be an earlier measure_stitching result")?
            }
            v => v.clone(),
        };
        let before = before.get("metrics").unwrap_or(&before);
        if !before.is_object() {
            return Err("before must be an earlier measure_stitching result".into());
        }
        let (mut better, mut worse, mut changed) = (0, 0, Map::new());
        for p in LOWER_IS_BETTER {
            let (Some(a), Some(b)) =
                (before.pointer(p).and_then(Value::as_f64), now.pointer(p).and_then(Value::as_f64))
            else {
                continue;
            };
            if (a - b).abs() <= 1e-6 * a.abs().max(1.0) {
                continue;
            }
            if b < a {
                better += 1
            } else {
                worse += 1
            }
            changed.insert(p[1..].replace('/', "."), json!({"before": a, "after": b, "better": b < a}));
        }
        out["changed"] = Value::Object(changed);
        out["verdict"] = json!(match (better, worse) {
            (0, 0) => "same",
            (_, 0) => "better",
            (0, _) => "worse",
            _ => "mixed",
        });
        Ok((out, None))
    }

    pub(crate) fn get_cuts(&mut self) -> Outcome {
        let p = self
            .engine
            .stitch_pattern()
            .map_err(|e| format!("could not plan the stitches: {}", error_text(&e)))?;
        let cuts = kasnak_measure::cuts(&p, Some(self.design()), Some(&self.engine.machine()));
        let mut by_reason = Map::new();
        for c in &cuts {
            let r = serde_json::to_value(c.reason)
                .ok()
                .and_then(|v| v.as_str().map(str::to_string))
                .unwrap_or_default();
            let n = by_reason.get(&r).and_then(Value::as_u64).unwrap_or(0);
            by_reason.insert(r, json!(n + 1));
        }
        let list: Vec<Value> = cuts
            .iter()
            .take(MAX_CUTS)
            .map(|c| {
                json!({"at": c.at, "x": round1(c.x), "y": round1(c.y), "reason": c.reason,
                    "gap_mm": round1(c.gap_mm), "locked": c.locked})
            })
            .collect();
        let mut out = json!({"count": cuts.len(), "by_reason": by_reason, "cuts": list});
        if cuts.len() > MAX_CUTS {
            out["note"] = json!(format!("only the first {MAX_CUTS} cuts are listed"));
        }
        Ok((out, None))
    }

    pub(crate) fn review_design(&mut self) -> Outcome {
        let warnings = self.engine.validate().map_err(|e| format!("validation failed: {e}"))?;
        let len = self.id_len();
        let mut issues = json!({"error": [], "warning": [], "info": []});
        for w in warnings.iter().filter(|w| !w.hidden) {
            let key = match w.severity {
                Severity::Error => "error",
                Severity::Warning => "warning",
                Severity::Info => "info",
            };
            if let Some(list) = issues[key].as_array_mut()
                && list.len() < 25
            {
                list.push(issue_json(w, len));
            }
        }
        let hidden = warnings.iter().filter(|w| w.hidden).count();
        let s = self.engine.stats().map_err(|e| format!("could not compute statistics: {e}"))?;
        let stats = json!({"stitches": s.stitch_count, "colors": s.distinct_threads, "color_changes": s.color_changes,
            "trims": s.trim_count, "jumps": s.jump_count, "stops": s.stops, "width_mm": round1(s.width_mm),
            "height_mm": round1(s.height_mm), "minutes": round1(s.estimated_seconds / 60.0)});
        // Time savers: one simplify_design dry run per kind of change.
        let mut candidates = vec![
            json!({"group_threads": true}),
            json!({"min_detail_mm": kasnak_engine::TINY_OBJECT_MM}),
            json!({"unite": "same_type"}),
        ];
        if self.design().settings.travel_threshold < 5.0 {
            candidates.push(json!({"connect_mm": 5.0}));
        }
        let mut savers: Vec<(f64, Value)> = Vec::new();
        for c in candidates {
            let Ok(opts) = self.simplify_options(c.as_object().expect("object"), &mut Vec::new()) else {
                continue;
            };
            let Ok(r) = self.engine.simplify_design(&opts) else { continue };
            let saves = r.before.time_s - r.after.time_s;
            if !r.commands.is_empty() && saves >= 1.0 {
                savers.push((saves, json!({"simplify_design": c, "saves_s": saves.round(),
                    "trims": [r.before.trims, r.after.trims], "color_changes": [r.before.color_changes, r.after.color_changes],
                    "stitches": [r.before.stitches, r.after.stitches]})));
            }
        }
        savers.sort_by(|a, b| b.0.total_cmp(&a.0));
        let savers: Vec<Value> = savers.into_iter().take(3).map(|(_, v)| v).collect();
        let metrics = self.metrics()?;
        Ok((
            json!({"issues": issues, "hidden_issues": hidden, "stats": stats, "metrics": metrics, "time_savers": savers}),
            None,
        ))
    }
}
