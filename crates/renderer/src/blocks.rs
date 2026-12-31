//! Per-block drawing: text lines (glyphs + cell backgrounds + link
//! underlines + strikes), code blocks (rounded bg + clip), quotes
//! (border), tables (header bg + cell strokes), rules, images, checkboxes,
//! footnotes. Coordinates arrive document-side and leave viewport-side.

use crate::{color_of, theme_color};
use imaging::Painter;
use kurbo::Shape;
use rmark_layout::{BlockContent, Cell, LaidBlock, PlacedLine, Rect, TextBlock};
use rmark_theme::Theme;
use std::collections::HashMap;

/// One draw pass's shared context: viewport, chrome and the image store.
pub(crate) struct DrawCtx<'a> {
    pub theme: &'a Theme,
    pub viewport: &'a crate::Viewport,
    pub chrome: &'a crate::Chrome,
    pub images: &'a HashMap<String, peniko::ImageData>,
}

impl DrawCtx<'_> {
    fn vx(&self, x: f32) -> f64 {
        f64::from(x - self.viewport.scroll_x)
    }

    fn vy(&self, y: f32) -> f64 {
        f64::from(y - self.viewport.scroll_y)
    }

    fn vy_f32(&self, y: f32) -> f32 {
        y - self.viewport.scroll_y
    }

    pub(crate) fn rect(&self, rect: Rect) -> kurbo::Rect {
        kurbo::Rect::new(
            self.vx(rect.x0),
            self.vy(rect.y0),
            self.vx(rect.x1),
            self.vy(rect.y1),
        )
    }

    fn color(&self, token: impl Fn(&Theme) -> rmark_theme::Color) -> peniko::Color {
        theme_color(self.theme, token)
    }
}

/// Draw every visible block (viewport culling: the block must overlap the
/// scrolled viewport band).
pub(crate) fn draw_visible_blocks(
    p: &mut Painter<'_>,
    ctx: &DrawCtx<'_>,
    layout: &rmark_layout::DocumentLayout,
) {
    let bottom = ctx.viewport.scroll_y + ctx.viewport.height;
    for block in &layout.blocks {
        if block.rect.y1 > ctx.viewport.scroll_y && block.rect.y0 < bottom {
            draw_block(p, ctx, block, false, None);
        }
    }
}

/// Whether a piece lies entirely outside the clip's y range and must skip
/// (ruling P15's glyph-level skip: page scenes carry only their slice's
/// glyphs). `None` clips draw whole. Exact float comparisons — the
/// paginator's piece rects chain exactly at cut points, so no epsilon is
/// needed.
fn outside_y(clip: Option<kurbo::Rect>, rect: Rect) -> bool {
    match clip {
        None => false,
        Some(clip) => clip.y1 <= f64::from(rect.y0) || clip.y0 >= f64::from(rect.y1),
    }
}

