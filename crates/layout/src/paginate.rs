//! Page slicing over a finished [`DocumentLayout`] (Plan G, spec §5.1):
//! the document lays once at the page's content width, then `paginate`
//! slices the document's y flow into fixed-height page bands — whole
//! blocks when they fit, cuts at line / row / item / child boundaries
//! when they don't, keep-with-next for orphaned headings, and a
//! continuous cut plus [`PaginateWarning::BlockTallerThanPage`] for a
//! single block taller than a page. Pure geometry: no re-layout, no
//! rendering, no new dependencies (layer 3, `cargo xtask layers`).
//!
//! Ruling P13 (pure y-slicing): the document's own top padding stays
//! inside document y — page 0 simply shows it as extra space under the
//! top margin — and no spacing is ever synthesized at a cut point: a
//! page's top is exactly where the previous page's flow stopped, so the
//! next page's first item always starts at `PageSlice::top`.

use crate::block::{BlockContent, LaidBlock};
use crate::document::DocumentLayout;
use rmark_theme::Theme;
use std::ops::Range;

/// Paper size in px at 96 dpi: A4 is 794 × 1123, Letter 816 × 1056.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PageSize {
    A4,
    Letter,
    /// `(width, height)` in px at 96 dpi.
    Custom(f32, f32),
}

impl PageSize {
    /// The `(width, height)` in px at 96 dpi.
    pub fn dimensions(&self) -> (f32, f32) {
        match self {
            PageSize::A4 => (794.0, 1123.0),
            PageSize::Letter => (816.0, 1056.0),
            PageSize::Custom(width, height) => (*width, *height),
        }
    }
}

/// Page margins in px. The default gives 96 top / bottom and 72 left /
/// right — a 650 × 931 px content area on A4.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Margins {
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    pub left: f32,
}

impl Default for Margins {
    fn default() -> Self {
        Margins {
            top: 96.0,
            right: 72.0,
            bottom: 96.0,
            left: 72.0,
        }
    }
}

/// The page geometry a document is sliced against: paper size plus
/// margins. The caller lays the document at [`PageSpec::content_width`]
/// (`DocumentLayout::content_width_for` plus the theme's viewport
/// paddings), then hands the finished layout to [`paginate`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PageSpec {
    pub size: PageSize,
    pub margins: Margins,
}

impl PageSpec {
    /// The content width: page width minus the side margins.
    pub fn content_width(&self) -> f32 {
        let (width, _) = self.size.dimensions();
        width - self.margins.left - self.margins.right
    }

    /// The content height: page height minus top and bottom margins.
    pub fn content_height(&self) -> f32 {
        let (_, height) = self.size.dimensions();
        height - self.margins.top - self.margins.bottom
    }
}

/// One slice of the laid document assigned to a page. Whole blocks stay
/// `Block`; a block cut by a page boundary re-emits its visited pieces
/// per page at its natural boundaries (text: one `Block` entry per line
/// group, code: `CodeLine`, table: `TableRow`, list: `ListItem`, quote:
/// `QuoteChild`). All `y` ranges are document coordinates.
#[derive(Debug, Clone, PartialEq)]
pub enum SliceItem {
    /// A whole top-level block, or one page's line group of a split
    /// paragraph / heading.
    Block { block: usize, y: Range<f32> },
    /// One table row's slice (`row` indexes `TableLayout.rows`).
    TableRow {
        table: usize,
        row: usize,
        y: Range<f32>,
    },
    /// One code line's slice (`line` indexes `CodeBlockLayout.lines`).
    CodeLine {
        block: usize,
        line: usize,
        y: Range<f32>,
    },
    /// One top-level list item's slice, marker included (`item` indexes
    /// `ListLayout.items`); a tall item contributes one entry per page
    /// visit with the visited y range.
    ListItem {
        list: usize,
        item: usize,
        y: Range<f32>,
    },
    /// One quote child's slice (`child` indexes the quote's children);
    /// a tall child contributes one entry per page visit.
    QuoteChild {
        quote: usize,
        child: usize,
        y: Range<f32>,
    },
}

/// One page: the items whose document y falls in this page's band.
#[derive(Debug, Clone, PartialEq)]
pub struct PageSlice {
    pub index: usize,
    /// The page band's top in document coordinates. Page 0 starts at 0
    /// (the document's own viewport padding rides inside it); every
    /// later page starts exactly where the previous page's flow stopped,
    /// so its first item always starts at `top`.
    pub top: f32,
    pub items: Vec<SliceItem>,
}

/// A non-fatal slicing finding. A single block taller than a page is cut
/// continuously (each page fills to the band bottom at the natural split
/// boundary); the warning names the top-level block, recorded once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PaginateWarning {
    BlockTallerThanPage { block: usize },
}

