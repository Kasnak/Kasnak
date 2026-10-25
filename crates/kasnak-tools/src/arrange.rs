//! Groups (AR-08, D-43), guides (CV-05) and palette housekeeping (CO-09): `edit_groups`,
//! `edit_guides` and `edit_palette`, each one undo step, mirroring the app
//! (`packages/ui/src/arrange/groups.ts`, `threads.ts`, canvas guides).
//!
//! Groups never change the sewing order; an object is in at most one group; groups nest
//! through `parent`. Hiding / locking a group applies to all its objects (also in sub-groups).

use crate::exec::{Ctx, Outcome};
use crate::params::{number, parse_hex_color};
use crate::summary::{group_chain, group_label, group_objects, group_short_id, resolve_group, truncate};
use kasnak_core::{Command, Design, Group, GroupId, Guide, GuideOrientation, ObjectId, Thread};
use serde_json::{Map, Value, json};
use std::collections::HashSet;

/// Operations of `edit_groups`.
pub(crate) const GROUP_OPS: &[&str] = &[
    "group", "ungroup", "rename", "hide", "show", "lock", "unlock", "collapse", "expand", "branch",
    "redwork", "unbranch",
];
/// Operations of `edit_guides`.
pub(crate) const GUIDE_OPS: &[&str] = &["add", "move", "remove", "clear", "centre"];
/// Operations of `edit_palette`.
pub(crate) const PALETTE_OPS: &[&str] =
    &["remove_unused", "update", "add", "split", "shuffle", "convert", "needles", "suggest_needles"];

/// Guides closer than this to the given position are "that guide" (mm).
const GUIDE_TOLERANCE: f64 = 1.0;

pub(crate) fn op_arg(args: &Map<String, Value>, ops: &[&str]) -> Result<String, String> {
    args.get("op")
        .or_else(|| args.get("operation"))
        .and_then(Value::as_str)
        .map(|s| s.trim().to_ascii_lowercase().replace([' ', '-'], "_"))
        .ok_or_else(|| format!("op is required: {}", ops.join(", ")))
}

/// Next free "Group N" name.
fn next_group_name(d: &Design) -> String {
    let names: HashSet<&str> = d.groups.iter().map(|g| g.name.as_str()).collect();
    (1..10_000)
        .map(|i| format!("Group {i}"))
        .find(|n| !names.contains(n.as_str()))
        .unwrap_or_else(|| "Group".into())
}

enum Unit {
    Group(GroupId),
    Object(ObjectId),
}

/// Units of `ids` below `level` (the app's `unitsOf`): a group whose objects are all given counts
/// as one unit (the outermost such group below `level`); any other object is its own unit.
fn units_of(d: &Design, ids: &[ObjectId], level: Option<GroupId>) -> Vec<Unit> {
    let sel: HashSet<ObjectId> = ids.iter().copied().collect();
    let mut ordered: Vec<(usize, ObjectId)> =
        sel.iter().filter_map(|id| d.object_index(*id).map(|i| (i, *id))).collect();
    ordered.sort_by_key(|x| x.0);
    let mut units = Vec::new();
    let mut done = HashSet::new();
    for (_, id) in ordered {
        let chain = group_chain(d, id);
        let at = level.and_then(|l| chain.iter().position(|g| g.id == l)).unwrap_or(chain.len());
        let unit = chain[..at].iter().rev().find(|g| group_objects(d, g.id).iter().all(|m| sel.contains(m)));
        match unit {
            Some(g) => {
                if done.insert(g.id) {
                    units.push(Unit::Group(g.id));
                }
            }
            None => units.push(Unit::Object(id)),
        }
    }
    units
}

/// The innermost group holding every id that is not itself fully given (the "entered group"
/// a new group nests in), if any.
fn common_level(d: &Design, ids: &[ObjectId]) -> Option<GroupId> {
    let first = ids.first()?;
    let sel: HashSet<ObjectId> = ids.iter().copied().collect();
    group_chain(d, *first)
        .into_iter()
        .filter(|g| ids.iter().all(|id| group_chain(d, *id).iter().any(|x| x.id == g.id)))
        .find(|g| !group_objects(d, g.id).iter().all(|m| sel.contains(m)))
        .map(|g| g.id)
}

