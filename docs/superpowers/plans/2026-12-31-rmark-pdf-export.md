# rmark PDF 导出（Plan G）实施计划

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `rmark_export::to_pdf(text, &PdfOptions, &mut ExportEngine) -> Result<Vec<u8>>`：A4 / Letter、页边距、页脚页码；文本可选、字体子集嵌入、位图嵌入；**确定性字节**。Web 完整构建 `exportPdf()`（体积允许时，Task 1 的 spike 裁决）、三宿主"导出 PDF"。

**Architecture:** 连续排版 + 页切片（Phase 3 spec §4.1-A）：复用 `DocumentLayout`，`rmark_layout::paginate` 按 y 把块 / 行 / 表格行 / 代码行分配到页；渲染器按切片项逐页建 `imaging::record::Scene`（页内几何 = 屏幕几何 + 平移）；移植 rword 的 `PdfPageSink: imaging::PaintSink` 把每页 Scene 写进 krilla。导出字体世界独立于交互实例、永不读系统字体（§5.1 审稿修订）。验收靠 `scene_fold` 对账：所有页的归一化命令流 == 整文档 Scene 按 y 过滤。

**Tech Stack:** krilla 0.8（`features = ["pdf"]`，与 rword 同版）；无其它新依赖。

**Spec:** `docs/superpowers/specs/2026-12-31-rmark-phase3-design.md` §4.1 / §4.2 / §5.1；上位 spec §5.5（Scene IR）、§5.10（导出）。

**前置：** Phase 1–2 全部落地（`main` @ `9157734`）。对接面：`rmark_layout::{DocumentLayout{blocks, total_height, width, content_x, content_width}, LaidBlock{span, rect, content}, BlockContent::{Paragraph( TextBlock{rect, lines} ), Heading, Code(CodeBlockLayout{rect, lines}), List(ListLayout{items, markers}), Quote{border, children}, Table(TableLayout{rect, columns, rows: Vec<RowLayout{rect, cells}>}), Rule, Image(ImageLayout{rect}), Footnote, Html, SourceBlock, Hidden, Pending}, PlacedLine{rect, ..}, LayoutEngine::{new_wasm, shape_preedit, fonts()}, layout_blocks_full, Mode, LayoutOptions}`；`rmark_renderer::{build_scene(layout, theme, &Viewport, &Chrome, &HashMap<String, peniko::ImageData>), blocks::{draw_visible_blocks(pub(crate)), DrawCtx{theme, viewport, chrome, images}}, theme_color}`；`rmark_export::{to_html, render_to_scene}`；rword 移植源 `D:/code/rword/crates/rword-export/src/pdf.rs`（`PdfPageSink` 及其 `PaintSink` impl、`clip_path` / 字形定位 / 图片嵌入 helper、px→pt 0.75 换算）、`sink_counts.rs`、`replay_consistency_tests.rs`、`pdf_text_layer_tests.rs`。

## Global Constraints

- Plan A–F 的全局约束继续有效。
- **确定性**：同一（字体注册序列，输入文本，`PdfOptions`）→ 同一字节；PDF 元数据不含时间；`ExportEngine::new()` 在任何目标都**不做系统字体发现**（`FontLoader::new_wasm()` 语义）；未注册字体 → `ExportError::NoFonts`。
- **分层**：`rmark-export` 依赖 layout / renderer / parser / doc / theme（已如此）+ krilla；`rmark-layout` 仍不依赖 imaging（分页是纯几何）；页 Scene 的构建在 **renderer**（新公开函数），export 只做 Scene → PDF。
- 页内几何必须等于屏幕几何加平移：**不允许**为 PDF 单独调排版参数（内容宽 = 页宽 − 左右边距是唯一的差异，且它就是一次普通排版）。
- feature：`rmark-export/pdf-export = ["dep:krilla"]`（默认开）；`rmark-web-view` 转发 `pdf-export`（默认开）；`/view` 构建（`--no-default-features`）无 `exportPdf`。
- 黄金摘要：本 plan 不改任何交互排版路径——`Rendered` / `Source` / `live-preview` 基线不得移动（CI 钉）。
- 本机：`cargo test -j 2`；`clippy --no-deps`；SDK `npm ci`；wasm 体积预算 9,687,331 B，**不重立基线**。

