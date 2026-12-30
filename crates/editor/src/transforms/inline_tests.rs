//! Unit tests of the inline transforms (Plan E task 2, F-2).
//!
//! Every expectation below is hand-counted against the parser's spans. The
//! task's controller rulings corrected several brief comments; the affected
//! cases carry a `ruling` note:
//! - wrap result selection maps the ORIGINAL selection through the inserted
//!   prefix ("hello" 1..4 → caret 6, anchor 3 — not 2..5);
//! - the nested test is two INDEPENDENT cases on the original fixture;
//! - a caret ON a delimiter byte toggles (unwraps) when the requested
//!   kind's node is in `inline_path_at(caret)` — so the marker-selection
//!   case "a **b** c" 3..4 + Bold unwraps rather than wraps;
//! - unwrap result caret/anchor = the node's surviving visible content
//!   range mapped through the applied edits.

use crate::text_edit::{apply_edits, TextEdit};
use crate::transforms::{
    delimiter_for, toggle_code_span, toggle_inline, wrap_link, InlineKind, TransformResult,
};
use rmark_doc::Document;
use rmark_parser::{parse_str, ParseOptions};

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

#[test]
fn bold_wraps_and_unwraps() {
    // "hello" 1..4 → "h**ell**o"; ruling: the selection maps through the
    // inserted prefix — anchor 1+2=3, caret 4+2+2=6 (still the inner text).
    let d = doc("hello");
    let r = toggle_inline(&d, "hello", 1..4, InlineKind::Strong);
    assert_eq!(rendered("hello", &r), "h**ell**o");
    assert_eq!(r.caret, 6);
    assert_eq!(r.anchor, Some(3));
    assert_eq!(
        r.edits,
        vec![TextEdit::insert(1, "**"), TextEdit::insert(4, "**")]
    );

    // Toggle again from the mapped selection 3..6: the Strong (span 1..8,
    // inner text 3..6) is in the path at 3 → unwrap. Deleting the `**`
    // pair maps the content 3..6 back to 1..4.
    let d2 = doc("h**ell**o");
    let r2 = toggle_inline(&d2, "h**ell**o", 3..6, InlineKind::Strong);
    assert_eq!(rendered("h**ell**o", &r2), "hello");
    assert_eq!(r2.caret, 4);
    assert_eq!(r2.anchor, Some(1));
}

#[test]
fn bold_caret_inside_run_unwraps_whole_run() {
    // "a **b** c" caret 4 (on `b`, Strong span 2..7) → "a b c"; the
    // surviving content 4..5 maps to 2..3 after the delimiter deletions.
    let d = doc("a **b** c");
    let r = toggle_inline(&d, "a **b** c", 4..4, InlineKind::Strong);
    assert_eq!(rendered("a **b** c", &r), "a b c");
    assert_eq!(r.caret, 3);
    assert_eq!(r.anchor, Some(2));
    assert_eq!(
        r.edits,
        vec![TextEdit::delete(2..4), TextEdit::delete(5..7)]
    );
}

#[test]
fn bold_nested_emphasis_unwraps_rather_than_triple() {
    // Two independent cases on the original "a ***b*** c" (ruling), never
    // producing a third nesting level. Parsed tree: Emphasis 2..9 contains
    // Strong 3..8; caret 4 sits on the shared opening delimiter run.
    let text = "a ***b*** c";

    // Bold: the inner Strong (3..8) is in the path → unwrap it, deleting
    // 3..5 and 6..8. The surviving Emphasis's visible content (the `b` at
    // 5..6) maps to 3..4 in "a *b* c".
    let bold = toggle_inline(&doc(text), text, 4..4, InlineKind::Strong);
    assert_eq!(rendered(text, &bold), "a *b* c");
    assert_eq!(bold.caret, 4);
    assert_eq!(bold.anchor, Some(3));

    // Emphasis: the outer Emphasis (2..9) is in the path → unwrap it,
    // deleting 2..3 and 8..9. The surviving Strong's visible content (5..6)
    // maps to 4..5 in "a **b** c".
    let emphasis = toggle_inline(&doc(text), text, 4..4, InlineKind::Emphasis);
    assert_eq!(rendered(text, &emphasis), "a **b** c");
    assert_eq!(emphasis.caret, 5);
    assert_eq!(emphasis.anchor, Some(4));
}

