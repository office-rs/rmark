//! CPU canvas fallback target (appendix C-3): vello_cpu whole-viewport
//! software raster + canvas2d presentation. The automatic fallback path
//! when WebGPU is unavailable (factory order contract: the canvas context
//! is still virgin because `WebGpuRenderTarget::new` probes the adapter
//! before touching the canvas).
//!
//! rword deltas (page-cache era removed): no page bitmap cache, no
//! overlay surface, no zoom gesture — rmark has no pages and the DPR is
//! the replay scale (appendix C-2). One whole-viewport raster per frame,
//! presented 1:1 via `putImageData` (the scene always paints its own
//! opaque background — renderer `build_scene` step 1) or, when the pixel
//! cap forced a downscale, uploaded to an OffscreenCanvas and `drawImage`d
//! back up to the full canvas.
//!
//! Unit discipline (same as the WebGPU target): the scene is CSS px; the
//! canvas and the raster size are device px (CSS × dpr); `scale` folds in
//! at replay time. Images are never delivered on CPU instances (vello_cpu
//! cannot draw image brushes, appendix B-11): the SDK's `provideImage`
//! reports false and blocks stay as placeholders.
//!
//! wasm high-water discipline (rword precedent): the wasm heap keeps only
//! the current raster working buffer (`RgbaImage`); finished pixels leave
//! the heap immediately into an OffscreenCanvas / ImageData (browser-
//! managed, reclaimable).

#![cfg(target_arch = "wasm32")]

use imaging::record::Scene;
use rmark_component::RenderTarget;
use wasm_bindgen::JsCast;

use crate::cpu_raster::raster_scaled;
use crate::dual_target::RenderTargetSurface;
use crate::raster_cap::capped_raster_size;

/// How many times a persistent failure is surfaced per streak before
/// reporting goes silent — a failure repeating every frame must not spam
/// the console (rword precedent).
const FAILURE_WARN_BUDGET: u32 = 3;

/// CPU software-rendering render target: whole-viewport raster + blit.
pub struct CpuCanvasRenderTarget {
    canvas: web_sys::HtmlCanvasElement,
    ctx: web_sys::CanvasRenderingContext2d,
    /// Viewport size (device px = canvas physical size; the SDK feeds
    /// css × dpr).
    width: u32,
    height: u32,
    /// Replay scale (device px ÷ CSS px, the dpr).
    scale: f32,
    /// Whole-viewport raster pixel cap; over-cap viewports raster
    /// downscaled ([`capped_raster_size`]) and blit back up.
    max_pixels: u64,
    /// Theme background color (CSS fill before every blit; the scene
    /// paints its own bg too — this only guards the seams).
    base_color: peniko::Color,
    /// Persistent frame failure streak (rate-limited reporting).
    frame_failures: u32,
}

impl CpuCanvasRenderTarget {
    /// `width`/`height` are the canvas physical pixel counts (same
    /// contract as `WebGpuRenderTarget::new`: factory-time values are
    /// placeholders; the SDK's first resize corrects them in device px).
    pub fn new(
        canvas: web_sys::HtmlCanvasElement,
        width: u32,
        height: u32,
        max_pixels: u64,
    ) -> Result<Self, String> {
        // Up-front OffscreenCanvas availability probe (rword gap fix): the
        // scaled-blit path needs it; failing here names the browser
        // limitation instead of dying inside the first over-cap frame.
        if web_sys::OffscreenCanvas::new(1, 1).is_err() {
            web_sys::console::warn_1(
                &"[rmark] OffscreenCanvas is unavailable in this browser — the CPU \
                 canvas fallback needs it for scaled blits; rmark's support \
                 matrix (Chrome/Edge 113+) always provides it"
                    .into(),
            );
            return Err(
                "[rmark] CPU canvas fallback requires OffscreenCanvas; this \
                 browser does not provide it"
                    .to_string(),
            );
        }
        canvas.set_width(width);
        canvas.set_height(height);
        let ctx = canvas
            .get_context("2d")
            .map_err(|e| format!("get 2d context: {e:?}"))?
            .and_then(|obj| obj.dyn_into::<web_sys::CanvasRenderingContext2d>().ok())
            .ok_or_else(|| "no 2d context".to_string())?;
        Ok(Self {
            canvas,
            ctx,
            width,
            height,
            scale: 1.0,
            max_pixels,
            base_color: peniko::Color::from_rgba8(255, 255, 255, 255),
            frame_failures: 0,
        })
    }

