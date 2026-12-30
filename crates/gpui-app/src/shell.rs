//! The reference gpui host shell: toolbar, outline sidebar, status bar
//! around a `MarkdownGpuiView` entity. All component interaction goes
//! through the entity (via [`GpuiMarkdownHandle`]) — no command queue
//! (appendix D-7).

use gpui::{div, prelude::*, px, App, Context, Entity, Window};
use gpui_kit::component::button::Button;
use rmark_component::{LinkTarget, MarkdownConfig, Mode, OutlineItem, Progressive};
use rmark_gpui_view::{GpuiMarkdownHandle, MarkdownGpuiEvent, MarkdownGpuiView};
use rmark_theme::Theme;

use crate::open_url::open_url;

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
    file_name: Option<String>,
    /// Mirror of the loaded text (selection character count).
    source: String,
    revision: u64,
    selection_len: usize,
    /// Mode mirror for the toolbar toggle (no mode event from the kernel).
    mode: Mode,
    /// Editing toggle mirror (Plan D).
    editable: bool,
    /// The revision the host last marked saved (dirty = revision != this).
    saved_revision: u64,
    dark: bool,
    status: String,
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

        Shell {
            editor,
            handle,
            outline: Vec::new(),
            file_name: None,
            source: SAMPLE.to_string(),
            revision: 0,
            selection_len: 0,
            mode: Mode::Rendered,
            editable: false,
            saved_revision: 0,
            dark: false,
            status: "启动中".to_string(),
        }
    }

    fn on_editor_event(&mut self, event: &MarkdownGpuiEvent, cx: &mut Context<Self>) {
        match event {
            MarkdownGpuiEvent::Changed(revision) => self.revision = *revision,
            MarkdownGpuiEvent::CaretChanged(_) => { /* the caret dot is not host chrome yet */ }
            MarkdownGpuiEvent::OutlineChanged(outline) => self.outline = outline.clone(),
            MarkdownGpuiEvent::SelectionChanged(sel) => {
                self.selection_len = sel
                    .clone()
                    .map(|range| self.source[range].chars().count())
                    .unwrap_or(0);
            }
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

    fn do_open(&mut self, cx: &mut Context<Self>) {
        let handle = self.handle.clone();
        let shell = cx.entity();
        crate::open_file::open_markdown(cx, move |text, path, cx| {
            let base = path
                .parent()
                .map(std::path::Path::to_path_buf)
                .unwrap_or_default();
            handle.load_source(&text, cx);
            handle.set_image_base(base, cx);
            shell.update(cx, |shell, cx| {
                shell.file_name = path.file_name().map(|n| n.to_string_lossy().to_string());
                shell.source = text;
                shell.status = "已打开".to_string();
                cx.notify();
            });
        });
    }

    fn toolbar(&self, cx: &Context<Self>) -> gpui::AnyElement {
        let shell = cx.entity();
        let open_click = {
            let shell = shell.clone();
            move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut App| {
                shell.update(cx, |shell, cx| shell.do_open(cx));
            }
        };
        let mode_click = {
            let shell = shell.clone();
            let handle = self.handle.clone();
            move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut App| {
                let next = match shell.read(cx).mode {
                    Mode::Rendered => Mode::Source,
                    Mode::Source => Mode::Rendered,
                };
                handle.set_mode(next, cx);
                shell.update(cx, |shell, _| shell.mode = next);
            }
        };
        let edit_click = {
            let shell = shell.clone();
            let handle = self.handle.clone();
            move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut App| {
                let next = !shell.read(cx).editable;
                handle.set_editable(next, cx);
                shell.update(cx, |shell, _| {
                    shell.editable = next;
                    if next {
                        // set_editable(true) switches the kernel to source.
                        shell.mode = Mode::Source;
                    }
                });
            }
        };
        let save_click = {
            let shell = shell.clone();
            let handle = self.handle.clone();
            move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut App| {
                // Ctrl+S's stand-in (real persistence is Plan F).
                let rev = shell.read(cx).revision;
                handle.mark_saved(cx);
                shell.update(cx, |shell, _| shell.saved_revision = rev);
            }
        };
        let theme_click = {
            let shell = shell.clone();
            let handle = self.handle.clone();
            move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut App| {
                let dark = !shell.read(cx).dark;
                handle.set_theme(if dark { Theme::dark() } else { Theme::light() }, cx);
                shell.update(cx, |shell, _| shell.dark = dark);
            }
        };
        let copy_click = {
            let handle = self.handle.clone();
            move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut App| {
                handle.copy(cx);
            }
        };
        let mode_label = match self.mode {
            Mode::Rendered => "模式: 渲染",
            Mode::Source => "模式: 源码",
        };
        let edit_label = if self.editable {
            "编辑: 开"
        } else {
            "编辑: 关"
        };
        div()
            .flex()
            .flex_row()
            .gap_2()
            .px_2()
            .h(px(36.0))
            .items_center()
            .bg(gpui::rgb(0xE8E8E8))
            .child(
                Button::new("btn-open")
                    .label("打开")
                    .compact()
                    .on_click(open_click),
            )
            .child(
                Button::new("btn-mode")
                    .label(mode_label)
                    .compact()
                    .on_click(mode_click),
            )
            .child(
                Button::new("btn-edit")
                    .label(edit_label)
                    .compact()
                    .on_click(edit_click),
            )
            .child(
                Button::new("btn-save")
                    .label("标记已保存")
                    .compact()
                    .on_click(save_click),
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
            .into_any_element()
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
                    .on_click(move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut App| {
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

    fn status_bar(&self) -> gpui::AnyElement {
        let file_label = self
            .file_name
            .clone()
            .unwrap_or_else(|| "未打开文件".to_string());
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
            .child(if self.revision != self.saved_revision {
                "• 未保存"
            } else {
                "已保存"
            })
            .child(format!("修订: {}", self.revision))
            .child(format!("选区: {} 字符", self.selection_len))
            .child(self.status.clone())
            .into_any_element()
    }
}

impl gpui::Render for Shell {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl gpui::IntoElement {
        let toolbar = self.toolbar(cx);
        let sidebar = self.outline_sidebar(cx);
        let status = self.status_bar();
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
