//! rmark gpui demo host (spec §5.13, Plan C).
//!
//! The viewer lives in a `MarkdownGpuiView` entity; the shell subscribes
//! to its events and drives it through `GpuiMarkdownHandle`. gpui owns
//! the GPU failure path — no preflight (appendix D-9).

// The host is a GUI app: never allocate a console window on Windows, in
// debug builds too, so double-clicking the exe does not spawn a terminal.
#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

use gpui::{prelude::*, px, size, Bounds, WindowBounds, WindowOptions};
use gpui_kit::platform::application;

mod export_pdf;
mod open_file;
mod open_url;
mod shell;

fn main() {
    application()
        .with_assets(gpui_kit_assets::AllAssets)
        .run(|cx| {
            gpui_kit::init(cx);
            let bounds = Bounds::centered(None, size(px(1000.), px(760.)), cx);
            let _window = cx
                .open_window(
                    WindowOptions {
                        window_bounds: Some(WindowBounds::Windowed(bounds)),
                        ..Default::default()
                    },
                    |window, cx| cx.new(|cx| shell::Shell::new(window, cx)),
                )
                .unwrap();
            // The shell focuses its editor in `Shell::new`.
            cx.activate(true);
        });
}