#[test]
fn delimiter_follows_existing_style() {
    // The block already has a `__`-delimited Strong → new bold uses `__`.
    // "__x__ hi": selection 6..8 wraps "hi" → "__x__ __hi__", selection
    // 8..10 (the wrapped text).
    let d = doc("__x__ hi");
    let r = toggle_inline(&d, "__x__ hi", 6..8, InlineKind::Strong);
    assert_eq!(rendered("__x__ hi", &r), "__x__ __hi__");
    assert_eq!(r.caret, 10);
    assert_eq!(r.anchor, Some(8));

    // Same for emphasis: existing `*` wins over the `_` default.
    let d2 = doc("*a* b");
    let r2 = toggle_inline(&d2, "*a* b", 4..5, InlineKind::Emphasis);
    assert_eq!(rendered("*a* b", &r2), "*a* *b*");
    assert_eq!(r2.caret, 6);
    assert_eq!(r2.anchor, Some(5));

    // Majority: two `__` Strongs outvote nothing → `__` for the new bold.
    // "__a__ b __c__ d", selection 6..7 ("b") → "__a__ __b__ __c__ d".
    let text3 = "__a__ b __c__ d";
    assert_eq!(delimiter_for(&doc(text3), 5, InlineKind::Strong), "__");
    let r3 = toggle_inline(&doc(text3), text3, 6..7, InlineKind::Strong);
    assert_eq!(rendered(text3, &r3), "__a__ __b__ __c__ d");
    assert_eq!(r3.caret, 9);
    assert_eq!(r3.anchor, Some(8));

    // Defaults with no same-kind node in the block; a single-tilde
    // strikethrough in the block outvotes nothing → `~`.
    assert_eq!(delimiter_for(&doc("plain"), 0, InlineKind::Strong), "**");
    assert_eq!(delimiter_for(&doc("plain"), 0, InlineKind::Emphasis), "*");
    assert_eq!(
        delimiter_for(&doc("x ~y~ z"), 0, InlineKind::Strikethrough),
        "~"
    );
    assert_eq!(
        delimiter_for(&doc("plain"), 0, InlineKind::Strikethrough),
        "~~"
    );
}

#[test]
fn bold_across_two_paragraphs_wraps_each() {
    // "ab\n\ncd" selected 0..6 spans two top-level paragraphs → each
    // paragraph's text wraps separately. Result caret/anchor span the
    // internal text of BOTH wrapped chunks: 2..12 in "**ab**\n\n**cd**".
    let text = "ab\n\ncd";
    let d = doc(text);
    let r = toggle_inline(&d, text, 0..6, InlineKind::Strong);
    assert_eq!(rendered(text, &r), "**ab**\n\n**cd**");
    assert_eq!(r.caret, 12);
    assert_eq!(r.anchor, Some(2));
    // Bytes outside the target blocks — the blank-line separator — are
    // unchanged.
    let out = rendered(text, &r);
    assert_eq!(&out[6..8], "\n\n");
}

#[test]
fn code_span_picks_fence_length_and_pads() {
    // Fence = longest backtick run inside the selection + 1: "a`b" has a
    // 1-backtick run → `` fences, no padding → "``a`b``" with the
    // selection mapped onto the inner text 2..5.
    let d = doc("a`b");
    let r = toggle_code_span(&d, "a`b", 0..3);
    assert_eq!(rendered("a`b", &r), "``a`b``");
    assert_eq!(r.caret, 5);
    assert_eq!(r.anchor, Some(2));

    // Selection starting with a backtick pads BOTH inner sides with a
    // space: "`x" → "`` `x ``"; selection maps to the inner text 3..5.
    let d2 = doc("`x");
    let r2 = toggle_code_span(&d2, "`x", 0..2);
    assert_eq!(rendered("`x", &r2), "`` `x ``");
    assert_eq!(r2.caret, 5);
    assert_eq!(r2.anchor, Some(3));

    // A 2-backtick run inside the selection forces a 3-backtick fence:
    // "a ``b" selected 2..4 → "a ``` `` ```b", selection kept at 6..8.
    let text3 = "a ``b";
    let d3 = doc(text3);
    let r3 = toggle_code_span(&d3, text3, 2..4);
    assert_eq!(rendered(text3, &r3), "a ``` `` ```b");
    assert_eq!(r3.caret, 8);
    assert_eq!(r3.anchor, Some(6));

    // Caret inside an existing Code ("a `b` c", Code span 2..5, content
    // 3..4) → unwrap the backticks; the content maps to 2..3 in "a b c".
    let text4 = "a `b` c";
    let d4 = doc(text4);
    let r4 = toggle_code_span(&d4, text4, 4..4);
    assert_eq!(rendered(text4, &r4), "a b c");
    assert_eq!(r4.caret, 3);
    assert_eq!(r4.anchor, Some(2));

    // A caret ON the opening backtick is still "a Code node at the caret"
    // (the Code leaf's span includes its markers) → unwrap, same result.
    let r5 = toggle_code_span(&d4, text4, 2..2);
    assert_eq!(rendered(text4, &r5), "a b c");
    assert_eq!(r5.caret, 3);
    assert_eq!(r5.anchor, Some(2));

    // Empty selection outside code inserts "``" with the caret between.
    let d6 = doc("word");
    let r6 = toggle_code_span(&d6, "word", 2..2);
    assert_eq!(rendered("word", &r6), "wo``rd");
    assert_eq!(r6.caret, 4);
    assert_eq!(r6.anchor, None);
}

