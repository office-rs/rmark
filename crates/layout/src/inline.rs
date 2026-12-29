//! Inline flattening: a tree of `Node<Inline>` becomes one flat string with
//! per-stretch styles and flat↔source breakpoints. The flat text is what
//! the shaper shapes; the breakpoints are what geometry maps back with.

use crate::types::{FontRole, RunStyle};
use rmark_doc::{Inline, Node};
use rmark_theme::Theme;
use std::ops::Range;

/// One styled stretch of the flat text.
#[derive(Debug, Clone, PartialEq)]
pub struct FlatRun {
    pub range: Range<usize>,
    pub style: RunStyle,
}

/// The flat projection of an inline run: the text, its style stretches,
/// and breakpoints `(flat_off, source_off)` sorted by flat offset.
///
/// A segment between adjacent breakpoints maps linearly when it covers the
/// same number of bytes on both sides; an unequal segment (entities, tabs,
/// placeholders) snaps to its segment start.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct FlatText {
    pub text: String,
    pub runs: Vec<FlatRun>,
    pub map: Vec<(usize, usize)>,
}

impl FlatText {
    /// Source offset for flat offset `flat` (snapping rules above).
    pub fn source_of(&self, flat: usize) -> usize {
        self.map_offset(flat, true)
    }

    /// Flat offset for source offset `source` (symmetric rules).
    pub fn flat_of(&self, source: usize) -> usize {
        self.map_offset(source, false)
    }

    fn map_offset(&self, offset: usize, to_source: bool) -> usize {
        if self.map.is_empty() {
            return offset;
        }
        let key = |p: &(usize, usize)| if to_source { p.0 } else { p.1 };
        let value = |p: &(usize, usize)| if to_source { p.1 } else { p.0 };
        // The last breakpoint at or before `offset` opens the segment.
        let idx = self
            .map
            .partition_point(|p| key(p) <= offset)
            .saturating_sub(1);
        let start = &self.map[idx];
        let next = self.map.get(idx + 1);
        let key_start = key(start);
        let key_end = next.map_or(key_start, key);
        let val_start = value(start);
        let val_end = next.map_or(val_start, value);
        let into = offset.saturating_sub(key_start).min(key_end - key_start);
        if key_end - key_start == val_end - val_start {
            val_start + into
        } else {
            val_start
        }
    }
}

/// Recursion cap: deeper nesting keeps the text but stops adding styles
/// (spec Review Focus 4: deep nesting must not overflow the stack).
const MAX_DEPTH: u32 = 64;

/// Flatten `inlines` into `out` with `base` style.
pub fn flatten(inlines: &[Node<Inline>], base: RunStyle, theme: &Theme, out: &mut FlatText) {
    let mut flat = std::mem::take(out);
    push_inlines(inlines, base, theme, 0, &mut flat);
    coalesce_runs(&mut flat);
    *out = flat;
}

/// Flatten one source line (source mode / code blocks): tab → 4 spaces,
/// everything one style. `source_start` is the line's first source byte.
pub fn flatten_source_line(
    line_text: &str,
    style: RunStyle,
    source_start: usize,
    out: &mut FlatText,
) {
    let mut flat = std::mem::take(out);
    let flat_start = flat.text.len();
    flat.map.push((flat_start, source_start));
    let mut src = source_start;
    for ch in line_text.chars() {
        if ch == '\t' {
            flat.text.push_str("    ");
            // The expansion covers one source byte; the breakpoint after it
            // resumes the 1:1 mapping.
            flat.map.push((flat.text.len(), src + 1));
        } else {
            flat.text.push(ch);
        }
        src += ch.len_utf8();
    }
    flat.map.push((flat.text.len(), src));
    flat.runs.push(FlatRun {
        range: flat_start..flat.text.len(),
        style,
    });
    coalesce_runs(&mut flat);
    *out = flat;
}

fn push_inlines(inlines: &[Node<Inline>], base: RunStyle, theme: &Theme, depth: u32, flat: &mut FlatText) {
    for node in inlines {
        push_inline(node, base, theme, depth, flat);
    }
}

