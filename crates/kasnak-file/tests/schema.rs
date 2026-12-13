//! Keeps `docs/formats/kas.schema.json` in sync with the serde JSON of `kasnak_core::Design`.
//!
//! A small validator for the subset of JSON Schema the file uses checks a design that
//! contains every shape, stitch type, underlay mode, font source and baseline. It runs in
//! *strict* mode: members that the schema does not declare are errors, so a field added to
//! `kasnak-core` without a schema update fails this test.

use kasnak_core::{
    AppliqueParams, Baseline, CmdKind, ContourParams, Design, FillParams, FontRef, LockSettings, LockStyle,
    Object, Path, PathNode, Point, RunParams, SatinParams, Shape, StitchCmd, StitchKind, SubPath, TextSpec,
    Thread, Underlay, UnderlayKind, UnderlayLayer,
};
use serde_json::{Map, Value};

const SCHEMA: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/formats/kas.schema.json"));

struct Validator<'a> {
    root: &'a Value,
}

impl Validator<'_> {
    fn resolve(&self, r: &str) -> &Value {
        let pointer = r.strip_prefix('#').unwrap_or_else(|| panic!("only local refs: {r}"));
        self.root.pointer(pointer).unwrap_or_else(|| panic!("unresolved $ref {r}"))
    }

    fn type_matches(t: &str, v: &Value) -> bool {
        match t {
            "object" => v.is_object(),
            "array" => v.is_array(),
            "string" => v.is_string(),
            "number" => v.is_number(),
            "integer" => v.is_i64() || v.is_u64(),
            "boolean" => v.is_boolean(),
            "null" => v.is_null(),
            other => panic!("unknown type {other}"),
        }
    }

    fn validate(&self, schema: &Value, v: &Value, path: &str, errors: &mut Vec<String>) {
        let s = schema.as_object().expect("schema must be an object");
        if let Some(r) = s.get("$ref").and_then(Value::as_str) {
            self.validate(self.resolve(r), v, path, errors);
        }
        if let Some(t) = s.get("type") {
            let ok = match t {
                Value::String(t) => Self::type_matches(t, v),
                Value::Array(ts) => ts.iter().any(|t| Self::type_matches(t.as_str().unwrap(), v)),
                _ => panic!("bad type"),
            };
            if !ok {
                errors.push(format!("{path}: expected type {t}, got {v}"));
                return;
            }
        }
        if let Some(c) = s.get("const")
            && c != v
        {
            errors.push(format!("{path}: expected {c}, got {v}"));
        }
        if let Some(e) = s.get("enum").and_then(Value::as_array)
            && !e.contains(v)
        {
            errors.push(format!("{path}: {v} not in {e:?}"));
        }
        if let (Some(min), Some(n)) = (s.get("minimum").and_then(Value::as_f64), v.as_f64())
            && n < min
        {
            errors.push(format!("{path}: {n} < {min}"));
        }
        if let (Some(max), Some(n)) = (s.get("maximum").and_then(Value::as_f64), v.as_f64())
            && n > max
        {
            errors.push(format!("{path}: {n} > {max}"));
        }
        if let Some(obj) = v.as_object() {
            self.validate_object(s, obj, path, errors);
        }
        if let Some(arr) = v.as_array() {
            let len = arr.len() as u64;
            if s.get("minItems").and_then(Value::as_u64).is_some_and(|n| len < n) {
                errors.push(format!("{path}: too few items"));
            }
            if s.get("maxItems").and_then(Value::as_u64).is_some_and(|n| len > n) {
                errors.push(format!("{path}: too many items"));
            }
            let prefix = s.get("prefixItems").and_then(Value::as_array);
            for (i, item) in arr.iter().enumerate() {
                let p = format!("{path}[{i}]");
                if let Some(sub) = prefix.and_then(|pre| pre.get(i)) {
                    self.validate(sub, item, &p, errors);
                } else if let Some(items) = s.get("items") {
                    self.validate(items, item, &p, errors);
                }
            }
        }
        if let Some(branches) = s.get("oneOf").and_then(Value::as_array) {
            let mut matching = 0;
            let mut branch_errors = Vec::new();
            for b in branches {
                let mut e = Vec::new();
                self.validate(b, v, path, &mut e);
                if e.is_empty() {
                    matching += 1;
                } else {
                    branch_errors.push(e.join("; "));
                }
            }
            if matching != 1 {
                errors.push(format!("{path}: {matching} oneOf branches match ({branch_errors:?})"));
            }
        }
    }

    fn validate_object(
        &self,
        s: &Map<String, Value>,
        obj: &Map<String, Value>,
        path: &str,
        errors: &mut Vec<String>,
    ) {
        if let Some(req) = s.get("required").and_then(Value::as_array) {
            for r in req {
                if !obj.contains_key(r.as_str().unwrap()) {
                    errors.push(format!("{path}: missing required {r}"));
                }
            }
        }
        let props = s.get("properties").and_then(Value::as_object);
        if let Some(props) = props {
            for (k, val) in obj {
                match props.get(k) {
                    Some(sub) => self.validate(sub, val, &format!("{path}.{k}"), errors),
                    // Strict: every member must be documented.
                    None => errors.push(format!("{path}: member {k:?} is not in the schema")),
                }
            }
        }
    }
}

