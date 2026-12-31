# rmark Phase 3 设计：PDF 导出、SVG、扩展语法层、发布

> 日期：2026-12-31 · 状态：**r2，审稿后修订，待项目所有者批准** · 素材：2026-12-31 规划对话 + 独立审稿（8 问，决议见各节"审稿修订"）；上位 spec = `2026-12-29-rmark-architecture-design.md`（r3 + 附录 A–G）。Phase 1（内核 / Web / 原生两线）与 Phase 2（编辑内核 / 结构化变换 / 文件与格式化）已全部落地（`main` @ `c6ded3c`）。

## 1. 定位与为什么

Phase 1 让 rmark 能看，Phase 2 让它能改。Phase 3 回答"它能交出什么、能被谁用"：

- **PDF 导出**：markdown 文档最常见的交付物。rmark 已经有"一套排版、多个 sink"的 Scene IR 管线（§5.5），缺的只是分页和一个 PDF sink——这是 rword 已验证过的路（`rword-export`：`PdfPageSink: imaging::PaintSink` → krilla，矢量文本、字体子集嵌入、确定性字节；审稿核实：该 sink 只消费 Scene，字体与反向 cmap 都取自 Scene 内的 `FontData`，不耦合 rword 布局类型，可平移）。
- **SVG**：技术文档里大量矢量图。rmark 一期图片只支持位图（§5.8）；而且 CPU 回退路径画不了位图（附录 B-11）——SVG 若走矢量 Scene IR，反而在所有 sink（GPU / CPU / PDF）上都能画。
- **扩展语法层**：GitHub alerts（`> [!NOTE]`）是 GFM 的一部分，pulldown-cmark 一个开关就支持，rmark 没开；`:::` 容器指令是 VitePress / MkDocs / Pandoc 生态的通用扩展，文档工具宿主必然要问。
- **发布**：三个参考宿主都能跑之后，外部宿主只能走 git 依赖；npm SDK 没发过版。发布是对外承诺，必须是有意识的决定。

## 2. 目标 / 非目标 / 反目标

### 目标
- `rmark_export::to_pdf(text, &PdfOptions, &mut ExportEngine) -> Result<Vec<u8>>`：A4 / Letter、页边距、页脚页码；文本可选（矢量字形）、字体子集嵌入、位图与 SVG 嵌入；**确定性字节**。Web 线 `exportPdf()`（完整构建、体积允许时）、三宿主"导出 PDF"。
- SVG 图片：`![x](d.svg)` 在三条线（含 CPU 回退）和 PDF 里以矢量渲染，DPR 无关清晰；SVG 内文字转路径。
- 扩展语法：`ParseOptions` 新增 `gfm_alerts`（默认开）与 `containers`（默认开）；`Block::Container` 统一承载 alerts 与 `:::` 指令；主题 token 控制外观；`:::details` 渲染为带标题的展开块（只读态展开）。
- `rmark-tauri-app`：web-app 的桌面壳（Windows 安装包）。
- 发布：npm `@office-rs/rmark`（含 `/view`、`/file` 入口）与 **无 git 依赖的 crate 子集** 上 crates.io，版本 lockstep，CI 发布工作流，CHANGELOG。

### 非目标
- PDF：PDF/UA 无障碍、超链接注解与目录书签（留 Phase 4）、页眉、双面 / 奇偶页、竖排、数学公式、**渐变 / 蒙版 / pattern 的矢量输出**（PDF 里渐变降级为首色纯色，带 `ExportWarning`）。
- SVG：SVG 动画、SVG 内外部资源（`<image href="http://…">`）、SVG 字体嵌入（文字一律转路径）；蒙版 / filter 在所有 sink 上丢弃并告警。
- 扩展语法：自定义指令注册 API（宿主定义新 `:::` 种类）、Mermaid / KaTeX、wiki 链接、定义列表；`toggle_container` 变换（Phase 4）。
- 发布：Maven / PyPI 绑定（rmark 没有 convert 线）；`rmark-layout` / `rmark-component` / adapter 上 crates.io（见 §3 的 git 依赖约束）。

