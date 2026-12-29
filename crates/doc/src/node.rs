//! The generic tree node: a payload plus the source byte span it came from.
//! Spans include markers (`*text*` covers the asterisks) — the tree always
//! answers "which bytes am I" (spec §5.2 invariant).

use std::ops::Range;

/// One node of the derived read-only tree.
#[derive(Debug, Clone, PartialEq)]
pub struct Node<T> {
    pub kind: T,
    pub span: Range<usize>,
}
