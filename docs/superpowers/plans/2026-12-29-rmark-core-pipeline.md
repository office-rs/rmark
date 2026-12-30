# rmark 核心管线（Phase 0 + Phase 1 无头内核）实施计划

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 从空仓库建起 rmark 的全部无头内核——8 个 crate + `rmark-corpus` + xtask + CI，输入 markdown 文本，输出带源码映射的 `DocumentLayout` 与 imaging `Scene`，并以黄金摘要锁定排版结果。

**Architecture:** 源码即真相（`rmark_doc::Source` 是唯一真相，块树是派生只读模型）；pulldown-cmark 解析；排版走 `office_rs_fonts::shape_line` → `ShapedText` + 极简 first-fit 断行器（与 rword 生产路径同构，layout 不依赖 parley）；渲染只做 layout → `imaging::record::Scene`；`MarkdownComponent` 是只读交互门面（选区、链接、滚动、渐进布局）；`rmark-export` 是无头门面。本计划不含任何平台 adapter（web / xilem / gpui 是后续 Plan B / Plan C）。

**Tech Stack:** Rust 1.98.1；pulldown-cmark 0.13.4；office-rs-fonts（git rev `0d2a6dac`）；peniko 0.6.1 / kurbo 0.13.1 / imaging 0.0.1；syntect 5（fancy-regex 后端，不编译默认语法/主题 dump）+ two-face；image 0.25；criterion 0.5。

**Spec:** `docs/superpowers/specs/2026-12-29-rmark-architecture-design.md`（r3 + 附录 B）。实现其 §5.1 分层表中除 `rmark-editor`、adapter、宿主以外的全部 crate，即 §8 的 Phase 0 与 Phase 1 内核部分。

**参照仓库：** `D:/code/rword`——家族惯例的权威来源（`AGENTS.md`、`xtask/src/*.rs`、`crates/layout/src/digest.rs`、`crates/layout/tests/golden/`、`crates/component/src/{callbacks,event,render_target}.rs`）。只读参照。office-rs-fonts 源码在 `C:/Users/flw/.cargo/git/checkouts/fonts-eb59dd11ecbb8472/0d2a6da/crates/fonts/src/`，API 有疑问读它，不要猜。

## Global Constraints

- 目录短、包名带前缀：`crates/doc` 的包名是 `rmark-doc`。
- 依赖钉死（`[workspace.dependencies]`，与 rword 同步）：`serde = { version = "1", features = ["derive"] }`、`serde_json = "1"`、`pulldown-cmark = { version = "0.13.4", default-features = false }`、`office-rs-fonts = { git = "https://github.com/office-rs/fonts.git", rev = "0d2a6dac153007e42f88818de2efd7d5beb7a85e" }`、`peniko = "0.6.1"`、`kurbo = "0.13.1"`、`imaging = "0.0.1"`、`image = { version = "0.25", default-features = false, features = ["png", "jpeg", "gif", "webp", "bmp"] }`、`syntect = { version = "5", default-features = false }`（只开 `regex-fancy` / `parsing` / `dump-load` / `load`，**不开** `default-syntaxes` / `default-themes`）、`two-face = "0.4"`、`criterion = { version = "0.5", default-features = false }`（dev）。`[profile.release-wasm]` 照抄 rword（inherits release、opt-level 2、lto、codegen-units 1、panic abort）。
- 分层铁律由 `cargo xtask layers` 机器检查；`FORBIDDEN_DEPS` 见 Task 1。`rmark-layout` 永远不依赖 `parley` / `vello` / `imaging` / `syntect` / `pulldown-cmark`。
- 代码注释英文；文档可中文。提交遵循 conventional commits（`feat:` / `chore:` / `test:` / `docs:`），**不带任何 AI 署名**（家族规矩 + 用户全局设置）。
- 全部工作在特性分支 / worktree 上，永不直接提交 `main`。
- 本机：`cargo test -j 2`（link.exe 1102）、`cargo clippy --no-deps`。
- 单元测试放 `src/<module>_tests.rs`，集成测试放 `crates/<x>/tests/`——ratchet 不扫这两类，内嵌 `#[cfg(test)]` 块超过 300 行会让 `cargo xtask ratchet` 失败。
- `Source` 永不归一化：行尾、空格、制表符、BOM 之外的每个字节都是用户写的（BOM 由宿主剥离，不进库）。
- 黄金摘要：FNV-1a 64，对象是 `DocumentLayout`，精确 f32 bit，字体按 blob 内容哈希；`RMARK_GOLDEN_UPDATE=1` 重基线，`CI` 环境变量存在时拒绝重基线；字体永远是仓库内子集，不碰系统字体。

## Review Focus

spec 暗含、但没有任务测试覆盖、最可能咬到真实用户的五类输入（每条在括号内标注钉住它的任务）：

1. **空文档 / 只有空白的文档**——高度 0、大纲为空、`hit_test` 返回 `None`、不 panic（Task 9、Task 16）。
2. **CRLF 文件**——渲染模式里不得出现 `\r` 字形（flatten 把 `\r\n` 当一个软换行）；源码模式行范围不含 `\r`（Task 8、Task 12）。
3. **不可断的超长 token（URL、长单词）落在窄单元格里**——行宽超过可用宽度也不 panic、不出负宽度；表格列 min 宽被钳在可用宽度内（Task 8、Task 11）。
4. **深层嵌套（20 层列表 / 引用）**——宽度优雅退化到最小 50 px，递归 flatten 不爆栈（深度上限 64，超出按平铺处理）（Task 8、Task 10）。
5. **非字符边界的偏移**——`rect_of` 落在多字节字符中间时吸附到字符起点；`hit_test` 永远返回字符边界偏移（Task 9）。

---

## 文件结构

```
Cargo.toml  rust-toolchain.toml  .cargo/config.toml  deny.toml  AGENTS.md  README.md
.github/workflows/rust.yml
xtask/{Cargo.toml, ratchet-baseline.txt, src/{main.rs, layers.rs, ratchet.rs, ratchet_tests.rs}}
tools/golden_fonts.py                      # fonttools 子集脚本（产物入库）
crates/corpus/        rmark-corpus         # 测试/基准语料生成器（dev-only）
crates/doc/           rmark-doc            # Source、树、Document、坐标系
crates/parser/        rmark-parser         # pulldown-cmark → Document
crates/theme/         rmark-theme          # 纯数据 token
crates/highlight/     rmark-highlight      # 语义样式 span
crates/layout/        rmark-layout         # 断行、块排版、模式、几何、摘要
crates/renderer/      rmark-renderer       # layout → Scene + chrome
crates/component/     rmark-component      # MarkdownComponent 门面
crates/export/        rmark-export         # to_html / render_to_scene
```

---

### Task 1: 仓库骨架、xtask 分层与棘轮、CI、AGENTS.md

**Files:**
- Create: `Cargo.toml`、`rust-toolchain.toml`（channel 1.98.1）、`.cargo/config.toml`（`[alias] xtask = "run -p xtask --"`）、`deny.toml`（照抄 `D:/code/rword/deny.toml`）、`.github/workflows/rust.yml`、`AGENTS.md`、`README.md`（标题 + 一句话 + 链到 spec）
- Create: `xtask/Cargo.toml`（`name = "xtask"`, `publish = false`, deps `serde_json`）、`xtask/src/main.rs`、`xtask/src/layers.rs`、`xtask/src/ratchet.rs`、`xtask/src/ratchet_tests.rs`
- Create: 9 个 crate 的 `Cargo.toml` + `src/lib.rs`（一行 `//!` 文档），members = `crates/{corpus,doc,parser,theme,highlight,layout,renderer,component,export}` + `xtask`

**Interfaces:**
- Produces: `cargo xtask layers` / `cargo xtask ratchet [--update] [--allow-grow path=reason] [--skip-clippy]`；全部路径依赖 `rmark_doc = { path = "crates/doc" }` 等在 `[workspace.dependencies]` 中声明。

- [ ] **Step 1: 移植 xtask，替换表**

从 `D:/code/rword/xtask/src/{main.rs,layers.rs,ratchet.rs,ratchet_tests.rs}` 原样移植（含 `repo_root()`、`load_members()`、`check()`、`command()`）。替换两处常量：

```rust
pub const LAYERS: &[(&str, u8)] = &[
    ("xtask", 0),
    ("rmark-corpus", 1), ("rmark-doc", 1), ("rmark-theme", 1),
    ("rmark-parser", 2), ("rmark-highlight", 2),
    ("rmark-layout", 3),
    ("rmark-renderer", 4),
    ("rmark-editor", 5),            // phase 2，预留
    ("rmark-component", 6), ("rmark-export", 6),
    ("rmark-xilem-view", 7), ("rmark-gpui-view", 7), ("rmark-web-view", 7), ("rmark-file", 7),  // 后续 plan
    ("rmark-xilem-app", 8), ("rmark-gpui-app", 8), ("rmark-web-app", 8), ("rmark-tauri-app", 8),
];
pub const KNOWN_VIOLATIONS: &[(&str, &str)] = &[];
pub const FORBIDDEN_DEPS: &[(&str, &str)] = &[
    ("rmark-doc", "pulldown-cmark"),
    ("rmark-theme", "syntect"),
    ("rmark-layout", "parley"), ("rmark-layout", "vello"), ("rmark-layout", "imaging"),
    ("rmark-layout", "syntect"), ("rmark-layout", "pulldown-cmark"),
    ("rmark-renderer", "parley"), ("rmark-renderer", "syntect"), ("rmark-renderer", "pulldown-cmark"),
    ("rmark-component", "parley"), ("rmark-component", "vello"), ("rmark-component", "syntect"),
    ("rmark-component", "pulldown-cmark"),
    ("rmark-export", "parley"), ("rmark-export", "vello"),
];
```

`ratchet.rs`：`CLIPPY_CRATES` = 8 个 rmark crate；`SKIPPED_DIRS = ["target", "tests", "node_modules"]`；基线文件头注释里的 `rword` 改成 `rmark`。

- [ ] **Step 2: 运行 `cargo test -p xtask`** — Expected: PASS（移植过来的 12+ 个单元测试全绿）
- [ ] **Step 3: 写 workspace 与 9 个 crate 骨架**（`Cargo.toml` 的 `[workspace.dependencies]` 按 Global Constraints；各 crate `Cargo.toml` 的 `name = "rmark-<x>"`、`edition = "2021"`、`publish = false`，`[dependencies]` 先只填 Global Constraints 里属于它的依赖）
- [ ] **Step 4: 运行 `cargo build --workspace && cargo xtask layers`** — Expected: 编译通过；输出 `layers: ok (10 members, 0 known violations)`
- [ ] **Step 5: 运行 `cargo xtask ratchet --update`（播种）然后 `cargo xtask ratchet`** — Expected: `ratchet: ok`
- [ ] **Step 6: 写 `.github/workflows/rust.yml`**

触发：`push.tags: ['*']` + `workflow_dispatch`（家族私有仓库省额度策略）。两个 job：`build`（ubuntu-latest；`apt-get install -y libfontconfig1-dev libfreetype6-dev`；`cargo build --workspace`；`rustup component add clippy`；`cargo xtask layers`；`cargo xtask ratchet`；`cargo test --workspace --verbose`）和 `cross-check`（`rustup target add wasm32-unknown-unknown`；`cargo check -p rmark-highlight -p rmark-doc -p rmark-theme -p rmark-parser --target wasm32-unknown-unknown`）。照 rword 的注释风格写中文注释说明为什么。

- [ ] **Step 7: 本地跑一遍 workflow 里的命令**：`cargo build --workspace && cargo xtask layers && cargo xtask ratchet && cargo test --workspace` — Expected: 全部退出码 0
- [ ] **Step 8: 写 `AGENTS.md`（≤150 行）**

章节：Project Overview；Golden Rules（分层与门面铁律、branch→PR→squash 且用户验证后才合、无 AI 署名、英文注释、doc audit、构造器目标门控、`register_font_data` 的字节永不克隆、测试文件放 `*_tests.rs`/`tests/`、layers/ratchet 必须绿）；Commands；Architecture（crate 表，指向 spec §5.1）；Task Routing（spec 与本 plan 路径、rword 参照路径、office-rs-fonts checkout 路径）；Environment Gotchas（`-j 2`、clippy `--no-deps`、npm PATH 遮蔽）。

- [ ] **Step 9: Commit** — `chore: workspace skeleton, xtask layer/ratchet rules, CI, AGENTS.md`

---

### Task 2: rmark-doc —— Source 与坐标系

**Files:**
- Create: `crates/doc/Cargo.toml`（deps: serde）、`crates/doc/src/lib.rs`、`crates/doc/src/source.rs`、`crates/doc/src/source_tests.rs`（`#[cfg(test)] #[path = "source_tests.rs"] mod tests;`）
- Test: `crates/doc/src/source_tests.rs`

**Interfaces:**
- Produces:
```rust
pub struct Source { /* text, revision, line_starts */ }
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineEnding { Lf, Crlf }
impl Source {
    pub fn new(text: impl Into<String>) -> Self;                 // revision = 1
    pub(crate) fn with_revision(text: String, revision: u64) -> Self;
    pub fn text(&self) -> &str;
    pub fn revision(&self) -> u64;
    pub fn len(&self) -> usize;
    pub fn is_empty(&self) -> bool;
    pub fn line_count(&self) -> usize;                            // >= 1
    pub fn line_range(&self, line: usize) -> Option<Range<usize>>; // 不含行终止符
    pub fn line_terminator_len(&self, line: usize) -> usize;      // 0 | 1 | 2
    pub fn line_of(&self, offset: usize) -> usize;                // offset 钳到 len，二分
    pub fn dominant_line_ending(&self) -> LineEnding;             // CRLF 数 > 孤立 LF 数才返回 Crlf
}
```

