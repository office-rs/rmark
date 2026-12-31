#![cfg(feature = "editing")]

//! Editing pipeline tests (spec §5.12, appendix E-2/E-4/E-6/E-10/E-11).

#[path = "support/mod.rs"]
mod support;

use rmark_component::{
    Duration, FrameNeed, Key, MarkdownComponent, MarkdownConfig, Modifiers, ReloadOutcome,
    ViewEvent,
};
use std::sync::{Arc, Mutex};

// ----- test helpers -----

struct RecordingTarget {
    scenes: usize,
}

impl rmark_component::RenderTarget for RecordingTarget {
    fn draw_scene(&mut self, _scene: &imaging::record::Scene) -> bool {
        self.scenes += 1;
        true
    }
}

/// A paint target that keeps the last scene for inspection.
struct CapturingTarget {
    scene: Option<imaging::record::Scene>,
}

impl rmark_component::RenderTarget for CapturingTarget {
    fn draw_scene(&mut self, scene: &imaging::record::Scene) -> bool {
        self.scene = Some(scene.clone());
        true
    }
}

/// Fills matching a 2 px caret bar at `caret` in the theme's text color.
fn caret_fills(scene: &imaging::record::Scene, caret: rmark_layout::Rect) -> usize {
    let color = rmark_theme::Theme::light().colors.text;
    let text_color = peniko::Color::from_rgba8(color.r, color.g, color.b, color.a);
    scene
        .commands()
        .iter()
        .filter(|command| {
            matches!(
                command,
                imaging::record::Command::Draw(id)
                    if matches!(
                        scene.draw_op(*id),
                        imaging::record::Draw::Fill {
                            shape: imaging::record::Geometry::Rect(rect),
                            brush: peniko::Brush::Solid(c),
                            ..
                        } if (rect.x0 - f64::from(caret.x0)).abs() < 0.01
                            && (rect.x1 - f64::from(caret.x0 + 2.0)).abs() < 0.01
                            && (rect.y0 - f64::from(caret.y0)).abs() < 0.01
                            && (rect.y1 - f64::from(caret.y1)).abs() < 0.01
                            && *c == text_color
                    )
            )
        })
        .count()
}

/// An editable component with golden fonts and one rendered frame.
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

fn key_down(c: &mut MarkdownComponent, key: Key, modifiers: Modifiers) {
    c.handle_event(&ViewEvent::KeyDown { key, modifiers });
}

fn plain(key: Key) -> ViewEvent {
    ViewEvent::KeyDown {
        key,
        modifiers: Modifiers::default(),
    }
}

fn revisions(c: &mut MarkdownComponent) -> Arc<Mutex<Vec<u64>>> {
    let seen: Arc<Mutex<Vec<u64>>> = Arc::new(Mutex::new(Vec::new()));
    let sink = seen.clone();
    c.on_change(Box::new(move |source| {
        sink.lock().unwrap().push(source.revision());
    }));
    seen
}

#[test]
fn editable_keeps_mode_and_reports_caret() {
    let mut c = editor("abc");
    // F-6: turning editable leaves the layout mode alone (the helper's
    // default is Rendered); the caret is reported as before.
    assert_eq!(c.mode(), rmark_component::Mode::Rendered);
    let caret = c.caret_rect().expect("caret after render");
    let expected = c.rect_of(0).expect("rect of 0");
    assert_eq!(caret.x0, expected.x0);
    assert_eq!(caret.y0, expected.y0);
    assert_eq!(caret.y1, expected.y1);
    // leaving editing reports the caret going away
    assert!(c.set_editable(false));
    assert!(!c.is_editable());
}

#[test]
fn typing_replaces_selection_and_bumps_revision() {
    let mut c = editor("abc");
    let seen = revisions(&mut c);
    let revision = c.revision();
    c.select(1, 2);
    assert_eq!(c.selection(), Some(1..2));
    key_down(&mut c, Key::Char('X'), Modifiers::default());
    assert_eq!(c.source().text(), "aXc");
    assert_eq!(c.revision(), revision + 1);
    assert!(c.is_dirty());
    assert_eq!(c.cursor(), 2);
    assert!(seen.lock().unwrap().contains(&(revision + 1)));
}

