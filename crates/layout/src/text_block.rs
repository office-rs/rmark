//! One text block: the flat projection of a paragraph's inlines, its
//! placed lines, and the hit/rect geometry over them. Every source offset
//! leaving this module passes through `FlatText::source_of` and snaps to
//! a char boundary.

use crate::inline::{flatten, FlatText};
use crate::place::shape_flat;
use crate::place::{line_metrics, place_line, Cell, PlacedLine};
use crate::types::{LinePlan, Rect, RunStyle};
use std::ops::Range;
use rmark_doc::Node;
use rmark_theme::Theme;

/// A laid-out paragraph or heading body.
#[derive(Debug, Clone, PartialEq)]
pub struct TextBlock {
    pub rect: Rect,
    pub flat: FlatText,
    pub lines: Vec<PlacedLine>,
    /// The width the text wrapped within.
    pub width: f32,
    pub align: rmark_doc::Alignment,
}

/// Geometry queries shared by every laid object.
pub trait HitTest {
    /// The source offset under `(x, y)`, snapped to a char boundary.
    fn hit(&self, x: f32, y: f32) -> Option<usize>;
    /// The rectangle of one source offset.
    fn rect_of(&self, source: usize) -> Option<Rect>;
    /// Per-line rectangles covering `range` (selection drawing).
    fn line_rects(&self, range: &Range<usize>) -> Vec<Rect>;
}

impl TextBlock {
    /// Flatten, shape, break and place `inlines` at `(x0, y0)` within
    /// `width`.
    #[allow(clippy::too_many_arguments)]
    pub fn layout(
        stack: &mut crate::FontStack,
        theme: &Theme,
        inlines: &[Node<rmark_doc::Inline>],
        base: RunStyle,
        width: f32,
        x0: f32,
        y0: f32,
        align: rmark_doc::Alignment,
    ) -> TextBlock {
        let mut flat = FlatText::default();
        flatten(inlines, base, theme, &mut flat);
        let shaped = shape_flat(stack, &mut flat, theme);
        let plans = crate::break_lines::break_lines(&shaped, width);
        let mut lines = Vec::with_capacity(plans.len());
        let mut y = y0;
        for plan in &plans {
            let line_height = line_height_of(&shaped, plan, &flat, theme, base.font_size);
            let placed = place_line(plan, &shaped, &flat, x0, y, line_height, align, width);
            y += line_height;
            lines.push(placed);
        }
        let bottom = if lines.is_empty() { y0 } else { y };
        TextBlock {
            rect: Rect::new(x0, y0, x0 + width, bottom),
            flat,
            lines,
            width,
            align,
        }
    }

    fn line_at(&self, y: f32) -> Option<&PlacedLine> {
        self.lines.iter().find(|line| line.rect.contains(y, y))
            .or_else(|| {
                // Tolerance at the rect edges: y on the bottom edge of the
                // last line still belongs to it.
                self.lines.iter().find(|line| y >= line.rect.y0 && y <= line.rect.y1)
            })
    }

    fn cell_at<'a>(&self, line: &'a PlacedLine, x: f32) -> Option<&'a Cell> {
        let mut best: Option<(f32, &'a Cell)> = None;
        for cell in &line.cells {
            let d = (cell.x + cell.advance / 2.0 - x).abs();
            if best.is_none_or(|(bd, _)| d < bd) {
                best = Some((d, cell));
            }
        }
        best.map(|(_, cell)| cell)
    }

}

/// Line height for one plan; an empty line still takes the base size's
/// height so the block keeps vertical rhythm.
fn line_height_of(
    shaped: &office_rs_fonts::ShapedText,
    plan: &LinePlan,
    flat: &FlatText,
    theme: &Theme,
    base_size: f32,
) -> f32 {
    if plan.cells.is_empty() {
        return base_size * theme.line_heights.body;
    }
    let (line_height, _) = line_metrics(shaped, plan, flat, theme);
    line_height
}

impl HitTest for TextBlock {
    fn hit(&self, x: f32, y: f32) -> Option<usize> {
        let line = self.line_at(y)?;
        let cell = self.cell_at(line, x)?;
        // source_of returns segment starts (source span boundaries — char
        // boundaries) for snapped segments and 1:1 linear offsets inside
        // them; the caller snaps against the real source text if needed.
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
            let mut first: Option<&Cell> = None;
            let mut last: Option<&Cell> = None;
            for cell in &line.cells {
                if cell.flat.end > start && cell.flat.start < end {
                    if first.is_none() {
                        first = Some(cell);
                    }
                    last = Some(cell);
                }
            }
            if let (Some(first), Some(last)) = (first, last) {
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
