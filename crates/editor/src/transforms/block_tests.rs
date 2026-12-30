//! Unit tests of the block transforms (Plan E task 3, F-2/F-3).
//!
//! Every expectation below is hand-counted against the parser's spans (a
//! temporary probe dump verified each fixture before the assertions were
//! written). The task's controller rulings corrected several brief
//! comments; the affected cases carry a `ruling` note:
//! - list exit, multi-item: "- a\n- b" exiting the second item yields
//!   "- a\n\nb" (blank line inserted BEFORE the exited item, no trailing
//!   newline added);
//! - join_with_previous deletes (P.span.end .. B first-line content_start)
//!   = bytes 4..8 for "para\n\n- item" → "paraitem", caret 4;
//! - table_insert_column exact strings: body rows gain " | " before their
//!   trailing "|", the delimiter row gains " | --- ";
//! - empty-item Enter on "- a\n" caret 4 (zero-byte trailing line) is a
//!   no-op: the line IS the blank line the exit would leave behind;
//! - insert_horizontal_rule appends `eol eol "---" eol eol` after the block;
//! - insert_table appends `eol eol` + header + delimiter + body rows (each
//!   ending eol) after the block, no eol padding on an empty document;
//! - delete_column keeps the fixture's trailing newline the plan comment
//!   dropped: "| b |\n|---|\n| 2 |\n".

use crate::text_edit::{apply_edits, TextEdit};
use crate::transforms::block::{
    indent_item, insert_horizontal_rule, insert_image, insert_table, join_blocks, make_code_block,
    set_heading, split_block, toggle_blockquote, toggle_list, ListKind,
};
use crate::transforms::table::{
    table_delete_column, table_delete_row, table_insert_column, table_insert_row,
};
use crate::transforms::TransformResult;
use rmark_doc::Document;
use rmark_parser::{parse_str, ParseOptions};
use std::ops::Range;

fn doc(text: &str) -> Document {
    parse_str(text, &ParseOptions::default())
}

/// Apply the transform's edits the way the component will, and return the
/// transformed text. This also proves the edits apply cleanly (non-
/// overlapping, char boundaries) in any order.
fn rendered(text: &str, result: &TransformResult) -> String {
    let mut out = text.to_owned();
    apply_edits(&mut out, &result.edits).expect("transform edits must apply cleanly");
    out
}

fn range(from: usize, to: usize) -> Range<usize> {
    from..to
}

/// `TransformResult::edits` may arrive in any order (the contract); sort by
/// range before comparing against an expected vector.
fn sorted_edits(edits: &[TextEdit]) -> Vec<TextEdit> {
    let mut sorted = edits.to_vec();
    sorted.sort_by(|a, b| {
        a.range
            .start
            .cmp(&b.range.start)
            .then(a.range.end.cmp(&b.range.end))
    });
    sorted
}

#[test]
fn heading_paragraph_to_h2_and_back() {
    // "text" (Para 0..4) + H2: insert "## " at the first line's start;
    // the caret keeps its relative position (2 → 5).
    let d = doc("text");
    let r = set_heading(&d, "text", 2, Some(2));
    assert_eq!(rendered("text", &r), "## text");
    assert_eq!(r.caret, 5);
    assert_eq!(r.edits, vec![TextEdit::insert(0, "## ")]);

    // "## text" (Heading 0..7, ATX prefix 0..3) + None: strip the prefix;
    // the caret rides back with it (5 → 2), content bytes unchanged.
    let d2 = doc("## text");
    let r2 = set_heading(&d2, "## text", 5, None);
    assert_eq!(rendered("## text", &r2), "text");
    assert_eq!(r2.caret, 2);
    assert_eq!(r2.edits, vec![TextEdit::delete(0..3)]);
}

