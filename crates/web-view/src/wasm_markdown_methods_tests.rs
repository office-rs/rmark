//! Native tests for the pure helpers behind the wasm method surface.

use super::*;

#[test]
fn unique_codepoints_sorts_and_dedups() {
    assert_eq!(unique_codepoints("aä中a"), vec![97, 228, 0x4E2D]);
    assert!(unique_codepoints("").is_empty());
    assert_eq!(unique_codepoints("bbb"), vec![98]);
    // Emoji survive as full code points (not split surrogates).
    assert_eq!(unique_codepoints("🚀"), vec![0x1F680]);
}

#[test]
fn collect_image_urls_dedups_in_order_and_recurses() {
    let md = "![a](1.png) *![b](2.png)* [x](3.png)\n\n> ![c](1.png)\n";
    let doc = rmark_parser::parse_str(md, &rmark_parser::ParseOptions::default());
    assert_eq!(
        collect_image_urls(doc.blocks()),
        vec!["1.png".to_string(), "2.png".to_string()],
        "link dest is not an image; repeat of 1.png deduped"
    );
}
