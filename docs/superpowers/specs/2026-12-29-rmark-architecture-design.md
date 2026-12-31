# rmark 架构设计

> 日期：2026-12-29 · 状态：r3，所有者批准，**定稿**；下一步 writing-plans（Phase 0 + Phase 1）· 素材：2026-12-29 头脑风暴对话（以 rword 架构为参照，见 §10）；审稿问题与决议见附录 A

## 1. 定位与为什么

rmark 是 office-rs 家族的 markdown 成员：**Rust + GPU 的高性能 markdown 库**。它和 rword 一样是库不是应用——宿主拥有窗口与消息循环、转发事件；rmark 拥有源码、解析、排版与渲染，对外暴露一个自包含的 `MarkdownComponent`（markdown 版的 `<textarea>`）。

四条根本目标：

1. **一套内核，两个目标。** native（Vello + Parley + xilem / gpui）与 web（WASM + WebGPU + Vello + Parley，无 WebGPU 时 vello_cpu 回退）共用同一份源码、解析、排版与 Scene IR，排版结果逐像素一致是验收标准。
2. **源码即真相，保真优先于一切。** markdown 文件是用户的文本；任何编辑之后，没碰的字节必须原样不动。这条压过功能、压过性能。
3. **宿主集成面极小。** 只 import `rmark-component`（Rust）或 `@office-rs/rmark`（JS）。
4. **GPU 排版是差异点。** 现有 markdown 编辑器全是 DOM（Typora、Vditor）或代码编辑器装饰（Obsidian、Zed）路线；自绘 GPU 流式排版是 rmark 填补的空位，不是附属功能。

为什么现在做：rword 已经验证了 Vello/Parley 栈能做出跨目标逐像素一致的文档渲染，并把字体栈（office-rs-fonts）、Scene IR（imaging）外置成家族共享件；markdown 是同一栈上最自然的下一个成员。

## 2. 目标 / 非目标 / 反目标

### 一期目标（只读渲染）

- CommonMark + GFM（表格、删除线、任务列表）+ 脚注 + frontmatter 识别，GPU 渲染，native 与 web 像素一致。
- 代码块语法高亮（syntect，feature 门控）。
- 图片渲染（宿主提供加载器；位图）。
- 两种只读模式：渲染模式、源码模式（等宽，带 markdown 高亮）；两者间的位置映射 API（同步滚动、大纲跳转、"看源码"）。
- **选择与复制**（两种模式都可拖选、全选、复制；渲染模式复制可见文本，源码模式复制原始源码）。
- **链接交互**（hover 反馈；点击 URL 交给宿主；文档内锚点与脚注回跳由组件内部滚动）。
- 主题：默认明/暗两套，宿主可覆盖任意 token。
- 字体：复用家族字体栈与 `@office-rs/font-runtime` 三通道交付（§3）。
- 三条 adapter 线（xilem / gpui / web + TS SDK）与三个参考宿主（web / xilem / gpui）；GitHub Pages 演示。
- HTML 导出（片段）与无头 Scene 渲染。
- 渐进布局、性能基线、像素一致验收机制（§6.1）。
- 交付形态：git 依赖 + 参考宿主。**不发布**到 crates.io / npm——发布是家族的正式承诺，另立决定。两类用户（只渲染 / 要编辑）的交付形态见 §5.14：`editing` feature 与 `/view` 构建从一期就定下。

### 二期目标（编辑）

- `rmark-editor`：源码模式可编辑、实时预览（Typora 形态）、所见即所得；源码变换库；undo；IME。
- `rmark-file`（原生可选）：保行尾/BOM 读写、文件监听、防抖自动保存。

### 后期

- PDF 导出（需要分页排版模式）。
- SVG 图片（vello_svg 路径）。
- 扩展语法层（自定义容器 / 指令）。
- `rmark-html`（粘贴 HTML → markdown，对应 rword-html 的剪贴板角色）。
- tauri-app 宿主壳、发布。

### 非目标

- 不做 HTML 引擎：原始 HTML 不解释（处理规则见 §5.9）。
- 不做 TeX 数学渲染。
- 不做协作 / CRDT。
- 不提供自定义语法扩展点（但 parser 与 doc 隔离，将来可加）。
- 不做 AST 写回 / 格式归一化。
- 不内置网络栈、不打开 URL、不碰文件系统——都交给宿主。

### 反目标（技术上成功也算失败）

- 保存后用户没碰的字节变了。
- native 与 web 排版不一致。
- 出现任何依赖 DOM / WebView 的渲染或排版路径。
- 宿主必须引入某个 UI 框架才能用核心库。

## 3. 约束

**家族约定**（与 rword 一致）：依赖严格向上、门面铁律、`new_native` / `new_wasm` 目标门控而非 feature、`GlyphFont.data` 是 `Arc<Vec<u8>>`、代码注释英文而 `docs/` 可中文、提交无 AI 署名、branch → PR → squash、`cargo xtask layers` / `ratchet`、Apache-2.0、wasm-only crate 不进 `cargo test --workspace`。**目录短、包名带前缀**：目录 `crates/xilem-view`，包名 `rmark-xilem-view`（rword 现行约定；rword 的 `crates/rword-export` 目录是例外，不继承）。

**依赖钉死**（与 rword 同步，除非有理由分叉）：vello 0.8.0、parley 0.8.0、kurbo 0.13.1、peniko 0.6.1、xilem（rev 271a27a6）、office-rs-fonts（rev 0d2a6dac）、imaging / imaging_vello / imaging_vello_cpu 0.0.1、gpui-pre 0.3.10（gpui 线）。

**排版边界（r3 决策于 plan 阶段修订，见附录 B-1）**：rmark-layout 走 `office_rs_fonts::shape_line(shaper, text, &font_spec, &run_styles, &split_ranges) -> ShapedText`，再用自带的**极简 first-fit 断行器**分行——与 rword 的生产路径同构。
- r3 原定"`shape_text_with_styles` 在字体栈内断行"被推翻：它返回的 `ShapedLayout` 只是裸 `parley::Layout<[u8;4]>` 的包裹，没有任何字体栈层的访问器，消费它必须让 layout 直接依赖 parley——违反家族 Parley 边界铁律（xtask `FORBIDDEN_DEPS`）；且 rword 自己的生产路径从不调用它。
- 断行器只做贪心填充 + 行高（约 150 行）：在 `ShapedText::is_break_before` 给出的 UAX #14 机会集上按宽度断行，`is_mandatory_break_before` 处理硬换行；没有 rword 断行器的 kinsoku / 制表位 / 网格 / 两端对齐 / 收缩——markdown 都不需要。它是 `rmark-layout::break_lines` 一个模块，将来 office-rs-fonts 若给 `ShapedLayout` 补上字体栈原生的行 / 字形访问器，可整体替换掉。
- 行内节点的源码边界靠 rword 的 `sdt_split_ranges` 机制保住：在字节边界推 `LetterSpacing(epsilon)`，强制 Parley 不合并相邻 shaping Item（rword 实际用的是 LetterSpacing，不是其文档注释里说的哨兵 brush）。
- 不换行测量（表格列宽、代码块行、列表 marker）同样走 `shape_line`，`advance` 即宽。

**字体交付（设计者决定，依据 office-rs-fonts 仓库实际能力）**：复用 `@office-rs/font-runtime`（纯 TS，不依赖 rword）的三条通道——CDN 清单（默认）/ npm 资产包（内网、合规）/ 自切片（品牌字体）。`@office-rs/rmark` SDK 用它按文档码点规划初始切片（`selectInitial`），在首次排版前就绪；迟到的切片到达后注册并触发重排。native 端 `MarkdownComponent::register_font(Arc<Vec<u8>>)` append-only（与 rword 进程级注册同语义）。一族一通道：一个字族只由一个通道供给。像素一致的前提是两个目标用同一份字体字节（例如两边都注册 Noto 切片 / 整字体），验收用它。字体是独立资产，**不计入 wasm 体积预算**。

**pulldown-cmark**（MIT）：选 0.13.x，`into_offset_iter()` 提供每个事件的源码字节范围。已知限制及对策：无增量解析（全量解析对 ≤ 1 MB 文档是毫秒级，可接受；贵的排版靠块哈希缓存）；无 lossless writer（不需要——源码即真相，永不写回）。

