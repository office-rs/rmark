# rmark 编辑内核 + 源码模式可编辑（Plan D）实施计划

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 让 rmark 在三条适配线（web / xilem / gpui）上都能**在源码模式里打字**：`rmark-editor`（`TextEdit` + undo 合并 + 光标运动）、组件的编辑管线（编辑 → 重解析 → 源码模式重排 → 插入符 / 预编辑 / 闪烁 / 滚动跟随）、三条线的文本输入 / IME / 剪贴板接线、SDK 的 `RmarkEditor`。结构化变换（加粗、列表、表格）与渲染模式下编辑是 Plan E；文件保存策略是 Plan F。

**Architecture:** 源码即真相：`TextEdit` 作用于 `rmark_doc::Source` 的文本，编辑器不持有文本；每次击键 = `replace_range` → 重建行索引 → 全量重解析 → 源码模式按行块缓存重排 → 重画（spec 附录 E-11）。undo 存反向 `TextEdit` 组，合并规则按位置 + 时间 + 种类（E-6）。插入符几何 = `rect_of(cursor)`；IME 组合文字不重排，由 `shape_preedit` 单行排出来画在插入符处（E-5）。IME 策略按线照抄 rword（E-7）：Web 透明 textarea 层、masonry `accepts_text_input` + `Ime` 事件、gpui `EntityInputHandler` + `ImeBridge`。`editing` feature 贯通三条线，`/view` 构建天然不含编辑（E-9）。

**Tech Stack:** 同 Plan C；无新外部依赖。`rmark-editor` 只依赖 std。

**Spec:** `docs/superpowers/specs/2026-12-29-rmark-architecture-design.md`（§5.12 编辑模型 + **附录 E**）。

**前置：** Phase 1 全部落地（`732e752`）。对接面：`rmark_component::{MarkdownComponent, MarkdownConfig, ViewEvent, Key, Modifiers, FrameNeed, Mode, Rect}`，`MarkdownComponent::{handle_event, hit_test, rect_of, selection, set_selection, scroll_to, set_mode, source, revision, is_dirty, mark_saved, load_source, needs_frame, render}`；`rmark_renderer::Chrome`；三条适配线现有的事件翻译（`masonry_events.rs` / `gpui events.rs` / SDK `core.ts` 的 `wireDom`）；`rmark_web_view::WasmMarkdown` 方法面。

**参照仓库：** `D:/code/rword`——`crates/component/src/event.rs`（`Key::Char` 与 IME 事件形状）、`crates/component/src/word_component.rs`（`tick_blink` / `next_blink_at` / `needs_frame` 的 `At` 分支、`caret_rect`）、`crates/web-view/sdk/ime.ts`（透明输入层：compositionstart/update/end、beforeinput CJK 降级提交、`reposition`）、`crates/xilem-view/src/word_widget.rs`（`handle_ime`、`set_ime_area`、`ClipboardPaste`）、`crates/gpui-view/src/ime.rs`（`ImeBridge` + `EntityInputHandler`；普通字符只走 input-handler 通道）。只读参照。

## Global Constraints

- Plan A–C 的全局约束继续有效。新 crate：`crates/editor` → `rmark-editor`（分层表已列第 5 层）；`rmark-component` 的 `[features] editing = ["dep:rmark-editor"]`（默认开）；`rmark-xilem-view` / `rmark-gpui-view` / `rmark-web-view` 各加 `editing = ["rmark-component/editing"]`（默认开）；SDK `/view` 构建仍是 `--no-default-features`，**必须继续编译且 `setEditable(true)` 返回 false**。
- 源码永不归一化：新插入的换行跟随文档主导行尾（CRLF 文档插 `\r\n`），粘贴文本的行尾先归一到文档主导行尾再插入；Tab 跟随当前行的缩进风格（行首含 `\t` 则插 `\t`，否则 4 个空格）。
- 编辑只在 `Mode::Source` 下接受键盘文本（E-2）；`set_editable(true)` 自动切到源码模式。
- 所有偏移是源码字节偏移且必须是字符边界：`apply_edit` 对非字符边界返回 `Err(EditError::NotCharBoundary)`，组件丢弃该编辑并 `debug_assert!`。
- 时光：组件的合并窗口 500 ms 读自组件时钟；测试通过 `set_clock_override(Option<u64>)` 注入毫秒数，生产代码只读真实时钟。
- `editing` feature 关闭时：组件里所有编辑方法不存在（编译期），`set_editable` 保留并返回 false（Plan A 契约）；三条适配线在 feature 关闭时仍编译（输入翻译里的 `Key::Char` / `Ime*` 变体仍存在——`Key`/`ViewEvent` 的扩展**不受** feature 门控）。
- 本机：`cargo test -j 2`；gpui 两 crate 只在 Windows。

## Review Focus

1. **CJK 输入不双插**——组合期间按键通道不插字符，`ImeCommit` 只插一次；搜狗式"直接提交"（无 preedit 的 commit）也只插一次（Task 2、Task 5、Task 6、Task 7 各有一条测试）。
2. **CRLF 文档里 Enter / 粘贴**——Enter 插入 `\r\n`，粘贴的 LF 文本变成 `\r\n`，保存后 git diff 只含用户改的行（Task 2）。
3. **撤销跨组合**——组合期间 Ctrl+Z 取消组合（清空 preedit，不丢已提交文本）；撤销组的边界精确（Task 1、Task 2）。
4. **Emoji / 代理对 / 组合字符边界**——Backspace 删一个字符簇（按 `char`，组合序列留给二期）、光标永不落在字节中间（Task 1）。
5. **插入符在视口边缘**——在最后一行按 Enter 后插入符仍在视口内；在第一行按 Up 不滚动（Task 2）。

---

### Task 1: `rmark-editor` —— `TextEdit`、`History`、光标运动

**Files:**
- Create: `crates/editor/Cargo.toml`（`name = "rmark-editor"`，无依赖）、`src/{lib.rs, text_edit.rs, history.rs, motion.rs}`、`src/{text_edit_tests,history_tests,motion_tests}.rs`
- Modify: `Cargo.toml`（members 加 `crates/editor`；workspace deps 加 `rmark-editor = { path = "crates/editor" }`；`rmark-component` 的 `rmark-editor = { workspace = true, optional = true }`）

