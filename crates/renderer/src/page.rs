//! Per-page scene composition (Plan G, spec §5.1): one scene per paginated
//! page — page background → content-area clip → the page's slice items →
//! footer. Rendering is a pure function of the laid document, the
//! paginated slices, the theme and the decoded image store; every
//! page-local coordinate is derived from the `PaginatedLayout` alone (its
//! `margins` field, ruling P17) — no `PageSpec` parameter downstream.
//!
//! The doc→page translation IS the viewport (ruling P15): `DrawCtx.vx/vy`
//! subtract scroll_x/scroll_y, so building the viewport with
//! `scroll_x = layout.content_x − margins.left` and
//! `scroll_y = pages[page].top − margins.top` makes the existing draw code
//! produce exact page-local coordinates with zero drawing-code changes.

use crate::blocks::{draw_block, DrawCtx};
use crate::theme_color;
use crate::types::{Chrome, Viewport};
use imaging::Painter;
use rmark_layout::{DocumentLayout, PageSlice, PaginatedLayout, PlacedLine, SliceItem};
use rmark_theme::Theme;
use std::collections::HashMap;
use std::ops::Range;

/// Scene for page number `page`: page background → clip (content area) →
/// each `SliceItem` drawn item by item (within the item, clip again to its
/// y range, translating page.top back) → pop → footer.
///
/// Item structure: consecutive slice items of one top-level block are
/// drawn as ONE `draw_block` call with the merged y range as the skip
/// clip (ruling P15: line-level draws skip out-of-range pieces so each
/// page's scene carries only its own glyphs). A group that is a whole
/// block — a single `SliceItem::Block` spanning the block's full rect —
/// draws with no clip at all, byte-identical to the screen path.
///
/// Cut pieces additionally clip to their visited y range (ruling P18), so
/// straddling fills (code background, quote border) are visually cut at
/// the page edge: the clip spans from the block's own top edge when the
/// block starts on this page (keeping its head chrome — the code block's
/// padding band, the quote's border top — inside the clip) and to the
/// block's own bottom edge when it ends here.
pub fn render_page(
    layout: &DocumentLayout,
    pages: &PaginatedLayout,
    page: usize,
    theme: &Theme,
    images: &HashMap<String, peniko::ImageData>,
    footer: Option<&PlacedLine>,
) -> imaging::record::Scene {
    let slice = &pages.pages[page];
    let mut scene = imaging::record::Scene::default();
    {
        let mut painter = Painter::new(&mut scene);
        let mut p = painter.as_dyn();
        let chrome = Chrome::default();
        // The doc→page translation is the viewport (ruling P15): document
        // x = content_x maps to page x = margins.left, document
        // y = pages[page].top maps to page y = margins.top.
        let viewport = Viewport {
            width: pages.page_width,
            height: pages.page_height,
            scroll_x: layout.content_x - pages.margins.left,
            scroll_y: slice.top - pages.margins.top,
        };
        let ctx = DrawCtx {
            theme,
            viewport: &viewport,
            chrome: &chrome,
            images,
        };

        // 1. The page background — always painted, blank pages included.
        p.fill_rect(page_rect(pages), theme_color(theme, |t| t.colors.bg));

        // 2. The content area: side margins and the page's content height.
        let content_height = pages.page_height - pages.margins.top - pages.margins.bottom;
        let content = kurbo::Rect::new(
            f64::from(pages.margins.left),
            f64::from(pages.margins.top),
            f64::from(pages.margins.left + pages.content_width),
            f64::from(pages.margins.top + content_height),
        );

        // 3. The slice items, grouped per top-level block.
        let band_bottom = slice.top + content_height;
        p.push_fill_clip(content);
        for group in item_groups(slice) {
            let laid = &layout.blocks[group.block];
            let whole =
                group.single_block && group.y.start == laid.rect.y0 && group.y.end == laid.rect.y1;
            if whole {
                // The block fits this page whole: draw it exactly like the
                // screen path — no skip clip, no per-item clip.
                draw_block(&mut p, &ctx, laid, false, None);
                continue;
            }
            // A cut piece: skip-clip the merged visited range, and clip
            // visually to it — extended to the block's own edges where the
            // block starts/ends on this page so head/tail chrome bands
            // (code padding, quote border ends) stay inside the clip.
            let skip = kurbo::Rect::new(
                f64::from(laid.rect.x0),
                f64::from(group.y.start),
                f64::from(laid.rect.x1),
                f64::from(group.y.end),
            );
            let clip_y0 = if laid.rect.y0 >= slice.top {
                laid.rect.y0
            } else {
                group.y.start
            };
            let clip_y1 = if laid.rect.y1 <= band_bottom {
                laid.rect.y1
            } else {
                group.y.end
            };
            let visual = kurbo::Rect::new(
                f64::from(pages.margins.left),
                f64::from(clip_y0 - slice.top + pages.margins.top),
                f64::from(pages.margins.left + pages.content_width),
                f64::from(clip_y1 - slice.top + pages.margins.top),
            );
            p.push_fill_clip(visual);
            draw_block(&mut p, &ctx, laid, false, Some(skip));
            p.pop_clip();
        }
        p.pop_clip();

        // 4. The footer after the content pop — outside the clip, in the
        // bottom margin band.
        if let Some(line) = footer {
            draw_footer(&mut p, theme, pages, line);
        }
    }
    scene
}

