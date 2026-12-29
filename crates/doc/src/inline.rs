//! Inline payloads of the derived tree (spec §5.3). `Text.text` is
//! unescaped and may differ in length from the span (`&amp;` → `&`);

use crate::node::Node;
use std::ops::Range;

/// Inline payloads; nesting goes through `Node<Inline>` so emphasis spans
/// and link URLs all keep source ranges.
#[derive(Debug, Clone, PartialEq)]
pub enum Inline {
    /// Unescaped text; `text.len()` may differ from the span length.
    Text {
        text: String,
    },
    /// Inline code; `content_span` excludes the backticks.
    Code {
        text: String,
        content_span: Range<usize>,
    },
    Emphasis(Vec<Node<Inline>>),
    Strong(Vec<Node<Inline>>),
    Strikethrough(Vec<Node<Inline>>),
    Link {
        dest: String,
        title: Option<String>,
        /// Byte range of the destination URL inside the parens; empty for
        /// reference-style links.
        dest_span: Range<usize>,
        children: Vec<Node<Inline>>,
    },
    Image {
        dest: String,
        title: Option<String>,
        dest_span: Range<usize>,
        alt: Vec<Node<Inline>>,
    },
    SoftBreak,
    HardBreak,
    /// GFM task list checkbox; `true` = checked.
    TaskListMarker(bool),
    FootnoteRef {
        label: String,
        /// 1-based definition number once resolved; `None` while undefined.
        number: Option<usize>,
    },
    HtmlInline {
        text: String,
    },
}
