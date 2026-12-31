//! Host-side PDF export (Plan G task 6): the free-function half of the
//! gpui host's export flow — the host-owned export engine, the default
//! Windows font registration, the export job that runs on its own
//! `std::thread` (acceptance ⑤), and the status/warning text. The
//! `Shell` methods driving it live in `shell` (its child module
//! `shell::file_session` owns the file-workflow methods); this module
//! never touches `Shell`'s fields.
//!
//! This is a REFERENCE-HOST convenience — the library never discovers
//! system fonts (`ExportEngine::new` stays wasm semantics), and this
//! module is never a library default. Deliberate parallel of the xilem
//! host's `host/export_pdf.rs`; the two hosts share no code.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use rmark_doc::{Block, Document, Inline, Node};
use rmark_export::{
    to_pdf_with_warnings, ExportEngine, ExportError, ExportWarning, ImagePolicy, Margins, PageSize,
    PageSpec, ParseOptions, PdfOptions,
};
use rmark_theme::Theme;

/// The default font candidates (Windows): registered when the file
/// exists, skipped with a recorded warning when missing.
const DEFAULT_FONTS: &[&str] = &[
    "segoeui.ttf",
    "segoeuib.ttf",
    "consola.ttf",
    "msyh.ttc",
    "msyhbd.ttc",
];

/// Register the default fonts that exist under `C:/Windows/Fonts` into
/// `engine`. Missing files are skipped and reported in the Err string;
/// `Err` means NO font registered at all — the host does not pre-block on
/// it (the button still opens the dialog and `to_pdf_with_warnings`
/// reports `NoFonts` at export time).
pub(crate) fn register_default_fonts(engine: &mut ExportEngine) -> Result<(), String> {
    let dir = PathBuf::from("C:/Windows/Fonts");
    let mut skipped: Vec<&str> = Vec::new();
    for name in DEFAULT_FONTS {
        let path = dir.join(name);
        if !path.is_file() {
            skipped.push(name);
            continue;
        }
        // An unreadable/corrupt file counts as missing.
        if !engine.register_font_file(&path).unwrap_or(false) {
            skipped.push(name);
        }
    }
    if engine.registered_families().is_empty() {
        return Err(format!(
            "no default font registered under {} (skipped: {})",
            dir.display(),
            skipped.join(", ")
        ));
    }
    Ok(())
}

/// A fresh export engine with the default fonts registered (once, at
/// shell startup). A total registration failure leaves it empty — the
/// export then fails with `NoFonts` and the status bar says so.
pub(crate) fn make_engine() -> ExportEngine {
    let mut engine = ExportEngine::new();
    let _ = register_default_fonts(&mut engine);
    engine
}

/// The PDF's default title: the open file's stem, else "document".
pub(crate) fn title_for(path: Option<&Path>) -> String {
    path.and_then(Path::file_stem)
        .map(|stem| stem.to_string_lossy().to_string())
        .filter(|stem| !stem.is_empty())
        .unwrap_or_else(|| "document".to_string())
}

/// The host's export options: A4 with the kernel default margins
/// (96/72/96/72), the view's theme, page numbers on, images embedded.
pub(crate) fn default_options(dark: bool, title: &str) -> PdfOptions {
    PdfOptions {
        spec: PageSpec {
            size: PageSize::A4,
            margins: Margins::default(),
        },
        theme: if dark { Theme::dark() } else { Theme::light() },
        parse: ParseOptions::default(),
        page_numbers: true,
        title: Some(title.to_string()),
        images: ImagePolicy::Embedded,
    }
}

/// Every image url the document references, in document order (the same
/// walk the component's request pass and the export engine's missing
/// check use).
pub(crate) fn collect_image_urls(doc: &Document) -> Vec<String> {
    let mut urls = Vec::new();
    collect_block_urls(doc.blocks(), &mut urls);
    urls
}

fn collect_block_urls(blocks: &[Node<Block>], urls: &mut Vec<String>) {
    for block in blocks {
        match &block.kind {
            Block::Paragraph(inlines) | Block::Heading { inlines, .. } => {
                collect_inline_urls(inlines, urls);
            }
            Block::List { items, .. } => collect_block_urls(items, urls),
            Block::Item(children) => collect_block_urls(children, urls),
            Block::BlockQuote(children) => collect_block_urls(children, urls),
            Block::Table { head, body, .. } => {
                for cell in head {
                    collect_inline_urls(&cell.kind.inlines, urls);
                }
                for row in body {
                    for cell in row {
                        collect_inline_urls(&cell.kind.inlines, urls);
                    }
                }
            }
            Block::FootnoteDef { blocks, .. } => collect_block_urls(blocks, urls),
            _ => {}
        }
    }
}

fn collect_inline_urls(inlines: &[Node<Inline>], urls: &mut Vec<String>) {
    for node in inlines {
        match &node.kind {
            Inline::Image { dest, alt, .. } => {
                urls.push(dest.clone());
                collect_inline_urls(alt, urls);
            }
            Inline::Emphasis(children)
            | Inline::Strong(children)
            | Inline::Strikethrough(children)
            | Inline::Link { children, .. } => collect_inline_urls(children, urls),
            _ => {}
        }
    }
}

/// Resolve one image url the way the view's `InboxImageLoader` does
/// (relative against the base, absolute as-is) and read the bytes. `None`
/// = unreadable — the export draws the placeholder and warns
/// `ImageMissing`, exactly like an image the view never loaded.
fn read_image_bytes(base: Option<&Path>, url: &str) -> Option<Vec<u8>> {
    let path = match base {
        Some(base) => base.join(url),
        None => PathBuf::from(url),
    };
    std::fs::read(path).ok()
}

/// `ExportError` text for status lines.
fn error_text(e: ExportError) -> String {
    match e {
        ExportError::NoFonts => "导出引擎没有已注册字体".to_string(),
        ExportError::Parse(msg) => msg,
        ExportError::Pdf(msg) => msg,
    }
}

/// One non-fatal export finding, in status-bar Chinese.
fn warning_text(warning: &ExportWarning) -> String {
    match warning {
        ExportWarning::BlockTallerThanPage { block } => {
            format!("第 {} 块超过一页高度", block + 1)
        }
        ExportWarning::ImageMissing { url } => format!("缺图 {url}"),
    }
}

/// The success line: `已导出 …name.pdf`, warnings appended when any.
fn success_message(target: &Path, warnings: &[ExportWarning]) -> String {
    let mut message = format!("已导出 {}", crate::open_file::abbreviate(target));
    if !warnings.is_empty() {
        message.push_str("；警告: ");
        message.push_str(
            &warnings
                .iter()
                .map(warning_text)
                .collect::<Vec<_>>()
                .join("；"),
        );
    }
    message
}

/// The export job (runs on its own thread): feed the document's images
/// into the engine, export, write the file. The engine is host-owned and
/// touched by nobody else while the lock is held; the component's own
/// font/image world is never disturbed. Returns the status line.
pub(crate) fn run_job(
    engine: &Mutex<ExportEngine>,
    text: &str,
    image_base: Option<&Path>,
    urls: &[String],
    opts: &PdfOptions,
    target: &Path,
) -> Result<String, String> {
    let mut engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
    for url in urls {
        if let Some(bytes) = read_image_bytes(image_base, url) {
            engine.provide_image(url, bytes);
        }
    }
    let (bytes, warnings) = to_pdf_with_warnings(text, opts, &mut engine).map_err(error_text)?;
    std::fs::write(target, &bytes).map_err(|e| e.to_string())?;
    Ok(success_message(target, &warnings))
}
