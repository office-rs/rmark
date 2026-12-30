//! Task 6 TDD: FontData blob -> gpui FontId cache.
//!
//! The Scene IR carries raw font bytes (`peniko::FontData`, face index
//! included) but no family name, while gpui resolves fonts BY family
//! string (`add_fonts` returns nothing). The cache parses the face's name
//! table on first sight, registers the bytes via `TextSystem::add_fonts`,
//! resolves the family once, and returns the cached FontId forever after.
//! Fixtures are the committed golden font subsets (no system fonts).

use gpui::TestAppContext;
use rmark_gpui_view::font_cache::{self, FontCache};

const GOLDEN: &str = "../layout/tests/golden/fonts/NotoSans-golden.ttf";

fn golden_bytes() -> Vec<u8> {
    std::fs::read(GOLDEN).expect("committed golden font subset")
}

#[test]
fn name_table_family_parsed() {
    let family = font_cache::parse_family(&golden_bytes(), 0).expect("family from name table");
    assert_eq!(family, "Noto Sans");
}

#[test]
fn parse_family_bad_bytes_is_none() {
    assert!(font_cache::parse_family(b"not a font at all", 0).is_none());
    // Out-of-range TTC index degrades to None rather than panicking.
    assert!(font_cache::parse_family(&golden_bytes(), 99).is_none());
}

#[gpui::test]
fn same_font_data_resolves_same_font_id(cx: &mut TestAppContext) {
    let font_data = imaging::peniko::FontData::new(
        imaging::peniko::Blob::new(std::sync::Arc::new(golden_bytes())),
        0,
    );
    let ts = cx.update(|cx| cx.text_system().clone());
    let mut cache = FontCache::new();
    // NOTE: the headless test platform's text system is a stub — this
    // proves the cache contract (stable id over the parse+register path),
    // not real glyph resolution, which the windowed hosts cover.
    let first = cache
        .font_id(&ts, &font_data, 0)
        .expect("first resolution succeeds");
    let second = cache
        .font_id(&ts, &font_data, 0)
        .expect("second resolution succeeds");
    assert_eq!(first, second, "same blob must resolve to one FontId");
}