### 反目标（技术上成功也算失败）
- PDF 里文本不可选、字体未嵌入（换机器打开变成方框）、同一输入两次导出字节不同。
- SVG 在 CPU 回退路径上显示为空白 / 占位。
- 容器指令改变了容器之外任何一个字节（源码即真相）；alerts 开关让既有黄金夹具的摘要移动（夹具里没有 alerts，摘要不得变）。
- 发布后需要撤回 / 覆盖已发布版本。

## 3. 约束

- **crates.io 不接受 git 依赖**。`rmark-layout` → `office-rs-fonts`（git rev，且其清单是 `publish = false`，"发布面待 phase 5 决定"）；`rmark-xilem-view` → `xilem`（git rev）。因此当前**可发布**的只有 `rmark-doc`、`rmark-parser`、`rmark-theme`、`rmark-highlight`、`rmark-editor`、`rmark-html`；`rmark-layout` / `rmark-renderer` / `rmark-export` / `rmark-component` / adapter / `rmark-file` / `rmark-wasm-digest` / 宿主**暂不发**。发布范围据此定（§5.5）。**这是家族级依赖项：office-rs-fonts 是否上 crates.io 由所有者决定，不在本 spec 内裁决。**
- **确定性**：PDF 走 krilla 0.8（`features = ["pdf"]`，与 rword 同版）；导出字体世界**永不读系统字体**（见 §5.1 审稿修订）；同（字体状态，输入）→ 同字节是验收基础。
- **Scene IR 是唯一来源**：PDF 页 = 分页切片后逐页构建的 `imaging::record::Scene`，经移植自 rword 的 `PdfPageSink` 写入 krilla；不另写一套 PDF 排版。
- **分层铁律不松动**：`("rmark-layout", "imaging")` 仍在禁表——layout 只记 SVG 的内在尺寸，矢量 Scene 的转换与缓存放 renderer（§5.2 审稿修订）。
- **wasm 体积**：krilla（PDF）、usvg（SVG）与 html5ever（Plan F）都进 full 构建；每引入一个都要过 `cargo xtask wasm-size`，预算仍是 rword 基线 9,687,331 B，**不重立基线**；超预算则按 §5.1 的优先级砍 feature（`html-paste` → `svg` → `pdf-export`）。
- **pulldown-cmark 0.13.4**：`Options::ENABLE_GFM`（blockquote tags）→ `Tag::BlockQuote(BlockQuoteKind::{Note, Tip, Important, Warning, Caution})`；本版无自定义扩展点——`:::` 容器必须在 pulldown 之外做（§5.3）。
- 家族约定全部继续有效（分层、目标门控、英文注释、无 AI 署名、黄金摘要不得无关移动、测试文件位置、`-j 2`）。

## 4. 方案比较

### 4.1 PDF 分页

| 方案 | 取舍 |
|---|---|
| **A. 连续排版 + 页切片（选定）** | 复用现有 `DocumentLayout`（内容宽 = 页宽 − 边距），`paginate` 把块 / 行 / 表格行按 y 分配到页；只在导出时做，不影响交互排版；页内几何与屏幕完全一致。 |
| B. 独立的分页排版引擎（rword 的 paper-on-desk） | 页感知的排版能做页眉 / 浮动 / 分节——rmark 不需要；等于再写一个 layout。 |
| C. HTML → 打印 CSS（浏览器打印） | 不是库，不跨目标，排除。 |

### 4.2 PDF sink

| 方案 | 取舍 |
|---|---|
| **A. 移植 rword `PdfPageSink`（Scene → krilla）（选定）** | 矢量文本 + 子集字体 + 确定性；rword 已踩平的坑（clips、合成、字形定位）一并带过来。审稿核实其 `PaintSink` 实现只取 Scene 内 `FontData`，可平移。**能力与 rword 对齐：Solid + Image；渐变 / 蒙版 / filter 丢弃并告警。** |
| B. vello_cpu 栅格成位图页再嵌 PDF | 实现最短，但文本不可选、体积大、DPR 绑定——违反反目标，排除。 |

