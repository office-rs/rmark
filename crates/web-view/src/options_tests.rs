//! Native tests for the target-independent init-arg parsing.

use super::*;
use rmark_layout::Mode;
use rmark_theme::Theme;

#[test]
fn parse_mode_theme_progressive() {
    assert_eq!(parse_mode(0), Mode::Rendered);
    assert_eq!(parse_mode(1), Mode::Source);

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

#[test]
fn parse_mode_live_preview() {
    // Three modes now: 0 rendered, 1 source, everything else the
    // live-preview blend.
    assert_eq!(parse_mode(2), Mode::LivePreview);
    assert_eq!(
        parse_mode(7),
        Mode::LivePreview,
        "anything else degrades to LivePreview"
    );
}

/// The PDF-export options parser exists only with the feature (its type —
/// `rmark_export::PdfOptions` — is a `pdf-export` export).
#[cfg(feature = "pdf-export")]
mod pdf_options {
    use super::*;
    use rmark_layout::{Margins, PageSize};
    use rmark_parser::ParseOptions;

    #[test]
    fn parse_pdf_options_defaults_and_fields() {
        // Defaults: A4, the kernel margins (96/72/96/72), light, page
        // numbers on, no title, default parse, embedded images.
        for json in [None, Some("{}")] {
            let o = parse_pdf_options(json).unwrap();
            assert_eq!(o.spec.size, PageSize::A4);
            assert_eq!(o.spec.margins, Margins::default());
            assert_eq!(o.theme, Theme::light());
            assert!(o.page_numbers);
            assert_eq!(o.title, None);
            assert_eq!(o.parse, ParseOptions::default());
            assert_eq!(o.images, rmark_export::ImagePolicy::Embedded);
        }

        // Named page size + a partial margins object: only `left` moves.
        let o = parse_pdf_options(Some(r#"{"pageSize":"letter","margins":{"left":40}}"#)).unwrap();
        assert_eq!(o.spec.size, PageSize::Letter);
        assert_eq!(
            o.spec.margins,
            Margins {
                top: 96.0,
                right: 72.0,
                bottom: 96.0,
                left: 40.0
            }
        );

        // A custom size object rides through.
        let o = parse_pdf_options(Some(r#"{"pageSize":{"width":500,"height":700}}"#)).unwrap();
        assert_eq!(o.spec.size, PageSize::Custom(500.0, 700.0));

        // The scalar fields.
        let o = parse_pdf_options(Some(r#"{"pageNumbers":false}"#)).unwrap();
        assert!(!o.page_numbers);
        let o = parse_pdf_options(Some(r#"{"theme":"dark"}"#)).unwrap();
        assert_eq!(o.theme, Theme::dark());
        let o = parse_pdf_options(Some(r#"{"title":"My Doc"}"#)).unwrap();
        assert_eq!(o.title.as_deref(), Some("My Doc"));
    }

    #[test]
    fn invalid_json_is_err() {
        // Broken JSON never half-parses.
        assert!(parse_pdf_options(Some("{bad")).is_err());
        // Bad leaf types are Errs.
        assert!(
            parse_pdf_options(Some(r#"{"pageSize":42}"#)).is_err(),
            "pageSize must be a name or a width/height object"
        );
        assert!(
            parse_pdf_options(Some(r#"{"pageNumbers":"yes"}"#)).is_err(),
            "pageNumbers must be a boolean"
        );
        assert!(
            parse_pdf_options(Some(r#"{"margins":{"left":"40"}}"#)).is_err(),
            "margin fields must be numbers"
        );
        // Unknown names are Errs, not silent defaults.
        assert!(parse_pdf_options(Some(r#"{"pageSize":"a5"}"#)).is_err());
        assert!(parse_pdf_options(Some(r#"{"theme":"sepia"}"#)).is_err());
    }
}

/// The editing helpers exist only with the feature (their types —
/// `Transform` / `FormatState` — are `rmark-component/editing` exports).
#[cfg(feature = "editing")]
mod editing_helpers {
    use super::*;
    use rmark_component::{FormatState, ListKindState, Transform};

    #[test]
    fn parse_transform_names_and_args() {
        // Every no-arg name dispatches verbatim.
        assert_eq!(parse_transform("bold", None), Ok(Transform::Bold));
        assert_eq!(parse_transform("italic", None), Ok(Transform::Italic));
        assert_eq!(parse_transform("strike", None), Ok(Transform::Strike));
        assert_eq!(parse_transform("code", None), Ok(Transform::Code));
        assert_eq!(
            parse_transform("bulletList", None),
            Ok(Transform::BulletList)
        );
        assert_eq!(
            parse_transform("orderedList", None),
            Ok(Transform::OrderedList)
        );
        assert_eq!(parse_transform("taskList", None), Ok(Transform::TaskList));
        assert_eq!(
            parse_transform("blockquote", None),
            Ok(Transform::Blockquote)
        );
        assert_eq!(
            parse_transform("horizontalRule", None),
            Ok(Transform::HorizontalRule)
        );
        assert_eq!(
            parse_transform("insertTableRow", None),
            Ok(Transform::InsertTableRow)
        );
        assert_eq!(
            parse_transform("insertTableColumn", None),
            Ok(Transform::InsertTableColumn)
        );
        assert_eq!(
            parse_transform("deleteTableRow", None),
            Ok(Transform::DeleteTableRow)
        );
        assert_eq!(
            parse_transform("deleteTableColumn", None),
            Ok(Transform::DeleteTableColumn)
        );
        assert_eq!(parse_transform("indent", None), Ok(Transform::Indent));
        assert_eq!(parse_transform("outdent", None), Ok(Transform::Outdent));

        // link: url required, title optional.
        assert_eq!(
            parse_transform("link", Some(r#"{"url":"https://x","title":"T"}"#)),
            Ok(Transform::Link {
                url: "https://x".to_string(),
                title: Some("T".to_string())
            })
        );
        assert_eq!(
            parse_transform("link", Some(r#"{"url":"https://x"}"#)),
            Ok(Transform::Link {
                url: "https://x".to_string(),
                title: None
            })
        );
        assert!(parse_transform("link", None).is_err(), "link needs {{url}}");

        // heading: no args → Heading(None), {level} → Some.
        assert_eq!(
            parse_transform("heading", None),
            Ok(Transform::Heading(None))
        );
        assert_eq!(
            parse_transform("heading", Some("{}")),
            Ok(Transform::Heading(None))
        );
        assert_eq!(
            parse_transform("heading", Some(r#"{"level":2}"#)),
            Ok(Transform::Heading(Some(2)))
        );

        // codeBlock: lang optional.
        assert_eq!(
            parse_transform("codeBlock", None),
            Ok(Transform::CodeBlock { lang: None })
        );
        assert_eq!(
            parse_transform("codeBlock", Some(r#"{"lang":"rust"}"#)),
            Ok(Transform::CodeBlock {
                lang: Some("rust".to_string())
            })
        );

        // image: url required, alt optional (empty when absent).
        assert_eq!(
            parse_transform("image", Some(r#"{"url":"/i.png","alt":"a"}"#)),
            Ok(Transform::Image {
                url: "/i.png".to_string(),
                alt: "a".to_string()
            })
        );
        assert_eq!(
            parse_transform("image", Some(r#"{"url":"/i.png"}"#)),
            Ok(Transform::Image {
                url: "/i.png".to_string(),
                alt: String::new()
            })
        );
        assert!(
            parse_transform("image", None).is_err(),
            "image needs {{url}}"
        );

        // insertTable: rows and cols required.
        assert_eq!(
            parse_transform("insertTable", Some(r#"{"rows":2,"cols":3}"#)),
            Ok(Transform::InsertTable { rows: 2, cols: 3 })
        );
        assert!(
            parse_transform("insertTable", None).is_err(),
            "insertTable needs {{rows, cols}}"
        );

        // Unknown names and broken args are Errs, never partial values.
        assert!(parse_transform("nope", None).is_err());
        assert!(
            parse_transform("bold", Some("{bad")).is_err(),
            "broken JSON errors"
        );
        assert!(
            parse_transform("bold", Some("5")).is_err(),
            "non-object args error"
        );
    }

    #[test]
    fn format_state_json_shape() {
        // Field ORDER is the contract (the TS SDK types it positionally in
        // spirit — pins stay byte-exact like every other payload).
        let fs = FormatState {
            bold: true,
            italic: false,
            strike: true,
            code: false,
            link: Some("https://x".to_string()),
            heading: Some(2),
            list: Some(ListKindState::Task),
            task: Some(true),
            quote: true,
            code_block: true,
            in_table: false,
        };
        assert_eq!(
            format_state_json(&fs),
            "{\"bold\":true,\"italic\":false,\"strike\":true,\"code\":false,\
             \"link\":\"https://x\",\"heading\":2,\"list\":\"task\",\"task\":true,\
             \"quote\":true,\"codeBlock\":true,\"inTable\":false}"
        );

        // The all-null default (a caret outside any structure).
        assert_eq!(
            format_state_json(&FormatState::default()),
            "{\"bold\":false,\"italic\":false,\"strike\":false,\"code\":false,\
             \"link\":null,\"heading\":null,\"list\":null,\"task\":null,\
             \"quote\":false,\"codeBlock\":false,\"inTable\":false}"
        );

        // The other list flavors.
        let bullet = FormatState {
            list: Some(ListKindState::Bullet),
            ..FormatState::default()
        };
        assert!(format_state_json(&bullet).contains(r#""list":"bullet""#));
        let ordered = FormatState {
            list: Some(ListKindState::Ordered),
            ..FormatState::default()
        };
        assert!(format_state_json(&ordered).contains(r#""list":"ordered""#));
    }
}
