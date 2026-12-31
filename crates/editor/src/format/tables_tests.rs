//! `format::tables` tests (Plan F task 2, G-3): GFM table realignment that
//! keeps every cell's bytes and the table's semantics. The component-side
//! golden-fixture test pins the rendering equality (digest before/after)
//! end to end; these tests pin the exact source strings.

use super::{format_table, str_width};
use crate::{apply_edits, TextEdit};
use rmark_doc::{Alignment, Block, Document, Node, Source};
use std::ops::Range;

fn doc_of(text: &str) -> Document {
    rmark_parser::parse(Source::new(text.to_string()), &Default::default())
}

/// The first table in the tree (top level or nested), with its span and
/// alignments.
fn table_of(doc: &Document) -> (Range<usize>, Vec<Alignment>) {
    fn find(blocks: &[Node<Block>]) -> Option<(Range<usize>, Vec<Alignment>)> {
        for block in blocks {
            match &block.kind {
                Block::Table { alignments, .. } => {
                    return Some((block.span.clone(), alignments.clone()));
                }
                Block::List { items, .. } | Block::BlockQuote(items) | Block::Item(items) => {
                    if let Some(found) = find(items) {
                        return Some(found);
                    }
                }
                Block::FootnoteDef { blocks, .. } => {
                    if let Some(found) = find(blocks) {
                        return Some(found);
                    }
                }
                _ => {}
            }
        }
        None
    }
    find(doc.blocks()).expect("fixture has no table")
}

fn applied(text: &str, edits: &[TextEdit]) -> String {
    let mut out = text.to_string();
    apply_edits(&mut out, edits).expect("format edits apply");
    out
}

/// The plan's G-3 example (made internally consistent per the task
/// ruling): column 2's width is driven by the center separator's canonical
/// `:--:` core (4), column 1's by `ccc` and the `---` core (3). Cells are
/// right-padded; alignment marks live on the separator row only.
#[test]
fn aligns_cells_pads_to_column_width_and_keeps_alignment_marks() {
    let text = "|a|bb|\n|-|:-:|\n|ccc|d|";
    let doc = doc_of(text);
    let (span, alignments) = table_of(&doc);
    let edits = format_table(&doc, text, span, &alignments);
    assert_eq!(
        applied(text, &edits),
        "| a   | bb   |\n| --- | :--: |\n| ccc | d    |"
    );
}

/// CJK chars count double toward a column's width; the left-aligned
/// separator is dash-padded to the same width.
#[test]
fn cjk_counts_double_width() {
    let text = "|中文|ab|\n|:-|---|\n|x|y|";
    let doc = doc_of(text);
    let (span, alignments) = table_of(&doc);
    let edits = format_table(&doc, text, span, &alignments);
    assert_eq!(
        applied(text, &edits),
        "| 中文 | ab  |\n| :--- | --- |\n| x    | y   |"
    );
}

/// The East-Asian width table's own units (task ruling): CJK ideographs
/// and common fullwidth punctuation count 2, ASCII and Latin-1 count 1,
/// halfwidth katakana counts 1. Combining marks are counted by the same
/// range table only — they count 1 (the documented boundary; not 0).
#[test]
fn east_asian_width_table_units() {
    assert_eq!(super::char_width('中'), 2);
    assert_eq!(super::char_width('文'), 2);
    assert_eq!(super::char_width('a'), 1);
    assert_eq!(super::char_width('é'), 1);
    assert_eq!(super::char_width('，'), 2, "fullwidth comma");
    assert_eq!(super::char_width('。'), 2, "ideographic full stop");
    assert_eq!(super::char_width('ア'), 2, "katakana");
    assert_eq!(super::char_width('한'), 2, "hangul syllable");
    assert_eq!(super::char_width('ｱ'), 1, "halfwidth katakana");
    assert_eq!(
        super::char_width('\u{0301}'),
        1,
        "combining mark: range table only"
    );
    assert_eq!(str_width("中a"), 3);
    assert_eq!(str_width("，。"), 4);
}

/// A row with fewer cells gains empty cells at the end; a row with more
/// keeps its extra cell as a trailing column (no character is dropped).
#[test]
fn ragged_rows_keep_extra_cells_and_fill_missing() {
    let text = "|aa|bb|\n|---|---|\n|c|\n|d|e|f|";
    let doc = doc_of(text);
    let (span, alignments) = table_of(&doc);
    let edits = format_table(&doc, text, span, &alignments);
    assert_eq!(
        applied(text, &edits),
        "| aa  | bb  |\n| --- | --- |\n| c   |     |\n| d   | e   | f   |"
    );

    // A missing trailing pipe is added while filling the missing cell.
    let text = "|aa|bb|\n|---|---|\n|c";
    let doc = doc_of(text);
    let (span, alignments) = table_of(&doc);
    let edits = format_table(&doc, text, span, &alignments);
    assert_eq!(
        applied(text, &edits),
        "| aa  | bb  |\n| --- | --- |\n| c   |     |"
    );
}

/// `\|` inside a cell is cell content, not a separator: the cell keeps its
/// escape bytes and the table stays two columns.
#[test]
fn escaped_pipe_is_not_a_separator() {
    let text = "|a\\|b|c|\n|---|---|\n|1|2|";
    let doc = doc_of(text);
    let (span, alignments) = table_of(&doc);
    let edits = format_table(&doc, text, span, &alignments);
    assert_eq!(
        applied(text, &edits),
        "| a\\|b | c   |\n| ---- | --- |\n| 1    | 2   |"
    );
}

/// A table already in canonical shape produces no edits at all.
#[test]
fn already_formatted_table_yields_no_edits() {
    let text = "| a   | bb   |\n| --- | :--: |\n| ccc | d    |";
    let doc = doc_of(text);
    let (span, alignments) = table_of(&doc);
    assert!(format_table(&doc, text, span, &alignments).is_empty());
}

/// A blockquoted table keeps its `> ` prefixes byte for byte; only the row
/// structure between the prefixes is normalized.
#[test]
fn quote_prefix_survives() {
    let text = "> |a|b|\n> |-|-|\n> |1|2|";
    let doc = doc_of(text);
    let (span, alignments) = table_of(&doc);
    let edits = format_table(&doc, text, span, &alignments);
    assert_eq!(
        applied(text, &edits),
        "> | a   | b   |\n> | --- | --- |\n> | 1   | 2   |"
    );
}
