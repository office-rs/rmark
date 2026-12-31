//! Headless `MarkdownWidget` behaviour over `masonry_testing::TestHarness`
//! (rword's `word_widget_harness.rs` shape, read-only face).
//!
//! Geometry assertions use `probe(rect_of(..))` relative rectangles and
//! component-level reads — never absolute pixels — so system fonts are
//! fine and no golden subset is needed.

use std::sync::{Arc, Mutex};

use masonry_testing::TestHarness;
use rmark_component::{FrameNeed, MarkdownConfig, Progressive};
use rmark_layout::BlockContent;
use rmark_xilem_view::{command_queue, MarkdownCommand, MarkdownWidget, MarkdownWidgetAction};
use xilem::masonry::core::keyboard::{Key as MasonryKey, KeyState};
// The named editing keys (Tab/Enter tests) exist on the editing face only.
#[cfg(feature = "editing")]
use xilem::masonry::core::keyboard::NamedKey;
use xilem::masonry::core::{
    Handled, KeyboardEvent, Modifiers, PointerButton, PointerButtonEvent, PointerEvent, PointerId,
    PointerInfo, PointerScrollEvent, PointerState, PointerType, ScrollDelta, TextEvent, Widget,
};
use xilem::masonry::dpi::{PhysicalPosition, PhysicalSize};
use xilem::masonry::theme::default_property_set;

/// A `PointerInfo` for the primary mouse (mirrors the harness's own const).
const MOUSE: PointerInfo = PointerInfo {
    pointer_id: Some(PointerId::PRIMARY),
    persistent_device_id: None,
    pointer_type: PointerType::Mouse,
};

fn create_harness(config: MarkdownConfig) -> TestHarness<MarkdownWidget> {
    let mut harness = TestHarness::create_with_size(
        default_property_set(),
        MarkdownWidget::new(config).prepare(),
        PhysicalSize::new(800, 600),
    );
    // The reference hosts focus the view at startup; mirror that so
    // keyboard events reach the widget like they do in a real window.
    harness.focus_on(Some(harness.root_id()));
    harness
}

fn probe<R: Send + 'static>(
    harness: &mut TestHarness<MarkdownWidget>,
    f: impl Fn(&mut rmark_component::MarkdownComponent) -> R + Send + Sync + 'static,
) -> R {
    let out = Arc::new(Mutex::new(None));
    let sink = out.clone();
    let command: MarkdownCommand =
        MarkdownCommand::component(move |c| *sink.lock().unwrap() = Some(f(c)));
    harness.edit_root_widget(|mut w| MarkdownWidget::with_component(&mut w, &command));
    let result = out.lock().unwrap().take().expect("probe ran");
    result
}

fn run_command(harness: &mut TestHarness<MarkdownWidget>, command: &MarkdownCommand) {
    harness.edit_root_widget(|mut w| MarkdownWidget::with_component(&mut w, command));
}

fn load(harness: &mut TestHarness<MarkdownWidget>, text: &str) {
    let text = text.to_string();
    run_command(
        harness,
        &MarkdownCommand::component(move |c| c.load_source(&text)),
    );
    // Real hosts paint right after a load; the first paint builds the
    // layout and issues the image requests.
    harness.render();
}

fn queue() -> rmark_xilem_view::MarkdownCommandQueue {
    command_queue()
}

fn drain_actions(harness: &mut TestHarness<MarkdownWidget>) -> Vec<MarkdownWidgetAction> {
    let mut out = Vec::new();
    while let Some((action, _)) = harness.pop_action::<MarkdownWidgetAction>() {
        out.push(action);
    }
    out
}

fn click(harness: &mut TestHarness<MarkdownWidget>, x: f64, y: f64) {
    let state = || PointerState {
        position: PhysicalPosition::new(x, y),
        count: 1,
        ..PointerState::default()
    };
    harness.process_pointer_event(PointerEvent::Down(PointerButtonEvent {
        pointer: MOUSE,
        button: Some(PointerButton::Primary),
        state: state(),
    }));
    harness.process_pointer_event(PointerEvent::Up(PointerButtonEvent {
        pointer: MOUSE,
        button: Some(PointerButton::Primary),
        state: state(),
    }));
}

