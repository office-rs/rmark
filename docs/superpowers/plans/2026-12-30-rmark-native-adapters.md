# rmark 原生适配线（Plan C）实施计划

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 两条原生适配线——`rmark-xilem-view`（masonry `MarkdownWidget` + xilem `markdown()` 视图）与 `rmark-gpui-view`（`MarkdownGpuiView` Entity/Element，Scene-IR 原语重放）——各配一个参考宿主（`rmark-xilem-app`、`rmark-gpui-app`），以及 CI 的 `adapter-lines` job。完成即闭合 spec §8 的 Phase 1 全部范围。

**Architecture:** 照抄 rword 两条线的形状，去掉 rword 专有部分（IME 会话、富剪贴板端口、zoom、打印、docx）。xilem 线零渲染胶水：masonry `Painter::replay(&Scene)` 直接重放，`PainterTarget` 适配 `RenderTarget`。gpui 线自写 `PaintSink` 两半（录制半可无窗口单测）。两条线都由 `needs_frame()` 按需驱动帧循环（附录 D-1），而不是 rword 的"聚焦即 rAF"。命令队列只在 xilem 线；gpui 线宿主直接 `entity.update`。图片经宿主 `ImageLoader` → 共享收件箱 → `render()` 后排水（附录 D-6）。

**Tech Stack:** Rust 1.98.1；xilem / masonry_testing（git rev `271a27a6d4a9`，与 rword 同 pin）；gpui-pre / gpui-pre-platform `=0.3.10`、gpui-kit / gpui-kit-assets `=0.8.1`（lockstep）；imaging 0.0.1、ttf-parser 0.25、image 0.25、smallvec 1；rfd 0.15、wgpu 28、pollster 0.4（xilem-app 预检与文件对话框）。