#[test]
fn heading_setext_converts_to_atx() {
    // "T\n===\n\nx": setext H1 0..5 (first line 0..1, underline 2..5).
    // Heading(Some(2)) inserts "## " at 0 and deletes the underline line
    // including its leading newline (1..5) → "## T\n\nx"; the caret was on
    // the underline → moves to the new first line's end (4). The "x" bytes
    // stay untouched.
    let text = "T\n===\n\nx";
    let r = set_heading(&doc(text), text, 2, Some(2));
    assert_eq!(rendered(text, &r), "## T\n\nx");
    assert!(r.edits.contains(&TextEdit::insert(0, "## ")));
    assert_eq!(r.caret, 4);
    let out = rendered(text, &r);
    assert!(out.starts_with("## T"));
    assert!(
        out.ends_with("\n\nx"),
        "bytes outside the heading unchanged: {out:?}"
    );
}

#[test]
fn list_paragraph_becomes_item_with_continuation_indent() {
    // "a\nb" (Para 0..3) + Bullet, no adjacent list → default "- "; the
    // second line takes marker_width("- ") = 2 spaces of indent.
    let d = doc("a\nb");
    let r = toggle_list(&d, "a\nb", 1, ListKind::Bullet);
    assert_eq!(rendered("a\nb", &r), "- a\n  b");
    assert_eq!(r.caret, 3);
    assert_eq!(
        r.edits,
        vec![TextEdit::insert(0, "- "), TextEdit::insert(2, "  ")]
    );

    // Adjacent "- " list lends its marker.
    let text = "- x\n\na\nb";
    let r2 = toggle_list(&doc(text), text, 5, ListKind::Bullet);
    assert_eq!(rendered(text, &r2), "- x\n\n- a\n  b");
    assert_eq!(r2.caret, 7);
    let out2 = rendered(text, &r2);
    assert!(
        out2.starts_with("- x\n\n"),
        "bytes outside the paragraph unchanged: {out2:?}"
    );

    // Adjacent "* " list lends its star.
    let text3 = "* x\n\na\nb";
    let r3 = toggle_list(&doc(text3), text3, 5, ListKind::Bullet);
    assert_eq!(rendered(text3, &r3), "* x\n\n* a\n  b");
    assert_eq!(r3.caret, 7);
}

#[test]
fn list_exit_single_item_and_multi_item() {
    // "- a" (single item) + Bullet → plain paragraph: just remove the
    // marker "- " (0..2); caret rides back (2 → 0).
    let d = doc("- a");
    let r = toggle_list(&d, "- a", 2, ListKind::Bullet);
    assert_eq!(rendered("- a", &r), "a");
    assert_eq!(r.caret, 0);
    assert_eq!(r.edits, vec![TextEdit::delete(0..2)]);

    // Ruling: "- a\n- b" exiting the SECOND item (item b = 4..7, marker
    // 4..6, content 6..7) → "- a\n\nb": delete the marker (4..6) and insert
    // "\n" before the "\n" at 3, so the exited item becomes a separate
    // paragraph; NO trailing newline is added. Item a's line keeps its
    // bytes ("- a" prefix unchanged), caret 6 → 5.
    let text = "- a\n- b";
    let r2 = toggle_list(&doc(text), text, 6, ListKind::Bullet);
    assert_eq!(rendered(text, &r2), "- a\n\nb");
    assert_eq!(r2.caret, 5);
    assert_eq!(
        sorted_edits(&r2.edits),
        vec![TextEdit::insert(3, "\n"), TextEdit::delete(4..6)]
    );
    let out2 = rendered(text, &r2);
    assert!(out2.starts_with("- a"), "item a bytes unchanged: {out2:?}");
}

