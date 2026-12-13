//! Turn the difference between two designs into commands.
//!
//! Used for operations the engine performs internally (opening a `.kas`, importing SVG or
//! machine files, a new design): they run on a scratch engine, and the resulting change is
//! applied to the real engine as exactly one command that the caller gets back.

use kasnak_core::{Command, Design, ObjectId};
use std::collections::HashSet;

/// Commands that turn `before` into `after` (empty if equal). Applying them in order to
/// `before` yields exactly `after`.
pub(crate) fn diff_commands(before: &Design, after: &Design) -> Vec<Command> {
    let mut out = Vec::new();
    if before.meta != after.meta {
        out.push(Command::SetMeta { meta: after.meta.clone() });
    }
    if before.settings != after.settings {
        out.push(Command::SetSettings { settings: after.settings.clone() });
    }
    if before.palette != after.palette {
        out.push(Command::SetPalette { palette: after.palette.clone() });
    }
    if before.backdrop != after.backdrop {
        out.push(Command::SetBackdrop { backdrop: after.backdrop.clone() });
    }
    // Motifs and styles before the objects that use them (D-60, D-61).
    if before.motifs != after.motifs {
        out.push(Command::SetMotifs { motifs: after.motifs.clone() });
    }
    if before.styles != after.styles {
        out.push(Command::SetStyles { styles: after.styles.clone() });
    }
    let after_ids: HashSet<ObjectId> = after.objects.iter().map(|o| o.id).collect();
    let removed: Vec<ObjectId> =
        before.objects.iter().map(|o| o.id).filter(|id| !after_ids.contains(id)).collect();
    if !removed.is_empty() {
        out.push(Command::RemoveObjects { ids: removed });
    }
    // Order after updates/adds: surviving objects in their old order, new ones appended.
    let mut order: Vec<ObjectId> =
        before.objects.iter().map(|o| o.id).filter(|id| after_ids.contains(id)).collect();
    for o in &after.objects {
        match before.object(o.id) {
            None => {
                out.push(Command::AddObject { object: o.clone(), index: None });
                order.push(o.id);
            }
            Some(old) if old != o => out.push(Command::UpdateObject { object: o.clone() }),
            Some(_) => {}
        }
    }
    let target: Vec<ObjectId> = after.objects.iter().map(|o| o.id).collect();
    if order != target {
        out.push(Command::Reorder { ids: target });
    }
    // Groups last: their members must exist (the engine prunes stale members), D-43.
    if before.groups != after.groups {
        out.push(Command::SetGroups { groups: after.groups.clone() });
    }
    if before.guides != after.guides {
        out.push(Command::SetGuides { guides: after.guides.clone() });
    }
    if before.colorways != after.colorways {
        out.push(Command::SetColorways { colorways: after.colorways.clone() });
    }
    // Waves K4 / K5 (D-56, D-58, D-59, D-61): references to objects, after them.
    if before.hoopings != after.hoopings {
        out.push(Command::SetHoopings { hoopings: after.hoopings.clone() });
    }
    if before.roster != after.roster {
        out.push(Command::SetRoster { roster: after.roster.clone() });
    }
    if before.links != after.links {
        out.push(Command::SetLinks { links: after.links.clone() });
    }
    if before.branches != after.branches {
        out.push(Command::SetBranches { branches: after.branches.clone() });
    }
    if before.hidden_issues != after.hidden_issues {
        out.push(Command::SetHiddenIssues { hidden: after.hidden_issues.clone() });
    }
    // Last: attached comments follow object moves above, so set them exactly as in `after`.
    if before.comments != after.comments || (!out.is_empty() && !after.comments.is_empty()) {
        out.push(Command::SetComments { comments: after.comments.clone() });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use kasnak_core::{FillParams, Object, Path, Shape, StitchKind};

    fn obj(name: &str) -> Object {
        Object::new(
            Shape::Path { path: Path::rect(0.0, 0.0, 5.0, 5.0) },
            StitchKind::Fill(FillParams::default()),
            0,
        )
        .with_name(name)
    }

    #[test]
    fn diff_replays_exactly() {
        let mut a = Design::new();
        a.objects = vec![obj("a"), obj("b"), obj("c")];
        // A comment on an object that moves: the replay keeps it exactly as in `b`.
        a.comments.push(kasnak_core::Comment {
            id: ObjectId::new_v4(),
            at: kasnak_core::Point::new(1.0, 1.0),
            text: "note".into(),
            object: Some(a.objects[2].id),
            resolved: false,
            author: Default::default(),
            created: None,
        });
        let mut b = a.clone();
        b.meta.name = "New".into();
        b.objects.remove(1);
        b.objects[0].name = "a2".into();
        b.objects.insert(0, obj("d"));
        b.palette.pop();
        b.settings.travel_threshold = 3.0;
        b.backdrop = Some(kasnak_core::Backdrop { asset: "backdrop-x.png".into(), ..Default::default() });
        // A group holding a new object, and a guide.
        b.groups.push(kasnak_core::Group {
            id: ObjectId::new_v4(),
            name: "G".into(),
            parent: None,
            members: vec![b.objects[0].id, b.objects[1].id],
            collapsed: false,
        });
        b.guides
            .push(kasnak_core::Guide { orientation: kasnak_core::GuideOrientation::Vertical, position: 4.0 });
        b.roster = Some(kasnak_core::Roster { columns: vec!["name".into()], rows: vec![vec!["Ada".into()]] });
        b.branches.push(kasnak_core::BranchUnit {
            id: ObjectId::new_v4(),
            members: vec![b.objects[0].id, b.objects[1].id],
            redwork: false,
        });
        b.hidden_issues.push(kasnak_core::HiddenIssue { code: "hoop_too_small".into(), object: None });
        b.objects[2].transform = kasnak_core::Affine::translate(5.0, 0.0);
        let cmds = diff_commands(&a, &b);
        let mut replay = a.clone();
        kasnak_engine::apply_command(&mut replay, Command::Batch { commands: cmds, label: String::new() })
            .unwrap();
        assert_eq!(replay, b);
        assert!(diff_commands(&a, &a).is_empty());
    }
}
