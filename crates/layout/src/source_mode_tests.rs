//! Unit tests of `source_mode.rs` (one laid block per source line).

use super::*;
use crate::test_support::golden_engine;
use rmark_doc::Block;
use rmark_parser::{parse_str, ParseOptions};

#[test]
fn one_block_per_source_line_with_kind_styles() {
    let mut engine = golden_engine();
    let doc = parse_str("# T\n\ntext\n", &ParseOptions::default());
    let theme = rmark_theme::Theme::light();
    let blocks = crate::source_mode::layout_source(&doc, engine.fonts(), &theme, 800.0, 0.0);
    assert_eq!(blocks.len(), 3, "three source lines incl. the blank one");
    let BlockContent::Paragraph(head) = &blocks[0].content else {
        panic!("line blocks are paragraphs");
    };
    assert_eq!(
        head.flat.runs[0].style.role,
        crate::types::FontRole::Heading
    );
    let BlockContent::Paragraph(body) = &blocks[2].content else {
        panic!("line blocks are paragraphs");
    };
    assert_eq!(body.flat.runs[0].style.role, crate::types::FontRole::Body);
    // rect_of(0) lands on line 0; a hit inside line 0 maps back to 0..1.
    let rect = blocks[0].rect_of(0).expect("rect of offset 0");
    assert!(
        rect.y0 < blocks[1].rect.y0,
        "offset 0 sits on the first line"
    );
    let hit = blocks[0].hit(rect.x0 + 1.0, rect.y0 + rect.height() / 2.0);
    assert_eq!(hit, Some(0));
}

#[test]
fn crlf_lines_exclude_cr() {
    let mut engine = golden_engine();
    let doc = parse_str("a\r\nb\r\n", &ParseOptions::default());
    let theme = rmark_theme::Theme::light();
    let blocks = crate::source_mode::layout_source(&doc, engine.fonts(), &theme, 800.0, 0.0);
    assert_eq!(blocks.len(), 2);
    let texts: Vec<String> = blocks
        .iter()
        .map(|b| match &b.content {
            BlockContent::Paragraph(p) => p.flat.text.clone(),
            _ => String::new(),
        })
        .collect();
    assert_eq!(texts, ["a", "b"], "no CR reaches the flat text");
}

#[test]
fn code_block_line_style_is_code() {
    let mut engine = golden_engine();
    let doc = parse_str("```\nx\n```\n", &ParseOptions::default());
    let theme = rmark_theme::Theme::light();
    let blocks = crate::source_mode::layout_source(&doc, engine.fonts(), &theme, 800.0, 0.0);
    // Lines 0 and 2 are the fences — code style by the surrounding kind.
    let fence_is_code = blocks
        .iter()
        .any(|b| matches!(b.content, BlockContent::Paragraph(ref p) if p.flat.runs[0].style.code));
    assert!(fence_is_code, "a code fence line carries the code style");
    let _ = Block::ThematicBreak;
}
