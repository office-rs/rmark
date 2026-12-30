//! Pure event-mapping tests (no window): gpui events -> rmark ViewEvents.

use gpui::{
    KeyDownEvent, Keystroke, Modifiers, MouseButton, MouseDownEvent, ScrollDelta, ScrollEvent,
};
use rmark_component::{Key, MouseButton as KernelMouseButton, ViewEvent};
use rmark_gpui_view::events::{
    key_down, map_key, modifiers_from, scroll, ScrollOutcome, GPUI_LINES_PER_NOTCH, SCROLL_LINE_PX,
};

fn key_event(key: &str, control: bool, platform: bool, held: bool) -> KeyDownEvent {
    KeyDownEvent {
        keystroke: Keystroke {
            key: key.to_string(),
            modifiers: Modifiers {
                control,
                platform,
                ..Default::default()
            },
            ..Default::default()
        },
        is_held: held,
        prefer_character_input: false,
    }
}

fn scroll_event(delta: ScrollDelta, control: bool) -> ScrollEvent {
    ScrollEvent {
        delta,
        position: gpui::point(gpui::px(0.0), gpui::px(0.0)),
        modifiers: Modifiers {
            control,
            ..Default::default()
        },
        ..Default::default()
    }
}

#[test]
fn scroll_lines_and_pixels_calibrate() {
    // 3 notches at 20 px per line = 60 px... gpui already multiplied by
    // the OS 3-lines-per-notch, so the adapter divides it back out:
    // Lines(0, -3) means one notch DOWN (negative y = down) -> +20.
    match scroll(&scroll_event(
        ScrollDelta::Lines(gpui::point(0.0, -3.0)),
        false,
    )) {
        ScrollOutcome::Scroll(ViewEvent::MouseScroll { delta_x, delta_y }) => {
            assert_eq!(delta_x, 0.0);
            // 3 notches × (SCROLL_LINE_PX ÷ GPUI_LINES_PER_NOTCH) = 20 px.
            assert!((delta_y - 3.0 * SCROLL_LINE_PX / GPUI_LINES_PER_NOTCH).abs() < 1e-4);
        }
        other => panic!("expected scroll, got {other:?}"),
    }
    // Pixel deltas are already logical px — negate y only.
    match scroll(&scroll_event(
        ScrollDelta::Pixels(gpui::point(gpui::px(0.0), gpui::px(-60.0))),
        false,
    )) {
        ScrollOutcome::Scroll(ViewEvent::MouseScroll { delta_x, delta_y }) => {
            assert_eq!(delta_x, 0.0);
            assert_eq!(delta_y, 60.0);
        }
        other => panic!("expected scroll, got {other:?}"),
    }
    // Ctrl+wheel is the platform zoom gesture: read-only view has none.
    assert_eq!(
        scroll(&scroll_event(
            ScrollDelta::Pixels(gpui::point(gpui::px(0.0), gpui::px(-60.0))),
            true,
        )),
        ScrollOutcome::None
    );
    // An all-zero delta scrolls nothing.
    assert_eq!(
        scroll(&scroll_event(
            ScrollDelta::Pixels(gpui::point(gpui::px(0.0), gpui::px(0.0))),
            false,
        )),
        ScrollOutcome::None
    );
}

#[test]
fn keys_ctrl_a_named_arrows_held_and_bare_chars() {
    // ctrl+a is the only character shortcut the read-only face forwards.
    assert_eq!(
        key_down(&key_event("a", true, false, false)),
        Some(ViewEvent::KeyDown {
            key: Key::A,
            modifiers: rmark_component::Modifiers {
                ctrl: true,
                ..Default::default()
            },
        })
    );
    // Named navigation keys map through the table.
    assert_eq!(
        key_down(&key_event("ArrowDown", false, false, false)),
        Some(ViewEvent::KeyDown {
            key: Key::Down,
            modifiers: Default::default(),
        })
    );
    assert_eq!(map_key("pageup"), Some(Key::PageUp));
    assert_eq!(map_key("home"), Some(Key::Home));
    assert_eq!(map_key("end"), Some(Key::End));
    // Auto-repeat never re-fires.
    assert_eq!(key_down(&key_event("a", true, false, true)), None);
    // Bare printable chars drop (read-only: no text input channel).
    assert_eq!(key_down(&key_event("a", false, false, false)), None);
    // Other ctrl characters drop too.
    assert_eq!(key_down(&key_event("x", true, false, false)), None);
    // platform (macOS Cmd) aliases control.
    assert!(matches!(
        key_down(&key_event("a", false, true, false)),
        Some(ViewEvent::KeyDown { key: Key::A, .. })
    ));
}

#[test]
fn modifiers_map_platform_to_ctrl() {
    let m = modifiers_from(&Modifiers {
        shift: true,
        control: false,
        alt: true,
        platform: true,
        ..Default::default()
    });
    assert!(m.shift);
    assert!(m.ctrl, "platform (Cmd) must fold into ctrl");
    assert!(m.alt);
    let none = modifiers_from(&Modifiers::default());
    assert_eq!(none, rmark_component::Modifiers::default());
}

#[test]
fn mouse_events_map_buttons_and_click_count() {
    let event = MouseDownEvent {
        button: MouseButton::Left,
        position: gpui::point(gpui::px(12.0), gpui::px(34.0)),
        modifiers: Modifiers {
            shift: true,
            ..Default::default()
        },
        click_count: 2,
        ..Default::default()
    };
    let translated = rmark_gpui_view::events::mouse_down_at(&event, 5.0, 6.0);
    assert_eq!(
        translated,
        ViewEvent::MouseDown {
            button: KernelMouseButton::Left,
            x: 5.0,
            y: 6.0,
            modifiers: rmark_component::Modifiers {
                shift: true,
                ..Default::default()
            },
            click_count: 2,
        }
    );
}

#[test]
fn bare_printable_keys_are_dropped() {
    // rword review C1: the input-handler channel owns printable characters
    // — forwarding them here too would insert every character twice.
    for key in ["b", "a", "A", "中", "1", " "] {
        assert_eq!(
            key_down(&key_event(key, false, false, false)),
            None,
            "{key} drops"
        );
    }
    // Auto-repeat drops as well.
    assert_eq!(key_down(&key_event("b", false, false, true)), None);
}

#[test]
fn enter_backspace_tab_map() {
    // The editing keys join the vocabulary (appendix E-3).
    assert_eq!(map_key("enter"), Some(Key::Enter));
    assert_eq!(map_key("return"), Some(Key::Enter));
    assert_eq!(map_key("backspace"), Some(Key::Backspace));
    assert_eq!(map_key("delete"), Some(Key::Delete));
    assert_eq!(map_key("del"), Some(Key::Delete));
    assert_eq!(map_key("tab"), Some(Key::Tab));
    assert_eq!(map_key("escape"), Some(Key::Escape));
    assert_eq!(map_key("esc"), Some(Key::Escape));
    let ev = key_down(&key_event("enter", false, false, false));
    assert!(matches!(
        ev,
        Some(ViewEvent::KeyDown {
            key: Key::Enter,
            ..
        })
    ));
}
