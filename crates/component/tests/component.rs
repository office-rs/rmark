//! MarkdownComponent behavior tests (spec §5.6 semantics, plan Task 16).

#[path = "support/mod.rs"]
mod support;

use rmark_component::{
    FrameNeed, Hit, ImageLoader, ImageState, Key, LinkTarget, MarkdownComponent, MarkdownConfig,
    Modifiers, MouseButton, PointerCursor, RenderTarget, ViewEvent,
};
use rmark_layout::{DocumentLayout, Mode};
use std::ops::Range;
use std::sync::{Arc, Mutex};

// ----- test helpers -----

/// A paint target that always succeeds and counts scenes.
struct RecordingTarget {
    scenes: usize,
}

impl RenderTarget for RecordingTarget {
    fn draw_scene(&mut self, _scene: &imaging::record::Scene) -> bool {
        self.scenes += 1;
        true
    }
}

/// A paint target that always fails (the component keeps needing a frame).
struct FailingTarget;

impl RenderTarget for FailingTarget {
    fn draw_scene(&mut self, _scene: &imaging::record::Scene) -> bool {
        false
    }
}

/// Records every requested url.
struct CountingLoader {
    urls: Arc<Mutex<Vec<String>>>,
}

impl ImageLoader for CountingLoader {
    fn request(&self, url: &str) {
        self.urls.lock().unwrap().push(url.to_string());
    }
}

fn center(rect: rmark_layout::Rect) -> (f32, f32) {
    (rect.x0 + rect.width() / 2.0, rect.y0 + rect.height() / 2.0)
}

fn component(text: &str) -> MarkdownComponent {
    let mut c = MarkdownComponent::new_native(MarkdownConfig::default());
    let engine_fonts = support::golden::golden_fonts();
    // Golden fonts so hits are deterministic (registered as Noto).
    c.register_font_data(engine_fonts.0);
    c.register_font_data(engine_fonts.1);
    c.load_source(text);
    c
}

/// Render once with a recording target.
fn render_once(c: &mut MarkdownComponent) {
    let mut target = RecordingTarget { scenes: 0 };
    c.render(&mut target);
}

fn png_2x2() -> Vec<u8> {
    let image = image::RgbaImage::from_pixel(2, 2, image::Rgba([255u8, 0, 0, 255]));
    let mut cursor = std::io::Cursor::new(Vec::new());
    image
        .write_to(&mut cursor, image::ImageFormat::Png)
        .expect("png encode");
    cursor.into_inner()
}

#[test]
fn load_source_resets_state_and_fires_callbacks() {
    let mut c = MarkdownComponent::new_native(MarkdownConfig::default());
    let changes: Arc<Mutex<Vec<u64>>> = Arc::new(Mutex::new(Vec::new()));
    let sink = changes.clone();
    c.on_change(Box::new(move |source| {
        sink.lock().unwrap().push(source.revision());
    }));
    let outlines: Arc<Mutex<Vec<usize>>> = Arc::new(Mutex::new(Vec::new()));
    let osink = outlines.clone();
    c.on_outline_change(Box::new(move |items| {
        osink.lock().unwrap().push(items.len());
    }));

    c.load_source("# T\n\nbody");
    assert_eq!(c.revision(), 1);
    assert!(!c.is_dirty());
    assert_eq!(c.scroll_position(), (0.0, 0.0));
    assert!(c.selection().is_none());
    assert_eq!(changes.lock().unwrap().last(), Some(&1));
    // One outline item: level 1, id "t".
    let outline = c.outline();
    assert_eq!(outline.len(), 1);
    assert_eq!(outline[0].level, 1);
    assert_eq!(outline[0].id, "t");
    assert_eq!(outlines.lock().unwrap().last(), Some(&1));
}

#[test]
fn needs_frame_transitions() {
    let mut c = component("# T\n\nbody");
    assert_eq!(c.needs_frame(), FrameNeed::Now);
    render_once(&mut c);
    assert_eq!(c.needs_frame(), FrameNeed::None);
    c.set_selection(Some(0..2));
    assert_eq!(c.needs_frame(), FrameNeed::Now);
    render_once(&mut c);
    assert_eq!(c.needs_frame(), FrameNeed::None);
}

