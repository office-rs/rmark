//! rmark-web-view — WASM + WebGPU bindings over the rmark kernel
//! (spec §5.13, appendix C).
//!
//! The entry points are the two async factories [`create_wasm_markdown`]
//! (WebGPU) and [`create_wasm_markdown_cpu`] (vello_cpu canvas fallback),
//! both returning a [`wasm_markdown::WasmMarkdown`] handle the TS SDK
//! drives: `render_frame() -> 0 | ms | -1`, flat event handlers, and
//! `setOnXxx` callback slots (js_sys::Function — no `Closure`, all DOM
//! listeners live on the TS side).
//!
//! Coordinates: the component and every event argument are CSS px; the
//! canvas backing store and the GPU surface are device px (CSS × dpr).
//! The dpr reaches the adapter via `setScaleFactor` and is applied at
//! replay time (`replay_transformed(Affine::scale(scale))`) — the kernel
//! always works in CSS px (appendix C-2).
//!
//! Native `cargo test` covers the target-independent logic: init-arg
//! parsing (`options`), dual-target dispatch (`dual_target`), and the
//! callback payload JSON builders (`wasm_callbacks`). The GPU/CPU targets
//! and the wasm-bindgen surface are `#[cfg(target_arch = "wasm32")]`.

// Always compiled: native tests cover the parse/dispatch/JSON seam and
// the pure CPU-fallback policy (pixel cap, vello_cpu raster).
mod cpu_raster;
mod dual_target;
mod options;
mod raster_cap;
mod wasm_callbacks;
mod wasm_markdown_methods;

// wasm-only: platform glue (native builds link none of it).
#[cfg(target_arch = "wasm32")]
mod cpu_canvas_render_target;
#[cfg(target_arch = "wasm32")]
mod webgpu_render_target;
#[cfg(target_arch = "wasm32")]
mod wasm_markdown;

#[cfg(target_arch = "wasm32")]
pub use webgpu_render_target::WebGpuRenderTarget;

#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::*;

/// Create a WasmMarkdown instance presenting through WebGPU.
///
/// Ordering contract (appendix C-4, rword precedent): probe the adapter
/// FIRST and keep the canvas context virgin until WebGPU is known-good —
/// `create_surface` permanently binds the canvas to a webgpu context, and
/// a canvas accepts exactly ONE context type for its lifetime. A failure
/// here must leave the SDK's CPU fallback able to obtain a 2d context on
/// the SAME canvas.
///
/// The canvas rect is the CSS-px placeholder size (no dpr yet): the SDK
/// pushes the device ratio via `setScaleFactor` BEFORE the first
/// `handleResize`, mirroring rword's factory order. A zero-size container
/// (hidden tab, `display:none`) clamps to 1×1 — no 0×0 surface is ever
/// created; the SDK's resize corrects it once laid out.
// wasm-bindgen JS boundary: the exported signature must stay flat (one
// parameter per JS argument, the rword factory precedent).
#[allow(clippy::too_many_arguments)]
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen]
pub async fn create_wasm_markdown(
    canvas: web_sys::HtmlCanvasElement,
    mode: u8,
    theme: Option<String>,
    scale_factor: f32,
    progressive_idle: bool,
    show_frontmatter: bool,
    show_html_blocks: bool,
) -> Result<wasm_markdown::WasmMarkdown, JsValue> {
    // The base color must be known before the target exists (a warmup and
    // every frame clear to it); parse the theme here, hand the spec
    // through to the component constructor. The theme token is an
    // {r,g,b,a} struct — converted with the renderer's idiom.
    let theme_parsed =
        options::parse_theme(theme.as_deref()).map_err(|e| JsValue::from_str(&e))?;
    let c = theme_parsed.colors.bg;
    let base_color = peniko::Color::from_rgba8(c.r, c.g, c.b, c.a);

    let rect = canvas.get_bounding_client_rect();
    let width = rect.width() as u32;
    let height = rect.height() as u32;

    let mut render_target = webgpu_render_target::WebGpuRenderTarget::new(
        canvas,
        width.max(1),
        height.max(1),
        base_color,
    )
    .await
    .map_err(|e| JsValue::from_str(&e))?;
    render_target.warmup();

    wasm_markdown::WasmMarkdown::new_internal(
        width.max(1) as f32,
        height.max(1) as f32,
        mode,
        theme.as_deref(),
        scale_factor,
        progressive_idle,
        show_frontmatter,
        show_html_blocks,
        dual_target::RenderTargetKind::WebGpu(Box::new(render_target)),
    )
}

/// CPU fallback factory: the SDK routes here when WebGPU is unavailable —
/// `create_wasm_markdown` rejected it, and (adapter-probe-first) the
/// canvas context is still virgin, so the 2d context this target needs is
/// obtainable. No warmup — there is no shader compilation; the first
/// frame rasterizes immediately.
///
/// `max_pixels` is the whole-viewport raster pixel cap (appendix C-3;
/// `<= 0` falls back to the 8_000_000 default). Images are NOT delivered
/// on CPU instances (`provideImage` returns false — vello_cpu cannot draw
/// image brushes, appendix B-11/C-3).
///
/// Async only to keep the JS Promise shape identical to
/// [`create_wasm_markdown`] (no await points inside).
// Same wasm-bindgen flat-signature constraint as create_wasm_markdown.
#[allow(clippy::too_many_arguments)]
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen]
pub async fn create_wasm_markdown_cpu(
    canvas: web_sys::HtmlCanvasElement,
    mode: u8,
    theme: Option<String>,
    scale_factor: f32,
    progressive_idle: bool,
    show_frontmatter: bool,
    show_html_blocks: bool,
    max_pixels: f64,
) -> Result<wasm_markdown::WasmMarkdown, JsValue> {
    let rect = canvas.get_bounding_client_rect();
    let max_pixels = if max_pixels > 0.0 {
        max_pixels as u64
    } else {
        8_000_000
    };
    let render_target = cpu_canvas_render_target::CpuCanvasRenderTarget::new(
        canvas,
        rect.width() as u32,
        rect.height() as u32,
        max_pixels,
    )
    .map_err(|e| JsValue::from_str(&e))?;

    wasm_markdown::WasmMarkdown::new_internal(
        rect.width() as f32,
        rect.height() as f32,
        mode,
        theme.as_deref(),
        scale_factor,
        progressive_idle,
        show_frontmatter,
        show_html_blocks,
        dual_target::RenderTargetKind::Cpu(render_target),
    )
}
