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

/// A rendered pair from ONE engine (shared font allocations — `Blob` ids
/// differ per engine and enter derived equality): the plain rendered
/// layout plus a LivePreview layout with the given focus range.
fn rendered_and_live_preview(
    text: &str,
    focus: std::ops::Range<usize>,
) -> (DocumentLayout, DocumentLayout) {
    let mut engine = golden_engine();
    let doc = parse_str(text, &ParseOptions::default());
    let rendered = engine.layout(&doc, 800.0, Mode::Rendered, &LayoutOptions::default());
    let opts = LayoutOptions {
        focus: Some(focus),
        ..LayoutOptions::default()
    };
    let live = engine.layout(&doc, 800.0, Mode::LivePreview, &opts);
    (rendered, live)
}

#[test]
fn live_preview_lays_focus_block_as_source_lines() {
    let (rendered, lp) = rendered_and_live_preview("# T\n\ntext", 0..0);
    // The focused heading: one laid block whose content is the block's
    // source lines.
    assert_eq!(lp.blocks[0].span, 0..3);
    let BlockContent::SourceBlock(lines) = &lp.blocks[0].content else {
        panic!("the focus block lays as source lines");
    };
    assert_eq!(lines.len(), 1, "one source line for \"# T\"");
    // Lines follow the source-mode convention: the block's absolute x0, a
    // local y starting at 0 (the block rect carries the document offset).
    assert_eq!(lines[0].span, 0..3);
    assert_eq!(lines[0].rect.y0, 0.0, "inner lines are local to the block");
    assert_eq!(lines[0].rect.x0, lp.blocks[0].rect.x0);
    let BlockContent::Paragraph(line) = &lines[0].content else {
        panic!("source lines are paragraphs");
    };
    assert_eq!(
        line.flat.runs[0].style.role,
        crate::types::FontRole::Heading,
        "the heading line keeps its heading role"
    );
    // The unfocused paragraph lays exactly as the Rendered mode lays it.
    assert_eq!(lp.blocks[1], rendered.blocks[1]);
    assert!(matches!(lp.blocks[1].content, BlockContent::Paragraph(_)));
}

#[test]
fn live_preview_other_blocks_equal_rendered() {
    // For every golden fixture: focus the LAST block (later blocks would
    // legitimately shift when the focus block's source height differs from
    // its rendered height — the block's vertical rhythm, not its height, is
    // pinned) and require every non-focus block to be structurally equal
    // to its Rendered-mode counterpart.
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/fixtures");
    let mut names: Vec<String> = std::fs::read_dir(&dir)
        .expect("fixtures dir")
        .filter_map(|e| {
            let name = e.ok()?.file_name().into_string().ok()?;
            name.strip_suffix(".md").map(str::to_string)
        })
        .collect();
    names.sort();
    assert!(!names.is_empty(), "fixtures exist");
    for name in names {
        let text = std::fs::read_to_string(dir.join(format!("{name}.md"))).expect("fixture text");
        let mut engine = golden_engine();
        let doc = parse_str(&text, &ParseOptions::default());
        let rendered = engine.layout(&doc, 800.0, Mode::Rendered, &LayoutOptions::default());
        let last = rendered.blocks.len() - 1;
        let start = rendered.blocks[last].span.start;
        let opts = LayoutOptions {
            focus: Some(start..start),
            ..LayoutOptions::default()
        };
        let lp = engine.layout(&doc, 800.0, Mode::LivePreview, &opts);
        assert_eq!(
            lp.blocks.len(),
            rendered.blocks.len(),
            "{name}: block count"
        );
        for (i, (lp_block, rendered_block)) in
            lp.blocks.iter().zip(rendered.blocks.iter()).enumerate()
        {
            if i == last {
                assert!(
                    matches!(lp_block.content, BlockContent::SourceBlock(_)),
                    "{name}: the last block is the focus block"
                );
                continue;
            }
            assert_eq!(lp_block, rendered_block, "{name}: block {i}");
        }
    }
}

#[test]
fn focus_move_relays_only_two_blocks() {
    let mut engine = golden_engine();
    let doc = parse_str("# T\n\ntext", &ParseOptions::default());
    let rendered = engine.layout(&doc, 800.0, Mode::Rendered, &LayoutOptions::default());
    let at_heading = engine.layout(
        &doc,
        800.0,
        Mode::LivePreview,
        &LayoutOptions {
            focus: Some(0..0),
            ..LayoutOptions::default()
        },
    );
    let at_paragraph = engine.layout(
        &doc,
        800.0,
        Mode::LivePreview,
        &LayoutOptions {
            focus: Some(5..5),
            ..LayoutOptions::default()
        },
    );
    // Focus on the heading: block 0 is source lines, block 1 is rendered.
    assert!(matches!(
        at_heading.blocks[0].content,
        BlockContent::SourceBlock(_)
    ));
    assert_eq!(at_heading.blocks[1], rendered.blocks[1]);
    // Focus moved to the paragraph: block 0 relays back to the rendered
    // layout, block 1 becomes the source-line block.
    assert_eq!(at_paragraph.blocks[0], rendered.blocks[0]);
    assert!(matches!(
        at_paragraph.blocks[1].content,
        BlockContent::SourceBlock(_)
    ));
    // Only the two involved blocks ever differ from the rendered layout.
    for (moved, other) in at_paragraph.blocks.iter().zip(rendered.blocks.iter()) {
        if matches!(moved.content, BlockContent::SourceBlock(_)) {
            continue;
        }
        assert_eq!(moved, other, "a non-focus block matches Rendered");
    }
}

#[test]
fn rendered_and_source_ignore_focus() {
    let mut engine = golden_engine();
    let doc = parse_str("# T\n\ntext", &ParseOptions::default());
    let focused = LayoutOptions {
        focus: Some(3..7),
        ..LayoutOptions::default()
    };
    let rendered_plain = engine.layout(&doc, 800.0, Mode::Rendered, &LayoutOptions::default());
    let rendered_focus = engine.layout(&doc, 800.0, Mode::Rendered, &focused);
    assert_eq!(
        crate::digest::layout_digest(&rendered_plain),
        crate::digest::layout_digest(&rendered_focus),
        "Rendered ignores focus"
    );
    let source_plain = engine.layout(&doc, 800.0, Mode::Source, &LayoutOptions::default());
    let source_focus = engine.layout(&doc, 800.0, Mode::Source, &focused);
    assert_eq!(
        crate::digest::layout_digest(&source_plain),
        crate::digest::layout_digest(&source_focus),
        "Source ignores focus"
    );
}

#[test]
fn source_mode_dispatches_to_layout_source() {
    // Mode::Source lays one block per source line (spec §5.4: mode is a
    // layout policy), with the document rhythm preserved.
    let mut engine = golden_engine();
    let doc = rmark_parser::parse_str(
        "# T

text
",
        &rmark_parser::ParseOptions::default(),
    );
    let laid = engine.layout(&doc, 800.0, Mode::Source, &LayoutOptions::default());
    assert_eq!(laid.mode, Mode::Source);
    assert_eq!(laid.blocks.len(), 3, "three source lines");
    assert!(laid.total_height > 48.0, "blocks stacked, not zero-height");
    // The first line is the heading: heading style.
    if let BlockContent::Paragraph(head) = &laid.blocks[0].content {
        assert_eq!(
            head.flat.runs[0].style.role,
            crate::types::FontRole::Heading
        );
    } else {
        panic!("source blocks are line paragraphs");
    }
    // The content is horizontally centered like the rendered mode.
    assert_eq!(laid.content_x, (800.0 - laid.content_width) / 2.0);
}