**wasm 体积预算（口径已定，数字 Phase 0 实测）**：对象 = `rmark-web-view` 主模块经 `wasm-pack --target web --profile release-wasm`（与 rword 同 profile：opt-level 2、LTO、单 CGU）产出的 `.wasm` 原始字节；不含字体、不含 `@office-rs/font-runtime` / wawoff2（与 rword 共用的独立包）；同时报告 brotli 后体积。Phase 0 在 rword 钉死的 rev 上实测其 `.wasm` 作为 ratchet 基线，rmark 的门 = 不超过该基线；高亮语法集若超标则 feature 默认关。

## 4. 方案比较

### 4.1 真相模型

| 方案 | 取舍 |
|---|---|
| **A. 源码即真相（选定）** | `Document` 持有原始文本 + 派生树；一切编辑是 `TextEdit`；round-trip 零丢失；三种编辑模式是同一 String 的三个投影。代价：所见即所得下的结构化编辑要反向生成源码。 |
| B. AST 即真相 | 编辑体验最直接；但写回必然丢格式（`*` vs `_`、空行、缩进），与外部工具（git、VS Code）联动有往返冲突。Vditor / 思源走这条路，格式归一化是用户抱怨点。 |
| C. 双模型同步 | 功能最强，但历史上多数实现栽在这里。 |

### 4.2 一期范围

| 方案 | 取舍 |
|---|---|
| **A. 先渲染后编辑（选定）** | 一期 doc / parser / theme / highlight / layout / renderer / component / export + 全部 adapter，已可嵌入、已可 GPU 渲染、可选可复制；编辑层（新问题）单独立项。 |
| B. 一期六层全上 | 一步到位，但周期长，编辑层的源码变换会拖慢渲染层交付。 |

### 4.3 解析器

| 方案 | 取舍 |
|---|---|
| **pulldown-cmark（选定）** | 极快、100% CommonMark、GFM / 脚注 / frontmatter 选项、源码范围；MIT；wasm 无障碍。 |
| markdown-rs | lossless AST，但更慢，源码范围无优势。 |
| comrak | 扩展多，但 AST 风格导向 AST 即真相路线。 |
| tree-sitter-markdown | 增量解析，但绑定重、错误恢复节点复杂、wasm 体积大。留作将来增量路径（parser 已隔离）。 |

### 4.4 编辑写入策略（二期规则，现在定下）

| 方案 | 取舍 |
|---|---|
| **编辑最小写入 + 跟随文件已有风格；格式化是显式命令（选定）** | 没碰的字节不动，git diff 干净，undo 小；用户主动点"格式化"才重排表格、对齐。 |
| 编辑时块重排 | 源码好看，但改一个格子 diff 整张表——markdown 用户（docs-as-code、PR review）最讨厌的行为。 |

### 4.5 渲染管线

| 方案 | 取舍 |
|---|---|
| **layout → Scene IR → sink（选定，与 rword 同）** | Vello（GPU）、vello_cpu（回退）、将来的 PDF 共用同一 Scene IR；渲染是排版的纯消费者。 |
| 直接调 Vello 绘制 | 少一层，但 CPU 回退与 PDF 失去单一来源。 |

### 4.6 排版边界

| 方案 | 取舍 |
|---|---|
| **`shape_line` + 极简 first-fit 断行器（选定，plan 阶段修订）** | 只依赖字体栈自己的 `ShapedText` 类型，不碰 parley；约 150 行；与 rword 生产路径同构；源码边界靠 split ranges 保住。 |
| `shape_text_with_styles`（r3 原选） | 返回裸 Parley Layout，消费它要 layout 直接依赖 parley——违反 Parley 边界铁律；rword 生产路径从不调用。 |
| 移植 rword 完整断行器 | kinsoku / 制表位 / 网格 / 两端对齐都是 docx 需求，markdown 不需要。 |

## 5. 架构

### 5.1 分层与 crate

依赖方向严格向上（违反即架构 bug，`cargo xtask layers` 机器检查）。目录短、包名带前缀：

| 层 | 包名 | 目录 | 职责 |
|---|---|---|---|
| 1 数据 | `rmark-doc` | `crates/doc` | `Source`（唯一真相）+ 派生的块/行内树（每个节点带源码范围）+ 坐标系（行、可见范围、锚点）；只依赖 serde，不依赖解析器 |
| 1 数据 | `rmark-theme` | `crates/theme` | 主题 token（纯数据，serde），含**语义化**代码配色 token；默认明/暗两套。不依赖 syntect，与 doc 互不依赖 |
| 2 解析 | `rmark-parser` | `crates/parser` | pulldown-cmark → `rmark_doc::Document`；`ParseOptions`；将来放 frontmatter / 指令预处理 |
| 2 高亮 | `rmark-highlight` | `crates/highlight` | `(lang, code) -> Vec<Span{范围, StyleClass}>`，**语义样式**；syntect + two-face 关在这一层，feature `syntax-highlighting` 在此门控；不依赖 doc / theme |
| 3 排版 | `rmark-layout` | `crates/layout` | 连续流式排版（无分页），块哈希缓存，渐进布局，源码映射几何；断行交给字体栈（§3）；把 StyleClass 映射到 theme 颜色 |
| 3 渲染 | `rmark-renderer` | `crates/renderer` | 排版 → `imaging::record::Scene`；滚动条、选区高亮、链接 hover 等 chrome。renderer 依赖 layout，反向禁止 |
| 4 编辑（二期） | `rmark-editor` | `crates/editor` | `TextEdit` 模型、光标/选区（源码坐标）、undo、可见偏移集、源码变换库、IME 组合区 |
| 5 门面 | `rmark-component` | `crates/component` | `MarkdownComponent`：交互门面，编辑宿主唯一入口；feature `editing` |
| 5 门面 | `rmark-export` | `crates/export` | `to_html` / `render_to_scene`（一期）、`to_pdf`（后期）；依赖 parser + layout + renderer，与 component 互不相见 |
| 6 适配 | `rmark-xilem-view` | `crates/xilem-view` | masonry `MarkdownWidget` + xilem `markdown()` view |
| 6 适配 | `rmark-gpui-view` | `crates/gpui-view` | gpui `MarkdownGpuiView`（Entity / Element，Scene-IR 重放） |
| 6 适配 | `rmark-web-view` | `crates/web-view` | wasm-bindgen + WebGPU + vello_cpu 回退；`@office-rs/rmark` TS SDK 所在地 |
| 6 适配（二期） | `rmark-file` | `crates/file` | 原生可选：保行尾/BOM 读写、文件监听、自动保存策略。只依赖 component |
| 6 宿主 | `rmark-xilem-app` · `rmark-gpui-app` · `rmark-web-app`（`rmark-tauri-app` 后期） | `crates/xilem-app` 等 | 参考宿主，永不供电其他 crate |

```
第 1 层   doc · theme
            │
第 2 层   parser ────────────────┐          highlight（只依赖 syntect）
            │                     │             │
第 3 层   layout ◀───────────────┘ ◀───────────┘
            │
          renderer
            │
第 4 层   editor（二期）
            │
第 5 层   component                         export ◀── parser · layout · renderer
            │                               （与 component 平级，互不相见）
第 6 层   xilem-view · gpui-view · web-view · file（二期）──▶ 各参考宿主
```

与 rword 的差异：解析器与 doc 分开（doc 保持纯净，可换增量路径）；多 `theme`（markdown 没有 styles.xml）、`highlight`（重依赖隔离在一层）和 `file`（rword 的宿主只传字节，markdown 的宿主需要文件级策略）三个 crate；无分页；layout 不带断行器；editor 在 layout **之上**而非之下——源码即真相下光标只是一个源码范围，layout 不需要 editor 的任何类型，而 editor 的"按视觉行移动光标"需要 layout 的几何。命名上 `doc` 替代 rword 的 `dom`（rmark 的树是只读派生模型，"dom"会暗示可操纵），类型前缀用 `Markdown*`（"Mark" 有歧义）。

### 5.2 数据流

```
markdown 文本（宿主给 &str）
   │  rmark-parser（唯一解析入口）
   ▼
Document { source, blocks[Range<usize>] }     ← 派生读取模型，没人编辑它
   │  rmark-layout::layout(&Document, &Theme, width, focus)
   │     └─ 换行文本：TextShaper::shape_text_with_styles（字体栈内断行）
   │     └─ 不换行测量：shape_line
   │     └─ 代码块：rmark-highlight → 语义 span → theme 颜色
   ▼
DocumentLayout（块列表：每行盒 / 字形段带源码范围）
   │  rmark-renderer::render_to_scene
   ▼
imaging::record::Scene
   ├─▶ imaging_vello 场景重放 → WebGPU / wgpu（GPU）
   ├─▶ imaging_vello_cpu（Web 无 GPU 回退）
   └─▶ rmark-export::render_to_scene（无头宿主取 Scene 画到贴图 / 将来的 PDF）
```

