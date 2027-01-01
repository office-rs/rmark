//! `rmark-layout` — continuous flow layout over `office_rs_fonts::shape_line`
//! plus a minimal first-fit breaker; block layout, source-mapped geometry,
//! and the golden digest (spec §5.4).

// The golden suite's shared helpers (tests/golden/support/mod.rs) address
// this crate by name; unit tests mounting them must be able to as well.
#[cfg(test)]
extern crate self as rmark_layout;

pub mod block;
pub mod break_lines;
pub mod digest;
pub mod document;
pub mod fonts;
pub mod geometry;
pub mod inline;
pub mod place;
pub mod list;
pub mod code_block;
pub mod image;
pub mod footnote;
pub mod source_mode;
pub mod table;
pub mod progressive;
pub mod paginate;
pub mod text_block;
pub mod types;

pub use fonts::{FontStack, LayoutEngine};
pub use inline::{flatten, flatten_source_line, FlatRun, FlatText};
pub use place::{line_metrics, place_line, shape_flat, split_ranges, Cell, PlacedLine, StyledRun};
pub use break_lines::break_lines;
pub use block::{BlockContent, CodeBlockLayout, ImageLayout, LaidBlock, ListLayout, TableLayout};
pub use digest::{layout_digest, layout_digest_visible, Digest};
pub use document::{layout_blocks_full, DocumentLayout};
pub use paginate::{
    paginate, Margins, PageSlice, PageSpec, PaginatedLayout, PaginateWarning, PageSize, SliceItem,
};
pub use text_block::{HitTest, TextBlock};
pub use types::{FontRole, LayoutOptions, LinePlan, Mode, Rect, RunStyle};

#[cfg(test)]
#[path = "fonts_tests.rs"]
mod fonts_tests;

#[cfg(test)]
#[path = "inline_tests.rs"]
mod inline_tests;

#[cfg(test)]
#[path = "break_lines_tests.rs"]
mod break_lines_tests;

#[cfg(test)]
#[path = "place_tests.rs"]
mod place_tests;

#[cfg(test)]
#[path = "text_block_tests.rs"]
mod text_block_tests;

#[cfg(test)]
#[path = "document_tests.rs"]
mod document_tests;

#[cfg(test)]
#[path = "list_tests.rs"]
mod list_tests;

#[cfg(test)]
#[path = "code_block_tests.rs"]
mod code_block_tests;

#[cfg(test)]
#[path = "image_tests.rs"]
mod image_tests;

#[cfg(test)]
#[path = "source_mode_tests.rs"]
mod source_mode_tests;

#[cfg(test)]
#[path = "table_tests.rs"]
mod table_tests;

#[cfg(test)]
#[path = "progressive_tests.rs"]
mod progressive_tests;

#[cfg(test)]
#[path = "paginate_tests.rs"]
mod paginate_tests;

#[cfg(test)]
#[path = "test_support.rs"]
pub(crate) mod test_support;