#[test]
fn undo_redo_restore_bytes_exactly() {
    let mut c = editor("x");
    c.set_cursor(c.source().len()); // type at the end
    c.set_clock_override(Some(0));
    key_down(&mut c, Key::Char('a'), Modifiers::default());
    c.set_clock_override(Some(600));
    key_down(&mut c, Key::Char('b'), Modifiers::default());
    c.set_clock_override(Some(1200));
    key_down(&mut c, Key::Char('c'), Modifiers::default());
    assert_eq!(c.source().text(), "xabc");
    assert!(c.can_undo());

    for expected in ["xab", "xa", "x"] {
        assert!(c.undo());
        assert_eq!(c.source().text(), expected);
    }
    assert!(!c.can_undo());
    assert!(c.can_redo());
    for expected in ["xa", "xab", "xabc"] {
        assert!(c.redo());
        assert_eq!(c.source().text(), expected);
    }
    assert!(!c.can_redo());
    assert!(c.can_undo());
}

#[test]
fn typing_coalesces_within_window() {
    let mut c = editor("");
    c.set_clock_override(Some(0));
    key_down(&mut c, Key::Char('a'), Modifiers::default());
    c.set_clock_override(Some(100));
    key_down(&mut c, Key::Char('b'), Modifiers::default());
    assert_eq!(c.source().text(), "ab");
    assert!(c.undo());
    assert_eq!(c.source().text(), "", "one undo clears both chars");

    c.set_clock_override(Some(700));
    key_down(&mut c, Key::Char('c'), Modifiers::default());
    assert_eq!(c.source().text(), "c");
    assert!(c.undo());
    assert_eq!(c.source().text(), "", "the late char needs its own undo");
    assert!(!c.can_undo());
}

#[test]
fn enter_uses_dominant_line_ending_and_paste_normalizes() {
    let mut c = editor("a\r\nb");
    c.set_cursor(3); // end of the first line
    key_down(&mut c, Key::Enter, Modifiers::default());
    assert!(
        c.source().text().contains("\r\n\r\n"),
        "Enter follows CRLF: {:?}",
        c.source().text()
    );
    c.handle_event(&ViewEvent::Paste {
        text: "x\ny".to_owned(),
        html: None,
    });
    assert!(
        c.source().text().contains("x\r\ny"),
        "paste normalizes LF to CRLF: {:?}",
        c.source().text()
    );
}

// The HTML-flavor tests ride the `html-paste` feature: with the feature
// off the component ignores `html` and these assertions would not hold.
#[cfg(feature = "html-paste")]
#[test]
fn paste_prefers_html_derived_markdown_when_richer() {
    // G-4: the markdown differs from the plain-text flavor and is richer,
    // so it wins (the bold survives the paste).
    let mut c = editor("");
    c.handle_event(&ViewEvent::Paste {
        text: "ab".to_owned(),
        html: Some("<p>a<b>b</b></p>".to_owned()),
    });
    assert_eq!(c.source().text(), "a**b**");
}

#[cfg(feature = "html-paste")]
#[test]
fn paste_falls_back_to_text_when_html_is_plain() {
    // The conversion equals the plain text: using it would only add escape
    // noise, so the text flavor wins (G-4's "≠ text" guard).
    let mut c = editor("");
    c.handle_event(&ViewEvent::Paste {
        text: "ab".to_owned(),
        html: Some("<p>ab</p>".to_owned()),
    });
    assert_eq!(c.source().text(), "ab");
}

#[cfg(feature = "html-paste")]
#[test]
fn paste_normalizes_line_endings() {
    // A CRLF document keeps its dominant style across a multi-paragraph
    // markdown paste.
    let mut c = editor("a\r\nb");
    c.set_cursor(3);
    c.handle_event(&ViewEvent::Paste {
        text: "x\ny".to_owned(),
        html: Some("<p>x</p><p>y</p>".to_owned()),
    });
    assert!(
        c.source().text().contains("x\r\n\r\ny"),
        "markdown paste normalizes to CRLF: {:?}",
        c.source().text()
    );
}

#[test]
fn tab_follows_line_indent_style() {
    let mut c = editor("\tfoo\n    bar\n");
    c.set_cursor(1); // inside the tab-indented line
    key_down(&mut c, Key::Tab, Modifiers::default());
    assert!(
        c.source().text().starts_with("\t\tfoo"),
        "{:?}",
        c.source().text()
    );

    let bar = c.source().text().find("bar").expect("bar");
    c.set_cursor(bar);
    key_down(&mut c, Key::Tab, Modifiers::default());
    assert!(
        c.source().text().contains("        bar"),
        "spaces line takes four spaces: {:?}",
        c.source().text()
    );
}

