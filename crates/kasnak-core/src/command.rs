//! Document commands.
//!
//! Every change to a design goes through a [`Command`]. The engine applies commands, keeps
//! the undo/redo history and regenerates stitches. The desktop UI, the web UI and the AI
//! assistant all use this same API, so every change (including AI changes) is undoable.

use crate::design::{DesignMeta, DesignSettings};
use crate::object::{Object, ObjectId};
use crate::thread::Thread;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Command {
    /// Insert an object at `index` (append when `None`).
    AddObject {
        object: Object,
        #[serde(default)]
        index: Option<usize>,
    },
    /// Replace the object with the same id.
    UpdateObject { object: Object },
    /// Remove objects by id.
    RemoveObjects { ids: Vec<ObjectId> },
    /// New sewing order. Must contain exactly the ids of all objects.
    Reorder { ids: Vec<ObjectId> },
    /// Replace the palette. Objects keep their thread indices.
    SetPalette { palette: Vec<Thread> },
    /// Replace design settings (machine, fabric, thresholds).
    SetSettings { settings: DesignSettings },
    /// Replace metadata.
    SetMeta { meta: DesignMeta },
    /// Set, move or remove the tracing backdrop (image bytes are an engine asset).
    SetBackdrop {
        #[serde(default)]
        backdrop: Option<crate::design::Backdrop>,
    },
    /// Replace the object groups (D-43). The engine prunes stale members afterwards
    /// (`Design::prune_groups`).
    SetGroups { groups: Vec<crate::design::Group> },
    /// Replace the guide lines (CV-05).
    SetGuides { guides: Vec<crate::design::Guide> },
    /// Replace the alternative colorways (CO-08, D-49).
    SetColorways { colorways: Vec<crate::design::Colorway> },
    /// Replace the hoopings of a multi-hoop design (D-58).
    SetHoopings { hoopings: Vec<crate::design::Hooping> },
    /// Replace the embedded motifs / fill patterns (D-60).
    SetMotifs { motifs: Vec<crate::design::Motif> },
    /// Set or clear the personalisation roster (D-56).
    SetRoster {
        #[serde(default)]
        roster: Option<crate::design::Roster>,
    },
    /// Replace the linked-copy definitions (D-59); the engine then re-syncs the copies.
    SetLinks { links: Vec<crate::design::Link> },
    /// Replace the branching / redwork units (D-61).
    SetBranches { branches: Vec<crate::design::BranchUnit> },
    /// Replace the named styles shared with the design (D-61).
    SetStyles { styles: Vec<crate::design::NamedStyle> },
    /// Replace the hidden validation issues (wave Z, D-66).
    SetHiddenIssues { hidden: Vec<crate::design::HiddenIssue> },
    /// Replace the canvas comments. Attachments to missing objects are dropped (the comment
    /// stays where it is).
    SetComments { comments: Vec<crate::design::Comment> },
    /// Several commands applied as **one** undo step.
    Batch {
        commands: Vec<Command>,
        #[serde(default)]
        label: String,
    },
}

impl Command {
    /// Short label for undo menus.
    pub fn label(&self) -> String {
        match self {
            Command::AddObject { .. } => "Add object".into(),
            Command::UpdateObject { .. } => "Edit object".into(),
            Command::RemoveObjects { ids } => {
                if ids.len() == 1 {
                    "Delete object".into()
                } else {
                    format!("Delete {} objects", ids.len())
                }
            }
            Command::Reorder { .. } => "Change sewing order".into(),
            Command::SetPalette { .. } => "Change threads".into(),
            Command::SetSettings { .. } => "Change design settings".into(),
            Command::SetMeta { .. } => "Change design info".into(),
            Command::SetBackdrop { .. } => "Change backdrop".into(),
            Command::SetGroups { .. } => "Change groups".into(),
            Command::SetGuides { .. } => "Change guides".into(),
            Command::SetColorways { .. } => "Change colorways".into(),
            Command::SetHoopings { .. } => "Change hoopings".into(),
            Command::SetMotifs { .. } => "Change motifs".into(),
            Command::SetRoster { .. } => "Change name list".into(),
            Command::SetLinks { .. } => "Change linked copies".into(),
            Command::SetBranches { .. } => "Change branching".into(),
            Command::SetStyles { .. } => "Change styles".into(),
            Command::SetHiddenIssues { .. } => "Hide or show issues".into(),
            Command::SetComments { .. } => "Change comments".into(),
            Command::Batch { label, commands } => {
                if label.is_empty() {
                    format!("{} changes", commands.len())
                } else {
                    label.clone()
                }
            }
        }
    }
}
