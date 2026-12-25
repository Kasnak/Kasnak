//! Vision suggestions for auto-digitized regions (PLAN.md §11.2 "Smart suggestions").
//!
//! The app sends the source image plus the regions that auto-digitize produced; a vision
//! model answers with a stitch type, fill angle and sewing order per region as JSON. The
//! suggestions are plain data: [`suggestions_to_command`] turns them into one proposed
//! `Command::Batch` that the app previews and applies like an assistant proposal.

use crate::http::{Http, QUICK_TIMEOUT, truncate};
use crate::prompt::SUGGEST_GUIDE;
use crate::provider;
use crate::session::ToolSession;
use crate::wire::{ChatRequest, ImageData, Msg, Part, ToolCall};
use crate::{ProviderConfig, Usage};
use kasnak_core::{Command, Design, Error, ObjectId, Result, Shape};
use kasnak_tools::summary::{
    bounds_json, id_prefix_len, key_params, object_bounds, resolve_object, round1, short_id, stitch_name,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// Maximum image size accepted by [`suggest_regions`] (bytes).
pub const MAX_SUGGEST_IMAGE_BYTES: usize = 4_500_000;
/// Maximum number of regions sent in one request.
pub const MAX_SUGGEST_REGIONS: usize = 100;

/// A suggestion for one region (object) of an auto-digitized design.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RegionSuggestion {
    /// The region's object id.
    pub id: ObjectId,
    /// Suggested stitch type: `"fill"`, `"satin"`, `"run"`, `"bean"` or `"contour"`;
    /// `None` = keep the current type.
    pub stitch: Option<String>,
    /// Suggested fill angle in degrees (0–360; meaningful for fill).
    pub angle_deg: Option<f64>,
    /// Suggested sewing position among the given regions (1 = first).
    pub order: Option<u32>,
    /// Short explanation from the model.
    pub reason: String,
}

/// Result of [`suggest_regions`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RegionSuggestions {
    pub suggestions: Vec<RegionSuggestion>,
    pub usage: Option<Usage>,
}

fn image_mime(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else if bytes.len() > 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some("image/webp")
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some("image/gif")
    } else {
        None
    }
}

/// Area (mm²) and average width (mm, ≈ 2·area / perimeter) of a closed path region.
fn area_and_width(design: &Design, id: ObjectId) -> Option<(f64, f64)> {
    let o = design.object(id)?;
    let Shape::Path { path } = &o.shape else { return None };
    if !path.is_closed() {
        return None;
    }
    let polys = path.transform(&o.transform).flatten(0.05);
    let area: f64 = polys.iter().map(|p| p.signed_area()).sum::<f64>().abs();
    let perimeter: f64 = polys.iter().map(|p| p.length()).sum();
    (perimeter > 0.0).then_some((area, 2.0 * area / perimeter))
}

fn region_list(design: &Design, ids: &[ObjectId], id_len: usize) -> String {
    let mut s = String::new();
    for id in ids {
        let Some(o) = design.object(*id) else { continue };
        let b = object_bounds(o);
        let thread = design.thread_of(o);
        let mut v = json!({
            "id": short_id(*id, id_len),
            "current": stitch_name(o),
            "params": key_params(o),
            "color": thread.color.to_hex(),
            "bounds": bounds_json(&b),
        });
        if !b.is_empty() {
            v["size"] = json!([round1(b.width()), round1(b.height())]);
        }
        if let Some((area, width)) = area_and_width(design, *id) {
            v["area_mm2"] = json!(round1(area));
            v["avg_width_mm"] = json!(round1(width));
        }
        s.push_str(&v.to_string());
        s.push('\n');
    }
    s
}

/// Parse the model's JSON answer into validated suggestions (ids restricted to `allowed`).
pub(crate) fn parse_suggestions(
    text: &str,
    design: &Design,
    allowed: &[ObjectId],
) -> Result<Vec<RegionSuggestion>> {
    let v = crate::fallback::extract_json(text)
        .ok_or_else(|| Error::Other("The model did not answer with suggestions (no JSON found).".into()))?;
    let items = match &v {
        Value::Array(a) => a.clone(),
        Value::Object(o) => o
            .get("regions")
            .or_else(|| o.get("suggestions"))
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default(),
        _ => Vec::new(),
    };
    let mut out: Vec<RegionSuggestion> = Vec::new();
    for item in items {
        let Some(id_ref) = item.get("id").and_then(Value::as_str) else { continue };
        let Ok(id) = resolve_object(design, id_ref) else { continue };
        if !allowed.contains(&id) || out.iter().any(|s| s.id == id) {
            continue;
        }
        let stitch =
            item.get("stitch").and_then(Value::as_str).map(|s| s.trim().to_ascii_lowercase()).and_then(|s| {
                match s.as_str() {
                    "fill" | "tatami" => Some("fill".to_string()),
                    "satin" => Some("satin".to_string()),
                    "run" | "running" => Some("run".to_string()),
                    "bean" | "triple" => Some("bean".to_string()),
                    "contour" | "spiral" => Some("contour".to_string()),
                    _ => None,
                }
            });
        let angle_deg = item
            .get("angle_deg")
            .or_else(|| item.get("angle"))
            .and_then(Value::as_f64)
            .filter(|a| a.is_finite())
            .map(|a| round1(a.rem_euclid(360.0)));
        let order = item
            .get("order")
            .and_then(Value::as_f64)
            .filter(|o| o.is_finite() && *o >= 1.0 && *o <= 100_000.0)
            .map(|o| o.round() as u32);
        let reason = truncate(item.get("reason").and_then(Value::as_str).unwrap_or("").trim(), 200);
        out.push(RegionSuggestion { id, stitch, angle_deg, order, reason });
    }
    Ok(out)
}

