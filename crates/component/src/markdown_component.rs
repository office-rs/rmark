//! `MarkdownComponent` — the read-only interaction facade (spec §5.6).
//! Owns the document, the layout engine, the scene and the three-layer
//! dirty state; hosts forward events and paint through `RenderTarget`.

#[cfg(feature = "editing")]
use crate::callbacks::OnFormatChangeCallback;
use crate::callbacks::OutlineItem;
use crate::callbacks::{
    OnCaretChangeCallback, OnChangeCallback, OnImageStateChangeCallback, OnLayoutCompleteCallback,
    OnLinkClickCallback, OnOutlineChangeCallback, OnPointerCursorCallback,
    OnSelectionChangeCallback,
};
use crate::config::{Duration, FrameNeed, Instant, MarkdownConfig, Progressive};
use crate::event::{Hit, LinkTarget};
use crate::images::{ImageLoader, ImageState};
use crate::render_target::RenderTarget;
use crate::selection::{selected_source, selected_text};
use rmark_doc::{Block, Document, Inline, Node, Source};
use rmark_layout::{layout_blocks_full, DocumentLayout, LayoutEngine, Mode};
use rmark_theme::Theme;
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::sync::Arc;

/// The component: markdown 版的 `<textarea>`（只读一期）.
pub struct MarkdownComponent {
    pub(crate) config: MarkdownConfig,
    pub(crate) doc: Document,
    pub(crate) engine: LayoutEngine,
    pub(crate) layout: DocumentLayout,
    scene: imaging::record::Scene,
    pub(crate) needs_layout: bool,
    pub(crate) needs_scene: bool,
    pub(crate) scene_needs_paint: bool,
    pub(crate) revision: u64,
    saved_revision: u64,
    /// The text at the last save point (appendix G-2): the base the
    /// external-change merge diffs against. Refreshed by `load_source` /
    /// `reload` / `mark_saved` and a successful `reload_merge` only.
    pub(crate) saved_text: String,
    pub(crate) selection: Option<Range<usize>>,
    pub(crate) scroll: (f32, f32),
    pub(crate) drag_anchor: Option<usize>,
    pub(crate) dragging: bool,
    pub(crate) pressed_link: Option<LinkTarget>,
    pub(crate) hover_link: Option<Range<usize>>,
    pub(crate) pointer_was_pointer: bool,
    images: HashMap<String, (ImageState, Option<peniko::ImageData>)>,
    requested: HashSet<String>,
    loader: Option<Arc<dyn ImageLoader>>,
    pub(crate) on_change: Option<OnChangeCallback>,
    pub(crate) on_outline_change: Option<OnOutlineChangeCallback>,
    on_selection_change: Option<OnSelectionChangeCallback>,
    pub(crate) on_link_click: Option<OnLinkClickCallback>,
    on_image_state_change: Option<OnImageStateChangeCallback>,
    on_layout_complete: Option<OnLayoutCompleteCallback>,
    pub(crate) on_pointer_cursor: Option<OnPointerCursorCallback>,
    pub(crate) on_caret_change: Option<OnCaretChangeCallback>,
    /// Format-state reports under the caret / selection (editing feature).
    #[cfg(feature = "editing")]
    pub(crate) on_format_change: Option<OnFormatChangeCallback>,
    /// Whether the host currently reports focus (chrome + blink gate).
    pub(crate) focused: bool,
    /// Editing state, present exactly while editable (appendix E-2).
    #[cfg(feature = "editing")]
    pub(crate) editing: Option<crate::editing::EditState>,
}