#[test]
fn scroll_is_clamped() {
    let mut c = component(&"para\n\n".repeat(200));
    render_once(&mut c);
    c.scroll_to(500.0, 1.0e9);
    let max_y = (c.layout().estimate_total_height() - c.config().viewport_height).max(0.0);
    assert!((c.scroll_position().1 - max_y).abs() < 1.0);
    assert_eq!(c.scroll_position().0, 0.0);
}

#[test]
fn scroll_to_anchor_and_source() {
    // Filler puts B below the fold — a doc shorter than the viewport
    // cannot scroll (the clamp is right).
    let filler = "filler paragraph\n\n".repeat(10);
    let mut c = component(&format!("# A\n\n{filler}# B"));
    render_once(&mut c);
    assert!(c.scroll_to_anchor("b"));
    assert!(c.scroll_position().1 > 0.0);
    assert!(!c.scroll_to_anchor("zzz"));
    // scroll_to_source puts the block's top at the viewport's top edge —
    // for offset 0 that is the first block's y0 (below the top padding).
    c.scroll_to_source(0);
    assert_eq!(c.scroll_position().1, c.layout().blocks[0].rect.y0);
}

#[test]
fn hit_test_reports_links() {
    let mut c = component("[t](http://u) [a](#x)");
    render_once(&mut c);
    let layout: &DocumentLayout = c.layout();
    // The 't' cell center.
    let hit = |needle: char| -> Option<Hit> {
        for block in &layout.blocks {
            if let rmark_layout::BlockContent::Paragraph(p) = &block.content {
                for line in &p.lines {
                    for cell in &line.cells {
                        if p.flat.text[cell.flat.clone()].starts_with(needle) {
                            let rect = c.rect_of(p.flat.source_of(cell.flat.start))?;
                            let (x, y) = center(rect);
                            return c.hit_test(x, y);
                        }
                    }
                }
            }
        }
        None
    };
    let t_hit = hit('t').expect("hit on t");
    assert_eq!(t_hit.link, Some(LinkTarget::Url("http://u".to_string())));
    let a_hit = hit('a').expect("hit on a");
    assert_eq!(a_hit.link, Some(LinkTarget::Anchor("x".to_string())));
}

#[test]
fn drag_selects_and_copies_visible_text() {
    let mut c = component("hi **world** end");
    render_once(&mut c);
    let layout = c.layout();
    // Find the world cell's viewport rect.
    let mut world_rect = None;
    for block in &layout.blocks {
        if let rmark_layout::BlockContent::Paragraph(p) = &block.content {
            for line in &p.lines {
                for cell in &line.cells {
                    let slice = &p.flat.text[cell.flat.clone()];
                    if slice == "w" {
                        world_rect = c.rect_of(p.flat.source_of(cell.flat.start));
                    }
                }
            }
        }
    }
    let rect = world_rect.expect("world rect");
    let (cx, cy) = center(rect);
    let down = ViewEvent::MouseDown {
        button: MouseButton::Left,
        x: cx,
        y: cy,
        modifiers: Modifiers::default(),
        click_count: 1,
    };
    c.handle_event(&down);
    let up = ViewEvent::MouseUp {
        button: MouseButton::Left,
        x: cx,
        y: cy,
        modifiers: Modifiers::default(),
    };
    c.handle_event(&up);
    // Double click on the first 'w' selects the whole visible cluster.
    let down2 = ViewEvent::MouseDown {
        button: MouseButton::Left,
        x: cx,
        y: cy,
        modifiers: Modifiers::default(),
        click_count: 2,
    };
    c.handle_event(&down2);
    let sel = c.selection().expect("double click selects the cluster");
    assert_eq!(&c.source().text()[sel], "world");
    assert_eq!(c.selected_text(), "world");
}

#[test]
fn select_all_copies_blocks_with_blank_lines() {
    let mut c = component("a\n\nb");
    render_once(&mut c);
    c.select_all();
    assert_eq!(c.selected_text(), "a\n\nb");
    assert_eq!(c.selected_source(), Some("a\n\nb"));
}

