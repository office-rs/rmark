//! Native tests for the target-independent init-arg parsing.

use super::*;
use rmark_layout::Mode;
use rmark_theme::Theme;

#[test]
fn parse_mode_theme_progressive() {
    assert_eq!(parse_mode(0), Mode::Rendered);
    assert_eq!(parse_mode(1), Mode::Source);
    assert_eq!(
        parse_mode(7),
        Mode::Source,
        "anything else degrades to Source"
    );

    assert_eq!(parse_theme(None).unwrap(), Theme::light());
    assert_eq!(parse_theme(Some("")).unwrap(), Theme::light());
    assert_eq!(parse_theme(Some("light")).unwrap(), Theme::light());
    assert_eq!(parse_theme(Some("dark")).unwrap(), Theme::dark());
    assert!(parse_theme(Some("{bad")).is_err(), "broken JSON errors");

    // A partial theme JSON merges over the light defaults: only the named
    // leaves move, everything else stays light.
    let t = parse_theme(Some(
        "{\"sizes\":{\"base\":18.0,\"heading\":[32.0,24.0,20.0,18.0,16.0,16.0],\"code\":14.0,\"small\":13.0}}",
    ))
    .unwrap();
    assert_eq!(t.sizes.base, 18.0);
    assert_eq!(t.sizes.heading[0], 32.0);
    assert_eq!(t, {
        let mut light = Theme::light();
        light.sizes.base = 18.0;
        light.sizes.heading = [32.0, 24.0, 20.0, 18.0, 16.0, 16.0];
        light.sizes.code = 14.0;
        light.sizes.small = 13.0;
        light
    });

    // Nested partial: patch one color, keep the rest of light's colors.
    let t = parse_theme(Some(
        "{\"colors\":{\"bg\":{\"r\":16,\"g\":16,\"b\":16,\"a\":255}}}",
    ))
    .unwrap();
    assert_ne!(t.colors.bg, Theme::light().colors.bg);
    assert_eq!(t.colors.text, Theme::light().colors.text);

    assert_eq!(parse_progressive(false), rmark_component::Progressive::Off);
    assert_eq!(parse_progressive(true), rmark_component::Progressive::Idle);
}

#[test]
fn parse_key_and_button() {
    use rmark_component::{Key, MouseButton};
    assert_eq!(parse_key("a", true), Some(Key::A));
    assert_eq!(parse_key("A", true), Some(Key::A), "case-insensitive A");
    assert_eq!(parse_key("ArrowDown", false), Some(Key::Down));
    assert_eq!(parse_key("ArrowUp", false), Some(Key::Up));
    assert_eq!(parse_key("ArrowLeft", false), Some(Key::Left));
    assert_eq!(parse_key("ArrowRight", false), Some(Key::Right));
    assert_eq!(parse_key("PageDown", false), Some(Key::PageDown));
    assert_eq!(parse_key("PageUp", false), Some(Key::PageUp));
    assert_eq!(parse_key("Home", false), Some(Key::Home));
    assert_eq!(parse_key("End", false), Some(Key::End));
    assert_eq!(parse_key("x", true), None, "other ctrl chords pass through");
    assert_eq!(parse_key("", true), None);

    assert_eq!(parse_button(0), MouseButton::Left);
    assert_eq!(parse_button(1), MouseButton::Middle);
    assert_eq!(parse_button(2), MouseButton::Right);
    assert_eq!(
        parse_button(7),
        MouseButton::Right,
        "anything else degrades to Right"
    );

    let m = modifiers(true, true, true);
    assert!(m.ctrl && m.shift && m.alt);
    assert_eq!(
        modifiers(false, false, false),
        rmark_component::Modifiers::default()
    );
}

#[test]
fn hit_and_rect_json() {
    use rmark_component::{Hit, LinkTarget};
    use rmark_layout::Rect;
    let hit = Hit {
        source_offset: 5,
        block: 1,
        link: Some(LinkTarget::Url("http://u".to_string())),
    };
    assert_eq!(
        hit_json(Some(&hit)),
        "{\"offset\":5,\"block\":1,\"link\":{\"kind\":\"url\",\"url\":\"http://u\"}}"
    );
    let hit_no_link = Hit {
        source_offset: 0,
        block: 3,
        link: None,
    };
    assert_eq!(
        hit_json(Some(&hit_no_link)),
        "{\"offset\":0,\"block\":3,\"link\":null}"
    );
    assert_eq!(hit_json(None), "null");

    let rect = Rect::new(1.0, 2.0, 3.0, 5.5);
    assert_eq!(
        rect_json(Some(rect)),
        "{\"x\":1,\"y\":2,\"width\":2,\"height\":3.5}"
    );
    assert_eq!(rect_json(None), "null");
}

#[test]
fn parse_key_extended() {
    use rmark_component::Key;
    // The editing keys join the vocabulary (appendix E-3).
    assert_eq!(parse_key("Enter", false), Some(Key::Enter));
    assert_eq!(parse_key("Backspace", false), Some(Key::Backspace));
    assert_eq!(parse_key("Delete", false), Some(Key::Delete));
    assert_eq!(parse_key("Tab", false), Some(Key::Tab));
    assert_eq!(parse_key("Escape", false), Some(Key::Escape));
    // A single character (any script) becomes Key::Char unless ctrl/meta
    // is held: the SDK intercepts the clipboard chords, the component
    // ignores every other modified char key.
    assert_eq!(parse_key("x", false), Some(Key::Char('x')));
    assert_eq!(parse_key("中", false), Some(Key::Char('中')));
    assert_eq!(parse_key("c", true), None);
    assert_eq!(parse_key("a", true), Some(Key::A));
    assert_eq!(
        parse_key("ab", false),
        None,
        "multi-char keys are not chars"
    );
    // F-keys and other vocabulary still pass through.
    assert_eq!(parse_key("F5", false), None);
}