- [ ] **Step 1: 写失败测试**（`source_tests.rs`）

```rust
#[test] fn empty_source_has_one_line() { let s = Source::new(""); assert_eq!(s.line_count(), 1); assert_eq!(s.line_range(0), Some(0..0)); assert_eq!(s.line_of(0), 0); }
#[test] fn line_ranges_lf() { let s = Source::new("a\nbb\nccc"); assert_eq!(s.line_count(), 3); assert_eq!(s.line_range(0), Some(0..1)); assert_eq!(s.line_range(2), Some(4..7)); assert_eq!(s.line_terminator_len(2), 0); }
#[test] fn line_ranges_crlf_and_mixed() { let s = Source::new("a\r\nbb\n"); assert_eq!(s.line_range(0), Some(0..1)); assert_eq!(s.line_terminator_len(0), 2); assert_eq!(s.line_range(1), Some(3..5)); assert_eq!(s.line_of(2), 1); assert_eq!(s.dominant_line_ending(), LineEnding::Crlf); }
#[test] fn line_of_clamps_beyond_end() { let s = Source::new("ab\ncd"); assert_eq!(s.line_of(999), 1); }
#[test] fn dominant_is_lf_on_tie_or_none() { assert_eq!(Source::new("a\r\nb\nc").dominant_line_ending(), LineEnding::Lf); assert_eq!(Source::new("").dominant_line_ending(), LineEnding::Lf); }
#[test] fn text_is_never_normalized() { let s = Source::new("a\r\nb\t c "); assert_eq!(s.text(), "a\r\nb\t c "); assert_eq!(s.revision(), 1); }
```

- [ ] **Step 2: `cargo test -p rmark-doc`** — Expected: FAIL，`Source` 未定义
- [ ] **Step 3: 实现 `source.rs`**：`line_starts` 在 `new` 时一次扫出（`Vec<u32>` 或 `Vec<usize>`，含 0 与每个 `\n` 之后的位置）；`line_of` 用 `partition_point`。
- [ ] **Step 4: `cargo test -p rmark-doc`** — Expected: PASS
- [ ] **Step 5: Commit** — `feat(doc): Source with line index and zero normalization`

### Task 3: rmark-doc —— 树、Document、位置映射

**Files:**
- Create: `crates/doc/src/{node.rs, block.rs, inline.rs, document.rs, visible.rs, anchor.rs}`、`crates/doc/src/{document_tests,visible_tests,anchor_tests}.rs`（各自由 `#[cfg(test)] #[path = "..."] mod` 挂载）

**Interfaces:**
- Consumes: Task 2 的 `Source`。
- Produces:
```rust
#[derive(Debug, Clone, PartialEq)]
pub struct Node<T> { pub kind: T, pub span: Range<usize> }      // span 含标记符
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListMarker { Unordered(char), Ordered { start: u64 } }  // char ∈ {'-', '*', '+'}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Alignment { None, Left, Center, Right }
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MetadataKind { Yaml, Pluses }
#[derive(Debug, Clone, PartialEq)]
pub enum Block {
    Paragraph(Vec<Node<Inline>>),
    Heading { level: u8, inlines: Vec<Node<Inline>>, id: String },
    CodeBlock { lang: Option<String>, body: Range<usize> },
    List { marker: ListMarker, tight: bool, items: Vec<Node<Block>> },   // items 的 kind 全是 Item
    Item(Vec<Node<Block>>),
    BlockQuote(Vec<Node<Block>>),
    Table { alignments: Vec<Alignment>, head: Vec<Node<TableCell>>, body: Vec<Vec<Node<TableCell>>> },
    ThematicBreak,
    HtmlBlock,
    Frontmatter { kind: MetadataKind },
    FootnoteDef { label: String, number: usize, blocks: Vec<Node<Block>> },
}
#[derive(Debug, Clone, PartialEq)]
pub struct TableCell { pub inlines: Vec<Node<Inline>> }                // 以 Node<TableCell> 出现
#[derive(Debug, Clone, PartialEq)]
pub enum Inline {
    Text { text: String },                                            // 已反转义
    Code { text: String, content_span: Range<usize> },                // content_span 不含反引号
    Emphasis(Vec<Node<Inline>>), Strong(Vec<Node<Inline>>), Strikethrough(Vec<Node<Inline>>),
    Link { dest: String, title: Option<String>, dest_span: Range<usize>, children: Vec<Node<Inline>> },
    Image { dest: String, title: Option<String>, dest_span: Range<usize>, alt: Vec<Node<Inline>> },
    SoftBreak, HardBreak,
    TaskListMarker(bool),
    FootnoteRef { label: String, number: Option<usize> },
    HtmlInline { text: String },
}
pub struct HeadingRef<'a> { pub level: u8, pub id: &'a str, pub text: String, pub span: Range<usize> }
impl Document {
    pub fn new(source: Source, blocks: Vec<Node<Block>>) -> Self;     // 建锚点索引：id → span.start
    pub fn source(&self) -> &Source;
    pub fn text(&self) -> &str;
    pub fn revision(&self) -> u64;
    pub fn blocks(&self) -> &[Node<Block>];
    pub fn block_at(&self, offset: usize) -> Option<&Node<Block>>;    // 顶层块，二分 + 验证 end > offset
    pub fn anchor_target(&self, slug: &str) -> Option<usize>;
    pub fn line_range(&self, line: usize) -> Option<Range<usize>>;
    pub fn headings(&self) -> Vec<HeadingRef<'_>>;                    // 源码顺序
}
pub fn plain_text(inlines: &[Node<Inline>]) -> String;               // Text/Code 文本；SoftBreak → 空格；HardBreak → 换行符；Image → alt 文本
pub fn visible_ranges(inlines: &[Node<Inline>], out: &mut Vec<Range<usize>>); // 排序、相邻合并
pub fn slugify(heading_text: &str, taken: &mut HashSet<String>) -> String;
```
- `visible_ranges` 规则：`Text.span`（整个实体簇可见）、`Code.content_span`、`Emphasis/Strong/Strikethrough/Link.children` 递归；`Image`、`FootnoteRef`、`TaskListMarker`、`HtmlInline`、`SoftBreak`、`HardBreak` 不可见。
- `slugify`（GitHub 风格）：`to_lowercase()`；保留 Unicode 字母数字、`-`、`_`；空白 → `-`；其余丢弃；若已在 `taken` 中则追加 `-1`、`-2`…；最后插入 `taken`。

- [ ] **Step 1: 写失败测试**（三个 `*_tests.rs`）

`visible_tests.rs`：
```rust
#[test] fn emphasis_markers_are_invisible() { /* "**bold** x" → [2..6, 9..10] */ }
#[test] fn code_backticks_are_invisible() { /* "`code`" → [1..5] */ }
#[test] fn link_url_is_invisible() { /* "[t](u)" → [1..2] */ }
#[test] fn soft_break_is_invisible_and_adjacent_merge() { /* Text 0..1, SoftBreak 1..2, Text 2..3 → [0..1, 2..3]; Text 0..1 + Text 1..2 → [0..2] */ }
#[test] fn entity_cluster_is_visible_as_a_whole() { /* Text{text:"&", span:0..5} → [0..5] */ }
#[test] fn image_footnote_task_html_are_invisible() { /* 全部 → [] */ }
```
`anchor_tests.rs`：
```rust
#[test] fn slug_is_github_style() { let mut t = HashSet::new(); assert_eq!(slugify("Hello, World!", &mut t), "hello-world"); assert_eq!(slugify("中文 标题", &mut t), "中文-标题"); assert_eq!(slugify("--foo__bar", &mut t), "--foo__bar"); }
#[test] fn duplicates_get_numeric_suffix() { let mut t = HashSet::new(); assert_eq!(slugify("Intro", &mut t), "intro"); assert_eq!(slugify("intro", &mut t), "intro-1"); }
```
`document_tests.rs`（手工构造两个块：`Paragraph` span 0..3、`Heading{level:1,id:"intro"}` span 4..10）：
```rust
#[test] fn block_at_binary_searches_and_rejects_gaps() { /* block_at(2)=Paragraph, block_at(5)=Heading, block_at(3)=None, block_at(999)=None */ }
#[test] fn anchor_target_is_span_start() { assert_eq!(doc.anchor_target("intro"), Some(4)); assert_eq!(doc.anchor_target("nope"), None); }
#[test] fn plain_text_joins_children() { /* Strong[Text "a"] + SoftBreak + Text "b" → "a b"; HardBreak → 中间是换行符 */ }
```

- [ ] **Step 2: `cargo test -p rmark-doc`** — Expected: FAIL，类型未定义
- [ ] **Step 3: 实现六个文件**
- [ ] **Step 4: `cargo test -p rmark-doc`** — Expected: PASS
- [ ] **Step 5: Commit** — `feat(doc): block/inline tree with source spans, visible ranges, anchors`

---

### Task 4: rmark-parser + rmark-corpus

**Files:**
- Create: `crates/corpus/Cargo.toml`（`publish = false`，无依赖）、`crates/corpus/src/lib.rs`
- Create: `crates/parser/Cargo.toml`（deps: rmark-doc、pulldown-cmark；dev-deps: rmark-corpus）、`crates/parser/src/{lib.rs, options.rs, builder.rs}`
- Create: `crates/parser/tests/corpus/*.md`（8 个，见 Step 5）、`crates/parser/tests/{parse.rs, invariants.rs}`

**Interfaces:**
- Produces:
```rust
// rmark_corpus
pub fn stress(seed: u64, target_bytes: usize) -> String;   // xorshift64 驱动，段落/标题/列表/代码/表格/链接随机拼接直到 >= target_bytes
pub fn large_markdown(paragraphs: usize) -> String;        // 每 25 段一个 "## Section {n}"，段落 "Paragraph {i}: The quick brown fox jumps over the lazy dog. " ×3

// rmark_parser
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseOptions { pub tables: bool, pub strikethrough: bool, pub tasklists: bool, pub footnotes: bool, pub frontmatter: bool, pub heading_attributes: bool }
impl Default for ParseOptions { /* 全 true，heading_attributes false */ }
impl ParseOptions { pub fn pulldown(&self) -> pulldown_cmark::Options }   // ENABLE_TABLES | ENABLE_STRIKETHROUGH | ENABLE_TASKLISTS | ENABLE_FOOTNOTES | ENABLE_YAML_STYLE_METADATA_BLOCKS | ENABLE_PLUSES_DELIMITED_METADATA_BLOCKS | ENABLE_HEADING_ATTRIBUTES 按开关组合
pub fn parse(source: Source, opts: &ParseOptions) -> Document;
pub fn parse_str(text: &str, opts: &ParseOptions) -> Document;
pub fn to_html(text: &str, opts: &ParseOptions) -> String;   // pulldown_cmark::html::push_html 直通
```
- Builder 规则（`builder.rs`，帧栈）：
  - `Parser::new_ext(text, opts.pulldown()).into_offset_iter()`；`Start(tag, range)` 入帧，`End(_, _)` 出帧并以其 `Start` 的 range 为 `span`。
  - 连续 `Event::Text` 且 range 首尾相接 → 合并进前一个 `Text` 节点。
  - `Tag::List(Some(n))` → `Ordered{start:n}`；`None` → `Unordered(c)`，`c` = 第一个 `Item` 的 `span.start` 处的字节（必为 `-`/`*`/`+`，否则 `-`）。`tight` = 所有 `Item` 直接子级里没有 `Paragraph`。
  - `Tag::Heading{id,..}`：`heading_attributes` 开且 `id` 为 `Some` → 用之；否则 `slugify(plain_text(inlines))`，每文档一个 `taken` 集合。
  - `Tag::CodeBlock(Fenced(info))` → `lang` = info 首个空白前 token；`Indented` → `None`；`body` = 块内首个 Text start .. 末个 Text end。
  - `Tag::Table(aligns)` / `TableHead` / `TableRow` / `TableCell` 按结构落位。
  - `FootnoteDefinition(label)` 按出现顺序从 1 编号；`FootnoteReference(label)` 解析为 `number`（未定义为 `None`）。
  - `Tag::MetadataBlock(YamlStyle)` → `Frontmatter{Yaml}`，`PlusesDelimited` → `Pluses`。
  - `Event::Code(text, range)` → `content_span`：从 range 两端剥去反引号串；两端都有且首字符为空格、尾字符为空格时再各剥一个空格（CommonMark 规则）。
  - `Link`/`Image` 的 `dest_span`：在 span 内自 `](` 之后定位 `dest_url` 字节（跳过可选的 `<`），找不到（引用式链接）则 `span.end..span.end`。
  - `Event::Rule` → `ThematicBreak`；`Html` → `HtmlBlock`；`InlineHtml` → `HtmlInline{text}`；`TaskListMarker(b)` → `TaskListMarker(b)`。

- [ ] **Step 1: 实现 `rmark-corpus`**（纯函数，确定性：同 seed 同输出）并写 `crates/corpus/src/lib.rs` 内一个测试：`stress(7, 100_000).len() >= 100_000` 且两次调用结果相等。
- [ ] **Step 2: 写失败测试 `tests/parse.rs`**

