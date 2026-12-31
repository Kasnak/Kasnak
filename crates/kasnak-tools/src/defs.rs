//! Tool definitions: names, titles, descriptions, JSON schemas and MCP hints.
//!
//! Schemas use the subset every target accepts (MCP, OpenAI, Anthropic, Gemini): `type`,
//! `description`, `properties`, `required`, `items`, `enum`, `minimum`/`maximum` and
//! `nullable` (OpenAPI; ignored where unknown). Every object schema has `properties`.

use crate::ToolDef;
use crate::ToolOptions;
use serde_json::{Map, Value, json};

/// Tool names that never change the document.
pub(crate) fn is_read_only(name: &str, options: &ToolOptions) -> bool {
    match name {
        "list_objects" | "get_object" | "get_design" | "get_stats" | "run_validation" | "list_catalog"
        | "render_preview" | "review_design" | "measure_stitching" | "get_cuts" | "list_comments" => true,
        "export_design" => !files_enabled(options),
        _ => false,
    }
}

/// Tools that change the design take `terse` (wave Z); file writers do not.
pub(crate) fn takes_terse(name: &str, options: &ToolOptions) -> bool {
    !is_read_only(name, options) && !matches!(name, "export_design" | "save_design")
}

/// Other names the tools accept for an argument: (tool or "*", alias, argument).
const ALIASES: &[(&str, &str, &str)] = &[
    ("*", "id", "ids"),
    ("*", "object_ids", "ids"),
    ("*", "operation", "op"),
    ("set_stitch_type", "copy_from", "from"),
    ("set_stitch_type", "like", "from"),
    ("set_stitch_type", "stitch_type", "type"),
    ("transform", "centre", "center"),
    ("add_text", "angle", "angle_deg"),
    ("edit_palette", "index", "palette_index"),
    ("edit_links", "center", "centre"),
    ("edit_links", "sync_thread", "on"),
    ("shape_objects", "at", "point"),
];

/// Strict arguments (wave Z): refuse an argument the tool does not take (a misspelt `widht_mm`
/// must not be silently ignored), listing the arguments it takes. Unknown tools pass (the
/// dispatcher reports them).
pub(crate) fn check_args(tool: &str, args: &Map<String, Value>, options: &ToolOptions) -> Result<(), String> {
    // set_params also takes its parameters flat next to `ids`; it checks those keys itself.
    if tool == "set_params" && args.get("params").is_none_or(Value::is_null) {
        return Ok(());
    }
    let Some(def) = definitions(options).into_iter().find(|d| d.name == tool) else { return Ok(()) };
    let Some(props) = def.input_schema["properties"].as_object() else { return Ok(()) };
    let takes = |k: &str| {
        props.contains_key(k)
            || ALIASES.iter().any(|(t, a, c)| (*t == "*" || *t == tool) && *a == k && props.contains_key(*c))
    };
    let unknown: Vec<&str> = args.keys().map(String::as_str).filter(|k| !takes(k)).collect();
    if unknown.is_empty() {
        return Ok(());
    }
    let known: Vec<&str> = props.keys().map(String::as_str).collect();
    Err(format!(
        "{tool} does not take {}; it takes: {}",
        unknown.iter().map(|k| format!("`{k}`")).collect::<Vec<_>>().join(", "),
        if known.is_empty() { "no arguments".to_string() } else { known.join(", ") }
    ))
}

/// File tools are offered only on native targets and when enabled.
pub(crate) fn files_enabled(options: &ToolOptions) -> bool {
    options.files && cfg!(not(target_arch = "wasm32"))
}

fn ids_schema() -> Value {
    json!({"type": "array", "items": {"type": "string"},
        "description": "Object ids (short ids from list_objects, full ids, exact names or sewing positions). Omit to use the current selection."})
}

