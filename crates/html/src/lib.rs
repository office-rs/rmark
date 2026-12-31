//! `rmark-html` — HTML to markdown for pasted rich text (spec appendix
//! G-4). Layer 2, peer of the parser: zero workspace dependencies and no
//! markdown parser — html5ever builds the DOM and this crate walks it
//! into a CommonMark + GFM table subset with a self-written tag table.
//! Output line endings are `\n`; the component normalizes the string it
//! actually inserts to the document's dominant style.

mod convert;
mod escape;

pub use convert::to_markdown;
pub use escape::escape_text;

#[cfg(test)]
#[path = "convert_tests.rs"]
mod convert_tests;

#[cfg(test)]
#[path = "escape_tests.rs"]
mod escape_tests;
