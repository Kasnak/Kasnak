//! The design document.

use crate::object::{Object, ObjectId};
use crate::thread::Thread;
use serde::{Deserialize, Serialize};

/// Version of the `design.json` schema inside `.kas` files.
pub const DESIGN_FORMAT_VERSION: u32 = 1;

/// Descriptive metadata.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DesignMeta {
    pub name: String,
    pub author: String,
    pub notes: String,
    /// RFC 3339 timestamp.
    pub created: Option<String>,
    /// RFC 3339 timestamp.
    pub modified: Option<String>,
}

/// Design-wide settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DesignSettings {
    /// Machine profile id (see `defaults::builtin_machines`).
    pub machine: String,
    /// Hoop id within the machine profile, if chosen.
    pub hoop: Option<String>,
    /// Fabric profile id (see `defaults::builtin_fabrics`).
    pub fabric: String,
    /// Same-color gaps up to this length are connected with a (hidden) travel run (mm).
    pub travel_threshold: f64,
    /// Jumps at least this long get a trim (mm). Overrides the machine default when set.
    pub trim_threshold: Option<f64>,
    /// Preferred thread chart id for color matching (see `kasnak-threads`).
    pub thread_chart: Option<String>,
    /// Generation defaults this design was made with (`defaults::DEFAULTS_VERSION`). Files
    /// written before the field existed load as version 1 (the first defaults), not the
    /// current version.
    #[serde(default = "first_defaults_version")]
    pub defaults_version: u32,
}

fn first_defaults_version() -> u32 {
    1
}

impl Default for DesignSettings {
    fn default() -> Self {
        DesignSettings {
            machine: "generic-vp3".into(),
            hoop: None,
            fabric: "woven-cotton".into(),
            travel_threshold: 2.0,
            trim_threshold: None,
            thread_chart: None,
            defaults_version: crate::defaults::DEFAULTS_VERSION,
        }
    }
}

/// An embroidery design: objects (in sewing order), their threads and settings.
///
/// Coordinate origin: the design origin `(0, 0)` is the **centre of the hoop**; machine
/// formats are written relative to it (most formats store designs centred on the origin).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Design {
    #[serde(default)]
    pub meta: DesignMeta,
    #[serde(default)]
    pub settings: DesignSettings,
    /// Threads used by objects (`Object::thread` indexes into this list).
    #[serde(default)]
    pub palette: Vec<Thread>,
    /// Objects in sewing order.
    #[serde(default)]
    pub objects: Vec<Object>,
    /// Optional tracing image shown under the design (never stitched).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backdrop: Option<Backdrop>,
}

/// A tracing image placed under the design (PLAN.md D-36). The image bytes are a `.kas`
/// asset (`assets/<asset>`), kept by the engine outside the design JSON.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Backdrop {
    /// Asset name, e.g. `"backdrop-3f2a….png"` (content-addressed).
    pub asset: String,
    /// Centre of the image in design coordinates (mm).
    pub center: crate::geom::Point,
    /// Displayed size (mm).
    pub width: f64,
    pub height: f64,
    /// Rotation (degrees, clockwise on screen).
    pub rotation_deg: f64,
    /// 0 = invisible, 1 = opaque.
    pub opacity: f64,
    pub visible: bool,
    /// Locked backdrops ignore clicks on the canvas.
    pub locked: bool,
}

impl Default for Backdrop {
    fn default() -> Self {
        Backdrop {
            asset: String::new(),
            center: crate::geom::Point::ZERO,
            width: 100.0,
            height: 100.0,
            rotation_deg: 0.0,
            opacity: 0.5,
            visible: true,
            locked: true,
        }
    }
}

impl Default for Design {
    fn default() -> Self {
        Design::new()
    }
}

impl Design {
    /// Empty design with the default palette.
    pub fn new() -> Self {
        Design {
            meta: DesignMeta { name: "Untitled".into(), ..Default::default() },
            settings: DesignSettings::default(),
            palette: crate::defaults::default_palette(),
            objects: Vec::new(),
            backdrop: None,
        }
    }

    pub fn object(&self, id: ObjectId) -> Option<&Object> {
        self.objects.iter().find(|o| o.id == id)
    }

    pub fn object_mut(&mut self, id: ObjectId) -> Option<&mut Object> {
        self.objects.iter_mut().find(|o| o.id == id)
    }

    pub fn object_index(&self, id: ObjectId) -> Option<usize> {
        self.objects.iter().position(|o| o.id == id)
    }

    /// Thread of an object, falling back to black for invalid indices.
    pub fn thread_of(&self, object: &Object) -> Thread {
        self.palette
            .get(object.thread)
            .cloned()
            .unwrap_or_else(|| Thread::new(crate::thread::Rgb::new(0, 0, 0), "Black"))
    }

    /// Append `threads` to the palette and return the index mapping
    /// (`mapping[i]` = new palette index of `threads[i]`). Identical threads (same color,
    /// name, brand and code) are reused; a thread that only shares the color with an existing
    /// entry is added, so brand/catalogue information is never lost.
    pub fn merge_threads(&mut self, threads: &[Thread]) -> Vec<usize> {
        threads
            .iter()
            .map(|t| {
                if let Some(i) = self.palette.iter().position(|p| p == t) {
                    i
                } else {
                    self.palette.push(t.clone());
                    self.palette.len() - 1
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::object::Shape;
    use crate::params::{FillParams, StitchKind};
    use crate::path::Path;

    #[test]
    fn design_json_roundtrip() {
        let mut d = Design::new();
        d.objects.push(Object::new(
            Shape::Path { path: Path::rect(0.0, 0.0, 20.0, 10.0) },
            StitchKind::Fill(FillParams::default()),
            1,
        ));
        let json = serde_json::to_string_pretty(&d).unwrap();
        let back: Design = serde_json::from_str(&json).unwrap();
        assert_eq!(d, back);
        assert!(json.contains("\"type\": \"fill\""));
    }

    #[test]
    fn merge_threads_keeps_brand_information() {
        let mut d = Design::new();
        let red = d.palette[2].clone();
        let mut poppy = Thread::new(red.color, "Poppy");
        poppy.brand = Some("Isacord 40".into());
        poppy.code = Some("1902".into());
        let map = d.merge_threads(&[red.clone(), poppy.clone(), poppy.clone()]);
        assert_eq!(map[0], 2, "identical thread reused");
        assert_eq!(map[1], map[2]);
        assert_eq!(d.palette[map[1]], poppy, "same color, different thread: kept");
    }

    #[test]
    fn missing_fields_get_defaults() {
        let json = r#"{ "objects": [ { "id": "6f1b1c2e-8b7a-4c55-9f61-0c7a2c3f9e10", "thread": 0,
            "shape": { "type": "points", "points": [] }, "stitch": { "type": "satin" } } ] }"#;
        let d: Design = serde_json::from_str(json).unwrap();
        match &d.objects[0].stitch {
            StitchKind::Satin(p) => assert_eq!(p.spacing, 0.4),
            other => panic!("{other:?}"),
        }
        assert!(d.objects[0].visible);
    }
}
