//! Markdown escaping of pasted text nodes (appendix G-4): every text run
//! leaves [`escape_text`] rendering as itself under CommonMark. Backslash
//! escapes only — the output stays readable as source.

/// Escape `plain` so a markdown renderer reproduces it verbatim:
///
/// - the ASCII specials CommonMark uses for emphasis, links and code
///   (`\` `` ` `` `*` `_` `[` `]`) escape everywhere;
/// - the block-marker characters (`#`, `-`, `+`, `>`, and `digits.`) only
///   escape at the start of a line, where they would open a block;
/// - `<` escapes when it opens raw HTML (followed by a letter, `!` or
///   `/`);
/// - `~` stays raw: GFM strikethrough needs the paired form, so a lone
///   `~` never mis-renders (accepted deviation, appendix G-4).
pub fn escape_text(plain: &str) -> String {
    let mut out = String::with_capacity(plain.len());
    let mut chars = plain.chars().peekable();
    let mut at_line_start = true;
    while let Some(ch) = chars.next() {
        match ch {
            '\n' => {
                out.push('\n');
                at_line_start = true;
                continue;
            }
            // An ordered-list marker at line start: escape only the dot
            // (`1. x` -> `1\. x`), keeping the digits themselves raw.
            '0'..='9' if at_line_start => {
                out.push(ch);
                while let Some(&digit) = chars.peek() {
                    if !digit.is_ascii_digit() {
                        break;
                    }
                    out.push(digit);
                    chars.next();
                }
                if chars.peek() == Some(&'.') {
                    chars.next();
                    out.push_str("\\.");
                }
            }
            '#' | '-' | '+' | '>' if at_line_start => {
                out.push('\\');
                out.push(ch);
            }
            '<' if chars
                .peek()
                .is_some_and(|&next| next.is_ascii_alphabetic() || next == '!' || next == '/') =>
            {
                out.push('\\');
                out.push('<');
            }
            '\\' | '`' | '*' | '_' | '[' | ']' => {
                out.push('\\');
                out.push(ch);
            }
            _ => out.push(ch),
        }
        at_line_start = false;
    }
    out
}
