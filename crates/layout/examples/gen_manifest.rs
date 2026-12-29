//! Regenerate `fixtures.manifest`: one line per fixture —
//! `<name> <fnv1a-64-hex-of-file> <top-level block count>`.
//!
//! Run: cargo run -p rmark-layout --example gen_manifest

use rmark_parser::{parse_str, ParseOptions};
use std::path::Path;

fn fnv1a(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for byte in bytes {
        hash = (hash ^ u64::from(*byte)).wrapping_mul(0x100000001b3);
    }
    hash
}

fn main() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/fixtures");
    let mut names: Vec<String> = std::fs::read_dir(&dir)
        .expect("fixtures dir")
        .filter_map(|entry| {
            let name = entry.ok()?.file_name().into_string().ok()?;
            name.strip_suffix(".md").map(str::to_string)
        })
        .collect();
    names.sort();
    let mut out = String::new();
    for name in names {
        let bytes = std::fs::read(dir.join(format!("{name}.md"))).expect("read fixture");
        let text = String::from_utf8(bytes.clone()).expect("utf8");
        let count = parse_str(&text, &ParseOptions::default()).blocks().len();
        out.push_str(&format!("{name} {:016x} {count}\n", fnv1a(&bytes)));
    }
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/fixtures.manifest");
    std::fs::write(&manifest, out).expect("write manifest");
    println!("wrote {}", manifest.display());
}