fn push_inline(node: &Node<Inline>, base: RunStyle, theme: &Theme, depth: u32, flat: &mut FlatText) {
    // Past the cap the text keeps flowing but styles stop stacking (spec
    // Review Focus 4: deep nesting must not overflow or vanish).
    if depth > MAX_DEPTH {
        let span = node.span.clone();
        match &node.kind {
            Inline::Text { text } => push_text_piece(text, span, base, flat),
            Inline::Code { text, .. } => push_text_piece(text, span, base, flat),
            Inline::Emphasis(children)
            | Inline::Strong(children)
            | Inline::Strikethrough(children)
            | Inline::Link { children, .. }
            | Inline::Image { alt: children, .. } => {
                push_inlines(children, base, theme, depth, flat)
            }
            Inline::SoftBreak | Inline::HardBreak | Inline::TaskListMarker(_)
            | Inline::FootnoteRef { .. } | Inline::HtmlInline { .. } => {}
        }
        return;
    }
    let span = node.span.clone();
    match &node.kind {
        Inline::Text { text } => {
            push_text_piece(text, span, base, flat);
        }
        Inline::Code { text, .. } => {
            let style = RunStyle {
                code: true,
                role: FontRole::Code,
                font_size: theme.sizes.code,
                class: base.class,
                ..RunStyle::body(theme.sizes.code)
            };
            push_text_piece(text, span, style, flat);
        }
        Inline::Emphasis(children) => {
            push_inlines(children, RunStyle { italic: true, ..base }, theme, depth + 1, flat);
        }
        Inline::Strong(children) => {
            push_inlines(children, RunStyle { bold: true, ..base }, theme, depth + 1, flat);
        }
        Inline::Strikethrough(children) => {
            push_inlines(children, RunStyle { strike: true, ..base }, theme, depth + 1, flat);
        }
        Inline::Link { children, .. } => {
            push_inlines(
                children,
                RunStyle {
                    link: true,
                    underline: true,
                    ..base
                },
                theme,
                depth + 1,
                flat,
            );
        }
        Inline::Image { .. } => {
            push_placeholder("\u{FFFC}", span, RunStyle { image: true, ..base }, flat);
        }
        Inline::TaskListMarker(_) => {
            push_placeholder("\u{FFFC}", span, RunStyle { task: true, ..base }, flat);
        }
        Inline::FootnoteRef { label, number } => {
            let text = match number {
                Some(n) => n.to_string(),
                None => format!("[^{label}]"),
            };
            let style = RunStyle {
                footnote: true,
                font_size: base.font_size * theme.spacing.footnote_scale,
                ..base
            };
            push_text_piece(&text, span, style, flat);
        }
        Inline::SoftBreak => {
            // One space per break; the space's segment covers the break's
            // whole source span (CRLF's two bytes included) and maps back
            // to its start.
            push_placeholder(" ", span, base, flat);
        }
        Inline::HardBreak => {
            push_text_piece("\n", span, base, flat);
        }
        Inline::HtmlInline { .. } => {
            // Inline HTML is a marker: flatten nothing.
            // (spec §5.9: hidden in rendered mode)
        }
    }
    let _ = depth;
}

/// Push a text piece with breakpoints pinning both ends to `span`, tabs
/// expanded to four spaces (their segments snap to segment starts).
fn push_text_piece(text: &str, span: Range<usize>, style: RunStyle, flat: &mut FlatText) {
    let flat_start = flat.text.len();
    flat.map.push((flat_start, span.start));
    let mut consumed = 0usize; // decoded bytes consumed so far
    for ch in text.chars() {
        if ch == '\t' {
            // The tab's 4 flat bytes cover 1 source byte — open the
            // segment at the tab's source byte and close it after, so the
            // mapping snaps across the expansion.
            flat.map.push((flat.text.len(), span.start + consumed));
            flat.text.push_str("    ");
            flat.map.push((flat.text.len(), span.start + consumed + 1));
        } else {
            flat.text.push(ch);
        }
        consumed += ch.len_utf8();
    }
    // Close the final segment: the piece's end maps to the span end (the
    // decoded text may be shorter than its span).
    flat.map.push((flat.text.len(), span.end));
    flat.runs.push(FlatRun {
        range: flat_start..flat.text.len(),
        style,
    });
}

/// Push a one-character placeholder whose whole span is one segment.
fn push_placeholder(text: &str, span: Range<usize>, style: RunStyle, flat: &mut FlatText) {
    let flat_start = flat.text.len();
    flat.map.push((flat_start, span.start));
    flat.text.push_str(text);
    flat.map.push((flat.text.len(), span.end));
    flat.runs.push(FlatRun {
        range: flat_start..flat.text.len(),
        style,
    });
}

/// Merge adjacent runs of identical style.
fn coalesce_runs(flat: &mut FlatText) {
    flat.runs.sort_by_key(|run| run.range.start);
    let mut merged: Vec<FlatRun> = Vec::with_capacity(flat.runs.len());
    for run in flat.runs.drain(..) {
        match merged.last_mut() {
            Some(last) if last.style == run.style && last.range.end == run.range.start => {
                last.range.end = run.range.end;
            }
            _ => merged.push(run),
        }
    }
    flat.runs = merged;
    flat.map.sort_by_key(|p| p.0);
    flat.map.dedup();
}
