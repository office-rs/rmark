//! File open flow: native dialog → read (UTF-8, BOM stripped — the BOM
//! never enters `Source`) → hand the text and path to the shell.

use gpui::{App, PathPromptOptions, SharedString};
use std::path::PathBuf;

/// Read a markdown file as UTF-8 text with a leading BOM stripped
/// (duplicate of the xilem host's loader — the two hosts share no code).
fn load_markdown(path: &std::path::Path) -> Result<String, String> {
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    Ok(match text.strip_prefix('\u{feff}') {
        Some(stripped) => stripped.to_string(),
        None => text,
    })
}

/// Prompt for one `.md`/`.markdown` file; `on_loaded` runs on the app
/// thread with the (BOM-stripped) text and the picked path.
pub(crate) fn open_markdown(
    cx: &mut App,
    on_loaded: impl FnOnce(String, PathBuf, &mut App) + 'static,
) {
    let rx = cx.prompt_for_paths(PathPromptOptions {
        files: true,
        directories: false,
        multiple: false,
        prompt: Some(SharedString::from("打开 Markdown 文件")),
    });
    cx.spawn(async move |cx| {
        let Ok(Ok(Some(mut paths))) = rx.await else {
            return; // cancelled or no selection
        };
        let Some(path) = paths.pop() else {
            return;
        };
        match load_markdown(&path) {
            Ok(text) => {
                cx.update(|cx| {
                    on_loaded(text, path, cx);
                });
            }
            Err(e) => eprintln!("[rmark-gpui-app] open failed: {e}"),
        }
    })
    .detach();
}
