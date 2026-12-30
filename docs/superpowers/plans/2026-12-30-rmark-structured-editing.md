# rmark 结构化变换 + 实时预览 / 所见即所得（Plan E）实施计划

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 让 rmark 从"源码模式能打字"（Plan D）变成"像 Typora 一样用"：**结构化变换**（加粗 / 斜体 / 删除线 / 代码 / 链接 / 标题 / 列表 / 任务 / 引用 / 代码块 / 分隔线 / 图片 / 表格增删 / 缩进——全部按最小写入规则作用于源码）、**实时预览**（焦点块按源码排，其余块渲染）、**所见即所得**（渲染模式下编辑只落在可见偏移）、块级编辑语义（Enter 续列表 / 续引用、块边界合并、Tab 缩进）、三线的 `execute` 命令面与 `FormatState` 回调、三个宿主的工具栏。显式格式化与文件保存是 Plan F。

**Architecture:** 变换是纯函数：`(doc, text, target, args) -> TransformResult { edits, caret, anchor }`，针对当前文本算出多个 `TextEdit`，组件**降序**施加、作为**一个** undo 组（附录 F-1）。每个变换的最小写入语义在 F-2 / F-3 逐条规定，表驱动测试以字符串相等 + "目标块之外字节不变"钉死（F-8）。排版新增 `Mode::LivePreview`：`LayoutOptions.focus` 指定焦点块，该块按源码行排，其余按树排（F-4）；渲染模式下光标 / 删除 / 输入只在可见偏移上发生（F-5）。`set_editable(true)` 不再强制源码模式（F-6）。

**Tech Stack:** 无新依赖。`rmark-editor` 新增对 `rmark-doc` 的依赖（第 5 层 → 第 1 层）。

**Spec:** `docs/superpowers/specs/2026-12-29-rmark-architecture-design.md`（§4.4 写入策略、§5.12 编辑模型、**附录 F**）。

**前置：** Plan D 已落地（`227cbd1`）。对接面：`rmark_editor::{TextEdit, GroupKind, History, apply_edit, motion fns}`；`MarkdownComponent::{apply_kind(edit, kind), apply_history_edits(edits, is_redo), rebuild_doc(text), update_layout(), scroll_to_caret(), fire_caret_change(), cursor(), set_cursor(), select(), selection(), set_editable(), set_mode(), on_caret_change()}`（`editing.rs`）；`Key::{Char, Enter, Backspace, Delete, Tab, Escape, Left, Right, Up, Down, Home, End, A, PageUp, PageDown}`；`rmark_layout::{Mode::{Rendered, Source}, LayoutOptions{show_frontmatter, show_html_blocks}, layout_source(doc, stack, theme, width), document::layout_block}`；`rmark_doc::{Document::block_at/link_at/visible_ranges/headings, ListMarker, Alignment, Node, Block, Inline, TableCell}`。

**参照仓库：** `D:/code/rword`——`crates/component/src/format_state.rs`（`FormatState` 的形状与 `on_format_change` 触发时机）、`crates/xilem-app/src/ribbon/tabs/home.rs`（工具栏如何按 `FormatState` 显示激活态）、`crates/web-app/src/composables/useWord.ts`（`onFormatChange` 的宿主镜像）。只读参照。Typora / Obsidian 的行为作为 F-3 块级语义的参照（不读源码）。

## Global Constraints

- Plan A–D 的全局约束继续有效。
- **最小写入是硬约束**：每个变换的测试必须断言"目标块之外每个字节不变"（F-8）；任何"顺手"归一化（对齐表格竖线、统一 marker、补空行）都是 bug——那是 Plan F 的显式格式化。
- 变换产出的编辑针对**当前文本**；组件按 `range.start` 降序施加（F-1）；`apply_edits` 要么全部施加、要么一个都不施加（先在克隆上验证）。
- 渲染模式（`Rendered` / `LivePreview`）下的光标、选区两端、删除边界、输入点**必须是可见偏移**（落在 `visible_ranges` 内）；`Source` 模式不变。
- 行尾：一切新插入的换行用文档主导行尾；Tab 缩进串跟随所在行的缩进风格（Plan D 规则）。
- `editing` feature 贯通不变；`/view` 构建（`--no-default-features`）必须继续编译，且不含 `execute` / `formatState`。
- 黄金摘要：`Rendered` / `Source` 基线**不得移动**（本 plan 的布局改动只在 `LivePreview` 分支）；新增 `live-preview` 基线行。
- 本机：`cargo test -j 2`；gpui 两 crate 只在 Windows。

## Review Focus

1. **变换落在块边界与非字符边界上**——选区起点在空行、在标记符上、在多字节字符中间：吸附到最近可见边界或块首，不 panic、不产生非法 `TextEdit`（Task 2、Task 3）。
2. **嵌套与相邻**——粗体套斜体再加粗（去嵌套而不是套第三层）；两个相邻列表项一个 `-` 一个 `*`（新项沿用**本列表**的 marker）；表格里加一列后分隔行也多一格（Task 2、Task 3）。
3. **焦点块切换时的滚动与高度跳变**——从渲染态进入标题块（变矮成源码行）再离开，插入符始终在视口内、不出现空白跳帧（Task 5、Task 6）。
4. **所见即所得下 Enter / Backspace 的块语义**——Backspace 在加粗文字开头删的是前一个字符而不是 `**`；在列表项首个可见字符上 Backspace 是合并而不是删 marker（Task 6）。
5. **Tab 在原生线被框架抢走**——masonry / gpui 的默认焦点遍历会把 Tab 从可编辑视图移走；可编辑时 Tab 必须 `set_handled` / 阻止传播（Task 8、Task 9 的验收项）。

---

### Task 1: 基础设施——`GroupKind::Transform`、`apply_edits`、doc 查询、行前缀解析

**Files:**
- Modify: `crates/editor/Cargo.toml`（deps: rmark-doc）、`src/{lib.rs, history.rs, text_edit.rs}`、`src/{history_tests,text_edit_tests}.rs`
- Modify: `crates/doc/src/{document.rs, lib.rs}`；Create: `crates/doc/src/{prefix.rs, prefix_tests.rs}`、`crates/doc/src/document_query_tests.rs`