## Review Focus

1. **空文档 / 只有空白的文档**——导出恰好 1 页（空白 + 页脚），不 panic（Task 2、Task 4）。
2. **单块高于整页**——2000 行代码块 / 300 行表格：按行连续切、无内容丢失（所有行恰好出现在一页上）、记 `BlockTallerThanPage`（Task 2）。
3. **CRLF 文档与中文内容**——PDF 文本提取得到 CRLF 换行与正确汉字；字体子集含所用的全部码点（Task 4）。
4. **页底的列表 / 引用 / 容器**——列表在项边界切、引用在子块切，切点不落在项或子块中间；标题孤行被 keep-with-next 推到下页（Task 2）。
5. **图片缺失**——`ImagePolicy::Embedded` 下缺图 → 占位 + `ImageMissing`，不中断导出（Task 4）。

---

### Task 1: Spike——krilla 0.8 在 wasm32 上的可行性、体积、确定性

**Files:**
- Modify: `Cargo.toml`（workspace deps 加 `krilla = { version = "0.8", features = ["pdf"] }`）、`crates/export/Cargo.toml`（feature `pdf-export = ["dep:krilla"]`，默认开；`krilla.workspace = true` optional）、`.github/workflows/rust.yml`（cross-check 加 `-p rmark-export`）
- Create: `crates/export/src/pdf/mod.rs`（占位：`pub fn krilla_version() -> &'static str`）、`docs/design/perf-baseline.md`（新节"Phase 3 spike：krilla on wasm32"）

- [ ] **Step 1: 加依赖与 feature；`cargo build -p rmark-export --target wasm32-unknown-unknown`** — Expected: 成功。若 krilla 0.8 在 wasm32 编译失败：记录错误，尝试 `default-features = false, features = ["pdf"]`；仍失败 → **停止**，在 perf-baseline 写明，Web 线 PDF 砍为"宿主用原生 / 服务端导出"，后续任务的 web 部分按 `#[cfg(not(target_arch = "wasm32"))]` 处理并报告
- [ ] **Step 2: 体积**：`cd crates/web-view/sdk && npm run build:wasm && cd ../../.. && cargo xtask wasm-size` — Expected: 记录 full 字节数。若 > 9_687_331：按 Phase 3 spec §3 的优先级砍（先关 `html-paste` 再测；再超则 `pdf-export` 默认改关，SDK 完整构建显式开；仍超则完整构建也不带，记录）；数字与决定写进 perf-baseline
- [ ] **Step 3: 确定性探针**：在 `pdf/mod.rs` 写一个 `#[test] #[ignore]`（手动跑）用 krilla 生成一页含一个矩形与一段文字的 PDF，连续两次 `finish()` 字节相同 — Expected: 相同（不同则记录并停止：Phase 3 spec 的确定性目标在 krilla 0.8 上不成立，需回到所有者）
- [ ] **Step 4: `cargo xtask layers && cargo xtask wasm-size`；Commit** — `chore(export): krilla dependency behind pdf-export; wasm32 feasibility spike results`

---

### Task 2: `rmark_layout::paginate`——分页规则

**Files:**
- Create: `crates/layout/src/{paginate.rs, paginate_tests.rs}`
- Modify: `crates/layout/src/lib.rs`

