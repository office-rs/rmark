//! Shared golden-test support: the committed font subsets and an engine
//! built from them. Both `src/test_support.rs` (unit tests) and
//! `tests/golden.rs` (integration) mount this module — the definitions
//! live exactly once.

use rmark_layout::LayoutEngine;
use rmark_theme::Theme;

/// The golden dir, found from whichever crate mounts this module (the
/// manifest differs per mounting crate; the repo root is shared).
pub fn golden_dir() -> std::path::PathBuf {
    let manifest = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    for dir in manifest.ancestors() {
        let candidate = dir.join("crates/layout/tests/golden");
        if candidate.is_dir() {
            return candidate;
        }
    }
    panic!("golden dir not found above {}", manifest.display())
}

/// The committed golden font subsets as raw bytes. Missing files are a
/// broken checkout: panic, never skip — a skipped golden test is a silent
/// regression gate.
pub fn golden_fonts() -> (Vec<u8>, Vec<u8>) {
    let dir = golden_dir().join("fonts");
    let read = |name: &str| {
        std::fs::read(dir.join(name))
            .unwrap_or_else(|e| panic!("golden font {name} missing from {dir:?}: {e}"))
    };
    (
        read("NotoSans-golden.ttf"),
        read("NotoSansCJKsc-golden.otf"),
    )
}

/// A wasm-mode engine (no system fonts) with both golden fonts registered.
pub fn golden_engine() -> LayoutEngine {
    let mut engine = LayoutEngine::new_wasm(Theme::light());
    let (sans, cjk) = golden_fonts();
    assert!(
        engine.fonts().register_font_data(sans),
        "golden Noto Sans failed to register"
    );
    assert!(
        engine.fonts().register_font_data(cjk),
        "golden Noto Sans CJK SC failed to register"
    );
    engine
}