#[test]
fn list_switch_kind_rewrites_marker_only() {
    // Ruling: "- a\n  cont" + Ordered → "1. a\n   cont": the first-line
    // marker "- " (0..2) becomes "1. " (+1 byte) and every continuation
    // line's indent widens by the same delta ("  " → "   ").
    let text = "- a\n  cont";
    let r = toggle_list(&doc(text), text, 2, ListKind::Ordered);
    assert_eq!(rendered(text, &r), "1. a\n   cont");
    assert_eq!(r.caret, 3);
    let out = rendered(text, &r);
    assert!(
        out.ends_with("cont"),
        "continuation content unchanged: {out:?}"
    );

    // Ruling: ordered numbering continues from an adjacent ordered list —
    // "3. x\n\npara" + Ordered numbers the new item "4. " (start 3 + 1
    // item); marker_width("4. ") = 3, so the caret rides 8 → 11.
    let text2 = "3. x\n\npara";
    let r2 = toggle_list(&doc(text2), text2, 8, ListKind::Ordered);
    assert_eq!(rendered(text2, &r2), "3. x\n\n4. para");
    assert_eq!(r2.caret, 11);
    let out2 = rendered(text2, &r2);
    assert!(
        out2.starts_with("3. x\n\n"),
        "adjacent list bytes unchanged: {out2:?}"
    );
}

#[test]
fn task_list_marker() {
    // "todo" (Para 0..4) + Task → "- [ ] todo" (the full 6-byte prefix).
    let d = doc("todo");
    let r = toggle_list(&d, "todo", 0, ListKind::Task);
    assert_eq!(rendered("todo", &r), "- [ ] todo");
    assert_eq!(r.caret, 6);
    assert_eq!(r.edits, vec![TextEdit::insert(0, "- [ ] ")]);
}

#[test]
fn quote_toggles_each_line() {
    // "a\nb" (Para 0..3) → each line gains "> " at its start.
    let d = doc("a\nb");
    let r = toggle_blockquote(&d, "a\nb", 1);
    assert_eq!(rendered("a\nb", &r), "> a\n> b");
    assert_eq!(r.caret, 3);
    assert_eq!(
        r.edits,
        vec![TextEdit::insert(0, "> "), TextEdit::insert(2, "> ")]
    );

    // "> a\n> b" (BlockQuote 0..7) → the outermost "> " is stripped from
    // every line of the quote block.
    let d2 = doc("> a\n> b");
    let r2 = toggle_blockquote(&d2, "> a\n> b", 3);
    assert_eq!(rendered("> a\n> b", &r2), "a\nb");
    assert_eq!(r2.caret, 1);
    assert_eq!(
        r2.edits,
        vec![TextEdit::delete(0..2), TextEdit::delete(4..6)]
    );
}

#[test]
fn code_block_fence_length_and_unwrap() {
    // A paragraph containing a "``" run gets a ``` fence (longest run + 1,
    // at least 3): "\n```\n" before the block, "\n```" after; caret at the
    // block's first content byte (0 + 5).
    let text = "has `` inside";
    let r = make_code_block(&doc(text), text, range(0, 13), None);
    assert_eq!(rendered(text, &r), "\n```\nhas `` inside\n```");
    assert_eq!(r.caret, 5);
    assert_eq!(
        r.edits,
        vec![
            TextEdit::insert(0, "\n```\n"),
            TextEdit::insert(13, "\n```")
        ]
    );

    // A ``` run inside forces a ```` fence.
    let text2 = "has ``` inside";
    let r2 = make_code_block(&doc(text2), text2, range(0, 14), None);
    assert_eq!(rendered(text2, &r2), "\n````\nhas ``` inside\n````");
    assert_eq!(r2.caret, 6);

    // A language rides on the opening fence.
    let text3 = "code";
    let r3 = make_code_block(&doc(text3), text3, range(0, 4), Some("rust"));
    assert_eq!(rendered(text3, &r3), "\n```rust\ncode\n```");
    assert_eq!(r3.caret, 9);

    // Ruling: an existing fenced block unwraps — the fence lines (0..4 and
    // 8..12 of "```\ncode\n```\n") disappear, body "code\n" survives, caret
    // at the body start mapped to 0.
    let text4 = "```\ncode\n```\n";
    let r4 = make_code_block(&doc(text4), text4, range(4, 9), None);
    assert_eq!(rendered(text4, &r4), "code\n");
    assert_eq!(r4.caret, 0);
    assert_eq!(
        r4.edits,
        vec![TextEdit::delete(0..4), TextEdit::delete(8..12)]
    );
}

