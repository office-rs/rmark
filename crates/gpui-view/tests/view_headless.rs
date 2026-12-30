//! Headless `MarkdownGpuiView` behaviour over `TestAppContext` /
//! `VisualTestContext` (rword's `view_input.rs` / `scale_factor.rs`
//! pattern, read-only face).

use gpui::{Modifiers, Point, TestAppContext, VisualTestContext, prelude::*};
use rmark_component::MarkdownConfig;
use rmark_gpui_view::{GpuiMarkdownHandle, MarkdownGpuiView};

/// A window whose root IS the markdown view (element origin at 0,0, so
/// window px == viewport px).
fn open_view(
    cx: &mut TestAppContext,
) -> (
    gpui::WindowHandle<MarkdownGpuiView>,
    gpui::Entity<MarkdownGpuiView>,
    VisualTestContext,
) {
    let (window, entity) = cx.update(|cx| {
        let window = cx
            .open_window(Default::default(), |_, cx| {
                cx.new(|cx| MarkdownGpuiView::new(MarkdownConfig::default(), cx))
            })
            .unwrap();
        let entity = window.entity(cx).unwrap();
        (window, entity)
    });
    let vcx = VisualTestContext::from_window(window.into(), cx);
    (window, entity, vcx)
}

/// Draw one frame (runs prepaint + paint: resize, record, replay). Uses
/// `vcx.update` — unlike `window.update`, it does not lease the root
/// entity, which `window.draw` re-enters (rword's scale_factor note).
fn draw(_window: &gpui::WindowHandle<MarkdownGpuiView>, vcx: &mut VisualTestContext) {
    vcx.update(|window, cx| {
        let _clear = window.draw(cx);
    });
}

fn focus(window: &gpui::WindowHandle<MarkdownGpuiView>, vcx: &mut VisualTestContext) {
    let handle = window
        .update(vcx, |view, _, _| view.focus_handle.clone())
        .unwrap();
    let _focused = window.update(vcx, |_, window, cx| window.focus(&handle, cx));
}

#[gpui::test]
fn ctrl_a_selects_all_through_the_element(cx: &mut TestAppContext) {
    let (window, _entity, mut vcx) = open_view(cx);
    window
        .update(&mut vcx, |view, _, cx| {
            view.load_source("# T\n\ntext", cx);
        })
        .unwrap();
    draw(&window, &mut vcx);
    focus(&window, &mut vcx);

    vcx.simulate_keystrokes("ctrl-a");
    let selection = window
        .update(&mut vcx, |view, _, _| view.component.selection())
        .unwrap();
    assert_eq!(selection, Some(0..9), "ctrl+a selects the whole document");
}

#[gpui::test]
fn click_selects_and_ctrl_c_writes_clipboard(cx: &mut TestAppContext) {
    let (window, _entity, mut vcx) = open_view(cx);
    window
        .update(&mut vcx, |view, _, cx| {
            view.load_source("hello world", cx);
        })
        .unwrap();
    draw(&window, &mut vcx);
    focus(&window, &mut vcx);

    // Select everything, then a plain click collapses the selection.
    vcx.simulate_keystrokes("ctrl-a");
    let sel = window
        .update(&mut vcx, |view, _, _| view.component.selection())
        .unwrap();
    assert_eq!(sel, Some(0..11));

    let pos = window
        .update(&mut vcx, |view, _, _| {
            view.component
                .rect_of(0)
                .map(|r| {
                    Point::new(
                        gpui::px((r.x0 + r.x1) / 2.0),
                        gpui::px((r.y0 + r.y1) / 2.0),
                    )
                })
                .expect("rect of first char")
        })
        .unwrap();
    vcx.simulate_click(pos, Modifiers::default());
    let sel = window
        .update(&mut vcx, |view, _, _| view.component.selection())
        .unwrap();
    assert_eq!(sel, None, "a plain click clears the selection");

    // Ctrl+C writes the (re-selected) text to the platform clipboard.
    vcx.simulate_keystrokes("ctrl-a");
    vcx.simulate_keystrokes("ctrl-c");
    let text = window
        .update(&mut vcx, |_, _, cx| {
            cx.read_from_clipboard().and_then(|item| item.text())
        })
        .unwrap();
    assert_eq!(text.as_deref(), Some("hello world"));
}

#[gpui::test]
fn scale_factor_change_keeps_kernel_at_one(cx: &mut TestAppContext) {
    let (window, _entity, mut vcx) = open_view(cx);
    draw(&window, &mut vcx);

    // The window moves to a 150% display: same logical size, new scale.
    vcx.simulate_scale_factor_change(1.5);
    draw(&window, &mut vcx);

    let scale = window
        .update(&mut vcx, |view, _, _| view.component.config().scale_factor)
        .unwrap();
    assert_eq!(
        scale, 1.0,
        "gpui px is logical; the framework applies the display scale at present"
    );
}

#[gpui::test]
fn paint_records_and_replays_without_panic(cx: &mut TestAppContext) {
    let (window, entity, mut vcx) = open_view(cx);
    window
        .update(&mut vcx, |view, _, cx| {
            view.load_source(
                "# 标题\n\n**粗体** text\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\n```rust\nfn x() {}\n```\n",
                cx,
            );
        })
        .unwrap();
    draw(&window, &mut vcx);
    cx.run_until_parked();

    // Focus transitions drive FocusGained/FocusLost — neither may panic.
    focus(&window, &mut vcx);
    draw(&window, &mut vcx);
    let other = vcx.update(|_, cx| cx.focus_handle());
    window
        .update(&mut vcx, |_, window, cx| window.focus(&other, cx))
        .unwrap();
    draw(&window, &mut vcx);

    // The handle verbs work headlessly too (App-level reads — a
    // `window.update` lease on the root entity would collide).
    let handle = GpuiMarkdownHandle::new(entity);
    let rev = cx.update(|cx| handle.revision(cx));
    assert_eq!(rev, 1);
    let outline = cx.update(|cx| handle.outline(cx));
    assert_eq!(outline.len(), 1);
}
