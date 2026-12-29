//! Tree invariants over the whole corpus (and a big synthetic document):
//! spans nest, siblings stay ordered and disjoint, offsets stay in bounds,
//! headings slug uniquely, and visible ranges stay sorted.

use rmark_doc::{Block, Inline, Node};
use rmark_parser::{parse_str, ParseOptions};

const CORPUS: &[&str] = &[
    "paragraphs.md",
    "lists.md",
    "tables.md",
    "code.md",
    "links.md",
    "cjk.md",
    "footnotes.md",
    "edge-cases.md",
];

fn corpus_text(name: &str) -> String {
    let path = format!("{}/tests/corpus/{name}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {path}: {e}"))
}

struct Ctx {
    len: usize,
    problems: Vec<String>,
}

impl Ctx {
    fn fail(&mut self, what: &str, span: &std::ops::Range<usize>) {
        self.problems.push(format!(
            "{what}: span {}..{} (len {})",
            span.start, span.end, self.len
        ));
    }

    fn check_span(&mut self, span: &std::ops::Range<usize>) {
        if span.start > span.end || span.end > self.len {
            self.fail("span out of bounds", span);
        }
    }

    fn check_blocks(&mut self, blocks: &[Node<Block>], parent: &std::ops::Range<usize>) {
        let mut prev_end = parent.start;
        for node in blocks {
            self.check_span(&node.span);
            if node.span.start < parent.start || node.span.end > parent.end {
                self.fail("child span escapes parent", &node.span);
            }
            if node.span.start < prev_end {
                self.fail("sibling starts before previous sibling ends", &node.span);
            }
            prev_end = node.span.end;
            self.check_block(node);
        }
    }

    fn check_block(&mut self, node: &Node<Block>) {
        match &node.kind {
            Block::Paragraph(inlines) | Block::Heading { inlines, .. } => {
                self.check_inlines(inlines, &node.span);
            }
            Block::CodeBlock { body, .. } => {
                self.check_span(body);
                if body.start < node.span.start || body.end > node.span.end {
                    self.fail("code body escapes block", body);
                }
            }
            Block::List { items, .. } | Block::BlockQuote(items) => {
                self.check_blocks(items, &node.span);
            }
            Block::Item(blocks) | Block::FootnoteDef { blocks, .. } => {
                self.check_blocks(blocks, &node.span);
            }
            Block::Table { head, body, .. } => {
                for cell in head {
                    self.check_cell(cell, &node.span);
                }
                for row in body {
                    let mut prev_end = node.span.start;
                    for cell in row {
                        self.check_span(&cell.span);
                        if cell.span.start < prev_end {
                            self.fail("table cell overlaps previous cell", &cell.span);
                        }
                        prev_end = cell.span.end;
                        self.check_cell(cell, &node.span);
                    }
                }
            }
            Block::ThematicBreak | Block::HtmlBlock | Block::Frontmatter { .. } => {}
        }
    }

    fn check_cell(&mut self, cell: &Node<rmark_doc::TableCell>, table: &std::ops::Range<usize>) {
        self.check_span(&cell.span);
        if cell.span.end > table.end {
            self.fail("cell escapes table", &cell.span);
        }
        self.check_inlines(&cell.kind.inlines, &cell.span);
    }

    fn check_inlines(&mut self, inlines: &[Node<Inline>], parent: &std::ops::Range<usize>) {
        let mut prev_end = parent.start;
        for node in inlines {
            self.check_span(&node.span);
            if node.span.start < parent.start || node.span.end > parent.end {
                self.fail("inline escapes parent", &node.span);
            }
            if node.span.start < prev_end {
                self.fail("inline out of order / overlapping", &node.span);
            }
            prev_end = node.span.end;
            match &node.kind {
                Inline::Text { .. } => {
                    if node.span.is_empty() {
                        self.fail("empty Text span", &node.span);
                    }
                }
                Inline::Code { content_span, .. } => {
                    if content_span.start < node.span.start
                        || content_span.end > node.span.end
                    {
                        self.fail("code content escapes code span", &node.span);
                    }
                }
                Inline::Emphasis(children)
                | Inline::Strong(children)
                | Inline::Strikethrough(children)
                | Inline::Link { children, .. }
                | Inline::Image { alt: children, .. } => {
                    self.check_inlines(children, &node.span);
                }
                Inline::SoftBreak
                | Inline::HardBreak
                | Inline::TaskListMarker(_)
                | Inline::FootnoteRef { .. }
                | Inline::HtmlInline { .. } => {}
            }
        }
    }
}

fn check_document(text: &str, label: &str) {
    let doc = parse_str(text, &ParseOptions::default());
    let mut ctx = Ctx {
        len: doc.text().len(),
        problems: Vec::new(),
    };
    let mut ids = std::collections::HashSet::new();
    for node in doc.blocks() {
        ctx.check_span(&node.span);
        ctx.check_block(node);
        if let Block::Heading { id, .. } = &node.kind {
            if !ids.insert(id.clone()) {
                ctx.problems.push(format!("duplicate heading id {id}"));
            }
        }
        if doc.block_at(node.span.start).is_none() {
            ctx.problems
                .push(format!("block_at({}) is None", node.span.start));
        }
    }
    // Visible ranges: sorted and disjoint everywhere they are produced.
    let mut ranges = Vec::new();
    for node in doc.blocks() {
        collect_inlines_block(node, &mut ranges);
    }
    for window in ranges.windows(2) {
        if window[0].start > window[0].end || window[1].start < window[0].end {
            ctx.problems.push(format!(
                "visible ranges not sorted/disjoint: {:?} then {:?}",
                window[0], window[1]
            ));
        }
    }
    assert!(
        ctx.problems.is_empty(),
        "{label} broke invariants:\n{}",
        ctx.problems.join("\n")
    );
}

fn collect_inlines_block(node: &Node<Block>, out: &mut Vec<std::ops::Range<usize>>) {
    match &node.kind {
        Block::Paragraph(inlines) | Block::Heading { inlines, .. } => {
            rmark_doc::visible_ranges(inlines, out);
        }
        Block::List { items, .. } | Block::BlockQuote(items) | Block::Item(items) => {
            for item in items {
                collect_inlines_block(item, out);
            }
        }
        Block::FootnoteDef { blocks, .. } => {
            for b in blocks {
                collect_inlines_block(b, out);
            }
        }
        Block::Table { head, body, .. } => {
            for cell in head.iter().chain(body.iter().flatten()) {
                rmark_doc::visible_ranges(&cell.kind.inlines, out);
            }
        }
        _ => {}
    }
}

#[test]
fn spans_are_nested_ordered_and_in_bounds() {
    for name in CORPUS {
        let text = corpus_text(name);
        check_document(&text, name);
    }
    let stress = rmark_corpus::stress(7, 200_000);
    check_document(&stress, "stress(7, 200_000)");
}

#[test]
fn visible_ranges_are_sorted_and_disjoint() {
    // Covered document-wide in check_document; this pins a simple paragraph
    // directly so the collector itself cannot rot silently.
    let doc = parse_str("`a` **b** c\n", &ParseOptions::default());
    let Block::Paragraph(inlines) = &doc.blocks()[0].kind else {
        panic!("paragraph");
    };
    let mut ranges = Vec::new();
    rmark_doc::visible_ranges(inlines, &mut ranges);
    // `a` code content, the space before **, the b, then " c".
    assert_eq!(ranges, vec![1..2, 3..4, 6..7, 9..11]);
}
