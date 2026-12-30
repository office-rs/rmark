//! Progressive layout: lay the blocks intersecting the viewport first,
//! leave the tail `Pending`, and extend it in budgeted steps. Already-laid
//! prefixes never move (same width ⇒ same y accumulation), so a stepped
//! layout converges to exactly the full one.
//!
//! Both entry points thread `mode` + `opts` into the same `layout_blocks`
//! the full path uses, so `Mode::LivePreview`'s focus block (a
//! `BlockContent::SourceBlock`) is honored here too — including a focus
//! beyond the first prefix, which becomes the focus block only when its
//! slice is laid. There is no block cache yet; if one lands, its key must
//! include whether the block is the focus block (`is_focus`), so a block
//! re-lays when focus enters or leaves it.

use crate::block::{BlockContent, LaidBlock};
use crate::document::DocumentLayout;
use crate::text_block::HitTest;
use crate::types::{LayoutOptions, Mode, Rect};
use rmark_doc::Document;
use std::ops::Range;

/// The average laid block height (including gaps) or 48 px when nothing
/// is laid yet.
fn avg_block_height(blocks: &[LaidBlock], laid: usize) -> f32 {
    if laid == 0 {
        return 48.0;
    }
    let span_end = blocks[laid - 1].rect.y1;
    let start = blocks.first().map_or(0.0, |b| b.rect.y0);
    let total = (span_end.max(start + 1.0) - start).max(1.0);
    // The AVERAGE per block (gaps included) — the pending tail is priced
    // per block, so the whole-band height must divide out.
    total / laid as f32
}

/// Append `count` pending placeholder blocks at estimated heights.
fn fill_pending(blocks: &mut Vec<LaidBlock>, count: usize, height: f32, width: f32) {
    let mut y = blocks.last().map_or(0.0, |b| b.rect.y1);
    for _ in 0..count {
        blocks.push(LaidBlock {
            span: 0..0,
            rect: Rect::new(0.0, y, width, y + height),
            content: BlockContent::Pending,
        });
        y += height;
    }
}

impl crate::LayoutEngine {
    /// Lay only the blocks intersecting `visible` (padded by one estimated
    /// block height); everything after stays `Pending`.
    pub fn layout_viewport(
        &mut self,
        doc: &Document,
        width: f32,
        mode: Mode,
        opts: &LayoutOptions,
        visible: Range<f32>,
    ) -> DocumentLayout {
        if mode == Mode::Source {
            // Source lines are cheap; lay them all.
            return self.source_mode_layout(doc, width);
        }
        let theme = self.theme().clone();
        let content_width = DocumentLayout::content_width_for(width, &theme);
        let content_x = (width - content_width) / 2.0;
        let padding = theme.layout.viewport_padding;
        let image_sizes = self.image_sizes.clone();

        // Walk estimated heights until past the visible bottom; lay that
        // whole prefix.
        let mut estimate_y = padding;
        let est_height = 48.0f32;
        let mut count = 0usize;
        for node in doc.blocks() {
            estimate_y += crate::document::gap_before_pub(&node.kind, None, &theme);
            let block_top = estimate_y;
            estimate_y += est_height;
            count += 1;
            if block_top > visible.end + est_height {
                count -= 1;
                break;
            }
        }
        if count == 0 && !doc.blocks().is_empty() {
            count = 1;
        }

        let blocks = crate::document::layout_blocks(
            self.fonts(),
            &theme,
            doc,
            doc.blocks().get(..count).unwrap_or(doc.blocks()),
            0,
            content_x,
            padding,
            content_width,
            mode,
            opts,
            &image_sizes,
        );
        let avg = avg_block_height(&blocks, blocks.len());
        let mut all = blocks;
        let pending = doc.blocks().len().saturating_sub(all.len());
        fill_pending(&mut all, pending, avg, width);
        let laid = all.len() - pending;
        let total_height = if pending > 0 {
            all.get(laid.saturating_sub(1)).map_or(avg, |b| b.rect.y1) + pending as f32 * avg
        } else {
            all.last().map_or(padding * 2.0, |b| b.rect.y1 + padding)
        };
        DocumentLayout {
            laid,
            pending: pending > 0,
            blocks: all,
            total_height,
            width,
            content_x,
            content_width,
            mode,
        }
    }