**Spec:** `docs/superpowers/specs/2026-12-29-rmark-architecture-design.md`（r3 + 附录 B/C/**D**）。实现 §5.13 的原生线、§5.14 的运行时 `editable`（本线 `set_editable(true)` 仍返回 false）。

**前置：** Plan A（内核）与 Plan B（web 线）已落地并合并。对接的真实公开面：`rmark_component::{MarkdownComponent, MarkdownConfig, Progressive, ViewEvent, Key, Modifiers, MouseButton, LinkTarget, Hit, OutlineItem, ImageLoader, ImageState, PointerCursor, RenderTarget, FrameNeed, Mode}`；`RenderTarget::draw_scene(&mut self, &imaging::record::Scene) -> bool`；`MarkdownComponent::{render, needs_frame, handle_event, set_viewport_size, load_source, selection, selected_text, outline, scroll_to_anchor, provide_image, set_image_loader, set_theme, set_mode, register_font_data, on_*}`。

**参照仓库：** `D:/code/rword`——xilem 线 `crates/xilem-view/src/{masonry_events.rs, word_widget.rs, word_view.rs}` + `tests/word_widget_harness.rs`，宿主 `crates/xilem-app/src/{main.rs, preflight.rs, status_bar.rs}`；gpui 线 `crates/gpui-view/src/{gpui_sink.rs, font_cache.rs, events.rs, events_surface.rs, view.rs}` + `tests/{gpui_sink.rs, event_mapping.rs, scale_factor.rs}`，宿主 `crates/gpui-app/src/{main.rs, shell.rs}`；CI `.github/workflows/rust.yml` 的 `adapter-lines` job。只读参照。

## Global Constraints

- Plan A/B 的全局约束继续有效。目录短、包名带前缀：`crates/xilem-view` → `rmark-xilem-view`，`crates/xilem-app` → `rmark-xilem-app`，`crates/gpui-view` → `rmark-gpui-view`，`crates/gpui-app` → `rmark-gpui-app`。xtask 分层表已列（7 / 8 层）。
- 新增 workspace 依赖：`xilem = { git = "https://github.com/linebender/xilem", rev = "271a27a6d4a930f7878d404f9014e3c50a3a9b88" }`、`masonry_testing`（同 rev，dev）、`gpui-pre = "=0.3.10"`、`gpui-pre-platform = "=0.3.10"`、`gpui-kit = "=0.8.1"`、`gpui-kit-assets = "=0.8.1"`、`ttf-parser = "0.25"`、`smallvec = "1"`、`rfd = "0.15"`、`pollster = "0.4"`、`dpi = "0.1"`（dev）；wgpu 28、imaging、vello 已在。masonry / vello / imaging 类型一律经 `xilem::masonry::{core, imaging, kurbo, ...}` 重导出使用，adapter 不直接依赖 masonry / vello。
- `FORBIDDEN_DEPS` 追加：`("rmark-xilem-view", "pulldown-cmark")`、`("rmark-xilem-view", "vello")`、`("rmark-xilem-view", "parley")`、`("rmark-gpui-view", "vello")`、`("rmark-gpui-view", "parley")`、`("rmark-gpui-view", "pulldown-cmark")`、`("rmark-xilem-app", "rmark-layout")`、`("rmark-gpui-app", "rmark-layout")`（宿主不得越过 adapter 触碰排版层）。
- 坐标全部逻辑 px；内核 `scale_factor` 恒 1.0（附录 D-4）。滚轮 `PixelDelta` 除以 `ctx.scale_factor()`；gpui `ScrollDelta::Pixels` 原样、`Lines` 按 `SCROLL_LINE_PX = 20 / GPUI_LINES_PER_NOTCH = 3` 校准并取反。
- 只读面：`accepts_focus = true`、`accepts_text_input = false`；无 IME；Ctrl+C（masonry）/ ctrl+c（gpui）在 adapter 拦截，写纯文本到平台剪贴板后 `set_handled` / `return`。
- 帧循环按需：每个触碰点（事件、焦点、命令）结束 → `request_paint_only` / `cx.notify`；`render()` 之后若 `needs_frame() != FrameNeed::None` → 请求下一帧。
- 测试：纯函数放 `src/*_tests.rs`；masonry 行为用 `masonry_testing::TestHarness`（`tests/*.rs`）；gpui 行为用 `#[gpui::test]` + `TestAppContext`/`VisualTestContext`（dev-dep `gpui-pre` feature `test-support`）。无窗口的渲染逻辑（`GpuiSink` 录制半）必须原生单测。
- 本机：`cargo test -j 2`、`cargo clippy --no-deps`；gpui 两 crate 只在 Windows 构建（CI Linux 排除）。

## Review Focus

1. **零尺寸布局**（父容器给 0×0，或侧栏折叠瞬间）——`layout` 不得把 0 传给 `set_viewport_size`（钳到 ≥1 或跳过），`render()` 不 panic（Task 3、Task 7）。
2. **拖选越出 widget 边界**——masonry `capture_pointer` / gpui `on_mouse_up_out` 让松开事件仍到达；组件的拖选状态不会滞留（Task 3、Task 7）。
3. **渐进布局 + 窗口失焦**——`Progressive::Idle` 的尾部在失焦时仍应完成（按需循环不依赖焦点），且完成后停止请求帧（Task 3）。
4. **高 DPI 滚轮**（`scale_factor` 2.0 下的 `PixelDelta`）——换算后滚动距离与 1.0 下一致（Task 2、Task 6）。
5. **链接点击在原生线**——`Url` 由宿主打开（`on_link_click` → xilem 动作 / gpui 事件），`Anchor` 由组件滚动；宿主不在回调里做重活（Task 4、Task 7）。

---

### Task 1: 骨架——workspace 依赖、分层规则、CI

**Files:**
- Modify: `Cargo.toml`（members 加 `crates/xilem-view`、`crates/xilem-app`、`crates/gpui-view`、`crates/gpui-app`；`[workspace.dependencies]` 加 Global Constraints 的钉死项）、`xtask/src/layers.rs`（`FORBIDDEN_DEPS` 追加）、`.github/workflows/rust.yml`
- Create: 四个 crate 的 `Cargo.toml` + 一行 `src/lib.rs`（app 为 `src/main.rs` 空 `fn main() {}`）

**Interfaces:**
- `rust.yml`：native sweep 的 `cargo build/test --workspace` 加 `--exclude rmark-gpui-view --exclude rmark-gpui-app`（xilem 两 crate 留在 sweep）；新 job `adapter-lines`（`runs-on: windows-latest`）：`cargo check -p rmark-xilem-view -p rmark-gpui-view -p rmark-xilem-app -p rmark-gpui-app --verbose` 与 `cargo test -p rmark-xilem-view -p rmark-gpui-view --verbose`；注释说明维护契约（任何触及 `ViewEvent` 语义的内核改动必须双线编译 + 测试）。

- [ ] **Step 1: 写四个 crate 骨架与 workspace 改动**
- [ ] **Step 2: `cargo xtask layers`** — Expected: `layers: ok (… members, 0 known violations)`（四 crate 分别在 7 / 8 层）
- [ ] **Step 3: 改 `rust.yml`；`cargo build -j 2 --workspace --exclude rmark-gpui-view --exclude rmark-gpui-app`** — Expected: 通过（此时 gpui 两 crate 在 Windows 本机也应 `cargo check` 通过：`cargo check -p rmark-gpui-view -p rmark-gpui-app`）
- [ ] **Step 4: Commit** — `chore: native adapter crates skeleton, pins, layer rules, adapter-lines CI`

---

### Task 2: `rmark-xilem-view` —— 事件翻译、命令队列、动作枚举

**Files:**
- Create: `crates/xilem-view/Cargo.toml`（deps: rmark-component、xilem；dev-deps: masonry_testing、dpi）、`src/{lib.rs, masonry_events.rs, commands.rs}`、`src/{masonry_events_tests,commands_tests}.rs`
- Modify: `crates/component/src/images.rs`（`ImageInbox` / `InboxImageLoader` 放在 **component**——两条原生线共用，不能互相依赖；`lib.rs` 重导出）、`crates/component/src/images_tests.rs`

**Interfaces:**
- Consumes: `rmark_component::{ViewEvent, Key, Modifiers, MouseButton, LinkTarget, OutlineItem, ImageState, PointerCursor}`。
- Produces:
```rust
// masonry_events.rs（纯函数，无 Widget 依赖）
pub const SCROLL_LINE_PX: f32 = 20.0;
pub fn rmark_modifiers(m: &xilem::masonry::core::Modifiers) -> Modifiers;          // shift/ctrl/alt/meta 直映射
pub fn named_key(key: &xilem::masonry::core::keyboard::NamedKey) -> Option<Key>;   // ArrowLeft/Right/Up/Down, Home, End, PageUp, PageDown；其余 None（rmark 的 Key 只有这些 + A）
pub fn key_down_events(key: &MasonryKey, modifiers: &Modifiers) -> Vec<ViewEvent>; // Named → named_key；Character("a"/"A") 且 ctrl||meta → Key::A；其它字符 → 空（只读，无文本输入）
pub fn mouse_button(button: Option<&PointerButton>) -> Option<MouseButton>;       // Primary→Left, Secondary→Right, Auxiliary→Middle
pub fn scroll_deltas(delta: &ScrollDelta, scale_factor: f64, page_px: f32) -> (f32, f32);  // LineDelta ×20 取反 y；PageDelta ×page_px 取反 y；PixelDelta / scale_factor 取反 y
pub fn cursor_icon(c: PointerCursor) -> CursorIcon;                               // Text→Text, Pointer→Pointer, Default→Default（rmark 只有这三种）
// commands.rs
#[derive(Clone)] pub enum MarkdownCommand { Component(Arc<dyn Fn(&mut MarkdownComponent) + Send + Sync>), Copy }
impl MarkdownCommand { pub fn component(f: impl Fn(&mut MarkdownComponent) + Send + Sync + 'static) -> Self; }
pub type MarkdownCommandQueue = Arc<Mutex<Vec<MarkdownCommand>>>;
pub fn command_queue() -> MarkdownCommandQueue;
#[derive(Debug, Clone, PartialEq)]
pub enum MarkdownWidgetAction {
    Changed(u64),                                  // revision
    OutlineChanged(Vec<OutlineItem>),
    SelectionChanged(Option<Range<usize>>),
    LinkClick(LinkTarget),
    ImageStateChanged { url: String, state: ImageState },
    LayoutComplete,
    PointerCursorChanged(PointerCursor),           // widget 内部消费，不提交
}
// rmark_component::images（Task 2 顺带加入；xilem-view / gpui-view 都重导出）
pub type ImageInbox = Arc<Mutex<Vec<(String, Result<Vec<u8>, String>)>>>;   // 附录 D-6
#[derive(Clone, Default)] pub struct InboxImageLoader { pub base: Arc<Mutex<Option<PathBuf>>>, pub inbox: ImageInbox }
impl InboxImageLoader { pub fn new(inbox: ImageInbox) -> Self; pub fn set_base(&self, base: PathBuf); }
impl ImageLoader for InboxImageLoader { fn request(&self, url: &str); }      // 同步读 base.join(url)（无 base 时按 url 原样），推进 inbox；base 经 Arc<Mutex> 可由宿主事后设置
pub fn install_callbacks(component: &mut MarkdownComponent, pending: Arc<Mutex<Vec<MarkdownWidgetAction>>>);  // 7 个 on_* → pending
```
- `lib.rs` 重导出：`markdown`, `markdown_with_config`, `MarkdownView`, `MarkdownWidget`, `MarkdownWidgetAction`, `MarkdownCommand`, `MarkdownCommandQueue`, `command_queue`, `ImageInbox`, `InboxImageLoader`, `pub use masonry_events::*`（view/widget 在 Task 3/4 落地前先不声明）。

- [ ] **Step 1: 写失败测试**
`masonry_events_tests.rs`：
```rust
#[test] fn named_keys_and_ctrl_a() { /* ArrowDown → Key::Down；PageUp → Key::PageUp；Character("a")+CONTROL → Key::A；Character("a") 无修饰 → 空；Character("x")+CONTROL → 空；Named(Enter) → 空 */ }
#[test] fn modifiers_map_all_four_fields() { /* SHIFT|CONTROL|ALT|SUPER 逐位 */ }
#[test] fn scroll_line_page_pixel() { /* LineDelta(0, -2) → (0, 40)；PageDelta(0, -1) 高 600 → (0, 600)；PixelDelta(0, -60) at scale 2.0 → (0, 30) */ }
#[test] fn mouse_buttons_and_cursor_icons() { /* Some(Primary)/Some(Secondary)/Some(Auxiliary)/None；三种 PointerCursor → 对应 CursorIcon */ }
```
`commands_tests.rs`：
```rust
#[test] fn callbacks_queue_actions() { /* 用 golden 字体? 不需要：构造 MarkdownComponent::new_native，install_callbacks，push 一个 load_source 命令，render 到 RecordingTarget 后 pending 含 Changed(1) 与 OutlineChanged；set_selection → SelectionChanged */ }
#[test] fn inbox_loader_reads_relative_to_base() { /* tempdir 写 2×2 png；let l = InboxImageLoader::new(inbox.clone()); l.set_base(tempdir); l.request("a.png") → inbox 含 ("a.png", Ok(bytes))；缺失文件 → Err */ }
```
- [ ] **Step 2: `cargo test -p rmark-xilem-view -p rmark-component`** — Expected: FAIL
- [ ] **Step 3: 实现三个文件 + component 的 `InboxImageLoader`**
- [ ] **Step 4: `cargo test -p rmark-xilem-view -p rmark-component && cargo xtask layers`** — Expected: PASS
- [ ] **Step 5: Commit** — `feat(xilem-view): event translation, command queue, widget actions, image inbox`

### Task 3: `MarkdownWidget` —— masonry Widget

**Files:**
- Create: `crates/xilem-view/src/markdown_widget.rs`、`crates/xilem-view/tests/widget_harness.rs`（harness 用 `MarkdownComponent::new_native` 走系统字体；几何断言一律用 `rect_of` 取相对矩形，不比绝对像素，因此不需要 golden 字体转接）
- Modify: `crates/xilem-view/src/lib.rs`

**Interfaces:**
- Consumes: Task 2 全部；`rmark_component::{RenderTarget, FrameNeed, MarkdownComponent, MarkdownConfig}`；`xilem::masonry::core::{Widget, WidgetMut, EventCtx, UpdateCtx, PaintCtx, LayoutCtx, MeasureCtx, QueryCtx, AccessCtx, RegisterCtx, PropertiesRef, PropertiesMut, PointerEvent, TextEvent, Update, CursorIcon, Modifiers}`, `xilem::masonry::core::keyboard::{Key as MasonryKey, KeyState}`, `xilem::masonry::imaging::Painter`, `xilem::masonry::kurbo::{Axis, Point, Rect, Size}`, `xilem::masonry::layout::{LenReq, Length}`, `xilem::masonry::accesskit::{Node, Role}`。
- Produces:
```rust
/// `RenderTarget` over masonry's own Scene replayer.
pub struct PainterTarget<'a, 'b> { painter: &'a mut Painter<'b> }      // 生命周期参数按 masonry 实际签名调整
impl rmark_component::RenderTarget for PainterTarget<'_, '_> { fn draw_scene(&mut self, scene: &imaging::record::Scene) -> bool { self.painter.replay(scene); true } }

