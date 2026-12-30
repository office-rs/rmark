#![cfg(feature = "editing")]

//! Rendered-mode editing semantics (Plan E task 6): in Rendered and
//! LivePreview the caret moves and deletes over VISIBLE offsets — marker
//! bytes (`**`, `- `) are invisible chrome, never caret stops — Backspace
//! and Delete join adjacent blocks at block edges, Enter and Tab run the
//! structured transforms, typing snaps onto visible offsets, and Source
//! mode keeps the Plan D raw-text behavior byte-for-byte.

#[path = "support/mod.rs"]
mod support;

use rmark_component::{Key, MarkdownComponent, MarkdownConfig, Mode, Modifiers, ViewEvent};

struct RecordingTarget {
    scenes: usize,
}

impl rmark_component::RenderTarget for RecordingTarget {
    fn draw_scene(&mut self, _scene: &imaging::record::Scene) -> bool {
        self.scenes += 1;
        true
    }
}

/// An editable component in `mode` with golden fonts and one rendered
/// frame. The mode is set before editing turns on so the edit state is
/// born into the mode the test drives.
fn editor_in(text: &str, mode: Mode) -> MarkdownComponent {
    let mut c = MarkdownComponent::new_native(MarkdownConfig::default());
    let fonts = support::golden::golden_fonts();
    c.register_font_data(fonts.0);
    c.register_font_data(fonts.1);
    c.set_mode(mode);
    assert!(c.set_editable(true));
    c.load_source(text);
    let mut target = RecordingTarget { scenes: 0 };
    c.render(&mut target);
    c
}

fn rendered(text: &str) -> MarkdownComponent {
    editor_in(text, Mode::Rendered)
}

fn live(text: &str) -> MarkdownComponent {
    editor_in(text, Mode::LivePreview)
}

fn key_down(c: &mut MarkdownComponent, key: Key, modifiers: Modifiers) {
    c.handle_event(&ViewEvent::KeyDown { key, modifiers });
}

fn shift_mods() -> Modifiers {
    Modifiers {
        shift: true,
        ..Modifiers::default()
    }
}

/// The offset after the last visible char laid on the same row as `at`
/// (derived from the layout: the largest laid char start sharing `at`'s
/// row, plus its byte length — independent of the code under test).
fn row_end_of(c: &MarkdownComponent, at: usize) -> usize {
    let y = c.rect_of(at).expect("laid caret row").y0;
    let text = c.source().text();
    let mut last = at;
    for (i, _) in text.char_indices() {
        if let Some(rect) = c.rect_of(i) {
            if (rect.y0 - y).abs() < 1.0 {
                last = i;
            }
        }
    }
    last + text[last..].chars().next().unwrap().len_utf8()
}

/// An editable component in `mode` with golden fonts, a narrow viewport
/// (long CJK lines wrap), and one rendered frame.
fn narrow_editor_in(text: &str, mode: Mode) -> MarkdownComponent {
    let mut c = MarkdownComponent::new_native(MarkdownConfig {
        viewport_width: 320.0,
        ..MarkdownConfig::default()
    });
    let fonts = support::golden::golden_fonts();
    c.register_font_data(fonts.0);
    c.register_font_data(fonts.1);
    c.set_mode(mode);
    assert!(c.set_editable(true));
    c.load_source(text);
    let mut target = RecordingTarget { scenes: 0 };
    c.render(&mut target);
    c
}

