//! CFHTML envelope codec for the Windows "HTML Format" clipboard flavor
//! (appendix G-5; ported from rword's `cfhtml`).
//!
//! Envelope (byte offsets are into the WHOLE buffer, ASCII decimal,
//! 10-wide):
//! ```text
//! Version:0.9\r\nStartHTML:0000000105\r\nEndHTML:...\r\nStartFragment:...\r\nEndFragment:...\r\n
//! <html><body><!--StartFragment-->FRAGMENT<!--EndFragment--></body></html>
//! ```
//!
//! rmark divergence from rword (Plan F ruling): a buffer without a usable
//! CFHTML header still strips — the fragment between the
//! `<!--StartFragment-->` / `<!--EndFragment-->` markers when those exist,
//! otherwise the whole buffer minus its `<head>…</head>` section (html/body
//! wrappers may remain; the rmark-html converter treats them as
//! transparent). `None` only for empty or non-UTF-8 input. `wrap_cfhtml` is
//! byte-compatible with rword's (fixed 105-byte header) and exists for
//! round-trip tests; writing "HTML Format" on copy is out of scope (G-5 is
//! read-only).

/// "Version:0.9\r\n" (13) + StartHTML (22) + EndHTML (20) + StartFragment
/// (26) + EndFragment (24) lines, each "Name:" + 10 digits + "\r\n".
/// Constant because all offsets are fixed-width.
const HEADER_BYTES: usize = 105;

/// Wrap `html` in a CFHTML envelope with the fixed-width 105-byte header.
pub fn wrap_cfhtml(html: &str) -> Vec<u8> {
    let prefix = "<html><body><!--StartFragment-->";
    let suffix = "<!--EndFragment--></body></html>";
    let start_html = HEADER_BYTES;
    let start_frag = start_html + prefix.len();
    let end_frag = start_frag + html.len();
    let end_html = end_frag + suffix.len();
    let header = format!(
        "Version:0.9\r\nStartHTML:{start_html:010}\r\nEndHTML:{end_html:010}\r\nStartFragment:{start_frag:010}\r\nEndFragment:{end_frag:010}\r\n"
    );
    debug_assert_eq!(header.len(), HEADER_BYTES);
    format!("{header}{prefix}{html}{suffix}").into_bytes()
}

/// Extract the fragment HTML out of a clipboard "HTML Format" payload.
///
/// A CFHTML header's DECLARED `StartFragment`/`EndFragment` offsets are
/// honored over the marker-comment positions; when those offsets are
/// malformed the declared `StartHTML` starts the fallback document read.
/// With no usable header the buffer is treated as plain HTML: the marker
/// comments delimit the fragment when present, else the `<head>…</head>`
/// section (case-insensitive) is stripped and the rest returned as-is.
/// `None` only for empty or non-UTF-8 input.
pub fn strip_cfhtml(bytes: &[u8]) -> Option<String> {
    if bytes.is_empty() {
        return None;
    }
    let text = std::str::from_utf8(bytes).ok()?;
    let mut start_html = None;
    let mut start_fragment = None;
    let mut end_fragment = None;
    // Header lines run to the first tag; every one is "Name:<10 digits>\r\n".
    for line in text.lines().take_while(|l| !l.starts_with('<')) {
        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        let Ok(offset) = value.trim().parse::<usize>() else {
            continue;
        };
        match name.trim() {
            "StartHTML" => start_html = Some(offset),
            "StartFragment" => start_fragment = Some(offset),
            "EndFragment" => end_fragment = Some(offset),
            _ => {}
        }
    }
    match (start_fragment, end_fragment) {
        (Some(s), Some(e)) if s < e && e <= bytes.len() => {
            return Some(String::from_utf8_lossy(&bytes[s..e]).into_owned());
        }
        _ => {}
    }
    if let Some(s) = start_html.filter(|s| *s < bytes.len()) {
        // Malformed fragment offsets — fall back to the declared document
        // start (rword's fallback, ported).
        return Some(String::from_utf8_lossy(&bytes[s..]).trim().to_string());
    }
    // No usable CFHTML header — rmark semantics: markers, else head-strip.
    if let Some((s, e)) = marker_fragment(text) {
        return Some(text[s..e].to_string());
    }
    Some(strip_head_section(text))
}

/// The span strictly between `<!--StartFragment-->` and
/// `<!--EndFragment-->`, as byte offsets into `text`.
fn marker_fragment(text: &str) -> Option<(usize, usize)> {
    const OPEN: &str = "<!--StartFragment-->";
    const CLOSE: &str = "<!--EndFragment-->";
    let start = text.find(OPEN)? + OPEN.len();
    let end = text[start..].find(CLOSE)? + start;
    Some((start, end))
}

/// Remove the `<head>…</head>` section (case-insensitive) from `text`,
/// leaving everything before and after it. An unterminated or absent head
/// leaves the text unchanged.
fn strip_head_section(text: &str) -> String {
    // ASCII-only lowering keeps byte offsets stable, so indices found in
    // `lower` index the original `text` too.
    let lower = text.to_ascii_lowercase();
    let Some(start) = find_tag(&lower, "<head") else {
        return text.to_string();
    };
    let Some(open_rel) = lower[start..].find("</head") else {
        return text.to_string();
    };
    let close = start + open_rel;
    let Some(gt_rel) = lower[close..].find('>') else {
        return text.to_string();
    };
    let end = close + gt_rel + 1;
    format!("{}{}", &text[..start], &text[end..])
}

/// Case-insensitive byte search for `tag` in an already-lowercased string,
/// requiring the character after the tag to be `>` or ASCII whitespace so
/// `<header>`-style tags sharing the prefix do not match.
fn find_tag(lower: &str, tag: &str) -> Option<usize> {
    let mut from = 0;
    while let Some(rel) = lower[from..].find(tag) {
        let at = from + rel;
        let boundary = lower[at + tag.len()..]
            .chars()
            .next()
            .is_none_or(|c| c == '>' || c.is_ascii_whitespace());
        if boundary {
            return Some(at);
        }
        from = at + 1;
    }
    None
}
