//! Top toolbar (Plan E task 10): row 1 is the file/mode chrome, row 2 the
//! formatting buttons shared with the web/gpui hosts (press → transform;
//! pressed state ← `FormatState`), and an on-demand row 3 for link/image
//! URL entry. Every action still goes through the command queue — host UI
//! policy only.

use crate::host::{export_pdf, file_session};
use crate::{push, AppState};
use rmark_component::{ListKindState, Mode, Transform};
use rmark_theme::Theme;
use xilem::masonry::layout::Length;
use xilem::masonry::peniko::Color;
use xilem::style::{Padding, Style};
use xilem::view::{button, flex_col, flex_row, label, sized_box, text_input, FlexExt};
use xilem::WidgetView;

const ROW_H: f64 = 36.0;
const TOOLBAR_BG: Color = Color::from_rgba8(0xE8, 0xE8, 0xE8, 0xFF);
const FG: Color = Color::from_rgba8(0x1F, 0x1F, 0x1F, 0xFF);
const ACCENT: Color = Color::from_rgba8(0x1A, 0x63, 0xD6, 0xFF);
const DISABLED: Color = Color::from_rgba8(0x9A, 0x9A, 0x9A, 0xFF);

/// Which transform the URL entry row feeds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum UrlKind {
    Link,
    Image,
}

/// The on-demand link/image URL entry (row 3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct UrlPrompt {
    pub(crate) kind: UrlKind,
    pub(crate) text: String,
}

/// A formatting button: fixed label, active flag, the transform it
/// dispatches, and whether the transform has a target right now (table
/// ops outside a table). Active/disabled read through the label color —
/// masonry buttons carry no checked style of their own.
fn toolbar_button(
    label_text: &'static str,
    active: bool,
    disabled: bool,
    transform: Transform,
) -> impl WidgetView<AppState> + use<> {
    let color = if disabled {
        DISABLED
    } else if active {
        ACCENT
    } else {
        FG
    };
    button(
        label(label_text).text_size(12.0).color(color),
        move |app: &mut AppState| {
            let t = transform.clone();
            push(app, move |c| {
                c.execute(t.clone());
            });
        },
    )
    .disabled(disabled)
}