**Interfaces:**
- Produces:
```rust
// rmark-editor
pub enum GroupKind { Typing, Deleting, Replace, Paste, ImeCommit, Transform, Other }   // + Transform：永不合并
impl History { pub fn record_group(&mut self, inverses: Vec<TextEdit>, kind: GroupKind, caret_after: usize, now_ms: u64); }   // 整组一个 undo 单元
/// 对 `text` 降序施加 `edits`（按 range.start 从大到小，互不重叠），返回按"撤销施加顺序"排列的反向列表；任一编辑非法 → 整体不施加。
pub fn apply_edits(text: &mut String, edits: &[TextEdit]) -> Result<Vec<TextEdit>, EditError>;
// rmark-doc
impl Document {
    pub fn inline_path_at(&self, offset: usize) -> Vec<&Node<Inline>>;        // 由外到内，包含 offset 的所有行内容器与最内层 Text/Code
    pub fn text_node_at(&self, offset: usize) -> Option<&Node<Inline>>;       // 最内层 Text / Code
    pub fn list_context_at(&self, offset: usize) -> Option<ListContext<'_>>;
    pub fn table_cell_at(&self, offset: usize) -> Option<CellRef<'_>>;
    pub fn block_of_line(&self, line: usize) -> Option<&Node<Block>>;          // 该行（去前导空白后）所属的顶层块
}
pub struct ListContext<'a> { pub list: &'a Node<Block>, pub marker: ListMarker, pub tight: bool, pub depth: usize, pub item: &'a Node<Block>, pub item_first_line: Range<usize> }
pub struct CellRef<'a> { pub table: &'a Node<Block>, pub row: usize, pub col: usize, pub is_head: bool, pub cell: &'a Node<TableCell>, pub alignments: &'a [Alignment], pub row_count: usize, pub col_count: usize }
// prefix.rs（纯函数）
pub enum MarkerText { Bullet(char), Ordered(u64, char), Task(bool, char) }   // Task 带列表 marker
pub struct LinePrefix { pub indent: Range<usize>, pub marker: Option<(Range<usize>, MarkerText)>, pub quote_marks: Vec<Range<usize>>, pub heading: Option<Range<usize>>, pub content_start: usize }
pub fn line_prefix(text: &str, line: Range<usize>) -> LinePrefix;           // 行范围不含换行；识别 `  ` 缩进、`- `/`* `/`+ `/`n. `/`n)`、`- [ ]`/`- [x]`、`> ` 链、`#`…`###### `
pub fn marker_width(m: &MarkerText) -> usize;                                // 含尾随空格
pub fn dominant_eol(text: &str) -> &str;                                      // "\r\n" 或 "\n"
pub fn adjacent_list_marker(doc: &Document, offset: usize) -> Option<ListMarker>;   // 偏移所在块的前 / 后紧邻顶层块若为 List，给其 marker
```
- `line_prefix` 的顺序：缩进 → 列表 marker（可带任务框）→ 引用 `>` 链（可 interleaved：`- > text`）→ 标题 `#` 串 → `content_start`。

- [ ] **Step 1: 写失败测试**
`history_tests.rs` 追加：
```rust
#[test] fn record_group_is_one_undo_unit_and_never_merges() { /* 两次 record_group(Transform) 各一组；record_group 后紧接 record(Typing) 不并入 */ }
```
`text_edit_tests.rs` 追加：
```rust
#[test] fn apply_edits_back_to_front_and_inverse_in_order() { /* "abc" 上 insert(3,"d") 与 insert(0,"x")（任意顺序给出）→ "xabcd"；反向按序施加回到 "abc" */ }
#[test] fn apply_edits_is_all_or_nothing() { /* 一个合法 + 一个越界 → Err，文本不变 */ }
```
`prefix_tests.rs`：
```rust
#[test] fn parses_indent_marker_task_quote_heading() { /* "- [x] item" → Bullet 任务 已勾选；"  1. a" → indent 2 + Ordered(1,'.')；"> > q" → 两条 quote_marks；"### h" → heading 3..4；"- > x" → marker 后 quote */ }
#[test] fn plain_and_blank_lines() { /* "text" → 全 None，content_start 0；"   " → indent 0..3，content_start 3；"" → 空行 */ }
#[test] fn marker_width_and_eol() { /* Bullet 2，Ordered(1)=3，Task 4（"- [ ] "）；"a\r\nb" → "\r\n"；"" → "\n" */ }
```
`document_query_tests.rs`（用 `rmark_parser::parse_str`）：
```rust
#[test] fn inline_path_and_text_node() { /* "a **b *c*** d" 偏移在 c → 路径 [Strong, Emphasis, Text]；text_node_at 为 Text "c" */ }
#[test] fn list_context_depth_marker_tight() { /* "- a\n  - b\n" 偏移在 b → depth 1, marker Star, item 首行范围；松散列表 tight == false */ }
#[test] fn table_cell_ref_and_adjacent_list_marker() { /* 两行两列表 → cell_at 给 row/col/is_head/row_count/col_count；"- x\n\n- y" 第二项的 adjacent 为 Bullet('-') */ }
```
- [ ] **Step 2: `cargo test -p rmark-editor -p rmark-doc`** — Expected: FAIL
- [ ] **Step 3: 实现**
- [ ] **Step 4: `cargo test -p rmark-editor -p rmark-doc && cargo xtask layers`** — Expected: PASS（editor → doc 边合法）
- [ ] **Step 5: Commit** — `feat(editor,doc): transform groups, multi-edit apply, document queries, line prefix parser`

---

### Task 2: 行内变换——加粗 / 斜体 / 删除线 / 代码 / 链接

**Files:**
- Create: `crates/editor/src/transforms/{mod.rs, result.rs, inline.rs, inline_tests.rs}`

**Interfaces:**
- Produces:
```rust
pub struct TransformResult { pub edits: Vec<TextEdit>, pub caret: usize, pub anchor: Option<usize> }   // 针对"施加后"的文本；anchor None = 折叠
impl TransformResult { pub fn none_at(caret: usize) -> Self; /* edits 空 */ }
#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum InlineKind { Strong, Emphasis, Strikethrough }
/// 定界串风格：取该段落内同类节点的定界源文本（`**` vs `__`、`*` vs `_`），多数优先；没有则默认。
pub fn delimiter_for(doc: &Document, block_offset: usize, kind: InlineKind) -> &'static str;
pub fn toggle_inline(doc: &Document, text: &str, selection: Range<usize>, kind: InlineKind) -> TransformResult;
pub fn toggle_code_span(doc: &Document, text: &str, selection: Range<usize>) -> TransformResult;
pub fn wrap_link(doc: &Document, text: &str, selection: Range<usize>, url: &str, title: Option<&str>) -> TransformResult;
```
- 规则（F-2）：
  - `toggle_inline`：若 `inline_path_at(selection.start)` 含该种类节点 N 且 `selection` ⊆ N 的内部可见范围（折叠光标也算）→ **去包裹**：删除 N 的开 / 闭定界串（`N.span` 的首尾各 `delim.len()` 字节），结果选区 = N 内部范围；否则**包裹**：在 `selection` 两端各插 `delimiter_for`，结果选区不变（仍指向内部文本）；选区跨越多个块时只在起止块内包裹？——**不跨块**：跨块选区按"每段各自包裹"（按块切分，逐块处理），测试至少一例跨两个段落。
  - `toggle_code_span`：非空选区 → 反引号串长 = 选区内最长反引号串 + 1（≥1），首或尾为反引号时内侧补一个空格；空选区 → 插入 "``" 光标在中间；光标在既有 Code 内 → 去掉反引号。
  - `wrap_link`：非空选区 → `[sel](url)` + 可选 ` "title"`，选区不变；空选区 → `[](url)`，光标在 `[` 后（anchor None）。
  - 包裹点若落在非可见偏移（标记符上 / 空行上）→ 吸附到所在块最近可见边界（Review Focus 1）。

