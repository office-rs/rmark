//! The reference gpui host shell: toolbar, outline sidebar, status bar
//! around a `MarkdownGpuiView` entity. All component interaction goes
//! through the entity (via [`GpuiMarkdownHandle`]) — no command queue
//! (appendix D-7). The toolbar carries the formatting buttons shared with
//! the web/xilem hosts (press → transform; pressed state ← FormatState,
//! Plan E task 10) plus an on-demand link/image URL entry row. The file
//! session (Plan F task 8): open/save/save-as over `rmark_file::FileDoc`,
//! the debounced autosave, the watcher with save suppression and the
//! external-change flow (`reload_merge` outcomes; three-way dialog).

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gpui::{div, prelude::*, px, App, ClickEvent, Context, Entity, Focusable, Window};
use gpui_kit::base::{Disableable, Selectable};
use gpui_kit::component::button::Button;
use gpui_kit::component::input::{Input, InputState};
use rmark_component::{
    FormatState, LinkTarget, ListKindState, MarkdownConfig, Mode, OutlineItem, Progressive,
    Transform,
};
use rmark_file::{AutoSave, FileDoc, Watcher};
use rmark_gpui_view::{GpuiMarkdownHandle, MarkdownGpuiEvent, MarkdownGpuiView};
use rmark_theme::Theme;

use crate::open_file::{abbreviate, epoch_ms, AUTOSAVE_DEBOUNCE_MS, HEARTBEAT_PERIOD_MS};
use crate::open_url::open_url;

mod file_session;

/// Which transform the URL entry row feeds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum UrlKind {
    Link,
    Image,
}

/// Built-in starter document so the window is never empty (mirrors the
/// xilem host's sample).
const SAMPLE: &str = "# rmark gpui 示例\n\n\
    这是一个 markdown 参考宿主（gpui 线）：工具条切换 **编辑 / 只读**。\n\n\
    ## 列表\n\n- 第一项\n- 第二项\n  - 嵌套项\n\n\
    ## 代码\n\n```rust\nfn main() {\n    println!(\"Hello rmark\");\n}\n```\n\n\
    ## 表格\n\n| 名称 | 数值 |\n|---|---|\n| A | 1 |\n| B | 2 |\n\n\
    ## 链接\n\n[外部链接](https://example.com) 与 [跳到代码](#代码)。\n";

pub(crate) struct Shell {
    editor: Entity<MarkdownGpuiView>,
    handle: GpuiMarkdownHandle,
    outline: Vec<OutlineItem>,
    /// The file session: path, BOM flag, dominant EOL, loaded text
    /// (appendix G-1). None = untitled scratch (the sample).
    file_doc: Option<FileDoc>,
    /// Path mirror for the status bar (kept equal to `file_doc.path`).
    file_path: Option<PathBuf>,
    /// Autosave policy (800 ms debounce; timestamps are epoch ms).
    autosave: AutoSave,
    /// Toolbar toggle: autosave armed at all (Ruling 4).
    auto_save_on: bool,
    /// Watch on the session file; replaced on every open / save-as.
    watcher: Option<Watcher>,
    /// Watcher fires, coalesced (the watcher thread sets it; the
    /// channel-draining foreground task consumes it).
    external_pending: Arc<AtomicBool>,
    /// The bytes this host last wrote: a surviving watcher trigger with
    /// identical content is our own echo, not an external edit (Ruling 3).
    last_written: Option<String>,
    /// The merge BASIS the host believes the component's snapshot holds
    /// (fix round 5): tracked at open/save/merge/reload; a snapshot that
    /// differs at merge time has drifted and forces the dialog.
    expected_snapshot: Option<String>,
    /// `HH:MM` of the last save, for the status bar stamp.
    saved_at: Option<String>,
    /// Mirror of the loaded text (selection character count).
    source: String,
    revision: u64,
    selection_len: usize,
    /// Mode mirror for the toolbar selector (no mode event from the kernel).
    mode: Mode,
    /// Editing toggle mirror (Plan D).
    editable: bool,
    /// Formatting under the caret / selection (FormatChanged mirror; drives
    /// the toolbar's pressed states — Plan E task 10).
    format: FormatState,
    /// Pending link/image URL entry row (None = row hidden).
    url_prompt: Option<UrlKind>,
    /// The row's single-line text input state (kept alive across opens).
    url_input: Entity<InputState>,
    dark: bool,
    status: String,
    /// The host-owned PDF export engine (Plan G task 6: fonts registered
    /// once at startup; the job locks it on its own thread) and the
    /// export-in-flight mirror for the toolbar button.
    export_engine: Arc<Mutex<rmark_export::ExportEngine>>,
    pending_export: bool,
    /// Image base mirror for the export's url resolution (appendix D-6).
    image_base: Option<PathBuf>,
}