### 4.3 SVG

| 方案 | 取舍 |
|---|---|
| **A. usvg → imaging Scene（矢量）（选定）** | 全 sink 可画（含 CPU 回退与 PDF）、DPR 无关；usvg 把文字转路径、filter 扁平化；**渐变保留**（imaging 支持 Gradient brush，vello / vello_cpu 能画）——只有 PDF sink 不支持渐变（§4.2）。实现 = 把 usvg 的 group / path / fill / stroke / gradient / image 映射到 imaging 命令。 |
| B. resvg 栅格化成 RGBA 走位图路径 | 最省事，但 CPU 回退路径画不了位图，PDF 里是位图，DPR 大了就糊。 |
| C. 不支持 | 技术文档场景不可接受。 |

### 4.4 扩展语法

| 方案 | 取舍 |
|---|---|
| **A. 预处理层识别 `:::` 容器 + 内层递归解析；alerts 走 pulldown 开关并归一为同一种 `Container` 块（选定）** | 不碰 pulldown 内部；偏移全部绝对；alerts 与 `:::note` 共用排版 / 渲染 / 主题 token / 编辑语义。 |
| B. fork pulldown-cmark 加容器语法 | 维护成本高，与上游 rev 钉死策略冲突。 |
| C. 只做 alerts，不做 `:::` | 宿主下一个需求就是 `:::`，现在一起设计便宜得多。 |

### 4.5 发布

| 方案 | 取舍 |
|---|---|
| **A. 发布"可发子集" + npm SDK，其余等 office-rs-fonts 上 crates.io（选定）** | 现在就能给外部宿主一个稳定版本号；SDK 的 wasm 已包含全部内核，npm 用户不受限；Rust 侧用 git 依赖的宿主不受影响。 |
| B. 全部等 | 发布无限期挂在家族决策上。 |
| C. 把 office-rs-fonts 一起发上 crates.io | 正确但超出 rmark 的裁决权（它是共享 crate，rword 也在用）；作为依赖项上报。 |

## 5. 设计

### 5.1 PDF 导出

```rust
// rmark-layout
pub enum PageSize { A4, Letter, Custom(f32, f32) }                  // px（96 dpi 基准：A4 = 794 × 1123）
pub struct Margins { pub top: f32, pub right: f32, pub bottom: f32, pub left: f32 }   // Default: 96 / 72 / 96 / 72
pub struct PageSpec { pub size: PageSize, pub margins: Margins }
pub struct PageSlice { pub index: usize, pub items: Vec<SliceItem>, pub footer: Option<FooterSpec> }
pub enum SliceItem { Block { block: usize, y: Range<f32> }, TableRow { table: usize, row: usize, y: Range<f32> }, CodeLine { block: usize, line: usize, y: Range<f32> } }
pub struct PaginatedLayout { pub pages: Vec<PageSlice>, pub content_width: f32, pub page_height: f32 }
pub fn paginate(layout: &DocumentLayout, spec: &PageSpec, theme: &Theme) -> PaginatedLayout;
// rmark-export
pub struct PdfOptions { pub spec: PageSpec, pub theme: Theme, pub parse: ParseOptions, pub page_numbers: bool, pub title: Option<String>, pub images: ImagePolicy }
pub enum ImagePolicy { Placeholders, Embedded }
#[derive(Debug, Clone, PartialEq, Eq)] pub enum ExportWarning { BlockTallerThanPage { block: usize }, SvgGradientFlattened { url: String }, SvgMaskDropped { url: String }, ImageMissing { url: String } }
pub enum ExportError { Parse(String), NoFonts, Pdf(String) }
pub struct ExportEngine { /* LayoutEngine（FontLoader::new_wasm 语义：无系统字体）+ 图片存储 url → ImageData / SVG 字节 */ }
impl ExportEngine {
    pub fn new() -> Self;                                                   // 任何目标都不做系统字体发现（确定性）
    pub fn register_font(&mut self, bytes: Vec<u8>) -> bool;  pub fn register_font_file(&mut self, path) -> io::Result<bool>;  pub fn registered_families(&self) -> Vec<String>;
    pub fn provide_image(&mut self, url: &str, bytes: Vec<u8>) -> bool;    // 与 MarkdownComponent::provide_image 同语义（位图解码 / SVG 解析）
}
pub fn to_pdf(text: &str, opts: &PdfOptions, engine: &mut ExportEngine) -> Result<Vec<u8>, ExportError>;
pub fn to_pdf_with_warnings(text: &str, opts: &PdfOptions, engine: &mut ExportEngine) -> Result<(Vec<u8>, Vec<ExportWarning>), ExportError>;
pub fn to_html(text: &str, opts: &ParseOptions) -> String;                // 既有
```