夹具（Rust 字符串，`\n` 为真换行）：
```rust
const DOC: &str = "# Title\n\nHello **world** and `code`.\n\n- a\n- b\n\n1. x\n   1. y\n\n> q\n\n```rust\nfn main() {}\n```\n\n| L | C |\n|:--|:-:|\n| 1 | 2 |\n\n[a](http://u \"t\")\n\n![img](p.png)\n\nH &amp; T\n\nnote[^1]\n\n[^1]: def\n\n---\n";
```
断言一律用 `&DOC[span]` 比切片，不写数字偏移：
```rust
#[test] fn top_level_kinds_in_order() { /* Paragraph/Heading/List/BlockQuote/CodeBlock/Table/Paragraph/Paragraph/Paragraph/FootnoteDef/ThematicBreak 共 11 个顶层块，kind 顺序正确 */ }
#[test] fn spans_slice_back_to_source() { /* 标题 span 切片 == "# Title"；首段 == "Hello **world** and `code`."；hr == "---"；脚注定义 == "[^1]: def" */ }
#[test] fn heading_id_and_level() { /* level 1, id "title" */ }
#[test] fn lists_marker_tight_and_nested() { /* 无序表 Unordered('-') tight，两项切片 "- a"/"- b"；有序表 Ordered{start:1}，第二项内含嵌套 Item */ }
#[test] fn code_block_lang_and_body() { /* lang Some("rust")；&DOC[body] == "fn main() {}\n" */ }
#[test] fn table_alignments_and_cells() { /* alignments [Left, Center]；head 2 个 cell，body 1 行 2 个 cell；cell 文本 "L","C","1","2" */ }
#[test] fn link_and_image_dest_spans() { /* &DOC[link.dest_span] == "http://u"；title Some("t")；&DOC[image.dest_span] == "p.png"；alt 文本 "img" */ }
#[test] fn entity_is_decoded_but_span_is_raw() { /* Text.text == "H & T"；&DOC[span] == "H &amp; T" */ }
#[test] fn footnote_numbers_resolve() { /* ref number Some(1)；def number 1；未定义的 ref 为 None */ }
#[test] fn duplicate_headings_get_suffix() { /* "# Intro\n\n# Intro\n" → "intro", "intro-1" */ }
#[test] fn loose_list_detected() { /* "- a\n\n- b\n" tight=false；"- a\n- b\n" tight=true */ }
#[test] fn frontmatter_block() { /* "---\ntitle: x\n---\n\n# A\n" 首块 Frontmatter{Yaml}，切片 == "---\ntitle: x\n---" */ }
#[test] fn html_passthrough() { assert_eq!(to_html("# Hi\n", &ParseOptions::default()), "<h1>Hi</h1>\n"); }
```
- [ ] **Step 3: `cargo test -p rmark-parser`** — Expected: FAIL
- [ ] **Step 4: 实现 `options.rs` / `builder.rs` / `lib.rs`**
- [ ] **Step 5: 写 `tests/invariants.rs` + 8 个语料文件**

语料（`tests/corpus/`）：`paragraphs.md`、`lists.md`（含 20 层嵌套）、`tables.md`、`code.md`、`links.md`、`cjk.md`、`footnotes.md`、`edge-cases.md`（CRLF/LF 混合、制表符、一个 2000 字符的长单词、空文档片段、只有空白的行）。
```rust
#[test] fn spans_are_nested_ordered_and_in_bounds() { /* 对 tests/corpus/*.md 每个文件 + rmark_corpus::stress(7, 200_000)：递归断言 子 span ⊆ 父 span；兄弟按 start 排序且不重叠；0 <= start <= end <= len；Text 节点 span 非空；每个顶层块 block_at(span.start) 为 Some；heading id 唯一 */ }
#[test] fn visible_ranges_are_sorted_and_disjoint() { /* 每个段落/单元格 */ }
```
- [ ] **Step 6: `cargo test -p rmark-parser -p rmark-corpus`** — Expected: PASS
- [ ] **Step 7: Commit** — `feat(parser): pulldown-cmark to Document with source spans, options, corpus generator`

---

### Task 5: rmark-theme

**Files:**
- Create: `crates/theme/Cargo.toml`（deps: serde）、`crates/theme/src/{lib.rs, tokens.rs, defaults.rs}`、`crates/theme/tests/serde.rs`

**Interfaces:**
- Produces（全部 `#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]`；`Color` 另有 `const fn rgb(r, g, b) -> Self`（a = 255）和 `from_hex(&str) -> Color`（`#rrggbb`））：
```rust
pub struct Color { pub r: u8, pub g: u8, pub b: u8, pub a: u8 }
pub struct Fonts { pub body: Vec<String>, pub heading: Vec<String>, pub code: Vec<String> }   // heading 空 = 继承 body
pub struct Sizes { pub base: f32, pub heading: [f32; 6], pub code: f32, pub small: f32 }      // px
pub struct LineHeights { pub body: f32, pub heading: f32, pub code: f32 }                      // 倍数
pub struct Spacing {
    pub paragraph: f32, pub heading_top: [f32; 6], pub heading_bottom: [f32; 6],
    pub list_indent: f32, pub list_item_gap_tight: f32, pub list_item_gap_loose: f32,
    pub blockquote_indent: f32, pub blockquote_border_width: f32,
    pub code_padding: f32, pub code_block_radius: f32, pub code_inline_padding_x: f32,
    pub table_cell_padding_x: f32, pub table_cell_padding_y: f32, pub table_border_width: f32,
    pub hr_margin: f32, pub image_placeholder_width: f32, pub image_placeholder_height: f32,
    pub checkbox_size: f32, pub footnote_scale: f32,
}
pub struct LayoutTokens { pub max_content_width: f32, pub viewport_padding: f32 }
pub struct CodeColors { pub keyword: Color, pub string: Color, pub comment: Color, pub number: Color, pub function: Color, pub type_: Color, pub operator: Color, pub punctuation: Color, pub constant: Color, pub variable: Color }
pub struct Colors {
    pub bg: Color, pub text: Color, pub muted: Color, pub heading: Color, pub link: Color,
    pub code_text: Color, pub code_bg: Color, pub quote_border: Color, pub quote_text: Color,
    pub table_border: Color, pub table_header_bg: Color, pub hr: Color, pub selection: Color,
    pub scrollbar_thumb: Color, pub scrollbar_track: Color, pub image_placeholder_bg: Color,
    pub image_placeholder_border: Color, pub checkbox_border: Color,
}
pub struct Theme { pub fonts: Fonts, pub sizes: Sizes, pub line_heights: LineHeights, pub spacing: Spacing, pub layout: LayoutTokens, pub colors: Colors, pub code: CodeColors }
impl Theme { pub fn light() -> Self; pub fn dark() -> Self; }
```
- 默认值（`defaults.rs`，GitHub 风格）——light：`bg #ffffff, text #1f2328, muted #656d76, heading #1f2328, link #0969da, code_text #1f2328, code_bg #f6f8fa, quote_border #d0d7de, quote_text #59636e, table_border #d0d7de, table_header_bg #f6f8fa, hr #d0d7de, selection rgba(173,214,255,128), scrollbar_thumb rgba(0,0,0,77), scrollbar_track a=0, image_placeholder_bg #f6f8fa, image_placeholder_border #d0d7de, checkbox_border #d0d7de`；code：`keyword #cf222e, string #0a3069, comment #6e7781, number #0550ae, function #8250df, type_ #953800, operator #cf222e, punctuation #1f2328, constant #0550ae, variable #953800`。dark：`bg #0d1117, text #e6edf3, muted #8d96a0, heading #e6edf3, link #4493f8, code_text #e6edf3, code_bg #161b22, quote_border #3d444d, quote_text #9198a1, table_border #3d444d, table_header_bg #161b22, hr #3d444d, selection rgba(31,111,235,102), scrollbar_thumb rgba(255,255,255,77), image_placeholder_bg #161b22, image_placeholder_border #3d444d, checkbox_border #3d444d`；code：`keyword #ff7b72, string #a5d6ff, comment #8b949e, number #79c0ff, function #d2a8ff, type_ #ffa657, operator #ff7b72, punctuation #e6edf3, constant #79c0ff, variable #ffa657`。两套共用：fonts body `["Noto Sans","Segoe UI","Helvetica Neue","Arial"]`、heading `[]`、code `["Noto Sans Mono","Cascadia Code","Consolas","Menlo","DejaVu Sans Mono"]`；sizes base 16、heading `[32,24,20,18,16,16]`、code 14、small 13；line_heights body 1.5、heading 1.25、code 1.4；spacing paragraph 16、heading_top `[24,24,24,16,16,16]`、heading_bottom `[16,16,16,8,8,8]`、list_indent 28、gap_tight 2、gap_loose 16、blockquote_indent 16、border_width 4、code_padding 12、code_radius 6、inline_padding_x 4、cell_pad_x 12、cell_pad_y 6、table_border 1、hr_margin 24、placeholder 320×180、checkbox 16、footnote_scale 0.75；layout max_content_width 860、viewport_padding 24。

- [ ] **Step 1: 写失败测试 `tests/serde.rs`**
```rust
#[test] fn light_roundtrips_through_json() { let t = Theme::light(); let s = serde_json::to_string(&t).unwrap(); assert_eq!(serde_json::from_str::<Theme>(&s).unwrap(), t); }
#[test] fn dark_differs_where_it_must() { let (l, d) = (Theme::light(), Theme::dark()); assert_ne!(l.colors.bg, d.colors.bg); assert_eq!(l.sizes, d.sizes); assert_eq!(l.spacing, d.spacing); }
#[test] fn every_number_is_finite_and_non_negative() { /* sizes/spacing/layout 全部字段 is_finite() 且 >= 0；sizes 全部 > 0；line_heights >= 1.0 */ }
#[test] fn one_token_override_by_struct_update() { let t = Theme { colors: Colors { link: Color::rgb(1,2,3), ..Theme::light().colors }, ..Theme::light() }; assert_eq!(t.colors.link, Color::rgb(1,2,3)); assert_eq!(t.sizes.base, 16.0); }
```
- [ ] **Step 2: `cargo test -p rmark-theme`** — Expected: FAIL
- [ ] **Step 3: 实现**（`[dev-dependencies] serde_json`）
- [ ] **Step 4: `cargo test -p rmark-theme`** — Expected: PASS
- [ ] **Step 5: Commit** — `feat(theme): flat theme tokens with GitHub-style light/dark defaults`

### Task 6: rmark-highlight

**Files:**
- Create: `crates/highlight/Cargo.toml`（`[features] syntax-highlighting = ["dep:syntect", "dep:two-face"]`，default 开；syntect/two-face 为 optional deps）、`crates/highlight/src/{lib.rs, scope_map.rs, syntect_impl.rs}`、`crates/highlight/tests/highlight.rs`

**Interfaces:**
- Produces:
```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StyleClass { Keyword, String, Comment, Number, Function, Type, Operator, Punctuation, Constant, Variable }
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Span { pub range: Range<usize>, class: StyleClass }   // code 内的字节范围
pub fn highlight(lang: Option<&str>, code: &str) -> Vec<Span>;       // feature 关或语言未知 → Vec::new()
```
- `scope_map.rs`：`pub(crate) fn class_for(scope: &str) -> Option<StyleClass>`，前缀按此顺序首个命中：`constant.numeric`→Number、`string`→String、`comment`→Comment、`keyword.operator`→Operator、`keyword`→Keyword、`entity.name.function`|`support.function`|`meta.function-call`→Function、`entity.name.type`|`support.type`|`storage.type`|`entity.name.class`→Type、`punctuation`→Punctuation、`constant`→Constant、`variable`→Variable。
- `syntect_impl.rs`（`#[cfg(feature = "syntax-highlighting")]`）：`OnceLock<SyntaxSet>` = `two_face::syntax::syntax::extra_newlines()`；语法按 token（`find_syntax_by_token`）再按扩展名（`find_syntax_by_extension`）查找；`ParseState::new` 跨行保持状态，逐行 `parse_line(line, &set, &mut ScopeStack)`；对每个 `ScopeStackOp::Push(scope, char_range)`，若 `class_for` 命中且这些字节尚未被更早的 op 涂色，则涂色（**首个命中优先**）；字符范围按该行起点换算成字节；最后合并相邻同类、保证有序不重叠。

- [ ] **Step 1: 写失败测试 `tests/highlight.rs`**
```rust
#[cfg(feature = "syntax-highlighting")]
#[test] fn rust_keywords_strings_comments() {
    let code = "fn main() { let s = \"hi\"; // c\n}";
    let spans = highlight(Some("rust"), code);
    let cls = |s: &str| spans.iter().find(|sp| &code[sp.range.clone()] == s).map(|sp| sp.class);
    assert_eq!(cls("fn"), Some(StyleClass::Keyword)); assert_eq!(cls("let"), Some(StyleClass::Keyword));
    assert_eq!(cls("\"hi\""), Some(StyleClass::String)); assert_eq!(cls("// c"), Some(StyleClass::Comment));
}
#[test] fn unknown_language_and_empty_are_empty() { assert!(highlight(Some("nope-lang"), "x").is_empty()); assert!(highlight(None, "").is_empty()); }
#[cfg(feature = "syntax-highlighting")]
#[test] fn spans_are_ordered_disjoint_and_in_bounds() { /* 三行 python 片段：spans 按 start 递增、互不重叠、0..len 内；相邻同类已合并 */ }
```
- [ ] **Step 2: `cargo test -p rmark-highlight`** — Expected: FAIL
- [ ] **Step 3: 实现三个文件**
- [ ] **Step 4: `cargo test -p rmark-highlight && cargo test -p rmark-highlight --no-default-features`** — Expected: 两次 PASS（feature 关时 keyword 测试被 cfg 掉，其余通过）
- [ ] **Step 5: `rustup target add wasm32-unknown-unknown && cargo build -p rmark-highlight --target wasm32-unknown-unknown`** — Expected: 成功（syntect 的 fancy-regex 后端可编译到 wasm32）
- [ ] **Step 6: Commit** — `feat(highlight): semantic style spans via syntect/two-face, feature-gated`

