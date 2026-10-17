//! Forward compatibility: data in a `.kas` file that this version does not understand.
//!
//! When a file written by a newer Kasnak (or another tool) is opened, `design.json` may
//! contain members that `kasnak-core` does not know. They are found by comparing the raw JSON
//! with the JSON re-serialised from the parsed [`Design`](kasnak_core::Design): every member
//! present in the raw document but missing from the round trip is "unknown". The unknown
//! members are kept in a sparse tree ([`UnknownTree`]) and merged back into the JSON on save.
//!
//! Matching rules when merging into the (possibly edited) design:
//! - objects: unknown members are inserted only where the new JSON does not have that key;
//! - tagged enums (`"type"`, `"mode"`, `"source"`): if the tag changed (e.g. the stitch type
//!   went from fill to satin), the old unknown members of that subtree are dropped;
//! - arrays of objects with an `"id"` (design objects) are matched by id, so reordering,
//!   inserting and deleting objects keeps unknown members with the right object; other
//!   arrays (palette, paths, …) are matched by position.

use serde_json::{Map, Value};

/// Keys that carry serde enum tags in the Kasnak model.
const TAG_KEYS: [&str; 3] = ["type", "mode", "source"];

/// Sparse tree of unknown JSON members.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum UnknownTree {
    Object {
        /// Enum tags of the original object; merging requires the same tags.
        tags: Vec<(String, Value)>,
        /// Unknown members with their full values.
        fields: Vec<(String, Value)>,
        /// Known members that contain unknown members deeper down.
        children: Vec<(String, UnknownTree)>,
    },
    Array {
        items: Vec<(ItemKey, UnknownTree)>,
    },
}

/// How an array element is matched when merging.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum ItemKey {
    Index(usize),
    Id(String),
}

fn item_id(v: &Value) -> Option<&str> {
    v.get("id").and_then(Value::as_str)
}

/// Members of `raw` that are missing from `known` (the re-serialised document).
pub(crate) fn diff(raw: &Value, known: &Value) -> Option<UnknownTree> {
    match (raw, known) {
        (Value::Object(r), Value::Object(k)) => {
            let mut fields = Vec::new();
            let mut children = Vec::new();
            for (key, rv) in r {
                match k.get(key) {
                    None => fields.push((key.clone(), rv.clone())),
                    Some(kv) => {
                        if let Some(sub) = diff(rv, kv) {
                            children.push((key.clone(), sub));
                        }
                    }
                }
            }
            if fields.is_empty() && children.is_empty() {
                return None;
            }
            let tags =
                TAG_KEYS.iter().filter_map(|t| r.get(*t).map(|v| ((*t).to_string(), v.clone()))).collect();
            Some(UnknownTree::Object { tags, fields, children })
        }
        (Value::Array(r), Value::Array(k)) => {
            let items: Vec<_> = r
                .iter()
                .zip(k.iter())
                .enumerate()
                .filter_map(|(i, (rv, kv))| {
                    let key = match item_id(rv) {
                        Some(id) => ItemKey::Id(id.to_owned()),
                        None => ItemKey::Index(i),
                    };
                    diff(rv, kv).map(|sub| (key, sub))
                })
                .collect();
            if items.is_empty() { None } else { Some(UnknownTree::Array { items }) }
        }
        _ => None,
    }
}

/// Insert the unknown members of `tree` into `target` (see the module docs for the rules).
pub(crate) fn merge(target: &mut Value, tree: &UnknownTree) {
    match (target, tree) {
        (Value::Object(t), UnknownTree::Object { tags, fields, children }) => {
            if tags.iter().any(|(k, v)| t.get(k) != Some(v)) {
                return;
            }
            for (k, v) in fields {
                t.entry(k.clone()).or_insert_with(|| v.clone());
            }
            for (k, child) in children {
                if let Some(tv) = t.get_mut(k) {
                    merge(tv, child);
                }
            }
        }
        (Value::Array(t), UnknownTree::Array { items }) => {
            for (key, child) in items {
                let slot = match key {
                    ItemKey::Index(i) => t.get_mut(*i),
                    ItemKey::Id(id) => t.iter_mut().find(|v| item_id(v) == Some(id.as_str())),
                };
                if let Some(slot) = slot {
                    merge(slot, child);
                }
            }
        }
        _ => {}
    }
}