**Interfaces:**
- Produces:
```rust
pub enum PageSize { A4, Letter, Custom(f32, f32) }                 // px @96dpi：A4 = 794 × 1123，Letter = 816 × 1056
#[derive(Debug, Clone, Copy, PartialEq)] pub struct Margins { pub top: f32, pub right: f32, pub bottom: f32, pub left: f32 }   // Default 96 / 72 / 96 / 72
#[derive(Debug, Clone, Copy, PartialEq)] pub struct PageSpec { pub size: PageSize, pub margins: Margins }
impl PageSpec { pub fn content_width(&self) -> f32; pub fn content_height(&self) -> f32; }
#[derive(Debug, Clone, PartialEq)]
pub enum SliceItem {
    Block { block: usize, y: Range<f32> },            // 整块或文本块的行切片（y 为文档坐标）
    TableRow { table: usize, row: usize, y: Range<f32> },
    CodeLine { block: usize, line: usize, y: Range<f32> },
    ListItem { list: usize, item: usize, y: Range<f32> },
    QuoteChild { quote: usize, child: usize, y: Range<f32> },
}
#[derive(Debug, Clone, PartialEq)] pub struct PageSlice { pub index: usize, pub top: f32 /* 文档坐标 */, pub items: Vec<SliceItem> }
#[derive(Debug, Clone, PartialEq)] pub struct PaginatedLayout { pub pages: Vec<PageSlice>, pub content_width: f32, pub page_height: f32, pub warnings: Vec<PaginateWarning> }
#[derive(Debug, Clone, PartialEq, Eq)] pub enum PaginateWarning { BlockTallerThanPage { block: usize } }
pub fn paginate(layout: &DocumentLayout, spec: &PageSpec, theme: &Theme) -> PaginatedLayout;
```
- 规则（Phase 3 spec §5.1）：`content_height` 内能放的块整块放；文本块（`Paragraph` / `Heading` 的 `TextBlock.lines`）在**行**边界切；`Code` 在行切；`List` 在**项**切（项本身是块，继续按块规则递归）；`Quote` 在子块切；`Table` 在**行**切；`Image` / `Rule` / `Footnote` / `Html` / `SourceBlock` / `Hidden` 不切、整体下移；**keep-with-next**：Heading 是页内最后一个块（或其后只有会下移的块）→ 标题移到下页；单块高于 `content_height` → 连续切（每页填到页底）+ `BlockTallerThanPage`。页间不留块间距：切点处块的 `heading_bottom` / `paragraph` 间距不带到下页顶部。`DocumentLayout.total_height` 为 0 或无块 → 恰 1 页空切片。`layout.pending` 为真 → 先由调用方完成渐进（export 用 `layout_blocks_full`，不会遇到）。
- 不变量（测试钉）：每个块 / 行 / 表格行的 y 区间在所有页中**恰好覆盖一次**且不重叠（用各 `SliceItem.y` 的并集与原几何比对）。

- [ ] **Step 1: 写失败测试 `paginate_tests.rs`**（用 `rmark_parser::parse_str` + golden 字体 `layout_blocks_full(width = spec.content_width())`）
```rust
#[test] fn empty_document_is_one_blank_page() { /* pages.len() == 1，items 空 */ }
#[test] fn short_document_fits_one_page_with_margins() { /* 10 段 → 1 页；每项 y 范围落在 [top, top + content_height) 内（加页顶边距后） */ }
#[test] fn long_document_splits_at_line_boundaries() { /* 200 段 → N 页；文本块若被切，切点 y 等于某行的 rect.y0；覆盖不变量成立 */ }
#[test] fn keep_with_next_pushes_orphan_heading() { /* 构造标题恰好落在页底：标题与其后首段首行同页 */ }
#[test] fn table_splits_at_rows_and_code_at_lines() { /* 60 行表格 + 80 行代码块；切点只在行边界；覆盖不变量成立 */ }
#[test] fn list_splits_at_items_and_quote_at_children() { /* 40 项列表、30 段引用；切点处 SliceItem::ListItem / QuoteChild */ }
#[test] fn image_and_rule_never_split() { /* 高 300 px 图片跨页 → 整体下页，上页底部留白 */ }
#[test] fn block_taller_than_page_is_cut_continuously_with_warning() { /* 2000 行代码块 → 每页填到页底；PaginateWarning::BlockTallerThanPage 一次；行覆盖不变量成立 */ }
#[test] fn page_sizes_and_custom() { /* A4 内容宽 794−144 = 650；Letter 816−144 = 672；Custom(500, 700) */ }
#[test] fn page_gap_spacing_not_carried_to_next_page() { /* 被切的两页：下页首项的 y 紧接切点，无 heading_bottom 空隙 */ }
```
- [ ] **Step 2: `cargo test -p rmark-layout`** — Expected: FAIL
- [ ] **Step 3: 实现 `paginate.rs`**（递归 `split_block(block, y_range) -> Vec<SliceItem>`；用 `DocumentLayout.blocks` 的几何与 `theme.spacing` 的块间距判断 keep-with-next）
- [ ] **Step 4: `cargo test -p rmark-layout && cargo test -p rmark-layout --test golden`（既有基线不动）&& `cargo xtask ratchet`** — Expected: PASS
- [ ] **Step 5: Commit** — `feat(layout): paginate—page slicing at line/row/item/child boundaries, keep-with-next, taller-than-page`

