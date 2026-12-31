//! Unit tests of `paginate`: page slicing rules — whole blocks, line /
//! row / item / child boundary cuts, keep-with-next, taller-than-page
//! continuous cuts, and the no-carried-gap invariant. Every test lays out
//! through `layout_blocks_full` at exactly `spec.content_width()` (plus
//! the viewport paddings, per the test recipe) with the golden fonts.

use super::*;
use crate::test_support::golden_engine;
use rmark_parser::{parse_str, ParseOptions};
use std::collections::HashMap;

/// A4 at the default margins: 650 × 931 px of content.
fn a4() -> PageSpec {
    PageSpec {
        size: PageSize::A4,
        margins: Margins::default(),
    }
}

/// Lay `text` at exactly `spec.content_width()` and slice it. The layout
/// width is padded by the theme's viewport paddings so the laid content
/// width equals the page content width (ruling P12 recipe).
fn paginate_with(
    text: &str,
    spec: &PageSpec,
    images: &HashMap<String, (u32, u32)>,
) -> (DocumentLayout, PaginatedLayout) {
    let theme = rmark_theme::Theme::light();
    let mut engine = golden_engine();
    let doc = parse_str(text, &ParseOptions::default());
    let layout = layout_blocks_full(
        engine.fonts(),
        &theme,
        &doc,
        spec.content_width() + 2.0 * theme.layout.viewport_padding,
        Mode::Rendered,
        &LayoutOptions::default(),
        images,
    );
    assert_eq!(
        layout.content_width,
        spec.content_width(),
        "test recipe: laid content width must equal the page content width"
    );
    let paginated = paginate(&layout, spec, &theme);
    (layout, paginated)
}

fn paginate_doc(text: &str, spec: &PageSpec) -> (DocumentLayout, PaginatedLayout) {
    paginate_with(text, spec, &HashMap::new())
}

/// The top-level block index and document y range of one slice item.
fn item_parts(item: &SliceItem) -> (usize, &std::ops::Range<f32>) {
    match item {
        SliceItem::Block { block, y }
        | SliceItem::CodeLine { block, y, .. }
        | SliceItem::ListItem { list: block, y, .. }
        | SliceItem::QuoteChild {
            quote: block, y, ..
        } => (*block, y),
        SliceItem::TableRow { table, y, .. } => (*table, y),
    }
}

/// Every y range slice items attribute to top-level block `idx`, sorted.
fn raw_parts(paginated: &PaginatedLayout, idx: usize) -> Vec<(f32, f32)> {
    paginated
        .pages
        .iter()
        .flat_map(|page| &page.items)
        .map(item_parts)
        .filter(|(block, _)| *block == idx)
        .map(|(_, y)| (y.start, y.end))
        .collect()
}

/// Assert the y parts attributed to block `idx` are pairwise disjoint and
/// cover exactly `expected` (the coverage invariant, ruling P13).
fn assert_coverage(paginated: &PaginatedLayout, idx: usize, expected: &[(f32, f32)]) {
    let parts = raw_parts(paginated, idx);
    assert!(!parts.is_empty(), "block {idx} has no slice items");
    let mut sorted = parts.clone();
    sorted.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut merged: Vec<(f32, f32)> = Vec::new();
    for (y0, y1) in sorted {
        match merged.last_mut() {
            // parts must chain exactly: touching is fine, overlap is not
            // detectable after merging, so assert strict disjointness here
            Some(last) if y0 < last.1 => {
                panic!(
                    "block {idx}: y parts overlap at {y0}..{y1} inside {:?} (raw {parts:?})",
                    merged.last()
                );
            }
            Some(last) if y0 == last.1 => last.1 = last.1.max(y1),
            _ => merged.push((y0, y1)),
        }
    }
    assert_eq!(&merged, expected, "block {idx} coverage must match exactly");
}