/// A plain chrome button (file operations and such).
fn chrome_button<F>(label_text: &'static str, f: F) -> impl WidgetView<AppState> + use<F>
where
    F: Fn(&mut AppState) + Send + Sync + 'static,
{
    button(label(label_text).text_size(12.0), f)
}

/// A mode-selector button: pushes the kernel switch and mirrors it into
/// app state immediately (no mode event flows back — the host owns the
/// mirror, same policy as the editable toggle).
fn mode_button(
    app: &AppState,
    target: Mode,
    label_text: &'static str,
) -> impl WidgetView<AppState> + use<> {
    let color = if app.mode == target { ACCENT } else { FG };
    button(
        label(label_text).text_size(12.0).color(color),
        move |app: &mut AppState| {
            push(app, move |c| c.set_mode(target));
            app.mode = target;
        },
    )
}

/// The link/image buttons: open (or toggle closed) the URL entry row; the
/// transform itself fires on 确定 / Enter once the url is in. The button
/// reads active while its row is open.
fn url_prompt_button(
    label_text: &'static str,
    kind: UrlKind,
    active: bool,
) -> impl WidgetView<AppState> + use<> {
    let color = if active { ACCENT } else { FG };
    button(
        label(label_text).text_size(12.0).color(color),
        move |app: &mut AppState| {
            // Toggle: clicking the open row's own button closes it again.
            app.url_prompt = match &app.url_prompt {
                Some(p) if p.kind == kind => None,
                _ => Some(UrlPrompt {
                    kind,
                    text: String::new(),
                }),
            };
        },
    )
}

pub(crate) fn toolbar(app: &AppState) -> impl WidgetView<AppState> + use<> {
    sized_box(
        flex_col((
            chrome_row(app),
            format_row(app),
            // The URL entry row appears only while a link/image insert is
            // pending (ViewSequence handles Option).
            url_prompt_row(app),
        ))
        .gap(Length::const_px(4.0)),
    )
    .padding(Padding::from_vh(
        Length::const_px(4.0),
        Length::const_px(10.0),
    ))
    .background_color(TOOLBAR_BG)
}

/// Row 1: open / save / save-as / autosave toggle / editable / theme /
/// copy + the three-state mode selector (live preview needs editing →
/// disabled read-only).
fn chrome_row(app: &AppState) -> impl WidgetView<AppState> + use<> {
    let edit_label = if app.editable {
        "编辑: 开"
    } else {
        "编辑: 关"
    };
    let autosave_label = if app.auto_save_on {
        "自动保存:开"
    } else {
        "自动保存:关"
    };
    let theme_label = if app.dark {
        "主题: 暗"
    } else {
        "主题: 亮"
    };
    sized_box(
        flex_row((
            chrome_button("打开", |app: &mut AppState| file_session::do_open(app)),
            chrome_button("保存", |app: &mut AppState| file_session::do_save(app)),
            chrome_button("另存为", |app: &mut AppState| {
                file_session::do_save_as(app)
            }),
            // 导出 PDF (Plan G task 6): disabled while a dialog or export
            // job is in flight; the dialog is async like 打开/另存为.
            button(
                label("导出 PDF")
                    .text_size(12.0)
                    .color(if app.exporting { DISABLED } else { FG }),
                |app: &mut AppState| export_pdf::do_export(app),
            )
            .disabled(app.exporting),
            chrome_button(autosave_label, |app: &mut AppState| {
                // The autosave toggle (Ruling 4, like the web host): the
                // armed mirror recomputes on the next pump.
                app.auto_save_on = !app.auto_save_on;
            }),
            chrome_button(edit_label, |app: &mut AppState| {
                // 编辑/只读 toggle: on switches the kernel to source mode (the
                // mode mirror follows so the selector stays truthful). Live
                // preview is an editing face — read-only falls back to rendered.
                let next = !app.editable;
                let on = next;
                push(app, move |c| {
                    c.set_editable(on);
                });
                app.editable = next;
                if next {
                    app.mode = Mode::Source;
                } else if app.mode == Mode::LivePreview {
                    app.mode = Mode::Rendered;
                    push(app, |c| c.set_mode(Mode::Rendered));
                }
            }),
            chrome_button(theme_label, |app: &mut AppState| {
                let theme = if app.dark {
                    Theme::light()
                } else {
                    Theme::dark()
                };
                let dark = !app.dark;
                push(app, move |c| {
                    let theme = theme.clone();
                    c.set_theme(theme);
                });
                app.dark = dark;
            }),
            chrome_button("复制", |app: &mut AppState| {
                app.commands
                    .lock()
                    .unwrap()
                    .push(rmark_xilem_view::MarkdownCommand::Copy);
            }),
            label("模式:").text_size(12.0),
            mode_button(app, Mode::Rendered, "渲染"),
            // 实时预览 folds the caret's block to source lines while the
            // rest renders — it presumes an editable document.
            button(
                label("实时预览").text_size(12.0).color(if !app.editable {
                    DISABLED
                } else if app.mode == Mode::LivePreview {
                    ACCENT
                } else {
                    FG
                }),
                |app: &mut AppState| {
                    push(app, |c| c.set_mode(Mode::LivePreview));
                    app.mode = Mode::LivePreview;
                },
            )
            .disabled(!app.editable),
            mode_button(app, Mode::Source, "源码"),
        ))
        .gap(Length::const_px(8.0)),
    )
    .fixed_height(Length::const_px(ROW_H))
}

/// Row 2: the formatting buttons (same group as the web/gpui hosts).
/// Activation ← `app.format` (the on_format_change mirror); the table ops
/// enable only inside a table. Masonry flex rows don't wrap, so the
/// twenty buttons nest as three sibling groups.
fn format_row(app: &AppState) -> impl WidgetView<AppState> + use<> {
    let f = &app.format;
    let list = f.list;
    let heading = f.heading;
    let in_table = f.in_table;
    sized_box(
        flex_row((
            flex_row((
                toolbar_button("B", f.bold, false, Transform::Bold),
                toolbar_button("I", f.italic, false, Transform::Italic),
                toolbar_button("S", f.strike, false, Transform::Strike),
                toolbar_button("</>", f.code, false, Transform::Code),
                url_prompt_button("链接", UrlKind::Link, f.link.is_some()),
                toolbar_button("H1", heading == Some(1), false, Transform::Heading(Some(1))),
                toolbar_button("H2", heading == Some(2), false, Transform::Heading(Some(2))),
                toolbar_button("H3", heading == Some(3), false, Transform::Heading(Some(3))),
            ))
            .gap(Length::const_px(4.0)),
            flex_row((
                toolbar_button(
                    "• 列表",
                    list == Some(ListKindState::Bullet),
                    false,
                    Transform::BulletList,
                ),
                toolbar_button(
                    "1. 列表",
                    list == Some(ListKindState::Ordered),
                    false,
                    Transform::OrderedList,
                ),
                toolbar_button(
                    "☑ 任务",
                    list == Some(ListKindState::Task),
                    false,
                    Transform::TaskList,
                ),
                toolbar_button("引用", f.quote, false, Transform::Blockquote),
                toolbar_button(
                    "代码块",
                    f.code_block,
                    false,
                    Transform::CodeBlock { lang: None },
                ),
                toolbar_button("— 分隔线", false, false, Transform::HorizontalRule),
                // Image inserts have no kernel state to mirror; the button
                // highlights while its URL entry row is open instead.
                url_prompt_button(
                    "图片",
                    UrlKind::Image,
                    app.url_prompt
                        .as_ref()
                        .is_some_and(|p| p.kind == UrlKind::Image),
                ),
                toolbar_button(
                    "表格",
                    false,
                    false,
                    Transform::InsertTable { rows: 2, cols: 2 },
                ),
            ))
            .gap(Length::const_px(4.0)),
            flex_row((
                toolbar_button("加行", false, !in_table, Transform::InsertTableRow),
                toolbar_button("加列", false, !in_table, Transform::InsertTableColumn),
                toolbar_button("删行", false, !in_table, Transform::DeleteTableRow),
                toolbar_button("删列", false, !in_table, Transform::DeleteTableColumn),
            ))
            .gap(Length::const_px(4.0)),
        ))
        .gap(Length::const_px(10.0)),
    )
    .fixed_height(Length::const_px(ROW_H))
}

/// Row 3 (on demand): URL entry + 确定/取消. Enter confirms, Esc cancels.
fn url_prompt_row(app: &AppState) -> Option<impl WidgetView<AppState> + use<>> {
    let prompt = app.url_prompt.as_ref()?;
    let kind_label = match prompt.kind {
        UrlKind::Link => "链接 URL:",
        UrlKind::Image => "图片 URL:",
    };
    let kind = prompt.kind;
    let confirm_text = prompt.text.trim().to_string();
    let enter_text = confirm_text.clone();
    Some(
        sized_box(
            flex_row((
                label(kind_label).text_size(12.0),
                text_input(prompt.text.clone(), |app: &mut AppState, text: String| {
                    if let Some(p) = app.url_prompt.as_mut() {
                        p.text = text;
                    }
                })
                .placeholder("https://")
                .text_size(12.0)
                .on_enter(move |app: &mut AppState, _: String| {
                    confirm_url(app, kind, enter_text.clone());
                })
                .on_cancel(|app: &mut AppState, _: String| {
                    app.url_prompt = None;
                })
                .flex(1.0),
                chrome_button("确定", move |app: &mut AppState| {
                    confirm_url(app, kind, confirm_text.clone());
                }),
                chrome_button("取消", |app: &mut AppState| {
                    app.url_prompt = None;
                }),
            ))
            .gap(Length::const_px(8.0)),
        )
        .fixed_height(Length::const_px(ROW_H)),
    )
}

/// Fire the pending link/image transform and close the row. Empty input
/// stays a no-op (the row stays open so the user can type or cancel).
fn confirm_url(app: &mut AppState, kind: UrlKind, url: String) {
    if url.is_empty() {
        return;
    }
    let transform = match kind {
        UrlKind::Link => Transform::Link { url, title: None },
        UrlKind::Image => Transform::Image {
            url,
            alt: String::new(),
        },
    };
    push(app, move |c| {
        c.execute(transform.clone());
    });
    app.url_prompt = None;
}