- **分页规则**：页内容宽 = 页宽 − 左右边距（忽略主题 `max_content_width`，它属于屏幕）；先按屏幕规则做全量 `Rendered` 排版（宽度 = 内容宽），再按 y 切片：块整体落在页内 → 整块；块跨页 → 文本块在**行边界**切、表格在**行**切、代码块在**行**切、列表在**项**切、引用 / 容器在子块切、图片 / 分隔线 / 标题不切（整体移到下一页）；**keep-with-next**：标题落在页底时连同下一块的首行一起移到下页；单块高于整页允许在页内连续切并记 `BlockTallerThanPage`。页脚页码 `n / total`。
- **渲染**：每页建一个 `Scene`：`push_fill_clip(页内容区)` → 对切片项重放对应块的绘制（复用 `rmark_renderer::blocks` 的逐块函数，加 y 平移 `page_top - slice.y0`）→ `pop_clip` → 页脚；`pdf_from_page_scenes(&[PageScene], &PdfConfig)`（移植 rword：`PdfPageSink` 写入 krilla 页，字体子集嵌入，图片嵌入）。SVG 在页 Scene 里是矢量（§5.2），sink 遇 Gradient brush → 首色纯色 + `SvgGradientFlattened`，蒙版 / filter → 丢弃 + `SvgMaskDropped`。
- **可对账（审稿修订，谓词重定义）**：对账对象是**归一化命令流**——测试辅助 `tests/scene_fold.rs` 把一个 Scene 折叠成有序列表：剥掉 clip 包装、把 y 平移归零（页 `page_top - slice.y0` 反向施加）、字形按（字体内容哈希，glyph id，x，y）比较、填充 / 描边按（平移后几何，brush）比较；断言：所有页的折叠流 == 一次性 `build_scene` 的折叠流按 y 区间过滤（被切的块在两页里各出现其区间内的部分，合起来等于整块）。rword `sink_counts.rs` / `replay_consistency_tests.rs` 是模板。
- **字体世界（审稿修订）**：`ExportEngine` 自持注册表（不与交互实例共享、不读系统字体）；web 线上 `registerFont` / `registerFontSlice` **同时**喂组件和 `thread_local` 的导出引擎（同一份字节，无需桥接 FontStack）；native 宿主导出前自己注册（参考宿主把打开文档时用的字体注册进引擎）。未注册任何字体 → `ExportError::NoFonts`。
- **图片（审稿修订）**：`ExportEngine::provide_image` 是唯一入口；`ImagePolicy::Embedded` 时缺图记 `ImageMissing` 并画占位。Web：`exportPdf(optsJson) -> Vec<u8>` 同步；SDK 的 `exportPdf(opts?)` 先 `await ensureImages()`（经 `imageUrls()` + 宿主 loader 把字节 `provideImage` 给导出引擎），再调 wasm。
- **wasm 交付形态（审稿修订）**：feature `rmark-export/pdf-export`（默认开）→ 完整构建有 `exportPdf`，`/view` 构建（`--no-default-features`）没有；体积按 §3 优先级砍。Plan G 第一个任务是 spike：krilla 0.8 在 wasm32 上能否构建、full wasm 多大、确定性是否成立——不过关就把 web 线 PDF 砍成"宿主用原生 / 服务端导出"并记录。
- **确定性**：krilla 字节确定性 + 字体注册顺序固定 + PDF 元数据默认不含 CreationDate（`PdfOptions` 不提供时间字段）。

