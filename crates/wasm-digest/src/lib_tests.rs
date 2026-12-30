//! Native-side tests for the digest surface. The wasm32 proof is
//! `tools/digest-check.mjs` against the built pkg; these tests pin the
//! same logic to the committed golden baselines on the host target so a
//! logic slip fails here first.

use super::*;
use std::path::PathBuf;

/// The golden dir, found by walking up from this crate (same walk as
/// `crates/layout/tests/golden/support/mod.rs`).
fn golden_dir() -> PathBuf {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    for dir in manifest.ancestors() {
        let candidate = dir.join("crates/layout/tests/golden");
        if candidate.is_dir() {
            return candidate;
        }
    }
    panic!("golden dir not found above {}", manifest.display())
}

fn read(path: &std::path::Path) -> Vec<u8> {
    std::fs::read(path).unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()))
}

/// `rendered <hex>` / `source <hex>` from a committed baseline file.
fn baseline_hexes(name: &str) -> (String, String) {
    let text = String::from_utf8(read(&golden_dir().join("baseline").join(format!("{name}.txt"))))
        .expect("baseline is UTF-8");
    let mut rendered = None;
    let mut source = None;
    for line in text.lines() {
        if let Some(hex) = line.strip_prefix("rendered ") {
            rendered = Some(hex.trim().to_string());
        }
        if let Some(hex) = line.strip_prefix("source ") {
            source = Some(hex.trim().to_string());
        }
    }
    let rendered = rendered.expect("baseline has a rendered line");
    let source = source.expect("baseline has a source line");
    (rendered, source)
}

#[test]
fn digest_matches_committed_baseline() {
    let name = "01-headings";
    let text = String::from_utf8(read(&golden_dir().join("fixtures").join(format!("{name}.md"))))
        .expect("fixture is UTF-8");
    let (sans, cjk) = (read(&golden_dir().join("fonts/NotoSans-golden.ttf")), read(&golden_dir().join("fonts/NotoSansCJKsc-golden.otf")));
    let (rendered, source) = baseline_hexes(name);

    assert_eq!(
        digest(&text, 0, &sans, &cjk, 800.0).expect("rendered digest"),
        rendered,
        "wasm digest path must reproduce the native rendered digest"
    );
    assert_eq!(
        digest(&text, 1, &sans, &cjk, 800.0).expect("source digest"),
        source,
        "wasm digest path must reproduce the native source digest"
    );
}

#[test]
fn fnv1a_matches_standard_vectors() {
    // FNV-1a 64 public test vectors.
    assert_eq!(fnv1a(b""), "cbf29ce484222325", "empty input is the offset basis");
    assert_eq!(fnv1a(b"a"), "af63dc4c8601ec8c");
    assert_eq!(fnv1a(b"foobar"), "85944171f73967e8");
}

#[test]
fn version_is_nonempty() {
    assert!(!version().is_empty());
}
