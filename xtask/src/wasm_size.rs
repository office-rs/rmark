//! `cargo xtask wasm-size` — the wasm artifact size ratchet (spec §3,
//! appendix C-9). The committed baseline pins the byte size of both
//! wasm-pack products of `rmark-web-view`; the full build also carries an
//! absolute budget taken from the rword SDK build the family measured
//! first. Sizes are raw `.wasm` bytes — fonts and the font-runtime JS
//! package are separate assets and never counted.
//!
//! - check (default): both artifacts must exist and stay within the
//!   recorded baseline; `view` must not exceed `full`; `full` must not
//!   exceed `RWORD_WASM_BUDGET`.
//! - `--record`: re-write the baseline from the current artifacts. Only
//!   allowed with `RMARK_WASM_SIZE_UPDATE` set outside CI — a size move
//!   is always a deliberate act.

use std::fs;
use std::path::{Path, PathBuf};

/// rword `rmark_web_view_bg.wasm` measured 2026-12-29 (HEAD 49a45839,
/// `--profile release-wasm`): the absolute ceiling for rmark's full build.
pub const RWORD_WASM_BUDGET: u64 = 9_687_331;
/// Full-build artifact (wasm-pack `--target web`), relative to repo root.
pub const FULL_WASM: &str = "crates/web-view/sdk/wasm/rmark_web_view_bg.wasm";
/// `/view` build artifact (wasm-pack `--no-default-features`), relative to
/// repo root.
pub const VIEW_WASM: &str = "crates/web-view/sdk/wasm-view/rmark_web_view_bg.wasm";
/// Committed baseline file, relative to repo root.
pub const BASELINE_FILE: &str = "xtask/wasm-size-baseline.txt";

/// Recorded or measured artifact sizes in raw bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Baseline {
    pub full: u64,
    pub view: u64,
}

/// One failed gate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Violation {
    /// An artifact grew past its recorded baseline (or view past full).
    Ratchet { name: &'static str, size: u64, limit: u64 },
    /// The full build grew past the absolute rword budget.
    Budget { size: u64, budget: u64 },
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Report {
    pub violations: Vec<Violation>,
}

/// Parses the baseline format: `full <bytes>` / `view <bytes>` lines, `#`
/// comments and blank lines ignored. Both lines must parse as u64.
pub fn parse_baseline(text: &str) -> Option<Baseline> {
    let mut b = Baseline { full: 0, view: 0 };
    let mut seen_full = false;
    let mut seen_view = false;
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (key, value) = line.split_once(' ')?;
        let value: u64 = value.trim().parse().ok()?;
        match key {
            "full" => {
                b.full = value;
                seen_full = true;
            }
            "view" => {
                b.view = value;
                seen_view = true;
            }
            // Unknown keys are ignored so the format can grow.
            _ => {}
        }
    }
    (seen_full && seen_view).then_some(b)
}

/// The exact two-line form `parse_baseline` accepts.
pub fn render_baseline(b: &Baseline) -> String {
    format!("full {}\nview {}\n", b.full, b.view)
}

/// The three gates: recorded baseline per artifact, `view` never over
/// `full`, and the absolute rword budget on the full build.
pub fn check(sizes: &Baseline, limit: &Baseline) -> Report {
    let mut violations = Vec::new();
    if sizes.full > limit.full {
        violations.push(Violation::Ratchet { name: "full", size: sizes.full, limit: limit.full });
    }
    if sizes.view > limit.view {
        violations.push(Violation::Ratchet { name: "view", size: sizes.view, limit: limit.view });
    }
    if sizes.view > sizes.full {
        violations.push(Violation::Ratchet {
            name: "view>full",
            size: sizes.view,
            limit: sizes.full,
        });
    }
    if sizes.full > RWORD_WASM_BUDGET {
        violations.push(Violation::Budget { size: sizes.full, budget: RWORD_WASM_BUDGET });
    }
    Report { violations }
}