fn wheel(
    harness: &mut TestHarness<MarkdownWidget>,
    delta: ScrollDelta,
    scale_agnostic_mods: Modifiers,
) -> Handled {
    harness.process_pointer_event(PointerEvent::Scroll(PointerScrollEvent {
        pointer: MOUSE,
        delta,
        state: PointerState {
            position: PhysicalPosition::new(400.0, 300.0),
            modifiers: scale_agnostic_mods,
            ..PointerState::default()
        },
    }))
}

fn key_down(
    harness: &mut TestHarness<MarkdownWidget>,
    key: MasonryKey,
    modifiers: Modifiers,
) -> Handled {
    harness.process_text_event(TextEvent::Keyboard(KeyboardEvent {
        state: KeyState::Down,
        key,
        modifiers,
        ..KeyboardEvent::default()
    }))
}

/// N paragraphs of filler: `large_markdown(200)` comfortably exceeds the
/// 600 px viewport, `large_markdown(2000)` exercises the progressive tail.
fn large_markdown(paragraphs: usize) -> String {
    let mut s = String::new();
    for i in 0..paragraphs {
        s.push_str(&format!(
            "Paragraph {i} with enough text to wrap onto its own line.\n\n"
        ));
    }
    s
}

/// Center of a component-space rect (viewport coords; scroll is zero in
/// these tests).
fn center(r: rmark_component::LayoutRect) -> (f64, f64) {
    (
        f64::from((r.x0 + r.x1) / 2.0),
        f64::from((r.y0 + r.y1) / 2.0),
    )
}

#[test]
fn load_renders_and_reports_outline() {
    let mut harness = create_harness(MarkdownConfig::default());
    load(&mut harness, "# T\n\ntext");

    let actions = drain_actions(&mut harness);
    assert!(
        actions.contains(&MarkdownWidgetAction::Changed(1)),
        "expected Changed(1), got {actions:?}"
    );
    assert!(actions.iter().any(|a| matches!(
        a,
        MarkdownWidgetAction::OutlineChanged(items)
            if items.len() == 1 && items[0].level == 1 && items[0].id == "t"
    )));

    let img = harness.render();
    assert!(
        img.pixels().any(|p| p[0] < 200 && p[1] < 200 && p[2] < 200),
        "rendered frame should contain dark (text) pixels"
    );
}

#[test]
fn drag_select_emits_selection_and_text() {
    let mut harness = create_harness(MarkdownConfig::default());
    // "hello worlds": the drag ends on the last cell's start (offset 11)
    // so the selection covers exactly "world" (6..11).
    load(&mut harness, "hello worlds");

    let r6 = probe(&mut harness, |c| c.rect_of(6).expect("rect of 6"));
    let r11 = probe(&mut harness, |c| c.rect_of(11).expect("rect of 11"));
    let (x6, y6) = center(r6);
    let (x11, y11) = center(r11);

    let state = |x: f64, y: f64| PointerState {
        position: PhysicalPosition::new(x, y),
        count: 1,
        ..PointerState::default()
    };
    harness.process_pointer_event(PointerEvent::Down(PointerButtonEvent {
        pointer: MOUSE,
        button: Some(PointerButton::Primary),
        state: state(x6, y6),
    }));
    harness.process_pointer_event(PointerEvent::Move(xilem::masonry::core::PointerUpdate {
        pointer: MOUSE,
        current: state(x11, y11),
        coalesced: Vec::new(),
        predicted: Vec::new(),
    }));
    harness.process_pointer_event(PointerEvent::Up(PointerButtonEvent {
        pointer: MOUSE,
        button: Some(PointerButton::Primary),
        state: state(x11, y11),
    }));

    let actions = drain_actions(&mut harness);
    assert!(
        actions.contains(&MarkdownWidgetAction::SelectionChanged(Some(6..11))),
        "expected SelectionChanged(Some(6..11)), got {actions:?}"
    );
    assert_eq!(probe(&mut harness, |c| c.selected_text()), "world");
}