不变量：**渲染是排版的纯消费者**；adapter 只做事件转换与按坐标绘制，不做二次布局；**树上每个节点都能回答"我是源码的哪几个字节"**；无头宿主只 import `rmark-export`。

### 5.3 rmark-doc 模型

```rust
/// 唯一真相。从不归一化：行尾、空格、制表符、末尾换行都是用户写的字节。
pub struct Source { text: String, revision: u64 }

/// 派生的读取模型。源码一变就整个重建。
pub struct Document {
    source: Source,
    blocks: Vec<Block>,              // 顶层块，源码顺序
    lines: Vec<Range<usize>>,       // 行号 → 字节范围（源码模式用）
}

pub struct Node<T> { pub kind: T, pub span: Range<usize> }   // span 含标记符：*text* 而非 text

pub enum Block {
    Paragraph(Vec<Node<Inline>>),
    Heading { level: u8, inlines: Vec<Node<Inline>>, id: String },   // id = GitHub 风格锚点 slug
    CodeBlock { lang: Option<String>, body: Range<usize> },
    List { marker: char, tight: bool, items: Vec<Node<Block>> },   // marker/tight 留着，二期变换照抄
    BlockQuote(Vec<Node<Block>>),
    Table { alignments: Vec<Alignment>, rows: Vec<TableRow> },
    ThematicBreak, HtmlBlock, Frontmatter, FootnoteDef, /* … */
}

pub enum Inline {
    Text { text: String },       // 已反转义；text 长度 ≠ span 长度（&amp; → &，\* → *）
    Code { text: String },
    Emphasis(..), Strong(..), Strikethrough(..),
    Link { dest_span: Range<usize>, dest: String, children: Vec<Node<Inline>> },
    Image { dest_span: Range<usize>, dest: String, children: Vec<Node<Inline>> },
    SoftBreak, HardBreak, TaskListMarker(bool), FootnoteRef(usize), HtmlInline,
}
```

（形状示意，非最终签名。）

位置映射 API：

- `block_at(offset) -> Option<&Block>` —— 源码偏移 → 块。
- `visible_ranges(block) -> &[Range<usize>]` —— 所见即所得下光标可停留、选区可覆盖的源码位置（跳过 `**`、`# `、链接 URL）。
- `line_range(n) -> Range<usize>` / `line_of(offset)` —— 源码模式。
- `anchor_target(slug) -> Option<usize>` —— 锚点 → 标题的源码偏移。

注意：`Text` 节点同时有源码范围和反转义文本，长度可能不等；所见即所得下的光标 / 选区映射按**显示簇**走，不按字节走。

**doc 没有、也不允许有对树的编辑 API。** editor 只改 `Source`；树对所有人只读，只有 parser 写它。树没有身份、没有原地补丁、没有"AST 改了要同步回源码"——便宜到每次击键整个扔掉重建。这是躲开双模型坟场的根本原因。

### 5.4 排版（rmark-layout）

- **连续流式，无分页。** 内容宽度 = min(视口宽 − 内边距, theme.max_content_width)；块垂直堆叠。
- **块缓存键** = hash(块源码) + 上下文标签（列表深度、tight/loose、可用宽度、theme hash、`font_state_revision`）。Document 重建后未变的块复用排版结果，只重算纵向位置（O(块数)）。注册字体使 `font_state_revision` 递增，全部块重排。
- **渐进布局。** 先排视口附近的块并上屏，其余在空闲时间补全（大文档首屏不等全文档）。
- **断行**：全部交给字体栈（§3）。行内节点边界通过 `shape_text_with_styles` 的 split ranges 保住。
- **表格。** 简化 auto 布局：每列用 `shape_line` 测 min（最长词）/ max（整行）内容宽；sum(max) ≤ 可用宽则用 max；否则 min == max 的列固定，其余按比例在 [min, max] 间分配；单元格内换行走 `shape_text_with_styles`。
- **列表 / 引用。** 缩进、marker 风格、tight/loose 间距由 theme 决定；嵌套深度来自树。
- **代码块。** 等宽字体 + 高亮语义 span 映射到 theme 颜色；不换行，横向溢出一期用裁剪。
- **图片。** 加载前占位框（alt 文本）；加载完成后按内在尺寸缩放到不超过内容宽，标记该块脏重排。
- **模式是一排版策略。** 一期两种：Rendered（按树排）、Source（按源码行排，等宽 + 由 doc 节点种类推导的高亮）。二期 LivePreview = Rendered，但 `focus` 范围所在块改按 Source 排——同一个引擎，policy 不同。
- **源码映射几何。** 每个行盒 / 字形段记录源码范围；`hit_test(point) -> Option<Hit>`、`rect_of(offset) -> Rect`、`visible_source_range(viewport) -> Range<usize>`、`line_rects(range)`（选区绘制用）。

### 5.5 渲染（rmark-renderer）

Scene IR via imaging；sink = imaging_vello（GPU）/ imaging_vello_cpu（回退）。按需渲染循环与 rword 同：component 暴露 `render(&mut dyn RenderTarget)` + `needs_frame() -> FrameNeed::{Now, At(Duration), None}`；`render_frame() -> 0 | ms | -1` 是 web SDK 层对 `FrameNeed` 的融合（rword 的 `WasmWord::render_frame` 同款），不是恒定 60 Hz。chrome 留在 renderer：滚动条、选区高亮、链接 hover。

### 5.6 门面（rmark-component）

`MarkdownComponent`：

- 构造：`new_native()` / `new_wasm()`（`#[cfg(target_arch)]` 门控）。默认**只读视图**；`set_editable(true)`（需 `editing` feature，§5.14）开启输入、光标与 IME。
- 内容：`load_source(&str)`、`source() -> &str`、`revision()`、`is_dirty()`、`mark_saved()`。
- 字体：`register_font_data(Vec<u8>) -> bool`、`register_font_slice(data, family_key, slice_id, display_name) -> bool`（与 rword 同名同义；append-only；web 由 SDK 驱动）。
- 配置：`set_theme(Theme)`、`set_mode(Mode)`、`set_viewport_size(…)`、`set_image_loader(Arc<dyn ImageLoader>)`、`set_options(ParseOptions)`。
- 查询：`outline() -> Vec<OutlineItem>`（标题层级 / 文本 / 锚点 slug / 源码偏移）、`hit_test(x, y) -> Option<Hit>`、`scroll_to_source(offset)`、`scroll_to_anchor(slug)`、`visible_source_range()`、`code_block_source_at(offset) -> Option<&str>`（宿主做"复制代码"按钮）。
- 选择：`selection() -> Option<Range<usize>>`、`set_selection(range)`、`select_all()`、`selected_text() -> String`（渲染模式：可见文本，标记符剔除、转义还原；块边界 `\n\n`，硬换行 `\n`，软换行空格）、`selected_source() -> &str`（原始源码切片）。
- 回调：`on_change`、`on_outline_change`、`on_image_state_change`、`on_link_click(LinkTarget)`、`on_selection_change`；宿主命令队列 `Arc<dyn Fn(&mut MarkdownComponent)>`（与 rword 同）。
- `Hit { source_offset, block: BlockRef, link: Option<LinkTarget> }`；`LinkTarget::{Url(String), Anchor(String)}`。组件自己处理 `Anchor`（滚到标题 / 脚注定义），`Url` 转给宿主——库永不打开 URL。
- 二期追加：`apply(TextEdit)`、`execute(Transform)`、`undo / redo`、`cursor() / set_cursor`、`format_block / format_document`、`reload(&str) -> ReloadOutcome`。

### 5.7 代码高亮（rmark-highlight）

