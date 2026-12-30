//! Inline/selection transforms (Plan E task 2): bold/italic/strikethrough
//! toggling, code spans, and link wrapping as pure functions over
//! `(doc, text, selection)`.

pub mod inline;
pub mod result;

pub use inline::{delimiter_for, toggle_code_span, toggle_inline, wrap_link, InlineKind};
pub use result::TransformResult;

#[cfg(test)]
#[path = "inline_tests.rs"]
mod inline_tests;
