//! Init-arg parsing for the two wasm factories — target-independent so
//! native tests pin the JS vocabulary before the wasm build runs.

#[cfg(feature = "editing")]
use rmark_component::{FormatState, ListKindState, Transform};
use rmark_layout::Mode;
use rmark_theme::Theme;

/// The JS `mode` code: 0 = Rendered, 1 = Source, anything else =
/// LivePreview.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn parse_mode(mode: u8) -> Mode {
    match mode {
        0 => Mode::Rendered,
        1 => Mode::Source,
        _ => Mode::LivePreview,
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

// ---- structured transforms (Plan E task 7) ----
//
// These reference `rmark-component/editing` types, so they exist only
// with the feature — the /view build (`--no-default-features`) drops
// them along with the whole transform surface. Native tests run with
// the default feature set and pin the JS vocabulary before the wasm
// build runs.

/// The optional `args` JSON of [`parse_transform`]: every key optional;
/// required keys are enforced per transform by the parser.
#[cfg(feature = "editing")]
#[derive(serde::Deserialize)]
struct TransformArgsWire {
    url: Option<String>,
    title: Option<String>,
    level: Option<u8>,
    lang: Option<String>,
    rows: Option<usize>,
    cols: Option<usize>,
    alt: Option<String>,
}

/// The JS `executeTransform(name, args)` vocabulary → the kernel's
/// [`Transform`]: the twenty names the SDK's editor methods emit (camelCase,
/// appendix F-6); `args` is the JSON object string the SDK built (or
/// `None`). Unknown names, broken JSON, non-object args and missing
/// required keys (`link`/`image` need `url`, `insertTable` needs
/// `rows`+`cols`) are Errs — never partial transforms.
#[cfg(feature = "editing")]
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn parse_transform(name: &str, args: Option<&str>) -> Result<Transform, String> {
    // The args parse eagerly for EVERY name: no-arg transforms reject
    // broken JSON the same way argumented ones do, and `None` means an
    // all-empty wire (the no-arg method calls).
    let a = match args {
        None => TransformArgsWire {
            url: None,
            title: None,
            level: None,
            lang: None,
            rows: None,
            cols: None,
            alt: None,
        },
        Some(json) => serde_json::from_str(json)
            .map_err(|e| format!("invalid transform args for {name}: {e}"))?,
    };
    match name {
        "bold" => Ok(Transform::Bold),
        "italic" => Ok(Transform::Italic),
        "strike" => Ok(Transform::Strike),
        "code" => Ok(Transform::Code),
        "link" => match a.url {
            Some(url) => Ok(Transform::Link {
                url,
                title: a.title,
            }),
            None => Err("link requires {\"url\": …}".to_string()),
        },
        "heading" => Ok(Transform::Heading(a.level)),
        "bulletList" => Ok(Transform::BulletList),
        "orderedList" => Ok(Transform::OrderedList),
        "taskList" => Ok(Transform::TaskList),
        "blockquote" => Ok(Transform::Blockquote),
        "codeBlock" => Ok(Transform::CodeBlock { lang: a.lang }),
        "horizontalRule" => Ok(Transform::HorizontalRule),
        "image" => match a.url {
            Some(url) => Ok(Transform::Image {
                url,
                alt: a.alt.unwrap_or_default(),
            }),
            None => Err("image requires {\"url\": …}".to_string()),
        },
        "insertTable" => match (a.rows, a.cols) {
            (Some(rows), Some(cols)) => Ok(Transform::InsertTable { rows, cols }),
            _ => Err("insertTable requires {\"rows\": …, \"cols\": …}".to_string()),
        },
        "insertTableRow" => Ok(Transform::InsertTableRow),
        "insertTableColumn" => Ok(Transform::InsertTableColumn),
        "deleteTableRow" => Ok(Transform::DeleteTableRow),
        "deleteTableColumn" => Ok(Transform::DeleteTableColumn),
        "indent" => Ok(Transform::Indent),
        "outdent" => Ok(Transform::Outdent),
        _ => Err(format!("unknown transform: {name}")),
    }
}

/// The `onFormatChange` / `formatState()` payload: field order follows
/// [`FormatState`]'s declaration (serde struct serialization), with the
/// camelCase renames the TS SDK types (`codeBlock`, `inTable`) and the
/// list flavor keywords.
#[cfg(feature = "editing")]
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn format_state_json(fs: &FormatState) -> String {
    #[derive(serde::Serialize)]
    struct Wire<'a> {
        bold: bool,
        italic: bool,
        strike: bool,
        code: bool,
        link: Option<&'a str>,
        heading: Option<u8>,
        list: Option<&'static str>,
        task: Option<bool>,
        quote: bool,
        #[serde(rename = "codeBlock")]
        code_block: bool,
        #[serde(rename = "inTable")]
        in_table: bool,
    }
    let wire = Wire {
        bold: fs.bold,
        italic: fs.italic,
        strike: fs.strike,
        code: fs.code,
        link: fs.link.as_deref(),
        heading: fs.heading,
        list: fs.list.map(|kind| match kind {
            ListKindState::Bullet => "bullet",
            ListKindState::Ordered => "ordered",
            ListKindState::Task => "task",
        }),
        task: fs.task,
        quote: fs.quote,
        code_block: fs.code_block,
        in_table: fs.in_table,
    };
    serde_json::to_string(&wire).expect("format state wire serializes")
}

