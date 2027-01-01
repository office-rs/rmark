//! The deterministic export engine and the `to_pdf` pipeline (Plan G):
//! parse → full layout at the page's content width → `paginate` → one
//! `render_page` Scene per page (footers shaped after pagination) →
//! [`crate::pdf::pdf_from_page_scenes`].
//!
//! Determinism contract: [`ExportEngine::new`] NEVER does system font
//! discovery on any target (the wasm constructor semantics), font
//! registration order is fixed (first-registration order, deduped by
//! FNV-1a 64 fingerprint), and the PDF metadata carries only the title —
//! never any date — so identical input encodes to identical bytes.

use std::collections::HashMap;

use rmark_layout::{
    layout_blocks_full, paginate, LayoutOptions, Mode, PageSpec, PaginateWarning, PlacedLine,
};
use rmark_parser::ParseOptions;
use rmark_theme::Theme;

use crate::pdf::sink::{pdf_from_page_scenes, PageScene};

/// Options for one PDF export.
#[derive(Debug, Clone)]
pub struct PdfOptions {
    /// The paper geometry (size + margins) the document is sliced against.
    pub spec: PageSpec,
    /// The theme for layout and page rendering (colors, spacing, fonts'
    /// roles). The engine's own theme is never used downstream.
    pub theme: Theme,
    /// The markdown parse options.
    pub parse: ParseOptions,
    /// Shape a `"n / total"` footer line for every page (right-aligned in
    /// the bottom margin band, body-family shaping).
    pub page_numbers: bool,
    /// The PDF `/Title` metadata when given (never any date field).
    pub title: Option<String>,
    /// The image policy: embed engine-decoded images or draw every image
    /// as a placeholder (and never warn about missing ones).
    pub images: ImagePolicy,
}

/// The image policy of one export.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImagePolicy {
    /// Draw every image as the renderer's placeholder box; the engine's
    /// images are ignored and nothing is embedded.
    Placeholders,
    /// Embed the engine's decoded images; a layout-referenced url absent
    /// from the engine warns [`ExportWarning::ImageMissing`] and draws
    /// the placeholder box.
    Embedded,
}

/// A non-fatal export finding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExportWarning {
    /// One top-level block is taller than a page (paginated whole with
    /// its overflow clipped at render; the paginate warning mapped 1:1).
    BlockTallerThanPage { block: usize },
    /// `ImagePolicy::Embedded` and a layout-referenced image url has no
    /// decoded image in the engine.
    ImageMissing { url: String },
}

/// A fatal export error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExportError {
    /// The parse step failed (defensive; markdown parses leniently).
    Parse(String),
    /// The engine has no registered fonts — registration is required
    /// before any export (the engine never discovers system fonts).
    NoFonts,
    /// The krilla encode failed.
    Pdf(String),
}

/// The deterministic export world: fonts + decoded images. `new()` never
/// discovers system fonts on any target (the wasm constructor semantics),
/// so identical registrations shape identically everywhere. Fonts ride
/// the layout engine's Arc-backed registry in first-registration order —
/// the single copy of the bytes (they are never cloned into a second
/// store); the engine pins the order with fingerprints for dedup.
pub struct ExportEngine {
    engine: rmark_layout::LayoutEngine,
    /// FNV-1a 64 fingerprints of the successfully registered font bytes,
    /// in first-registration order.
    fingerprints: Vec<u64>,
    /// The families the FontStack resolved so far, refreshed on every
    /// successful registration (a `&self` view over the mutable stack).
    families: Vec<String>,
    /// Decoded images by url (RGBA8 pixels). A duplicate url replaces.
    images: HashMap<String, peniko::ImageData>,
    /// Intrinsic sizes by url (what layout reads).
    image_sizes: HashMap<String, (u32, u32)>,
}

impl Default for ExportEngine {
    fn default() -> Self {
        Self::new()
    }
}

