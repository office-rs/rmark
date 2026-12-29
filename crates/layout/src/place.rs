//! Line placement: turn a `LinePlan` plus the shaped text into positioned
//! runs, per-cluster cells and the line's rectangle. Pure geometry — no
//! parsing, no colors.

use crate::inline::{FlatRun, FlatText};
use crate::types::{FontRole, LinePlan, Rect, RunStyle};
use rmark_theme::Theme;

/// One drawable glyph stretch: a shaped run's glyphs repositioned to the
/// line baseline, with the resolved style of the FlatRun that produced it.
///
/// `GlyphRun` carries no `PartialEq`; equality means identical positioned
/// glyphs, font identity (by blob id + index) and style.
#[derive(Debug, Clone)]
pub struct StyledRun {
    pub run: office_rs_fonts::GlyphRun,
    pub style: RunStyle,
    pub synthetic_bold: bool,
}

impl PartialEq for StyledRun {
    fn eq(&self, other: &Self) -> bool {
        self.style == other.style
            && self.synthetic_bold == other.synthetic_bold
            && self.run.font_size == other.run.font_size
            && self.run.font.data.id() == other.run.font.data.id()
            && self.run.font.index == other.run.font.index
            && self.run.glyphs.len() == other.run.glyphs.len()
            && self
                .run
                .glyphs
                .iter()
                .zip(other.run.glyphs.iter())
                .all(|(a, b)| a.id == b.id && a.x == b.x && a.y == b.y && a.advance == b.advance)
    }
}

/// One placed cluster: its flat byte range, pen x, advance and style.
#[derive(Debug, Clone, PartialEq)]
pub struct Cell {
    pub flat: std::ops::Range<usize>,
    pub x: f32,
    pub advance: f32,
    pub style: RunStyle,
}

/// A placed line: rectangle, baseline, drawable runs and cells.
#[derive(Debug, Clone, PartialEq)]
pub struct PlacedLine {
    pub rect: Rect,
    pub baseline: f32,
    pub runs: Vec<StyledRun>,
    pub cells: Vec<Cell>,
    pub hard_break: bool,
}

/// The style of the FlatRun containing `at` (runs are sorted and
/// disjoint; a gap falls back to body style rather than panic).
pub(crate) fn style_at(runs: &[FlatRun], at: usize) -> RunStyle {
    let idx = runs
        .partition_point(|run| run.range.start <= at)
        .saturating_sub(1);
    runs.get(idx)
        .filter(|run| run.range.contains(&at))
        .map_or(RunStyle::body(16.0), |run| run.style)
}

/// Vertical metrics of one placed line: `(line_height, baseline_offset)`
/// from its runs' metrics and the theme's role multiplier (role = majority
/// of the line's cells, at least body).
pub fn line_metrics(
    shaped: &office_rs_fonts::ShapedText,
    plan: &LinePlan,
    flat: &FlatText,
    theme: &Theme,
) -> (f32, f32) {
    let mut ascent = 0.0f32;
    let mut descent = 0.0f32;
    let mut run_line_height = 0.0f32;
    let mut body_cells = 0usize;
    let mut heading_cells = 0usize;
    let mut code_cells = 0usize;
    for &(r, c) in &plan.cells {
        let Some(run) = shaped.runs.get(r) else {
            continue;
        };
        let Some(cluster) = run.clusters.get(c) else {
            continue;
        };
        ascent = ascent.max(run.metrics.ascender);
        descent = descent.max(-run.metrics.descender);
        run_line_height = run_line_height.max(run.metrics.line_height);
        match style_at(&flat.runs, cluster.text_range.start).role {
            FontRole::Body => body_cells += 1,
            FontRole::Heading => heading_cells += 1,
            FontRole::Code => code_cells += 1,
        }
    }
    let natural = ascent + descent;
    let role = if heading_cells > body_cells && heading_cells >= code_cells {
        FontRole::Heading
    } else if code_cells > body_cells && code_cells > heading_cells {
        FontRole::Code
    } else {
        FontRole::Body
    };
    let multiplier = match role {
        FontRole::Body => theme.line_heights.body,
        FontRole::Heading => theme.line_heights.heading,
        FontRole::Code => theme.line_heights.code,
    };
    let line_height = (run_line_height * multiplier).max(natural);
    let baseline_offset = ascent + (line_height - natural).max(0.0) / 2.0;
    (line_height, baseline_offset)
}