/// Ask a vision model for stitch-type, angle and order suggestions for `regions` (object
/// ids; empty = all objects, at most [`MAX_SUGGEST_REGIONS`]) of `design`, given the source
/// `image` (PNG/JPEG/WebP/GIF, at most [`MAX_SUGGEST_IMAGE_BYTES`]; downscale to ~1024 px).
///
/// Uses `config.vision_model` (or `config.model`). Cloud providers need `consented`.
pub async fn suggest_regions(
    config: &ProviderConfig,
    api_key: Option<&str>,
    image: &[u8],
    design: &Design,
    regions: &[ObjectId],
) -> Result<RegionSuggestions> {
    let api_key = provider::clean_key(api_key);
    provider::check_consent(config)?;
    provider::check_key(config, api_key)?;
    let model = config
        .vision_model
        .as_deref()
        .map(str::trim)
        .filter(|m| !m.is_empty())
        .unwrap_or(config.model.trim());
    if model.is_empty() {
        return Err(Error::Other(format!("No model is set for {}.", config.name)));
    }
    if !provider::model_supports_vision(config, model) {
        return Err(Error::Other(format!(
            "The model '{model}' cannot look at images. Set a vision model for {} in the AI settings.",
            config.name
        )));
    }
    let mime =
        image_mime(image).ok_or_else(|| Error::Invalid("the image must be PNG, JPEG, WebP or GIF".into()))?;
    if image.len() > MAX_SUGGEST_IMAGE_BYTES {
        return Err(Error::Invalid("the image is too large; downscale it to about 1024 pixels first".into()));
    }
    let ids: Vec<ObjectId> = if regions.is_empty() {
        design.objects.iter().map(|o| o.id).collect()
    } else {
        regions.iter().copied().filter(|id| design.object(*id).is_some()).collect()
    };
    let ids: Vec<ObjectId> = ids.into_iter().take(MAX_SUGGEST_REGIONS).collect();
    if ids.is_empty() {
        return Err(Error::Invalid("no regions to suggest for".into()));
    }
    let id_len = id_prefix_len(design);
    let text = format!(
        "The image below was auto-digitized into these regions (one JSON object per line; bounds = [x0, y0, x1, y1] mm):\n{}\nSuggest stitch type, angle and order for every region.",
        region_list(design, &ids, id_len)
    );
    use base64::Engine as _;
    let img =
        ImageData { mime: mime.into(), base64: base64::engine::general_purpose::STANDARD.encode(image) };
    let req = ChatRequest {
        model: model.to_string(),
        system: SUGGEST_GUIDE.to_string(),
        messages: vec![Msg::User(vec![Part::Text(text), Part::Image(img)])],
        tools: Vec::new(),
        max_tokens: 4096,
        json_output: true,
    };
    let timeout = provider::chat_timeout(config).max(QUICK_TIMEOUT);
    let http = Http::new(timeout)?;
    let resp = provider::chat(&http, config, api_key, &req)
        .await
        .map_err(|e| provider::error_context(config, model, api_key).describe(e))?;
    let suggestions = parse_suggestions(&resp.text, design, &ids)?;
    Ok(RegionSuggestions { suggestions, usage: resp.usage })
}

