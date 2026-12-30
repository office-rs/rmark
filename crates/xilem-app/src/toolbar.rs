//! Top toolbar: open / mode / theme / copy (host UI policy only — every
//! action goes through the command queue).

use crate::{push, AppState};
use rmark_component::Mode;
use rmark_theme::Theme;
use xilem::masonry::layout::Length;
use xilem::masonry::peniko::Color;
use xilem::style::{Padding, Style};
use xilem::view::{button, flex_row, label, sized_box};
use xilem::WidgetView;

const H_TOOLBAR: f64 = 36.0;
const TOOLBAR_BG: Color = Color::from_rgba8(0xE8, 0xE8, 0xE8, 0xFF);

pub(crate) fn toolbar(app: &AppState) -> impl WidgetView<AppState> + use<> {
    let mode_label = match app.mode {
        Mode::Rendered => "模式: 渲染",
        Mode::Source => "模式: 源码",
    };
    let theme_label = if app.dark { "主题: 暗" } else { "主题: 亮" };
    sized_box(flex_row((
        button(label("打开").text_size(12.0), |app: &mut AppState| {
            crate::do_open(app);
        }),
        button(label(mode_label).text_size(12.0), |app: &mut AppState| {
            let next = match app.mode {
                Mode::Rendered => Mode::Source,
                Mode::Source => Mode::Rendered,
            };
            push(app, move |c| c.set_mode(next));
        }),
        button(label(theme_label).text_size(12.0), |app: &mut AppState| {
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
        button(label("复制").text_size(12.0), |app: &mut AppState| {
            app.commands
                .lock()
                .unwrap()
                .push(rmark_xilem_view::MarkdownCommand::Copy);
        }),
    ))
    .gap(Length::const_px(8.0)))
    .fixed_height(Length::const_px(H_TOOLBAR))
    .padding(Padding::from_vh(Length::ZERO, Length::const_px(10.0)))
    .background_color(TOOLBAR_BG)
}
