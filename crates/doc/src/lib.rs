//! `rmark-doc` — the source of truth (`Source`) and its derived read-only
//! block/inline tree, with source spans and coordinate systems (spec §5.3).

mod anchor;
mod block;
mod document;
mod inline;
mod node;
mod prefix;
mod source;
mod visible;

pub use anchor::slugify;
pub use block::{Alignment, Block, ListMarker, MetadataKind, TableCell};
pub use document::{CellRef, Document, HeadingRef, ListContext};
pub use inline::Inline;
pub use node::Node;
pub use prefix::{
    adjacent_list_marker, dominant_eol, line_prefix, marker_width, LinePrefix, MarkerText,
};
pub use source::{LineEnding, Source};
pub use visible::{plain_text, visible_ranges};

#[cfg(test)]
#[path = "source_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "document_tests.rs"]
mod document_tests;

#[cfg(test)]
#[path = "visible_tests.rs"]
mod visible_tests;

#[cfg(test)]
#[path = "anchor_tests.rs"]
mod anchor_tests;

#[cfg(test)]
#[path = "prefix_tests.rs"]
mod prefix_tests;