#[test]
fn code_block_unwrap_empty_body_and_unclosed_fence() {
    // A closed block with an EMPTY body (span 0..7, body 0..0): the two
    // fence lines are adjacent, so the unwrap merges into ONE deletion
    // (0..7) → ""; the caret clamps onto the emptied buffer.
    let text = "```\n```";
    let r = make_code_block(&doc(text), text, range(4, 4), None);
    assert_eq!(rendered(text, &r), "");
    assert_eq!(r.caret, 0);
    assert_eq!(r.edits, vec![TextEdit::delete(0..7)]);

    // An unclosed fence at EOF (span 0..8, body 4..8): there is no closing
    // fence line, so the minimal unwrap deletes just the opening fence
    // (0..4) and the body bytes survive untouched.
    let text2 = "```\ncode";
    let r2 = make_code_block(&doc(text2), text2, range(4, 8), None);
    assert_eq!(rendered(text2, &r2), "code");
    assert_eq!(r2.caret, 0);
    assert_eq!(r2.edits, vec![TextEdit::delete(0..4)]);
}

#[test]
fn hr_and_table_insert_after_block() {
    // Ruling: the rule lands after the block as `eol eol "---" eol eol`
    // ("para" ends without a newline → exact "para\n\n---\n\n"); the caret
    // sits after the "---" line's terminator (10), i.e. on the virtual
    // empty line following it.
    let d = doc("para");
    let r = insert_horizontal_rule(&d, "para", 2);
    assert_eq!(rendered("para", &r), "para\n\n---\n\n");
    assert_eq!(r.caret, 10);
    assert_eq!(r.edits, vec![TextEdit::insert(4, "\n\n---\n\n")]);

    // Ruling: InsertTable{rows 1, cols 2} → exact "para\n\n| a | b |\n| --- | --- |\n|   |   |\n"
    // with the caret on the header's first cell content ('a' at 8).
    let r2 = insert_table(&d, "para", 2, 1, 2);
    assert_eq!(
        rendered("para", &r2),
        "para\n\n| a | b |\n| --- | --- |\n|   |   |\n"
    );
    assert_eq!(r2.caret, 8);
    let out2 = rendered("para", &r2);
    assert!(
        out2.starts_with("para\n\n"),
        "block bytes unchanged: {out2:?}"
    );

    // Ruling: on an EMPTY document the table lands at the caret with no
    // leading or trailing eol padding; the caret sits in the header's
    // first cell ('a' at 2).
    let r3 = insert_table(&doc(""), "", 0, 1, 2);
    assert_eq!(rendered("", &r3), "| a | b |\n| --- | --- |\n|   |   |");
    assert_eq!(r3.caret, 2);
}

#[test]
fn table_insert_column_touches_every_row_including_delimiter() {
    // Ruling: each body/head row gains " | " before its trailing "|", the
    // delimiter row gains " | --- "; no other byte moves. Caret moves into
    // the new cell of the caret's row (insert at 8 → caret 10).
    let text = "| a | b |\n|---|---|\n| 1 | 2 |\n";
    let r = table_insert_column(&doc(text), text, 6);
    assert_eq!(
        rendered(text, &r),
        "| a | b |  |\n|---|--- | --- |\n| 1 | 2 |  |\n"
    );
    assert_eq!(r.caret, 10);
}

