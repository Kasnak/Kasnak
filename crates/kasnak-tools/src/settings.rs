//! `set_design_settings`: design name / info, machine, hoop (incl. the design's custom hoop,
//! D-44), fabric (incl. a custom fabric), thread chart, travel / trim thresholds, travel stitch
//! length (SQ-07), start / end point (SQ-11) and "update to current defaults" (D-48).
//!
//! Custom hoops and fabrics are copied into the design (`settings.custom_hoop` /
//! `custom_fabric`) and selected by id, exactly as the design panel does. A selected custom hoop
//! survives a machine change (it is not one of the machine's hoops).

use crate::exec::{Ctx, Outcome};
use crate::params::{PKind, boolean, coerce, number, point_arg};
use crate::summary::{fmt_num, hoop_text, truncate};
use kasnak_core::defaults::DEFAULTS_VERSION;
use kasnak_core::{
    Anchor, Basting, Command, DesignSettings, FabricProfile, Hoop, HoopShape, ObjectId, UnderlayStrength,
};
use kasnak_engine::Engine;
use serde_json::{Map, Value, json};

/// Sewing-field size range of custom hoops (mm), as the design panel's "Add hoop".
const HOOP_RANGE: (f64, f64) = (20.0, 1500.0);

fn opt_str(args: &Map<String, Value>, k: &str) -> Result<Option<String>, String> {
    match args.get(k) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => {
            let s = s.trim();
            Ok(if s.is_empty() || s.eq_ignore_ascii_case("none") { None } else { Some(s.to_string()) })
        }
        Some(_) => Err(format!("{k} must be a string")),
    }
}

/// A user id like the app's (`user-<uuid>`), or the given one.
pub(crate) fn user_id(given: Option<&Value>) -> Result<String, String> {
    match given {
        None | Some(Value::Null) => Ok(format!("user-{}", ObjectId::new_v4())),
        Some(Value::String(s)) if !s.trim().is_empty() && s.trim().chars().count() <= 80 => {
            Ok(s.trim().to_string())
        }
        Some(_) => Err("id must be a non-empty string of at most 80 characters".into()),
    }
}

fn anchor_text(a: &Anchor) -> String {
    match a {
        Anchor::Auto => "automatic".into(),
        Anchor::Centre => "hoop centre".into(),
        Anchor::Point { at } => format!("({}, {})", fmt_num(at.x), fmt_num(at.y)),
    }
}

/// Start / end anchor: `auto`, `centre` or a point (`"x,y"`, `[x, y]`, `{x, y}`) in mm.
fn anchor_arg(key: &str, v: &Value) -> Result<Anchor, String> {
    if let Value::String(s) = v {
        match s.trim().to_ascii_lowercase().replace([' ', '-'], "_").as_str() {
            "" | "auto" | "automatic" | "default" | "none" => return Ok(Anchor::Auto),
            "centre" | "center" | "hoop_centre" | "hoop_center" | "middle" | "origin" => {
                return Ok(Anchor::Centre);
            }
            _ => {}
        }
    }
    if v.is_null() {
        return Ok(Anchor::Auto);
    }
    if let Some(Value::String(t)) = v.get("type") {
        return serde_json::from_value(v.clone()).map_err(|_| format!("{key}: unknown anchor type {t}"));
    }
    match point_arg(v) {
        Some(p) if p.x.abs() <= 2000.0 && p.y.abs() <= 2000.0 => Ok(Anchor::Point { at: p }),
        _ => Err(format!("{key} must be auto, centre, or a point \"x,y\" in mm (0,0 = hoop centre)")),
    }
}

/// The machine hoop or the design's custom hoop matching `h` (id or name).
pub(crate) fn find_hoop(settings: &DesignSettings, h: &str) -> Result<Hoop, String> {
    let machine = crate::summary::current_machine(settings);
    let hoops = machine.map(|m| m.hoops).unwrap_or_default();
    let matches = |x: &Hoop| x.id.eq_ignore_ascii_case(h) || x.name.eq_ignore_ascii_case(h);
    if let Some(c) = settings.custom_hoop.as_ref().filter(|c| matches(c)) {
        return Ok(c.clone());
    }
    if let Some(x) = hoops.iter().find(|x| matches(x)) {
        return Ok(x.clone());
    }
    let mut ids: Vec<String> = hoops.iter().map(|x| x.id.clone()).collect();
    if let Some(c) = &settings.custom_hoop {
        ids.push(format!("{} (custom: {})", c.id, c.name));
    }
    Err(format!(
        "unknown hoop '{h}' for machine {}. Available: {}. A hoop of your own: custom_hoop {{name, width, height, shape}}",
        settings.machine,
        if ids.is_empty() { "none".to_string() } else { ids.join(", ") }
    ))
}

/// Is the selected hoop (if any) usable: the design's custom hoop, or a hoop of the selected
/// machine?
fn hoop_available(settings: &DesignSettings) -> bool {
    settings.hoop.as_ref().is_none_or(|h| {
        settings.custom_hoop.as_ref().is_some_and(|c| &c.id == h)
            || crate::summary::current_machine(settings).is_some_and(|m| m.hoops.iter().any(|x| &x.id == h))
    })
}