    /// Viewport resize (device px). Syncs the canvas physical size; the
    /// next frame re-rasterizes. Zero either way keeps the last good size
    /// (a 0-sized canvas backing store must never be set — hidden tab).
    fn resize(&mut self, width: u32, height: u32) {
        if width == 0 || height == 0 {
            return;
        }
        self.width = width;
        self.height = height;
        self.canvas.set_width(width);
        self.canvas.set_height(height);
    }

    /// Saturated u16 conversion of the viewport size (vello_cpu target
    /// dims): a pathological giant viewport clamps at the u16 ceiling.
    fn phys_size_u16(&self) -> (u16, u16) {
        (
            self.width.min(u32::from(u16::MAX)) as u16,
            self.height.min(u32::from(u16::MAX)) as u16,
        )
    }

    /// Rate-limited reporting for persistent frame failures (these run
    /// every frame, so the first [`FAILURE_WARN_BUDGET`] per streak
    /// surface and the rest stay silent).
    fn note_frame_failure(&mut self, detail: &str) {
        self.frame_failures += 1;
        if self.frame_failures <= FAILURE_WARN_BUDGET {
            web_sys::console::warn_1(
                &format!(
                    "[rmark] CPU fallback: {detail} (failure {}/{FAILURE_WARN_BUDGET}, \
                     later ones silent)",
                    self.frame_failures
                )
                .into(),
            );
        }
    }

    /// Build a REAL `Uint8ClampedArray` view over wasm linear memory.
    ///
    /// D8 probe (rword 2026-10-22, applies verbatim: the manifest admits
    /// any js-sys 0.3.x and from 0.3.103 `js_sys::Uint8ClampedArray::view`
    /// materializes a plain `Uint8Array` at the boundary, which
    /// `new ImageData(data, w, h)` rejects with `TypeError: ... not of
    /// type 'ImageDataSettings'` — the blank-canvas incident). Explicitly
    /// constructing the view over the wasm memory buffer yields the
    /// correct class under BOTH js-sys regimes, making this crate immune
    /// to a js-sys bump.
    ///
    /// SAFETY: same contract as the old `view` calls — the view aliases
    /// wasm linear memory; callers must consume it synchronously (no wasm
    /// allocation may grow the memory while it is live) and never retain
    /// it.
    unsafe fn clamped_view(bytes: &[u8]) -> Option<js_sys::Uint8ClampedArray> {
        let mem = wasm_bindgen::memory()
            .dyn_into::<js_sys::WebAssembly::Memory>()
            .ok()?;
        let buf = mem.buffer();
        Some(js_sys::Uint8ClampedArray::new_with_byte_offset_and_length(
            &buf,
            bytes.as_ptr() as u32,
            bytes.len() as u32,
        ))
    }

    /// Full-surface put of a software-raster result onto the MAIN canvas
    /// at (0,0) — the 1:1 path (no OffscreenCanvas involved).
    fn put_full_viewport(&self, img: &imaging::RgbaImage) -> Result<(), String> {
        // SAFETY: the view lives only between this statement and the
        // put_image_data call and is never retained across calls; in
        // between, `img` is immutably borrowed (its Vec buffer cannot
        // move or grow). The put copies the pixels out synchronously,
        // then the view is gone.
        let clamped = unsafe { Self::clamped_view(&img.data) }
            .ok_or_else(|| "wasm-memory view construction".to_string())?;
        let data = web_sys::ImageData::new_with_js_u8_clamped_array_and_sh(
            &clamped, img.width, img.height,
        )
        .map_err(|e| format!("ImageData construction: {e:?}"))?;
        self.ctx
            .put_image_data(&data, 0.0, 0.0)
            .map_err(|e| format!("putImageData: {e:?}"))
    }