#[test]
fn shift_arrows_extend_and_ctrl_arrow_moves_by_word() {
    let mut c = editor("foo bar");
    c.set_cursor(0);
    key_down(
        &mut c,
        Key::Right,
        Modifiers {
            ctrl: true,
            shift: false,
            alt: false,
        },
    );
    assert_eq!(c.cursor(), 4, "Ctrl+Right moves by word");
    key_down(
        &mut c,
        Key::Right,
        Modifiers {
            ctrl: false,
            shift: true,
            alt: false,
        },
    );
    assert_eq!(c.selection(), Some(4..5), "Shift+Right extends");
    // collapsing without shift: Left goes to the selection start
    key_down(&mut c, Key::Left, Modifiers::default());
    assert_eq!(c.cursor(), 4);
    assert_eq!(c.selection(), None);
}

#[test]
fn up_down_move_by_visual_line() {
    let mut c = editor("aaa\nbbb\nccc");
    // Rendered mode lays paragraphs with margins between them, so a
    // half-row probe across a paragraph boundary is ambiguous; this pins
    // the source-mode line motion (F-6 keeps editing mode-independent —
    // the other tests here exercise it in the default Rendered mode).
    c.set_mode(rmark_component::Mode::Source);
    let mut t = RecordingTarget { scenes: 0 };
    c.render(&mut t);
    c.set_cursor(5); // middle of the second line
    key_down(&mut c, Key::Up, Modifiers::default());
    let up = c.cursor();
    assert!(up <= 3, "Up lands on the first line, got {up}");
    // Up on the first line: no scroll, caret stays on the line
    c.set_cursor(1);
    let scroll_before = c.scroll_position().1;
    key_down(&mut c, Key::Up, Modifiers::default());
    assert_eq!(c.scroll_position().1, scroll_before, "no scroll at the top");
    assert!(c.cursor() <= 3, "caret stays on the first line");
    // Down from the first line lands on the second
    c.set_cursor(1);
    key_down(&mut c, Key::Down, Modifiers::default());
    assert!(c.cursor() >= 4 && c.cursor() <= 7, "Down lands on line 2");
}

#[test]
fn ime_preedit_then_commit_inserts_once() {
    let mut c = editor("");
    c.handle_event(&ViewEvent::ImePreedit {
        text: "ni".to_owned(),
        cursor: None,
    });
    assert_eq!(c.source().text(), "", "preedit never touches the source");
    // keypresses during composition are ignored (E-7 anti double insert)
    key_down(&mut c, Key::Char('n'), Modifiers::default());
    assert_eq!(c.source().text(), "");
    c.handle_event(&ViewEvent::ImeCommit {
        text: "你".to_owned(),
    });
    assert_eq!(c.source().text(), "你", "committed exactly once");
    // composition is over: plain keys flow again
    key_down(&mut c, Key::Char('n'), Modifiers::default());
    assert_eq!(c.source().text(), "你n");
}

#[test]
fn direct_ime_commit_without_preedit_inserts_once() {
    let mut c = editor("");
    c.handle_event(&ViewEvent::ImeCommit {
        text: "好".to_owned(),
    });
    assert_eq!(c.source().text(), "好");
    let bytes = c.source().text();
    assert_eq!(bytes.matches('好').count(), 1);
}

#[test]
fn undo_during_composition_cancels_preedit() {
    let mut c = editor("");
    c.handle_event(&ViewEvent::ImeCommit {
        text: "你".to_owned(),
    });
    assert_eq!(c.source().text(), "你");
    c.handle_event(&ViewEvent::ImePreedit {
        text: "ni".to_owned(),
        cursor: None,
    });
    assert!(c.undo(), "undo cancels the composition");
    assert_eq!(c.source().text(), "", "the committed text is undone");
    // preedit is gone: keys flow again
    key_down(&mut c, Key::Char('x'), Modifiers::default());
    assert_eq!(c.source().text(), "x");
}

#[test]
fn caret_stays_in_viewport_after_enter_at_bottom() {
    let mut c = MarkdownComponent::new_native(MarkdownConfig {
        viewport_height: 600.0,
        ..MarkdownConfig::default()
    });
    let fonts = support::golden::golden_fonts();
    c.register_font_data(fonts.0);
    c.register_font_data(fonts.1);
    assert!(c.set_editable(true));
    let body: String = std::iter::repeat_n("line\n", 80).collect(); // far beyond 600 px
    c.load_source(&body);
    let mut target = RecordingTarget { scenes: 0 };
    c.render(&mut target);
    let last = c.source().text().len();
    c.set_cursor(last);
    key_down(&mut c, Key::Enter, Modifiers::default());
    let caret = c.caret_rect().expect("caret after Enter");
    assert!(caret.y1 <= 560.0, "caret kept in view, y1 = {}", caret.y1);
}