/// The whole document's page slices. `page_width` / `page_height` are the
/// full paper sizes (content plus margins — ruling P3, consumed by the
/// per-page viewport of the renderer); `content_width` repeats the spec's
/// content width the document must have been laid at; `margins` repeats
/// the spec's margins (ruling P17) so page-scene consumers derive every
/// page-local coordinate from the paginated layout alone — no `PageSpec`
/// parameter downstream.
#[derive(Debug, Clone, PartialEq)]
pub struct PaginatedLayout {
    pub pages: Vec<PageSlice>,
    pub content_width: f32,
    pub page_width: f32,
    pub page_height: f32,
    /// The spec's page margins, stored at paginate time.
    pub margins: Margins,
    pub warnings: Vec<PaginateWarning>,
}

/// The atomic y pieces of a splittable laid block: text lines, code
/// lines, table rows, list items (recursed), quote children (recursed).
/// `None` for the unsplittable kinds — image, rule, footnote, html,
/// source, hidden, pending — which move whole instead of splitting.
fn block_pieces(block: &LaidBlock) -> Option<Vec<Range<f32>>> {
    match &block.content {
        BlockContent::Paragraph(text) | BlockContent::Heading { text, .. } => Some(
            text.lines
                .iter()
                .map(|line| line.rect.y0..line.rect.y1)
                .collect(),
        ),
        BlockContent::Code(code) => Some(
            code.lines
                .iter()
                .map(|line| line.rect.y0..line.rect.y1)
                .collect(),
        ),
        BlockContent::Table(table) => Some(
            table
                .rows
                .iter()
                .map(|row| row.rect.y0..row.rect.y1)
                .collect(),
        ),
        BlockContent::List(list) => Some(list.items.iter().flat_map(element_pieces).collect()),
        BlockContent::Quote { children, .. } => {
            Some(children.iter().flat_map(element_pieces).collect())
        }
        _ => None,
    }
}

/// The atomic pieces of one container element (a list item or a quote
/// child): the element's content pieces, extended to the element's own
/// rect so a piece run covers the element's full visited span — a list
/// item's marker band and a quote's border strip ride the element's
/// first piece. An unsplittable element is one piece over its rect.
fn element_pieces(element: &LaidBlock) -> Vec<Range<f32>> {
    let mut pieces =
        block_pieces(element).unwrap_or_else(|| vec![element.rect.y0..element.rect.y1]);
    if let Some(first) = pieces.first_mut() {
        first.start = first.start.min(element.rect.y0);
    }
    if let Some(last) = pieces.last_mut() {
        last.end = last.end.max(element.rect.y1);
    }
    pieces
}

/// The run of `pieces` fitting into the band `[top, limit]`: pieces
/// already placed on earlier pages (`end <= top`) are skipped, the rest
/// are taken while they end within the band. Returns the piece range
/// `[start, end)` and the cut — `Some(next page's top)` when a piece
/// remains beyond the band, `None` when the run consumed every piece
/// (the block completed within this band). `None` overall when no piece
/// fits (the whole block moves).
fn fitting_prefix(
    pieces: &[Range<f32>],
    top: f32,
    limit: f32,
) -> Option<(usize, usize, Option<f32>)> {
    let mut start = 0;
    while start < pieces.len() && pieces[start].end <= top {
        start += 1;
    }
    let mut end = start;
    while end < pieces.len() && pieces[end].end <= limit {
        end += 1;
    }
    if end == start {
        return None;
    }
    let cut = pieces.get(end).map(|piece| piece.start);
    Some((start, end, cut))
}

/// Whether a sliced block continues on the next page (`Cut` at the next
/// piece's y) or completed within the band (`Completed` — the page keeps
/// filling with the following block).
enum Tail {
    Completed,
    Cut(f32),
}

/// Slice a list's items or a quote's children within the band: each
/// element contributes one entry per page visit, its fitted pieces
/// merged into one y range. Returns the head entries and the tail
/// state; `None` when nothing fits.
fn slice_container(
    elements: &[LaidBlock],
    mut entry: impl FnMut(usize, Range<f32>) -> SliceItem,
    top: f32,
    limit: f32,
) -> Option<(Vec<SliceItem>, Tail)> {
    let mut out: Vec<SliceItem> = Vec::new();
    for (index, element) in elements.iter().enumerate() {
        let mut merged: Option<Range<f32>> = None;
        for piece in element_pieces(element) {
            if piece.end <= top {
                continue; // already placed on an earlier page
            }
            if piece.end <= limit {
                match merged.as_mut() {
                    Some(span) => span.end = piece.end,
                    None => merged = Some(piece.start..piece.end),
                }
            } else {
                // First piece beyond the band: cut here, the element's
                // tail (and everything after) continues on the next page.
                let cut = piece.start;
                if let Some(span) = merged.take() {
                    out.push(entry(index, span));
                }
                return if out.is_empty() {
                    None
                } else {
                    Some((out, Tail::Cut(cut)))
                };
            }
        }
        if let Some(span) = merged.take() {
            out.push(entry(index, span));
        }
    }
    // Every remaining element fit: the block completes within the band.
    if out.is_empty() {
        None
    } else {
        Some((out, Tail::Completed))
    }
}

