//! The transform outcome: edits plus the post-application selection.

use crate::text_edit::TextEdit;

/// What a transform produces: the edits to apply (expressible in any
/// order, non-overlapping) and the selection against the TRANSFORMED text.
/// `anchor == None` means a collapsed caret at `caret`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransformResult {
    pub edits: Vec<TextEdit>,
    pub caret: usize,
    pub anchor: Option<usize>,
}

impl TransformResult {
    /// A no-op transform that only moves the caret.
    pub fn none_at(caret: usize) -> Self {
        Self {
            edits: Vec::new(),
            caret,
            anchor: None,
        }
    }

    /// A collapsed caret with edits.
    pub fn caret_at(edits: Vec<TextEdit>, caret: usize) -> Self {
        Self {
            edits,
            caret,
            anchor: None,
        }
    }

    /// An anchored selection with edits.
    pub fn anchored(edits: Vec<TextEdit>, caret: usize, anchor: usize) -> Self {
        Self {
            edits,
            caret,
            anchor: Some(anchor),
        }
    }
}
