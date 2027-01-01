//! The input & query method surface of `WasmMarkdown` (the JS-side API
//! the SDK's `wasmTypes.ts` mirrors): content, scroll/outline queries,
//! selection, images, theme/mode, and the flat pointer/key handlers.
//!
//! Coordinates are CSS px everywhere (appendix C-2); the `ctrl` argument
//! of the key/pointer handlers is the JS `ctrlKey || metaKey` (rmark's
//! kernel `Modifiers` has no meta field — Cmd+A on macOS must select).

#[cfg(target_arch = "wasm32")]
use crate::options;
#[cfg(target_arch = "wasm32")]
use crate::wasm_markdown::WasmMarkdown;
#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::*;

/// Source-unique char codepoints, ascending — the font slice planner's
/// input (the SDK computes the same list TS-side; this is the shared
/// truth for tests).
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn unique_codepoints(text: &str) -> Vec<u32> {
    let mut cps: Vec<u32> = text.chars().map(|c| c as u32).collect();
    cps.sort_unstable();
    cps.dedup();
    cps
}

/// Every image url in the tree (blocks and inline containers, recursed),
/// deduped preserving first-occurrence order — `ensureImages`' input.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn collect_image_urls(blocks: &[rmark_doc::Node<rmark_doc::Block>]) -> Vec<String> {
    let mut urls = Vec::new();
    let mut seen = std::collections::HashSet::new();
    walk_blocks(blocks, &mut urls, &mut seen);
    urls
}

fn walk_blocks(
    blocks: &[rmark_doc::Node<rmark_doc::Block>],
    out: &mut Vec<String>,
    seen: &mut std::collections::HashSet<String>,
) {
    use rmark_doc::Block;
    for node in blocks {
        match &node.kind {
            Block::Paragraph(inlines) | Block::Heading { inlines, .. } => {
                walk_inlines(inlines, out, seen);
            }
            Block::List { items, .. } | Block::Item(items) | Block::BlockQuote(items) => {
                walk_blocks(items, out, seen);
            }
            Block::Table { head, body, .. } => {
                for cell in head {
                    walk_inlines(&cell.kind.inlines, out, seen);
                }
                for row in body {
                    for cell in row {
                        walk_inlines(&cell.kind.inlines, out, seen);
                    }
                }
            }
            Block::FootnoteDef { blocks, .. } => walk_blocks(blocks, out, seen),
            _ => {}
        }
    }
}

fn walk_inlines(
    inlines: &[rmark_doc::Node<rmark_doc::Inline>],
    out: &mut Vec<String>,
    seen: &mut std::collections::HashSet<String>,
) {
    use rmark_doc::Inline;
    for node in inlines {
        match &node.kind {
            Inline::Image { dest, alt, .. } => {
                if !dest.is_empty() && seen.insert(dest.clone()) {
                    out.push(dest.clone());
                }
                walk_inlines(alt, out, seen);
            }
            Inline::Emphasis(inner) | Inline::Strong(inner) | Inline::Strikethrough(inner) => {
                walk_inlines(inner, out, seen);
            }
            Inline::Link { children, .. } => walk_inlines(children, out, seen),
            _ => {}
        }
    }
}

#[cfg(test)]
#[path = "wasm_markdown_methods_tests.rs"]
mod wasm_markdown_methods_tests;

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen]
impl WasmMarkdown {
    /// Replace the source; layout restarts, callbacks fire as usual.
    #[wasm_bindgen(js_name = loadSource)]
    pub fn load_source(&mut self, text: &str) -> Result<(), JsValue> {
        self.component.load_source(text);
        Ok(())
    }

    /// The source revision (bumped by load_source).
    #[wasm_bindgen(js_name = revision)]
    pub fn revision(&self) -> u32 {
        self.component.revision() as u32
    }

    /// Whether progressive layout still has pending blocks.
    #[wasm_bindgen(js_name = layoutPending)]
    pub fn layout_pending(&self) -> bool {
        self.component.layout().pending
    }

    /// The document outline as the `onOutlineChange` JSON shape.
    #[wasm_bindgen(js_name = outline)]
    pub fn outline(&self) -> Result<JsValue, JsValue> {
        let payload = crate::wasm_callbacks::outline_json(&self.component.outline());
        js_sys::JSON::parse(&payload)
    }

    /// Scroll to an in-document anchor; false when the slug is unknown.
    #[wasm_bindgen(js_name = scrollToAnchor)]
    pub fn scroll_to_anchor(&mut self, slug: &str) -> bool {
        self.component.scroll_to_anchor(slug)
    }