/// The head slices of a top-level block that crosses `limit` (its
/// already-placed pieces — a re-entry after a cut — are skipped): the
/// entries fitting into the band `[top, limit]` plus the tail state.
/// `None` when no piece of the block fits (the whole block moves to the
/// next page instead of splitting).
fn slice_head(
    block: usize,
    laid: &LaidBlock,
    top: f32,
    limit: f32,
) -> Option<(Vec<SliceItem>, Tail)> {
    match &laid.content {
        BlockContent::Paragraph(text) | BlockContent::Heading { text, .. } => {
            let pieces: Vec<Range<f32>> = text
                .lines
                .iter()
                .map(|line| line.rect.y0..line.rect.y1)
                .collect();
            let (start, end, cut) = fitting_prefix(&pieces, top, limit)?;
            // One entry per page: the visited line group's span.
            let y = pieces[start].start..pieces[end - 1].end;
            Some((
                vec![SliceItem::Block { block, y }],
                cut.map_or(Tail::Completed, Tail::Cut),
            ))
        }
        BlockContent::Code(code) => {
            let pieces: Vec<Range<f32>> = code
                .lines
                .iter()
                .map(|line| line.rect.y0..line.rect.y1)
                .collect();
            let (start, end, cut) = fitting_prefix(&pieces, top, limit)?;
            let items = pieces[start..end]
                .iter()
                .enumerate()
                .map(|(i, y)| SliceItem::CodeLine {
                    block,
                    line: start + i,
                    y: y.clone(),
                })
                .collect();
            Some((items, cut.map_or(Tail::Completed, Tail::Cut)))
        }
        BlockContent::Table(table) => {
            let pieces: Vec<Range<f32>> = table
                .rows
                .iter()
                .map(|row| row.rect.y0..row.rect.y1)
                .collect();
            let (start, end, cut) = fitting_prefix(&pieces, top, limit)?;
            let items = pieces[start..end]
                .iter()
                .enumerate()
                .map(|(i, y)| SliceItem::TableRow {
                    table: block,
                    row: start + i,
                    y: y.clone(),
                })
                .collect();
            Some((items, cut.map_or(Tail::Completed, Tail::Cut)))
        }
        BlockContent::List(list) => slice_container(
            &list.items,
            |item, y| SliceItem::ListItem {
                list: block,
                item,
                y,
            },
            top,
            limit,
        ),
        BlockContent::Quote { children, .. } => slice_container(
            children,
            |child, y| SliceItem::QuoteChild {
                quote: block,
                child,
                y,
            },
            top,
            limit,
        ),
        _ => None,
    }
}

