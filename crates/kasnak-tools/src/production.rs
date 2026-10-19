//! Wave K3 production tools (D-49, CO-06, CO-08, CO-10, CO-11, CO-14), mirroring the app's
//! `packages/ui/src/production/{colorways,palette,needles,charts}.ts`:
//! - `edit_colorways`: add (also "make a <chart> colourway"), duplicate, rename, delete, move,
//!   set_threads, set_fabric, make_main — each one `SetColorways` (+ palette / settings for
//!   make_main), one undo step;
//! - `edit_palette` ops `split`, `shuffle`, `convert`, `needles`, `suggest_needles`.
//!
//! Colorways override palette slots sparsely (`None` = the palette's thread); objects keep their
//! palette indices, so a colorway changes threads, never stitches.

use crate::exec::{Ctx, Outcome};
use crate::followers::{normalize_threads, same_thread, trim_needles};
use crate::params::{boolean, number, parse_hex_color};
use crate::summary::truncate;
use kasnak_core::{Colorway, Command, Design, ObjectId, Rgb, Thread};
use serde_json::{Map, Value, json};

/// Operations of `edit_colorways`.
pub(crate) const COLORWAY_OPS: &[&str] =
    &["add", "duplicate", "rename", "delete", "move", "set_threads", "set_fabric", "make_main"];

fn op_arg(args: &Map<String, Value>, ops: &[&str]) -> Result<String, String> {
    args.get("op")
        .or_else(|| args.get("operation"))
        .and_then(Value::as_str)
        .map(|s| s.trim().to_ascii_lowercase().replace([' ', '-'], "_"))
        .ok_or_else(|| format!("op is required: {}", ops.join(", ")))
}

fn thread_text(t: &Thread) -> String {
    format!("{} ({})", t.name, t.color.to_hex())
}

/// Used palette slots in order of first use.
pub(crate) fn used_slots(d: &Design) -> Vec<usize> {
    let mut seen = Vec::new();
    for o in &d.objects {
        if o.thread < d.palette.len() && !seen.contains(&o.thread) {
            seen.push(o.thread);
        }
    }
    seen
}

/// "Colourway 2", "Colourway 3" … (the smallest free number from the list length + 1).
fn next_name(list: &[Colorway], base: &str) -> String {
    let used: Vec<&str> = list.iter().map(|c| c.name.trim()).collect();
    (list.len() + 1..)
        .map(|n| format!("{base} {n}"))
        .find(|n| !used.contains(&n.as_str()))
        .unwrap_or_default()
}

/// "Navy copy", "Navy copy 2" …
fn copy_name(list: &[Colorway], name: &str) -> String {
    let used: Vec<&str> = list.iter().map(|c| c.name.trim()).collect();
    let first = format!("{name} copy");
    if !used.contains(&first.as_str()) {
        return first;
    }
    (2..).map(|n| format!("{first} {n}")).find(|n| !used.contains(&n.as_str())).unwrap_or(first)
}

/// A random cyclic permutation (Sattolo): no element stays in place (n ≥ 2).
fn derangement(n: usize) -> Vec<usize> {
    let mut p: Vec<usize> = (0..n).collect();
    let mut seed = u128::from_le_bytes(*ObjectId::new_v4().as_bytes());
    let mut next = move |bound: usize| {
        // xorshift on 128 bits, seeded from a random UUID (works on every target).
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % bound as u128) as usize
    };
    for i in (1..n).rev() {
        let j = next(i);
        p.swap(i, j);
    }
    p
}

/// A thread from `{color, name, brand, code}` or a `#rrggbb` string.
fn thread_value(v: &Value, fallback_name: &str) -> Result<Thread, String> {
    match v {
        Value::String(s) => {
            let c = parse_hex_color(s).ok_or("a thread colour must be #rrggbb")?;
            Ok(Thread::new(c, fallback_name.to_string()))
        }
        Value::Object(o) => {
            let c = o
                .get("color")
                .and_then(Value::as_str)
                .and_then(parse_hex_color)
                .ok_or("each thread needs color as #rrggbb")?;
            let name = o
                .get("name")
                .and_then(Value::as_str)
                .map(|s| truncate(s.trim(), 60))
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| c.to_hex());
            let mut t = Thread::new(c, name);
            t.brand = o
                .get("brand")
                .and_then(Value::as_str)
                .map(|s| truncate(s.trim(), 60))
                .filter(|s| !s.is_empty());
            t.code = o
                .get("code")
                .and_then(Value::as_str)
                .map(|s| truncate(s.trim(), 60))
                .filter(|s| !s.is_empty());
            Ok(t)
        }
        _ => Err("a thread must be #rrggbb or {color, name, brand, code}".into()),
    }
}

/// CIEDE2000.
fn delta_e(a: Rgb, b: Rgb) -> f64 {
    kasnak_threads::ciede2000(a, b)
}