#[test]
fn table_delete_row_and_column() {
    // Deleting a body row removes the line with its terminator (20..30);
    // the caret lands on the line that took its place (clamped to 20).
    let text = "| a | b |\n|---|---|\n| 1 | 2 |\n";
    let r = table_delete_row(&doc(text), text, 22);
    assert_eq!(rendered(text, &r), "| a | b |\n|---|---|\n");
    assert_eq!(r.caret, 20);
    assert_eq!(r.edits, vec![TextEdit::delete(20..30)]);

    // The header row cannot be deleted → no-op.
    let r2 = table_delete_row(&doc(text), text, 2);
    assert_eq!(r2.edits, Vec::new());
    assert_eq!(r2.caret, 2);

    // Deleting column 0 removes " a |" / "---|" / " 1 |" from the three
    // rows (k = 0 drops `<cell>|`); the trailing newline the plan comment
    // dropped survives (ruling hand-count). Caret moves to the next
    // surviving cell in the caret's row ('2' maps 26 → 14).
    let r3 = table_delete_column(&doc(text), text, 22);
    assert_eq!(rendered(text, &r3), "| b |\n|---|\n| 2 |\n");
    assert_eq!(r3.caret, 14);
    assert_eq!(
        r3.edits,
        vec![
            TextEdit::delete(1..5),
            TextEdit::delete(11..15),
            TextEdit::delete(21..25)
        ]
    );
}

#[test]
fn indent_outdent_item_lines() {
    // Tab: every line of the item gains marker_width("- ") = 2 spaces at
    // the line start ("- a\n  cont" → "  - a\n    cont"); caret rides +2.
    let text = "- a\n  cont";
    let r = indent_item(&doc(text), text, 2, false);
    assert_eq!(rendered(text, &r), "  - a\n    cont");
    assert_eq!(r.caret, 4);
    assert_eq!(
        r.edits,
        vec![TextEdit::insert(0, "  "), TextEdit::insert(4, "  ")]
    );

    // Shift+Tab undoes it (removes up to marker_width leading whitespace
    // per line) → back to the original bytes, caret rides -2.
    let text2 = "  - a\n    cont";
    let r2 = indent_item(&doc(text2), text2, 4, true);
    assert_eq!(rendered(text2, &r2), "- a\n  cont");
    assert_eq!(r2.caret, 2);
    assert_eq!(
        r2.edits,
        vec![TextEdit::delete(0..2), TextEdit::delete(6..8)]
    );

    // Ruling: depth-0 Shift+Tab with no leading indent removes the marker:
    // "- a\n  cont" → "a\ncont" (marker 0..2 gone, line 2's indent 4..6 gone).
    let r3 = indent_item(&doc(text), text, 2, true);
    assert_eq!(rendered(text, &r3), "a\ncont");
    assert_eq!(r3.caret, 0);
    assert_eq!(
        r3.edits,
        vec![TextEdit::delete(0..2), TextEdit::delete(4..6)]
    );
}

#[test]
fn join_with_previous_strips_prefix_of_second_block() {
    // Ruling: Backspace at the item's first visible offset (8): the list's
    // first-line content_start is 8, the previous paragraph ends at 4, so
    // bytes 4..8 ("\n\n- ") disappear → "paraitem", caret = P.span.end = 4.
    let text = "para\n\n- item";
    let r = join_blocks(&doc(text), text, 8, false);
    assert_eq!(rendered(text, &r), "paraitem");
    assert_eq!(r.caret, 4);
    assert_eq!(r.edits, vec![TextEdit::delete(4..8)]);

    // No previous block → empty edits, caret unchanged.
    let d2 = doc("para");
    let r2 = join_blocks(&d2, "para", 0, false);
    assert_eq!(r2.edits, Vec::new());
    assert_eq!(r2.caret, 0);
}

#[test]
fn join_forward_strips_prefix_of_next_block() {
    // Delete at the paragraph's end (4): the heading's first-line
    // content_start is 9 ("## H" spans 6..10, prefix 6..9), so bytes
    // 4..9 ("\n\n## ") disappear → "paraH", caret = B.span.end = 4.
    let text = "para\n\n## H";
    let r = join_blocks(&doc(text), text, 4, true);
    assert_eq!(rendered(text, &r), "paraH");
    assert_eq!(r.caret, 4);
    assert_eq!(r.edits, vec![TextEdit::delete(4..9)]);

    // No next block → empty edits, caret unchanged.
    let d2 = doc("para");
    let r2 = join_blocks(&d2, "para", 4, true);
    assert_eq!(r2.edits, Vec::new());
    assert_eq!(r2.caret, 4);
}