impl MarkdownComponent {
    /// Native constructor: the engine discovers system fonts.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn new_native(config: MarkdownConfig) -> Self {
        Self::with_engine(LayoutEngine::new_native(config.theme.clone()), config)
    }

    /// Wasm constructor: no system fonts (the host registers slices).
    #[cfg(target_arch = "wasm32")]
    pub fn new_wasm(config: MarkdownConfig) -> Self {
        Self::with_engine(LayoutEngine::new_wasm(config.theme.clone()), config)
    }

    fn with_engine(engine: LayoutEngine, config: MarkdownConfig) -> Self {
        let empty = Document::new(Source::new(String::new()), Vec::new());
        let layout = DocumentLayout {
            blocks: Vec::new(),
            total_height: config.viewport_height * 0.0 + 48.0,
            width: config.viewport_width,
            content_x: 0.0,
            content_width: config.viewport_width,
            mode: config.mode,
            laid: 0,
            pending: false,
        };
        MarkdownComponent {
            engine,
            config,
            doc: empty,
            layout,
            scene: imaging::record::Scene::default(),
            needs_layout: true,
            needs_scene: true,
            scene_needs_paint: true,
            revision: 0,
            saved_revision: 0,
            saved_text: String::new(),
            selection: None,
            scroll: (0.0, 0.0),
            drag_anchor: None,
            dragging: false,
            pressed_link: None,
            hover_link: None,
            pointer_was_pointer: false,
            images: HashMap::new(),
            requested: HashSet::new(),
            loader: None,
            on_change: None,
            on_outline_change: None,
            on_selection_change: None,
            on_link_click: None,
            on_image_state_change: None,
            on_layout_complete: None,
            on_pointer_cursor: None,
            on_caret_change: None,
            #[cfg(feature = "editing")]
            on_format_change: None,
            focused: false,
            #[cfg(feature = "editing")]
            editing: None,
        }
    }

    // ----- configuration -----

    pub fn config(&self) -> &MarkdownConfig {
        &self.config
    }

    pub fn theme(&self) -> &Theme {
        &self.config.theme
    }

    pub fn set_theme(&mut self, theme: Theme) {
        self.config.theme = theme;
        self.engine.set_theme(self.config.theme.clone());
        self.needs_layout = true;
        self.needs_scene = true;
        self.scene_needs_paint = true;
    }

    pub fn mode(&self) -> Mode {
        self.config.mode
    }

    pub fn set_mode(&mut self, mode: Mode) {
        self.config.mode = mode;
        self.needs_layout = true;
        self.needs_scene = true;
        self.scene_needs_paint = true;
    }

    /// Turn editing on/off (appendix E-2, F-6): `true` creates the edit
    /// state — the layout mode stays untouched, an editable component
    /// accepts edits in every mode; `false` drops history and preedit.
    /// Without the `editing` feature this stays `false` (the Plan A
    /// contract — the methods above simply do not exist there).
    #[cfg(feature = "editing")]
    pub fn set_editable(&mut self, editable: bool) -> bool {
        if editable {
            if self.editing.is_none() {
                self.editing = Some(crate::editing::EditState::new());
            }
        } else {
            self.editing = None;
            if let Some(cb) = &self.on_caret_change {
                cb(None);
            }
        }
        true
    }

    /// Phase 1 read-only stub: editing needs the `editing` feature.
    #[cfg(not(feature = "editing"))]
    pub fn set_editable(&mut self, _editable: bool) -> bool {
        false
    }

    #[cfg(feature = "editing")]
    pub fn is_editable(&self) -> bool {
        self.editing.is_some()
    }

    #[cfg(not(feature = "editing"))]
    pub fn is_editable(&self) -> bool {
        false
    }

    // ----- content -----

    /// Load new source: revision bumps, the load is clean by definition,
    /// scroll and selection reset, everything re-lays.
    pub fn load_source(&mut self, text: &str) {
        let source = Source::new(text);
        self.doc = rmark_parser::parse(source, &self.config.parse_options.clone());
        self.revision += 1;
        self.saved_revision = self.revision;
        self.saved_text = text.to_owned();
        self.scroll = (0.0, 0.0);
        self.selection = None;
        self.needs_layout = true;
        self.needs_scene = true;
        self.scene_needs_paint = true;
        // New text invalidates the edit state wholesale: undo inverses and
        // preedit reference the old bytes (appendix E-6's reload rule).
        #[cfg(feature = "editing")]
        if let Some(state) = &mut self.editing {
            state.caret = 0;
            state.anchor = None;
            state.history.clear();
            state.preedit = None;
        }
        if let Some(cb) = &self.on_change {
            cb(self.doc.source());
        }
        if let Some(cb) = &self.on_outline_change {
            cb(&self.outline());
        }
    }

    pub fn source(&self) -> &Source {
        self.doc.source()
    }

    pub fn document(&self) -> &Document {
        &self.doc
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn is_dirty(&self) -> bool {
        self.revision != self.saved_revision
    }

    /// The text at the last save point (appendix G-2): what
    /// [`reload_merge`](crate::MarkdownComponent::reload_merge) diffs the
    /// external text against. Local edits never move it.
    pub fn saved_text(&self) -> &str {
        &self.saved_text
    }

    pub fn mark_saved(&mut self) {
        self.saved_revision = self.revision;
        self.saved_text = self.doc.text().to_owned();
    }

    // ----- fonts -----

    pub fn register_font_data(&mut self, data: Vec<u8>) -> bool {
        let ok = self.engine.fonts().register_font_data(data);
        if ok {
            self.needs_layout = true;
            self.needs_scene = true;
            self.scene_needs_paint = true;
        }
        ok
    }

    pub fn register_font_slice(
        &mut self,
        data: Vec<u8>,
        family_key: &str,
        slice_id: &str,
        display_name: Option<&str>,
    ) -> bool {
        let ok = self
            .engine
            .fonts()
            .register_font_slice(data, family_key, slice_id, display_name);
        if ok {
            self.needs_layout = true;
            self.needs_scene = true;
            self.scene_needs_paint = true;
        }
        ok
    }

    // ----- viewport / scrolling -----

    pub fn set_viewport_size(&mut self, width: f32, height: f32) {
        self.config.viewport_width = width;
        self.config.viewport_height = height;
        self.needs_layout = true;
        self.needs_scene = true;
        self.scene_needs_paint = true;
    }

    pub fn viewport(&self) -> rmark_renderer::Viewport {
        rmark_renderer::Viewport {
            width: self.config.viewport_width,
            height: self.config.viewport_height,
            scroll_x: self.scroll.0,
            scroll_y: self.scroll.1,
        }
    }

    pub fn scroll_position(&self) -> (f32, f32) {
        self.scroll
    }

    pub fn scroll_to(&mut self, x: f32, y: f32) {
        let _ = x;
        let max_y = (self.layout.estimate_total_height() - self.config.viewport_height).max(0.0);
        self.scroll.0 = 0.0;
        self.scroll.1 = y.clamp(0.0, max_y);
    }

    /// The current layout (possibly partially laid under `Progressive::Idle`).
    pub fn layout(&self) -> &DocumentLayout {
        &self.layout
    }

    pub fn outline(&self) -> Vec<OutlineItem> {
        self.doc
            .headings()
            .into_iter()
            .map(|h| OutlineItem {
                level: h.level,
                id: h.id.to_string(),
                text: h.text,
                source_offset: h.span.start,
            })
            .collect()
    }

    // ----- geometry -----

    /// The hit at viewport coordinates.
    pub fn hit_test(&self, x: f32, y: f32) -> Option<Hit> {
        let mut offset = self.layout.hit_test(x + self.scroll.0, y + self.scroll.1)?;
        // Snap down to a char boundary against the REAL source text (a
        // linear offset inside a 1:1 segment can sit mid-char).
        while offset > 0 && !self.doc.text().is_char_boundary(offset) {
            offset -= 1;
        }
        let block = self
            .layout
            .blocks
            .iter()
            .position(|b| b.span.contains(&offset))
            .unwrap_or(0);
        let link = self.link_target_at(offset);
        Some(Hit {
            source_offset: offset,
            block,
            link,
        })
    }

    /// The viewport-space rectangle of a source offset.
    pub fn rect_of(&self, source_offset: usize) -> Option<rmark_layout::Rect> {
        let mut rect = self.layout.rect_of(source_offset)?;
        rect.y0 -= self.scroll.1;
        rect.y1 -= self.scroll.1;
        rect.x0 -= self.scroll.0;
        rect.x1 -= self.scroll.0;
        Some(rect)
    }

    pub fn scroll_to_source(&mut self, offset: usize) {
        if let Some(y) = self.layout.y_of_source(offset) {
            self.scroll_to(0.0, y);
            self.needs_scene = true;
            self.scene_needs_paint = true;
        }
    }

    pub fn scroll_to_anchor(&mut self, slug: &str) -> bool {
        match self.doc.anchor_target(slug) {
            Some(offset) => {
                self.scroll_to_source(offset);
                true
            }
            None => false,
        }
    }

    pub fn visible_source_range(&self) -> Range<usize> {
        self.layout
            .visible_source_range(self.scroll.1..(self.scroll.1 + self.config.viewport_height))
    }

    /// The code block body containing `offset`, if any.
    pub fn code_block_source_at(&self, offset: usize) -> Option<&str> {
        let block = self.doc.block_at(offset)?;
        if let Block::CodeBlock { body, .. } = &block.kind {
            Some(&self.doc.text()[body.clone()])
        } else {
            None
        }
    }

    // ----- selection -----

    pub fn selection(&self) -> Option<Range<usize>> {
        self.selection.clone()
    }

    pub fn set_selection(&mut self, sel: Option<Range<usize>>) {
        self.selection = sel;
        self.needs_scene = true;
        self.scene_needs_paint = true;
        if let Some(cb) = &self.on_selection_change {
            cb(self.selection.clone());
        }
        // Every selection move (clicks, drags, keyboard, collapse) is a
        // format-state move; edits fire separately after their caret report.
        #[cfg(feature = "editing")]
        self.fire_format_change();
    }

    pub fn select_all(&mut self) {
        let len = self.doc.text().len();
        self.set_selection(Some(0..len));
    }

    pub fn selected_text(&self) -> String {
        match &self.selection {
            Some(sel) => selected_text(&self.doc, sel, self.config.mode),
            None => String::new(),
        }
    }

    pub fn selected_source(&self) -> Option<&str> {
        self.selection
            .as_ref()
            .map(|sel| selected_source(&self.doc, sel))
    }

    // ----- images -----

    pub fn set_image_loader(&mut self, loader: Arc<dyn ImageLoader>) {
        self.loader = Some(loader);
    }

    /// The host answers a loader request: decode to RGBA8, register the
    /// intrinsic size, dirty everything, report Ready (or Failed).
    pub fn provide_image(&mut self, url: &str, result: Result<Vec<u8>, String>) -> bool {
        if !self.requested.contains(url) {
            return false;
        }
        match result {
            Ok(bytes) => match image::load_from_memory(&bytes) {
                Ok(decoded) => {
                    let rgba = decoded.to_rgba8();
                    let (w, h) = (rgba.width(), rgba.height());
                    let data = peniko::ImageData {
                        data: peniko::Blob::new(std::sync::Arc::new(rgba.into_raw())),
                        format: peniko::ImageFormat::Rgba8,
                        alpha_type: peniko::ImageAlphaType::Alpha,
                        width: w,
                        height: h,
                    };
                    self.engine.set_image_size(url, w, h);
                    self.images
                        .insert(url.to_string(), (ImageState::Ready, Some(data)));
                    self.needs_layout = true;
                    self.needs_scene = true;
                    self.scene_needs_paint = true;
                    if let Some(cb) = &self.on_image_state_change {
                        cb(url, &ImageState::Ready);
                    }
                    true
                }
                Err(e) => self.fail_image(url, e.to_string()),
            },
            Err(e) => self.fail_image(url, e),
        }
    }

    fn fail_image(&mut self, url: &str, err: String) -> bool {
        self.images
            .insert(url.to_string(), (ImageState::Failed(err.clone()), None));
        self.needs_scene = true;
        self.scene_needs_paint = true;
        if let Some(cb) = &self.on_image_state_change {
            cb(url, &ImageState::Failed(err));
        }
        true
    }

    // ----- callbacks -----

    pub fn on_change(&mut self, cb: OnChangeCallback) {
        self.on_change = Some(cb);
    }

    pub fn on_outline_change(&mut self, cb: OnOutlineChangeCallback) {
        self.on_outline_change = Some(cb);
    }

    pub fn on_selection_change(&mut self, cb: OnSelectionChangeCallback) {
        self.on_selection_change = Some(cb);
    }

    pub fn on_link_click(&mut self, cb: OnLinkClickCallback) {
        self.on_link_click = Some(cb);
    }

    pub fn on_image_state_change(&mut self, cb: OnImageStateChangeCallback) {
        self.on_image_state_change = Some(cb);
    }

    pub fn on_layout_complete(&mut self, cb: OnLayoutCompleteCallback) {
        self.on_layout_complete = Some(cb);
    }

    pub fn on_pointer_cursor(&mut self, cb: OnPointerCursorCallback) {
        self.on_pointer_cursor = Some(cb);
    }

    /// Caret rectangle reports (viewport coordinates). Not feature-gated:
    /// a read-only host can watch `None → Some` when editing turns on.
    pub fn on_caret_change(&mut self, cb: OnCaretChangeCallback) {
        self.on_caret_change = Some(cb);
    }

    /// Format-state reports under the caret / selection (editing feature).
    /// Fired on selection moves and after edits / undo / redo / transforms.
    #[cfg(feature = "editing")]
    pub fn on_format_change(&mut self, cb: OnFormatChangeCallback) {
        self.on_format_change = Some(cb);
    }

    // ----- events -----

    // ----- rendering -----

    /// Lay (if dirty), request missing images, compose the scene, present.
    /// Returns whether the frame reached the target.
    pub fn render(&mut self, target: &mut dyn RenderTarget) {
        self.update_layout();
        self.request_images();
        if self.needs_scene {
            self.update_scene();
        }
        let presented = target.draw_scene(&self.scene);
        self.scene_needs_paint = !presented;
        if self.needs_layout || self.needs_scene {
            // A re-layout invalidates the scene again; the host comes back.
            self.needs_scene = true;
        }
    }

    /// What the host should do next.
    pub fn needs_frame(&self) -> FrameNeed {
        if self.needs_layout || self.needs_scene || self.scene_needs_paint {
            return FrameNeed::Now;
        }
        if self.layout.pending {
            return FrameNeed::At(Duration::ZERO);
        }
        // An editable, focused component always has a blink coming (E-4).
        #[cfg(feature = "editing")]
        if self.focused {
            if let Some(state) = &self.editing {
                let remaining = state.next_blink_ms.saturating_sub(state.now_ms());
                return FrameNeed::At(Duration::from_millis(remaining));
            }
        }
        FrameNeed::None
    }

    /// The options for the next layout pass (editing off): the config's
    /// own options — no focus rides along. The editing-on variant lives
    /// in `editing.rs` (LivePreview focus wiring).
    #[cfg(not(feature = "editing"))]
    pub(crate) fn layout_opts(&self) -> rmark_layout::LayoutOptions {
        self.config.layout.clone()
    }

    pub(crate) fn update_layout(&mut self) {
        if !self.needs_layout && self.layout.pending {
            // Continue the tail: one budgeted step per frame.
            let was_pending = self.layout.pending;
            let width = self.config.viewport_width;
            let opts = self.layout_opts();
            let still = self
                .engine
                .layout_step(&mut self.layout, &self.doc, width, &opts, 32);
            if was_pending && !still {
                if let Some(cb) = &self.on_layout_complete {
                    cb();
                }
            }
            self.needs_scene = true;
            return;
        }
        if !self.needs_layout {
            return;
        }
        match self.config.progressive {
            Progressive::Off => {
                let theme = self.config.theme.clone();
                let width = self.config.viewport_width;
                let mode = self.config.mode;
                let opts = self.layout_opts();
                let images = self.engine.image_sizes().clone();
                self.layout = layout_blocks_full(
                    self.engine.fonts(),
                    &theme,
                    &self.doc,
                    width,
                    mode,
                    &opts,
                    &images,
                );
            }
            Progressive::Idle => {
                let visible = self.scroll.1..(self.scroll.1 + self.config.viewport_height);
                self.layout = self.engine.layout_viewport(
                    &self.doc,
                    self.config.viewport_width,
                    self.config.mode,
                    &self.layout_opts(),
                    visible,
                );
            }
        }
        self.needs_layout = false;
        self.needs_scene = true;
    }

    fn update_scene(&mut self) {
        let theme = self.config.theme.clone();
        let scrollbar = if self.layout.estimate_total_height() > self.config.viewport_height {
            let total = self.layout.estimate_total_height();
            let visible = self.config.viewport_height;
            let ratio = (visible / total).clamp(0.0, 1.0);
            let thumb_h = ratio * visible;
            let max_thumb_y = visible - thumb_h;
            let scroll_ratio = if total > visible {
                self.scroll.1 / (total - visible)
            } else {
                0.0
            };
            Some(rmark_renderer::ScrollbarState {
                thumb_y: scroll_ratio * max_thumb_y,
                thumb_h,
            })
        } else {
            None
        };
        #[cfg(feature = "editing")]
        let (caret, preedit) = self.editing_chrome();
        #[cfg(not(feature = "editing"))]
        let (caret, preedit) = (None, None);
        let chrome = rmark_renderer::Chrome {
            selection: self.selection.clone(),
            hover_link: self.hover_link.clone(),
            scrollbar,
            focus: self.focused,
            caret,
            preedit,
        };
        let images: HashMap<String, peniko::ImageData> = self
            .images
            .iter()
            .filter_map(|(url, (state, data))| {
                data.clone()
                    .map(|data| (url.clone(), data))
                    .filter(|_| *state == ImageState::Ready)
            })
            .collect();
        let viewport = self.viewport();
        self.scene = rmark_renderer::build_scene(&self.layout, &theme, &viewport, &chrome, &images);
        self.needs_scene = false;
    }

    fn request_images(&mut self) {
        let mut urls = Vec::new();
        collect_image_urls(self.doc.blocks(), &mut urls);
        for url in urls {
            if self.images.contains_key(&url) || self.requested.contains(&url) {
                continue;
            }
            if let Some(loader) = &self.loader {
                self.requested.insert(url.clone());
                self.images.insert(url.clone(), (ImageState::Pending, None));
                if let Some(cb) = &self.on_image_state_change {
                    cb(&url, &ImageState::Pending);
                }
                loader.request(&url);
            }
        }
    }

    // ----- link resolution -----

    /// The link target at a source offset: footnote refs inside the hit
    /// resolve to their definition; `#anchor` destinations scroll inside;
    /// everything else goes to the host.
    fn link_target_at(&self, offset: usize) -> Option<LinkTarget> {
        if let Some(number) = self.footnote_number_at(offset) {
            return Some(LinkTarget::Footnote(number));
        }
        let link = self.doc.link_at(offset)?;
        let dest = match link {
            Inline::Link { dest, .. } => dest.clone(),
            _ => return None,
        };
        if let Some(slug) = dest.strip_prefix('#') {
            Some(LinkTarget::Anchor(slug.to_string()))
        } else {
            Some(LinkTarget::Url(dest))
        }
    }

    /// The source range of the link containing `offset` (hover chrome).
    /// The source range of the link containing `offset` (hover chrome):
    /// the innermost inline at the offset when it sits inside a link.
    pub(crate) fn link_range_at(&self, offset: usize) -> Option<Range<usize>> {
        self.doc
            .inline_at(offset)
            .and_then(|(span, kind)| matches!(kind, Inline::Link { .. }).then_some(span))
    }

    /// The number of the footnote reference at `offset`.
    pub(crate) fn footnote_number_at(&self, offset: usize) -> Option<usize> {
        match self.doc.inline_at(offset) {
            Some((
                _,
                Inline::FootnoteRef {
                    number: Some(n), ..
                },
            )) => Some(*n),
            _ => None,
        }
    }

    /// The visible cluster (Text node's span) containing `offset`.
    pub(crate) fn visible_cluster_at(&self, offset: usize) -> Option<Range<usize>> {
        match self.doc.inline_at(offset) {
            Some((span, Inline::Text { .. })) => Some(span),
            _ => None,
        }
    }

    pub(crate) fn dispatch_link(&mut self, target: LinkTarget) {
        match target {
            LinkTarget::Anchor(slug) => {
                self.scroll_to_anchor(&slug);
            }
            LinkTarget::Footnote(number) => {
                // Scroll to the definition block (its source offset).
                for block in self.doc.blocks() {
                    if let Block::FootnoteDef { number: n, .. } = &block.kind {
                        if *n == number {
                            self.scroll_to_source(block.span.start);
                            return;
                        }
                    }
                }
            }
            LinkTarget::Url(url) => {
                if let Some(cb) = &self.on_link_click {
                    cb(LinkTarget::Url(url));
                }
            }
        }
    }

    /// The Instant now (target-correct clock).
    pub fn now(&self) -> Instant {
        Instant::now()
    }
}

/// Collect every image url in the tree (block images first; inline
/// placeholders have no url worth requesting).
fn collect_image_urls(blocks: &[Node<Block>], out: &mut Vec<String>) {
    for block in blocks {
        match &block.kind {
            Block::Paragraph(inlines) => {
                for node in inlines {
                    if let Inline::Image { dest, .. } = &node.kind {
                        if !dest.is_empty() {
                            out.push(dest.clone());
                        }
                    }
                }
            }
            Block::List { items, .. } | Block::BlockQuote(items) | Block::Item(items) => {
                collect_image_urls(items, out);
            }
            Block::FootnoteDef { blocks, .. } => collect_image_urls(blocks, out),
            _ => {}
        }
    }
}