#[test]
fn ctrl_a_selects_all_and_keys_scroll() {
    let mut c = component(&"para\n\n".repeat(100));
    render_once(&mut c);
    c.handle_event(&ViewEvent::KeyDown {
        key: Key::A,
        modifiers: Modifiers {
            ctrl: true,
            shift: false,
            alt: false,
        },
    });
    assert_eq!(
        c.selection(),
        Some(0..c.source().text().len()),
        "ctrl+a selects all"
    );
    c.handle_event(&ViewEvent::KeyDown {
        key: Key::Down,
        modifiers: Modifiers::default(),
    });
    let after_down = c.scroll_position().1;
    assert!((after_down - 40.0).abs() < 0.01, "Down scrolls 40 px");
    c.handle_event(&ViewEvent::KeyDown {
        key: Key::PageDown,
        modifiers: Modifiers::default(),
    });
    let after_page = c.scroll_position().1;
    assert!(
        after_page >= after_down + 300.0,
        "PageDown scrolls 0.875 × height ≥ 300"
    );
    c.handle_event(&ViewEvent::KeyDown {
        key: Key::Home,
        modifiers: Modifiers::default(),
    });
    assert_eq!(c.scroll_position().1, 0.0);
}

#[test]
fn link_click_dispatches_by_target_kind() {
    let filler = "filler paragraph\n\n".repeat(10);
    let mut c = component(&format!("[a](#b)\n\n## B\n\n{filler}[t](http://u)"));
    render_once(&mut c);
    let clicks: Arc<Mutex<Vec<LinkTarget>>> = Arc::new(Mutex::new(Vec::new()));
    let sink = clicks.clone();
    c.on_link_click(Box::new(move |target| {
        sink.lock().unwrap().push(target);
    }));
    // Click the anchor link a → scrolls, no host callback.
    let layout = c.layout();
    let a_rect = cell_rect(layout, c.config().viewport_width, |slice| slice == "a");
    let (x, y) = center(a_rect.expect("a cell"));
    c.handle_event(&ViewEvent::MouseDown {
        button: MouseButton::Left,
        x,
        y,
        modifiers: Modifiers::default(),
        click_count: 1,
    });
    c.handle_event(&ViewEvent::MouseUp {
        button: MouseButton::Left,
        x,
        y,
        modifiers: Modifiers::default(),
    });
    assert!(c.scroll_position().1 > 0.0, "anchor click scrolls");
    assert!(clicks.lock().unwrap().is_empty(), "anchors stay internal");
    // Click the url link t → the host callback fires, no scroll change.
    c.scroll_to(0.0, 0.0);
    render_once(&mut c);
    let layout = c.layout();
    let t_rect = cell_rect(layout, c.config().viewport_width, |slice| slice == "t");
    let (x, y) = center(t_rect.expect("t cell"));
    c.handle_event(&ViewEvent::MouseDown {
        button: MouseButton::Left,
        x,
        y,
        modifiers: Modifiers::default(),
        click_count: 1,
    });
    c.handle_event(&ViewEvent::MouseUp {
        button: MouseButton::Left,
        x,
        y,
        modifiers: Modifiers::default(),
    });
    assert_eq!(
        clicks.lock().unwrap().as_slice(),
        [LinkTarget::Url("http://u".to_string())]
    );
}

fn cell_rect(
    layout: &DocumentLayout,
    _width: f32,
    matches: impl Fn(&str) -> bool,
) -> Option<rmark_layout::Rect> {
    fn walk(
        content: &rmark_layout::BlockContent,
        matches: &impl Fn(&str) -> bool,
    ) -> Option<rmark_layout::Rect> {
        match content {
            rmark_layout::BlockContent::Paragraph(p) => {
                for line in &p.lines {
                    for cell in &line.cells {
                        if matches(&p.flat.text[cell.flat.clone()]) {
                            return Some(rmark_layout::Rect::new(
                                cell.x,
                                line.rect.y0,
                                cell.x + cell.advance,
                                line.rect.y1,
                            ));
                        }
                    }
                }
                None
            }
            rmark_layout::BlockContent::List(list) => list
                .items
                .iter()
                .find_map(|item| walk(&item.content, matches)),
            rmark_layout::BlockContent::Quote { children, .. } => children
                .iter()
                .find_map(|child| walk(&child.content, matches)),
            rmark_layout::BlockContent::Footnote { children, .. } => children
                .iter()
                .find_map(|child| walk(&child.content, matches)),
            _ => None,
        }
    }
    for block in &layout.blocks {
        if let Some(rect) = walk(&block.content, &matches) {
            return Some(rect);
        }
    }
    None
}

