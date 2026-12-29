//! pulldown-cmark's event stream → `rmark_doc::Document`. One frame per
//! open tag; a block's span is its `Start` event's range with trailing
//! line breaks trimmed, so the span slices back to exactly the block text
//! (pulldown's raw ranges include the block's closing break).

use std::collections::{HashMap, HashSet};
use crate::frames::Frame;
use std::ops::Range;

use pulldown_cmark::{CodeBlockKind, Event, HeadingLevel, MetadataBlockKind, Tag, TagEnd};

use rmark_doc::{
    Alignment, Block, Document, Inline, ListMarker, MetadataKind, Node, Source, TableCell,
};

/// Build the document tree from a source. One pass over the events, plus a
/// pre-scan that numbers footnote definitions in source order so a
/// reference that appears before its definition still resolves.
pub fn build(source: Source, opts: &super::options::ParseOptions) -> Document {
    let events: Vec<(Event<'_>, Range<usize>)> =
        pulldown_cmark::Parser::new_ext(source.text(), opts.pulldown())
            .into_offset_iter()
            .collect();

    let mut footnote_numbers: HashMap<String, usize> = HashMap::new();
    for (event, _) in &events {
        if let Event::Start(Tag::FootnoteDefinition(label)) = event {
            let next = footnote_numbers.len() + 1;
            footnote_numbers
                .entry(label.as_ref().to_string())
                .or_insert(next);
        }
    }

    let mut b = Builder {
        text: source.text(),
        stack: Vec::new(),
        top: Vec::new(),
        heading_ids: HashSet::new(),
        footnote_numbers,
    };
    for (event, range) in events {
        b.event(event, range);
    }
    let top = std::mem::take(&mut b.top);
    drop(b);
    Document::new(source, top)
}

struct Builder<'a> {
    text: &'a str,
    stack: Vec<Frame>,
    top: Vec<Node<Block>>,
    heading_ids: HashSet<String>,
    footnote_numbers: HashMap<String, usize>,
}

impl<'a> Builder<'a> {
    fn event(&mut self, event: Event<'a>, range: Range<usize>) {
        match event {
            Event::Start(tag) => self.start(tag, range),
            Event::End(tag) => self.end(tag, range),
            Event::Text(t) => self.text(t.as_ref(), range),
            Event::Code(t) => self.code(t.as_ref(), range),
            Event::InlineHtml(t) => self.push_inline(
                Inline::HtmlInline {
                    text: t.as_ref().to_string(),
                },
                range,
            ),
            Event::FootnoteReference(label) => {
                let number = self.footnote_numbers.get(label.as_ref()).copied();
                self.push_inline(
                    Inline::FootnoteRef {
                        label: label.as_ref().to_string(),
                        number,
                    },
                    range,
                );
            }
            Event::SoftBreak => self.push_inline(Inline::SoftBreak, range),
            Event::HardBreak => self.push_inline(Inline::HardBreak, range),
            Event::TaskListMarker(done) => self.push_inline(Inline::TaskListMarker(done), range),
            Event::Rule => {
                let node = Node {
                    kind: Block::ThematicBreak,
                    span: self.trim_breaks(range),
                };
                self.push_block(node);
            }
            // Raw html lines of an html block; the block's span was fixed at
            // Start and its frame swallows these.
            Event::Html(_) => {}
            Event::InlineMath(_) | Event::DisplayMath(_) => {}
        }
    }

