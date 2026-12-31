#![cfg(feature = "editing")]
//! Editing over a real window (`#[gpui::test]`, rword's view_input.rs
//! shape): plain characters ride the input-handler channel exactly once,
//! the clipboard chords cut/undo, and set_editable switches modes.
//!
//! Review-focus 1 (rword review C1): printable keys produce NO kernel
//! KeyDown — the input-handler channel owns them; dual-channel delivery
//! inserts every character twice.

use gpui::{prelude::*, TestAppContext, VisualTestContext};
use rmark_component::{MarkdownConfig, Mode};
use rmark_gpui_view::{GpuiMarkdownHandle, MarkdownGpuiEvent, MarkdownGpuiView};
use std::sync::{Arc, Mutex};

fn editable_window(cx: &mut TestAppContext) -> gpui::WindowHandle<MarkdownGpuiView> {
    cx.update(|cx| {
        cx.open_window(Default::default(), |_, cx| {
            cx.new(|cx| {
                let mut view = MarkdownGpuiView::new(MarkdownConfig::default(), cx);
                assert!(view.set_editable(true, cx));
                view.load_source("", cx);
                view
            })
        })
        .unwrap()
    })
}

fn focus(window: &gpui::WindowHandle<MarkdownGpuiView>, vcx: &mut VisualTestContext) {
    let focus = window
        .update(vcx, |view, _, _| view.focus_handle.clone())
        .unwrap();
    window
        .update(vcx, |_, window, cx| window.focus(&focus, cx))
        .unwrap();
}

fn source(window: &gpui::WindowHandle<MarkdownGpuiView>, vcx: &mut VisualTestContext) -> String {
    window
        .update(vcx, |view, _, _| view.component.source().text().to_string())
        .unwrap()
}

/// Load `text` and park the caret at its end (source byte offset).
fn load_at_caret(
    window: &gpui::WindowHandle<MarkdownGpuiView>,
    vcx: &mut VisualTestContext,
    text: &str,
) {
    window
        .update(vcx, |view, _, cx| {
            view.load_source(text, cx);
            view.component.set_cursor(text.len());
        })
        .unwrap();
}

#[gpui::test]
fn plain_chars_insert_exactly_once(cx: &mut TestAppContext) {
    let window = editable_window(cx);
    let mut vcx = VisualTestContext::from_window(window.into(), cx);
    focus(&window, &mut vcx);

    vcx.simulate_keystrokes("b");
    assert_eq!(source(&window, &mut vcx), "b", "exactly one 'b', not 'bb'");
    vcx.simulate_keystrokes("a");
    assert_eq!(source(&window, &mut vcx), "ba");
}

#[gpui::test]
fn ctrl_a_then_ctrl_x_cuts_and_ctrl_z_restores(cx: &mut TestAppContext) {
    let window = editable_window(cx);
    let mut vcx = VisualTestContext::from_window(window.into(), cx);
    focus(&window, &mut vcx);
    vcx.simulate_keystrokes("ab");
    assert_eq!(source(&window, &mut vcx), "ab");

    vcx.simulate_keystrokes("ctrl-a");
    vcx.simulate_keystrokes("ctrl-x");
    let (clipboard, text) = window
        .update(&mut vcx, |view, window, cx| {
            (
                cx.read_from_clipboard()
                    .and_then(|item| item.text())
                    .unwrap_or_default(),
                view.component.source().text().to_string(),
            )
        })
        .unwrap();
    assert_eq!(clipboard, "ab", "cut wrote the clipboard");
    assert_eq!(text, "", "cut deleted the selection");

    vcx.simulate_keystrokes("ctrl-z");
    assert_eq!(source(&window, &mut vcx), "ab", "ctrl-z restored the text");
}

#[gpui::test]
fn ctrl_v_pastes_clipboard_text(cx: &mut TestAppContext) {
    let window = editable_window(cx);
    let mut vcx = VisualTestContext::from_window(window.into(), cx);
    focus(&window, &mut vcx);

    window
        .update(&mut vcx, |_, _, cx| {
            cx.write_to_clipboard(gpui::ClipboardItem::new_string("x".to_string()));
        })
        .unwrap();
    // The adapter reads the html flavor from the REAL OS clipboard
    // (appendix G-5 port) while the text above rides gpui's in-memory test
    // clipboard — with html-paste on (the editing feature maps it), an
    // html flavor left there by another app legitimately wins the paste
    // and its conversion is whatever that app copied. The env-independent
    // promise: the paste pipeline delivered non-empty content; "x" is
    // only promised when no html flavor is present.
    let had_html = rmark_component::clipboard_html::read_html_format().is_some();
    vcx.simulate_keystrokes("ctrl-v");
    let pasted = source(&window, &mut vcx);
    if had_html {
        assert!(
            !pasted.is_empty(),
            "ctrl-v pasted (html flavor present, content is the other app's)"
        );
    } else {
        assert!(pasted.contains("x"), "ctrl-v pasted the clipboard text");
    }
}

