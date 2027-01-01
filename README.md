# rmark

Rust + GPU 的高性能 markdown 库（office-rs 家族成员）：一套内核，native 与
web 双目标逐像素一致；源码即真相，保真优先于一切。

设计与阶段划分见 [spec](docs/superpowers/specs/2026-12-29-rmark-architecture-design.md)。

## 当前状态

**Phase 2 完成（Plans A–F 落地）：源码 / 实时预览 / 所见即所得编辑 +
结构化变换 + 格式化 + 文件 + 富文本粘贴**。内核 + Web + 原生两线；
`Source` → pulldown-cmark 解析 → 排版（`office_rs_fonts::shape_line` +
极简 first-fit 断行器）→ 带源码映射的 `DocumentLayout` →
`imaging::record::Scene`，配黄金摘要锁定排版结果（native 与 wasm 在
node 里对同一基线逐位对账）。浏览器侧 `@office-rs/rmark` SDK（WebGPU +
vello_cpu 回退、字体切片流、双入口）与参考宿主 `crates/web-app` 可用；
原生两线（xilem / gpui）与参考宿主 `crates/xilem-app`、`crates/gpui-app`
可用（设计见
[docs/design/03-native-adapters.md](docs/design/03-native-adapters.md)）；
编辑内核设计见
[docs/design/04-editing-kernel.md](docs/design/04-editing-kernel.md)，
结构化编辑设计见
[docs/design/05-structured-editing.md](docs/design/05-structured-editing.md)，
文件 / 格式化 / 粘贴设计见
[docs/design/06-file-format-paste.md](docs/design/06-file-format-paste.md)。
**Phase 3 Plan G 落地：PDF 导出**（`rmark-layout::paginate` 分页、
`rmark-renderer::render_page` 每页 Scene、`rmark-export::to_pdf` krilla
编码、wasm `exportPdf`；设计见
[docs/design/07-pdf-export.md](docs/design/07-pdf-export.md)）。

## Live Demo

<https://office-rs.github.io/rmark/>（GitHub Pages，手动 dispatch 部署；
浏览器要求 WebGPU——Chrome/Edge 113+，无 WebGPU 自动 CPU 回退。）

## Native Quick Start

xilem（命令队列 + 链式回调；运行 `cargo run -p rmark-xilem-app` 可看
参考宿主）：

```rust
use rmark_xilem_view::{command_queue, markdown};

let commands = command_queue();
let view = markdown::<AppState>(commands.clone())
    .on_change(|state, revision| state.revision = revision)
    .on_caret_change(|state, rect| state.caret = rect)   // 编辑（Plan D）
    .on_link_click(|state, target| {
        if let LinkTarget::Url(url) = target { open_url(&url); }
    });
commands.lock().unwrap().push(
    MarkdownCommand::component(|c| c.load_source(markdown_text)),
);
```

gpui（Entity + 事件订阅；运行 `cargo run -p rmark-gpui-app` 可看参考
宿主）：

```rust
let view = cx.new(|cx| MarkdownGpuiView::new(MarkdownConfig::default(), cx));
view.update(cx, |view, cx| { view.set_editable(true, cx); });  // 编辑（Plan D）
cx.subscribe(&view, |this, _, event: &MarkdownGpuiEvent, cx| {
    if let MarkdownGpuiEvent::LinkClick(LinkTarget::Url(url)) = event {
        open_url(url);
    }
}).detach();
GpuiMarkdownHandle::new(view.clone()).load_source(markdown_text, cx);
```

## Web Quick Start

只渲染（体积最小，`/view` 入口）：

```ts
import { Rmark } from '@office-rs/rmark/view';

const viewer = await Rmark.init(document.getElementById('root'));
await viewer.loadSource('# Hello\n\nworld');
```

要编辑（完整入口；`editable: true` 时 init 解析为 `RmarkEditor`，
`/view` 构建没有编辑——`editable: true` 直接抛错）：

```ts
import { initEditor } from '@office-rs/rmark';

const editor = await initEditor(el, {
  mode: 'source',
  theme: 'dark',
  onCaretChange: (rect) => updateStatusBar(rect), // 行:列等宿主 UI
});
editor.focus();
await editor.loadSource(markdown);
// editor.undo() / redo() / isDirty() / markSaved() / reload(...) …
```

字体默认**零网络**；三条切片通道与整字体通道见
[SDK README](crates/web-view/sdk/README.md)，web 线设计见
[docs/design/02-web-sdk-and-adapters.md](docs/design/02-web-sdk-and-adapters.md)。

## Structured Editing Quick Start（Plan E）

三线同源：变换在组件上执行（一个 undo 组、块外字节不变），三线只是转发。
设计见 [docs/design/05-structured-editing.md](docs/design/05-structured-editing.md)。

web SDK（`RmarkEditor`，`initEditor` 拿到）：

```ts
editor.bold();                                  // 包 ** / 拆 **（按既有风格）
editor.bulletList(); editor.heading(2);
editor.insertTable(3, 2); editor.insertTableRow();
const s = editor.formatState();                 // 工具栏按钮状态（"全部"语义）
editor.onFormatChange((st) => syncToolbar(st));
editor.setMode('live-preview');                 // 焦点块按源码排，其余渲染
```