**Interfaces:**
- Produces:
```rust
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextEdit { pub range: Range<usize>, pub text: String }
impl TextEdit {
    pub fn insert(at: usize, text: impl Into<String>) -> Self;
    pub fn delete(range: Range<usize>) -> Self;
    pub fn replace(range: Range<usize>, text: impl Into<String>) -> Self;
    pub fn new_range(&self) -> Range<usize>;                         // start..start + text.len()
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditError { NotCharBoundary, OutOfRange }
/// 作用到缓冲区，返回反向编辑（撤销用）。
pub fn apply_edit(text: &mut String, edit: &TextEdit) -> Result<TextEdit, EditError>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GroupKind { Typing, Deleting, Replace, Paste, ImeCommit, Other }
pub struct History { /* undo: Vec<Group>, redo: Vec<Group>, open: Option<OpenGroup> */ }
pub struct Group { pub inverse: Vec<TextEdit>, pub redo: Vec<TextEdit> }  // 一次撤销要施加的反向编辑（按施加顺序）；redo 为其反向
impl History {
    pub fn new() -> Self;
    /// 记录一个已施加编辑的反向；满足合并条件时并入开放组（返回 true）。
    pub fn record(&mut self, inverse: TextEdit, kind: GroupKind, caret_after: usize, now_ms: u64) -> bool;
    pub fn undo(&mut self) -> Option<Vec<TextEdit>>;                      // 返回要施加的反向编辑（已按施加顺序）；组移入 redo
    pub fn redo(&mut self) -> Option<Vec<TextEdit>>;
    pub fn undo_done(&mut self, inverses: Vec<TextEdit>);                  // 调用方施加 undo 后把产生的反向（= 重做编辑）交回
    pub fn redo_done(&mut self, inverses: Vec<TextEdit>);
    pub fn can_undo(&self) -> bool;  pub fn can_redo(&self) -> bool;  pub fn clear(&mut self);
}
// motion.rs（纯函数，输入源码文本与偏移）
pub fn next_char(text: &str, pos: usize) -> usize;  pub fn prev_char(text: &str, pos: usize) -> usize;
pub fn next_word_start(text: &str, pos: usize) -> usize;  pub fn prev_word_start(text: &str, pos: usize) -> usize;   // 词 = 连续非空白
pub fn line_start(text: &str, pos: usize) -> usize;  pub fn line_end(text: &str, pos: usize) -> usize;            // 不含 \r\n / \n
pub fn word_range_at(text: &str, pos: usize) -> Range<usize>;   // ASCII 词；CJK 单字；空白处 = 相邻空白串
```
- 合并规则（`record`）：`Typing` 且 `caret_after == 开放组的 caret` 且 `now_ms - 组时间 < 500` → 并入；`Deleting` 且新删除的范围与组末尾相邻（退格：`new.range.end == 组.range.start`；前删：`new.range.start == 组.range.end`）且 < 500 ms → 并入；`Replace` / `Paste` / `ImeCommit` / `Other` 永远开新组；任何其它编辑种类变化或超时 → 关闭开放组再开新组。
- `prev_char` / `next_char` 以 `char` 为步长（emoji 代理对安全）；非边界偏移先吸附到下一个边界。

- [ ] **Step 1: 写失败测试**
`text_edit_tests.rs`：
```rust
#[test] fn apply_returns_inverse_that_restores_text() { let mut s = String::from("a中b"); let inv = apply_edit(&mut s, &TextEdit::insert(1, "x")).unwrap(); assert_eq!(s, "ax中b"); assert_eq!(inv, TextEdit::delete(1..2)); apply_edit(&mut s, &inv).unwrap(); assert_eq!(s, "a中b"); }
#[test] fn replace_and_delete_inverses() { /* replace(0..3, "xy") on "abc" → text "xyc"，inverse = replace(0..2, "abc")；delete → inverse = insert */ }
#[test] fn non_boundary_and_out_of_range_are_errors() { /* "中" 上 insert(1, "x") → NotCharBoundary；delete(0..9) → OutOfRange；文本不变 */ }
```
`history_tests.rs`：
```rust
#[test] fn typing_merges_within_window_and_splits_after() { /* record(Typing, caret 1, t=0) → record(Typing, caret 2, t=100) 并入 → undo 一次清两字；t=100 与 t=700 不并 → 两次 undo */ }
#[test] fn backspace_merges_adjacent_deletes_only() { /* 退格相邻并入；中间夹一次 Typing → 新组 */ }
#[test] fn replace_paste_ime_always_open_new_group() { /* 四种各自一组，即使同一位置同一时刻 */ }
#[test] fn undo_redo_roundtrip_restores_bytes() { /* 三组编辑：undo×3 得原文；redo×3 得终文；can_undo/can_redo 单调 */ }
#[test] fn new_edit_after_undo_drops_redo() { /* undo 后 record 新编辑 → can_redo == false */ }
```
`motion_tests.rs`：
```rust
#[test] fn char_motion_is_char_not_byte() { /* "a😀中"：next_char(1) == 5，prev_char(5) == 1；非边界 3 → 吸附 */ }
#[test] fn word_motion_on_ascii_and_cjk() { /* "foo bar 中" 的 next_word_start / prev_word_start 序列；CJK 每字一停 */ }
#[test] fn line_bounds_handle_lf_and_crlf() { /* "ab\r\ncd\n" → line_end(0)==2, line_start(4)==4, line_end(4)==6 */ }
#[test] fn word_range_at_picks_ascii_word_cjk_char_or_space_run() { /* 三种 */ }
```
- [ ] **Step 2: `cargo test -p rmark-editor`** — Expected: FAIL
- [ ] **Step 3: 实现四个文件**
- [ ] **Step 4: `cargo test -p rmark-editor && cargo xtask layers`** — Expected: PASS（editor 第 5 层，零依赖）
- [ ] **Step 5: Commit** — `feat(editor): TextEdit, coalescing undo history, cursor motion`

---

### Task 2: 组件编辑管线

**Files:**
- Modify: `crates/component/Cargo.toml`（feature + optional dep）、`src/event.rs`（`Key` 扩展 + `ViewEvent` 新变体）、`src/callbacks.rs`（`OnCaretChangeCallback`）、`src/lib.rs`（重导出 `Key` 新变体无需改；`TextEdit` 重导出）、`src/markdown_component.rs`、`src/input.rs`
- Create: `crates/component/src/editing.rs`（`#[cfg(feature = "editing")]`：编辑状态 + 管线 + 键盘文本输入 + IME + 粘贴）、`crates/component/tests/component_editing.rs`（`#![cfg(feature = "editing")]`）、`crates/component/benches/keystroke.rs`