#[test]
#[cfg(not(feature = "editing"))]
fn set_editable_is_refused_without_feature() {
    let mut c = MarkdownComponent::new_native(MarkdownConfig::default());
    assert!(!c.set_editable(true));
    assert!(!c.is_editable());
}

#[test]
fn image_placeholder_then_provided() {
    let urls: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let mut c = component("![a](p.png)");
    c.set_image_loader(Arc::new(CountingLoader { urls: urls.clone() }));
    render_once(&mut c);
    assert_eq!(urls.lock().unwrap().as_slice(), ["p.png"]);
    assert!(c.provide_image("p.png", Ok(png_2x2())));
    render_once(&mut c);
    // The image block laid with the intrinsic 2 px width.
    let layout = c.layout();
    let wide = |layout: &DocumentLayout| -> Option<f32> {
        for block in &layout.blocks {
            if let rmark_layout::BlockContent::Image(img) = &block.content {
                return Some(img.rect.width());
            }
        }
        None
    };
    assert_eq!(wide(layout), Some(2.0), "intrinsic 2 px fits the content");
}

#[test]
fn source_mode_selection_is_raw_source() {
    let mut c = component("hello world");
    c.set_mode(Mode::Source);
    render_once(&mut c);
    c.set_selection(Some(0..5));
    assert_eq!(c.selected_text(), "hello");
    assert_eq!(c.selected_source(), Some("hello"));
}

#[test]
fn render_target_failure_keeps_frame_needed() {
    let mut c = component("hello");
    {
        let mut target = FailingTarget;
        c.render(&mut target);
    }
    assert_eq!(c.needs_frame(), FrameNeed::Now, "a failed present retries");
    render_once(&mut c);
    assert_eq!(c.needs_frame(), FrameNeed::None);
}

#[test]
fn hit_test_finds_links_inside_list_items() {
    let mut c = component("- [x](http://list)");
    render_once(&mut c);
    let layout = c.layout();
    let x_rect = cell_rect(layout, 800.0, |slice| slice == "x");
    let rect = x_rect.expect("x cell inside the list item");
    let (x, y) = center(rect);
    let hit = c.hit_test(x, y).expect("hit inside the list item");
    assert_eq!(
        hit.link,
        Some(LinkTarget::Url("http://list".to_string())),
        "a link inside a list item is clickable"
    );
}

#[test]
fn click_then_move_does_not_drag_select() {
    let mut c = component("[t](http://u) plain");
    render_once(&mut c);
    let rect = cell_rect(c.layout(), 800.0, |slice| slice == "t").expect("t cell");
    let (x, y) = center(rect);
    c.handle_event(&ViewEvent::MouseDown {
        button: MouseButton::Left,
        x,
        y,
        modifiers: Modifiers::default(),
        click_count: 1,
    });
    c.handle_event(&ViewEvent::MouseUp {
        button: MouseButton::Left,
        x,
        y,
        modifiers: Modifiers::default(),
    });
    // Moving away (button up) after a click must not extend a selection.
    c.handle_event(&ViewEvent::MouseMove { x: x + 120.0, y });
    assert_eq!(
        c.selection(),
        None,
        "a link click must not leave a stale drag anchor"
    );
}

// ----- the progressive-idle path must answer geometry queries -----

#[test]
fn idle_progressive_layout_answers_geometry_queries() {
    let para = "para with enough words to wrap across the layout width repeatedly.\n\n";
    let text = format!(
        "# Title\n\n{0}{0}{0}{0}{0}{0}{0}{0}## Sub\n\n{0}{0}{0}{0}{0}{0}{0}{0}tail",
        para
    );
    let mut c = MarkdownComponent::new_native(MarkdownConfig {
        progressive: rmark_component::Progressive::Idle,
        viewport_width: 800.0,
        viewport_height: 600.0,
        ..MarkdownConfig::default()
    });
    let fonts = support::golden::golden_fonts();
    c.register_font_data(fonts.0);
    c.register_font_data(fonts.1);
    c.load_source(&text);

    // Drive the loop like a host: render until nothing is pending.
    let mut target = RecordingTarget { scenes: 0 };
    for _ in 0..200 {
        c.render(&mut target);
        match c.needs_frame() {
            FrameNeed::None => break,
            _ => {}
        }
    }
    assert!(!c.layout().pending, "idle backfill must complete");
    assert!(
        c.layout().blocks.len() >= 5,
        "blocks laid: {}",
        c.layout().blocks.len()
    );

    // Geometry queries must answer on the idle-laid layout.
    let visible = c.visible_source_range();
    assert!(!visible.is_empty(), "visible range must not be empty");
    let rect = c
        .rect_of(visible.start)
        .unwrap_or_else(|| panic!("rect_of({}) must answer", visible.start));
    assert!(rect.width() > 0.0);
    let (x, y) = center(rect);
    let hit = c
        .hit_test(x, y)
        .expect("hit_test at a laid rect must answer");
    assert!(visible.contains(&hit.source_offset) || hit.source_offset >= visible.start);
    // scrollToAnchor must move the scroll on the idle path too.
    assert!(c.scroll_to_anchor("sub"), "anchor must resolve");
    assert!(c.scroll_position().1 > 0.0, "anchor scroll must move");
}

