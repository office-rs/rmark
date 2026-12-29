//! Parse tests over one rich fixture. Every span assertion slices the source
//! (`&DOC[span]`) so no numeric offset is baked in.

use rmark_doc::{Alignment, Block, Inline, ListMarker, MetadataKind, Node};
use rmark_parser::{parse_str, to_html, ParseOptions};

const DOC: &str = "# Title\n\nHello **world** and `code`.\n\n- a\n- b\n\n1. x\n   1. y\n\n> q\n\n```rust\nfn main() {}\n```\n\n| L | C |\n|:--|:-:|\n| 1 | 2 |\n\n[a](http://u \"t\")\n\n![img](p.png)\n\nH &amp; T\n\nnote[^1]\n\n[^1]: def\n\n---\n";

fn parse_doc() -> rmark_doc::Document {
    parse_str(DOC, &ParseOptions::default())
}

#[test]
fn top_level_kinds_in_order() {
    let doc = parse_doc();
    let kinds: Vec<&str> = doc
        .blocks()
        .iter()
        .map(|b| match &b.kind {
            Block::Paragraph(_) => "paragraph",
            Block::Heading { .. } => "heading",
            Block::List { .. } => "list",
            Block::BlockQuote(_) => "quote",
            Block::CodeBlock { .. } => "code",
            Block::Table { .. } => "table",
            Block::ThematicBreak => "hr",
            Block::FootnoteDef { .. } => "footnote",
            _ => "other",
        })
        .collect();
    assert_eq!(
        kinds,
        [
            "heading",
            "paragraph",
            "list",
            "list",
            "quote",
            "code",
            "table",
            "paragraph",
            "paragraph",
            "paragraph",
            "paragraph",
            "footnote",
            "hr"
        ]
    );
}

#[test]
fn spans_slice_back_to_source() {
    let doc = parse_doc();
    assert_eq!(&DOC[doc.blocks()[0].span.clone()], "# Title");
    assert_eq!(
        &DOC[doc.blocks()[1].span.clone()],
        "Hello **world** and `code`."
    );
    let last = doc.blocks().last().unwrap();
    assert_eq!(&DOC[last.span.clone()], "---");
    let footnote = doc
        .blocks()
        .iter()
        .find(|b| matches!(b.kind, Block::FootnoteDef { .. }))
        .unwrap();
    assert_eq!(&DOC[footnote.span.clone()], "[^1]: def");
}

#[test]
fn heading_id_and_level() {
    let doc = parse_doc();
    let Block::Heading { level, id, .. } = &doc.blocks()[0].kind else {
        panic!("first block is a heading");
    };
    assert_eq!(*level, 1);
    assert_eq!(id, "title");
}

#[test]
fn lists_marker_tight_and_nested() {
    let doc = parse_doc();
    let Block::List { marker, tight, items } = &doc.blocks()[2].kind else {
        panic!("block 2 is the unordered list");
    };
    assert_eq!(*marker, ListMarker::Unordered('-'));
    assert!(*tight);
    assert_eq!(items.len(), 2);
    assert_eq!(&DOC[items[0].span.clone()], "- a");
    assert_eq!(&DOC[items[1].span.clone()], "- b");

    let Block::List { marker, tight, items } = &doc.blocks()[3].kind else {
        panic!("block 3 is the ordered list");
    };
    assert_eq!(*marker, ListMarker::Ordered { start: 1 });
    assert!(*tight, "tight outer: the item text is bare");
    assert_eq!(items.len(), 1);
    let Block::Item(item_blocks) = &items[0].kind else {
        panic!("the list's child is an item");
    };
    let nested_tight = item_blocks.iter().find_map(|b| match &b.kind {
        Block::List { tight, .. } => Some(*tight),
        _ => None,
    });
    assert_eq!(nested_tight, Some(true), "the item holds a nested tight list");
}

#[test]
fn code_block_lang_and_body() {
    let doc = parse_doc();
    let Block::CodeBlock { lang, body } = &doc.blocks()[5].kind else {
        panic!("block 5 is the code block");
    };
    assert_eq!(lang.as_deref(), Some("rust"));
    assert_eq!(&DOC[body.clone()], "fn main() {}\n");
}

#[test]
fn table_alignments_and_cells() {
    let doc = parse_doc();
    let Block::Table { alignments, head, body } = &doc.blocks()[6].kind else {
        panic!("block 6 is the table");
    };
    assert_eq!(alignments, &[Alignment::Left, Alignment::Center]);
    assert_eq!(head.len(), 2);
    assert_eq!(body.len(), 1);
    assert_eq!(body[0].len(), 2);
    let cell_text = |cell: &Node<rmark_doc::TableCell>| {
        cell.kind
            .inlines
            .iter()
            .map(|n| match &n.kind {
                Inline::Text { text } => text.as_str(),
                _ => "",
            })
            .collect::<String>()
    };
    assert_eq!(cell_text(&head[0]), "L");
    assert_eq!(cell_text(&head[1]), "C");
    assert_eq!(cell_text(&body[0][0]), "1");
    assert_eq!(cell_text(&body[0][1]), "2");
}