/// Draw one laid block. `clip` is the visited piece's y range in document
/// coordinates (the `SliceItem` range when the caller renders one page of
/// a split block); `None` draws the block whole — the screen path's
/// behavior, unchanged. Line-level draws (text lines, code lines, table
/// rows, list items, quote children) SKIP pieces outside the clip's y
/// range; block-level fills (code background, quote border) still draw for
/// the visiting piece and are cut visually by the caller's per-item clip.
///
/// The `dy` offset the task brief sketched is deliberately dropped: the
/// page translation rides the `DrawCtx` viewport (ruling P15/P17), and the
/// only other y-shifting caller (SourceBlock below) already shifts via a
/// local viewport — no caller needs an extra offset. The pre-existing
/// `in_quote` parameter stays: quote children pick their text color by it.
pub(crate) fn draw_block(
    p: &mut Painter<'_>,
    ctx: &DrawCtx<'_>,
    block: &LaidBlock,
    in_quote: bool,
    clip: Option<kurbo::Rect>,
) {
    // A block entirely outside the clip's y band paints nothing, its
    // nested fills included.
    if outside_y(clip, block.rect) {
        return;
    }
    match &block.content {
        BlockContent::Paragraph(text) => draw_text_block(p, ctx, text, in_quote, None, clip),
        BlockContent::Heading { text, .. } => draw_text_block(p, ctx, text, in_quote, None, clip),
        BlockContent::Code(code) => draw_code_like(p, ctx, &code.rect, &code.lines, None, clip),
        BlockContent::Html(code) => {
            // Raw html renders dimmed (spec §5.9).
            let muted = ctx.color(|t| t.colors.muted);
            draw_code_like(p, ctx, &code.rect, &code.lines, Some(muted), clip);
        }
        BlockContent::List(list) => {
            let muted = ctx.color(|t| t.colors.muted);
            for marker in &list.markers {
                if outside_y(clip, marker.rect) {
                    continue;
                }
                draw_line_glyphs(p, ctx, marker, Some(muted), false);
            }
            for (i, checkbox) in list.checkboxes.iter().enumerate() {
                if let Some(rect) = checkbox {
                    if outside_y(clip, *rect) {
                        continue;
                    }
                    let checked = list.checkbox_checked.get(i).copied().unwrap_or(false);
                    draw_checkbox(p, ctx, *rect, checked);
                }
            }
            for item in &list.items {
                draw_block(p, ctx, item, in_quote, clip);
            }
        }
        BlockContent::Quote { border, children } => {
            // Zero-width wrappers (multi-child list items) paint nothing.
            if border.width() > 0.0 {
                p.fill_rect(ctx.rect(*border), ctx.color(|t| t.colors.quote_border));
            }
            for child in children {
                draw_block(p, ctx, child, true, clip);
            }
        }
        BlockContent::SourceBlock(children) => {
            // The focus block's source lines share the block's document x
            // but carry a local y (top = 0); shift the draw context's
            // scroll origin by the block's top edge so they paint at the
            // block's document position, through the SAME plain-line path
            // source-mode blocks draw with. Source blocks never split, so
            // the clip is None in practice; shift it into the block's
            // local coordinates anyway for correctness.
            let local = crate::Viewport {
                scroll_y: ctx.viewport.scroll_y - block.rect.y0,
                ..*ctx.viewport
            };
            let local_ctx = DrawCtx {
                theme: ctx.theme,
                viewport: &local,
                chrome: ctx.chrome,
                images: ctx.images,
            };
            let local_clip = clip.map(|c| {
                kurbo::Rect::new(
                    c.x0,
                    c.y0 - f64::from(block.rect.y0),
                    c.x1,
                    c.y1 - f64::from(block.rect.y0),
                )
            });
            for child in children {
                draw_block(p, &local_ctx, child, false, local_clip);
            }
        }
        BlockContent::Table(table) => draw_table(p, ctx, table, clip),
        BlockContent::Rule { line } => {
            p.fill_rect(ctx.rect(*line), ctx.color(|t| t.colors.hr));
        }
        BlockContent::Image(image) => draw_image(p, ctx, image),
        BlockContent::Footnote {
            marker, children, ..
        } => {
            let muted = ctx.color(|t| t.colors.muted);
            if let Some(marker) = marker {
                if !outside_y(clip, marker.rect) {
                    draw_line_glyphs(p, ctx, marker, Some(muted), false);
                }
            }
            for child in children {
                draw_block(p, ctx, child, false, clip);
            }
        }
        BlockContent::Hidden | BlockContent::Pending => {}
    }
}

fn draw_table(
    p: &mut Painter<'_>,
    ctx: &DrawCtx<'_>,
    table: &rmark_layout::TableLayout,
    clip: Option<kurbo::Rect>,
) {
    for row in &table.rows {
        if outside_y(clip, row.rect) {
            continue;
        }
        if row.is_head {
            p.fill_rect(ctx.rect(row.rect), ctx.color(|t| t.colors.table_header_bg));
        }
        let border_width = f64::from(ctx.theme.spacing.table_border_width);
        for cell in &row.cells {
            let path = ctx.rect(cell.rect).to_path(0.25);
            p.stroke(
                &path,
                &kurbo::Stroke::new(border_width),
                ctx.color(|t| t.colors.table_border),
            )
            .draw();
        }
        for cell in &row.cells {
            draw_block(p, ctx, cell, false, clip);
        }
    }
}

