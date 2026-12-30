//! Inline/selection transforms (Plan E task 2): bold/italic/strikethrough
//! toggling, code spans, and link wrapping as pure functions over
//! `(doc, text, selection)`, plus the block-level transforms (Plan E
//! task 3): heading/list/task/quote/code/table operations, indent, and
//! join/split with prefix inheritance.

pub mod block;
mod block_util;
pub mod inline;
pub mod result;
mod table;

pub use block::{
    indent_item, insert_horizontal_rule, insert_image, insert_table, join_blocks, make_code_block,
    set_heading, split_block, toggle_blockquote, toggle_list, ListKind,
};
pub use inline::{delimiter_for, toggle_code_span, toggle_inline, wrap_link, InlineKind};
pub use result::TransformResult;
pub use table::{table_delete_column, table_delete_row, table_insert_column, table_insert_row};

#[cfg(test)]
#[path = "inline_tests.rs"]
mod inline_tests;

#[cfg(test)]
#[path = "block_tests.rs"]
mod block_tests;
