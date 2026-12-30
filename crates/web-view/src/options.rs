//! Init-arg parsing for the two wasm factories — target-independent so
//! native tests pin the JS vocabulary before the wasm build runs.

use rmark_layout::Mode;
use rmark_theme::Theme;

/// The JS `mode` code: 0 = Rendered, anything else = Source.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn parse_mode(mode: u8) -> Mode {
    if mode == 0 {
        Mode::Rendered
    } else {
        Mode::Source
    }
}

/// The JS `theme` spec: `None` | "" | "light" → the light theme, "dark" →
/// the dark theme, anything else → a theme JSON object merged recursively
/// over the light defaults (hosts override any subset of tokens; missing
/// keys keep the light values). Malformed JSON or a bad leaf type is an
/// Err, never a partial theme.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn parse_theme(spec: Option<&str>) -> Result<Theme, String> {
    match spec {
        None | Some("") | Some("light") => Ok(Theme::light()),
        Some("dark") => Ok(Theme::dark()),
        Some(json) => {
            let patch: serde_json::Value =
                serde_json::from_str(json).map_err(|e| format!("invalid theme JSON: {e}"))?;
            if !patch.is_object() {
                return Err(format!(
                    "invalid theme JSON: expected an object, got {json}"
                ));
            }
            let base = serde_json::to_value(Theme::light()).expect("light theme serializes");
            let merged = merge_json(base, &patch);
            serde_json::from_value(merged).map_err(|e| format!("invalid theme JSON: {e}"))
        }
    }
}

/// Recursively merge `patch` over `base`: objects merge key-by-key, every
/// other node (and patch keys that are not both objects) replaces base.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
fn merge_json(mut base: serde_json::Value, patch: &serde_json::Value) -> serde_json::Value {
    match (base.as_object_mut(), patch.as_object()) {
        (Some(base_map), Some(patch_map)) => {
            for (key, value) in patch_map {
                let merged = match base_map.get_mut(key) {
                    Some(existing) => merge_json(std::mem::take(existing), value),
                    None => value.clone(),
                };
                base_map.insert(key.clone(), merged);
            }
            base
        }
        _ => patch.clone(),
    }
}

/// The JS `progressive` switch: `idle` → `Progressive::Idle`, anything
/// else → `Progressive::Off`.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn parse_progressive(idle: bool) -> rmark_component::Progressive {
    if idle {
        rmark_component::Progressive::Idle
    } else {
        rmark_component::Progressive::Off
    }
}

/// The JS `key` vocabulary → the kernel's [`Key`]: Ctrl/Cmd+A (the `ctrl`
/// argument is already `ctrlKey || metaKey`), the four arrows,
/// PageUp/PageDown, Home/End, the editing keys (appendix E-3), and any
/// single character as [`Key::Char`] unless a ctrl/meta is held (the SDK
/// intercepts the clipboard chords before forwarding; other modified char
/// keys are ignored by the component). Anything else is None (the SDK lets
/// the browser handle it).
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn parse_key(key: &str, ctrl: bool) -> Option<rmark_component::Key> {
    use rmark_component::Key;
    if ctrl && key.eq_ignore_ascii_case("a") {
        return Some(Key::A);
    }
    match key {
        "ArrowUp" => Some(Key::Up),
        "ArrowDown" => Some(Key::Down),
        "ArrowLeft" => Some(Key::Left),
        "ArrowRight" => Some(Key::Right),
        "PageUp" => Some(Key::PageUp),
        "PageDown" => Some(Key::PageDown),
        "Home" => Some(Key::Home),
        "End" => Some(Key::End),
        "Enter" => Some(Key::Enter),
        "Backspace" => Some(Key::Backspace),
        "Delete" => Some(Key::Delete),
        "Tab" => Some(Key::Tab),
        "Escape" => Some(Key::Escape),
        _ => {
            let mut chars = key.chars();
            match (chars.next(), chars.next()) {
                (Some(c), None) if !ctrl => Some(Key::Char(c)),
                _ => None,
            }
        }
    }
}

/// The JS `button` code → the kernel's [`MouseButton`]: 0 Left, 1 Middle,
/// anything else Right (the browser never sends >2 to `pointerdown`).
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn parse_button(button: u32) -> rmark_component::MouseButton {
    match button {
        0 => rmark_component::MouseButton::Left,
        1 => rmark_component::MouseButton::Middle,
        _ => rmark_component::MouseButton::Right,
    }
}

/// Build the kernel's [`Modifiers`] (field order per the kernel struct;
/// no meta field — meta folded into `ctrl` by the caller).
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn modifiers(shift: bool, ctrl: bool, alt: bool) -> rmark_component::Modifiers {
    rmark_component::Modifiers { ctrl, shift, alt }
}

/// A JSON number for an f32 coordinate: Rust's shortest Display form is
/// valid JSON and byte-stable (integer-valued f32s print without a
/// fraction).
fn num(v: f32) -> String {
    format!("{}", v)
}

/// `hitTest` payload: `{"offset":…,"block":…,"link":…}` or `null`.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn hit_json(hit: Option<&rmark_component::Hit>) -> String {
    match hit {
        Some(hit) => format!(
            "{{\"offset\":{},\"block\":{},\"link\":{}}}",
            hit.source_offset,
            hit.block,
            match &hit.link {
                Some(link) => crate::wasm_callbacks::link_target_json(link),
                None => "null".to_string(),
            }
        ),
        None => "null".to_string(),
    }
}

/// `rectOf` payload: `{"x":…,"y":…,"width":…,"height":…}` (CSS px) or
/// `null`.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn rect_json(rect: Option<rmark_layout::Rect>) -> String {
    match rect {
        Some(r) => format!(
            "{{\"x\":{},\"y\":{},\"width\":{},\"height\":{}}}",
            num(r.x0),
            num(r.y0),
            num(r.x1 - r.x0),
            num(r.y1 - r.y0),
        ),
        None => "null".to_string(),
    }
}

#[cfg(test)]
#[path = "options_tests.rs"]
mod options_tests;
