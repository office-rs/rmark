# rmark 架构总览

> Phase 0/1 无头内核落地后的稳定文档。设计权威：`docs/superpowers/specs/2026-12-29-rmark-architecture-design.md`（r3 + 附录 B）。

## 定位

rmark 是 office-rs 家族的 markdown 成员：Rust + GPU 的高性能 markdown **库**。源码即真相（`rmark_doc::Source` 永不归一化），一套内核两个目标（native / web 排版逐像素一致，由黄金摘要锁定），宿主集成面极小（`rmark-component` 一个 facade）。渲染只做 layout → `imaging::record::Scene`，后端（Vello / vello_cpu / 将来 PDF）是 Scene 的 sink。

## 六层

```
第 1 层   doc · theme
            │
第 2 层   parser ───────────────┐          highlight（只依赖 syntect）
            │                    │             │
第 3 层   layout ◀──────────────┘ ◀─────────┘
            │
          renderer
            │
第 5 层   component                         export ◀── parser · layout · renderer
            │                               （与 component 平级，互不相见）
第 7 层   xilem-view · gpui-view · web-view · file（Plan B/C 已落 web/xilem/gpui）
            │
第 8 层   xilem-app · gpui-app · web-app（参考宿主）
```

| 层 | 包名 | 目录 | 职责 |
|---|---|---|---|
| 1 数据 | `rmark-doc` | `crates/doc` | `Source`（唯一真相）+ 派生只读块树（节点带源码 span）+ 行/锚点/脚注索引 + 可见范围 |
| 1 数据 | `rmark-theme` | `crates/theme` | 纯数据主题 token（GitHub 风格明暗两套），语义化代码配色 |
| 2 解析 | `rmark-parser` | `crates/parser` | pulldown-cmark → Document（唯一解析入口），ParseOptions |
| 2 高亮 | `rmark-highlight` | `crates/highlight` | `(lang, code) -> 语义 span`，syntect/two-face 关在 feature 后面 |
| 3 排版 | `rmark-layout` | `crates/layout` | flatten → `shape_line` → first-fit 断行 → 块排版 → 几何 API → 黄金摘要 |
| 3 渲染 | `rmark-renderer` | `crates/renderer` | DocumentLayout → `imaging::record::Scene` + 选区/滚动条/hover chrome |
| 5 门面 | `rmark-component` | `crates/component` | `MarkdownComponent`：事件、选区、滚动、图片、渐进布局 |
| 5 门面 | `rmark-export` | `crates/export` | `to_html` / `render_to_scene`（无头宿主唯一入口）；PDF 导出（Plan G）：`ExportEngine` / `PdfOptions` / `to_pdf_with_warnings` + PageSpec/ParseOptions 再导出，宿主经它构造选项 |
| 7 适配 | `rmark-xilem-view` | `crates/xilem-view` | masonry `MarkdownWidget` + xilem `markdown()` 视图（命令队列、零胶水 Scene 重放） |
| 7 适配 | `rmark-gpui-view` | `crates/gpui-view` | `MarkdownGpuiView` Entity/Element（两半 `GpuiSink`、`FontCache`、`GpuiMarkdownHandle`） |
| dev | `rmark-corpus` | `crates/corpus` | 确定性语料生成器（测试/基准） |
| dev | `xtask` | `xtask` | `layers` 分层检查 + 文件/clippy 棘轮 |

适配线与参考宿主（`crates/xilem-app`、`crates/gpui-app`）的设计：
[03-native-adapters.md](03-native-adapters.md)。

## 数据流

```
markdown 文本（宿主给 &str）
   │  rmark-parser（唯一解析入口）
   ▼
Document { source, blocks[Node<Block>] }      ← 派生只读模型，无人编辑
   │  rmark-layout::layout（shape_line + 自带 first-fit 断行器）
   ▼
DocumentLayout（块/行盒/字形全部带源码范围）
   │  rmark-renderer::build_scene
   ▼
imaging::record::Scene ─▶ Vello / vello_cpu / PDF（sink）
```

不变量：**渲染是排版的纯消费者**；树上每个节点都能回答"我是源码的哪几个字节"；无头宿主只 import `rmark-export`。

## 三条铁律（机器检查：`cargo xtask layers`）

1. **依赖严格向上**。违反即架构 bug。`FORBIDDEN_DEPS` 另行禁止：layout 永不依赖 parley / vello / imaging / syntect / pulldown-cmark；doc 不碰 parser；theme 不碰 syntect；component 不越过 layout/renderer；export 不碰 parley/vello。
2. **门面铁律**：交互宿主只 import `rmark-component`，无头宿主只 import `rmark-export`，互不相见。
3. **排版边界**：shaping 只发生在 `office-rs-fonts` 内（`shape_line`）；layout 用自带的 ~40 行 first-fit 断行器在 `ShapedText` 的 UAX #14 机会集上断行，永不触碰 Parley 类型。

## 与 rword 的差异

- 解析器独立成 crate（doc 保持纯净，将来可换增量解析路径）；
- 多 `theme` / `highlight` 两个 crate（markdown 没有 styles.xml；重依赖隔离在 feature 后面）；
- 无分页（连续流式），断行器是极简 first-fit（rword 的 kinsoku/制表位/网格是 docx 需求）；
- editor 在 layout **之上**（二期），源码即真相下光标只是源码范围，layout 不需要 editor 的类型。

## 性能

基线与达标状态见 [perf-baseline.md](perf-baseline.md)。黄金摘要套件（`cargo test -p rmark-layout --test golden`）锁定排版结果：任何布局变化都必须是 PR 里有意的重基线。