/// The smallest hoop of the selected machine the design fits in, else the largest (the app's
/// `fittingHoop`, UX F1); the first hoop for an empty design.
fn fitting_hoop(settings: &DesignSettings, design: &kasnak_core::Rect) -> Option<String> {
    let m = crate::summary::current_machine(settings)?;
    let first = m.hoops.first()?.id.clone();
    if design.is_empty() || design.width() <= 0.0 || design.height() <= 0.0 {
        return Some(first);
    }
    let area = |h: &Hoop| h.width * h.height;
    let mut fits: Vec<&Hoop> = m
        .hoops
        .iter()
        .filter(|h| h.width + 1e-6 >= design.width() && h.height + 1e-6 >= design.height())
        .collect();
    fits.sort_by(|a, b| area(a).total_cmp(&area(b)));
    match fits.first() {
        Some(h) => Some(h.id.clone()),
        None => m.hoops.iter().max_by(|a, b| area(a).total_cmp(&area(b))).map(|h| h.id.clone()),
    }
}

/// Machine hoops `{name, width, height, shape}` with ids like the built-in ones ("130x180").
fn machine_hoops(v: &Value) -> Result<Vec<Hoop>, String> {
    let list = v.as_array().ok_or("hoops must be a list of {name, width, height, shape}")?;
    let mut out: Vec<Hoop> = Vec::new();
    for h in list.iter().take(40) {
        let o = h.as_object().ok_or("each hoop must be {name, width, height, shape}")?;
        let size = |k: &str| -> Result<f64, String> {
            let v =
                o.get(k).and_then(number).ok_or_else(|| format!("each hoop needs {k} in mm (20–1500)"))?;
            if !(HOOP_RANGE.0..=HOOP_RANGE.1).contains(&v) {
                return Err(format!("hoop {k} {} mm is outside 20–1500 mm", fmt_num(v)));
            }
            Ok((v * 100.0).round() / 100.0)
        };
        let (w, hh) = (size("width")?, size("height")?);
        let shape =
            match o.get("shape").and_then(Value::as_str).map(|s| s.trim().to_ascii_lowercase()).as_deref() {
                Some("oval" | "round" | "circle" | "ellipse") => HoopShape::Oval,
                _ => HoopShape::Rect,
            };
        let mut id = format!("{}x{}", fmt_num(w), fmt_num(hh));
        let mut n = 2;
        while out.iter().any(|x| x.id == id) {
            id = format!("{}x{}-{n}", fmt_num(w), fmt_num(hh));
            n += 1;
        }
        let name = o
            .get("name")
            .and_then(Value::as_str)
            .map(|s| truncate(s.trim(), 60))
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| format!("{} × {} mm", fmt_num(w), fmt_num(hh)));
        out.push(Hoop { shape, ..Hoop::new(&id, &name, w, hh) });
    }
    if out.is_empty() {
        return Err("a machine needs at least one hoop".into());
    }
    Ok(out)
}