xilem（命令队列 + 链式回调）：

```rust
let view = markdown::<AppState>(commands.clone())
    .on_format_change(|state, fmt| state.fmt = Some(fmt));  // 工具栏开关
commands.lock().unwrap().push(MarkdownCommand::Transform(
    rmark_component::Transform::Bold,
));
commands.lock().unwrap().push(MarkdownCommand::SetMode(Mode::LivePreview));
```

gpui（`GpuiMarkdownHandle` 动词 + `FormatChanged` 事件）：

```rust
handle.bullet_list(cx);                     // 或 handle.bold(cx) / set_mode(..)
cx.subscribe(&view, |this, _, event: &MarkdownGpuiEvent, cx| {
    if let MarkdownGpuiEvent::FormatChanged(fmt) = event { this.sync_toolbar(fmt); }
}).detach();
```

## Files & Save Quick Start（Plan F）

原生（`rmark-file`，字节保真：BOM 剥离/还原、行尾与末尾换行原样）：

```rust
let doc = rmark_file::read(&path)?;          // FileDoc { path, bom, eol, text }
component.load_source(doc.text.clone());
// 保存：按 doc.bom 还原 BOM，正文逐字节写出——不转换行尾
rmark_file::write(&doc, &component.source())?;
component.mark_saved();
// 外部修改监听（父目录 watch + 防抖）；保存后 suppress_after_save 吞掉
// 自己的事件风暴
let mut watcher = rmark_file::Watcher::new(&path, 300, Box::new(on_change))?;
watcher.suppress_after_save(now_ms, 500);
// 自动保存策略：防抖 + 修订号动过才存，宿主持有真正的写盘
let mut autosave = rmark_file::AutoSave::new(800);
```

web（SDK 的独立子入口，纯 TS 不碰 wasm；decode → encode 逐字节复原）：

```ts
import { pickMarkdownFile, writeMarkdown } from '@office-rs/rmark/file';

const picked = await pickMarkdownFile();     // File System Access API + <input> 回退
if (picked) {
  await editor.loadSource(picked.text);      // picked: { text, bom, eol, handle, name }
  editor.markSaved();
  await writeMarkdown(picked.handle, picked.name, editor.source(), picked.bom);
}
```

外部修改在组件上走三方按行合并（`reload_merge`：干净 → 静默重载；不重
叠 → 一个 undo 组合并；重叠/相邻 → 冲突交宿主对话框）。设计见
[docs/design/06-file-format-paste.md](docs/design/06-file-format-paste.md)。

## PDF Export Quick Start（Plan G）

Rust（`rmark-export`，feature `pdf-export` 默认开；导出世界独立于交互
世界，引擎**从不读系统字体**——字体由宿主注册，字节确定输出）：

```rust
use rmark_export::{to_pdf, ExportEngine, ImagePolicy, PdfOptions};
use rmark_layout::{Margins, PageSpec, PageSize};

let mut engine = ExportEngine::new();
engine.register_font_file("C:/Windows/Fonts/segoeui.ttf")?;   // native 便捷方法
engine.register_font(std::fs::read("NotoSansCJKsc.otf")?)?;   // 或直接喂字节
let opts = PdfOptions {
    spec: PageSpec { size: PageSize::A4, margins: Margins::default() },
    theme: rmark_theme::Theme::light(),
    parse: Default::default(),
    page_numbers: true,                       // 每页 "n / total" 页脚
    title: Some("my doc".into()),             // 元数据只有 title，绝无日期
    images: ImagePolicy::Embedded,            // 缺图占位框 + ImageMissing 警告
};
let pdf: Vec<u8> = to_pdf(markdown_text, &opts, &mut engine)?;
```

web（完整入口实例上的 `exportPdf()`；`/view` 构建没有导出，调用即抛错。
JS 侧先经 `ensureImages` 预取文档图片再同步导出）：

```ts
const bytes = await editor.exportPdf({ title: 'doc', embedImages: true });
```

同一输入、同一注册序列 → 字节相同的 PDF；警告（高于整页的块、缺失图片）
经 `to_pdf_with_warnings` / 宿主状态栏浮出。设计见
[docs/design/07-pdf-export.md](docs/design/07-pdf-export.md)。

## 跑测试 / 基准

```bash
cargo test -j 2 --workspace   # 全量（-j 2 是本机 link.exe 的限制）
cargo test -p rmark-layout --test golden   # 黄金摘要（RMARK_GOLDEN_UPDATE=1 显式重基线）
node tools/digest-check.mjs   # wasm 侧黄金摘要对账（先 wasm-pack build，见该脚本）
cargo bench -p rmark-parser -p rmark-layout -p rmark-component -p rmark-editor -p rmark-export
```

分层与棘轮（CI 与本地同门）：`cargo xtask layers && cargo xtask ratchet &&
cargo xtask wasm-size`。
架构总览见 [docs/design/01-architecture-overview.md](docs/design/01-architecture-overview.md)，
性能基线（含 wasm 体积）见 [docs/design/perf-baseline.md](docs/design/perf-baseline.md)。