#[test]
fn split_in_paragraph_soft_and_hard() {
    // "ab" at 1: soft Enter → one eol; hard Enter → two.
    let d = doc("ab");
    let soft = split_block(&d, "ab", 1, true);
    assert_eq!(rendered("ab", &soft), "a\nb");
    assert_eq!(soft.caret, 2);
    assert_eq!(soft.edits, vec![TextEdit::insert(1, "\n")]);

    let hard = split_block(&d, "ab", 1, false);
    assert_eq!(rendered("ab", &hard), "a\n\nb");
    assert_eq!(hard.caret, 3);
    assert_eq!(hard.edits, vec![TextEdit::insert(1, "\n\n")]);
}

#[test]
fn split_in_list_item_continues_marker_and_numbering() {
    // Bullet item, hard Enter at the end → marker continues with the same
    // char ("- a" → "- a\n- ", caret 6).
    let d = doc("- a");
    let r = split_block(&d, "- a", 3, false);
    assert_eq!(rendered("- a", &r), "- a\n- ");
    assert_eq!(r.caret, 6);
    assert_eq!(r.edits, vec![TextEdit::insert(3, "\n- ")]);

    // Soft Enter → eol + continuation indent (marker_width("- ") = 2).
    let soft = split_block(&d, "- a", 3, true);
    assert_eq!(rendered("- a", &soft), "- a\n  ");
    assert_eq!(soft.caret, 6);

    // Ordered numbering continues (+1): "1. a" → "1. a\n2. ", caret 8.
    let d2 = doc("1. a");
    let r2 = split_block(&d2, "1. a", 4, false);
    assert_eq!(rendered("1. a", &r2), "1. a\n2. ");
    assert_eq!(r2.caret, 8);
    assert_eq!(r2.edits, vec![TextEdit::insert(4, "\n2. ")]);

    // Task items spawn a fresh unchecked box: "- [ ] todo" at 10 →
    // "- [ ] todo\n- [ ] ", caret 17.
    let d3 = doc("- [ ] todo");
    let r3 = split_block(&d3, "- [ ] todo", 10, false);
    assert_eq!(rendered("- [ ] todo", &r3), "- [ ] todo\n- [ ] ");
    assert_eq!(r3.caret, 17);

    // Empty item + hard Enter exits the list: the line's prefix ("- ", 0..2)
    // is deleted, the blank line remains, caret at the line start.
    let d4 = doc("- \n");
    let r4 = split_block(&d4, "- \n", 1, false);
    assert_eq!(rendered("- \n", &r4), "\n");
    assert_eq!(r4.caret, 0);
    assert_eq!(r4.edits, vec![TextEdit::delete(0..2)]);

    // Ruling: the zero-byte trailing line of "- a\n" (line_range(1) = 4..4)
    // IS the blank line an exit would leave — Enter there is a no-op and
    // the caret stays at 4.
    let d5 = doc("- a\n");
    let r5 = split_block(&d5, "- a\n", 4, false);
    assert_eq!(r5.edits, Vec::new());
    assert_eq!(r5.caret, 4);
}

#[test]
fn split_in_quote_and_code_block() {
    // Hard Enter in a quote: eol + ">" + eol + "> " ("> a" → "> a\n>\n> ").
    let d = doc("> a");
    let r = split_block(&d, "> a", 3, false);
    assert_eq!(rendered("> a", &r), "> a\n>\n> ");
    assert_eq!(r.caret, 8);
    assert_eq!(r.edits, vec![TextEdit::insert(3, "\n>\n> ")]);

    // Soft Enter keeps the quote on one level: "> a\n> ".
    let soft = split_block(&d, "> a", 3, true);
    assert_eq!(rendered("> a", &soft), "> a\n> ");
    assert_eq!(soft.caret, 6);

    // Inside a fenced code block: a bare eol, no prefix inheritance.
    let text = "```\ncode\n```";
    let r2 = split_block(&doc(text), text, 6, false);
    assert_eq!(rendered(text, &r2), "```\nco\nde\n```");
    assert_eq!(r2.caret, 7);
    assert_eq!(r2.edits, vec![TextEdit::insert(6, "\n")]);
}

