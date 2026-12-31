#![cfg(feature = "editing")]

//! Structured-transform surface tests (Plan E task 4): `execute(Transform)`
//! applying editor transforms as one undo group, `FormatState` +
//! `on_format_change`, and the F-6 rule — once editable, edits work in
//! every layout mode.

#[path = "support/mod.rs"]
mod support;

use rmark_component::{
    FormatState, Key, ListKindState, MarkdownComponent, MarkdownConfig, Modifiers, Transform,
    ViewEvent,
};
use std::sync::{Arc, Mutex};

/// An editable component with golden fonts and one rendered frame (the
/// default config's Rendered mode — F-6 keeps it when editing turns on).
fn editor(text: &str) -> MarkdownComponent {
    let mut c = MarkdownComponent::new_native(MarkdownConfig::default());
    let fonts = support::golden::golden_fonts();
    c.register_font_data(fonts.0);
    c.register_font_data(fonts.1);
    assert!(c.set_editable(true));
    c.load_source(text);
    let mut target = RecordingTarget { scenes: 0 };
    c.render(&mut target);
    c
}

struct RecordingTarget {
    scenes: usize,
}

impl rmark_component::RenderTarget for RecordingTarget {
    fn draw_scene(&mut self, _scene: &imaging::record::Scene) -> bool {
        self.scenes += 1;
        true
    }
}

fn key_down(c: &mut MarkdownComponent, key: Key) {
    c.handle_event(&rmark_component::ViewEvent::KeyDown {
        key,
        modifiers: Modifiers::default(),
    });
}

/// A counting `on_format_change` listener.
fn format_count(c: &mut MarkdownComponent) -> Arc<Mutex<usize>> {
    let count = Arc::new(Mutex::new(0));
    let sink = count.clone();
    c.on_format_change(Box::new(move |_state| {
        *sink.lock().unwrap() += 1;
    }));
    count
}

/// A recording `on_format_change` listener (every delivered state, in
/// order).
fn format_sink(c: &mut MarkdownComponent) -> Arc<Mutex<Vec<FormatState>>> {
    let seen: Arc<Mutex<Vec<FormatState>>> = Arc::new(Mutex::new(Vec::new()));
    let sink = seen.clone();
    c.on_format_change(Box::new(move |state| {
        sink.lock().unwrap().push(state.clone());
    }));
    seen
}

/// The viewport rect of the first laid offset at or after `from` (table
/// cells lay only their visible glyphs, so probe a small window).
fn laid_rect(c: &MarkdownComponent, from: usize, to: usize) -> rmark_layout::Rect {
    (from..to)
        .find_map(|at| c.rect_of(at))
        .unwrap_or_else(|| panic!("no laid rect in {from}..{to}"))
}

fn click_at(c: &mut MarkdownComponent, x: f32, y: f32) {
    c.handle_event(&ViewEvent::MouseDown {
        button: rmark_component::MouseButton::Left,
        x,
        y,
        modifiers: Modifiers::default(),
        click_count: 1,
    });
    c.handle_event(&ViewEvent::MouseUp {
        button: rmark_component::MouseButton::Left,
        x,
        y,
        modifiers: Modifiers::default(),
    });
}

/// The format mirror must reflect the caret the click MOVED to: the click
/// collapses onto a body table cell, and the last delivered state has to
/// carry that cell (`in_table`), not the pre-click caret's state.
#[test]
fn click_into_table_cell_reports_in_table_format_state() {
    let mut c = editor("| a | b |\n| --- | --- |\n| 1 | 2 |\n");
    let seen = format_sink(&mut c);
    // The body row's first cell: "| 1 | 2 |" begins at byte 22, '1' at 24.
    let rect = laid_rect(&c, 22, 26);
    click_at(
        &mut c,
        rect.x0 + rect.width() / 2.0,
        rect.y0 + rect.height() / 2.0,
    );
    let seen = seen.lock().unwrap();
    assert_eq!(seen.len(), 1, "one click is one format report");
    assert!(
        seen.last().unwrap().in_table,
        "the click's format report must carry the new caret's cell"
    );
    let hit = c.hit_test(rect.x0 + rect.width() / 2.0, rect.y0 + rect.height() / 2.0);
    assert_eq!(c.cursor(), hit.unwrap().source_offset);
    assert_eq!(c.selection(), None);
}