impl Ctx<'_> {
    /// The group named by `group`, else the innermost group holding all given objects.
    fn group_arg(&self, args: &Map<String, Value>) -> Result<GroupId, String> {
        let d = self.design();
        if let Some(r) = args.get("group").and_then(Value::as_str).filter(|s| !s.trim().is_empty()) {
            return resolve_group(d, r);
        }
        if d.groups.is_empty() {
            return Err("the design has no groups".into());
        }
        let ids = self
            .ids_arg(args)
            .map_err(|_| "give group (a group id or name from list_objects)".to_string())?;
        let first = *ids.first().ok_or("give group (a group id or name)")?;
        group_chain(d, first)
            .into_iter()
            .find(|g| ids.iter().all(|id| group_chain(d, *id).iter().any(|x| x.id == g.id)))
            .map(|g| g.id)
            .ok_or_else(|| "these objects are not in one group; give group (a group id or name)".into())
    }

    pub(crate) fn edit_groups(&mut self, args: &Map<String, Value>) -> Outcome {
        let op = op_arg(args, GROUP_OPS)?;
        match op.as_str() {
            "group" | "create" | "make" => self.group_objects_op(args),
            "ungroup" | "dissolve" => self.ungroup_op(args),
            // SQ-09 / SQ-10 (D-61): sewing units of the objects (not groups).
            "branch" => self.branch_units(args, "branch"),
            "redwork" => self.branch_units(args, "redwork"),
            "unbranch" | "remove_branching" => self.branch_units(args, "unbranch"),
            "rename" => {
                let gid = self.group_arg(args)?;
                let name = args
                    .get("name")
                    .and_then(Value::as_str)
                    .map(|s| truncate(s.trim(), 60))
                    .filter(|s| !s.is_empty())
                    .ok_or("name is required (the new group name)")?;
                let mut groups = self.design().groups.clone();
                let g = groups.iter_mut().find(|g| g.id == gid).ok_or("no such group")?;
                if g.name == name {
                    return Ok((json!({"ok": true, "message": "the group already has this name"}), None));
                }
                let change = format!("Group {} renamed to '{name}'", group_label(g));
                g.name = name;
                self.commit_labeled(
                    vec![Command::SetGroups { groups }],
                    vec![change.clone()],
                    change.clone(),
                )?;
                Ok((json!({"ok": true, "changed": [change], "group": group_short_id(gid)}), None))
            }
            "hide" | "show" | "lock" | "unlock" => {
                let gid = self.group_arg(args)?;
                let d = self.design();
                let g = d.groups.iter().find(|g| g.id == gid).ok_or("no such group")?.clone();
                let mut cmds = Vec::new();
                for id in group_objects(d, gid) {
                    let Some(o) = d.object(id) else { continue };
                    let mut o = o.clone();
                    match op.as_str() {
                        "hide" => o.visible = false,
                        "show" => o.visible = true,
                        "lock" => o.locked = true,
                        _ => o.locked = false,
                    }
                    if Some(&o) != d.object(id) {
                        cmds.push(Command::UpdateObject { object: o });
                    }
                }
                let verb = match op.as_str() {
                    "hide" => "Hide",
                    "show" => "Show",
                    "lock" => "Lock",
                    _ => "Unlock",
                };
                if cmds.is_empty() {
                    return Ok((json!({"ok": true, "message": format!("nothing to {}", op)}), None));
                }
                let change = format!("{verb} group {} ({} objects)", group_label(&g), cmds.len());
                self.commit_labeled(cmds, vec![change.clone()], change.clone())?;
                Ok((json!({"ok": true, "changed": [change]}), None))
            }
            "collapse" | "expand" => {
                let gid = self.group_arg(args)?;
                let mut groups = self.design().groups.clone();
                let g = groups.iter_mut().find(|g| g.id == gid).ok_or("no such group")?;
                let collapsed = op == "collapse";
                if g.collapsed == collapsed {
                    return Ok((json!({"ok": true, "message": format!("already {op}ed")}), None));
                }
                g.collapsed = collapsed;
                let change =
                    format!("{} group {}", if collapsed { "Collapse" } else { "Expand" }, group_label(g));
                self.commit_labeled(
                    vec![Command::SetGroups { groups }],
                    vec![change.clone()],
                    change.clone(),
                )?;
                Ok((json!({"ok": true, "changed": [change]}), None))
            }
            other => Err(format!("unknown op '{other}'. Use one of: {}", GROUP_OPS.join(", "))),
        }
    }

    /// Ctrl+G: group the objects (a group whose objects are all given moves in as a whole). The
    /// new group nests in `parent`, else in the group that already holds all of them.
    fn group_objects_op(&mut self, args: &Map<String, Value>) -> Outcome {
        let ids = self.ids_arg(args)?;
        let d = self.design();
        let level = match args.get("parent").and_then(Value::as_str).filter(|s| !s.trim().is_empty()) {
            Some(p) => {
                let p = resolve_group(d, p)?;
                if !ids.iter().all(|id| group_chain(d, *id).iter().any(|g| g.id == p)) {
                    return Err("parent must be a group that holds all these objects".into());
                }
                Some(p)
            }
            None => common_level(d, &ids),
        };
        let units = units_of(d, &ids, level);
        if units.is_empty() {
            return Err("no objects to group".into());
        }
        if units.len() == 1 && matches!(units[0], Unit::Group(_)) {
            return Err("these objects already form one group".into());
        }
        let name = args
            .get("name")
            .and_then(Value::as_str)
            .map(|s| truncate(s.trim(), 60))
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| next_group_name(d));
        let mut groups = d.groups.clone();
        let new_id = GroupId::new_v4();
        let loose: Vec<ObjectId> = units
            .iter()
            .filter_map(|u| match u {
                Unit::Object(id) => Some(*id),
                Unit::Group(_) => None,
            })
            .collect();
        for g in &mut groups {
            g.members.retain(|m| !loose.contains(m));
        }
        for u in &units {
            if let Unit::Group(gid) = u
                && let Some(g) = groups.iter_mut().find(|g| g.id == *gid)
            {
                g.parent = Some(new_id);
            }
        }
        groups.push(Group {
            id: new_id,
            name: name.clone(),
            parent: level,
            members: loose,
            collapsed: false,
        });
        let count = units.len();
        let n_objects: usize = units
            .iter()
            .map(|u| match u {
                Unit::Object(_) => 1,
                Unit::Group(g) => group_objects(d, *g).len(),
            })
            .sum();
        let inside = level
            .and_then(|l| d.groups.iter().find(|g| g.id == l))
            .map(|g| format!(" inside {}", group_label(g)))
            .unwrap_or_default();
        let change = format!("Grouped {n_objects} objects as '{name}'{inside}");
        self.commit_labeled(
            vec![Command::SetGroups { groups }],
            vec![change.clone()],
            format!("Group '{name}' ({count} items)"),
        )?;
        Ok((json!({"ok": true, "changed": [change], "group": group_short_id(new_id), "name": name}), None))
    }

    /// Ctrl+Shift+G: ungroup one level: the members go to the parent group, child groups move up.
    fn ungroup_op(&mut self, args: &Map<String, Value>) -> Outcome {
        let d = self.design();
        if d.groups.is_empty() {
            return Err("the design has no groups".into());
        }
        let targets: Vec<GroupId> =
            if let Some(r) = args.get("group").and_then(Value::as_str).filter(|s| !s.trim().is_empty()) {
                vec![resolve_group(d, r)?]
            } else {
                let ids = self.ids_arg(args)?;
                let mut t: Vec<GroupId> = units_of(d, &ids, None)
                    .into_iter()
                    .filter_map(|u| match u {
                        Unit::Group(g) => Some(g),
                        Unit::Object(_) => None,
                    })
                    .collect();
                if t.is_empty() {
                    // Not whole groups: ungroup the groups that hold them directly.
                    for id in &ids {
                        if let Some(g) = d.group_of(*id)
                            && !t.contains(&g.id)
                        {
                            t.push(g.id);
                        }
                    }
                }
                t
            };
        if targets.is_empty() {
            return Err("these objects are not in a group".into());
        }
        let mut groups = d.groups.clone();
        let mut names = Vec::new();
        for t in &targets {
            let Some(target) = groups.iter().find(|g| g.id == *t).cloned() else { continue };
            names.push(group_label(&target));
            if let Some(up) = target.parent.and_then(|p| groups.iter_mut().find(|g| g.id == p)) {
                up.members.extend(target.members.iter().copied());
            }
            for g in &mut groups {
                if g.parent == Some(target.id) {
                    g.parent = target.parent;
                }
            }
            groups.retain(|g| g.id != target.id);
        }
        let change = format!("Ungrouped {}", names.join(", "));
        self.commit_labeled(
            vec![Command::SetGroups { groups }],
            vec![change.clone()],
            truncate(&change, 80),
        )?;
        Ok((json!({"ok": true, "changed": [change]}), None))
    }

    pub(crate) fn edit_guides(&mut self, args: &Map<String, Value>) -> Outcome {
        let op = op_arg(args, GUIDE_OPS)?;
        let mut guides = self.design().guides.clone();
        let orientation = |v: Option<&Value>| -> Result<GuideOrientation, String> {
            match v.and_then(Value::as_str).map(|s| s.trim().to_ascii_lowercase()).as_deref() {
                Some("horizontal" | "h" | "row" | "y") => Ok(GuideOrientation::Horizontal),
                Some("vertical" | "v" | "column" | "x") => Ok(GuideOrientation::Vertical),
                _ => Err(
                    "orientation must be horizontal (a line at y = position) or vertical (at x = position)"
                        .into(),
                ),
            }
        };
        let position = |v: Option<&Value>, key: &str| -> Result<f64, String> {
            let p = v.and_then(number).ok_or_else(|| format!("{key} is required (mm, 0 = hoop centre)"))?;
            if p.abs() > 2000.0 {
                return Err(format!("{key} must be within ±2000 mm"));
            }
            Ok((p * 1000.0).round() / 1000.0)
        };
        let text = |g: &Guide| match g.orientation {
            GuideOrientation::Horizontal => {
                format!("horizontal guide y = {} mm", crate::summary::fmt_num(g.position))
            }
            GuideOrientation::Vertical => {
                format!("vertical guide x = {} mm", crate::summary::fmt_num(g.position))
            }
        };
        let find = |guides: &[Guide], o: GuideOrientation, p: f64| -> Result<usize, String> {
            guides
                .iter()
                .enumerate()
                .filter(|(_, g)| g.orientation == o && (g.position - p).abs() <= GUIDE_TOLERANCE)
                .min_by(|a, b| (a.1.position - p).abs().total_cmp(&(b.1.position - p).abs()))
                .map(|(i, _)| i)
                .ok_or_else(|| {
                    let list: Vec<String> = guides.iter().map(text).collect();
                    format!(
                        "no such guide within {GUIDE_TOLERANCE} mm; guides: {}",
                        if list.is_empty() { "none".into() } else { list.join(", ") }
                    )
                })
        };
        let exists = |guides: &[Guide], g: &Guide| {
            guides.iter().any(|x| x.orientation == g.orientation && (x.position - g.position).abs() < 1e-6)
        };
        let (changes, label_text): (Vec<String>, String) = match op.as_str() {
            "add" => {
                let list: Vec<Guide> = match args.get("guides").and_then(Value::as_array) {
                    Some(items) => items
                        .iter()
                        .map(|v| {
                            Ok(Guide {
                                orientation: orientation(v.get("orientation"))?,
                                position: position(v.get("position"), "position")?,
                            })
                        })
                        .collect::<Result<_, String>>()?,
                    None => vec![Guide {
                        orientation: orientation(args.get("orientation"))?,
                        position: position(args.get("position"), "position")?,
                    }],
                };
                let mut added = Vec::new();
                for g in list {
                    if !exists(&guides, &g) {
                        added.push(text(&g));
                        guides.push(g);
                    }
                }
                if added.is_empty() {
                    return Ok((json!({"ok": true, "message": "these guides already exist"}), None));
                }
                let label = if added.len() == 1 {
                    format!("Add {}", added[0])
                } else {
                    format!("Add {} guides", added.len())
                };
                (added.into_iter().map(|a| format!("Added {a}")).collect(), label)
            }
            "centre" | "center" | "centre_guides" | "center_guides" => {
                let mut added = Vec::new();
                for o in [GuideOrientation::Horizontal, GuideOrientation::Vertical] {
                    let g = Guide { orientation: o, position: 0.0 };
                    if !exists(&guides, &g) {
                        added.push(format!("Added {}", text(&g)));
                        guides.push(g);
                    }
                }
                if added.is_empty() {
                    return Ok((json!({"ok": true, "message": "the centre guides already exist"}), None));
                }
                (added, "Add centre guides".into())
            }
            "move" => {
                let o = orientation(args.get("orientation"))?;
                let i = find(&guides, o, position(args.get("position"), "position")?)?;
                let to = position(args.get("to"), "to")?;
                let before = text(&guides[i]);
                guides[i].position = to;
                (vec![format!("Moved {before} to {} mm", crate::summary::fmt_num(to))], "Move guide".into())
            }
            "remove" | "delete" => {
                let o = orientation(args.get("orientation"))?;
                let i = find(&guides, o, position(args.get("position"), "position")?)?;
                let g = guides.remove(i);
                (vec![format!("Removed {}", text(&g))], "Delete guide".into())
            }
            "clear" | "remove_all" => {
                if guides.is_empty() {
                    return Ok((json!({"ok": true, "message": "there are no guides"}), None));
                }
                let n = guides.len();
                guides.clear();
                (vec![format!("Removed all {n} guides")], "Remove all guides".into())
            }
            other => return Err(format!("unknown op '{other}'. Use one of: {}", GUIDE_OPS.join(", "))),
        };
        let list: Vec<String> = guides.iter().map(text).collect();
        let changed = changes.clone();
        self.commit_labeled(vec![Command::SetGuides { guides }], changes, label_text)?;
        Ok((json!({"ok": true, "changed": changed, "guides": list}), None))
    }

    pub(crate) fn edit_palette(&mut self, args: &Map<String, Value>) -> Outcome {
        let op = op_arg(args, PALETTE_OPS)?;
        let d = self.design().clone();
        let thread_text = |t: &Thread| format!("{} ({})", t.name, t.color.to_hex());
        match op.as_str() {
            "split" | "split_thread" => self.split_thread(args),
            "shuffle" | "shuffle_colours" | "shuffle_colors" => self.shuffle_colours(args),
            "convert" | "convert_threads" | "match_chart" => self.convert_threads(args),
            "needles" | "set_needles" | "needle_map" => self.set_needles(args),
            "suggest_needles" | "suggest" => self.suggest_needle_map(args),
            "remove_unused" | "remove_unused_threads" | "clean" => {
                // CO-09, as the app's planRemoveUnused: objects are remapped in the same step; one
                // thread always stays.
                let used: HashSet<usize> = d.objects.iter().map(|o| o.thread).collect();
                let mut unused: Vec<usize> = (0..d.palette.len()).filter(|i| !used.contains(i)).collect();
                if unused.is_empty() {
                    return Ok((json!({"ok": true, "message": "every thread is used"}), None));
                }
                if unused.len() == d.palette.len() {
                    unused.remove(0);
                }
                let unused: HashSet<usize> = unused.into_iter().collect();
                let mut map = vec![0usize; d.palette.len()];
                let mut k = 0;
                for (i, slot) in map.iter_mut().enumerate() {
                    if !unused.contains(&i) {
                        *slot = k;
                        k += 1;
                    }
                }
                let mut cmds = Vec::new();
                for o in &d.objects {
                    let to = map.get(o.thread).copied().unwrap_or(0);
                    if to != o.thread {
                        let mut o = o.clone();
                        o.thread = to;
                        cmds.push(Command::UpdateObject { object: o });
                    }
                }
                let removed: Vec<String> = d
                    .palette
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| unused.contains(i))
                    .map(|(_, t)| thread_text(t))
                    .collect();
                let palette: Vec<Thread> = d
                    .palette
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| !unused.contains(i))
                    .map(|(_, t)| t.clone())
                    .collect();
                cmds.push(Command::SetPalette { palette });
                let change = format!(
                    "Removed {} unused thread{}: {}",
                    removed.len(),
                    if removed.len() == 1 { "" } else { "s" },
                    removed.join(", ")
                );
                self.commit_labeled(
                    cmds,
                    vec![change.clone()],
                    format!("Remove unused threads ({})", removed.len()),
                )?;
                Ok((json!({"ok": true, "changed": [change], "threads": self.design().palette.len()}), None))
            }
            "update" | "change" | "recolor" | "recolour" | "rename" => {
                let i = args
                    .get("palette_index")
                    .or_else(|| args.get("index"))
                    .and_then(number)
                    .ok_or("palette_index is required (the thread to change)")?;
                if i < 0.0 || i.fract() != 0.0 || i as usize >= d.palette.len() {
                    return Err(format!("palette_index must be 0–{}", d.palette.len().saturating_sub(1)));
                }
                let i = i as usize;
                let mut t = d.palette[i].clone();
                if let Some(c) = args.get("color").filter(|v| !v.is_null()) {
                    t.color = c.as_str().and_then(parse_hex_color).ok_or("color must be #rrggbb")?;
                }
                if let Some(n) = args.get("name").filter(|v| !v.is_null()) {
                    t.name = n
                        .as_str()
                        .map(|s| truncate(s.trim(), 60))
                        .filter(|s| !s.is_empty())
                        .ok_or("name must be a non-empty string")?;
                }
                for (key, slot) in [("brand", &mut t.brand), ("code", &mut t.code)] {
                    match args.get(key) {
                        None => {}
                        Some(Value::Null) => *slot = None,
                        Some(Value::String(s)) => {
                            *slot = Some(truncate(s.trim(), 60)).filter(|s| !s.is_empty())
                        }
                        Some(_) => return Err(format!("{key} must be a string or null")),
                    }
                }
                if t == d.palette[i] {
                    return Ok((json!({"ok": true, "message": "the thread already looks like this"}), None));
                }
                let users = d.objects.iter().filter(|o| o.thread == i).count();
                let change = format!(
                    "Thread {i} {} → {} ({users} object{})",
                    thread_text(&d.palette[i]),
                    thread_text(&t),
                    if users == 1 { "" } else { "s" }
                );
                let mut palette = d.palette.clone();
                palette[i] = t;
                self.commit(vec![Command::SetPalette { palette }], vec![change.clone()])?;
                Ok((json!({"ok": true, "changed": [change]}), None))
            }
            "add" => {
                let rgb = args
                    .get("color")
                    .and_then(Value::as_str)
                    .and_then(parse_hex_color)
                    .ok_or("color is required (#rrggbb)")?;
                let name = args
                    .get("name")
                    .and_then(Value::as_str)
                    .map(|s| truncate(s.trim(), 60))
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| rgb.to_hex());
                let mut t = Thread::new(rgb, name);
                t.brand = args
                    .get("brand")
                    .and_then(Value::as_str)
                    .map(|s| truncate(s.trim(), 60))
                    .filter(|s| !s.is_empty());
                t.code = args
                    .get("code")
                    .and_then(Value::as_str)
                    .map(|s| truncate(s.trim(), 60))
                    .filter(|s| !s.is_empty());
                let mut palette = d.palette.clone();
                palette.push(t.clone());
                let change =
                    format!("Added thread {} to the palette (index {})", thread_text(&t), palette.len() - 1);
                self.commit(vec![Command::SetPalette { palette }], vec![change.clone()])?;
                Ok((json!({"ok": true, "changed": [change], "palette_index": d.palette.len()}), None))
            }
            other => Err(format!("unknown op '{other}'. Use one of: {}", PALETTE_OPS.join(", "))),
        }
    }
}
