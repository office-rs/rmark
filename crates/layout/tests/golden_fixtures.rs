//! The fixture manifest: every fixture's FNV-1a hash and top-level block
//! count pinned, so an edited fixture (or a parser change that alters the
//! block tree) cannot slip past the digest suite silently.

#[path = "golden/support/mod.rs"]
mod golden_support;

use rmark_layout::LayoutEngine;
use rmark_parser::{parse_str, ParseOptions};
use std::path::{Path, PathBuf};

fn golden_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden")
}

/// FNV-1a 64 over raw bytes (the manifest's fixture hash).
fn fnv1a(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for byte in bytes {
        hash = (hash ^ u64::from(*byte)).wrapping_mul(0x100000001b3);
    }
    hash
}

fn top_level_blocks(text: &str) -> usize {
    let mut engine = LayoutEngine::new_wasm(rmark_theme::Theme::light());
    // No fonts needed for counting blocks.
    let doc = parse_str(text, &ParseOptions::default());
    let _ = &mut engine;
    doc.blocks().len()
}

#[test]
fn fixtures_match_manifest() {
    let dir = golden_dir();
    let manifest_path = dir.join("fixtures.manifest");
    let manifest = std::fs::read_to_string(&manifest_path).expect("fixtures.manifest");
    let mut expected: Vec<(String, String, usize)> = manifest
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            let mut parts = line.split_whitespace();
            let name = parts.next().expect("name").to_string();
            let hash = parts.next().expect("hash").to_string();
            let count: usize = parts.next().expect("count").parse().expect("count");
            (name, hash, count)
        })
        .collect();

    // Every fixture file must appear, exactly once, with matching hash.
    let fixtures_dir = dir.join("fixtures");
    let mut files: Vec<String> = std::fs::read_dir(&fixtures_dir)
        .expect("fixtures dir")
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .filter(|name| name.ends_with(".md"))
        .collect();
    files.sort();

    let mut failures = Vec::new();
    for file in &files {
        let name = file.strip_suffix(".md").unwrap();
        let matches: Vec<_> = expected.iter().filter(|(n, _, _)| n == name).collect();
        match matches.len() {
            0 => failures.push(format!("{name}: missing from the manifest")),
            1 => {
                let bytes = std::fs::read(fixtures_dir.join(file)).unwrap();
                let hash = format!("{:016x}", fnv1a(&bytes));
                let (_, expected_hash, expected_count) = &matches[0];
                if hash != *expected_hash {
                    failures.push(format!(
                        "{name}: hash {hash} != manifest {expected_hash} — regenerate the manifest if the edit is deliberate"
                    ));
                }
                let count = top_level_blocks(&String::from_utf8(bytes).unwrap());
                if count != *expected_count {
                    failures.push(format!(
                        "{name}: {count} top-level blocks != manifest {expected_count}"
                    ));
                }
            }
            _ => failures.push(format!("{name}: listed twice")),
        }
    }
    let names: Vec<&String> = expected.iter().map(|(n, _, _)| n).collect();
    for name in &names {
        if !files.contains(&format!("{name}.md")) {
            failures.push(format!("{name}: manifest lists a missing file"));
        }
    }
    expected.retain(|(n, _, _)| files.contains(&format!("{n}.md")));
    if expected.len() != files.len() {
        failures.push("manifest and fixture files disagree".to_string());
    }
    assert!(failures.is_empty(), "manifest mismatches:\n{}", failures.join("\n"));
}
