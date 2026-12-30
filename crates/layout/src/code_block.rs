//! Code block layout: each source line becomes one placed line (never
//! wrapped), highlighted spans carry their semantic class, and the whole
//! body keeps one FlatText (line terminators already stripped by the
//! caller) for geometry mapping.

use crate::block::CodeBlockLayout;
use crate::inline::{flatten_source_line, FlatRun, FlatText};
use crate::place::{line_metrics, place_line};
use crate::text_block::HitTest;
use crate::types::{Rect, RunStyle};
use rmark_highlight as hl;
use rmark_highlight::StyleClass;
use rmark_theme::Theme;
use std::ops::Range;

/// Lay out pre-split code `lines` (line terminators already stripped) at
/// `(x0, y0)`. `style_for` gives the base run style for an absolute
/// source offset (highlight classes resolved by the caller per line
/// start); `source_starts` are each line's first source byte.
///
/// The whole block shares ONE FlatText: highlight spans then split each
/// line's runs so mixed-token lines carry per-token classes, and the
/// placed cells map straight back through the block flat.
#[allow(clippy::too_many_arguments)]
pub fn layout_code_lines(
    stack: &mut crate::FontStack,
    theme: &Theme,
    lines: &[&str],
    style_for: impl Fn(usize) -> RunStyle,
    source_starts: &[usize],
    x0: f32,
    y0: f32,
    width: f32,
    spans: &[(Range<usize>, StyleClass)],
) -> CodeBlockLayout {
    let mut flat = FlatText::default();
    for (i, line) in lines.iter().enumerate() {
        let source_start = source_starts.get(i).copied().unwrap_or(0);
        flatten_source_line(line, style_for(source_start), source_start, &mut flat);
        // Re-insert the line terminator: break_lines splits the shaped
        // whole at the mandatory breaks, one PlacedLine per source line.
        if i + 1 < lines.len() {
            let next_start = source_starts.get(i + 1).copied().unwrap_or(0);
            let nl = next_start.saturating_sub(1);
            flat.map.push((flat.text.len(), nl));
            flat.text.push('\n');
            flat.map.push((flat.text.len(), next_start));
        }
    }
    apply_spans(&mut flat, spans);
    let shaped = crate::place::shape_flat(stack, &mut flat, theme);
    let plans = crate::break_lines::break_lines(&shaped, width);
    let code_size = theme.sizes.code;
    let mut placed = Vec::with_capacity(plans.len());
    let mut y = y0 + theme.spacing.code_padding;
    for plan in &plans {
        let line_height = if plan.cells.is_empty() {
            code_size * theme.line_heights.code
        } else {
            line_metrics(&shaped, plan, &flat, theme).0
        };
        placed.push(place_line(
            plan,
            &shaped,
            &flat,
            x0 + theme.spacing.code_padding,
            y,
            line_height,
            rmark_doc::Alignment::None,
            width,
        ));
        y += line_height;
    }
    CodeBlockLayout {
        rect: Rect::new(x0, y0, x0 + width, y),
        lines: placed,
        lang: None,
        flat,
    }
}

/// Split FlatText runs by the absolute-offset highlight spans: each
/// intersecting stretch gets the span's class; untouched stretches keep
/// the run's base style. Ranges stay sorted and disjoint.
fn apply_spans(flat: &mut FlatText, spans: &[(Range<usize>, StyleClass)]) {
    if spans.is_empty() {
        return;
    }
    let mut out = Vec::with_capacity(flat.runs.len());
    for run in &flat.runs {
        let mut cursor = run.range.start;
        while cursor < run.range.end {
            // The next span overlapping [cursor, run.end).
            let hit = spans.iter().find(|(range, _)| range.end > cursor && range.start < run.range.end);
            match hit {
                Some((range, class)) => {
                    if range.start > cursor {
                        out.push(FlatRun {
                            range: cursor..range.start.min(run.range.end),
                            style: run.style,
                        });
                    }
                    let end = range.end.min(run.range.end);
                    out.push(FlatRun {
                        range: range.start.max(cursor)..end,
                        style: RunStyle {
                            class: Some(*class),
                            ..run.style
                        },
                    });
                    cursor = end;
                }
                None => {
                    out.push(FlatRun {
                        range: cursor..run.range.end,
                        style: run.style,
                    });
                    cursor = run.range.end;
                }
            }
        }
    }
    out.sort_by_key(|run| run.range.start);
    // Merge adjacent same-style runs.
    let mut merged: Vec<FlatRun> = Vec::with_capacity(out.len());
    for run in out {
        match merged.last_mut() {
            Some(last) if last.style == run.style && last.range.end == run.range.start => {
                last.range.end = run.range.end;
            }
            _ => merged.push(run),
        }
    }
    flat.runs = merged;
}

/// The highlight spans of a code body with absolute offsets:
/// `class_at(abs)` answers the covering span's class.
pub struct HighlightMap {
    spans: Vec<(Range<usize>, hl::StyleClass)>,
}

impl HighlightMap {
    pub fn new(lang: Option<&str>, body: &str, body_start: usize) -> Self {
        let spans = hl::highlight(lang, body)
            .into_iter()
            .map(|span| {
                (
                    span.range.start + body_start..span.range.end + body_start,
                    span.class,
                )
            })
            .collect();
        HighlightMap { spans }
    }

    /// The span list (absolute offsets) for the line re-styling.
    pub fn spans(&self) -> Vec<(Range<usize>, hl::StyleClass)> {
        self.spans.clone()
    }

    pub fn class_at(&self, at: usize) -> Option<hl::StyleClass> {
        self.spans
            .iter()
            .find(|(range, _)| range.contains(&at))
            .map(|(_, class)| *class)
    }
}

impl HitTest for CodeBlockLayout {
    fn hit(&self, x: f32, y: f32) -> Option<usize> {
        let line = self
            .lines
            .iter()
            .find(|line| y >= line.rect.y0 && y <= line.rect.y1)?;
        let cell = line
            .cells
            .iter()
            .find(|cell| x >= cell.x && x < cell.x + cell.advance)
            .or_else(|| line.cells.last())?;
        // The offset is a SOURCE offset (the caller snaps it against the
        // real source text — snapping here against the block's flat text
        // would walk it down to the flat length).
        Some(self.flat.source_of(cell.flat.start))
    }

    fn rect_of(&self, source: usize) -> Option<Rect> {
        let flat = self.flat.flat_of(source);
        for line in &self.lines {
            for cell in &line.cells {
                if cell.flat.contains(&flat) || cell.flat.start == flat {
                    return Some(Rect::new(
                        cell.x,
                        line.rect.y0,
                        cell.x + cell.advance,
                        line.rect.y1,
                    ));
                }
            }
        }
        None
    }

    fn line_rects(&self, range: &Range<usize>) -> Vec<Rect> {
        let start = self.flat.flat_of(range.start);
        let end = self.flat.flat_of(range.end);
        let mut rects = Vec::new();
        for line in &self.lines {
            let hits: Vec<&crate::place::Cell> = line
                .cells
                .iter()
                .filter(|cell| cell.flat.end > start && cell.flat.start < end)
                .collect();
            if let (Some(first), Some(last)) = (hits.first(), hits.last()) {
                rects.push(Rect::new(
                    first.x,
                    line.rect.y0,
                    last.x + last.advance,
                    line.rect.y1,
                ));
            }
        }
        rects
    }
}
