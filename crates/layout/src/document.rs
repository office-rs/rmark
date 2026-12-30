//! The document layout: every top-level block stacked with the theme's
//! vertical rhythm, plus the document-level geometry API. All block kinds
//! are laid (Task 9 landed paragraphs/headings, Task 10 the rest, Task 11
//! tables); `layout` runs full-layout — Task 12 adds the progressive path.

use crate::block::{BlockContent, ImageLayout, LaidBlock};
use crate::code_block::HighlightMap;
use crate::image as image_layout;
use crate::text_block::{HitTest, TextBlock};
use crate::types::{LayoutOptions, Mode, Rect, RunStyle};
use rmark_doc::{Alignment, Block, Document};
use rmark_theme::Theme;
use std::collections::HashMap;
use std::ops::Range;

/// The whole document's layout in document coordinates.
#[derive(Debug, Clone, PartialEq)]
pub struct DocumentLayout {
    pub blocks: Vec<LaidBlock>,
    pub total_height: f32,
    pub width: f32,
    pub content_x: f32,
    pub content_width: f32,
    pub mode: Mode,
    /// How many blocks carry laid content (progressive layouts count up).
    pub laid: usize,
    /// Whether a progressive tail is still pending.
    pub pending: bool,
}

impl DocumentLayout {
    /// The content width for a viewport `width`: inside the viewport
    /// paddings, capped at the theme's max.
    pub fn content_width_for(width: f32, theme: &Theme) -> f32 {
        (width - 2.0 * theme.layout.viewport_padding).min(theme.layout.max_content_width)
    }

    /// The source offset under `(x, y)` in document coordinates.
    pub fn hit_test(&self, x: f32, y: f32) -> Option<usize> {
        self.block_at_y(y)?.hit(x, y)
    }

    /// The rectangle of one source offset (the block holding it answers).
    pub fn rect_of(&self, source: usize) -> Option<Rect> {
        self.blocks
            .iter()
            .find(|block| block.span.contains(&source))
            .and_then(|block| block.rect_of(source))
    }

    /// Per-line rectangles covering `range` across all blocks.
    pub fn line_rects(&self, range: &Range<usize>) -> Vec<Rect> {
        self.blocks
            .iter()
            .flat_map(|block| block.line_rects(range))
            .collect()
    }

    /// The block whose vertical span holds `y` (blocks stack, so binary
    /// search by y0; the containing check tolerates the gaps between).
    fn block_at_y(&self, y: f32) -> Option<&LaidBlock> {
        let idx = self
            .blocks
            .partition_point(|block| block.rect.y0 <= y)
            .saturating_sub(1);
        let block = self.blocks.get(idx)?;
        (block.rect.y0 <= y && y <= block.rect.y1).then_some(block)
    }
}

/// The gap before a block: heading top before a heading, heading bottom
/// after one, paragraph gap otherwise.
pub(crate) fn gap_before_pub(kind: &Block, prev_heading: Option<u8>, theme: &Theme) -> f32 {
    match (kind, prev_heading) {
        (Block::Heading { level, .. }, _) => {
            theme.spacing.heading_top[((*level as usize).clamp(1, 6)) - 1]
        }
        (_, Some(prev_level)) => {
            theme.spacing.heading_bottom[((prev_level as usize).clamp(1, 6)) - 1]
        }
        _ => theme.spacing.paragraph,
    }
}

/// Lay a slice of blocks stacked at `(x, y)` within `width` — the shared
/// recursion behind the document, list items, quotes and footnotes.
#[allow(clippy::too_many_arguments)]
pub(crate) fn layout_blocks(
    stack: &mut crate::FontStack,
    theme: &Theme,
    doc: &Document,
    blocks: &[rmark_doc::Node<Block>],
    depth: usize,
    x: f32,
    y: f32,
    width: f32,
    mode: Mode,
    opts: &LayoutOptions,
    images: &HashMap<String, (u32, u32)>,
) -> Vec<LaidBlock> {
    let mut out = Vec::with_capacity(blocks.len());
    let mut y = y;
    let mut prev_heading: Option<u8> = None;
    for node in blocks {
        y += gap_before_pub(&node.kind, prev_heading, theme);
        let laid = layout_block(
            stack, theme, doc, node, depth, x, y, width, mode, opts, images,
        );
        prev_heading = match &node.kind {
            Block::Heading { level, .. } => Some(*level),
            _ => None,
        };
        y = laid.rect.y1;
        out.push(laid);
    }
    out
}

