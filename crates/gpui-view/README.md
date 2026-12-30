# rmark-gpui-view

rmark 的 gpui 适配线（spec §5.13，Plan C；设计文档
[docs/design/03-native-adapters.md](../../docs/design/03-native-adapters.md)）。
第 7 层：`gpui` 来自 `gpui-pre =0.3.10`（与 gpui-kit 0.8.1 lockstep）。

## 用法

```rust
let view = cx.new(|cx| MarkdownGpuiView::new(MarkdownConfig::default(), cx));
cx.subscribe(&view, |this, _emitter, event: &MarkdownGpuiEvent, cx| match event {
    MarkdownGpuiEvent::LinkClick(LinkTarget::Url(url)) => open_url(url),
    MarkdownGpuiEvent::Changed(rev) => this.revision = *rev,
    _ => {}
}).detach();

let handle = GpuiMarkdownHandle::new(view.clone());
handle.load_source(markdown, cx);
handle.set_image_base(doc_dir, cx);
handle.scroll_to_anchor("用法", cx);
```

- 宿主→view：`GpuiMarkdownHandle` 直接 entity 动词（无命令队列，附录
  D-7）；view→宿主：`cx.subscribe` 的 `MarkdownGpuiEvent`（七个变体，
  与 xilem 线 `MarkdownWidgetAction` 一一对应）。
- 渲染：`GpuiSink` 两半——录制半无窗口可单测；重放半
  `paint_quad/path/glyph/image` 上屏（附录 D-3，faux bold 双绘见设计
  文档）。
- 只读面：无 IME、无粘贴、无 zoom；Ctrl/Cmd+C 写纯文本。

## 测试

```bash
cargo test -p rmark-gpui-view
```

- `tests/gpui_sink.rs`：录制半无窗口（矩形/圆角/描边/glyph/embolden/图片
  缓存/degrade）。
- `tests/font_cache.rs`：golden 字体 name 表 + `#[gpui::test]` 缓存契约。
- `tests/event_mapping.rs` / `tests/events_surface.rs`：纯函数。
- `tests/view_headless.rs`：`TestAppContext` + `VisualTestContext`（ctrl+a
  / 点击 / 剪贴板 / DPI / 焦点迁移）。

仅 Windows 构建运行（CI `adapter-lines` job；Linux sweep 排除）。