#[test]
fn end_reaches_last_visible_char_of_wrapped_source_row() {
    // The task-10 acceptance finding: in a LivePreview source-form focus
    // block, End on a wrapped CJK row stopped one visible char short — it
    // landed on the row's last char START, because the boundary AFTER
    // that char is the next row's first char start, whose rect maps to
    // the next row and was filtered out of the caret row's boundaries.
    let mut c = narrow_editor_in(
        "> 这是一段很长的引用文字需要在窄视口里换行续到下一行显示完毕。\n> 可以多行。",
        Mode::LivePreview,
    );
    // The quote is the focus block (caret 0): source lines.
    assert!(matches!(
        c.layout().blocks[0].content,
        rmark_layout::BlockContent::SourceBlock(_)
    ));
    c.set_cursor(2); // the first row's first text char
    let expected = row_end_of(&c, 2);
    let line_end = c.source().text().find('\n').unwrap();
    assert!(
        expected < line_end,
        "the first source row must wrap for this test (end {expected}, line end {line_end})"
    );
    key_down(&mut c, Key::End, Modifiers::default());
    assert_eq!(
        c.cursor(),
        expected,
        "End lands after the row's last visible char"
    );
    // Home from a mid-row caret takes the row's first visible offset —
    // offset 2, because the `> ` prefix bytes are source syntax and stay
    // outside every visible range (the task-6 boundary model), even
    // though source form paints them. (From the End offset itself Home is
    // a no-op: that offset paints as the NEXT row's start — the same
    // convention `caret_rect` uses everywhere.)
    c.set_cursor(5);
    key_down(&mut c, Key::Home, Modifiers::default());
    assert_eq!(c.cursor(), 2);
}

#[test]
fn end_reaches_last_visible_char_of_wrapped_paragraph_source_row() {
    // The plain-CJK-paragraph variant of the finding, still as the
    // source-form focus block (LivePreview, caret 0).
    let mut c = narrow_editor_in(
        "这是一段很长的文字需要在窄视口里换行续到下一行显示完毕检查末尾。",
        Mode::LivePreview,
    );
    c.set_cursor(0);
    let expected = row_end_of(&c, 0);
    assert!(
        expected < c.source().text().len(),
        "the row must wrap for this test (end {expected}, text len {})",
        c.source().text().len()
    );
    key_down(&mut c, Key::End, Modifiers::default());
    assert_eq!(
        c.cursor(),
        expected,
        "End lands after the row's last visible char"
    );
}

#[test]
fn end_reaches_last_visible_char_of_wrapped_rendered_row() {
    // Rendered mode shares the row-end computation: a wrapped rendered
    // row must reach its own last visible char, not the line's.
    let mut c = narrow_editor_in(
        "这是一段很长的文字需要在窄视口里换行续到下一行显示完毕检查末尾。",
        Mode::Rendered,
    );
    c.set_cursor(0);
    let expected = row_end_of(&c, 0);
    assert!(
        expected < c.source().text().len(),
        "the row must wrap for this test (end {expected}, text len {})",
        c.source().text().len()
    );
    key_down(&mut c, Key::End, Modifiers::default());
    assert_eq!(
        c.cursor(),
        expected,
        "End lands after the row's last visible char"
    );
}

#[test]
fn caret_walks_visible_boundaries_only() {
    let mut c = rendered("**bold** x");
    c.set_cursor(0);
    // Visible boundaries of "**bold** x" (10 bytes): 2..6 and 8..10.
    for expected in [2, 3, 4, 5, 6, 8, 9, 10] {
        key_down(&mut c, Key::Right, Modifiers::default());
        assert_eq!(c.cursor(), expected, "Right steps visible boundaries");
    }
    // The last block's last boundary: Right stops there.
    key_down(&mut c, Key::Right, Modifiers::default());
    assert_eq!(c.cursor(), 10);
    for expected in [9, 8, 6, 5, 4, 3, 2] {
        key_down(&mut c, Key::Left, Modifiers::default());
        assert_eq!(c.cursor(), expected, "Left walks the sequence back");
    }
    key_down(&mut c, Key::Left, Modifiers::default());
    assert_eq!(
        c.cursor(),
        2,
        "the first block's first visible offset holds"
    );
}