/// The full-document viewport a single page's geometry: page paper size,
/// no scroll (the export pipeline's PDF page size / Task 4's per-page
/// frame).
pub fn page_viewport(pages: &PaginatedLayout) -> Viewport {
    Viewport {
        width: pages.page_width,
        height: pages.page_height,
        scroll_x: 0.0,
        scroll_y: 0.0,
    }
}

fn page_rect(pages: &PaginatedLayout) -> kurbo::Rect {
    kurbo::Rect::new(
        0.0,
        0.0,
        f64::from(pages.page_width),
        f64::from(pages.page_height),
    )
}

/// Consecutive slice items of one top-level block, merged into one draw
/// group (items are emitted in document order per page, so a block's
/// items on a page are consecutive). `single_block` marks a group that is
/// exactly one `SliceItem::Block` — whole-block detection additionally
/// checks its y range against the block's rect.
struct ItemGroup {
    block: usize,
    y: Range<f32>,
    single_block: bool,
}

fn item_groups(slice: &PageSlice) -> Vec<ItemGroup> {
    let mut groups: Vec<ItemGroup> = Vec::new();
    for item in &slice.items {
        let (block, y, single_block) = match item {
            SliceItem::Block { block, y } => (*block, y.clone(), true),
            SliceItem::TableRow { table, y, .. } => (*table, y.clone(), false),
            SliceItem::CodeLine { block, y, .. } => (*block, y.clone(), false),
            SliceItem::ListItem { list, y, .. } => (*list, y.clone(), false),
            SliceItem::QuoteChild { quote, y, .. } => (*quote, y.clone(), false),
        };
        match groups.last_mut() {
            Some(last) if last.block == block => {
                last.y.start = last.y.start.min(y.start);
                last.y.end = last.y.end.max(y.end);
                last.single_block = false;
            }
            _ => groups.push(ItemGroup {
                block,
                y,
                single_block,
            }),
        }
    }
    groups
}

/// The footer line (page number, "n / total"): translated so its right
/// edge lands on the content area's right edge, and so its rect top sits
/// at `page_height − margins.bottom + (margins.bottom − line height) / 2`
/// — the bottom margin band's leftover space split evenly above and below
/// the line (the exact placement the plan leaves to the implementer).
/// Painted after the content clip's pop, in the theme's muted color; the
/// text itself is shaped by the caller (Task 4's pipeline).
fn draw_footer(p: &mut Painter<'_>, theme: &Theme, pages: &PaginatedLayout, line: &PlacedLine) {
    let content_right = pages.margins.left + pages.content_width;
    let dx = content_right - line.rect.x1;
    let target_y0 = pages.page_height - pages.margins.bottom
        + (pages.margins.bottom - line.rect.height()) / 2.0;
    let dy = target_y0 - line.rect.y0;
    let muted = theme_color(theme, |t| t.colors.muted);
    for run in &line.runs {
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
        p.glyphs(&font, muted)
            .font_size(run.run.font_size)
            .font_embolden(embolden)
            .draw(&peniko::Style::Fill(peniko::Fill::NonZero), &glyphs);
    }
}