/// Page tops strictly increase and every item stays inside its page band.
fn assert_bands(paginated: &PaginatedLayout, spec: &PageSpec) {
    let ch = spec.content_height();
    for (k, page) in paginated.pages.iter().enumerate() {
        if k > 0 {
            assert!(
                page.top > paginated.pages[k - 1].top,
                "page {k} top {} must exceed page {} top {}",
                page.top,
                k - 1,
                paginated.pages[k - 1].top
            );
        }
        for item in &page.items {
            let (_, y) = item_parts(item);
            assert!(
                y.start >= page.top && y.end <= page.top + ch,
                "page {k} item {item:?} leaves the band {}..{}",
                page.top,
                page.top + ch
            );
        }
    }
}

/// The one page holding block `idx`'s items (it must not be split).
fn page_of_whole(paginated: &PaginatedLayout, idx: usize) -> usize {
    let pages: Vec<usize> = paginated
        .pages
        .iter()
        .filter(|page| page.items.iter().any(|item| item_parts(item).0 == idx))
        .map(|page| page.index)
        .collect();
    assert_eq!(
        pages.len(),
        1,
        "block {idx} must sit whole on one page, found pages {pages:?}"
    );
    pages[0]
}

#[test]
fn empty_document_is_one_blank_page() {
    let spec = a4();
    let (_layout, paginated) = paginate_doc("", &spec);
    assert_eq!(paginated.pages.len(), 1);
    assert_eq!(paginated.pages[0].index, 0);
    assert_eq!(paginated.pages[0].top, 0.0);
    assert!(paginated.pages[0].items.is_empty());
    assert!(paginated.warnings.is_empty());
}

#[test]
fn short_document_fits_one_page_with_margins() {
    let spec = a4();
    let text: String = (0..10)
        .map(|i| format!("paragraph {i}"))
        .collect::<Vec<_>>()
        .join("\n\n");
    let (layout, paginated) = paginate_doc(&text, &spec);
    assert_eq!(paginated.pages.len(), 1);
    assert_eq!(
        paginated.pages[0].items.len(),
        10,
        "one whole-block item per paragraph"
    );
    let top = paginated.pages[0].top;
    let ch = spec.content_height();
    for (i, item) in paginated.pages[0].items.iter().enumerate() {
        let SliceItem::Block { block, y } = item else {
            panic!("whole paragraphs slice as Block items, got {item:?}");
        };
        assert_eq!(*block, i);
        assert_eq!(
            y.clone(),
            layout.blocks[i].rect.y0..layout.blocks[i].rect.y1
        );
        assert!(
            y.start >= top && y.end <= top + ch,
            "item {i} must sit inside the page band"
        );
    }
}

#[test]
fn long_document_splits_at_line_boundaries() {
    let spec = a4();
    let filler = "The quick brown fox jumps over the lazy dog and keeps running through the meadow beyond the hill.";
    let text: String = (0..200)
        .map(|i| format!("{filler} This is paragraph {i}."))
        .collect::<Vec<_>>()
        .join("\n\n");
    let (layout, paginated) = paginate_doc(&text, &spec);
    assert_bands(&paginated, &spec);
    assert!(
        paginated.pages.len() >= 2,
        "200 wrapped paragraphs span several pages, got {}",
        paginated.pages.len()
    );
    let mut split_blocks = 0;
    for idx in 0..layout.blocks.len() {
        let crate::block::BlockContent::Paragraph(body) = &layout.blocks[idx].content else {
            panic!("every block is a paragraph");
        };
        // Coverage: the parts chain exactly onto the block's line span.
        assert_coverage(&paginated, idx, &[(body.rect.y0, body.rect.y1)]);
        let parts = raw_parts(&paginated, idx);
        if parts.len() > 1 {
            split_blocks += 1;
            // Each part starts at a line's y0 and ends at a line's y1.
            let line_starts: Vec<f32> = body.lines.iter().map(|line| line.rect.y0).collect();
            let line_ends: Vec<f32> = body.lines.iter().map(|line| line.rect.y1).collect();
            let mut sorted = parts.clone();
            sorted.sort_by(|a, b| a.0.total_cmp(&b.0));
            for (y0, y1) in &sorted {
                assert!(
                    line_starts.contains(y0),
                    "cut start {y0} must be a line top"
                );
                assert!(line_ends.contains(y1), "cut end {y1} must be a line bottom");
            }
        }
    }
    assert!(
        split_blocks > 0,
        "at least one paragraph must actually split across a page"
    );
}