    /// Lay up to `budget` more blocks from the first pending one,
    /// recomputing y. Returns whether the tail is still pending.
    pub fn layout_step(
        &mut self,
        layout: &mut DocumentLayout,
        doc: &Document,
        width: f32,
        opts: &LayoutOptions,
        budget: usize,
    ) -> bool {
        if !layout.pending {
            return false;
        }
        let theme = self.theme().clone();
        let content_width = DocumentLayout::content_width_for(width, &theme);
        let content_x = (width - content_width) / 2.0;
        let padding = theme.layout.viewport_padding;
        let image_sizes = self.image_sizes.clone();

        let laid = layout.laid.min(doc.blocks().len());
        let end = (laid + budget.max(1)).min(doc.blocks().len());

        // The y the slice starts from — `layout_blocks` adds the rhythm
        // gap itself, exactly like the full layout pass.
        let y = if laid > 0 {
            layout.blocks[laid - 1].rect.y1
        } else {
            padding
        };

        let new_blocks = crate::document::layout_blocks(
            self.fonts(),
            &theme,
            doc,
            doc.blocks().get(laid..end).unwrap_or(&[]),
            0,
            content_x,
            y,
            content_width,
            layout.mode,
            opts,
            &image_sizes,
        );
        let total_blocks = doc.blocks().len();
        let mut blocks: Vec<LaidBlock> = std::mem::take(&mut layout.blocks);
        blocks.truncate(laid);
        blocks.extend(new_blocks);
        let avg = avg_block_height(&blocks, blocks.len().max(1));
        let pending = total_blocks.saturating_sub(blocks.len());
        fill_pending(&mut blocks, pending, avg, width);
        let laid_count = blocks.len() - pending;
        let total_height = if pending > 0 {
            blocks
                .get(laid_count.saturating_sub(1))
                .map_or(avg, |b| b.rect.y1)
                + pending as f32 * avg
        } else {
            blocks.last().map_or(padding * 2.0, |b| b.rect.y1 + padding)
        };
        layout.blocks = blocks;
        layout.laid = laid_count;
        layout.pending = pending > 0;
        layout.total_height = total_height;
        layout.pending
    }
}

impl DocumentLayout {
    /// The union of the spans of blocks intersecting the y range.
    pub fn visible_source_range(&self, y: Range<f32>) -> Range<usize> {
        let mut start: Option<usize> = None;
        let mut end: Option<usize> = None;
        for block in &self.blocks {
            if block.rect.y1 > y.start && block.rect.y0 < y.end {
                start = Some(match start {
                    Some(s) => s.min(block.span.start),
                    None => block.span.start,
                });
                end = Some(match end {
                    Some(e) => e.max(block.span.end),
                    None => block.span.end,
                });
            }
        }
        match (start, end) {
            (Some(s), Some(e)) => s..e,
            _ => 0..0,
        }
    }

    /// The y of the block holding `source` (its top edge).
    pub fn y_of_source(&self, source: usize) -> Option<f32> {
        self.blocks
            .iter()
            .find(|block| block.span.contains(&source))
            .map(|block| block.rect.y0)
    }

    /// Estimated total height while a pending tail remains: laid height
    /// plus remaining blocks at the average laid height; the true height
    /// once complete.
    pub fn estimate_total_height(&self) -> f32 {
        if !self.pending {
            return self.total_height;
        }
        let laid = self.laid;
        let avg = if laid > 0 {
            avg_block_height(&self.blocks, laid)
        } else {
            48.0
        };
        let remaining = self.blocks.len().saturating_sub(laid);
        let base = self
            .blocks
            .get(laid.saturating_sub(1))
            .map_or(0.0, |b| b.rect.y1);
        base + remaining as f32 * avg
    }
}

/// Document-level HitTest: pick the block by y, then its own geometry.
impl HitTest for DocumentLayout {
    fn hit(&self, x: f32, y: f32) -> Option<usize> {
        self.hit_test(x, y)
    }

    fn rect_of(&self, source: usize) -> Option<Rect> {
        DocumentLayout::rect_of(self, source)
    }

    fn line_rects(&self, range: &Range<usize>) -> Vec<Rect> {
        DocumentLayout::line_rects(self, range)
    }
}