syntect，fancy-regex 后端（wasm 可编译），two-face 精简语法集；feature `syntax-highlighting`，默认开；wasm 体积实测超标则默认关。输出 = 带源码范围的**语义样式** span（`StyleClass::{Keyword, String, Comment, Number, Function, Type, Operator, Punctuation, Constant, Variable}`——syntect 的层级 scope 按前缀映射到这十来类）；layout 把 `StyleClass` 映射到 `Theme.code` 的颜色 token。不解析 `.tmTheme`，不依赖 theme crate；高亮结果按代码块哈希缓存。源码模式的 markdown 高亮不用 syntect 的 markdown 语法——直接由 doc 节点种类推导样式（与 parser 一致、零额外依赖）。

### 5.8 图片

`trait ImageLoader`（目标门控：wasm 回调非 Send）：宿主收到 URL，异步返回字节；rmark 用 `image` crate 解码、按 URL 缓存、失败显示占位。**一期只支持位图**：PNG / JPEG / GIF（首帧）/ WebP / BMP；SVG 走后期（resvg → Vello 场景的矢量路径，与 Scene IR 天然契合）。参考宿主：web = fetch；native = 相对宿主设定的 base path 读文件。不内置网络栈。

### 5.9 原始 HTML / frontmatter / 脚注 / 链接 的处理规则

| 元素 | 规则（设计者决定，可改） |
|---|---|
| HTML 块 | 暗色等宽块显示原文；`show_html_blocks` 可关 |
| 行内 HTML 标签 | Rendered 模式隐藏（视同标记符）；`<br>` 渲染为换行；其余不解释 |
| frontmatter | 默认隐藏；`show_frontmatter` 开启后暗色显示 |
| 脚注 | 引用渲染为上标编号，点击滚到定义；定义收在文末编号列表，带回跳锚点 |
| 链接 | 渲染模式可点；`http(s)` 等 URL 交给宿主；`#anchor` 由组件解析滚动 |

### 5.10 选择与复制（一期）

选择 = 源码坐标的 `Range<usize>`——与二期编辑选区同一个类型，一期只读、二期可编辑，无需迁移。拖选：按下 / 松开各做一次 `hit_test`；Shift+点击扩展；Ctrl+A 全选；Shift+↑↓ 按视觉行扩展（用 layout 几何）。渲染：renderer 对选区覆盖的每个可见行盒画高亮矩形，只覆盖 `visible_ranges`（标记符不高亮）。剪贴板：adapter 负责平台写入（web：`navigator.clipboard`，降级 `execCommand`；native：rword adapter 的剪贴板端口同款），内容 = 纯文本 + 源码切片两种风味。

### 5.11 导出（rmark-export）

一期两个入口：`to_html(&str, &ParseOptions) -> String`（pulldown-cmark 自带 writer，**只产出 HTML 片段**——不带页面模板、不带 CSS、代码块不高亮）；`render_to_scene(&str, &Theme, width, &FontStack) -> Scene`（无头宿主拿 Scene 画到贴图，或将来的 PDF）。它是给宿主管线用的薄封装，不是"导出网页"功能。无头宿主不得越过 export 触碰 layout / renderer。

### 5.12 编辑模型（二期，规则已定）

- **唯一编辑单元 `TextEdit { range: Range<usize>, text: String }`。** 键入、粘贴、结构化命令、外部修改全部归一为它。
- **结构化操作 = 源码变换。** `toggle_strong(selection)` → 在两端各插入 `**`；`insert_table_row` → 复制上一行结构。变换库在 `rmark-editor::transforms`。
- **最小写入 + 跟随已有风格。** 复用相邻项的 marker、缩进、heading 风格；保持列表 tight/loose；表格只写必须写的字节。
- **格式化是显式命令。** `format_block` / `format_document` 重排表格、统一 marker；宿主绑到按钮 / 快捷键。
- **保真粒度 = 块。** 没编辑的块字节级不变；编辑了的块可能被重写（但仅限最小写入所需）。
- **undo = 反向 TextEdit + 合并**（连续键入合并为一个可撤销单元）。
- **光标 / 选区 = 源码偏移。** `visible_ranges` 决定所见即所得下光标可停的位置；Home/End 停在块内可见文本首尾。
- **IME 组合区**是源码范围；组合期间该块可切为 Source 显示（policy）。
- **文件策略在宿主。** 库只暴露 `revision` / `is_dirty` / `on_change`；`rmark-file`（原生可选）提供保行尾（新插入换行跟随主导行尾）、保 BOM、文件监听、防抖自动保存。外部修改：干净 → 静默重载；脏 → 交宿主（提示 / 覆盖 / 放弃）。

### 5.13 adapter 线与参考宿主

照抄 rword 的模式：`rmark-xilem-view`（masonry `MarkdownWidget` + xilem `markdown()` view，命令队列 + `.on_*` 回调）、`rmark-gpui-view`（`MarkdownGpuiView` Entity / Element SDK，Scene-IR 重放）、`rmark-web-view`（wasm-bindgen + WebGPU + vello_cpu 回退 + `@office-rs/rmark` TS SDK；SDK 复用 `@office-rs/font-runtime`；wasm-pack 产物 `rmark_web_view.js` / `_bg.wasm` 是包内部文件）。参考宿主一期三个：`rmark-web-app`（Vite + Vue 3，部署 GitHub Pages）、`rmark-xilem-app`、`rmark-gpui-app`。`rmark-tauri-app` 是 web-app 的壳，后期。一期顺序：web（演示）→ xilem → gpui。

### 5.14 两类用户的交付形态（设计者决定，源于所有者提问）

rmark 面向两类宿主：**只渲染**（文档查看器、聊天消息、README 预览）与**要编辑**（笔记、创作工具）。交付原则：**一个库、一个组件、一个 SDK；编辑是 opt-in 能力，不是另一个产品。** 只渲染用户写的代码里不出现任何编辑 API；编辑用户在其基础上多写三样——开启编辑、选模式、接 `on_change` 持久化。

| 形态 | native（Cargo） | web（npm） |
|---|---|---|
| 默认 | `rmark-component` 及 adapter 的 feature `editing` = on；运行时仍需 `set_editable(true)` 才可编辑 | `@office-rs/rmark`（完整构建） |
| 只渲染、要小体积 | `default-features = false`：`rmark-editor` 不编译、编辑方法在类型上不存在 | `@office-rs/rmark/view`：同一源码关 `editing` 的构建；入口与选项相同，只是没有编辑方法 |
| adapter | 同一个 view：`markdown(cmd).editable(true)`；不维护两套 | 同一个 `Rmark.init(el, opts)` |

三个层面各管一事：**运行时 `editable`** 让同一个二进制里消息只读、输入框可编辑（聊天应用的常态）；**编译期 feature / `/view` 构建**管体积；**类型 `Rmark` vs `RmarkEditor`** 让只渲染用户在 IDE 里根本看不到编辑方法（`editable: true` 时 `init` 返回后者）。默认只读，因为"视图意外抢键盘焦点"比"编辑器默认不能打字"更糟；一期本身就是只读，二期不改默认值。

体积口径：native 关 feature 后 `rmark-editor` 一个字节都不链接（Cargo 在链接层面保证）；web `/view` 入口引用的是单独一次 `wasm-pack --no-default-features` 产出的 `.wasm`（workspace 构建会统一 feature，所以不能复用完整构建的产物），浏览器只 fetch 这一个文件——npm 包里两个 `.wasm` 都在磁盘上，只有被 import 的那个进网络。`rmark-editor` 只依赖 doc，不引入新的重依赖，完整构建比 `/view` 多出的只是编辑逻辑本身；两个构建的体积都进 ratchet。运行时 `editable` 不是体积机制：用完整构建却不开编辑，编辑代码就在包里——那是"同一个包里消息只读、输入框可编辑"的场景，自担。

TS SDK 选项（`Rmark.init(el, opts)`）：`editable`、`mode`、`theme`、`fonts`（清单 URL，默认 CDN Noto）、`imageBase` / `imageLoader`、`parseOptions`、`showFrontmatter`；回调 `onLinkClick`、`onChange`、`onOutlineChange`、`onSelectionChange`。实例方法与 §5.6 的 Rust API 一一对应（camelCase）。

## 6. 性能与验收

### 6.1 像素一致的验收机制（设计者决定，沿用 rword golden digest 思路）