**Interfaces:**
- Produces:
```rust
// event.rs
pub enum Key { A, Up, Down, Left, Right, PageUp, PageDown, Home, End, Char(char), Enter, Backspace, Delete, Tab, Escape }
pub enum ViewEvent { /* 既有 8 个 */, ImePreedit { text: String, cursor: Option<(usize, usize)> }, ImeCommit { text: String }, Paste { text: String } }
// callbacks.rs（两份 cb_bound）
pub type OnCaretChangeCallback = Box<dyn Fn(Option<Rect>) + Send>;   // 插入符位置变化（视口坐标，CSS/逻辑 px）；闪烁不触发
// editing.rs
#[cfg(feature = "editing")] pub(crate) struct EditState { history: rmark_editor::History, caret_visible: bool, next_blink_ms: u64, pub(crate) preedit: Option<String> }
impl MarkdownComponent {
    #[cfg(feature = "editing")] pub fn apply(&mut self, edit: TextEdit) -> bool;      // 管线见下；Err → false
    #[cfg(feature = "editing")] pub fn undo(&mut self) -> bool;  pub fn redo(&mut self) -> bool;  pub fn can_undo(&self) -> bool;  pub fn can_redo(&self) -> bool;
    #[cfg(feature = "editing")] pub fn cursor(&self) -> usize;                         // 选区 head
    #[cfg(feature = "editing")] pub fn set_cursor(&mut self, pos: usize);               // 清选区，吸附到字符边界
    #[cfg(feature = "editing")] pub fn select(&mut self, anchor: usize, head: usize);
    #[cfg(feature = "editing")] pub fn reload(&mut self, text: &str);                  // 替换源码、清历史、标记干净、光标归零
    #[cfg(feature = "editing")] pub fn tick_blink(&mut self) -> bool;                   // 到期翻转 caret_visible，返回是否翻转
    #[cfg(feature = "editing")] pub fn caret_rect(&self) -> Option<Rect>;              // 视口坐标
    #[cfg(feature = "editing")] pub fn set_clock_override(&mut self, ms: Option<u64>);  // 测试缝：合并窗口与闪烁的时钟
    pub fn on_caret_change(&mut self, cb: OnCaretChangeCallback);                        // 不受 feature 门控（只读模式也报 None→Some）
}
```
- `set_editable(true)`（feature 开）：`editing = Some(EditState::default())`，`set_mode(Mode::Source)`，返回 true；`set_editable(false)`：`editing = None`，清 preedit / 历史，返回 true。
- 管线 `apply(edit)`：`let inv = apply_edit(&mut text, &edit)?` → `Source::with_revision(text, revision + 1)`（重建行索引）→ `history.record(inv, kind, caret_after, now_ms)` → `self.doc = parse(&source)` → `needs_layout = needs_scene = scene_needs_paint = true` → `selection = None; cursor = edit.new_range().end`（删除时 `range.start`）→ `preedit = None` → `scroll_to_caret()` → 触发 `on_change(&source)`、`on_caret_change(Some(rect))`。`kind` 由调用点决定：键盘字符 `Typing`，Backspace/Delete `Deleting`，IME `ImeCommit`，粘贴 `Paste`，其它 `Replace`。
- 键盘（`input.rs` 在可编辑时的分支）：`Char(c)`（**无 ctrl / meta / alt 修饰**时；带修饰的字符键一律忽略——适配线的 Ctrl+C/X/V 在转发前已被拦截）→ 替换选区为 `c`；`Enter` → 替换选区为主导行尾；`Backspace` → 有选区删选区，否则 `delete(prev_char..cursor)`；`Delete` → 有选区删选区，否则 `delete(cursor..next_char)`；`Tab` → 替换选区为缩进串（跟随当前行风格）；`Escape` → 清选区 + 清 preedit；`Left/Right`（Ctrl 按词）→ 移动光标（Shift 扩展选区：anchor 不动）；`Up/Down` → 视觉行移动：取 `rect_of(cursor)`，在 `(rect.x0, rect.y0 - 1)` / `(rect.y1 + 1)` 做 `hit_test`（Shift 扩展）；`Home/End` → 行首 / 行尾（Shift 扩展；可编辑时不再滚动到文档首尾）。不可编辑时保持 Plan A 行为。
- IME：`ImePreedit { text, .. }` → `preedit = (!text.is_empty()).then_some(text)`，场景脏；`ImeCommit { text }` → `apply(replace(selection, text))` kind `ImeCommit`；组合期间收到 `Char` 键一律忽略（E-7 防双插）。`Paste { text }` → 行尾归一后 `apply`（kind `Paste`）。
- `tick_blink`：`now_ms >= next_blink_ms` → 翻转、`next_blink_ms += 500`、场景脏；`needs_frame()`：其它脏位 → `Now`；否则 `editing.is_some() && focused` → `At(Duration::from_millis(next_blink_ms - now_ms))`；`FocusLost` → `caret_visible = false` 且 preedit 以 `ImeCommit` 提交（rword 的失焦强提交）。
- `update_scene`：`Chrome { caret: (editable && focused && caret_visible && preedit.is_none()).then(|| caret_rect()).flatten(), preedit: preedit.as_ref().map(|t| PreeditChrome { at: caret_rect(), line: engine.shape_preedit(t, theme) }), focus: self.focused, .. }`（替换现在写死的 `focus: false`）。
- `scroll_to_caret()`：`rect = caret_rect()`（视口坐标）；`rect.y0 < 40` → `scroll_to(0, scroll_y + rect.y0 - 40)`；`rect.y1 > viewport_h - 40` → `scroll_to(0, scroll_y + rect.y1 - viewport_h + 40)`。

