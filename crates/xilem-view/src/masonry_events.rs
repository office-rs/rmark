//! Pure translation from masonry event types (ui-events / keyboard-types)
//! to rmark `ViewEvent`s.
//!
//! This module holds no widget state: every function is a pure mapping,
//! unit-testable without a window or widget tree.
//!
//! Sign conventions (load-bearing, verified against rword's bridge):
//! - ui-events-winit passes winit wheel signs through verbatim
//!   (`MouseScrollDelta::LineDelta(x, y) -> ScrollDelta::LineDelta(x, y)`),
//!   so positive `y` still means "scrolled up" (towards the user).
//! - The component expects web-style deltas: positive `delta_y` scrolls
//!   DOWN, positive `delta_x` scrolls RIGHT ([`ViewEvent::MouseScroll`]).
//! - Therefore `y` is negated; `x` passes through. Both are logical pixels.

use rmark_component::{Key, Modifiers, MouseButton, PointerCursor, ViewEvent};
use xilem::masonry::core::keyboard::{Key as MasonryKey, NamedKey};
use xilem::masonry::core::{CursorIcon, Modifiers as MasonryModifiers, PointerButton, ScrollDelta};

/// Logical pixels scrolled per wheel "line". Matches the legacy
/// winit-bridge constant (20 px) and typical desktop scroll distance.
pub const SCROLL_LINE_PX: f32 = 20.0;

/// Convert masonry (keyboard-types) modifiers to component modifiers.
/// rmark's `Modifiers` has no meta field: macOS Cmd folds into ctrl so
/// Cmd+A keeps meaning select-all (appendix D-5 read-only face).
pub fn rmark_modifiers(m: &MasonryModifiers) -> Modifiers {
    Modifiers {
        ctrl: m.ctrl() || m.meta(),
        shift: m.shift(),
        alt: m.alt(),
    }
}

/// Map a keyboard-types logical key to the component `Key`.
///
/// rmark's `Key` is the read-only navigation set (A + arrows/Home/End/
/// PageUp/PageDown); everything else — Enter, Tab, dead keys, … — maps to
/// `None`.
pub fn named_key(key: &NamedKey) -> Option<Key> {
    use NamedKey as N;
    Some(match key {
        N::ArrowLeft => Key::Left,
        N::ArrowRight => Key::Right,
        N::ArrowUp => Key::Up,
        N::ArrowDown => Key::Down,
        N::Home => Key::Home,
        N::End => Key::End,
        N::PageUp => Key::PageUp,
        N::PageDown => Key::PageDown,
        _ => return None,
    })
}

/// Translate a key-down into the `ViewEvent`s to dispatch.
///
/// - Named keys map through [`named_key`]; unmapped ones produce nothing.
/// - `Character("a"/"A")` with ctrl (or macOS Cmd, folded by
///   [`rmark_modifiers`]) produces the select-all `Key::A`; any other
///   character drops — the read-only adapter has no text input channel
///   (appendix D-5).
pub fn key_down_events(key: &MasonryKey, modifiers: &Modifiers) -> Vec<ViewEvent> {
    match key {
        MasonryKey::Named(named) => named_key(named)
            .map(|k| ViewEvent::KeyDown {
                key: k,
                modifiers: *modifiers,
            })
            .into_iter()
            .collect(),
        MasonryKey::Character(s) => {
            // macOS Cmd already folded into ctrl by `rmark_modifiers`.
            if (s == "a" || s == "A") && modifiers.ctrl {
                vec![ViewEvent::KeyDown {
                    key: Key::A,
                    modifiers: *modifiers,
                }]
            } else {
                Vec::new()
            }
        }
    }
}

/// Map a masonry pointer button to the component mouse button.
///
/// `None` (touch contact) and unmapped back/forward buttons produce no
/// event — matching the legacy bridge behaviour.
pub fn mouse_button(button: Option<&PointerButton>) -> Option<MouseButton> {
    match button {
        Some(PointerButton::Primary) => Some(MouseButton::Left),
        Some(PointerButton::Secondary) => Some(MouseButton::Right),
        Some(PointerButton::Auxiliary) => Some(MouseButton::Middle),
        _ => None,
    }
}

/// Wheel deltas as `(delta_x, delta_y)` in logical pixels, web convention
/// (positive `y` scrolls down).
///
/// `scale_factor` converts physical-px `PixelDelta`s to logical; `page_px`
/// is the page-scroll policy (usually the viewport extent) for
/// `ScrollDelta::PageDelta`.
pub fn scroll_deltas(delta: &ScrollDelta, scale_factor: f64, page_px: f32) -> (f32, f32) {
    match *delta {
        ScrollDelta::LineDelta(x, y) => (x * SCROLL_LINE_PX, -y * SCROLL_LINE_PX),
        ScrollDelta::PageDelta(x, y) => (x * page_px, -y * page_px),
        // PixelDelta arrives in physical px (trackpads); component viewport
        // is logical (appendix D-4: the kernel's scale_factor stays 1.0, so
        // the window scale divides out here).
        ScrollDelta::PixelDelta(p) => ((p.x / scale_factor) as f32, (-p.y / scale_factor) as f32),
    }
}

/// Map the component's pointer cursor to a masonry cursor icon. rmark only
/// has these three states.
pub fn cursor_icon(c: PointerCursor) -> CursorIcon {
    match c {
        PointerCursor::Text => CursorIcon::Text,
        PointerCursor::Pointer => CursorIcon::Pointer,
        PointerCursor::Default => CursorIcon::Default,
    }
}