- **验收对象是 `DocumentLayout`，不是截图、也不是 Scene。** `imaging::record::Scene` 没有 Hash / Serialize（只有按分配 id 比较的 `PartialEq`），无法稳定哈希；`DocumentLayout` 包含进 Scene 的全部几何与字形，是可稳定折叠的对象。黄金摘要套件：固定语料 → `Document` → `DocumentLayout` → FNV-1a 64 折叠（精确 f32 bit、字体按 blob 内容哈希、长度前缀）——与 rword `layout_digest` 同一套做法；native（`cargo test`）与 wasm（node 跑同一个核心）必须得到相同摘要。语料：CommonMark `spec.md`、GFM 表格 / 任务列表夹具、rword README、合成的 1 MB 文档、含 CJK 混排与 emoji 的夹具。字体用两边都注册的同一份 Noto 字节。
- **光栅化一致的承诺范围**：Vello GPU 路径（xilem、web WebGPU）是参考光栅化；vello_cpu 回退与 gpui 线重放**同一个 Scene**，但光栅化器不同，属于"排版一致、像素近似"，不计入摘要验收。这与 rword README 的 "identical layout on every target" 口径一致。
- 回归门：摘要变化必须是 PR 里有意的（改主题 / 改排版策略），否则 CI 红。

### 6.2 性能目标（暂定——是目标不是测量；plan 阶段第一步建 bench 基线后修正并标注日期）

| 场景（1 MB markdown，中档笔记本） | native | wasm |
|---|---|---|
| 解析（pulldown + 建树） | ≤ 20 ms | ≤ 3× |
| 首屏（视口内块排版 + 上屏） | ≤ 50 ms | ≤ 3× |
| 全文档后台补全排版 | ≤ 300 ms | ≤ 3× |
| 滚动 | 60 fps | 60 fps |
| 二期：击键到上屏 | ≤ 16 ms | ≤ 2× |

## 7. 工程约定

仓库布局对齐 rword：`crates/`（短目录名）、`xtask/`（layers 表 + ratchet）、`docs/design/`（稳定文档）、`docs/superpowers/{specs,plans}`（过程存档）、`AGENTS.md` + `docs/agents/*`、`rust-toolchain.toml`（与 rword 同 pin）。CI（GitHub Actions）：fmt、`clippy --no-deps`、`test --workspace`（exclude wasm-only）、wasm-pack 构建（完整 + `/view` 两次）、wasm 体积 ratchet、黄金摘要（native + node）、`xtask layers` / `ratchet`。开发机陷阱沿用 rword AGENTS.md（`-j 2`、clippy `--no-deps`、npm PATH 遮蔽）。

## 8. 阶段划分

- **Phase 0 脚手架**：workspace、依赖钉死、全部 crate 空壳 + `xtask layers` 表 / ratchet、AGENTS.md、CI、hello Vello 场景；实测 rword `.wasm` 体积定 ratchet 基线。
- **Phase 1 只读渲染**：doc → parser → theme → highlight → layout → renderer → component（只读 + 选择 + 链接 API）→ export（html + scene）→ 黄金摘要套件 → web-view + SDK（含 font-runtime 接入、`/view` 构建）→ web-app → xilem-view → gpui-view → 参考宿主 → bench 基线。
- **Phase 2 编辑**：editor → Source 可编辑 → LivePreview → WYSIWYG → transforms → rmark-file → 格式化命令。
- **Phase 3 后期**：PDF 导出、SVG、扩展语法层、rmark-html、tauri 壳、发布。

## 9. 留给实现者

- 缓冲区类型：一期 / 二期用 `String`；bench 证明需要再换 rope。
- 表格 auto 布局的具体算法与 min/max 测量。
- 高亮语法集在 wasm 上的体积取舍。
- 块缓存淘汰策略（LRU 上限）。
- pulldown-cmark 精确版本与选项位名（frontmatter 选项名在 0.10+ 改过）。
- adapter 内部事件管道：从 rword 对应 crate 移植。
- `Node<T>` 的最终类型设计（泛型 vs 分枚举）。
- 黄金摘要的序列化格式与 node 侧运行方式。
- rword `.wasm` 基线的具体数字（Phase 0 实测）。
- theme token 的完整集合与默认明/暗两套的具体取值。

## 10. 参考

- rword：`docs/design/01-architecture-overview.md`、`AGENTS.md`、`Cargo.toml`（D:\code\rword）
- office-rs-fonts rev 0d2a6dac：`crates/fonts/src/text_shaper.rs`（`shape_text_with_styles`、`sdt_split_ranges`）、`shaped_text.rs`（`shape_line`、`ShapedText`）；仓库 README（`@office-rs/font-runtime` 三通道）
- pulldown-cmark README（pull parser、`into_offset_iter`、选项）
- 设计参照：Typora（体验目标：光标块显源码）、Obsidian / Zed（真相模型：单一文本缓冲）、VS Code（保存 / 外部修改策略）、Vditor / 思源（反例：AST 即真相导致归一化）

## 附录 A：审稿问题与决议（2026-12-29）

独立审稿人以"拿到文档就要做计划"的视角提出 10 个问题。没有需要项目所有者裁决的——每个都能从家族既有实践、office-rs-fonts 的实际 API 或 viewer 的基本盘推出。以下决议均为**设计者决定**，所有者已批准；正文已同步。

| # | 问题 | 决议 | 依据 |
|---|---|---|---|
| 1 | 排版边界：沿用 rword 的"字体栈 shaping + layout 自带断行器"，还是直接用 Parley？ | **字体栈内断行**（`shape_text_with_styles`），rmark-layout 不带断行器；测量用 `shape_line`；源码边界用哨兵 brush | 读了 office-rs-fonts 源码：字体栈已提供按宽断行；rword 自带断行器是为 docx 专有需求 |
| 2 | 字体如何到达 web、门面字体入口、首屏行为 | 复用 `@office-rs/font-runtime` 三通道；`register_font` append-only；首排前就绪初始切片，迟到切片触发 `font_state_revision` 重排；字体不计入 wasm 预算 | office-rs-fonts README：font-runtime 是独立包 |
| 3 | 一期只读是否含选择与复制 | **含**。`Range<usize>` 选区与二期同类型；渲染模式复制可见文本 | 没有选择的 viewer 不可用；与二期选区类型连续 |
| 4 | 链接交互范围与回调 | `on_link_click(LinkTarget)`；URL 交宿主、锚点内部滚动；hover 是 renderer chrome | 与 rword "库不打开外部资源" 同则 |
| 5 | 高亮放哪一层、源码模式高亮来源 | 独立 `rmark-highlight`（第 2 层，feature 在此门控）；输出**语义样式** span，不依赖 theme；源码模式高亮由 doc 节点推导 | xtask layers 机器检查需要明确归属；第 1 层 theme 必须保持纯数据、不碰 syntect |
| 6 | wasm 预算数字与口径 | 口径已定（§3）；数字 Phase 0 实测 rword 后定 ratchet 基线 | 本机没有 rword 构建产物，不编数字 |
| 7 | 像素一致的机制与范围 | Scene IR 黄金摘要（native + node）；光栅化一致只承诺 Vello GPU 路径 | 沿用 rword golden digest 与 README 口径 |
| 8 | 一期宿主数、是否发布 | 三个宿主（web / xilem / gpui）；tauri 后期；**不发布** | 家族规矩：发布是正式承诺 |
| 9 | 图片格式 | 一期位图（PNG/JPEG/GIF 首帧/WebP/BMP）；SVG 后期走 vello_svg | 体积与范围 |
| 10 | HTML 导出成色 | 只产出片段，无模板 / CSS / 高亮 | 薄封装定位 |

所有者追加（同日）：库要同时服务"只渲染"与"要编辑"两类宿主，如何交付 → §5.14。

### r3 结构修正与命名（所有者审阅 crate 分布后定）

- `rmark-theme` 不依赖 syntect：theme 只含自己的 token（含语义化代码配色），`rmark-highlight` 输出语义样式 span，`.tmTheme` 解析取消。
- `rmark-file` 归第 6 层适配器，不单设一层；分层为 1 数据 · 2 解析 · 3 排版/渲染 · 4 编辑 · 5 门面 · 6 适配/宿主。
- 无头 `render_to_scene` 归 `rmark-export`，无头宿主不越门面。
- 命名：`rmark-dom` → `rmark-doc`；`rmark_web_view` → `rmark-web-view`（家族统一连字符）；adapter / 宿主包名统一 `rmark-` 前缀、目录保持短名（rword 现行约定）；类型前缀 `Mark*` → `Markdown*`（`MarkdownComponent` / `MarkdownWidget` / `MarkdownGpuiView` / `markdown()`）。

