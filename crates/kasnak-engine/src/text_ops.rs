//! Lettering operations of the engine (wave K4): text expansion as the engine sews it,
//! "Convert text to objects" (LT-18), font information and conversion (LT-02, LT-04, LT-15,
//! LT-16) and embedded font assets (D-55).

use crate::Engine;
use crate::generation::{GenEnv, generate};
use kasnak_core::{Command, Design, Error, FontRef, Group, GroupId, Object, ObjectId, Result, Shape};
use std::collections::HashMap;
use std::sync::Arc;

/// The engine's asset store: content-addressed name → bytes (backdrop images, embedded fonts).
pub(crate) type Assets = HashMap<String, Arc<Vec<u8>>>;

/// Prefix of embedded font asset names (`font-<16 hex>.kasfont`, `.ttf`, `.otf`).
pub const FONT_ASSET_PREFIX: &str = "font-";

/// Undo label of [`Engine::text_to_objects`].
pub const TEXT_TO_OBJECTS_LABEL: &str = "Convert text to objects";

/// Expand a text object as the engine sews it: glyph parameters of `version`, embedded fonts
/// from `assets`, and the text's envelope applied to every glyph (see [`crate::envelope`]).
pub(crate) fn expand(object: &Object, version: u32, assets: Option<&Assets>) -> Result<Vec<Object>> {
    let lookup = |name: &str| assets.and_then(|a| a.get(name).cloned());
    let mut glyphs = kasnak_text::expand_text_with_assets(object, version, &lookup)?;
    crate::envelope::warp_glyphs(object, &mut glyphs)?;
    Ok(glyphs)
}

/// Asset names of the embedded fonts a design uses.
pub(crate) fn font_assets(design: &Design) -> impl Iterator<Item = &str> {
    design.objects.iter().filter_map(|o| match &o.shape {
        Shape::Text(spec) => match &spec.font {
            FontRef::Embedded { asset } if !asset.is_empty() => Some(asset.as_str()),
            _ => None,
        },
        _ => None,
    })
}

/// Does the object use the embedded font `asset`?
fn uses_font(o: &Object, asset: &str) -> bool {
    matches!(&o.shape, Shape::Text(spec) if matches!(&spec.font, FontRef::Embedded { asset: a } if a == asset))
}

/// A short name for the group of converted letters: the text's object name, else its first
/// line (at most 40 characters).
fn group_name(o: &Object, text: &str) -> String {
    if !o.name.trim().is_empty() {
        return o.name.clone();
    }
    let line = text.lines().find(|l| !l.trim().is_empty()).unwrap_or("").trim();
    let mut name: String = line.chars().take(40).collect();
    if name.is_empty() {
        name = "Text".into();
    }
    name
}

impl Engine {
    /// "Convert text to objects" (LT-18): replace the text object `id` by its letters as ordinary
    /// objects, as one undo step labelled [`TEXT_TO_OBJECTS_LABEL`]. The letters are expanded
    /// exactly as the text is sewn — the design's defaults version, the current fonts (embedded
    /// fonts from the assets), per-letter overrides, borders, shadows and colours, and the
    /// envelope baked into the shapes — so every letter generates the same stitches as inside
    /// the text. They take the text's place in the sewing order and become a new group (named
    /// after the text) inside the text's group, if it had one. They keep the text's `visible`,
    /// `locked` and `guide` flags; the last letter gets the text's connector; machine-function
    /// pins go to the letter with the nearest needle drop. Returns the new object ids in sewing
    /// order.
    ///
    /// Errors: unknown id, not a text object, a text that cannot be expanded (e.g. a missing
    /// font) or that has no letters.
    pub fn text_to_objects(&mut self, id: ObjectId) -> Result<Vec<ObjectId>> {
        let design = self.design.clone();
        let index = design.object_index(id).ok_or_else(|| Error::Invalid(format!("no object {id}")))?;
        let text = &design.objects[index];
        let Shape::Text(spec) = &text.shape else {
            return Err(Error::Invalid("only text objects can be converted to objects".into()));
        };
        let mut glyphs = expand(text, design.settings.defaults_version, Some(&self.assets))?;
        if glyphs.is_empty() {
            return Err(Error::Invalid("the text has no letters to convert".into()));
        }
        let n = glyphs.len();
        for (k, g) in glyphs.iter_mut().enumerate() {
            g.visible = text.visible;
            g.locked = text.locked;
            g.guide = text.guide;
            if k + 1 == n {
                g.connector = text.connector;
            }
        }
        if !text.pins.is_empty() {
            let machine = self.machine();
            let fabric = self.fabric();
            let env = GenEnv {
                machine: &machine,
                fabric: &fabric,
                version: design.settings.defaults_version,
                assets: Some(&self.assets),
                motifs: &design.motifs,
            };
            let drops: Vec<Vec<kasnak_core::Point>> = glyphs
                .iter()
                .map(|g| {
                    generate(g, &env)
                        .map(|s| {
                            s.stitches
                                .stitches
                                .iter()
                                .filter(|c| c.kind == kasnak_core::CmdKind::Stitch)
                                .map(|c| c.pos())
                                .collect()
                        })
                        .unwrap_or_default()
                })
                .collect();
            for pin in &text.pins {
                let best = drops
                    .iter()
                    .enumerate()
                    .map(|(k, pts)| (k, pts.iter().map(|p| p.dist(pin.at)).fold(f64::INFINITY, f64::min)))
                    .min_by(|a, b| a.1.total_cmp(&b.1))
                    .map_or(n - 1, |(k, _)| k);
                glyphs[best].pins.push(pin.clone());
            }
        }
        let ids: Vec<ObjectId> = glyphs.iter().map(|g| g.id).collect();

        // Groups: the letters become a group inside the text's group (if any).
        let mut groups: Vec<Group> = design.groups.clone();
        let parent = design.group_of(id).map(|g| g.id);
        for g in &mut groups {
            g.members.retain(|m| *m != id);
        }
        groups.push(Group {
            id: GroupId::new_v4(),
            name: group_name(text, &spec.text),
            parent,
            members: ids.clone(),
            collapsed: false,
        });

        let mut commands = vec![Command::RemoveObjects { ids: vec![id] }];
        commands.extend(
            glyphs
                .into_iter()
                .enumerate()
                .map(|(k, object)| Command::AddObject { object, index: Some(index + k) }),
        );
        commands.push(Command::SetGroups { groups });
        self.apply(Command::Batch { commands, label: TEXT_TO_OBJECTS_LABEL.into() })?;
        Ok(ids)
    }

