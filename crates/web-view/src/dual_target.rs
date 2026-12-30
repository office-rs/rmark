//! Dual render target dispatch (appendix C-3): routes presentation
//! between the WebGPU target (preferred) and the CPU canvas fallback.
//! Kept target-independent and generic over the payload pair so the
//! dispatch logic runs under native `cargo test` with stub payloads —
//! both real targets are wasm-only types (rword's dual_target.rs
//! precedent).

use imaging::record::Scene;
use rmark_component::RenderTarget;

/// Host-driven surface every render-target variant exposes beyond the
/// [`RenderTarget`] protocol: viewport resize (device px), the replay
/// scale (dpr — applied at replay time, appendix C-2) and the theme base
/// color frames clear to. A trait (instead of calling concrete methods
/// inside the enum's match arms) is what lets [`RenderTargetKind`]'s
/// dispatch stay natively unit-testable.
// Natively the trait has no production user (both real targets are
// wasm-gated); the native unit tests are the consumers — same precedent
// as the rmark-crate JSON builders.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub(crate) trait RenderTargetSurface: RenderTarget {
    /// Viewport resize (device px; both variants share the unit
    /// convention — the SDK feeds css × dpr and pushes the ratio itself
    /// via `setScaleFactor`). Implementations guard the 0×0 case (hidden
    /// tab): no 0-sized surface / raster may be created.
    fn resize(&mut self, width: u32, height: u32);

    /// The replay scale (device px ÷ CSS px). The WebGPU target applies
    /// it via `replay_transformed`; the CPU target via its raster scale.
    fn set_scale(&mut self, scale: f32);

    /// The theme background color every frame clears to.
    fn set_base_color(&mut self, color: peniko::Color);
}

/// Dual render target: WebGPU (preferred) or CPU canvas fallback. Enum
/// dispatch rather than `Box<dyn RenderTarget>` so `is_cpu_fallback` is a
/// static discrimination and the wasm-bindgen struct field keeps a
/// concrete type. Generic over the payload pair for native testability;
/// the production wasm instantiation is [`ProductionTarget`].
///
/// The `WebGpu` variant is boxed: wgpu device/surface state is ~1KB vs
/// the CPU target's couple hundred bytes — the box flattens the variant
/// size gap (clippy `large_enum_variant`); one allocation per instance,
/// paid once at creation.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub(crate) enum RenderTargetKind<G, C> {
    WebGpu(Box<G>),
    Cpu(C),
}

#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
impl<G: RenderTarget, C: RenderTarget> RenderTarget for RenderTargetKind<G, C> {
    fn draw_scene(&mut self, scene: &Scene) -> bool {
        match self {
            Self::WebGpu(t) => t.draw_scene(scene),
            Self::Cpu(t) => t.draw_scene(scene),
        }
    }
}

#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
impl<G: RenderTargetSurface, C: RenderTargetSurface> RenderTargetKind<G, C> {
    /// Viewport resize dispatch (device px — see
    /// [`RenderTargetSurface::resize`]).
    pub(crate) fn resize(&mut self, width: u32, height: u32) {
        match self {
            Self::WebGpu(t) => t.resize(width, height),
            Self::Cpu(t) => t.resize(width, height),
        }
    }

    /// Replay scale dispatch (dpr — see
    /// [`RenderTargetSurface::set_scale`]).
    pub(crate) fn set_scale(&mut self, scale: f32) {
        match self {
            Self::WebGpu(t) => t.set_scale(scale),
            Self::Cpu(t) => t.set_scale(scale),
        }
    }

    /// Base color dispatch (see [`RenderTargetSurface::set_base_color`]).
    // First caller is `setTheme` (input/query API task); until that task
    // lands nothing on wasm32 reaches this dispatch.
    #[allow(dead_code)]
    pub(crate) fn set_base_color(&mut self, color: peniko::Color) {
        match self {
            Self::WebGpu(t) => t.set_base_color(color),
            Self::Cpu(t) => t.set_base_color(color),
        }
    }

    /// Whether this instance runs the CPU fallback.
    pub(crate) fn is_cpu(&self) -> bool {
        matches!(self, Self::Cpu(_))
    }
}

/// Production instantiation: the WebGPU target paired with its CPU canvas
/// fallback (both payload types are wasm-only).
#[cfg(target_arch = "wasm32")]
pub(crate) type ProductionTarget = RenderTargetKind<
    crate::webgpu_render_target::WebGpuRenderTarget,
    crate::cpu_canvas_render_target::CpuCanvasRenderTarget,
>;

#[cfg(test)]
#[path = "dual_target_tests.rs"]
mod dual_target_tests;
