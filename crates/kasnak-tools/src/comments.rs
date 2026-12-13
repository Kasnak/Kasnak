//! Canvas comments: `list_comments`, `add_comment` (always by the assistant) and
//! `resolve_comment`, plus the comments part of the design summary. A comment's number is its
//! position in `Design::comments` + 1, as on the canvas.

use crate::exec::{Ctx, Outcome};
use crate::params::{boolean, point_arg};
use crate::summary::{fmt_num, label, object_bounds, resolve_object, round1, short_id, truncate};
use kasnak_core::{Command, Comment, CommentAuthor, CommentId, Design, Point};
use serde_json::{Map, Value, json};

/// Open comments listed in the design summary.
const MAX_CONTEXT_COMMENTS: usize = 20;
/// Where a reply pin goes, relative to the comment it answers (mm).
const REPLY_OFFSET: Point = Point { x: 4.0, y: 4.0 };

/// Short id of a comment (first 8 hex digits).
fn comment_sid(id: CommentId) -> String {
    id.simple().to_string()[..8].to_string()
}

/// Index of the comment `v` names: its number (`3`, `"3"`, `"#3"`) or id (prefix ≥ 4 digits).
fn find_comment(design: &Design, v: &Value) -> Result<usize, String> {
    let n = design.comments.len();
    let text = match v {
        Value::Number(x) => x.to_string(),
        Value::String(s) => s.trim().trim_start_matches('#').to_string(),
        _ => return Err("comment must be its number (1 = first) or id".into()),
    };
    let number = text.parse::<usize>().ok();
    if let Some(k) = number.filter(|k| (1..=n).contains(k)) {
        return Ok(k - 1);
    }
    // Not a comment number: an id prefix (which may be all digits).
    let hex: String = text.chars().filter(|c| *c != '-').collect::<String>().to_ascii_lowercase();
    let found: Vec<usize> = (0..n)
        .filter(|&i| hex.len() >= 4 && design.comments[i].id.simple().to_string().starts_with(&hex))
        .collect();
    match found[..] {
        [i] => Ok(i),
        [] if number.is_some() => {
            Err(format!("there is no comment {text}; the design has {n} (list_comments)"))
        }
        [] => Err(format!("unknown comment '{text}'; use its number from list_comments")),
        _ => Err(format!("comment id '{text}' is ambiguous; use its number")),
    }
}

/// One comment for the model.
fn comment_json(design: &Design, i: usize, id_len: usize) -> Value {
    let c = &design.comments[i];
    let mut v = json!({"n": i + 1, "id": comment_sid(c.id), "text": c.text, "at": [round1(c.at.x), round1(c.at.y)],
        "author": c.author});
    if let Some(o) = c.object.and_then(|id| design.object(id)) {
        v["object"] = json!(short_id(o.id, id_len));
        v["object_label"] = json!(label(design, o));
    }
    if c.resolved {
        v["resolved"] = json!(true);
    }
    if let Some(t) = &c.created {
        v["created"] = json!(t);
    }
    v
}

/// "now" as RFC 3339 (`None` on wasm, which has no clock).
fn now() -> Option<String> {
    kasnak_engine::current_timestamp().map(|t| {
        format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z", t.year, t.month, t.day, t.hour, t.minute, t.second)
    })
}

