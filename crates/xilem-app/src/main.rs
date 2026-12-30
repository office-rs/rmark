//! rmark native demo host — pure xilem.
//!
//! The viewer lives in a `MarkdownWidget` (rmark-xilem-view) embedded via
//! the `markdown()` view. This host owns only UI policy: the toolbar, the
//! outline sidebar, the status bar and file dialogs. All component
//! interaction goes through the command queue — toolbar buttons push
//! closures that run against the component at the next view rebuild, and
//! component callbacks arrive as view handlers. There is no winit layer,
//! no shared `Arc<Mutex<…>>` state, and no wake proxy.

// The host is a GUI app: never allocate a console window on Windows, in debug
// builds too, so double-clicking the exe does not spawn a terminal.
#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

use rfd::FileDialog;
use rmark_component::{LinkTarget, MarkdownComponent, MarkdownConfig, Progressive};
use rmark_xilem_view::{markdown_with_config, MarkdownCommand, MarkdownCommandQueue};
use std::path::PathBuf;
use xilem::masonry::peniko::Color;
use xilem::view::{flex_col, flex_row, FlexExt};
use xilem::{EventLoop, WidgetView, WindowOptions, Xilem};

mod host;
mod open_url;
mod outline;
mod preflight;
mod status_bar;
mod toolbar;

/// Combined application state. Plain data — every mutation flows through
/// xilem (button handlers, markdown view handlers), so no locks are
/// needed beyond the shared command queue.
struct AppState {
    /// Host→widget command channel. Toolbar buttons and sidebar rows push
    /// closures; the markdown view drains them into the widget on every
    /// rebuild.
    commands: MarkdownCommandQueue,
    /// Path of the loaded document, if any.
    file: Option<PathBuf>,
    /// Mirror of the loaded text (for the selection character count).
    source: String,
    /// Heading outline mirror (on_outline_change).
    outline: Vec<rmark_component::OutlineItem>,
    /// Source revision mirror (on_change).
    revision: u64,
    /// Selection character count mirror (on_selection_change).
    selection_len: usize,
    /// Mode mirror for the toolbar label (set at open/mode toggle).
    mode: rmark_component::Mode,
    /// Editing toggle mirror (Plan D; on = source mode, text accepted).
    editable: bool,
    /// Formatting under the caret / selection (on_format_change mirror;
    /// drives the toolbar's pressed states — Plan E task 10).
    format: rmark_component::FormatState,
    /// Pending link/image URL entry row (None = row hidden).
    url_prompt: Option<toolbar::UrlPrompt>,
    /// The revision the host last marked saved (dirty = revision != this).
    saved_revision: u64,
    /// Dark theme toggle for the toolbar label.
    dark: bool,
    /// Status line text (layout-complete progress, errors).
    status: String,
    /// Image base directory for the view (the opened file's parent).
    image_base: Option<PathBuf>,
}

/// Built-in starter document so the window is never empty.
const SAMPLE: &str = "# rmark xilem 示例\n\n\
    这是一个 markdown 参考宿主：工具条切换 **编辑 / 只读**（编辑仅在源码模式接受键盘文本）。\n\n\
    ## 列表\n\n- 第一项\n- 第二项\n  - 嵌套项\n- [ ] 任务项\n\n\
    ## 代码\n\n```rust\nfn main() {\n    println!(\"Hello rmark\");\n}\n```\n\n\
    ## 表格\n\n| 名称 | 数值 |\n|---|---|\n| A | 1 |\n| B | 2 |\n\n\
    ## 链接\n\n[外部链接](https://example.com) 与 [跳到代码](#代码)。\n";

fn push(app: &mut AppState, f: impl Fn(&mut MarkdownComponent) + Send + Sync + 'static) {
    app.commands
        .lock()
        .unwrap()
        .push(MarkdownCommand::component(f));
}

fn app_logic(app: &mut AppState) -> impl WidgetView<AppState> + use<> {
    // The markdown widget, with the component callback surface mapped to
    // host state. Any handled callback returns Action(()), rerunning this
    // logic (status bar refresh + command-queue drain).
    let markdown_view = markdown_with_config(
        app.commands.clone(),
        MarkdownConfig {
            // Reference host: the progressive tail keeps the first paint
            // instant on large documents.
            progressive: Progressive::Idle,
            ..MarkdownConfig::default()
        },
    )
    .on_change(|app: &mut AppState, revision| app.revision = revision)
    .on_outline_change(|app: &mut AppState, outline| app.outline = outline)
    .on_selection_change(|app: &mut AppState, sel| {
        app.selection_len = sel
            .map(|range| app.source[range].chars().count())
            .unwrap_or(0);
    })
    .on_format_change(|app: &mut AppState, format| app.format = format)
    .on_link_click(|_app: &mut AppState, target| {
        // Anchors and footnotes scroll inside the component and never
        // surface here; only external urls reach the host.
        if let LinkTarget::Url(url) = target {
            open_url::open_url(&url);
        }
    })
    .on_layout_complete(|app: &mut AppState| app.status = "就绪".to_string())
    .image_base(app.image_base.clone().unwrap_or_default())
    .flex(1.0);

    flex_col((
        toolbar::toolbar(app),
        flex_row((outline::outline_sidebar(app), markdown_view)),
        status_bar::status_bar(app),
    ))
}

/// Open a .md file: dialog → read (BOM stripped) → command queue load +
/// record file/image base.
fn do_open(app: &mut AppState) {
    let Some(path) = FileDialog::new()
        .add_filter("Markdown", &["md", "markdown"])
        .pick_file()
    else {
        return;
    };
    match host::document_io::load_markdown(&path) {
        Ok(text) => {
            let base = host::document_io::image_base_for(&path);
            push(app, {
                let text = text.clone();
                move |c| c.load_source(&text)
            });
            app.file = Some(path);
            app.source = text;
            app.image_base = Some(base);
            app.status = "已打开".to_string();
        }
        Err(e) => {
            app.status = format!("打开失败: {e}");
        }
    }
}

fn main() -> Result<(), xilem::winit::error::EventLoopError> {
    // Startup GPU preflight (appendix D-9): reject WARP/software adapters
    // with a native dialog instead of a vello access violation.
    if let Err(msg) = preflight::preflight_gpu() {
        rfd::MessageDialog::new()
            .set_title("rmark-xilem-app")
            .set_level(rfd::MessageLevel::Error)
            .set_description(&msg)
            .show();
        std::process::exit(1);
    }

    let commands = rmark_xilem_view::command_queue();
    // Load the built-in sample through the queue (drained at the first
    // rebuild).
    commands
        .lock()
        .unwrap()
        .push(MarkdownCommand::component(|c| c.load_source(SAMPLE)));
    let app_state = AppState {
        commands,
        file: None,
        source: SAMPLE.to_string(),
        outline: Vec::new(),
        revision: 0,
        selection_len: 0,
        mode: rmark_component::Mode::Rendered,
        editable: false,
        format: rmark_component::FormatState::default(),
        url_prompt: None,
        saved_revision: 0,
        dark: false,
        status: "启动中".to_string(),
        image_base: None,
    };

    let window_options = WindowOptions::new("rmark");
    Xilem::new_simple(app_state, app_logic, window_options)
        .with_default_base_color(Color::from_rgba8(0xF3, 0xF3, 0xF3, 0xFF))
        .run_in(EventLoop::with_user_event())
}
