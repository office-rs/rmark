//! rmark-wasm-digest — node-side golden digest surface (spec §6.1,
//! appendix C-8). The golden baselines in `crates/layout/tests/golden/`
//! are produced natively by the golden suite; this crate exports the same
//! fold over wasm-bindgen so `tools/digest-check.mjs` can prove the wasm32
//! build lays out bit-identically. A digest drift on wasm is a finding
//! (platform float path), never a re-baseline.
//!
//! Layer 7 (adapters): depends only on doc/parser/theme/layout. The
//! presentation stack (imaging / vello) is machine-forbidden by
//! `xtask layers`.

use rmark_layout::{layout_digest, Digest, LayoutEngine, LayoutOptions, Mode};
use rmark_parser::{parse_str, ParseOptions};
use rmark_theme::Theme;
use wasm_bindgen::prelude::*;

/// One document's layout digest, folded exactly like the native golden
/// suite: a cold `new_wasm` engine, both golden fonts registered, the
/// engine's own layout path (the same one `tests/golden.rs` calls —
/// including its Source-mode route), digest as 16 lowercase hex digits.
///
/// `mode`: 0 = Rendered, anything else = Source. Font registration failure
/// is an error, never a partial digest.
#[wasm_bindgen]
pub fn digest(markdown: &str, mode: u8, sans: &[u8], cjk: &[u8], width: f32) -> Result<String, JsValue> {
    let mut engine = LayoutEngine::new_wasm(Theme::light());
    // One copy per registration; the font stack keeps the bytes
    // Arc-backed from here on.
    if !engine.fonts().register_font_data(sans.to_vec()) {
        return Err(JsValue::from_str("sans font bytes failed to register"));
    }
    if !engine.fonts().register_font_data(cjk.to_vec()) {
        return Err(JsValue::from_str("cjk font bytes failed to register"));
    }
    let mode = if mode == 0 { Mode::Rendered } else { Mode::Source };
    let doc = parse_str(markdown, &ParseOptions::default());
    let layout = engine.layout(&doc, width, mode, &LayoutOptions::default());
    Ok(format!("{:016x}", layout_digest(&layout)))
}

/// Raw FNV-1a 64 over `bytes` (rmark-layout's `Digest` fold), 16 hex
/// digits — the manifest reconciliation helper.
#[wasm_bindgen]
pub fn fnv1a(bytes: &[u8]) -> String {
    let mut d = Digest::new();
    for byte in bytes {
        d.u8(*byte);
    }
    format!("{:016x}", d.finish())
}

/// The digest crate's version (manifest bookkeeping).
#[wasm_bindgen]
pub fn version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

#[cfg(test)]
#[path = "lib_tests.rs"]
mod lib_tests;
