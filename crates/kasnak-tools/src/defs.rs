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
        | "render_preview" => true,
        "export_design" => !files_enabled(options),
        _ => false,
    }
}

/// File tools are offered only on native targets and when enabled.
pub(crate) fn files_enabled(options: &ToolOptions) -> bool {
    options.files && cfg!(not(target_arch = "wasm32"))
}

fn ids_schema() -> Value {
    json!({"type": "array", "items": {"type": "string"},
        "description": "Object ids (short ids from list_objects, full ids, exact names or sewing positions). Omit to use the current selection."})
}

/// Partial stitch / text parameters (shared by several tools).
pub(crate) fn params_schema() -> Value {
    let num = |d: &str| json!({"type": "number", "description": d});
    json!({
        "type": "object",
        "description": "Partial stitch parameters for the object's stitch type (values are clamped to safe ranges). \
            run: length, repeats. satin: spacing, pull_comp, pull_comp_percent, short_stitches, split_width, width, centre_line, angle_deg. \
            fill: angle_deg, spacing, stitch_length, stagger, pull_comp, min_segment, travel_inset. \
            contour: spacing, stitch_length, spiral, inward. applique: tack_down_width, cover_width, cover_spacing, stops. \
            text objects also: text, height_mm, letter_spacing, line_spacing, weight, align, glyph_stitch, angle_deg (glyph angle). All: underlay.",
        "properties": {
            "length": num("run stitch length mm (1.0–6.0, default 2.5)"),
            "repeats": {"type": "integer", "description": "run passes: 1 = single, 3 = bean/triple run"},
            "spacing": num("density in mm, measured between needle points on the same satin rail / fill rows sewn in the same direction, so neighbouring stitches or rows are half this apart (satin 0.25–0.8, fill/contour 0.25–1.0; default 0.4). Smaller = denser"),
            "pull_comp": num("pull compensation mm (0–1.0, default 0.2)"),
            "pull_comp_percent": num("satin extra pull compensation as a fraction of width (0–0.5)"),
            "short_stitches": {"type": "boolean", "description": "satin: shorten inner stitches on tight curves"},
            "split_width": num("satin wider than this (mm, 5–12, default 7) becomes split satin"),
            "width": num("satin column width for open lines and centre-line loops, mm (0.8–12, default 3)"),
            "centre_line": {"type": "boolean", "description": "satin on a closed shape: true = sew the outline as a satin border loop of `width`; false (default) = fill the shape with satin columns"},
            "angle_deg": {"type": "number", "nullable": true, "description": "degrees, 0 = horizontal, positive = clockwise. fill: row angle (default 45). satin: null = automatic (default; stitches turn with the shape), a number = fixed angle, all stitches parallel (0 = horizontal, 90 = vertical; 0–180). text: glyph stitch angle (null = automatic)"},
            "stitch_length": num("fill stitch length mm (2.0–7.0, default 4.0) / contour (1.0–6.0, default 2.5)"),
            "stagger": {"type": "integer", "description": "fill stagger pattern rows (2–5, default 4)"},
            "min_segment": num("fill: drop row segments shorter than this, mm (0.2–2.0)"),
            "travel_inset": num("fill: travel run inset from the outline, mm (0–2.0)"),
            "spiral": {"type": "boolean", "description": "contour: connect rings into one spiral"},
            "inward": {"type": "boolean", "description": "contour: sew from the outline inward"},
            "tack_down_width": num("applique tack-down width mm (0.5–4.0)"),
            "cover_width": num("applique cover satin width mm (1.0–10.0)"),
            "cover_spacing": num("applique cover satin spacing mm (0.25–0.8)"),
            "stops": {"type": "boolean", "description": "applique: machine stops for placing/trimming fabric"},
            "text": {"type": "string", "description": "text objects: the text (\\n = new line)"},
            "height_mm": num("text: capital letter height mm (2–300; below ~5 mm sews poorly)"),
            "letter_spacing": num("text: extra space between letters mm (-5–20)"),
            "line_spacing": num("text: line distance as a factor of the height (0.5–3)"),
            "weight": num("text: stroke weight, 1.0 = normal, >1 bolder (0.5–3.0)"),
            "align": {"type": "string", "enum": ["left", "center", "right"]},
            "glyph_stitch": {"type": "string", "enum": ["auto", "satin", "fill", "run"], "description": "text: how letters are stitched"},
            "underlay": {"type": "string", "enum": ["auto", "none"], "description": "underlay: auto (recommended) or none"}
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
            "List the design's objects in sewing order: id, name, stitch type with key parameters, thread, shape kind and bounds in mm.",
            obj(
                json!({
                    "offset": {"type": "integer", "description": "first object (0-based), default 0"},
                    "limit": {"type": "integer", "description": "maximum objects, default 100"}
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
            "Change the stitch type of objects. Parameters reset to the new type's defaults unless given in params. Closed shapes: fill, satin, contour, applique, run, bean. Open lines: run, bean, satin (width param). Text: run, satin, fill.",
            obj(
                json!({
                    "ids": ids_schema(),
                    "type": {"type": "string", "enum": ["run", "bean", "satin", "fill", "contour", "applique"]},
                    "params": params_schema()
                }),
                &["type"],
            ),
        ),
        def(
            "set_params",
            "Set stitch parameters",
            "Change some parameters of objects' current stitch type (and text properties of text objects). Only the given keys change; values are clamped to safe ranges.",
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
            "Change the sewing order: either `order` with ALL object ids in the new order, or `id` + `position` (1 = sewn first) to move one object.",
            obj(
                json!({
                    "order": {"type": "array", "items": {"type": "string"}, "description": "all object ids in the new sewing order"},
                    "id": {"type": "string", "description": "object to move"},
                    "position": {"type": "integer", "description": "new sewing position of `id` (1 = first)"}
                }),
                &[],
            ),
        ),
        def(
            "add_text",
            "Add text",
            "Add a text object (lettering). Position x/y is the baseline anchor in mm (0,0 = hoop centre).",
            obj(
                with_thread(json!({
                    "text": {"type": "string", "description": "the text; \\n starts a new line"},
                    "height_mm": {"type": "number", "description": "capital letter height mm (default 10; at least ~5 for clean letters)"},
                    "x": {"type": "number", "description": "anchor x mm (default 0)"},
                    "y": {"type": "number", "description": "baseline y mm (default 0)"},
                    "font": {"type": "string", "description": "built-in font name (default kasnak-sans) or an installed font family (see list_catalog fonts)"},
                    "weight": {"type": "number", "description": "1.0 = normal, >1 bolder (0.5–3.0)"},
                    "letter_spacing": {"type": "number", "description": "extra letter spacing mm"},
                    "glyph_stitch": {"type": "string", "enum": ["auto", "satin", "fill", "run"]},
                    "angle_deg": {"type": "number", "nullable": true, "description": "stitch angle of the letters in degrees (0–180, 0 = horizontal, in each letter's frame); omit or null = automatic"},
                    "align": {"type": "string", "enum": ["left", "center", "right"]},
                    "baseline": {"type": "string", "enum": ["straight", "arc", "circle"]},
                    "radius": {"type": "number", "description": "arc/circle baseline radius mm"},
                    "name": {"type": "string"}
                })),
                &["text"],
            ),
        ),
        def(
            "add_shape",
            "Add shape",
            "Add a shape object: rect, ellipse, polygon (regular with `sides`, or custom `points`), star, or line (open; custom `points` for a polyline). Centred at x/y (mm, 0,0 = hoop centre). Default stitch: fill for closed shapes, run for lines.",
            obj(
                with_thread(json!({
                    "shape": {"type": "string", "enum": ["rect", "ellipse", "polygon", "star", "line"]},
                    "width": {"type": "number", "description": "width mm (default 30)"},
                    "height": {"type": "number", "description": "height mm (default = width)"},
                    "x": {"type": "number", "description": "centre x mm (default 0)"},
                    "y": {"type": "number", "description": "centre y mm (default 0)"},
                    "rotation_deg": {"type": "number", "description": "rotation, positive = clockwise"},
                    "sides": {"type": "integer", "description": "polygon sides (3–64, default 6)"},
                    "star_points": {"type": "integer", "description": "star points (3–50, default 5)"},
                    "inner_ratio": {"type": "number", "description": "star inner/outer radius ratio (0.1–0.95, default 0.5)"},
                    "points": {"type": "array", "items": {"type": "array", "items": {"type": "number"}},
                        "description": "custom vertices [[x, y], ...] in mm (polygon: closed, line: open polyline)"},
                    "stitch": {"type": "string", "enum": ["fill", "satin", "run", "bean", "contour", "applique"]},
                    "params": params_schema(),
                    "name": {"type": "string"}
                })),
                &["shape"],
            ),
        ),
        def(
            "transform",
            "Move / scale / rotate",
            "Move, scale, rotate or mirror objects. Scaling/rotation/mirroring is about each object's centre (pivot 'each', default) or the centre of all given objects (pivot 'group'). Rotation positive = clockwise.",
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
                    "pivot": {"type": "string", "enum": ["each", "group"]}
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
            "set_design_settings",
            "Design settings",
            "Change design settings: name, machine profile, hoop, fabric, thread chart and travel/trim thresholds. Ids come from list_catalog.",
            obj(
                json!({
                    "name": {"type": "string", "description": "design title"},
                    "machine": {"type": "string", "description": "machine profile id (list_catalog machines)"},
                    "hoop": {"type": "string", "nullable": true, "description": "hoop id of the machine, or null for none"},
                    "fabric": {"type": "string", "description": "fabric profile id (list_catalog fabrics)"},
                    "thread_chart": {"type": "string", "nullable": true, "description": "thread chart id (list_catalog thread_charts) or null"},
                    "travel_threshold": {"type": "number", "description": "same-color gaps up to this (mm, 0–10, default 2) use a hidden travel run"},
                    "trim_threshold": {"type": "number", "nullable": true, "description": "jumps at least this long get a trim (mm, 0.5–50); null = machine default"}
                }),
                &[],
            ),
        ),
        def(
            "list_catalog",
            "List catalog",
            "List what is available: machines (with hoops and file formats), fabrics, fonts, thread_charts (give `chart` to list its threads) or formats (export formats).",
            obj(
                json!({
                    "kind": {"type": "string", "enum": ["machines", "fabrics", "fonts", "thread_charts", "formats"]},
                    "chart": {"type": "string", "description": "thread_charts only: list the threads of this chart id"}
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
        destructive(def(
            "apply_command",
            "Apply raw command",
            "Apply a raw Kasnak command (the JSON of kasnak Command: add_object, update_object, remove_objects, reorder, set_palette, set_settings, set_meta or batch; see get_design for object JSON). Validated; one undo step. Prefer the specific tools.",
            obj(
                json!({
                    "command": {"type": "object", "description": "the command JSON, e.g. {\"type\": \"update_object\", \"object\": {...}} (a JSON string is accepted too)",
                        "properties": {"type": {"type": "string", "enum": ["add_object", "update_object", "remove_objects", "reorder", "set_palette", "set_settings", "set_meta", "set_backdrop", "batch"]}},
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
            "Check the design for problems (hoop size, density, too small objects, too many trims...).",
            obj(json!({}), &[]),
        ),
        def(
            "get_stats",
            "Design statistics",
            "Design statistics: stitch count, colors, trims, jumps, size and estimated sewing time.",
            obj(json!({}), &[]),
        ),
    ];
    let mut export_props = json!({
        "format": {"type": "string", "enum": ["dst", "pes", "jef", "exp", "vp3", "kas"],
            "description": "machine format (see list_catalog machines for the user's machine) or kas (Kasnak design file)"}
    });
    let export_description = if files {
        export_props["path"] = json!({"type": "string", "description": "write the file to this path instead of returning base64"});
        export_props["overwrite"] =
            json!({"type": "boolean", "description": "allow replacing an existing file (default false)"});
        "Export the design as a machine embroidery file. Returns the bytes as base64, or writes them to `path`."
    } else {
        "Export the design as a machine embroidery file. Returns the file bytes as base64 plus the size."
    };
    let export = def("export_design", "Export design", export_description, obj(export_props, &["format"]));
    defs.push(if files { destructive(export) } else { export });
    if options.vision {
        defs.push(def(
            "render_preview",
            "Render preview",
            "Render the current design as a PNG image to look at.",
            obj(
                json!({"size_px": {"type": "integer", "description": "image size in pixels (256–1024, default 768)"}}),
                &[],
            ),
        ));
    }
    if files {
        defs.push(destructive(def(
            "open_file",
            "Open file",
            "Open a file from disk: a .kas design replaces the document (undoable); an .svg or machine file (dst, pes, jef, exp, vp3) is added to the current design.",
            obj(json!({"path": {"type": "string", "description": "absolute file path"}}), &["path"]),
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
        .map(|d| ToolDef {
            read_only: is_read_only(d.name, options),
            name: d.name.into(),
            title: d.title.into(),
            description: d.description.into(),
            input_schema: d.schema,
            destructive: d.destructive,
        })
        .collect()
}