#[test]
fn ctrl_a_selects_all_and_ctrl_c_copies_text() {
    let mut harness = create_harness(MarkdownConfig::default());
    load(&mut harness, "hello world");

    let handled = key_down(
        &mut harness,
        MasonryKey::Character("a".into()),
        Modifiers::CONTROL,
    );
    assert_eq!(handled, Handled::Yes);
    let actions = drain_actions(&mut harness);
    assert!(
        actions.contains(&MarkdownWidgetAction::SelectionChanged(Some(0..11))),
        "expected SelectionChanged(Some(0..11)), got {actions:?}"
    );

    let handled = key_down(
        &mut harness,
        MasonryKey::Character("c".into()),
        Modifiers::CONTROL,
    );
    assert_eq!(handled, Handled::Yes);
    assert_eq!(harness.clipboard_contents(), "hello world");
}

#[test]
fn wheel_scrolls_in_logical_pixels() {
    let mut harness = create_harness(MarkdownConfig::default());
    load(&mut harness, &large_markdown(200));

    // Wheel down: winit passes negative physical y; the adapter negates
    // and divides out the (1.0) scale — 120 logical px down.
    let handled = wheel(
        &mut harness,
        ScrollDelta::PixelDelta(PhysicalPosition::new(0.0, -120.0)),
        Modifiers::empty(),
    );
    assert_eq!(handled, Handled::Yes);
    assert_eq!(probe(&mut harness, |c| c.scroll_position()).1, 120.0);

    // LineDelta: 20 px per notch, 3 notches down = 60 more.
    let handled = wheel(
        &mut harness,
        ScrollDelta::LineDelta(0.0, -3.0),
        Modifiers::empty(),
    );
    assert_eq!(handled, Handled::Yes);
    assert_eq!(probe(&mut harness, |c| c.scroll_position()).1, 180.0);
}

#[test]
fn link_click_routes_urls_and_scrolls_anchors() {
    let mut harness = create_harness(MarkdownConfig::default());
    // Links first (visible at scroll 0), the anchor heading reachable, and
    // enough content BELOW that scrolling to `## B` leaves the offset
    // positive (a three-line doc clamps to 0).
    let doc = format!("[a](#b)\n\n## B\n\n[u](http://x)\n\n{}", large_markdown(30));
    load(&mut harness, &doc);

    // Click the external link: the adapter routes it to the host. The 'u'
    // glyph's source offset (markers are not laid, so a marker offset has
    // no rect).
    let u_offset = doc.find("[u]").unwrap() + 1;
    let ru = probe(&mut harness, move |c| {
        c.rect_of(u_offset).expect("rect of u")
    });
    let (xu, yu) = center(ru);
    click(&mut harness, xu, yu);
    let actions = drain_actions(&mut harness);
    assert!(
        actions.contains(&MarkdownWidgetAction::LinkClick(
            rmark_component::LinkTarget::Url("http://x".to_string())
        )),
        "expected LinkClick(Url), got {actions:?}"
    );

    // Click the anchor link: no host action; the component scrolls.
    let ra = probe(&mut harness, |c| c.rect_of(1).expect("rect of a"));
    let (xa, ya) = center(ra);
    click(&mut harness, xa, ya);
    let actions = drain_actions(&mut harness);
    assert!(
        !actions
            .iter()
            .any(|a| matches!(a, MarkdownWidgetAction::LinkClick(_))),
        "anchor clicks must not surface as LinkClick, got {actions:?}"
    );
    assert!(probe(&mut harness, |c| c.scroll_position()).1 > 0.0);
}