---

### Task 7: 黄金字体 + LayoutEngine / FontStack 骨架

**Files:**
- Create: `tools/golden_fonts.py`、`crates/layout/tests/golden/fonts/{NotoSans-golden.ttf, NotoSansCJKsc-golden.otf, OFL.txt}`、`crates/layout/tests/golden/chars.txt`
- Create: `crates/layout/Cargo.toml`（deps: rmark-doc、rmark-theme、rmark-highlight、office-rs-fonts、peniko；dev-deps: rmark-corpus）、`crates/layout/src/{lib.rs, fonts.rs, fonts_tests.rs}`、`crates/layout/src/test_support.rs`（一行：`#[cfg(test)] #[path = "../../tests/golden/support/mod.rs"] pub mod test_support;`）、`crates/layout/tests/golden/support/mod.rs`

**Interfaces:**
- Produces:
```rust
pub struct FontStack { /* registry: FontRegistry, shaper: Option<(TextShaper, u64)> */ }
impl FontStack {
    pub fn new(loader: office_rs_fonts::FontLoader) -> Self;
    pub fn register_font_data(&mut self, data: Vec<u8>) -> bool;
    pub fn register_font_slice(&mut self, data: Vec<u8>, family_key: &str, slice_id: &str, display_name: Option<&str>) -> bool;
    pub fn registered_family_names(&self) -> Vec<String>;
    pub fn epoch(&self) -> u64;
    pub fn shaper(&mut self) -> &mut office_rs_fonts::TextShaper;   // epoch 与缓存不符时重建
}
pub struct LayoutEngine { /* fonts, theme */ }
impl LayoutEngine {
    pub fn new_native(theme: Theme) -> Self;     // FontLoader::new()，含系统字体
    pub fn new_wasm(theme: Theme) -> Self;       // FontLoader::new_wasm()，无系统字体——黄金测试只用这个
    pub fn fonts(&mut self) -> &mut FontStack;
    pub fn theme(&self) -> &Theme;
    pub fn set_theme(&mut self, theme: Theme);
}
// tests/golden/support/mod.rs（被 src/test_support.rs 与 tests/golden.rs 共用，唯一定义）
pub fn golden_fonts() -> (Vec<u8>, Vec<u8>);     // 读 tests/golden/fonts/{NotoSans-golden.ttf, NotoSansCJKsc-golden.otf}；缺失则 panic，绝不跳过
pub fn golden_engine() -> LayoutEngine;          // new_wasm(Theme::light()) + 依次注册两字体（assert 两次 true）
```
- `tools/golden_fonts.py`：fonttools 子集。参数 `--sources <dir>`（默认 glob `%USERPROFILE%/.cargo/git/checkouts/fonts-*/0d2a6da/sources`）、`--fixtures crates/layout/tests/golden/fixtures`、`--out crates/layout/tests/golden/fonts`。字符集 = ASCII 可打印字符 ∪ fixtures 目录全部 `.md` 的字符 ∪ 固定的常用 CJK 表（内置 3500 字 Junda 前缀的字符串常量）→ 写 `chars.txt`；对 `NotoSans-Regular.ttf` 与 `NotoSansCJKsc-Regular.otf` 各跑 `pyftsubset --text-file=chars.txt --layout-features=* --glyph-names --symbol-cmap --legacy-cmap --notdef-glyph --notdef-outline --recommended-glyphs --name-IDs=* --name-legacy --name-languages=*`；复制 `OFL.txt`。无 fixtures 目录时只用 ASCII ∪ CJK 表。

- [ ] **Step 1: 写脚本并生成字体**：`py -3.1 -m pip install fonttools` 然后 `py -3.1 -I tools/golden_fonts.py` — Expected: `crates/layout/tests/golden/fonts/` 下出现两个子集字体（各 < 1.5 MB）与 `OFL.txt`；再跑一次，字节相同（确定性）。
- [ ] **Step 2: 写失败测试 `fonts_tests.rs`**
```rust
#[test] fn golden_fonts_register_and_name_families() { let mut e = test_support::golden_engine(); let names = e.fonts().registered_family_names(); assert!(names.iter().any(|n| n == "Noto Sans")); assert!(names.iter().any(|n| n == "Noto Sans CJK SC")); }
#[test] fn epoch_bumps_per_successful_registration() { let mut e = LayoutEngine::new_wasm(Theme::light()); assert_eq!(e.fonts().epoch(), 0); let (sans, _) = test_support::golden_fonts(); assert!(e.fonts().register_font_data(sans)); assert_eq!(e.fonts().epoch(), 1); }
#[test] fn shaper_measures_text() { let mut e = test_support::golden_engine(); let spec = office_rs_fonts::FontSpec::default().with_size(16.0); let shaped = office_rs_fonts::shape_line(e.fonts().shaper(), "Hello", &spec, &[], &[]); assert!(shaped.advance > 0.0); assert_eq!(shaped.text_len, 5); assert!(!shaped.runs.is_empty()); }
```
- [ ] **Step 3: `cargo test -p rmark-layout`** — Expected: FAIL
- [ ] **Step 4: 实现 `fonts.rs` / `lib.rs` / `tests/golden/support/mod.rs`**
- [ ] **Step 5: `cargo test -p rmark-layout && cargo xtask layers`** — Expected: PASS；`layers: ok`（layout 没有碰 parley / vello / imaging）
- [ ] **Step 6: Commit** — `feat(layout): FontStack over office-rs-fonts, golden font subsets`

---

### Task 8: inline 展平、first-fit 断行器、行放置

**Files:**
- Create: `crates/layout/src/{types.rs, inline.rs, break_lines.rs, place.rs}`、`crates/layout/src/{inline_tests,break_lines_tests,place_tests}.rs`

**Interfaces:**
- Consumes: Task 3 `Node`/`Inline`/`Alignment`；Task 6 `StyleClass`；Task 7 `FontStack::shaper()`。
- Produces:
```rust
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect { pub x0: f32, pub y0: f32, pub x1: f32, pub y1: f32 }
impl Rect { pub fn new(x0: f32, y0: f32, x1: f32, y1: f32) -> Self; pub fn width(&self) -> f32; pub fn height(&self) -> f32; pub fn contains(&self, x: f32, y: f32) -> bool; }
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FontRole { Body, Heading, Code }
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RunStyle {
    pub role: FontRole, pub font_size: f32, pub bold: bool, pub italic: bool, pub underline: bool,
    pub strike: bool, pub link: bool, pub code: bool, pub image: bool, pub task: bool, pub footnote: bool,
    pub class: Option<rmark_highlight::StyleClass>,
}
impl RunStyle { pub fn body(size: f32) -> Self; pub fn heading(level: u8, sizes: &Sizes) -> Self /* bold, role Heading */; pub fn code(size: f32, class: Option<StyleClass>) -> Self; }
#[derive(Debug, Clone, PartialEq)]
pub struct FlatRun { pub range: Range<usize>, pub style: RunStyle }     // flat 字节范围
#[derive(Debug, Clone, PartialEq, Default)]
pub struct FlatText { pub text: String, pub runs: Vec<FlatRun>, pub map: Vec<(usize, usize)> }  // (flat_off, source_off) 断点，按 flat 排序
impl FlatText { pub fn source_of(&self, flat: usize) -> usize; pub fn flat_of(&self, source: usize) -> usize; }
pub fn flatten(inlines: &[rmark_doc::Node<rmark_doc::Inline>], base: RunStyle, out: &mut FlatText);
pub fn flatten_source_line(line_text: &str, style: RunStyle, source_start: usize, out: &mut FlatText);  // 源码模式；tab → 4 空格
pub fn split_ranges(runs: &[FlatRun], text_len: usize) -> Vec<Range<usize>>;   // 边界 = 各 run 起止去重排序 + text_len；windows(2) 每段推两次
pub struct LinePlan { pub cells: Vec<(usize, usize)>, pub advance: f32, pub trailing_ws: f32, pub hard_break: bool }
pub fn break_lines(shaped: &office_rs_fonts::ShapedText, width: f32) -> Vec<LinePlan>;
#[derive(Debug, Clone, PartialEq)]
pub struct StyledRun { pub run: office_rs_fonts::GlyphRun, pub style: RunStyle, pub synthetic_bold: bool }
#[derive(Debug, Clone, PartialEq)]
pub struct Cell { pub flat: Range<usize>, pub x: f32, pub advance: f32, pub style: RunStyle }
#[derive(Debug, Clone, PartialEq)]
pub struct PlacedLine { pub rect: Rect, pub baseline: f32, pub runs: Vec<StyledRun>, pub cells: Vec<Cell>, pub hard_break: bool }
pub fn place_line(plan: &LinePlan, shaped: &office_rs_fonts::ShapedText, flat: &FlatText, x0: f32, y0: f32, line_height: f32, align: Alignment, width: f32) -> PlacedLine;
pub fn line_metrics(shaped: &ShapedText, plan: &LinePlan, flat: &FlatText, theme: &Theme) -> (f32, f32);  // (line_height, baseline_offset)
pub fn shape_flat(stack: &mut FontStack, flat: &FlatText, theme: &Theme) -> office_rs_fonts::ShapedText;
```
- `flatten` 规则：`Text` 推 `text`，断点 `(flat_start → span.start)`、`(flat_end → span.end)`；文本中 `\t` 展开为 4 个空格；`Code` 推文本、`style.code = true`、role Code、字号 `sizes.code`；`Emphasis`→italic、`Strong`→bold、`Strikethrough`→strike、`Link`→link+underline，递归子节点；`Image` 推一个 U+FFFC、`style.image`；`TaskListMarker` 推 U+FFFC、`style.task`；`FootnoteRef` 推其编号十进制文本（`number` 为 None 时推原文 `[^label]`）、`style.footnote`、字号 × `footnote_scale`；`SoftBreak` 推一个空格（CRLF 的两字节 span 映射到这一个空格）；`HardBreak` 推 `\n`（强制断行）；`HtmlInline` 不推。递归深度超过 64 层时不再叠加样式、只展平文本。相邻相同样式的 run 合并为一个 `FlatRun`。
- `FlatText::source_of`：取最后一个 `flat_off <= flat` 的断点所在段；段内 `flat_len == src_len` 时线性偏移，否则吸附到段首（`flat_of` 对称）。
- `break_lines`（本计划唯一的算法代码）：
```rust
let mut lines = Vec::new(); let mut cur = LinePlan { cells: vec![], advance: 0.0, trailing_ws: 0.0, hard_break: false };
for (r, run) in shaped.runs.iter().enumerate() { for (c, cl) in run.clusters.iter().enumerate() {
    if !cur.cells.is_empty() {
        if shaped.is_mandatory_break_before(r, c) { let mut done = cur; done.hard_break = true; lines.push(done); cur = LinePlan::default(); }
        else if shaped.is_break_before(r, c) && cur.advance + cl.advance > width { lines.push(std::mem::take(&mut cur)); }
    }
    cur.cells.push((r, c));
    if cl.is_space_or_nbsp { cur.trailing_ws += cl.advance; } else { cur.advance += cur.trailing_ws + cl.advance; cur.trailing_ws = 0.0; }
} }
lines.push(cur); lines
```
- `line_metrics`：`ascent = max(metrics.ascender)`、`descent = max(-metrics.descender)`、`natural = ascent + descent`、`lh = max(metrics.line_height) * theme.line_heights.<role>`（role 取 cells 多数，至少 body）、`line_height = max(lh, natural)`、`baseline_offset = ascent + max(0.0, (line_height - natural) / 2.0)`。
- `place_line`：按 cells 逻辑序累计 `x`；同一 `ShapedRun` 的相邻 cluster 合成一个 `StyledRun`（glyph `x` = 累计 x + g.x，`y` = baseline + g.y）；样式取包含 `cluster.text_range.start` 的 `FlatRun`；`synthetic_bold = run.synthetic_bold`；每个 cluster 一个 `Cell`；对齐：Left → `x0`，Center → `x0 + (width - advance) / 2`，Right → `x0 + width - advance`；`rect = (x0, y0, x0 + advance, y0 + line_height)`。
- `shape_flat`：`RunStyleInfo[]`（每 FlatRun 一条：`font_size: Some(style.font_size)`、bold/italic/underline/strike 直传、`font_family` = theme 对应 role 的 families，空则 `None`）+ `split_ranges` → `shape_line(shaper, &flat.text, &FontSpec::default().with_size(base), &styles, &splits)`。