// ---- PDF export options (Plan G task 5) ----
//
// These reference `rmark-export/pdf-export` types, so they exist only
// with the feature — the /view build (`--no-default-features`) drops
// them along with the whole export surface. Native tests run with the
// default feature set and pin the JS vocabulary before the wasm build
// runs.

/// `pageSize` on the wire: a named size or a `{width, height}` object
/// (both in px at 96 dpi).
#[cfg(feature = "pdf-export")]
#[derive(serde::Deserialize)]
#[serde(untagged)]
enum PdfPageSizeWire {
    Named(String),
    Custom { width: f32, height: f32 },
}

/// The optional `margins` object: every present key overlays just that
/// field over the kernel defaults.
#[cfg(feature = "pdf-export")]
#[derive(serde::Deserialize, Default)]
struct PdfMarginsWire {
    top: Option<f32>,
    right: Option<f32>,
    bottom: Option<f32>,
    left: Option<f32>,
}

/// The `exportPdf` options object (camelCase). Every field optional;
/// omitted fields keep the wasm-side defaults.
#[cfg(feature = "pdf-export")]
#[derive(serde::Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct PdfOptionsWire {
    page_size: Option<PdfPageSizeWire>,
    margins: Option<PdfMarginsWire>,
    theme: Option<String>,
    page_numbers: Option<bool>,
    title: Option<String>,
}

/// The `exportPdf` options vocabulary → the kernel's
/// [`rmark_export::PdfOptions`]. Defaults: A4, the kernel margins
/// (96/72/96/72), the light theme, page numbers on, no title. Broken
/// JSON, bad leaf types and unknown names are Errs — never partial
/// options. `embedImages` never reaches this surface (it is the SDK's
/// prefetch switch; the export engine's image map is whatever the host
/// `provideImage`d).
#[cfg(feature = "pdf-export")]
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn parse_pdf_options(json: Option<&str>) -> Result<rmark_export::PdfOptions, String> {
    let wire: PdfOptionsWire = match json {
        None | Some("") => PdfOptionsWire::default(),
        Some(text) => {
            serde_json::from_str(text).map_err(|e| format!("invalid pdf options: {e}"))?
        }
    };
    let size = match wire.page_size {
        None => rmark_layout::PageSize::A4,
        Some(PdfPageSizeWire::Named(name)) => match name.as_str() {
            "a4" => rmark_layout::PageSize::A4,
            "letter" => rmark_layout::PageSize::Letter,
            other => {
                return Err(format!(
                    "invalid pdf options: unknown pageSize \"{other}\" \
                     (expected \"a4\" | \"letter\" | {{\"width\", \"height\"}})"
                ));
            }
        },
        Some(PdfPageSizeWire::Custom { width, height }) => {
            rmark_layout::PageSize::Custom(width, height)
        }
    };
    let mut margins = rmark_layout::Margins::default();
    if let Some(m) = wire.margins {
        if let Some(v) = m.top {
            margins.top = v;
        }
        if let Some(v) = m.right {
            margins.right = v;
        }
        if let Some(v) = m.bottom {
            margins.bottom = v;
        }
        if let Some(v) = m.left {
            margins.left = v;
        }
    }
    let theme = match wire.theme.as_deref() {
        None | Some("light") => Theme::light(),
        Some("dark") => Theme::dark(),
        Some(other) => {
            return Err(format!(
                "invalid pdf options: unknown theme \"{other}\" (expected \"light\" | \"dark\")"
            ));
        }
    };
    Ok(rmark_export::PdfOptions {
        spec: rmark_layout::PageSpec { size, margins },
        theme,
        // The web surface pins the shared GFM parse set.
        parse: rmark_parser::ParseOptions::default(),
        page_numbers: wire.page_numbers.unwrap_or(true),
        title: wire.title,
        // Embedded: the engine embeds whatever images the host provided;
        // urls it never received draw placeholders (with an
        // engine-internal warning this surface drops).
        images: rmark_export::ImagePolicy::Embedded,
    })
}

#[cfg(test)]
#[path = "options_tests.rs"]
mod options_tests;
