//! The golden digest suite (spec §6.1): every fixture lays out cold on a
//! fresh golden engine in all three modes (Rendered, Source, and
//! LivePreview with the focus on the first block), and the digest must
//! match the committed baseline byte-for-byte. A digest change is a
//! deliberate layout change — re-baseline in its own commit, never under
//! CI. A re-baseline may only ADD the `live-preview` line: moved
//! `rendered` / `source` digests are a mode-parity break and the update
//! refuses them.

#[path = "golden/support/mod.rs"]
mod golden_support;

use rmark_layout::{layout_digest, LayoutEngine, LayoutOptions, Mode};
use rmark_parser::{parse_str, ParseOptions};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Environment variables are process-global: every test that reads or
/// writes the update/CI pair holds this lock (tests run in parallel).
static ENV_LOCK: Mutex<()> = Mutex::new(());

/// A panicked holder poisons the lock; the env state is still well-defined
/// (set/remove are atomic per call), so take the guard instead of failing.
fn env_lock() -> std::sync::MutexGuard<'static, ()> {
    ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn golden_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden")
}

fn fixtures() -> Vec<(String, String)> {
    let dir = golden_dir().join("fixtures");
    let mut names: Vec<String> = std::fs::read_dir(&dir)
        .expect("fixtures dir")
        .filter_map(|entry| {
            let name = entry.ok()?.file_name().into_string().ok()?;
            name.strip_suffix(".md").map(str::to_string)
        })
        .collect();
    names.sort();
    names
        .into_iter()
        .map(|name| {
            let text = std::fs::read_to_string(dir.join(format!("{name}.md")))
                .unwrap_or_else(|e| panic!("fixture {name}: {e}"));
            (name, text)
        })
        .collect()
}

/// `RMARK_GOLDEN_UPDATE=1` re-baselines; refused under `CI` (a bot must
/// never silently bless a layout change).
fn update_permitted() -> bool {
    std::env::var("RMARK_GOLDEN_UPDATE").is_ok() && std::env::var("CI").is_err()
}

fn baseline_path(name: &str) -> PathBuf {
    golden_dir().join("baseline").join(format!("{name}.txt"))
}

/// A cold engine with the golden fonts, one per digest — reuse would tie
/// results to shaper caching state.
fn cold_engine() -> LayoutEngine {
    let mut engine = LayoutEngine::new_wasm(rmark_theme::Theme::light());
    let (sans, cjk) = golden_support::golden_fonts();
    assert!(engine.fonts().register_font_data(sans));
    assert!(engine.fonts().register_font_data(cjk));
    engine
}

fn digest_for(text: &str, mode: Mode) -> u64 {
    let mut engine = cold_engine();
    let doc = parse_str(text, &ParseOptions::default());
    let layout = engine.layout(&doc, 800.0, mode, &LayoutOptions::default());
    layout_digest(&layout)
}

/// The LivePreview digest: the focus rests on the first block's start
/// (caret 0..0), so block 0 lays as source lines and everything else
/// rendered — the editor's steady state at document top.
fn digest_live_preview(text: &str) -> u64 {
    let mut engine = cold_engine();
    let doc = parse_str(text, &ParseOptions::default());
    let opts = LayoutOptions {
        focus: Some(0..0),
        ..LayoutOptions::default()
    };
    let layout = engine.layout(&doc, 800.0, Mode::LivePreview, &opts);
    layout_digest(&layout)
}

/// A baseline's `rendered` / `source` lines, for the add-only re-baseline
/// rule (a re-baseline may add the `live-preview` line, never move the
/// two established ones).
fn established_lines(baseline: &str) -> Option<(&str, &str)> {
    let mut lines = baseline.lines();
    let rendered = lines.next()?;
    let source = lines.next()?;
    rendered.strip_prefix("rendered ")?;
    Some((rendered, source))
}