- [ ] **Step 1: 写失败测试 `tests/component_editing.rs`**（用 `test_support::golden_engine` 字体；`c = MarkdownComponent::new_native(MarkdownConfig::default())`；`c.set_editable(true)`；`c.load_source(text)`；`c.render(&mut RecordingTarget)`）
```rust
#[test] fn editable_switches_to_source_and_reports_caret() { /* set_editable(true) == true；mode() == Source；load "abc" 后 caret_rect() == rect_of(0) */ }
#[test] fn typing_replaces_selection_and_bumps_revision() { /* 选 1..2 后 Char('X') → source "aXc"；revision +1；is_dirty；cursor == 2；on_change 见到新 revision */ }
#[test] fn undo_redo_restore_bytes_exactly() { /* 三步编辑后 undo×3 得原文，redo×3 得终文；can_undo/can_redo 对应 */ }
#[test] fn typing_coalesces_within_window() { /* set_clock_override(Some(0))；Char('a')；Some(100)；Char('b') → 一次 undo 回到原文；Some(700)；Char('c') → 需要第二次 undo */ }
#[test] fn enter_uses_dominant_line_ending_and_paste_normalizes() { /* load "a\r\nb"；Enter at 3 → 文本含 "\r\n\r\n"；Paste{ text: "x\ny" } → 插入 "x\r\ny" */ }
#[test] fn tab_follows_line_indent_style() { /* 行首为 "\t" 的文档 Tab 插入 "\t"；空格缩进行插入 4 空格 */ }
#[test] fn shift_arrows_extend_and_ctrl_arrow_moves_by_word() { /* "foo bar"：Ctrl+Right 0→4；Shift+Right 后 selection == Some(4..5) */ }
#[test] fn up_down_move_by_visual_line() { /* 三行文档；光标在第 2 行 x 处按 Up → 偏移落在第 1 行同一 x 附近；第 1 行按 Up 不滚动 */ }
#[test] fn ime_preedit_then_commit_inserts_once() { /* ImePreedit{"ni"} → source 不变、caret 隐藏、preedit 画；Char('n') 被忽略；ImeCommit{"你"} → source 多一个 "你"；preedit 清空 */ }
#[test] fn direct_ime_commit_without_preedit_inserts_once() { /* 无 preedit 直接 ImeCommit{"好"} → 恰一个 "好" */ }
#[test] fn undo_during_composition_cancels_preedit() { /* preedit 中 undo() → preedit None，已提交文本回退一步 */ }
#[test] fn caret_stays_in_viewport_after_enter_at_bottom() { /* 视口 600 高；光标移到最后一行末尾按 Enter → caret_rect().y1 <= 560 */ }
#[test] fn blink_toggles_every_500ms_and_needs_frame_reports_at() { /* set_clock_override(Some(0))；needs_frame() 是 At(≤500ms)；Some(499) tick 不翻；Some(500) tick 翻转且返回 true */ }
#[test] fn reload_clears_history_and_marks_clean() { /* 编辑后 reload("x") → source()=="x"，can_undo()==false，is_dirty()==false，cursor()==0 */ }
#[test] fn focus_lost_commits_preedit_and_hides_caret() { /* preedit 中 handle_event(FocusLost) → 文本已提交，caret_rect 仍 Some 但 Chrome.caret 为 None（经 render 后 scene 中无 caret 填充——用 RecordingTarget 记录的 Scene 统计 caret 色矩形） */ }
```
- [ ] **Step 2: `cargo test -p rmark-component`** — Expected: FAIL
- [ ] **Step 3: 实现 `editing.rs` + `input.rs` 分支 + `event.rs` / `callbacks.rs` / `markdown_component.rs` 改动（`focused: bool` 字段；`Source::with_revision` 若不存在则在 doc 里加）**
- [ ] **Step 4: `cargo test -p rmark-component -p rmark-doc && cargo test -p rmark-component --no-default-features`** — Expected: PASS（后者：编辑测试被 cfg 掉，`set_editable` 仍返回 false）
- [ ] **Step 5: `cargo clippy --no-deps -p rmark-component -p rmark-editor && cargo xtask ratchet`** — Expected: PASS
- [ ] **Step 6: Commit** — `feat(component): editing pipeline—apply/undo/redo, caret, IME, paste, blink'

### Task 3: 排版 `shape_preedit` 与渲染插入符 / 预编辑

**Files:**
- Modify: `crates/layout/src/{lib.rs, fonts.rs}`（`LayoutEngine::shape_preedit`）、`crates/renderer/src/{types.rs, scene.rs}`、`crates/renderer/tests/scene.rs`

**Interfaces:**
- Produces:
```rust
// rmark-layout
impl LayoutEngine { pub fn shape_preedit(&mut self, text: &str, theme: &Theme) -> Option<rmark_layout::PlacedLine>; }  // 空文本 → None；body 样式；rect 以 (0,0) 为原点；行高按 body 倍数
// rmark-renderer
#[derive(Debug, Clone, PartialEq)]
pub struct PreeditChrome { pub at: Rect, pub line: rmark_layout::PlacedLine }   // at = 插入符矩形（x0 即插入点）
pub struct Chrome { pub selection: .., pub hover_link: .., pub scrollbar: .., pub focus: bool, pub caret: Option<Rect>, pub preedit: Option<PreeditChrome> }   // 仍 derive Default
```
- 绘制：选区矩形之后、正文之前，若 `preedit` 为 Some：把 `line` 平移到 `(at.x0 - line.rect.x0, at.y0 - line.rect.y0)` 后按正文同一字形路径画出来，并在基线下 2 px 画一条与行等宽的下划线（文本色）；正文之后、滚动条之前，若 `caret` 为 Some：画 2 px 宽、`at.y0..at.y1` 高的矩形（文本色）。

- [ ] **Step 1: 写失败测试（追加到 `tests/scene.rs`）**
```rust
#[test] fn caret_is_a_two_px_text_colored_rect() { /* Chrome{caret: Some(rect 10×20)} → 恰多一个 Fill：x0..x0+2、y0..y1、文本色 */ }
#[test] fn preedit_draws_glyphs_and_underline_at_caret() { /* preedit "ni"（golden 字体）→ Scene 中多出 ≥1 个 GlyphRun 且 x 起点 == at.x0；恰多一条宽 == 行宽、高 1 的 Fill 在 baseline+2 */ }
#[test] fn no_caret_no_preedit_adds_nothing() { /* 都为 None → 与 Plan A 的 scene 基线完全相同（scene 数量不变） */ }
```
- [ ] **Step 2: `cargo test -p rmark-renderer`** — Expected: FAIL
- [ ] **Step 3: 实现**
- [ ] **Step 4: `cargo test -p rmark-layout -p rmark-renderer && cargo xtask layers`** — Expected: PASS
- [ ] **Step 5: Commit** — `feat(renderer): caret and preedit chrome; layout::shape_preedit`

---

### Task 4: web-view 方法面扩展

**Files:**
- Modify: `crates/web-view/Cargo.toml`（`[features] editing = ["rmark-component/editing"]`，default 开）、`src/options.rs` + `options_tests.rs`（`parse_key` 扩展）、`src/wasm_markdown_methods.rs`、`src/wasm_markdown.rs`（`render_frame` 先 `tick_blink`）、`src/wasm_callbacks.rs`（`on_caret_change` 槽 + `rect_json`）、`src/wasm_markdown.rs` 的工厂（`render_frame` 调用点）

**Interfaces:**
- Produces（`#[wasm_bindgen] impl WasmMarkdown`；标注 ✎ 的 `#[cfg(feature = "editing")]`）:
```rust
parse_key(key: &str, ctrl: bool) -> Option<Key>;   // 既有 + "Enter" "Backspace" "Delete" "Tab" "Escape"；key.chars().count()==1 且 !ctrl && !meta && !alt → Some(Key::Char(first))；否则 None
✎ setEditable(editable: bool) -> bool;  ✎ undo() -> bool;  ✎ redo() -> bool;  ✎ canUndo() -> bool;  ✎ canRedo() -> bool;
✎ cursor() -> usize;  ✎ setCursor(pos: usize);  ✎ select(anchor: usize, head: usize);  ✎ reload(text: &str);  ✎ isDirty() -> bool;  ✎ markSaved();
✎ caretRect() -> Result<JsValue, JsValue>;        // rect_json(caret_rect())：CSS px，视口坐标
✎ isComposing() -> bool;                          // preedit 活跃
✎ handleImePreedit(text: &str, cursor_start: Option<u32>, cursor_end: Option<u32>) -> Result<(), JsValue>;  ✎ handleImeCommit(text: &str) -> Result<(), JsValue>;  ✎ handlePaste(text: &str) -> Result<(), JsValue>;
setOnCaretChange(cb: Option<js_sys::Function>);    // payload = rect_json(Option<Rect>)；不受门控
```
- `render_frame`：开头 `#[cfg(feature = "editing")] self.component.tick_blink();`，其余不变（`needs_frame` 的 `At(ms)` 已经映射成返回值）。
- `handle_key_down` 现有实现改用新 `parse_key`（单字符键走 `Key::Char`）。