/// Place one line at `(x0, y0)` with `line_height`, aligned within
/// `width`. Cells are per-cluster; adjacent clusters of the same shaped
/// run merge into one `StyledRun` whose glyphs carry absolute x and the
/// shared baseline in y.
#[allow(clippy::too_many_arguments)]
pub fn place_line(
    plan: &LinePlan,
    shaped: &office_rs_fonts::ShapedText,
    flat: &FlatText,
    x0: f32,
    y0: f32,
    line_height: f32,
    align: rmark_doc::Alignment,
    width: f32,
) -> PlacedLine {
    // The baseline only needs the natural metrics — the role multiplier
    // already went into the caller's `line_height`.
    let mut ascent = 0.0f32;
    let mut descent = 0.0f32;
    for &(r, _) in &plan.cells {
        if let Some(run) = shaped.runs.get(r) {
            ascent = ascent.max(run.metrics.ascender);
            descent = descent.max(-run.metrics.descender);
        }
    }
    let natural = ascent + descent;
    let baseline_offset = ascent + (line_height - natural).max(0.0) / 2.0;
    let baseline = y0 + baseline_offset;
    let line_advance = plan.advance;
    let pen_origin = match align {
        rmark_doc::Alignment::Center => x0 + (width - line_advance) / 2.0,
        rmark_doc::Alignment::Right => x0 + width - line_advance,
        // Left and the (meaningless in layout) None both start at x0.
        rmark_doc::Alignment::Left | rmark_doc::Alignment::None => x0,
    };

    let mut runs: Vec<StyledRun> = Vec::new();
    let mut cells: Vec<Cell> = Vec::new();
    let mut x = pen_origin;
    let mut current_run: Option<usize> = None;
    for &(r, c) in &plan.cells {
        let Some(run) = shaped.runs.get(r) else {
            continue;
        };
        let Some(cluster) = run.clusters.get(c) else {
            continue;
        };
        let style = style_at(&flat.runs, cluster.text_range.start);
        // Same shaped run, same style → append to the open styled run.
        let continues = current_run == Some(r)
            && runs.last().is_some_and(|last| last.style == style);
        if !continues {
            runs.push(StyledRun {
                run: office_rs_fonts::GlyphRun {
                    font: run.font.clone(),
                    font_size: run.font_size,
                    glyphs: Vec::new(),
                },
                style,
                synthetic_bold: run.synthetic_bold,
            });
            current_run = Some(r);
        }
        if let Some(last) = runs.last_mut() {
            for glyph in &cluster.glyphs {
                last.run.glyphs.push(office_rs_fonts::Glyph {
                    id: glyph.id,
                    x: x + glyph.x,
                    y: baseline_offset + glyph.y,
                    advance: glyph.advance,
                });
            }
        }
        cells.push(Cell {
            flat: cluster.text_range.clone(),
            x,
            advance: cluster.advance,
            style,
        });
        x += cluster.advance;
    }

    let rect = Rect::new(x0, y0, x0 + line_advance, y0 + line_height);
    PlacedLine {
        rect,
        baseline,
        runs,
        cells,
        hard_break: plan.hard_break,
    }
}

/// Byte-range split points handed to the shaper so FlatRun boundaries
/// force glyph-run splits (the SDT sentinel mechanism — see
/// `TextShaper::shape_text_with_styles`).
pub fn split_ranges(runs: &[FlatRun], text_len: usize) -> Vec<std::ops::Range<usize>> {
    let mut bounds: Vec<usize> = runs
        .iter()
        .flat_map(|run| [run.range.start, run.range.end])
        .filter(|&b| b <= text_len)
        .collect();
    bounds.push(text_len);
    bounds.sort_unstable();
    bounds.dedup();
    bounds
        .windows(2)
        .map(|w| w[0]..w[1])
        .filter(|range| !range.is_empty())
        .collect()
}

/// Shape a flat text: per-FlatRun style info plus the split ranges, over
/// the default font at the theme's base size.
pub fn shape_flat(
    stack: &mut crate::FontStack,
    flat: &mut FlatText,
    theme: &Theme,
) -> office_rs_fonts::ShapedText {
    let styles: Vec<office_rs_fonts::RunStyleInfo> = flat
        .runs
        .iter()
        .map(|run| {
            let families = match run.style.role {
                FontRole::Body => Some(theme.fonts.body.clone()),
                FontRole::Heading => {
                    let heading = theme.fonts.heading.clone();
                    // An empty heading list inherits body.
                    if heading.is_empty() {
                        Some(theme.fonts.body.clone())
                    } else {
                        Some(heading)
                    }
                }
                FontRole::Code => Some(theme.fonts.code.clone()),
            };
            office_rs_fonts::RunStyleInfo {
                byte_start: run.range.start,
                byte_end: run.range.end,
                font_size: Some(run.style.font_size),
                bold: run.style.bold,
                italic: run.style.italic,
                underline: run.style.underline,
                strike: run.style.strike,
                font_family: families.filter(|f| !f.is_empty()),
            }
        })
        .collect();
    let splits = split_ranges(&flat.runs, flat.text.len());
    let spec = office_rs_fonts::FontSpec::default().with_size(theme.sizes.base);
    office_rs_fonts::shape_line(stack.shaper(), &flat.text, &spec, &styles, &splits)
}
