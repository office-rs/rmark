//! Cursor motion pure functions over source text (spec §5.12, appendix
//! E-1): char / word / line boundaries. All offsets are byte offsets; every
//! function clamps to the text and never returns a non-boundary offset.

use std::ops::Range;

/// CJK ideographs, kana, hangul and CJK punctuation: one character is one
/// word stop (word motion treats each as its own unit; ASCII words are
/// non-whitespace runs).
fn is_cjk(c: char) -> bool {
    matches!(c,
        '\u{2E80}'..='\u{9FFF}'   // radicals, kana, CJK unified + punctuation
        | '\u{AC00}'..='\u{D7AF}' // hangul syllables
        | '\u{F900}'..='\u{FAFF}' // CJK compatibility ideographs
    )
}

fn is_ws_byte(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\r' | b'\n' | 0x0B | 0x0C)
}

/// The next char boundary at or after `pos` (pos itself when already on
/// one). ASCII whitespace bytes are the only whitespace recognized.
fn snap_up(text: &str, pos: usize) -> usize {
    let mut p = pos.min(text.len());
    while p < text.len() && !text.is_char_boundary(p) {
        p += 1;
    }
    p
}

/// The previous char boundary at or before `pos`.
fn snap_down(text: &str, pos: usize) -> usize {
    let mut p = pos.min(text.len());
    while p > 0 && !text.is_char_boundary(p) {
        p -= 1;
    }
    p
}

/// One char forward; a non-boundary `pos` snaps forward to the boundary
/// instead of stepping. Clamped at the end.
pub fn next_char(text: &str, pos: usize) -> usize {
    if !text.is_char_boundary(pos.min(text.len())) {
        return snap_up(text, pos);
    }
    let p = snap_up(text, pos);
    match text[p..].chars().next() {
        Some(c) => p + c.len_utf8(),
        None => p,
    }
}

/// One char back; a non-boundary `pos` snaps back to the boundary instead
/// of stepping. Clamped at the start.
pub fn prev_char(text: &str, pos: usize) -> usize {
    if !text.is_char_boundary(pos.min(text.len())) {
        return snap_down(text, pos);
    }
    let p = snap_down(text, pos);
    match text[..p].chars().next_back() {
        Some(c) => p - c.len_utf8(),
        None => p,
    }
}

/// Start of the next word: an ASCII (non-whitespace) run plus its trailing
/// whitespace, or a single CJK character. Whitespace-resident positions
/// just skip to the next non-whitespace run.
pub fn next_word_start(text: &str, pos: usize) -> usize {
    let p = snap_up(text, pos);
    let bytes = text.as_bytes();
    // A CJK char is a word of its own: step over exactly one.
    if let Some(c) = text[p..].chars().next() {
        if is_cjk(c) {
            return p + c.len_utf8();
        }
    }
    let mut i = p;
    while i < bytes.len() && !is_ws_byte(bytes[i]) {
        i += 1;
    }
    while i < bytes.len() && is_ws_byte(bytes[i]) {
        i += 1;
    }
    snap_up(text, i)
}

/// Start of the previous word: mirrors `next_word_start`.
pub fn prev_word_start(text: &str, pos: usize) -> usize {
    let p = snap_down(text, pos);
    if p == 0 {
        return 0;
    }
    if let Some(c) = text[..p].chars().next_back() {
        if is_cjk(c) {
            return p - c.len_utf8();
        }
    }
    let bytes = text.as_bytes();
    let mut i = p;
    while i > 0 && is_ws_byte(bytes[i - 1]) {
        i -= 1;
    }
    while i > 0 && !is_ws_byte(bytes[i - 1]) {
        i -= 1;
    }
    snap_down(text, i)
}

/// First char boundary of the line containing `pos` (a cursor sitting on
/// the line terminator counts as that line's end).
pub fn line_start(text: &str, pos: usize) -> usize {
    let p = snap_down(text, pos);
    match text[..p].rfind('\n') {
        Some(k) => k + 1,
        None => 0,
    }
}