/// Whether `node` is the LivePreview focus block: the block holding the
/// focus range's start lays as source lines while the rest stays rendered.
/// A caret resting exactly at the end of the document belongs to the last
/// block (a caret one past a span is otherwise in a gap), so a block whose
/// span ends at text end counts as containing it too. A caret in a GAP —
/// a blank line between blocks, or trailing blank lines — is contained by
/// no block: the document then lays fully rendered, which is the
/// defensible reading of "nothing has focus".
fn is_focus_block(
    node: &rmark_doc::Node<Block>,
    mode: Mode,
    opts: &LayoutOptions,
    text_len: usize,
) -> bool {
    mode == Mode::LivePreview
        && opts.focus.as_ref().is_some_and(|f| {
            node.span.contains(&f.start) || (f.start == node.span.end && f.start == text_len)
        })
}

/// Lay one block. A free function so the list/quote/footnote recursion
/// can close over it without borrowing the engine.
#[allow(clippy::too_many_arguments)]
fn layout_block(
    stack: &mut crate::FontStack,
    theme: &Theme,
    doc: &Document,
    node: &rmark_doc::Node<Block>,
    depth: usize,
    x: f32,
    y: f32,
    width: f32,
    mode: Mode,
    opts: &LayoutOptions,
    images: &HashMap<String, (u32, u32)>,
) -> LaidBlock {
    let finish = |rect: Rect, content: BlockContent| LaidBlock {
        span: node.span.clone(),
        rect,
        content,
    };
    // LivePreview focus: this block lays as its source lines (source-mode
    // style, local y), stacked within the SAME rhythm gap the rendered
    // layout gave it — the vertical rhythm (gap before/after) stays the
    // rendered one, only the content switches.
    if is_focus_block(node, mode, opts, doc.text().len()) {
        let lines =
            crate::source_mode::layout_source_lines(doc, stack, theme, node.span.clone(), x, width);
        let bottom = lines.last().map_or(y, |line| y + line.rect.y1);
        return finish(
            Rect::new(x, y, x + width, bottom),
            BlockContent::SourceBlock(lines),
        );
    }
    match &node.kind {
        Block::Paragraph(inlines) => {
            // A paragraph that is exactly one image becomes an image block.
            if let Some(image) = image_layout::block_image(inlines) {
                if matches!(image.kind, rmark_doc::Inline::Image { .. }) {
                    return image_block(stack, theme, image, x, y, width, images);
                }
            }
            text_block_laid(
                stack,
                theme,
                inlines,
                RunStyle::body(theme.sizes.base),
                x,
                y,
                width,
                node,
            )
        }
        Block::Heading { level, inlines, .. } => {
            let base = RunStyle::heading(*level, &theme.sizes);
            let mut block = text_block_laid(stack, theme, inlines, base, x, y, width, node);
            block.content = match block.content {
                BlockContent::Paragraph(text) => BlockContent::Heading {
                    level: *level,
                    text,
                },
                other => other,
            };
            block
        }
        Block::CodeBlock { lang, body } => {
            let body_text = &doc.text()[body.clone()];
            let (lines, starts) = split_lines(body_text, body.start);
            let highlight = HighlightMap::new(lang.as_deref(), body_text, body.start);
            let code_size = theme.sizes.code;
            // apply_spans works in body-local flat offsets; shift the
            // absolute spans back.
            let spans: Vec<(std::ops::Range<usize>, rmark_highlight::StyleClass)> = highlight
                .spans()
                .into_iter()
                .map(|(range, class)| (range.start - body.start..range.end - body.start, class))
                .collect();
            let mut code = crate::code_block::layout_code_lines(
                stack,
                theme,
                &lines,
                |at| RunStyle::code(code_size, highlight.class_at(at)),
                &starts,
                x,
                y,
                width,
                &spans,
            );
            code.lang = lang.clone();
            finish(code.rect, BlockContent::Code(code))
        }
        Block::List {
            marker,
            tight,
            items,
        } => {
            let list = crate::list::layout_list(
                stack,
                theme,
                marker,
                *tight,
                items,
                depth,
                x,
                y,
                width,
                |stack, theme, blocks, depth, x, y, width| {
                    layout_blocks(
                        stack, theme, doc, blocks, depth, x, y, width, mode, opts, images,
                    )
                },
            );
            let bottom = list.items.last().map_or(y, |item| item.rect.y1);
            finish(Rect::new(x, y, x + width, bottom), BlockContent::List(list))
        }
        Block::BlockQuote(children) => {
            let indent = theme.spacing.blockquote_indent;
            let laid = layout_blocks(
                stack,
                theme,
                doc,
                children,
                depth + 1,
                x + indent,
                y,
                width - indent,
                mode,
                opts,
                images,
            );
            let bottom = laid.last().map_or(y, |b| b.rect.y1);
            finish(
                Rect::new(x, y, x + width, bottom),
                BlockContent::Quote {
                    border: Rect::new(x, y, x + theme.spacing.blockquote_border_width, bottom),
                    children: laid,
                },
            )
        }
        Block::ThematicBreak => {
            let mid = y + theme.spacing.hr_margin;
            let bottom = mid + 1.0 + theme.spacing.hr_margin;
            finish(
                Rect::new(x, y, x + width, bottom),
                BlockContent::Rule {
                    line: Rect::new(x, mid, x + width, mid + 1.0),
                },
            )
        }
        Block::Frontmatter { .. } if opts.show_frontmatter => {
            code_like_block(stack, theme, doc, node, x, y, width)
        }
        Block::Frontmatter { .. } => finish(Rect::new(x, y, x + width, y), BlockContent::Hidden),
        Block::HtmlBlock if opts.show_html_blocks => {
            code_like_block(stack, theme, doc, node, x, y, width)
        }
        Block::HtmlBlock => finish(Rect::new(x, y, x + width, y), BlockContent::Hidden),
        Block::FootnoteDef { number, blocks, .. } => {
            let (marker, children, bottom, marker_flat) = crate::footnote::layout_footnote(
                stack,
                theme,
                *number,
                blocks,
                x,
                y,
                width,
                |stack, theme, blocks, depth, x, y, width| {
                    layout_blocks(
                        stack, theme, doc, blocks, depth, x, y, width, mode, opts, images,
                    )
                },
            );
            finish(
                Rect::new(x, y, x + width, bottom),
                BlockContent::Footnote {
                    number: *number,
                    children,
                    backref: doc.footnote_refs(*number).first().copied(),
                    marker: Some(marker),
                    marker_flat,
                },
            )
        }
        Block::Table {
            alignments,
            head,
            body,
        } => {
            let table =
                crate::table::layout_table(stack, theme, alignments, head, body, x, y, width);
            finish(table.rect, BlockContent::Table(table))
        }
        Block::Item(_) => {
            // Items are laid by their list, never standalone.
            finish(Rect::new(x, y, x + width, y), BlockContent::Hidden)
        }
    }
}

