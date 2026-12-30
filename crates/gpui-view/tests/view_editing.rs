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
use rmark_gpui_view::MarkdownGpuiView;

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
    vcx.simulate_keystrokes("ctrl-v");
    assert!(
        source(&window, &mut vcx).contains("x"),
        "ctrl-v pasted the clipboard text"
    );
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
