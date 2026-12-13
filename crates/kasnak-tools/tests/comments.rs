//! Canvas comments: list_comments, add_comment (the assistant's pins, replies) and
//! resolve_comment, and the open comments in the design summary.

use kasnak_core::{
    Command, Comment, CommentAuthor, Design, Error, FillParams, Object, Path, Point, Shape, StitchKind,
};
use kasnak_engine::Engine;
use kasnak_tools::{ToolOptions, ToolOutput, call, design_context};
use serde_json::{Value, json};

const OPTS: ToolOptions = ToolOptions { vision: false, files: false };

fn run(e: &mut Engine, name: &str, args: Value) -> kasnak_core::Result<ToolOutput> {
    call(e, &[], name, &args, &OPTS)
}

fn ok(e: &mut Engine, name: &str, args: Value) -> Value {
    let out = run(e, name, args.clone()).unwrap_or_else(|err| panic!("{name} {args}: {err}"));
    serde_json::from_str(&out.text).unwrap()
}

fn err(e: &mut Engine, name: &str, args: Value) -> String {
    match run(e, name, args.clone()) {
        Err(Error::Invalid(m)) => m,
        other => panic!("{name} {args} should fail: {other:?}"),
    }
}

/// A 20 × 10 mm fill named "Leaf" with the user's comment "make this brighter" on it.
fn engine() -> Engine {
    let mut d = Design::new();
    let leaf = Object::new(
        Shape::Path { path: Path::rect(0.0, 0.0, 20.0, 10.0) },
        StitchKind::Fill(FillParams::default()),
        1,
    )
    .with_name("Leaf");
    d.comments.push(Comment {
        id: uuid_like(),
        at: Point::new(5.0, 5.0),
        text: "make this brighter".into(),
        object: Some(leaf.id),
        resolved: false,
        author: CommentAuthor::User,
        created: None,
    });
    d.objects.push(leaf);
    Engine::with_design(d)
}

fn uuid_like() -> kasnak_core::CommentId {
    kasnak_core::ObjectId::new_v4()
}

#[test]
fn the_assistant_sees_open_comments_and_lists_them() {
    let mut e = engine();
    let ctx = design_context(e.design(), &[]);
    assert!(
        ctx.contains("Open comments") && ctx.contains("1 on ") && ctx.contains("make this brighter"),
        "{ctx}"
    );

    let v = ok(&mut e, "list_comments", json!({}));
    assert_eq!(v["open"], 1);
    let c = &v["comments"][0];
    assert_eq!((c["n"].clone(), c["text"].clone()), (json!(1), json!("make this brighter")));
    assert_eq!(c["object_label"], "'Leaf'");
    assert_eq!(c["author"], "user");
    assert_eq!(ok(&mut e, "list_comments", json!({"status": "resolved"}))["comments"], json!([]));
    assert!(err(&mut e, "list_comments", json!({"status": "later"})).contains("open, resolved or all"));
}

#[test]
fn add_comment_pins_the_assistants_note_as_one_undo_step() {
    let mut e = engine();
    // On an object: at its centre, attached.
    let out = run(&mut e, "add_comment", json!({"text": "Brighter yellow now", "object": "Leaf"})).unwrap();
    assert!(matches!(out.command, Some(Command::Batch { .. })));
    assert_eq!(e.undo_label(), Some("Add comment"));
    let c = e.design().comments[1].clone();
    assert_eq!(c.author, CommentAuthor::Assistant);
    assert_eq!(c.object, Some(e.design().objects[0].id));
    assert_eq!(c.at, Point::new(10.0, 5.0));
    assert!(c.created.as_deref().is_some_and(|t| t.ends_with('Z')), "{:?}", c.created);

    // A reply goes beside the comment it answers, on the same object.
    let v = ok(&mut e, "add_comment", json!({"text": "Which yellow?", "reply_to": "#1"}));
    assert_eq!(v["comment"], 3);
    let reply = &e.design().comments[2];
    assert_eq!((reply.at, reply.object), (Point::new(9.0, 9.0), e.design().comments[0].object));

    // Anywhere on the design.
    ok(&mut e, "add_comment", json!({"text": "Room for a name here", "at": [30, -20]}));
    assert_eq!(e.design().comments[3].object, None);

    assert!(err(&mut e, "add_comment", json!({"text": "where?"})).contains("give at"));
    assert!(err(&mut e, "add_comment", json!({"text": " "})).contains("text is required"));
    assert!(err(&mut e, "add_comment", json!({"text": "x", "reply_to": 9})).contains("no comment 9"));
    assert!(e.undo());
    assert_eq!(e.design().comments.len(), 3);
}

#[test]
fn resolve_comment_marks_done_and_reopens() {
    let mut e = engine();
    ok(&mut e, "resolve_comment", json!({"comment": 1}));
    assert!(e.design().comments[0].resolved);
    assert_eq!(e.undo_label(), Some("Resolve comment"));
    let ctx = design_context(e.design(), &[]);
    assert!(ctx.contains("none open (1 resolved)") && !ctx.contains("make this brighter"), "{ctx}");

    let rev = e.revision();
    let v = ok(&mut e, "resolve_comment", json!({"comment": "1"}));
    assert!(v["message"].as_str().unwrap().contains("already resolved"));
    assert_eq!(e.revision(), rev, "nothing applied");

    let id = e.design().comments[0].id.simple().to_string();
    ok(&mut e, "resolve_comment", json!({"comment": &id[..6], "resolved": false}));
    assert!(!e.design().comments[0].resolved);
    assert_eq!(e.undo_label(), Some("Reopen comment"));
    assert!(err(&mut e, "resolve_comment", json!({"comment": 2})).contains("no comment 2"));
}
