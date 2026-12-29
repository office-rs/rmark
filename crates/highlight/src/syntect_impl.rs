//! The syntect/two-face engine (feature `syntax-highlighting`). One
//! [`SyntaxSet`] process-wide; parse state carries across lines so
//! multi-line strings and block comments highlight correctly.

use std::sync::OnceLock;

use syntect::parsing::{ParseState, ScopeStack};

use crate::scope_map::class_for;
use crate::{Span, StyleClass};

static SYNTAX_SET: OnceLock<syntect::parsing::SyntaxSet> = OnceLock::new();

fn syntax_set() -> &'static syntect::parsing::SyntaxSet {
    SYNTAX_SET.get_or_init(two_face::syntax::extra_newlines)
}

/// The set is built for line-by-line parsing; feed every line WITH its
/// newline so the newline-aware contexts match.
fn lines_with_endings(code: &str) -> Vec<&str> {
    let mut lines = Vec::new();
    let mut rest = code;
    while !rest.is_empty() {
        let end = rest.find('\n').map_or(rest.len(), |i| i + 1);
        lines.push(&rest[..end]);
        rest = &rest[end..];
    }
    if lines.is_empty() {
        lines.push("");
    }
    lines
}

pub(crate) fn highlight(lang: Option<&str>, code: &str) -> Vec<Span> {
    let Some(lang) = lang else {
        return Vec::new();
    };
    let set = syntax_set();
    let syntax = set
        .find_syntax_by_token(lang)
        .or_else(|| set.find_syntax_by_extension(lang));
    let Some(syntax) = syntax else {
        return Vec::new();
    };

    let mut spans: Vec<Span> = Vec::new();
    let mut state = ParseState::new(syntax);
    let mut stack = ScopeStack::new();
    let mut line_start = 0usize;
    for line in lines_with_endings(code) {
        let Ok(ops) = state.parse_line(line, set) else {
            break;
        };
        // Regions never paint the line break itself.
        let content_len = line.trim_end_matches(['\n', '\r']).len();
        // char index → byte offset within `line`.
        let char_to_byte = |ci: usize| -> usize {
            line.char_indices()
                .nth(ci)
                .map_or(line.len(), |(b, _)| b)
        };
        // The open painted region, if the current scope stack maps to one.
        let mut open: Option<(usize, StyleClass)> = None;
        for (ci, op) in ops {
            let byte_pos = line_start + char_to_byte(ci).min(content_len);
            let _ = stack.apply(&op);
            let class_after = stack_class(&stack);
            match open {
                Some((start, class)) => {
                    if Some(class) != class_after {
                        // The class run ends here: paint it, then maybe
                        // reopen with the new class at the same position.
                        if byte_pos > start {
                            spans.push(Span {
                                range: start..byte_pos,
                                class,
                            });
                        }
                        open = class_after.map(|c| (byte_pos, c));
                    }
                }
                None => {
                    if let Some(class) = class_after {
                        open = Some((byte_pos, class));
                    }
                }
            }
        }
        // Close the region that runs to the line's end.
        let paint_end = line_start + content_len;
        if let Some((start, class)) = open {
            if paint_end > start {
                spans.push(Span {
                    range: start..paint_end,
                    class,
                });
            }
        }
        line_start += line.len();
    }

    merge_adjacent(spans)
}

/// The first class hit scanning the stack from the bottom up: the widest
/// context wins, so `punctuation.definition.comment` inside a `comment.line`
/// scope paints as a comment (GitHub behavior), not as punctuation.
fn stack_class(stack: &ScopeStack) -> Option<StyleClass> {
    stack
        .as_slice()
        .iter()
        .find_map(|scope| class_for(&scope.to_string()))
}

fn merge_adjacent(mut spans: Vec<Span>) -> Vec<Span> {
    spans.sort_by_key(|span| span.range.start);
    let mut merged: Vec<Span> = Vec::with_capacity(spans.len());
    for span in spans {
        match merged.last_mut() {
            Some(last) if last.class == span.class && last.range.end == span.range.start => {
                last.range.end = span.range.end;
            }
            Some(last) if last.range.start == span.range.start && last.range.end >= span.range.end => {}
            _ => merged.push(span),
        }
    }
    merged
}