/// Partial stitch / text / object parameters (the full list; `set_params`).
pub(crate) fn params_schema() -> Value {
    let num = |d: &str| json!({"type": "number", "description": d});
    let int = |d: &str| json!({"type": "integer", "description": d});
    let flag = |d: &str| json!({"type": "boolean", "description": d});
    let lock_styles = json!(["run_back", "back_and_forth", "triangle", "none"]);
    // Split into parts: one json! literal this big exceeds the macro recursion limit.
    let mut props = Map::new();
    for part in [
        json!({
            "length": num("run stitch length mm (1.0–6.0, default 2.0)"),
            "repeats": int("run: 1 = single, 3 = bean/triple run; stipple / ripple / motif_run / motif_fill 1 or 3; cross: each arm 1 or 2 times"),
            "passes": int("run: sew the whole line this many times (1–9; open lines go back and forth)"),
            "style": {"type": "string", "enum": ["plain", "back", "stem", "blanket", "alternating", "handmade"], "description": "run line look: back = backstitch, stem = rope-like band, blanket = comb teeth (appliqué edge), alternating = single/triple, handmade = irregular"},
            "stem_width": num("stem style band width mm (0.5–4, default 1.2)"),
            "tooth_length": num("blanket style tooth length mm (0.5–12, default 2.5)"),
            "tooth_spacing": num("blanket style distance between teeth mm (0.5–12, default 2.5)"),
            "flip": flag("blanket style: teeth on the other side; motif_run: motifs mirrored across the line"),
            "every": int("alternating style: every n-th stitch is tripled (2–6, default 2)"),
            "randomness": num("handmade style irregularity 0–1 (default 0.5)"),
            "spacing": num("density in mm, measured between needle points on the same satin rail / fill rows sewn in the same direction, so neighbouring stitches or rows are half this apart (satin 0.25–0.8, above 1 = open zigzag up to 5; fill/contour 0.25–1.0; default 0.4; stipple 1–15 line distance; open_fill 0.8–15 row distance; tartan 0.4–3 per layer, default 0.8; ripple 1–15 row distance, default 3; motif_run: gap between motifs 0–50; motif_fill: sets spacing_x and spacing_y). Smaller = denser"),
            "auto_spacing": flag("satin: spacing follows the column width (wide denser, narrow more open; `spacing` = value at 2.5 mm). Default on for new satins"),
            "pull_comp": num("pull compensation mm (0–1.0, default 0.2)"),
            "pull_comp_percent": num("satin extra pull compensation as a fraction of width (0–0.5)"),
            "pull_comp_sides": {"type": "array", "items": {"type": "number"}, "nullable": true, "description": "satin per-side pull compensation [side A, side B] mm (0–1); null = both sides use pull_comp"},
            "push_comp": {"type": "number", "nullable": true, "description": "satin push compensation (shortens column ends) mm 0–1; null = automatic (default for new satins)"},
            "short_stitches": flag("satin: shorten inner stitches on tight curves"),
            "split_width": num("satin wider than this (mm, 5–12, default 7) becomes split satin"),
            "width": num("satin column width for open lines and centre-line loops, mm (0.8–12, default 3)"),
            "centre_line": flag("satin on a closed shape: true = sew the outline as a satin border loop of `width`; false (default) = fill the shape with satin columns"),
            "angle_deg": {"type": "number", "nullable": true, "description": "degrees, 0 = horizontal, positive = clockwise. fill / open_fill / motif_fill: row angle (default 45). tartan: warp row angle (default 0; weft at +90). satin: null = automatic (default; stitches turn with the shape), a number = fixed angle, all stitches parallel (0 = horizontal, 90 = vertical; 0–180). text: glyph stitch angle (null = automatic)"},
            "corner": {"type": "string", "enum": ["fan", "mitre", "cap", "overlap"], "description": "satin border / line corners"},
            "layers": int("satin raised layers (1–5, default 1)"),
            "along": flag("satin: rows run along the column instead of across"),
            "keep_long": flag("satin: keep stitches longer than the machine maximum (the machine splits them)"),
            "rough_edge": {"type": "object", "nullable": true, "description": "fill / satin fluffy edge; null = clean, {} = on with defaults",
                "properties": {
                    "amount": num("depth mm (0.2–10, default 1.5)"),
                    "randomness": num("0 = regular saw-tooth, 1 = random (default 0.7)"),
                    "sides": {"type": "string", "enum": ["both", "a", "b"], "description": "satin side A / B, fill row starts (a) / ends (b)"}
                }},
            "density_profile": {"type": "array", "nullable": true, "items": {"type": "array", "items": {"type": "number"}},
                "description": "fill / satin gradient density: 2–8 stops [at 0–1 along the stitching, spacing factor 0.5–4], e.g. fade out [[0,1],[1,3]], fade in [[0,3],[1,1]], light middle [[0,1],[0.5,2.5],[1,1]]; null = even"},
            "lanes": {"type": "array", "items": {"type": "object", "properties": {"thread": {"type": "integer", "description": "palette index"}, "fraction": num("share of the column width (normalised)")}},
                "description": "satin multicolour lanes: 2–4 lanes across the column from side A to side B, each sewn as satin in its own thread (one colour block per thread; underlay under the whole column); [] = one colour"}
        }),
        json!({
            "stitch_length": num("fill (2.0–7.0, default 4.0), contour (1.0–6.0), stipple (1–5, default 2), open_fill (1–12, default 3), tartan (1.5–7, default 3), ripple (1–6, default 2.5) stitch length mm"),
            "stagger": int("fill stagger pattern rows (2–5, default 4)"),
            "min_segment": num("fill: drop row segments shorter than this, mm (0.2–2.0)"),
            "travel_inset": num("fill: travel run inset from the outline, mm (0–2.0)"),
            "random_offset": num("fill random needle points 0–1 (0 = regular, hides needle-point lines)"),
            "spiral": flag("contour / ripple: connect rings into one spiral"),
            "inward": flag("contour: sew from the outline inward"),
            "tack_down_width": num("applique tack-down width mm (0.5–4.0)"),
            "cover_width": num("applique cover satin / blanket width mm (1.0–10.0)"),
            "cover_spacing": num("applique cover satin spacing mm (0.25–0.8)"),
            "stops": flag("applique: machine stops for placing/trimming fabric"),
            "cover": {"type": "string", "enum": ["satin", "blanket", "triple_run", "none"], "description": "applique finishing stitch (none = raw edge)"},
            "cut_line": flag("applique: start with a cutting line on the appliqué fabric, then a stop"),
            "cell": num("cross-stitch cell size mm (1–15, default 2.5)"),
            "coverage": num("cross-stitch: part of a cell inside the shape needed for a cross (0.1–1, default 0.5)"),
            "design_grid": flag("cross-stitch: align the grid to the design (neighbours share one grid)"),
            "pattern": {"type": "string", "enum": ["zigzag", "comb", "parallel", "grid", "coil", "concentric", "string", "lattice"], "description": "open fill pattern (grid = knockdown base, lattice = free-standing lace base)"},
            "trapunto": flag("open fill: travel along the outline so nothing shows through"),
            "sett": {"type": "array", "items": {"type": "object", "properties": {"width": num("stripe width mm (0.5–100)"), "thread": {"type": "integer", "description": "palette index"}}},
                "description": "tartan stripes in order (1–24), repeated across the shape as warp and weft; [] = one stripe in the object's thread"},
            "mirror": flag("tartan: mirror the sett (A B C → A B C B A, a symmetric tartan)"),
            "text": {"type": "string", "description": "text objects: the text (\\n = new line)"},
            "height_mm": num("text: capital letter height mm (2–300; below ~5 mm sews poorly)"),
            "letter_spacing": num("text: extra space between letters mm (-5–20)"),
            "line_spacing": num("text: line distance as a factor of the height (0.5–3)"),
            "weight": num("text: stroke weight, 1.0 = normal, >1 bolder (0.5–3.0)"),
            "align": {"type": "string", "enum": ["left", "center", "right"]},
            "glyph_stitch": {"type": "string", "enum": ["auto", "satin", "fill", "run", "outline"], "description": "text: how letters are stitched"},
            "underlay": {"type": "string", "enum": ["auto", "none"], "description": "underlay: auto (recommended) or none"}
        }),
        json!({
            "name": {"type": "string", "description": "object name"},
            "visible": flag("show / hide the object"),
            "locked": flag("lock / unlock the object (false unlocks a locked object; only when the user asks)"),
            "connector": {"type": "string", "enum": ["auto", "trim", "travel", "stop"], "description": "after this object: auto, always trim, always travel (no trim), or stop the machine"},
            "remove_overlaps": flag("cut away this object's stitching where objects sewn later cover it (on by default in designs from defaults v6, except gradient / blend shading; false keeps it whole)"),
            "skip_hidden_edge_run": flag("fills: no edge-run underlay around outlines that objects sewn later cover (fewer thread layers where shapes meet)"),
            "angle_lines": {"type": "array", "items": {"type": "array", "items": {"type": "number"}}, "description": "stitch-direction lines across a closed fill / satin / contour shape: [[x1, y1, x2, y2], …] in design mm, each from side to side (1 = fixed angle, 2+ = blended); [] clears"},
            "tie_in": flag("lock stitches when starting after a trim / colour change"),
            "tie_off": flag("lock stitches before a trim / colour change / end"),
            "lock_style": {"type": "string", "enum": lock_styles.clone(), "description": "tie-in shape (run_back = default)"},
            "lock_length": num("lock stitch length mm (0.3–2)"),
            "lock_count": int("number of lock stitches (1–8)"),
            "tie_off_style": {"type": "string", "enum": lock_styles, "nullable": true, "description": "tie-off shape; null = same as the tie-in"},
            "tie_off_length": {"type": "number", "nullable": true, "description": "tie-off stitch length mm (0.3–2); null = lock_length"},
            "tie_off_count": {"type": "integer", "nullable": true, "description": "tie-off stitch count (1–8); null = lock_count"}
        }),
        k45_params_part(),
    ] {
        if let Value::Object(m) = part {
            props.extend(m);
        }
    }
    json!({
        "type": "object",
        "description": "Partial parameters; only the keys valid for the object's stitch type (values are clamped to safe ranges). \
            run: length, repeats, passes, style (+ stem_width | tooth_length, tooth_spacing, flip | every | randomness). \
            satin: spacing, auto_spacing, pull_comp, pull_comp_percent, pull_comp_sides, push_comp, short_stitches, split_width, width, centre_line, angle_deg, corner, layers, along, keep_long, rough_edge, density_profile, lanes. \
            fill: angle_deg, spacing, stitch_length, stagger, pull_comp, min_segment, travel_inset, random_offset, rough_edge, density_profile. \
            tartan: sett, mirror, angle_deg (warp rows; weft at +90), spacing (each layer, 0.4–3, default 0.8), stitch_length (default 3). \
            contour: spacing, stitch_length, spiral, inward. ripple: spacing (row distance), stitch_length, spiral, repeats (1 or 3). applique: tack_down_width, cover_width, cover_spacing, stops, cover, cut_line. \
            stipple: spacing, stitch_length, repeats. cross: cell, repeats, coverage, design_grid. open_fill: pattern, angle_deg, spacing, stitch_length, trapunto. \
            motif_run: motif, size, spacing, flip, alternate, repeats. motif_fill: motif, size, spacing_x, spacing_y, row_offset, angle_deg, repeats. \
            fill extras: radial_centre, guide_curves, texture, stamps, split_lines. applique: fabric. \
            text objects also: text, height_mm, letter_spacing, line_spacing, weight, align, glyph_stitch, angle_deg (glyph angle), vertical, letter_order, placeholder, alternate_threads, border, shadow, glyph_overrides. \
            Every object: underlay, name, visible, locked, connector, remove_overlaps, skip_hidden_edge_run (fills), angle_lines, guide, envelope, pins, lock stitches (tie_in, tie_off, lock_style, lock_length, lock_count, tie_off_style, tie_off_length, tie_off_count).",
        "properties": props
    })
}

/// Waves K4 / K5 keys of `set_params` (D-54…D-61).
fn k45_params_part() -> Value {
    let num = |d: &str| json!({"type": "number", "description": d});
    let flag = |d: &str| json!({"type": "boolean", "description": d});
    let point = json!({"type": "array", "items": {"type": "number"}});
    let lines = |d: &str| json!({"type": "array", "items": {"type": "array", "items": {"type": "array", "items": {"type": "number"}}}, "description": d});
    let envelopes: Vec<&str> = crate::params_k45::envelope_presets().iter().map(|e| e.0).collect();
    let mut m = Map::new();
    for part in [
        json!({
            "motif": {"type": "string", "description": "motif_run / motif_fill: motif id, e.g. builtin:leaf, or a design motif (list_catalog motifs)"},
            "size": num("motif_run: motif length along the line mm; motif_fill: motif size mm (1–100, default 6)"),
            "spacing_x": num("motif_fill: distance between motifs along a row mm (0.5–200, default 8)"),
            "spacing_y": num("motif_fill: distance between rows mm (0.5–200, default 8)"),
            "row_offset": num("motif_fill: shift of every other row, fraction of spacing_x 0–1 (default 0.5)"),
            "alternate": flag("motif_run: mirror every other motif"),
            "radial_centre": {"type": "array", "items": {"type": "number"}, "nullable": true, "description": "fill: rows radiate from [x, y] (design mm); true = the shape's centre; null = off"},
            "guide_curves": lines("fill: 1–2 curves the rows follow, each [[x, y], …] design mm; [] clears"),
            "texture": {"type": "object", "nullable": true, "description": "fill: needle points form a repeating pattern; {} = diamond 8 mm; null = off", "properties": {
                "pattern": {"type": "string", "description": "pattern id, e.g. builtin:brick (list_catalog motifs: patterns)"},
                "scale": num("tile size mm (1–100)"),
                "angle_deg": num("tile angle")
            }},
            "stamps": lines("fill: closed outlines pressed into the fill, design mm; [] clears (shape_objects stamp uses objects)"),
            "split_lines": lines("fill: lines the needle points align to, design mm; [] clears"),
            "fabric": {"type": "object", "nullable": true, "description": "applique: fabric shown in previews and on worksheets; null = none", "properties": {
                "color": {"type": "string", "description": "#rrggbb"},
                "name": {"type": "string", "description": "e.g. red felt"}
            }}
        }),
        json!({
            "guide": flag("a guide: shown and printed, never stitched (false = stitched again)"),
            "envelope": {"type": "string", "nullable": true, "enum": envelopes, "description": "warp the object (lettering arcs and shapes); null removes it; custom curves {top, bottom}: 4 points each as 0–1 fractions of the box"},
            "pins": {"type": "array", "description": "machine functions after the stitch nearest to `at` (design mm); the full list, [] clears", "items": {"type": "object", "properties": {
                "at": point.clone(),
                "kind": {"type": "string", "enum": crate::params_k45::PIN_KINDS}
            }}},
            "vertical": flag("text: letters stacked top to bottom"),
            "letter_order": {"type": "string", "enum": crate::params_k45::LETTER_ORDERS, "description": "text: sewing order of the letters (centre_out for caps and stretchy fabric)"},
            "placeholder": {"type": "string", "nullable": true, "description": "text: roster column this text is a field for (e.g. name); null = plain text"},
            "alternate_threads": {"type": "array", "items": {"type": "integer"}, "description": "text: letters cycle through these palette threads; [] = off"},
            "border": {"type": "object", "nullable": true, "description": "text: border around the letters; {} = satin 1.5 mm, 1 mm away; null = none", "properties": {
                "stitch": {"type": "string", "enum": ["run", "bean", "satin"]},
                "width": num("satin width mm (0.5–10)"),
                "offset": num("distance from the letters mm (0–20)"),
                "thread": {"type": "integer", "nullable": true, "description": "palette index; null = the text's thread"}
            }},
            "shadow": {"type": "object", "nullable": true, "description": "text: drop shadow sewn first; {} = fill, 0.8 mm down right; null = none", "properties": {
                "offset": point.clone(),
                "stitch": {"type": "string", "enum": ["fill", "run"]},
                "thread": {"type": "integer", "nullable": true}
            }},
            "glyph_overrides": {"type": "array", "description": "text: per-letter changes merged by index (letters counted without line breaks); reset: true removes one; [] resets all", "items": {"type": "object", "properties": {
                "index": {"type": "integer"},
                "offset": point,
                "rotation_deg": num("extra turn, clockwise"),
                "scale": num("size factor 0.2–5"),
                "thread": {"type": "integer", "nullable": true},
                "reset": {"type": "boolean"}
            }}}
        }),
    ] {
        if let Value::Object(p) = part {
            m.extend(p);
        }
    }
    Value::Object(m)
}

