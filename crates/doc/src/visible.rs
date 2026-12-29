//! What the reader sees: plain text projection and the visible source
//! ranges (cursor stops / selection coverage — spec §5.3).

use crate::inline::Inline;
use crate::node::Node;
use std::ops::Range;

/// The readable text of an inline run: `Text`/`Code` contribute their text,
/// `SoftBreak` a space, `HardBreak` a newline, `Image` its alt text; markers
/// (`*`, backticks, URLs, HTML) contribute nothing.
pub fn plain_text(inlines: &[Node<Inline>]) -> String {
    let mut out = String::new();
    push_plain_text(inlines, &mut out);
    out
}

fn push_plain_text(inlines: &[Node<Inline>], out: &mut String) {
    for node in inlines {
        match &node.kind {
            Inline::Text { text } => out.push_str(text),
            Inline::Code { text, .. } => out.push_str(text),
            Inline::Emphasis(children)
            | Inline::Strong(children)
            | Inline::Strikethrough(children) => push_plain_text(children, out),
            Inline::Link { children, .. } => push_plain_text(children, out),
            Inline::Image { alt, .. } => push_plain_text(alt, out),
            Inline::SoftBreak => out.push(' '),
            Inline::HardBreak => out.push('\n'),
            Inline::TaskListMarker(_) | Inline::FootnoteRef { .. } | Inline::HtmlInline { .. } => {}
        }
    }
}

/// Push the source ranges a reader can see, sorted, adjacent ranges merged.
/// Only the ranges produced by this call are merged — anything already in
/// `out` is left alone.
///
/// Visible: whole `Text` spans (an entity cluster like `&amp;` is visible
/// as a unit), `Code` content, and the recursive children of emphasis /
/// strong / strikethrough / link. Invisible: images, footnote refs, task
/// markers, inline HTML, soft and hard breaks.
pub fn visible_ranges(inlines: &[Node<Inline>], out: &mut Vec<Range<usize>>) {
    let start = out.len();
    push_visible(inlines, out);
    let mut added: Vec<Range<usize>> = out.drain(start..).collect();
    added.sort_by_key(|range| range.start);
    let mut merged: Vec<Range<usize>> = Vec::with_capacity(added.len());
    for range in added {
        match merged.last_mut() {
            Some(last) if last.end == range.start => last.end = range.end,
            _ => merged.push(range),
        }
    }
    out.extend(merged);
}

fn push_visible(inlines: &[Node<Inline>], out: &mut Vec<Range<usize>>) {
    for node in inlines {
        match &node.kind {
            Inline::Text { .. } => out.push(node.span.clone()),
            Inline::Code { content_span, .. } => out.push(content_span.clone()),
            Inline::Emphasis(children)
            | Inline::Strong(children)
            | Inline::Strikethrough(children) => push_visible(children, out),
            Inline::Link { children, .. } => push_visible(children, out),
            Inline::Image { .. }
            | Inline::SoftBreak
            | Inline::HardBreak
            | Inline::TaskListMarker(_)
            | Inline::FootnoteRef { .. }
            | Inline::HtmlInline { .. } => {}
        }
    }
}