- [ ] **Step 1: 写失败测试 `inline_tests.rs`**（表驱动：输入、选区、期望文本、期望选区；并断言块外字节不变）
```rust
#[test] fn bold_wraps_and_unwraps() { /* "hello" 1..4 → "h**ell**o"，选区 2..5；再 toggle → 回 "hello"，选区 1..4 */ }
#[test] fn bold_caret_inside_run_unwraps_whole_run() { /* "a **b** c" 光标 4 → "a b c"，选区 2..3 */ }
#[test] fn bold_nested_emphasis_unwraps_rather_than_triple() { /* "a ***b*** c" 光标 4 + Bold → "a *b* c"；+ Emphasis → "a **b** c" */ }
#[test] fn delimiter_follows_existing_style() { /* 段落内已有 "__x__" → 新加粗用 "__"；"*" vs "_" 同理 */ }
#[test] fn bold_across_two_paragraphs_wraps_each() { /* "ab\n\ncd" 选 0..6 → "**ab**\n\n**cd**"，选区跨两段 */ }
#[test] fn code_span_picks_fence_length_and_pads() { /* 选区 "a`b" → "``a`b``"；选区 "`x" → "`` `x ``" */ }
#[test] fn link_wrap_and_empty_selection() { /* "word" 0..4 + url "u" → "[word](u)"；空选区 → "[](u)" 光标 1 */ }
#[test] fn selection_on_marker_snaps_to_visible() { /* "a **b** c" 选区落在 "**" 上（3..4）→ 吸附后结果仍是合法包裹，块外字节不变 */ }
```
- [ ] **Step 2: `cargo test -p rmark-editor`** — Expected: FAIL
- [ ] **Step 3: 实现 `transforms/inline.rs`（吸附用 `visible_ranges`；跨块用 `block_of_line` 切分）`
- [ ] **Step 4: `cargo test -p rmark-editor && cargo xtask ratchet`** — Expected: PASS
- [ ] **Step 5: Commit** — `feat(editor): inline transforms—emphasis/strong/strike/code/link with style-following delimiters`

### Task 3: 块级变换——标题 / 列表 / 任务 / 引用 / 代码块 / 分隔线 / 图片 / 表格 / 缩进 / 合并 / 拆分

**Files:**
- Create: `crates/editor/src/transforms/{block.rs, block_tests.rs}`；Modify: `transforms/mod.rs`

**Interfaces:**
- Produces（全部针对当前 `text`，返回 `TransformResult`；坐标 `at` 为任意源码偏移，先吸附到所在块）:
```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum ListKind { Bullet, Ordered, Task }
pub fn set_heading(doc, text, at, level: Option<u8>) -> TransformResult;                 // None = 取消标题
pub fn toggle_list(doc, text, at, kind: ListKind) -> TransformResult;                     // 段落 → 该类列表项；同类项 → 退出列表；异类项 → 换 marker
pub fn toggle_blockquote(doc, text, at) -> TransformResult;                               // 段落/项 → 每行加 "> "；在顶层引用内 → 去掉整段引用的 "> "
pub fn make_code_block(doc, text, selection: Range<usize>, lang: Option<&str>) -> TransformResult;   // 包围栏 / 对已有代码块去围栏
pub fn insert_horizontal_rule(doc, text, at) -> TransformResult;                           // 所在块之后：eol eol "---" eol
pub fn insert_image(doc, text, at, url: &str, alt: &str) -> TransformResult;              // 光标处插入 "![alt](url)"
pub fn insert_table(doc, text, at, rows: usize, cols: usize) -> TransformResult;           // 所在块之后插入表头 + 分隔行 + rows 行空表体；光标在第一格
pub fn table_insert_row(doc, text, at) -> TransformResult;  pub fn table_insert_column(doc, text, at) -> TransformResult;
pub fn table_delete_row(doc, text, at) -> TransformResult;  pub fn table_delete_column(doc, text, at) -> TransformResult;
pub fn indent_item(doc, text, at, outdent: bool) -> TransformResult;                      // 列表项 Tab / Shift+Tab
pub fn join_blocks(doc, text, at, forward: bool) -> TransformResult;                      // 块首 Backspace（forward=false，并入前块）/ 块尾 Delete（forward=true）
pub fn split_block(doc, text, at, soft: bool) -> TransformResult;                         // Enter / Shift+Enter，带前缀继承
```
- 规则（F-2 / F-3；"块" = `block_of_line` 的顶层块，"项" = `list_context_at`）：
  - **set_heading**：Paragraph → 首行前插 `"#".repeat(level) + " "`；Heading（ATX）→ 替换 `line_prefix.heading` 范围；Heading（setext，首行无 `#`）→ 首行插 ATX 前缀 + 删掉下划线行（含其前导换行）；level None → 删 `#` 串。光标在块内保持相对位置；落在被删下划线上 → 移到首行末。
  - **toggle_list**：Paragraph → 每行加前缀：首行 `marker`，续行缩进 `marker_width(marker)`；marker 取 `adjacent_list_marker` 中同种类者（Bullet 任一字符、Ordered 任一）、否则 `- ` / `1. ` / `- [ ] `。Item 且同类 → **退出**：去掉该项每行的 marker / 缩进（列表只有这一项时整个列表变段落）；列表有多项时，退出后前后各留一个空行（原项位置成段落）。Item 且异类 → 只换首行 marker 文本，续行缩进按宽度差增减。光标 = 原 content 偏移 + 首行前缀宽度差。
  - **toggle_blockquote**：目标块（Paragraph / Item / 标题）→ 每行插 `> `（在缩进之后、marker 之前）；在 BlockQuote 内 → 去掉该引用块**每行**的 `> `（含 `>` 后一个空格）。
  - **make_code_block**：选区含换行或覆盖整段 → 块前插 `eol + fence + lang + eol`、块后插 `eol + fence`，`fence` = 反引号 × max(内容最长反引号串 + 1, 3)；目标是 CodeBlock → 删两行围栏。光标 = 块首内容处。
  - **insert_table**：`"| a | b |"`、`"| --- | --- |"`（cols 列）、`rows` 行 `"|   |   |"`；插在所在块之后（空文档则插在光标处），前后各空一行；光标在表头第一格内。
  - **表格增删**：`insert_row` 在当前行之后插一行空单元；`insert_column` 在每行末尾（尾随 `|` 之前，无尾随 `|` 则追加 ` | `）插一个单元，分隔行插 `---`；`delete_row` 删该行（表头行不可删 → 无操作）；`delete_column` 对每行删第 k 个单元（` | <cell>` 段，k = 0 时删 `<cell> | `），分隔行同样；**不重排任何其它字符**。光标移到同行前一格 / 后一格，没有则表后。
  - **indent_item**：`outdent == false` → 项的每行前插 `marker_width(当前 marker)` 个缩进字符（项缩进含 `\t` 则用 `\t`，否则空格）；`outdent == true` → 项的每行去掉至多 `marker_width` 个前导空白；深度 0 且无前导缩进 → 去掉 marker（项变段落）。
  - **join_blocks**：`forward == false`：前块 P 存在 → 删 `(P.span.end .. B 首行 content_start)`（分隔空行 + B 的缩进 / marker / `>` / `#`），光标 = P.span.end；`forward == true`：后块 N 存在 → 删 `(B.span.end .. N 首行 content_start)`，光标 = B.span.end。不存在相邻块 → 无操作（空编辑）。
  - **split_block**：`at` 吸附到可见偏移。段落：`soft` → 插 `eol`，否则 `eol eol`。列表项内：`soft` → `eol + 缩进`；否则 → `eol + 缩进 + marker`（Bullet 同字符、Ordered 编号 +1、Task `- [ ] `）；**项为空**（去前缀后无内容）且非 soft → 删掉本行的前缀（退出列表，留空行，光标在行首）。引用内：`soft` → `eol + "> "`；否则 `eol + ">" + eol + "> "`。标题：任何位置 → `eol eol`（后半成段落）。代码块：裸 `eol`。表格单元内：无操作。
  - 一切插入的 `eol` = `dominant_eol(text)`。