    /// Scroll so the given source offset is visible.
    #[wasm_bindgen(js_name = scrollToSource)]
    pub fn scroll_to_source(&mut self, offset: usize) {
        self.component.scroll_to_source(offset);
    }

    /// Current scroll position, CSS px: `[x, y]`.
    #[wasm_bindgen(js_name = scrollPosition)]
    pub fn scroll_position(&self) -> Vec<f32> {
        let (x, y) = self.component.scroll_position();
        vec![x, y]
    }

    /// The visible source range: `[start, end]`.
    #[wasm_bindgen(js_name = visibleSourceRange)]
    pub fn visible_source_range(&self) -> Vec<usize> {
        let range = self.component.visible_source_range();
        vec![range.start, range.end]
    }

    /// Point query (CSS px): `{offset,block,link}` JSON, or `null`.
    #[wasm_bindgen(js_name = hitTest)]
    pub fn hit_test(&self, x: f32, y: f32) -> Result<JsValue, JsValue> {
        let payload = options::hit_json(self.component.hit_test(x, y).as_ref());
        js_sys::JSON::parse(&payload)
    }

    /// The rect of one source offset (CSS px): `{x,y,width,height}`
    /// JSON, or `null`.
    #[wasm_bindgen(js_name = rectOf)]
    pub fn rect_of(&self, offset: usize) -> Result<JsValue, JsValue> {
        let payload = options::rect_json(self.component.rect_of(offset));
        js_sys::JSON::parse(&payload)
    }

    /// The code block body at this offset (for host copy buttons).
    #[wasm_bindgen(js_name = codeBlockSourceAt)]
    pub fn code_block_source_at(&self, offset: usize) -> Option<String> {
        self.component
            .code_block_source_at(offset)
            .map(str::to_string)
    }

    /// Current selection: `[start, end]` or null.
    #[wasm_bindgen(js_name = selection)]
    pub fn selection(&self) -> Option<Vec<usize>> {
        self.component
            .selection()
            .map(|range| vec![range.start, range.end])
    }

    /// Set the selection (source byte offsets).
    #[wasm_bindgen(js_name = setSelection)]
    pub fn set_selection(&mut self, start: usize, end: usize) -> Result<(), JsValue> {
        self.component.set_selection(Some(start..end));
        Ok(())
    }

    /// Select the whole document.
    #[wasm_bindgen(js_name = selectAll)]
    pub fn select_all(&mut self) {
        self.component.select_all();
    }

    /// Visible text of the selection (markers stripped, escapes undone).
    #[wasm_bindgen(js_name = selectedText)]
    pub fn selected_text(&self) -> String {
        self.component.selected_text()
    }

    /// Raw source slice of the selection, or null.
    #[wasm_bindgen(js_name = selectedSource)]
    pub fn selected_source(&self) -> Option<String> {
        self.component.selected_source().map(str::to_string)
    }

    /// The whole source text — the kernel's truth. Edits (typing,
    /// transforms, undo) change it without an SDK load in sight, so the
    /// SDK re-reads it when `onChange` fires.
    #[wasm_bindgen(js_name = source)]
    pub fn source(&self) -> String {
        self.component.source().text().to_owned()
    }

    /// Source-unique codepoints, ascending (font slice planning).
    #[wasm_bindgen(js_name = codepoints)]
    pub fn codepoints(&self) -> Vec<u32> {
        unique_codepoints(self.component.source().text())
    }

    /// Every image url in the tree, deduped in order.
    #[wasm_bindgen(js_name = imageUrls)]
    pub fn image_urls(&self) -> Vec<String> {
        collect_image_urls(self.component.document().blocks())
    }

    /// Hand decoded image bytes to the kernel. CPU instances return
    /// false (vello_cpu cannot draw image brushes, appendix C-3) — the
    /// block stays a placeholder.
    #[wasm_bindgen(js_name = provideImage)]
    pub fn provide_image(&mut self, url: &str, bytes: &[u8]) -> Result<bool, JsValue> {
        if self.target.is_cpu() {
            // vello_cpu cannot draw image brushes (appendix C-3): the SDK
            // learns the delivery failed and the block stays a placeholder.
            // The export engine mirrors the component's deliveries, so it
            // is not fed either (a CPU instance exports placeholders).
            return Ok(false);
        }
        // Same bytes to the export engine (Plan G): it keeps its own
        // decoded copy — wasm_markdown.rs explains the split worlds.
        #[cfg(feature = "pdf-export")]
        crate::wasm_markdown::export_engine_provide_image(url, bytes);
        Ok(self.component.provide_image(url, Ok(bytes.to_vec())))
    }