fn rich_design() -> Design {
    let mut d = Design::new();
    d.meta.created = Some("2026-10-17T00:00:00Z".into());
    d.settings.hoop = Some("100x100".into());
    d.settings.trim_threshold = Some(3.0);
    d.settings.thread_chart = Some("chart".into());
    d.palette.push(Thread { brand: Some("B".into()), code: Some("1".into()), ..Thread::default() });
    let curve = Path {
        subpaths: vec![SubPath {
            nodes: vec![
                PathNode {
                    p: Point::new(0.0, 0.0),
                    h_in: None,
                    h_out: Some(Point::new(1.0, 1.0)),
                    kind: Default::default(),
                },
                PathNode {
                    p: Point::new(5.0, 0.0),
                    h_in: Some(Point::new(4.0, 1.0)),
                    h_out: None,
                    kind: kasnak_core::NodeKind::Smooth,
                },
            ],
            closed: true,
        }],
    };
    let shapes = vec![
        Shape::Path { path: curve.clone() },
        Shape::Column {
            rail_a: curve.clone(),
            rail_b: curve.clone(),
            rungs: vec![[Point::ZERO, Point::new(1.0, 1.0)]],
        },
        Shape::Points { points: vec![Point::new(1.0, 2.0)] },
        Shape::Text(TextSpec::default()),
        Shape::Text(TextSpec {
            font: FontRef::System { family: "Arial".into(), bold: true, italic: false },
            baseline: Baseline::Arc { radius: 30.0, clockwise: false },
            ..Default::default()
        }),
        Shape::Text(TextSpec {
            font: FontRef::Embedded { asset: "assets/font.ttf".into() },
            baseline: Baseline::Circle { radius: 20.0 },
            ..Default::default()
        }),
        Shape::Text(TextSpec { baseline: Baseline::Path { path: curve.clone() }, ..Default::default() }),
        Shape::Stitches {
            stitches: [
                CmdKind::Stitch,
                CmdKind::Jump,
                CmdKind::Trim,
                CmdKind::ColorChange,
                CmdKind::Stop,
                CmdKind::End,
            ]
            .into_iter()
            .map(|k| StitchCmd::new(1.0, 2.0, k))
            .collect(),
        },
    ];
    let stitches = vec![
        StitchKind::Run(RunParams::default()),
        StitchKind::Satin(SatinParams::default()),
        StitchKind::Fill(FillParams::default()),
        StitchKind::Contour(ContourParams::default()),
        StitchKind::Applique(AppliqueParams::default()),
        StitchKind::Manual,
        StitchKind::Imported,
    ];
    let underlays = [
        Underlay::Auto,
        Underlay::None,
        Underlay::Manual {
            layers: [
                UnderlayKind::CenterRun,
                UnderlayKind::EdgeRun,
                UnderlayKind::ZigZag,
                UnderlayKind::DoubleZigZag,
                UnderlayKind::Tatami,
            ]
            .into_iter()
            .map(|kind| UnderlayLayer { kind, ..Default::default() })
            .collect(),
        },
    ];
    for (i, shape) in shapes.into_iter().enumerate() {
        let mut o = Object::new(shape, stitches[i % stitches.len()].clone(), i % 3);
        o.underlay = underlays[i % underlays.len()].clone();
        o.locks = LockSettings {
            style: [LockStyle::BackAndForth, LockStyle::Triangle, LockStyle::None][i % 3],
            ..Default::default()
        };
        if i % 2 == 0 {
            o.transform = kasnak_core::Affine::rotate(0.5);
            o.entry = Some(Point::new(1.0, 1.0));
            o.exit = Some(Point::new(2.0, 2.0));
        }
        d.objects.push(o.with_name(format!("object {i}")));
    }
    for (i, s) in stitches.into_iter().enumerate() {
        d.objects.push(Object::new(Shape::Points { points: vec![] }, s, i));
    }
    // Optional values set (numbers instead of null).
    d.objects.push(Object::new(
        Shape::Text(TextSpec { angle_deg: Some(10.0), ..Default::default() }),
        StitchKind::Satin(SatinParams { centre_line: true, angle_deg: Some(30.0), ..Default::default() }),
        0,
    ));
    // Tartan (FS-20) and multicolour satin lanes (OS-15).
    d.objects.push(Object::new(
        Shape::Points { points: vec![] },
        StitchKind::Tartan(kasnak_core::TartanParams::default()),
        0,
    ));
    let lanes = vec![
        kasnak_core::SatinLane { thread: 1, fraction: 0.5 },
        kasnak_core::SatinLane { thread: 2, fraction: 0.5 },
    ];
    d.objects.push(Object::new(
        Shape::Points { points: vec![] },
        StitchKind::Satin(SatinParams { lanes, ..Default::default() }),
        0,
    ));
    // Ripple (MA-12).
    d.objects.push(Object::new(
        Shape::Points { points: vec![] },
        StitchKind::Ripple(kasnak_core::RippleParams { spiral: true, repeats: 3, ..Default::default() }),
        0,
    ));
    // Canvas comments: one with every member, one with only the required ones.
    let comment = |object, resolved, author, created| kasnak_core::Comment {
        id: kasnak_core::ObjectId::new_v4(),
        at: Point::new(1.0, 2.0),
        text: "make this brighter".into(),
        object,
        resolved,
        author,
        created,
    };
    let first = d.objects[0].id;
    d.comments.push(comment(
        Some(first),
        true,
        kasnak_core::CommentAuthor::Assistant,
        Some("2026-12-13T10:00:00Z".into()),
    ));
    d.comments.push(comment(None, false, kasnak_core::CommentAuthor::User, None));
    d
}