---

### Task 3: 渲染器——按页建 Scene、页脚、`scene_fold` 对账

**Files:**
- Create: `crates/renderer/src/{page.rs, page_tests.rs}`、`crates/renderer/tests/{scene_fold.rs, support/fold.rs}`
- Modify: `crates/renderer/src/{lib.rs, blocks.rs}`（把逐块绘制抽成可按 `SliceItem` 调用的 `pub(crate) fn draw_block(p, ctx, block: &LaidBlock, clip: Rect, dy: f32)`，`draw_visible_blocks` 改为它的调用者）

**Interfaces:**
- Produces:
```rust
/// 第 `page.index` 页的 Scene：白底 → clip(内容区) → 按 SliceItem 逐项绘制（项内再 clip 到其 y 区间，平移 page.top 逆推）→ pop → 页脚。
pub fn render_page(layout: &DocumentLayout, pages: &PaginatedLayout, page: usize, theme: &Theme, images: &HashMap<String, peniko::ImageData>, footer: Option<&rmark_layout::PlacedLine>) -> imaging::record::Scene;
pub fn page_viewport(pages: &PaginatedLayout) -> Viewport;                       // width = 页宽, height = 页高, scroll 0
// tests/support/fold.rs（对账辅助；也是 rmark-export 测试的依赖 → 放 rmark_renderer::scene_fold 公开模块，cfg(feature = "test-support")）
pub mod scene_fold { pub fn fold(scene: &imaging::record::Scene, dy: f64) -> Vec<FoldedCmd>; pub fn filter_y(cmds: &[FoldedCmd], y: Range<f64>) -> Vec<FoldedCmd>; }
#[derive(Debug, Clone, PartialEq)] pub enum FoldedCmd { Glyph { font_hash: u64, index: u32, id: u32, x: f32, y: f32, size: f32, color: [u8; 4] }, Fill { shape_kind: ShapeKind, bbox: [f32; 4], color: [u8; 4] }, Stroke { shape_kind: ShapeKind, bbox: [f32; 4], width: f32, color: [u8; 4] } }
```
- `fold`：遍历 `scene.commands()`，剥掉 clip / context 包装，把每个 Draw 按**累计的变换**（imaging 的 `Draw::Fill.transform` / `GlyphRun.transform`）折成最终坐标；`dy` 为整体平移（页场景反推 `page.top` 时用）；Gradient brush 取首色（与 PDF sink 一致）。字形 x/y 取 glyph 绝对位置。
- 对账谓词：`pages.flat_map(fold(render_page(..), dy = +page.top 内容区偏移))` == `filter_y(fold(build_scene(整文档, 无 chrome, 高度 = total_height), 0), 内容区)`——按序列比较，允许 `Fill` 的 bbox 在切点处相差切分（被切的块背景矩形按页切开：比较时把跨切点的 Fill 拆成两段或忽略仅背景 Fill——**实现者定一个明确规则并写进 fold.rs 文档**，Review Focus 4 的验收以字形流为主）。

- [ ] **Step 1: 写失败测试**
`page_tests.rs`：
```rust
#[test] fn page_scene_has_background_clip_and_no_chrome() { /* render_page：恰 1 个视口大小的 Fill（白底）、1 对 clip push/pop；无滚动条 / 选区 / 插入符 */ }
#[test] fn split_block_draws_only_its_lines_in_each_page() { /* 被切文本块：页 1 的字形 y 全在切点之上，页 2 的全在切点之下（平移后）；两页字形并集 == 整块字形 */ }
#[test] fn footer_is_drawn_bottom_right_with_muted_color() { /* 页脚 PlacedLine 的字形落在内容区之下、右对齐 */ }
```
`tests/scene_fold.rs`：
```rust
#[test] fn fold_strips_clips_and_applies_transforms() { /* 带 clip 与 translate 的 Scene 折后无 clip、坐标已平移 */ }
#[test] fn every_golden_fixture_reconciles_with_the_full_scene() { /* 对每个黄金夹具 × A4：谓词成立（字形流逐项相等；Fill/Stroke 按实现者规则） */ }
#[test] fn crlf_and_cjk_fixture_reconciles() { /* 09-cjk.md 单独一例 */ }
```
- [ ] **Step 2: `cargo test -p rmark-renderer`** — Expected: FAIL
- [ ] **Step 3: 实现 `page.rs` + `blocks.rs` 重构 + `scene_fold`（feature `test-support`）**
- [ ] **Step 4: `cargo test -p rmark-renderer -p rmark-layout && cargo xtask layers`** — Expected: PASS（renderer 的既有测试不变）
- [ ] **Step 5: Commit** — `feat(renderer): render_page over PaginatedLayout, page footer, scene_fold reconciliation helper`

