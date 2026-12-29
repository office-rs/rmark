//! Highlight span tests. The syntect-backed cases sit behind the feature;
//! the no-feature build keeps the empty-result contract.

use rmark_highlight::{highlight, StyleClass};

#[cfg(feature = "syntax-highlighting")]
#[test]
fn rust_keywords_strings_comments() {
    let code = "fn main() { let s = \"hi\"; // c\n}";
    let spans = highlight(Some("rust"), code);
    let cls = |s: &str| {
        spans
            .iter()
            .find(|sp| &code[sp.range.clone()] == s)
            .map(|sp| sp.class)
    };
    assert_eq!(cls("fn"), Some(StyleClass::Keyword));
    assert_eq!(cls("let"), Some(StyleClass::Keyword));
    assert_eq!(cls("\"hi\""), Some(StyleClass::String));
    assert_eq!(cls("// c"), Some(StyleClass::Comment));
}

#[test]
fn unknown_language_and_empty_are_empty() {
    assert!(highlight(Some("nope-lang"), "x").is_empty());
    assert!(highlight(None, "").is_empty());
}

#[cfg(feature = "syntax-highlighting")]
#[test]
fn spans_are_ordered_disjoint_and_in_bounds() {
    let code = "def f(x):\n    return x * 2\n    # done\n";
    let spans = highlight(Some("python"), code);
    assert!(!spans.is_empty(), "python must produce spans");
    let mut last_end = 0usize;
    for sp in &spans {
        assert!(sp.range.start >= last_end, "spans overlap or unsorted");
        assert!(sp.range.end <= code.len(), "span out of bounds");
        last_end = sp.range.end;
    }
    // Adjacent same-class spans are merged by construction: no two spans
    // may touch with the same class.
    for pair in spans.windows(2) {
        assert!(
            !(pair[0].class == pair[1].class && pair[0].range.end == pair[1].range.start),
            "adjacent same-class spans must be merged"
        );
    }
}
