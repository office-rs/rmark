//! Outline sidebar: one row per heading; clicking scrolls the widget to
//! that anchor via the command queue.

use crate::{push, AppState};
use rmark_component::OutlineItem;
use xilem::masonry::layout::Length;
use xilem::masonry::peniko::Color;
use xilem::style::{Padding, Style};
use xilem::view::{button, flex_col, label, sized_box};
use xilem::WidgetView;

const SIDEBAR_WIDTH: f64 = 260.0;
const SIDEBAR_BG: Color = Color::from_rgba8(0xF0, 0xF0, 0xF0, 0xFF);

/// One sidebar row. All rows come from this one function so the flex
/// column's element type stays homogeneous (xilem flex needs a single
/// concrete view type).
fn outline_row(text: String, indent: f64, id: Option<String>) -> impl WidgetView<AppState> + use<> {
    sized_box(
        button(label(text).text_size(12.0), move |app: &mut AppState| {
            if let Some(id) = id.clone() {
                push(app, move |c| {
                    c.scroll_to_anchor(&id);
                });
            }
        }),
    )
    .padding(Padding::from_vh(Length::ZERO, Length::const_px(indent)))
}

pub(crate) fn outline_sidebar(app: &AppState) -> impl WidgetView<AppState> + use<> {
    let mut rows = Vec::new();
    if app.outline.is_empty() {
        rows.push(outline_row(
            "大纲（打开文档后显示）".to_string(),
            10.0,
            None,
        ));
    }
    for item in &app.outline {
        let OutlineItem { level, id, text, .. } = item;
        rows.push(outline_row(
            text.clone(),
            10.0 + 16.0 * f64::from(*level),
            Some(id.clone()),
        ));
    }
    sized_box(flex_col(rows))
        .fixed_width(Length::const_px(SIDEBAR_WIDTH))
        .background_color(SIDEBAR_BG)
}
