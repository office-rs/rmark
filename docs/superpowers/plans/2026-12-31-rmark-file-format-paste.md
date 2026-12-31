# rmark 文件、格式化与粘贴（Plan F）——Phase 2 收口 实施计划

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 闭合 Phase 2 的最后三块：**HTML → markdown 粘贴**（`rmark-html` + 三线剪贴板 HTML 读取 + `Paste { text, html }`）、**显式格式化**（表格对齐 / 列表 marker 统一与重编号 / 强调定界符规范化，语义不变）、**文件**（`rmark-file`：BOM / 行尾 / 末尾换行字节级保真的读写、文件监听、防抖自动保存、外部修改的三方合并 `reload_merge`）；三个参考宿主接入打开 / 保存 / 另存为 / 自动保存 / 外部修改处理。

**Architecture:** 源码即真相贯穿到底——文件是 `Source` 文本的字节镜像（BOM 由宿主 / `rmark-file` 剥离与还原，行尾永不归一）；外部修改不是"重载或覆盖"二选一，而是以 `saved_text` 为基的三方差分合并（附录 G-2）；格式化是显式的、语义不变的源码变换（G-3，Rendered 排版摘要前后相等）；HTML 粘贴把 `text/html` 转成 markdown 后当作普通粘贴进入同一管线（G-4）。

**Tech Stack:** `html5ever` 0.27 + `markup5ever_rcdom` 0.3（rmark-html）；`similar` 0.6（三方合并）；`notify` 6（rmark-file，原生）；`clipboard-win` 5（Windows HTML 剪贴板读取，`cfg(windows)`）；其余同前。

**Spec:** `docs/superpowers/specs/2026-12-29-rmark-architecture-design.md`（§4.4、§5.11、§5.12、**附录 G**）。

**前置：** Plan E 已落地（HEAD `9bc00fa`）。对接面：`rmark_component::{MarkdownComponent::{apply, apply_kind, reload, mark_saved, is_dirty, revision, source, execute, load_source}, ViewEvent::Paste { text }, GroupKind}`；`rmark_editor::{TextEdit, apply_edits, History::{record_group, …}, transforms::TransformResult}`；三条线的粘贴路径（SDK `core.ts` 的 `paste` 事件 / `paste()`；xilem `TextEvent::ClipboardPaste(text)`；gpui `paste_from_clipboard`）；rword `crates/component/src/{clipboard_port.rs, cfhtml.rs}`（CFHTML 剥包络，移植来源）。

**参照仓库：** `D:/code/rword`——`crates/component/src/cfhtml.rs`（`strip_cfhtml` / `wrap_cfhtml`）、`crates/component/src/clipboard_port.rs`（`ClipboardWin` 读 HTML Format 的调用形状）、`crates/xilem-app/src/main.rs`（`do_open/do_save/do_save_as` 与 rfd 的接法）、`crates/web-app/src/host.ts`（浏览器 `FileHost`：隐藏 file input + Blob 下载）。只读参照。

## Global Constraints

- Plan A–E 的全局约束继续有效。
- **字节级保真**：`rmark-file::read` 只做三件事——读字节、剥 BOM（记下 `bom: bool`）、校验 UTF-8；行尾、末尾换行、空格、制表符原样进 `Source`。`write` 只做两件事——按 `bom` 加回 BOM、写盘。**绝不**在 IO 层归一化任何字符。
- **格式化语义不变**：`format_*` 的每个测试都断言 `layout_digest(Rendered)` 前后相等（G-3）；格式化只改空白与定界符。
- **三方合并不丢用户数据**：任何重叠 / 相邻即 `Conflict`，宁可让宿主弹窗也不猜；`Merged` 的结果必须同时包含本地与外部改动（测试逐一断言）。
- HTML 粘贴：只有当 `html` 转换出的 markdown **非空且 ≠ 纯文本**时才优先使用；行尾归一到文档主导行尾（Plan D 规则）。
- feature：`rmark-component/html-paste = ["dep:rmark-html"]`（默认开；wasm 体积棘轮超标时默认改关——Task 1 Step 6 的分支）；`rmark-file` 原生 only（wasm 下编译为空壳或不出现在 wasm 构建里）。
- 分层表：`rmark-html` 第 2 层（与 parser 平级，零工作区依赖）；`rmark-file` 第 7 层（已列）；`FORBIDDEN_DEPS` 加 `("rmark-html", "pulldown-cmark")`、`("rmark-file", "rmark-layout")`。
- 本机：`cargo test -j 2`；`clippy --no-deps`；gpui 两 crate 只在 Windows；SDK `npm ci`，lockfile 公共 registry。

## Review Focus