/// Dragging from a paragraph into a table: the fires along the way must
/// track the moving caret, so the LAST delivered state is the table cell.
/// (A fixture-based drag regression was attempted and parked — the click
/// test below pins the ordering contract the drag site shares: sync_caret
/// precedes the selection write, so the fire carries the new caret.)
#[test]
fn bold_executes_and_reports_format_state() {
    let mut c = editor("hello world");
    c.select(0, 5);
    assert!(c.execute(Transform::Bold));
    assert_eq!(c.source().text(), "**hello** world");
    assert!(c.format_state().bold, "the restored selection is all bold");
    assert!(!c.format_state().italic);
    assert_eq!(c.selection(), Some(2..7), "anchor/caret restored (+2 each)");
    assert_eq!(c.cursor(), 7);
    assert!(c.undo(), "the whole transform is one undo group");
    assert_eq!(c.source().text(), "hello world");
}

#[test]
fn format_state_all_semantics_over_selection() {
    let mut c = editor("**ab** cd");
    // 0..6 = "**ab**": the head byte sits at the start of " cd", so the
    // selection covers a non-bold leaf too — not every leaf is bold.
    c.select(0, 6);
    assert!(!c.format_state().bold);
    // 0..4 = "**ab": only the bold leaf is covered.
    c.select(0, 4);
    assert!(c.format_state().bold);
    // Collapsed caret inside "ab": the caret's own path.
    c.set_cursor(2);
    let state = c.format_state();
    assert!(state.bold);
    assert!(!state.italic);
    assert!(!state.strike);
    assert!(!state.code);
    assert_eq!(state.link, None);
}

#[test]
fn edits_allowed_in_every_mode_once_editable() {
    let mut c = editor("abc");
    assert_eq!(
        c.mode(),
        rmark_component::Mode::Rendered,
        "set_editable(true) must not switch modes (F-6)"
    );
    key_down(&mut c, Key::Char('x'));
    assert_eq!(c.source().text(), "xabc", "typing lands in Rendered mode");

    // Not editable: no typing and no apply, in any mode.
    let mut ro = MarkdownComponent::new_native(MarkdownConfig::default());
    let fonts = support::golden::golden_fonts();
    ro.register_font_data(fonts.0);
    ro.register_font_data(fonts.1);
    ro.load_source("abc");
    ro.set_mode(rmark_component::Mode::Source);
    key_down(&mut ro, Key::Char('x'));
    assert_eq!(ro.source().text(), "abc", "no editing state, no typing");
    assert!(!ro.apply(rmark_component::TextEdit::insert(0, "x")));
    assert_eq!(ro.source().text(), "abc");
}

#[test]
fn heading_and_list_transforms_from_caret() {
    let mut c = editor("text");
    c.set_cursor(0);
    assert!(c.execute(Transform::Heading(Some(2))));
    assert_eq!(c.source().text(), "## text");
    assert_eq!(c.cursor(), 3);
    assert_eq!(c.format_state().heading, Some(2));

    assert!(c.execute(Transform::Heading(None)));
    assert_eq!(c.source().text(), "text");
    assert_eq!(c.cursor(), 0);
    assert_eq!(c.format_state().heading, None);

    assert!(c.execute(Transform::BulletList));
    assert_eq!(c.source().text(), "- text");
    assert_eq!(c.cursor(), 2);
    let state = c.format_state();
    assert_eq!(state.list, Some(ListKindState::Bullet));
    assert_eq!(state.task, None);
}

#[test]
fn table_insert_then_column_then_undo_group() {
    let mut c = editor("");
    assert!(c.execute(Transform::InsertTable { rows: 1, cols: 2 }));
    assert_eq!(c.source().text(), "| a | b |\n| --- | --- |\n|   |   |");
    assert_eq!(c.cursor(), 2, "caret in the header's first cell");

    // A row with a trailing pipe gains "  |" (new cell + fresh closing
    // pipe); the delimiter row gains " | --- " before its pipe — and since
    // insert_table spells its delimiter padded ("| --- |"), the inserted
    // run lands beside that padding space (still three parseable columns).
    assert!(c.execute(Transform::InsertTableColumn));
    assert_eq!(
        c.source().text(),
        "| a | b |  |\n| --- | ---  | --- |\n|   |   |  |"
    );
    assert_eq!(c.cursor(), 10, "caret in the header's new cell");

    assert!(c.undo(), "the column insert is one group");
    assert_eq!(c.source().text(), "| a | b |\n| --- | --- |\n|   |   |");
    assert!(c.undo(), "the table insert is its own group");
    assert_eq!(c.source().text(), "");
    assert!(!c.can_undo());
}

#[test]
fn format_change_fires_on_selection_and_edits() {
    let mut c = editor("hello");
    let count = format_count(&mut c);
    c.set_selection(Some(0..2));
    assert_eq!(*count.lock().unwrap(), 1, "set_selection fires once");
    key_down(&mut c, Key::Char('x'));
    assert_eq!(*count.lock().unwrap(), 2, "an insert fires once");
    assert!(c.undo());
    assert_eq!(*count.lock().unwrap(), 3, "an undo fires once");
}