- [ ] **Step 1: 写失败测试（`options_tests.rs` 追加）**
```rust
#[test] fn parse_key_extended() { assert_eq!(parse_key("Enter", false), Some(Key::Enter)); assert_eq!(parse_key("Backspace", false), Some(Key::Backspace)); assert_eq!(parse_key("x", false), Some(Key::Char('x'))); assert_eq!(parse_key("中", false), Some(Key::Char('中'))); assert_eq!(parse_key("c", true), None); assert_eq!(parse_key("a", true), Some(Key::A)); }
```
（`ctrl+c` → `None`：SDK 在转发前拦截剪贴板快捷键；`ctrl+a` 仍走 `Key::A`。）
- [ ] **Step 2: `cargo test -p rmark-web-view`** — Expected: FAIL
- [ ] **Step 3: 实现方法面与回调槽**
- [ ] **Step 4: `cargo test -p rmark-web-view && cargo check -p rmark-web-view --target wasm32-unknown-unknown && cargo check -p rmark-web-view --no-default-features --target wasm32-unknown-unknown`** — Expected: PASS（两次 check 都过）
- [ ] **Step 5: `cd crates/web-view && wasm-pack build --target web --out-dir sdk/wasm --profile release-wasm && wasm-pack build --target web --out-dir sdk/wasm-view --no-default-features --profile release-wasm`；`grep -c "undo" sdk/wasm/rmark_web_view.d.ts` ≥ 1 且 `grep -c "undo" sdk/wasm-view/rmark_web_view.d.ts` == 0** — Expected: 完整构建有编辑面，`/view` 没有
- [ ] **Step 6: Commit** — `feat(web-view): editing API surface, IME/paste handlers, caret callback; /view stays edit-free`

---

### Task 5: SDK —— 透明输入层、`RmarkEditor`、剪贴板

**Files:**
- Create: `crates/web-view/sdk/src/ime.ts`、`__tests__/{ime,editing}.test.ts`
- Modify: `src/{core.ts, options.ts, wasmTypes.ts}`、`types.ts`、`index.ts`（完整入口导出 `RmarkEditor`）、`index.view.ts`（不导出）、`README.md`

**Interfaces:**
- Consumes: Task 4 的方法面；rword `crates/web-view/sdk/ime.ts`（移植来源）。
- Produces:
```ts
// ime.ts（移植 rword，命名改 rmark）
export function createImeLayer(doc: Document): HTMLTextAreaElement;          // class "rmark-ime-layer"：fixed、1×1、opacity 0、pointer-events none、tabIndex -1、autocomplete/spellcheck off
export interface ImeAdapter { reposition(): void; destroy(): void; readonly composing: boolean; }
export function createTransparentLayerAdapter(layer: HTMLTextAreaElement, mw: WasmMarkdown, signal: AbortSignal, caretRect: () => Rect | null, dpr: () => number): ImeAdapter;
// compositionstart → composing=true, commitSent=false；compositionupdate → mw.handleImePreedit(e.data, null, null)
// compositionend → commitSent ? return : (commitSent=true, e.data ? mw.handleImeCommit(e.data) : mw.handleImePreedit("", null, null), clearLayer())
// beforeinput → composing/isComposing → return；inputType==='insertText' && CJK.test(e.data) → preventDefault + handleImeCommit(e.data) + clearLayer()（搜狗降级原子提交）；其余 preventDefault
// input → 非组合期层内容作为最后防线 handleImeCommit(value) + clearLayer；blur → composing=false
// reposition → layer.style.left/top = canvasRect.left + caretRect().x / dpr()
// types.ts
export interface RmarkOptions { /* 既有 */, editable?: boolean;                      // 默认 false
  onCaretChange?(rect: Rect | null): void; }
export interface RmarkEditorApi {                                                   // 只在完整入口
  setEditable(on: boolean): boolean; undo(): boolean; redo(): boolean; canUndo(): boolean; canRedo(): boolean;
  cursor(): number; setCursor(pos: number): void; select(anchor: number, head: number): void;
  reload(text: string): Promise<void>; isDirty(): boolean; markSaved(): void; isComposing(): boolean;
  copy(): Promise<boolean>; cut(): Promise<boolean>; paste(): Promise<void>; focus(): void;
}
export declare class RmarkEditor extends Rmark implements RmarkEditorApi {}
export function initEditor(container: HTMLElement, opts?: RmarkOptions): Promise<RmarkEditor>;   // = Rmark.init 的可编辑重载
```
- `core.ts` 变更：`Rmark.init(el, { editable: true })` 返回 `RmarkEditor`（重载签名）；`editable` 时：canvas 不再持有 `keydown` / `copy`；创建 IME 层（`container` 内 `position: fixed`，rword 做法）；`pointerdown` → `layer.focus({preventScroll:true})` 而非 canvas；`keydown` 挂在层上：`isComposing` → return；`Ctrl/Cmd+C/X/V` 拦截（`copy()/cut()/paste()`），其余**一律** `preventDefault` 后 `handleKeyDown(e.key, shift, ctrl||meta, alt, meta)`；`cut` 事件 = `copy()` + `handleKeyDown("Backspace", …)`；`paste` 事件 = `clipboardData.getData('text/plain')` → `preventDefault` + `handlePaste`；每次 `render_frame` 后 `imeAdapter.reposition()`；`setOnCaretChange` → `deferCb(o.onCaretChange)`。`/view` 入口：`editable: true` → `init` 抛 `Error('this @office-rs/rmark/view build has no editing; use the full entry')`。
- `copy()`：`navigator.clipboard.writeText(selectedText())`（选区为空 → false）；`cut()`：先 `copy()` 再 `handleKeyDown("Backspace")`；`paste()`：`navigator.clipboard.readText()` → `handlePaste`；`focus()`：`layer.focus()`。
- `README.md`：新增 "Editing (full entry)" 一节：`initEditor` / `editable: true`、IME 支持说明、`/view` 不含编辑。