/// A paragraph/heading body laid as a `TextBlock`.
#[allow(clippy::too_many_arguments)]
fn text_block_laid(
    stack: &mut crate::FontStack,
    theme: &Theme,
    inlines: &[rmark_doc::Node<rmark_doc::Inline>],
    base: RunStyle,
    x: f32,
    y: f32,
    width: f32,
    node: &rmark_doc::Node<Block>,
) -> LaidBlock {
    let text = TextBlock::layout(stack, theme, inlines, base, width, x, y, Alignment::None);
    let rect = text.rect;
    LaidBlock {
        span: node.span.clone(),
        rect,
        content: BlockContent::Paragraph(text),
    }
}

/// An image block: placeholder or intrinsic size, alt text centered.
fn image_block(
    stack: &mut crate::FontStack,
    theme: &Theme,
    image: &rmark_doc::Node<rmark_doc::Inline>,
    x: f32,
    y: f32,
    width: f32,
    images: &HashMap<String, (u32, u32)>,
) -> LaidBlock {
    // The caller confirmed an Image node; a non-Image here lays nothing
    // rather than panic (the deny-set lint ratchet forbids unreachable).
    let rmark_doc::Inline::Image {
        dest,
        alt,
        dest_span,
        ..
    } = &image.kind
    else {
        return LaidBlock {
            span: image.span.clone(),
            rect: Rect::new(x, y, x, y),
            content: BlockContent::Hidden,
        };
    };
    let intrinsic = images.get(dest).copied();
    let size = image_layout::image_rect(theme, width, intrinsic);
    let rect = Rect::new(x, y, x + size.width(), y + size.height());
    let alt_line = if alt.is_empty() {
        None
    } else {
        let mut flat = crate::inline::FlatText::default();
        crate::inline::flatten(alt, RunStyle::body(theme.sizes.small), theme, &mut flat);
        let shaped = crate::place::shape_flat(stack, &mut flat, theme);
        let plan = crate::break_lines::break_lines(&shaped, rect.width())
            .into_iter()
            .next()
            .unwrap_or_default();
        let line_height = theme.sizes.small * theme.line_heights.body;
        Some(crate::place::place_line(
            &plan,
            &shaped,
            &flat,
            rect.x0,
            rect.y0 + (rect.height() - line_height) / 2.0,
            line_height,
            Alignment::Center,
            rect.width(),
        ))
    };
    let _ = dest_span;
    LaidBlock {
        span: image.span.clone(),
        rect,
        content: BlockContent::Image(ImageLayout {
            rect,
            alt: alt_line,
            url: dest.clone(),
            intrinsic,
        }),
    }
}

