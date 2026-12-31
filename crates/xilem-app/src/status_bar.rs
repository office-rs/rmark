//! Bottom status bar: abbreviated file path, revision, dirty dot,
//! selection character count, last-save stamp and host status text
//! (autosave / external-change stamps per Plan F task 8, Ruling 6).

use crate::host::file_session::abbreviate;
use crate::AppState;
use rmark_component::Mode;
use xilem::masonry::layout::Length;
use xilem::masonry::peniko::Color;
use xilem::style::{Padding, Style};
use xilem::view::{flex_row, label, sized_box};
use xilem::WidgetView;

const H_STATUS: f64 = 24.0;
const STATUS_BG: Color = Color::from_rgba8(0xE8, 0xE8, 0xE8, 0xFF);

pub(crate) fn status_bar(app: &AppState) -> impl WidgetView<AppState> + use<> {
    let file_label = match &app.file {
        Some(doc) => abbreviate(&doc.path),
        None => "未打开文件".to_string(),
    };
    let dirty = app.revision != app.saved_revision;
    let mode_label = match app.mode {
        Mode::Rendered => "渲染",
        Mode::LivePreview => "实时预览",
        Mode::Source => "源码",
    };
    sized_box(
        flex_row((
            label(format!("文件: {file_label}")).text_size(12.0),
            label(format!("模式: {mode_label}")).text_size(12.0),
            label(if dirty { "• 未保存" } else { "已保存" }).text_size(12.0),
            label(format!("修订: {}", app.revision)).text_size(12.0),
            label(format!("选区: {} 字符", app.selection_len)).text_size(12.0),
            label(
                app.saved_at
                    .as_ref()
                    .map(|stamp| format!("已保存 {stamp}"))
                    .unwrap_or_default(),
            )
            .text_size(12.0),
            label(app.status.clone()).text_size(12.0),
        ))
        .gap(Length::const_px(14.0)),
    )
    .fixed_height(Length::const_px(H_STATUS))
    .padding(Padding::from_vh(Length::ZERO, Length::const_px(10.0)))
    .background_color(STATUS_BG)
}