- [ ] **Step 1: 写失败测试 `block_tests.rs`**（表驱动；每组都断言"目标块之外字节不变"）
```rust
#[test] fn heading_paragraph_to_h2_and_back() { /* "text" → "## text"（caret +3）；Heading(None) → "text" */ }
#[test] fn heading_setext_converts_to_atx() { /* "T\n===\n\nx" → "## T\n\nx"，"x" 字节不变 */ }
#[test] fn list_paragraph_becomes_item_with_continuation_indent() { /* "a\nb"（同段两行）→ "- a\n  b"；adjacent "- " 列表时沿用 "-"，adjacent "* " 时用 "* " */ }
#[test] fn list_exit_single_item_and_multi_item() { /* "- a" → "a"；"- a\n- b" 对第二项退出 → "- a\n\nb\n"（a 行字节不变） */ }
#[test] fn list_switch_kind_rewrites_marker_only() { /* "- a\n  cont" → Ordered → "1. a\n   cont"（续行缩进 +1） */ }
#[test] fn task_list_marker() { /* "todo" → Task → "- [ ] todo" */ }
#[test] fn quote_toggles_each_line() { /* "a\nb" → "> a\n> b" → "a\nb" */ }
#[test] fn code_block_fence_length_and_unwrap() { /* 含 "``" 的段落 → 围栏 "```"；已有 ``` 块 → 去围栏 */ }
#[test] fn hr_and_table_insert_after_block() { /* "para" + HorizontalRule → 精确 "para\n\n---\n\n"（块后插入 eol eol "---" eol eol，光标在分隔线之后）；"para" + InsertTable{1,2} → "para\n\n| a | b |\n| --- | --- |\n|   |   |\n"（光标在表头第一格） */ }
#[test] fn table_insert_column_touches_every_row_including_delimiter() { /* "| a | b |\n|---|---|\n| 1 | 2 |\n" + InsertColumn → 每行末 " | "，分隔行 " | --- "；其余字节不变 */ }
#[test] fn table_delete_row_and_column() { /* 删第二行 → 行消失；删第 1 列 → "| b |\n|---|\n| 2 |" */ }
#[test] fn indent_outdent_item_lines() { /* "- a\n  cont" Tab → "  - a\n    cont"；Shift+Tab 回原；深度 0 Shift+Tab → "a\ncont" */ }
#[test] fn join_with_previous_strips_prefix_of_second_block() { /* "para\n\n- item" 在 item 首可见偏移 Backspace → 删 (P.span.end..B.content_start) = 字节 4..7 → "paraitem"，caret 4 */ }
#[test] fn join_forward_strips_prefix_of_next_block() { /* "para\n\n## H" 在 para 末 Delete → "paraH" */ }
#[test] fn split_in_paragraph_soft_and_hard() { /* "ab" at 1：soft → "a\nb"；hard → "a\n\nb" */ }
#[test] fn split_in_list_item_continues_marker_and_numbering() { /* "- a" at 末 Enter → "- a\n- "；"1. a" → "1. a\n2. "；Task → "- [ ] "；空项 Enter → 退出（留空行） */ }
#[test] fn split_in_quote_and_code_block() { /* "> a" → "> a\n>\n> "；代码块 → 裸换行 */ }
#[test] fn crlf_document_uses_crlf_everywhere() { /* "a\r\nb" 的 split / hr / 表格插入都用 "\r\n" */ }
```
- [ ] **Step 2: `cargo test -p rmark-editor`** — Expected: FAIL
- [ ] **Step 3: 实现 `transforms/block.rs`**
- [ ] **Step 4: `cargo test -p rmark-editor && cargo xtask ratchet`** — Expected: PASS
- [ ] **Step 5: Commit** — `feat(editor): block transforms—heading/list/task/quote/code/table, join/split with prefix inheritance'

---

### Task 4: 组件 `execute`、`FormatState`、模式门控解除

**Files:**
- Modify: `crates/component/src/{event.rs, callbacks.rs, lib.rs, editing.rs, markdown_component.rs, input.rs}`；Create: `src/transform.rs`（`Transform` 枚举 + 分派到 `rmark_editor::transforms`）、`tests/component_transforms.rs`；Modify: `tests/component_editing.rs`（E-2 测试改为"模式不变"）

**Interfaces:**
- Produces（`#[cfg(feature = "editing")]`）:
```rust
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Transform { Bold, Italic, Strike, Code, Link { url: String, title: Option<String> }, Heading(Option<u8>), BulletList, OrderedList, TaskList, Blockquote, CodeBlock { lang: Option<String> }, HorizontalRule, Image { url: String, alt: String }, InsertTable { rows: usize, cols: usize }, InsertTableRow, InsertTableColumn, DeleteTableRow, DeleteTableColumn, Indent, Outdent }
#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum ListKindState { Bullet, Ordered, Task }
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FormatState { pub bold: bool, pub italic: bool, pub strike: bool, pub code: bool, pub link: Option<String>, pub heading: Option<u8>, pub list: Option<ListKindState>, pub task: Option<bool>, pub quote: bool, pub code_block: bool, pub in_table: bool }
pub type OnFormatChangeCallback = Box<dyn Fn(&FormatState) + Send>;   // 两份 cb_bound
impl MarkdownComponent {
    pub fn execute(&mut self, t: Transform) -> bool;          // 目标 = 选区或光标 → transforms → apply_group(edits, Transform, caret, anchor)
    pub fn format_state(&self) -> FormatState;
    pub fn on_format_change(&mut self, cb: OnFormatChangeCallback);
    pub(crate) fn apply_group(&mut self, edits: Vec<TextEdit>, kind: GroupKind, caret: usize, anchor: Option<usize>) -> bool;   // apply_edits → history.record_group → rebuild → 光标/选区 → 滚动 → 三个回调
}
```
- 模式门控（F-6）：`apply_kind` 的 `mode != Source → false` 改为 `!is_editable() → false`；`set_editable(true)` 不再 `set_mode(Source)`；`set_editable(false)` 行为不变。
- `format_state`：折叠光标看 `inline_path_at(caret)`；非空选区要求**选区内每个文本节点**的路径都含该种类才为 true（rword 的"全部"语义）；`link` = 最内层 Link 的 `dest`；`heading` = 块为 Heading 的 level；`list` / `task` 来自 `list_context_at`（Task 看 `TaskListMarker`）；`quote` = 块在 BlockQuote 内；`code_block` = 块为 CodeBlock；`in_table` = `table_cell_at` 为 Some。
- `on_format_change` 触发点：`set_selection` / `set_cursor` / `select` / 拖选更新 / `apply_kind` / `apply_group` / undo / redo 之后（紧随 `fire_caret_change`）。

