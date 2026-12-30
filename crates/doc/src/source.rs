//! The source of truth: the user's markdown text, byte-exact, plus a line
//! index for coordinate mapping. Never normalized (spec §5.3) — line
//! endings, tabs, trailing whitespace are all the user's bytes; the host
//! strips a BOM before the text ever reaches this type.

use std::ops::Range;

/// The dominant line ending of a document (used by phase-2 editing to
/// follow the file's own style).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineEnding {
    Lf,
    Crlf,
}

/// The user's markdown text plus a `line_starts` index built once at
/// construction. Revision starts at 1; a rebuilt document carries a fresh
/// `Source` from the parser with the host's revision number.
#[derive(Debug, Clone, PartialEq)]
pub struct Source {
    text: String,
    revision: u64,
    /// Byte offset of the first byte of every line (0 and every position
    /// after a `\n`). Monotone; `line_starts.len() == line_count`.
    line_starts: Vec<usize>,
}

impl Source {
    /// Wrap the text as-is; revision 1.
    pub fn new(text: impl Into<String>) -> Self {
        Self::with_revision(text.into(), 1)
    }

    /// Wrap the text with an explicit revision — the editing pipeline
    /// rebuilds the `Source` (and its line index) after each edit while
    /// carrying the component's revision forward.
    pub fn with_revision(text: String, revision: u64) -> Self {
        let mut line_starts = vec![0usize];
        for (i, b) in text.bytes().enumerate() {
            if b == b'\n' {
                line_starts.push(i + 1);
            }
        }
        Source {
            text,
            revision,
            line_starts,
        }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn len(&self) -> usize {
        self.text.len()
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    /// Number of lines; a text always has at least one (the empty text is
    /// one empty line).
    pub fn line_count(&self) -> usize {
        self.line_starts.len()
    }

    /// The line's byte range, excluding its terminator (`\n` or `\r\n`).
    pub fn line_range(&self, line: usize) -> Option<Range<usize>> {
        let start = *self.line_starts.get(line)?;
        let end = if line + 1 < self.line_starts.len() {
            self.line_starts[line + 1]
        } else {
            self.text.len()
        };
        let mut end = end;
        if end > start && self.text.as_bytes()[end - 1] == b'\n' {
            end -= 1;
            if end > start && self.text.as_bytes()[end - 1] == b'\r' {
                end -= 1;
            }
        }
        Some(start..end)
    }

    /// Length of the line's terminator: 0 (last line without one), 1 (LF),
    /// or 2 (CRLF).
    pub fn line_terminator_len(&self, line: usize) -> usize {
        let Some(range) = self.line_range(line) else {
            return 0;
        };
        let end = if line + 1 < self.line_starts.len() {
            self.line_starts[line + 1]
        } else {
            self.text.len()
        };
        end - range.end
    }

    /// The line holding `offset`; offsets past the end clamp to the last
    /// line. Binary search over the line index. A byte inside a line's
    /// terminator maps forward: it counts as the following line (the
    /// terminator belongs to the next line, not the one it ends).
    pub fn line_of(&self, offset: usize) -> usize {
        let offset = offset.min(self.text.len());
        let mut line = self
            .line_starts
            .partition_point(|&start| start <= offset)
            .saturating_sub(1);
        if let Some(range) = self.line_range(line) {
            if offset >= range.end && line + 1 < self.line_count() {
                line += 1;
            }
        }
        line
    }

    /// CRLF wins only when CRLF terminators strictly outnumber lone LFs
    /// (the plan's interface rule); ties and CRLF-free text → `Lf`.
    pub fn dominant_line_ending(&self) -> LineEnding {
        let bytes = self.text.as_bytes();
        let mut lf = 0usize;
        let mut crlf = 0usize;
        let mut i = 0usize;
        while i < bytes.len() {
            if bytes[i] == b'\r' && i + 1 < bytes.len() && bytes[i + 1] == b'\n' {
                crlf += 1;
                i += 2;
            } else {
                if bytes[i] == b'\n' {
                    lf += 1;
                }
                i += 1;
            }
        }
        if crlf > lf {
            LineEnding::Crlf
        } else {
            LineEnding::Lf
        }
    }
}