    /// Override theme tokens ('light' | 'dark' | partial theme JSON).
    #[wasm_bindgen(js_name = setTheme)]
    pub fn set_theme(&mut self, spec: &str) -> Result<(), JsValue> {
        let theme = options::parse_theme(Some(spec)).map_err(|e| JsValue::from_str(&e))?;
        let c = theme.colors.bg;
        self.target
            .set_base_color(peniko::Color::from_rgba8(c.r, c.g, c.b, c.a));
        self.component.set_theme(theme);
        Ok(())
    }

    /// Rendered (0), Source (1) or LivePreview (anything else) mode.
    #[wasm_bindgen(js_name = setMode)]
    pub fn set_mode(&mut self, mode: u8) {
        self.component.set_mode(options::parse_mode(mode));
    }

    /// Pointer down (CSS px; `ctrl` = ctrlKey || metaKey).
    // wasm-bindgen JS boundary: the exported signature must stay flat.
    #[allow(clippy::too_many_arguments)]
    #[wasm_bindgen(js_name = handlePointerDown)]
    pub fn handle_pointer_down(
        &mut self,
        button: u32,
        x: f32,
        y: f32,
        shift: bool,
        ctrl: bool,
        alt: bool,
        meta: bool,
        click_count: u32,
    ) -> Result<(), JsValue> {
        let event = rmark_component::ViewEvent::MouseDown {
            button: options::parse_button(button),
            x,
            y,
            modifiers: options::modifiers(shift, ctrl || meta, alt),
            // Synthetic MouseEvents can carry e.detail == 0; clamp to the
            // >= 1 convention the single/double-click match relies on.
            click_count: click_count.max(1) as u16,
        };
        self.component.handle_event(&event);
        Ok(())
    }

    /// Pointer up (CSS px; `ctrl` = ctrlKey || metaKey).
    #[allow(clippy::too_many_arguments)]
    #[wasm_bindgen(js_name = handlePointerUp)]
    pub fn handle_pointer_up(
        &mut self,
        button: u32,
        x: f32,
        y: f32,
        shift: bool,
        ctrl: bool,
        alt: bool,
        meta: bool,
    ) -> Result<(), JsValue> {
        let event = rmark_component::ViewEvent::MouseUp {
            button: options::parse_button(button),
            x,
            y,
            modifiers: options::modifiers(shift, ctrl || meta, alt),
        };
        self.component.handle_event(&event);
        Ok(())
    }

    /// Pointer move (CSS px).
    #[wasm_bindgen(js_name = handlePointerMove)]
    pub fn handle_pointer_move(&mut self, x: f32, y: f32) -> Result<(), JsValue> {
        self.component
            .handle_event(&rmark_component::ViewEvent::MouseMove { x, y });
        Ok(())
    }

    /// Wheel scroll (CSS px deltas; the SDK converts wheel units).
    #[wasm_bindgen(js_name = handleMouseScroll)]
    pub fn handle_mouse_scroll(&mut self, delta_x: f32, delta_y: f32) -> Result<(), JsValue> {
        self.component
            .handle_event(&rmark_component::ViewEvent::MouseScroll { delta_x, delta_y });
        Ok(())
    }

    /// Key down; recognized keys per `parse_key`, others ignored.
    #[wasm_bindgen(js_name = handleKeyDown)]
    pub fn handle_key_down(
        &mut self,
        key: &str,
        shift: bool,
        ctrl: bool,
        alt: bool,
        meta: bool,
    ) -> Result<(), JsValue> {
        // Unrecognized keys are dropped: the SDK only forwards the keys
        // rmark reacts to, and parse_key is the single vocabulary.
        if let Some(key) = options::parse_key(key, ctrl || meta) {
            let event = rmark_component::ViewEvent::KeyDown {
                key,
                modifiers: options::modifiers(shift, ctrl || meta, alt),
            };
            self.component.handle_event(&event);
        }
        Ok(())
    }

    #[wasm_bindgen(js_name = handleFocusGained)]
    pub fn handle_focus_gained(&mut self) -> Result<(), JsValue> {
        self.component
            .handle_event(&rmark_component::ViewEvent::FocusGained);
        Ok(())
    }

    #[wasm_bindgen(js_name = handleFocusLost)]
    pub fn handle_focus_lost(&mut self) -> Result<(), JsValue> {
        self.component
            .handle_event(&rmark_component::ViewEvent::FocusLost);
        Ok(())
    }