    fn start(&mut self, tag: Tag<'a>, range: Range<usize>) {
        match tag {
            Tag::Paragraph => self.stack.push(Frame::Paragraph {
                inlines: Vec::new(),
                start: range.start,
                end: range.end,
            }),
            Tag::Heading { level, id, .. } => self.stack.push(Frame::Heading {
                level: heading_level(level),
                inlines: Vec::new(),
                id: id.map(|id| id.to_string()),
                span: range,
            }),
            Tag::CodeBlock(kind) => {
                let lang = match kind {
                    CodeBlockKind::Fenced(info) => info
                        .split_whitespace()
                        .next()
                        .map(|token| token.to_string()),
                    CodeBlockKind::Indented => None,
                };
                self.stack.push(Frame::CodeBlock {
                    lang,
                    body: None,
                    span: range,
                });
            }
            Tag::List(number) => self.stack.push(Frame::List {
                ordered: number,
                saw_paragraph: false,
                items: Vec::new(),
                span: range,
            }),
            Tag::Item => self.stack.push(Frame::Item {
                blocks: Vec::new(),
                inlines: Vec::new(),
                saw_paragraph: false,
                span: range,
            }),
            Tag::BlockQuote(_) => self.stack.push(Frame::Quote {
                blocks: Vec::new(),
                inlines: Vec::new(),
                span: range,
            }),
            Tag::FootnoteDefinition(label) => {
                let number = self.footnote_numbers.get(label.as_ref()).copied().unwrap_or(0);
                self.stack.push(Frame::Footnote {
                    label: label.as_ref().to_string(),
                    number,
                    blocks: Vec::new(),
                    inlines: Vec::new(),
                    span: range,
                });
            }
            Tag::Table(aligns) => self.stack.push(Frame::Table {
                alignments: aligns.iter().map(|a| map_alignment(*a)).collect(),
                head: None,
                row: Vec::new(),
                rows: Vec::new(),
                in_head: false,
                span: range,
            }),
            Tag::TableHead => {
                if let Some(Frame::Table { in_head, .. }) = self.stack.last_mut() {
                    *in_head = true;
                }
            }
            // A row is not a frame: its cells accumulate on the Table
            // frame's row buffer and move to `rows` when the row ends.
            Tag::TableRow => {}
            Tag::TableCell => self.stack.push(Frame::Cell {
                inlines: Vec::new(),
                span: range,
            }),
            Tag::Emphasis => self.push_styled(Inline::Emphasis(Vec::new()), range),
            Tag::Strong => self.push_styled(Inline::Strong(Vec::new()), range),
            Tag::Strikethrough => self.push_styled(Inline::Strikethrough(Vec::new()), range),
            Tag::Link {
                dest_url, title, ..
            } => self.stack.push(Frame::Link {
                dest: dest_url.as_ref().to_string(),
                title: (!title.is_empty()).then(|| title.to_string()),
                dest_span: self.find_dest_span(&range, dest_url.as_ref()),
                children: Vec::new(),
                span: range,
            }),
            Tag::Image {
                dest_url, title, ..
            } => self.stack.push(Frame::Image {
                dest: dest_url.as_ref().to_string(),
                title: (!title.is_empty()).then(|| title.to_string()),
                dest_span: self.find_dest_span(&range, dest_url.as_ref()),
                alt: Vec::new(),
                span: range,
            }),
            Tag::MetadataBlock(kind) => {
                let md_kind = match kind {
                    MetadataBlockKind::YamlStyle => MetadataKind::Yaml,
                    MetadataBlockKind::PlusesStyle => MetadataKind::Pluses,
                };
                let node = Node {
                    kind: Block::Frontmatter { kind: md_kind },
                    span: self.trim_breaks(range.clone()),
                };
                self.push_block(node);
                self.stack.push(Frame::Swallow);
            }
            Tag::HtmlBlock => {
                let node = Node {
                    kind: Block::HtmlBlock,
                    span: self.trim_breaks(range),
                };
                self.push_block(node);
                self.stack.push(Frame::Swallow);
            }
            Tag::DefinitionList | Tag::DefinitionListTitle | Tag::DefinitionListDefinition => {
                self.stack.push(Frame::Swallow);
            }
            // Only live under options we never enable; swallow for safety.
            Tag::Superscript | Tag::Subscript => {
                self.stack.push(Frame::Swallow);
            }
        }
    }