---

### Task 4: `rmark-export`——`ExportEngine`、`to_pdf`、移植 `PdfPageSink`

**Files:**
- Create: `crates/export/src/pdf/{mod.rs, engine.rs, sink.rs, sink_tests.rs, engine_tests.rs, pipeline_tests.rs}`、`crates/export/tests/{determinism.rs, pdf_content.rs}`
- Modify: `crates/export/src/lib.rs`、`Cargo.toml`（dev-deps: rmark-corpus、`rmark_renderer` feature `test-support`）

**Interfaces:**
- Produces（`#[cfg(feature = "pdf-export")]`）:
```rust
pub struct PdfOptions { pub spec: PageSpec, pub theme: Theme, pub parse: ParseOptions, pub page_numbers: bool, pub title: Option<String>, pub images: ImagePolicy }
#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum ImagePolicy { Placeholders, Embedded }
#[derive(Debug, Clone, PartialEq, Eq)] pub enum ExportWarning { BlockTallerThanPage { block: usize }, ImageMissing { url: String } }
#[derive(Debug, Clone, PartialEq, Eq)] pub enum ExportError { Parse(String), NoFonts, Pdf(String) }
pub struct ExportEngine { /* LayoutEngine::new_wasm + FontRegistry 字节序列（指纹去重，注册顺序固定）+ images: HashMap<String, peniko::ImageData> */ }
impl ExportEngine { pub fn new() -> Self; pub fn register_font(&mut self, bytes: Vec<u8>) -> bool; pub fn register_font_file(&mut self, path: impl AsRef<Path>) -> std::io::Result<bool>; pub fn registered_families(&self) -> Vec<String>; pub fn provide_image(&mut self, url: &str, bytes: Vec<u8>) -> bool; }
pub fn to_pdf(text: &str, opts: &PdfOptions, engine: &mut ExportEngine) -> Result<Vec<u8>, ExportError>;
pub fn to_pdf_with_warnings(text: &str, opts: &PdfOptions, engine: &mut ExportEngine) -> Result<(Vec<u8>, Vec<ExportWarning>), ExportError>;
pub struct PageScene { pub width_px: f32, pub height_px: f32, pub scene: imaging::record::Scene }     // 与 rword 同形
pub(crate) fn pdf_from_page_scenes(pages: &[PageScene], title: Option<&str>) -> Result<Vec<u8>, ExportError>;
// sink.rs：移植 rword pdf.rs 的 PdfPageSink（impl imaging::PaintSink）及其 helper；krilla 页尺寸 = px × 0.75 pt；字体经 Scene 内 FontData 子集嵌入；Brush::Image 经 peniko ImageData 嵌入；Gradient → 首色；蒙版 / filter / blurred → 丢弃
```
- 管线：`parse_str(text, &opts.parse)` → `layout_blocks_full(engine.fonts(), &theme, &doc, spec.content_width(), Mode::Rendered, &LayoutOptions::default(), &images)` → `paginate` → 每页 `render_page(.., footer)`（页脚文本 `"n / total"` 经 `LayoutEngine::shape_preedit` 同款单行 shaping，右对齐）→ `pdf_from_page_scenes`。`registered_families().is_empty()` → `NoFonts`。
- 确定性：注册顺序固定 + krilla 确定性 + 元数据仅 `title`。

