//! Font bytes -> gpui `FontId` cache (appendix D-3's replay half).
//!
//! The Scene IR carries raw font bytes (`peniko::FontData`, face index
//! included) but no family name, while gpui resolves fonts BY family
//! string and `add_fonts` returns nothing. The cache keys on the blob's
//! Arc identity (the layout shares one `Arc` per font across all glyph
//! runs — no hashing of multi-MB CJK bytes per run), parses the face's
//! name table for its family on first sight, registers the bytes through
//! `TextSystem::add_fonts`, and resolves the family once.
//!
//! Cache miss path: (1) parse the name table for family + OS/2 weight +
//! italic; (2) `add_fonts` with owning bytes (one copy per distinct
//! font, paid once); (3) resolve `Font { family, weight, style }` once;
//! (4) memoize the FontId on the Arc-identity key forever after.

use std::collections::HashMap;

use gpui::{FontId, TextSystem};
use imaging::peniko::FontData;

/// Face identity parsed from the font's own tables: the name-id-1 family
/// record + OS/2 weight + italic flag. Resolving by family ALONE
/// collapses real bold/italic faces onto the regular FontId: the IR
/// carries the BOLD file's bytes and glyph ids, and a weight-400 query
/// returns the regular face — painting bold glyph ids through the
/// regular atlas renders wrong glyphs, not merely wrong weight (rword
/// review C2).
pub struct FaceInfo {
    pub family: String,
    pub weight: u16,
    pub italic: bool,
}

pub fn parse_face(bytes: &[u8], index: u32) -> Option<FaceInfo> {
    let face = ttf_parser::Face::parse(bytes, index).ok()?;
    let mut family: Option<String> = None;
    for name in face.names() {
        if name.name_id != ttf_parser::name_id::FAMILY {
            continue;
        }
        // First decodable family record wins (fonts put the canonical/
        // English name first in practice).
        if family.is_none() {
            family = name.to_string();
        }
    }
    Some(FaceInfo {
        family: family?,
        weight: face
            .tables()
            .os2
            .map(|os2| os2.weight().to_number())
            .unwrap_or(400),
        italic: face.is_italic(),
    })
}

/// The family name of a face, for tests and diagnostics.
pub fn parse_family(bytes: &[u8], index: u32) -> Option<String> {
    parse_face(bytes, index).map(|f| f.family)
}

#[derive(Default)]
pub struct FontCache {
    /// (blob Arc address, byte len, face index) -> resolved FontId.
    /// ARC IDENTITY is the dedup key (not content hashing): the layout
    /// hands out ONE shared Arc per font, so every glyph run of that font
    /// hits the same entry with zero hashing of multi-MB CJK bytes.
    map: HashMap<(usize, usize, u32), FontId>,
}

impl FontCache {
    pub fn new() -> Self {
        Self::default()
    }

    /// Resolve (registering on first sight) the FontId for a scene font.
    /// `None` only when the bytes are unparsable or registration fails —
    /// callers fall back to skipping the run (matching the degraded-
    /// gracefully stance of the other sink paths).
    pub fn font_id(&mut self, ts: &TextSystem, data: &FontData, index: u32) -> Option<FontId> {
        let bytes = data.data.as_ref();
        let key = (bytes.as_ptr() as usize, bytes.len(), index);
        if let Some(id) = self.map.get(&key) {
            return Some(*id);
        }
        let info = parse_face(bytes, index)?;
        // add_fonts takes owning Cow bytes: one Vec copy per distinct
        // font per process (worst case a full CJK face) — paid once.
        ts.add_fonts(vec![std::borrow::Cow::Owned(bytes.to_vec())])
            .ok()?;
        // Resolve with the FACE's own weight/style so a real bold/italic
        // face does not collapse onto the regular one.
        let query = gpui::Font {
            family: info.family.into(),
            features: Default::default(),
            fallbacks: None,
            weight: gpui::FontWeight(info.weight as f32),
            style: if info.italic {
                gpui::FontStyle::Italic
            } else {
                gpui::FontStyle::Normal
            },
        };
        let id = ts.resolve_font(&query);
        self.map.insert(key, id);
        Some(id)
    }
}