### 5.2 SVG

```rust
// rmark-component（images.rs）：ImageLoader 对 .svg 请求走同一条 request → 宿主回 provide_svg
impl MarkdownComponent { pub fn provide_svg(&mut self, url: &str, bytes: &[u8]) -> bool; }
// rmark-renderer（新 svg_store.rs）：SvgStore { url → SvgImage { scene: imaging::record::Scene, width, height } }；usvg 解析、尺寸、失败状态都在这里
// rmark-layout（image.rs）：只记内在尺寸（复用 image_sizes 注册）——layout 不碰 imaging
// build_scene(.., images, svgs: &SvgStore)：图片为 SVG → scene.append_transformed(&svg.scene, translate(dst) * scale(fit))
```
- usvg 配置：`text_to_paths`（SVG 文字转路径，不嵌字体）；fontdb 只含导出引擎 / 组件注册的字体（确定性）；映射：`Group`（transform / opacity / clip-path）→ `push_group` / clip，`Path`（fill / stroke / gradient / pattern）→ `fill` / `stroke`（pattern → 首色 + 告警），`Image`（内嵌位图）→ `Brush::Image`；filter / mask → 丢弃 + 告警。feature `svg`（默认开）。
- CPU 回退路径：vello_cpu 画不了 image brush，但能画矢量 Scene → **SVG 在 CPU 路径可显示**（验收项）。黄金摘要不受影响（layout 只见尺寸）。
- 导出引擎的 `provide_image` 对 SVG 字节同样解析进自己的 `SvgStore`（renderer 的两个调用方各自持有 store）。

### 5.3 扩展语法层

