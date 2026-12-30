//! Pure translation from gpui input events to rmark `ViewEvent`s (rword's
//! `events.rs` shape, read-only face).
//!
//! Sign conventions (rword parity):
//! - Windows wheel `Lines` carries notches × the OS 3-lines-per-notch, so
//!   the adapter divides the multiplier back out (20 px per line);
//!   positive `y` = wheel up → negate (the component wants positive y =
//!   scroll down).
//! - gpui `Pixels` deltas are already logical px — negate `y` only.
//! - Ctrl/platform+wheel is the platform zoom gesture: the read-only view
//!   has no zoom (appendix D-5), so it resolves to nothing.

use gpui::{
    KeyDownEvent, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    ScrollDelta, ScrollEvent,
};
use rmark_component::{
    Key, Modifiers as KernelModifiers, MouseButton as KernelMouseButton, ViewEvent,
};

pub const SCROLL_LINE_PX: f32 = 20.0;
pub const GPUI_LINES_PER_NOTCH: f32 = 3.0;

/// gpui names the windows/super/command key `platform`; rmark's
/// `Modifiers` has no meta field, so Cmd folds into ctrl (matching the
/// masonry line's meta→ctrl rule, appendix D-5).
pub fn modifiers_from(m: &Modifiers) -> KernelModifiers {
    KernelModifiers {
        shift: m.shift,
        ctrl: m.control || m.platform,
        alt: m.alt,
    }
}

/// Map a gpui keystroke name to the `Key` vocabulary: the read-only
/// navigation subset plus the editing keys (appendix E-3). Bare printable
/// characters are NOT mapped here — the input-handler channel owns them
/// (rword review C1); `None` for everything else.
pub fn map_key(key: &str) -> Option<Key> {
    match key.to_lowercase().as_str() {
        "arrowleft" | "left" => Some(Key::Left),
        "arrowright" | "right" => Some(Key::Right),
        "arrowup" | "up" => Some(Key::Up),
        "arrowdown" | "down" => Some(Key::Down),
        "home" => Some(Key::Home),
        "end" => Some(Key::End),
        "pageup" => Some(Key::PageUp),
        "pagedown" => Some(Key::PageDown),
        "enter" | "return" => Some(Key::Enter),
        "backspace" => Some(Key::Backspace),
        "delete" | "del" => Some(Key::Delete),
        "tab" => Some(Key::Tab),
        "escape" | "esc" => Some(Key::Escape),
        _ => None,
    }
}

/// Translate a non-repeat key-down. Auto-repeat (`is_held`) drops; ctrl/
/// platform+A is the only character shortcut the read-only face forwards
/// (select-all); bare printable characters drop (no text input channel,
/// appendix D-5); named navigation keys map through [`map_key`].
pub fn key_down(event: &KeyDownEvent) -> Option<ViewEvent> {
    if event.is_held {
        return None;
    }
    let m = &event.keystroke.modifiers;
    if (m.control || m.platform) && event.keystroke.key.eq_ignore_ascii_case("a") {
        return Some(ViewEvent::KeyDown {
            key: Key::A,
            modifiers: modifiers_from(m),
        });
    }
    map_key(&event.keystroke.key).map(|key| ViewEvent::KeyDown {
        key,
        modifiers: modifiers_from(m),
    })
}

/// Viewport-coordinate mouse translations (the div listener subtracts the
/// element origin first).
pub fn mouse_down_at(event: &MouseDownEvent, x: f32, y: f32) -> ViewEvent {
    ViewEvent::MouseDown {
        button: button_from(event.button),
        x,
        y,
        modifiers: modifiers_from(&event.modifiers),
        click_count: event.click_count.min(u16::MAX as usize) as u16,
    }
}

pub fn mouse_up_at(event: &MouseUpEvent, x: f32, y: f32) -> ViewEvent {
    ViewEvent::MouseUp {
        button: button_from(event.button),
        x,
        y,
        modifiers: modifiers_from(&event.modifiers),
    }
}

pub fn mouse_move_at(_event: &MouseMoveEvent, x: f32, y: f32) -> ViewEvent {
    ViewEvent::MouseMove { x, y }
}

fn button_from(button: MouseButton) -> KernelMouseButton {
    match button {
        MouseButton::Left => KernelMouseButton::Left,
        MouseButton::Right => KernelMouseButton::Right,
        MouseButton::Middle => KernelMouseButton::Middle,
        _ => KernelMouseButton::Left,
    }
}

/// What a scroll event resolves to: a calibrated content scroll, or
/// nothing (ctrl/platform gesture or all-zero delta).
#[derive(Debug, Clone, PartialEq)]
pub enum ScrollOutcome {
    Scroll(ViewEvent),
    None,
}

/// Map a gpui scroll event: `Lines` divide out `GPUI_LINES_PER_NOTCH` and
/// scale by [`SCROLL_LINE_PX`]; `Pixels` pass through; `y` negates.
pub fn scroll(event: &ScrollEvent) -> ScrollOutcome {
    // Ctrl/platform + wheel: zoom gesture, no zoom on the read-only face.
    if event.modifiers.control || event.modifiers.platform {
        return ScrollOutcome::None;
    }
    let (dx, dy) = match &event.delta {
        ScrollDelta::Lines(l) => (
            l.x * SCROLL_LINE_PX / GPUI_LINES_PER_NOTCH,
            -l.y * SCROLL_LINE_PX / GPUI_LINES_PER_NOTCH,
        ),
        ScrollDelta::Pixels(p) => (f32::from(p.x), -f32::from(p.y)),
    };
    if dx == 0.0 && dy == 0.0 {
        return ScrollOutcome::None;
    }
    if dx == 0.0 && dy == 0.0 {
        return ScrollOutcome::None;
    }
    ScrollOutcome::Scroll(ViewEvent::MouseScroll {
        delta_x: dx,
        delta_y: dy,
    })
}