- [ ] **Step 1: 写失败测试**
`inline_tests.rs`：
```rust
#[test] fn escaped_text_maps_endpoints_and_snaps_inside() { /* Text{text:"a & b", span:0..9} → flat len 5；source_of(0)==0, source_of(5)==9, source_of(2)==0；Text "hello" 1:1 → source_of(3)==3 */ }
#[test] fn soft_break_is_one_space_even_for_crlf() { /* Text "a" 0..1, SoftBreak 1..3, Text "b" 3..4 → text "a b"，map [(0,0),(1,1),(2,3),(3,4)] */ }
#[test] fn nested_styles_merge_and_adjacent_runs_coalesce() { /* Strong[Emphasis[Text "x"], Text "y"]] → 一个 run，bold && italic */ }
#[test] fn placeholders_for_image_task_footnote() { /* Image → "\u{FFFC}" image=true；TaskListMarker(true) → "\u{FFFC}" task=true；FootnoteRef{number:Some(1)} → "1" footnote=true */ }
#[test] fn tab_expands_to_four_spaces() { /* Text "a\tb" → "a    b"，flat_of 指向 tab 字节 */ }
#[test] fn depth_cap_does_not_overflow() { /* 200 层 Strong 嵌套 → 文本仍完整展平 */ }
```
`break_lines_tests.rs`（用 `golden_engine()` 真实 shaping）：
```rust
#[test] fn wraps_at_width_without_losing_clusters() { /* 100 个 "word " at width 200 → lines.len() > 1；每行 advance <= 200.0；各行 cells 数之和 == shaped 总 cluster 数 */ }
#[test] fn hard_break_ends_line() { /* "a\nb" → 2 行，第一行 hard_break */ }
#[test] fn empty_text_gives_one_empty_line() { /* "" → 1 行，cells 空 */ }
#[test] fn unbreakable_word_overflows_without_panic() { /* 300 个 'x' at width 50 → 1 行，advance > 50 */ }
#[test] fn cjk_breaks_between_characters() { /* 12 个汉字 at 宽 ≈ 4 字 → 每行 ≤ 4 个 cluster */ }
```
`place_tests.rs`：
```rust
#[test] fn baseline_sits_inside_rect_and_glyphs_share_it() { /* "Hello" → rect.height() == line_height；所有 glyph 的 y 都等于 baseline（误差 < 0.01） */ }
#[test] fn cells_are_contiguous_and_ascending() { /* cells 的 flat 首尾相接，x 单调递增 */ }
#[test] fn center_alignment_shifts_first_cell() { /* align Center → cells[0].x ≈ x0 + (width - advance) / 2 */ }
```
- [ ] **Step 2: `cargo test -p rmark-layout`** — Expected: FAIL
- [ ] **Step 3: 实现四个文件**
- [ ] **Step 4: `cargo test -p rmark-layout && cargo xtask ratchet`** — Expected: PASS（测试在 `*_tests.rs`，ratchet 不受影响）
- [ ] **Step 5: Commit** — `feat(layout): inline flattening, first-fit breaker, line placement`

### Task 9: 文本块、块骨架、DocumentLayout、几何 API

**Files:**
- Create: `crates/layout/src/{text_block.rs, block.rs, document.rs, geometry.rs}`、`crates/layout/src/{text_block_tests,document_tests}.rs`

**Interfaces:**
- Consumes: Task 8 全部；Task 3 `Block`/`Document`；Task 5 `Theme`。
- Produces:
```rust
pub trait HitTest { fn hit(&self, x: f32, y: f32) -> Option<usize>; fn rect_of(&self, source: usize) -> Option<Rect>; fn line_rects(&self, range: &Range<usize>) -> Vec<Rect>; }
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode { Rendered, Source }
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LayoutOptions { pub show_frontmatter: bool, pub show_html_blocks: bool }   // Default: 都 false
#[derive(Debug, Clone, PartialEq)]
pub struct TextBlock { pub rect: Rect, pub flat: FlatText, pub lines: Vec<PlacedLine>, pub width: f32, pub align: Alignment }
impl TextBlock { pub fn layout(stack: &mut FontStack, theme: &Theme, inlines: &[Node<Inline>], base: RunStyle, width: f32, x0: f32, y0: f32, align: Alignment) -> TextBlock; }
impl HitTest for TextBlock { /* 逐行：先按 y 选行，再按 cell 中点选 cell；返回 cell.flat 对应的 source_of；rect_of 反向；line_rects 给与 range 相交的行中 cell 的矩形 */ }
#[derive(Debug, Clone, PartialEq)]
pub struct LaidBlock { pub span: Range<usize>, pub rect: Rect, pub content: BlockContent }
#[derive(Debug, Clone, PartialEq)]
pub enum BlockContent {
    Paragraph(TextBlock), Heading { level: u8, text: TextBlock },
    Code(CodeBlockLayout), List(ListLayout), Quote { border: Rect, children: Vec<LaidBlock> }, Table(TableLayout),
    Rule { line: Rect }, Image(ImageLayout), Footnote { number: usize, children: Vec<LaidBlock>, backref: Option<usize> },
    Html(CodeBlockLayout), Hidden, Pending,
}
pub struct CodeBlockLayout { pub rect: Rect, pub lines: Vec<PlacedLine>, pub lang: Option<String> }   // Task 10 填
pub struct ListLayout { pub items: Vec<LaidBlock>, pub markers: Vec<PlacedLine>, pub checkboxes: Vec<Option<Rect>>, pub depth: usize }   // Task 10
pub struct TableLayout { /* Task 11 */ }
pub struct ImageLayout { pub rect: Rect, pub alt: Option<PlacedLine>, pub url: String, pub intrinsic: Option<(u32, u32)> }   // Task 10
impl HitTest for LaidBlock { /* rect 不含 point → None；按 content 分派到子 HitTest；Pending/Hidden/Rule/Quote.border → None */ }
#[derive(Debug, Clone, PartialEq)]
pub struct DocumentLayout { pub blocks: Vec<LaidBlock>, pub total_height: f32, pub width: f32, pub content_x: f32, pub content_width: f32, pub mode: Mode, pub laid: usize, pub pending: bool }
impl LayoutEngine {
    pub fn layout(&mut self, doc: &Document, width: f32, mode: Mode, opts: &LayoutOptions) -> DocumentLayout;   // 全量（Task 12 起内部调 layout_viewport + 循环 layout_step）
}
impl DocumentLayout {
    pub fn content_width_for(width: f32, theme: &Theme) -> f32;   // min(width - 2*padding, max_content_width)
}
impl HitTest for DocumentLayout { /* doc 坐标：先按 rect.y 二分选块，再 LaidBlock::hit */ }
```
- 垂直节奏（`document.rs`）：首块前 `viewport_padding`；块前间距：当前块是 Heading → `heading_top[level]`，否则前一塊是 Heading → `heading_bottom[prev level]`，否则 `spacing.paragraph`；末尾再加 `viewport_padding`。`content_x = (width - content_width) / 2`。本任务只实现 `Paragraph`（含内联图片占位）与 `Heading`，其余 kind 一律 `BlockContent::Hidden`（高度 0），Task 10/11 逐个替换。
- `HitTest` 的偏移一律经过 `FlatText::source_of`，落在非字符边界时吸附到字符起点（`is_char_boundary` 检查）。

- [ ] **Step 1: 写失败测试**
`text_block_tests.rs`：
```rust
#[test] fn respects_width_and_map_round_trip() { /* "hello world " ×20 at width 300 → lines.len() > 1；每行 rect.width() <= 300；对每个 cell：rect_of(source_of(cell.flat.start)) 的中心 hit 回的偏移落在同一 cell 的 flat 范围内 */ }
#[test] fn non_boundary_offset_snaps_to_char_start() { /* "中文" 的 offset 1（在 '中' 中间）→ rect_of(1) == rect_of(0) */ }
#[test] fn empty_inlines_give_one_empty_line() { /* [] → 1 行，无 glyph，rect.height() > 0 */ }
```
`document_tests.rs`（用 `rmark_parser::parse_str` + `golden_engine()`；`[dev-dependencies] rmark-parser`）：
```rust
#[test] fn heading_is_taller_than_body() { /* "# T\n\ntext" → Heading 行高 > Paragraph 行高；总高 > 0 */ }
#[test] fn content_width_is_capped_and_centered() { /* width 2000 → content_width == 860，content_x == 570；width 500 → content_width == 452 */ }
#[test] fn empty_document_has_no_blocks_and_no_hits() { /* "" → blocks 空；hit_test(10,10) == None；total_height == 48.0 */ }
#[test] fn crlf_document_shaped_without_cr() { /* "a\r\nb" → 段落 flat.text 不含 '\r' */ }
#[test] fn hit_test_returns_char_boundaries_only() { /* CJK 段落：对块 rect 内 20×20 网格点 hit，所有 Some(off) 满足 doc.text().is_char_boundary(off) */ }
#[test] fn unknown_kinds_are_hidden_for_now() { /* "- a\n" 与 "```\nx\n```" → 对应块 content 为 Hidden（Task 10 替换） */ }
```
- [ ] **Step 2: `cargo test -p rmark-layout`** — Expected: FAIL
- [ ] **Step 3: 实现四个文件**
- [ ] **Step 4: `cargo test -p rmark-layout`** — Expected: PASS
- [ ] **Step 5: Commit** — `feat(layout): text blocks, LaidBlock tree, DocumentLayout geometry`

---

### Task 10: 列表、引用、代码块、分隔线、图片、脚注、HTML 块、源码模式

**Files:**
- Create: `crates/layout/src/{list.rs, code_block.rs, image.rs, footnote.rs, source_mode.rs}`、`crates/layout/src/{list_tests,code_block_tests,image_tests,source_mode_tests}.rs`
- Modify: `crates/doc/src/document.rs`（新增 `Document::footnote_refs(&self, number: usize) -> &[usize]`，`new` 时建索引）、`crates/layout/src/block.rs`（删掉 `Hidden` 的临时分派）、`crates/layout/src/document.rs`（`layout` 增加 `depth: usize` 内部递归；`LayoutEngine` 增加 `image_sizes: HashMap<String,(u32,u32)>` + `pub fn set_image_size(&mut self, url: &str, w: u32, h: u32)`）

**Interfaces:**
- Produces:
```rust
pub struct CodeBlockLayout { pub rect: Rect, pub lines: Vec<PlacedLine>, pub lang: Option<String> }               // 每行 PlacedLine 不换行
pub struct ListLayout { pub items: Vec<LaidBlock>, pub markers: Vec<PlacedLine>, pub checkboxes: Vec<Option<Rect>>, pub depth: usize }
impl HitTest for CodeBlockLayout { /* 行内 cell 命中；rect_of/line_rects 同 TextBlock */ }
impl HitTest for ListLayout { /* 分派 items；markers/checkboxes → None */ }
pub fn layout_code_lines(stack, theme, lines: &[&str] /*已按行拆好*/, style_for: impl Fn(usize /*abs_off*/) -> RunStyle, x0, y0, width) -> CodeBlockLayout;
```
- 规则：
  - **列表**：`depth` 来自递归深度；缩进 `x0 + list_indent`；marker 文本：`Unordered` → `["•","◦","▪"][depth % 3]`，`Ordered` → `"{n}."`（n = start + 序号）；marker 以 body 样式、`muted` 由 renderer 上色；若 item 首个 `Paragraph` 的首个 inline 是 `TaskListMarker`，则该 item 不画 marker、画 `checkbox_size` 方框（`checkboxes[i] = Some(rect)`），文本再缩进 `checkbox_size + 8`；item 内容宽 = `width - list_indent`（以及复选框时的额外缩进）；item 间垂直间距 `tight ? gap_tight : gap_loose`；宽度下限 50 px（`depth` 超过能容纳的层数后不再缩）。
  - **引用**：`border = (x0, y0, x0 + border_width, y1)`；子块在 `x0 + blockquote_indent`，宽 `width - blockquote_indent`；子块样式 `role Body`，颜色由 renderer 按 Quote 上下文处理（layout 在 `LaidBlock` 外不记颜色）。
  - **代码块**：`body` 切片按 `\n` 拆行（剥尾部 `\r`）；`highlight(lang, body)` 的 span 换算到绝对偏移；每行 `flatten_source_line` + `shape_line`；`x = rect.x0 + code_padding`，`y = rect.y0 + code_padding + i * code_line_height`（`line_metrics` 的 Code 倍数）；`rect` 宽 = 内容宽，高 = `2 * code_padding + n * lh`。
  - **分隔线**：上下各 `hr_margin`，`line = (x0, mid, x0 + width, mid + 1)`。
  - **块级图片**：`Paragraph` 去掉空白后恰好一个 `Image` → `ImageLayout`；无内在尺寸：占位 `placeholder_width × placeholder_height`（不超过内容宽，等比缩）；有尺寸（`image_sizes`）：`w = min(intrinsic_w, content_width)`、`h = w * intrinsic_h / intrinsic_w`；alt 文本以 `small` 字号居中放在占位中央；非块级图片仍走 Task 9 的 U+FFFC 占位（宽高 = `font_size`）。
  - **脚注定义**：`Footnote { number, children, backref }`：子块按列表布局，marker `"{n}."`；`backref = doc.footnote_refs(number).first()`。
  - **HTML 块 / 显示中的 frontmatter**：与代码块同形（无高亮，`muted` 由 renderer 上色）；frontmatter 默认 `Hidden`，`opts.show_frontmatter` 才显示；HTML 块 `opts.show_html_blocks`。
  - **源码模式**（`source_mode.rs`）：`pub fn layout_source(doc: &Document, stack: &mut FontStack, theme: &Theme, width: f32) -> Vec<LaidBlock>`——每个源码行一个 `LaidBlock { span: line_range, content: Paragraph(TextBlock) }`；行样式由 `doc.block_at(line_start)` 的 kind 决定：Heading → `RunStyle::heading`，CodeBlock/HtmlBlock/Frontmatter → `RunStyle::code(None)`，BlockQuote → body（renderer 上 quote 色），其余 body；tab 展开为 4 空格；`\r` 不在 `line_range` 内所以不进文本。