- [ ] **Step 1: 写失败测试 `tests/component_transforms.rs`**（golden 字体；`set_editable(true)`；按需 `set_mode`）
```rust
#[test] fn bold_executes_and_reports_format_state() { /* load "hello world"；select(0,5)；execute(Bold) → source "hello** "**… 精确："**hello** world"；format_state().bold；selection 仍 2..7；undo 一步回原文 */ }
#[test] fn format_state_all_semantics_over_selection() { /* "**ab** cd" 选 0..6 → bold false（cd 不在粗体里）；选 0..4 → true；折叠在 2 → true */ }
#[test] fn edits_allowed_in_every_mode_once_editable() { /* Rendered + editable：Char('x') 插入；Rendered + 不可编辑：false；set_editable(true) 不改 mode */ }
#[test] fn heading_and_list_transforms_from_caret() { /* "text" 光标 0 + Heading(Some(2)) → "## text"；BulletList → "- ## text"？——先 Heading(None) 再 BulletList → "- text"（精确） */ }
#[test] fn table_insert_then_column_then_undo_group() { /* 空文档 + InsertTable{1,2} → 骨架；InsertTableColumn → 3 格；undo 一步 → 回到 2 格；undo 一步 → 空文档 */ }
#[test] fn format_change_fires_on_selection_and_edits() { /* 计数回调：set_selection 1 次、Char 插入 1 次、undo 1 次 */ }
#[test] fn execute_with_no_target_is_false_and_noop() { /* 空文档 execute(Bold) → false，revision 不变 */ }
```
并把 `component_editing.rs` 的 `editable_switches_to_source_and_reports_caret` 改为 `editable_keeps_mode_and_reports_caret`。
- [ ] **Step 2: `cargo test -p rmark-component`** — Expected: FAIL
- [ ] **Step 3: 实现**
- [ ] **Step 4: `cargo test -p rmark-component && cargo test -p rmark-component --no-default-features && cargo xtask ratchet`** — Expected: PASS
- [ ] **Step 5: Commit** — `feat(component): execute(Transform), FormatState + on_format_change, edits in all modes'

---

### Task 5: `LivePreview` 排版策略与黄金基线

**Files:**
- Modify: `crates/layout/src/{types.rs, document.rs, source_mode.rs, lib.rs}`、`crates/layout/tests/golden.rs`、`crates/layout/tests/golden/baseline/*.txt`（新增一行）
- Modify: `crates/renderer/src/blocks.rs`（`BlockContent::SourceBlock` 的绘制 = 源码模式块的绘制路径）

**Interfaces:**
- Produces:
```rust
pub enum Mode { Rendered, Source, LivePreview }
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LayoutOptions { pub show_frontmatter: bool, pub show_html_blocks: bool, pub focus: Option<Range<usize>> }   // focus：光标或选区（LivePreview 用）
pub enum BlockContent { /* 既有 */, SourceBlock(Vec<LaidBlock>) }   // 焦点块：每源码行一个 LaidBlock（源码模式样式），x0 = 块的 x0
// source_mode.rs
pub fn layout_source_lines(doc: &Document, stack: &mut FontStack, theme: &Theme, span: Range<usize>, x0: f32, width: f32) -> Vec<LaidBlock>;   // 从 layout_source 抽出的按跨度版本
```
- `document.rs::layout_block`：`is_focus = mode == LivePreview && focus.is_some_and(|f| block.span.contains(f.start))` → `SourceBlock(layout_source_lines(block.span))`；块缓存键上下文标签加 `is_focus`；块的垂直节奏（前后间距）与渲染态一致。
- 组件（`markdown_component.rs`）：`update_layout` 时 `opts.focus = self.editing.as_ref().map(|_| selection 或 caret..caret)`（仅 LivePreview 使用；其它模式传 None）。
- 黄金：`tests/golden.rs` 对每个夹具多算 `LivePreview` + `focus = 0..0` 的摘要，基线文件新增 `live-preview <hex>` 行；`RMARK_GOLDEN_UPDATE=1` 时**只允许新增该行**——若 `rendered` / `source` 行发生变化，测试先失败并打印 diff（本 plan 不得移动既有基线）。

- [ ] **Step 1: 写失败测试（`document_tests.rs` 追加）**
```rust
#[test] fn live_preview_lays_focus_block_as_source_lines() { /* "# T\n\ntext" focus 0..0 → 块 0 为 SourceBlock，含 1 行，样式 role Heading；块 1 与 Rendered 的块 1 digest 相同 */ }
#[test] fn live_preview_other_blocks_equal_rendered() { /* 对每个夹具：LivePreview 下非焦点块的 digest == Rendered 下对应块 */ }
#[test] fn focus_move_relays_only_two_blocks() { /* 焦点 0..0 → 块 0 为 SourceBlock；焦点移到块 1 → 块 0 回到渲染态（与 Rendered digest 相等），块 1 变 SourceBlock */ }
#[test] fn rendered_and_source_ignore_focus() { /* Mode::Rendered 带 focus → 与无 focus 完全相同（digest 相等） */ }
```
- [ ] **Step 2: `cargo test -p rmark-layout`** — Expected: FAIL
- [ ] **Step 3: 实现排版策略 + 渲染 `SourceBlock` 绘制 + 组件 focus 传递**
- [ ] **Step 4: `cargo test -p rmark-layout -p rmark-renderer`** — Expected: 既有 golden 测试仍 PASS（`rendered` / `source` 不变），新测试 FAIL（无 `live-preview` 基线）→ `RMARK_GOLDEN_UPDATE=1 cargo test -p rmark-layout --test golden` 只新增行 → 再跑 PASS；`git diff --stat crates/layout/tests/golden/baseline/` 每文件恰 +1 行
- [ ] **Step 5: `cargo test -p rmark-layout -p rmark-renderer -p rmark-component && cargo xtask layers && cargo xtask ratchet`** — Expected: PASS
- [ ] **Step 6: Commit（两步，rword 规矩）** — `feat(layout): LivePreview mode with focus block laid as source; renderer SourceBlock` 然后 `test(layout): golden live-preview baseline lines`

### Task 6: 渲染模式下的编辑语义——可见偏移运动、可见簇删除、Enter / Tab / 合并

**Files:**
- Modify: `crates/component/src/{editing.rs, input.rs}`、`crates/editor/src/{motion.rs, motion_tests.rs}`、`crates/doc/src/{document.rs, document_query_tests.rs}`
- Create: `crates/component/tests/component_editing_rendered.rs`

**Interfaces:**
- Produces:
```rust
// rmark_doc
impl Document { pub fn visible_boundaries_in_block(&self, offset: usize) -> Vec<usize>; }   // offset 所在顶层块的 visible_ranges 的全部端点，升序去重；块无可见文本 → [block 首个可放置偏移]
// rmark_editor::motion
pub fn next_visible(b: &[usize], pos: usize) -> Option<usize>;   pub fn prev_visible(b: &[usize], pos: usize) -> Option<usize>;
pub fn nearest_visible(b: &[usize], pos: usize, forward: bool) -> usize;                     // 吸附：优先同向下一个，否则上一个，空表 → pos
// component（editing.rs / input.rs；只在 Rendered / LivePreview 且可编辑时走这些分支，Source 保持 Plan D）
fn visible_motion(&mut self, forward: bool, word: bool, extend: bool);   // word == false：块内可见边界；到块边：前进 → 下一块首个可见偏移，后退 → 上一块末个可见偏移；首/尾块则停。word == true：按词（可见边界 ∩ 词边界）
fn home_end_visible(&mut self, end: bool, extend: bool);                 // 所在视觉行（rect_of(caret) 的 y）的首 / 末可见偏移：取 layout 该行的 flat 范围与块可见边界求交
fn delete_visible(&mut self, forward: bool);                              // 有选区 → 删选区；否则删前 / 后一个可见簇（相邻可见边界之间）；caret 在块的首 / 末可见偏移 → join_blocks(at, forward)
fn enter(&mut self, soft: bool);                                          // split_block(caret, soft)（三种模式统一；Source 模式 = 段落规则）
fn tab(&mut self, shift: bool);                                           // 列表项内 → indent_item(outdent = shift)；否则 shift == false → Plan D 缩进插入，shift == true → 去掉当前行至多一个缩进串
// 键盘分派：Left/Right → visible_motion(forward, ctrl, shift)（渲染模式）；Home/End → home_end_visible；Backspace/Delete → delete_visible；Enter → enter(shift)；Tab → tab(shift)
// 输入吸附：Char / IME 提交 / 粘贴前，caret 非可见 → nearest_visible(…, forward = true)
```
- 焦点传递：`update_layout` 把 `selection.unwrap_or(caret..caret)` 写进 `LayoutOptions.focus`（LivePreview 才生效，Task 5 已接）；光标跨块移动时 `scroll_to_caret` 已有，不另做锚定（Review Focus 3 的验收在 Task 10 手工确认）。

- [ ] **Step 1: 写失败测试**
`motion_tests.rs` 追加：`next_prev_visible_walk_boundaries`、`nearest_visible_snaps_forward_then_back`、`nearest_visible_empty_returns_pos`。
`document_query_tests.rs` 追加：`visible_boundaries_of_block_are_sorted_unique_endpoints`。
`tests/component_editing_rendered.rs`（golden 字体；`set_editable(true)`；`set_mode(Mode::Rendered)` 或 `LivePreview`；每条先 `render`）：
```rust
#[test] fn caret_walks_visible_boundaries_only() { /* "**bold** x"：Right 从 0 → 2 → 3 → … → 6 → 8 → 9；Left 回退同序列；到块尾 Right 停在 9 */ }
#[test] fn backspace_deletes_visible_cluster_never_markers() { /* "**bold** x" caret 6 → Backspace → "**bol** x"；caret 2 → Backspace（块首）无前块 → 不变 */ }
#[test] fn backspace_at_block_start_joins_with_previous() { /* "para\n\n- item" caret 到 item 首可见 → Backspace → "paraitem"，caret 4 */ }
#[test] fn delete_at_block_end_joins_forward() { /* "para\n\n## H" caret 到 para 末 → Delete → "paraH" */ }
#[test] fn enter_in_list_item_continues_in_live_preview() { /* LivePreview，"- a" caret 末 → Enter → "- a\n- "，caret 7；再 Enter（空项）→ 退出列表留空行 */ }
#[test] fn shift_enter_is_soft_break() { /* "ab" caret 1 + Shift+Enter → "a\nb" */ }
#[test] fn tab_indents_list_item_and_shift_tab_outdents() { /* "- a" Tab → "  - a"；Shift+Tab → "- a"；再 Shift+Tab → "a" */ }
#[test] fn typing_on_marker_snaps_forward() { /* "**b**" caret 1 + Char('x') → "**xb**" */ }
#[test] fn home_end_go_to_visible_line_edges() { /* "**ab** cd" caret 9 → Home → 2；End → 10 */ }
#[test] fn up_down_in_rendered_land_on_visible_offsets() { /* 三段文档，第 2 段含 "**b**"；Up/Down 后 caret ∈ visible_boundaries */ }
#[test] fn source_mode_keeps_plan_d_semantics() { /* Source 模式下 Right 在 "**bold**" 上逐字符走（0→1→2） */ }
```
- [ ] **Step 2: `cargo test -p rmark-editor -p rmark-doc -p rmark-component`** — Expected: FAIL
- [ ] **Step 3: 实现**
- [ ] **Step 4: 同上命令 PASS + `cargo test -p rmark-component --no-default-features` PASS + `cargo xtask ratchet`**
- [ ] **Step 5: Commit** — `feat(component): rendered-mode editing—visible-offset motion, cluster delete, enter/tab/join semantics`

---

### Task 7: web-view 与 SDK——`executeTransform`、`formatState`、三模式

**Files:**
- Modify: `crates/web-view/src/{options.rs, options_tests.rs, wasm_markdown_methods.rs, wasm_callbacks.rs, wasm_markdown.rs}`、`crates/web-view/sdk/src/{core.ts, options.ts, wasmTypes.ts}`、`types.ts`、`README.md`
- Create: `crates/web-view/sdk/__tests__/transforms.test.ts`

**Interfaces:**
- Produces（✎ = `#[cfg(feature = "editing")]`）:
```rust
pub fn parse_mode(mode: u8) -> Mode;        // 0 Rendered，1 Source，其余 LivePreview
pub fn parse_transform(name: &str, args: Option<&str>) -> Result<Transform, String>;   // "bold" "italic" "strike" "code" "link" "heading" "bulletList" "orderedList" "taskList" "blockquote" "codeBlock" "horizontalRule" "image" "insertTable" "insertTableRow" "insertTableColumn" "deleteTableRow" "deleteTableColumn" "indent" "outdent"；args JSON：{url, title, level, lang, rows, cols, alt}
pub fn format_state_json(fs: &FormatState) -> String;     // {bold, italic, strike, code, link, heading, list: "bullet"|"ordered"|"task"|null, task, quote, codeBlock, inTable}
✎ executeTransform(name: &str, args: Option<String>) -> Result<bool, JsValue>;  ✎ formatState() -> Result<JsValue, JsValue>;  ✎ canTransform() 不需要
setMode(mode: u8)（既有，取值 0/1/2）；setOnFormatChange(cb)（payload = format_state_json）
```
- SDK：
```ts
export type Mode = 'rendered' | 'source' | 'live-preview';
export interface FormatState { bold: boolean; italic: boolean; strike: boolean; code: boolean; link: string | null; heading: number | null; list: 'bullet' | 'ordered' | 'task' | null; task: boolean | null; quote: boolean; codeBlock: boolean; inTable: boolean; }
export interface RmarkOptions { /* 既有 */, onFormatChange?(state: FormatState): void; }
export interface RmarkEditorApi { /* Plan D 既有 */, setMode(mode: Mode): void; formatState(): FormatState;
  bold(): boolean; italic(): boolean; strike(): boolean; code(): boolean; link(url: string, title?: string): boolean;
  heading(level: number | null): boolean; bulletList(): boolean; orderedList(): boolean; taskList(): boolean; blockquote(): boolean;
  codeBlock(lang?: string): boolean; horizontalRule(): boolean; image(url: string, alt?: string): boolean;
  insertTable(rows: number, cols: number): boolean; insertTableRow(): boolean; insertTableColumn(): boolean; deleteTableRow(): boolean; deleteTableColumn(): boolean;
  indent(): boolean; outdent(): boolean; }
```
- `core.ts`：`setMode(mode)` 同时更新 `opts.mode`；`onFormatChange` 经 `deferCb`；`keydown` 转发时 Shift+Enter 自然带 `shift`。

