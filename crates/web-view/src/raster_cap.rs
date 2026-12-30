//! Whole-viewport pixel-cap downscale ruling (appendix C-3, ported from
//! rword's `raster_cap.rs`): pure logic, NOT cfg-gated — natively testable.
//!
//! The CPU fallback rasterizes the whole viewport; when the device-px
//! viewport exceeds the pixel cap it is rasterized uniformly downscaled
//! and the blit scales back up to the full canvas (slightly blurry beats
//! vanished). This module only rules on the TARGET SIZE; the rasterizing/
//! scaling/warning is consumed by `cpu_canvas_render_target` (wasm side).

/// Rule on the viewport raster size: `(w, h, cap) -> (w', h')`.
///
/// - Not over the cap (`w*h <= cap`): returned as-is (exact, zero change).
/// - Over the cap: uniformly downscaled by `s = sqrt(cap / (w*h))`; the
///   result satisfies `w'*h' <= cap` with `w' >= 1, h' >= 1` (for
///   `cap >= 1`) and preserves the aspect ratio.
/// - Zero-sized input passes through unchanged (the caller's 0 guard owns
///   the "cannot even raster" case).
/// - cap == 0 (degenerate config): returns `(0, 0)` — no positive-sized
///   viewport can satisfy it, and the caller takes the zero-sized skip
///   path.
///
/// f64 rounding can round up by 1px on either side of an integer boundary,
/// so the floored product can still exceed the cap by a hair; the trailing
/// shrink loop makes the `w'*h' <= cap` contract hold absolutely (each step
/// cuts the larger edge by 1px to keep the aspect; for `cap >= 1` a 1x1
/// result always satisfies it, so the loop is bounded and never hits zero).
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn capped_raster_size(w: u32, h: u32, cap: u64) -> (u32, u32) {
    if w == 0 || h == 0 {
        return (w, h);
    }
    if cap == 0 {
        return (0, 0);
    }
    let pixels = u64::from(w) * u64::from(h);
    if pixels <= cap {
        return (w, h);
    }
    let s = (cap as f64 / pixels as f64).sqrt();
    let mut cw = ((w as f64) * s).floor().max(1.0) as u32;
    let mut ch = ((h as f64) * s).floor().max(1.0) as u32;
    while u64::from(cw) * u64::from(ch) > cap {
        if cw >= ch {
            cw -= 1;
        } else {
            ch -= 1;
        }
    }
    (cw, ch)
}

#[cfg(test)]
#[path = "raster_cap_tests.rs"]
mod raster_cap_tests;