    /// Upload a finished software raster into a fresh OffscreenCanvas (the
    /// over-cap path's carrier) — scaled blit follows via `drawImage`.
    fn upload(img: &imaging::RgbaImage) -> Result<web_sys::OffscreenCanvas, String> {
        let canvas = web_sys::OffscreenCanvas::new(img.width, img.height)
            .map_err(|e| format!("OffscreenCanvas creation: {e:?}"))?;
        let ctx = canvas
            .get_context("2d")
            .map_err(|e| format!("2d context acquisition: {e:?}"))?
            .ok_or_else(|| "2d context acquisition returned null".to_string())?
            .dyn_into::<web_sys::OffscreenCanvasRenderingContext2d>()
            .map_err(|_| {
                "context did not dyn_into OffscreenCanvasRenderingContext2d".to_string()
            })?;
        // SAFETY: same contract as put_full_viewport — the view lives only
        // across the put_image_data call and is never retained.
        let clamped = unsafe { Self::clamped_view(&img.data) }
            .ok_or_else(|| "wasm-memory view construction".to_string())?;
        let data = web_sys::ImageData::new_with_js_u8_clamped_array_and_sh(
            &clamped, img.width, img.height,
        )
        .map_err(|e| format!("ImageData construction: {e:?}"))?;
        ctx.put_image_data(&data, 0.0, 0.0)
            .map_err(|e| format!("putImageData: {e:?}"))?;
        Ok(canvas)
    }
}

impl RenderTargetSurface for CpuCanvasRenderTarget {
    fn resize(&mut self, width: u32, height: u32) {
        // Method syntax resolves to the inherent `resize` (0 guard + canvas
        // sync) — inherent impls take priority over trait methods.
        self.resize(width, height);
    }

    fn set_scale(&mut self, scale: f32) {
        self.scale = scale;
    }

    fn set_base_color(&mut self, color: peniko::Color) {
        self.base_color = color;
    }
}

impl RenderTarget for CpuCanvasRenderTarget {
    /// Whole-viewport frame: raster the scene once at (capped) device-px
    /// size and present. Any failure is rate-limited-warned and still
    /// returns `true` (rword precedent: a failed paint must not spin the
    /// component's retry loop every frame — the next kicked frame retries).
    fn draw_scene(&mut self, scene: &Scene) -> bool {
        let (w, h) = self.phys_size_u16();
        if w == 0 || h == 0 {
            return true; // hidden container: nothing to present, not a failure
        }
        let (cw, ch) = capped_raster_size(
            u32::from(w),
            u32::from(h),
            self.max_pixels,
        );
        if cw == 0 || ch == 0 {
            // Degenerate cap (0) — presenting nothing is all we can do.
            self.note_frame_failure("pixel cap admits no raster");
            return true;
        }
        // Scene→surface scale: the dpr (CSS px scene → device px viewport)
        // times the cap ratio (device px viewport → capped raster).
        let cap_ratio =
            (f64::from(cw) / f64::from(w)).min(f64::from(ch) / f64::from(h));
        let total = f64::from(self.scale) * cap_ratio;
        // cw/ch derive from the u16-saturated viewport (or shrink from it)
        // — they always fit u16.
        let (cw, ch) = (
            u16::try_from(cw).unwrap_or(u16::MAX),
            u16::try_from(ch).unwrap_or(u16::MAX),
        );
        let img = match raster_scaled(scene, cw, ch, total) {
            Ok(img) => img,
            Err(failure) => {
                self.note_frame_failure(&failure);
                return true;
            }
        };
        // Base-color prefill guards the seams (the scene paints its own
        // opaque background; put_image_data would overwrite it anyway).
        let [r, g, b, _a] = self.base_color.to_rgba8().to_u8_array();
        self.ctx.set_fill_style_str(&format!("#{r:02X}{g:02X}{b:02X}"));
        self.ctx
            .fill_rect(0.0, 0.0, f64::from(self.width), f64::from(self.height));
        if (cw, ch) == (w, h) {
            if let Err(failure) = self.put_full_viewport(&img) {
                self.note_frame_failure(&failure);
            }
        } else {
            // Over-cap: upload the downscaled raster, drawImage it back up
            // to the full canvas (slightly blurry beats vanished).
            let uploaded = Self::upload(&img).and_then(|oc| {
                self.ctx
                    .draw_image_with_offscreen_canvas_and_dw_and_dh(
                        &oc,
                        0.0,
                        0.0,
                        f64::from(self.width),
                        f64::from(self.height),
                    )
                    .map_err(|e| format!("scaled blit drawImage: {e:?}"))
            });
            if let Err(failure) = uploaded {
                self.note_frame_failure(&failure);
            }
        }
        true
    }
}