- [ ] **Step 1: 写失败测试**
`sink_tests.rs`（移植 rword `sink_counts` 思路）：`glyph_run_lands_as_text_with_embedded_font`（一个 GlyphRun → krilla 页含文本、字体已嵌入）、`image_brush_embeds_rgba`、`gradient_takes_first_stop`、`clip_rounded_rect_maps_to_krilla_path`。
`engine_tests.rs`：`no_fonts_is_an_error`、`register_font_dedupes_by_fingerprint`、`provide_image_decodes_png`。
`tests/determinism.rs`：`same_input_twice_is_byte_identical`（含 CJK 夹具 + 两种字体注册顺序固定）、`different_registration_order_changes_bytes_but_not_layout`（可选）。
`tests/pdf_content.rs`（照 rword `pdf_text_layer_tests.rs` 的提取方式）：`pdftotext_extracts_paragraphs_and_headings`、`crlf_and_cjk_roundtrip`、`all_fonts_embedded`、`ten_page_document_has_no_orphan_heading`（每页文本末行不是 `#` 行）、`missing_image_warns_and_placeholders`。
- [ ] **Step 2: `cargo test -p rmark-export`** — Expected: FAIL
- [ ] **Step 3: 移植 sink + 实现 engine / pipeline**
- [ ] **Step 4: `cargo test -p rmark-export && cargo test -p rmark-export --no-default-features（to_html / render_to_scene 仍可用）&& cargo xtask layers && cargo xtask ratchet`** — Expected: PASS
- [ ] **Step 5: Commit** — `feat(export): to_pdf—ExportEngine, page pipeline, ported Scene→krilla sink; deterministic bytes`

### Task 5: Web 线——`exportPdf` 与 SDK

**Files:**
- Modify: `crates/web-view/Cargo.toml`（`pdf-export = ["rmark-export/pdf-export", "dep:rmark-export"]`，默认开）、`src/{wasm_markdown.rs, wasm_markdown_methods.rs, options.rs}`、`crates/web-view/sdk/src/{core.ts, options.ts, wasmTypes.ts}`、`types.ts`、`README.md`
- Create: `crates/web-view/src/options_tests.rs`（追加）、`crates/web-view/sdk/__tests__/export.test.ts`

**Interfaces:**
- Produces（✎ = `#[cfg(all(feature = "editing", feature = "pdf-export"))]` 不需要——导出不依赖编辑：✎ = `#[cfg(feature = "pdf-export")]`）:
```rust
// options.rs（纯函数）
pub fn parse_pdf_options(json: Option<&str>) -> Result<PdfOptions, String>;   // {pageSize: "a4"|"letter"|{width,height}, margins: {top,right,bottom,left}, theme: "light"|"dark", pageNumbers: bool, title: string}
✎ exportPdf(opts_json: Option<String>) -> Result<Vec<u8>, JsValue>;        // 同步；thread_local ExportEngine
// wasm_markdown.rs：register_font / register_font_slice / provide_image 同时喂组件与 ✎ thread_local 导出引擎（同字节）
```
- SDK：
```ts
export interface PdfOptions { pageSize?: 'a4' | 'letter' | { width: number; height: number }; margins?: Partial<{ top: number; right: number; bottom: number; left: number }>; theme?: 'light' | 'dark'; pageNumbers?: boolean; title?: string; embedImages?: boolean /* default true */ }
export interface RmarkApi { /* 既有 */, exportPdf(opts?: PdfOptions): Promise<Uint8Array>;   // 先 await ensureImages()（经 imageUrls() + imageLoader 把字节 provideImage 给导出引擎），再调 wasm }
```
- `/view` 入口：`exportPdf` 不存在（类型层面也无）。

