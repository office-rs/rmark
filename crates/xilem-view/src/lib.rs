//! The xilem/masonry adapter line (Plan C): events, commands, widget, view.

pub mod commands;
pub mod markdown_view;
pub mod markdown_widget;
pub mod masonry_events;

pub use commands::{
    command_queue, install_callbacks, MarkdownCommand, MarkdownCommandQueue, MarkdownWidgetAction,
    WakeHub,
};
pub use markdown_view::{markdown, markdown_with_config, MarkdownView};
pub use markdown_widget::{MarkdownWidget, PainterTarget};
// The image inbox types live in `rmark-component` (both native lines share
// them); re-exported here so xilem hosts have one import surface.
pub use masonry_events::*;
pub use rmark_component::{ImageInbox, InboxImageLoader};

#[cfg(test)]
#[path = "masonry_events_tests.rs"]
mod masonry_events_tests;

#[cfg(test)]
#[path = "commands_tests.rs"]
mod commands_tests;