#[test]
fn backspace_deletes_visible_cluster_never_markers() {
    let mut c = rendered("**bold** x");
    c.set_cursor(6); // after "bold": the cluster 5..6 goes
    key_down(&mut c, Key::Backspace, Modifiers::default());
    assert_eq!(c.source().text(), "**bol** x");
    assert_eq!(c.cursor(), 5);

    // The block's first visible offset with no previous block: no-op.
    let mut c = rendered("**bold** x");
    c.set_cursor(2);
    key_down(&mut c, Key::Backspace, Modifiers::default());
    assert_eq!(c.source().text(), "**bold** x");
    assert_eq!(c.cursor(), 2);
}

#[test]
fn backspace_at_block_start_joins_with_previous() {
    let mut c = rendered("para\n\n- item");
    // The item's first visible offset: the first boundary of the last
    // block (its marker bytes are no caret stop). The list spans 5..12,
    // its item text "item" 8..12.
    let first_visible = c
        .document()
        .visible_boundaries_in_block(c.document().blocks().last().unwrap().span.start)[0];
    assert_eq!(first_visible, 8);
    c.set_cursor(first_visible);
    key_down(&mut c, Key::Backspace, Modifiers::default());
    assert_eq!(c.source().text(), "paraitem");
    assert_eq!(c.cursor(), 4);
}

#[test]
fn delete_at_block_end_joins_forward() {
    let mut c = rendered("para\n\n## H");
    let para_end = c.document().blocks()[0].span.end;
    assert_eq!(para_end, 4);
    c.set_cursor(para_end);
    key_down(&mut c, Key::Delete, Modifiers::default());
    assert_eq!(c.source().text(), "paraH");
    assert_eq!(c.cursor(), 4);
}

#[test]
fn enter_in_list_item_continues_in_live_preview() {
    let mut c = live("- a");
    c.set_cursor(3); // end of the item
    key_down(&mut c, Key::Enter, Modifiers::default());
    assert_eq!(c.source().text(), "- a\n- ");
    assert_eq!(c.cursor(), 6, "the caret rides the inherited marker");
    // Enter on the EMPTY item exits the list, leaving the blank line.
    key_down(&mut c, Key::Enter, Modifiers::default());
    assert_eq!(c.source().text(), "- a\n");
    assert_eq!(c.cursor(), 4);
}

#[test]
fn shift_enter_is_soft_break() {
    let mut c = rendered("ab");
    c.set_cursor(1);
    key_down(&mut c, Key::Enter, shift_mods());
    assert_eq!(c.source().text(), "a\nb");
    assert_eq!(c.cursor(), 2);

    // Plain Enter splits the paragraph hard (one eol per side).
    let mut c = rendered("ab");
    c.set_cursor(1);
    key_down(&mut c, Key::Enter, Modifiers::default());
    assert_eq!(c.source().text(), "a\n\nb");
}

#[test]
fn tab_indents_list_item_and_shift_tab_outdents() {
    let mut c = rendered("- a");
    key_down(&mut c, Key::Tab, Modifiers::default());
    assert_eq!(c.source().text(), "  - a");
    key_down(&mut c, Key::Tab, shift_mods());
    assert_eq!(c.source().text(), "- a");
    // Outdenting a depth-0 item without indent strips the marker itself.
    key_down(&mut c, Key::Tab, shift_mods());
    assert_eq!(c.source().text(), "a");
}

#[test]
fn typing_on_marker_snaps_forward() {
    let mut c = rendered("**b**");
    c.set_cursor(1); // on the opening marker bytes — invisible
    key_down(&mut c, Key::Char('x'), Modifiers::default());
    assert_eq!(c.source().text(), "**xb**");
    assert_eq!(c.cursor(), 3);
}

#[test]
fn home_end_go_to_visible_line_edges() {
    let mut c = rendered("**ab** cd");
    c.set_cursor(9);
    key_down(&mut c, Key::Home, Modifiers::default());
    assert_eq!(c.cursor(), 2, "Home takes the row's first visible offset");
    key_down(&mut c, Key::End, Modifiers::default());
    assert_eq!(c.cursor(), 9, "End takes the row's last visible offset");
}