/// Frontmatter / html blocks render like code blocks over their span
/// (no highlight).
fn code_like_block(
    stack: &mut crate::FontStack,
    theme: &Theme,
    doc: &Document,
    node: &rmark_doc::Node<Block>,
    x: f32,
    y: f32,
    width: f32,
) -> LaidBlock {
    let text = &doc.text()[node.span.clone()];
    let (lines, starts) = split_lines(text, node.span.start);
    let code_size = theme.sizes.code;
    let no_spans: Vec<(std::ops::Range<usize>, rmark_highlight::StyleClass)> = Vec::new();
    let mut code = crate::code_block::layout_code_lines(
        stack,
        theme,
        &lines,
        |_| RunStyle::code(code_size, None),
        &starts,
        x,
        y,
        width,
        &no_spans,
    );
    code.lang = None;
    LaidBlock {
        span: node.span.clone(),
        rect: code.rect,
        content: BlockContent::Html(code),
    }
}

/// Split a source slice into lines with their absolute start offsets.
fn split_lines(text: &str, start: usize) -> (Vec<&str>, Vec<usize>) {
    let mut lines = Vec::new();
    let mut starts = Vec::new();
    let mut pos = start;
    for piece in text.split('\n') {
        let piece = piece.strip_suffix('\r').unwrap_or(piece);
        lines.push(piece);
        starts.push(pos);
        pos += piece.len() + 1;
    }
    // A body ending in a newline yields a trailing empty piece — not a
    // rendered line.
    if lines.len() > 1 && lines.last() == Some(&"") {
        lines.pop();
        starts.pop();
    }
    (lines, starts)
}