/// A paragraph/heading body: cell backgrounds, underlines, strikes, then
/// glyphs. Lines outside the clip's y range skip whole (cells, underlines,
/// strikes and glyphs ride their line).
fn draw_text_block(
    p: &mut Painter<'_>,
    ctx: &DrawCtx<'_>,
    text: &TextBlock,
    in_quote: bool,
    color_override: Option<peniko::Color>,
    clip: Option<kurbo::Rect>,
) {
    for line in &text.lines {
        if outside_y(clip, line.rect) {
            continue;
        }
        for cell in &line.cells {
            if cell.style.code {
                draw_code_cell_bg(p, ctx, line, cell);
            }
        }
        draw_link_underlines(p, ctx, line, text, ctx.chrome);
        draw_strikes(p, ctx, line);
        draw_line_glyphs(p, ctx, line, color_override, in_quote);
    }
}

/// Inline code cell: rounded background with side padding.
fn draw_code_cell_bg(p: &mut Painter<'_>, ctx: &DrawCtx<'_>, line: &PlacedLine, cell: &Cell) {
    let pad = f64::from(ctx.theme.spacing.code_inline_padding_x);
    let rect = kurbo::Rect::new(
        ctx.vx(cell.x) - pad,
        ctx.vy(line.rect.y0),
        ctx.vx(cell.x + cell.advance) + pad,
        ctx.vy(line.rect.y1),
    );
    let radius = f64::from(ctx.theme.spacing.code_block_radius.min(4.0));
    p.fill(
        kurbo::RoundedRect::from_rect(rect, radius),
        ctx.color(|t| t.colors.code_bg),
    )
    .draw();
}

/// Link cells: underline at baseline + 2, width 1 — 2 under the hover.
fn draw_link_underlines(
    p: &mut Painter<'_>,
    ctx: &DrawCtx<'_>,
    line: &PlacedLine,
    text: &TextBlock,
    chrome: &crate::Chrome,
) {
    for cell in &line.cells {
        if !cell.style.link {
            continue;
        }
        let source = text.flat.source_of(cell.flat.start);
        let hovered = chrome
            .hover_link
            .as_ref()
            .is_some_and(|range| range.contains(&source) || range.start == source);
        let width = if hovered { 2.0 } else { 1.0 };
        let y = ctx.vy_f32(line.baseline) + 2.0;
        stroke_line(
            p,
            ctx,
            (ctx.vx(cell.x), f64::from(y)),
            (ctx.vx(cell.x + cell.advance), f64::from(y)),
            width,
            ctx.color(|t| t.colors.link),
        );
    }
}

/// Strike cells: a line at baseline − 0.3 × font size.
fn draw_strikes(p: &mut Painter<'_>, ctx: &DrawCtx<'_>, line: &PlacedLine) {
    for cell in &line.cells {
        if cell.style.strike {
            let y = ctx.vy_f32(line.baseline - cell.style.font_size * 0.3);
            stroke_line(
                p,
                ctx,
                (ctx.vx(cell.x), f64::from(y)),
                (ctx.vx(cell.x + cell.advance), f64::from(y)),
                1.0,
                ctx.color(|t| t.colors.text),
            );
        }
    }
}

