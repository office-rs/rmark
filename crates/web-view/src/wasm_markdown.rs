//! `WasmMarkdown` — the wasm-bindgen handle the TS SDK drives. Ported
//! from rword's `WasmWord` with the rmark surface: read-only phase-1
//! component, no IME layer, no page bitmap cache, no zoom.

#[cfg(target_arch = "wasm32")]
use rmark_component::{FrameNeed, MarkdownComponent, MarkdownConfig};
#[cfg(target_arch = "wasm32")]
use rmark_layout::LayoutOptions;
#[cfg(target_arch = "wasm32")]
use rmark_parser::ParseOptions;
#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::*;

#[cfg(target_arch = "wasm32")]
use crate::dual_target::ProductionTarget;
#[cfg(target_arch = "wasm32")]
use crate::options;
#[cfg(target_arch = "wasm32")]
use crate::wasm_callbacks::JsCallbacks;

/// One markdown viewer instance: the kernel component, its presentation
/// target, the replay scale (dpr) and the CSS-px viewport size it was
/// last resized to.
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen]
pub struct WasmMarkdown {
    pub(crate) component: MarkdownComponent,
    pub(crate) target: ProductionTarget,
    pub(crate) scale: f32,
    pub(crate) css_size: (f32, f32),
    pub(crate) callbacks: JsCallbacks,
    /// Whether an IME composition is live (appendix E-7): tracked from the
    /// `handleImePreedit` / `handleImeCommit` call flow (the kernel keeps
    /// its preedit private); the SDK reads `isComposing` to gate key
    /// forwarding.
    #[cfg(feature = "editing")]
    pub(crate) composing: bool,
}

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen]
impl WasmMarkdown {
    /// Render one frame and return the host loop's next scheduling need
    /// (appendix C-7, rword's `render_frame` contract): 0.0 = render again
    /// immediately, >0 = ms until the next needed frame, -1.0 = suspend
    /// until an external event kicks the loop.
    pub fn render_frame(&mut self) -> Result<f64, JsValue> {
        // The caret blink rides the frame loop (appendix E-4): the `At(ms)`
        // return below is the next flip.
        #[cfg(feature = "editing")]
        self.component.tick_blink();
        self.component.render(&mut self.target);
        Ok(match self.component.needs_frame() {
            FrameNeed::Now => 0.0,
            FrameNeed::At(d) => d.as_secs_f64() * 1000.0,
            FrameNeed::None => -1.0,
        })
    }

    /// Whether this instance runs the CPU canvas fallback (created via
    /// `create_wasm_markdown_cpu` because WebGPU was unavailable). Constant
    /// for the instance's lifetime.
    #[wasm_bindgen(js_name = "isCpuFallback")]
    pub fn is_cpu_fallback(&self) -> bool {
        self.target.is_cpu()
    }

    /// Handle viewport resize — arguments are CSS px (appendix C-2): the
    /// component stays in CSS px, the target gets device px (CSS ×
    /// `scale`). The target's own 0 guard keeps the last good size while
    /// the container is hidden.
    pub fn handle_resize(&mut self, width: f32, height: f32) -> Result<(), JsValue> {
        self.component.set_viewport_size(width, height);
        self.target
            .resize((width * self.scale) as u32, (height * self.scale) as u32);
        self.css_size = (width, height);
        Ok(())
    }

    /// Push the replay scale (device px ÷ CSS px, the dpr). Called by the
    /// SDK BEFORE the first `handleResize` and again when the window
    /// moves between displays; re-resizes the target at the stored CSS
    /// size so the surface dimensions follow immediately (rword order).
    #[wasm_bindgen(js_name = setScaleFactor)]
    pub fn set_scale_factor(&mut self, scale: f32) -> Result<(), JsValue> {
        self.scale = scale;
        self.target.set_scale(scale);
        self.target.resize(
            (self.css_size.0 * self.scale) as u32,
            (self.css_size.1 * self.scale) as u32,
        );
        Ok(())
    }

    // ---- JS Callback Registration ----
    //
    // Slot stores only; the wiring lives in `setup_bridge_callbacks`
    // (wasm_callbacks.rs). The SDK defers every payload (microtask;
    // onLayoutComplete macrotask) — see the callbacks module doc.

    #[wasm_bindgen(js_name = setOnChange)]
    pub fn set_on_change(&mut self, callback: Option<js_sys::Function>) {
        *self.callbacks.on_change.borrow_mut() = callback;
    }

    #[wasm_bindgen(js_name = setOnOutlineChange)]
    pub fn set_on_outline_change(&mut self, callback: Option<js_sys::Function>) {
        *self.callbacks.on_outline_change.borrow_mut() = callback;
    }

    #[wasm_bindgen(js_name = setOnSelectionChange)]
    pub fn set_on_selection_change(&mut self, callback: Option<js_sys::Function>) {
        *self.callbacks.on_selection_change.borrow_mut() = callback;
    }

    #[wasm_bindgen(js_name = setOnLinkClick)]
    pub fn set_on_link_click(&mut self, callback: Option<js_sys::Function>) {
        *self.callbacks.on_link_click.borrow_mut() = callback;
    }

