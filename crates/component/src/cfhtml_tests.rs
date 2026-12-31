//! Unit tests for the CFHTML envelope codec (appendix G-5): envelope
//! strip/wrap ported from rword, with rmark's no-marker semantics (a
//! header-less buffer yields the head-stripped rest instead of `None`).

use crate::cfhtml::{strip_cfhtml, wrap_cfhtml};

/// Letter placeholders a header template starts with; the tests patch them
/// with real byte offsets, which proves the parser reads the DECLARED
/// offsets rather than anything it could compute itself.
const LETTER_HEADER: &str = concat!(
    "Version:0.9\r\n",
    "StartHTML:AAAAAAAAAA\r\n",
    "EndHTML:BBBBBBBBBB\r\n",
    "StartFragment:CCCCCCCCCC\r\n",
    "EndFragment:DDDDDDDDDD\r\n",
);

/// Patches the letter placeholders of a CFHTML header template with the real
/// byte offsets of `prefix frag suffix` following it, and returns the whole
/// buffer.
fn patched_buffer(header_tpl: &str, prefix: &str, frag: &str, suffix: &str) -> String {
    let start_html = header_tpl.len();
    let start_frag = start_html + prefix.len();
    let end_frag = start_frag + frag.len();
    let end_html = end_frag + suffix.len();
    let header = header_tpl
        .replace("AAAAAAAAAA", &format!("{start_html:010}"))
        .replace("BBBBBBBBBB", &format!("{end_html:010}"))
        .replace("CCCCCCCCCC", &format!("{start_frag:010}"))
        .replace("DDDDDDDDDD", &format!("{end_frag:010}"));
    format!("{header}{prefix}{frag}{suffix}")
}

/// A realistic Word-style CFHTML envelope: CRLF header lines and a
/// multi-line html/body shell, markers hugging the fragment.
#[test]
fn strips_envelope_to_fragment() {
    let frag = "<p>Hello <b>world</b></p>";
    let prefix = "<html>\r\n<body>\r\n<!--StartFragment-->";
    let suffix = "<!--EndFragment-->\r\n</body>\r\n</html>";
    let buf = patched_buffer(LETTER_HEADER, prefix, frag, suffix);
    assert_eq!(strip_cfhtml(buf.as_bytes()).as_deref(), Some(frag));
}

/// The parser must honor the DECLARED StartFragment/EndFragment byte offsets
/// (rword's letter-placeholder patch test, ported).
#[test]
fn strip_reads_declared_offsets() {
    let frag = "<p>Hi</p>";
    let prefix = "<html><body><!--StartFragment-->";
    let suffix = "<!--EndFragment--></body></html>";
    let buf = patched_buffer(LETTER_HEADER, prefix, frag, suffix);
    assert_eq!(strip_cfhtml(buf.as_bytes()).as_deref(), Some(frag));
}

/// Ruling 1: a buffer with no CFHTML header and no fragment markers still
/// yields `Some` — the `<head>…</head>` section is stripped, the rest comes
/// back as-is (html/body wrappers may remain; the rmark-html converter
/// treats them as transparent).
#[test]
fn without_markers_takes_body_only() {
    let html = concat!(
        "<html><head><title>Page</title>",
        "<style>p {{ margin: 0 }}</style></head>",
        "<body><p>plain</p></body></html>"
    );
    assert_eq!(
        strip_cfhtml(html.as_bytes()).as_deref(),
        Some("<html><body><p>plain</p></body></html>")
    );
}

/// The head strip must not trip on `<header>`-style tags sharing the prefix
/// and must match the tag name case-insensitively.
#[test]
fn head_strip_is_case_insensitive() {
    let html = "<HTML><HEAD><TITLE>t</TITLE></HEAD><BODY><p>x</p></BODY></HTML>";
    assert_eq!(
        strip_cfhtml(html.as_bytes()).as_deref(),
        Some("<HTML><BODY><p>x</p></BODY></HTML>")
    );
    let headerish = "<html><body><header><p>brand</p></header></body></html>";
    assert_eq!(
        strip_cfhtml(headerish.as_bytes()).as_deref(),
        Some("<html><body><header><p>brand</p></header></body></html>")
    );
}

/// Marker comments without any CFHTML header: the fragment is the span
/// between `<!--StartFragment-->` and `<!--EndFragment-->`.
#[test]
fn marker_fragment_without_header() {
    let html = "<html><body><!--StartFragment--><p>sel</p><!--EndFragment--></body></html>";
    assert_eq!(strip_cfhtml(html.as_bytes()).as_deref(), Some("<p>sel</p>"));
}

/// Plain HTML with no head section comes back unchanged (still `Some`).
#[test]
fn no_head_section_returns_rest_unchanged() {
    assert_eq!(
        strip_cfhtml(b"<p>plain</p>").as_deref(),
        Some("<p>plain</p>")
    );
}

/// Empty and non-UTF-8 input are the only `None` cases (ruling 1).
#[test]
fn empty_or_invalid_utf8_return_none() {
    assert!(strip_cfhtml(b"").is_none());
    assert!(strip_cfhtml(&[0xff, 0xfe, 0xfd]).is_none());
}

/// wrap → strip round-trips the fragment exactly.
#[test]
fn wrap_then_strip_roundtrips() {
    let html = "<b>x</b>";
    let bytes = wrap_cfhtml(html);
    assert_eq!(strip_cfhtml(&bytes).as_deref(), Some(html));
}

/// The wrap header is the fixed-width 105-byte CFHTML header and its
/// offsets are self-consistent byte offsets into the produced buffer.
#[test]
fn wrap_header_is_105_bytes_and_self_consistent() {
    let html = "<p>Hello <b>world</b></p>";
    let bytes = wrap_cfhtml(html);
    let header = String::from_utf8_lossy(&bytes[..105]).to_string();
    assert!(header.starts_with("Version:0.9\r\nStartHTML:0000000105\r\n"));
    let field = |name: &str| -> usize {
        header
            .lines()
            .find_map(|l| l.strip_prefix(name))
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or_else(|| panic!("missing {name} in wrap header"))
    };
    let start_html = field("StartHTML:");
    let end_html = field("EndHTML:");
    let start_frag = field("StartFragment:");
    let end_frag = field("EndFragment:");
    assert_eq!(start_html, 105);
    assert_eq!(end_html, bytes.len());
    assert_eq!(
        start_frag,
        start_html + "<html><body><!--StartFragment-->".len()
    );
    assert_eq!(
        end_frag,
        bytes.len() - "<!--EndFragment--></body></html>".len()
    );
    assert_eq!(String::from_utf8_lossy(&bytes[start_frag..end_frag]), html);
}