- [ ] **Step 1: 写失败测试**
`options_tests.rs` 追加：
```rust
#[test] fn parse_transform_names_and_args() { /* 18 个名字各一例；link 带 {url,title}；heading 无参 → Heading(None)、{level:2} → Some(2)；insertTable {rows,cols}；未知名字 → Err */ }
#[test] fn parse_mode_live_preview() { /* 2 → LivePreview；7 → LivePreview；0/1 不变 */ }
#[test] fn format_state_json_shape() { /* 精确 JSON 字符串 */ }
```
`__tests__/transforms.test.ts`：
```ts
it('editor methods map to transform names and args', () => { /* 每个 RmarkEditor 方法 → mock mw.executeTransform 的 (name, argsJson) 精确值 */ });
it('mode strings map to 0/1/2', () => { /* */ });
it('onFormatChange payload is the parsed JSON and deferred', () => { /* */ });
```
- [ ] **Step 2: `cargo test -p rmark-web-view && cd sdk && npx vitest run`** — Expected: FAIL
- [ ] **Step 3: 实现**
- [ ] **Step 4: `cargo test -p rmark-web-view && cargo check -p rmark-web-view --no-default-features --target wasm32-unknown-unknown && cd sdk && npx vitest run && npx tsc --noEmit && npm run build`；`grep -c "executeTransform" sdk/wasm-view/rmark_web_view.d.ts` == 0** — Expected: PASS；`/view` 无变换面
- [ ] **Step 5: Commit** — `feat(web-view, sdk): executeTransform, formatState, three modes, RmarkEditor transform methods`