- [ ] **Step 1: 写失败测试**
`list_tests.rs`：
```rust
#[test] fn nested_list_indents_and_numbers() { /* "- a\n  - b\n\n1. x\n2. y\n" → 两个 List；第一个 depth 0 marker "•"，其 item 内含 depth 1 的 List marker "◦"；第二个 markers 文本 "1." "2." */ }
#[test] fn task_items_get_checkboxes_instead_of_markers() { /* "- [ ] a\n- [x] b\n" → 两 item checkboxes 为 Some，markers 为空；checkbox rect.width() == 16 */ }
#[test] fn loose_list_gaps_items_more_than_tight() { /* 同两项，loose 版本 item[1].rect.y0 - item[0].rect.y1 > tight 版本 */ }
#[test] fn deep_nesting_keeps_positive_width() { /* 20 层嵌套 → 最内层 Paragraph 的 width >= 50 且不 panic */ }
```
`code_block_tests.rs`：
```rust
#[test] fn code_lines_do_not_wrap_and_get_classes() { /* "```rust\nfn main() {}\nlet x = 1;\n```" → 2 行；每行 rect.width() <= content_width；"fn" 所在 cell 的 style.class == Some(Keyword) */ }
#[test] fn tabs_expand_in_code() { /* "\tfoo" 行 → flat 文本以 4 空格开头 */ }
#[test] fn html_block_renders_dimmed_unless_hidden() { /* "<div>\n" → show_html_blocks=false 时 Hidden；true 时 Html 带 1 行 */ }
```
`image_tests.rs`：
```rust
#[test] fn placeholder_until_intrinsic_size_known() { /* "![a](p.png)" → Image rect 320×180；engine.set_image_size("p.png", 640, 480) 再排 → 640×480；(2000,1000) → 860×430（±0.5） */ }
#[test] fn inline_image_is_an_object_placeholder() { /* "a ![i](u) b" → Paragraph；中间 cell 宽 ≈ 16（base 字号） */ }
```
`footnote_tests`（并入 `list_tests.rs` 文件末尾）：
```rust
#[test] fn footnote_def_has_number_and_backref() { /* "a[^1]\n\n[^1]: note\n" → Footnote{number:1, backref: Some(off_of_ref)} */ }
```
`source_mode_tests.rs`：
```rust
#[test] fn one_block_per_source_line_with_kind_styles() { /* "# T\n\ntext\n" → 3 个 LaidBlock；block[0] 的首 run style.role == Heading；block[2] 的 role == Body；rect_of(0) 落在第 0 行；hit 回偏移 0..1 */ }
#[test] fn crlf_lines_exclude_cr() { /* "a\r\nb" → 2 行，flat 文本分别为 "a"、"b" */ }
```
- [ ] **Step 2: `cargo test -p rmark-layout -p rmark-doc`** — Expected: FAIL
- [ ] **Step 3: 实现；删掉 Task 9 的 `Hidden` 临时分派**
- [ ] **Step 4: `cargo test -p rmark-doc -p rmark-layout && cargo xtask ratchet`** — Expected: PASS
- [ ] **Step 5: Commit** — `feat(layout): lists, quotes, code blocks, images, footnotes, html, source mode`

---

### Task 11: 表格

**Files:**
- Create: `crates/layout/src/table.rs`、`crates/layout/src/table_tests.rs`
- Modify: `crates/layout/src/block.rs`（`TableLayout` 定义落地、删占位）

**Interfaces:**
- Produces:
```rust
#[derive(Debug, Clone, PartialEq)]
pub struct ColumnLayout { pub x: f32, pub width: f32, pub align: Alignment }
#[derive(Debug, Clone, PartialEq)]
pub struct RowLayout { pub rect: Rect, pub cells: Vec<LaidBlock /* Paragraph */>, pub is_head: bool }
#[derive(Debug, Clone, PartialEq)]
pub struct TableLayout { pub rect: Rect, pub columns: Vec<ColumnLayout>, pub rows: Vec<RowLayout> }
impl HitTest for TableLayout { /* 行 → cell → 分派 */ }
pub fn layout_table(stack, theme, table: &Block::Table{..}, width, x0, y0) -> TableLayout;
```
- 列宽算法：对每列 i：`max_i` = 各 cell 整文 `shape_line` 的 advance 最大值；`min_i` = 各 cell 按 ASCII 空格切分后各段 `shape_line` advance 的最大值；可用宽 `avail = width - 2*pad_x*ncols`；若 `sum(max) <= avail` → `width_i = max_i`；否则固定 `{i | min_i == max_i}` 为 `min_i`，其余按 `(max_j - min_j)` 占比分配剩余宽并钳在 `[min_j, max_j]`；若 `sum(min) > avail` → 按 `min_j` 占比分配，每列至少 1 px。cell 文本以 `ColumnLayout.align` 在 `width_i` 内排版；行高 = max cell 高 + `2*pad_y`；表头行 `is_head = true`。

- [ ] **Step 1: 写失败测试**
```rust
#[test] fn columns_fit_available_width() { /* 3 列表格 → columns 宽之和 <= content_width；每列 x 递增 */ }
#[test] fn narrow_column_wraps() { /* 一列短、一列长文本，内容宽 300 → 长文本 cell 的 lines.len() > 1 */ }
#[test] fn alignment_propagates() { /* "|:--|--:|" → columns[0].align Left、columns[1].align Right；对应 cell 的 TextBlock.align 一致 */ }
#[test] fn unbreakable_cell_is_clamped_and_does_not_panic() { /* 300 个 'x' 的单元格 → 该列 width <= avail；cell 行 rect.width() <= 列宽；无 panic */ }
#[test] fn head_row_flagged() { /* rows[0].is_head && rows.len() == 2 */ }
```
- [ ] **Step 2: `cargo test -p rmark-layout`** — Expected: FAIL
- [ ] **Step 3: 实现**
- [ ] **Step 4: `cargo test -p rmark-layout`** — Expected: PASS
- [ ] **Step 5: Commit** — `feat(layout): auto table layout with min/max column widths`

---

### Task 12: 渐进布局与几何 API 收口

**Files:**
- Create: `crates/layout/src/progressive.rs`、`crates/layout/src/progressive_tests.rs`
- Modify: `crates/layout/src/document.rs`、`crates/layout/src/block.rs`

**Interfaces:**
- Produces:
```rust
impl LayoutEngine {
    pub fn layout_viewport(&mut self, doc: &Document, width: f32, mode: Mode, opts: &LayoutOptions, visible: Range<f32>) -> DocumentLayout;  // 只排与 [visible.start - h, visible.end + h] 相交（按估算高度）的块；其余 Pending
    pub fn layout_step(&mut self, layout: &mut DocumentLayout, doc: &Document, width: f32, opts: &LayoutOptions, budget: usize) -> bool;     // 从首个 Pending 起排最多 budget 块，重算 y；返回是否仍 pending
    pub fn set_image_size(&mut self, url: &str, w: u32, h: u32);   // Task 10 已有；此处让 Image 块在 DocumentLayout 中可按 url 失效：layout.invalidate_images() 由 component 调
}
impl DocumentLayout {
    pub fn hit_test(&self, x: f32, y: f32) -> Option<usize>;          // = HitTest::hit
    pub fn rect_of(&self, source: usize) -> Option<Rect>;
    pub fn line_rects(&self, range: &Range<usize>) -> Vec<Rect>;
    pub fn visible_source_range(&self, y: Range<f32>) -> Range<usize>;  // 与 y 相交的块的 span 并集
    pub fn y_of_source(&self, source: usize) -> Option<f32>;            // 所在叶块 rect.y0
    pub fn estimate_total_height(&self) -> f32;                          // pending 时：已排高 + 剩余块数 × (已排平均高或 48)
}
impl HitTest for DocumentLayout 见 Task 9（`DocumentLayout` 本身实现 `HitTest`，这些是它的便捷别名）。
```
- 估算高度：`pending` 块的 rect 高 = 已排块平均高（无已排块时 48 px）；`total_height` 在 pending 时 = 估算值，排完后 = 真值。

- [ ] **Step 1: 写失败测试**
```rust
#[test] fn viewport_first_leaves_a_pending_tail() { /* large_markdown(2000)，width 800，visible 0..600 → laid < blocks.len() && pending；循环 layout_step(.., 32) 直到 false；最终 laid == blocks.len()，pending == false */ }
#[test] fn progressive_result_equals_full_layout() { /* 上一步完成后 DocumentLayout（PartialEq）== 一次性 layout() 的结果 */ }
#[test] fn visible_source_range_covers_intersecting_blocks() { /* visible 0..600 → 返回范围非空且 start == 0；末尾 visible (total-1)..total → 范围包含最后块的 span */ }
#[test] fn y_of_source_scrolls_to_block_top() { /* "# T\n\npara" → y_of_source(5) == Heading 块 rect.y0 */ }
#[test] fn estimate_is_monotone_and_close() { /* 2000 段文档：估算总高在排完后与真值相等；排了一半时估算与真值相差 < 50% */ }
```
- [ ] **Step 2: `cargo test -p rmark-layout`** — Expected: FAIL
- [ ] **Step 3: 实现**
- [ ] **Step 4: `cargo test -p rmark-layout`** — Expected: PASS
- [ ] **Step 5: Commit** — `feat(layout): viewport-first progressive layout and geometry API`

---

### Task 13: 黄金摘要套件

**Files:**
- Create: `crates/layout/src/digest.rs`、`crates/layout/tests/{golden.rs, golden_fixtures.rs}`、`crates/layout/tests/golden/{fixtures/*.md, fixtures.manifest, baseline/*.txt}`、`crates/layout/examples/gen_large.rs`（dev；写 `12-large-1000.md` = `rmark_corpus::large_markdown(1000)`）
- Modify: `crates/layout/src/lib.rs`（`pub mod digest; pub use digest::layout_digest;`）、`crates/layout/tests/golden/chars.txt` + `fonts/*`（fixtures 写完后重跑 `tools/golden_fonts.py`）

**Interfaces:**
- Produces:
```rust
pub struct Digest(u64); impl Digest { new, u8, u32, usize, f32 /* to_bits */, str, finish -> u64 }   // 原样移植 D:/code/rword/crates/layout/src/digest.rs:33-79
pub fn layout_digest(layout: &DocumentLayout) -> u64;   // 排完后稳定；排除 laid/pending/revision/估算值
```
- 折叠内容（顺序即字节流，**冻结**）：`mode` 标签、`width`/`content_x`/`content_width`/`total_height` 的 f32 bits、`blocks.len()`；每块：kind 标签 u8、rect 四个 f32 bits、content 递归——`Paragraph`/`Heading{level}`/`Html`/`Code{lang}`：TextBlock（rect、width、align 标签、lines 数、每行 rect/baseline/hard_break、runs 数、每 run：font 内容哈希 u64、font.index、font_size、synthetic_bold、style 位集 u16、class 标签、glyph 数、每 glyph id/x/y/advance；cells 数、每 cell flat start/end/x/advance/style 位集）；`List`：depth、items 递归、markers 的 digest、checkboxes rect；`Quote`：border、children；`Table`：columns（x/width/align）、rows（rect/is_head/cells 递归）；`Rule`：line；`Image`：rect、intrinsic；`Footnote`：number、backref、children；`Hidden`/`Pending`：仅标签。字体哈希按 `peniko::Blob` id 缓存在 thread_local（rword 同款）。
- 基线文件格式：`rendered <16位hex>`、`source <16位hex>` 两行。`fixtures.manifest`：每行 `<name> <fnv1a-64-hex-of-file> <top-level block count>`。
- `update_permitted() -> bool = env RMARK_GOLDEN_UPDATE 已设 && env CI 未设`。

- [ ] **Step 1: 写 12 个 fixture `.md`**（每个 10–40 行；`02-lists.md` 含 20 层嵌套与任务列表；`04-code.md` 含 rust/python/未知语言与 tab；`09-cjk.md` 含中英混排、全角标点、emoji；`08-frontmatter-html.md` 含 YAML frontmatter 与 `<div>` 块）+ `gen_large.rs` 并运行生成 `12-large-1000.md`。
- [ ] **Step 2: 写 `tests/golden.rs`**
```rust
#[test] fn golden_matches_baseline() { /* 对每个 fixture × {Rendered, Source}：golden_engine() → parse_str → layout(800.0, mode, &LayoutOptions::default()) → layout_digest；与 baseline/<fixture>.txt 对应行比对；缺失文件 panic；update_permitted() 时改写并打印 "updated" */ }
#[test] fn digest_is_deterministic_across_engines() { /* 同 fixture 两个独立 golden_engine() → 相等 */ }
#[test] fn digest_moves_with_geometry_only() { /* Theme{sizes.base:18} → 不等；Theme::dark() → 相等（颜色不进几何） */ }
#[test] fn update_is_refused_under_ci() { /* 用 env 变量组合验证 update_permitted 的真值表（CI=1 时必为 false）——直接测函数，不改真实环境以外的东西，用临时 set/unset 并在 Drop 恢复 */ }
```
`tests/golden_fixtures.rs`：
```rust
#[test] fn fixtures_match_manifest() { /* 每个 .md 的 fnv1a 与 parse 后顶层块数 == manifest 行；manifest 无多余行 */ }
```
- [ ] **Step 3: 重跑 `py -3.1 -I tools/golden_fonts.py`**（chars.txt 覆盖新 fixture 的字符）— Expected: 字体文件可能变大；再跑一次字节相同。
- [ ] **Step 4: `cargo test -p rmark-layout --test golden`** — Expected: FAIL（无 baseline）
- [ ] **Step 5: 实现 `digest.rs`；`RMARK_GOLDEN_UPDATE=1 cargo test -p rmark-layout --test golden`** 生成基线 → 再不带变量跑 — Expected: PASS；`--test golden_fixtures` PASS
- [ ] **Step 6: 两次提交**（rword 规矩：夹具/字体与重基线分开）— `test(layout): golden fixtures, manifest, font subsets` 然后 `test(layout): golden digest baselines`
- [ ] **Step 7: `cargo test -p rmark-layout` 全绿 + `cargo xtask ratchet`** — Expected: PASS