#[test]
fn needs_frame_drives_anim_until_idle_layout_completes() {
    let config = MarkdownConfig {
        progressive: Progressive::Idle,
        ..MarkdownConfig::default()
    };
    let mut harness = create_harness(config);
    load(&mut harness, &large_markdown(2000));
    harness.render();
    assert_eq!(
        probe(&mut harness, |c| c.needs_frame()),
        FrameNeed::At(rmark_component::Duration::ZERO),
        "pending tail should ask for a timed frame"
    );

    let mut layout_completes = 0;
    for _ in 0..200 {
        for action in drain_actions(&mut harness) {
            if matches!(action, MarkdownWidgetAction::LayoutComplete) {
                layout_completes += 1;
            }
        }
        if !probe(&mut harness, |c| c.layout().pending) {
            break;
        }
        harness.render();
    }
    for action in drain_actions(&mut harness) {
        if matches!(action, MarkdownWidgetAction::LayoutComplete) {
            layout_completes += 1;
        }
    }
    assert_eq!(
        layout_completes, 1,
        "the tail completion fires exactly once"
    );
    assert!(
        !probe(&mut harness, |c| c.layout().pending),
        "tail finished within the loop budget"
    );
    assert_eq!(probe(&mut harness, |c| c.needs_frame()), FrameNeed::None);
}

/// A genuine 2×2 red PNG (color type 2, RGB) — same bytes the unit tests
/// use; the component decodes them in `provide_image`.
const PNG_2X2: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 2, 0, 0, 0, 2, 8, 2, 0,
    0, 0, 253, 212, 154, 115, 0, 0, 0, 19, 73, 68, 65, 84, 120, 156, 99, 248, 207, 192, 240, 159,
    1, 140, 255, 51, 48, 0, 0, 31, 238, 3, 253, 53, 27, 0, 51, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66,
    96, 130,
];