## 附录 B：plan 阶段修订（2026-12-29，写 Plan A 时核对真实 API 后）

每条都是对照 rword 源码、office-rs-fonts rev 0d2a6da 源码、imaging 0.0.1 源码核实后的事实修正，正文已同步；原文不改写。

| # | r3 原文 | 修订 | 依据 |
|---|---|---|---|
| B-1 | layout 不带断行器，`shape_text_with_styles` 字体栈内断行 | **`shape_line` + 极简 first-fit 断行器**（§3、§4.6） | `ShapedLayout` 是裸 `parley::Layout` 包裹、无访问器；消费它需 layout 依赖 parley，违反 Parley 边界；rword 生产路径从不调用它，全部走 `shape_line` + 自带断行器 |
| B-2 | 黄金摘要对象是 Scene 序列化 | **对象是 `DocumentLayout`**（§6.1） | `imaging::record::Scene` 无 Hash / Serialize，`PartialEq` 按分配 id 比较字体 blob；rword 摘要的也是 layout 结构 |
| B-3 | `register_font(Arc<Vec<u8>>)` | **`register_font_data(Vec<u8>) -> bool` / `register_font_slice(...)`**（§5.6） | 字体栈注册接口收 `Vec<u8>`，rword 同名；`GlyphFont.data` 内部是 Arc 的 `peniko::Blob`，不拷贝字节 |
| B-4 | component 有 `render_frame() -> 0 \| ms \| -1` | component 是 `render(&mut dyn RenderTarget)` + `needs_frame() -> FrameNeed`；`render_frame` 在 web SDK（§5.5） | rword 分层原样：`WasmWord::render_frame` 融合 `FrameNeed` |
| B-5 | 命令队列在 component | 命令队列在 adapter（`MarkdownCommand::{Component(Arc<dyn Fn(&mut MarkdownComponent) + Send + Sync)>}` + `MarkdownCommandQueue = Arc<Mutex<Vec<_>>>`），Plan C 定义 | rword 的 `WordCommandQueue` 在 `rword-xilem-view`，component 没有 |
| B-6 | 黄金字体来源未定 | rmark 自己的 fonttools 子集 `crates/layout/tests/golden/fonts/{NotoSans-golden.ttf, NotoSansCJKsc-golden.otf}`，由 `tools/golden_fonts.py` 从 office-rs-fonts checkout 的 `sources/` 生成，产物入库；引擎用 `FontLoader::new_wasm()` 不碰系统字体 | rword `crates/layout/AGENTS.md` 的 golden 规则 |
| B-7 | 脚注定义"收在文末" | 定义块在源码出现处排版（GitHub 行为）；引用点击滚到定义，定义末尾带回到首次引用的 ↩ | 简单且忠实于源码位置 |
| B-8 | CI 触发策略未写 | `rust.yml` 仅 tag / 手动 dispatch 触发（家族私有仓库省额度策略）；无 fmt 步骤，clippy 只在 ratchet 内跑 | rword `rust.yml` 现状 |
| B-9 | 测试文件位置未定 | 单元测试放 `src/*_tests.rs`、集成测试放 `tests/`：ratchet 不扫这两类，否则内嵌测试块超过 300 行即失败 | rword `ratchet.rs` 的 `MAX_INLINE_TEST_LINES` / `SKIPPED_DIRS` |
| B-10 | wasm 体积基线 Phase 0 实测 | 挪到 Plan B（web 线）第一个任务：rmark 在 Plan A 没有 wasm 产物，而实测要本机完整构建 rword SDK | 范围对齐 |
| B-11 | （新增约束）`imaging_vello_cpu` 不能画图片（`UnsupportedImageBrush`） | Web CPU 回退路径上图片显示占位框，rword 同样如此；Plan B 的验收口径据此写 | imaging_vello_cpu 0.0.1 源码 |

## 附录 C：Web 线决议（2026-12-30，写 Plan B 时对照 rword web 线源码核实后）

| # | 决议 | 依据 |
|---|---|---|
| C-1 | 字体默认**不连第三方 CDN**：SDK 裸 `init` 零清单，`fontSlices.includeDefaultNoto: true` 为显式 opt-in；参考宿主走 vite 插件 + npm 资产包通道（`@office-rs/fonts-notosans` / `-notosanscjksc`），Pages 演示不依赖 CDN | §3 原写"CDN 清单（默认）"与家族 2026-10-16 裁定冲突，以家族为准 |
| C-2 | DPR 缩放在 adapter 重放时施加（`imaging::record::replay_transformed(scene, sink, Affine::scale(dpr))`），component / layout 始终在 CSS px 工作；`MarkdownConfig.scale_factor` 保留给二期 zoom | 零内核改动。rword 把 zoom × scale 烘进 layout 是因为它有页位图缓存键 |
| C-3 | CPU 回退：整视口 vello_cpu 光栅，8M 像素上限（超限降采样光栅后 `drawImage` 放大），无页位图缓存（rmark 无"页"）；图片在 CPU 实例上不加载——`provideImage` 返回 false，显示占位 | imaging_vello_cpu 不能画 image brush；缓存留作性能后续 |
| C-4 | WebGPU 探测顺序：先 `request_adapter` 再 `create_surface`——同一张 canvas 失败后仍可取 2d context 做 CPU 回退 | rword `WebGpuRenderTarget::new` 的顺序契约 |
| C-5 | SDK 双入口 `.` / `./view`，共享 `src/core.ts`，由入口决定加载哪份 wasm（`wasm/` 完整、`wasm-view/` 关 `editing`）；一期两者 API 相同，`RmarkEditor` 类型二期出现 | §5.14 |
| C-6 | 输入：canvas 自持键盘焦点（`tabIndex=0`），无 IME 透明层（只读）；复制走 canvas 的 `copy` 事件写 `text/plain` + `text/markdown`；尺寸走 `ResizeObserver` + `matchMedia(resolution)` 监听 DPR | rword 用 window.resize；rmark 的容器会被侧栏改变，需要 RO |
| C-7 | `render_frame() -> 0 \| ms \| -1` + Proxy kick + 回调微任务延迟（`onLayoutComplete` 用宏任务），照抄 rword | wasm 导出持有 RefCell，同步回调重入会 panic |
| C-8 | node 侧黄金摘要：`rmark-wasm-digest` crate（`--target nodejs`）+ `tools/digest-check.mjs` 对账同一套 baseline；CI job。漂移 = 平台浮点差异的**发现**，不是重基线 | §6.1 "wasm 必须相同摘要"要机械化 |
| C-9 | wasm 体积基线：rword 本机构建产物 **9,687,331 B**（HEAD `49a45839`，2026-12-29 21:11，release-wasm profile，opt-level 2）；rmark 门 = full ≤ 该值、view ≤ full；`cargo xtask wasm-size` | §3 口径落成数字 |
| C-10 | 已知限制：三条字体通道没有等宽字族，web 上代码块暂用正文字体渲染；后续可加 `@office-rs/fonts-notosansmono` 通道 | office-rs/fonts 现状 |
| C-11 | `rmark-web-view` / `rmark-wasm-digest` 不进 native sweep（CI `--exclude`）；wasm 交叉 check 覆盖 layout / renderer / component / export / web-view / wasm-digest | rword 同款 |

## 附录 D：原生适配线决议（2026-12-30，写 Plan C 时对照 rword xilem / gpui 两线源码核实后）