impl Ctx<'_> {
    /// Bounds of the whole design (geometry).
    fn design_box(&self) -> kasnak_core::Rect {
        self.design()
            .objects
            .iter()
            .fold(kasnak_core::Rect::EMPTY, |r, o| r.union(&crate::summary::object_bounds(o)))
    }

    /// A user machine profile from `{brand, model, based_on, formats, needles, trimmer,
    /// color_change, trim_mode, trim_jumps, max_stitch, min_stitch, max_jump, trim_threshold,
    /// hoops, notes, id}` — unspecified values come from `based_on` (default: the current
    /// machine); numbers in the engine's safe ranges (`sanitize_machine`), as the app's editor.
    fn custom_machine_arg(
        &self,
        settings: &DesignSettings,
        m: &Map<String, Value>,
        notes: &mut Vec<String>,
    ) -> Result<kasnak_core::MachineProfile, String> {
        let mut all = Engine::machines();
        all.extend(settings.custom_machine.clone());
        let base = match m.get("based_on").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()) {
            Some(b) => all.iter().find(|x| x.id.eq_ignore_ascii_case(b)).cloned().ok_or_else(|| {
                format!(
                    "unknown based_on machine '{b}'; list_catalog machines (brand / search) lists the ids"
                )
            })?,
            None => self.engine.machine(),
        };
        let mut p = base.clone();
        let text = |k: &str, max: usize| -> Result<Option<String>, String> {
            match m.get(k) {
                None | Some(Value::Null) => Ok(None),
                Some(Value::String(s)) => Ok(Some(truncate(s.trim(), max))),
                Some(_) => Err(format!("{k} must be a string")),
            }
        };
        let brand = text("brand", 60)?;
        let model = text("model", 60)?;
        match (brand, model) {
            (None, None) => p.model = truncate(format!("{} (custom)", base.model).trim(), 60),
            (b, mo) => {
                if let Some(b) = b {
                    p.brand = b;
                }
                if let Some(mo) = mo {
                    p.model = mo;
                }
            }
        }
        if p.brand.trim().is_empty() && p.model.trim().is_empty() {
            return Err("custom_machine needs a brand or a model name".into());
        }
        if let Some(v) = m.get("formats").filter(|v| !v.is_null()) {
            let list = v.as_array().ok_or("formats must be a list like [\"dst\", \"pes\"]")?;
            let mut formats: Vec<String> = Vec::new();
            for f in list {
                let s = f.as_str().unwrap_or_default().trim().trim_start_matches('.').to_ascii_lowercase();
                match kasnak_engine::Format::from_extension(&s) {
                    Some(fm) if fm.can_write() => {
                        if !formats.contains(&s) {
                            formats.push(s);
                        }
                    }
                    _ => {
                        return Err(format!(
                            "format '{s}' cannot be written; use writable formats such as dst, pes, jef, exp, vp3"
                        ));
                    }
                }
            }
            if formats.is_empty() {
                return Err("a machine needs at least one format".into());
            }
            p.formats = formats;
        }
        if let Some(v) = m.get("needles").filter(|v| !v.is_null()) {
            p.needles = coerce("needles", PKind::I(1, 16), v, notes)?.as_i64().unwrap_or(1) as u8;
        }
        if let Some(v) = m.get("trimmer").filter(|v| !v.is_null()) {
            p.trimmer = boolean(v).ok_or("trimmer must be true or false")?;
        }
        if let Some(v) = m.get("color_change").filter(|v| !v.is_null()) {
            p.color_change = match v.as_str().map(|s| s.trim().to_ascii_lowercase()).as_deref() {
                Some("stop") => kasnak_core::ColorChangeMode::Stop,
                Some("needle_change" | "needle" | "automatic") => kasnak_core::ColorChangeMode::NeedleChange,
                _ => return Err("color_change must be stop or needle_change".into()),
            };
        }
        if let Some(v) = m.get("trim_mode").filter(|v| !v.is_null()) {
            p.trim_mode = match v.as_str().map(|s| s.trim().to_ascii_lowercase()).as_deref() {
                Some("command") => kasnak_core::TrimMode::Command,
                Some("none") => kasnak_core::TrimMode::None,
                Some("jumps") => {
                    let count = match m.get("trim_jumps").filter(|v| !v.is_null()) {
                        Some(c) => {
                            coerce("trim_jumps", PKind::I(1, 9), c, notes)?.as_i64().unwrap_or(3) as u8
                        }
                        None => 3,
                    };
                    kasnak_core::TrimMode::Jumps { count }
                }
                _ => return Err("trim_mode must be command, jumps or none".into()),
            };
        }
        let mut num = |k: &str, lo: f64, hi: f64, slot: &mut f64| -> Result<(), String> {
            if let Some(v) = m.get(k).filter(|v| !v.is_null()) {
                *slot = coerce(k, PKind::F(lo, hi), v, notes)?.as_f64().unwrap_or(*slot);
            }
            Ok(())
        };
        num("max_stitch", 1.0, 50.0, &mut p.max_stitch)?;
        let max_min = p.max_stitch / 4.0;
        num("min_stitch", 0.0, max_min, &mut p.min_stitch)?;
        num("max_jump", 1.0, 1000.0, &mut p.max_jump)?;
        num("trim_threshold", 0.1, 1000.0, &mut p.trim_threshold)?;
        if let Some(v) = m.get("hoops").filter(|v| !v.is_null()) {
            p.hoops = machine_hoops(v)?;
        }
        if p.hoops.is_empty() {
            return Err("a machine needs at least one hoop (hoops: [{name, width, height, shape}])".into());
        }
        if let Some(n) = text("notes", 1000)? {
            p.notes = n;
        }
        p.id = user_id(m.get("id"))?;
        let (safe, adjusted) = kasnak_engine::sanitize_machine(&p);
        if !adjusted.is_empty() {
            notes.push(format!("adjusted to safe values: {}", adjusted.join(", ")));
        }
        // The same machine again (no explicit id) keeps the existing id.
        if m.get("id").is_none()
            && let Some(c) = &settings.custom_machine
            && (kasnak_core::MachineProfile { id: c.id.clone(), ..safe.clone() }) == *c
        {
            return Ok(c.clone());
        }
        Ok(safe)
    }

    pub(crate) fn set_design_settings(&mut self, args: &Map<String, Value>) -> Outcome {
        let before = self.design().clone();
        let mut settings = before.settings.clone();
        let mut meta = before.meta.clone();
        let mut changes = Vec::new();
        let mut notes = Vec::new();
        let given = |k: &str| args.get(k).is_some();

        // ----- design info
        if let Some(name) = opt_str(args, "name")? {
            let name = truncate(&name, 200);
            if name != meta.name {
                changes.push(format!("Design name '{}' → '{name}'", meta.name));
                meta.name = name;
            }
        }
        for (key, field) in [("author", &mut meta.author), ("notes", &mut meta.notes)] {
            match args.get(key) {
                None => {}
                Some(Value::Null) | Some(Value::String(_)) => {
                    let s = truncate(args.get(key).and_then(Value::as_str).unwrap_or("").trim(), 2000);
                    if &s != field {
                        changes.push(format!("Design {key} changed"));
                        *field = s;
                    }
                }
                Some(_) => return Err(format!("{key} must be a string")),
            }
        }

        // ----- custom machine (OU-03): copied into the design and selected
        match args.get("custom_machine") {
            None => {}
            Some(Value::Null) => {
                if let Some(m) = settings.custom_machine.take() {
                    if settings.machine == m.id {
                        settings.machine = DesignSettings::default().machine;
                        notes.push(format!(
                            "the custom machine was selected; machine is now {}",
                            settings.machine
                        ));
                        if !hoop_available(&settings) {
                            settings.hoop = None;
                        }
                    }
                    changes.push(format!("Custom machine '{} {}' removed from the design", m.brand, m.model));
                }
            }
            Some(Value::Object(m)) => {
                let machine = self.custom_machine_arg(&settings, m, &mut notes)?;
                if settings.custom_machine.as_ref() != Some(&machine) || settings.machine != machine.id {
                    changes.push(format!(
                        "Machine → custom '{} {}' ({} needle{}, {}, max stitch {} mm)",
                        machine.brand,
                        machine.model,
                        machine.needles,
                        if machine.needles == 1 { "" } else { "s" },
                        machine.formats.join("/"),
                        fmt_num(machine.max_stitch)
                    ));
                    settings.machine = machine.id.clone();
                    settings.custom_machine = Some(machine);
                    if !given("hoop") && (settings.hoop.is_none() || !hoop_available(&settings)) {
                        settings.hoop = fitting_hoop(&settings, &self.design_box());
                        notes.push(format!(
                            "hoop set to {} (the smallest of the machine's hoops the design fits in)",
                            settings.hoop.as_deref().unwrap_or("none")
                        ));
                    }
                }
            }
            Some(_) => {
                return Err(
                    "custom_machine must be {brand, model, based_on, formats, needles, …} or null".into()
                );
            }
        }

        // ----- machine (a selected custom hoop survives a machine change)
        let mut machines = Engine::machines();
        machines.extend(settings.custom_machine.clone());
        if let Some(m) = opt_str(args, "machine")? {
            // By id, "brand model", or a model name only one brand has (MA-01).
            let by_model: Vec<_> = machines.iter().filter(|p| p.model.eq_ignore_ascii_case(&m)).collect();
            let found = machines
                .iter()
                .find(|p| {
                    p.id.eq_ignore_ascii_case(&m) || format!("{} {}", p.brand, p.model).trim().eq_ignore_ascii_case(&m)
                })
                .or(if by_model.len() == 1 { Some(by_model[0]) } else { None })
                .ok_or_else(|| {
                    let q = m.to_lowercase();
                    let like: Vec<String> = machines
                        .iter()
                        .filter(|p| {
                            let text = format!("{} {} {}", p.brand, p.model, p.id).to_lowercase();
                            q.split_whitespace().any(|w| text.contains(w))
                        })
                        .take(10)
                        .map(|p| format!("{} ({} {})", p.id, p.brand, p.model))
                        .collect();
                    let like = if like.is_empty() { String::new() } else { format!(" Similar: {}.", like.join(", ")) };
                    format!(
                        "unknown machine '{m}'.{like} list_catalog machines with brand or search lists the models. A machine of your own: custom_machine {{brand, model, based_on, …}}"
                    )
                })?;
            if found.id != settings.machine {
                changes.push(format!("Machine {} → {}", settings.machine, found.id));
                settings.machine = found.id.clone();
                let custom_selected =
                    settings.custom_hoop.as_ref().is_some_and(|c| settings.hoop.as_ref() == Some(&c.id));
                let hoop_ok = custom_selected
                    || settings.hoop.as_ref().is_none_or(|h| found.hoops.iter().any(|x| &x.id == h));
                if !hoop_ok && !given("hoop") && !given("custom_hoop") {
                    notes.push("the previous hoop does not exist on this machine; hoop cleared".to_string());
                    settings.hoop = None;
                }
            }
        }

        // ----- custom hoop (HO-03): copied into the design and selected
        match args.get("custom_hoop") {
            None => {}
            Some(Value::Null) => {
                if let Some(c) = settings.custom_hoop.take() {
                    if settings.hoop.as_ref() == Some(&c.id) {
                        settings.hoop = None;
                        notes.push("the custom hoop was selected; no hoop is selected now".to_string());
                    }
                    changes.push(format!("Custom hoop '{}' removed from the design", c.name));
                }
            }
            Some(Value::Object(m)) => {
                let size = |k: &str| -> Result<f64, String> {
                    let v = m.get(k).and_then(number).ok_or_else(|| {
                        format!("custom_hoop needs {k} in mm ({}–{})", HOOP_RANGE.0, HOOP_RANGE.1)
                    })?;
                    if !(HOOP_RANGE.0..=HOOP_RANGE.1).contains(&v) {
                        return Err(format!(
                            "custom_hoop {k} {} mm is outside {}–{} mm",
                            fmt_num(v),
                            HOOP_RANGE.0,
                            HOOP_RANGE.1
                        ));
                    }
                    Ok((v * 100.0).round() / 100.0)
                };
                let (w, h) = (size("width")?, size("height")?);
                let shape =
                    match m.get("shape").and_then(Value::as_str).map(|s| s.trim().to_ascii_lowercase()) {
                        None => HoopShape::Rect,
                        Some(s) if matches!(s.as_str(), "rect" | "rectangle" | "square" | "rectangular") => {
                            HoopShape::Rect
                        }
                        Some(s)
                            if matches!(s.as_str(), "oval" | "round" | "circle" | "ellipse" | "circular") =>
                        {
                            HoopShape::Oval
                        }
                        Some(s) => return Err(format!("custom_hoop shape must be rect or oval (got {s})")),
                    };
                let name = match m.get("name") {
                    Some(Value::String(s)) if !s.trim().is_empty() => truncate(s.trim(), 60),
                    None | Some(Value::Null) => format!("My hoop {} × {}", fmt_num(w), fmt_num(h)),
                    Some(_) => return Err("custom_hoop name must be a non-empty string".into()),
                };
                let id = user_id(m.get("id"))?;
                let hoop = Hoop { shape, ..Hoop::new(&id, &name, w, h) };
                // The same hoop again (any id) changes nothing but its selection.
                let same = settings.custom_hoop.as_ref().filter(|c| {
                    c.name == hoop.name
                        && c.width == hoop.width
                        && c.height == hoop.height
                        && c.shape == hoop.shape
                });
                let hoop = match (same, m.get("id")) {
                    (Some(c), None) => c.clone(),
                    _ => hoop,
                };
                let was = (settings.custom_hoop.clone(), settings.hoop.clone());
                settings.custom_hoop = Some(hoop.clone());
                if !given("hoop") {
                    settings.hoop = Some(hoop.id.clone());
                }
                if was != (settings.custom_hoop.clone(), settings.hoop.clone()) {
                    changes.push(format!("Hoop → custom {}", hoop_text(&hoop)));
                }
            }
            Some(_) => return Err("custom_hoop must be {name, width, height, shape} or null".into()),
        }

        // ----- hoop: a machine hoop or the custom hoop (id or name); null = none
        if given("hoop") {
            let hoop = match opt_str(args, "hoop")? {
                None => None,
                Some(h) => Some(find_hoop(&settings, &h)?),
            };
            let id = hoop.as_ref().map(|h| h.id.clone());
            if id != settings.hoop {
                let old = crate::summary::current_hoop(&settings)
                    .map(|h| hoop_text(&h))
                    .or(settings.hoop.clone())
                    .unwrap_or_else(|| "none".into());
                changes.push(format!(
                    "Hoop {old} → {}",
                    hoop.as_ref().map(hoop_text).unwrap_or_else(|| "none".into())
                ));
                settings.hoop = id;
            }
        }

        // ----- custom fabric (EF-18): copied into the design and selected
        match args.get("custom_fabric") {
            None => {}
            Some(Value::Null) => {
                if let Some(f) = settings.custom_fabric.take() {
                    if settings.fabric == f.id {
                        settings.fabric = DesignSettings::default().fabric;
                        notes.push(format!(
                            "the custom fabric was selected; fabric is now {}",
                            settings.fabric
                        ));
                    }
                    changes.push(format!("Custom fabric '{}' removed from the design", f.name));
                }
            }
            Some(Value::Object(m)) => {
                let fabric = self.custom_fabric_arg(&settings, m, &mut notes)?;
                if settings.custom_fabric.as_ref() != Some(&fabric) || settings.fabric != fabric.id {
                    changes.push(format!(
                        "Fabric → custom '{}' (density ×{}, pull compensation +{} mm, {} underlay)",
                        fabric.name,
                        fmt_num(fabric.spacing_factor),
                        fmt_num(fabric.pull_comp_add),
                        serde_json::to_value(fabric.underlay)
                            .ok()
                            .and_then(|v| v.as_str().map(String::from))
                            .unwrap_or_default()
                    ));
                    settings.fabric = fabric.id.clone();
                    settings.custom_fabric = Some(fabric);
                }
            }
            Some(_) => {
                return Err("custom_fabric must be {name, based_on, spacing_factor, pull_comp_add, underlay, notes} or null".into());
            }
        }

        // ----- fabric: a built-in profile or the custom fabric (id or name)
        if let Some(f) = opt_str(args, "fabric")? {
            let id = if let Some(c) = settings
                .custom_fabric
                .as_ref()
                .filter(|c| c.id.eq_ignore_ascii_case(&f) || c.name.eq_ignore_ascii_case(&f))
            {
                c.id.clone()
            } else {
                let fabrics = Engine::fabrics();
                fabrics
                    .iter()
                    .find(|p| p.id.eq_ignore_ascii_case(&f) || p.name.eq_ignore_ascii_case(&f))
                    .map(|p| p.id.clone())
                    .ok_or_else(|| {
                        let mut ids: Vec<String> = fabrics.iter().map(|p| p.id.clone()).collect();
                        if let Some(c) = &settings.custom_fabric {
                            ids.push(format!("{} (custom: {})", c.id, c.name));
                        }
                        format!(
                            "unknown fabric '{f}'. Available: {}. A fabric of your own: custom_fabric {{name, based_on, spacing_factor, pull_comp_add, underlay}}",
                            ids.join(", ")
                        )
                    })?
            };
            if id != settings.fabric {
                changes.push(format!("Fabric {} → {id}", settings.fabric));
                settings.fabric = id;
            }
        }

        // ----- fabric colour of the main colours (CO-08; colorways have their own)
        if let Some(v) = args.get("fabric_color") {
            let c = match v {
                Value::Null => None,
                v => Some(
                    v.as_str()
                        .and_then(crate::params::parse_hex_color)
                        .ok_or("fabric_color must be #rrggbb or null (the app's default)")?,
                ),
            };
            if c != settings.fabric_color {
                let show =
                    |c: Option<kasnak_core::Rgb>| c.map(|c| c.to_hex()).unwrap_or_else(|| "default".into());
                changes.push(format!("Fabric colour {} → {}", show(settings.fabric_color), show(c)));
                settings.fabric_color = c;
            }
        }

        // ----- thread chart, thresholds, travel length
        if given("thread_chart") {
            let chart = match opt_str(args, "thread_chart")? {
                None => None,
                Some(c) => {
                    // Built-in charts and the user's charts of this session (D-51).
                    let charts = self.engine.all_thread_charts();
                    let found = charts
                        .iter()
                        .find(|x| x.id.eq_ignore_ascii_case(&c))
                        .ok_or_else(|| self.unknown_chart(&c))?;
                    Some(found.id.clone())
                }
            };
            if chart != settings.thread_chart {
                changes.push(format!(
                    "Thread chart {} → {}",
                    settings.thread_chart.as_deref().unwrap_or("none"),
                    chart.as_deref().unwrap_or("none")
                ));
                settings.thread_chart = chart;
            }
        }
        if let Some(v) = args.get("travel_threshold").filter(|v| !v.is_null()) {
            let t = coerce("travel_threshold", PKind::F(0.0, 10.0), v, &mut notes)?.as_f64().unwrap_or(2.0);
            if (t - settings.travel_threshold).abs() > 1e-9 {
                changes.push(format!(
                    "Travel threshold {} → {} mm",
                    fmt_num(settings.travel_threshold),
                    fmt_num(t)
                ));
                settings.travel_threshold = t;
            }
        }
        if given("trim_threshold") {
            let t = match args.get("trim_threshold") {
                Some(Value::Null) | None => None,
                Some(v) => coerce("trim_threshold", PKind::F(0.5, 50.0), v, &mut notes)?.as_f64(),
            };
            if t != settings.trim_threshold {
                let show = |x: Option<f64>| {
                    x.map(|v| format!("{} mm", fmt_num(v))).unwrap_or("machine default".into())
                };
                changes.push(format!("Trim threshold {} → {}", show(settings.trim_threshold), show(t)));
                settings.trim_threshold = t;
            }
        }
        if let Some(v) = args.get("travel_length").filter(|v| !v.is_null()) {
            // SQ-07: longest stitch of hidden travel runs (the design panel offers 1–5 mm).
            let t = coerce("travel_length", PKind::F(1.0, 5.0), v, &mut notes)?.as_f64().unwrap_or(2.5);
            if (t - settings.travel_length).abs() > 1e-9 {
                changes.push(format!(
                    "Travel stitch length {} → {} mm",
                    fmt_num(settings.travel_length),
                    fmt_num(t)
                ));
                settings.travel_length = t;
            }
        }

        // ----- start / end point (SQ-11)
        for key in ["start", "end"] {
            if let Some(v) = args.get(key) {
                let a = anchor_arg(key, v)?;
                let slot = if key == "start" { &mut settings.start } else { &mut settings.end };
                if *slot != a {
                    changes.push(format!("Design {} point {} → {}", key, anchor_text(slot), anchor_text(&a)));
                    *slot = a;
                }
            }
        }

        // ----- basting, multi-hooping settings, lace mode (waves K5: D-58, D-60)
        self.k5_settings(args, &mut settings, &mut changes, &mut notes)?;

        // ----- update to current defaults (D-48, D-53): the version, plus every value the user
        // never changed moves to the new defaults (`Design::defaults_upgrade_commands`; edited
        // values are kept).
        let update = match args.get("update_defaults").filter(|v| !v.is_null()) {
            None => false,
            Some(v) => boolean(v).ok_or("update_defaults must be true or false")?,
        };
        let mut upgrade: Vec<Command> = Vec::new();
        if update && before.settings.defaults_version < DEFAULTS_VERSION {
            for cmd in before.defaults_upgrade_commands() {
                match cmd {
                    Command::Batch { commands, .. } => upgrade.extend(commands),
                    other => upgrade.push(other),
                }
            }
            // The settings of this call (incl. any other changes) replace the upgrade's own.
            upgrade.retain(|c| !matches!(c, Command::SetSettings { .. }));
            let moved = upgrade.iter().filter(|c| matches!(c, Command::UpdateObject { .. })).count();
            changes.push(format!(
                "Stitch defaults updated v{} → v{DEFAULTS_VERSION}: {moved} object{} with untouched values moved to the current defaults (edited values kept)",
                before.settings.defaults_version,
                if moved == 1 { "" } else { "s" }
            ));
            settings.defaults_version = DEFAULTS_VERSION;
        } else if update {
            notes.push(format!("the design already uses the current stitch defaults (v{DEFAULTS_VERSION})"));
        }

        let mut cmds = Vec::new();
        if meta != before.meta {
            cmds.push(Command::SetMeta { meta: meta.clone() });
        }
        let upgraded =
            !upgrade.is_empty() || (update && settings.defaults_version != before.settings.defaults_version);
        cmds.extend(upgrade);
        if settings != before.settings {
            cmds.push(Command::SetSettings { settings: settings.clone() });
        }
        if cmds.is_empty() {
            return Ok((
                json!({"ok": true, "message": "nothing changed", "settings": settings, "notes": notes}),
                None,
            ));
        }
        let changed = changes.clone();
        if upgraded {
            let label = match changes.len() {
                1 => "Update to current defaults".to_string(),
                n => format!(
                    "Update to current defaults (+{} more setting{})",
                    n - 1,
                    if n == 2 { "" } else { "s" }
                ),
            };
            self.commit_labeled(cmds, changes, label)?;
        } else {
            self.commit(cmds, changes)?;
        }
        Ok((
            json!({"ok": true, "changed": changed, "name": meta.name, "settings": settings, "notes": notes}),
            None,
        ))
    }

    /// `basting` (off / first / before_first_stop), `basting_margin` (1–30 mm, as the hooping
    /// panel), `hooping` {overlap 0–10, prefer_edges, registration_marks, baste_each} and `lace`.
    fn k5_settings(
        &self,
        args: &Map<String, Value>,
        settings: &mut DesignSettings,
        changes: &mut Vec<String>,
        notes: &mut Vec<String>,
    ) -> Result<(), String> {
        let basting_name = |b: Basting| match b {
            Basting::Off => "off",
            Basting::First => "first",
            Basting::BeforeFirstStop => "before_first_stop",
        };
        if let Some(v) = args.get("basting") {
            let b = match v {
                Value::Null | Value::Bool(false) => Basting::Off,
                Value::Bool(true) => Basting::First,
                Value::String(s) => match s.trim().to_ascii_lowercase().replace([' ', '-'], "_").as_str() {
                    "off" | "none" | "no" => Basting::Off,
                    "first" | "on" | "own_block" => Basting::First,
                    "before_first_stop" | "before_stop" | "stop" => Basting::BeforeFirstStop,
                    other => {
                        return Err(format!("basting must be off, first or before_first_stop (got {other})"));
                    }
                },
                _ => return Err("basting must be off, first or before_first_stop".into()),
            };
            if b != settings.basting {
                changes.push(format!("Basting {} → {}", basting_name(settings.basting), basting_name(b)));
                settings.basting = b;
            }
        }
        if let Some(v) = args.get("basting_margin").filter(|v| !v.is_null()) {
            let m = coerce("basting_margin", PKind::F(1.0, 30.0), v, notes)?.as_f64().unwrap_or(5.0);
            if (m - settings.basting_margin).abs() > 1e-9 {
                changes.push(format!(
                    "Basting distance {} → {} mm",
                    fmt_num(settings.basting_margin),
                    fmt_num(m)
                ));
                settings.basting_margin = m;
            }
        }
        match args.get("hooping") {
            None | Some(Value::Null) => {}
            Some(Value::Object(m)) => {
                let mut h = settings.hooping.clone();
                for (k, v) in m {
                    match k.as_str() {
                        "overlap" => {
                            h.overlap = coerce("hooping.overlap", PKind::F(0.0, 10.0), v, notes)?
                                .as_f64()
                                .unwrap_or(h.overlap)
                        }
                        "prefer_edges" => {
                            h.prefer_edges = boolean(v).ok_or("prefer_edges must be true or false")?
                        }
                        "registration_marks" => {
                            h.registration_marks =
                                boolean(v).ok_or("registration_marks must be true or false")?
                        }
                        "baste_each" => {
                            h.baste_each = boolean(v).ok_or("baste_each must be true or false")?
                        }
                        other => {
                            return Err(format!(
                                "unknown hooping setting {other}; use overlap, prefer_edges, registration_marks, baste_each"
                            ));
                        }
                    }
                }
                if h != settings.hooping {
                    changes.push(format!(
                        "Hooping settings: overlap {} mm, {}, marks {}, baste each {}",
                        fmt_num(h.overlap),
                        if h.prefer_edges { "split at edges" } else { "split anywhere" },
                        if h.registration_marks { "on" } else { "off" },
                        if h.baste_each { "on" } else { "off" }
                    ));
                    settings.hooping = h;
                }
            }
            Some(_) => {
                return Err("hooping must be {overlap, prefer_edges, registration_marks, baste_each}".into());
            }
        }
        if let Some(v) = args.get("lace").filter(|v| !v.is_null()) {
            let on = boolean(v).ok_or("lace must be true or false")?;
            if on != settings.lace {
                changes.push(format!("Free-standing lace {}", if on { "on" } else { "off" }));
                settings.lace = on;
                if on {
                    notes.push(
                        "lace mode: validation now checks that all stitching holds together; give new areas the \
                         lattice stitch (set_stitch_type type lattice)"
                            .into(),
                    );
                }
            }
        }
        if let Some(v) = args.get("sew_as_listed").filter(|v| !v.is_null()) {
            let on = boolean(v).ok_or("sew_as_listed must be true or false")?;
            if on == settings.groups_colors() {
                changes.push(
                    if on { "Sew exactly as listed" } else { "Group thread colours where layering allows" }
                        .into(),
                );
                settings.sew_as_listed = Some(on);
            }
        }
        Ok(())
    }

    /// A custom fabric profile from `{name, based_on, spacing_factor, pull_comp_add, underlay,
    /// notes, id}`: unspecified values come from `based_on` (default: the current fabric).
    fn custom_fabric_arg(
        &self,
        settings: &DesignSettings,
        m: &Map<String, Value>,
        notes: &mut Vec<String>,
    ) -> Result<FabricProfile, String> {
        let builtin = Engine::fabrics();
        let current_custom = settings.custom_fabric.as_ref().filter(|f| f.id == settings.fabric);
        let base: FabricProfile = match m.get("based_on").and_then(Value::as_str).map(str::trim) {
            Some(b) if !b.is_empty() => builtin
                .iter()
                .find(|f| f.id.eq_ignore_ascii_case(b) || f.name.eq_ignore_ascii_case(b))
                .cloned()
                .or_else(|| settings.custom_fabric.clone().filter(|c| c.id.eq_ignore_ascii_case(b)))
                .ok_or_else(|| {
                    let ids: Vec<&str> = builtin.iter().map(|f| f.id.as_str()).collect();
                    format!("unknown based_on fabric '{b}'. Available: {}", ids.join(", "))
                })?,
            _ => current_custom
                .cloned()
                .or_else(|| builtin.iter().find(|f| f.id == settings.fabric).cloned())
                .unwrap_or_else(|| builtin[0].clone()),
        };
        let mut f = base.clone();
        f.id = user_id(m.get("id"))?;
        f.name = match m.get("name") {
            Some(Value::String(s)) if !s.trim().is_empty() => truncate(s.trim(), 60),
            None | Some(Value::Null) => format!("My {}", base.name),
            Some(_) => return Err("custom_fabric name must be a non-empty string".into()),
        };
        if let Some(v) = m.get("spacing_factor").or_else(|| m.get("density_factor")).filter(|v| !v.is_null())
        {
            f.spacing_factor =
                coerce("spacing_factor", PKind::F(0.7, 1.6), v, notes)?.as_f64().unwrap_or(f.spacing_factor);
        }
        if let Some(v) = m.get("pull_comp_add").or_else(|| m.get("pull_comp")).filter(|v| !v.is_null()) {
            f.pull_comp_add =
                coerce("pull_comp_add", PKind::F(0.0, 0.6), v, notes)?.as_f64().unwrap_or(f.pull_comp_add);
        }
        if let Some(v) = m.get("underlay").filter(|v| !v.is_null()) {
            f.underlay = match v.as_str().map(|s| s.trim().to_ascii_lowercase()).as_deref() {
                Some("light") => UnderlayStrength::Light,
                Some("standard" | "normal" | "medium") => UnderlayStrength::Standard,
                Some("strong" | "heavy") => UnderlayStrength::Strong,
                _ => return Err("custom_fabric underlay must be light, standard or strong".into()),
            };
        }
        match m.get("notes") {
            None | Some(Value::Null) => {}
            Some(Value::String(s)) => f.notes = truncate(s.trim(), 1000),
            Some(_) => return Err("custom_fabric notes must be a string".into()),
        }
        // The same fabric again (no explicit id) keeps the existing id.
        if m.get("id").is_none()
            && let Some(c) = &settings.custom_fabric
            && c.name == f.name
            && c.spacing_factor == f.spacing_factor
            && c.pull_comp_add == f.pull_comp_add
            && c.underlay == f.underlay
            && c.notes == f.notes
        {
            f.id = c.id.clone();
        }
        Ok(f)
    }
}