impl Shell {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let editor = cx.new(|cx| {
            MarkdownGpuiView::new(
                MarkdownConfig {
                    // Reference host: the progressive tail keeps the first
                    // paint instant on large documents.
                    progressive: Progressive::Idle,
                    ..MarkdownConfig::default()
                },
                cx,
            )
        });
        cx.subscribe(&editor, |this, _emitter, event: &MarkdownGpuiEvent, cx| {
            this.on_editor_event(event, cx);
        })
        .detach();
        cx.observe(&editor, |_, _, cx| cx.notify()).detach();

        let handle = GpuiMarkdownHandle::new(editor.clone());
        handle.load_source(SAMPLE, cx);
        let focus = editor.read(cx).focus_handle.clone();
        window.focus(&focus, cx);

        // The URL entry row's single-line input (Plan E task 10); created
        // once, cleared on confirm/cancel.
        let url_input = cx.new(|cx| InputState::new(window, cx));

        // The autosave heartbeat (Ruling 5): a foreground task polling
        // every 500 ms — no proxy needed on the gpui line. The tick is a
        // cheap no-op unless an autosave could actually fire.
        cx.spawn(async move |shell, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(HEARTBEAT_PERIOD_MS))
                    .await;
                if shell
                    .update(cx, |shell, cx| shell.autosave_tick(cx))
                    .is_err()
                {
                    break; // the shell (and the app) is gone
                }
            }
        })
        .detach();

        Shell {
            editor,
            handle,
            outline: Vec::new(),
            file_doc: None,
            file_path: None,
            autosave: AutoSave::new(AUTOSAVE_DEBOUNCE_MS),
            auto_save_on: false,
            watcher: None,
            external_pending: Arc::new(AtomicBool::new(false)),
            last_written: None,
            // The startup sample's load is the initial merge basis.
            expected_snapshot: Some(SAMPLE.to_string()),
            saved_at: None,
            source: SAMPLE.to_string(),
            revision: 0,
            selection_len: 0,
            mode: Mode::Rendered,
            editable: false,
            format: FormatState::default(),
            url_prompt: None,
            url_input,
            dark: false,
            status: "启动中".to_string(),
            export_engine: Arc::new(Mutex::new(crate::export_pdf::make_engine())),
            pending_export: false,
            image_base: None,
        }
    }

    fn on_editor_event(&mut self, event: &MarkdownGpuiEvent, cx: &mut Context<Self>) {
        match event {
            MarkdownGpuiEvent::Changed(revision) => {
                self.revision = *revision;
                // Edit vs load: the kernel's dirty flag tells them apart —
                // a load closes its own save point, so it never arms the
                // autosave (Ruling 3: notify only on edit-originated
                // changes; AutoSave itself swallows the revision-0 load).
                if self.editor.read(cx).component.is_dirty() {
                    self.autosave.notify(*revision, epoch_ms());
                }
            }
            MarkdownGpuiEvent::CaretChanged(_) => { /* the caret dot is not host chrome yet */ }
            MarkdownGpuiEvent::OutlineChanged(outline) => self.outline = outline.clone(),
            MarkdownGpuiEvent::SelectionChanged(sel) => {
                // The mirror holds open-time text; a stale range can be
                // out of bounds or straddle a multi-byte char (the same
                // live-acceptance crash class as the xilem host) — refuse
                // any range that no longer slices the mirror.
                self.selection_len = sel
                    .clone()
                    .filter(|range| {
                        range.end <= self.source.len()
                            && self.source.is_char_boundary(range.start)
                            && self.source.is_char_boundary(range.end)
                    })
                    .map(|range| self.source[range].chars().count())
                    .unwrap_or(0);
            }
            // The formatting under the caret / selection changed (Plan E
            // task 9): mirror it so the toolbar's pressed states follow.
            MarkdownGpuiEvent::FormatChanged(state) => self.format = state.clone(),
            MarkdownGpuiEvent::LinkClick(target) => {
                // Anchors and footnotes scroll inside the component; only
                // external urls reach the host.
                if let LinkTarget::Url(url) = target {
                    open_url(url);
                }
            }
            MarkdownGpuiEvent::ImageStateChanged { .. } => {}
            MarkdownGpuiEvent::LayoutComplete => self.status = "就绪".to_string(),
            MarkdownGpuiEvent::PointerCursorChanged(_) => {}
        }
        cx.notify();
    }

    /// One formatting button: press → handle transform; pressed styling ←
    /// the FormatState mirror; table ops disable outside a table.
    fn format_button(
        handle: &GpuiMarkdownHandle,
        id: &'static str,
        label: &'static str,
        active: bool,
        disabled: bool,
        transform: Transform,
    ) -> Button {
        let handle = handle.clone();
        Button::new(id)
            .label(label)
            .compact()
            .selected(active)
            .disabled(disabled)
            .on_click(move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                handle.transform(transform.clone(), cx);
            })
    }

    /// The link/image button: opens (or toggles closed) the URL entry row
    /// and focuses its input; the transform fires on 确定.
    fn url_prompt_button(
        shell: &Entity<Self>,
        input: &Entity<InputState>,
        id: &'static str,
        label: &'static str,
        kind: UrlKind,
        active: bool,
    ) -> Button {
        let shell = shell.clone();
        let input = input.clone();
        Button::new(id)
            .label(label)
            .compact()
            .selected(active)
            .on_click(move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                shell.update(cx, |shell, _| {
                    // Toggle: clicking the open row's own button closes it.
                    shell.url_prompt = if shell.url_prompt == Some(kind) {
                        None
                    } else {
                        Some(kind)
                    };
                });
                // Focus the entry only when the row just opened.
                if shell.read(cx).url_prompt == Some(kind) {
                    let fh = input.read(cx).focus_handle(cx);
                    window.focus(&fh, cx);
                }
            })
    }

    /// A mode-selector button: pushes the kernel switch and mirrors it
    /// into shell state immediately (no mode event flows back — the host
    /// owns the mirror, same policy as the editable toggle).
    fn mode_button(
        shell: &Entity<Self>,
        handle: &GpuiMarkdownHandle,
        id: &'static str,
        label: &'static str,
        target: Mode,
        active: bool,
        disabled: bool,
    ) -> Button {
        let shell = shell.clone();
        let handle = handle.clone();
        Button::new(id)
            .label(label)
            .compact()
            .selected(active)
            .disabled(disabled)
            .on_click(move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                handle.set_mode(target, cx);
                shell.update(cx, |shell, _| shell.mode = target);
            })
    }

    fn toolbar(&self, cx: &Context<Self>) -> gpui::AnyElement {
        let shell = cx.entity();
        let handle = self.handle.clone();
        let open_click = {
            let shell = shell.clone();
            move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                shell.update(cx, |shell, cx| shell.do_open(cx));
            }
        };
        let edit_click = {
            let shell = shell.clone();
            let handle = handle.clone();
            move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                let next = !shell.read(cx).editable;
                let live = shell.read(cx).mode == Mode::LivePreview;
                handle.set_editable(next, cx);
                // Live preview is an editing face — read-only falls back
                // to rendered (the kernel keeps the mode otherwise).
                if !next && live {
                    handle.set_mode(Mode::Rendered, cx);
                }
                shell.update(cx, |shell, _| {
                    shell.editable = next;
                    if next {
                        // set_editable(true) switches the kernel to source.
                        shell.mode = Mode::Source;
                    } else if live {
                        shell.mode = Mode::Rendered;
                    }
                });
            }
        };
        let save_click = {
            let shell = shell.clone();
            move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                shell.update(cx, |shell, cx| shell.do_save(cx));
            }
        };
        let save_as_click = {
            let shell = shell.clone();
            move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                shell.update(cx, |shell, cx| shell.do_save_as(cx));
            }
        };
        let autosave_click = {
            let shell = shell.clone();
            move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                // The autosave toggle (Ruling 4, like the web host); the
                // heartbeat's next tick picks the new value up.
                shell.update(cx, |shell, cx| {
                    shell.auto_save_on = !shell.auto_save_on;
                    cx.notify();
                });
            }
        };
        let theme_click = {
            let shell = shell.clone();
            let handle = handle.clone();
            move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                let dark = !shell.read(cx).dark;
                handle.set_theme(if dark { Theme::dark() } else { Theme::light() }, cx);
                shell.update(cx, |shell, _| shell.dark = dark);
            }
        };
        let copy_click = {
            let handle = handle.clone();
            move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                handle.copy(cx);
            }
        };
        div()
            .flex()
            .flex_col()
            .gap_1()
            .px_2()
            .py_1()
            .bg(gpui::rgb(0xE8E8E8))
            .child(
                // Row 1: chrome + the three-state mode selector (live
                // preview needs editing → disabled read-only).
                div()
                    .flex()
                    .flex_row()
                    .gap_2()
                    .items_center()
                    .h(px(28.0))
                    .child(
                        Button::new("btn-open")
                            .label("打开")
                            .compact()
                            .on_click(open_click),
                    )
                    .child(
                        Button::new("btn-edit")
                            .label(if self.editable {
                                "编辑: 开"
                            } else {
                                "编辑: 关"
                            })
                            .compact()
                            .on_click(edit_click),
                    )
                    .child(
                        Button::new("btn-save")
                            .label("保存")
                            .compact()
                            .on_click(save_click),
                    )
                    .child(
                        Button::new("btn-save-as")
                            .label("另存为")
                            .compact()
                            .on_click(save_as_click),
                    )
                    .child(Self::export_button(&shell, self.pending_export))
                    .child(
                        Button::new("btn-autosave")
                            .label(if self.auto_save_on {
                                "自动保存:开"
                            } else {
                                "自动保存:关"
                            })
                            .compact()
                            .on_click(autosave_click),
                    )
                    .child(
                        Button::new("btn-theme")
                            .label("主题")
                            .compact()
                            .on_click(theme_click),
                    )
                    .child(
                        Button::new("btn-copy")
                            .label("复制")
                            .compact()
                            .on_click(copy_click),
                    )
                    .child(div().text_size(px(12.0)).child("模式:"))
                    .child(Self::mode_button(
                        &shell,
                        &handle,
                        "btn-mode-rendered",
                        "渲染",
                        Mode::Rendered,
                        self.mode == Mode::Rendered,
                        false,
                    ))
                    .child(Self::mode_button(
                        &shell,
                        &handle,
                        "btn-mode-live",
                        "实时预览",
                        Mode::LivePreview,
                        self.mode == Mode::LivePreview,
                        !self.editable,
                    ))
                    .child(Self::mode_button(
                        &shell,
                        &handle,
                        "btn-mode-source",
                        "源码",
                        Mode::Source,
                        self.mode == Mode::Source,
                        false,
                    )),
            )
            .child(
                // Row 2: the formatting buttons (same group as the
                // web/xilem hosts), wrapping when narrow.
                div()
                    .id("format-row")
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap_1()
                    .items_center()
                    .children(self.format_buttons(&shell)),
            )
            .children(self.url_prompt_row(cx))
            .into_any_element()
    }

    /// The row-2 buttons: activation ← the FormatState mirror (Plan E
    /// task 10); link/image open the URL entry row instead of dispatching.
    fn format_buttons(&self, shell: &Entity<Self>) -> Vec<Button> {
        let handle = &self.handle;
        let input = &self.url_input;
        let f = &self.format;
        let list = f.list;
        let heading = f.heading;
        let in_table = f.in_table;
        vec![
            Self::format_button(handle, "b-bold", "B", f.bold, false, Transform::Bold),
            Self::format_button(handle, "b-italic", "I", f.italic, false, Transform::Italic),
            Self::format_button(handle, "b-strike", "S", f.strike, false, Transform::Strike),
            Self::format_button(handle, "b-code", "</>", f.code, false, Transform::Code),
            Self::url_prompt_button(
                shell,
                input,
                "b-link",
                "链接",
                UrlKind::Link,
                f.link.is_some(),
            ),
            Self::format_button(
                handle,
                "b-h1",
                "H1",
                heading == Some(1),
                false,
                Transform::Heading(Some(1)),
            ),
            Self::format_button(
                handle,
                "b-h2",
                "H2",
                heading == Some(2),
                false,
                Transform::Heading(Some(2)),
            ),
            Self::format_button(
                handle,
                "b-h3",
                "H3",
                heading == Some(3),
                false,
                Transform::Heading(Some(3)),
            ),
            Self::format_button(
                handle,
                "b-ul",
                "• 列表",
                list == Some(ListKindState::Bullet),
                false,
                Transform::BulletList,
            ),
            Self::format_button(
                handle,
                "b-ol",
                "1. 列表",
                list == Some(ListKindState::Ordered),
                false,
                Transform::OrderedList,
            ),
            Self::format_button(
                handle,
                "b-task",
                "☑ 任务",
                list == Some(ListKindState::Task),
                false,
                Transform::TaskList,
            ),
            Self::format_button(
                handle,
                "b-quote",
                "引用",
                f.quote,
                false,
                Transform::Blockquote,
            ),
            Self::format_button(
                handle,
                "b-code-block",
                "代码块",
                f.code_block,
                false,
                Transform::CodeBlock { lang: None },
            ),
            Self::format_button(
                handle,
                "b-hr",
                "— 分隔线",
                false,
                false,
                Transform::HorizontalRule,
            ),
            Self::url_prompt_button(shell, input, "b-image", "图片", UrlKind::Image, false),
            Self::format_button(
                handle,
                "b-table",
                "表格",
                false,
                false,
                Transform::InsertTable { rows: 2, cols: 2 },
            ),
            Self::format_button(
                handle,
                "b-row-plus",
                "加行",
                false,
                !in_table,
                Transform::InsertTableRow,
            ),
            Self::format_button(
                handle,
                "b-col-plus",
                "加列",
                false,
                !in_table,
                Transform::InsertTableColumn,
            ),
            Self::format_button(
                handle,
                "b-row-minus",
                "删行",
                false,
                !in_table,
                Transform::DeleteTableRow,
            ),
            Self::format_button(
                handle,
                "b-col-minus",
                "删列",
                false,
                !in_table,
                Transform::DeleteTableColumn,
            ),
        ]
    }

    /// Row 3 (on demand): URL entry + 确定/取消.
    fn url_prompt_row(&self, cx: &Context<Self>) -> Option<gpui::AnyElement> {
        let kind = self.url_prompt?;
        let shell = cx.entity();
        let handle = self.handle.clone();
        let input = self.url_input.clone();
        let kind_label = match kind {
            UrlKind::Link => "链接 URL:",
            UrlKind::Image => "图片 URL:",
        };
        let confirm = {
            let shell = shell.clone();
            let handle = handle.clone();
            let input = input.clone();
            move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                let url = input.read(cx).value().trim().to_string();
                if !url.is_empty() {
                    match kind {
                        UrlKind::Link => {
                            handle.link(&url, None, cx);
                        }
                        UrlKind::Image => {
                            handle.image(&url, "", cx);
                        }
                    }
                    shell.update(cx, |shell, _| shell.url_prompt = None);
                    input.update(cx, |input, cx| input.set_value("", window, cx));
                }
            }
        };
        let cancel = {
            let shell = shell.clone();
            let input = input.clone();
            move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                shell.update(cx, |shell, _| shell.url_prompt = None);
                input.update(cx, |input, cx| input.set_value("", window, cx));
            }
        };
        Some(
            div()
                .flex()
                .flex_row()
                .gap_2()
                .items_center()
                .h(px(32.0))
                .child(div().text_size(px(12.0)).child(kind_label))
                .child(Input::new(&input).h(px(26.0)).text_size(px(12.0)).flex_1())
                .child(
                    Button::new("btn-url-ok")
                        .label("确定")
                        .compact()
                        .on_click(confirm),
                )
                .child(
                    Button::new("btn-url-cancel")
                        .label("取消")
                        .compact()
                        .on_click(cancel),
                )
                .into_any_element(),
        )
    }

    fn outline_sidebar(&self, _cx: &Context<Self>) -> gpui::AnyElement {
        let handle = self.handle.clone();
        let mut rows: Vec<gpui::AnyElement> = Vec::new();
        if self.outline.is_empty() {
            rows.push(
                div()
                    .px_2()
                    .py_1()
                    .text_size(px(12.0))
                    .text_color(gpui::rgb(0x666666))
                    .child("大纲（打开文档后显示）")
                    .into_any_element(),
            );
        }
        for item in &self.outline {
            let OutlineItem {
                level, id, text, ..
            } = item;
            let handle = handle.clone();
            let indent = px(10.0 + 16.0 * f32::from(*level));
            let id = id.clone();
            rows.push(
                div()
                    .id(gpui::ElementId::from(format!("ol-{}", item.source_offset)))
                    .pl(indent)
                    .px_2()
                    .py_0p5()
                    .text_size(px(12.0))
                    .cursor_pointer()
                    .hover(|s| s.bg(gpui::rgb(0xE4E4E4)))
                    .on_click(move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                        handle.scroll_to_anchor(&id, cx);
                    })
                    .child(text.clone())
                    .into_any_element(),
            );
        }
        div()
            .id("outline")
            .flex()
            .flex_col()
            .w(px(260.0))
            .bg(gpui::rgb(0xF0F0F0))
            .py_1()
            .overflow_y_scroll()
            .children(rows)
            .into_any_element()
    }

    fn status_bar(&self, cx: &Context<Self>) -> gpui::AnyElement {
        let file_label = self
            .file_path
            .as_ref()
            .map(|path| abbreviate(path))
            .unwrap_or_else(|| "未打开文件".to_string());
        let mode_label = match self.mode {
            Mode::Rendered => "渲染",
            Mode::LivePreview => "实时预览",
            Mode::Source => "源码",
        };
        // The kernel's own dirty flag, not a host mirror (the component
        // is public by contract — reads go straight through the entity).
        let dirty = self.editor.read(cx).component.is_dirty();
        div()
            .flex()
            .flex_row()
            .gap_4()
            .px_2()
            .h(px(24.0))
            .items_center()
            .text_size(px(12.0))
            .bg(gpui::rgb(0xE8E8E8))
            .child(format!("文件: {file_label}"))
            .child(format!("模式: {mode_label}"))
            .child(if dirty { "• 未保存" } else { "已保存" })
            .child(format!("修订: {}", self.revision))
            .child(format!("选区: {} 字符", self.selection_len))
            .child(
                self.saved_at
                    .as_ref()
                    .map(|stamp| format!("已保存 {stamp}"))
                    .unwrap_or_default(),
            )
            .child(self.status.clone())
            .into_any_element()
    }
}

impl gpui::Render for Shell {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl gpui::IntoElement {
        let toolbar = self.toolbar(cx);
        let sidebar = self.outline_sidebar(cx);
        let status = self.status_bar(cx);
        div()
            .flex()
            .flex_col()
            .size_full()
            .text_color(gpui::black())
            .child(toolbar)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_1()
                    .overflow_hidden()
                    .child(sidebar)
                    .child(div().flex_1().overflow_hidden().child(self.editor.clone())),
            )
            .child(status)
    }
}