#[test]
fn blink_toggles_every_500ms_and_needs_frame_reports_at() {
    let mut c = editor("x");
    c.handle_event(&ViewEvent::FocusGained);
    // the focus change dirties the scene; render it away so the blink is
    // the only pending work
    let mut target = RecordingTarget { scenes: 0 };
    c.render(&mut target);
    c.set_clock_override(Some(0));
    assert!(
        matches!(c.needs_frame(), FrameNeed::At(d) if d <= Duration::from_millis(500)),
        "editable + focused reports the next blink, got {:?}",
        c.needs_frame()
    );
    c.set_clock_override(Some(499));
    assert!(!c.tick_blink(), "not due yet");
    c.set_clock_override(Some(500));
    assert!(c.tick_blink(), "flips at the deadline");
    // the second tick in the same millisecond does not flip again
    assert!(!c.tick_blink());
    c.set_clock_override(Some(1000));
    assert!(c.tick_blink(), "flips again 500 ms later");
}

#[test]
fn reload_clears_history_and_marks_clean() {
    let mut c = editor("abc");
    key_down(&mut c, Key::Char('Z'), Modifiers::default());
    assert!(c.is_dirty());
    assert!(c.can_undo());
    c.reload("x");
    assert_eq!(c.source().text(), "x");
    assert!(!c.can_undo());
    assert!(!c.is_dirty());
    assert_eq!(c.cursor(), 0);
}

#[test]
fn focus_lost_commits_preedit_and_hides_caret() {
    let mut c = editor("abc");
    c.handle_event(&ViewEvent::FocusGained);
    let caret = c.caret_rect().expect("caret before focus loss");
    let mut t = CapturingTarget { scene: None };
    c.render(&mut t);
    let scene = t.scene.expect("rendered");
    assert_eq!(
        caret_fills(&scene, caret),
        1,
        "the focused caret paints exactly one bar"
    );

    c.handle_event(&ViewEvent::ImePreedit {
        text: "ni".to_owned(),
        cursor: None,
    });
    let mut t = CapturingTarget { scene: None };
    c.render(&mut t);
    let scene = t.scene.expect("rendered");
    assert_eq!(
        caret_fills(&scene, caret),
        0,
        "the caret hides during composition"
    );

    c.handle_event(&ViewEvent::FocusLost);
    assert_eq!(c.source().text(), "niabc", "focus loss force-commits");
    assert!(c.caret_rect().is_some(), "the caret geometry survives");
    let mut t = CapturingTarget { scene: None };
    c.render(&mut t);
    let scene = t.scene.expect("rendered");
    assert_eq!(
        caret_fills(&scene, caret),
        0,
        "no caret bar in the scene after focus loss"
    );
}

#[test]
fn rejected_edits_leave_the_source_untouched() {
    // A byte offset inside a multi-byte char is dropped (the component
    // path clamps, but the public apply() guards the contract).
    let mut c = editor("中文");
    assert!(!c.apply(rmark_component::TextEdit::insert(1, "x")));
    assert_eq!(c.source().text(), "中文");
    assert!(!c.is_dirty());
    // F-6: once editable, edits apply in every mode — Rendered included.
    c.set_mode(rmark_component::Mode::Rendered);
    assert!(c.apply(rmark_component::TextEdit::insert(0, "x")));
    assert_eq!(c.source().text(), "x中文");
}

#[test]
fn click_moves_caret_and_typing_lands_there() {
    let mut c = editor("hello world");
    let rect = c.rect_of(6).expect("rect of 6");
    let (x, y) = (rect.x0 + rect.width() / 2.0, rect.y0 + rect.height() / 2.0);
    // plain click: the caret (and any subsequent typing) must move there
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
    assert_eq!(c.cursor(), 6, "a click moves the caret");
    assert_eq!(c.selection(), None);
    key_down(&mut c, Key::Char('X'), Modifiers::default());
    assert_eq!(
        c.source().text(),
        "hello Xworld",
        "typing lands at the click"
    );

    // drag-select: the caret rides the head (fresh doc: the earlier 'X'
    // made it 12 chars)
    c.reload("hello world");
    let r0 = c.rect_of(0).expect("rect of 0");
    let r11 = c.rect_of(11).expect("rect of 11");
    c.handle_event(&ViewEvent::MouseDown {
        button: rmark_component::MouseButton::Left,
        x: r0.x0 + r0.width() / 2.0,
        y: r0.y0 + 1.0,
        modifiers: Modifiers::default(),
        click_count: 1,
    });
    c.handle_event(&ViewEvent::MouseMove {
        x: r11.x0 + r11.width() / 2.0,
        y: r11.y0 + 1.0,
    });
    assert_eq!(c.selection(), Some(0..11));
    assert_eq!(c.cursor(), 11, "the drag head is the caret");
    key_down(&mut c, Key::Char('!'), Modifiers::default());
    assert_eq!(c.source().text(), "!", "typing replaces the drag selection");
    let mut t = RecordingTarget { scenes: 0 };
    c.render(&mut t); // re-layout the replaced doc before the next probe

    // double click: the cluster is selected, caret at its end (probe the
    // only rendered char — offset 1 is the virtual trailing line)
    let rw = c.rect_of(0).expect("rect of 0");
    c.handle_event(&ViewEvent::MouseDown {
        button: rmark_component::MouseButton::Left,
        x: rw.x0 + rw.width() / 2.0,
        y: rw.y0 + 1.0,
        modifiers: Modifiers::default(),
        click_count: 2,
    });
    assert_eq!(c.selection(), Some(0..1), "double click picks the cluster");
    assert_eq!(c.cursor(), 1, "double-click caret at the cluster end");
}