### Task 14: rmark-renderer —— Scene 构建与 chrome

**Files:**
- Create: `crates/renderer/Cargo.toml`（deps: rmark-layout、rmark-theme、imaging、peniko、kurbo；dev-deps: rmark-parser）、`crates/renderer/src/{lib.rs, types.rs, scene.rs, blocks.rs, chrome.rs}`、`crates/renderer/tests/{scene.rs, support/mod.rs}`（`support/mod.rs` 一行：`#[path = "../../../layout/tests/golden/support/mod.rs"] pub mod golden;`）

**Interfaces:**
- Consumes: Task 9–12 的 `DocumentLayout` / `LaidBlock` / `PlacedLine` / `StyledRun` / `Rect`；Task 10 的 `ImageLayout`。
- Produces:
```rust
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Viewport { pub width: f32, pub height: f32, pub scroll_x: f32, pub scroll_y: f32 }
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScrollbarState { pub thumb_y: f32, pub thumb_h: f32 }
#[derive(Debug, Default)]
pub struct Chrome { pub selection: Option<Range<usize>>, pub hover_link: Option<Range<usize>>, pub scrollbar: Option<ScrollbarState>, pub focus: bool }
pub fn build_scene(layout: &DocumentLayout, theme: &Theme, viewport: &Viewport, chrome: &Chrome, images: &HashMap<String, peniko::ImageData>) -> imaging::record::Scene;
pub fn color_of(style: &RunStyle, theme: &Theme, in_quote: bool) -> peniko::Color;
```
- 绘制规则（`scene.rs` 编排，`blocks.rs` 每种 `BlockContent` 一个函数，`chrome.rs` 选区/滚动条/hover）：
  - 顺序：视口底色（`colors.bg`，`fill_rect`）→ **选区矩形**（`layout.line_rects(range)` 的每个 rect 平移到视口坐标，`colors.selection`）→ `push_fill_clip(视口 rect)` → 可见块（`rect.y1 > scroll_y && rect.y0 < scroll_y + height`，坐标减 `(0, scroll_y)`）→ `pop_clip()` → 滚动条。选区在文字**下面**。
  - 字形：每个 `StyledRun` → `FontData::new(run.font.data.clone(), run.font.index)`；`painter.glyphs(&font, color).font_size(run.font_size).font_embolden(Vec2::new(font_size / 24.0, 0.0))（仅 synthetic_bold）.draw(&Style::Fill(Fill::NonZero), glyphs)`，`Glyph{id, x, y}`（丢 advance）。颜色：`style.code` → `theme.code[class]`（class 为 None → `code_text`）；`style.link` → `link`；`role Heading` → `heading`；在 Quote 内 → `quote_text`；其余 `text`。`style.footnote` 的 run 整体上移 `font_size * 0.35`（上标）。
  - 背景类：行内 code cell → 圆角矩形 `code_bg`（`code_inline_padding_x`）；链接 → 下划线（`baseline + 2`，宽 1；hover 时宽 2）；删除线 → `baseline - font_size * 0.3`；引用 → `border` 矩形 `quote_border`；代码块 → 圆角矩形 `code_bg`（`code_block_radius`）+ 内容 clip；表格 → 表头行底色 `table_header_bg` + 每个单元格矩形描边 `table_border`（宽 `table_border_width`）；分隔线 → `hr` 矩形；图片 → 有 `images[url]` 时 `painter.draw_image(img.as_ref(), Affine::translate((x, y)) * Affine::scale((w / iw, h / ih)))`，否则占位圆角矩形 + 描边；任务复选框 → 方框描边 `checkbox_border`，已勾选再画对勾路径（kurbo `BezPath`）；脚注定义 marker `"{n}."` 与回到引用的 `↩` 以 `muted` 绘制。
  - 滚动条：`total_height > viewport.height` 时右侧宽 10 px 的轨道（`scrollbar_track`）与滑块（`scrollbar_thumb`，位置按 `scroll_y / total` 比例，最短 24 px）。
  - 源码模式：同一字形路径；不做行内 code 背景；代码块/引用规则按 `LaidBlock` 的 kind 不触发（源码模式的块全是 `Paragraph`）。

- [ ] **Step 1: 写失败测试 `tests/scene.rs`**（`golden::golden_engine()` 提供字体；辅助 `fn glyph_runs(scene) -> usize` 遍历 `scene.commands()` 的 `Draw(id)` → `scene.draw_op(id)` 统计 `Draw::GlyphRun`；`fn fills(scene) -> usize` 同理统计 `Draw::Fill`）
```rust
#[test] fn one_glyph_run_per_styled_run() { /* "Hello **big** world" → glyph_runs(scene) == layout 可见块的 StyledRun 总数 */ }
#[test] fn selection_adds_rects_only_for_visible_cells() { /* 选区覆盖 "**bold**" 整段 → fills 比无选区时恰好多 bold 文本的 cell 数，而不是 8 */ }
#[test] fn code_block_paints_one_background() { /* "```\nx\n```" → 恰好一个 code_bg 色的圆角矩形 Fill（按 brush 颜色计数） */ }
#[test] fn offscreen_blocks_are_culled() { /* large_markdown(2000)，scroll_y 到中段 → glyph_runs < 全量 glyph_runs */ }
#[test] fn empty_doc_draws_only_background() { /* "" → fills == 1，glyph_runs == 0，scene.validate().is_ok() */ }
#[test] fn link_underline_and_hover() { /* "[t](u)" → 无 hover 时 1 条 Stroke 宽 1；hover_link 覆盖 t → 宽 2 */ }
```
- [ ] **Step 2: `cargo test -p rmark-renderer`** — Expected: FAIL
- [ ] **Step 3: 实现五个文件**
- [ ] **Step 4: `cargo test -p rmark-renderer && cargo xtask layers`** — Expected: PASS（renderer 不依赖 parley）
- [ ] **Step 5: Commit** — `feat(renderer): DocumentLayout to imaging Scene with selection, links, chrome`

---

### Task 15: rmark-export —— 无头门面

**Files:**
- Create: `crates/export/Cargo.toml`（deps: rmark-doc、rmark-parser、rmark-theme、rmark-layout、rmark-renderer、imaging、peniko；dev-deps: rmark-corpus）、`crates/export/src/lib.rs`、`crates/export/tests/export.rs`、`crates/export/tests/support/mod.rs`（同 Task 14 的 golden 转接）

**Interfaces:**
- Produces:
```rust
pub fn to_html(text: &str, opts: &rmark_parser::ParseOptions) -> String;                      // = rmark_parser::to_html
pub fn render_to_scene(text: &str, theme: &Theme, width: f32, engine: &mut LayoutEngine, mode: Mode) -> (DocumentLayout, imaging::record::Scene);  // 全量 layout → build_scene（默认 Chrome、无图片）
```
- [ ] **Step 1: 写失败测试**
```rust
#[test] fn html_passthrough() { assert_eq!(to_html("# Hi\n", &ParseOptions::default()), "<h1>Hi</h1>\n"); }
#[test] fn scene_digest_matches_engine_layout() { /* 同一引擎：render_to_scene 的 layout digest == 手工 parse → layout() 的 digest；Scene validate ok */ }
#[test] fn scene_has_glyphs_for_text() { /* "abc" → Scene 中至少 1 个 GlyphRun */ }
```
- [ ] **Step 2: `cargo test -p rmark-export`** — Expected: FAIL
- [ ] **Step 3: 实现**
- [ ] **Step 4: `cargo test -p rmark-export && cargo xtask layers`** — Expected: PASS
- [ ] **Step 5: Commit** — `feat(export): headless to_html and render_to_scene facade`

---

### Task 16: rmark-component —— 只读门面

**Files:**
- Create: `crates/component/Cargo.toml`（deps: rmark-doc、rmark-parser、rmark-theme、rmark-layout、rmark-renderer、imaging、peniko、image；`[target.'cfg(target_arch = "wasm32")'.dependencies] web-time = "1"`（`Instant` 在 wasm 上的来源，与 rword 同）；`[features] editing = []`，default 开；dev-deps: rmark-corpus、rmark-parser）、`crates/component/src/{lib.rs, markdown_component.rs, callbacks.rs, event.rs, config.rs, render_target.rs, selection.rs, images.rs}`、`crates/component/src/selection_tests.rs`、`crates/component/tests/{component.rs, support/mod.rs}`（golden 转接）
- Modify: `crates/doc/src/document.rs`（新增 `pub fn link_at(&self, offset: usize) -> Option<&Inline>`：最内层包含 offset 的 `Link` 节点）