```rust
// rmark-parser
pub struct ParseOptions { /* 既有 */, pub gfm_alerts: bool /* 默认 true */, pub containers: bool /* 默认 true */ }
pub struct ParseWarning { pub span: Range<usize>, pub kind: ParseWarningKind }   pub enum ParseWarningKind { UnclosedContainer, .. }
pub fn parse_with_warnings(source: Source, opts: &ParseOptions) -> (Document, Vec<ParseWarning>);   // parse() = 丢弃警告
// rmark-doc
pub enum ContainerKind { Note, Tip, Important, Warning, Caution, Details, Generic }
pub fn container_kind_from_name(name: &str) -> ContainerKind;   // "note"|"tip"|"important"|"warning"|"caution"|"details"（大小写不敏感）；其它 → Generic
pub struct Container { pub kind: ContainerKind, pub name: String, pub classes: Vec<String>, pub attrs: Vec<(String, Option<String>)>, pub title: Option<String>, pub blocks: Vec<Node<Block>>, pub open_line: Range<usize>, pub close_line: Option<Range<usize>> }
pub enum Block { /* 既有 */, Container(Container) }
```
- **alerts**：`ENABLE_GFM` 开 → `Tag::BlockQuote(kind)` 映射为 `Container { kind, name: kind 的小写名, title: None, blocks }`；`gfm_alerts` 关 → 保持 `BlockQuote`。既有黄金夹具没有 alerts → 三模式摘要不变（测试钉）。
- **`:::` 容器**：`rmark-parser::containers` 预扫描——逐行识别 `^:{3,}\s*<name>(\s+\.[A-Za-z0-9_-]+)*(\s*\{attrs\})?\s*$` 为开（attrs 与 heading attributes 同形 `{key="v" key2}`；`:::details 标题文本` 的首个空格后文本为 `title`），同长度或更长的 `^:{3,}\s*$` 为关（栈式嵌套）；开行到闭行之间的文本递归 `parse` 并加基偏移；闭行缺失 → 容器延伸到文件尾 + `UnclosedContainer`。容器之外的文本原样交给 pulldown——**预处理只增加 `Container` 节点，不改任何字节**。
- **排版**：`BlockContent::Container { border: Rect, title: Option<PlacedLine>, children }`：左边框 + 内边距 + 可选标题行（alerts 用 kind 名作标题）；子块缩进。**渲染**：`theme.colors.container_{note,tip,important,warning,caution}_{border,bg,title}` + `container_generic_*`；`Details` 标题前的三角用 **path 画**（不依赖字形子集；审稿建议采纳）。**源码模式 / 实时预览**：开闭行按源码行排；焦点在容器内任一子块时整个容器按源码排（容器是一个顶层块，Plan E 规则直接适用）。
- **编辑语义（审稿修订）**：容器子块在 F-3 的 Enter / Backspace / Delete / Tab 下与普通块一致（子块内的 Enter 续列表等照旧）；**围栏行不参与合并 / 退出**：第一个子块的首可见偏移上 Backspace 且容器内无前兄弟 → 无操作；最后一个子块末 Delete 且无后兄弟 → 无操作；`join_blocks` 永不跨越围栏行。`FormatState` 加 `container: Option<ContainerKind>`；`outline` / `hit_test` / `selected_text` / `format_*` 自然递归子块。表驱动测试为容器加三例（子块内 Enter、容器首子块 Backspace 无操作、`format_document` 不动围栏行）。
- **HTML 导出（审稿修订）**：`to_html` 改为基于 `Document` 的 writer（`rmark-export::html_writer`），支持容器 / alerts / 脚注。验收口径是**语义等价 + 自有黄金 + 已知差异列表**，不是逐字节相同：测试对每个黄金夹具比较 writer 输出与 `rmark_parser::to_html`（pulldown 直通，保留作对照基准），无扩展 / 无脚注 / 无行内 HTML 的夹具要求逐字节相同，其余把差异（脚注回跳、checkbox 形态）列入 `docs/design/` 的已知差异表。

### 5.4 tauri 壳

`crates/tauri-app`（`src-tauri`，Tauri 2）：直接挂载 `crates/web-app` 构建产物（rword 同款"单源双壳"）；`tauri.conf.json` 指向 `../web-app/dist`；CI `release-tauri.yml`（Windows NSIS + MSI，rword 同款）；已知陷阱：`gpu-allocator` ↔ `windows` crate 版本 vs Tauri pin（rword `Cargo.toml` 注释有处理方法）。功能与 web-app 完全一致，文件 IO 走 web-app 已有的 File System Access API（WebView2 支持）。

### 5.5 发布

| 面 | 内容 | 版本 |
|---|---|---|
| npm | `@office-rs/rmark`（`.` / `./view` / `./file` 入口，wasm 已含全部内核） | lockstep |
| crates.io | `rmark-doc`、`rmark-parser`、`rmark-theme`、`rmark-highlight`、`rmark-html`、`rmark-editor`（`rmark-corpus` 不发） | 与 npm 同版本号 |
| 暂不发 | `rmark-layout`、`rmark-renderer`、`rmark-export`、`rmark-component`、三条 adapter、`rmark-file`、`rmark-wasm-digest`、宿主 | 等 office-rs-fonts 上 crates.io（家族决策） |

- 首个公开发布版本：**0.2.0**（Phase 1 + 2 + 3 的能力面；0.1.x 留给内部 git 依赖阶段）。规则：已发布版本不可变；SDK API 变更按 rword 的 SDK 接口设计裁定（宿主语言惯例、三线同动词、不泄漏内核类型、英文 doc 注释）；CI `publish-sdk.yml`（wasm-pack ×2 + tsc + OIDC trusted publishers）与 `publish-crates.yml` 从 rword 移植；CHANGELOG.md 从 0.2.0 开始；README 安装片段改为 crates.io / npm。
- 发布前门禁：全量验证绿 + 黄金摘要无未归因移动 + wasm 体积 ok + 三个宿主手工验收清单（含本 phase 新项）。