    /// TableCell and TableRow both open a `Cell` frame; TableRow's frame
    /// carries its cells as the row buffer.
    fn end(&mut self, tag: TagEnd, range: Range<usize>) {
        match tag {
            TagEnd::TableHead => {
                if let Some(Frame::Table {
                    head,
                    row,
                    in_head,
                    ..
                }) = self.stack.last_mut()
                {
                    *head = Some(std::mem::take(row));
                    *in_head = false;
                }
                return;
            }
            TagEnd::TableRow => {
                // The row's cells move into the table's body.
                if let Some(Frame::Table { row, rows, .. }) = self.stack.last_mut() {
                    rows.push(std::mem::take(row));
                }
                return;
            }
            _ => {}
        }
        let Some(frame) = self.stack.pop() else {
            return;
        };
        match frame {
            Frame::Swallow => {}
            Frame::Paragraph { inlines, start, end } => {
                let node = Node {
                    kind: Block::Paragraph(inlines),
                    span: self.trim_breaks(start..end.max(range.end)),
                };
                self.push_block(node);
            }
            Frame::Heading {
                level,
                inlines,
                id,
                mut span,
            } => {
                span.end = span.end.max(range.end);
                let plain = rmark_doc::plain_text(&inlines);
                let id = match id {
                    Some(id) => id,
                    None => rmark_doc::slugify(&plain, &mut self.heading_ids),
                };
                let node = Node {
                    kind: Block::Heading {
                        level,
                        inlines,
                        id,
                    },
                    span: self.trim_breaks(span),
                };
                self.push_block(node);
            }
            Frame::CodeBlock { lang, body, span } => {
                // The body keeps its trailing newline (it IS the code
                // text); never trim the block span below it.
                let body_end = body.as_ref().map_or(span.start, |b| b.end);
                let mut span = self.trim_breaks(span);
                if span.end < body_end {
                    span.end = body_end;
                }
                let node = Node {
                    kind: Block::CodeBlock {
                        lang,
                        body: body.unwrap_or(span.start..span.start),
                    },
                    span,
                };
                self.push_block(node);
            }
            Frame::List {
                ordered,
                saw_paragraph,
                items,
                span,
            } => {
                let marker = match ordered {
                    Some(n) => ListMarker::Ordered { start: n },
                    None => ListMarker::Unordered(self.unordered_marker(&items)),
                };
                let node = Node {
                    kind: Block::List {
                        marker,
                        tight: !saw_paragraph,
                        items,
                    },
                    span: self.trim_breaks(span),
                };
                self.push_block(node);
            }
            Frame::Item {
                blocks,
                inlines,
                saw_paragraph,
                span,
            } => {
                let mut blocks = blocks;
                if !inlines.is_empty() {
                    // The synthesized paragraph covers only the bare
                    // inlines' extent, never the whole item (a nested list
                    // sibling would otherwise overlap it).
                    let first = inlines.first().map_or(span.start, |n| n.span.start);
                    let last = inlines.last().map_or(span.start, |n| n.span.end);
                    // Insert in source position, not at the end: the bare
                    // inlines precede any nested blocks that closed earlier
                    // in the event stream (e.g. deep nested lists).
                    let para = Node {
                        kind: Block::Paragraph(inlines),
                        span: self.trim_breaks(first..last),
                    };
                    let pos = blocks.partition_point(|b| b.span.start <= para.span.start);
                    blocks.insert(pos, para);
                }
                let node = Node {
                    kind: Block::Item(blocks),
                    span: self.trim_breaks(span),
                };
                self.push_item(node, saw_paragraph);
            }
            Frame::Quote {
                blocks,
                inlines,
                span,
            } => {
                let mut blocks = blocks;
                if !inlines.is_empty() {
                    // The synthesized paragraph covers only the bare
                    // inlines' extent, never the whole item (a nested list
                    // sibling would otherwise overlap it).
                    let first = inlines.first().map_or(span.start, |n| n.span.start);
                    let last = inlines.last().map_or(span.start, |n| n.span.end);
                    // Insert in source position, not at the end: the bare
                    // inlines precede any nested blocks that closed earlier
                    // in the event stream (e.g. deep nested lists).
                    let para = Node {
                        kind: Block::Paragraph(inlines),
                        span: self.trim_breaks(first..last),
                    };
                    let pos = blocks.partition_point(|b| b.span.start <= para.span.start);
                    blocks.insert(pos, para);
                }
                let node = Node {
                    kind: Block::BlockQuote(blocks),
                    span: self.trim_breaks(span),
                };
                self.push_block(node);
            }
            Frame::Footnote {
                label,
                number,
                blocks,
                inlines,
                span,
            } => {
                let mut blocks = blocks;
                if !inlines.is_empty() {
                    // The synthesized paragraph covers only the bare
                    // inlines' extent, never the whole item (a nested list
                    // sibling would otherwise overlap it).
                    let first = inlines.first().map_or(span.start, |n| n.span.start);
                    let last = inlines.last().map_or(span.start, |n| n.span.end);
                    // Insert in source position, not at the end: the bare
                    // inlines precede any nested blocks that closed earlier
                    // in the event stream (e.g. deep nested lists).
                    let para = Node {
                        kind: Block::Paragraph(inlines),
                        span: self.trim_breaks(first..last),
                    };
                    let pos = blocks.partition_point(|b| b.span.start <= para.span.start);
                    blocks.insert(pos, para);
                }
                let node = Node {
                    kind: Block::FootnoteDef {
                        label,
                        number,
                        blocks,
                    },
                    span: self.trim_breaks(span),
                };
                self.push_block(node);
            }
            Frame::Table {
                alignments,
                head,
                row,
                mut rows,
                span,
                ..
            } => {
                if !row.is_empty() {
                    rows.push(row);
                }
                let node = Node {
                    kind: Block::Table {
                        alignments,
                        head: head.unwrap_or_default(),
                        body: rows,
                    },
                    span: self.trim_breaks(span),
                };
                self.push_block(node);
            }
            Frame::Cell { inlines, span } => {
                let cell = Node {
                    kind: TableCell { inlines },
                    span: self.trim_breaks(span),
                };
                if let Some(Frame::Table { row, .. }) = self.stack.last_mut() {
                    row.push(cell);
                }
            }
            Frame::Styled {
                mut inline,
                children,
                span,
            } => {
                if let Inline::Emphasis(ref mut c)
                | Inline::Strong(ref mut c)
                | Inline::Strikethrough(ref mut c) = inline
                {
                    *c = children;
                }
                let node = Node {
                    kind: inline,
                    span,
                };
                self.push_inline_node(node);
            }
            Frame::Link {
                dest,
                title,
                dest_span,
                children,
                span,
            } => {
                let node = Node {
                    kind: Inline::Link {
                        dest,
                        title,
                        dest_span,
                        children,
                    },
                    span,
                };
                self.push_inline_node(node);
            }
            Frame::Image {
                dest,
                title,
                dest_span,
                alt,
                span,
            } => {
                let node = Node {
                    kind: Inline::Image {
                        dest,
                        title,
                        dest_span,
                        alt,
                    },
                    span,
                };
                self.push_inline_node(node);
            }
        }
    }
    fn text(&mut self, t: &str, range: Range<usize>) {
        // Inside a code block the raw text pieces delimit the body; the
        // block's `body` is first text start .. last text end.
        if let Some(Frame::CodeBlock { body, span, .. }) = self.stack.last_mut() {
            match body {
                Some(first) => first.end = range.end,
                None => *body = Some(range.start..range.end),
            }
            span.end = span.end.max(range.end);
            return;
        }
        self.push_text(t.to_string(), range);
    }

