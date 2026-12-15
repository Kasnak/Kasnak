//! The design document.

use crate::object::{Object, ObjectId};
use crate::profile::{FabricProfile, Hoop, MachineProfile};
use crate::thread::{Rgb, Thread};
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
    /// A user-defined hoop (HO-03, D-44), copied into the design so the file stays portable.
    /// Used instead of the machine's hoops when `hoop == Some(custom_hoop.id)`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub custom_hoop: Option<Hoop>,
    /// A user-defined fabric profile (EF-18, D-44), copied into the design. Used instead of
    /// the built-in fabrics when `fabric == custom_fabric.id`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub custom_fabric: Option<FabricProfile>,
    /// Where sewing starts (SQ-11). `Auto` = at the first object's entry (old behaviour).
    #[serde(skip_serializing_if = "Anchor::is_auto")]
    pub start: Anchor,
    /// Where sewing ends (SQ-11). `Auto` = at the last object's exit (old behaviour).
    #[serde(skip_serializing_if = "Anchor::is_auto")]
    pub end: Anchor,
    /// Longest stitch of hidden travel runs (mm, SQ-07). Default 2.5.
    #[serde(default = "default_travel_length")]
    pub travel_length: f64,
    /// Fabric (background) colour of the main colorway, for previews, worksheets and AI colour
    /// choices (CO-08). `None` = the app's default fabric colour.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fabric_color: Option<Rgb>,
    /// Needle assignment for multi-needle machines (CO-14): `needles[slot]` = needle number for
    /// palette slot `slot` (1-based; 0 or missing = not assigned). Shown on worksheets; writers
    /// use it where a format stores needles.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub needles: Vec<u8>,
    /// A user-defined machine profile (OU-03, D-44), copied into the design. Used instead of the
    /// built-in machines when `machine == custom_machine.id`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub custom_machine: Option<MachineProfile>,
    /// Basting run around the design (HO-10, D-58): tacks fabric to stabiliser. Default off.
    #[serde(skip_serializing_if = "Basting::is_off")]
    pub basting: Basting,
    /// Distance of the basting run outside the design (mm). Default 5.
    #[serde(default = "default_basting_margin")]
    pub basting_margin: f64,
    /// Multi-hooping settings (HO-07…HO-09, D-58); used when `Design::hoopings` is not empty.
    #[serde(skip_serializing_if = "HoopingSettings::is_default")]
    pub hooping: HoopingSettings,
    /// Free-standing lace design (SP-02, D-60): validation checks every area is held by a
    /// lattice or neighbouring stitching; new fills default to a lace-friendly base.
    #[serde(skip_serializing_if = "is_false")]
    pub lace: bool,
    /// "Sew exactly as listed": `Some(true)` sews objects in list order; `Some(false)` lets the
    /// planner join same-thread colour blocks where nothing sewn between them overlaps them.
    /// `None` = by defaults version: grouped from defaults 6 on, as listed before (D-45).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sew_as_listed: Option<bool>,
}

fn default_basting_margin() -> f64 {
    5.0
}

/// When the basting run is sewn (HO-10).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Basting {
    #[default]
    Off,
    /// First, in its own colour block.
    First,
    /// Sewn first in the first thread, followed by a machine stop (no colour change), so the
    /// operator can check the fabric before the design starts.
    BeforeFirstStop,
}

impl Basting {
    pub fn is_off(&self) -> bool {
        matches!(self, Basting::Off)
    }
}

/// How a design larger than the hoop is split over several hoopings (HO-07…HO-09, D-58).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HoopingSettings {
    /// Overlap of objects split between hoopings (mm), so the parts interlock after pull.
    pub overlap: f64,
    /// Prefer split lines along colour edges / gaps instead of cutting through areas.
    pub prefer_edges: bool,
    /// Sew crosshair registration marks for aligning the next hooping.
    pub registration_marks: bool,
    /// Baste every hooping (in addition to `DesignSettings::basting`).
    pub baste_each: bool,
}

impl Default for HoopingSettings {
    fn default() -> Self {
        HoopingSettings { overlap: 2.0, prefer_edges: true, registration_marks: true, baste_each: true }
    }
}