/// Compact params schema for tools that take the same keys as `set_params`.
fn short_params_schema() -> Value {
    json!({
        "type": "object",
        "description": "Optional parameters for the new stitch type: any keys of set_params (e.g. spacing, width, angle_deg, style, pull_comp).",
        "properties": {
            "spacing": {"type": "number", "description": "density mm (smaller = denser)"},
            "width": {"type": "number", "description": "satin line width mm"},
            "angle_deg": {"type": "number", "nullable": true, "description": "stitch angle degrees (satin: null = automatic)"}
        }
    })
}

fn thread_props(props: &mut Map<String, Value>) {
    props.insert(
        "palette_index".into(),
        json!({"type": "integer", "description": "Thread: index into the design palette"}),
    );
    props.insert(
        "color".into(),
        json!({"type": "string", "description": "Thread: color as #rrggbb (an existing palette entry with this color is reused, otherwise one is added)"}),
    );
}

fn obj(properties: Value, required: &[&str]) -> Value {
    let mut v = json!({"type": "object", "properties": properties});
    if !required.is_empty() {
        v["required"] = json!(required);
    }
    v
}

fn with_thread(mut properties: Value) -> Value {
    if let Value::Object(m) = &mut properties {
        thread_props(m);
    }
    properties
}

struct Def {
    name: &'static str,
    title: &'static str,
    description: &'static str,
    schema: Value,
    destructive: bool,
}

fn def(name: &'static str, title: &'static str, description: &'static str, schema: Value) -> Def {
    Def { name, title, description, schema, destructive: false }
}

fn destructive(mut d: Def) -> Def {
    d.destructive = true;
    d
}

