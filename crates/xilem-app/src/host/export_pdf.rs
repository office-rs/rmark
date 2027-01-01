//! Host-side PDF export (Plan G task 6): the host-owned export engine,
//! the default Windows font registration, and the export job that runs on
//! its own `std::thread` so the UI stays responsive. This is a
//! REFERENCE-HOST convenience — the library never discovers system fonts
//! (`ExportEngine::new` stays wasm semantics), and this module is never a
//! library default.
//!
//! Flow (mirrors `file_session`'s async-dialog + slot pattern): the
//! toolbar button opens an rfd save dialog on a worker thread; the picked
//! path pushes a command closure that cheaply snapshots the component's
//! text + document image urls and spawns the job thread; the job locks
//! the host engine, feeds the document's images, exports, writes the
//! file, and parks the outcome in a slot `pump` collects on the next
//! rerun. Status / warnings surface in the status bar (the file
//! session's error-reporting pattern).

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use rmark_doc::{Block, Document, Inline, Node};
use rmark_export::{
    to_pdf_with_warnings, ExportEngine, ExportError, ExportWarning, ImagePolicy, Margins, PageSize,
    PageSpec, ParseOptions, PdfOptions,
};
use rmark_theme::Theme;

use crate::host::file_session;
use crate::{push, AppState};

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
pub fn register_default_fonts(engine: &mut ExportEngine) -> Result<(), String> {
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

/// A fresh export engine with the default fonts registered (once, at host
/// startup). A total registration failure leaves it empty — the export
/// then fails with `NoFonts` and the status bar says so.
pub fn make_engine() -> ExportEngine {
    let mut engine = ExportEngine::new();
    let _ = register_default_fonts(&mut engine);
    engine
}

/// The PDF's default title: the open file's stem, else "document".
pub fn title_for(path: Option<&Path>) -> String {
    path.and_then(Path::file_stem)
        .map(|stem| stem.to_string_lossy().to_string())
        .filter(|stem| !stem.is_empty())
        .unwrap_or_else(|| "document".to_string())
}

/// The host's export options: A4 with the kernel default margins
/// (96/72/96/72), the view's theme, page numbers on, images embedded.
pub fn default_options(dark: bool, title: &str) -> PdfOptions {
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
pub fn collect_image_urls(doc: &Document) -> Vec<String> {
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
    let mut message = format!("已导出 {}", file_session::abbreviate(target));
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
pub fn run_job(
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

/// 导出 PDF: one flow at a time; the rfd save dialog (`.pdf` filter) runs
/// on a worker thread via the file session's slot machinery (fix round 3:
/// the UI thread never enters a modal loop).
pub fn do_export(app: &mut AppState) {
    if app.exporting || app.pending_export_pick.is_some() {
        return;
    }
    let stem = title_for(app.file.as_ref().map(|doc| doc.path.as_path()));
    let default_name = format!("{stem}.pdf");
    let future = rfd::AsyncFileDialog::new()
        .add_filter("PDF", &["pdf"])
        .set_file_name(&default_name)
        .save_file();
    app.exporting = true;
    app.pending_export_pick = Some(file_session::spawn_dialog(&app.wake, async move {
        future.await.map(|handle| handle.path().to_path_buf())
    }));
}

/// Spawn the export job once the pick landed: a command closure snapshots
/// the component's text + image urls at the next rebuild, then the heavy
/// work (layout, shaping, encode, write) runs on a `std::thread` so the
/// UI stays responsive (acceptance ⑤). The thread parks the outcome in a
/// slot and wakes the loop; `pump` collects it.
fn start_job(app: &mut AppState, target: PathBuf) {
    let slot: file_session::DialogSlot<Result<String, String>> = Arc::new(Mutex::new(None));
    let engine = Arc::clone(&app.export_engine);
    let image_base = app.image_base.clone();
    let dark = app.dark;
    let title = title_for(app.file.as_ref().map(|doc| doc.path.as_path()));
    let wake = app.wake.clone();
    let closure_slot = Arc::clone(&slot);
    push(app, move |c| {
        // Cheap reads only — the job thread does the heavy work. Every
        // capture the job thread needs is cloned per call: the command
        // closure is `Fn` and may run for every export.
        let text = c.source().text().to_owned();
        let urls = collect_image_urls(c.document());
        let opts = default_options(dark, &title);
        let job_engine = Arc::clone(&engine);
        let job_slot = Arc::clone(&closure_slot);
        let job_wake = wake.clone();
        let job_base = image_base.clone();
        let job_target = target.clone();
        std::thread::Builder::new()
            .name("rmark-pdf-export".into())
            .spawn(move || {
                let result = run_job(
                    &job_engine,
                    &text,
                    job_base.as_deref(),
                    &urls,
                    &opts,
                    &job_target,
                );
                *job_slot.lock().unwrap() = Some(result);
                job_wake.wake();
            })
            .expect("export thread spawns");
    });
    app.pending_export = Some(slot);
    app.status = "导出中…".to_string();
    app.wake.wake();
}

/// Advance the export flow at the top of `app_logic` (after the file
/// session's pump): collect the picked path, then the job outcome.
pub fn pump(app: &mut AppState) {
    match file_session::collect_dialog(&mut app.pending_export_pick) {
        Some(Some(target)) => start_job(app, target),
        Some(None) => app.exporting = false, // cancelled picker
        None => {}
    }
    if let Some(result) = file_session::collect_dialog(&mut app.pending_export) {
        app.exporting = false;
        app.status = match result {
            Ok(message) => message,
            Err(message) => format!("导出失败: {message}"),
        };
    }
}

#[cfg(test)]
#[path = "export_pdf_tests.rs"]
mod export_pdf_tests;