#[test]
fn keep_with_next_pushes_orphan_heading() {
    let theme = rmark_theme::Theme::light();
    let text = "alpha one\n\nalpha two\n\nalpha three\n\n## Orphan heading\n\nbeta one\n\nbeta two";
    // Probe with the A4 content width, then pick a page height that puts
    // the limit just below the heading: the heading fits page 0's bottom,
    // the next paragraph places nothing — the heading is orphaned.
    let probe_spec = a4();
    let (layout, _) = paginate_doc(text, &probe_spec);
    let heading_index = layout
        .blocks
        .iter()
        .position(|b| matches!(b.content, BlockContent::Heading { .. }))
        .expect("probe layout carries the heading");
    let heading_bottom = layout.blocks[heading_index].rect.y1;
    let spec = PageSpec {
        size: PageSize::Custom(794.0, heading_bottom + 10.0 + 192.0),
        margins: Margins::default(),
    };
    assert_eq!(spec.content_height(), heading_bottom + 10.0);
    let (layout, paginated) = paginate_doc(text, &spec);
    assert_bands(&paginated, &spec);
    let _ = theme;
    let heading_page = page_of_whole(&paginated, heading_index);
    assert!(
        heading_page > 0,
        "the heading must have been pushed off page 0 (the page whose bottom it fit)"
    );
    let pushed = &paginated.pages[heading_page];
    assert_eq!(
        pushed.top, layout.blocks[heading_index].rect.y0,
        "the pushed heading opens the next page exactly at its laid y"
    );
    let first = item_parts(&pushed.items[0]);
    assert_eq!(
        first.0, heading_index,
        "the heading is the pushed page's first item"
    );
    // Acceptance: the heading and the next block's first item share a page.
    let next_index = heading_index + 1;
    assert!(
        pushed
            .items
            .iter()
            .any(|item| item_parts(item).0 == next_index),
        "the paragraph after the heading follows it onto the pushed page"
    );
    // Nothing before the heading moved with it: the earlier page keeps
    // only the paragraphs and no longer shows the heading.
    assert!(!paginated.pages[heading_page - 1]
        .items
        .iter()
        .any(|item| item_parts(item).0 == heading_index));
}

#[test]
fn table_splits_at_rows_and_code_at_lines() {
    let spec = a4();
    let mut rows: Vec<String> = vec!["| alpha | beta |".into(), "|---|---|".into()];
    for i in 0..59 {
        rows.push(format!("| cell r{i} | value v{i} |"));
    }
    let code: String = (0..80)
        .map(|i| format!("line {i} = value;"))
        .collect::<Vec<_>>()
        .join("\n");
    let text = format!("{}\n\n```\n{code}\n```", rows.join("\n"));
    let (layout, paginated) = paginate_doc(&text, &spec);
    assert_bands(&paginated, &spec);
    assert!(paginated.pages.len() >= 2);
    let BlockContent::Table(table) = &layout.blocks[0].content else {
        panic!("block 0 is the table");
    };
    let BlockContent::Code(code_laid) = &layout.blocks[1].content else {
        panic!("block 1 is the code block");
    };
    assert_eq!(table.rows.len(), 60);
    assert_eq!(code_laid.lines.len(), 80);
    // Table rows: each row exactly once, y == the row's rect, cuts only at
    // row boundaries.
    let items: Vec<&SliceItem> = paginated
        .pages
        .iter()
        .flat_map(|page| &page.items)
        .filter(|item| matches!(item, SliceItem::TableRow { table: t, .. } if *t == 0))
        .collect();
    assert_eq!(items.len(), 60, "one TableRow item per row");
    for (row_idx, item) in items.iter().enumerate() {
        let SliceItem::TableRow { table: t, row, y } = item else {
            unreachable!()
        };
        assert_eq!(*t, 0);
        assert_eq!(*row, row_idx, "rows appear in order");
        assert_eq!(
            y.clone(),
            table.rows[row_idx].rect.y0..table.rows[row_idx].rect.y1
        );
    }
    assert_coverage(&paginated, 0, &[(table.rect.y0, table.rect.y1)]);
    // Code lines: each line exactly once, y == the line's rect.
    let code_items: Vec<&SliceItem> = paginated
        .pages
        .iter()
        .flat_map(|page| &page.items)
        .filter(|item| matches!(item, SliceItem::CodeLine { block: b, .. } if *b == 1))
        .collect();
    assert_eq!(code_items.len(), 80, "one CodeLine item per code line");
    for (line_idx, item) in code_items.iter().enumerate() {
        let SliceItem::CodeLine { block: b, line, y } = item else {
            unreachable!()
        };
        assert_eq!(*b, 1);
        assert_eq!(*line, line_idx, "code lines appear in order");
        assert_eq!(
            y.clone(),
            code_laid.lines[line_idx].rect.y0..code_laid.lines[line_idx].rect.y1
        );
    }
    let pad = rmark_theme::Theme::light().spacing.code_padding;
    assert_coverage(
        &paginated,
        1,
        &[(code_laid.rect.y0 + pad, code_laid.rect.y1)],
    );
}

