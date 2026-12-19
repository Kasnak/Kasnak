//! "Break into columns" (MA-16): `Engine::break_into_columns` replaces a satin path object
//! (or the satin letters of a text) by the two-rail columns it is sewn as.

use crate::Engine;
use crate::generation::{GenEnv, generate};
use kasnak_core::{CmdKind, Command, Error, Group, GroupId, Object, ObjectId, Result, Shape};

/// Undo label of [`Engine::break_into_columns`].
pub const BREAK_INTO_COLUMNS_LABEL: &str = "Break into columns";

impl Engine {
    /// "Break into columns" (MA-16): replace object `id` by the objects it is sewn as
    /// (`kasnak_stitch::break_into_columns`), as one undo step labelled
    /// [`BREAK_INTO_COLUMNS_LABEL`]:
    /// - a satin path: one `Shape::Column` satin object per column, in sewing order and
    ///   direction, with the object's thread and satin settings (plus, if part of it is not a
    ///   column, one satin path object with those pieces, last);
    /// - a text: its letters as objects (like "Convert text to objects"), the satin path letters
    ///   broken into their columns.
    ///
    /// The new objects take the object's place in the sewing order and become a new group
    /// (named after the object) inside its group, if it had one. The first keeps the object's
    /// pinned entry, the last its pinned exit and connector; machine-function pins go to the part
    /// with the nearest needle drop. The stitches look the same: only the joints between the
    /// columns (links, lettering travel, lock stitches) are left to the planner. Returns the new
    /// object ids in sewing order.
    ///
    /// Errors: unknown id, not satin (text: no satin letter sewn as columns), a multicolour
    /// satin, or a satin sewn as no column (e.g. a fixed-angle area).
    pub fn break_into_columns(&mut self, id: ObjectId) -> Result<Vec<ObjectId>> {
        let _maths = self.maths();
        let design = self.design.clone();
        let index = design.object_index(id).ok_or_else(|| Error::Invalid(format!("no object {id}")))?;
        let object = &design.objects[index];
        let version = design.settings.defaults_version;
        let (machine, fabric) = (self.machine(), self.fabric());
        let ctx = kasnak_stitch::GenContext { fabric: &fabric, machine: &machine };
        let mut parts: Vec<Object> = if let Shape::Text(_) = &object.shape {
            let glyphs = crate::text_ops::expand(object, version, Some(&self.assets))?;
            let mut broken = false;
            let mut out = Vec::with_capacity(glyphs.len());
            for g in glyphs {
                match kasnak_stitch::break_into_columns(&g, &ctx, version) {
                    Ok(cols) => {
                        broken = true;
                        out.extend(cols);
                    }
                    Err(_) => out.push(g),
                }
            }
            if !broken {
                return Err(Error::Invalid("the text has no satin letters sewn as columns".into()));
            }
            out
        } else {
            let sewn = crate::envelope::effective(object)?;
            kasnak_stitch::break_into_columns(&sewn, &ctx, version)?
        };
        let n = parts.len();
        for (k, part) in parts.iter_mut().enumerate() {
            part.visible = object.visible;
            part.locked = object.locked;
            part.guide = object.guide;
            part.entry = if k == 0 { object.entry } else { None };
            part.exit = if k + 1 == n { object.exit } else { None };
            if k + 1 == n {
                part.connector = object.connector;
            }
        }
        if !object.pins.is_empty() {
            let env = GenEnv {
                machine: &machine,
                fabric: &fabric,
                version,
                assets: Some(&self.assets),
                motifs: &design.motifs,
                hidden: None,
            };
            let drops: Vec<Vec<kasnak_core::Point>> = parts
                .iter()
                .map(|g| {
                    generate(g, &env)
                        .map(|s| {
                            let cmds = &s.stitches.stitches;
                            cmds.iter().filter(|c| c.kind == CmdKind::Stitch).map(|c| c.pos()).collect()
                        })
                        .unwrap_or_default()
                })
                .collect();
            for pin in &object.pins {
                let best = drops
                    .iter()
                    .enumerate()
                    .map(|(k, pts)| (k, pts.iter().map(|p| p.dist(pin.at)).fold(f64::INFINITY, f64::min)))
                    .min_by(|a, b| a.1.total_cmp(&b.1))
                    .map_or(n - 1, |(k, _)| k);
                parts[best].pins.push(pin.clone());
            }
        }
        let ids: Vec<ObjectId> = parts.iter().map(|g| g.id).collect();
        let mut groups: Vec<Group> = design.groups.clone();
        for g in &mut groups {
            g.members.retain(|m| *m != id);
        }
        groups.push(Group {
            id: GroupId::new_v4(),
            name: if object.name.trim().is_empty() { "Columns".into() } else { object.name.clone() },
            parent: design.group_of(id).map(|g| g.id),
            members: ids.clone(),
            collapsed: false,
        });
        let mut commands = vec![Command::RemoveObjects { ids: vec![id] }];
        commands.extend(
            parts
                .into_iter()
                .enumerate()
                .map(|(k, object)| Command::AddObject { object, index: Some(index + k) }),
        );
        commands.push(Command::SetGroups { groups });
        self.apply(Command::Batch { commands, label: BREAK_INTO_COLUMNS_LABEL.into() })?;
        Ok(ids)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kasnak_core::{
        Connector, FunctionPin, Path, PinKind, Point, SatinParams, StitchKind, TextSpec, Underlay,
    };

    fn p(x: f64, y: f64) -> Point {
        Point::new(x, y)
    }

    /// A branched satin shape (a "T" with a ring beside it): several columns.
    fn satin_shape(thread: usize) -> Object {
        let mut path = Path::polyline(
            &[p(0., 0.), p(40., 0.), p(40., 6.), p(23., 6.), p(23., 40.), p(17., 40.), p(17., 6.), p(0., 6.)],
            true,
        );
        path.subpaths.extend(Path::ellipse(70.0, 20.0, 15.0, 15.0).subpaths);
        path.subpaths.extend(Path::ellipse(70.0, 20.0, 11.0, 11.0).subpaths);
        let sp = SatinParams { spacing: 0.35, pull_comp: 0.25, ..SatinParams::default() };
        let mut o = Object::new(Shape::Path { path }, StitchKind::Satin(sp), thread);
        o.name = "Tee".into();
        o.underlay = Underlay::None;
        o
    }

    fn add_all(e: &mut Engine, objects: Vec<Object>) -> Vec<ObjectId> {
        let ids = objects.iter().map(|o| o.id).collect();
        let commands = objects.into_iter().map(|object| Command::AddObject { object, index: None }).collect();
        e.apply(Command::Batch { commands, label: "test".into() }).unwrap();
        ids
    }

    fn fill(x: f64) -> Object {
        Object::new(
            Shape::Path { path: Path::rect(x, 60.0, 10.0, 10.0) },
            StitchKind::Fill(Default::default()),
            0,
        )
    }

    #[test]
    fn break_keeps_threads_settings_and_stitches_in_one_undo_step() {
        let mut e = Engine::new();
        let mut o = satin_shape(1);
        o.connector = Connector::Trim;
        o.pins.push(FunctionPin { at: p(70.0, 5.0), kind: PinKind::Stop });
        let ids = add_all(&mut e, vec![fill(-20.0), o.clone(), fill(100.0)]);
        let group = Group {
            id: GroupId::new_v4(),
            name: "g".into(),
            parent: None,
            members: vec![ids[1]],
            collapsed: false,
        };
        e.apply(Command::SetGroups { groups: vec![group.clone()] }).unwrap();
        let before = e.object_stitches(ids[1]).unwrap().stitch_count();
        let undo_len = e.undo.len();

        let cols = e.break_into_columns(ids[1]).unwrap();
        assert!(cols.len() >= 3, "{}", cols.len());
        assert_eq!(e.undo.len(), undo_len + 1);
        assert_eq!(e.undo_label(), Some(BREAK_INTO_COLUMNS_LABEL));
        let d = e.design().clone();
        // Same place in the sewing order, in a new group inside the old one.
        let order: Vec<ObjectId> = d.objects.iter().map(|o| o.id).collect();
        assert_eq!(order[0], ids[0]);
        assert_eq!(&order[1..1 + cols.len()], &cols[..]);
        assert_eq!(order[1 + cols.len()], ids[2]);
        let g = d.groups.iter().find(|g| g.members == cols).expect("columns group");
        assert_eq!((g.parent, g.name.as_str()), (Some(group.id), "Tee"));
        // Threads and settings kept; columns are two-rail columns.
        let StitchKind::Satin(sp) = &o.stitch else { unreachable!() };
        for id in &cols {
            let c = d.object(*id).unwrap();
            assert_eq!(c.thread, 1);
            assert!(matches!(c.shape, Shape::Column { .. }), "{:?}", c.shape);
            let StitchKind::Satin(cp) = &c.stitch else { panic!("not satin") };
            assert_eq!(SatinParams { push_comp: sp.push_comp, ..cp.clone() }, *sp);
            assert_eq!(c.underlay, Underlay::None);
        }
        let last = d.object(*cols.last().unwrap()).unwrap();
        assert_eq!(last.connector, Connector::Trim);
        assert_eq!(cols.iter().map(|id| d.object(*id).unwrap().pins.len()).sum::<usize>(), 1);
        // The stitches: the same count within 2 %.
        let after: usize = cols.iter().map(|id| e.object_stitches(*id).unwrap().stitch_count()).sum();
        let ratio = after as f64 / before as f64;
        println!("tee + ring: {before} → {after} stitches in {} columns", cols.len());
        assert!((0.98..=1.02).contains(&ratio), "{before} → {after}");
        // One undo brings the satin back.
        assert!(e.undo());
        assert_eq!(e.design().objects.len(), 3);
        assert_eq!(e.design().objects[1], o);
    }

    #[test]
    fn break_applies_only_to_satin() {
        let mut e = Engine::new();
        let ids = add_all(&mut e, vec![fill(0.0)]);
        assert!(e.break_into_columns(ids[0]).is_err());
        assert!(e.break_into_columns(ObjectId::new_v4()).is_err());
        assert_eq!(e.design().objects.len(), 1);
    }

    #[test]
    fn satin_letters_break_into_columns() {
        let mut e = Engine::new();
        let spec = TextSpec { text: "Hi".into(), height_mm: 25.0, ..TextSpec::default() };
        let t = Object::new(Shape::Text(spec), StitchKind::Satin(SatinParams::default()), 3);
        let ids = add_all(&mut e, vec![t]);
        let parts = e.break_into_columns(ids[0]).unwrap();
        let d = e.design();
        assert!(parts.iter().all(|id| d.object(*id).unwrap().thread == 3));
        assert!(parts.iter().any(|id| matches!(d.object(*id).unwrap().shape, Shape::Column { .. })));
        assert!(parts.iter().all(|id| !matches!(d.object(*id).unwrap().shape, Shape::Text(_))));
    }
}