// ----- external changes (appendix G-2: reload_merge + saved_text) -----

#[test]
fn reload_merge_when_clean_reloads_silently() {
    let mut c = editor("abc");
    assert!(!c.is_dirty());
    let outcome = c.reload_merge("xyz");
    assert_eq!(outcome, ReloadOutcome::Reloaded);
    assert_eq!(c.source().text(), "xyz");
    assert!(!c.can_undo(), "a silent reload clears the history");
    assert!(!c.is_dirty());
    assert_eq!(c.saved_text(), "xyz", "the reload refreshes the snapshot");
}

#[test]
fn reload_merge_merges_disjoint_edit_and_stays_dirty() {
    let mut c = editor("alpha\nbeta\ngamma\ndelta\n");
    // Local edit: line 2 ("beta\n" is bytes 6..11).
    assert!(c.apply(rmark_component::TextEdit::replace(6..11, "beta local\n")));
    assert!(c.is_dirty());
    // The external change rewrites line 4, two lines below the local edit.
    let incoming = "alpha\nbeta\ngamma\nDELTA\n";
    let outcome = c.reload_merge(incoming);
    assert_eq!(outcome, ReloadOutcome::Merged);
    assert_eq!(
        c.source().text(),
        "alpha\nbeta local\ngamma\nDELTA\n",
        "both the local and the external change are in"
    );
    assert!(c.is_dirty(), "the local edits are still un-saved");
    assert_eq!(
        c.saved_text(),
        incoming,
        "the snapshot moved to the external text"
    );
    // One undo steps back to exactly the pre-merge local state: the merge
    // landed as one undo group on top of the local edit's own group.
    assert!(c.undo());
    assert_eq!(c.source().text(), "alpha\nbeta local\ngamma\ndelta\n");
}

#[test]
fn reload_merge_conflict_leaves_text_untouched() {
    let mut c = editor("alpha\nbeta\ngamma\n");
    assert!(c.apply(rmark_component::TextEdit::replace(6..11, "beta local\n")));
    let revision = c.revision();
    let text = c.source().text().to_owned();
    let caret = c.cursor();
    // The external change hits the same line the local edit did.
    let outcome = c.reload_merge("alpha\nbeta external\ngamma\n");
    assert_eq!(outcome, ReloadOutcome::Conflict);
    assert_eq!(c.source().text(), text);
    assert_eq!(c.revision(), revision);
    assert_eq!(c.cursor(), caret);
    assert_eq!(
        c.saved_text(),
        "alpha\nbeta\ngamma\n",
        "the snapshot is untouched"
    );
    assert!(c.can_undo(), "the history is untouched");
    assert!(c.is_dirty());
}

#[test]
fn saved_text_tracks_load_reload_and_mark_saved() {
    let mut c = editor("first");
    assert_eq!(
        c.saved_text(),
        "first",
        "load_source snapshots the loaded text"
    );
    c.reload("second");
    assert_eq!(c.saved_text(), "second", "reload refreshes the snapshot");
    // A local edit moves the text but never the snapshot.
    c.apply(rmark_component::TextEdit::insert(0, "x"));
    assert_eq!(c.source().text(), "xsecond");
    assert_eq!(c.saved_text(), "second");
    assert!(c.is_dirty());
    c.mark_saved();
    assert_eq!(
        c.saved_text(),
        "xsecond",
        "mark_saved snapshots the current text"
    );
    assert!(!c.is_dirty());
}