    fn code(&mut self, t: &str, range: Range<usize>) {
        // content_span: strip the backtick runs at both ends, then one
        // space per side when both sides have one (CommonMark padding).
        let mut content = range.clone();
        let bytes = self.text.as_bytes();
        while content.start < content.end && bytes.get(content.start) == Some(&b'`') {
            content.start += 1;
        }
        while content.end > content.start && bytes.get(content.end - 1) == Some(&b'`') {
            content.end -= 1;
        }
        if content.start < content.end
            && bytes.get(content.start) == Some(&b' ')
            && bytes.get(content.end - 1) == Some(&b' ')
        {
            content.start += 1;
            content.end -= 1;
        }
        self.push_inline(
            Inline::Code {
                text: t.to_string(),
                content_span: content,
            },
            range,
        );
    }

    fn push_text(&mut self, text: String, range: Range<usize>) {
        // Merge into the previous text node when the source ranges touch:
        // pulldown splits runs at entities ("H &amp; T" → three events) and
        // the merged node's text is the decoded run over the whole span.
        if let Some(frame) = self.stack.last_mut() {
            if let Some(inlines) = frame.inlines_mut() {
                if let Some(last) = inlines.last_mut() {
                    if last.span.end == range.start {
                        if let Inline::Text { text: prev, .. } = &mut last.kind {
                            prev.push_str(&text);
                            last.span.end = range.end;
                            return;
                        }
                    }
                }
            }
        }
        self.push_inline(Inline::Text { text }, range);
    }

    fn push_inline(&mut self, kind: Inline, range: Range<usize>) {
        let node = Node { kind, span: range };
        self.push_inline_node(node);
    }