1. **粘贴内容的 markdown 特殊字符**——从网页复制一段含 `*`、`_`、`` ` ``、`[` 的文本，粘贴后不能意外变成强调 / 链接（`rmark-html::escape_text`）（Task 1）。
2. **表格格式化遇到不规则行**——行单元格数与表头不一致、行首 / 行尾没有竖线、单元格内有 `\|` 转义：对齐后仍是同一张表（摘要相等），不丢字符（Task 2）。
3. **外部修改与本地的"相邻"**——外部改了第 10 行、本地改了第 11 行：必须 `Conflict`，不能静默合并成错位文本（Task 3）。
4. **CRLF + BOM 文件全链路**——用记事本保存的 CRLF + BOM 文件：打开 → 编辑 → 自动保存 → 字节 diff 只有改动行；外部用 LF 保存后 `reload_merge` 的三方合并仍正确（Task 3、Task 4、Task 8）。
5. **监听器风暴**——自己保存触发的 `notify` 事件不得再次触发重载（保存后抑制窗口）（Task 4）。

---

### Task 1: `rmark-html` 与 `Paste { text, html }`

**Files:**
- Create: `crates/html/Cargo.toml`（`name = "rmark-html"`，deps: html5ever、markup5ever_rcdom；dev-deps: 无）、`src/{lib.rs, convert.rs, escape.rs}`、`src/{convert_tests,escape_tests}.rs`
- Modify: `Cargo.toml`（members、workspace deps）、`xtask/src/layers.rs`、`crates/component/{Cargo.toml, src/event.rs, src/editing.rs}`、三条线把 `Paste { text }` 改为 `Paste { text, html: None }`（`crates/xilem-view/src/markdown_widget.rs`、`crates/gpui-view/src/view.rs`、`crates/web-view/src/wasm_markdown_methods.rs`（`handlePaste(text, html: Option<String>)`）、`sdk/src/{core.ts, wasmTypes.ts}`）

**Interfaces:**
- Produces:
```rust
// rmark-html
pub fn to_markdown(html: &str) -> String;                 // 空输入 / 无可见文本 → ""
pub fn escape_text(plain: &str) -> String;                // markdown 特殊字符转义
// component
pub enum ViewEvent { /* 既有 */, Paste { text: String, html: Option<String> } }
impl MarkdownComponent { /* 既有 paste 路径改为 */ pub(crate) fn paste(&mut self, text: &str, html: Option<&str>); }
```
- 转换规则（G-4）：`p` → 段落（空行分隔）；`h1..h6` → `#`…`######`；`ul/ol/li` 嵌套按 2 空格 / 有序 3 空格缩进，`ol[start]` 取 start；`blockquote` 每行 `> `；`pre > code` → 围栏（围栏长 = 内容最长反引号串 + 1，≥3），`class="language-x"` → 语言标注；`code` → 行内反引号串（长度同 Plan E 规则）；`strong,b` → `**`，`em,i` → `*`，`del,s` → `~~`；`a[href]` → `[text](href)`（有 `title` 加 ` "title"`），无 href → 文本；`img[src,alt]` → `![alt](src)`；`br` → 行尾 `\` + `\n`（硬换行）；`hr` → `---`；`table/thead/tbody/tr/th/td` → GFM 表格（无表头时首行为表头）；`div/span/section/article/…` 透明；其余元素只取文本。所有文本经 `escape_text`。
- `escape_text`：转义 `\` `` ` `` `*` `_` `[` `]`；行首的 `#`、`-`、`+`、`>`、`数字.`；`<` 后跟字母 / `!` / `/` 时转义。不转义 `~`（GFM 删除线依赖上下文，接受）。
- 组件策略：`html` 为 `Some(h)` 且 `to_markdown(h)` 非空且 ≠ `text` → 用 markdown，否则 `text`；行尾归一；kind `GroupKind::Paste`；组合中粘贴先取消组合（Plan D 行为）。

- [ ] **Step 1: 写失败测试**
`escape_tests.rs`：
```rust
#[test] fn escapes_specials_anywhere_and_line_starts() { assert_eq!(escape_text("a*b_c`d[e]"), "a\\*b\\_c\\`d\\[e\\]"); assert_eq!(escape_text("# h"), "\\# h"); assert_eq!(escape_text("- x"), "\\- x"); assert_eq!(escape_text("1. x"), "1\\. x"); assert_eq!(escape_text("<b>"), "\\<b>"); assert_eq!(escape_text("a < b"), "a < b"); }
```
`convert_tests.rs`：
```rust
#[test] fn paragraphs_headings_and_inline_marks() { /* "<p>a<br>b</p><h2>t</h2><p><strong>b</strong> <em>i</em> <code>c</code> <del>d</del> <a href=\"u\" title=\"t\">l</a></p>" → 精确 markdown */ }
#[test] fn nested_lists_and_start_attribute() { /* ul/li 嵌套 + ol start=3 */ }
#[test] fn fenced_code_with_language_and_backtick_fence() { /* pre>code.language-rust 含 "``" */ }
#[test] fn blockquote_image_hr_table() { /* 每个一块；表格含 th/td 混合 */ }
#[test] fn unknown_elements_become_text_and_entities_decode() { /* "<div><font>x &amp; y</font></div>" → "x & y"（经转义后 "x & y"） */ }
#[test] fn plain_text_passthrough_is_escaped() { /* "<p>a*b</p>" → "a\\*b"——与纯文本 "a*b" 不同（组件会因此选用纯文本？——不：组件比较的是 markdown 与 text；此例 markdown "a\\*b" ≠ text "a*b" → 选 markdown，渲染为字面 a*b，正确） */ }
#[test] fn empty_and_whitespace_only_inputs_are_empty() { /* "" / "<p></p>" / "<p> </p>" → "" */ }
```
`crates/component/tests/component_editing.rs` 追加：
```rust
#[test] fn paste_prefers_html_derived_markdown_when_richer() { /* Paste{text:"ab", html:Some("<p>a<b>b</b></p>")} → source "a**b**" */ }
#[test] fn paste_falls_back_to_text_when_html_is_plain() { /* html "<p>ab</p>" → "ab"（与 text 相同则用 text） */ }
#[test] fn paste_normalizes_line_endings() { /* CRLF 文档 + html 多段 → 段间 "\r\n\r\n" */ }
```
- [ ] **Step 2: `cargo test -p rmark-html -p rmark-component`** — Expected: FAIL
- [ ] **Step 3: 实现 crate + 组件策略 + 三线编译改动（原生线先传 `html: None`，Task 5 接端口）`
- [ ] **Step 4: `cargo test -p rmark-html -p rmark-component -p rmark-xilem-view && cargo check -p rmark-gpui-view && cargo xtask layers`** — Expected: PASS
- [ ] **Step 5: wasm 体积：`cd crates/web-view/sdk && npm run build:wasm && cargo xtask wasm-size`（在仓库根）** — Expected: ok。**若超标（full > 9_687_331）**：把 `html-paste` 默认改为关，SDK 的 `build:wasm`（完整构建）加 `--features html-paste`，再测；仍超标则完整构建也不带 `html-paste`，在 `perf-baseline.md` 记录并保留 web 线纯文本粘贴
- [ ] **Step 6: `cargo check -p rmark-html --target wasm32-unknown-unknown`** — Expected: PASS
- [ ] **Step 7: Commit** — `feat(html): HTML to markdown converter; Paste carries html and the component prefers richer markdown`

---

### Task 2: 显式格式化——表格对齐、列表统一、强调规范化

**Files:**
- Create: `crates/editor/src/format/{mod.rs, tables.rs, lists.rs, emphasis.rs, tables_tests.rs, lists_tests.rs, emphasis_tests.rs}`
- Modify: `crates/editor/src/{history.rs, lib.rs}`（`GroupKind::Format`）、`crates/component/src/{transform.rs, editing.rs, lib.rs}`、`crates/component/tests/component_transforms.rs`

**Interfaces:**
- Produces:
```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FormatOptions { pub tables: bool, pub lists: bool, pub emphasis: bool }   // Default：全 true
pub fn format_block(doc: &Document, text: &str, at: usize, opts: FormatOptions) -> TransformResult;    // caret / anchor 不变
pub fn format_document(doc: &Document, text: &str, opts: FormatOptions) -> Vec<TextEdit>;
pub fn format_table(doc, text, table_span: Range<usize>, alignments: &[Alignment]) -> Vec<TextEdit>;
pub fn format_list(doc, text, list_span: Range<usize>) -> Vec<TextEdit>;
pub fn format_emphasis(doc, text, block_span: Range<usize>) -> Vec<TextEdit>;
// editor: GroupKind::Format（永不合并）
// component
impl MarkdownComponent { pub fn format_block(&mut self) -> bool; pub fn format_document(&mut self) -> bool; }
```
- 规则（G-3）：
  - **表格**：每行规范为 `| a | b |`（行首行尾竖线补齐 / 多余空白去掉）；每列宽 = 该列单元格文本显示宽的最大值（CJK 字符按 2 计），所有单元格右补空格到同宽；分隔行按对齐方式写 `---` / `:--` / `--:` / `:-:` 并补到同宽；单元格内的 `\|` 不算分隔符；单元格数少于表头的行补空单元格，多出的**保留**在末尾（不丢字符）；表格之外的字符一个不动。
  - **列表**：同一列表（含嵌套子列表各自统一）内无序 marker 统一为该列表首项的字符；有序列表从 `start` 起顺序重编号（位数变化不重排续行缩进——续行缩进按新 marker 宽度增减）；任务列表保留 `[ ]`/`[x]`。
  - **强调**：同一块内 `__x__` → `**x**`、`_x_` → `*x*`（只改定界符字节；词内 `_` 不是强调，不动——以解析树为准：只改 `Emphasis`/`Strong` 节点的定界串）。
- 组件：`format_block` 目标 = 光标所在顶层块（含其所属表格 / 列表整体）；`format_document` 全文档；空编辑 → false；`apply_group(edits, GroupKind::Format, caret, selection 不变)`。

- [ ] **Step 1: 写失败测试**
`tables_tests.rs`：
```rust
#[test] fn aligns_cells_pads_to_column_width_and_keeps_alignment_marks() { /* "|a|bb|\n|-|:-:|\n|ccc|d|" → "| a   | bb  |\n| --- | :--: |\n| ccc | d    |"（精确） */ }
#[test] fn cjk_counts_double_width() { /* 含 "中" 的列宽 */ }
#[test] fn ragged_rows_keep_extra_cells_and_fill_missing() { /* 多一格 / 少一格 */ }
#[test] fn escaped_pipe_is_not_a_separator() { /* "a\\|b" */ }
#[test] fn already_formatted_table_yields_no_edits() { /* 空 Vec */ }
```
`lists_tests.rs`：`unifies_bullet_marker_to_first_item`、`renumbers_ordered_from_start`、`keeps_task_markers`、`nested_lists_unify_within_each_list`。
`emphasis_tests.rs`：`double_underscore_to_double_star`、`single_underscore_to_star_only_for_parsed_emphasis`（`snake_case_word` 不动）。
`crates/component/tests/component_transforms.rs` 追加：
```rust
#[test] fn format_block_aligns_only_the_caret_table_and_keeps_digest() { /* 两张表 + 段落；format_block 在表 1 → 表 2 与段落字节不变；render 后 layout_digest 与格式化前相等 */ }
#[test] fn format_document_is_one_undo_step() { /* 格式化后 undo 一次回到原文 */ }
#[test] fn format_preserves_rendered_digest_on_every_golden_fixture() { /* 对 crates/layout/tests/golden/fixtures/*.md 每个夹具：Rendered digest 前后相等 */ }
#[test] fn crlf_table_rows_keep_crlf() { /* 行间 "\r\n" 不变 */ }
```
- [ ] **Step 2: `cargo test -p rmark-editor -p rmark-component`** — Expected: FAIL
- [ ] **Step 3: 实现**
- [ ] **Step 4: `cargo test -p rmark-editor -p rmark-component && cargo test -p rmark-component --no-default-features && cargo xtask ratchet`** — Expected: PASS
- [ ] **Step 5: Commit** — `feat(editor): explicit format—table alignment, list marker unification, emphasis delimiters; format_block/format_document'

---

### Task 3: 外部修改——`saved_text` 快照与三方合并 `reload_merge`

**Files:**
- Create: `crates/editor/src/merge.rs`、`src/merge_tests.rs`
- Modify: `crates/editor/{Cargo.toml, src/lib.rs}`（dep `similar = "0.6"`）、`crates/component/src/{editing.rs, markdown_component.rs, lib.rs}`、`crates/component/tests/component_editing.rs`

**Interfaces:**
- Produces:
```rust
// rmark-editor::merge
pub struct Conflict { pub saved_lines: Range<usize>, pub local_lines: Range<usize>, pub incoming_lines: Range<usize> }
pub fn three_way(saved: &str, current: &str, incoming: &str, context_lines: usize) -> Result<Vec<TextEdit>, Conflict>;
//   返回的 TextEdit 针对 current 文本；Err 时三者都不动
// component
#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum ReloadOutcome { Reloaded, Merged, Conflict }
impl MarkdownComponent {
    pub fn reload_merge(&mut self, new_text: &str) -> ReloadOutcome;
    pub fn saved_text(&self) -> &str;                       // 快照：load_source / reload / mark_saved 时更新
}
```
- 算法（G-2）：`!is_dirty()` → `reload(new_text)`，`Reloaded`。否则 `three_way(&saved_text, &source.text, new_text, 1)`：两次 `similar::TextDiff::from_lines` 都以 `saved` 为基；把 `saved→current` 的替换 / 删除块收集为 `local` 行区间（含 `context_lines` 边距），`saved→incoming` 的为 `incoming` 区间；任一 `incoming` 与 `local` 相交 → `Err(Conflict)`；否则按 `saved` 行序遍历 `incoming` 块，累计其前方 `local` 块造成的行数位移（及字节位移），映射到 `current` 坐标生成 `TextEdit`。组件：`apply_group(edits, GroupKind::Other, caret 不变, selection 不变)` → `Merged`（成功后 `saved_text = new_text`，`is_dirty` 仍为真——本地改动未保存）。
- 边距：`context_lines = 1`——外部改第 10 行、本地改第 11 行 → `Conflict`（Review Focus 3）。

- [ ] **Step 1: 写失败测试**
`merge_tests.rs`：
```rust
#[test] fn no_local_changes_is_a_plain_apply_of_incoming() { /* current == saved → edits == 差分本身，施加后 == incoming */ }
#[test] fn disjoint_changes_merge_both() { /* 10 行文档：本地改第 2 行，外部改第 8 行 → 结果两处都改 */ }
#[test] fn adjacent_and_overlapping_changes_conflict() { /* 外部第 10 行 + 本地第 11 行 → Err；同行 → Err */ }
#[test] fn line_shift_maps_byte_offsets() { /* 本地在上方插入 3 行，外部在下方替换一行 → 外部编辑的 range 偏移了插入的字节数 */ }
#[test] fn deletion_and_insertion_from_incoming_apply() { /* 外部删一行 / 插一行 */ }
#[test] fn crlf_text_merges_by_lines() { /* 全 CRLF 文本 */ }
```
`component_editing.rs` 追加：
```rust
#[test] fn reload_merge_when_clean_reloads_silently() { /* 未脏 → Reloaded，source == new_text，can_undo false */ }
#[test] fn reload_merge_merges_disjoint_edit_and_stays_dirty() { /* 本地改一处 + 外部另一处 → Merged；两处都在；is_dirty 仍 true；undo 一次只撤外部合并 */ }
#[test] fn reload_merge_conflict_leaves_text_untouched() { /* 同行 → Conflict；source 不变；revision 不变 */ }
#[test] fn saved_text_tracks_load_reload_and_mark_saved() { /* 三处更新快照 */ }
```
- [ ] **Step 2: `cargo test -p rmark-editor -p rmark-component`** — Expected: FAIL
- [ ] **Step 3: 实现**
- [ ] **Step 4: 同上 PASS + `cargo check -p rmark-editor --target wasm32-unknown-unknown`（similar 须能编译 wasm）+ `cargo xtask layers`**
- [ ] **Step 5: Commit** — `feat(editor): three-way line merge; component reload_merge with saved_text snapshot`

---

### Task 4: `rmark-file`——字节保真 IO、防抖器、自动保存、文件监听

**Files:**
- Create: `crates/file/Cargo.toml`（`name = "rmark-file"`；deps: rmark-component、rmark-doc、notify 6；`[target.'cfg(target_arch = "wasm32")'.dependencies]` 无——wasm 下只编译纯策略模块）、`src/{lib.rs, io.rs, debounce.rs, autosave.rs, watcher.rs, policy.rs}`、`src/{io_tests,debounce_tests,autosave_tests,policy_tests}.rs`
- Modify: `Cargo.toml`（members、workspace deps）、`xtask/src/layers.rs`（`FORBIDDEN_DEPS`）

**Interfaces:**
- Produces:
```rust
pub struct FileDoc { pub path: PathBuf, pub bom: bool, pub eol: rmark_doc::LineEnding, pub text: String }
#[derive(Debug)] pub enum FileError { Io(String), NotUtf8 }
pub fn read(path: &Path) -> Result<FileDoc, FileError>;                   // 剥 BOM；eol = 主导行尾（Source 的判定）
pub fn write(doc: &FileDoc, text: &str) -> Result<FileError>;            // BOM 按 doc.bom 加回；text 原样
pub fn write_to(path: &Path, text: &str, bom: bool) -> Result<(), FileError>;
pub struct Debouncer { /* due_at: Option<u64>, ms: u64 */ }
impl Debouncer { pub fn new(ms: u64) -> Self; pub fn push(&mut self, now_ms: u64); pub fn due(&mut self, now_ms: u64) -> bool /* 到期且清空 */; pub fn cancel(&mut self); }
pub struct AutoSave { debounce: Debouncer, saved_revision: u64 }
impl AutoSave { pub fn new(debounce_ms: u64) -> Self; pub fn notify(&mut self, revision: u64, now_ms: u64); pub fn should_save(&mut self, is_dirty: bool, revision: u64, now_ms: u64) -> bool; pub fn mark_saved(&mut self, revision: u64); }
pub trait FsEvents: Send { fn poll(&mut self) -> Vec<FsEventKind>; }     pub enum FsEventKind { Changed, Removed, Renamed }
pub struct Watcher { /* notify RecommendedWatcher + Debouncer + 抑制窗口 */ }
impl Watcher {
    pub fn new(path: &Path, debounce_ms: u64, on_change: Box<dyn Fn() + Send>) -> Result<Self, FileError>;   // notify 事件 → push；在轮询线程里 due 时回调
    pub fn suppress_after_save(&mut self, now_ms: u64, window_ms: u64);   // 自己写入引发的事件在窗口内丢弃
}
pub enum ReloadDecision { Reload, Ask, OverwriteOnSave }
pub fn decide_reload(is_dirty: bool) -> ReloadDecision;                    // 干净 → Reload；脏 → Ask（宿主弹窗：重新加载 / 保留（OverwriteOnSave）/ 另存为）
```
- `read` 不触碰 `text` 的任何字节；`write` 不改行尾——行尾策略由 Plan D 的编辑规则保证（新插入的换行用主导行尾）。
- `Watcher` 内部：`notify::recommended_watcher` 监听父目录、过滤到目标文件名、任何事件 `push`；一个 `std::thread` 每 50 ms `due` 检查后调用 `on_change`；`suppress_after_save` 记录 `(now, window)`，窗口内的事件丢弃。`Debouncer` / `AutoSave` / `decide_reload` 纯逻辑单测；`Watcher` 的真实 FS 行为一条 `#[ignore]` 测试（手跑）。

- [ ] **Step 1: 写失败测试**
`io_tests.rs`（tempdir）：
```rust
#[test] fn bom_crlf_file_roundtrips_byte_identical_when_unchanged() { /* 写入 BOM+CRLF+无末尾换行 → read → write(doc, doc.text) → 字节相同 */ }
#[test] fn bom_is_stripped_and_remembered() { /* text 不以 FEFF 开头；bom == true */ }
#[test] fn lf_stays_lf_and_trailing_newline_is_preserved() { /* 两例 */ }
#[test] fn invalid_utf8_is_an_error() { /* NotUtf8 */ }
#[test] fn edited_text_written_with_original_bom() { /* 改了中间一行，写回：其它行字节不变 */ }
```
`debounce_tests.rs` / `autosave_tests.rs` / `policy_tests.rs`：
```rust
#[test] fn debouncer_extends_on_push_and_fires_once() { /* push@0 → due(99) false → due(100) true → due(150) false；push@0, push@50 → due(120) false（重新计时）→ due(150) true */ }
#[test] fn autosave_only_when_dirty_and_revision_moved() { /* 不脏 false；脏且到期 true；saved 后同 revision false */ }
#[test] fn decide_reload() { /* 干净 → Reload；脏 → Ask */ }
```
- [ ] **Step 2: `cargo test -p rmark-file`** — Expected: FAIL
- [ ] **Step 3: 实现**
- [ ] **Step 4: `cargo test -p rmark-file && cargo check -p rmark-file --target wasm32-unknown-unknown && cargo xtask layers`** — Expected: PASS（wasm 下 notify 不进图）
- [ ] **Step 5: Commit** — `feat(file): rmark-file—byte-exact io, debouncer, autosave policy, watcher with save suppression'

### Task 5: 原生剪贴板 HTML 读取端口

**Files:**
- Create: `crates/component/src/{cfhtml.rs, cfhtml_tests.rs, clipboard_html.rs}`
- Modify: `crates/component/Cargo.toml`（`[target.'cfg(target_os = "windows")'.dependencies] clipboard-win = "5"`）、`src/lib.rs`、`crates/xilem-view/src/markdown_widget.rs`、`crates/gpui-view/src/view.rs`

**Interfaces:**
- Produces:
```rust
// cfhtml.rs（纯函数，移植 rword crates/component/src/cfhtml.rs）
pub fn strip_cfhtml(bytes: &[u8]) -> Option<String>;   // 取 <!--StartFragment--> 与 <!--EndFragment--> 之间；无标记 → 整段去头部
pub fn wrap_cfhtml(html: &str) -> Vec<u8>;             // 生成 CFHTML 包络（测试往返用；复制写 HTML Format 留给后续）
// clipboard_html.rs
#[cfg(target_os = "windows")] pub fn read_html_format() -> Option<String>;   // clipboard-win: register_format("HTML Format") → get_vec → strip_cfhtml；打开剪贴板重试 10 次
#[cfg(not(target_os = "windows"))] pub fn read_html_format() -> Option<String> { None }
```
- xilem：`TextEvent::ClipboardPaste(text)` → `Paste { text, html: rmark_component::clipboard_html::read_html_format() }`；gpui：`paste_from_clipboard` 同样补 `html`。

- [ ] **Step 1: 写失败测试 `cfhtml_tests.rs`**（移植 rword 用例 + 往返）：
```rust
#[test] fn strips_envelope_to_fragment() { /* 一段真实 CFHTML（含 Version/StartHTML/EndHTML 头）→ 只剩 <p>…</p> */ }
#[test] fn without_markers_takes_body_only() { /* 无 StartFragment 的最小 HTML → 去头部 */ }
#[test] fn wrap_then_strip_roundtrips() { /* wrap_cfhtml("<b>x</b>") → strip → "<b>x</b>" */ }
```
- [ ] **Step 2: `cargo test -p rmark-component`** — Expected: FAIL
- [ ] **Step 3: 实现端口 + 两线粘贴路径补 html`
- [ ] **Step 4: `cargo test -p rmark-component -p rmark-xilem-view -p rmark-gpui-view && cargo xtask ratchet`** — Expected: PASS（真实剪贴板不进测试：`read_html_format` 的实机验证在 Task 8）
- [ ] **Step 5: Commit** — `feat(component): CFHTML strip/wrap and Windows HTML clipboard read; native paste carries html`

---

### Task 6: SDK——HTML 粘贴与 `./file` 入口

**Files:**
- Modify: `crates/web-view/sdk/src/{core.ts, options.ts, wasmTypes.ts}`、`package.json`（`exports` 加 `"./file"`）、`build.mjs`（`REQUIRED_DIST_FILES` 加 `file.*`）、`tsconfig.json`（include 加 `file.ts`）、`README.md`
- Create: `crates/web-view/sdk/file.ts`、`__tests__/{paste,file}.test.ts`、`examples/typecheck-consumer.ts`（加 `@office-rs/rmark/file`）

**Interfaces:**
- Produces:
```ts
// core.ts：paste 事件读 text/html → handlePaste(text, html)；RmarkEditorApi.paste() 改为：
paste(): Promise<void>;   // navigator.clipboard.read() → 取 'text/plain' 与 'text/html' 条目（无 read() 或无权限 → readText()，html 为 null）
// file.ts（独立入口 @office-rs/rmark/file，不依赖 wasm）
export interface MarkdownFile { text: string; bom: boolean; eol: 'lf' | 'crlf' }
export function decodeMarkdown(bytes: Uint8Array): MarkdownFile;                 // 剥 BOM（记 bom）、UTF-8 解码、主导行尾
export function encodeMarkdown(text: string, bom: boolean): Uint8Array;          // 加回 BOM；text 原样
export function dominantEol(text: string): 'lf' | 'crlf';
export async function pickMarkdownFile(): Promise<(MarkdownFile & { handle: FileSystemFileHandle | null; name: string }) | null>;   // showOpenFilePicker → 降级 <input type=file>
export async function pickSaveTarget(name: string): Promise<FileSystemFileHandle | null>;                                         // showSaveFilePicker → 降级 null
export async function writeMarkdown(target: FileSystemFileHandle | null, name: string, text: string, bom: boolean): Promise<'written' | 'downloaded'>;   // 句柄写或 Blob 下载
```
- `wasmTypes.ts` / wasm 方法：`handlePaste(text, html: Option<String>)`（Task 1 已改 Rust 侧）。

- [ ] **Step 1: 写失败测试**
`__tests__/paste.test.ts`：
```ts
it('paste event forwards text and text/html', () => { /* */ });
it('paste() prefers clipboard.read() flavors and falls back to readText()', async () => { /* mock navigator.clipboard 两种 */ });
```
`__tests__/file.test.ts`：
```ts
it('decodeMarkdown strips BOM, remembers it and detects the dominant eol', () => { /* BOM+CRLF → {text 无 BOM, bom true, eol 'crlf'}；LF → 'lf'；混合以多数为准；dominantEol('') === 'lf' */ });
it('encodeMarkdown roundtrips bytes', () => { /* encode(decode(bytes)) 与原字节相同（BOM 有 / 无两例） */ });
```
- [ ] **Step 2: `cd crates/web-view/sdk && npx vitest run`** — Expected: FAIL
- [ ] **Step 3: 实现**
- [ ] **Step 4: `npx vitest run && npx tsc --noEmit && npm run build`（`dist/file.js` 存在；`exports["./file"]` 解析）+ 消费者类型检查含 `@office-rs/rmark/file`** — Expected: PASS
- [ ] **Step 5: Commit** — `feat(sdk): paste with text/html; @office-rs/rmark/file entry (decode/encode, pickers, write)`

---

### Task 7: web 宿主——打开 / 保存 / 另存为 / 自动保存 / 离开守卫

**Files:**
- Modify: `crates/web-app/src/{App.vue, composables/useRmark.ts, components/TopBar.vue, components/StatusBar.vue, lib/loadSource.ts}`、`README.md`

**Interfaces:**
- 状态：`file: { handle: FileSystemFileHandle | null, name: string, bom: boolean } | null`；`autoSave: boolean`（默认开，800 ms 防抖，仅在有句柄时生效）。
- 行为：打开（`pickMarkdownFile` → `loadSource` + 记 bom / 句柄）；保存（有句柄 → `writeMarkdown(handle, …, source(), bom)` → `markSaved()`；无句柄 → 另存为）；另存为（`pickSaveTarget` → 写入 → 记句柄）；`onChange(revision)` → 防抖自动保存；`beforeunload`：`isDirty()` 时 `event.preventDefault()`；状态栏：文件名 + `•` 脏标记 + "已保存 HH:MM"；拖放 `.md` 与 `?url=` 路径记录 `bom`（用 `decodeMarkdown`）。

- [ ] **Step 1: 实现`
- [ ] **Step 2: 手工验收（Chrome）**：打开一个 CRLF+BOM 的 .md（记事本保存的）→ 改一行 → 800 ms 后自动保存 → 用 `git diff`/十六进制查看只有改动行变化、BOM 与其它行 CRLF 原样；无句柄（拖放）时"保存"走另存为；`beforeunload` 在脏时弹确认；`markSaved` 后 `•` 消失。任一不过即修
- [ ] **Step 3: `npm run type-check && npm test`** — Expected: PASS
- [ ] **Step 4: Commit** — `feat(web-app): open/save/save-as with byte-exact BOM/EOL, autosave, beforeunload guard`

---

### Task 8: 原生宿主——文件会话、自动保存、监听与外部修改对话框

**Files:**
- Modify: `crates/xilem-app/src/{main.rs, toolbar.rs, status_bar.rs, host/document_io.rs}`、`crates/gpui-app/src/{shell.rs, open_file.rs}`、`crates/xilem-app/Cargo.toml`、`crates/gpui-app/Cargo.toml`（deps: rmark-file、rfd）

**Interfaces:**
- 两宿主共用 `rmark_file::{FileDoc, AutoSave, Watcher, decide_reload}`：`AppState { file: Option<FileDoc>, autosave: AutoSave, auto_save_on: bool, watcher: Option<Watcher> }`。
- 打开：`rmark_file::read` → `load_source(doc.text)`（BOM 已剥）；保存：`write(&doc, source())` → `mark_saved()` → `watcher.suppress_after_save(now, 500)`；另存为：rfd `save_file` → `write_to` → 替换 `FileDoc`；自动保存开关（800 ms）。
- 外部修改：`Watcher::new(path, 300, || proxy 通知宿主)` → 宿主 `decide_reload(is_dirty())`：`Reload` → `reload_merge(text)` 实为直接 `reload`；`Ask` → rfd `MessageDialog` 三键（重新加载 / 保留我的修改 / 另存为…）→ 分别 `reload` / 无操作（保存时覆盖）/ 另存为流程；若 `reload_merge` 返回 `Conflict` 且宿主本想静默合并 → 同样走 `Ask`。
- 自动保存心跳：**xilem-app**——`std::thread` 每 500 ms 经 `EventLoopProxy` 发自定义事件；若该 xilem pin 没有把用户事件路由进 app_logic 的入口，退路是让 `MarkdownWidget` 的 `needs_frame` `At` 分支在可编辑且脏时提供 ≤ 500 ms 心跳（组件 `FrameNeed::At(min(blink, autosave_due))`——需加 `autosave_due: Option<u64>` 字段，宿主经命令设置）；二选一，决定写进 `crates/xilem-app/AGENTS.md`。**gpui-app**——`cx.spawn` 循环 `cx.background_executor().timer(500ms)`。
- 状态栏：路径缩略 + `•` + "已自动保存 HH:MM" / "外部修改：已重载 / 已保留"。

- [ ] **Step 1: 实现两宿主`
- [ ] **Step 2: 手工验收（Windows，两宿主各一遍）**：① 记事本保存的 CRLF+BOM 文件打开 → 编辑 → 自动保存 → 用 `git diff --stat` / `xxd` 确认只有改动行、BOM 在、其它行 CRLF；② 用另一个编辑器（VS Code）改文件并保存：未脏时静默重载；脏且改的是别处 → 自动合并（两处都在）；脏且改的是相邻行 → 对话框三选一；③ 自己保存后不触发重载对话框（抑制窗口）；④ 对话框"保留"后再保存 → 覆盖外部改动；⑤ 从浏览器复制含加粗 / 链接 / 列表的富文本，Ctrl+V 在三线各粘一次 → 得到 markdown 源码（`**`、`[]()`、`- `），从记事本复制纯文本粘贴不变；⑥ 粘贴含 `*`、`[` 的纯文本不会变成强调 / 链接（escape_text）。任一不过即修
- [ ] **Step 3: `cargo check -p rmark-xilem-app -p rmark-gpui-app && cargo xtask layers`** — Expected: PASS
- [ ] **Step 4: Commit** — `feat(hosts): file sessions, autosave, watcher with reload dialog in xilem/gpui hosts`

---

### Task 9: 文档、分层规则、CI、Phase 2 收口

**Files:**
- Modify: `xtask/src/layers.rs`（`LAYERS` 加 `("rmark-html", 2)`；`FORBIDDEN_DEPS` 加 `("rmark-html", "pulldown-cmark")`、`("rmark-file", "rmark-layout")`）、`.github/workflows/rust.yml`（cross-check 加 `rmark-html`、`rmark-editor`；native sweep 不排除 `rmark-file`）、`docs/design/perf-baseline.md`、`README.md`、`AGENTS.md`、`crates/{html,file}/README.md`、`crates/editor/README.md`（格式化 + 三方合并）、`crates/web-view/sdk/README.md`（`./file` 入口、HTML 粘贴）
- Create: `docs/design/06-file-format-paste.md`

- [ ] **Step 1: `cargo bench -p rmark-editor`（新增 `merge_three_way_1mb`：1 MB 文档saved/incoming 各改 50 处）**；结果进 `perf-baseline.md`（目标 ≤ 50 ms，不达标如实写）
- [ ] **Step 2: `docs/design/06-file-format-paste.md`（中文，≤140 行）**：字节级保真的 IO 边界（BOM / 行尾 / 末尾换行）、三方合并算法与 Conflict 边距、`saved_text` 快照时机、格式化的三条规则与"摘要相等"不变量、HTML → markdown 转换子集与转义策略、剪贴板 HTML 读取（CFHTML）在三线的位置、监听器抑制窗口
- [ ] **Step 3: README（根：文件与保存快速开始——`@office-rs/rmark/file`、`rmark_file::{read, write, Watcher, AutoSave}`；状态"Phase 2 完成：源码 / 实时预览 / 所见即所得编辑 + 结构化变换 + 格式化 + 文件 + 富文本粘贴"）、`AGENTS.md`（Commands 加 `cargo test -p rmark-html -p rmark-file`；Task Routing 加 `docs/design/06`；Gotchas 加"自己保存后的 notify 事件要走抑制窗口"、"CFHTML 剥包络只认 StartFragment/EndFragment"）`
- [ ] **Step 4: 全量验证**：`cargo test -j 2 --workspace --exclude rmark-web-view --exclude rmark-wasm-digest --exclude rmark-gpui-view --exclude rmark-gpui-app && cargo test -p rmark-gpui-view -p rmark-gpui-app && cargo xtask layers && cargo xtask ratchet && cargo clippy --no-deps -p rmark-html -p rmark-editor -p rmark-file -p rmark-component && cd crates/web-view/sdk && npm run build && npx vitest run && cd ../../web-app && npm run type-check && npm test`；回到仓库根 `node tools/digest-check.mjs` 与 `cargo xtask wasm-size` — Expected: 全绿
- [ ] **Step 5: Commit** — `docs: file/format/paste article, READMEs, AGENTS routing; Phase 2 complete`

---

## 自检记录

**Spec 覆盖**：§4.4 "格式化是显式命令" → Task 2；§5.11 "文件策略在宿主 / rmark-file（保行尾、保 BOM、文件监听、防抖自动保存）/ 外部修改干净→静默、脏→宿主、非重叠合并" → Task 3 + Task 4 + Task 7/8；§2 后期项 "`rmark-html`" → Task 1 + Task 5 + Task 6；附录 G-1 → Task 4 / Task 6（web 无监听）；G-2 → Task 3；G-3 → Task 2；G-4 → Task 1；G-5 → Task 5 / Task 6；G-6 → Task 7 / Task 8；G-7 → Task 9。

**类型一致性**：`ViewEvent::Paste { text, html: Option<String> }` 在 Task 1 定义，Task 5（xilem / gpui 构造）与 Task 6（SDK `handlePaste(text, html)`）同形；`ReloadOutcome` 在 Task 3 定义，Task 4 `decide_reload` 与 Task 8 对话框按其三态分支；`FileDoc { path, bom, eol, text }`（Task 4）与 SDK `MarkdownFile { text, bom, eol }`（Task 6）字段同名、语义同；`FormatOptions` 三开关在 Task 2 的三个子模块各自只读自己的开关；`GroupKind::Format`（Task 2）与 `GroupKind::Other`（Task 3 的合并组）都在 editor 的 `GroupKind` 里，永不与 Typing/Deleting 合并。

**Review Focus 落点**：粘贴特殊字符 → Task 1 `escape_text` 四例 + Task 8 ⑥；不规则表格 → Task 2 `ragged_rows_keep_extra_cells_and_fill_missing` / `escaped_pipe_is_not_a_separator`；相邻改动 → Task 3 `adjacent_and_overlapping_changes_conflict`；CRLF+BOM 全链路 → Task 4 `bom_crlf_file_roundtrips…` + Task 3 `crlf_text_merges_by_lines` + Task 7/8 手工验收 ①；监听器风暴 → Task 4 `suppress_after_save` + Task 8 ③。

**留给实现者的**：`similar` 的差分粒度（按行 + 忽略行尾差异选项）；xilem-app 自动保存心跳的机制二选一；`to_markdown` 对 `style`/`script`/`head` 内容的丢弃（应丢弃）；格式化列宽的 CJK 判定范围（按 Unicode East Asian Width W/F，可用 `unicode-width` 或自写区间表——不引新依赖则自写）；`wrap_cfhtml` 是否在复制时写出 HTML Format（本 plan 只读不写）。