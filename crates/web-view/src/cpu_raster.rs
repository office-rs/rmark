//! vello_cpu whole-viewport raster (appendix C-3): software-raster one
//! recorded Scene onto a `(w, h)` surface with a uniform scene→surface
//! scale. Pure and NOT cfg-gated — `VelloCpuRenderer` runs on native too,
//! so `cargo test` covers it (the plan's explicit choice).
//!
//! vello_cpu rasterizes coordinates as-is with no automatic scaling — a
//! 1:1 replay onto a smaller surface merely clips the bottom-right corner,
//! so downscaling MUST prepend an `Affine::scale` through
//! `replay_transformed`; at scale == 1.0 the prepended matrix is the
//! identity, bit-identical to a bare replay (multiplying by the identity
//! adds no error).

use imaging::kurbo::Affine;
use imaging::record::{Scene, replay_transformed};
use imaging_vello_cpu::VelloCpuRenderer;

/// Software-raster `scene` onto a `(w, h)` surface at uniform `scale`
/// (1.0 = 1:1); callers guarantee nonzero `w`/`h`.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn raster_scaled(scene: &Scene, w: u16, h: u16, scale: f64) -> Result<imaging::RgbaImage, String> {
    debug_assert!(w > 0 && h > 0, "callers precheck zero-sized surfaces");
    let mut renderer = VelloCpuRenderer::new(w, h);
    replay_transformed(scene, &mut renderer, Affine::scale(scale));
    renderer
        .finish()
        .map_err(|e| format!("software raster failed: {e:?}"))
}

#[cfg(test)]
#[path = "cpu_raster_tests.rs"]
mod cpu_raster_tests;