#[test]
fn up_down_in_rendered_land_on_visible_offsets() {
    let mut c = rendered("alpha\n\n**b**eta\n\ngamma");
    let mid = c.source().text().find("eta").unwrap();
    c.set_cursor(mid);
    key_down(&mut c, Key::Up, Modifiers::default());
    let up = c.cursor();
    assert!(
        c.document().visible_boundaries_in_block(up).contains(&up),
        "Up lands on a visible boundary, got {up}"
    );
    key_down(&mut c, Key::Down, Modifiers::default());
    let down = c.cursor();
    assert!(
        c.document()
            .visible_boundaries_in_block(down)
            .contains(&down),
        "Down lands on a visible boundary, got {down}"
    );
}

#[test]
fn source_mode_keeps_plan_d_semantics() {
    let mut c = editor_in("**bold**", Mode::Source);
    c.set_cursor(0);
    key_down(&mut c, Key::Right, Modifiers::default());
    assert_eq!(c.cursor(), 1, "Source Right walks raw chars over markers");
    key_down(&mut c, Key::Right, Modifiers::default());
    assert_eq!(c.cursor(), 2);
    // Source Backspace deletes one raw char, markers included.
    key_down(&mut c, Key::Backspace, Modifiers::default());
    assert_eq!(c.source().text(), "*bold**");
    assert_eq!(c.cursor(), 1);
    // Source Enter inserts ONE line ending (Plan D; the rendered modes run
    // split_block, but the plan's "Source unchanged" constraint binds).
    c.set_cursor(4);
    key_down(&mut c, Key::Enter, Modifiers::default());
    assert_eq!(c.source().text(), "*bol\nd**");
}

// ----- task-5 deferrals landed with this task -----

#[test]
fn live_preview_doc_end_caret_focuses_last_block() {
    // A doc ending in a terminator leaves the caret past the last block's
    // span; the end caret still belongs to the last block, which lays as
    // source lines while everything before stays rendered.
    let mut c = live("one\n\ntwo\n");
    c.set_cursor(9); // the doc-end caret (past "two\n")
    let mut target = RecordingTarget { scenes: 0 };
    c.render(&mut target);
    let last = c.layout().blocks.last().expect("laid blocks");
    assert!(
        matches!(last.content, rmark_layout::BlockContent::SourceBlock(_)),
        "the last block lays as source under the doc-end caret, got {:?}",
        last.content
    );
    assert!(matches!(
        c.layout().blocks[0].content,
        rmark_layout::BlockContent::Paragraph(_)
    ));
}

#[test]
fn caret_only_motion_relayouts_live_preview_focus() {
    let mut c = live("one\n\ntwo three");
    assert!(matches!(
        c.layout().blocks[0].content,
        rmark_layout::BlockContent::SourceBlock(_)
    ));
    assert!(matches!(
        c.layout().blocks[1].content,
        rmark_layout::BlockContent::Paragraph(_)
    ));
    // Walk the caret into the second block (no edit): the next render
    // re-lays with the new focus — without the caret-only refresh the
    // second block would still sit as its rendered paragraph (nothing
    // marked the layout dirty).
    c.set_cursor(c.source().text().find("two").unwrap());
    let mut target = RecordingTarget { scenes: 0 };
    c.render(&mut target);
    assert!(matches!(
        c.layout().blocks[1].content,
        rmark_layout::BlockContent::SourceBlock(_)
    ));
    assert!(matches!(
        c.layout().blocks[0].content,
        rmark_layout::BlockContent::Paragraph(_)
    ));
    // A same-block step keeps the focus block as laid.
    key_down(&mut c, Key::Right, Modifiers::default());
    assert_eq!(c.cursor(), c.source().text().find("two").unwrap() + 1);
    c.render(&mut target);
    assert!(matches!(
        c.layout().blocks[1].content,
        rmark_layout::BlockContent::SourceBlock(_)
    ));
}