impl crate::LayoutEngine {
    /// The source-mode policy: one laid block per source line, positioned
    /// with the same content width/centering as the rendered mode.
    pub(crate) fn source_mode_layout(&mut self, doc: &Document, width: f32) -> DocumentLayout {
        let theme = self.theme().clone();
        source_mode_layout_full(self.fonts(), &theme, doc, width)
    }

    /// Register an image's intrinsic size; the next layout uses it
    /// instead of the placeholder.
    /// The registered intrinsic image sizes (url → size).
    pub fn image_sizes(&self) -> &std::collections::HashMap<String, (u32, u32)> {
        &self.image_sizes
    }

    pub fn set_image_size(&mut self, url: &str, w: u32, h: u32) {
        self.image_sizes.insert(url.to_string(), (w, h));
    }

    /// Lay out the whole document at `width` (Task 12 re-expresses this as
    /// a viewport-first loop).
    #[allow(clippy::too_many_arguments)]
    pub fn layout(
        &mut self,
        doc: &Document,
        width: f32,
        mode: Mode,
        opts: &LayoutOptions,
    ) -> DocumentLayout {
        if mode == Mode::Source {
            return self.source_mode_layout(doc, width);
        }
        let theme = self.theme().clone();
        let content_width = DocumentLayout::content_width_for(width, &theme);
        let content_x = (width - content_width) / 2.0;
        let padding = theme.layout.viewport_padding;
        let image_sizes = self.image_sizes.clone();

        let blocks = layout_blocks(
            self.fonts(),
            &theme,
            doc,
            doc.blocks(),
            0,
            content_x,
            padding,
            content_width,
            mode,
            opts,
            &image_sizes,
        );
        let total_height = blocks.last().map_or(padding * 2.0, |b| b.rect.y1 + padding);

        DocumentLayout {
            laid: blocks.len(),
            pending: false,
            blocks,
            total_height,
            width,
            content_x,
            content_width,
            mode,
        }
    }
}

/// The full layout as one call (the engine method without engine state) —
/// the component's  path uses it.
#[allow(clippy::too_many_arguments)]
/// The source-mode policy as a free function (one laid block per source
/// line, same content width/centering as the rendered mode) — shared by
/// the engine and by `layout_blocks_full` so every full-layout entry point
/// honors `Mode::Source`.
pub(crate) fn source_mode_layout_full(
    stack: &mut crate::FontStack,
    theme: &Theme,
    doc: &Document,
    width: f32,
) -> DocumentLayout {
    let content_width = DocumentLayout::content_width_for(width, theme);
    let content_x = (width - content_width) / 2.0;
    let padding = theme.layout.viewport_padding;
    let blocks = crate::source_mode::layout_source(doc, stack, theme, content_width, content_x);
    let total_height = blocks.last().map_or(padding * 2.0, |b| b.rect.y1 + padding);
    DocumentLayout {
        laid: blocks.len(),
        pending: false,
        blocks,
        total_height,
        width,
        content_x,
        content_width,
        mode: Mode::Source,
    }
}

pub fn layout_blocks_full(
    stack: &mut crate::FontStack,
    theme: &Theme,
    doc: &Document,
    width: f32,
    mode: Mode,
    opts: &LayoutOptions,
    images: &std::collections::HashMap<String, (u32, u32)>,
) -> DocumentLayout {
    if mode == Mode::Source {
        return source_mode_layout_full(stack, theme, doc, width);
    }
    let content_width = DocumentLayout::content_width_for(width, theme);
    let content_x = (width - content_width) / 2.0;
    let padding = theme.layout.viewport_padding;
    let blocks = layout_blocks(
        stack,
        theme,
        doc,
        doc.blocks(),
        0,
        content_x,
        padding,
        content_width,
        mode,
        opts,
        images,
    );
    let total_height = blocks.last().map_or(padding * 2.0, |b| b.rect.y1 + padding);
    DocumentLayout {
        laid: blocks.len(),
        pending: false,
        blocks,
        total_height,
        width,
        content_x,
        content_width,
        mode,
    }
}