- [ ] **Step 1: 写失败测试**
`__tests__/ime.test.ts`（jsdom + 最小 `mw` mock 记录调用）：
```ts
it('composition: update → preedit, end → exactly one commit, then layer cleared', () => { /* dispatch compositionstart/update("n")/update("ni")/end("你") → handleImePreedit ×2, handleImeCommit("你") ×1 */ });
it('beforeinput insertText with CJK outside composition commits once and is cancelled', () => { /* 搜狗路径 */ });
it('every other beforeinput is cancelled and never reaches wasm', () => { /* insertLineBreak 等 → preventDefault，无调用 */ });
it('reposition places the layer at caret / dpr', () => { /* caretRect {x:10,y:20} dpr 2 → style.left = rect.left + 5px */ });
```
`__tests__/editing.test.ts`：
```ts
it('editable init routes every key to wasm with preventDefault; read-only forwards only the Plan B subset', () => { /* 两个 keydown 桩 */ });
it('ctrl+c/x/v are intercepted and never forwarded as KeyDown', () => { /* copy/cut/paste 调用一次，handleKeyDown 未收到 "c" */ });
it('cut event = copy + Backspace; paste event forwards text/plain', () => { /* */ });
it('view entry throws on editable: true', async () => { /* import('./../index.view') 以 editable 调用 → rejects */ });
```
- [ ] **Step 2: `cd crates/web-view/sdk && npx vitest run`** — Expected: FAIL
- [ ] **Step 3: 实现 `ime.ts` + `core.ts` / `options.ts` / `types.ts` / 入口改动**
- [ ] **Step 4: `npx vitest run && npx tsc --noEmit && npm run build`** — Expected: PASS（`dist/index.d.ts` 含 `RmarkEditor`，`dist/index.view.d.ts` 不含）
- [ ] **Step 5: Commit** — `feat(sdk): transparent IME layer, RmarkEditor, clipboard cut/paste; /view stays read-only`

---

### Task 6: xilem 线编辑

**Files:**
- Modify: `crates/xilem-view/Cargo.toml`（`editing = ["rmark-component/editing"]`，默认开）、`src/{masonry_events.rs, masonry_events_tests.rs, commands.rs, markdown_widget.rs, markdown_view.rs, lib.rs}`、`tests/widget_harness.rs`

**Interfaces:**
- Produces:
```rust
// masonry_events.rs
pub fn named_key(key: &NamedKey) -> Option<Key>;        // 既有 + Enter, Backspace, Delete, Tab, Escape
pub fn key_down_events(key: &MasonryKey, modifiers: &Modifiers) -> Vec<ViewEvent>;   // Character(s) → 首字符 Key::Char（带 ctrl/meta 时仍产出，组件按修饰键忽略；Ctrl+C/X/V 在此之前已被 widget 拦截）
// commands.rs
pub enum MarkdownCommand { Component(..), Copy, Cut, Undo, Redo, SetEditable(bool) }
#[derive(Debug, Clone, PartialEq)] pub enum MarkdownWidgetAction { /* 既有 */, CaretChanged(Option<Rect>) }
// markdown_widget.rs
impl Widget for MarkdownWidget {
    fn accepts_text_input(&self) -> bool { self.component.is_editable() }        // 可编辑才启动 IME 会话
    // on_text_event：TextEvent::Ime(Preedit(text, cursor)) → ImePreedit；Ime::Commit(text) → ImeCommit；Ime::Disabled → FocusLost（rword：取消组合）；都 set_handled
    //   Ctrl+C 既有；Ctrl+X → copy_selection 后转发 KeyDown{Backspace}；TextEvent::ClipboardPaste(text) → ViewEvent::Paste{text}
    // after_touch：editable && 有效聚焦 → ctx.set_ime_area(Rect::from(caret_rect()))，否则 ctx.clear_ime_area()
    // on_anim_frame：is_editable() && 有效聚焦 → component.tick_blink() 为 true 时 request_paint_only；needs_frame() != None → request_anim_frame
}
impl MarkdownWidget { pub fn cut_selection(this: &mut WidgetMut<'_, Self>) -> bool; }   // copy + 转发 Backspace
// markdown_view.rs
pub fn on_caret_change(self, f: impl Fn(&mut State, Option<Rect>) + Send + Sync + 'static) -> Self;
```
- `MarkdownWidgetAction::CaretChanged` 由组件 `on_caret_change` 入队，经 `message` 到宿主。

