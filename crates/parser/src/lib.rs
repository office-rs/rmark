//! `rmark-parser` — pulldown-cmark → `rmark_doc::Document`; the single parse
//! entry point (spec §5.1 layer 2).

mod builder;
mod frames;
mod options;

use rmark_doc::{Document, Source};

pub use options::ParseOptions;

/// Parse a source into the derived read-only document tree.
pub fn parse(source: Source, opts: &ParseOptions) -> Document {
    builder::build(source, opts)
}

/// Convenience: parse stringly-held text (revision 1).
pub fn parse_str(text: &str, opts: &ParseOptions) -> Document {
    parse(Source::new(text), opts)
}

/// HTML fragment passthrough (pulldown's own writer; no page template, no
/// CSS, no highlighting — spec §5.11).
pub fn to_html(text: &str, opts: &ParseOptions) -> String {
    let mut out = String::new();
    pulldown_cmark::html::push_html(
        &mut out,
        pulldown_cmark::Parser::new_ext(text, opts.pulldown()),
    );
    out
}