#[test]
fn execute_with_no_target_is_false_and_noop() {
    let mut c = editor("");
    let revision = c.revision();
    assert!(!c.execute(Transform::Bold), "no inline content, no target");
    assert!(
        !c.execute(Transform::Heading(Some(1))),
        "no block, no target"
    );
    assert_eq!(c.revision(), revision, "a refused transform edits nothing");
    assert_eq!(c.source().text(), "");
}

// ----- explicit format (Plan F task 2, G-3) -----

/// `format_block` targets exactly the caret's top-level block: the first
/// table aligns, the paragraph and the second table keep their bytes, and
/// the rendered digest — the G-3 invariant — does not move.
#[test]
fn format_block_aligns_only_the_caret_table_and_keeps_digest() {
    let src = "|a|b|\n|-|:-:|\n|c|d|\n\nmid para\n\n|x|y|\n|-|-|\n|1|2|\n";
    let mut c = editor(src);
    c.set_viewport_size(800.0, 600.0);
    let mut target = RecordingTarget { scenes: 0 };
    c.render(&mut target);
    let before = rmark_layout::layout_digest_visible(c.layout());

    c.set_cursor(1); // inside the first table's header cell
    assert!(c.format_block());
    assert_eq!(
        c.source().text(),
        "| a   | b    |\n| --- | :--: |\n| c   | d    |\n\nmid para\n\n|x|y|\n|-|-|\n|1|2|\n",
        "only the caret's own table moves"
    );
    assert_eq!(
        rmark_layout::layout_digest_visible(c.layout()),
        before,
        "formatting must not move the rendered digest"
    );
}

/// `format_document` aligns / unifies / normalizes everything and the
/// whole pass is exactly one undo step.
#[test]
fn format_document_is_one_undo_step() {
    let src = "|a|b|\n|-|:-:|\n|c|d|\n\n1. one\n1. two\n\n__bold__ text\n";
    let mut c = editor(src);
    assert!(c.format_document());
    assert_eq!(
        c.source().text(),
        "| a   | b    |\n| --- | :--: |\n| c   | d    |\n\n1. one\n2. two\n\n**bold** text\n"
    );
    assert!(c.undo(), "the whole format pass is one undo group");
    assert_eq!(c.source().text(), src);
    assert!(!c.can_undo());
}

/// The G-3 invariant over every golden fixture: formatting changes
/// whitespace and delimiters only, so the `Rendered` layout digest is
/// identical before and after — on all of them. The pass's boolean is
/// asserted too, against an expectation computed from the pure kernel on
/// the ORIGINAL text — a refused pass (component false where the kernel
/// has edits) cannot hide behind a vacuous digest match (fix round 1).
#[test]
fn format_preserves_rendered_digest_on_every_golden_fixture() {
    let dir = support::golden::golden_dir().join("fixtures");
    let mut names: Vec<String> = std::fs::read_dir(&dir)
        .expect("fixture dir readable")
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| name.ends_with(".md"))
        .collect();
    names.sort();
    assert_eq!(names.len(), 12, "the golden fixture set is pinned");
    for name in names {
        let text = std::fs::read_to_string(dir.join(&name)).expect("fixture text readable");
        let mut c = editor(&text);
        c.set_viewport_size(800.0, 600.0);
        let mut target = RecordingTarget { scenes: 0 };
        c.render(&mut target);
        let before = rmark_layout::layout_digest_visible(c.layout());
        let doc = rmark_parser::parse(rmark_doc::Source::new(text.clone()), &Default::default());
        let kernel_edits =
            rmark_editor::format_document(&doc, &text, rmark_editor::FormatOptions::default());
        assert_eq!(
            c.format_document(),
            !kernel_edits.is_empty(),
            "{name}: the pass must apply exactly when the kernel computes edits"
        );
        assert_eq!(
            rmark_layout::layout_digest_visible(c.layout()),
            before,
            "{name}: formatting must not move the rendered digest"
        );
    }
}

/// CRLF documents keep CRLF: a format pass rewrites row content between
/// the terminators and never the terminators themselves.
#[test]
fn crlf_table_rows_keep_crlf() {
    let src = "|a|bb|\r\n|-|:-:|\r\n|ccc|d|\r\n";
    let mut c = editor(src);
    assert!(c.format_document());
    assert_eq!(
        c.source().text(),
        "| a   | bb   |\r\n| --- | :--: |\r\n| ccc | d    |\r\n"
    );
}
