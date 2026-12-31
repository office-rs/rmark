//! `escape_text` unit tests (appendix G-4's escape rules).

use crate::escape_text;

#[test]
fn escapes_specials_anywhere_and_line_starts() {
    assert_eq!(escape_text("a*b_c`d[e]"), "a\\*b\\_c\\`d\\[e\\]");
    assert_eq!(escape_text("# h"), "\\# h");
    assert_eq!(escape_text("- x"), "\\- x");
    assert_eq!(escape_text("1. x"), "1\\. x");
    assert_eq!(escape_text("<b>"), "\\<b>");
    assert_eq!(escape_text("a < b"), "a < b");
}

#[test]
fn escapes_line_start_quote_plus_and_raw_html_openers() {
    assert_eq!(escape_text("> q"), "\\> q");
    assert_eq!(escape_text("+ i"), "\\+ i");
    assert_eq!(escape_text("</b>"), "\\</b>");
    assert_eq!(escape_text("<!doctype"), "\\<!doctype");
    // `~` stays raw (GFM strikethrough relies on context; accepted) and a
    // backslash is escaped like the other specials. Only the line-start
    // markers at the start of a LINE escape: a mid-line `#` is plain text.
    assert_eq!(escape_text("a~b"), "a~b");
    assert_eq!(escape_text("back\\slash"), "back\\\\slash");
    assert_eq!(escape_text("mid # not"), "mid # not");
    assert_eq!(escape_text("two\n# lines"), "two\n\\# lines");
}