#[test]
fn link_wrap_and_empty_selection() {
    // Non-empty selection → "[sel](url)", selection mapped through the `[`.
    let d = doc("word");
    let r = wrap_link(&d, "word", 0..4, "u", None);
    assert_eq!(rendered("word", &r), "[word](u)");
    assert_eq!(r.caret, 5);
    assert_eq!(r.anchor, Some(1));

    // An optional title lands double-quoted after the URL.
    let r2 = wrap_link(&d, "word", 0..4, "u", Some("t"));
    assert_eq!(rendered("word", &r2), "[word](u \"t\")");
    assert_eq!(r2.caret, 5);
    assert_eq!(r2.anchor, Some(1));

    // Empty selection → "[](url)" with the caret after the `[`.
    let r3 = wrap_link(&d, "word", 2..2, "u", None);
    assert_eq!(rendered("word", &r3), "wo[](u)rd");
    assert_eq!(r3.caret, 3);
    assert_eq!(r3.anchor, None);
}

#[test]
fn selection_on_marker_snaps_to_visible() {
    // The brief's literal case, corrected by ruling 3: selection 3..4 sits
    // on the opening `**`, whose Strong (span 2..7) is in the path at 3 —
    // a caret on a delimiter byte toggles, so this UNWRAPS to "a b c".
    let text = "a **b** c";
    let d = doc(text);
    let r = toggle_inline(&d, text, 3..4, InlineKind::Strong);
    assert_eq!(rendered(text, &r), "a b c");
    assert_eq!(r.caret, 3);
    assert_eq!(r.anchor, Some(2));

    // A selection ENDPOINT on a marker byte of a DIFFERENT kind (no Strong
    // in the path) snaps forward to the nearest visible offset and wraps:
    // "a *b* c" selected 2..4 ("*b", start and end on `*` markers) snaps
    // to 3..5 → "a ***b*** c", selection 5..7 (the wrapped "b*" run).
    // Outside-block bytes ("a " prefix, " c" suffix) are unchanged.
    let text2 = "a *b* c";
    let d2 = doc(text2);
    let r2 = toggle_inline(&d2, text2, 2..4, InlineKind::Strong);
    let out = rendered(text2, &r2);
    assert_eq!(out, "a ***b*** c");
    assert_eq!(&out[..2], "a ");
    assert_eq!(&out[9..], " c");
    assert_eq!(r2.caret, 7);
    assert_eq!(r2.anchor, Some(5));
}

#[test]
fn single_tilde_strike_unwraps_one_byte_per_side() {
    // A parser can produce single-tilde strikethrough ("x ~y~ z":
    // Strikethrough span 2..5, text 3..4). Unwrap deletes the node's OWN
    // one-byte runs, not the canonical `~~`: caret 3 → "x y z" with the
    // surviving content at 2..3.
    let text = "x ~y~ z";
    let d = doc(text);
    let r = toggle_inline(&d, text, 3..3, InlineKind::Strikethrough);
    assert_eq!(rendered(text, &r), "x y z");
    assert_eq!(r.caret, 3);
    assert_eq!(r.anchor, Some(2));
}

#[test]
fn none_at_is_a_noop_with_a_caret() {
    let r = TransformResult::none_at(7);
    assert!(r.edits.is_empty());
    assert_eq!(r.caret, 7);
    assert_eq!(r.anchor, None);
}

#[test]
fn bold_select_all_skips_code_block() {
    // Select-all over a document with a fenced code block ("ab\n\n```\ncd
    // \n```\nef": paragraphs 0..2 and 15..17, code block 4..14): only the
    // inline-bearing paragraphs wrap; the code block's bytes — fences and
    // body — are untouched. caret/anchor span the wrapped chunks' internal
    // text (2..23 in the result).
    let text = "ab\n\n```\ncd\n```\nef";
    let d = doc(text);
    let r = toggle_inline(&d, text, 0..17, InlineKind::Strong);
    let out = rendered(text, &r);
    assert_eq!(out, "**ab**\n\n```\ncd\n```\n**ef**");
    assert_eq!(&out[8..18], "```\ncd\n```");
    assert_eq!(r.caret, 23);
    assert_eq!(r.anchor, Some(2));
}

#[test]
fn caret_in_code_block_is_a_noop() {
    // A caret inside a fenced code block (body 8..11 of the fixture) has
    // no inline content to transform: Bold, Code, and Link all no-op with
    // the caret unchanged — no delimiter may land in the code text.
    let text = "ab\n\n```\ncd\n```\nef";
    let d = doc(text);
    let bold = toggle_inline(&d, text, 8..8, InlineKind::Strong);
    assert!(bold.edits.is_empty());
    assert_eq!(bold.caret, 8);
    assert_eq!(bold.anchor, None);
    let code = toggle_code_span(&d, text, 8..8);
    assert!(code.edits.is_empty());
    assert_eq!(code.caret, 8);
    assert_eq!(code.anchor, None);
    let link = wrap_link(&d, text, 8..8, "u", None);
    assert!(link.edits.is_empty());
    assert_eq!(link.caret, 8);
    assert_eq!(link.anchor, None);
}