#[test]
fn list_splits_at_items_and_quote_at_children() {
    let spec = a4();
    let items: Vec<String> = (0..40).map(|i| format!("- item {i}")).collect();
    // `>` on its own line keeps ONE quote with separate paragraph children.
    let quote: Vec<String> = (0..30).map(|i| format!("> quoted paragraph {i}")).collect();
    let text = format!("{}\n\n{}", items.join("\n"), quote.join("\n>\n"));
    let (layout, paginated) = paginate_doc(&text, &spec);
    assert_bands(&paginated, &spec);
    assert!(paginated.pages.len() >= 2);
    let BlockContent::List(list) = &layout.blocks[0].content else {
        panic!("block 0 is the list");
    };
    let BlockContent::Quote { children, .. } = &layout.blocks[1].content else {
        panic!("block 1 is the quote");
    };
    assert_eq!(list.items.len(), 40);
    assert_eq!(children.len(), 30);
    // List items: each exactly once with its full rect (marker included).
    let list_items: Vec<&SliceItem> = paginated
        .pages
        .iter()
        .flat_map(|page| &page.items)
        .filter(|item| matches!(item, SliceItem::ListItem { list, .. } if *list == 0))
        .collect();
    assert_eq!(list_items.len(), 40, "one ListItem per item");
    for (item_idx, item) in list_items.iter().enumerate() {
        let SliceItem::ListItem {
            list: l,
            item: i,
            y,
        } = item
        else {
            unreachable!()
        };
        assert_eq!(*l, 0);
        assert_eq!(*i, item_idx, "items appear in order");
        assert_eq!(
            y.clone(),
            list.items[item_idx].rect.y0..list.items[item_idx].rect.y1
        );
    }
    let expected: Vec<(f32, f32)> = list
        .items
        .iter()
        .map(|item| (item.rect.y0, item.rect.y1))
        .collect();
    assert_coverage(&paginated, 0, &expected);
    // Quote children: each exactly once with its rect.
    let quote_items: Vec<&SliceItem> = paginated
        .pages
        .iter()
        .flat_map(|page| &page.items)
        .filter(|item| matches!(item, SliceItem::QuoteChild { quote, .. } if *quote == 1))
        .collect();
    assert_eq!(quote_items.len(), 30, "one QuoteChild per child");
    for (child_idx, item) in quote_items.iter().enumerate() {
        let SliceItem::QuoteChild { quote, child, y } = item else {
            unreachable!()
        };
        assert_eq!(*quote, 1);
        assert_eq!(*child, child_idx, "children appear in order");
        assert_eq!(
            y.clone(),
            children[child_idx].rect.y0..children[child_idx].rect.y1
        );
    }
    let expected: Vec<(f32, f32)> = children
        .iter()
        .map(|child| (child.rect.y0, child.rect.y1))
        .collect();
    assert_coverage(&paginated, 1, &expected);
}