#[test]
fn schema_is_valid_json_with_resolvable_refs() {
    let schema: Value = serde_json::from_str(SCHEMA).expect("kas.schema.json is valid JSON");
    let v = Validator { root: &schema };
    fn walk(v: &Validator, node: &Value) {
        match node {
            Value::Object(m) => {
                if let Some(r) = m.get("$ref").and_then(Value::as_str) {
                    v.resolve(r);
                }
                m.values().for_each(|c| walk(v, c));
            }
            Value::Array(a) => a.iter().for_each(|c| walk(v, c)),
            _ => {}
        }
    }
    walk(&v, &schema);
}

#[test]
fn serialized_designs_match_the_schema() {
    let schema: Value = serde_json::from_str(SCHEMA).unwrap();
    let v = Validator { root: &schema };
    for design in [Design::new(), Design::default(), rich_design()] {
        let json = serde_json::to_value(&design).unwrap();
        let mut errors = Vec::new();
        v.validate(&schema, &json, "design", &mut errors);
        assert!(errors.is_empty(), "schema mismatch:\n{}", errors.join("\n"));
    }
    // The schema also accepts minimal documents (defaults apply).
    let mut errors = Vec::new();
    v.validate(&schema, &serde_json::json!({}), "design", &mut errors);
    let minimal = serde_json::json!({ "objects": [ { "id": "6f1b1c2e-8b7a-4c55-9f61-0c7a2c3f9e10", "thread": 0,
        "shape": { "type": "points", "points": [] }, "stitch": { "type": "satin" } } ] });
    v.validate(&schema, &minimal, "minimal", &mut errors);
    assert!(errors.is_empty(), "{errors:?}");
    serde_json::from_value::<Design>(minimal).unwrap();

    // And rejects obviously wrong ones.
    let bad = serde_json::json!({ "objects": [ { "id": "x", "thread": -1, "shape": { "type": "blob" }, "stitch": {} } ] });
    let mut errors = Vec::new();
    v.validate(&schema, &bad, "bad", &mut errors);
    assert!(errors.len() >= 3, "{errors:?}");

    // Strict mode: an undocumented member is reported (this is what catches schema drift).
    let mut json = serde_json::to_value(rich_design()).unwrap();
    json["objects"][0]["stitch"]["new_param"] = serde_json::json!(1);
    let mut errors = Vec::new();
    v.validate(&schema, &json, "design", &mut errors);
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert!(errors[0].contains("oneOf"), "{errors:?}");
}

#[test]
fn manifest_matches_the_schema() {
    let schema: Value = serde_json::from_str(SCHEMA).unwrap();
    let v = Validator { root: &schema };
    let m = kasnak_file::Manifest::current(Some("2026-10-17T00:00:00Z".into()));
    let mut errors = Vec::new();
    v.validate(v.resolve("#/$defs/Manifest"), &serde_json::to_value(&m).unwrap(), "manifest", &mut errors);
    assert!(errors.is_empty(), "{errors:?}");

    // A manifest written with a full metadata section (every member set).
    let mut d = rich_design();
    d.meta.author = "A".into();
    d.settings.hoop = Some("h".into());
    let pattern = kasnak_core::StitchPattern {
        commands: vec![StitchCmd::new(0.0, 0.0, CmdKind::Stitch), StitchCmd::new(1.0, 2.0, CmdKind::Stitch)],
        threads: vec![Thread { brand: Some("B".into()), code: Some("1".into()), ..Thread::default() }],
        name: String::new(),
    };
    let meta = kasnak_file::KasMetadata::from_pattern(&pattern);
    let bytes =
        kasnak_file::save_kas_with_metadata(&d, None, &kasnak_file::KasExtras::default(), &meta).unwrap();
    let manifest = serde_json::to_value(kasnak_file::read_manifest(&bytes).unwrap()).unwrap();
    let section = manifest["metadata"].as_object().unwrap();
    assert_eq!(section.len(), 13, "every metadata member is written: {section:?}");
    let mut errors = Vec::new();
    v.validate(v.resolve("#/$defs/Manifest"), &manifest, "manifest", &mut errors);
    assert!(errors.is_empty(), "{errors:?}");
}
