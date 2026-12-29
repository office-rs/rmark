//! Unit tests of `code_block.rs` (code lines, highlight classes, tabs,
//! html blocks).

use super::*;
use crate::test_support::golden_engine;
use rmark_highlight::StyleClass;
use rmark_parser::{parse_str, ParseOptions};

fn layout_opts(text: &str, opts: LayoutOptions) -> DocumentLayout {
    let mut engine = golden_engine();
    let doc = parse_str(text, &ParseOptions::default());
    engine.layout(&doc, 800.0, Mode::Rendered, &opts)
}

#[test]
fn code_lines_do_not_wrap_and_get_classes() {
    let laid = layout_opts("```rust\nfn main() {}\nlet x = 1;\n```\n", LayoutOptions::default());
    let BlockContent::Code(code) = &laid.blocks[0].content else {
        panic!("code block");
    };
    assert_eq!(code.lines.len(), 2, "two source lines, never wrapped");
    for line in &code.lines {
        assert!(line.rect.width() <= laid.content_width);
    }
    // The cell holding "fn"'s first byte carries the keyword class.
    let cell = code.lines[0].cells.first().expect("fn cell");
    assert_eq!(&code.flat.text[cell.flat.clone()], "f");
    assert_eq!(cell.style.class, Some(StyleClass::Keyword));
}

#[test]
fn tabs_expand_in_code() {
    let laid = layout_opts("```\n\tfoo\n```\n", LayoutOptions::default());
    let BlockContent::Code(code) = &laid.blocks[0].content else {
        panic!("code block");
    };
    assert!(code.flat.text.starts_with("    foo"), "tab becomes 4 spaces");
}

#[test]
fn html_block_renders_dimmed_unless_hidden() {
    let hidden = layout_opts("<div>\n", LayoutOptions::default());
    assert!(
        matches!(hidden.blocks[0].content, BlockContent::Hidden),
        "html hidden by default"
    );
    let shown = layout_opts(
        "<div>\n",
        LayoutOptions {
            show_html_blocks: true,
            ..LayoutOptions::default()
        },
    );
    let BlockContent::Html(code) = &shown.blocks[0].content else {
        panic!("html block shown");
    };
    assert_eq!(code.lines.len(), 1);
}

#[test]
fn crlf_code_line_starts_account_for_cr_bytes() {
    // The body contains CRLF line breaks: each line's source start must
    // skip the CR bytes too, or hit offsets shift per preceding line.
    let mut engine = golden_engine();
    let doc = rmark_parser::parse_str(
        "```
aa
bb
```
",
        &rmark_parser::ParseOptions::default(),
    );
    let laid = engine.layout(&doc, 800.0, Mode::Rendered, &LayoutOptions::default());
    let BlockContent::Code(code) = &laid.blocks[0].content else {
        panic!("code block");
    };
    let text = doc.text();
    // Line 0 is "aa" at 4..6, line 1 is "bb" at 8..10 (each CR byte is
    // part of the terminator): the first cell of each line maps back to
    // the right source byte, and the line slices spell the content.
    let line_slice = |line: usize| -> String {
        let cells = &code.lines[line].cells;
        let start = code.flat.source_of(cells[0].flat.start);
        let end = code.flat.source_of(cells[cells.len() - 1].flat.end);
        text[start..end]
            .trim_start_matches(|ch: char| ch == '\n' || ch == '\r')
            .to_string()
    };
    assert_eq!(line_slice(0), "aa");
    assert_eq!(line_slice(1), "bb");
}

#[test]
fn highlight_classes_vary_within_a_line() {
    // A mixed-token line carries multiple classes: the string cell is
    // String, not the line's first-byte Keyword (spec §5.7).
    let mut engine = golden_engine();
    let doc = rmark_parser::parse_str(
        "```rust
let s = \"hi\";
```
",
        &rmark_parser::ParseOptions::default(),
    );
    let laid = engine.layout(&doc, 800.0, Mode::Rendered, &LayoutOptions::default());
    let BlockContent::Code(code) = &laid.blocks[0].content else {
        panic!("code block");
    };
    let classes: Vec<(String, Option<StyleClass>)> = code.lines[0]
        .cells
        .iter()
        .map(|cell| (code.flat.text[cell.flat.clone()].to_string(), cell.style.class))
        .collect();
    let string_cell = classes
        .iter()
        .find(|(t, _)| t.contains('"'))
        .expect("string cell");
    assert_eq!(string_cell.1, Some(StyleClass::String), "the string cell");
    let let_cell = classes.iter().find(|(t, _)| t.starts_with("l")).expect("let cell");
    assert_eq!(let_cell.1, Some(StyleClass::Keyword), "the let cell");
}