---

### Task 8: xilem 线——`Transform` 命令、`FormatChanged` 动作、Tab 不丢焦点

**Files:**
- Modify: `crates/xilem-view/src/{commands.rs, markdown_widget.rs, markdown_view.rs, lib.rs}`、`tests/widget_harness.rs`

**Interfaces:**
- Produces:
```rust
pub enum MarkdownCommand { /* 既有 */, Transform(rmark_component::Transform), SetMode(rmark_layout::Mode) }
#[derive(Debug, Clone, PartialEq)] pub enum MarkdownWidgetAction { /* 既有 */, FormatChanged(FormatState) }   // 组件 on_format_change → pending
// markdown_widget.rs
//   with_component：Transform(t) → component.execute(t) + after_touch；SetMode(m) → component.set_mode(m) + after_touch
//   on_text_event::Keyboard：可编辑时 Named(Tab) 先 set_handled 再转发（masonry 默认用 Tab 遍历焦点——可编辑视图必须吃掉它）；Shift+Tab 带修饰键转发
//   new：component.on_format_change(→ pending FormatChanged)
// markdown_view.rs
pub fn on_format_change(self, f: impl Fn(&mut State, FormatState) + Send + Sync + 'static) -> Self;   pub fn set_mode(self, mode: Mode) -> Self（重建时若变化经命令下发）
```
- `key_down_events`（Plan D）已把 `Character` 映成 `Key::Char`，Tab/Enter/Backspace/Delete 命名键在 Task 6 已加入；此处只补 Tab 的消费。

- [ ] **Step 1: 写失败测试（harness 追加；先 `SetEditable(true)`、`SetMode(LivePreview)`）**
```rust
#[test] fn tab_in_list_item_indents_and_widget_keeps_focus() { /* load "- a"，光标末；process_text_event(Key Tab) → Handled::Yes，source "  - a"；随后 keyboard_type_chars("b") 仍进入同一 widget（证明焦点未离开） */ }
#[test] fn bold_command_wraps_and_emits_format_changed() { /* load "hello"，select 0..5，Transform(Bold) → source "**hello**"；pop_action 含 FormatChanged{bold:true} */ }
#[test] fn enter_in_list_item_continues_in_live_preview() { /* load "- a"，光标末，Key Enter → "- a\n- " */ }
#[test] fn shift_enter_forwards_shift() { /* "ab" 光标 1 + Shift+Enter → "a\nb" */ }
```
- [ ] **Step 2: `cargo test -p rmark-xilem-view`** — Expected: FAIL
- [ ] **Step 3: 实现**
- [ ] **Step 4: `cargo test -p rmark-xilem-view && cargo test -p rmark-xilem-view --no-default-features && cargo xtask layers`** — Expected: PASS
- [ ] **Step 5: Commit** — `feat(xilem-view): Transform/SetMode commands, FormatChanged action, Tab consumed while editable`

---

### Task 9: gpui 线——变换动词、`FormatChanged` 事件、Tab

**Files:**
- Modify: `crates/gpui-view/src/{handle.rs, events_surface.rs, view.rs, lib.rs}`、`tests/view_editing.rs`

**Interfaces:**
- Produces（✎ 门控）:
```rust
#[derive(Debug, Clone, PartialEq)] pub enum MarkdownGpuiEvent { /* 既有 */, FormatChanged(FormatState) }   // install_surface_callbacks 接 on_format_change
impl MarkdownGpuiView { ✎ pub fn execute(&mut self, t: Transform, cx) -> bool; ✎ pub fn format_state(&self) -> FormatState; pub fn set_mode(&mut self, mode: Mode, cx); }
impl GpuiMarkdownHandle { ✎ bold/italic/strike/code/link(url, title)/heading(level: Option<u8>)/bullet_list/ordered_list/task_list/blockquote/code_block(lang)/horizontal_rule/image(url, alt)/insert_table(rows, cols)/insert_table_row/insert_table_column/delete_table_row/delete_table_column/indent/outdent(&self, cx) -> bool；✎ transform(&self, t: Transform, cx) -> bool；✎ format_state(&self, cx) -> FormatState；set_mode(&self, mode, cx) }
// view.rs：Render 的 on_key_down 保持 rword 式转发（Tab → Key::Tab；Shift+Enter 带修饰键）
```
- **Tab 焦点验收**：`#[gpui::test]` 里 `simulate_keystrokes("tab")` 后再 `simulate_keystrokes("b")`，字符必须仍进入本视图；若 gpui 的默认焦点遍历抢走 Tab，查 rword `crates/gpui-view` 对 Tab 的处理方式（`grep -n "Tab\|stop_propagation\|propagate" crates/gpui-view/src/*.rs`）照做，并在 `AGENTS.md` 记一笔。

- [ ] **Step 1: 写失败测试（`tests/view_editing.rs` 追加；先 `set_editable(true)`）**
```rust
#[test] fn tab_in_list_item_indents_and_view_keeps_focus() { /* load "- a"，光标末；tab → source "  - a"；再 "b" → 进入本视图 */ }
#[test] fn bold_verb_wraps_and_emits_format_changed() { /* select 0..5；handle.bold(cx) → "**hello**"；事件队列含 FormatChanged{bold:true} */ }
#[test] fn enter_continues_list_in_live_preview() { /* set_mode(LivePreview)；"- a" 光标末 enter → "- a\n- " */ }
#[test] fn format_state_reflects_heading() { /* "## h" 光标 3 → format_state().heading == Some(2) */ }
```
- [ ] **Step 2: `cargo test -p rmark-gpui-view`** — Expected: FAIL
- [ ] **Step 3: 实现 + Tab 验收**
- [ ] **Step 4: `cargo test -p rmark-gpui-view && cargo test -p rmark-gpui-view --no-default-features && cargo xtask layers`** — Expected: PASS
- [ ] **Step 5: Commit** — `feat(gpui-view): transform verbs, FormatChanged event, set_mode; Tab kept while editable`

---

### Task 10: 三个宿主的工具栏、模式切换与手工验收

**Files:**
- Modify: `crates/web-app/src/{App.vue, composables/useRmark.ts, components/TopBar.vue, components/Toolbar.vue(新), components/StatusBar.vue}`、`crates/xilem-app/src/{main.rs, toolbar.rs, status_bar.rs}`、`crates/gpui-app/src/shell.rs`、三个宿主的 `README.md`

**Interfaces:**
- 工具栏三线同一组按钮（按下 → 变换；激活态 ← `FormatState`）：B / I / S / code / link（弹 URL 输入）| H1 H2 H3 | ul / ol / task | quote / code block | hr / image / table(2×2) | 表格内：加行 / 加列 / 删行 / 列。模式选择三态：渲染 / 实时预览 / 源码（只读时"渲染"与"源码"可选，"实时预览"需要可编辑）。Shift+Enter 软换行无需宿主处理。
- web-app：`Toolbar.vue` 以 `formatState()` 初始化、`onFormatChange` 刷新；`useRmark` 增加 `transform(name)` 代理到 `RmarkEditor` 方法。
- xilem-app：`toolbar.rs` 的按钮经 `push(app, |c| c.execute(Transform::..))`，激活态来自 `markdown(..).on_format_change(|app, fs| app.format = fs)`。
- gpui-app：按钮经 `handle().bold(cx)` 等；`on_editor_event` 处理 `FormatChanged`。