    /// Register a whole font; true when the engine accepted the bytes.
    #[wasm_bindgen(js_name = registerFont)]
    pub fn register_font(&mut self, bytes: &[u8]) -> Result<bool, JsValue> {
        // Same bytes to the export engine (Plan G; wasm_markdown.rs
        // explains the split worlds).
        #[cfg(feature = "pdf-export")]
        crate::wasm_markdown::export_engine_register_font(bytes);
        Ok(self.component.register_font_data(bytes.to_vec()))
    }

    /// Register one font slice under a family key.
    #[wasm_bindgen(js_name = registerFontSlice)]
    pub fn register_font_slice(
        &mut self,
        bytes: &[u8],
        family: &str,
        slice_id: &str,
        display_name: Option<String>,
    ) -> Result<bool, JsValue> {
        // The export engine has no slice concept: it takes the whole
        // font file and dedupes by fingerprint, so every slice delivery
        // of the same file registers exactly once (wasm_markdown.rs).
        #[cfg(feature = "pdf-export")]
        crate::wasm_markdown::export_engine_register_font(bytes);
        Ok(self.component.register_font_slice(
            bytes.to_vec(),
            family,
            slice_id,
            display_name.as_deref(),
        ))
    }
}

/// The PDF export surface (Plan G task 5): only in the full build — the
/// `/view` SDK build (`--no-default-features`) drops this whole block,
/// and `exportPdf` with it. Export does not depend on editing.
#[cfg(all(target_arch = "wasm32", feature = "pdf-export"))]
#[wasm_bindgen]
impl WasmMarkdown {
    /// Export the component's CURRENT source (the kernel's truth — edits
    /// change it without an SDK load in sight) as PDF bytes. Synchronous:
    /// the JS side defers every callback payload, so nothing re-enters
    /// the instance while this holds it (appendix C-7). `opts_json` is
    /// the optional camelCase options object string `parse_pdf_options`
    /// pins (null = all defaults); a broken object is the Err half.
    /// Warnings (taller-than-page blocks, images the host never
    /// provided) are engine-internal and dropped here.
    #[wasm_bindgen(js_name = exportPdf)]
    pub fn export_pdf(&mut self, opts_json: Option<String>) -> Result<Vec<u8>, JsValue> {
        let opts =
            options::parse_pdf_options(opts_json.as_deref()).map_err(|e| JsValue::from_str(&e))?;
        // Copy the source out first: the component borrow ends before
        // the export engine (an independent world) is touched.
        let text = self.component.source().text().to_owned();
        crate::wasm_markdown::with_export_engine(|engine| {
            rmark_export::to_pdf_with_warnings(&text, &opts, engine)
        })
        .map(|(bytes, _)| bytes)
        .map_err(|e| {
            JsValue::from_str(&match e {
                // Name the fix: the export engine never discovers fonts.
                rmark_export::ExportError::NoFonts => "no fonts registered: call exportPdf only \
                 after fonts are registered (the fonts / fontSlices init options, or \
                 registerFont* on this instance)"
                    .to_string(),
                rmark_export::ExportError::Parse(m) => format!("failed to export PDF: {m}"),
                rmark_export::ExportError::Pdf(m) => format!("failed to export PDF: {m}"),
            })
        })
    }
}

/// The editing surface (spec §5.12 + §5.14, appendix E): only in the full
/// build — the `/view` SDK build (`--no-default-features`) drops this
/// whole block, and `setEditable` with it.
#[cfg(target_arch = "wasm32")]
#[cfg(feature = "editing")]
#[wasm_bindgen]
impl WasmMarkdown {
    /// Turn editing on/off; on switches to source mode. False without the
    /// feature is impossible here — the method only exists with it.
    #[wasm_bindgen(js_name = setEditable)]
    pub fn set_editable(&mut self, editable: bool) -> bool {
        self.component.set_editable(editable)
    }

    #[wasm_bindgen(js_name = undo)]
    pub fn undo(&mut self) -> bool {
        self.component.undo()
    }

    #[wasm_bindgen(js_name = redo)]
    pub fn redo(&mut self) -> bool {
        self.component.redo()
    }

    #[wasm_bindgen(js_name = canUndo)]
    pub fn can_undo(&self) -> bool {
        self.component.can_undo()
    }

    #[wasm_bindgen(js_name = canRedo)]
    pub fn can_redo(&self) -> bool {
        self.component.can_redo()
    }