- [ ] **Step 1: 写失败测试**
`options_tests.rs`：`parse_pdf_options_defaults_and_fields`（默认 A4 / 默认边距 / light / pageNumbers true；`{pageSize:"letter",margins:{left:40}}` 只覆盖 left）、`invalid_json_is_err`。
`__tests__/export.test.ts`：`exportPdf fetches images first then calls wasm once`（mock `imageUrls` 返回 2 个 URL、loader 返回字节 → `provideImage` ×2 先于 `exportPdf`；`embedImages: false` 时不取图）、`pdf options marshalling`（`{pageSize:'letter'}` → 精确 JSON 字符串）。
- [ ] **Step 2: `cargo test -p rmark-web-view && cd sdk && npx vitest run`** — Expected: FAIL
- [ ] **Step 3: 实现（web-view 只在 feature 开时编译导出面；Task 1 若裁决 web 不带 PDF，本任务只做 SDK 侧的类型占位并在 README 说明）`
- [ ] **Step 4: `cargo test -p rmark-web-view && cargo check -p rmark-web-view --target wasm32-unknown-unknown && cargo check -p rmark-web-view --no-default-features --target wasm32-unknown-unknown && cd sdk && npx vitest run && npx tsc --noEmit && npm run build`；`grep -c "exportPdf" sdk/wasm-view/rmark_web_view.d.ts` == 0；仓库根 `cargo xtask wasm-size` ok** — Expected: PASS
- [ ] **Step 5: Commit** — `feat(web-view, sdk): exportPdf with image pre-fetch; export engine fed by registerFont/provideImage'

---

### Task 6: 三宿主"导出 PDF"

**Files:**
- Modify: `crates/web-app/src/{App.vue, composables/useRmark.ts, components/TopBar.vue}`、`crates/xilem-app/src/{main.rs, toolbar.rs, host/export_pdf.rs}`、`crates/gpui-app/src/{shell.rs, export_pdf.rs}`、`crates/xilem-app/Cargo.toml`、`crates/gpui-app/Cargo.toml`（deps: rmark-export）、三个宿主的 `README.md`

**Interfaces:**
- web-app：工具条"导出 PDF"→ `instance.exportPdf({ title: 文件名 })` → Blob 下载 `<name>.pdf`；导出中禁用按钮。
- 原生宿主共用 `rmark_export::{ExportEngine, PdfOptions, to_pdf_with_warnings}`：`fn register_default_fonts(engine) -> Result<(), String>`（Windows：`C:/Windows/Fonts` 下 `segoeui.ttf`、`segoeuib.ttf`、`consola.ttf`、`msyh.ttc`、`msyhbd.ttc` 存在即注册；缺失的跳过并记警告——参考宿主的便利，不是库的默认）；"导出 PDF" → rfd `save_file(.pdf)` → `to_pdf_with_warnings(source(), &PdfOptions{ title, ..}, &mut engine)` → 写文件 → 警告经状态栏 / 对话框列出。导出引擎在宿主启动时创建一次、注册一次（rword 转换线模型）。
- 图片：原生宿主把文档已加载的图片（`ImageInbox` 里 `Ok` 的字节）在导出前 `engine.provide_image`。

- [ ] **Step 1: 实现三宿主`
- [ ] **Step 2: 手工验收**：① 同一文档连续导出两次，`certutil -hashfile` / `Get-FileHash` 相同；② `pdftotext` 提取中文段落正确、换行保留；③ 用 Adobe / Edge 打开：字体已嵌入（文件属性无"缺失字体"）、图片显示、链接文字可见（无注解属预期）；④ 10 页以上文档无标题孤行、无被裁的段落；⑤ 任务栏进度：1 MB 文档导出期间 UI 可响应（原生：导出在 `std::thread`，结果回主线程；Web：`exportPdf` 同步阻塞主线程——记录耗时，> 500 ms 则在 README 标注"大文档建议服务端导出"）。任一不过即修
- [ ] **Step 3: `npm run type-check && npm test`（web-app）、`cargo check -p rmark-xilem-app -p rmark-gpui-app && cargo xtask layers`** — Expected: PASS
- [ ] **Step 4: Commit** — `feat(hosts): export to PDF in web/xilem/gpui hosts with default font registration and warnings'

---

### Task 7: bench、文档、CI 收口

**Files:**
- Create: `crates/export/benches/pdf.rs`、`docs/design/07-pdf-export.md`
- Modify: `docs/design/perf-baseline.md`、`README.md`、`AGENTS.md`、`crates/export/README.md`、`.github/workflows/rust.yml`（native sweep 已含 export；cross-check 加 `-p rmark-export --features pdf-export` 于 wasm32）