- [ ] **Step 1: 写失败测试**
`masonry_events_tests.rs` 追加：`named_keys_extended`（Enter/Backspace/Delete/Tab/Escape）、`character_key_maps_to_char`（"a" → `Key::Char('a')`；"中" → `Key::Char('中')`）。
`tests/widget_harness.rs` 追加（先经 `MarkdownCommand::SetEditable(true)` 命令）：
```rust
#[test] fn typing_inserts_text_and_signals_change() { /* keyboard_type_chars("hi") → probe source()=="hi"；pop_action 含 Changed(1)、Changed(2)、CaretChanged(Some) */ }
#[test] fn ime_preedit_does_not_commit_then_commit_does() { /* Ime::Preedit("ni") → source 不变；Ime::Commit("你") → "你"；再 Preedit 期间 keyboard_type_chars("x") → 不插入 */ }
#[test] fn ctrl_z_undoes_and_ctrl_y_redoes() { /* 打 "ab" 后 ctrl+z → ""；ctrl+y → "ab" */ }
#[test] fn ctrl_x_cuts_via_masonry_clipboard_and_paste_restores() { /* 选区 "ab"；Ctrl+X → clipboard_contents()=="ab" 且 source==""；process_text_event(ClipboardPaste("ab")) → source=="ab" */ }
#[test] fn ime_area_follows_caret_when_editable() { /* 可编辑时 harness.ime_rect() 与 probe caret_rect 一致（±1）；SetEditable(false) 后 !has_ime_session() */ }
```
- [ ] **Step 2: `cargo test -p rmark-xilem-view`** — Expected: FAIL
- [ ] **Step 3: 实现**
- [ ] **Step 4: `cargo test -p rmark-xilem-view && cargo test -p rmark-xilem-view --no-default-features && cargo xtask layers`** — Expected: PASS（feature 关：可编辑测试 cfg 掉，其余照常）
- [ ] **Step 5: Commit** — `feat(xilem-view): text input, IME session, cut/paste, undo/redo commands, caret action'

---

### Task 7: gpui 线编辑

**Files:**
- Modify: `crates/gpui-view/Cargo.toml`（`editing = ["rmark-component/editing"]`，默认开）、`src/{events.rs, events_surface.rs, view.rs, handle.rs, lib.rs}`
- Create: `src/ime.rs`（移植 rword）、`tests/{ime_bridge.rs, view_editing.rs}`

**Interfaces:**
- Produces:
```rust
// ime.rs（移植 rword crates/gpui-view/src/ime.rs，类型改 rmark）
pub enum UnmarkOutcome { CommitMarked, Idle }
#[derive(Default)] pub struct ImeBridge { preedit: String }
impl ImeBridge { new, is_composing, replace_and_mark(range, text) -> Vec<ViewEvent>, replace_text(range, text) -> Vec<ViewEvent>, unmark() -> UnmarkOutcome, cancel() -> Vec<ViewEvent>, text_length_utf16, text_for_range, marked_range, caret_utf16 }
impl gpui::EntityInputHandler for MarkdownGpuiView { /* 照 rword；bounds_for_range 用 component.caret_rect() + element_bounds.origin；unmark → component 的 preedit 以 ImeCommit{"当前 preedit"} 提交 */ }
// events.rs
pub fn map_key(key: &str) -> Option<Key>;      // 既有 + "enter"|"return" "backspace" "delete"|"del" "tab" "escape"|"esc"
pub fn key_down(event: &KeyDownEvent) -> Option<ViewEvent>;   // is_held → None；裸可打印字符（无修饰的 Char）→ None（input-handler 通道拥有，rword C1）；其余既有规则
// view.rs
impl MarkdownGpuiView { pub fn set_editable(&mut self, on: bool, cx) -> bool; pub fn undo(&mut self, cx) -> bool; pub fn redo(&mut self, cx) -> bool; pub fn cut_selection(&mut self, cx) -> bool; pub fn paste_from_clipboard(&mut self, cx) -> bool /* cx.read_from_clipboard().text() → ViewEvent::Paste */ }
// Render：on_key_down 增加 ctrl+x / ctrl+v 拦截；paint：window.handle_input(&focus, ElementInputHandler::new(bounds, entity), cx)；focused && is_editable() → component.tick_blink() 为 true 时无需额外 notify（本帧已画）
#[derive(Debug, Clone, PartialEq)] pub enum MarkdownGpuiEvent { /* 既有 */, CaretChanged(Option<Rect>) }
// handle.rs
impl GpuiMarkdownHandle { pub fn set_editable(&self, on: bool, cx) -> bool; pub fn undo(&self, cx) -> bool; pub fn redo(&self, cx) -> bool; pub fn cursor(&self, cx) -> usize; pub fn set_cursor(&self, pos, cx); pub fn is_dirty(&self, cx) -> bool; pub fn mark_saved(&self, cx); pub fn copy/cut/paste(&self, cx) -> bool; }
```
- 所有 ✎ 方法 `#[cfg(feature = "editing")]`；`ImeBridge` 本身不受门控（纯逻辑，可测），`EntityInputHandler` 实现受门控。