#[test]
fn image_and_rule_never_split() {
    let mut images = HashMap::new();
    images.insert("pic.png".to_string(), (400u32, 300u32));
    let fillers: Vec<String> = (0..22).map(|i| format!("filler paragraph {i}")).collect();
    let text = format!(
        "{}\n\n![tall image](pic.png)\n\n---\n\nafter the rule",
        fillers.join("\n\n")
    );
    // Probe for the image's laid position, then pick a page height whose
    // page-0 band cuts through the image: the whole 300 px image must
    // move to the next page, leaving the previous page's bottom blank.
    let probe_spec = a4();
    let (probe, _) = paginate_with(&text, &probe_spec, &images);
    let image_index = probe
        .blocks
        .iter()
        .position(|b| matches!(b.content, BlockContent::Image(_)))
        .expect("the image lays as an image block");
    let image_top = probe.blocks[image_index].rect.y0;
    let spec = PageSpec {
        size: PageSize::Custom(794.0, image_top + 150.0 + 192.0),
        margins: Margins::default(),
    };
    let (layout, paginated) = paginate_with(&text, &spec, &images);
    assert_bands(&paginated, &spec);
    let rule_index = layout
        .blocks
        .iter()
        .position(|b| matches!(b.content, BlockContent::Rule { .. }))
        .expect("the rule lays as a rule block");
    let image_rect = layout.blocks[image_index].rect;
    let image_page = page_of_whole(&paginated, image_index);
    assert!(
        image_page > 0,
        "a 300 px image straddling page 0's bottom moves whole to the next page"
    );
    assert_eq!(
        paginated.pages[image_page].top, image_rect.y0,
        "the moved image opens the next page"
    );
    let (_, image_y) = item_parts(&paginated.pages[image_page].items[0]);
    assert_eq!(
        *image_y,
        image_rect.y0..image_rect.y1,
        "the image slice covers its whole rect"
    );
    // The previous page keeps only the fillers: whitespace at its bottom.
    let before = &paginated.pages[image_page - 1];
    let last_y = item_parts(before.items.last().expect("page carries the fillers")).1;
    assert!(
        last_y.end <= image_rect.y0,
        "no image piece bleeds onto the previous page"
    );
    // The rule never splits either: one whole entry with its exact rect.
    let rule_page = page_of_whole(&paginated, rule_index);
    let rule_rect = layout.blocks[rule_index].rect;
    assert_coverage(&paginated, rule_index, &[(rule_rect.y0, rule_rect.y1)]);
    let _ = rule_page;
}

#[test]
fn block_taller_than_page_is_cut_continuously_with_warning() {
    let spec = a4();
    let code: String = (0..2000)
        .map(|i| format!("line {i} = constant;"))
        .collect::<Vec<_>>()
        .join("\n");
    let text = format!("```\n{code}\n```");
    let (layout, paginated) = paginate_doc(&text, &spec);
    assert_bands(&paginated, &spec);
    assert!(
        paginated.pages.len() >= 2,
        "2000 code lines span many pages"
    );
    assert_eq!(
        paginated.warnings,
        vec![PaginateWarning::BlockTallerThanPage { block: 0 }],
        "exactly one taller-than-page warning for the code block"
    );
    let BlockContent::Code(code_laid) = &layout.blocks[0].content else {
        panic!("block 0 is the code block");
    };
    assert_eq!(code_laid.lines.len(), 2000);
    // Every line exactly once, in order.
    let code_items: Vec<&SliceItem> = paginated
        .pages
        .iter()
        .flat_map(|page| &page.items)
        .filter(|item| matches!(item, SliceItem::CodeLine { block: b, .. } if *b == 0))
        .collect();
    assert_eq!(code_items.len(), 2000);
    for (line_idx, item) in code_items.iter().enumerate() {
        let SliceItem::CodeLine { block, line, y } = item else {
            unreachable!()
        };
        assert_eq!(*block, 0);
        assert_eq!(*line, line_idx);
        assert_eq!(
            y.clone(),
            code_laid.lines[line_idx].rect.y0..code_laid.lines[line_idx].rect.y1
        );
    }
    let pad = rmark_theme::Theme::light().spacing.code_padding;
    assert_coverage(
        &paginated,
        0,
        &[(code_laid.rect.y0 + pad, code_laid.rect.y1)],
    );
    // Continuous cutting: every page fully inside the block fills to the
    // band bottom within one code line height.
    let ch = spec.content_height();
    let line_height = if code_laid.lines.len() > 1 {
        code_laid.lines[1].rect.height()
    } else {
        0.0
    };
    for k in 0..paginated.pages.len() - 1 {
        let page = &paginated.pages[k];
        let next = &paginated.pages[k + 1];
        let (SliceItem::CodeLine { y: last, .. }, SliceItem::CodeLine { y: first, .. }) =
            (&page.items[page.items.len() - 1], &next.items[0])
        else {
            continue;
        };
        assert_eq!(
            last.end,
            first.start,
            "pages {k} and {} chain exactly at the cut (no synthesized gap)",
            k + 1
        );
        assert!(
            last.end > page.top + ch - line_height - 1.0,
            "page {k} fills to its bottom: last line ends at {} with band bottom {}",
            last.end,
            page.top + ch
        );
    }
}

