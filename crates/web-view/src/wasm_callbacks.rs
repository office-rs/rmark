//! The callback bridge (appendix C-7): JS functions stored as
//! `Rc<RefCell<Option<js_sys::Function>>>` (no `Closure` — the DOM
//! listeners live on the TS side; a wasm export must never synchronously
//! call back into JS while it holds the instance's RefCell, so the JS
//! side defers every payload to a microtask, `onLayoutComplete` to a
//! macrotask).
//!
//! The payload JSON builders are target-independent and natively tested:
//! payloads are built as JSON *strings* (byte-exact, no f32→f64
//! widening) and parsed with `js_sys::JSON::parse` at the boundary.

use std::cell::RefCell;
use std::rc::Rc;

use rmark_component::{ImageState, LinkTarget, OutlineItem, PointerCursor};

/// One callback slot.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub(crate) type Slot = Rc<RefCell<Option<js_sys::Function>>>;

/// The kernel callbacks a host can observe (eight ungated; the format
/// state report rides the editing feature).
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
#[derive(Default, Clone)]
pub(crate) struct JsCallbacks {
    pub on_change: Slot,
    pub on_outline_change: Slot,
    pub on_selection_change: Slot,
    pub on_link_click: Slot,
    pub on_image_state_change: Slot,
    pub on_layout_complete: Slot,
    pub on_pointer_cursor: Slot,
    pub on_caret_change: Slot,
    /// `onFormatChange` (editing only): the payload is the format-state
    /// JSON, the same shape `formatState()` returns.
    #[cfg(feature = "editing")]
    pub on_format_change: Slot,
}

/// `on_change` payload: the new source revision (a JSON number).
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn revision_json(revision: u64) -> String {
    revision.to_string()
}

/// `on_outline_change` payload: `[{level,id,text,offset}]`.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn outline_json(items: &[OutlineItem]) -> String {
    let wires: Vec<OutlineWire<'_>> = items
        .iter()
        .map(|item| OutlineWire {
            level: item.level,
            id: &item.id,
            text: &item.text,
            offset: item.source_offset,
        })
        .collect();
    serde_json::to_string(&wires).expect("outline wire serializes")
}

/// `on_selection_change` payload: `[start,end]`, or `null` for no
/// selection.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn selection_json(sel: Option<std::ops::Range<usize>>) -> String {
    match sel {
        Some(range) => format!("[{},{}]", range.start, range.end),
        None => "null".to_string(),
    }
}

/// `on_link_click` payload: `{"kind":"url","url":…}` |
/// `{"kind":"anchor","slug":…}` | `{"kind":"footnote","number":…}`.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn link_target_json(target: &LinkTarget) -> String {
    match target {
        LinkTarget::Url(url) => {
            serde_json::to_string(&LinkUrlWire { kind: "url", url }).expect("link wire serializes")
        }
        LinkTarget::Anchor(slug) => serde_json::to_string(&LinkAnchorWire {
            kind: "anchor",
            slug,
        })
        .expect("link wire serializes"),
        LinkTarget::Footnote(number) => serde_json::to_string(&LinkFootnoteWire {
            kind: "footnote",
            number: *number,
        })
        .expect("link wire serializes"),
    }
}

/// `on_image_state_change` payload: `{"url":…,"state":"pending"|"ready"|"failed"[,"error":…]}`.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn image_state_json(url: &str, state: &ImageState) -> String {
    let wire = match state {
        ImageState::Pending => ImageStateWire {
            url,
            state: "pending",
            error: None,
        },
        ImageState::Ready => ImageStateWire {
            url,
            state: "ready",
            error: None,
        },
        ImageState::Failed(err) => ImageStateWire {
            url,
            state: "failed",
            error: Some(err.as_str()),
        },
    };
    serde_json::to_string(&wire).expect("image state wire serializes")
}

/// The pointer-cursor shape as the CSS cursor keyword the SDK assigns to
/// the canvas.
// On native the only production caller (the wasm bridge) is gated; the
// native unit test is the sole consumer there.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn pointer_cursor_str(c: PointerCursor) -> &'static str {
    match c {
        PointerCursor::Default => "default",
        PointerCursor::Text => "text",
        PointerCursor::Pointer => "pointer",
    }
}

// ---- payload wire structs ----
//
// serde derive (not json! maps): struct serialization keeps declaration
// order and escapes strings properly, so the payloads are byte-stable
// without depending on serde_json's map ordering.

#[derive(serde::Serialize)]
struct OutlineWire<'a> {
    level: u8,
    id: &'a str,
    text: &'a str,
    offset: usize,
}

#[derive(serde::Serialize)]
struct LinkUrlWire<'a> {
    kind: &'static str,
    url: &'a str,
}