/// The glyphs of one line: one `Draw::GlyphRun` per styled run. Glyphs
/// already carry absolute document x and line-relative y.
fn draw_line_glyphs(
    p: &mut Painter<'_>,
    ctx: &DrawCtx<'_>,
    line: &PlacedLine,
    color_override: Option<peniko::Color>,
    in_quote: bool,
) {
    for run in &line.runs {
        let color = color_override.unwrap_or_else(|| color_of(&run.style, ctx.theme, in_quote));
        let font = peniko::FontData::new(run.run.font.data.clone(), run.run.font.index);
        let embolden = if run.synthetic_bold {
            kurbo::Vec2::new(f64::from(run.run.font_size / 24.0), 0.0)
        } else {
            kurbo::Vec2::ZERO
        };
        // Footnote text rises: superscript shift.
        let shift = if run.style.footnote {
            run.run.font_size * 0.35
        } else {
            0.0
        };
        let glyphs: Vec<imaging::record::Glyph> = run
            .run
            .glyphs
            .iter()
            .map(|glyph| imaging::record::Glyph {
                id: glyph.id,
                x: glyph.x - ctx.viewport.scroll_x,
                y: ctx.vy_f32(line.rect.y0) + glyph.y - shift,
            })
            .collect();
        p.glyphs(&font, color)
            .font_size(run.run.font_size)
            .font_embolden(embolden)
            .draw(&peniko::Style::Fill(peniko::Fill::NonZero), &glyphs);
    }
}

/// The IME preedit line at the caret (appendix E-5): the shaped line
/// translated so its rect's top-left lands on `at`'s top-left, plus a 1 px
/// underline two px below the baseline in the run's text color. Coordinates
/// are viewport-space (the component reports the caret after scroll).
pub(crate) fn draw_preedit(p: &mut Painter<'_>, ctx: &DrawCtx<'_>, preedit: &crate::PreeditChrome) {
    let line = &preedit.line;
    let dx = preedit.at.x0 - line.rect.x0;
    let dy = preedit.at.y0 - line.rect.y0;
    for run in &line.runs {
        let color = color_of(&run.style, ctx.theme, false);
        let font = peniko::FontData::new(run.run.font.data.clone(), run.run.font.index);
        let embolden = if run.synthetic_bold {
            kurbo::Vec2::new(f64::from(run.run.font_size / 24.0), 0.0)
        } else {
            kurbo::Vec2::ZERO
        };
        let glyphs: Vec<imaging::record::Glyph> = run
            .run
            .glyphs
            .iter()
            .map(|glyph| imaging::record::Glyph {
                id: glyph.id,
                x: glyph.x + dx,
                y: glyph.y + dy,
            })
            .collect();
        p.glyphs(&font, color)
            .font_size(run.run.font_size)
            .font_embolden(embolden)
            .draw(&peniko::Style::Fill(peniko::Fill::NonZero), &glyphs);
    }
    let underline_color = line.runs.first().map_or_else(
        || theme_color(ctx.theme, |t| t.colors.text),
        |run| color_of(&run.style, ctx.theme, false),
    );
    let underline = kurbo::Rect::new(
        f64::from(line.rect.x0 + dx),
        f64::from(line.baseline + dy + 2.0),
        f64::from(line.rect.x1 + dx),
        f64::from(line.baseline + dy + 3.0),
    );
    p.fill_rect(underline, underline_color);
}

/// The text caret (appendix E-4): a 2 px wide bar over the caret
/// rectangle's full height, in the text color. Viewport coordinates.
pub(crate) fn draw_caret(p: &mut Painter<'_>, ctx: &DrawCtx<'_>, at: &Rect) {
    let rect = kurbo::Rect::new(
        f64::from(at.x0),
        f64::from(at.y0),
        f64::from(at.x0 + 2.0),
        f64::from(at.y1),
    );
    p.fill_rect(rect, theme_color(ctx.theme, |t| t.colors.text));
}

/// A code block / shown html block: rounded background, content clip, then
/// the lines (never wrapped, so one pass per line). Lines outside the
/// clip's y range skip; the background still paints for the visiting piece
/// (the caller's per-item clip cuts it at the page edge).
fn draw_code_like(
    p: &mut Painter<'_>,
    ctx: &DrawCtx<'_>,
    rect: &Rect,
    lines: &[PlacedLine],
    color_override: Option<peniko::Color>,
    clip: Option<kurbo::Rect>,
) {
    let radius = f64::from(ctx.theme.spacing.code_block_radius);
    let outer = ctx.rect(*rect);
    p.fill(
        kurbo::RoundedRect::from_rect(outer, radius),
        ctx.color(|t| t.colors.code_bg),
    )
    .draw();
    p.push_fill_clip(outer);
    for line in lines {
        if outside_y(clip, line.rect) {
            continue;
        }
        draw_line_glyphs(p, ctx, line, color_override, false);
    }
    p.pop_clip();
}