impl Ctx<'_> {
    pub(crate) fn list_comments(&mut self, args: &Map<String, Value>) -> Outcome {
        let status = args.get("status").and_then(Value::as_str).unwrap_or("all");
        let want = match status {
            "open" => Some(false),
            "resolved" => Some(true),
            "all" => None,
            other => return Err(format!("status must be open, resolved or all (got '{other}')")),
        };
        let d = self.design();
        let id_len = self.id_len();
        let list: Vec<Value> = (0..d.comments.len())
            .filter(|&i| want.is_none_or(|r| d.comments[i].resolved == r))
            .map(|i| comment_json(d, i, id_len))
            .collect();
        let resolved = d.comments.iter().filter(|c| c.resolved).count();
        Ok((json!({"comments": list, "open": d.comments.len() - resolved, "resolved": resolved}), None))
    }

    pub(crate) fn add_comment(&mut self, args: &Map<String, Value>) -> Outcome {
        let text = args
            .get("text")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .ok_or("text is required (what the comment says)")?
            .to_string();
        let reply = match args.get("reply_to").filter(|v| !v.is_null()) {
            Some(v) => Some(find_comment(self.design(), v)?),
            None => None,
        };
        let mut object = match args.get("object").filter(|v| !v.is_null()) {
            Some(v) => Some(resolve_object(self.design(), v.as_str().ok_or("object must be an object id")?)?),
            None => None,
        };
        let replied = reply.map(|i| self.design().comments[i].clone());
        if object.is_none() {
            object = replied.as_ref().and_then(|c| c.object);
        }
        let at = match args.get("at").filter(|v| !v.is_null()) {
            Some(v) => point_arg(v).ok_or("at must be [x, y] in mm")?,
            None => match (&replied, object) {
                (Some(c), _) => Point::new(c.at.x + REPLY_OFFSET.x, c.at.y + REPLY_OFFSET.y),
                (None, Some(id)) => object_bounds(&self.object(id)?).center(),
                (None, None) => return Err("give at ([x, y] mm), an object or reply_to".into()),
            },
        };
        let comment = Comment {
            id: CommentId::new_v4(),
            at,
            text: text.clone(),
            object,
            resolved: false,
            author: CommentAuthor::Assistant,
            created: now(),
        };
        let mut comments = self.design().comments.clone();
        comments.push(comment);
        let n = comments.len();
        let about = match (reply, object) {
            (Some(i), _) => format!(" replying to comment {}", i + 1),
            (None, Some(id)) => format!(" on {}", label(self.design(), &self.object(id)?)),
            (None, None) => format!(" at ({}, {})", fmt_num(at.x), fmt_num(at.y)),
        };
        let change = format!("Comment {n}{about}: \"{}\"", truncate(&text, 60));
        self.commit_labeled(
            vec![Command::SetComments { comments }],
            vec![change.clone()],
            "Add comment".into(),
        )?;
        Ok((json!({"ok": true, "comment": n, "changed": [change]}), None))
    }

    pub(crate) fn resolve_comment(&mut self, args: &Map<String, Value>) -> Outcome {
        let i = find_comment(self.design(), args.get("comment").ok_or("comment is required (its number)")?)?;
        let resolved = match args.get("resolved") {
            None | Some(Value::Null) => true,
            Some(v) => boolean(v).ok_or("resolved must be true (resolve) or false (reopen)")?,
        };
        let mut comments = self.design().comments.clone();
        if comments[i].resolved == resolved {
            let state = if resolved { "resolved" } else { "open" };
            return Ok((
                json!({"ok": true, "message": format!("comment {} is already {state}", i + 1)}),
                None,
            ));
        }
        comments[i].resolved = resolved;
        let (verb, label) =
            if resolved { ("Resolved", "Resolve comment") } else { ("Reopened", "Reopen comment") };
        let change = format!("{verb} comment {}: \"{}\"", i + 1, truncate(&comments[i].text, 60));
        self.commit_labeled(vec![Command::SetComments { comments }], vec![change.clone()], label.into())?;
        Ok((json!({"ok": true, "changed": [change]}), None))
    }
}

/// Open comments for the design summary, so the assistant notices them.
pub(crate) fn comments_context(design: &Design, id_len: usize, s: &mut String) {
    let open: Vec<usize> = (0..design.comments.len()).filter(|&i| !design.comments[i].resolved).collect();
    let resolved = design.comments.len() - open.len();
    if open.is_empty() {
        if resolved > 0 {
            s.push_str(&format!("Comments: none open ({resolved} resolved).\n"));
        }
        return;
    }
    let list: Vec<String> = open
        .iter()
        .take(MAX_CONTEXT_COMMENTS)
        .map(|&i| {
            let c = &design.comments[i];
            let place = match c.object.and_then(|id| design.object(id)) {
                Some(o) => format!("on {} {}", short_id(o.id, id_len), label(design, o)),
                None => format!("at ({}, {})", fmt_num(c.at.x), fmt_num(c.at.y)),
            };
            let by = if c.author == CommentAuthor::Assistant { " (yours)" } else { "" };
            format!("{} {place}{by}: \"{}\"", i + 1, truncate(&c.text.replace('\n', " "), 200))
        })
        .collect();
    let more = open.len().saturating_sub(MAX_CONTEXT_COMMENTS);
    s.push_str(&format!(
        "Open comments pinned on the canvas (notes and requests, never sewn; list_comments, add_comment reply_to, resolve_comment when done): {}{}{}\n",
        list.join("; "),
        if more > 0 { format!("; … {more} more") } else { String::new() },
        if resolved > 0 { format!(" ({resolved} resolved)") } else { String::new() }
    ));
}