#[test]
fn page_sizes_and_custom() {
    assert_eq!(PageSize::A4.dimensions(), (794.0, 1123.0));
    assert_eq!(PageSize::Letter.dimensions(), (816.0, 1056.0));
    assert_eq!(PageSize::Custom(500.0, 700.0).dimensions(), (500.0, 700.0));
    assert_eq!(
        Margins::default(),
        Margins {
            top: 96.0,
            right: 72.0,
            bottom: 96.0,
            left: 72.0
        }
    );
    let a4_spec = a4();
    assert_eq!(a4_spec.content_width(), 650.0, "A4: 794 - 144");
    assert_eq!(a4_spec.content_height(), 931.0, "A4: 1123 - 192");
    let letter = PageSpec {
        size: PageSize::Letter,
        margins: Margins::default(),
    };
    assert_eq!(letter.content_width(), 672.0, "Letter: 816 - 144");
    assert_eq!(letter.content_height(), 864.0, "Letter: 1056 - 192");
    let custom = PageSpec {
        size: PageSize::Custom(500.0, 700.0),
        margins: Margins::default(),
    };
    assert_eq!(custom.content_width(), 356.0, "custom: 500 - 144");
    assert_eq!(custom.content_height(), 508.0, "custom: 700 - 192");
    // The geometry flows through paginate on a real document.
    for spec in [a4_spec, letter, custom] {
        let (layout, paginated) = paginate_doc("hello", &spec);
        assert_eq!(paginated.content_width, spec.content_width());
        assert_eq!(paginated.content_width, layout.content_width);
        assert_eq!(paginated.page_width, spec.content_width() + 144.0);
        assert_eq!(paginated.page_height, spec.content_height() + 192.0);
        assert_eq!(paginated.page_height, spec.size.dimensions().1);
    }
}

#[test]
fn page_gap_spacing_not_carried_to_next_page() {
    let spec = a4();
    let filler = "The quick brown fox jumps over the lazy dog and keeps running through the meadow beyond the hill.";
    let mut parts: Vec<String> = vec!["# Section head".into()];
    for i in 0..120 {
        parts.push(format!("{filler} Flow paragraph {i} of the gap test."));
    }
    let (_, paginated) = paginate_doc(&parts.join("\n\n"), &spec);
    assert!(paginated.pages.len() >= 2);
    // Every continuation page opens exactly at its first item's y: no
    // synthesized spacing at the cut.
    for k in 1..paginated.pages.len() {
        let page = &paginated.pages[k];
        assert!(!page.items.is_empty(), "page {k} carries content");
        let (_, y) = item_parts(&page.items[0]);
        assert_eq!(
            y.start, page.top,
            "page {k}'s first item starts exactly at the page top (no carried gap)"
        );
    }
    // Where a text block was cut, the two pages chain at the cut point.
    let mut chained = 0;
    for k in 0..paginated.pages.len() - 1 {
        let page = &paginated.pages[k];
        let next = &paginated.pages[k + 1];
        let (last_block, last_y) = item_parts(page.items.last().expect("non-empty"));
        let (first_block, first_y) = item_parts(&next.items[0]);
        if last_block == first_block {
            assert_eq!(last_y.end, first_y.start, "cut blocks chain exactly");
            assert_eq!(next.top, first_y.start);
            chained += 1;
        }
    }
    assert!(
        chained > 0,
        "the long document must cut at least one paragraph mid-block"
    );
}
