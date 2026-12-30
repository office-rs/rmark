//! Unit tests for the masonry → rmark event translation (pure functions,
//! no widget state).

use crate::masonry_events::{
    cursor_icon, key_down_events, mouse_button, named_key, rmark_modifiers, scroll_deltas,
};
use dpi::PhysicalPosition;
use rmark_component::{Key, Modifiers, MouseButton, PointerCursor, ViewEvent};
use xilem::masonry::core::keyboard::{Key as MasonryKey, NamedKey};
use xilem::masonry::core::{CursorIcon, Modifiers as MasonryModifiers, PointerButton, ScrollDelta};

#[test]
fn named_keys_and_ctrl_a() {
    // Named keys map to the rmark `Key` subset.
    assert_eq!(named_key(&NamedKey::ArrowDown), Some(Key::Down));
    assert_eq!(named_key(&NamedKey::ArrowUp), Some(Key::Up));
    assert_eq!(named_key(&NamedKey::ArrowLeft), Some(Key::Left));
    assert_eq!(named_key(&NamedKey::ArrowRight), Some(Key::Right));
    assert_eq!(named_key(&NamedKey::Home), Some(Key::Home));
    assert_eq!(named_key(&NamedKey::End), Some(Key::End));
    assert_eq!(named_key(&NamedKey::PageUp), Some(Key::PageUp));
    assert_eq!(named_key(&NamedKey::PageDown), Some(Key::PageDown));
    // Keys rmark does not react to map to nothing (Enter joined the
    // editing vocabulary — see `named_keys_extended` below).
    assert_eq!(named_key(&NamedKey::F5), None);

    // Ctrl+A reaches the component (select all).
    let ctrl = Modifiers {
        ctrl: true,
        ..Default::default()
    };
    assert_eq!(
        key_down_events(&MasonryKey::Character("a".into()), &ctrl),
        vec![ViewEvent::KeyDown {
            key: Key::A,
            modifiers: ctrl,
        }]
    );
    // Bare characters become Key::Char (the component ignores modified
    // char keys; the widget intercepts the clipboard chords before this).
    assert_eq!(
        key_down_events(&MasonryKey::Character("a".into()), &Modifiers::default()),
        vec![ViewEvent::KeyDown {
            key: Key::Char('a'),
            modifiers: Modifiers::default(),
        }]
    );
    // Other ctrl characters still forward (the component ignores them).
    assert_eq!(
        key_down_events(&MasonryKey::Character("x".into()), &ctrl),
        vec![ViewEvent::KeyDown {
            key: Key::Char('x'),
            modifiers: ctrl,
        }]
    );
    // Unmapped named keys produce no events.
    assert!(key_down_events(&MasonryKey::Named(NamedKey::F5), &Modifiers::default()).is_empty());
}

#[test]
fn modifiers_map_all_four_fields() {
    let r = rmark_modifiers(&MasonryModifiers::SHIFT);
    assert!(r.shift && !r.ctrl && !r.alt);
    let r = rmark_modifiers(&MasonryModifiers::CONTROL);
    assert!(r.ctrl && !r.shift && !r.alt);
    let r = rmark_modifiers(&MasonryModifiers::ALT);
    assert!(r.alt && !r.ctrl && !r.shift);
    // masonry meta (macOS Cmd) folds into ctrl — rmark's Modifiers has no
    // meta field, and Cmd+A must keep working as select-all (appendix D-5).
    let r = rmark_modifiers(&MasonryModifiers::META);
    assert!(r.ctrl && !r.shift && !r.alt);
    assert_eq!(
        rmark_modifiers(&MasonryModifiers::empty()),
        Modifiers::default()
    );
}

#[test]
fn scroll_line_page_pixel() {
    // LineDelta: 20 logical px per line; winit passes positive y as "scroll
    // up", the component wants positive y = scroll down — so negate.
    assert_eq!(
        scroll_deltas(&ScrollDelta::LineDelta(0.0, -2.0), 1.0, 600.0),
        (0.0, 40.0)
    );
    // PageDelta: one page = the viewport extent passed by the caller.
    assert_eq!(
        scroll_deltas(&ScrollDelta::PageDelta(0.0, -1.0), 1.0, 600.0),
        (0.0, 600.0)
    );
    // PixelDelta arrives in physical px on high-DPI displays; divide the
    // window's scale factor out so the scroll distance matches 1.0.
    assert_eq!(
        scroll_deltas(
            &ScrollDelta::PixelDelta(PhysicalPosition::new(0.0, -60.0)),
            2.0,
            600.0
        ),
        (0.0, 30.0)
    );
}

#[test]
fn mouse_buttons_and_cursor_icons() {
    assert_eq!(
        mouse_button(Some(&PointerButton::Primary)),
        Some(MouseButton::Left)
    );
    assert_eq!(
        mouse_button(Some(&PointerButton::Secondary)),
        Some(MouseButton::Right)
    );
    assert_eq!(
        mouse_button(Some(&PointerButton::Auxiliary)),
        Some(MouseButton::Middle)
    );
    // Touch contact and back/forward buttons produce no event.
    assert_eq!(mouse_button(None), None);

    assert_eq!(cursor_icon(PointerCursor::Text), CursorIcon::Text);
    assert_eq!(cursor_icon(PointerCursor::Pointer), CursorIcon::Pointer);
    assert_eq!(cursor_icon(PointerCursor::Default), CursorIcon::Default);
}

#[test]
fn named_keys_extended() {
    use xilem::masonry::core::keyboard::NamedKey;
    use NamedKey as N;
    assert_eq!(named_key(&N::Enter), Some(Key::Enter));
    assert_eq!(named_key(&N::Backspace), Some(Key::Backspace));
    assert_eq!(named_key(&N::Delete), Some(Key::Delete));
    assert_eq!(named_key(&N::Tab), Some(Key::Tab));
    assert_eq!(named_key(&N::Escape), Some(Key::Escape));
    // the read-only set stays intact
    assert_eq!(named_key(&N::ArrowUp), Some(Key::Up));
    assert_eq!(named_key(&N::F5), None);
}

#[test]
fn character_key_maps_to_char() {
    // Single characters become Key::Char — with ctrl/meta too (the widget
    // intercepts the clipboard chords and undo/redo before forwarding;
    // the component ignores every other modified char key).
    let events = key_down_events(&MasonryKey::Character("a".into()), &Modifiers::default());
    assert_eq!(events.len(), 1);
    assert_eq!(
        events[0],
        ViewEvent::KeyDown {
            key: Key::Char('a'),
            modifiers: Modifiers::default()
        }
    );
    let events = key_down_events(&MasonryKey::Character("中".into()), &Modifiers::default());
    assert_eq!(events.len(), 1);
    assert_eq!(
        events[0],
        ViewEvent::KeyDown {
            key: Key::Char('中'),
            modifiers: Modifiers::default()
        }
    );
    // multi-char graphs map to their first char
    let events = key_down_events(&MasonryKey::Character("ab".into()), &Modifiers::default());
    assert_eq!(events.len(), 1);
    assert_eq!(
        events[0],
        ViewEvent::KeyDown {
            key: Key::Char('a'),
            modifiers: Modifiers::default()
        }
    );
    // ctrl+a is still select-all
    let mut ctrl = Modifiers::default();
    ctrl.ctrl = true;
    let events = key_down_events(&MasonryKey::Character("a".into()), &ctrl);
    assert_eq!(events.len(), 1);
    assert_eq!(
        events[0],
        ViewEvent::KeyDown {
            key: Key::A,
            modifiers: ctrl
        }
    );
}