/// Slice a finished [`DocumentLayout`] into pages per `spec`.
///
/// The document must have been laid at `spec.content_width()` (the
/// export pipeline does this via `layout_blocks_full`). Slicing walks
/// the top-level blocks sequentially against one band per page
/// (`[top, top + content_height)` in document coordinates):
///
/// - a block that fits whole emits one `SliceItem::Block`;
/// - a block crossing the band bottom splits at its natural boundary —
///   text at line boundaries (one `Block` entry per page's line group),
///   code per line, tables per row, lists per item (a tall item recurses
///   into its content), quotes per child — and the next page opens
///   exactly at the cut;
/// - image / rule / footnote / html / source / hidden blocks never
///   split: they move whole to the next page;
/// - a whole heading that ends up the last item of a page with content
///   after it is pushed to the next page (keep-with-next);
/// - a single block taller than the page fills each page to the band
///   bottom at the natural boundary and records
///   [`PaginateWarning::BlockTallerThanPage`] once.
///
/// No spacing is synthesized at cut points: a page's `top` is exactly
/// where the previous page's flow stopped, so the next page's first item
/// always starts at `top` (page 0 keeps the document's own viewport
/// padding inside its band). An empty document yields exactly one blank
/// page. `theme` is accepted for interface stability with the spec
/// signature; slicing reads nothing from it. `layout.pending` must be
/// false (the export pipeline lays with `layout_blocks_full`, which
/// never leaves a pending tail). A `spec` with a non-positive content
/// height cannot hold any block: it yields one blank page.
pub fn paginate(layout: &DocumentLayout, spec: &PageSpec, _theme: &Theme) -> PaginatedLayout {
    let content_width = spec.content_width();
    let content_height = spec.content_height();
    let page_width = content_width + spec.margins.left + spec.margins.right;
    let page_height = content_height + spec.margins.top + spec.margins.bottom;
    let mut warnings: Vec<PaginateWarning> = Vec::new();
    if content_height <= 0.0 || layout.total_height <= 0.0 || layout.blocks.is_empty() {
        return PaginatedLayout {
            pages: vec![PageSlice {
                index: 0,
                top: 0.0,
                items: Vec::new(),
            }],
            content_width,
            page_width,
            page_height,
            margins: spec.margins,
            warnings,
        };
    }
    let mut pages: Vec<PageSlice> = Vec::new();
    let mut top = 0.0_f32;
    let mut block_index = 0usize;
    loop {
        let limit = top + content_height;
        let mut items: Vec<SliceItem> = Vec::new();
        // The last whole-placed heading: (block index, item position).
        // Cleared by anything placed after it — keep-with-next only
        // fires when the heading really ends the page.
        let mut last_heading: Option<(usize, usize)> = None;
        let mut page_closed_by_cut = false;
        while block_index < layout.blocks.len() {
            let laid = &layout.blocks[block_index];
            let rect = laid.rect;
            if rect.y0 >= top && rect.y1 <= limit {
                // A fresh block that fits whole: one whole-block entry.
                let position = items.len();
                let heading = matches!(laid.content, BlockContent::Heading { .. });
                items.push(SliceItem::Block {
                    block: block_index,
                    y: rect.y0..rect.y1,
                });
                last_heading = if heading {
                    Some((block_index, position))
                } else {
                    None
                };
                block_index += 1;
                continue;
            }
            if rect.y0 >= top && rect.y0 >= limit {
                break; // nothing of this fresh block fits: it moves whole
            }
            // The block crosses the band bottom (or continues from an
            // earlier page's cut): slice the pieces fitting this band.
            match slice_head(block_index, laid, top, limit) {
                Some((head, tail)) => {
                    if rect.height() > content_height
                        && !warnings
                            .contains(&PaginateWarning::BlockTallerThanPage { block: block_index })
                    {
                        warnings.push(PaginateWarning::BlockTallerThanPage { block: block_index });
                    }
                    items.extend(head);
                    match tail {
                        Tail::Completed => {
                            // The block's tail landed inside the band;
                            // the page keeps filling with the next block.
                            last_heading = None;
                            block_index += 1;
                        }
                        Tail::Cut(cut) => {
                            let index = pages.len();
                            pages.push(PageSlice {
                                index,
                                top,
                                items: std::mem::take(&mut items),
                            });
                            top = cut;
                            page_closed_by_cut = true;
                            break; // re-fill the remainder from the cut
                        }
                    }
                }
                None => {
                    if rect.y0 <= top {
                        // The block cannot fit even a fresh band: one
                        // piece alone is taller than content_height —
                        // most realistically an unsplittable image
                        // taller than the page. Like the continuous-cut
                        // path, place it whole (the renderer clips the
                        // overflow) and record the same
                        // taller-than-page warning, once per block.
                        if !warnings
                            .contains(&PaginateWarning::BlockTallerThanPage { block: block_index })
                        {
                            warnings
                                .push(PaginateWarning::BlockTallerThanPage { block: block_index });
                        }
                        let head_y = rect.y0.max(top);
                        items.push(SliceItem::Block {
                            block: block_index,
                            y: head_y..rect.y1,
                        });
                        last_heading = None;
                        block_index += 1;
                    }
                    break; // the (remainder of the) block moves to the next page
                }
            }
        }
        if page_closed_by_cut {
            continue;
        }
        // Keep-with-next: a whole heading ending the page with content
        // after it moves to the next page, which then opens at its y.
        if let Some((heading, position)) = last_heading {
            if heading + 1 < layout.blocks.len() && layout.blocks[heading].rect.y0 > top {
                items.truncate(position);
                if !items.is_empty() {
                    let index = pages.len();
                    pages.push(PageSlice { index, top, items });
                }
                top = layout.blocks[heading].rect.y0;
                block_index = heading;
                continue;
            }
        }
        if !items.is_empty() {
            let index = pages.len();
            pages.push(PageSlice { index, top, items });
        }
        if block_index >= layout.blocks.len() {
            break;
        }
        // The block that didn't fit opens the next page at its own y.
        top = layout.blocks[block_index].rect.y0;
    }
    PaginatedLayout {
        pages,
        content_width,
        page_width,
        page_height,
        margins: spec.margins,
        warnings,
    }
}