    #[wasm_bindgen(js_name = setOnImageStateChange)]
    pub fn set_on_image_state_change(&mut self, callback: Option<js_sys::Function>) {
        *self.callbacks.on_image_state_change.borrow_mut() = callback;
    }

    #[wasm_bindgen(js_name = setOnLayoutComplete)]
    pub fn set_on_layout_complete(&mut self, callback: Option<js_sys::Function>) {
        *self.callbacks.on_layout_complete.borrow_mut() = callback;
    }

    #[wasm_bindgen(js_name = setOnPointerCursor)]
    pub fn set_on_pointer_cursor(&mut self, callback: Option<js_sys::Function>) {
        *self.callbacks.on_pointer_cursor.borrow_mut() = callback;
    }

    /// Caret rectangle reports (viewport CSS px; `{x,y,width,height}` or
    /// `null`). Not feature-gated: a read-only host sees `null` until
    /// editing turns on. Blink never fires it; the SDK repositions the IME
    /// layer per frame instead.
    #[wasm_bindgen(js_name = setOnCaretChange)]
    pub fn set_on_caret_change(&mut self, callback: Option<js_sys::Function>) {
        *self.callbacks.on_caret_change.borrow_mut() = callback;
    }
}

#[cfg(target_arch = "wasm32")]
impl WasmMarkdown {
    /// Internal constructor. Called by the factory functions
    /// (`create_wasm_markdown` / `create_wasm_markdown_cpu`) after
    /// render-target initialization. The component is constructed fresh
    /// (`new_wasm` — no system fonts; fonts arrive via `registerFont*`).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new_internal(
        width: f32,
        height: f32,
        mode: u8,
        theme: Option<&str>,
        scale_factor: f32,
        progressive_idle: bool,
        show_frontmatter: bool,
        show_html_blocks: bool,
        target: ProductionTarget,
    ) -> Result<Self, JsValue> {
        let theme = options::parse_theme(theme).map_err(|e| JsValue::from_str(&e))?;
        let layout = LayoutOptions {
            show_frontmatter,
            show_html_blocks,
            // The web line has no editing focus wiring yet: LivePreview
            // lays the whole document rendered until a task adds it.
            focus: None,
        };
        let config = MarkdownConfig {
            viewport_width: width,
            viewport_height: height,
            // Stored, unused by the kernel: the dpr is applied at replay
            // time (appendix C-2).
            scale_factor,
            theme,
            mode: options::parse_mode(mode),
            parse_options: ParseOptions::default(),
            layout,
            progressive: options::parse_progressive(progressive_idle),
        };
        let component = MarkdownComponent::new_wasm(config);

        let mut md = Self {
            component,
            target,
            scale: scale_factor,
            css_size: (width, height),
            callbacks: JsCallbacks::default(),
            #[cfg(feature = "editing")]
            composing: false,
        };
        md.setup_bridge_callbacks();
        Ok(md)
    }
}

// ---- PDF export engine (Plan G task 5) ----
//
// The export world (spec §5.1) NEVER shares the interactive FontStack:
// the component's font registry is a live layout surface (slices arrive
// per family on demand and re-lay the view), while the export engine
// needs a fixed, first-registration-ordered font world for
// deterministic bytes. The engine is therefore a SEPARATE instance kept
// in a thread_local, fed with the SAME bytes every `registerFont*` /
// `provideImage` call hands the component — `register_font` dedupes by
// fingerprint, so repeated slice deliveries of one font file register
// exactly once, and a duplicate url replaces.

#[cfg(feature = "pdf-export")]
thread_local! {
    static EXPORT_ENGINE: std::cell::RefCell<rmark_export::ExportEngine> =
        std::cell::RefCell::new(rmark_export::ExportEngine::new());
}

/// Feed the export engine one font registration (same bytes as the
/// component's call). The engine's bool is ignored: the component's
/// return value is the wasm surface's truth, and the engine accepts
/// exactly the bytes the component's font stack accepts.
#[cfg(feature = "pdf-export")]
pub(crate) fn export_engine_register_font(bytes: &[u8]) {
    EXPORT_ENGINE.with(|engine| {
        let _ = engine.borrow_mut().register_font(bytes.to_vec());
    });
}

/// Feed the export engine one image delivery (same bytes as the
/// component's call; the engine decodes its own RGBA8 copy).
#[cfg(feature = "pdf-export")]
pub(crate) fn export_engine_provide_image(url: &str, bytes: &[u8]) {
    EXPORT_ENGINE.with(|engine| {
        let _ = engine.borrow_mut().provide_image(url, bytes.to_vec());
    });
}

/// Run `f` with the thread's export engine (the `exportPdf` pipeline).
/// The `borrow_mut` cannot re-enter: `exportPdf` makes no JS calls while
/// it holds the borrow, and the JS side defers every callback payload
/// (appendix C-7).
#[cfg(feature = "pdf-export")]
pub(crate) fn with_export_engine<R>(f: impl FnOnce(&mut rmark_export::ExportEngine) -> R) -> R {
    EXPORT_ENGINE.with(|engine| f(&mut engine.borrow_mut()))
}