pub struct MarkdownWidget {
    component: MarkdownComponent,
    pending: Arc<Mutex<Vec<MarkdownWidgetAction>>>,
    cursor: PointerCursor,
    widget_focused: bool,          // masonry Update::FocusChanged
    window_focused: bool,          // TextEvent::WindowFocusChange（初始 true）
    component_focused: bool,       // 有效焦点镜像，只在变化时发 FocusGained/Lost
    size: Size,
    image_base: Arc<Mutex<Option<PathBuf>>>,   // 与 InboxImageLoader 共享
    inbox: ImageInbox,
}
impl MarkdownWidget {
    pub fn new(config: MarkdownConfig) -> Self;                 // new_native + install_callbacks + 默认 InboxImageLoader；组件以 FocusLost 起始（未聚焦）
    // 静态 WidgetMut API（宿主→widget）
    pub fn with_component(this: &mut WidgetMut<'_, Self>, command: &MarkdownCommand);  // Component(f) → f(&mut component) 后 after_touch；Copy → copy_selection
    pub fn copy_selection(this: &mut WidgetMut<'_, Self>) -> bool;                       // 有选区：ctx.set_clipboard(component.selected_text()) → true
    pub fn set_image_base(this: &mut WidgetMut<'_, Self>, base: PathBuf);
    pub fn component(this: &mut WidgetMut<'_, Self>, f: impl FnOnce(&mut MarkdownComponent) -> R) -> R;  // 探针/读值入口
}
macro_rules! refresh_effective_focus { ($self, $ctx) => { /* 有效焦点 = widget_focused && window_focused；变化时发 FocusGained/FocusLost */ } }
macro_rules! flush_actions { ($self, $ctx) => { /* 排空 pending：PointerCursorChanged → self.cursor + request_cursor_icon_change；其余 submit_action::<MarkdownWidgetAction> */ } }
impl Widget for MarkdownWidget {
    type Action = MarkdownWidgetAction;
    fn accepts_focus(&self) -> bool { true }
    fn accepts_text_input(&self) -> bool { false }              // 只读：不启动 IME 会话
    fn on_pointer_event(..): Down → request_focus；Left → capture_pointer；MouseDown{click_count: btn.state.count as u16}；set_handled；flush。Move → MouseMove；flush。Up → MouseUp；set_handled；flush。Scroll → ctrl||meta 时只 set_handled（无 zoom）；否则 MouseScroll{scroll_deltas(delta, ctx.scale_factor(), size.height)}；set_handled；flush
    fn on_text_event(..): Keyboard 且 Down && !repeat && !is_composing：ctrl||meta + Character("c"|"C") → copy_selection 语义（set_clipboard）；set_handled；flush；return。否则 key_down_events → 逐个 handle_event；有则 set_handled；flush。WindowFocusChange(f) → window_focused；refresh_effective_focus；flush。Ime / ClipboardPaste → 忽略
    fn on_anim_frame(&mut self, ctx, _, _) { ctx.request_paint_only(); }   // 帧循环按需：paint 推进渐进尾部
    fn update(..): Update::FocusChanged(f) → widget_focused；refresh_effective_focus；flush
    fn measure(..): LenReq::FitContent(space) => space；其余 DEFAULT_LENGTH 800
    fn layout(ctx, _, size): size.width < 1.0 || size.height < 1.0 → 不动（保留上次尺寸）；否则 set_viewport_size；ctx.set_clip_path(size.to_rect())
    fn paint(ctx, _, painter): ① component.render(&mut PainterTarget{painter})；② 排水 inbox → component.provide_image(url, res)；③ 若 needs_frame() != FrameNeed::None → ctx.request_anim_frame() + ctx.request_paint_only()；④ flush_actions（render 期间触发的 on_layout_complete / on_image_state_change / on_change 都在 pending 里）
    fn get_cursor(&self, _, _) -> CursorIcon { cursor_icon(self.cursor) }
    fn accessibility_role(&self) -> Role { Role::Document }      // accessibility / register_children / children_ids 空实现
}
```
- 不变量：所有坐标逻辑 px；滚轮 `PixelDelta / scale_factor`；组件拥有滚动，widget 对滚轮 `set_handled`；窗口/组件焦点分离（有效焦点）。

- [ ] **Step 1: 写失败测试 `tests/widget_harness.rs`**（辅助：`create_harness(config) -> TestHarness<MarkdownWidget>` = `TestHarness::create_with_size(default_property_set(), MarkdownWidget::new(config).prepare(), PhysicalSize::new(800, 600))`；`probe<R>(harness, f)` 经 `MarkdownCommand::component` 读值；`click/harness.process_pointer_event`、`key_down`、`wheel` 合成函数照 rword harness 移植）
```rust
#[test] fn load_renders_and_reports_outline() { /* load_source("# T\n\ntext") → render() → pop_action 序列含 Changed(1) 与 OutlineChanged([level 1, id "t"])；render() 得到非空图像 */ }
#[test] fn drag_select_emits_selection_and_text() { /* load "hello world"；r6 = probe(rect_of(6))，r11 = probe(rect_of(11))；Down(r6 中心) → Move(r11 中心) → Up；pop_action 含 SelectionChanged(Some(6..11))；probe selected_text == "world" */ }
#[test] fn ctrl_a_selects_all_and_ctrl_c_copies_text() { /* Ctrl+A → SelectionChanged(Some(0..11))；Ctrl+C → harness.clipboard_contents() == "hello world"；且 Ctrl+C 被 Handled::Yes */ }
#[test] fn wheel_scrolls_in_logical_pixels() { /* load large_markdown(200)；PixelDelta(0, -120) at scale 1.0 → probe scroll_position().1 == 120.0；LineDelta(0, -3) → 再加 60.0；Scroll 事件 Handled::Yes */ }
#[test] fn link_click_routes_urls_and_scrolls_anchors() { /* "[a](#b)\n\n## B\n\n[u](http://x)"：点击 u → LinkClick(Url("http://x"))；点击 a → 无 LinkClick 且 scroll_position().1 > 0 */ }
#[test] fn needs_frame_drives_anim_until_idle_layout_completes() { /* config progressive Idle + large_markdown(2000)：load → render → probe needs_frame() == FrameNeed::At(_)；循环 render() ≤ 200 次直到 probe layout().pending == false；期间 pop_action 恰一次 LayoutComplete；最终 needs_frame() == None */ }
#[test] fn image_inbox_feeds_provide_image() { /* tempdir 2×2 png；set_image_base(tempdir)；load "![a](p.png)"；render 两次 → probe layout 中 Image 块 rect 宽度 == 2（intrinsic ≤ 内容宽） */ }
#[test] fn zero_size_harness_does_not_panic() { /* TestHarness::create_with_size(…, PhysicalSize::new(0, 0))：load + render 不 panic；随后用正常尺寸重建 harness 一切照常 */ }
#[test] fn click_is_handled_and_focus_follows() { /* 未聚焦状态下 Down 事件 → Handled::Yes，且 probe 的 selection 状态随事件变化；焦点行为以 Task 5 手工验收为准 */ }
```
- [ ] **Step 2: `cargo test -p rmark-xilem-view`** — Expected: FAIL（`MarkdownWidget` 未定义）
- [ ] **Step 3: 实现 `markdown_widget.rs`，`lib.rs` 挂模块并重导出**
- [ ] **Step 4: `cargo test -p rmark-xilem-view && cargo xtask layers && cargo xtask ratchet`** — Expected: PASS
- [ ] **Step 5: Commit** — `feat(xilem-view): MarkdownWidget with on-demand frame loop, selection, clipboard, image inbox'

---

### Task 4: `MarkdownView` —— xilem 视图

**Files:**
- Create: `crates/xilem-view/src/markdown_view.rs`
- Modify: `crates/xilem-view/src/lib.rs`（重导出 `markdown`, `markdown_with_config`, `MarkdownView`）

**Interfaces:**
- Produces:
```rust
type Handler<State, Payload> = Box<dyn Fn(&mut State, Payload) + Send + Sync>;
#[must_use] pub struct MarkdownView<State> { queue: MarkdownCommandQueue, config: MarkdownConfig, image_base: Option<PathBuf>,
    on_change: Option<Handler<State, u64>>, on_outline_change: Option<Handler<State, Vec<OutlineItem>>>, on_selection_change: Option<Handler<State, Option<Range<usize>>>>,
    on_link_click: Option<Handler<State, LinkTarget>>, on_image_state_change: Option<Handler<State, (String, ImageState)>>, on_layout_complete: Option<Handler<State, ()>>, phantom: PhantomData<fn() -> State> }
pub fn markdown<State: 'static>(queue: MarkdownCommandQueue) -> MarkdownView<State>;
pub fn markdown_with_config<State: 'static>(queue: MarkdownCommandQueue, config: MarkdownConfig) -> MarkdownView<State>;
impl<State: 'static> MarkdownView<State> {
    pub fn on_change(self, f: impl Fn(&mut State, u64) + Send + Sync + 'static) -> Self;
    pub fn on_outline_change(self, f: impl Fn(&mut State, Vec<OutlineItem>) + Send + Sync + 'static) -> Self;
    pub fn on_selection_change(self, f: impl Fn(&mut State, Option<Range<usize>>) + Send + Sync + 'static) -> Self;
    pub fn on_link_click(self, f: impl Fn(&mut State, LinkTarget) + Send + Sync + 'static) -> Self;
    pub fn on_image_state_change(self, f: impl Fn(&mut State, (String, ImageState)) + Send + Sync + 'static) -> Self;
    pub fn on_layout_complete(self, f: impl Fn(&mut State) + Send + Sync + 'static) -> Self;
    pub fn image_base(self, base: PathBuf) -> Self;
}
impl<State: 'static> ViewMarker for MarkdownView<State> {}
impl<State: 'static> View<State, (), ViewCtx> for MarkdownView<State> {
    type Element = Pod<MarkdownWidget>; type ViewState = ();
    fn build(&self, ctx, _state) -> (Pod<MarkdownWidget>, ()) { let w = MarkdownWidget::new(self.config.clone()); (ctx.with_action_widget(|ctx| ctx.create_pod(w)), ()) }
    fn rebuild(&self, prev, (), _ctx, mut element: Mut<'_, Pod<MarkdownWidget>>, _state) { /* 排水 queue → MarkdownWidget::with_component；若 self.image_base != prev.image_base 且为 Some → MarkdownWidget::set_image_base */ }
    fn message(&self, (), message: &mut MessageCtx, _element, app_state: &mut State) -> MessageResult<()> { /* take_message::<MarkdownWidgetAction>()；逐变体调处理器；PointerCursorChanged → Nop；handled → Action(()) */ }
}
```
- 导入形状照 rword `word_view.rs`：`xilem::core::{MessageCtx, MessageResult, Mut, View, ViewMarker}`、`xilem::{Pod, ViewCtx}`。

- [ ] **Step 1: 实现 `markdown_view.rs` + `lib.rs` 重导出**
- [ ] **Step 2: `cargo check -p rmark-xilem-view && cargo xtask layers`** — Expected: PASS（视图本身无单元测试：rword 同款，行为由 Task 3 harness 测试与 Task 5 宿主覆盖）
- [ ] **Step 3: Commit** — `feat(xilem-view): markdown() view with callback handlers and command drain`

---

### Task 5: `rmark-xilem-app` 参考宿主

**Files:**
- Create: `crates/xilem-app/Cargo.toml`（`[[bin]] name = "rmark-xilem-app"`；deps: rmark-xilem-view、rmark-component、xilem、rfd 0.15、wgpu 28、pollster 0.4）、`src/{main.rs, preflight.rs, host/document_io.rs, outline.rs, toolbar.rs, status_bar.rs, open_url.rs}`、`crates/xilem-app/README.md`、`src/host/document_io_tests.rs`

**Interfaces:**
- Produces:
```rust
// host/document_io.rs
pub fn load_markdown(path: &Path) -> Result<String, String>;            // std::fs::read_to_string；剥离 UTF-8 BOM（EF BB BF）——BOM 不进库（spec Global Constraints）
pub fn image_base_for(path: &Path) -> PathBuf;                           // path.parent()
// preflight.rs（移植 rword crates/xilem-app/src/preflight.rs）
pub fn preflight_gpu() -> Result<(), String>;                            // pollster + wgpu 枚举适配器；只剩 WARP/软件适配器 → Err("rmark 需要支持硬件加速的 GPU …")
// open_url.rs
pub fn open_url(url: &str);                                               // Windows: cmd /C start "" url；其它: xdg-open
struct AppState { commands: MarkdownCommandQueue, file: Option<PathBuf>, outline: Vec<OutlineItem>, revision: u64, selection_len: usize, mode: Mode, dark: bool, status: String }
fn app_logic(app: &mut AppState) -> impl WidgetView<AppState> + use<>;  // toolbar + flex_row((outline_sidebar(app).fixed_width(260), markdown_with_config(app.commands.clone(), MarkdownConfig{progressive: Idle, ..}).on_change(..).on_outline_change(..).on_selection_change(..).on_link_click(|app, t| if Url → open_url).on_layout_complete(..).image_base(..).flex(1.0))) + status_bar
fn do_open(app: &mut AppState);                                          // rfd pick .md/.markdown → load_markdown → push load_source + 记录 file/image_base
fn main() -> Result<(), xilem::winit::error::EventLoopError>;            // preflight 失败 → rfd MessageDialog + exit(1)；Xilem::new_simple(app_state, app_logic, WindowOptions::new("rmark")).with_default_base_color(..).run_in(EventLoop::with_user_event())
```
- 宿主只做 UI 策略：工具栏（打开 / 模式切换 / 主题切换 / 复制）、大纲侧栏（点击 → `scroll_to_anchor(id)`）、状态栏（文件名、revision、选区字符数）。所有编辑面操作经 `push(app, |c| ..)` 命令；不做 ribbon、对话框、查找。

- [ ] **Step 1: 写 `document_io_tests.rs`**：`load_markdown` 对带 BOM 的文件返回不含 BOM 的文本；对缺失文件返回 Err；`image_base_for("a/b/c.md") == "a/b"`。
- [ ] **Step 2: `cargo test -p rmark-xilem-app`** — Expected: FAIL
- [ ] **Step 3: 实现宿主**
- [ ] **Step 4: `cargo run -p rmark-xilem-app` 手工验收（Windows，150% DPI）**：打开含标题/列表/代码/表格/图片的 .md → 渲染正确；滚轮滚动顺畅且距离与 DPI 无关；拖选 + Ctrl+C 粘贴到记事本得到文本；点击外链打开浏览器、点击锚点滚动；大纲点击跳转；模式/主题切换即时；关闭 GPU 的机器上预检弹窗退出。任一不过即修。
- [ ] **Step 5: `cargo check -p rmark-xilem-app && cargo xtask layers`** — Expected: PASS（宿主不依赖 rmark-layout）
- [ ] **Step 6: Commit** — `feat(xilem-app): reference host with outline, toolbar, rfd open, GPU preflight`

### Task 6: `rmark-gpui-view` —— `GpuiSink` 两半与 `FontCache`

**Files:**
- Create: `crates/gpui-view/Cargo.toml`（deps: rmark-component、imaging、gpui-pre `=0.3.10`、ttf-parser 0.25、image 0.25（png/jpeg，只为 gpui `RenderImage` 所需的 `RgbaImage`/`Frame` 类型）、smallvec 1；dev-deps: gpui-pre feature `test-support`）、`src/{lib.rs, gpui_sink.rs, font_cache.rs}`、`tests/{gpui_sink.rs, font_cache.rs}`

**Interfaces:**
- Consumes: `imaging::{PaintSink, GeometryRef, ClipRef, FillRef, StrokeRef, GlyphRunRef, GroupRef, BlurredRoundedRect, RgbaImage}`、`imaging::record::{Geometry, Glyph, GlyphRun}`、`imaging::kurbo::{Affine, BezPath, Rect, Shape}`、`imaging::peniko::{Brush, Color, FontData}`；gpui `PaintQuad/Path/PathBuilder/Pixels/Bounds/Corners/Hsla/ContentMask/RenderImage`。
- Produces（移植 rword `gpui_sink.rs` 的结构，去掉虚线烘焙与 PNG/JPEG 解码）:
```rust
#[derive(Debug, Clone)]
pub enum PaintCmd {
    Quad { bounds: Bounds<Pixels>, radii: Corners<Pixels>, color: Hsla, mask: Option<Bounds<Pixels>> },
    Path { bez: BezPath, width: Option<Pixels>, color: Hsla, mask: Option<Bounds<Pixels>> },
    Glyph { origin: Point<Pixels>, font: FontData, glyph_id: u32, size: Pixels, color: Hsla, mask: Option<Bounds<Pixels>> },
    Image { bounds: Bounds<Pixels>, image: Arc<gpui::RenderImage>, mask: Option<Bounds<Pixels>> },
}
#[derive(Default)] pub struct GpuiSink { cmds: Vec<PaintCmd>, clip_stack: Vec<Bounds<Pixels>>, images: HashMap<(usize, usize), Arc<RenderImage>>, degraded_logged: bool }
impl GpuiSink { pub fn new() -> Self; pub fn finish(self) -> Vec<PaintCmd>; }
impl imaging::PaintSink for GpuiSink {
    // push_clip：bbox 降级 + 栈相交；pop_clip；push_group/pop_group：一次性 degrade 日志后忽略；
    // fill：Rect/RoundedRect/Path → Quad/Path（变换烘进几何、圆角 × 均匀缩放）；Brush::Image → 直接把 ImageData 的 RGBA8 字节（rmark 存的是已解码像素，不是 PNG）转 BGRA 构造 RenderImage → Image cmd；
    // stroke：宽度 × 均匀缩放 → Path；有 dash_pattern → 一次性 degrade 日志后按实线（rmark renderer 不发虚线）；
    // glyph_run：每个 glyph 一条 Glyph cmd（origin = 变换后的 (x, y)，size = font_size × 均匀缩放）；
    //            **font_embolden 非零时额外发第二条 Glyph，origin 偏移 (embolden.x, embolden.y) × 缩放**（附录 D-3：rmark renderer 用 embolden 表达合成粗体，rword 是 IR 双绘）；
    // blurred_rounded_rect：一次性 degrade 日志后跳过
}
pub fn replay(window: &mut Window, cmds: &[PaintCmd], fonts: &mut FontCache, origin: Point<Pixels>);   // 照 rword：mask → ContentMask（+ origin），quad/path/glyph/image 四类
// font_cache.rs
pub struct FontCache { /* Arc 身份键 (ptr, len) → FontId；ttf-parser 读 name 表取 family 名 */ }
impl FontCache { pub fn new() -> Self; pub fn font_id(&mut self, ts: &gpui::TextSystem, data: &FontData, index: u32) -> Option<gpui::FontId>; }   // 命中直接返回；否则 add_fonts(bytes) + resolve_font(family)
```
- 导入形状照 rword `gpui_sink.rs` 头部；`uniform_scale` / `affine_apply` / `quad_from_rect` / `bake_bez` / `bounds_px` 原样移植。

- [ ] **Step 1: 写失败测试 `tests/gpui_sink.rs`**（纯 Rust，无窗口；构造 `imaging::record::Scene` 用 `imaging::Painter` 填充）
```rust
#[test] fn rect_fill_becomes_quad_and_rounded_cornors_scale() { /* fill Rect(0,0,10,10) → 1 Quad bounds 10×10；RoundedRect 半径 3 在 scale 2 变换下 radii == 6 */ }
#[test] fn stroke_width_scales_and_clip_stack_intersects() { /* stroke width 1 at scale 1.5 → Path width 1.5；两层 clip 相交后 mask 为交集；pop 后恢复 */ }
#[test] fn glyph_origin_and_size_follow_transform() { /* GlyphRun font_size 16，transform scale 2 → Glyph.size == 32，origin == 变换后坐标 */ }
#[test] fn font_embolden_emits_a_second_offset_glyph() { /* font_embolden (0.5, 0) → 同一 glyph 两条 cmd，origin.x 相差 0.5；为 (0,0) 时恰一条 */ }
#[test] fn image_brush_becomes_render_image_without_decoding() { /* ImageData RGBA8 1×1 [255,0,0,255] + Rect → 恰一条 Image cmd，bounds 等于 rect；第二次同字节命中缓存（Arc 身份） */ }
#[test] fn groups_and_blur_degrade_once() { /* push_group + blurred_rounded_rect → 无 cmd、degrade 日志只记一次（用 eprintln 计数不可断言——改为暴露 GpuiSink::degraded(&self) -> bool） */ }
```
`tests/font_cache.rs`：`name_table_family_parsed`（对 golden `NotoSans-golden.ttf` 字节用 ttf-parser 读到 "Noto Sans"）+ 一个 `#[gpui::test]`：`TestAppContext` 下同一 `FontData` 两次 `font_id` 返回相同 `FontId`。
- [ ] **Step 2: `cargo test -p rmark-gpui-view`** — Expected: FAIL
- [ ] **Step 3: 实现两文件 + `lib.rs`（`pub mod gpui_sink; pub mod font_cache;`）**
- [ ] **Step 4: `cargo test -p rmark-gpui-view && cargo xtask layers`** — Expected: PASS（gpui-view 不依赖 vello / parley / pulldown-cmark）
- [ ] **Step 5: Commit** — `feat(gpui-view): recording PaintSink with faux-bold double draw, font cache`

---

### Task 7: `rmark-gpui-view` —— 事件、事件面、`MarkdownGpuiView`、`GpuiMarkdownHandle`

**Files:**
- Create: `crates/gpui-view/src/{events.rs, events_surface.rs, view.rs, handle.rs}`、`tests/{event_mapping.rs, events_surface.rs, view_headless.rs}`、`crates/gpui-view/AGENTS.md`
- Modify: `crates/gpui-view/src/lib.rs`

**Interfaces:**
- Produces:
```rust
// events.rs（纯函数）
pub const SCROLL_LINE_PX: f32 = 20.0; pub const GPUI_LINES_PER_NOTCH: f32 = 3.0;
pub fn modifiers_from(m: &gpui::Modifiers) -> Modifiers;          // shift；ctrl = control || platform；alt
pub fn map_key(key: &str) -> Option<Key>;                          // "arrowup"|"up" → Up … "home" "end" "pageup" "pagedown"；其余 None
pub fn key_down(event: &KeyDownEvent) -> Option<ViewEvent>;        // is_held → None；control/platform 且 key.eq_ignore_ascii_case("a") → Key::A；map_key 命中 → KeyDown；其余 None（只读，不转发字符键）
pub fn mouse_down_at(e: &MouseDownEvent, x, y) -> ViewEvent;  pub fn mouse_up_at(..);  pub fn mouse_move_at(e, x, y) -> ViewEvent;  fn button_from(gpui::MouseButton) -> rmark_component::MouseButton;
pub enum ScrollOutcome { Scroll(ViewEvent), None }
pub fn scroll(event: &ScrollEvent) -> ScrollOutcome;              // control 修饰 → None（无 zoom）；Lines → (x×20/3, -y×20/3)；Pixels → (p.x, -p.y)；全零 → None
// events_surface.rs
#[derive(Debug, Clone, PartialEq)] pub enum MarkdownGpuiEvent { Changed(u64), OutlineChanged(Vec<OutlineItem>), SelectionChanged(Option<Range<usize>>), LinkClick(LinkTarget), ImageStateChanged { url: String, state: ImageState }, LayoutComplete, PointerCursorChanged(PointerCursor) }
#[derive(Default)] pub struct EventQueue { events: Mutex<Vec<MarkdownGpuiEvent>> }  // push / drain
pub fn install_surface_callbacks(component: &mut MarkdownComponent, queue: Arc<EventQueue>);   // 7 个 on_* → 队列
// view.rs
pub struct MarkdownGpuiView {
    pub component: MarkdownComponent, pub focus_handle: FocusHandle, pub(crate) fonts: RefCell<FontCache>, pub(crate) events: Arc<EventQueue>,
    last_size: Cell<(f32, f32)>, element_origin: Cell<(f32, f32)>, last_mouse: Cell<(f32, f32)>, had_focus: Cell<bool>,
    image_base: Arc<Mutex<Option<PathBuf>>>, inbox: ImageInbox,
}
impl MarkdownGpuiView {
    pub fn new(config: MarkdownConfig, cx: &mut Context<Self>) -> Self;        // new_native + 默认 InboxImageLoader + install_surface_callbacks
    pub fn set_image_base(&mut self, base: PathBuf);
    pub fn load_source(&mut self, text: &str, cx: &mut Context<Self>);         // component.load_source + cx.notify
    pub fn handle_view_event(&mut self, ev: ViewEvent, cx: &mut Context<Self>);
    pub fn copy_selection(&mut self, cx: &mut Context<Self>) -> bool;           // 有选区：cx.write_to_clipboard(ClipboardItem::new_string(selected_text)) → true
    fn to_viewport(&self, pos: Point<Pixels>) -> (f32, f32);                    // 减 element_origin
}
impl gpui::EventEmitter<MarkdownGpuiEvent> for MarkdownGpuiView {}
impl Focusable for MarkdownGpuiView { fn focus_handle(&self, _: &App) -> FocusHandle }
impl Render for MarkdownGpuiView {
    fn render(..) -> impl IntoElement {   // div().id("rmark-view").size_full().track_focus(&focus_handle)
        //   .on_mouse_down(Left, …window.focus + to_viewport + mouse_down_at)
        //   .on_mouse_up(Left, …mouse_up_at) + .on_mouse_up_out(Left, …以 last_mouse 合成 MouseUp)
        //   .on_mouse_move(…last_mouse + mouse_move_at)
        //   .on_scroll(…scroll(event) → Scroll 则 handle)
        //   .on_key_down(…is_held → return；control && key "c" → copy_selection 后 return；否则 key_down → handle)
        //   .child(MarkdownElement { view: cx.entity() })
    }
}
struct MarkdownElement { view: Entity<MarkdownGpuiView> }
impl Element for MarkdownElement {
    type RequestLayoutState = (); type PrepaintState = Bounds<Pixels>;
    fn request_layout(..) { style.size = size(relative(1.0), relative(1.0)); }
    fn prepaint(.., bounds, ..) { 尺寸变化 → handle_view_event(ViewEvent::Resize{width, height})（宽高 < 1 时跳过）；返回 bounds }
    fn paint(.., bounds, window, cx) {
        // ① view.update：events.drain() → cx.emit
        // ② element_origin.set(bounds.origin)
        // ③ focused = focus_handle.is_focused(window)；与 had_focus 比较 → FocusGained/FocusLost
        // ④ let mut sink = GpuiSink::new(); view.update(|v, _| v.component.render(&mut RecordTarget { sink: &mut sink }))；cmds = sink.finish()
        // ⑤ 排水 inbox → component.provide_image
        // ⑥ fonts = view.read(cx).fonts.borrow_mut(); gpui_sink::replay(window, &cmds, &mut fonts, bounds.origin)
        // ⑦ if view.read(cx).component.needs_frame() != FrameNeed::None { window.request_animation_frame(); }
    }
}
/// 捕获组件交出的 Scene 直接录进 sink（组件在 render() 内部完成布局与建 Scene）。
struct RecordTarget<'a> { sink: &'a mut GpuiSink }
impl rmark_component::RenderTarget for RecordTarget<'_> { fn draw_scene(&mut self, scene: &Scene) -> bool { imaging::record::replay(scene, self.sink); true } }
// handle.rs
#[derive(Clone)] pub struct GpuiMarkdownHandle { entity: Entity<MarkdownGpuiView> }
impl GpuiMarkdownHandle {
    pub fn new(entity: Entity<MarkdownGpuiView>) -> Self;
    pub fn load_source(&self, text: &str, cx: &mut App);  pub fn revision(&self, cx: &App) -> u64;  pub fn outline(&self, cx: &App) -> Vec<OutlineItem>;
    pub fn scroll_to_anchor(&self, slug: &str, cx: &mut App) -> bool;  pub fn selected_text(&self, cx: &App) -> String;  pub fn copy(&self, cx: &mut App) -> bool;
    pub fn set_theme(&self, theme: Theme, cx: &mut App);  pub fn set_mode(&self, mode: Mode, cx: &mut App);  pub fn set_image_base(&self, base: PathBuf, cx: &mut App);
}
```
- `lib.rs` 重导出：`MarkdownGpuiView`, `GpuiMarkdownHandle`, `MarkdownGpuiEvent`, `InboxImageLoader`, `ImageInbox`（来自 component），以及 `rmark_component::{MarkdownComponent, MarkdownConfig}`。
- `AGENTS.md`（≤60 行）：只读适配器面（无 IME 注册、无剪贴板端口、无 zoom）；坐标 = 元素局部逻辑 px（`to_viewport`）；帧循环按需（`needs_frame`）；两半 sink 与 faux bold 双绘；移植来源文件。

- [ ] **Step 1: 写失败测试**
`tests/event_mapping.rs`（纯）：
```rust
#[test] fn scroll_lines_and_pixels_calibrate() { /* Lines(0, -3) → (0, 20)；Pixels(0, -60) → (0, 60)；control 修饰 → None；零 → None */ }
#[test] fn keys: ctrl_a_passes, named arrows, is_held_dropped, bare_chars_dropped() { /* "a"+control → Key::A；"ArrowDown" → Down；is_held → None；"a" 无修饰 → None；"x"+control → None */ }
#[test] fn modifiers_map_platform_to_ctrl() { /* platform → ctrl */ }
```
`tests/events_surface.rs`（纯）：`callbacks_route_to_queue`（load_source + render 到 RecordingTarget → Changed(1)/OutlineChanged；set_selection → SelectionChanged；set_selection(None) 之后再设 → 不丢不重）。
`tests/view_headless.rs`（`#[gpui::test]`，照 rword `tests/view_input.rs` 的窗口/焦点搭建）：
```rust
#[test] fn ctrl_a_selects_all_through_the_element() { /* load "# T\n\ntext" → simulate_keystrokes("ctrl-a") → view.component.selection() == Some(0..len) */ }
#[test] fn click_selects_and_ctrl_c_writes_clipboard() { /* 在 rect_of(0) 中心 simulate_click → selection 状态变化；ctrl-a 后 ctrl-c → cx.read_from_clipboard().text() == 全文 */ }
#[test] fn scale_factor_change_keeps_kernel_at_one() { /* simulate_scale_factor_change(1.5) → view.component.config().scale_factor == 1.0 */ }
#[test] fn paint_records_and_replays_without_panic() { /* load 含标题/表格/代码/粗体的文档；run_until_parked 后无 panic；had_focus 变化不触发 panic */ }
```
- [ ] **Step 2: `cargo test -p rmark-gpui-view`** — Expected: FAIL
- [ ] **Step 3: 实现四个文件 + `lib.rs`**
- [ ] **Step 4: `cargo test -p rmark-gpui-view && cargo xtask layers && cargo xtask ratchet`** — Expected: PASS
- [ ] **Step 5: Commit** — `feat(gpui-view): MarkdownGpuiView element, event translation, handle; on-demand loop'

---

### Task 8: `rmark-gpui-app` 参考宿主

**Files:**
- Create: `crates/gpui-app/Cargo.toml`（`[[bin]] name = "rmark-gpui-app"`；deps: rmark-gpui-view、rmark-component、gpui-pre、gpui-pre-platform、gpui-kit（features `assets`）、gpui-kit-assets `=0.8.1`；不嵌入图标，无 build.rs）、`src/{main.rs, shell.rs, open_file.rs, open_url.rs}`、`crates/gpui-app/README.md`

**Interfaces:**
- Produces:
```rust
// main.rs（照 rword gpui-app/src/main.rs）
#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
fn main() { application().with_assets(gpui_kit_assets::AllAssets).run(|cx| { gpui_kit::init(cx); 打开 1000×760 窗口 → cx.new(|cx| Shell::new(window, cx))；聚焦编辑器；cx.activate(true); }); }
// shell.rs
pub struct Shell { editor: Entity<MarkdownGpuiView>, handle: GpuiMarkdownHandle, outline: Vec<OutlineItem>, file_name: String, revision: u64, selection_len: usize, dark: bool, status: String }
impl Shell { pub fn new(window, cx) -> Self（cx.new(|cx| MarkdownGpuiView::new(MarkdownConfig{progressive: Idle, ..}, cx)) + cx.subscribe(editor, |this, _, ev, cx| this.on_editor_event(ev, cx)).detach() + cx.observe(editor, |_, _, cx| cx.notify()).detach()）;
             fn on_editor_event(&mut self, ev: &MarkdownGpuiEvent, cx) { OutlineChanged → outline；Changed → revision；SelectionChanged → selection_len；LinkClick(Url) → open_url；LayoutComplete → status "就绪"；cx.notify() } }
impl Render for Shell { /* flex_col：工具条（gpui-kit Button：打开 / 模式 / 主题 / 复制）→ flex_row（大纲侧栏 260 px：可点击行 → handle.scroll_to_anchor(id) ｜ div().flex_1().overflow_hidden().child(editor)）→ 状态栏 */ }
// open_file.rs
pub fn open_markdown(cx: &mut App, on_loaded: impl FnOnce(String, PathBuf, &mut App) + 'static);   // cx.prompt_for_paths(files: true) → read_to_string（剥 BOM）→ on_loaded(text, path)
// open_url.rs
pub fn open_url(url: &str);                                                           // 同 xilem-app
```
- 工具条按钮全部经 `GpuiMarkdownHandle`（无命令队列，附录 D-7）；文件打开后 `handle.load_source(text)` + `handle.set_image_base(path.parent())`。

- [ ] **Step 1: 实现四个文件**
- [ ] **Step 2: `cargo run -p rmark-gpui-app` 手工验收（Windows）**：同 Task 5 的清单，外加：含 `**粗体**` 的文档在字体无粗体面时仍显示为粗体（faux bold 双绘生效）；窗口拖到 150% DPI 的屏幕后文字清晰；失焦后空闲帧归零（任务管理器 CPU 为 0）。
- [ ] **Step 3: `cargo check -p rmark-gpui-app && cargo xtask layers`** — Expected: PASS（宿主不依赖 rmark-layout）
- [ ] **Step 4: Commit** — `feat(gpui-app): reference host with toolbar, outline, status bar, file open'

---

### Task 9: 文档审计与 CI 收口

**Files:**
- Create: `crates/xilem-view/README.md`、`crates/gpui-view/README.md`、`docs/design/03-native-adapters.md`
- Modify: `crates/xilem-app/README.md`、`crates/gpui-app/README.md`、`README.md`（根：Native 快速开始两段——xilem `markdown(cmd).on_change(..)` 与 gpui `MarkdownGpuiView::new(..)` + `cx.subscribe`；状态改为"Phase 1 全部落地：内核 + Web + 原生两线；编辑为 Phase 2"）、`AGENTS.md`（Commands 加 `cargo run -p rmark-xilem-app` / `-p rmark-gpui-app`、`cargo test -p rmark-xilem-view -p rmark-gpui-view`；Task Routing 加 `docs/design/03`；Gotchas 加"gpui 两 crate 只在 Windows 构建；CI `adapter-lines` job 在 windows-latest"）、`docs/design/01-architecture-overview.md`（适配器表补两行）

- `docs/design/03-native-adapters.md`（中文，≤120 行）：两条线的分层图（与 rword `xilem-view/AGENTS.md` 的 ASCII 图同构）、命令队列 vs 直接 Entity、`needs_frame` 按需循环、xilem 零胶水重放 vs gpui 两半 sink、faux bold 差异、只读面（无 IME/富剪贴板/zoom）、图片收件箱、缩放约定、与 rword 的差异清单。

- [ ] **Step 1: 写/改文档；`AGENTS.md` ≤ 150 行**
- [ ] **Step 2: 全量验证**：`cargo test -j 2 --workspace --exclude rmark-web-view --exclude rmark-wasm-digest --exclude rmark-gpui-view --exclude rmark-gpui-app && cargo test -p rmark-gpui-view -p rmark-gpui-app && cargo xtask layers && cargo xtask ratchet && cargo clippy --no-deps -p rmark-xilem-view -p rmark-gpui-view -p rmark-xilem-app -p rmark-gpui-app` — Expected: 全绿
- [ ] **Step 3: Commit** — `docs: native adapter READMEs, design article 03, AGENTS routing; Phase 1 complete`

---

## 自检记录

**Spec 覆盖**：§5.13 xilem 线 → Task 2–5；gpui 线 → Task 6–8；§5.14 运行时 `editable`（两条线只读，`set_editable` 仍为 false）→ Task 3 测试 `probe is_editable() == false`；§8 Phase 1 收口 → Task 9；附录 D-1 → Task 3 `paint`/`on_anim_frame` 与 Task 7 `paint` ⑦；D-2 → Task 3 `PainterTarget`；D-3 → Task 6 `font_embolden` 双绘；D-4 → Task 2 `scroll_deltas` / Task 7 `scroll` + `scale_factor` 测试；D-5 → Task 3 `accepts_text_input=false` + Ctrl+C、Task 7 `copy_selection`；D-6 → Task 2 `InboxImageLoader`（component）+ Task 3/7 排水；D-7 → Task 2 `MarkdownCommand` / Task 7 `GpuiMarkdownHandle`；D-8 → Task 1 CI；D-9 → Task 5 `preflight_gpu`。

**类型一致性**：`MarkdownWidgetAction`（Task 2）与 `MarkdownGpuiEvent`（Task 7）变体一一对应，payload 类型相同（`u64`/`Vec<OutlineItem>`/`Option<Range<usize>>`/`LinkTarget`/`(String, ImageState)`/`()`）；`ImageInbox`/`InboxImageLoader` 只在 component 定义一次，两线重导出；`RenderTarget` 的两个实现（`PainterTarget`、`RecordTarget`）都只做一件事；`MarkdownCommand::Copy` 与 gpui `copy_selection` 都写纯文本。

**Review Focus 落点**：零尺寸 → Task 3 `layout` 守卫 + `zero_size_harness_does_not_panic`，Task 7 `prepaint` 守卫；拖选越界 → Task 3 `capture_pointer` + harness 拖选测试，Task 7 `on_mouse_up_out`；渐进 + 失焦 → Task 3 `needs_frame_drives_anim_until_idle_layout_completes`（不依赖焦点）；高 DPI 滚轮 → Task 2 `scroll_line_page_pixel` 的 scale 2.0 用例、Task 7 `scroll_lines_and_pixels_calibrate`；链接点击 → Task 3 `link_click_routes_urls_and_scrolls_anchors`、Task 5/8 的 `open_url`。

**留给实现者的**：`Painter` 的确切生命周期参数；`TestHarness` 是否可直接查询焦点（否则以 Task 5 手工验收为准）；gpui `ClipboardItem` 是否可携带 `text/markdown` 自定义项（一期只写纯文本）；两个宿主的 CSS/样式细节；xilem-app 是否嵌入图标（`tauri-winres`，可选）。