/// Turn suggestions into one proposed `Command::Batch` (label "AI: suggestions") plus
/// human-readable change lines. Suggestions that do not fit an object (e.g. satin for an
/// imported block) are skipped. Ordering only permutes the suggested regions among the
/// positions they already occupy; other objects keep their place.
pub fn suggestions_to_command(
    design: &Design,
    suggestions: &[RegionSuggestion],
) -> (Option<Command>, Vec<String>) {
    let mut session = ToolSession::new(design, &[], false);
    for s in suggestions {
        let Some(o) = design.object(s.id) else { continue };
        let id = s.id.to_string();
        let mut params = serde_json::Map::new();
        let target = s.stitch.clone().unwrap_or_else(|| o.stitch.name().to_string());
        if let Some(a) = s.angle_deg.filter(|_| target == "fill") {
            params.insert("angle_deg".into(), json!(a));
        }
        if s.stitch.is_some() {
            let args = json!({"ids": [id], "type": target, "params": Value::Object(params)});
            session.execute(&ToolCall { id: None, name: "set_stitch_type".into(), arguments: args });
        } else if !params.is_empty() {
            let args = json!({"ids": [id], "params": Value::Object(params)});
            session.execute(&ToolCall { id: None, name: "set_params".into(), arguments: args });
        }
    }
    // Order: permute the ordered regions within their current slots.
    let mut ordered: Vec<(u32, ObjectId)> = suggestions
        .iter()
        .filter_map(|s| s.order.map(|o| (o, s.id)))
        .filter(|(_, id)| design.object(*id).is_some())
        .collect();
    ordered.sort_by_key(|(o, _)| *o);
    if ordered.len() > 1 {
        let current: Vec<ObjectId> = session.design().objects.iter().map(|o| o.id).collect();
        let mut slots: Vec<usize> =
            ordered.iter().filter_map(|(_, id)| current.iter().position(|c| c == id)).collect();
        slots.sort_unstable();
        let mut next = current.clone();
        for (slot, (_, id)) in slots.iter().zip(ordered.iter()) {
            next[*slot] = *id;
        }
        if next != current {
            let order: Vec<String> = next.iter().map(|id| id.to_string()).collect();
            session.execute(&ToolCall {
                id: None,
                name: "reorder".into(),
                arguments: json!({"order": order}),
            });
        }
    }
    let (commands, changes, final_design) = session.into_parts();
    if commands.is_empty() || &final_design == design {
        return (None, Vec::new());
    }
    (Some(Command::Batch { commands, label: "AI: suggestions".into() }), changes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use kasnak_core::{FillParams, Object, Path, StitchKind};

    fn design() -> Design {
        let mut d = Design::new();
        for (i, name) in ["Background", "Leaf", "Outline"].iter().enumerate() {
            let w = 10.0 * (i + 1) as f64;
            d.objects.push(
                Object::new(
                    Shape::Path { path: Path::rect(0.0, 0.0, w, 4.0) },
                    StitchKind::Fill(FillParams::default()),
                    i,
                )
                .with_name(*name),
            );
        }
        d
    }

    #[test]
    fn parse_and_convert() {
        let d = design();
        let ids: Vec<ObjectId> = d.objects.iter().map(|o| o.id).collect();
        let len = id_prefix_len(&d);
        let text = format!(
            "```json\n{{\"regions\": [{{\"id\": \"{}\", \"stitch\": \"satin\", \"order\": 2, \"reason\": \"narrow\"}},\
             {{\"id\": \"{}\", \"stitch\": \"fill\", \"angle_deg\": -45, \"order\": 1}},\
             {{\"id\": \"unknown\", \"stitch\": \"fill\"}},\
             {{\"id\": \"{}\", \"stitch\": \"keep\"}}]}}\n```",
            short_id(ids[0], len),
            short_id(ids[1], len),
            short_id(ids[2], len)
        );
        let s = parse_suggestions(&text, &d, &ids).unwrap();
        assert_eq!(s.len(), 3);
        assert_eq!(s[0].stitch.as_deref(), Some("satin"));
        assert_eq!(s[1].angle_deg, Some(315.0));
        assert_eq!(s[2].stitch, None);
        let (cmd, changes) = suggestions_to_command(&d, &s);
        let cmd = cmd.expect("proposal");
        assert!(changes.iter().any(|c| c.contains("fill → satin")), "{changes:?}");
        let mut after = d.clone();
        kasnak_engine::apply_command(&mut after, cmd).unwrap();
        assert_eq!(after.objects[0].id, ids[1], "Leaf sewn first");
        assert_eq!(after.objects[1].id, ids[0]);
        assert!(matches!(after.objects[1].stitch, StitchKind::Satin(_)));
        let StitchKind::Fill(p) = &after.objects[0].stitch else { panic!() };
        assert_eq!(p.angle_deg, 315.0);
        assert!(parse_suggestions("no json here", &d, &ids).is_err());
    }

    #[test]
    fn image_types_and_regions() {
        assert_eq!(image_mime(b"\x89PNG\r\n\x1a\nrest"), Some("image/png"));
        assert_eq!(image_mime(&[0xFF, 0xD8, 0xFF, 0xE0]), Some("image/jpeg"));
        assert_eq!(image_mime(b"hello"), None);
        let d = design();
        let ids: Vec<ObjectId> = d.objects.iter().map(|o| o.id).collect();
        let list = region_list(&d, &ids, id_prefix_len(&d));
        assert!(list.contains("\"area_mm2\":40"), "{list}");
        assert_eq!(list.lines().count(), 3);
    }
}
