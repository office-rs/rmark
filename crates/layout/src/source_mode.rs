//! Source mode: one laid block per source line, styled by the kind of the
//! block at the line's start (spec §5.4 "mode is a layout policy").

use crate::block::{BlockContent, LaidBlock};
use crate::text_block::TextBlock;
use crate::types::{Rect, RunStyle};
use rmark_doc::Alignment;
use rmark_doc::{Block, Document};
use rmark_theme::Theme;
use std::ops::Range;

/// Lay out every source line as its own paragraph block. Cells are laid at
/// `content_x` so hit rects and glyph positions share the block rect's
/// coordinate system (the rendered mode bakes the origin the same way).
pub fn layout_source(
    doc: &Document,
    stack: &mut crate::FontStack,
    theme: &Theme,
    width: f32,
    content_x: f32,
) -> Vec<LaidBlock> {
    layout_source_lines(doc, stack, theme, 0..doc.text().len(), content_x, width)
}

/// Lay the source lines OF `span` as one paragraph block each, in source
/// mode style. The blocks are LOCAL to the span's block: `x0` is the
/// block's document x (lines share it), y starts at 0 — the caller owns
/// the document offset, exactly like source-mode lines own theirs (the
/// source policy stacks them from the document top). A trailing empty
/// piece (a span ending in a newline) is not a rendered line.
pub fn layout_source_lines(
    doc: &Document,
    stack: &mut crate::FontStack,
    theme: &Theme,
    span: Range<usize>,
    x0: f32,
    width: f32,
) -> Vec<LaidBlock> {
    let text = &doc.text()[span.start..span.end];
    let mut blocks = Vec::new();
    let mut y = 0.0;
    // Split into lines with their absolute ranges. A range excludes the
    // terminator — `\n` and a preceding `\r` — mirroring
    // `Source::line_range`; a `\r` with no following `\n` (stray CR at the
    // span's end) stays in the range like line_range keeps it, while the
    // display text still strips it.
    let pieces: Vec<&str> = text.split('\n').collect();
    let mut lines: Vec<(Range<usize>, &str)> = Vec::new();
    let mut pos = span.start;
    for (i, raw) in pieces.iter().enumerate() {
        let has_newline = i + 1 < pieces.len();
        let (piece, cr) = match raw.strip_suffix('\r') {
            Some(stripped) => (stripped, 1),
            None => (*raw, 0),
        };
        let range_len = if has_newline { piece.len() } else { raw.len() };
        lines.push((pos..pos + range_len, piece));
        pos += range_len + cr + usize::from(has_newline);
    }
    if lines.len() > 1 && lines.last().is_some_and(|(_, line)| line.is_empty()) {
        lines.pop();
    }
    for (range, line) in lines {
        let style = line_style(doc, range.start, theme);
        let block = TextBlock::layout(
            stack,
            theme,
            &[rmark_doc::Node {
                kind: rmark_doc::Inline::Text {
                    text: expand_tabs(line),
                },
                span: range.clone(),
            }],
            style,
            width,
            x0,
            y,
            Alignment::None,
        );
        y = block.rect.y1;
        blocks.push(LaidBlock {
            span: range,
            rect: Rect::new(x0, block.rect.y0, x0 + width, block.rect.y1),
            content: BlockContent::Paragraph(block),
        });
    }
    blocks
}

/// The base style of a source line, from the block at its start.
fn line_style(doc: &Document, line_start: usize, theme: &Theme) -> RunStyle {
    match doc.block_at(line_start).map(|b| &b.kind) {
        Some(Block::Heading { level, .. }) => RunStyle::heading(*level, &theme.sizes),
        Some(Block::CodeBlock { .. })
        | Some(Block::HtmlBlock)
        | Some(Block::Frontmatter { .. }) => RunStyle::code(theme.sizes.code, None),
        _ => RunStyle::body(theme.sizes.base),
    }
}

/// Expand tabs to four spaces (source mode shows the user's whitespace,
/// expanded for stable shaping).
fn expand_tabs(text: &str) -> String {
    text.replace('\t', "    ")
}