#[gpui::test]
fn set_editable_keeps_mode_and_types_in_rendered(cx: &mut TestAppContext) {
    let window = cx.update(|cx| {
        cx.open_window(Default::default(), |_, cx| {
            cx.new(|cx| MarkdownGpuiView::new(MarkdownConfig::default(), cx))
        })
        .unwrap()
    });
    let mut vcx = VisualTestContext::from_window(window.into(), cx);
    focus(&window, &mut vcx);

    assert_eq!(
        window
            .update(&mut vcx, |view, _, _| view.component.mode())
            .unwrap(),
        Mode::Rendered
    );
    let (ok, mode) = window
        .update(&mut vcx, |view, _, cx| {
            (view.set_editable(true, cx), view.component.mode())
        })
        .unwrap();
    assert!(ok);
    // F-6: turning editable leaves the layout mode alone — editing works
    // in every mode.
    assert_eq!(mode, Mode::Rendered, "editable keeps the current mode");
    vcx.simulate_keystrokes("b");
    assert_eq!(
        source(&window, &mut vcx),
        "b",
        "typing lands in Rendered mode"
    );

    // off again: the verbs stay callable, editing is refused, keys are inert
    window
        .update(&mut vcx, |view, _, cx| {
            assert!(view.set_editable(false, cx));
        })
        .unwrap();
    vcx.simulate_keystrokes("c");
    assert_eq!(
        source(&window, &mut vcx),
        "b",
        "no insertion once read-only"
    );
}

#[gpui::test]
fn tab_in_list_item_indents_and_view_keeps_focus(cx: &mut TestAppContext) {
    let window = editable_window(cx);
    let mut vcx = VisualTestContext::from_window(window.into(), cx);
    focus(&window, &mut vcx);
    load_at_caret(&window, &mut vcx, "- a");

    vcx.simulate_keystrokes("tab");
    assert_eq!(
        source(&window, &mut vcx),
        "  - a",
        "tab indents the list item — and nothing else lands"
    );
    vcx.simulate_keystrokes("b");
    assert_eq!(
        source(&window, &mut vcx),
        "  - ab",
        "focus stays with the view: 'b' typed after tab lands here"
    );
}

#[gpui::test]
fn bold_verb_wraps_and_emits_format_changed(cx: &mut TestAppContext) {
    let window = editable_window(cx);
    let mut vcx = VisualTestContext::from_window(window.into(), cx);
    focus(&window, &mut vcx);

    let (handle, entity) = window
        .update(&mut vcx, |_view, _, cx| {
            (GpuiMarkdownHandle::new(cx.entity()), cx.entity())
        })
        .unwrap();
    let events: Arc<Mutex<Vec<MarkdownGpuiEvent>>> = Arc::new(Mutex::new(Vec::new()));
    cx.update(|cx| {
        let sink = Arc::clone(&events);
        cx.subscribe(&entity, move |_, event: &MarkdownGpuiEvent, _| {
            sink.lock().unwrap().push(event.clone());
        })
        .detach();
    });

    cx.update(|cx| {
        handle.load_source("hello", cx);
        entity.update(cx, |view, _| view.component.set_selection(Some(0..5)));
    });
    let ok = cx.update(|cx| handle.bold(cx));
    assert!(ok, "bold applied to the selection");
    assert_eq!(source(&window, &mut vcx), "**hello**", "selection wrapped");

    let captured = events.lock().unwrap().clone();
    assert!(
        captured
            .iter()
            .any(|e| matches!(e, MarkdownGpuiEvent::FormatChanged(s) if s.bold)),
        "expected FormatChanged {{ bold: true }}, got {captured:?}"
    );
}

#[gpui::test]
fn enter_continues_list_in_live_preview(cx: &mut TestAppContext) {
    let window = editable_window(cx);
    let mut vcx = VisualTestContext::from_window(window.into(), cx);
    focus(&window, &mut vcx);
    window
        .update(&mut vcx, |view, _, cx| {
            view.set_mode(Mode::LivePreview, cx);
        })
        .unwrap();
    load_at_caret(&window, &mut vcx, "- a");

    vcx.simulate_keystrokes("enter");
    assert_eq!(
        source(&window, &mut vcx),
        "- a\n- ",
        "enter continues the list, exactly one newline channel"
    );
}

#[gpui::test]
fn format_state_reflects_heading(cx: &mut TestAppContext) {
    let window = editable_window(cx);
    let handle = window
        .update(cx, |_view, _, view_cx| {
            GpuiMarkdownHandle::new(view_cx.entity())
        })
        .unwrap();

    cx.update(|cx| {
        handle.load_source("## h", cx);
        handle.set_cursor(3, cx);
        let state = handle.format_state(cx);
        assert_eq!(state.heading, Some(2), "caret on '## h' reports heading 2");
    });
}