/// The same thread on a needle: same brand and code, else the same colour (ΔE00 < 2) and name.
fn needle_match(loaded: Option<&Thread>, wanted: &Thread) -> bool {
    let Some(l) = loaded else { return false };
    let n = |s: Option<&str>| s.unwrap_or("").trim().to_lowercase();
    if l.code.is_some() && wanted.code.is_some() {
        return n(l.code.as_deref()) == n(wanted.code.as_deref())
            && (l.brand.is_none()
                || wanted.brand.is_none()
                || n(l.brand.as_deref()) == n(wanted.brand.as_deref()));
    }
    let d = delta_e(l.color, wanted.color);
    if d >= 2.0 {
        return false;
    }
    l.name.trim().is_empty()
        || wanted.name.trim().is_empty()
        || n(Some(&l.name)) == n(Some(&wanted.name))
        || d < 0.5
}

/// Suggested needle per palette slot (0 = unused), the needles to (re)thread, threads already
/// in place and whether there are more threads than needles — the app's `suggestNeedles`.
fn suggest_needles(
    slots: &[usize],
    palette: &[Thread],
    loads: &[Option<Thread>],
    count: usize,
) -> (Vec<u8>, Vec<usize>, usize, bool) {
    let mut groups: Vec<(Thread, Vec<usize>)> = Vec::new();
    for &slot in slots {
        let Some(t) = palette.get(slot) else { continue };
        match groups.iter_mut().find(|g| same_thread(&g.0, t)) {
            Some(g) => g.1.push(slot),
            None => groups.push((t.clone(), vec![slot])),
        }
    }
    let mut needles = vec![0u8; palette.len()];
    let mut taken: Vec<usize> = Vec::new();
    let mut kept = 0;
    let mut pending: Vec<usize> = Vec::new();
    let load = |k: usize| loads.get(k - 1).and_then(Option::as_ref);
    for (gi, g) in groups.iter().enumerate() {
        let hit = (1..=count).find(|k| !taken.contains(k) && needle_match(load(*k), &g.0));
        match hit {
            Some(k) => {
                for s in &g.1 {
                    needles[*s] = k as u8;
                }
                taken.push(k);
                kept += 1;
            }
            None => pending.push(gi),
        }
    }
    let wanted = |t: Option<&Thread>| t.is_some_and(|t| groups.iter().any(|g| needle_match(Some(t), &g.0)));
    let mut free: Vec<usize> = (1..=count).filter(|k| !taken.contains(k) && load(*k).is_none()).collect();
    free.extend((1..=count).filter(|k| !taken.contains(k) && load(*k).is_some() && !wanted(load(*k))));
    let rest: Vec<usize> = (1..=count).filter(|k| !taken.contains(k) && !free.contains(k)).collect();
    free.extend(rest);
    let mut overflow = false;
    let mut rethread: Vec<usize> = Vec::new();
    for (i, gi) in pending.iter().enumerate() {
        let needle = match free.get(i) {
            Some(k) => *k,
            None => {
                overflow = true;
                (i - free.len()) % count + 1
            }
        };
        for s in &groups[*gi].1 {
            needles[*s] = needle as u8;
        }
        if !rethread.contains(&needle) {
            rethread.push(needle);
        }
    }
    rethread.sort_unstable();
    (needles, rethread, kept, overflow)
}