/// FNV-1a 64 over the bytes (rword's parity constants) — the font
/// fingerprint and dedup key.
fn fnv(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for b in bytes {
        hash ^= u64::from(*b);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

impl ExportEngine {
    /// A fresh engine: no fonts, no images. Never touches system fonts.
    pub fn new() -> Self {
        ExportEngine {
            engine: rmark_layout::LayoutEngine::new_wasm(Theme::light()),
            fingerprints: Vec::new(),
            families: Vec::new(),
            images: HashMap::new(),
            image_sizes: HashMap::new(),
        }
    }

    /// Register one font file's bytes (a whole font file, moved into the
    /// layout registry's Arc-backed blob storage). Byte-identical data
    /// dedupes by fingerprint: a duplicate is an idempotent success that
    /// registers nothing, keeping the registration order
    /// first-occurrence-fixed. `false` when the bytes are not a readable
    /// font.
    pub fn register_font(&mut self, bytes: Vec<u8>) -> bool {
        let fingerprint = fnv(&bytes);
        if self.fingerprints.contains(&fingerprint) {
            return true;
        }
        if self.engine.fonts().register_font_data(bytes) {
            self.fingerprints.push(fingerprint);
            self.families = self.engine.fonts().registered_family_names();
            true
        } else {
            false
        }
    }

    /// Read a font file from disk and register it. Native targets only
    /// (ruling P10): on wasm there is no filesystem.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn register_font_file(
        &mut self,
        path: impl AsRef<std::path::Path>,
    ) -> std::io::Result<bool> {
        let bytes = std::fs::read(path.as_ref())?;
        Ok(self.register_font(bytes))
    }

    /// The families the FontStack resolved so far, in registration order.
    /// Empty until a successful registration.
    pub fn registered_families(&self) -> Vec<String> {
        self.families.clone()
    }

    /// The layout font stack (the pipeline lays through it; the export
    /// world owns it).
    pub(crate) fn fonts(&mut self) -> &mut rmark_layout::FontStack {
        self.engine.fonts()
    }

    /// Shape one unwrapped body-style line (the footer shaping: whatever
    /// family the FontStack resolves for body text, no special casing).
    pub(crate) fn shape_preedit(&mut self, text: &str, theme: &Theme) -> Option<PlacedLine> {
        self.engine.shape_preedit(text, theme)
    }

    /// Provide one image's encoded bytes: decode to RGBA8 pixels and
    /// register the intrinsic size. `false` on decode failure or an
    /// empty url; a duplicate url replaces the stored image.
    pub fn provide_image(&mut self, url: &str, bytes: Vec<u8>) -> bool {
        if url.is_empty() {
            return false;
        }
        let Ok(decoded) = image::load_from_memory(&bytes) else {
            return false;
        };
        let rgba = decoded.to_rgba8();
        let (w, h) = (rgba.width(), rgba.height());
        let data = peniko::ImageData {
            data: peniko::Blob::new(std::sync::Arc::new(rgba.into_raw())),
            format: peniko::ImageFormat::Rgba8,
            alpha_type: peniko::ImageAlphaType::Alpha,
            width: w,
            height: h,
        };
        self.image_sizes.insert(url.to_string(), (w, h));
        self.images.insert(url.to_string(), data);
        true
    }
}

/// The PDF pipeline: parse → full layout at the page content width →
/// paginate → one page Scene per page → encode. Returns the PDF bytes
/// plus the non-fatal warnings (taller-than-page blocks, missing
/// images).
pub fn to_pdf_with_warnings(
    text: &str,
    opts: &PdfOptions,
    engine: &mut ExportEngine,
) -> Result<(Vec<u8>, Vec<ExportWarning>), ExportError> {
    // No fonts → no shaping at all; fail before any layout work.
    if engine.registered_families().is_empty() {
        return Err(ExportError::NoFonts);
    }
    let doc = rmark_parser::parse_str(text, &opts.parse);
    // Ruling P12 (layout width recipe): lay at content width + the
    // theme's two viewport paddings so `layout.content_width ==
    // spec.content_width()` exactly — the only width that lines the page
    // geometry up with `render_page`'s viewport math.
    let width = opts.spec.content_width() + 2.0 * opts.theme.layout.viewport_padding;
    // Ruling P14: layout reads SIZES ONLY; the decoded image map goes to
    // render_page separately. Placeholders pass both maps empty.
    let (image_sizes, image_data) = match opts.images {
        ImagePolicy::Embedded => (engine.image_sizes.clone(), engine.images.clone()),
        ImagePolicy::Placeholders => (HashMap::new(), HashMap::new()),
    };
    let layout = layout_blocks_full(
        engine.fonts(),
        &opts.theme,
        &doc,
        width,
        Mode::Rendered,
        &LayoutOptions::default(),
        &image_sizes,
    );
    let pages = paginate(&layout, &opts.spec, &opts.theme);

    let total = pages.pages.len();
    let mut page_scenes = Vec::with_capacity(total);
    for k in 0..total {
        // The footer text ("n / total") shapes AFTER pagination (the
        // total is only known then), one body-family line per page;
        // render_page places it right-aligned in the bottom margin band.
        let footer = if opts.page_numbers {
            engine.shape_preedit(&format!("{} / {total}", k + 1), &opts.theme)
        } else {
            None
        };
        let scene = rmark_renderer::render_page(
            &layout,
            &pages,
            k,
            &opts.theme,
            &image_data,
            footer.as_ref(),
        );
        page_scenes.push(PageScene {
            width_px: pages.page_width,
            height_px: pages.page_height,
            scene,
        });
    }

    let mut warnings = Vec::new();
    for warning in &pages.warnings {
        match warning {
            PaginateWarning::BlockTallerThanPage { block } => {
                warnings.push(ExportWarning::BlockTallerThanPage { block: *block });
            }
        }
    }
    if opts.images == ImagePolicy::Embedded {
        // Missing set: the image urls the parsed document references vs
        // the engine's decoded store — once per url, document order.
        let mut seen = std::collections::HashSet::new();
        for url in document_image_urls(&doc) {
            if !engine.images.contains_key(&url) && seen.insert(url.clone()) {
                warnings.push(ExportWarning::ImageMissing { url });
            }
        }
    }

    let bytes = pdf_from_page_scenes(&page_scenes, opts.title.as_deref())?;
    Ok((bytes, warnings))
}

/// The convenience wrapper: export without the warnings.
pub fn to_pdf(
    text: &str,
    opts: &PdfOptions,
    engine: &mut ExportEngine,
) -> Result<Vec<u8>, ExportError> {
    to_pdf_with_warnings(text, opts, engine).map(|(bytes, _)| bytes)
}

/// Every image url the parsed document references, in document order
/// (paragraphs, headings, table cells, list items, quotes, footnote
/// definitions).
fn document_image_urls(doc: &rmark_doc::Document) -> Vec<String> {
    let mut urls = Vec::new();
    collect_image_urls(doc.blocks(), &mut urls);
    urls
}

fn collect_image_urls(blocks: &[rmark_doc::Node<rmark_doc::Block>], urls: &mut Vec<String>) {
    for block in blocks {
        match &block.kind {
            rmark_doc::Block::Paragraph(inlines) | rmark_doc::Block::Heading { inlines, .. } => {
                collect_inline_image_urls(inlines, urls);
            }
            rmark_doc::Block::List { items, .. } => collect_image_urls(items, urls),
            rmark_doc::Block::Item(children) => collect_image_urls(children, urls),
            rmark_doc::Block::BlockQuote(children) => collect_image_urls(children, urls),
            rmark_doc::Block::Table { head, body, .. } => {
                for cell in head {
                    collect_inline_image_urls(&cell.kind.inlines, urls);
                }
                for row in body {
                    for cell in row {
                        collect_inline_image_urls(&cell.kind.inlines, urls);
                    }
                }
            }
            rmark_doc::Block::FootnoteDef { blocks, .. } => collect_image_urls(blocks, urls),
            _ => {}
        }
    }
}

fn collect_inline_image_urls(
    inlines: &[rmark_doc::Node<rmark_doc::Inline>],
    urls: &mut Vec<String>,
) {
    for node in inlines {
        match &node.kind {
            rmark_doc::Inline::Image { dest, alt, .. } => {
                urls.push(dest.clone());
                collect_inline_image_urls(alt, urls);
            }
            rmark_doc::Inline::Emphasis(children)
            | rmark_doc::Inline::Strong(children)
            | rmark_doc::Inline::Strikethrough(children)
            | rmark_doc::Inline::Link { children, .. } => {
                collect_inline_image_urls(children, urls);
            }
            _ => {}
        }
    }
}

#[cfg(test)]
#[path = "engine_tests.rs"]
mod engine_tests;

#[cfg(test)]
#[path = "pipeline_tests.rs"]
mod pipeline_tests;