    fn push_inline_node(&mut self, node: Node<Inline>) {
        if let Some(frame) = self.stack.last_mut() {
            frame.cover(&node.span);
            if let Some(inlines) = frame.inlines_mut() {
                inlines.push(node);
                return;
            }
        }
        // An inline outside any container: keep it as a bare paragraph so
        // nothing silently disappears.
        let span = node.span.clone();
        self.push_block(Node {
            kind: Block::Paragraph(vec![node]),
            span,
        });
    }

    fn push_styled(&mut self, inline: Inline, range: Range<usize>) {
        self.stack.push(Frame::Styled {
            inline,
            children: Vec::new(),
            span: range,
        });
    }

    /// Hand a finished block to its parent frame (or the document top).
    /// A `Paragraph` landing directly on an Item or List marks the list
    /// loose; nested items propagate their own flag on the way out.
    fn push_block(&mut self, node: Node<Block>) {
        if let Some(frame) = self.stack.last_mut() {
            frame.cover(&node.span);
            match frame {
                Frame::Item {
                    saw_paragraph, ..
                }
                | Frame::List {
                    saw_paragraph, ..
                } => {
                    if matches!(node.kind, Block::Paragraph(_)) {
                        *saw_paragraph = true;
                    }
                }
                _ => {}
            }
            if let Some(blocks) = frame.blocks_mut() {
                blocks.push(node);
                return;
            }
        }
        self.top.push(node);
    }

    /// Push an `Item` block; a `List` parent absorbs the item's
    /// saw-paragraph flag (the item may itself be loose while the list is
    /// not — each list judges its own direct items).
    fn push_item(&mut self, node: Node<Block>, saw_paragraph: bool) {
        if let Some(Frame::List {
            saw_paragraph: list_saw,
            items,
            ..
        }) = self.stack.last_mut()
        {
            *list_saw |= saw_paragraph;
            items.push(node);
            return;
        }
        self.push_block(node);
    }

    /// The marker byte at the first item's start decides an unordered
    /// list's bullet; `-` when it is not one of `-`, `*`, `+`.
    fn unordered_marker(&self, items: &[Node<Block>]) -> char {
        items
            .first()
            .and_then(|item| self.text.as_bytes().get(item.span.start))
            .map(|&b| match b {
                b'-' | b'*' | b'+' => b as char,
                _ => '-',
            })
            .unwrap_or('-')
    }

    /// Locate `dest_url` inside the link/image span, after the `](` that
    /// closes the label (an optional `<` may wrap it). Reference-style
    /// links keep the URL out of the source: empty span at the end.
    fn find_dest_span(&self, span: &Range<usize>, dest_url: &str) -> Range<usize> {
        let slice = &self.text[span.start..span.end];
        let Some(paren) = slice.find("](") else {
            return span.end..span.end;
        };
        let after = &slice[paren + 2..];
        let ws = after.len() - after.trim_start().len();
        let angle = usize::from(after.trim_start().starts_with('<'));
        let base = span.start + paren + 2 + ws + angle;
        if base + dest_url.len() <= span.end
            && self.text.is_char_boundary(base)
            && self.text[base..span.end].starts_with(dest_url)
        {
            return base..base + dest_url.len();
        }
        span.end..span.end
    }

    /// Cut trailing CR/LF bytes so a block's span is its visible source
    /// text (pulldown includes the closing break, and blank lines after a
    /// container ride along on its range).
    fn trim_breaks(&self, mut span: Range<usize>) -> Range<usize> {
        let bytes = self.text.as_bytes();
        while span.end > span.start
            && matches!(bytes.get(span.end - 1), Some(b'\n') | Some(b'\r'))
        {
            span.end -= 1;
        }
        span
    }
}

fn map_alignment(a: pulldown_cmark::Alignment) -> Alignment {
    match a {
        pulldown_cmark::Alignment::None => Alignment::None,
        pulldown_cmark::Alignment::Left => Alignment::Left,
        pulldown_cmark::Alignment::Center => Alignment::Center,
        pulldown_cmark::Alignment::Right => Alignment::Right,
    }
}

fn heading_level(level: HeadingLevel) -> u8 {
    match level {
        HeadingLevel::H1 => 1,
        HeadingLevel::H2 => 2,
        HeadingLevel::H3 => 3,
        HeadingLevel::H4 => 4,
        HeadingLevel::H5 => 5,
        HeadingLevel::H6 => 6,
    }
}