| # | 决议 | 依据 |
|---|---|---|
| D-1 | **帧循环按需**：两条原生线都由 `MarkdownComponent::needs_frame()` 驱动——`Now`/`At` 时才 `request_anim_frame`（masonry）/ `request_animation_frame`（gpui），输入走 `request_paint_only` / `cx.notify`。rword 两线都是"聚焦时无条件 rAF"驱动光标闪烁；rmark 只读无闪烁 | spec §5.5 按需精神；rword gpui 线甚至从不调用 `needs_frame()` |
| D-2 | **xilem 线渲染零胶水**：masonry 的 `Painter::replay(&imaging::record::Scene)` 直接重放 Scene；`PainterTarget` 把 `&mut Painter` 适配成 `RenderTarget`，`component.render(&mut target)` 一步完成布局 + 建 Scene + 上屏 | rword `WordWidget::paint` 同款；masonry 自带 imaging 重放 |
| D-3 | **gpui 线自写 `PaintSink` 两半**（录制半 → `PaintCmd`，无窗口可单测；重放半 → `paint_quad/path/glyph/image`），照 rword `GpuiSink`；**faux bold 差异**：rmark renderer 用 `font_embolden` 而 rword 是双绘，gpui 的 `paint_glyph` 无加粗参数，sink 把非零 `font_embolden` 转为偏移双绘 | rword gpui spec §5.4 降级表 + rmark renderer 实现 |
| D-4 | 缩放：内核 `scale_factor` 恒 1.0，masonry / gpui 以逻辑 px 工作并自行施加显示缩放；滚轮 `PixelDelta / ctx.scale_factor()`；gpui 窗口 scale 变化不改内核 | rword 两线同款（各有 `scale_factor_stays_one` 测试） |
| D-5 | **只读适配器面**：`accepts_text_input = false`（不启动 IME 会话）、无剪贴板端口、无 zoom、无打印；Ctrl+C 写**纯文本**到平台剪贴板（masonry `set_clipboard` / gpui `ClipboardItem::new_string`）；`text/markdown` 风味与粘贴留给二期编辑 | 一期范围 |
| D-6 | **图片**：宿主的 `ImageLoader` 同步读文件（相对宿主设定的 base 目录）推进共享收件箱 `Arc<Mutex<Vec<(url, Result<Vec<u8>, String>)>>>`；widget / element 在 `component.render()` 之后排水 `provide_image`，下一帧显示 | `request()` 在 `render()` 内被调用，拿不到 `&mut component` |
| D-7 | 命令队列在 xilem adapter：`MarkdownCommand::{Component(Arc<dyn Fn(&mut MarkdownComponent) + Send + Sync>), Copy}`；gpui 线不用队列，宿主经 `GpuiMarkdownHandle` 直接 `entity.update(cx, ..)` | rword 两线同款（gpui spec A4） |
| D-8 | CI：`rust.yml` 增 `adapter-lines` job（windows-latest：两线 `cargo check` + `cargo test`）；Linux sweep 排除 `rmark-gpui-view` / `rmark-gpui-app`（x11/wayland 系统库），xilem 两 crate 留在 sweep 内 | rword `rust.yml` 现状 |
| D-9 | 宿主 GPU 预检：xilem-app 移植 rword `preflight_gpu`（拒绝 WARP 软件适配器，弹窗后退出）；gpui-app 依赖 gpui 自身的失败路径 | rword 同款 |

## 附录 E：Phase 2 编辑线决议（2026-12-30，写 Plan D 时对照 rword 三条适配线的输入实现核实后）

Phase 2 拆三份：**Plan D** 编辑内核 + 源码模式可编辑（三条适配线）、**Plan E** 结构化变换 + 实时预览 + 所见即所得、**Plan F** `rmark-file` + 格式化 + 外部修改。§5.12 的规则不变；以下是 §5.12 没写到、Plan D 必须定的。

| # | 决议 | 依据 |
|---|---|---|
| E-1 | `rmark-editor`（第 5 层）只放三样东西：`TextEdit`、`History`（undo 组 = 反向 `TextEdit` 列表 + 合并规则）、光标运动纯函数（字符 / 词 / 行 / 文档首尾）。它不持有文本——文本在 `rmark_doc::Source`，编辑器是"对 Source 的操作集" | 源码即真相；避免第二个真相对象 |
| E-2 | **Plan D 里编辑是源码模式的能力**：`set_editable(true)` 自动切到 `Mode::Source`；渲染模式下编辑随 Plan E 的实时预览 / 所见即所得一起到来。源码模式下行与源码 1:1，插入符几何 = `rect_of(cursor)`，无需新几何 | §8 Phase 2 顺序：Source 可编辑 → LivePreview → WYSIWYG |
| E-3 | `Key` 扩展：`Char(char)`、`Enter`、`Backspace`、`Delete`、`Tab`、`Escape`（保留 A / 方向 / Page / Home / End）；`ViewEvent` 加 `ImePreedit { text, cursor }`、`ImeCommit { text }`、`Paste { text }`——与 rword 同形，三条适配线的翻译表可移植 | rword `event.rs` 形状 |
| E-4 | 插入符与闪烁：`Chrome.caret: Option<Rect>`，500 ms 翻转由组件 `tick_blink()` 驱动，`needs_frame()` 在可编辑且聚焦时返回 `At(下次翻转)`。Web 线的定时循环天然处理 `At`；原生两线在 `At` 期间请求动画帧（vsync 节拍，只在插入符可见时发生——rword 同款） | §5.5 按需循环；rword `FrameNeed` 机制 |
| E-5 | 预编辑（IME 组合中文字）：组件持有 `preedit: Option<String>`，**不重排版**；`LayoutEngine::shape_preedit(text) -> PlacedLine` 单行无换行，渲染 chrome 把它画在插入符处并加下划线 | rword `PreeditLayout` 同款；避免每击键全量重排 |
| E-6 | dirty 与 undo：`apply` 使 `revision += 1`，`is_dirty = revision != saved_revision`（已有）。合并规则：同一位置 500 ms 内连续键入 → 一个 undo 组；Backspace/Delete 连按同理；替换选区、粘贴、IME 提交、撤销后的新编辑各自成组。`reload(text)`：替换源码、清空历史、标记干净 | §5.12 "undo = 反向 TextEdit + 合并"；rword input-group spec |
| E-7 | IME 策略按线照抄 rword：Web = 透明 `<textarea>` 层（compositionstart/update/end + beforeinput 的 CJK 降级原子提交，每帧按 `caretRect` 定位）；xilem = masonry `accepts_text_input` 启动会话 + `TextEvent::Ime` + `set_ime_area(插入符)`；gpui = `EntityInputHandler` + `ImeBridge`（拉→推），**普通字符只走 input-handler 通道**，按键通道只传命名键与快捷键（rword review C1：双通道会双插） | rword 三线已验证的实现 |
| E-8 | 剪贴板：复制已有；`cut` = 复制 + 删除选区；`paste` 一期**只接纯文本**（`ViewEvent::Paste { text }`），markdown / HTML 风味留给 Plan E/F | 范围 |
| E-9 | `editing` feature 贯通：`rmark-component/editing = ["dep:rmark-editor"]`，三条适配线各自转发 feature；SDK `/view` 构建（`--no-default-features`）天然不含编辑；`RmarkEditor` 类型只在完整入口出现；无 feature 时 `set_editable(true)` 仍返回 false | §5.14 |
| E-10 | 编辑后保持插入符可见：每次编辑 / 光标运动后 `scroll_y` 钳到让插入符矩形落在视口内（上下各留 40 px）；Shift + 方向 / Home / End 扩展选区；Ctrl + Left/Right 按词（ASCII 空白边界）移动 | 常规编辑器行为 |
| E-11 | 每击键管线 = `String::replace_range` → 重建行索引 → 全量重解析（毫秒级）→ 源码模式按行块缓存重排版 → 只重画。spec §6.2 的"击键到上屏 ≤ 16 ms（1 MB）"在本 plan 用 bench 钉 | §5.4 块缓存；§6.2 |

## 附录 F：Phase 2 结构化变换与渲染模式编辑决议（2026-12-30，写 Plan E 时对照 Plan D 落地后的编辑管线核实后）