/// A baseline rewrite is deliberate: opt-in env var, never on CI.
pub fn update_permitted() -> bool {
    std::env::var_os("RMARK_WASM_SIZE_UPDATE").is_some()
        && std::env::var_os("CI").is_none()
}

/// One check or record run against explicit paths (the test seam; the CLI
/// entry resolves the repo-root defaults).
pub fn run(full: &Path, view: &Path, baseline: &Path, record: bool) -> i32 {
    if record {
        return record_baseline(full, view, baseline);
    }
    let Some(sizes) = artifact_sizes(full, view) else {
        return 1;
    };
    let text = match fs::read_to_string(baseline) {
        Ok(text) => text,
        Err(err) => {
            eprintln!("wasm-size: cannot read {}: {err}", baseline.display());
            return 1;
        }
    };
    let Some(limit) = parse_baseline(&text) else {
        eprintln!(
            "wasm-size: {} has no `full <bytes>` / `view <bytes>` pair",
            baseline.display()
        );
        return 1;
    };
    let report = check(&sizes, &limit);
    if report.violations.is_empty() {
        println!("wasm-size: ok (full {} bytes, view {} bytes)", sizes.full, sizes.view);
        0
    } else {
        for v in &report.violations {
            match *v {
                Violation::Ratchet { name, size, limit } => {
                    println!("wasm-size: RATCHET {name} {size} > {limit}");
                }
                Violation::Budget { size, budget } => {
                    println!("wasm-size: BUDGET full {size} > {budget} (rword baseline)");
                }
            }
        }
        println!("wasm-size: FAIL");
        1
    }
}

/// `cargo xtask wasm-size [--record]`.
pub fn command(args: &[String]) -> i32 {
    let record = match args {
        [] => false,
        [a] if a == "--record" => true,
        _ => {
            eprintln!("usage: cargo xtask wasm-size [--record]");
            return 2;
        }
    };
    let root = repo_root();
    run(
        &root.join(FULL_WASM),
        &root.join(VIEW_WASM),
        &root.join(BASELINE_FILE),
        record,
    )
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("xtask manifest dir has a parent")
        .to_path_buf()
}

/// Raw byte sizes of both artifacts; names the first missing one.
fn artifact_sizes(full: &Path, view: &Path) -> Option<Baseline> {
    let size = |path: &Path, name: &'static str| {
        let ok = fs::metadata(path)
            .map(|m| {
                println!("wasm-size: {name} {} bytes ({})", m.len(), path.display());
                m.len()
            })
            .map_err(|_| {
                eprintln!("wasm-size: missing {name} artifact at {}", path.display());
            });
        ok.ok()
    };
    let full = size(full, "full")?;
    let view = size(view, "view")?;
    Some(Baseline { full, view })
}

/// Rewrites the baseline from the current artifacts, preserving any
/// existing `#` comment header.
fn record_baseline(full: &Path, view: &Path, baseline: &Path) -> i32 {
    if !update_permitted() {
        eprintln!(
            "wasm-size: --record needs RMARK_WASM_SIZE_UPDATE=1 set (and no CI env); \
             a size move is always deliberate"
        );
        return 1;
    }
    let Some(sizes) = artifact_sizes(full, view) else {
        return 1;
    };
    let header = fs::read_to_string(baseline)
        .map(|text| {
            text.lines()
                .filter(|l| l.trim().starts_with('#'))
                .map(|l| format!("{l}\n"))
                .collect::<String>()
        })
        .unwrap_or_default();
    let body = format!("{header}{}", render_baseline(&sizes));
    if let Err(err) = fs::write(baseline, &body) {
        eprintln!("wasm-size: cannot write {}: {err}", baseline.display());
        return 1;
    }
    println!("wasm-size: recorded (full {} bytes, view {} bytes)", sizes.full, sizes.view);
    0
}

#[cfg(test)]
#[path = "wasm_size_tests.rs"]
mod wasm_size_tests;