- [ ] **Step 1: 写失败测试**
`tests/ime_bridge.rs`（移植 rword 的 8 个用例：mark → preedit、commit 先同步 preedit、普通字符单 commit、unmark 提交、空文本取消、UTF-16 切片）。
`tests/event_mapping.rs` 追加：`bare_printable_keys_are_dropped`（"b" 无修饰 → None）、`enter_backspace_tab_map`。
`tests/view_editing.rs`（`#[gpui::test]`，照 rword `tests/view_input.rs` 搭窗口与焦点；先 `view.set_editable(true, cx)`）：
```rust
#[test] fn plain_chars_insert_exactly_once() { /* simulate_keystrokes("b") → view.component.source().text() == "b"（不是 "bb"） */ }
#[test] fn ctrl_a_then_ctrl_x_cuts_and_ctrl_z_restores() { /* 打 "ab" → ctrl-a → ctrl-x：cx.read_from_clipboard().text()=="ab"，source==""；ctrl-z → "ab" */ }
#[test] fn ctrl_v_pastes_clipboard_text() { /* write_to_clipboard("x") → ctrl-v → source 含 "x" */ }
#[test] fn set_editable_switches_to_source_mode() { /* set_editable(true) 后 component.mode() == Mode::Source；false 后可编辑方法仍可调但 set_editable 返回 true 且键盘不插入 */ }
```
- [ ] **Step 2: `cargo test -p rmark-gpui-view`** — Expected: FAIL
- [ ] **Step 3: 实现五文件 + `ime.rs`**
- [ ] **Step 4: `cargo test -p rmark-gpui-view && cargo test -p rmark-gpui-view --no-default-features && cargo xtask layers`** — Expected: PASS
- [ ] **Step 5: Commit** — `feat(gpui-view): ImeBridge + input handler, editing verbs, cut/paste, caret event'

---

### Task 8: 三个宿主接入编辑

**Files:**
- Modify: `crates/web-app/src/{App.vue, composables/useRmark.ts, components/TopBar.vue, components/StatusBar.vue}`、`crates/xilem-app/src/{main.rs, toolbar.rs, status_bar.rs}`、`crates/gpui-app/src/{shell.rs}`、三个宿主的 `README.md`

**Interfaces:**
- web-app：`useRmark.init` 以 `editable: true` 初始化（完整入口）；工具条"编辑 / 只读"切换 → `instance.setEditable(on)`；状态栏 dirty 圆点（`revision` vs `markSaved` 时机：Ctrl+S → `markSaved()`，Plan F 前不落盘）；`onCaretChange` 驱动状态栏"行:列"（行 = 源码 `line_of(cursor)`，列 = 字符数，SDK 不暴露则宿主用 `rectOf` 近似——改为暴露：`RmarkEditor.cursor()` 已有，宿主自己数行）；文档标题加 `•` 表示 dirty。
- xilem-app：工具条"编辑"切换 → `push(app, |c| { c.set_editable(on); })`；状态栏 dirty（`on_change` 后 probe `is_dirty`）；Ctrl+S → `mark_saved`。
- gpui-app：工具条按钮 → `handle.set_editable(on, cx)`；状态栏同上。

- [ ] **Step 1: 三宿主改动**
- [ ] **Step 2: 手工验收（Windows，三线各一遍）**：打开 `.md` → 切到编辑 → 在中间输入英文 / 中文（MS 拼音与搜狗各一遍：组合文字内联显示、提交一次、Esc 取消、切窗口失焦提交）→ Backspace / Delete / Enter（CRLF 文件按 Enter 不混行尾）/ Tab（空格缩进与 Tab 缩进文件各试）→ 拖选 + Ctrl+C/X/V（与记事本互通）→ Ctrl+Z/Y → 滚动跟随插入符 → 切回只读后键盘不插入。Web 线另测：DevTools DPR=2 下 IME 候选窗跟随插入符。任一不过即修。
- [ ] **Step 3: `npm run type-check && npm test`（web-app）、`cargo check -p rmark-xilem-app -p rmark-gpui-app && cargo xtask layers`** — Expected: PASS
- [ ] **Step 4: Commit** — `feat(hosts): editing toggle, dirty indicator, mark-saved in the three reference hosts`

---

### Task 9: 击键 bench、文档、CI 收口

**Files:**
- Modify: `docs/design/perf-baseline.md`、`.github/workflows/rust.yml`（cross-check 加 `cargo check -p rmark-web-view --no-default-features --target wasm32-unknown-unknown`）、`README.md`、`AGENTS.md`、`crates/component/README.md`
- Create: `docs/design/04-editing-kernel.md`、`crates/editor/README.md`

- [ ] **Step 1: `cargo bench -p rmark-component`（`keystroke.rs`：1 MB 源码模式文档中部的单字符插入 → 编辑 + 解析 + 视口重排的中位数）**；结果写进 `perf-baseline.md`，对照 spec §6.2 "击键到上屏 ≤ 16 ms（1 MB）"；**不达标如实写**，并记录热点的猜测（解析 vs 行索引重建 vs 排版）
- [ ] **Step 2: `docs/design/04-editing-kernel.md`（中文，≤120 行）**：源码即真相下的编辑管线、`TextEdit`/`History` 合并规则、插入符 / 预编辑 / 闪烁、三线 IME 策略对照表、`editing` feature 贯通、与 rword 编辑内核（Step/Transaction、树模型）的差异
- [ ] **Step 3: README（根：编辑快速开始——`initEditor` / `markdown(cmd).on_caret_change(..)` / `MarkdownGpuiView::set_editable`；状态"Phase 2 Plan D 落地：源码模式可编辑"）、`crates/editor/README.md`、`crates/component/README.md`（编辑 API）、`AGENTS.md`（Commands 加 `cargo test -p rmark-editor`、`cargo test -p rmark-component --no-default-features`；Task Routing 加 `docs/design/04`；Gotchas 加"三线输入改动必须双线编译 + 测试"）**
- [ ] **Step 4: CI：cross-check 加 `/view` 的 `--no-default-features` check**
- [ ] **Step 5: 全量验证**：`cargo test -j 2 --workspace --exclude rmark-web-view --exclude rmark-wasm-digest --exclude rmark-gpui-view --exclude rmark-gpui-app && cargo test -p rmark-gpui-view -p rmark-gpui-app && cargo xtask layers && cargo xtask ratchet && cargo clippy --no-deps -p rmark-editor -p rmark-component -p rmark-xilem-view -p rmark-gpui-view && cd crates/web-view/sdk && npm run build && npx vitest run && cd ../../web-app && npm run type-check && npm test` — Expected: 全绿
- [ ] **Step 6: Commit** — `docs: editing kernel article, READMEs, perf baseline, CI view-build check`

---

## 自检记录

**Spec 覆盖**：§5.12 的"唯一编辑单元 TextEdit" → Task 1/2；"undo = 反向 TextEdit + 合并" → Task 1；"光标 / 选区 = 源码偏移" → Task 1 motion + Task 2；"IME 组合区" → Task 2/5/6/7；"文件策略在宿主"（本 plan 只到 `is_dirty`/`mark_saved`/`reload`）→ Task 2/8；§5.14 `editing` feature 与 `/view` → Task 2/4/5 + CI；§6.2 击键目标 → Task 9 bench；附录 E-1…E-11 → 依次落在 Task 1（E-1）、Task 2（E-2/E-4/E-6/E-10/E-11）、Task 3（E-5）、Task 5/6/7（E-7）、Task 5/6/7（E-8）、Task 2/4/5/6/7/9（E-9）。"结构化变换 / LivePreview / WYSIWYG"（Plan E）与 `rmark-file` / 格式化 / 外部修改（Plan F）明确不在本 plan。

**类型一致性**：`Key` 新变体在 Task 2 定义，Task 4/5/6/7 的翻译表同名（`Char(char)`、`Enter`、`Backspace`、`Delete`、`Tab`、`Escape`）；`ViewEvent::{ImePreedit, ImeCommit, Paste}` 三处（组件、xilem、gpui、SDK 经 wasm 方法 `handleImePreedit/handleImeCommit/handlePaste`）形状一致；`Rect` 回调 `on_caret_change` 在组件（`Option<Rect>`）、xilem（`CaretChanged(Option<Rect>)`）、gpui（`CaretChanged(Option<Rect>)`）、SDK（`onCaretChange(rect | null)`）一致；`GroupKind` 五种在 Task 1 定义、Task 2 使用。

**Review Focus 落点**：CJK 不双插 → Task 2 `ime_preedit_then_commit_inserts_once` / `direct_ime_commit_without_preedit_inserts_once`、Task 5 ime 测试、Task 6 `ime_preedit_does_not_commit_then_commit_does`、Task 7 `plain_chars_insert_exactly_once`；CRLF → Task 2 `enter_uses_dominant_line_ending_and_paste_normalizes`；撤销跨组合 → Task 1 history 四测 + Task 2 `undo_during_composition_cancels_preedit`；字符边界 → Task 1 `char_motion_is_char_not_byte` + `non_boundary_and_out_of_range_are_errors`；插入符在边缘 → Task 2 `caret_stays_in_viewport_after_enter_at_bottom` / `up_down_move_by_visual_line`。

**留给实现者的**：`History` 内部数据结构（`Group` 的 redo 反向如何存）；视觉行上下移动在行末 / 空行处的 x 记忆（一期取 `rect_of(cursor).x0`，无 sticky x）；`shape_preedit` 对超长组合串的截断（不换行、直接裁剪）；搜狗 CJK 判定正则（移植 rword `ime.ts` 的 `CJK`）；Tab 在列表行内的缩进策略（一期只跟随行首风格）。