#[test]
fn golden_matches_baseline() {
    let _env = env_lock();
    let mut failures: Vec<String> = Vec::new();
    let mut rewritten = 0usize;
    for (name, text) in fixtures() {
        let rendered = digest_for(&text, Mode::Rendered);
        let source = digest_for(&text, Mode::Source);
        let live = digest_live_preview(&text);
        let path = baseline_path(&name);
        let expected = std::fs::read_to_string(&path).ok();
        let actual =
            format!("rendered {rendered:016x}\nsource {source:016x}\nlive-preview {live:016x}\n");
        match expected {
            Some(expected) if expected == actual => {}
            _ if update_permitted() => {
                // Add-only: if the two established lines moved, this is a
                // mode-parity break — refuse the rewrite and fail loudly.
                if let Some(expected) = &expected {
                    let Some((old_rendered, old_source)) = established_lines(expected) else {
                        failures.push(format!("{name}: unreadable baseline"));
                        continue;
                    };
                    let Some((new_rendered, new_source)) = established_lines(&actual) else {
                        failures.push(format!("{name}: unreadable actual digests"));
                        continue;
                    };
                    if old_rendered != new_rendered || old_source != new_source {
                        failures.push(format!(
                            "{name}: rendered/source digests moved — a mode-parity \
                             break; re-baselining refused\n  expected:\n  {old_rendered}\n  \
                             {old_source}\n  actual:\n  {new_rendered}\n  {new_source}"
                        ));
                        continue;
                    }
                }
                std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                std::fs::write(&path, &actual).unwrap();
                rewritten += 1;
                println!("updated {}", name);
            }
            Some(expected) => {
                failures.push(format!(
                    "{name}:\n  expected:\n{}\n  actual:\n{}",
                    expected, actual
                ));
            }
            None => failures.push(format!("{name}: no baseline at {}", path.display())),
        }
    }
    if rewritten > 0 {
        println!("{rewritten} baseline(s) rewritten");
    }
    assert!(
        failures.is_empty(),
        "golden mismatches:\n{}",
        failures.join("\n")
    );
}

#[test]
fn digest_is_deterministic_across_engines() {
    let (_, text) = fixtures().into_iter().next().expect("a fixture exists");
    let a = digest_for(&text, Mode::Rendered);
    let b = digest_for(&text, Mode::Rendered);
    assert_eq!(a, b, "two fresh engines must agree bit-for-bit");
}

#[test]
fn digest_moves_with_geometry_only() {
    let (_, text) = fixtures().into_iter().next().expect("a fixture exists");
    let base = digest_for(&text, Mode::Rendered);
    let (sans, cjk) = golden_support::golden_fonts();

    // A bigger base size re-lays everything: the digest MUST move.
    let mut engine = LayoutEngine::new_wasm(rmark_theme::Theme {
        sizes: rmark_theme::Sizes {
            base: 18.0,
            ..rmark_theme::Theme::light().sizes
        },
        ..rmark_theme::Theme::light()
    });
    assert!(engine.fonts().register_font_data(sans));
    assert!(engine.fonts().register_font_data(cjk));
    let doc = parse_str(&text, &ParseOptions::default());
    let moved = engine.layout(&doc, 800.0, Mode::Rendered, &LayoutOptions::default());
    assert_ne!(
        base,
        layout_digest(&moved),
        "a geometry change must change the digest"
    );

    // Colors are not geometry: dark theme, same digest.
    let (sans, cjk) = golden_support::golden_fonts();
    let mut dark = LayoutEngine::new_wasm(rmark_theme::Theme::dark());
    assert!(dark.fonts().register_font_data(sans));
    assert!(dark.fonts().register_font_data(cjk));
    let dark_layout = dark.layout(&doc, 800.0, Mode::Rendered, &LayoutOptions::default());
    assert_eq!(
        base,
        layout_digest(&dark_layout),
        "colors must not enter the digest"
    );
}

#[test]
fn update_is_refused_under_ci() {
    let _env = env_lock();
    // Save the ambient values; the truth table runs on real env vars and
    // the guard restores whatever the caller had.
    let saved_update = std::env::var("RMARK_GOLDEN_UPDATE").ok();
    let saved_ci = std::env::var("CI").ok();
    let restore = |update: Option<String>, ci: Option<String>| {
        match update {
            Some(v) => std::env::set_var("RMARK_GOLDEN_UPDATE", v),
            None => std::env::remove_var("RMARK_GOLDEN_UPDATE"),
        }
        match ci {
            Some(v) => std::env::set_var("CI", v),
            None => std::env::remove_var("CI"),
        }
    };

    std::env::remove_var("CI");
    std::env::set_var("RMARK_GOLDEN_UPDATE", "1");
    assert!(update_permitted(), "update set + no CI ⇒ permitted");

    std::env::set_var("CI", "1");
    assert!(!update_permitted(), "CI set ⇒ re-baseline refused");

    std::env::remove_var("RMARK_GOLDEN_UPDATE");
    assert!(!update_permitted(), "no update var ⇒ never permitted");

    std::env::remove_var("CI");
    assert!(!update_permitted(), "no update var still ⇒ not permitted");

    restore(saved_update, saved_ci);
}