## 6. 阶段划分（三份 plan）

- **Plan G — PDF 导出**：spike（krilla on wasm32：可构建 / 体积 / 确定性）；`PageSpec` / `paginate` / 分页规则 + 测试；`ExportEngine` / `provide_image` / `to_pdf_with_warnings`（移植 `PdfPageSink`，字体子集，确定性测试，`scene_fold` 对账）；web `exportPdf` + SDK `exportPdf`（含 `ensureImages`）；三宿主"导出 PDF"；bench（1 MB → PDF ≤ 1 s 目标）。
- **Plan H — SVG + 扩展语法**：`SvgStore`（usvg → imaging 映射）+ `provide_svg` + 三线渲染（含 CPU 路径）+ PDF（渐变降级 + 告警）；`ENABLE_GFM` alerts；`:::` 容器预处理 + `Block::Container` + 排版 / 渲染 / 主题 token + 编辑语义；`html_writer`（语义等价测试 + 已知差异表）；黄金夹具新增 alerts / 容器 / SVG 文件（既有夹具摘要不动）。
- **Plan I — tauri 壳 + 发布**：`tauri-app` + 发布工作流；版本号 0.2.0；CHANGELOG；README 安装片段；`publish-*` 工作流；发布演练（npm `--dry-run`、crates.io `--dry-run`）。

## 7. 验收标准

- PDF：同一输入两次导出字节相同；`pdftotext` 可提取文本、`pdffonts` 全部嵌入；A4 下 10 页文档的分页无标题孤行、无被裁的普通块；`scene_fold` 对账测试绿；1 MB 文档导出 ≤ 1 s（native）；含渐变 SVG 的 PDF 用首色、带警告（文档化）。
- SVG：含 SVG 的文档在 web（GPU 与 CPU 回退）、xilem、gpui、PDF 四处**几何与文字**一致显示（渐变：屏幕一致，PDF 首色）；DPR 2 下边缘清晰；SVG 内文字为路径。
- 扩展语法：`> [!NOTE]` 与 `::: note` 渲染一致；嵌套容器 3 层正确；未闭合容器有警告且不崩；既有黄金夹具三模式摘要全部不变；`html_writer` 语义等价测试绿、已知差异表入库。
- tauri：Windows 安装包装上后功能与 web-app 一致（手工清单）。
- 发布：dry-run 产物可安装、`cargo deny check` 绿、npm 包 `files` 只含 `dist/`。

## 8. 留给实现者

- `paginate` 切片数据结构的最终形状（按块索引 + y 范围 vs 复制几何）。
- `PdfPageSink` 移植时 rword `DisplaySink` 与 rmark `DocumentLayout` / `build_scene` 逐块函数的对接点。
- `scene_fold` 的折叠规则细节（描边宽度、虚线是否参与比较）。
- usvg 的 fontdb 在渲染器 / 导出引擎里的字体来源（只注册字体）。
- `:::` 属性解析的转义子集。
- 发布版本号是否跟家族其它成员对齐（rword SDK 0.3.x）。

## 9. 参考

- rword：`crates/rword-export/src/{pdf.rs, sink.rs, fonts.rs, pipeline.rs, lib.rs, sink_counts.rs, replay_consistency_tests.rs}`、`crates/tauri-app`、`.github/workflows/{publish-crates,publish-sdk,release-tauri}.yml`、`docs/agents/workflow.md`（发布流程与 lockstep）。
- 上位 spec：`docs/superpowers/specs/2026-12-29-rmark-architecture-design.md` §5.5（Scene IR）、§5.8（图片）、§5.10（导出）、附录 B-11（CPU 路径无位图）。
- krilla 0.8 文档；usvg 文档；pulldown-cmark 0.13.4 `Options::ENABLE_GFM`。
