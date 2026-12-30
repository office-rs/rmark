//! Selection text extraction (spec §5.10): rendered mode copies visible
//! text (markers stripped, entities decoded); source mode copies raw
//! bytes.

use rmark_doc::{Document, Inline, Node};
use rmark_layout::Mode;
use std::ops::Range;

/// The copied text of a selection in the given mode. LivePreview copies
/// raw source like Source mode: the selection usually sits in the focus
/// block, which displays its source lines (Task 7 may revisit).
pub fn selected_text(doc: &Document, selection: &Range<usize>, mode: Mode) -> String {
    match mode {
        Mode::Source | Mode::LivePreview => doc.text()[selection.clone()].to_string(),
        Mode::Rendered => rendered_text(doc, selection),
    }
}

/// The raw source slice of a selection.
pub fn selected_source<'a>(doc: &'a Document, selection: &Range<usize>) -> &'a str {
    &doc.text()[selection.clone()]
}

/// Visible text of the blocks the selection intersects, block texts joined
/// by blank lines.
fn rendered_text(doc: &Document, selection: &Range<usize>) -> String {
    let mut parts: Vec<String> = Vec::new();
    for block in doc.blocks() {
        if block.span.end <= selection.start || block.span.start >= selection.end {
            continue;
        }
        if let rmark_doc::Block::Paragraph(inlines) = &block.kind {
            let text = inlines_text(inlines, selection, doc);
            if !text.is_empty() {
                parts.push(text);
            }
        }
    }
    parts.join("\n\n")
}

/// One paragraph's visible text within the selection window.
fn inlines_text(inlines: &[Node<Inline>], selection: &Range<usize>, doc: &Document) -> String {
    let mut out = String::new();
    for node in inlines {
        let overlap = node.span.start.max(selection.start)..node.span.end.min(selection.end);
        if overlap.start >= overlap.end {
            continue;
        }
        match &node.kind {
            Inline::Text { text } => {
                // A 1:1 text slices proportionally to the source window; a
                // decoded text (entities) that is partially included comes
                // whole (spec §5.10's proportional rule).
                if *text == doc.text()[node.span.clone()] {
                    // 1:1 text: the source window maps straight through.
                    let into_start = (overlap.start - node.span.start).min(text.len());
                    let into_end = (overlap.end - node.span.start).min(text.len());
                    if into_start < into_end {
                        out.push_str(&text[into_start..into_end]);
                    }
                } else {
                    out.push_str(text);
                }
            }
            Inline::Code { text, .. } => out.push_str(text),
            Inline::SoftBreak => out.push(' '),
            Inline::HardBreak => out.push('\n'),
            Inline::Emphasis(children)
            | Inline::Strong(children)
            | Inline::Strikethrough(children)
            | Inline::Link { children, .. } => {
                out.push_str(&inlines_text(children, selection, doc));
            }
            Inline::Image { alt, .. } => out.push_str(&inlines_text(alt, selection, doc)),
            Inline::TaskListMarker(_) | Inline::FootnoteRef { .. } | Inline::HtmlInline { .. } => {}
        }
    }
    out
}
