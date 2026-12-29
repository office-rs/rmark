//! Regenerate the large golden fixture: `12-large-1000.md` is
//! `rmark_corpus::large_markdown(1000)` — deterministic, so the committed
//! bytes never change behind the digests.
//!
//! Run: cargo run -p rmark-layout --example gen_large

fn main() {
    let text = rmark_corpus::large_markdown(1000);
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden/fixtures/12-large-1000.md");
    std::fs::write(&path, text).expect("write 12-large-1000.md");
    println!("wrote {}", path.display());
}