#[test]
fn image_inbox_feeds_provide_image() {
    let mut harness = create_harness(MarkdownConfig::default());
    let dir = std::env::temp_dir().join(format!("rmark-widget-img-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("p.png"), PNG_2X2).unwrap();

    harness.edit_root_widget(|mut w| {
        MarkdownWidget::set_image_base(&mut w, dir.clone());
    });
    load(&mut harness, "![a](p.png)"); // first paint lays the placeholder and requests
                                       // A touch point drains the response into `provide_image` (masonry
                                       // skips clean widgets, so a bare re-render would replay the cache).
    probe(&mut harness, |c| c.revision());
    harness.render(); // relayout with the intrinsic size

    let width = probe(&mut harness, |c| {
        c.layout()
            .blocks
            .iter()
            .find_map(|b| match &b.content {
                BlockContent::Image(image) => Some(image.rect.x1 - image.rect.x0),
                _ => None,
            })
            .expect("image block laid")
    });
    assert_eq!(width, 2.0, "2×2 intrinsic fits under the content width");

    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn zero_size_harness_does_not_panic() {
    // A 0×0 window (sidebar collapse moment): the widget must keep its
    // previous viewport instead of feeding 0 to the kernel.
    let harness = TestHarness::create_with_size(
        default_property_set(),
        MarkdownWidget::new(MarkdownConfig::default()).prepare(),
        PhysicalSize::new(0, 0),
    );
    let mut harness = harness;
    load(&mut harness, "# T\n\ntext");
    harness.render();

    // A normal-size rebuild then works as usual.
    let mut normal = create_harness(MarkdownConfig::default());
    load(&mut normal, "# T\n\ntext");
    normal.render();
    assert_eq!(probe(&mut normal, |c| c.revision()), 1);
}

#[test]
fn click_is_handled_and_focus_follows() {
    let mut harness = create_harness(MarkdownConfig::default());
    load(&mut harness, "hello world");
    // Read-only adapter: editing stays off (spec §5.14 phase-1 face).
    assert!(!probe(&mut harness, |c| c.is_editable()));

    // Select everything, then a plain click collapses the selection.
    key_down(
        &mut harness,
        MasonryKey::Character("a".into()),
        Modifiers::CONTROL,
    );
    assert_eq!(
        probe(&mut harness, |c| c.selection()),
        Some(0..11),
        "ctrl+a selected before the click"
    );
    let r0 = probe(&mut harness, |c| c.rect_of(0).expect("rect of 0"));
    let (x, y) = center(r0);
    let state = || PointerState {
        position: PhysicalPosition::new(x, y),
        count: 1,
        ..PointerState::default()
    };
    let handled = harness.process_pointer_event(PointerEvent::Down(PointerButtonEvent {
        pointer: MOUSE,
        button: Some(PointerButton::Primary),
        state: state(),
    }));
    assert_eq!(handled, Handled::Yes);
    harness.process_pointer_event(PointerEvent::Up(PointerButtonEvent {
        pointer: MOUSE,
        button: Some(PointerButton::Primary),
        state: state(),
    }));
    assert_eq!(
        probe(&mut harness, |c| c.selection()),
        None,
        "a plain click clears the selection"
    );
}

// The command-queue smoke: the queue type is host-facing, but a push/drain
// round trip through the widget guards the API the Task 4 view will use.
#[test]
fn command_queue_drains_through_the_widget() {
    let mut harness = create_harness(MarkdownConfig::default());
    let q = queue();
    q.lock()
        .unwrap()
        .push(MarkdownCommand::component(|c| c.load_source("# Q\n\ntext")));
    run_command(&mut harness, &MarkdownCommand::Copy); // no selection: no-op
    harness.edit_root_widget(|mut w| {
        while let Some(cmd) = q.lock().unwrap().pop() {
            MarkdownWidget::with_component(&mut w, &cmd);
        }
    });
    assert_eq!(probe(&mut harness, |c| c.revision()), 1);
}

// ----- editing (plan Task 6, appendix E-2/E-7) -----

/// An editable harness (empty source, revision 0) focused like a real host.
/// `accepts_text_input` is compile-time (masonry freezes it at
/// WidgetAdded), so the IME session exists from the initial focus and the
/// editable flag only gates what the component accepts.
#[cfg(feature = "editing")]
fn editable_harness() -> TestHarness<MarkdownWidget> {
    let mut harness = create_harness(MarkdownConfig::default());
    run_command(&mut harness, &MarkdownCommand::SetEditable(true));
    drain_actions(&mut harness);
    harness
}

/// Type a string through the keyboard path (Down per character).
#[cfg(feature = "editing")]
fn keyboard_type(harness: &mut TestHarness<MarkdownWidget>, text: &str) {
    for ch in text.chars() {
        key_down(
            harness,
            MasonryKey::Character(ch.to_string().into()),
            Modifiers::empty(),
        );
    }
}

#[cfg(feature = "editing")]
#[test]
fn typing_inserts_text_and_signals_change() {
    let mut harness = editable_harness();
    keyboard_type(&mut harness, "hi");
    assert_eq!(probe(&mut harness, |c| c.source().text().to_string()), "hi");
    let actions = drain_actions(&mut harness);
    assert!(
        actions.contains(&MarkdownWidgetAction::Changed(1)),
        "expected Changed(1), got {actions:?}"
    );
    assert!(
        actions.contains(&MarkdownWidgetAction::Changed(2)),
        "expected Changed(2), got {actions:?}"
    );
    assert!(
        actions
            .iter()
            .any(|a| matches!(a, MarkdownWidgetAction::CaretChanged(Some(_)))),
        "expected CaretChanged(Some), got {actions:?}"
    );
}

#[cfg(feature = "editing")]
#[test]
fn ime_preedit_does_not_commit_then_commit_does() {
    use xilem::masonry::core::Ime;
    let mut harness = editable_harness();
    harness.process_text_event(TextEvent::Ime(Ime::Preedit("ni".to_string(), None)));
    assert_eq!(probe(&mut harness, |c| c.source().text().to_string()), "");
    drain_actions(&mut harness);

    harness.process_text_event(TextEvent::Ime(Ime::Commit("你".to_string())));
    assert_eq!(
        probe(&mut harness, |c| c.source().text().to_string()),
        "你",
        "committed exactly once"
    );
    drain_actions(&mut harness);

    // a fresh composition swallows plain keys (E-7 anti double insert)
    harness.process_text_event(TextEvent::Ime(Ime::Preedit("e".to_string(), None)));
    keyboard_type(&mut harness, "x");
    assert_eq!(
        probe(&mut harness, |c| c.source().text().to_string()),
        "你",
        "keys during composition are ignored"
    );
}

#[cfg(feature = "editing")]
#[test]
fn ctrl_z_undoes_and_ctrl_y_redoes() {
    let mut harness = editable_harness();
    keyboard_type(&mut harness, "ab");
    assert_eq!(probe(&mut harness, |c| c.source().text().to_string()), "ab");
    key_down(
        &mut harness,
        MasonryKey::Character("z".into()),
        Modifiers::CONTROL,
    );
    assert_eq!(
        probe(&mut harness, |c| c.source().text().to_string()),
        "",
        "ctrl+z undoes the typing group"
    );
    key_down(
        &mut harness,
        MasonryKey::Character("y".into()),
        Modifiers::CONTROL,
    );
    assert_eq!(
        probe(&mut harness, |c| c.source().text().to_string()),
        "ab",
        "ctrl+y redoes it"
    );
}

#[cfg(feature = "editing")]
#[test]
fn ctrl_x_cuts_via_masonry_clipboard_and_paste_restores() {
    let mut harness = editable_harness();
    keyboard_type(&mut harness, "ab");
    drain_actions(&mut harness);
    // select everything, then cut
    key_down(
        &mut harness,
        MasonryKey::Character("a".into()),
        Modifiers::CONTROL,
    );
    key_down(
        &mut harness,
        MasonryKey::Character("x".into()),
        Modifiers::CONTROL,
    );
    assert_eq!(
        harness.clipboard_contents(),
        "ab",
        "cut wrote the clipboard"
    );
    assert_eq!(
        probe(&mut harness, |c| c.source().text().to_string()),
        "",
        "cut deleted the selection"
    );
    assert_eq!(
        probe(&mut harness, |c| c.selection()),
        None,
        "an edit clears the selection"
    );
    // The widget reads the html flavor from the REAL OS clipboard (the
    // native clipboard read port, appendix G-5; the masonry clipboard
    // above is harness-internal) — with html-paste on (the editing
    // feature maps it), an html flavor left there by another app
    // legitimately wins the paste and its conversion is whatever that
    // app copied. The env-independent promise: the paste pipeline
    // delivered non-empty content; "ab" is only promised when no html
    // flavor is present.
    let had_html = rmark_component::clipboard_html::read_html_format().is_some();
    harness.process_text_event(TextEvent::ClipboardPaste("ab".to_string()));
    let pasted = probe(&mut harness, |c| c.source().text().to_string());
    if had_html {
        assert!(
            !pasted.is_empty(),
            "paste fired (html flavor present, content is the other app's)"
        );
    } else {
        assert_eq!(pasted, "ab", "paste restored the text");
    }
}

#[cfg(feature = "editing")]
#[test]
fn ime_area_follows_caret_when_editable() {
    let mut harness = editable_harness();
    assert!(
        harness.has_ime_session(),
        "session from birth (compile-time accepts_text_input)"
    );
    keyboard_type(&mut harness, "ab");
    let caret = probe(&mut harness, |c| c.caret_rect().expect("caret rect"));
    let (pos, _size) = harness.ime_rect();
    // the IME area IS the caret rect: position == its top-left
    assert!(
        (pos.x - f64::from(caret.x0)).abs() <= 1.0 && (pos.y - f64::from(caret.y0)).abs() <= 1.0,
        "ime area at the caret: pos {pos:?} vs caret origin ({}, {})",
        caret.x0,
        caret.y0
    );

    // Toggling editing off cannot end the frozen platform session, but the
    // component must stop accepting text.
    run_command(&mut harness, &MarkdownCommand::SetEditable(false));
    drain_actions(&mut harness);
    keyboard_type(&mut harness, "x");
    assert_eq!(
        probe(&mut harness, |c| c.source().text().to_string()),
        "ab",
        "no insertion once editing is off"
    );
}

// ----- structured transforms + modes (plan E task 8) -----

/// An editable LivePreview harness with `text` loaded (the task-8 Step-1
/// preface: SetEditable(true) + SetMode(LivePreview) before any key or
/// command reaches the widget), actions drained.
#[cfg(feature = "editing")]
fn editable_live_harness(text: &str) -> TestHarness<MarkdownWidget> {
    let mut harness = create_harness(MarkdownConfig::default());
    load(&mut harness, text);
    run_command(&mut harness, &MarkdownCommand::SetEditable(true));
    run_command(
        &mut harness,
        &MarkdownCommand::SetMode(rmark_layout::Mode::LivePreview),
    );
    drain_actions(&mut harness);
    harness
}

#[cfg(feature = "editing")]
#[test]
fn tab_in_list_item_indents_and_widget_keeps_focus() {
    let mut harness = editable_live_harness("- a");
    probe(&mut harness, |c| c.set_cursor(3)); // caret at end
    drain_actions(&mut harness);

    let handled = key_down(
        &mut harness,
        MasonryKey::Named(NamedKey::Tab),
        Modifiers::empty(),
    );
    assert_eq!(handled, Handled::Yes, "the editable view consumes Tab");
    assert_eq!(
        probe(&mut harness, |c| c.source().text().to_string()),
        "  - a",
        "Tab indents the list item one marker-width unit"
    );

    // Focus never left: the next keystroke still enters the same widget
    // (masonry's focus traversal never ran on the consumed Tab).
    keyboard_type(&mut harness, "b");
    assert_eq!(
        probe(&mut harness, |c| c.source().text().to_string()),
        "  - ab"
    );
}

#[cfg(feature = "editing")]
#[test]
fn bold_command_wraps_and_emits_format_changed() {
    let mut harness = editable_live_harness("hello");
    probe(&mut harness, |c| c.select(0, 5));
    drain_actions(&mut harness);

    run_command(
        &mut harness,
        &MarkdownCommand::Transform(rmark_component::Transform::Bold),
    );
    assert_eq!(
        probe(&mut harness, |c| c.source().text().to_string()),
        "**hello**"
    );
    let actions = drain_actions(&mut harness);
    assert!(
        actions
            .iter()
            .any(|a| matches!(a, MarkdownWidgetAction::FormatChanged(f) if f.bold)),
        "expected FormatChanged(bold: true), got {actions:?}"
    );
}

#[cfg(feature = "editing")]
#[test]
fn enter_in_list_item_continues_in_live_preview() {
    let mut harness = editable_live_harness("- a");
    probe(&mut harness, |c| c.set_cursor(3)); // caret at end
    drain_actions(&mut harness);

    let handled = key_down(
        &mut harness,
        MasonryKey::Named(NamedKey::Enter),
        Modifiers::empty(),
    );
    assert_eq!(handled, Handled::Yes);
    assert_eq!(
        probe(&mut harness, |c| c.source().text().to_string()),
        "- a\n- ",
        "Enter continues the list with an inherited marker"
    );
}

#[cfg(feature = "editing")]
#[test]
fn shift_enter_forwards_shift() {
    let mut harness = editable_live_harness("ab");
    probe(&mut harness, |c| c.set_cursor(1));
    drain_actions(&mut harness);

    let handled = key_down(
        &mut harness,
        MasonryKey::Named(NamedKey::Enter),
        Modifiers::SHIFT,
    );
    assert_eq!(handled, Handled::Yes);
    assert_eq!(
        probe(&mut harness, |c| c.source().text().to_string()),
        "a\nb",
        "shift reached the component (soft break: one eol)"
    );
}
