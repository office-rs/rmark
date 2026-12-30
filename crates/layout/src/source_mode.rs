//! Source mode: one laid block per source line, styled by the kind of the
//! block at the line's start (spec §5.4 "mode is a layout policy").

use crate::block::{BlockContent, LaidBlock};
use crate::text_block::TextBlock;
use crate::types::{Rect, RunStyle};
use rmark_doc::Alignment;
use rmark_doc::{Block, Document};
use rmark_theme::Theme;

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
    let mut blocks = Vec::new();
    let mut y = 0.0;
    // A text ending in a newline has a trailing empty line — not rendered.
    let mut count = doc.source().line_count();
    if count > 1
        && doc
            .source()
            .line_range(count - 1)
            .is_some_and(|r| r.is_empty())
    {
        count -= 1;
    }
    for line in 0..count {
        let Some(range) = doc.line_range(line) else {
            continue;
        };
        let line_start = range.start;
        let text = &doc.text()[range.clone()];
        // Strip a trailing \r (CRLF's CR sits inside the content range
        // only when the line ends without... it never does: line_range
        // excludes the terminator, so CR is already gone).
        let text = text.strip_suffix('\r').unwrap_or(text);
        let style = line_style(doc, line_start, theme);
        let block = TextBlock::layout(
            stack,
            theme,
            &[rmark_doc::Node {
                kind: rmark_doc::Inline::Text {
                    text: expand_tabs(text),
                },
                span: range.clone(),
            }],
            style,
            width,
            content_x,
            y,
            Alignment::None,
        );
        y = block.rect.y1;
        blocks.push(LaidBlock {
            span: range,
            rect: Rect::new(content_x, block.rect.y0, content_x + width, block.rect.y1),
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