impl HoopingSettings {
    pub fn is_default(&self) -> bool {
        *self == HoopingSettings::default()
    }
}

/// One hooping of a multi-hoop design (HO-07, D-58): where the hoop sits on the design.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Hooping {
    pub id: GroupId,
    #[serde(default)]
    pub name: String,
    /// The hoop (a copy, so the design stays portable).
    pub hoop: Hoop,
    /// Hoop centre in design coordinates (mm).
    pub center: crate::geom::Point,
    /// Hoop rotation (degrees, clockwise).
    #[serde(default)]
    pub rotation_deg: f64,
}

/// A reusable motif or fill pattern (OS-09, FS-07, FS-10, D-60), embedded in the design.
/// Built-in motifs ("builtin:…") come from the stitch library and are not stored here.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Motif {
    /// Id referenced by stitch parameters (not starting with "builtin:").
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub kind: MotifKind,
    /// The motif drawing in a unit box (x 0..1 = one motif length, y −0.5..0.5 across), as run
    /// lines; for patterns, the lines of one tile (x, y in 0..1) along which needle points align.
    pub path: crate::path::Path,
}

/// What a [`Motif`] is used for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MotifKind {
    /// A small line drawing repeated by motif runs and fills.
    #[default]
    Motif,
    /// A needle-point pattern tile for patterned fills.
    Pattern,
}

/// Personalisation list (LT-22, D-56): one row per variant; columns are placeholder names.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Roster {
    pub columns: Vec<String>,
    /// `rows[r][c]` = value of column `c` in variant `r` (missing cells = the preview text).
    pub rows: Vec<Vec<String>>,
}

/// Copies kept in sync with a source object (AR-18…AR-20, D-59). Copies are ordinary objects
/// (own sewing order); the engine rewrites their shape, stitch settings and thread from the
/// source after every change. Unlinking keeps them as independent objects.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Link {
    pub id: GroupId,
    pub source: ObjectId,
    /// Copy objects, in the order the kind defines (e.g. wreath positions 1…count-1).
    pub copies: Vec<ObjectId>,
    pub kind: LinkKind,
    /// Copies follow the source's thread (else each keeps its own).
    #[serde(default = "default_true_design")]
    pub sync_thread: bool,
}

fn default_true_design() -> bool {
    true
}

/// How linked copies are placed (D-59).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum LinkKind {
    /// Mirror symmetry around `centre` (AR-18): horizontal = mirrored left/right, vertical =
    /// mirrored top/bottom, both = three copies.
    Mirror { axis: MirrorAxis, centre: crate::geom::Point },
    /// Wreath / kaleidoscope (AR-19): `count` positions around `centre`, every other one
    /// mirrored when `kaleidoscope`.
    Wreath {
        count: u32,
        centre: crate::geom::Point,
        #[serde(default)]
        kaleidoscope: bool,
    },
    /// Grid array (AR-20).
    Array { rows: u32, cols: u32, dx: f64, dy: f64 },
}

/// Mirror axis of a [`LinkKind::Mirror`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MirrorAxis {
    Horizontal,
    Vertical,
    Both,
}

/// Objects sewn as one routed unit (SQ-09 branching, SQ-10 redwork, D-61). They stay
/// editable; the planner routes them together with hidden travel and no trims.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BranchUnit {
    pub id: GroupId,
    pub members: Vec<ObjectId>,
    /// Redwork: one route over run lines that ends where it started (doubled segments hidden).
    #[serde(default)]
    pub redwork: bool,
}

/// A named set of stitch settings (CU-07, D-61), shared with the design.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NamedStyle {
    pub id: String,
    pub name: String,
    pub stitch: crate::params::StitchKind,
    #[serde(default)]
    pub underlay: crate::params::Underlay,
    #[serde(default)]
    pub locks: crate::params::LockSettings,
}

fn first_defaults_version() -> u32 {
    1
}