#[test]
fn hit_test_answers_at_scrolled_positions() {
    let text = "# T\n\npara one\n\n```rust\nfn main() {}\n```\n\n## Sub\n\npara two\n\n- item a\n- item b\n\n> quote\n\n| h1 | h2 |\n|---|---|\n| a | b |\n";
    let mut c = component(text);
    render_once(&mut c);
    // Scroll so the code block region is mid-viewport, then hit-test a
    // point over EVERY block via rectOf centers — every hit's offset must
    // map back into the block the rect came from.
    let total = c.layout().total_height;
    let mut y = 40.0;
    while y < total {
        c.scroll_to(0.0, y);
        render_once(&mut c);
        let viewport_h = 600.0;
        let mut vy = 20.0;
        while vy < viewport_h {
            if let Some(hit) = c.hit_test(300.0, vy) {
                let doc_hit = hit.source_offset;
                // The hit's own rect must contain the point in VIEWPORT
                // space (rect_of subtracts scroll).
                if let Some(r) = c.rect_of(doc_hit) {
                    assert!(
                        r.y0 - 1.0 <= vy && vy <= r.y1 + 1.0,
                        "hit offset {} rect {:?} must cover viewport y {} (scroll {})",
                        doc_hit,
                        r,
                        vy,
                        c.scroll_position().1
                    );
                }
            }
            vy += 90.0;
        }
        y += 120.0;
    }
}

#[test]
fn hit_test_after_deep_scroll_hits_the_visible_block() {
    // The web acceptance found: at scroll ≈ 971, hitTest(152, 24) — whose
    // doc-space point (152, 995) sits in the code block — returned the
    // welcome paragraph's offset. Reproduce natively.
    let text = "# rmark 参考文档\n\n欢迎使用 rmark —— Rust + GPU 的 markdown 查看器。这份样例文档覆盖常用语法。\n\n## 文本格式\n\n普通段落带有粗体、斜体、删除线和 inline code。\n\n## 列表\n\n1. 有序列表第一项\n2. 有序列表第二项\n\n## 代码块\n\n```rust\nfn main() {\n    let greeting = \"hi\";\n    println!(\"{greeting}\");\n}\n```\n\n## 脚注\n\n脚注引用[^1]。\n\n[^1]: 脚注定义。\n";
    let mut c = component(text);
    render_once(&mut c);
    let code_offset = {
        // Any offset inside the code block body ("fn main").
        let at = c.source().text().find("fn main").expect("code body") as usize;
        at
    };
    c.scroll_to_source(code_offset);
    render_once(&mut c);
    let scroll = c.scroll_position().1;
    let rect = c.rect_of(code_offset).expect("code rect");
    // The hit point: the code rect's own viewport position.
    let (x, vy) = (rect.x0 + 60.0, rect.y0 + 12.0);
    eprintln!(
        "scroll={scroll} rect={rect:?} hit_point=({x},{vy}) doc_y={}",
        vy + scroll
    );
    eprintln!("layout blocks containing doc_y:");
    let layout = c.layout();
    for b in &layout.blocks {
        if b.rect.y0 <= vy + scroll && vy + scroll <= b.rect.y1 {
            eprintln!("  span={:?} rect={:?}", b.span, b.rect);
        }
    }
    let hit = c.hit_test(x, vy).expect("hit at the code rect must answer");
    assert!(
        c.code_block_source_at(hit.source_offset).is_some(),
        "hit at the code rect (viewport {vy}, scroll {scroll}) must land in the code block, got offset {}",
        hit.source_offset
    );
}