/// One image: the decoded bitmap scaled into the rect, or the placeholder
/// with its border; alt text renders muted inside.
fn draw_image(p: &mut Painter<'_>, ctx: &DrawCtx<'_>, image: &rmark_layout::ImageLayout) {
    let rect = ctx.rect(image.rect);
    let mut placeholder = true;
    if let Some(img) = ctx.images.get(&image.url) {
        let (iw, ih) = (f64::from(img.width), f64::from(img.height));
        if iw > 0.0 && ih > 0.0 {
            placeholder = false;
            let transform = kurbo::Affine::translate((rect.x0, rect.y0))
                * kurbo::Affine::scale_non_uniform(rect.width() / iw, rect.height() / ih);
            p.draw_image(img, transform);
        }
    }
    if placeholder {
        let radius = f64::from(ctx.theme.spacing.code_block_radius);
        let rounded = kurbo::RoundedRect::from_rect(rect, radius);
        p.fill(rounded, ctx.color(|t| t.colors.image_placeholder_bg))
            .draw();
        let path = rounded.to_path(0.25);
        p.stroke(
            &path,
            &kurbo::Stroke::new(1.0),
            ctx.color(|t| t.colors.image_placeholder_border),
        )
        .draw();
    }
    if let Some(alt) = &image.alt {
        let muted = ctx.color(|t| t.colors.muted);
        draw_line_glyphs(p, ctx, alt, Some(muted), false);
    }
}

/// A task checkbox: square outline; a checked item draws the check path
/// (plan Task 14: kurbo BezPath).
fn draw_checkbox(p: &mut Painter<'_>, ctx: &DrawCtx<'_>, rect: Rect, checked: bool) {
    let path = ctx.rect(rect).to_path(0.25);
    p.stroke(
        &path,
        &kurbo::Stroke::new(1.0),
        ctx.color(|t| t.colors.checkbox_border),
    )
    .draw();
    if checked {
        let check = kurbo::BezPath::from_vec(vec![
            kurbo::PathEl::MoveTo(kurbo::Point::new(
                ctx.vx(rect.x0 + rect.width() * 0.2),
                ctx.vy(rect.y0 + rect.height() * 0.55),
            )),
            kurbo::PathEl::LineTo(kurbo::Point::new(
                ctx.vx(rect.x0 + rect.width() * 0.45),
                ctx.vy(rect.y0 + rect.height() * 0.8),
            )),
            kurbo::PathEl::LineTo(kurbo::Point::new(
                ctx.vx(rect.x0 + rect.width() * 0.8),
                ctx.vy(rect.y0 + rect.height() * 0.2),
            )),
        ]);
        p.stroke(
            &check,
            &kurbo::Stroke::new(1.5),
            ctx.color(|t| t.colors.text),
        )
        .draw();
    }
}

/// A helper for straight strokes in viewport coordinates (f64).
#[allow(clippy::too_many_arguments)]
fn stroke_line(
    p: &mut Painter<'_>,
    _ctx: &DrawCtx<'_>,
    from: (f64, f64),
    to: (f64, f64),
    width: f32,
    color: peniko::Color,
) {
    let path = kurbo::BezPath::from_vec(vec![
        kurbo::PathEl::MoveTo(kurbo::Point::new(from.0, from.1)),
        kurbo::PathEl::LineTo(kurbo::Point::new(to.0, to.1)),
    ]);
    p.stroke(&path, &kurbo::Stroke::new(f64::from(width)), color)
        .draw();
}