#[test]
fn link_and_image_dest_spans() {
    let doc = parse_doc();
    let Block::Paragraph(inlines) = &doc.blocks()[7].kind else {
        panic!("block 7 is the link paragraph");
    };
    let Inline::Link { dest, title, dest_span, .. } = &inlines[0].kind else {
        panic!("inline is a link");
    };
    assert_eq!(dest, "http://u");
    assert_eq!(title.as_deref(), Some("t"));
    assert_eq!(&DOC[dest_span.clone()], "http://u");

    let Block::Paragraph(inlines) = &doc.blocks()[8].kind else {
        panic!("block 8 is the image paragraph");
    };
    let Inline::Image { dest, dest_span, alt, .. } = &inlines[0].kind else {
        panic!("inline is an image");
    };
    assert_eq!(dest, "p.png");
    assert_eq!(&DOC[dest_span.clone()], "p.png");
    let alt_text: String = alt
        .iter()
        .map(|n| match &n.kind {
            Inline::Text { text } => text.as_str(),
            _ => "",
        })
        .collect();
    assert_eq!(alt_text, "img");
}

#[test]
fn entity_is_decoded_but_span_is_raw() {
    let doc = parse_doc();
    let Block::Paragraph(inlines) = &doc.blocks()[9].kind else {
        panic!("block 9 is the entity paragraph");
    };
    assert_eq!(inlines.len(), 1, "contiguous text events merge into one node");
    let Inline::Text { text, .. } = &inlines[0].kind else {
        panic!("inline is text");
    };
    assert_eq!(text, "H & T");
    assert_eq!(&DOC[inlines[0].span.clone()], "H &amp; T");
}

#[test]
fn footnote_numbers_resolve() {
    let doc = parse_doc();
    let Block::Paragraph(inlines) = &doc.blocks()[10].kind else {
        panic!("block 10 is the reference paragraph");
    };
    let Inline::FootnoteRef { label, number } = &inlines[1].kind else {
        panic!("second inline is the footnote ref");
    };
    assert_eq!(label, "1");
    assert_eq!(*number, Some(1));

    let Block::FootnoteDef { label, number, .. } = &doc.blocks()[11].kind else {
        panic!("block 11 is the footnote definition");
    };
    assert_eq!(label, "1");
    assert_eq!(*number, 1);

    // An undefined reference never becomes a FootnoteRef: pulldown keeps
    // the literal text, so the `number: None` state is unreachable in
    // practice (the Option exists for future pre-processing passes).
    let orphan = parse_str("a[^zz]\n", &ParseOptions::default());
    let Block::Paragraph(inlines) = &orphan.blocks()[0].kind else {
        panic!("paragraph");
    };
    let Inline::Text { text, .. } = &inlines[0].kind else {
        panic!("literal text");
    };
    assert_eq!(text, "a[^zz]");
}

#[test]
fn duplicate_headings_get_suffix() {
    let doc = parse_str("# Intro\n\n# Intro\n", &ParseOptions::default());
    let Block::Heading { id, .. } = &doc.blocks()[0].kind else {
        panic!("heading");
    };
    assert_eq!(id, "intro");
    let Block::Heading { id, .. } = &doc.blocks()[1].kind else {
        panic!("heading");
    };
    assert_eq!(id, "intro-1");
}

#[test]
fn loose_list_detected() {
    let loose = parse_str("- a\n\n- b\n", &ParseOptions::default());
    let Block::List { tight, .. } = &loose.blocks()[0].kind else {
        panic!("list");
    };
    assert!(!tight);
    let tight = parse_str("- a\n- b\n", &ParseOptions::default());
    let Block::List { tight, .. } = &tight.blocks()[0].kind else {
        panic!("list");
    };
    assert!(tight);
}

#[test]
fn frontmatter_block() {
    let doc = parse_str("---\ntitle: x\n---\n\n# A\n", &ParseOptions::default());
    let Node { kind, span } = &doc.blocks()[0];
    let Block::Frontmatter { kind: metadata } = kind else {
        panic!("frontmatter");
    };
    assert_eq!(metadata, &MetadataKind::Yaml);
    assert_eq!(&"---\ntitle: x\n---\n\n# A\n"[span.clone()], "---\ntitle: x\n---");
}

#[test]
fn html_passthrough() {
    assert_eq!(to_html("# Hi\n", &ParseOptions::default()), "<h1>Hi</h1>\n");
}