    /// Store a font (a `.kasfont` from [`Engine::convert_font`], or a TrueType / OpenType file)
    /// as a design asset for `FontRef::Embedded { asset }` (D-55) and return its
    /// content-addressed name (`font-<16 hex>.kasfont`, `.ttf` or `.otf`). Like images, storing
    /// is not an undo step; the font is saved in `.kas` files while a text object (or an undo
    /// step) uses it. Text objects that were waiting for this font regenerate. `file_name` is
    /// only used for error messages.
    pub fn put_font_asset(&mut self, bytes: &[u8], file_name: &str) -> Result<String> {
        if bytes.len() > crate::MAX_ASSET_BYTES {
            return Err(Error::Invalid(format!(
                "{file_name} is too large ({} MB; the limit is {} MB)",
                bytes.len().div_ceil(1024 * 1024),
                crate::MAX_ASSET_BYTES / (1024 * 1024)
            )));
        }
        if kasnak_text::font_asset_name(bytes).is_none() {
            return Err(Error::Invalid(format!("{file_name} is not a font Kasnak can read")));
        }
        let ext = font_extension(bytes);
        let name = format!("{FONT_ASSET_PREFIX}{:016x}.{ext}", crate::assets::fnv1a64(bytes));
        if !self.assets.contains_key(&name) {
            self.assets.insert(name.clone(), Arc::new(bytes.to_vec()));
            // Results cached while the font was missing are stale now.
            self.cache.retain(|_, e| !uses_font(&e.object, &name));
            self.preview_cache.retain(|_, e| !uses_font(&e.object, &name));
            self.outline_cache.retain(|_, (o, _)| !uses_font(o, &name));
            self.pattern = None;
            self.blocks = None;
            self.colorways = None;
        }
        Ok(name)
    }

    /// Size range, characters, kind and licence of a font (LT-02, LT-15, LT-16; forwards
    /// `kasnak_text::font_info_with_assets` with the design's embedded fonts).
    pub fn font_info(&self, font: &FontRef) -> Result<kasnak_text::FontInfo> {
        let lookup = |name: &str| self.assets.get(name).cloned();
        kasnak_text::font_info_with_assets(font, &lookup)
    }

    /// Convert a TrueType / OpenType font into a Kasnak embroidery font (LT-04, D-55;
    /// forwards `kasnak_text::convert_font`). The licence of a user font is the user's
    /// responsibility.
    pub fn convert_font(file_name: &str, bytes: &[u8]) -> Result<kasnak_text::ConvertedFont> {
        kasnak_text::convert_font(file_name, bytes)
    }
}

/// File extension of a font asset: `kasfont` for Kasnak fonts, else `otf` / `ttf` by magic.
fn font_extension(bytes: &[u8]) -> &'static str {
    if bytes.starts_with(b"OTTO") {
        "otf"
    } else if bytes.starts_with(&[0, 1, 0, 0]) || bytes.starts_with(b"true") || bytes.starts_with(b"ttcf") {
        "ttf"
    } else {
        kasnak_text::KASFONT_EXTENSION
    }
}