| # | 决议 | 依据 |
|---|---|---|
| F-1 | **变换库在 `rmark-editor::transforms`**：纯函数 `(doc: &Document, text: &str, target, args) -> Vec<TextEdit>`，针对**当前文本**计算；`rmark-editor` 为此新增对 `rmark-doc` 的依赖（第 5 层依赖第 1 层，合规）。组件按 `range.start` **降序**依次施加（后面的编辑不影响前面的偏移），反向编辑作为**一个** undo 组记录（`GroupKind::Transform`，永不合并） | §5.12 "结构化操作 = 源码变换"；§4.4 最小写入 |
| F-2 | **最小写入规则（每个变换的精确语义）**：加粗 = 包 `**`（段落内既有 `__` 则用 `__`）；选区整个落在同一 Strong 内 = 去掉那两个定界串；代码 = 反引号串长 = 选区内最长反引号串 + 1（首尾为反引号时补空格）；链接 = `[选区](url "title")`，空选区 → `[](url)` 光标在括号内；标题 = 只替换块首行的 `#` 串（setext 标题改成 ATX 并删下划线行——"编辑了的块可重写"）；列表 = 前缀 `- `/`1. `/`- [ ] `（紧邻同类列表则沿用其 marker 与起始编号），续行按 marker 宽度缩进，取消 = 去掉各行前缀；引用 = 每行加 `> `，取消 = 去掉；代码块 = 用围栏包住目标（围栏长 = 内容最长反引号串 + 1，≥3）+ 语言标注；分隔线 / 图片 = 在块边界 / 光标处插入；表格 = 新建 `\| a \| b \|` 骨架，加行 = 追加一行空单元，加列 = 每行追加一个单元（含分隔行），删行 / 删列 = 删该行 / 该列单元——**从不重排对齐** | §4.4 "编辑 = 最小写入，格式化 = 显式命令"（格式化在 Plan F） |
| F-3 | **块级编辑语义**（Enter / Backspace / Delete / Tab 在块边界）：Enter 在列表项内 = 新建同 marker 项（有序则编号 +1）、在引用内 = `> ` 续行、在代码块内 = 裸换行、在段落内 = 新段落；Shift+Enter = 软换行；空列表项上 Enter = 退出列表；块首可见偏移上 Backspace / 块尾 Delete = **与前/后块合并**（删除分隔空行与对方块的前缀：marker / 缩进 / `>` / `#`）；列表项内 Tab / Shift+Tab = 缩进 / 反缩进 marker 宽度（深度 0 反缩进 = 去掉 marker 变段落） | Typora / Obsidian 的用户预期 |
| F-4 | **三种模式的排版策略**：`Rendered`（按树排；可编辑时即所见即所得）、`Source`（按行排；Plan D）、新增 `LivePreview`（按树排，但**焦点块**——光标 / 选区起点所在的顶层块——按源码行排）。焦点经 `LayoutOptions.focus: Option<Range<usize>>` 传入，块缓存键带 `is_focus` 标签；焦点在块间移动只重排两个块 | §5.4 "模式是一排版策略"；Typora 形态 |
| F-5 | **渲染模式下编辑只落在可见偏移**：左右移动到块内下一个 / 上一个可见边界（`visible_ranges`），到块边则进入相邻块最近的可见边；Home/End = 所在视觉行的首 / 末可见偏移；Backspace/Delete 删除前 / 后一个可见簇，**绝不吞标记符**；在标记符处输入吸附到最近可见边界。`hit_test` 本来就只返回可见 cell 的偏移 | 所见即所得的基本契约 |
| F-6 | `set_editable(true)` **不再强制切到源码模式**（Plan D 的 E-2 约束解除）：三种模式都可编辑；模式由宿主显式选择（SDK `mode` 选项 / 命令）。`apply` 在 `Rendered` 且不可编辑时仍拒绝 | 三模式齐备 |
| F-7 | 工具栏需要**格式状态**：组件新增 `FormatState { bold, italic, strike, code, link, heading, list, task, quote, code_block, in_table }`，光标 / 选区变化时 `on_format_change` 回调；三条适配线各自转发为动作 / 事件 / 回调 | rword `FormatState` / `on_format_change` 同款 |
| F-8 | 变换正确性用**表驱动测试**钉死：夹具文本 + 选区 → 精确的结果文本（字符串相等）+ "目标块之外的每个字节不变"性质；每个变换至少一例沿用已有风格（marker / 缩进 / tight）、一例嵌套 | §2 反目标："保存后用户没碰的字节变了" |
| F-9 | 黄金摘要增加 `live-preview` 行（焦点 = 每个夹具首个段落的偏移 0）；`Rendered` / `Source` 基线不变 | §6.1 |
| F-10 | 显式格式化（表格对齐、列表 marker 统一）与 HTML → markdown 粘贴留在 Plan F；Plan E 不碰 | 范围 |

## 附录 G：Phase 2 收口决议（2026-12-31，写 Plan F 时对照 Plan E 落地后的接口核实后）

| # | 决议 | 依据 |
|---|---|---|
| G-1 | **`rmark-file` 是原生适配器（第 7 层，`notify` 6 + std::fs）**：`FileDoc { path, bom: bool, eol: LineEnding, text }`，读时剥离 BOM、**原样**保留行尾与末尾换行；写时按 `bom`/`eol` 还原。`AutoSave`（防抖 + 以 `is_dirty()` 为准）与 `Watcher`（notify 事件 → 防抖 → 宿主回调）是纯策略对象，可脱机单测。Web 侧是 SDK 的 `./file` 入口（File System Access API，降级 `<input type=file>` / 下载），**无文件监听** | §5.11 "文件策略在宿主"；浏览器没有监听 |
| G-2 | **外部修改 = 三方差分合并**：组件在 `load_source` / `reload` / `mark_saved` 时快照 `saved_text`；`reload_merge(new_text)` 用 `similar` 按行做两次差分——`saved→current`（本地改动）与 `saved→incoming`（外部改动），**两者都在 saved 坐标系里比对**（不依赖 History 追踪范围）：有重叠或相邻（1 行边距）→ `Conflict`，文本不动；否则把外部改动按累计行位移映射到 current 坐标，作为一个 undo 组施加，返回 `Merged`。不脏时直接 `reload` 返回 `Reloaded`。宿主据 `is_dirty()` 与 `ReloadOutcome` 决定：冲突 → 重新加载 / 保留（保存时覆盖）/ 另存 | §5.11 "干净 → 静默重载；脏 → 交宿主；非重叠自动合并原理上免费"——现在兑现 |
| G-3 | **显式格式化** `rmark-editor::format`：`FormatOptions { tables, lists, emphasis }`（默认全开）。表格：每行统一为 `\| a \| b \|` 形态、单元格按列最大宽度补空格对齐、分隔行按对齐方式 `---` / `:--` / `--:` / `:-:` 补足同宽；列表：同一列表内 marker 统一为首项的字符、有序列表**顺序重编号**；强调：`__`→`**`、`_`→`*`。**不变量：格式化前后 `Rendered` 排版摘要相等**（只改空白与定界符，不改语义）。作用域：`format_block(at)` / `format_document()`；组件以 `GroupKind::Format` 一个 undo 组施加 | §4.4 "格式化是显式命令" |
| G-4 | **HTML → markdown 粘贴**：新 crate `rmark-html`（第 2 层，与 parser 平级，零工作区依赖）：`to_markdown(html) -> String`，输出 CommonMark + GFM 表格，行尾 `\n`。实现基于 `html5ever` + `markup5ever_rcdom`（纯 Rust、可编译 wasm32），自写标签子集转换（p / h1–h6 / ul / ol / li / blockquote / pre>code（lang 取 `language-x`）/ code / strong,b / em,i / del,s / a[href] / img[src,alt] / br / hr / table 系列 / div,span 透明；其余取文本）。`ViewEvent::Paste { text, html: Option<String> }`；组件策略：`html` 存在且转换结果非空且 ≠ `text` → 用 markdown，否则用 `text`；行尾归一到文档主导行尾。feature `html-paste` 默认开；若 wasm 体积棘轮超标，默认改关并在 SDK 完整构建显式开 | §2 后期项 "`rmark-html`（粘贴 HTML → markdown）"；体积门 §3 |
| G-5 | **原生剪贴板 HTML 读取**：Windows 下 `rmark-component::clipboard_html`（`clipboard-win` 5，`cfg(windows)`）读 `HTML Format` 并剥 CFHTML 包络（移植 rword `cfhtml`）；xilem 的 `ClipboardPaste` / gpui 的粘贴动词在转发前经此端口补 `html`；非 Windows 纯文本。Web：`paste` 事件读 `text/html`，`paste()` 方法经 `navigator.clipboard.read()` 的 `text/html` 条目 | rword 剪贴板端口同款位置（下沉 component） |
| G-6 | 宿主保存策略：三个参考宿主都做 **打开 / 保存 / 另存为 + 可选自动保存（防抖）+ 外部修改处理**（原生走 `Watcher`，脏时 rfd 对话框三选一；Web 无监听，仅 `beforeunload` 守卫 + 手动保存 + 自动保存到已打开的文件句柄） | 参考宿主应展示库的全部能力 |
| G-7 | Plan F 完成即 **Phase 2 收口**：AGENTS / README / 设计文章 06 同步；xtask 分层表加 `rmark-html`（第 2 层）；`FORBIDDEN_DEPS` 加 `("rmark-html", "pulldown-cmark")`（HTML 转换不依赖 markdown 解析器）、`("rmark-file", "rmark-layout")` | 工程约定 |
