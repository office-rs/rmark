//! Unit tests for the host's export helpers (Plan G task 6): the title
//! stem, the document image-url walk through a real component, the image
//! feed, and acceptance ① — exporting the same document through two
//! freshly-built engines produces identical bytes. The fonts are the
//! committed golden subsets, so the test never reads system fonts and
//! never skips on a bare machine.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use rmark_component::{MarkdownComponent, MarkdownConfig};
use rmark_export::{ExportEngine, ImagePolicy};

use super::{collect_image_urls, default_options, run_job, title_for};

/// The committed golden font subsets (never system fonts).
fn golden_font(name: &str) -> Vec<u8> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../layout/tests/golden/fonts")
        .join(name);
    std::fs::read(&path).unwrap_or_else(|e| panic!("golden font {}: {e}", path.display()))
}

/// An engine with both golden faces registered (the deterministic
/// registration order: body face first, CJK face second).
fn golden_engine() -> ExportEngine {
    let mut engine = ExportEngine::new();
    assert!(engine.register_font(golden_font("NotoSans-golden.ttf")));
    assert!(engine.register_font(golden_font("NotoSansCJKsc-golden.otf")));
    engine
}

/// The canonical 1×1 PNG (a stub image the decoder accepts).
const PNG_1X1: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4,
    0x89, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x62, 0x00, 0x01, 0x00, 0x00,
    0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0xFF, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44,
    0xAE, 0x42, 0x60, 0x82,
];

/// The CJK + CRLF document the determinism check exports (acceptance ②'s
/// shape is pinned by the export crate's pdf_content tests; this only
/// needs a stable multi-page-ish input).
const DOC: &str = "# 导出测试\r\n\r\n\
    这是一段中文段落，用来确认排版与分页在同一输入下产出相同的字节。\r\n\r\n\
    ```rust\r\nfn main() { println!(\"你好\"); }\r\n```\r\n\r\n\
    | 列 A | 列 B |\r\n|---|---|\r\n| 1 | 2 |\r\n";

#[test]
fn title_uses_the_file_stem_or_document() {
    assert_eq!(title_for(Some(Path::new("docs/笔记.md"))), "笔记");
    assert_eq!(title_for(Some(Path::new("notes.markdown"))), "notes");
    assert_eq!(title_for(Some(Path::new(""))), "document");
    assert_eq!(title_for(None), "document");
}

#[test]
fn collect_image_urls_walks_the_real_document() {
    let mut component = MarkdownComponent::new_native(MarkdownConfig::default());
    component.load_source(
        "![第一](a.png)\n\n> ![引用](quote.png)\n\n| 表 | 格 |\n|---|---|\n| ![表格](cell.png) | x |\n",
    );
    assert_eq!(
        collect_image_urls(component.document()),
        vec!["a.png", "quote.png", "cell.png"],
        "document order, block/quote/table cells included"
    );
}

#[test]
fn options_carry_the_reference_defaults() {
    let opts = default_options(false, "笔记");
    assert_eq!(opts.spec.size, rmark_export::PageSize::A4);
    assert_eq!(
        (opts.spec.margins.top, opts.spec.margins.right),
        (96.0, 72.0)
    );
    assert!(opts.page_numbers);
    assert_eq!(opts.title.as_deref(), Some("笔记"));
    assert_eq!(opts.images, ImagePolicy::Embedded);
}

/// Acceptance ①: the same document exported twice through two freshly
/// built engines (identical registrations) writes identical bytes.
#[test]
fn export_twice_produces_identical_bytes() {
    let dir = std::env::temp_dir().join(format!("rmark-export6-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("pic.png"), PNG_1X1).unwrap();
    let doc_path = dir.join("doc.md");
    std::fs::write(&doc_path, DOC).unwrap();
    let out_a = dir.join("a.pdf");
    let out_b = dir.join("b.pdf");

    let urls = {
        let mut component = MarkdownComponent::new_native(MarkdownConfig::default());
        component.load_source(DOC);
        // The DOC has no image; append one so the feed path runs too.
        component.load_source(&format!("{DOC}\r\n![图](pic.png)\r\n"));
        collect_image_urls(component.document())
    };
    assert_eq!(urls, vec!["pic.png"]);

    let opts = default_options(false, "doc");
    let base = Some(dir.as_path());
    let message_a = run_job(&engine_cell(), DOC, base, &urls, &opts, &out_a).unwrap();
    let message_b = run_job(&engine_cell(), DOC, base, &urls, &opts, &out_b).unwrap();
    assert!(
        !message_a.contains("缺图") && !message_a.contains("警告"),
        "the image fed and embedded, no warnings: {message_a}"
    );
    assert!(message_b.contains("已导出"), "exported: {message_b}");
    let bytes_a = std::fs::read(&out_a).unwrap();
    let bytes_b = std::fs::read(&out_b).unwrap();
    assert_eq!(bytes_a, bytes_b, "deterministic PDF bytes");
    assert!(
        bytes_a.starts_with(b"%PDF"),
        "a real PDF: {:?}",
        &bytes_a[..8]
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// A fresh engine per job (the hosts build one at startup and reuse it —
/// `provide_image` replaces by url, so reuse is equivalent; the test
/// stays honest by building both sides the same way).
fn engine_cell() -> Arc<Mutex<ExportEngine>> {
    Arc::new(Mutex::new(golden_engine()))
}
