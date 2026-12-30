//! Native tests for the callback payload JSON builders (the exact byte
//! contract the TS SDK parses).

use super::*;
use rmark_component::{ImageState, LinkTarget, OutlineItem};

#[test]
fn json_builders_match_contract() {
    // Outline: one entry per heading, declaration order preserved.
    let items = vec![
        OutlineItem {
            level: 1,
            id: "top".to_string(),
            text: "Top".to_string(),
            source_offset: 0,
        },
        OutlineItem {
            level: 2,
            id: "sub".to_string(),
            text: "Sub & \"quoted\"".to_string(),
            source_offset: 12,
        },
    ];
    assert_eq!(
        outline_json(&items),
        "[{\"level\":1,\"id\":\"top\",\"text\":\"Top\",\"offset\":0},{\"level\":2,\"id\":\"sub\",\"text\":\"Sub & \\\"quoted\\\"\",\"offset\":12}]"
    );
    assert_eq!(outline_json(&[]), "[]");

    // Selection: [start,end] or null.
    assert_eq!(selection_json(Some(5..12)), "[5,12]");
    assert_eq!(selection_json(None), "null");

    // Link targets: kind-discriminated.
    assert_eq!(
        link_target_json(&LinkTarget::Url("http://u".to_string())),
        "{\"kind\":\"url\",\"url\":\"http://u\"}"
    );
    assert_eq!(
        link_target_json(&LinkTarget::Anchor("intro".to_string())),
        "{\"kind\":\"anchor\",\"slug\":\"intro\"}"
    );
    assert_eq!(
        link_target_json(&LinkTarget::Footnote(3)),
        "{\"kind\":\"footnote\",\"number\":3}"
    );

    // Image states: pending / ready / failed (+ error string).
    assert_eq!(
        image_state_json("a.png", &ImageState::Pending),
        "{\"url\":\"a.png\",\"state\":\"pending\"}"
    );
    assert_eq!(
        image_state_json("a.png", &ImageState::Ready),
        "{\"url\":\"a.png\",\"state\":\"ready\"}"
    );
    assert_eq!(
        image_state_json("a.png", &ImageState::Failed("404".to_string())),
        "{\"url\":\"a.png\",\"state\":\"failed\",\"error\":\"404\"}"
    );

    // Revision: a bare JSON number.
    assert_eq!(revision_json(7), "7");
}

#[test]
fn pointer_cursor_maps_the_three_shapes() {
    use rmark_component::PointerCursor;
    assert_eq!(pointer_cursor_str(PointerCursor::Default), "default");
    assert_eq!(pointer_cursor_str(PointerCursor::Text), "text");
    assert_eq!(pointer_cursor_str(PointerCursor::Pointer), "pointer");
}