fn default_travel_length() -> f64 {
    2.5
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
            custom_hoop: None,
            custom_fabric: None,
            start: Anchor::Auto,
            end: Anchor::Auto,
            travel_length: default_travel_length(),
            fabric_color: None,
            needles: Vec::new(),
            custom_machine: None,
            basting: Basting::Off,
            basting_margin: default_basting_margin(),
            hooping: HoopingSettings::default(),
            lace: false,
            sew_as_listed: None,
        }
    }
}

impl DesignSettings {
    /// Does the planner join same-thread colour blocks (see [`DesignSettings::sew_as_listed`])?
    pub fn groups_colors(&self) -> bool {
        !self.sew_as_listed.unwrap_or(self.defaults_version < 6)
    }
}

/// Start or end point of the whole design (SQ-11).
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Anchor {
    /// First object's entry / last object's exit.
    #[default]
    Auto,
    /// The hoop centre (design origin).
    Centre,
    /// A chosen point (design mm).
    Point { at: crate::geom::Point },
}

impl Anchor {
    pub fn is_auto(&self) -> bool {
        matches!(self, Anchor::Auto)
    }
}

/// Group identifier.
pub type GroupId = uuid::Uuid;

/// A named group of objects (AR-08, D-43). Groups are an editing aid only: they never change
/// the sewing order (`Design::objects`), and an object belongs to at most one group (the
/// innermost). Groups nest through `parent`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Group {
    pub id: GroupId,
    #[serde(default)]
    pub name: String,
    /// Enclosing group, if nested.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<GroupId>,
    /// Objects directly in this group.
    #[serde(default)]
    pub members: Vec<ObjectId>,
    /// Collapsed in the sequence panel (UI state saved with the design).
    #[serde(default, skip_serializing_if = "is_false")]
    pub collapsed: bool,
}

fn is_false(b: &bool) -> bool {
    !*b
}

/// Orientation of a guide line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GuideOrientation {
    /// A horizontal line at y = `position`.
    Horizontal,
    /// A vertical line at x = `position`.
    Vertical,
}

/// A guide line (CV-05): never stitched, saved with the design.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Guide {
    pub orientation: GuideOrientation,
    /// Design mm.
    pub position: f64,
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
    /// Object groups (D-43); editing aid only, never affects sewing order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub groups: Vec<Group>,
    /// Guide lines (CV-05); never stitched.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub guides: Vec<Guide>,
    /// Alternative colour versions of the design (CO-08, D-49). The palette itself is the main
    /// colorway; each entry here overrides palette slots. Objects keep their palette indices.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub colorways: Vec<Colorway>,
    /// Hoopings of a design larger than one hoop (HO-07, D-58). Empty = one hooping.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hoopings: Vec<Hooping>,
    /// Motifs and fill patterns embedded in the design (D-60).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub motifs: Vec<Motif>,
    /// Personalisation list (LT-22, D-56).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub roster: Option<Roster>,
    /// Linked copies: symmetry, wreaths, arrays (D-59).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<Link>,
    /// Branching / redwork units (D-61).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub branches: Vec<BranchUnit>,
    /// Named stitch styles shared with the design (CU-07, D-61).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub styles: Vec<NamedStyle>,
    /// Issues the user decided to leave (wave Z, D-66): still reported by validation with
    /// `hidden: true`, but neither "Fix all" nor an AI agent touches them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hidden_issues: Vec<HiddenIssue>,
    /// Notes pinned on the canvas for the user and the AI assistant: never sewn, exported,
    /// rendered or counted.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub comments: Vec<Comment>,
}

/// Comment identifier.
pub type CommentId = uuid::Uuid;

/// Who wrote a [`Comment`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommentAuthor {
    #[default]
    User,
    Assistant,
}

/// A note pinned on the canvas. Its number on the canvas is its position in
/// `Design::comments` + 1.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Comment {
    pub id: CommentId,
    /// Pin position (design mm). Follows the attached object when the object moves.
    pub at: crate::geom::Point,
    #[serde(default)]
    pub text: String,
    /// The object the comment is about (`None` = pinned on the design). Deleting the object
    /// detaches the comment; it stays where it was.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub object: Option<ObjectId>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub resolved: bool,
    #[serde(default)]
    pub author: CommentAuthor,
    /// RFC 3339 time it was written, when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created: Option<String>,
}