    /// The caret (selection head), a source byte offset.
    #[wasm_bindgen(js_name = cursor)]
    pub fn cursor(&self) -> usize {
        self.component.cursor()
    }

    #[wasm_bindgen(js_name = setCursor)]
    pub fn set_cursor(&mut self, pos: usize) {
        self.component.set_cursor(pos);
    }

    #[wasm_bindgen(js_name = select)]
    pub fn select(&mut self, anchor: usize, head: usize) {
        self.component.select(anchor, head);
    }

    /// Replace the source wholesale: history cleared, marked clean, caret
    /// to zero.
    #[wasm_bindgen(js_name = reload)]
    pub fn reload(&mut self, text: &str) {
        self.component.reload(text);
    }

    #[wasm_bindgen(js_name = isDirty)]
    pub fn is_dirty(&self) -> bool {
        self.component.is_dirty()
    }

    #[wasm_bindgen(js_name = markSaved)]
    pub fn mark_saved(&mut self) {
        self.component.mark_saved();
    }

    /// The caret rectangle (viewport CSS px) or `null`.
    #[wasm_bindgen(js_name = caretRect)]
    pub fn caret_rect(&self) -> Result<JsValue, JsValue> {
        let payload = options::rect_json(self.component.caret_rect());
        js_sys::JSON::parse(&payload)
    }

    /// Whether an IME composition is live (the SDK gates key forwarding).
    #[wasm_bindgen(js_name = isComposing)]
    pub fn is_composing(&self) -> bool {
        self.composing
    }

    /// IME composition update; an empty text cancels. The source is never
    /// touched during composition (appendix E-5/E-7).
    #[wasm_bindgen(js_name = handleImePreedit)]
    pub fn handle_ime_preedit(
        &mut self,
        text: &str,
        cursor_start: Option<u32>,
        cursor_end: Option<u32>,
    ) -> Result<(), JsValue> {
        let cursor = match (cursor_start, cursor_end) {
            (Some(start), Some(end)) => Some((start as usize, end as usize)),
            (Some(start), None) => Some((start as usize, start as usize)),
            _ => None,
        };
        self.component
            .handle_event(&rmark_component::ViewEvent::ImePreedit {
                text: text.to_owned(),
                cursor,
            });
        self.composing = !text.is_empty();
        Ok(())
    }

    /// IME commit: the text lands exactly once.
    #[wasm_bindgen(js_name = handleImeCommit)]
    pub fn handle_ime_commit(&mut self, text: &str) -> Result<(), JsValue> {
        self.component
            .handle_event(&rmark_component::ViewEvent::ImeCommit {
                text: text.to_owned(),
            });
        self.composing = false;
        Ok(())
    }

    /// Paste: the plain-text flavor plus the optional `text/html` flavor
    /// (appendix G-4); the component normalizes line endings to the
    /// document's dominant style and prefers the richer markdown.
    #[wasm_bindgen(js_name = handlePaste)]
    pub fn handle_paste(&mut self, text: &str, html: Option<String>) -> Result<(), JsValue> {
        self.component
            .handle_event(&rmark_component::ViewEvent::Paste {
                text: text.to_owned(),
                html,
            });
        Ok(())
    }

    /// Run a structured transform (Plan E task 7) against the current
    /// selection / caret as one undo group: false when refused (not
    /// editable, no target). `args` is the optional JSON object string the
    /// SDK built; a bad name or bad args is the Err half.
    #[wasm_bindgen(js_name = executeTransform)]
    pub fn execute_transform(&mut self, name: &str, args: Option<String>) -> Result<bool, JsValue> {
        let transform =
            options::parse_transform(name, args.as_deref()).map_err(|e| JsValue::from_str(&e))?;
        Ok(self.component.execute(transform))
    }

    /// The formatting under the caret / across the selection, as the same
    /// JSON shape the `onFormatChange` payload carries.
    #[wasm_bindgen(js_name = formatState)]
    pub fn format_state(&self) -> Result<JsValue, JsValue> {
        let payload = options::format_state_json(&self.component.format_state());
        js_sys::JSON::parse(&payload)
    }

    /// Format-state reports (the slot-fires-into contract): the kernel
    /// fires at every selection / edit site; payload = `formatState()`'s
    /// JSON string parsed at the boundary, deferred by the JS side like
    /// every other callback (appendix C-7).
    #[wasm_bindgen(js_name = setOnFormatChange)]
    pub fn set_on_format_change(&mut self, callback: Option<js_sys::Function>) {
        *self.callbacks.on_format_change.borrow_mut() = callback;
    }
}