/// End of the line containing `pos`, excluding the `\r\n` / `\n`
/// terminator (a cursor sitting on the terminator is already at line end).
pub fn line_end(text: &str, pos: usize) -> usize {
    let p = pos.min(text.len());
    let bytes = text.as_bytes();
    if p < bytes.len() {
        if bytes[p] == b'\n' {
            return p;
        }
        if bytes[p] == b'\r' && (p + 1 == bytes.len() || bytes[p + 1] == b'\n') {
            return p;
        }
    }
    match text[p..].find('\n') {
        Some(k) => {
            let n = p + k;
            if n > 0 && bytes[n - 1] == b'\r' {
                n - 1
            } else {
                n
            }
        }
        None => text.len(),
    }
}

/// The unit a double-click selects at `pos`: the ASCII word (non-whitespace
/// run, CJK chars break runs), a single CJK char, or the surrounding
/// whitespace run.
pub fn word_range_at(text: &str, pos: usize) -> Range<usize> {
    if text.is_empty() {
        return 0..0;
    }
    let p = snap_up(text, pos);
    let (at_end, c) = match text[p..].chars().next() {
        Some(c) => (false, c),
        None => match text[..p].chars().next_back() {
            Some(c) => (true, c),
            None => return 0..0,
        },
    };
    if !at_end && c.is_whitespace() {
        let start = text[..p]
            .char_indices()
            .rev()
            .find(|(_, ch)| !ch.is_whitespace())
            .map_or(0, |(i, _)| i + ch_len(text, i));
        let mut end = p;
        for (i, ch) in text[p..].char_indices() {
            if !ch.is_whitespace() {
                break;
            }
            end = p + i + ch.len_utf8();
        }
        return start..end;
    }
    if is_cjk(c) {
        return if at_end {
            p - c.len_utf8()..p
        } else {
            p..p + c.len_utf8()
        };
    }
    // Word run: expand over non-whitespace, stopping at CJK chars.
    let mut start = p;
    for (i, ch) in text[..p].char_indices().rev() {
        if ch.is_whitespace() || is_cjk(ch) {
            break;
        }
        start = i;
    }
    let mut end = p + c.len_utf8();
    for (_, ch) in text[end..].char_indices() {
        if ch.is_whitespace() || is_cjk(ch) {
            break;
        }
        end += ch.len_utf8();
    }
    start..end
}

/// Length of the char starting at byte `i` (a char boundary).
fn ch_len(text: &str, i: usize) -> usize {
    text[i..].chars().next().map_or(1, char::len_utf8)
}

/// The first visible boundary in `b` past `pos` (Plan E task 6: the
/// rendered modes move the caret over a block's visible offsets — the
/// sorted boundary table comes from
/// `rmark_doc::Document::visible_boundaries_in_block`).
pub fn next_visible(b: &[usize], pos: usize) -> Option<usize> {
    b.get(b.partition_point(|&at| at <= pos)).copied()
}

/// The last visible boundary in `b` before `pos`.
pub fn prev_visible(b: &[usize], pos: usize) -> Option<usize> {
    let idx = b.partition_point(|&at| at < pos);
    b.get(idx.checked_sub(1)?).copied()
}

/// The boundary a caret snaps to: the next one in the movement direction,
/// else the nearest one behind; an empty table leaves `pos` alone. Used
/// for input snapping (a caret on invisible bytes lands where the reader
/// sees it) and for snapping word landings onto visible offsets.
pub fn nearest_visible(b: &[usize], pos: usize, forward: bool) -> usize {
    if b.is_empty() {
        return pos;
    }
    if forward {
        next_visible(b, pos).or_else(|| prev_visible(b, pos))
    } else {
        prev_visible(b, pos).or_else(|| next_visible(b, pos))
    }
    .unwrap_or(pos)
}