/// Human-readable paths of all unknown members (`objects[<id>].foo`, `meta.bar`, …).
pub(crate) fn paths(tree: &UnknownTree, prefix: &str, out: &mut Vec<String>) {
    match tree {
        UnknownTree::Object { fields, children, .. } => {
            let join = |k: &str| if prefix.is_empty() { k.to_string() } else { format!("{prefix}.{k}") };
            for (k, _) in fields {
                out.push(join(k));
            }
            for (k, child) in children {
                paths(child, &join(k), out);
            }
        }
        UnknownTree::Array { items } => {
            for (key, child) in items {
                let p = match key {
                    ItemKey::Index(i) => format!("{prefix}[{i}]"),
                    ItemKey::Id(id) => format!("{prefix}[{id}]"),
                };
                paths(child, &p, out);
            }
        }
    }
}

/// Everything in a loaded `.kas` file that the current version does not interpret, so a
/// load → save cycle keeps it. Obtain it from [`load_kas_file`](crate::load_kas_file) and pass
/// it to [`save_kas_with_extras`](crate::save_kas_with_extras).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct KasExtras {
    pub(crate) unknown_design: Option<UnknownTree>,
    pub(crate) manifest_extra: Map<String, Value>,
    /// Defaults generation of the loaded file (kept on save unless the caller overrides it).
    pub(crate) defaults_version: Option<u32>,
    /// Other zip entries (e.g. `assets/...` or entries added by newer versions), kept verbatim
    /// as `(name, bytes)`. `cache/` entries are never kept (they would be stale).
    pub entries: Vec<(String, Vec<u8>)>,
}

impl KasExtras {
    /// True when there is nothing to preserve.
    pub fn is_empty(&self) -> bool {
        self.unknown_design.is_none() && self.manifest_extra.is_empty() && self.entries.is_empty()
    }

    /// True when `design.json` contained members this version does not know.
    pub fn has_unknown_fields(&self) -> bool {
        self.unknown_design.is_some()
    }

    /// Paths of the unknown `design.json` members, e.g. `objects[<uuid>].glow` or
    /// `settings.future_option` (for diagnostics and tests).
    pub fn unknown_field_paths(&self) -> Vec<String> {
        let mut out = Vec::new();
        if let Some(t) = &self.unknown_design {
            paths(t, "", &mut out);
        }
        out
    }

    /// Generation of stitch defaults recorded in the loaded file (`None` for a new design).
    pub fn defaults_version(&self) -> Option<u32> {
        self.defaults_version
    }

    /// Unknown members of `manifest.json`.
    pub fn manifest_extra(&self) -> &Map<String, Value> {
        &self.manifest_extra
    }

    /// Merge the unknown `design.json` members into a serialised design.
    pub(crate) fn apply_to_design(&self, design_json: &mut Value) {
        if let Some(t) = &self.unknown_design {
            merge(design_json, t);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn diff_and_merge() {
        let raw = json!({
            "a": 1, "x": "unknown",
            "objects": [ {"id": "A", "v": 1, "extra": true}, {"id": "B", "v": 2} ],
            "palette": [ {"color": "#000000"}, {"color": "#ffffff", "lab": [100, 0, 0]} ],
            "stitch": {"type": "fill", "angle": 3, "fancy": 9}
        });
        let known = json!({
            "a": 1,
            "objects": [ {"id": "A", "v": 1}, {"id": "B", "v": 2} ],
            "palette": [ {"color": "#000000"}, {"color": "#ffffff"} ],
            "stitch": {"type": "fill", "angle": 3}
        });
        let tree = diff(&raw, &known).unwrap();
        let mut p = Vec::new();
        paths(&tree, "", &mut p);
        p.sort();
        assert_eq!(p, vec!["objects[A].extra", "palette[1].lab", "stitch.fancy", "x"]);

        // Unchanged document: merge restores the raw JSON exactly.
        let mut same = known.clone();
        merge(&mut same, &tree);
        assert_eq!(same, raw);

        // Objects reordered, stitch type changed, existing keys win.
        let mut edited = json!({
            "a": 2, "x": "mine",
            "objects": [ {"id": "B", "v": 2}, {"id": "A", "v": 5} ],
            "palette": [ {"color": "#000000"}, {"color": "#ffffff"} ],
            "stitch": {"type": "satin", "angle": 3}
        });
        merge(&mut edited, &tree);
        assert_eq!(edited["x"], "mine");
        assert_eq!(edited["objects"][1]["extra"], true);
        assert!(edited["objects"][0].get("extra").is_none());
        assert!(edited["stitch"].get("fancy").is_none());
        assert_eq!(edited["palette"][1]["lab"], json!([100, 0, 0]));
    }

    #[test]
    fn no_unknowns() {
        let v = json!({"a": [1, 2, {"b": null}]});
        assert!(diff(&v, &v).is_none());
    }
}