/// All tool definitions for `options`, in a stable order.
pub(crate) fn definitions(options: &ToolOptions) -> Vec<ToolDef> {
    let files = files_enabled(options);
    let mut defs = vec![
        def(
            "list_objects",
            "List objects",
            "List the design's objects in sewing order: id, name, stitch type with key parameters, thread, shape kind, bounds in mm, group; plus the groups. With `same`: \"select same\" — the visible, unlocked objects with the same thread, stitch type or a similar size (±15 %) as the `like` objects (default: the selection).",
            obj(
                json!({
                    "offset": {"type": "integer", "description": "first object (0-based), default 0"},
                    "limit": {"type": "integer", "description": "maximum objects, default 100"},
                    "same": {"type": "string", "enum": ["thread", "stitch", "size"], "description": "find objects like the `like` objects"},
                    "like": {"type": "array", "items": {"type": "string"}, "description": "reference objects for `same` (default: the selection)"}
                }),
                &[],
            ),
        ),
        def(
            "get_object",
            "Get object",
            "Full details of one object: shape, all stitch parameters, underlay, thread, transform and bounds.",
            obj(json!({"id": {"type": "string", "description": "object id"}}), &["id"]),
        ),
        def(
            "get_design",
            "Get design JSON",
            "The complete design as Kasnak JSON (settings, palette, objects with geometry), or one object with `id`. Use it with apply_command for edits no other tool covers.",
            obj(json!({"id": {"type": "string", "description": "only this object"}}), &[]),
        ),
        def(
            "set_stitch_type",
            "Set stitch type",
            "Change the stitch type of objects; parameters reset to the new type's defaults unless given in params (the same type keeps its parameters). Closed shapes: any type. Open lines: run types and satin / open_zigzag. Satin columns: satin. Text: run, satin, fill. Run styles (backstitch, stem, blanket, alternating, handmade) and open_zigzag / knockdown / lattice (lace base) are presets. motif_run (lines) and motif_fill (areas, satin columns) repeat a motif (params motif). tartan (closed shapes): woven stripes of several threads (params sett, mirror), one colour block per thread. ripple (closed shapes): light open running-stitch rows following the outline 3 mm apart, or one spiral (params spacing, spiral, repeats). Or `from`: copy another object's complete stitch settings (type, parameters, underlay, lock stitches, overlap removal, connector) — \"paste stitch settings\".",
            obj(
                json!({
                    "ids": ids_schema(),
                    "type": {"type": "string", "enum": [
                        "run", "bean", "satin", "fill", "contour", "applique", "stipple", "cross", "open_fill",
                        "knockdown", "backstitch", "stem", "blanket", "alternating", "handmade", "open_zigzag",
                        "lattice", "motif_run", "motif_fill", "tartan", "ripple"
                    ]},
                    "from": {"type": "string", "description": "copy the stitch settings of this object instead of giving a type"},
                    "params": short_params_schema()
                }),
                &[],
            ),
        ),
        def(
            "set_params",
            "Set stitch parameters",
            "Change some parameters of objects' current stitch type (and text properties and effects of text objects: font, border, shadow, vertical, letters …), plus object settings every object has: name, visible, locked, connector, remove_overlaps, skip_hidden_edge_run (fills), angle_lines, guide, envelope, pins, lock stitches, underlay. Only the given keys change; values are clamped to safe ranges. ids [\"all\"] = every object (e.g. show all / unlock all).",
            obj(json!({"ids": ids_schema(), "params": params_schema()}), &["params"]),
        ),
        def(
            "set_thread",
            "Set thread color",
            "Set the thread (color) of objects: give palette_index, or color as #rrggbb (reuses a palette entry with that color or adds one, named by `name`).",
            obj(
                with_thread(json!({
                    "ids": ids_schema(),
                    "name": {"type": "string", "description": "thread name for a new palette entry, e.g. 'Sky Blue'"}
                })),
                &[],
            ),
        ),
        def(
            "reorder",
            "Change sewing order",
            "Change the sewing order: `move` the objects `ids` one step later / earlier or to the start / end (blocks: true moves the whole colour blocks holding them); `order` with object ids (all of them = the new order; some = sew these in this order, starting where the earliest of them was); or `id` + `position` (1 = sewn first).",
            obj(
                json!({
                    "move": {"type": "string", "enum": ["forward", "backward", "start", "end"], "description": "forward = one step later, backward = one step earlier"},
                    "ids": ids_schema(),
                    "blocks": {"type": "boolean", "description": "with move: move the colour blocks (runs of the same thread) holding the objects"},
                    "order": {"type": "array", "items": {"type": "string"}, "description": "object ids in the order to sew them"},
                    "id": {"type": "string", "description": "object to move"},
                    "position": {"type": "integer", "description": "new sewing position of `id` (1 = first)"}
                }),
                &[],
            ),
        ),
        def(
            "add_text",
            "Add text",
            "Add a text object (lettering). Position x/y is the baseline anchor in mm (0,0 = hoop centre). Keep height_mm in the font's range (list_catalog fonts with font). params: effects at creation, e.g. {envelope: \"arch_up\", border: {}, placeholder: \"name\"}.",
            obj(
                with_thread(json!({
                    "text": {"type": "string", "description": "the text; \\n starts a new line"},
                    "height_mm": {"type": "number", "description": "capital letter height mm (default 10; at least ~5 for clean letters)"},
                    "x": {"type": "number", "description": "anchor x mm (default 0)"},
                    "y": {"type": "number", "description": "baseline y mm (default 0)"},
                    "font": {"type": "string", "description": "built-in font name (default kasnak-sans) or an installed font family (see list_catalog fonts)"},
                    "weight": {"type": "number", "description": "1.0 = normal, >1 bolder (0.5–3.0)"},
                    "letter_spacing": {"type": "number", "description": "extra letter spacing mm"},
                    "glyph_stitch": {"type": "string", "enum": ["auto", "satin", "fill", "run", "outline"]},
                    "angle_deg": {"type": "number", "nullable": true, "description": "stitch angle of the letters in degrees (0–180, 0 = horizontal, in each letter's frame); omit or null = automatic"},
                    "align": {"type": "string", "enum": ["left", "center", "right"]},
                    "baseline": {"type": "string", "enum": ["straight", "arc", "circle"]},
                    "radius": {"type": "number", "description": "arc/circle baseline radius mm"},
                    "params": {"type": "object", "description": "any set_params keys for the new text (vertical, letter_order, border, shadow, envelope, placeholder …)", "properties": {
                        "envelope": {"type": "string", "nullable": true},
                        "placeholder": {"type": "string", "nullable": true}
                    }},
                    "name": {"type": "string"}
                })),
                &["text"],
            ),
        ),
        def(
            "add_shape",
            "Add shape",
            "Add a shape object: rect (corner_radius for rounded corners), ellipse, ring (satin ring `band` mm wide), polygon (regular with `sides`, or custom `points`), star, or line (open; custom `points` for a polyline). Centred at x/y (mm, 0,0 = hoop centre). Default stitch: fill for closed shapes, run for lines, satin for rings.",
            obj(
                with_thread(json!({
                    "shape": {"type": "string", "enum": ["rect", "ellipse", "ring", "polygon", "star", "line"]},
                    "width": {"type": "number", "description": "width mm (default 30)"},
                    "height": {"type": "number", "description": "height mm (default = width)"},
                    "corner_radius": {"type": "number", "description": "rect: rounded corner radius mm"},
                    "band": {"type": "number", "description": "ring: band width mm (default 4)"},
                    "x": {"type": "number", "description": "centre x mm (default 0)"},
                    "y": {"type": "number", "description": "centre y mm (default 0)"},
                    "rotation_deg": {"type": "number", "description": "rotation, positive = clockwise"},
                    "sides": {"type": "integer", "description": "polygon sides (3–64, default 6)"},
                    "star_points": {"type": "integer", "description": "star points (3–50, default 5)"},
                    "inner_ratio": {"type": "number", "description": "star inner/outer radius ratio (0.1–0.95, default 0.5)"},
                    "points": {"type": "array", "items": {"type": "array", "items": {"type": "number"}},
                        "description": "custom vertices [[x, y], ...] in mm (polygon: closed, line: open polyline)"},
                    "stitch": {"type": "string", "enum": [
                        "fill", "satin", "run", "bean", "backstitch", "stem", "blanket", "handmade", "open_zigzag",
                        "contour", "applique", "stipple", "cross", "open_fill", "lattice", "motif_run", "motif_fill", "tartan", "ripple"
                    ]},
                    "params": short_params_schema(),
                    "name": {"type": "string"}
                })),
                &["shape"],
            ),
        ),
        def(
            "transform",
            "Move / scale / rotate / copy",
            "Move, scale, rotate or mirror objects about each object's centre (pivot 'each', default), the centre of all of them (pivot 'group') or pivot_point. Rotation positive = clockwise. mirror_line mirrors across any line. copies: n makes n copies instead (the k-th moved k times: duplicate, step and repeat, circular arrays with rotate_deg + pivot_point; groups are copied; no offset = 3 mm like Duplicate). match width/height/size scales them to the reference object's box. center: true centres them in the hoop afterwards (with rotate_deg 90 + pivot group = rotate to fit).",
            obj(
                json!({
                    "ids": ids_schema(),
                    "dx": {"type": "number", "description": "move right mm"},
                    "dy": {"type": "number", "description": "move down mm"},
                    "scale": {"type": "number", "description": "uniform scale factor (1.2 = 20% bigger)"},
                    "scale_x": {"type": "number"},
                    "scale_y": {"type": "number"},
                    "rotate_deg": {"type": "number"},
                    "mirror": {"type": "string", "enum": ["horizontal", "vertical"]},
                    "mirror_line": {"type": "array", "items": {"type": "number"}, "description": "mirror across the line [x1, y1, x2, y2] (mm)"},
                    "pivot": {"type": "string", "enum": ["each", "group"]},
                    "pivot_point": {"type": "array", "items": {"type": "number"}, "description": "[x, y] mm to scale / rotate about"},
                    "copies": {"type": "integer", "description": "make this many transformed copies (1–200) instead of changing the objects"},
                    "match": {"type": "string", "enum": ["width", "height", "size"], "description": "make the same width / height / size as `reference`"},
                    "reference": {"type": "string", "description": "match: the object to match (default: the last of ids)"},
                    "center": {"type": "boolean", "description": "centre the objects on the hoop centre after the transform"}
                }),
                &[],
            ),
        ),
        destructive(def(
            "delete_objects",
            "Delete objects",
            "Delete objects. Only when the user clearly asks for it.",
            obj(json!({"ids": ids_schema()}), &[]),
        )),
        def(
            "auto_sequence",
            "Optimise sewing order",
            "Optimise the sewing order (group same colors, fewer jumps and trims, respect layering).",
            obj(json!({}), &[]),
        ),
        def(
            "reduce_thread_stacks",
            "Reduce thread stacks",
            "Bring the spots over 6 thread layers down (the thread_stack issue; the density view's purple), keeping the look: satins on a stack lose their underlay, tight satin turns become small tatami patches, fills under a stack get a lighter underlay and drop the stitching later objects hide, locks move out of the stack. Works on any design, hand-made or imported. On the given objects, else the selection, else the whole design; one undo step.",
            obj(json!({"ids": ids_schema()}), &[]),
        ),
        def(
            "set_design_settings",
            "Design settings",
            "Change design settings: name / author / notes, machine profile (or custom_machine: your own profile stored in the design), hoop (a machine hoop, or custom_hoop: your own size and shape stored in the design), fabric (built-in, or custom_fabric: a tuned copy stored in the design), fabric_color (main colours), thread chart, travel / trim thresholds, travel stitch length, start / end point, basting, multi-hooping settings, free-standing lace mode, sew exactly as listed (colour grouping off), and update_defaults (switch an older design to the current stitch defaults). Ids come from list_catalog.",
            obj(
                json!({
                    "name": {"type": "string", "description": "design title"},
                    "author": {"type": "string"},
                    "notes": {"type": "string", "description": "design notes"},
                    "machine": {"type": "string", "description": "machine profile id, or brand and model (list_catalog machines with brand / search)"},
                    "hoop": {"type": "string", "nullable": true, "description": "hoop id or name of the machine, or the design's custom hoop; null for none"},
                    "custom_hoop": {"type": "object", "nullable": true, "description": "add and select a hoop of your own (kept in the design, works with every machine); null removes it",
                        "properties": {
                            "name": {"type": "string"},
                            "width": {"type": "number", "description": "sewing field width mm (20–1500)"},
                            "height": {"type": "number", "description": "sewing field height mm (20–1500)"},
                            "shape": {"type": "string", "enum": ["rect", "oval"]}
                        }},
                    "fabric": {"type": "string", "description": "fabric profile id (list_catalog fabrics) or the custom fabric"},
                    "custom_machine": {"type": "object", "nullable": true, "description": "add and select a machine profile of your own (kept in the design); unset values come from based_on (default: the current machine); null removes it",
                        "properties": {
                            "brand": {"type": "string"},
                            "model": {"type": "string"},
                            "based_on": {"type": "string", "description": "machine id to start from"},
                            "formats": {"type": "array", "items": {"type": "string"}, "description": "file formats it reads, preferred first (dst, pes, jef, exp, vp3)"},
                            "needles": {"type": "integer", "description": "1–16"},
                            "trimmer": {"type": "boolean"},
                            "color_change": {"type": "string", "enum": ["stop", "needle_change"]},
                            "trim_mode": {"type": "string", "enum": ["command", "jumps", "none"]},
                            "trim_jumps": {"type": "integer", "description": "trim_mode jumps: jumps per trim (1–9)"},
                            "max_stitch": {"type": "number", "description": "mm 1–50"},
                            "min_stitch": {"type": "number", "description": "mm 0 – max_stitch / 4"},
                            "max_jump": {"type": "number", "description": "mm 1–1000"},
                            "trim_threshold": {"type": "number", "description": "mm 0.1–1000"},
                            "hoops": {"type": "array", "items": {"type": "object", "properties": {
                                "name": {"type": "string"}, "width": {"type": "number"}, "height": {"type": "number"},
                                "shape": {"type": "string", "enum": ["rect", "oval"]}
                            }}},
                            "notes": {"type": "string"}
                        }},
                    "fabric_color": {"type": "string", "nullable": true, "description": "#rrggbb fabric colour of the main colours (previews, worksheets); null = the app default"},
                    "custom_fabric": {"type": "object", "nullable": true, "description": "add and select a fabric profile of your own (kept in the design); null removes it",
                        "properties": {
                            "name": {"type": "string"},
                            "based_on": {"type": "string", "description": "built-in fabric id to start from (default: the current fabric)"},
                            "spacing_factor": {"type": "number", "description": "density factor 0.7–1.6 (>1 = less dense)"},
                            "pull_comp_add": {"type": "number", "description": "extra pull compensation mm 0–0.6"},
                            "underlay": {"type": "string", "enum": ["light", "standard", "strong"]},
                            "notes": {"type": "string", "description": "stabiliser advice"}
                        }},
                    "thread_chart": {"type": "string", "nullable": true, "description": "thread chart id (list_catalog thread_charts) or null"},
                    "travel_threshold": {"type": "number", "description": "same-color gaps up to this (mm, 0–10, default 2) use a hidden travel run"},
                    "trim_threshold": {"type": "number", "nullable": true, "description": "jumps at least this long get a trim (mm, 0.5–50); null = machine default"},
                    "travel_length": {"type": "number", "description": "longest stitch of hidden travel runs mm (1–5, default 2.5)"},
                    "start": {"type": "string", "description": "where sewing starts: auto (first object), centre (hoop centre) or a point \"x,y\" in mm"},
                    "end": {"type": "string", "description": "where sewing ends: auto (last object), centre or a point \"x,y\" in mm"},
                    "update_defaults": {"type": "boolean", "description": "true: switch an older design to the current stitch defaults; values the user never changed move to the new defaults, edited values stay (changes how it sews; one undo step)"},
                    "basting": {"type": "string", "enum": ["off", "first", "before_first_stop"], "description": "basting run around the design that tacks fabric to stabiliser: first (own colour block) or before_first_stop (then a machine stop)"},
                    "basting_margin": {"type": "number", "description": "basting distance outside the design mm (1–30, default 5)"},
                    "hooping": {"type": "object", "description": "multi-hooping (edit_hoopings)", "properties": {
                        "overlap": {"type": "number", "description": "overlap of split objects mm (0–10, default 2)"},
                        "prefer_edges": {"type": "boolean", "description": "split along colour edges and gaps (default true)"},
                        "registration_marks": {"type": "boolean", "description": "crosshairs for aligning the next hooping (default true)"},
                        "baste_each": {"type": "boolean", "description": "baste every hooping (default true)"}
                    }},
                    "lace": {"type": "boolean", "description": "free-standing lace: validation checks that every area holds together"},
                    "sew_as_listed": {"type": "boolean", "description": "true: sew objects exactly in list order; false: sew same-thread objects together where nothing sewn between them overlaps them (fewer colour changes; the default of new designs)"}
                }),
                &[],
            ),
        ),
        def(
            "list_catalog",
            "List catalog",
            "List what is available: machines (with hoops and file formats; + the design's custom machine; without brand / search / class: the generic profiles, the current machine and the brands with their number of models), fabrics, fonts (`font`: one font's size range, characters, licence), motifs (motifs and fill patterns), styles, envelopes, thread_charts (built-in and the user's charts of this session; `chart` lists one chart's threads), conversion (nearest threads `from` a chart or \"design\" `to` a chart, with ΔE00) or formats.",
            obj(
                json!({
                    "kind": {"type": "string", "enum": ["machines", "fabrics", "fonts", "thread_charts", "conversion", "formats", "motifs", "styles", "envelopes"]},
                    "brand": {"type": "string", "description": "machines: the models of this brand (e.g. Brother)"},
                    "search": {"type": "string", "description": "machines: models whose brand, model or id contain these words (e.g. \"pe800\")"},
                    "class": {"type": "string", "enum": ["home", "home-multi", "commercial", "industrial"], "description": "machines: home, home multi-needle, commercial or industrial machines"},
                    "font": {"type": "string", "description": "fonts: details of this font"},
                    "chart": {"type": "string", "description": "thread_charts: list the threads of this chart id"},
                    "from": {"type": "string", "description": "conversion: a chart id, or \"design\" (default: the design's used threads)"},
                    "to": {"type": "string", "description": "conversion: the target chart id"},
                    "colorway": {"type": "string", "description": "conversion from the design: threads of this colorway (index or name)"}
                }),
                &["kind"],
            ),
        ),
        def(
            "import_svg",
            "Import SVG",
            "Add the shapes of an SVG drawing (given as SVG text) as embroidery objects: filled shapes become fills, strokes become runs/satins, colors become threads.",
            obj(
                json!({
                    "svg": {"type": "string", "description": "the SVG document text"},
                    "width_mm": {"type": "number", "description": "scale the drawing to this width in mm (default: the SVG's own size)"},
                    "center": {"type": "boolean", "description": "centre the drawing on the hoop (default true)"}
                }),
                &["svg"],
            ),
        ),
        def(
            "digitize_image",
            "Picture to embroidery",
            if files {
                "Turn a picture (PNG, JPEG, WebP, BMP or GIF) into embroidery objects, like the app's picture-to-embroidery function: flat colours become fills and satins in few threads, at most 6 thread layers deep where possible, centred in the hoop on top of what is there. The picture is `path`, `image_base64`, or without both the design's tracing image. One undo step; look at the result with render_preview, and undo and call again with other values if it is not right."
            } else {
                "Turn a picture into embroidery objects, like the app's picture-to-embroidery function: flat colours become fills and satins in few threads, at most 6 thread layers deep where possible, centred in the hoop on top of what is there. The picture is the design's tracing image (the user adds it in the app), or `image_base64` (PNG, JPEG, WebP, BMP or GIF; only for small pictures). One undo step; look at the result with render_preview, and undo and call again with other values if it is not right."
            },
            {
                let mut p = json!({
                    "image_base64": {"type": "string", "description": "the picture file as base64 (a data URL is fine)"},
                    "width_mm": {"type": "number", "description": "width of the embroidery mm (default: 80 % of the hoop, at most 100)"},
                    "height_mm": {"type": "number", "description": "height mm instead of the width (the other follows)"},
                    "style": {"type": "string", "enum": crate::picture::PICTURE_STYLES, "description": "auto (default), logo (flat colours, satin strokes), illustration (cartoon: dark lines sewn last), photo (colour areas only), portrait (people as faceless flat shapes; desktop app only)"},
                    "max_colors": {"type": "integer", "description": "most threads 1–32 (default: automatic, up to 12); fewer = simpler and quicker to sew"},
                    "detail": {"type": "number", "description": "0 = simple shapes … 1 = fine detail (default 0.5)"},
                    "min_region_mm2": {"type": "number", "description": "drop or merge areas smaller than this mm² (default 2)"},
                    "remove_background": {"type": "boolean", "description": "leave the background colour unsewn (default true)"},
                    "outlines": {"type": "boolean", "description": "sew an outline around every area (default false)"},
                    "thread_chart": {"type": "string", "description": "use only threads of this chart (list_catalog thread_charts)"},
                    "crop": {"type": "array", "items": {"type": "number"}, "description": "only this part of the picture: [x, y, width, height] in pixels"},
                    "portrait_detail": {"type": "integer", "description": "portrait: 1 (silhouettes) – 5 (most lines), default 3"}
                });
                if files {
                    p["path"] = json!({"type": "string", "description": "absolute path of the picture file"});
                }
                obj(p, &[])
            },
        ),
        destructive(def(
            "shape_objects",
            "Shape objects",
            "Shaping like the app's Shape menu (one undo step). On closed shapes / satin columns: weld (merge into one outline), subtract (cut the top shape out of the lower ones), subtract_back (cut the lower ones out of the top), intersect (keep the overlap), divide (split overlaps into adjoining pieces, `overlap` mm tuck-under, default 0.3), combine (one object with all outlines and holes). The TOP object (sewn last) keeps its id, settings and place; the others are removed. break_apart: each island / line of a path object becomes an object. outline: a run / bean / satin line or filled ring (`style`, `width`) `distance` mm around the objects, sewn after them in a contrasting thread. simplify (`tolerance` mm), close_path (`smooth`), remove_holes, fill_holes (new objects, `overlap` mm), knife (cut along `line`; without ids every crossed object), knockdown (open grid 2 mm around the objects or the whole design, sewn first, for towel / fleece), reverse (sewing direction: lines run the other way, areas swap start and end), text_to_objects (one object per letter, grouped), split_at (`point` on the stitching: two objects), break_into_columns (a satin shape, or the satin letters of a text, becomes the two-rail satin columns it is sewn as, grouped, same look), stitches_to_objects (imported machine-file stitches become fills, satins and lines you can resize and edit; without ids all of them), batch_applique (2+ appliqués: placement lines, one stop, tack-downs, covers; overlaps resolved), stamp (the other objects are pressed into the fill — the last fill of ids or `target` — as embossed outlines; `keep` keeps them).",
            obj(
                with_thread(json!({
                    "op": {"type": "string", "enum": [
                        "weld", "subtract", "subtract_back", "intersect", "divide", "combine", "break_apart", "outline",
                        "simplify", "close_path", "remove_holes", "fill_holes", "knife", "knockdown", "reverse",
                        "text_to_objects", "split_at", "batch_applique", "stamp", "break_into_columns",
                        "stitches_to_objects"
                    ]},
                    "ids": ids_schema(),
                    "overlap": {"type": "number", "description": "divide / knife / fill_holes overlap mm (0–3)"},
                    "distance": {"type": "number", "description": "outline: distance from the objects mm (-10…20, default 2; negative = inside)"},
                    "style": {"type": "string", "enum": ["run", "bean", "satin", "ring"], "description": "outline stitch (default run)"},
                    "width": {"type": "number", "description": "outline satin / ring width mm (default 2)"},
                    "tolerance": {"type": "number", "description": "simplify tolerance mm (0.02–3, default 0.2)"},
                    "smooth": {"type": "boolean", "description": "close_path: smooth joint instead of straight"},
                    "line": {"type": "array", "items": {"type": "array", "items": {"type": "number"}}, "description": "knife line [[x, y], …] mm (at least 2 points)"},
                    "fabric_color": {"type": "string", "description": "#rrggbb fabric colour for choosing outline / knockdown threads (default natural #f4f1ea)"},
                    "name": {"type": "string", "description": "outline: name of the new object"},
                    "point": {"type": "array", "items": {"type": "number"}, "description": "split_at: [x, y] mm on the object's stitching"},
                    "target": {"type": "string", "description": "stamp: the fill to press the shapes into"},
                    "keep": {"type": "boolean", "description": "stamp: keep the shapes as objects"}
                })),
                &["op"],
            ),
        )),
        def(
            "edit_groups",
            "Groups",
            "Groups keep objects together for selecting and editing; they never change the sewing order. op group (ids; nests inside the group that already holds them all, or `parent`), ungroup (`group`, or the groups of ids; members move up one level), rename (`group`, `name`), hide / show / lock / unlock (all objects of the group), collapse / expand (the sewing-order panel). Groups and their ids are listed by list_objects. Sewing units of ids: branch (sewn as one routed unit, hidden travel along their own lines instead of trims), redwork (plain run lines as one route ending where it started), unbranch.",
            obj(
                json!({
                    "op": {"type": "string", "enum": ["group", "ungroup", "rename", "hide", "show", "lock", "unlock", "collapse", "expand", "branch", "redwork", "unbranch"]},
                    "ids": ids_schema(),
                    "group": {"type": "string", "description": "group id or name"},
                    "name": {"type": "string", "description": "group name (group / rename)"},
                    "parent": {"type": "string", "description": "group: nest the new group in this group"}
                }),
                &["op"],
            ),
        ),
        def(
            "edit_guides",
            "Guides",
            "Guide lines for aligning (never stitched, saved in the design). op add (orientation + position, or `guides`), move (orientation + position → to), remove (orientation + position, within 1 mm), clear, centre (guides through the hoop centre). Horizontal = a line at y = position, vertical = at x = position.",
            obj(
                json!({
                    "op": {"type": "string", "enum": ["add", "move", "remove", "clear", "centre"]},
                    "orientation": {"type": "string", "enum": ["horizontal", "vertical"]},
                    "position": {"type": "number", "description": "mm from the hoop centre"},
                    "to": {"type": "number", "description": "move: new position mm"},
                    "guides": {"type": "array", "description": "add several", "items": {"type": "object", "properties": {
                        "orientation": {"type": "string", "enum": ["horizontal", "vertical"]},
                        "position": {"type": "number"}
                    }}}
                }),
                &["op"],
            ),
        ),
        def(
            "edit_palette",
            "Edit palette",
            "Thread palette (colorways and the needle map follow every change): remove_unused (drop threads no object uses; objects remapped), update (thread `palette_index`: color, name, brand, code — every object using it changes), add (a palette thread; set_thread assigns threads), split (`palette_index`: `ids` — default the later colour blocks — get their own copy of the thread, so a colorway can colour them differently), shuffle (used threads swap places, in `colorway` or the palette), convert (used threads → nearest threads of `chart`, in `colorway` or the palette), needles (multi-needle machines: `needles` per palette slot, 0 = none), suggest_needles (least rethreading; `loaded` = threads on needles 1…n now; applied unless apply is false).",
            obj(
                json!({
                    "op": {"type": "string", "enum": ["remove_unused", "update", "add", "split", "shuffle", "convert", "needles", "suggest_needles"]},
                    "palette_index": {"type": "integer", "description": "update / split: the thread"},
                    "color": {"type": "string", "description": "#rrggbb"},
                    "name": {"type": "string"},
                    "brand": {"type": "string", "nullable": true},
                    "code": {"type": "string", "nullable": true},
                    "ids": ids_schema(),
                    "colorway": {"type": "string", "description": "shuffle / convert in this colorway (index or name) instead of the palette"},
                    "chart": {"type": "string", "description": "convert: thread chart id"},
                    "needles": {"type": "array", "items": {"type": "integer"}, "description": "needles: needle number per palette slot (0 = unassigned)"},
                    "loaded": {"type": "array", "items": {"type": "string"}, "nullable": true, "description": "suggest_needles: thread on each needle now (#rrggbb, or null = empty)"},
                    "apply": {"type": "boolean", "description": "suggest_needles: false = only report the plan"}
                }),
                &["op"],
            ),
        ),
        def(
            "edit_colorways",
            "Colorways",
            "Colour versions of the design (same stitches, other threads and fabric; the palette is the main colours). op add (`name`; `chart` = the used threads converted to that chart; `from` = copy a colorway), duplicate, rename, delete, move (`to`), set_threads (`threads`: [{palette_index, color, name, brand, code}], color null = back to the main thread), set_fabric (`fabric_color`, null = like the main design; without colorway = the main fabric), make_main (its threads become the palette, the palette becomes that colorway). `colorway` = index (0 = first) or name. Export, preview, reports and get_stats take `colorway` too.",
            obj(
                json!({
                    "op": {"type": "string", "enum": ["add", "duplicate", "rename", "delete", "move", "set_threads", "set_fabric", "make_main"]},
                    "colorway": {"type": "string", "description": "index (0 = first) or name"},
                    "name": {"type": "string"},
                    "chart": {"type": "string", "description": "add: convert the used threads to this thread chart"},
                    "from": {"type": "string", "description": "add: copy this colorway"},
                    "to": {"type": "integer", "description": "move: new index"},
                    "threads": {"type": "array", "items": {"type": "object", "properties": {
                        "palette_index": {"type": "integer"},
                        "color": {"type": "string", "nullable": true, "description": "#rrggbb; null = the main thread"},
                        "name": {"type": "string"},
                        "brand": {"type": "string"},
                        "code": {"type": "string"}
                    }}},
                    "fabric_color": {"type": "string", "nullable": true, "description": "#rrggbb"}
                }),
                &["op"],
            ),
        ),
        def(
            "edit_hoopings",
            "Hoopings",
            "Designs larger than the hoop, sewn in several hoopings (one file each). op auto (fewest hoopings covering every stitch; `hoop` id or name, default the design's), add (`center`, `rotation_deg`; default next to the last), update (`hooping`: center, dx / dy, rotation_deg, hoop, name), remove, clear (one hoop again), move_order (`hooping` → `to`), repeat (border: `count` hoopings from `hooping` along `direction`, every `step` mm), plan (stitches, colours, uncovered parts, warnings per hooping). Settings: set_design_settings hooping; preview: render_preview hooping; files: export_design hoopings.",
            obj(
                json!({
                    "op": {"type": "string", "enum": crate::hoopings::HOOPING_OPS},
                    "hooping": {"type": "integer", "description": "hooping number (1 = sewn first)"},
                    "hoop": {"type": "string", "description": "hoop id or name (list_catalog machines; the design's custom hoop)"},
                    "center": {"type": "array", "items": {"type": "number"}, "description": "hoop centre [x, y] mm"},
                    "rotation_deg": {"type": "number", "description": "hoop turned clockwise"},
                    "dx": {"type": "number"},
                    "dy": {"type": "number"},
                    "name": {"type": "string"},
                    "to": {"type": "integer", "description": "move_order: new position"},
                    "count": {"type": "integer", "description": "repeat: hoopings 2–30 (default 3)"},
                    "direction": {"type": "string", "enum": ["right", "down", "left", "up"]},
                    "step": {"type": "number", "description": "repeat: distance between hoop centres mm (default: fields overlap)"}
                }),
                &["op"],
            ),
        ),
        def(
            "edit_roster",
            "Names list",
            "Personalisation (team names): texts marked as fields (set_params placeholder: \"name\") change per row. op set (`columns`, `rows`), add_rows, remove_rows (`indices`, 1 = first), clear. Rows in column order: [[\"Ada\", \"10\"], …]. Files per name or combined: export_design roster.",
            obj(
                json!({
                    "op": {"type": "string", "enum": crate::lettering::ROSTER_OPS},
                    "columns": {"type": "array", "items": {"type": "string"}, "description": "column names = placeholder names (default: the roster's and the texts' fields)"},
                    "rows": {"type": "array", "items": {"type": "array", "items": {"type": "string"}}},
                    "indices": {"type": "array", "items": {"type": "integer"}}
                }),
                &["op"],
            ),
        ),
        def(
            "edit_links",
            "Linked copies",
            "Copies that follow their source (shape, stitch settings, thread), made for each object of ids: op mirror (`axis` horizontal / vertical / both, `centre` [x, y]), wreath (`count` 2–72 around `centre`; `kaleidoscope` mirrors every other), array (`rows` × `cols`, step `dx` / `dy` mm); a source with a link gets the new kind. update (`link`: new values), sync_thread (`on`), unlink (copies become independent), remove_copies. `link` = link id or a source / copy object. A copy edited on its own is unlinked.",
            obj(
                json!({
                    "op": {"type": "string", "enum": crate::decor::LINK_OPS},
                    "ids": ids_schema(),
                    "link": {"type": "string"},
                    "axis": {"type": "string", "enum": ["horizontal", "vertical", "both"]},
                    "centre": {"type": "array", "items": {"type": "number"}, "description": "[x, y] mm (default: hoop centre line / around the hoop centre)"},
                    "count": {"type": "integer"},
                    "kaleidoscope": {"type": "boolean"},
                    "rows": {"type": "integer"},
                    "cols": {"type": "integer"},
                    "dx": {"type": "number"},
                    "dy": {"type": "number"},
                    "on": {"type": "boolean", "description": "sync_thread: copies use the source's thread"}
                }),
                &["op"],
            ),
        ),
        def(
            "edit_styles",
            "Styles",
            "Named stitch styles (stitch type and parameters, underlay, lock stitches). op save (settings of object ids[0] as a style shared with the design, `name`), apply (`style` to ids; keeps satin width, fill angle and other shape-bound values), rename, delete. `style` = a design style or a starter style (list_catalog styles).",
            obj(
                json!({
                    "op": {"type": "string", "enum": crate::decor::STYLE_OPS},
                    "ids": ids_schema(),
                    "style": {"type": "string", "description": "style id or name"},
                    "name": {"type": "string"}
                }),
                &["op"],
            ),
        ),
        def(
            "edit_motifs",
            "Motifs",
            "Motifs and fill patterns kept in the design. op from_object (the lines of object ids[0] become a motif, or with kind pattern a fill-pattern tile), rename (`motif`, `name`), delete (only when unused). Built-in ones: list_catalog motifs.",
            obj(
                json!({
                    "op": {"type": "string", "enum": crate::decor::MOTIF_OPS},
                    "ids": ids_schema(),
                    "motif": {"type": "string", "description": "motif id or name"},
                    "name": {"type": "string"},
                    "kind": {"type": "string", "enum": ["motif", "pattern"]}
                }),
                &["op"],
            ),
        ),
        destructive(def(
            "apply_command",
            "Apply raw command",
            "Apply a raw Kasnak command (the JSON of kasnak Command: add_object, update_object, remove_objects, reorder, set_palette, set_settings, set_meta, set_groups, set_guides, set_colorways, set_hoopings, set_motifs, set_roster, set_links, set_branches, set_styles or batch; see get_design for object JSON). Validated; one undo step. Prefer the specific tools.",
            obj(
                json!({
                    "command": {"type": "object", "description": "the command JSON, e.g. {\"type\": \"update_object\", \"object\": {...}} (a JSON string is accepted too)",
                        "properties": {"type": {"type": "string", "enum": ["add_object", "update_object", "remove_objects", "reorder", "set_palette", "set_settings", "set_meta", "set_backdrop", "set_groups", "set_guides", "set_colorways", "set_hoopings", "set_motifs", "set_roster", "set_links", "set_branches", "set_styles", "batch"]}},
                        "required": ["type"]}
                }),
                &["command"],
            ),
        )),
        destructive(def(
            "new_design",
            "New design",
            "Replace the document with a new empty design (undoable). Keeps machine, hoop and fabric unless keep_settings is false.",
            obj(
                json!({
                    "name": {"type": "string", "description": "title of the new design"},
                    "keep_settings": {"type": "boolean", "description": "keep machine/hoop/fabric settings (default true)"}
                }),
                &[],
            ),
        )),
        destructive(def(
            "undo",
            "Undo",
            "Undo the last change to the document (also changes made by the user).",
            obj(json!({}), &[]),
        )),
        destructive(def("redo", "Redo", "Redo the last undone change.", obj(json!({}), &[]))),
        def(
            "run_validation",
            "Check design",
            "Check the design for problems (hoop size, density, too small objects, too many trims, free-standing lace that would fall apart …), with positions and the objects there. `fixes: true` also answers with ready calls that clear them, tried out on a copy, and the problems left after them: pass `fixes` as `steps` to batch (one undo step).",
            obj(
                json!({"fixes": {"type": "boolean", "description": "also find the calls that fix the problems (slower; changes nothing)"}}),
                &[],
            ),
        ),
        def(
            "get_stats",
            "Design statistics",
            "Design statistics: stitch count, colors, trims, jumps, size, estimated sewing time and thread usage (top / bobbin metres per palette thread). `quantity` (pieces), `cone_m` (default 1000) and `waste` (default 0.1) add a shopping list (thread metres and whole cones, same threads grouped).",
            obj(
                json!({
                    "colorway": {"type": "string", "description": "thread names of this colorway (index or name)"},
                    "quantity": {"type": "integer", "description": "pieces to sew (shopping list)"},
                    "cone_m": {"type": "number", "description": "metres per cone (shopping list, default 1000)"},
                    "waste": {"type": "number", "description": "extra allowance 0–1 (default 0.1 = 10 %)"}
                }),
                &[],
            ),
        ),
        // ----- wave Z (D-66)
        def(
            "review_design",
            "Review before sewing",
            "Everything to look at before sewing, in one call: problems by severity (hidden ones only counted), stitches, colours, trims, sewing time, the stitch metrics of measure_stitching and the biggest time savers simplify_design would make.",
            obj(json!({}), &[]),
        ),
        def(
            "measure_stitching",
            "Measure stitching",
            "Stitch-quality numbers of the planned stitches: needle drops, trims, jumps, connectors and locks, visible travel, short / long stitches, density, satin piles, needle points outside the shapes, bare cloth, sewing time. With `before` (an earlier result) also what changed and whether it is better.",
            obj(
                json!({"before": {"type": "object", "properties": {}, "description": "an earlier measure_stitching result to compare with"}}),
                &[],
            ),
        ),
        def(
            "get_cuts",
            "List trims",
            "Every trim of the planned stitches: where (x, y mm; `at` = stitch index), why (colour_change, end, forced_by_object, between_letters, gap, or short_gap = could have been travelled), the gap length and whether it is locked.",
            obj(json!({}), &[]),
        ),
        destructive(def(
            "simplify_design",
            "Simplify design",
            "Make the design quicker to sew: keep only `threads` threads (the most alike merge), remove details smaller than `min_detail_mm`, sew same-colour gaps up to `connect_mm` instead of trimming, sew each thread together, unite touching shapes of one thread. Answers the totals before and after; `dry_run` changes nothing.",
            obj(
                json!({
                    "threads": {"type": "integer", "description": "threads to keep (at least 1)"},
                    "min_detail_mm": {"type": "number", "description": "remove objects smaller than this both ways, mm"},
                    "connect_mm": {"type": "number", "description": "travel instead of trimming across same-colour gaps up to this, mm (0–10)"},
                    "group_threads": {"type": "boolean", "description": "sew each thread together (layering kept)"},
                    "unite": {"type": "string", "enum": ["none", "same_type", "all"], "description": "unite touching shapes of one thread"},
                    "dry_run": {"type": "boolean", "description": "only report the totals"}
                }),
                &[],
            ),
        )),
        def(
            "make_swatches",
            "Test swatches",
            "Test swatches of one object: copies in a grid beside the design with one setting stepped from `from` to `to`, each labelled with its value.",
            obj(
                json!({
                    "id": {"type": "string", "description": "the object (default: the selection)"},
                    "param": {"type": "string", "enum": ["spacing", "stitch_length", "pull_comp", "width", "angle", "lean"]},
                    "from": {"type": "number"},
                    "to": {"type": "number"},
                    "steps": {"type": "integer", "description": "number of swatches 2–25"},
                    "columns": {"type": "integer", "description": "swatches per row (default: about square)"},
                    "gap_mm": {"type": "number", "description": "gap between swatches mm (default 5)"},
                    "labels": {"type": "boolean", "description": "label each swatch with its value (default true)"}
                }),
                &["param", "from", "to", "steps"],
            ),
        ),
        def(
            "hide_issue",
            "Hide issue",
            "Leave a validation problem as it is: it stays listed as hidden and nobody fixes it. Only when the user says so.",
            obj(
                json!({
                    "code": {"type": "string", "description": "the problem's code (run_validation)"},
                    "object": {"type": "string", "description": "the object it is about (omit for design-wide problems)"}
                }),
                &["code"],
            ),
        ),
        def(
            "unhide_issue",
            "Show issue again",
            "Show a hidden validation problem again.",
            obj(
                json!({
                    "code": {"type": "string"},
                    "object": {"type": "string", "description": "the object it is about (omit for design-wide problems)"}
                }),
                &["code"],
            ),
        ),
        def(
            "list_comments",
            "List comments",
            "Notes pinned on the canvas by the user (requests such as 'make this brighter') or by you; never sewn. n = the number shown on the pin.",
            obj(
                json!({"status": {"type": "string", "enum": ["open", "resolved", "all"], "description": "default all"}}),
                &[],
            ),
        ),
        def(
            "add_comment",
            "Add comment",
            "Pin your own note on the canvas (never sewn), e.g. to answer a comment (reply_to: placed beside it, on the same object) or to point at something. Placed at `at`, else on the object's centre.",
            obj(
                json!({
                    "text": {"type": "string"},
                    "at": {"type": "array", "items": {"type": "number"}, "description": "[x, y] mm"},
                    "object": {"type": "string", "description": "attach to this object (the pin follows it)"},
                    "reply_to": {"type": "string", "description": "the comment's number or id"}
                }),
                &["text"],
            ),
        ),
        def(
            "resolve_comment",
            "Resolve comment",
            "Mark a comment done when you did what it asks (resolved false reopens it).",
            obj(
                json!({
                    "comment": {"type": "string", "description": "its number (n) or id"},
                    "resolved": {"type": "boolean", "description": "default true"}
                }),
                &["comment"],
            ),
        ),
        def(
            "set_check_limits",
            "Check limits",
            "Where the design checks draw the line for the design's machine, mm (null = built-in value). Changes only what run_validation reports, never a stitch. A built-in machine becomes a custom copy kept in the design.",
            obj(
                {
                    let n = |d: &str| json!({"type": "number", "nullable": true, "description": d});
                    json!({
                        "narrowest_satin": n("warn about satin narrower than this"),
                        "widest_satin": n("warn about satin wider than this (built in: its split width)"),
                        "smallest_fill": n("warn about fills smaller than this both ways"),
                        "narrowest_fill": n("warn about fills narrower than this somewhere"),
                        "smallest_letters": n("warn about lettering lower than this"),
                        "narrowest_gap": n("warn about gaps between stitched areas narrower than this"),
                        "longest_uncut_jump": n("warn about jumps longer than this without a trim"),
                        "shortest_piece_between_cuts": n("warn about stitching between two trims shorter than this"),
                        "density": n("thread coverage limit, mm of thread per mm² (built in 20)"),
                        "hoop_margin": n("room kept free at the hoop edge")
                    })
                },
                &[],
            ),
        ),
        destructive(def(
            "batch",
            "Several steps at once",
            "Run several tool calls as one: all or nothing, one undo step. steps: [{tool, args}]. A string argument that is exactly \"$N\" or \"$N.path\" becomes step N's result (0 = first step; path of keys and list positions, e.g. \"$0.added.0\" = the first object step 0 added); \"$$…\" is a literal text starting with $. Not inside: batch, undo, redo, open_file, save_design.",
            obj(
                json!({
                    "steps": {"type": "array", "items": {"type": "object", "properties": {
                        "tool": {"type": "string"},
                        "args": {"type": "object", "properties": {}, "description": "the tool's arguments"}
                    }}}
                }),
                &["steps"],
            ),
        )),
    ];
    let mut export_props = json!({
        "format": {"type": "string", "enum": ["dst", "pes", "jef", "exp", "vp3", "kas", "svg", "dxf", "pdf"],
            "description": "machine format (see list_catalog machines), kas (design file), svg / dxf (vector `content`) or pdf (`report`)"},
        "colorway": {"type": "string", "description": "export / report this colorway (index or name; default the main colours)"},
        "content": {"type": "string", "enum": ["outlines", "stitches", "applique_pieces"], "description": "svg / dxf: object outlines, stitch lines or appliqué cut pieces"},
        "mirror": {"type": "boolean", "description": "svg / dxf: mirrored (cutting from the back)"},
        "report": {"type": "string", "enum": ["worksheet", "approval", "placement"], "description": "pdf: production worksheet, customer approval sheet or true-size placement print"},
        "customer": {"type": "string"},
        "company": {"type": "string"},
        "notes": {"type": "string", "description": "pdf: notes printed on the report"},
        "page": {"type": "string", "enum": ["a4", "letter"]},
        "units": {"type": "string", "enum": ["mm", "inch"]},
        "language": {"type": "string", "enum": ["en", "tr"]},
        "roster": {"type": "string", "enum": ["per_name", "combined"], "description": "machine files of the names list: one per name, or all in one file with stops"},
        "hoopings": {"type": "boolean", "description": "one machine file per hooping"},
        "sections": {"type": "object", "description": "pdf sections on / off (default per report)", "properties": {
            "picture": {"type": "boolean"}, "colors": {"type": "boolean"}, "sequence": {"type": "boolean"},
            "stops": {"type": "boolean"}, "fabric": {"type": "boolean"}, "hoop": {"type": "boolean"},
            "needles": {"type": "boolean"}, "thread_usage": {"type": "boolean"}, "notes": {"type": "boolean"}
        }}
    });
    let export_description = if files {
        export_props["path"] = json!({"type": "string", "description": "write the file to this path instead of returning base64 (roster / hoopings: a folder)"});
        export_props["overwrite"] =
            json!({"type": "boolean", "description": "allow replacing an existing file (default false)"});
        "Export the design: a machine file (any colorway; `roster`: one per name or combined; `hoopings`: one per hooping), the .kas design, SVG / DXF vectors or a PDF report (worksheet / approval / placement). Writes `path`, else returns base64 (a PDF only as a summary)."
    } else {
        "Export the design: a machine file (any colorway; `roster`: one per name or combined; `hoopings`: one per hooping) or .kas as base64; svg / dxf vectors as base64; a pdf report (worksheet / approval / placement) is made and summarised (the user prints it from the app)."
    };
    let export = def("export_design", "Export design", export_description, obj(export_props, &["format"]));
    defs.push(if files { destructive(export) } else { export });
    if options.vision {
        defs.push(def(
            "render_preview",
            "Render preview",
            "Render the current design as a PNG image to look at, on its fabric colour. Zoom with `ids` or `region` to judge small letters and edges (the whole design hides them); view layers shows where thread piles up; `format` shows the machine file itself, read back, to check an export.",
            obj(
                json!({
                    "size_px": {"type": "integer", "description": "image size in pixels (256–1024, default 768)"},
                    "ids": {"type": "array", "items": {"type": "string"}, "description": "zoom to these objects"},
                    "region": {"type": "array", "items": {"type": "number"}, "description": "zoom to this part: [x0, y0, x1, y1] mm"},
                    "view": {"type": "string", "enum": ["stitches", "layers"], "description": "stitches (default) or layers: thread layers per mm² in colours (7 and more are too thick)"},
                    "format": {"type": "string", "enum": ["dst", "pes", "jef", "exp", "vp3"], "description": "draw what the machine finds in this file"},
                    "colorway": {"type": "string", "description": "render this colorway (index or name)"},
                    "hooping": {"type": "integer", "description": "only what hooping n sews (hoop coordinates)"}
                }),
                &[],
            ),
        ));
    }
    if files {
        defs.push(destructive(def(
            "open_file",
            "Open file",
            "Open a file from disk: a .kas design replaces the document (undoable); SVG, PDF / AI, DXF and machine files are added to the current design. Machine files take import options (min_stitch, merge_same_color, thread_chart, lenient) and report what they changed.",
            obj(
                json!({
                    "path": {"type": "string", "description": "absolute file path"},
                    "min_stitch": {"type": "number", "description": "machine files: drop stitches shorter than this mm (0–3)"},
                    "merge_same_color": {"type": "boolean", "description": "machine files: merge consecutive blocks of the same colour"},
                    "thread_chart": {"type": "string", "description": "machine files: map the colours to this thread chart"},
                    "lenient": {"type": "boolean", "description": "machine files: read damaged files as far as possible"}
                }),
                &["path"],
            ),
        )));
        defs.push(destructive(def(
            "save_design",
            "Save design",
            "Save the design as a .kas file on disk.",
            obj(
                json!({
                    "path": {"type": "string", "description": "absolute file path ending in .kas"},
                    "overwrite": {"type": "boolean", "description": "allow replacing an existing file (default false)"}
                }),
                &["path"],
            ),
        )));
    }
    defs.into_iter()
        .map(|mut d| {
            if takes_terse(d.name, options) {
                d.schema["properties"]["terse"] = json!({"type": "boolean",
                    "description": "answer only ok, the added object ids and the new validation problems"});
            }
            ToolDef {
                read_only: is_read_only(d.name, options),
                name: d.name.into(),
                title: d.title.into(),
                description: d.description.into(),
                input_schema: d.schema,
                destructive: d.destructive,
            }
        })
        .collect()
}