impl Ctx<'_> {
    /// A colorway by index (0-based) or name.
    pub(crate) fn colorway_arg(&self, v: Option<&Value>, required: bool) -> Result<Option<usize>, String> {
        let d = self.design();
        let list: Vec<String> =
            d.colorways.iter().enumerate().map(|(i, c)| format!("{i} '{}'", c.name)).collect();
        let known = || {
            if list.is_empty() {
                "the design has no colorways".to_string()
            } else {
                format!("colorways: {}", list.join(", "))
            }
        };
        match v {
            None | Some(Value::Null) if required => {
                Err(format!("colorway is required (index or name; {})", known()))
            }
            None | Some(Value::Null) => Ok(None),
            Some(Value::String(s))
                if matches!(s.trim().to_ascii_lowercase().as_str(), "main" | "palette" | "") =>
            {
                if required {
                    Err(format!("give a colorway, not the main colours ({})", known()))
                } else {
                    Ok(None)
                }
            }
            Some(v) => {
                if let Some(i) = number(v) {
                    if i >= 0.0 && i.fract() == 0.0 && (i as usize) < d.colorways.len() {
                        return Ok(Some(i as usize));
                    }
                    return Err(format!("colorway {i} does not exist ({})", known()));
                }
                let name = v.as_str().unwrap_or_default().trim();
                d.colorways
                    .iter()
                    .position(|c| c.name.trim().eq_ignore_ascii_case(name))
                    .map(Some)
                    .ok_or_else(|| format!("unknown colorway '{name}' ({})", known()))
            }
        }
    }

    pub(crate) fn edit_colorways(&mut self, args: &Map<String, Value>) -> Outcome {
        let op = op_arg(args, COLORWAY_OPS)?;
        let d = self.design().clone();
        let mut list = d.colorways.clone();
        let name_arg = || {
            args.get("name").and_then(Value::as_str).map(|s| truncate(s.trim(), 60)).filter(|s| !s.is_empty())
        };
        let (cmds, change, label, at): (Vec<Command>, String, String, Option<usize>) = match op.as_str() {
            "add" | "new" | "create" => {
                if let Some(from) = self.colorway_arg(args.get("from"), false)? {
                    return self.edit_colorways(&{
                        let mut m = args.clone();
                        m.insert("op".into(), json!("duplicate"));
                        m.insert("colorway".into(), json!(from));
                        m
                    });
                }
                let (threads, name, how) =
                    match args.get("chart").and_then(Value::as_str).filter(|s| !s.trim().is_empty()) {
                        Some(id) => {
                            // "Make a <chart> colourway": the used threads converted to the chart.
                            let chart =
                                self.engine.thread_chart(id.trim()).ok_or_else(|| self.unknown_chart(id))?;
                            let mut next: Vec<Option<Thread>> = vec![None; d.palette.len()];
                            for slot in used_slots(&d) {
                                if let Some((k, _)) = kasnak_threads::nearest_thread_with_distance(
                                    d.palette[slot].color,
                                    &chart.threads,
                                ) {
                                    next[slot] = Some(chart.threads[k].clone());
                                }
                            }
                            let name = name_arg().unwrap_or_else(|| {
                                if list.iter().any(|c| c.name == chart.name) {
                                    next_name(&list, &chart.name)
                                } else {
                                    chart.name.clone()
                                }
                            });
                            (
                                normalize_threads(&next, &d.palette),
                                name,
                                format!(" with the threads converted to {}", chart.name),
                            )
                        }
                        None => (
                            Vec::new(),
                            name_arg().unwrap_or_else(|| next_name(&list, "Colourway")),
                            String::new(),
                        ),
                    };
                list.push(Colorway { name: name.clone(), threads, fabric_color: None });
                let at = list.len() - 1;
                (
                    vec![Command::SetColorways { colorways: list }],
                    format!("Added colourway {at} '{name}'{how}"),
                    format!("Add colourway '{name}'"),
                    Some(at),
                )
            }
            "duplicate" | "copy" => {
                let i = self.colorway_arg(args.get("colorway"), true)?.unwrap_or(0);
                let src = list[i].clone();
                let name = name_arg().unwrap_or_else(|| copy_name(&list, &src.name));
                list.insert(i + 1, Colorway { name: name.clone(), ..src.clone() });
                (
                    vec![Command::SetColorways { colorways: list }],
                    format!("Duplicated colourway '{}' as {} '{name}'", src.name, i + 1),
                    "Duplicate colourway".into(),
                    Some(i + 1),
                )
            }
            "rename" => {
                let i = self.colorway_arg(args.get("colorway"), true)?.unwrap_or(0);
                let name = name_arg().ok_or("name is required")?;
                if list[i].name == name {
                    return Ok((json!({"ok": true, "message": "the colourway already has this name"}), None));
                }
                let old = std::mem::replace(&mut list[i].name, name.clone());
                (
                    vec![Command::SetColorways { colorways: list }],
                    format!("Colourway '{old}' renamed to '{name}'"),
                    "Rename colourway".into(),
                    Some(i),
                )
            }
            "delete" | "remove" => {
                let i = self.colorway_arg(args.get("colorway"), true)?.unwrap_or(0);
                let gone = list.remove(i);
                (
                    vec![Command::SetColorways { colorways: list }],
                    format!("Deleted colourway '{}' (later colourways moved up one index)", gone.name),
                    format!("Delete colourway '{}'", gone.name),
                    None,
                )
            }
            "move" => {
                let i = self.colorway_arg(args.get("colorway"), true)?.unwrap_or(0);
                let to = args.get("to").and_then(number).ok_or("to is required (new index, 0 = first)")?;
                if to < 0.0 || to.fract() != 0.0 || to as usize >= list.len() {
                    return Err(format!("to must be 0–{}", list.len().saturating_sub(1)));
                }
                let to = to as usize;
                if to == i {
                    return Ok((json!({"ok": true, "message": "already there"}), None));
                }
                let cw = list.remove(i);
                let name = cw.name.clone();
                list.insert(to, cw);
                (
                    vec![Command::SetColorways { colorways: list }],
                    format!("Colourway '{name}' moved to {to}"),
                    "Move colourway".into(),
                    Some(to),
                )
            }
            "set_threads" | "set_thread" | "threads" => {
                let i = self.colorway_arg(args.get("colorway"), true)?.unwrap_or(0);
                let items = args.get("threads").and_then(Value::as_array).ok_or(
                    "threads is required: [{palette_index, color: \"#rrggbb\" (null = back to the main thread), name, brand, code}]",
                )?;
                let mut threads: Vec<Option<Thread>> = d
                    .palette
                    .iter()
                    .enumerate()
                    .map(|(k, _)| list[i].threads.get(k).cloned().flatten())
                    .collect();
                let mut lines = Vec::new();
                for item in items {
                    let o =
                        item.as_object().ok_or("each thread entry must be an object with palette_index")?;
                    let slot = o
                        .get("palette_index")
                        .or_else(|| o.get("slot"))
                        .and_then(number)
                        .filter(|s| *s >= 0.0 && s.fract() == 0.0 && (*s as usize) < d.palette.len())
                        .ok_or_else(|| {
                            format!("palette_index must be 0–{}", d.palette.len().saturating_sub(1))
                        })? as usize;
                    match o.get("color") {
                        None | Some(Value::Null) => {
                            threads[slot] = None;
                            lines.push(format!("{slot}: back to {}", thread_text(&d.palette[slot])));
                        }
                        Some(_) => {
                            let t = thread_value(item, &d.palette[slot].name)?;
                            lines.push(format!("{slot}: {}", thread_text(&t)));
                            threads[slot] = Some(t);
                        }
                    }
                }
                let normalized = normalize_threads(&threads, &d.palette);
                if normalized == list[i].threads {
                    return Ok((
                        json!({"ok": true, "message": "the colourway already has these threads"}),
                        None,
                    ));
                }
                list[i].threads = normalized;
                let label = if lines.len() == 1 {
                    "Colourway thread".to_string()
                } else {
                    format!("Colourway threads ({})", lines.len())
                };
                (
                    vec![Command::SetColorways { colorways: list.clone() }],
                    format!("Colourway '{}': {}", list[i].name, truncate(&lines.join(", "), 300)),
                    label,
                    Some(i),
                )
            }
            "set_fabric" | "fabric" | "fabric_color" => {
                let target = self.colorway_arg(args.get("colorway"), false)?;
                let color: Option<Rgb> = match args.get("fabric_color").or_else(|| args.get("color")) {
                    None => {
                        return Err(
                            "fabric_color is required (#rrggbb, or null = like the main design)".into()
                        );
                    }
                    Some(Value::Null) => None,
                    Some(v) => Some(
                        v.as_str().and_then(parse_hex_color).ok_or("fabric_color must be #rrggbb or null")?,
                    ),
                };
                let show = |c: Option<Rgb>| c.map(|c| c.to_hex()).unwrap_or_else(|| "default".into());
                match target {
                    Some(i) => {
                        if list[i].fabric_color == color {
                            return Ok((json!({"ok": true, "message": "already this fabric colour"}), None));
                        }
                        let old = std::mem::replace(&mut list[i].fabric_color, color);
                        (
                            vec![Command::SetColorways { colorways: list.clone() }],
                            format!(
                                "Colourway '{}' fabric {} → {}",
                                list[i].name,
                                old.map(|c| c.to_hex()).unwrap_or_else(|| "like the main design".into()),
                                color.map(|c| c.to_hex()).unwrap_or_else(|| "like the main design".into())
                            ),
                            "Fabric colour".into(),
                            Some(i),
                        )
                    }
                    None => {
                        if d.settings.fabric_color == color {
                            return Ok((json!({"ok": true, "message": "already this fabric colour"}), None));
                        }
                        let mut settings = d.settings.clone();
                        settings.fabric_color = color;
                        (
                            vec![Command::SetSettings { settings }],
                            format!("Fabric colour {} → {}", show(d.settings.fabric_color), show(color)),
                            "Fabric colour".into(),
                            None,
                        )
                    }
                }
            }
            "make_main" | "main" => {
                // Its threads become the palette, the old palette becomes that colourway (fabric
                // colours swap too); the other colourways keep their look.
                let i = self.colorway_arg(args.get("colorway"), true)?.unwrap_or(0);
                let cw = list[i].clone();
                let old = d.palette.clone();
                let next = d.colorway_palette(Some(i));
                let swapped = Colorway {
                    name: cw.name.clone(),
                    threads: normalize_threads(&old.iter().cloned().map(Some).collect::<Vec<_>>(), &next),
                    fabric_color: d.settings.fabric_color,
                };
                let others: Vec<Colorway> = list
                    .iter()
                    .enumerate()
                    .map(|(k, x)| {
                        if k == i {
                            swapped.clone()
                        } else {
                            let eff: Vec<Option<Thread>> = old
                                .iter()
                                .enumerate()
                                .map(|(s, t)| {
                                    Some(x.threads.get(s).cloned().flatten().unwrap_or_else(|| t.clone()))
                                })
                                .collect();
                            Colorway { threads: normalize_threads(&eff, &next), ..x.clone() }
                        }
                    })
                    .collect();
                let mut settings = d.settings.clone();
                settings.fabric_color = cw.fabric_color.or(d.settings.fabric_color);
                let mut cmds =
                    vec![Command::SetPalette { palette: next }, Command::SetColorways { colorways: others }];
                if settings != d.settings {
                    cmds.push(Command::SetSettings { settings });
                }
                (
                    cmds,
                    format!(
                        "Colourway '{}' made the main colours (the old palette is now colourway {i})",
                        cw.name
                    ),
                    format!("Make colourway '{}' the main colours", cw.name),
                    Some(i),
                )
            }
            other => return Err(format!("unknown op '{other}'. Use one of: {}", COLORWAY_OPS.join(", "))),
        };
        self.commit_labeled(cmds, vec![change.clone()], label)?;
        let colorways: Vec<Value> = self
            .design()
            .colorways
            .iter()
            .enumerate()
            .map(|(i, c)| json!({"index": i, "name": c.name, "overrides": c.threads.iter().filter(|t| t.is_some()).count()}))
            .collect();
        Ok((json!({"ok": true, "changed": [change], "colorway": at, "colorways": colorways}), None))
    }

    /// A report request (OU-04…OU-07) from `report`, `customer`, `company`, `notes`, `page`,
    /// `units`, `language` and `sections`.
    pub(crate) fn report_request(
        &self,
        args: &Map<String, Value>,
        colorway: Option<usize>,
    ) -> Result<kasnak_engine::ReportRequest, String> {
        let pick = |k: &str| {
            args.get(k)
                .and_then(Value::as_str)
                .map(|s| s.trim().to_ascii_lowercase().replace([' ', '-'], "_"))
        };
        let kind = match pick("report").as_deref() {
            None | Some("worksheet" | "work_sheet" | "production") => kasnak_engine::ReportKind::Worksheet,
            Some("approval" | "approval_sheet" | "customer") => kasnak_engine::ReportKind::Approval,
            Some("placement" | "placement_print" | "template") => kasnak_engine::ReportKind::Placement,
            Some(other) => {
                return Err(format!("report must be worksheet, approval or placement (got {other})"));
            }
        };
        let page = match pick("page").as_deref() {
            None | Some("a4") => kasnak_engine::PageSize::A4,
            Some("letter" | "us_letter") => kasnak_engine::PageSize::Letter,
            Some(other) => return Err(format!("page must be a4 or letter (got {other})")),
        };
        let units = match pick("units").as_deref() {
            None | Some("mm" | "metric") => kasnak_engine::Units::Mm,
            Some("inch" | "in" | "inches" | "imperial") => kasnak_engine::Units::Inch,
            Some(other) => return Err(format!("units must be mm or inch (got {other})")),
        };
        let language = match pick("language").as_deref() {
            None | Some("en" | "english") => kasnak_engine::Language::En,
            Some("tr" | "turkish" | "türkçe") => kasnak_engine::Language::Tr,
            Some(other) => return Err(format!("language must be en or tr (got {other})")),
        };
        let text = |k: &str| {
            args.get(k).and_then(Value::as_str).map(|s| truncate(s.trim(), 2000)).filter(|s| !s.is_empty())
        };
        let sections: kasnak_engine::Sections = match args.get("sections").filter(|v| !v.is_null()) {
            None => Default::default(),
            Some(v @ Value::Object(_)) => serde_json::from_value(v.clone()).map_err(|_| {
                "sections: {picture, colors, sequence, stops, fabric, hoop, needles, thread_usage, notes} as true / false"
                    .to_string()
            })?,
            Some(_) => return Err("sections must be an object of true / false".into()),
        };
        Ok(kasnak_engine::ReportRequest {
            kind,
            colorway,
            page,
            units,
            language,
            company: text("company"),
            customer: text("customer"),
            notes: text("notes"),
            sections,
        })
    }

    pub(crate) fn unknown_chart(&self, id: &str) -> String {
        let ids: Vec<String> = self.engine.all_thread_charts().into_iter().map(|c| c.id).collect();
        format!("unknown thread chart '{}'. Available: {}", id.trim(), ids.join(", "))
    }

    /// CO-10: palette slot `palette_index` gets a copy right after it; `ids` (default: the
    /// selected objects of that slot, else its later colour blocks) use the copy. Colorways and
    /// needles are copied with it. One undo step "Split thread".
    pub(crate) fn split_thread(&mut self, args: &Map<String, Value>) -> Outcome {
        let d = self.design().clone();
        let slot = args
            .get("palette_index")
            .and_then(number)
            .filter(|s| *s >= 0.0 && s.fract() == 0.0 && (*s as usize) < d.palette.len())
            .ok_or_else(|| format!("palette_index is required (0–{})", d.palette.len().saturating_sub(1)))?
            as usize;
        let mine: Vec<ObjectId> = d.objects.iter().filter(|o| o.thread == slot).map(|o| o.id).collect();
        if mine.len() < 2 {
            return Err("splitting needs at least two objects using this thread".into());
        }
        let explicit = args.get("ids").is_some_and(|v| !v.is_null());
        let move_ids: Vec<ObjectId> = if explicit {
            let ids = self.ids_arg(args)?;
            if let Some(bad) = ids.iter().find(|id| !mine.contains(id)) {
                let o = d.object(*bad).map(|o| crate::summary::label(&d, o)).unwrap_or_default();
                return Err(format!("{o} does not use thread {slot}"));
            }
            ids
        } else {
            let sel: Vec<ObjectId> = mine.iter().copied().filter(|id| self.selection.contains(id)).collect();
            if !sel.is_empty() && sel.len() < mine.len() {
                sel
            } else {
                // The objects in every colour block of the slot after the first.
                let mut out = Vec::new();
                let mut block = 0;
                let mut prev: Option<usize> = None;
                for o in &d.objects {
                    if o.thread == slot && prev != Some(slot) {
                        block += 1;
                    }
                    if o.thread == slot && block > 1 {
                        out.push(o.id);
                    }
                    prev = Some(o.thread);
                }
                if out.len() < mine.len() && !out.is_empty() {
                    out
                } else {
                    mine[mine.len().div_ceil(2)..].to_vec()
                }
            }
        };
        if move_ids.is_empty() || move_ids.len() == mine.len() {
            return Err("choose some (not all) of the thread's objects to get the copy".into());
        }
        let ins = slot + 1;
        let mut palette = d.palette.clone();
        palette.insert(ins, d.palette[slot].clone());
        let mut cmds = Vec::new();
        for o in &d.objects {
            let thread = if o.thread == slot && move_ids.contains(&o.id) {
                ins
            } else if o.thread >= ins {
                o.thread + 1
            } else {
                o.thread
            };
            if thread != o.thread {
                let mut u = o.clone();
                u.thread = thread;
                cmds.push(Command::UpdateObject { object: u });
            }
        }
        cmds.push(Command::SetPalette { palette: palette.clone() });
        if !d.colorways.is_empty() {
            let colorways: Vec<Colorway> = d
                .colorways
                .iter()
                .map(|cw| {
                    let mut t: Vec<Option<Thread>> =
                        (0..d.palette.len()).map(|k| cw.threads.get(k).cloned().flatten()).collect();
                    let copy = t[slot].clone();
                    t.insert(ins, copy);
                    Colorway { threads: normalize_threads(&t, &palette), ..cw.clone() }
                })
                .collect();
            cmds.push(Command::SetColorways { colorways });
        }
        if !d.settings.needles.is_empty() {
            let mut n = d.settings.needles.clone();
            n.resize(d.palette.len().max(n.len()), 0);
            let copy = n[slot];
            n.insert(ins, copy);
            let mut settings = d.settings.clone();
            settings.needles = trim_needles(n);
            cmds.push(Command::SetSettings { settings });
        }
        let change = format!(
            "Thread {slot} {} split: {} object{} now use{} the copy, new palette slot {ins}",
            thread_text(&d.palette[slot]),
            move_ids.len(),
            if move_ids.len() == 1 { "" } else { "s" },
            if move_ids.len() == 1 { "s" } else { "" }
        );
        self.commit_labeled(cmds, vec![change.clone()], "Split thread".into())?;
        let len = self.id_len();
        let moved: Vec<String> = move_ids.iter().map(|id| crate::summary::short_id(*id, len)).collect();
        Ok((json!({"ok": true, "changed": [change], "new_palette_index": ins, "moved": moved}), None))
    }

    /// CO-11: the used threads move to other used slots (a random cyclic permutation, so every
    /// colour changes), in `colorway` when given (the palette stays), else in the palette.
    pub(crate) fn shuffle_colours(&mut self, args: &Map<String, Value>) -> Outcome {
        let d = self.design().clone();
        let colorway = self.colorway_arg(args.get("colorway"), false)?;
        let slots = used_slots(&d);
        if slots.len() < 2 {
            return Err("shuffling needs at least two used threads".into());
        }
        let view = d.colorway_palette(colorway);
        let perm = derangement(slots.len());
        let mut new_threads: Vec<Option<Thread>> = vec![None; d.palette.len()];
        for (k, slot) in slots.iter().enumerate() {
            new_threads[*slot] = Some(view[slots[perm[k]]].clone());
        }
        let cmds = match colorway {
            Some(i) => {
                let mut list = d.colorways.clone();
                let merged: Vec<Option<Thread>> = (0..d.palette.len())
                    .map(|k| new_threads[k].clone().or_else(|| list[i].threads.get(k).cloned().flatten()))
                    .collect();
                list[i].threads = normalize_threads(&merged, &d.palette);
                vec![Command::SetColorways { colorways: list }]
            }
            None => vec![Command::SetPalette {
                palette: d
                    .palette
                    .iter()
                    .enumerate()
                    .map(|(k, t)| new_threads[k].clone().unwrap_or_else(|| t.clone()))
                    .collect(),
            }],
        };
        let lines: Vec<String> = slots
            .iter()
            .take(8)
            .map(|s| {
                format!(
                    "{s}: {} → {}",
                    view[*s].name,
                    new_threads[*s].as_ref().map(|t| t.name.clone()).unwrap_or_default()
                )
            })
            .collect();
        let change = format!(
            "Shuffled the colours{}: {}",
            colorway.map(|i| format!(" of colourway '{}'", d.colorways[i].name)).unwrap_or_default(),
            lines.join(", ")
        );
        self.commit_labeled(cmds, vec![change.clone()], "Shuffle colours".into())?;
        Ok((json!({"ok": true, "changed": [change]}), None))
    }

    /// CO-06 "Replace the threads": every used thread becomes the nearest thread of `chart`
    /// (CIEDE2000) — in `colorway` when given, else in the palette (and the design's chart
    /// becomes `chart`).
    pub(crate) fn convert_threads(&mut self, args: &Map<String, Value>) -> Outcome {
        let d = self.design().clone();
        let id = args
            .get("chart")
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
            .ok_or("chart is required (a thread chart id from list_catalog thread_charts)")?;
        let chart = self.engine.thread_chart(id.trim()).ok_or_else(|| self.unknown_chart(id))?;
        let colorway = self.colorway_arg(args.get("colorway"), false)?;
        let view = d.colorway_palette(colorway);
        let mut next: Vec<Option<Thread>> = vec![None; d.palette.len()];
        let mut worst: f64 = 0.0;
        for slot in used_slots(&d) {
            if let Some((k, de)) =
                kasnak_threads::nearest_thread_with_distance(view[slot].color, &chart.threads)
            {
                next[slot] = Some(chart.threads[k].clone());
                worst = worst.max(de);
            }
        }
        let cmds = match colorway {
            Some(i) => {
                let mut list = d.colorways.clone();
                let merged: Vec<Option<Thread>> = (0..d.palette.len())
                    .map(|k| next[k].clone().or_else(|| list[i].threads.get(k).cloned().flatten()))
                    .collect();
                list[i].threads = normalize_threads(&merged, &d.palette);
                vec![Command::SetColorways { colorways: list }]
            }
            None => {
                let palette: Vec<Thread> = d
                    .palette
                    .iter()
                    .enumerate()
                    .map(|(k, t)| next[k].clone().unwrap_or_else(|| t.clone()))
                    .collect();
                let mut settings = d.settings.clone();
                settings.thread_chart = Some(chart.id.clone());
                let mut cmds = vec![Command::SetPalette { palette }];
                if settings != d.settings {
                    cmds.push(Command::SetSettings { settings });
                }
                cmds
            }
        };
        let n = next.iter().filter(|t| t.is_some()).count();
        let change = format!(
            "Converted {n} thread{} to {}{} (largest colour difference ΔE00 {:.1})",
            if n == 1 { "" } else { "s" },
            chart.name,
            colorway.map(|i| format!(" in colourway '{}'", d.colorways[i].name)).unwrap_or_default(),
            worst
        );
        self.commit_labeled(cmds, vec![change.clone()], format!("Convert threads to {}", chart.name))?;
        Ok((json!({"ok": true, "changed": [change]}), None))
    }

    /// Needle count of the design's machine (a user machine wins), or an error for one needle.
    fn needle_count(&self) -> Result<usize, String> {
        let m = self.engine.machine();
        if m.needles <= 1 {
            return Err(format!(
                "machine {} has one needle; a needle map is for multi-needle machines (set_design_settings machine or custom_machine)",
                m.id
            ));
        }
        Ok(m.needles as usize)
    }

    /// CO-14: set the needle of palette threads: `needles` = [n per palette slot] (0 =
    /// unassigned) or [{palette_index, needle}].
    pub(crate) fn set_needles(&mut self, args: &Map<String, Value>) -> Outcome {
        let count = self.needle_count()?;
        let d = self.design().clone();
        let raw = args
            .get("needles")
            .and_then(Value::as_array)
            .ok_or("needles is required: [needle per palette slot] or [{palette_index, needle}]")?;
        let mut needles = d.settings.needles.clone();
        needles.resize(d.palette.len().max(needles.len()), 0);
        let check = |n: f64| -> Result<u8, String> {
            if n >= 0.0 && n.fract() == 0.0 && n as usize <= count {
                Ok(n as u8)
            } else {
                Err(format!("a needle must be 1–{count} (0 = unassigned)"))
            }
        };
        if raw.iter().all(|v| v.is_number() || v.is_null()) {
            if raw.len() > d.palette.len() {
                return Err(format!(
                    "needles has {} entries; the palette has {} threads",
                    raw.len(),
                    d.palette.len()
                ));
            }
            for (slot, v) in raw.iter().enumerate() {
                needles[slot] = check(v.as_f64().unwrap_or(0.0))?;
            }
        } else {
            for v in raw {
                let slot = v
                    .get("palette_index")
                    .and_then(number)
                    .filter(|s| *s >= 0.0 && s.fract() == 0.0 && (*s as usize) < d.palette.len())
                    .ok_or_else(|| {
                        format!("palette_index must be 0–{}", d.palette.len().saturating_sub(1))
                    })?;
                needles[slot as usize] = check(v.get("needle").and_then(number).unwrap_or(0.0))?;
            }
        }
        self.commit_needles(trim_needles(needles), Vec::new(), "Needle map".into())
    }

    /// CO-14 "Suggest (least rethreading)": threads already on the machine (`loaded`, one entry
    /// per needle) stay, new ones go to empty needles first, slots with the same thread share a
    /// needle. Applied unless `apply` is false.
    pub(crate) fn suggest_needle_map(&mut self, args: &Map<String, Value>) -> Outcome {
        let count = self.needle_count()?;
        let d = self.design().clone();
        let loads: Vec<Option<Thread>> = match args.get("loaded").and_then(Value::as_array) {
            None => Vec::new(),
            Some(items) => items
                .iter()
                .take(count)
                .map(|v| if v.is_null() { Ok(None) } else { thread_value(v, "").map(Some) })
                .collect::<Result<_, _>>()?,
        };
        let (needles, rethread, kept, overflow) = suggest_needles(&used_slots(&d), &d.palette, &loads, count);
        let mut notes =
            vec![format!("{kept} thread{} already on the right needle", if kept == 1 { "" } else { "s" })];
        if overflow {
            notes.push(format!(
                "more different threads than the {count} needles: some needles are rethreaded during the run"
            ));
        }
        let plan = json!({"needles": needles, "rethread": rethread, "kept": kept, "overflow": overflow});
        let apply = args
            .get("apply")
            .map(|v| boolean(v).ok_or("apply must be true or false"))
            .transpose()?
            .unwrap_or(true);
        if !apply {
            return Ok((json!({"ok": true, "plan": plan, "notes": notes, "applied": false}), None));
        }
        let out = self.commit_needles(trim_needles(needles), notes, "Needle map (suggested)".into())?;
        let mut v = out.0;
        v["plan"] = plan;
        Ok((v, None))
    }

    fn commit_needles(&mut self, needles: Vec<u8>, notes: Vec<String>, label: String) -> Outcome {
        let d = self.design().clone();
        if needles == d.settings.needles {
            return Ok((
                json!({"ok": true, "message": "the needle map is already like this", "notes": notes}),
                None,
            ));
        }
        let lines: Vec<String> = needles
            .iter()
            .enumerate()
            .filter(|(_, n)| **n > 0)
            .take(16)
            .map(|(s, n)| {
                format!(
                    "{} → needle {n}",
                    d.palette.get(s).map(|t| t.name.clone()).unwrap_or_else(|| format!("thread {s}"))
                )
            })
            .collect();
        let change = if lines.is_empty() {
            "Needle map cleared".to_string()
        } else {
            format!("Needle map: {}", lines.join(", "))
        };
        let mut settings = d.settings.clone();
        settings.needles = needles;
        self.commit_labeled(vec![Command::SetSettings { settings }], vec![change.clone()], label)?;
        Ok((json!({"ok": true, "changed": [change], "notes": notes}), None))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(hex: &str, name: &str) -> Thread {
        Thread::new(Rgb::from_hex(hex).unwrap(), name)
    }

    #[test]
    fn derangement_moves_everything() {
        for n in 2..9 {
            let p = derangement(n);
            assert!(p.iter().enumerate().all(|(i, x)| i != *x), "{p:?}");
            let mut s = p.clone();
            s.sort_unstable();
            assert_eq!(s, (0..n).collect::<Vec<_>>());
        }
    }

    #[test]
    fn needle_suggestion_keeps_loaded_threads() {
        let palette = vec![t("#ff0000", "Red"), t("#0000ff", "Blue"), t("#ff0000", "Red")];
        let loads = vec![None, Some(t("#0000ff", "Blue")), Some(t("#00ff00", "Green"))];
        let (needles, rethread, kept, overflow) = suggest_needles(&[0, 1, 2], &palette, &loads, 3);
        assert_eq!(needles, vec![1, 2, 1], "Blue stays on 2, the reds share the empty needle 1");
        assert_eq!((rethread, kept, overflow), (vec![1], 1, false));
        let (_, _, _, overflow) = suggest_needles(&[0, 1], &palette, &[], 1);
        assert!(overflow);
    }
}