- [ ] **Step 1: 三宿主实现**
- [ ] **Step 2: 手工验收（Windows 三线 + Chrome；以 Typora 行为为参照，逐条打勾）**：① 实时预览：点进标题块出现 `# `、点走恢复渲染；加粗一个词、在粗体里继续打字仍是粗体、再按 B 取消；② 列表：Enter 续项（有序自动编号）、空项 Enter 退出、Tab / Shift+Tab 缩进层级、任务列表勾选框在源码态可见；③ 引用内 Enter 续 `>`、Shift+Enter 软换行；④ 代码块按钮把段落变围栏块、进入后显示源码；⑤ 表格：插入 2×2、加行加列删行删列，源码里其它字符不动（控制台 `__rmark.source()` 前后 diff 只有新增/删除的段）；⑥ 块边界 Backspace 合并段落、列表项首字符 Backspace 并入上一段；⑦ 所见即所得：光标在 `**` 之间穿行不停留、Backspace 不吞标记符、在链接文字里打字；⑧ 每一步 Ctrl+Z 一步回退；⑨ Tab 在 xilem / gpui 不丢焦点（Task 8/9）；⑩ 焦点块高度变化时插入符不离开视口、无空白跳帧。任一不过即修。
- [ ] **Step 3: `npm run type-check && npm test`（web-app）、`cargo check -p rmark-xilem-app -p rmark-gpui-app && cargo xtask layers`** — Expected: PASS
- [ ] **Step 4: Commit** — `feat(hosts): formatting toolbars, three-mode switch in web/xilem/gpui hosts`

---

### Task 11: 变换 bench、文档、收口

**Files:**
- Create: `crates/component/benches/transform.rs`、`docs/design/05-structured-editing.md`
- Modify: `docs/design/perf-baseline.md`、`README.md`、`AGENTS.md`、`crates/editor/README.md`、`crates/component/README.md`、`crates/web-view/sdk/README.md`（Editing 一节扩展为变换 + 模式）

- [ ] **Step 1: `cargo bench -p rmark-component`（新增 `transform_bold_1mb`：1 MB 文档中部一个词上 `execute(Bold)` 的中位数）**；写进 `perf-baseline.md`，对照 16 ms 目标，不达标如实写
- [ ] **Step 2: `docs/design/05-structured-editing.md`（中文，≤140 行）**：变换库的形状与最小写入规则表（引 F-2/F-3）、`apply_edits` 降序 + 单 undo 组、三种模式的排版策略与编辑语义对照表（可见偏移 / Enter / Backspace / Tab 各模式下做什么）、`FormatState` 的"全部"语义、与 rword Format/Step 模型的差异
- [ ] **Step 3: README（根：结构化编辑快速开始——`editor.bold()`、`markdown(cmd).on_format_change(..)`、`handle().bullet_list(cx)`；状态"Phase 2 Plan E 落地：实时预览 / 所见即所得"）、`crates/editor/README.md`（变换清单 + 最小写入约定）、`AGENTS.md`（Task Routing 加 `docs/design/05`；Gotchas 加"变换改动必须跑表驱动测试的'块外字节不变'断言"、"Tab 在原生线是焦点遍历键"）**
- [ ] **Step 4: 全量验证**：`cargo test -j 2 --workspace --exclude rmark-web-view --exclude rmark-wasm-digest --exclude rmark-gpui-view --exclude rmark-gpui-app && cargo test -p rmark-gpui-view -p rmark-gpui-app && node tools/digest-check.mjs && cargo xtask layers && cargo xtask ratchet && cargo clippy --no-deps -p rmark-editor -p rmark-doc -p rmark-component -p rmark-layout -p rmark-xilem-view -p rmark-gpui-view && cd crates/web-view/sdk && npm run build && npx vitest run && cd ../../web-app && npm run type-check && npm test` — Expected: 全绿（`digest-check` 要先重建 `crates/wasm-digest/pkg`）
- [ ] **Step 5: Commit** — `docs: structured editing article, READMEs, perf baseline for transforms`

---

## 自检记录

**Spec 覆盖**：§4.4 写入策略 → 全部变换测试的"块外字节不变"断言 + F-2 规则；§5.12 "结构化操作 = 源码变换" → Task 2/3/4；§5.4 "模式是一排版策略 / LivePreview = Rendered 但焦点块按 Source 排" → Task 5；"所见即所得下光标可停的位置由 visible_ranges 决定" → Task 6；附录 F-1 → Task 1（`apply_edits` / `record_group`）+ Task 4（`execute`）；F-2 → Task 2/3；F-3 → Task 3（`split_block` / `join_blocks` / `indent_item`）+ Task 6（分派）；F-4 → Task 5；F-5 → Task 6；F-6 → Task 4；F-7 → Task 4 + Task 7/8/9 转发 + Task 10 工具栏；F-8 → Task 2/3 表驱动测试；F-9 → Task 5；F-10 → 明确不在本 plan（Plan F）。

**类型一致性**：`TransformResult { edits, caret, anchor }` 在 Task 2 定义、Task 3 全部沿用；`Transform` 枚举（Task 4）与 `parse_transform` 的 18 个名字（Task 7）、SDK 18 个方法（Task 7）、xilem `MarkdownCommand::Transform`（Task 8）、gpui 18 个动词（Task 9）一一对应；`FormatState` 字段在 Task 4 定义，Task 7 的 `format_state_json` / TS `FormatState`、Task 8 `FormatChanged(FormatState)`、Task 9 同名事件一致；`ListKind`（editor，Task 3）与 `ListKindState`（component，Task 4）字段名相同、各自层次使用不混用；`LayoutOptions.focus` 在 Task 5 定义、Task 6 组件写入。

**Review Focus 落点**：块边界 / 非字符边界 → Task 2 `selection_on_marker_snaps_to_visible`、Task 3 `join_with_previous_strips_prefix_of_second_block`、Task 6 `typing_on_marker_snaps_forward`；嵌套与相邻 → Task 2 `bold_nested_emphasis_unwraps_rather_than_triple`、`delimiter_follows_existing_style`、Task 3 `list_paragraph_becomes_item_with_continuation_indent`、`table_insert_column_touches_every_row_including_delimiter`；焦点块切换的滚动与跳变 → Task 5 `focus_move_relays_only_two_blocks` + Task 10 ⑩；Enter / Backspace 块语义 → Task 3 `split_in_list_item_continues_marker_and_numbering`、Task 6 `backspace_never_eats_markers` / `backspace_at_block_start_joins_with_previous`；Tab 被框架抢走 → Task 8 `tab_in_list_item_indents_and_widget_keeps_focus`、Task 9 同名测试 + 验收步骤。

**留给实现者的**：`visible_motion` 的词运动在渲染模式下的精确定义（可见边界 ∩ 词边界）；列表退出多项时前后空行的精确位置（Task 3 测试给出一种，允许实现者以"块外字节不变 + 结果仍为合法列表 / 段落"为准微调）；`insert_horizontal_rule` 在块后无换行时的插入文本（测试给精确定义，实现者按测试）；gpui Tab 的拦截机制（按 rword 现状查证）；工具栏按钮图标来源。