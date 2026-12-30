# rmark-xilem-view

rmark 的 xilem/masonry 适配线（spec §5.13，Plan C；设计文档
[docs/design/03-native-adapters.md](../../docs/design/03-native-adapters.md)）。
第 7 层：masonry 类型一律经 `xilem::masonry::{core, imaging, kurbo, …}`
重导出使用，不直接依赖 masonry / vello。

## 用法

```rust
use rmark_xilem_view::{command_queue, markdown_with_config};

let commands = command_queue();
let view = markdown_with_config(commands.clone(), MarkdownConfig::default())
    .on_change(|state, revision| state.revision = revision)
    .on_outline_change(|state, outline| state.outline = outline)
    .on_link_click(|state, target| if let LinkTarget::Url(url) = target { open(&url) })
    .image_base(doc_dir);
```

- 宿主→widget：`commands.lock().push(MarkdownCommand::component(|c| …))`
  或 `MarkdownCommand::Copy`，每次 rebuild 排水。
- widget→宿主：`.on_*` 处理器（changed / outline / selection / link /
  image state / layout complete）。
- `MarkdownWidget` 也可直接嵌 masonry（`Widget::Action =
  MarkdownWidgetAction`）；`PainterTarget` 是 masonry `Painter` 到
  `RenderTarget` 的零胶水适配（附录 D-2）。
- `ImageInbox` / `InboxImageLoader` 在 `rmark-component` 定义，此处重导出
  （附录 D-6 收件箱）。

## 测试

```bash
cargo test -p rmark-xilem-view
```

- `src/masonry_events_tests.rs` / `src/commands_tests.rs`：纯函数翻译与
  回调排水。
- `tests/widget_harness.rs`：`masonry_testing::TestHarness` 无头行为测试
  （拖选 / Ctrl+A+C / 滚轮 / 链接 / 渐进尾 / 图片 / 0×0 窗口）。