**Interfaces:**
- Consumes: Task 9–15 全部。
- Produces:
```rust
#[derive(Debug, Clone, PartialEq)]
pub struct MarkdownConfig { pub viewport_width: f32, pub viewport_height: f32, pub scale_factor: f32, pub theme: Theme, pub mode: Mode, pub parse_options: ParseOptions, pub layout: LayoutOptions, pub progressive: Progressive }
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Progressive { #[default] Off, Idle }          // 一期默认 Off；Idle 语义见 needs_frame
impl Default for MarkdownConfig { /* 800×600, 1.0, Theme::light(), Rendered, ParseOptions::default(), LayoutOptions::default(), Off */ }
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)] pub struct Modifiers { pub ctrl: bool, pub shift: bool, pub alt: bool }
#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum MouseButton { Left, Middle, Right }
#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum Key { A, Up, Down, Left, Right, PageUp, PageDown, Home, End }
#[derive(Debug, Clone, PartialEq)] pub enum ViewEvent { KeyDown { key: Key, modifiers: Modifiers }, MouseDown { button: MouseButton, x: f32, y: f32, modifiers: Modifiers, click_count: u16 }, MouseUp { button: MouseButton, x: f32, y: f32, modifiers: Modifiers }, MouseMove { x: f32, y: f32 }, MouseScroll { delta_x: f32, delta_y: f32 }, Resize { width: f32, height: f32 }, FocusGained, FocusLost }   // 字段名与 rword ViewEvent 对应变体一致
pub trait RenderTarget { fn draw_scene(&mut self, scene: &imaging::record::Scene) -> bool; }
#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum FrameNeed { Now, At(Duration), None }
#[derive(Debug, Clone, PartialEq, Eq)] pub enum LinkTarget { Url(String), Anchor(String), Footnote(usize) }
#[derive(Debug, Clone, PartialEq, Eq)] pub struct Hit { pub source_offset: usize, pub block: usize, pub link: Option<LinkTarget> }
#[derive(Debug, Clone, PartialEq, Eq)] pub struct OutlineItem { pub level: u8, pub id: String, pub text: String, pub source_offset: usize }
#[derive(Debug, Clone, PartialEq, Eq)] pub enum ImageState { Pending, Ready, Failed(String) }
pub trait ImageLoader: Send + Sync { fn request(&self, url: &str); }   // 宿主异步取字节后调 provide_image
#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum PointerCursor { Default, Text, Pointer }
// 回调别名：native 为 Box<dyn Fn(..) + Send>，wasm 为 Box<dyn Fn(..)>——两份 cb_bound 模块按 #[cfg(target_arch)] 门控（照 rword callbacks.rs）
pub type OnChangeCallback = Box<dyn Fn(&Source) + Send>;  pub type OnOutlineChangeCallback = Box<dyn Fn(&[OutlineItem]) + Send>;  pub type OnSelectionChangeCallback = Box<dyn Fn(Option<Range<usize>>) + Send>;  pub type OnLinkClickCallback = Box<dyn Fn(LinkTarget) + Send>;  pub type OnImageStateChangeCallback = Box<dyn Fn(&str, &ImageState) + Send>;  pub type OnLayoutCompleteCallback = Box<dyn Fn() + Send>;  pub type OnPointerCursorCallback = Box<dyn Fn(PointerCursor) + Send>;
impl MarkdownComponent {
    #[cfg(not(target_arch = "wasm32"))] pub fn new_native(config: MarkdownConfig) -> Self;   // LayoutEngine::new_native
    #[cfg(target_arch = "wasm32")] pub fn new_wasm(config: MarkdownConfig) -> Self;         // LayoutEngine::new_wasm
    pub fn config(&self) -> &MarkdownConfig;  pub fn theme(&self) -> &Theme;  pub fn set_theme(&mut self, theme: Theme);
    pub fn mode(&self) -> Mode;  pub fn set_mode(&mut self, mode: Mode);
    pub fn set_editable(&mut self, editable: bool) -> bool;  pub fn is_editable(&self) -> bool;   // 无 editing feature：参数 true 返回 false，状态不变
    pub fn load_source(&mut self, text: &str);  pub fn source(&self) -> &Source;  pub fn document(&self) -> &Document;
    pub fn revision(&self) -> u64;  pub fn is_dirty(&self) -> bool;  pub fn mark_saved(&mut self);
    pub fn register_font_data(&mut self, data: Vec<u8>) -> bool;  pub fn register_font_slice(&mut self, data: Vec<u8>, family_key: &str, slice_id: &str, display_name: Option<&str>) -> bool;
    pub fn set_viewport_size(&mut self, width: f32, height: f32);  pub fn viewport(&self) -> Viewport;  pub fn scroll_position(&self) -> (f32, f32);  pub fn scroll_to(&mut self, x: f32, y: f32);
    pub fn outline(&self) -> Vec<OutlineItem>;  pub fn layout(&self) -> &DocumentLayout;
    pub fn hit_test(&self, x: f32, y: f32) -> Option<Hit>;  pub fn rect_of(&self, source_offset: usize) -> Option<Rect>;   // 视口坐标
    pub fn scroll_to_source(&mut self, offset: usize);  pub fn scroll_to_anchor(&mut self, slug: &str) -> bool;
    pub fn visible_source_range(&self) -> Range<usize>;  pub fn code_block_source_at(&self, offset: usize) -> Option<&str>;
    pub fn selection(&self) -> Option<Range<usize>>;  pub fn set_selection(&mut self, sel: Option<Range<usize>>);  pub fn select_all(&mut self);
    pub fn selected_text(&self) -> String;  pub fn selected_source(&self) -> Option<&str>;
    pub fn set_image_loader(&mut self, loader: Arc<dyn ImageLoader>);  pub fn provide_image(&mut self, url: &str, result: Result<Vec<u8>, String>) -> bool;
    pub fn on_change(&mut self, cb: OnChangeCallback);  pub fn on_outline_change(&mut self, cb: OnOutlineChangeCallback);  pub fn on_selection_change(&mut self, cb: OnSelectionChangeCallback);  pub fn on_link_click(&mut self, cb: OnLinkClickCallback);  pub fn on_image_state_change(&mut self, cb: OnImageStateChangeCallback);  pub fn on_layout_complete(&mut self, cb: OnLayoutCompleteCallback);  pub fn on_pointer_cursor(&mut self, cb: OnPointerCursorCallback);
    pub fn handle_event(&mut self, event: &ViewEvent);  pub fn render(&mut self, target: &mut dyn RenderTarget);  pub fn needs_frame(&self) -> FrameNeed;
}
```
- 语义（测试逐条钉住）：
  - 三层脏标记 `needs_layout` / `needs_scene_update` / `scene_needs_paint`（私有）；`render()`：`update_layout`（`Progressive::Idle` 时每次 render 先视口内、再 `layout_step(.., 32)`）→ `update_scene` → `presented = target.draw_scene(&scene)`，`scene_needs_paint = !presented`。`needs_frame()`：任一脏标记 → `Now`；`pending` 尾巴 → `At(Duration::ZERO)`；否则 `None`。尾部排完时触发 `on_layout_complete`。
  - `load_source`：`revision += 1`，`saved = revision`（加载即干净），滚动归零，选区清空，全部脏；触发 `on_change(&source)`、`on_outline_change`。
  - 滚动钳制：`scroll_y ∈ [0, max(0, layout.estimate_total_height() - viewport.height)]`，`scroll_x = 0`。
  - 事件：`MouseScroll` → 滚动；`MouseDown{Left}` → 锚点 = hit 偏移，非 Shift 时选区清空，记录 `dragging`；`MouseMove` 且 dragging → `selection = Some(min..max(锚点, hit))`；Shift+MouseDown → 从现有锚点扩展；`click_count == 2` → 选包含该偏移的 `visible_ranges` 区段；`MouseUp` 与按下命中同一 `LinkTarget` → 派发（`Anchor` → `scroll_to_anchor`，`Footnote(n)` → 滚到定义块，`Url` → `on_link_click`）；`MouseMove` 改变 hover 的链接 → 场景脏 + `on_pointer_cursor(Pointer)`，否则 `Text`；`KeyDown`：Ctrl+A 全选，Up/Down ∓40 px，PageUp/Down ∓`0.875 * height`，Home/End 到顶/底。
  - `hit_test(x, y)`：`layout.hit_test(x + scroll_x, y + scroll_y)`；`link` = `doc.link_at(off)` 的 `dest` 以 `#` 开头 → `Anchor`，否则 `Url`；命中 `style.footnote` 的 cell → `Footnote(number)`。
  - `selected_text`（Rendered）：遍历与选区相交的顶层块；`Text` 节点当 `&source[span] == text` 时按源码子范围等比切片，否则部分选中即整段；`SoftBreak` → 空格，`HardBreak` → 换行；顶层块之间 `\n\n`，列表项之间 `\n`。源码模式：= `selected_source`。
  - 图片：首次排版后对每个 `ImageLayout.url` 不在存储且未请求过的调用 `loader.request`，状态 `Pending`；`provide_image` 用 `image::load_from_memory` 解码为 RGBA8 → `peniko::ImageData{format: Rgba8, alpha_type: Alpha}`，`engine.set_image_size`，全部脏，触发 `on_image_state_change(url, Ready)`；解码失败 → `Failed(err)`。

- [ ] **Step 1: 写失败测试 `tests/component.rs`**（辅助：`RecordingTarget{ scenes: usize }` 返回 true；`FailingTarget` 返回 false；`CountingLoader{ urls: Arc<Mutex<Vec<String>>> }`；`png_2x2()` 用 `image::RgbaImage::from_pixel(2,2,…).write_to(Cursor, ImageFormat::Png)` 生成字节；`center(rect)`）
```rust
#[test] fn load_source_resets_state_and_fires_callbacks() { /* revision 1；is_dirty false；scroll (0,0)；selection None；on_change 收到 revision 1；"# T" 的 outline 恰 1 项 level 1 id "t" */ }
#[test] fn needs_frame_transitions() { /* 新建 → Now；render 后（小文档）→ None；set_selection → Now；render → None */ }
#[test] fn scroll_is_clamped() { /* scroll_to(0, 1e9) → scroll_y == estimate_total_height - height（≥ 0）；scroll_x == 0 */ }
#[test] fn scroll_to_anchor_and_source() { /* "# A\n\n# B" → scroll_to_anchor("b") == true 且 scroll_y > 0；"zzz" → false；scroll_to_source(0) → scroll_y == 0 */ }
#[test] fn hit_test_reports_links() { /* "[t](http://u) [a](#x)"：在 t 中心 hit → Hit.link == Some(Url("http://u"))；在 a 中心 → Some(Anchor("x")) */ }
#[test] fn drag_selects_and_copies_visible_text() { /* "hi **world** end"：MouseDown 于 "world" 首、MouseMove 于 "world" 尾 → selection == Some(该 Text 节点 span)；selected_text == "world"；on_selection_change 收到 Some */ }
#[test] fn select_all_copies_blocks_with_blank_lines() { /* "a\n\nb" → select_all → selected_text == "a\n\nb"；selected_source == Some("a\n\nb") */ }
#[test] fn double_click_selects_visible_cluster() { /* "**bold** x" 在 bold 上 click_count 2 → selection == Some(2..6) */ }
#[test] fn ctrl_a_selects_all_and_keys_scroll() { /* KeyDown{A, ctrl} → selection == Some(0..len)；Down → scroll_y 40；PageDown → ≥ 300；Home → 0 */ }
#[test] fn link_click_dispatches_by_target_kind() { /* "[a](#b)\n\n## B" 点击 a → scroll_y > 0 且 on_link_click 未被调用；"[t](http://u)" 点击 → on_link_click(Some(Url("http://u")))，scroll_y 不变 */ }
#[test] fn set_editable_is_refused_without_feature() { assert!(!c.set_editable(true)); assert!(!c.is_editable()); }
#[test] fn image_placeholder_then_provided() { /* "![a](p.png)" → render 后 loader.urls == ["p.png"]，状态 Pending；provide_image("p.png", Ok(png_2x2())) → true；render 后 Ready；Image 块 rect 宽 == 2（intrinsic 2 ≤ 内容宽） */ }
#[test] fn source_mode_selection_is_raw_source() { /* set_mode(Source)；set_selection(0..5) → selected_text == &text[0..5] */ }
#[test] fn render_target_failure_keeps_frame_needed() { /* FailingTarget：render 后 needs_frame == Now */ }
```
- [ ] **Step 2: `cargo test -p rmark-component`** — Expected: FAIL
- [ ] **Step 3: 实现八个文件 + doc 的 `link_at`**
- [ ] **Step 4: `cargo test -p rmark-doc -p rmark-component && cargo xtask layers && cargo check -p rmark-component --target wasm32-unknown-unknown`** — Expected: PASS（wasm 交叉 check 通过：`new_wasm` 门控、回调无 Send 版本存在、`Instant` 走 `web-time`）
- [ ] **Step 5: Commit** — `feat(component): read-only MarkdownComponent facade with selection, links, scrolling, images`

---

### Task 17: 基准、性能基线、文档审计

**Files:**
- Create: `crates/parser/benches/parse.rs`、`crates/layout/benches/layout.rs`（criterion；`[dev-dependencies] criterion`）、`docs/design/01-architecture-overview.md`、`docs/design/perf-baseline.md`、8 个 `crates/*/README.md`
- Modify: `README.md`、`AGENTS.md`（Commands 补 bench 命令；Task Routing 指向 `docs/design/01`；注明 Plan A 已落地、Plan B/C 待写）

**Interfaces:**
- Produces: `cargo bench -p rmark-parser -p rmark-layout` 可运行；基准组：`parse_stress_1mb`（`stress(7, 1_000_000)` → `parse_str`）、`layout_full_1mb`（golden 引擎，width 800，Rendered）、`layout_viewport_first_1mb`（visible 0..600）。

- [ ] **Step 1: 写两个 bench 文件；`cargo bench -p rmark-parser -p rmark-layout`** — Expected: 三组数字输出
- [ ] **Step 2: 写 `docs/design/perf-baseline.md`**：日期、机器（CPU/系统）、命令、三组中位数，与 spec §6.2 目标并列；**没达标的如实写明**，不改目标、不藏数字。
- [ ] **Step 3: 写 `docs/design/01-architecture-overview.md`**（中文，≤120 行：定位、六层表、数据流图、三条铁律、与 rword 的差异、指向 spec 的链接）与 8 个 crate README（各一段 + 一行用法/状态）
- [ ] **Step 4: 更新根 `README.md`（rmark 是什么、当前状态"Phase 1 无头内核，adapter 陆续到来"、如何跑测试/bench、链接 spec 与本 plan）与 `AGENTS.md`**
- [ ] **Step 5: 全量验证**：`cargo test -j 2 --workspace && cargo xtask layers && cargo xtask ratchet && cargo clippy --no-deps --workspace` — Expected: 全绿
- [ ] **Step 6: Commit** — `docs: architecture article, crate READMEs, perf baseline, AGENTS routing`

---

## 自检记录

**Spec 覆盖**（spec 章节 → 任务）：§3 排版边界 → Task 7/8；§3 字体交付（native 注册面）→ Task 7/16，web 侧 font-runtime → Plan B；§3 wasm 预算 → Plan B（附录 B-10）；§5.3 doc 模型 → Task 2/3；§5.4 排版 → Task 8–12；§5.5 渲染 → Task 14；§5.6 门面（一期子集）→ Task 16；§5.7 高亮 → Task 6；§5.8 图片 → Task 10/16；§5.9 处理规则 → Task 10/14；§5.10 选择复制 → Task 16；§5.11 导出 → Task 15；§5.13 adapter → Plan B/C；§5.14 交付形态（`editing` feature 存在、`set_editable` 拒绝）→ Task 16；§6.1 黄金摘要 → Task 13；§6.2 性能 → Task 17；§7 工程约定 → Task 1。

**类型一致性**：`Rect`/`RunStyle`/`FlatText`/`PlacedLine`/`StyledRun`/`Cell`（Task 8）在 Task 9–16 同名同字段；`LaidBlock`/`BlockContent`（Task 9）在 Task 10/11 补全、未改名；`HitTest` 三方法全文一致；`Viewport` 定义在 renderer、component `pub use`；`LinkTarget::Footnote` 在 Task 16 引入（spec §5.6 只列两种，属追加，不改语义）。

**Review Focus 落点**：空文档 → Task 9 `empty_document_has_no_blocks_and_no_hits`、Task 14 `empty_doc_draws_only_background`；CRLF → Task 2、Task 8 `soft_break_is_one_space_even_for_crlf`、Task 9 `crlf_document_shaped_without_cr`、Task 10 `crlf_lines_exclude_cr`；不可断长 token → Task 8 `unbreakable_word_overflows_without_panic`、Task 11 `unbreakable_cell_is_clamped_and_does_not_panic`；深层嵌套 → Task 8 `depth_cap_does_not_overflow`、Task 10 `deep_nesting_keeps_positive_width`；非字符边界 → Task 9 `non_boundary_offset_snaps_to_char_start`、`hit_test_returns_char_boundaries_only`。

**留给实现者的**（spec §9 原有项 + 本计划新增）：`Node<T>` 最终类型形状；表格 min 宽的"词"切分是否升级为 UAX #14 切分；`FlatText::source_of` 在等长段外是否值得做字符级对齐；源码模式行样式的细粒度（块内逐 inline 着色）；bench 的 criterion 分组细节。
