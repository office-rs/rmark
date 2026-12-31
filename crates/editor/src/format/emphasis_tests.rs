//! `format::emphasis` tests (Plan F task 2, G-3): delimiter bytes only,
//! parse-tree truth — word-internal underscores stay, shared delimiter
//! runs are skipped.

use super::{format_block, format_document, format_emphasis, FormatOptions};
use crate::{apply_edits, TextEdit};
use rmark_doc::{Document, Source};

fn doc_of(text: &str) -> Document {
    rmark_parser::parse(Source::new(text.to_string()), &Default::default())
}

fn applied(text: &str, edits: &[TextEdit]) -> String {
    let mut out = text.to_string();
    apply_edits(&mut out, edits).expect("format edits apply");
    out
}

#[test]
fn double_underscore_to_double_star() {
    let text = "__bold__ stays\n";
    let doc = doc_of(text);
    let edits = format_emphasis(&doc, text, 0..text.len());
    assert_eq!(applied(text, &edits), "**bold** stays\n");
}

/// Only parsed emphasis nodes are rewritten: `snake_case_word` carries no
/// `Emphasis` node, shared delimiter runs (`___`, `***`) are skipped, and
/// emphasis nested inside strong gets its own bytes rewritten.
#[test]
fn single_underscore_to_star_only_for_parsed_emphasis() {
    let text = "_em_ and snake_case_word\n";
    let doc = doc_of(text);
    let edits = format_emphasis(&doc, text, 0..text.len());
    assert_eq!(applied(text, &edits), "*em* and snake_case_word\n");

    let text = "snake_case_word stays\n";
    let doc = doc_of(text);
    assert!(format_emphasis(&doc, text, 0..text.len()).is_empty());

    // `___x___` parses as an Emphasis over a nested Strong (`__x__`): the
    // outer's shared 3-byte runs are skipped, the inner's own `__` runs
    // rewrite — `_**x**_` renders exactly like `___x___` (em + strong).
    // `***y***` is stars inside and out: no edit anywhere.
    let text = "___x___ and ***y*** stay\n";
    let doc = doc_of(text);
    let edits = format_emphasis(&doc, text, 0..text.len());
    assert_eq!(applied(text, &edits), "_**x**_ and ***y*** stay\n");

    let text = "**_in_** tail\n";
    let doc = doc_of(text);
    let edits = format_emphasis(&doc, text, 0..text.len());
    assert_eq!(applied(text, &edits), "***in*** tail\n");
}

/// Regression (fix round 1): quoted and footnote emphasis used to be
/// collected twice — the container recursion emitted each child node's
/// edits, then the parent-span pass collected the same nodes again — and
/// `apply_edits` refused the overlapping duplicates, silently turning the
/// whole pass into a no-op on any quote / footnote with emphasis. Quotes,
/// nested quotes and footnote definitions must APPLY exactly once and
/// produce the normalized text.
#[test]
fn emphasis_in_quotes_and_footnotes_applies_once() {
    let text = "> __bold__ quoted\n";
    let doc = doc_of(text);
    let edits = format_document(&doc, text, FormatOptions::default());
    assert_eq!(applied(text, &edits), "> **bold** quoted\n");

    // Nested quotes: exactly one collection at the outermost container.
    let text = "> > _deep_ nested\n";
    let doc = doc_of(text);
    let edits = format_document(&doc, text, FormatOptions::default());
    assert_eq!(applied(text, &edits), "> > *deep* nested\n");

    // Footnote definitions recurse the same way.
    let text = "[^1]: __def__\n\nbody[^1]\n";
    let doc = doc_of(text);
    let edits = format_document(&doc, text, FormatOptions::default());
    assert_eq!(applied(text, &edits), "[^1]: **def**\n\nbody[^1]\n");

    // format_block with the caret inside the quote applies the same way.
    let text = "> __bold__ quoted\n";
    let doc = doc_of(text);
    let result = format_block(&doc, text, 4, FormatOptions::default());
    assert!(
        !result.edits.is_empty(),
        "the caret's quote block has a target"
    );
    assert_eq!(applied(text, &result.edits), "> **bold** quoted\n");
}