- [ ] **Step 1: `cargo bench -p rmark-export`（`to_pdf_1mb`：1 MB 文档 A4 导出中位数；`paginate_1mb` 单独一组）**；写进 `perf-baseline.md`，对照目标"1 MB ≤ 1 s（native）"与分页本身 ≤ 50 ms，不达标如实写
- [ ] **Step 2: `docs/design/07-pdf-export.md`（中文，≤140 行）**：分页规则表（块类型 × 切点）、keep-with-next、页间距处理、页 Scene 的构成（底 / clip / 项 / 页脚）、`scene_fold` 对账谓词与 Fill 规则、`PdfPageSink` 移植差异（字体来源 = 引擎注册表；渐变首色）、确定性契约（注册序列 + 无时间元数据）、导出字体世界 vs 交互字体世界、wasm 交付形态与体积决定（引 Task 1 结论）
- [ ] **Step 3: README（根：PDF 快速开始——`to_pdf` + `ExportEngine::register_font`；Web `exportPdf()`；状态"Phase 3 Plan G 落地：PDF 导出"）、`crates/export/README.md`、`AGENTS.md`（Commands 加 `cargo test -p rmark-export`、`cargo bench -p rmark-export`；Task Routing 加 `docs/design/07`；Gotchas 加"导出引擎永不读系统字体——确定性"、"页几何 = 屏幕几何 + 平移，不要为 PDF 调排版参数"）`
- [ ] **Step 4: CI：cross-check 加 export；`cargo xtask layers`（export → krilla 不在禁表）**
- [ ] **Step 5: 全量验证**：`cargo test -j 2 --workspace --exclude rmark-web-view --exclude rmark-wasm-digest --exclude rmark-gpui-view --exclude rmark-gpui-app && cargo test -p rmark-gpui-view -p rmark-gpui-app && node tools/digest-check.mjs && cargo xtask layers && cargo xtask ratchet && cargo xtask wasm-size && cargo clippy --no-deps -p rmark-layout -p rmark-renderer -p rmark-export && cd crates/web-view/sdk && npm run build && npx vitest run && cd ../../web-app && npm run type-check && npm test` — Expected: 全绿；黄金三模式基线无 diff
- [ ] **Step 6: Commit** — `docs: PDF export article, READMEs, perf baseline, CI cross-check`

---

## 自检记录

**Spec 覆盖**（Phase 3 spec §5.1）：`PageSpec` / `paginate` / 分页规则 → Task 2；页 Scene 构成 → Task 3；`ExportEngine` / `PdfOptions` / `to_pdf_with_warnings` / `PdfPageSink` 移植 / 确定性 / 字体世界 / 图片 → Task 4；`exportPdf` + SDK `ensureImages` → Task 5；三宿主 → Task 6；wasm spike 与体积决定 → Task 1；对账谓词 → Task 3；bench → Task 7。SVG 在 PDF 里的渐变降级（spec §4.2）留给 Plan H（本 plan 无 SVG）。

**类型一致性**：`PageSpec` / `PaginatedLayout` / `SliceItem` 在 Task 2 定义，Task 3 `render_page` 与 Task 4 管线按同一形状消费；`PageScene { width_px, height_px, scene }` 与 rword 同形，Task 4 定义并在 `pdf_from_page_scenes` 消费；`ExportWarning::{BlockTallerThanPage, ImageMissing}` 由 Task 2 的 `PaginateWarning` 映射 + Task 4 产生，Task 6 宿主列出；`FoldedCmd`（Task 3）在对账测试与 Task 4 的内容测试里复用。

**Review Focus 落点**：空文档 → Task 2 `empty_document_is_one_blank_page` + Task 4 管线测试；单块高于整页 → Task 2 `block_taller_than_page_is_cut_continuously_with_warning`；CRLF / 中文 → Task 4 `crlf_and_cjk_roundtrip` + `same_input_twice_is_byte_identical`（CJK 夹具）+ Task 6 ②；页底列表 / 引用 / 孤行标题 → Task 2 三个测试 + Task 4 `ten_page_document_has_no_orphan_heading`；图片缺失 → Task 4 `missing_image_warns_and_placeholders`。

**留给实现者的**：`paginate` 的递归切片具体实现（按块索引 + y 范围）；`scene_fold` 对跨切点背景 Fill 的处理规则；`PdfPageSink` 移植时 rword `ExportConfig.fonts` 的替代（rmark 用引擎注册表）；原生宿主默认字体文件清单；页脚字体的选择（body 字族首个注册字体）。