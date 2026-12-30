//! The layout engine's font stack: a [`FontRegistry`] plus a shaper
//! snapshot rebuilt whenever the font-set epoch moves. Registering fonts
//! never clones the font bytes — the registry keeps them in an
//! Arc-backed `peniko::Blob` inside the loader.

use office_rs_fonts::{FontLoader, FontRegistrar, FontRegistry, TextShaper};
use rmark_theme::Theme;

/// Fonts for one layout engine: the registrar (append-only) and a shaper
/// kept in sync with the font-set epoch.
pub struct FontStack {
    registry: FontRegistry,
    /// The shaper plus the epoch it was built from; `None` until first use.
    shaper: Option<(TextShaper, u64)>,
}

impl FontStack {
    pub fn new(loader: FontLoader) -> Self {
        FontStack {
            registry: FontRegistry::new(loader),
            shaper: None,
        }
    }

    /// Append font data (a whole font file). Bytes move into the loader's
    /// blob storage — never cloned.
    pub fn register_font_data(&mut self, data: Vec<u8>) -> bool {
        let ok = self.registry.register_font_data(data);
        if ok {
            self.shaper = None;
        }
        ok
    }

    /// Append one font slice under a family key (web SDK chunk delivery).
    pub fn register_font_slice(
        &mut self,
        data: Vec<u8>,
        family_key: &str,
        slice_id: &str,
        display_name: Option<&str>,
    ) -> bool {
        let ok = self
            .registry
            .register_font_slice(data, family_key, slice_id, display_name);
        if ok {
            self.shaper = None;
        }
        ok
    }

    /// Families registered through this stack (system fonts excluded).
    pub fn registered_family_names(&self) -> Vec<String> {
        self.registry.registered_family_names()
    }

    /// The font-set epoch: bumps once per successful registration. Block
    /// caches key on it (spec §5.4).
    pub fn epoch(&self) -> u64 {
        self.registry.epoch()
    }

    /// The shaper, rebuilt when fonts registered since it was made.
    pub fn shaper(&mut self) -> &mut TextShaper {
        let epoch = self.registry.epoch();
        let fresh = self
            .shaper
            .as_ref()
            .is_some_and(|(_, built)| *built == epoch);
        if !fresh {
            self.shaper = Some((TextShaper::new(self.registry.loader().clone()), epoch));
        }
        // The write above always fills the slot; `get_or_insert_with` keeps
        // the access total without a panic macro (the fallback never runs,
        // and builds an empty loader rather than lie about the epoch).
        let (shaper, _) = self
            .shaper
            .get_or_insert_with(|| (TextShaper::new(FontLoader::new()), epoch));
        shaper
    }
}

/// One layout engine: fonts + theme. Fonts come from the system (native)
/// or from registered data only (wasm — golden tests always use this so
/// digests never depend on the host's fonts).
pub struct LayoutEngine {
    fonts: FontStack,
    theme: Theme,
    /// Registered intrinsic image sizes (url → (w, h)); images layout as
    /// placeholders until theirs arrives (spec §5.8).
    pub(crate) image_sizes: std::collections::HashMap<String, (u32, u32)>,
}

impl LayoutEngine {
    pub fn new_native(theme: Theme) -> Self {
        LayoutEngine {
            fonts: FontStack::new(FontLoader::new()),
            theme,
            image_sizes: std::collections::HashMap::new(),
        }
    }

    /// No system font discovery — golden tests use ONLY this constructor.
    pub fn new_wasm(theme: Theme) -> Self {
        LayoutEngine {
            fonts: FontStack::new(FontLoader::new_wasm()),
            theme,
            image_sizes: std::collections::HashMap::new(),
        }
    }

    pub fn fonts(&mut self) -> &mut FontStack {
        &mut self.fonts
    }

    pub fn theme(&self) -> &Theme {
        &self.theme
    }

    pub fn set_theme(&mut self, theme: Theme) {
        self.theme = theme;
    }

    /// Shape the IME preedit as one unwrapped body-style line (appendix
    /// E-5): rect at the origin, baseline and glyphs relative to it, the
    /// body line-height multiplier. The renderer translates the line to the
    /// caret and draws it with a composition underline; empty text shapes
    /// nothing.
    pub fn shape_preedit(&mut self, text: &str, theme: &Theme) -> Option<crate::place::PlacedLine> {
        if text.is_empty() {
            return None;
        }
        // A width no composition string can exceed: the line never wraps —
        // overlong preedit is clipped at draw time, not re-broken.
        const UNWRAPPED_WIDTH: f32 = 4096.0;
        let block = crate::text_block::TextBlock::layout(
            &mut self.fonts,
            theme,
            &[rmark_doc::Node {
                kind: rmark_doc::Inline::Text {
                    text: text.to_owned(),
                },
                span: 0..text.len(),
            }],
            crate::types::RunStyle::body(theme.sizes.base),
            UNWRAPPED_WIDTH,
            0.0,
            0.0,
            rmark_doc::Alignment::None,
        );
        block.lines.into_iter().next()
    }
}