#[test]
fn crlf_document_uses_crlf_everywhere() {
    // Soft split inserts the dominant "\r\n".
    let text = "a\r\nb";
    let r = split_block(&doc(text), text, 1, true);
    assert_eq!(rendered(text, &r), "a\r\n\r\nb");
    assert_eq!(r.caret, 3);
    assert_eq!(r.edits, vec![TextEdit::insert(1, "\r\n")]);

    // Horizontal rule after "p\r\nq" (one Para 0..4): "\r\n\r\n---\r\n\r\n"
    // at 4; caret after the "---" line's terminator = 13.
    let text2 = "p\r\nq";
    let r2 = insert_horizontal_rule(&doc(text2), text2, 1);
    assert_eq!(rendered(text2, &r2), "p\r\nq\r\n\r\n---\r\n\r\n");
    assert_eq!(r2.caret, 13);

    // Table insertion after the same block: every inserted eol is CRLF;
    // caret = 4 + 2×2 (eols) + 2 ("| ") = 10, on the header's 'a'.
    let r3 = insert_table(&doc(text2), text2, 1, 1, 2);
    assert_eq!(
        rendered(text2, &r3),
        "p\r\nq\r\n\r\n| a | b |\r\n| --- | --- |\r\n|   |   |\r\n"
    );
    assert_eq!(r3.caret, 10);
}

#[test]
fn table_insert_row_adds_empty_body_row() {
    // Insert after the caret's row (before its terminator): "|   |   |"
    // shaped to the table's column count; caret inside the new first cell.
    let text = "| a | b |\n|---|---|\n| 1 | 2 |\n";
    let r = table_insert_row(&doc(text), text, 22);
    assert_eq!(
        rendered(text, &r),
        "| a | b |\n|---|---|\n| 1 | 2 |\n|   |   |\n"
    );
    assert_eq!(r.caret, 32);
    assert_eq!(r.edits, vec![TextEdit::insert(29, "\n|   |   |")]);
}

#[test]
fn table_insert_row_on_structural_rows_targets_body_top() {
    // A caret on the HEADER row (or the delimiter row) must not insert
    // between header and delimiter — that breaks GFM adjacency and the
    // reparse mangles the document. Pinned semantics (review fix): the
    // structural rows target the TOP OF THE BODY — the new row lands
    // right after the delimiter line (delimiter line 10..19, insert at
    // 19, caret 22), for both carets.
    let text = "| a | b |\n|---|---|\n| 1 | 2 |\n";

    // Header cell " a " (1..4), caret 2.
    let r = table_insert_row(&doc(text), text, 2);
    assert_eq!(
        rendered(text, &r),
        "| a | b |\n|---|---|\n|   |   |\n| 1 | 2 |\n"
    );
    assert_eq!(r.caret, 22);
    assert_eq!(r.edits, vec![TextEdit::insert(19, "\n|   |   |")]);

    // Delimiter cell "---" (11..14), caret 12: same target.
    let r2 = table_insert_row(&doc(text), text, 12);
    assert_eq!(
        rendered(text, &r2),
        "| a | b |\n|---|---|\n|   |   |\n| 1 | 2 |\n"
    );
    assert_eq!(r2.caret, 22);
    assert_eq!(r2.edits, vec![TextEdit::insert(19, "\n|   |   |")]);
}

#[test]
fn insert_image_inserts_at_caret() {
    // "![alt](url)" at the caret ("![pic](x.png)" is 13 bytes); the caret
    // lands after the closing paren.
    let d = doc("ab");
    let r = insert_image(&d, "ab", 1, "x.png", "pic");
    assert_eq!(rendered("ab", &r), "a![pic](x.png)b");
    assert_eq!(r.caret, 14);
    assert_eq!(r.edits, vec![TextEdit::insert(1, "![pic](x.png)")]);
}