#[derive(serde::Serialize)]
struct LinkAnchorWire<'a> {
    kind: &'static str,
    slug: &'a str,
}

#[derive(serde::Serialize)]
struct LinkFootnoteWire {
    kind: &'static str,
    number: usize,
}

#[derive(serde::Serialize)]
struct ImageStateWire<'a> {
    url: &'a str,
    state: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<&'a str>,
}

// ---- the bridge wiring (wasm-only: native callback types are Send, the
// wasm closures capture Rc and are not) ----

#[cfg(target_arch = "wasm32")]
impl super::wasm_markdown::WasmMarkdown {
    /// Wire every kernel callback to its JS slot: fire-into-slot with the
    /// JSON-string payload parsed via `js_sys::JSON::parse`. Rust side
    /// calls immediately; the JS side defers (microtask; `onLayoutComplete`
    /// macrotask) — see the module doc.
    //
    // wasm closure boundary: the component's wasm callback types are
    // non-Send, so these closures capture the Rc slots directly (no
    // Arc) — the same shape rword's bridge uses.
    pub(crate) fn setup_bridge_callbacks(&mut self) {
        use rmark_component::{ImageState, LinkTarget, OutlineItem, PointerCursor};
        use rmark_doc::Source;
        use wasm_bindgen::JsValue;

        let fire_json = |slot: &Slot, payload: String| {
            if let Some(ref f) = *slot.borrow() {
                match js_sys::JSON::parse(&payload) {
                    Ok(value) => {
                        let _ = f.call1(&JsValue::null(), &value);
                    }
                    Err(_) => {
                        // JSON::parse of a serde-produced string cannot
                        // fail; log and drop rather than panic inside an
                        // export.
                        web_sys::console::error_1(
                            &format!("[rmark] callback payload failed to parse: {payload}").into(),
                        );
                    }
                }
            }
        };

        let on_change_js = self.callbacks.on_change.clone();
        self.component.on_change(Box::new(move |source: &Source| {
            fire_json(&on_change_js, revision_json(source.revision()));
        }));

        let on_outline_change_js = self.callbacks.on_outline_change.clone();
        self.component
            .on_outline_change(Box::new(move |items: &[OutlineItem]| {
                fire_json(&on_outline_change_js, outline_json(items));
            }));

        let on_selection_change_js = self.callbacks.on_selection_change.clone();
        self.component
            .on_selection_change(Box::new(move |sel: Option<std::ops::Range<usize>>| {
                fire_json(&on_selection_change_js, selection_json(sel));
            }));

        let on_link_click_js = self.callbacks.on_link_click.clone();
        self.component
            .on_link_click(Box::new(move |target: LinkTarget| {
                fire_json(&on_link_click_js, link_target_json(&target));
            }));

        let on_image_state_change_js = self.callbacks.on_image_state_change.clone();
        self.component
            .on_image_state_change(Box::new(move |url: &str, state: &ImageState| {
                fire_json(&on_image_state_change_js, image_state_json(url, state));
            }));

        // No payload: the SDK defers to a MACROtask — a microtask deferral
        // is not enough here (the microtask queue can drain inside the
        // wasm→JS→wasm export sandwich while this export still holds the
        // instance's RefCell; rword 2026-10-27 precedent).
        let on_layout_complete_js = self.callbacks.on_layout_complete.clone();
        self.component.on_layout_complete(Box::new(move || {
            if let Some(ref f) = *on_layout_complete_js.borrow() {
                let _ = f.call0(&JsValue::null());
            }
        }));

        let on_pointer_cursor_js = self.callbacks.on_pointer_cursor.clone();
        self.component
            .on_pointer_cursor(Box::new(move |cursor: PointerCursor| {
                if let Some(ref f) = *on_pointer_cursor_js.borrow() {
                    let _ = f.call1(
                        &JsValue::null(),
                        &JsValue::from_str(pointer_cursor_str(cursor)),
                    );
                }
            }));

        let on_caret_change_js = self.callbacks.on_caret_change.clone();
        self.component
            .on_caret_change(Box::new(move |rect: Option<rmark_layout::Rect>| {
                fire_json(&on_caret_change_js, crate::options::rect_json(rect));
            }));

        // The format-state report (editing only): the kernel fires it at
        // every selection / edit site, right after the caret report; the
        // payload is the `formatState()` JSON string, parsed above and
        // deferred by the JS side like every other callback.
        #[cfg(feature = "editing")]
        {
            let on_format_change_js = self.callbacks.on_format_change.clone();
            self.component
                .on_format_change(Box::new(move |fs: &rmark_component::FormatState| {
                    fire_json(&on_format_change_js, crate::options::format_state_json(fs));
                }));
        }
    }
}

#[cfg(test)]
#[path = "wasm_callbacks_tests.rs"]
mod wasm_callbacks_tests;
