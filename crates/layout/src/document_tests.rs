//! Unit tests of the document-level layout (`document.rs` + `block.rs`
//! + `geometry.rs`) over parsed documents and the golden fonts.

use super::*;
use crate::test_support::golden_engine;
use rmark_parser::{parse_str, ParseOptions};

fn layout(text: &str, width: f32) -> DocumentLayout {
    let mut engine = golden_engine();
    let doc = parse_str(text, &ParseOptions::default());
    engine.layout(&doc, width, Mode::Rendered, &LayoutOptions::default())
}

#[test]
fn heading_is_taller_than_body() {
    let layout = layout("# T\n\ntext", 800.0);
    assert!(layout.blocks.len() >= 2);
    let heading_height = layout.blocks[0].rect.height();
    let body_height = layout.blocks[1].rect.height();
    assert!(
        heading_height > body_height,
        "heading {heading_height} not taller than body {body_height}"
    );
    assert!(layout.total_height > 0.0);
}

#[test]
fn content_width_is_capped_and_centered() {
    let theme = rmark_theme::Theme::light();
    assert_eq!(DocumentLayout::content_width_for(2000.0, &theme), 860.0);
    assert_eq!(DocumentLayout::content_width_for(500.0, &theme), 452.0);
    let layout = layout("# T\n\ntext", 2000.0);
    assert_eq!(layout.content_width, 860.0);
    assert_eq!(layout.content_x, 570.0);
}

#[test]
fn empty_document_has_no_blocks_and_no_hits() {
    let layout = layout("", 800.0);
    assert!(layout.blocks.is_empty());
    assert!(layout.hit_test(10.0, 10.0).is_none());
    assert_eq!(layout.total_height, 48.0, "two viewport paddings");
}

#[test]
fn crlf_document_shaped_without_cr() {
    let layout = layout("a\r\nb", 800.0);
    let BlockContent::Paragraph(block) = &layout.blocks[0].content else {
        panic!("first block is the paragraph");
    };
    assert!(
        !block.flat.text.contains('\r'),
        "flat text carries a CR: {:?}",
        block.flat.text
    );
}

#[test]
fn hit_test_returns_char_boundaries_only() {
    let mut engine = golden_engine();
    let doc = parse_str("中文段落文字测试", &ParseOptions::default());
    let layout = engine.layout(&doc, 800.0, Mode::Rendered, &LayoutOptions::default());
    let BlockContent::Paragraph(block) = &layout.blocks[0].content else {
        panic!("paragraph");
    };
    let rect = block.rect;
    for gx in 0..20 {
        for gy in 0..20 {
            let x = rect.x0 + (rect.width() * gx as f32) / 19.0;
            let y = rect.y0 + (rect.height() * gy as f32) / 19.0;
            if let Some(off) = layout.hit_test(x, y) {
                assert!(
                    doc.text().is_char_boundary(off),
                    "hit offset {off} is not a char boundary"
                );
            }
        }
    }
}

#[test]
fn lists_and_code_blocks_are_laid_after_task_10() {
    let laid = layout("- a\n", 800.0);
    assert!(
        matches!(laid.blocks[0].content, BlockContent::List(_)),
        "a list lays out as a list"
    );
    let code_laid = layout("```\nx\n```\n", 800.0);
    assert!(
        matches!(code_laid.blocks[0].content, BlockContent::Code(_)),
        "a code block lays out as code"
    );
}

#[test]
fn source_mode_dispatches_to_layout_source() {
    // Mode::Source lays one block per source line (spec §5.4: mode is a
    // layout policy), with the document rhythm preserved.
    let mut engine = golden_engine();
    let doc = rmark_parser::parse_str("# T

text
", &rmark_parser::ParseOptions::default());
    let laid = engine.layout(&doc, 800.0, Mode::Source, &LayoutOptions::default());
    assert_eq!(laid.mode, Mode::Source);
    assert_eq!(laid.blocks.len(), 3, "three source lines");
    assert!(laid.total_height > 48.0, "blocks stacked, not zero-height");
    // The first line is the heading: heading style.
    if let BlockContent::Paragraph(head) = &laid.blocks[0].content {
        assert_eq!(head.flat.runs[0].style.role, crate::types::FontRole::Heading);
    } else {
        panic!("source blocks are line paragraphs");
    }
    // The content is horizontally centered like the rendered mode.
    assert_eq!(laid.content_x, (800.0 - laid.content_width) / 2.0);
}