/// One hidden validation issue: its warning code and the object it is about (`None` for a
/// design-wide issue such as the hoop fit).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HiddenIssue {
    pub code: String,
    #[serde(default)]
    pub object: Option<ObjectId>,
}

/// An alternative colour version of a design (CO-08, D-49).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Colorway {
    pub name: String,
    /// `threads[slot]` replaces palette slot `slot`; `None` or a missing entry = same as the
    /// palette. Entries beyond the palette length are ignored.
    pub threads: Vec<Option<Thread>>,
    /// Fabric colour of this version; `None` = `settings.fabric_color`.
    pub fabric_color: Option<Rgb>,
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
            groups: Vec::new(),
            guides: Vec::new(),
            colorways: Vec::new(),
            hoopings: Vec::new(),
            motifs: Vec::new(),
            roster: None,
            links: Vec::new(),
            branches: Vec::new(),
            styles: Vec::new(),
            hidden_issues: Vec::new(),
            comments: Vec::new(),
        }
    }

    /// Keep groups consistent with the objects: drop member ids that no longer exist, parents
    /// that no longer exist or would form a cycle, and groups left with no members and no
    /// child groups. Engines call this after removing objects or replacing groups.
    pub fn prune_groups(&mut self) {
        let ids: std::collections::HashSet<ObjectId> = self.objects.iter().map(|o| o.id).collect();
        let mut seen_member = std::collections::HashSet::new();
        for g in &mut self.groups {
            // An object belongs to at most one group: the first listing wins.
            g.members.retain(|m| ids.contains(m) && seen_member.insert(*m));
        }
        loop {
            let group_ids: std::collections::HashSet<GroupId> = self.groups.iter().map(|g| g.id).collect();
            let parent_of: std::collections::HashMap<GroupId, Option<GroupId>> =
                self.groups.iter().map(|g| (g.id, g.parent)).collect();
            for g in &mut self.groups {
                if let Some(p) = g.parent {
                    // Missing parent, or a cycle back to this group → make it top level.
                    let mut cur = Some(p);
                    let mut steps = 0;
                    let mut bad = false;
                    while let Some(c) = cur {
                        if !group_ids.contains(&c) || c == g.id || steps > group_ids.len() {
                            bad = true;
                            break;
                        }
                        cur = parent_of.get(&c).copied().flatten();
                        steps += 1;
                    }
                    if bad {
                        g.parent = None;
                    }
                }
            }
            let parents: std::collections::HashSet<GroupId> =
                self.groups.iter().filter_map(|g| g.parent).collect();
            let before = self.groups.len();
            self.groups.retain(|g| !g.members.is_empty() || parents.contains(&g.id));
            if self.groups.len() == before {
                break;
            }
        }
    }

    /// The palette as seen in colorway `index` (`None` or an unknown index = the main palette).
    pub fn colorway_palette(&self, index: Option<usize>) -> Vec<Thread> {
        let Some(cw) = index.and_then(|i| self.colorways.get(i)) else { return self.palette.clone() };
        self.palette
            .iter()
            .enumerate()
            .map(|(i, t)| cw.threads.get(i).cloned().flatten().unwrap_or_else(|| t.clone()))
            .collect()
    }

    /// Fabric colour of colorway `index` (`None` = main): the colorway's own, else the design's.
    pub fn colorway_fabric(&self, index: Option<usize>) -> Option<Rgb> {
        index.and_then(|i| self.colorways.get(i)).and_then(|c| c.fabric_color).or(self.settings.fabric_color)
    }

    /// The group an object belongs to directly, if any.
    pub fn group_of(&self, id: ObjectId) -> Option<&Group> {
        self.groups.iter().find(|g| g.members.contains(&id))
    }

    /// "Update to current defaults" (D-31, D-48, D-53): the commands that bring an older design
    /// to `defaults::DEFAULTS_VERSION`, as one batch the caller applies (one undo step). Besides
    /// the version, settings the user never changed move to the new defaults: satins still at
    /// the old fixed density get automatic spacing and push compensation, and lock stitches still
    /// at the old defaults get the new tie-in / tie-off. Values the user edited are kept. Returns
    /// an empty list when the design is already current.
    pub fn defaults_upgrade_commands(&self) -> Vec<crate::command::Command> {
        use crate::command::Command;
        use crate::params::{LockSettings, LockStyle, SatinParams, StitchKind};
        let target = crate::defaults::DEFAULTS_VERSION;
        if self.settings.defaults_version >= target {
            return Vec::new();
        }
        let old_locks = |l: &LockSettings| {
            l.style == LockStyle::BackAndForth
                && l.length == 0.7
                && l.count == 3
                && l.tie_off_style.is_none()
                && l.tie_off_length.is_none()
                && l.tie_off_count.is_none()
        };
        let new_locks = LockSettings::default();
        let new_satin = SatinParams::default();
        let mut commands = Vec::new();
        for o in &self.objects {
            let mut u = o.clone();
            if let StitchKind::Satin(p) = &mut u.stitch {
                if !p.auto_spacing && p.spacing == 0.4 {
                    p.auto_spacing = new_satin.auto_spacing;
                }
                if p.push_comp == Some(0.0) {
                    p.push_comp = new_satin.push_comp;
                }
            }
            if old_locks(&u.locks) {
                u.locks =
                    LockSettings { tie_in: u.locks.tie_in, tie_off: u.locks.tie_off, ..new_locks.clone() };
            }
            if u != *o {
                commands.push(Command::UpdateObject { object: u });
            }
        }
        let mut settings = self.settings.clone();
        settings.defaults_version = target;
        commands.push(Command::SetSettings { settings });
        vec![Command::Batch { commands, label: "Update to current defaults".into() }]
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
    /// entry is added, so brand/catalogue information is never lost. A plain color (an SVG, PDF
    /// or DXF color, named by its own hex code) has none to lose: it reuses the entry of that color.
    pub fn merge_threads(&mut self, threads: &[Thread]) -> Vec<usize> {
        threads
            .iter()
            .map(|t| {
                let plain = t.brand.is_none() && t.code.is_none() && t.name == t.color.to_hex();
                let same = self.palette.iter().position(|p| p == t);
                let reused = same.or_else(|| self.palette.iter().position(|p| plain && p.color == t.color));
                if let Some(i) = reused {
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
    fn merge_threads_reuses_the_color_of_a_plain_import() {
        let mut d = Design::new();
        let n = d.palette.len();
        let red = d.palette[2].color;
        let other = crate::thread::Rgb::new(1, 2, 3);
        let map = d.merge_threads(&[Thread::new(red, red.to_hex()), Thread::new(other, other.to_hex())]);
        assert_eq!(map, vec![2, n], "a color code reuses the red; a new color is added");
        assert_eq!(d.palette.len(), n + 1);
    }

    #[test]
    fn old_files_keep_old_behaviour_new_objects_get_new_defaults() {
        use crate::params::{CornerStyle, SatinParams};
        // An object saved before wave K2 (no auto_spacing / push_comp fields).
        let json = r#"{ "type": "satin", "spacing": 0.4, "pull_comp": 0.2 }"#;
        let old: StitchKind = serde_json::from_str(json).unwrap();
        let StitchKind::Satin(p) = old else { panic!() };
        assert!(!p.auto_spacing, "old satins keep fixed spacing");
        assert_eq!(p.push_comp, Some(0.0), "old satins keep push compensation off");
        assert_eq!(p.corner, CornerStyle::Fan);
        assert_eq!(p.layers, 1);
        let new = SatinParams::default();
        assert!(new.auto_spacing);
        assert_eq!(new.push_comp, None);
        // Old settings: no start/end/travel fields.
        let s: DesignSettings = serde_json::from_str(r#"{ "machine": "generic-vp3" }"#).unwrap();
        assert!(s.start.is_auto() && s.end.is_auto());
        assert_eq!(s.travel_length, 2.5);
        assert!(s.custom_hoop.is_none());
    }

    #[test]
    fn hidden_stitching_follows_the_design_unless_set() {
        use crate::params::{DensityProfile, DensityStop};
        let fill = Object::new(
            Shape::Path { path: Path::rect(0.0, 0.0, 9.0, 9.0) },
            StitchKind::Fill(FillParams::default()),
            0,
        );
        // A missing field loads as unset; unset is off before v6 (old designs sew as before), on from v6.
        let json = serde_json::to_string(&fill).unwrap();
        assert!(!json.contains("remove_overlaps") && !json.contains("skip_hidden_edge_run"));
        let back: Object = serde_json::from_str(&json).unwrap();
        assert_eq!((back.remove_overlaps, back.skip_hidden_edge_run), (None, None));
        assert!(!back.removes_overlaps(5) && !back.skips_hidden_edge_run(5));
        assert!(back.removes_overlaps(6) && back.skips_hidden_edge_run(6));
        // An explicit value wins either way and round-trips.
        let mut off = fill.clone();
        off.remove_overlaps = Some(false);
        let off: Object = serde_json::from_str(&serde_json::to_string(&off).unwrap()).unwrap();
        assert_eq!(off.remove_overlaps, Some(false));
        assert!(!off.removes_overlaps(6) && off.skips_hidden_edge_run(6));
        let old: Object =
            serde_json::from_str(&json.replace("\"thread\"", "\"remove_overlaps\":true,\"thread\"")).unwrap();
        assert!(old.removes_overlaps(1));
        // Shading (a gradient density) shows through: whole by default.
        let mut shade = fill.clone();
        let stops = vec![DensityStop { at: 0.0, factor: 1.0 }, DensityStop { at: 1.0, factor: 4.0 }];
        shade.stitch = StitchKind::Fill(FillParams {
            density_profile: Some(DensityProfile { stops }),
            ..Default::default()
        });
        assert!(shade.shows_through() && !shade.removes_overlaps(6) && !shade.skips_hidden_edge_run(6));
    }

    #[test]
    fn k2_fields_roundtrip() {
        use crate::object::Connector;
        use crate::params::{RoughEdge, RunParams, RunStyle};
        let mut d = Design::new();
        let mut o = Object::new(
            Shape::Path { path: Path::rect(0.0, 0.0, 20.0, 10.0) },
            StitchKind::Fill(FillParams { rough_edge: Some(RoughEdge::default()), ..Default::default() }),
            1,
        );
        o.connector = Connector::Stop;
        o.remove_overlaps = Some(true);
        o.angle_lines = vec![[crate::geom::Point::new(0.0, 0.0), crate::geom::Point::new(20.0, 10.0)]];
        d.objects.push(o);
        d.objects.push(Object::new(
            Shape::Path { path: Path::rect(0.0, 0.0, 5.0, 5.0) },
            StitchKind::Run(RunParams {
                style: RunStyle::Blanket { tooth_length: 2.0, spacing: 3.0, flip: true },
                ..Default::default()
            }),
            0,
        ));
        d.guides.push(Guide { orientation: GuideOrientation::Vertical, position: 12.5 });
        d.settings.start = Anchor::Centre;
        let json = serde_json::to_string(&d).unwrap();
        assert!(json.contains(r#""connector":"stop""#));
        assert!(json.contains(r#""type":"blanket""#));
        let back: Design = serde_json::from_str(&json).unwrap();
        assert_eq!(d, back);
        // Defaults are not written.
        let plain = serde_json::to_string(&Design::new()).unwrap();
        assert!(!plain.contains("groups") && !plain.contains("guides") && !plain.contains("\"start\""));
    }

    #[test]
    fn prune_groups_drops_stale_members_and_empty_groups() {
        let mut d = Design::new();
        let a = Object::new(Shape::Points { points: vec![] }, StitchKind::Manual, 0);
        let b = Object::new(Shape::Points { points: vec![] }, StitchKind::Manual, 0);
        let (ida, idb) = (a.id, b.id);
        d.objects = vec![a, b];
        let outer = uuid::Uuid::new_v4();
        let inner = uuid::Uuid::new_v4();
        let lonely = uuid::Uuid::new_v4();
        d.groups = vec![
            Group { id: outer, name: "outer".into(), parent: None, members: vec![], collapsed: false },
            Group {
                id: inner,
                name: "inner".into(),
                parent: Some(outer),
                members: vec![ida, idb],
                collapsed: false,
            },
            Group {
                id: lonely,
                name: "gone".into(),
                parent: Some(uuid::Uuid::new_v4()),
                members: vec![idb],
                collapsed: false,
            },
        ];
        d.prune_groups();
        assert_eq!(d.groups.len(), 2, "group whose only member is listed earlier is dropped");
        assert_eq!(d.group_of(idb).unwrap().id, inner);
        d.objects.retain(|o| o.id != ida && o.id != idb);
        d.prune_groups();
        assert!(d.groups.is_empty(), "outer had only the inner group, which became empty");
        // Cycles are broken instead of looping forever.
        let (g1, g2) = (uuid::Uuid::new_v4(), uuid::Uuid::new_v4());
        let c = Object::new(Shape::Points { points: vec![] }, StitchKind::Manual, 0);
        let idc = c.id;
        d.objects.push(c);
        d.groups = vec![
            Group { id: g1, name: String::new(), parent: Some(g2), members: vec![idc], collapsed: false },
            Group { id: g2, name: String::new(), parent: Some(g1), members: vec![], collapsed: false },
        ];
        d.prune_groups();
        assert!(d.groups.iter().any(|g| g.id == g1));
    }

    #[test]
    fn defaults_upgrade_changes_only_untouched_values() {
        use crate::command::Command;
        use crate::params::{LockSettings, LockStyle, SatinParams};
        // An object saved with v1 values (as an old file loads them).
        let v1_satin: SatinParams = serde_json::from_str(r#"{ "spacing": 0.4 }"#).unwrap();
        let v1_locks = LockSettings {
            style: LockStyle::BackAndForth,
            length: 0.7,
            count: 3,
            tie_off_style: None,
            tie_off_length: None,
            tie_off_count: None,
            ..LockSettings::default()
        };
        let mut d = Design::new();
        d.settings.defaults_version = 1;
        let mut untouched = Object::new(
            Shape::Path { path: Path::rect(0.0, 0.0, 5.0, 20.0) },
            StitchKind::Satin(v1_satin.clone()),
            0,
        );
        untouched.locks = v1_locks.clone();
        let mut edited = untouched.clone();
        edited.id = uuid::Uuid::new_v4();
        edited.stitch = StitchKind::Satin(SatinParams { spacing: 0.3, push_comp: Some(0.1), ..v1_satin });
        edited.locks = LockSettings { count: 4, ..v1_locks };
        d.objects = vec![untouched.clone(), edited.clone()];
        let cmds = d.defaults_upgrade_commands();
        let [Command::Batch { commands, .. }] = cmds.as_slice() else { panic!("one batch") };
        assert_eq!(commands.len(), 2, "one update (untouched object) + settings");
        let Command::UpdateObject { object } = &commands[0] else { panic!() };
        assert_eq!(object.id, untouched.id);
        let StitchKind::Satin(p) = &object.stitch else { panic!() };
        assert!(p.auto_spacing && p.push_comp.is_none());
        assert_eq!(object.locks.style, LockStyle::RunBack);
        let Command::SetSettings { settings } = &commands[1] else { panic!() };
        assert_eq!(settings.defaults_version, crate::defaults::DEFAULTS_VERSION);
        d.settings.defaults_version = crate::defaults::DEFAULTS_VERSION;
        assert!(d.defaults_upgrade_commands().is_empty(), "already current");
    }

    #[test]
    fn k4_k5_parts_roundtrip_and_stay_out_of_old_files() {
        use crate::object::{Envelope, FunctionPin, GlyphOverride, PinKind, TextBorder};
        use crate::params::MotifRunParams;
        let mut d = Design::new();
        let mut t = crate::object::TextSpec { text: "Ada".into(), ..Default::default() };
        t.glyph_overrides.push(GlyphOverride { index: 1, rotation_deg: 10.0, ..Default::default() });
        t.border = Some(TextBorder::default());
        t.placeholder = Some("name".into());
        let mut o = Object::new(Shape::Text(t), StitchKind::Satin(Default::default()), 0);
        o.envelope = Some(Envelope { preset: "arch_up".into(), ..Default::default() });
        o.pins.push(FunctionPin { at: crate::geom::Point::new(1.0, 2.0), kind: PinKind::Trim });
        let id = o.id;
        d.objects.push(o);
        let mut copy = Object::new(
            Shape::Path { path: Path::rect(0.0, 0.0, 5.0, 5.0) },
            StitchKind::MotifRun(MotifRunParams::default()),
            0,
        );
        copy.guide = true;
        let copy_id = copy.id;
        d.objects.push(copy);
        d.links.push(Link {
            id: uuid::Uuid::new_v4(),
            source: id,
            copies: vec![copy_id],
            kind: LinkKind::Mirror { axis: MirrorAxis::Horizontal, centre: crate::geom::Point::ZERO },
            sync_thread: true,
        });
        d.roster = Some(Roster { columns: vec!["name".into()], rows: vec![vec!["Ece".into()]] });
        d.settings.basting = Basting::First;
        d.comments.push(Comment {
            id: uuid::Uuid::new_v4(),
            at: crate::geom::Point::new(3.0, 4.0),
            text: "make this brighter".into(),
            object: Some(id),
            resolved: true,
            author: CommentAuthor::Assistant,
            created: Some("2026-12-13T10:00:00Z".into()),
        });
        let json = serde_json::to_string(&d).unwrap();
        let back: Design = serde_json::from_str(&json).unwrap();
        assert_eq!(back, d);
        let plain = serde_json::to_string(&Design::new()).unwrap();
        for key in [
            "hoopings", "motifs", "roster", "links", "branches", "styles", "basting", "hooping", "lace",
            "comments",
        ] {
            assert!(!plain.contains(&format!("\"{key}\"")), "{key} must not be written when unused");
        }
    }

    #[test]
    fn colour_grouping_follows_the_defaults_version_unless_set() {
        let new = DesignSettings::default();
        assert!(new.groups_colors(), "new designs group colours");
        assert!(!serde_json::to_string(&new).unwrap().contains("sew_as_listed"));
        // A design from before defaults 6 sews as listed until the user turns grouping on.
        let mut old: DesignSettings = serde_json::from_str(r#"{"defaults_version": 5}"#).unwrap();
        assert!(!old.groups_colors());
        old.sew_as_listed = Some(false);
        let back: DesignSettings = serde_json::from_str(&serde_json::to_string(&old).unwrap()).unwrap();
        assert!(back.groups_colors());
        let listed = DesignSettings { sew_as_listed: Some(true), ..DesignSettings::default() };
        assert!(!listed.groups_colors());
    }

    #[test]
    fn colorways_override_palette_slots() {
        let mut d = Design::new();
        let navy = Thread::new(crate::thread::Rgb::new(0, 0, 128), "Navy");
        d.settings.fabric_color = Some(crate::thread::Rgb::new(255, 255, 255));
        d.colorways.push(Colorway {
            name: "Navy".into(),
            threads: vec![None, Some(navy.clone())],
            fabric_color: Some(crate::thread::Rgb::new(10, 10, 10)),
        });
        let main = d.colorway_palette(None);
        let alt = d.colorway_palette(Some(0));
        assert_eq!(main, d.palette);
        assert_eq!(alt.len(), d.palette.len(), "same length as the palette");
        assert_eq!(alt[0], d.palette[0], "missing override = palette thread");
        assert_eq!(alt[1], navy);
        assert_eq!(alt[2], d.palette[2], "entries beyond the overrides follow the palette");
        assert_eq!(d.colorway_palette(Some(7)), d.palette, "unknown colorway = main");
        assert_eq!(d.colorway_fabric(Some(0)), Some(crate::thread::Rgb::new(10, 10, 10)));
        assert_eq!(d.colorway_fabric(None), Some(crate::thread::Rgb::new(255, 255, 255)));
        let json = serde_json::to_string(&d).unwrap();
        let back: Design = serde_json::from_str(&json).unwrap();
        assert_eq!(back, d);
        assert!(!serde_json::to_string(&Design::new()).unwrap().contains("colorways"));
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
