//! `rmark-export` — the headless facade: `to_html` and `render_to_scene`;
//! headless hosts never reach past it into layout/renderer (spec §5.11).
//! PDF export (Plan G) adds `to_pdf` behind the `pdf-export` feature.

use rmark_layout::{DocumentLayout, LayoutEngine, LayoutOptions, Mode};
/// The parse options both `to_html` and `PdfOptions` carry — re-exported
/// so hosts never reach past this facade into rmark-parser.
pub use rmark_parser::ParseOptions;
use rmark_renderer::{build_scene, Chrome, Viewport};
use rmark_theme::Theme;

/// PDF export (Phase 3, Plan G): the deterministic export engine, the
/// `to_pdf` pipeline and the ported Scene→krilla sink, behind the
/// `pdf-export` feature (default on). If the feature is off, this module
/// does not exist and the crate stays krilla-free.
#[cfg(feature = "pdf-export")]
pub mod pdf;

/// PDF export (Plan G, Task 4): re-exported at the crate root for hosts.
#[cfg(feature = "pdf-export")]
pub use pdf::{
    to_pdf, to_pdf_with_warnings, ExportEngine, ExportError, ExportWarning, ImagePolicy, Margins,
    PageScene, PageSize, PageSpec, PdfOptions,
};

/// HTML fragment passthrough (pulldown's own writer; no page template, no
/// CSS, no highlighting — spec §5.11).
pub fn to_html(text: &str, opts: &ParseOptions) -> String {
    rmark_parser::to_html(text, opts)
}

/// The headless pipeline: parse → full layout → Scene with default chrome
/// and no images. The engine carries fonts and image sizes.
pub fn render_to_scene(
    text: &str,
    theme: &Theme,
    width: f32,
    engine: &mut LayoutEngine,
    mode: Mode,
) -> (DocumentLayout, imaging::record::Scene) {
    let doc = rmark_parser::parse_str(text, &rmark_parser::ParseOptions::default());
    let layout = engine.layout(&doc, width, mode, &LayoutOptions::default());
    let viewport = Viewport {
        width,
        height: layout.total_height,
        scroll_x: 0.0,
        scroll_y: 0.0,
    };
    // Headless export has no decoded images: url → size registrations still
    // shape the layout, but the scene shows placeholders.
    let images: std::collections::HashMap<String, peniko::ImageData> =
        std::collections::HashMap::new();
    let scene = build_scene(&layout, theme, &viewport, &Chrome::default(), &images);
    (layout, scene)
}
