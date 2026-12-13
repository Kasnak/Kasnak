//! Canvas comments (`Design::comments`): a pin attached to an object follows the object when its
//! transform changes, and stays where it was, detached, when the object is deleted. Comments
//! never reach generation, planning, exports or renders.

use kasnak_core::{Affine, Design, ObjectId};
use std::collections::{HashMap, HashSet};

/// Transforms of the objects that comments are attached to.
pub(crate) fn attached_transforms(design: &Design) -> HashMap<ObjectId, Affine> {
    design
        .comments
        .iter()
        .filter_map(|c| c.object)
        .filter_map(|id| design.object(id).map(|o| (id, o.transform)))
        .collect()
}

/// Move the comments attached to each object of `before` along with the change of its transform
/// (old transform undone, new one applied).
pub(crate) fn follow(design: &mut Design, before: &HashMap<ObjectId, Affine>) {
    if design.comments.is_empty() {
        return;
    }
    for (id, old) in before {
        let Some(new) = design.object(*id).map(|o| o.transform) else { continue };
        let Some(inverse) = old.inverse().filter(|_| new != *old) else { continue };
        let m = inverse.then(&new);
        for c in design.comments.iter_mut().filter(|c| c.object == Some(*id)) {
            c.at = m.apply(c.at);
        }
    }
}

/// Detach comments whose object no longer exists; they keep their place.
pub(crate) fn detach_missing(design: &mut Design) {
    if design.comments.iter().all(|c| c.object.is_none()) {
        return;
    }
    let ids: HashSet<ObjectId> = design.objects.iter().map(|o| o.id).collect();
    for c in &mut design.comments {
        if c.object.is_some_and(|id| !ids.contains(&id)) {
            c.object = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::{Engine, Format, RenderOptions};
    use kasnak_core::{
        Affine, Command, Comment, CommentAuthor, FillParams, Object, ObjectId, Path, Point, RunParams, Shape,
        StitchKind,
    };

    fn comment(at: Point, object: Option<ObjectId>) -> Comment {
        Comment {
            id: ObjectId::new_v4(),
            at,
            text: "make this brighter".into(),
            object,
            resolved: false,
            author: CommentAuthor::User,
            created: None,
        }
    }

    fn engine_with(objects: Vec<Object>) -> Engine {
        let mut e = Engine::new();
        let commands = objects.into_iter().map(|object| Command::AddObject { object, index: None }).collect();
        e.apply(Command::Batch { commands, label: "test".into() }).unwrap();
        e
    }

    fn fill() -> Object {
        Object::new(
            Shape::Path { path: Path::rect(0.0, 0.0, 20.0, 10.0) },
            StitchKind::Fill(FillParams::default()),
            1,
        )
    }

    fn close(a: Point, b: Point) -> bool {
        a.dist(b) < 1e-9
    }

    #[test]
    fn attached_comments_follow_moves_and_stay_when_the_object_is_deleted() {
        let o = fill();
        let id = o.id;
        let mut e = engine_with(vec![o.clone()]);
        let pinned = comment(Point::new(5.0, 5.0), Some(id));
        let loose = comment(Point::new(-30.0, 0.0), None);
        e.apply(Command::SetComments { comments: vec![pinned, loose] }).unwrap();
        assert_eq!(e.undo_label(), Some("Change comments"));

        let mut moved = o.clone();
        moved.transform = Affine::translate(10.0, -2.0);
        e.apply(Command::UpdateObject { object: moved.clone() }).unwrap();
        assert!(close(e.design().comments[0].at, Point::new(15.0, 3.0)));
        assert!(close(e.design().comments[1].at, Point::new(-30.0, 0.0)), "loose pins stay");

        // A turn around the object's centre turns the pin with it (inside a batch too).
        let mut turned = moved.clone();
        turned.transform =
            moved.transform.then(&Affine::rotate_about(std::f64::consts::PI, Point::new(20.0, 3.0)));
        e.apply(Command::Batch {
            commands: vec![Command::UpdateObject { object: turned }],
            label: String::new(),
        })
        .unwrap();
        assert!(close(e.design().comments[0].at, Point::new(25.0, 3.0)), "{:?}", e.design().comments[0].at);

        e.apply(Command::RemoveObjects { ids: vec![id] }).unwrap();
        let c = &e.design().comments[0];
        assert_eq!(c.object, None, "detached");
        assert!(close(c.at, Point::new(25.0, 3.0)), "stays at its last place");
        assert!(e.undo());
        assert_eq!(e.design().comments[0].object, Some(id), "undo attaches it again");

        // Attaching to an object that does not exist is dropped.
        let stray = comment(Point::ZERO, Some(ObjectId::new_v4()));
        e.apply(Command::SetComments { comments: vec![stray] }).unwrap();
        assert_eq!(e.design().comments[0].object, None);
    }

    #[test]
    fn comments_are_never_sewn_exported_or_rendered() {
        let objects = vec![
            fill(),
            Object::new(
                Shape::Path {
                    path: Path::polyline(&[Point::new(-20.0, 0.0), Point::new(-5.0, 12.0)], false),
                },
                StitchKind::Run(RunParams::default()),
                2,
            ),
        ];
        let first = objects[0].id;
        let mut plain = engine_with(objects.clone());
        let mut noted = engine_with(objects);
        let before = noted.stitch_pattern().unwrap();
        let comments = vec![
            comment(Point::new(5.0, 5.0), Some(first)),
            Comment {
                resolved: true,
                author: CommentAuthor::Assistant,
                ..comment(Point::new(40.0, 40.0), None)
            },
        ];
        noted.apply(Command::SetComments { comments }).unwrap();
        assert!(std::sync::Arc::ptr_eq(&before, &noted.stitch_pattern().unwrap()), "no replanning");
        assert_eq!(noted.design().comments.len(), 2);

        assert_eq!(*plain.stitch_pattern().unwrap(), *noted.stitch_pattern().unwrap());
        let (a, b) = (plain.stats().unwrap(), noted.stats().unwrap());
        assert_eq!(a.stitch_count, b.stitch_count);
        assert_eq!(a, b);
        for f in Format::ALL.into_iter().filter(|f| f.can_write()) {
            if f == Format::Jef {
                // JEF stores the current time; compare without it.
                let write = |e: &mut Engine| {
                    kasnak_formats::write(f, &e.stitch_pattern().unwrap(), &e.machine()).unwrap()
                };
                assert_eq!(write(&mut plain), write(&mut noted));
                continue;
            }
            assert_eq!(plain.export(f).unwrap(), noted.export(f).unwrap(), "{f:?}");
        }
        let options = RenderOptions::default();
        assert_eq!(plain.render_png(&options).unwrap(), noted.render_png(&options).unwrap());
    }
}
