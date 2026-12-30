# rmark Web 线（Plan B）实施计划

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 让 rmark 在浏览器里跑起来——`rmark-web-view`（wasm-bindgen + WebGPU + vello_cpu 回退）、`@office-rs/rmark` SDK（双入口）、`rmark-web-app` 参考宿主（Vite + Vue 3，部署 GitHub Pages）、node 侧黄金摘要对账、wasm 体积棘轮。

**Architecture:** 照抄 rword 的 web 线：两个 `async` 工厂（WebGPU / CPU）、adapter 先探 adapter 再绑 canvas、回调经 `js_sys::Function` 存取（不用 `Closure`，DOM 监听全在 TS）、`render_frame() -> 0 | ms | -1` + Proxy kick、CPU 回退用 vello_cpu 整视口光栅。DPR 在重放时以 `replay_transformed(Affine::scale(dpr))` 施加，内核始终在 CSS px 工作。字体走 `@office-rs/font-runtime`：SDK 默认零清单（不连 CDN），参考宿主用 vite 插件 + npm 资产包通道。

**Tech Stack:** Rust 1.98.1；wasm-bindgen 0.2 / js-sys 0.3 / web-sys 0.3；wgpu 28.0.0（`webgpu` / `wgsl` / `fragile-send-sync-non-atomic-wasm`）；vello 0.8.0；imaging_vello 0.0.1 / imaging_vello_cpu 0.0.1；wasm-pack 0.14（`--target web` / `--target nodejs`，`--profile release-wasm`）；TypeScript ~5.6、Vite 6、Vue 3.5、vitest 2（jsdom）；`@office-rs/font-runtime ^1.0.2`、`@office-rs/fonts-notosans`、`@office-rs/fonts-notosanscjksc`；Node 24。

**Spec:** `docs/superpowers/specs/2026-12-29-rmark-architecture-design.md`（r3 + 附录 B + **附录 C**）。实现 §5.13 的 web 线、§5.14 的 `/view` 构建、§6.1 的 wasm 侧摘要、§3 的 wasm 体积门。

**前置：** Plan A 已落地（`main` @ `ebf44a6`）。本计划对接的真实公开面：`rmark_component::{MarkdownComponent, MarkdownConfig, Progressive, ViewEvent, Key, Modifiers, MouseButton, LinkTarget, Hit, OutlineItem, ImageLoader, ImageState, PointerCursor, RenderTarget, FrameNeed, Mode}`；`RenderTarget::draw_scene(&mut self, &imaging::record::Scene) -> bool`；`rmark_renderer::{Viewport, Chrome, build_scene}`；`rmark_layout::{layout_blocks_full, layout_digest, LayoutEngine, Mode, LayoutOptions}`。`MarkdownConfig.scale_factor` 存而不用（附录 C-2：DPR 在重放时施加）。

**参照仓库：** `D:/code/rword`——`crates/web-view/src/{lib.rs, wasm_word.rs, wasm_word_callbacks.rs, webgpu_render_target.rs, blit.wgsl, cpu_canvas_render_target.rs, dual_target.rs, raster_cap.rs}`、`crates/web-view/sdk/{index.ts, types.ts, build.mjs, package.json, tsconfig.json}`、`crates/web-app/{package.json, vite.config.ts, scripts/smoke-nogpu.mjs, src/}`、`.github/workflows/{deploy-pages.yml, nogpu-smoke.yml}`。只读参照；移植时保留其顺序契约与 SAFETY 注释，去掉 rword 专有部分（页位图缓存、IME 层、zoom、docx）。

## Global Constraints

- Plan A 的全部全局约束继续有效（目录短、包名带前缀、分层铁律、英文注释、无 AI 署名、分支、本机 `-j 2`）。
- 新增 workspace 依赖：`wasm-bindgen = "0.2"`、`js-sys = "0.3"`、`web-sys = { version = "0.3", features = ["Window", "HtmlCanvasElement", "DomRect", "console", "CanvasRenderingContext2d", "OffscreenCanvas", "OffscreenCanvasRenderingContext2d", "ImageData"] }`、`wgpu = { version = "28.0.0", features = ["webgpu", "wgsl", "fragile-send-sync-non-atomic-wasm"] }`、`imaging_vello = "0.0.1"`、`imaging_vello_cpu = "0.0.1"`。vello / imaging / web-time 已钉。
- wasm 构建：`wasm-pack build --target web --out-dir sdk/<dir> --profile release-wasm ..`，在 `crates/web-view/sdk/` 下执行；完整构建输出 `sdk/wasm/`，`/view` 构建加 `--no-default-features` 输出 `sdk/wasm-view/`。两者都是 gitignore 的构建产物，**不入库**。
- wasm 体积门：`full ≤ 9_687_331` 字节（rword 基线，附录 C-9），`view ≤ full`；`cargo xtask wasm-size` 机器检查，基线文件 `xtask/wasm-size-baseline.txt`。
- 回调桥：JS 函数存 `Rc<RefCell<Option<js_sys::Function>>>`，Rust 侧 `call0/call1`，JS 侧一律延迟到微任务（`onLayoutComplete` 到宏任务）。wasm 导出内不得同步回调 JS。
- DPR/坐标：component 视口与所有事件坐标都是 **CSS px**；canvas 后备存储与 GPU surface 是 **设备 px**（CSS × dpr）；adapter 以 `scale` 字段重放。
- DOM 监听全部用 `AbortController` 的 `signal`，`destroy()` 一次摘除；渲染循环 `visibilitychange → hidden` 必须归零（取消 rAF 与定时器）。
- 字体：SDK 默认 `fontSlices: { manifests: [], includeDefaultNoto: false }`——零网络；`includeDefaultNoto: true` 才连 jsDelivr。
- CI 触发策略与 rword 同：`rust.yml` tag / dispatch；`deploy-pages.yml` / `nogpu-smoke.yml` 手动 dispatch（冒烟另加 `v*` tag）。

## Review Focus

1. **容器尺寸为 0**（隐藏 tab、`display:none`、尚未布局）——不得创建 0×0 surface / 不得 panic；尺寸恢复后正常（Task 3、Task 6）。
2. **DPR 变化**（窗口拖到另一块屏）——`matchMedia` 触发重设尺寸，画面不模糊、不二次放大（Task 6）。
3. **adapter 请求成功但 `create_surface` / `request_device` / Vello renderer 失败**——仍能回退 CPU（顺序契约：canvas 只在 adapter 成功后才被绑定）（Task 3）。
4. **`loadSource` 含大量首次出现的 CJK 码点**——切片后台到达后重排，期间不白屏（common 切片预载 + 先排版后补切片）（Task 6）。
5. **宿主在回调里同步调用实例方法**（`onLinkClick` 内 `scrollToSource`）——不 panic（Task 6 的延迟桥）。

---

### Task 1: 基线、xtask 扩展、CI 骨架

**Files:**
- Modify: `xtask/src/layers.rs`（`LAYERS` 加 `("rmark-wasm-digest", 7)`；`FORBIDDEN_DEPS` 加 `("rmark-web-view", "pulldown-cmark")`、`("rmark-wasm-digest", "imaging")`、`("rmark-wasm-digest", "vello")`——web-view 允许依赖 vello / imaging_vello 做 GPU 重放，wasm-digest 只做 layout 摘要、不得碰呈现层）
- Create: `xtask/src/wasm_size.rs`、`xtask/src/wasm_size_tests.rs`、`xtask/wasm-size-baseline.txt`（头注释写明 rword 基线数字、rev、日期、profile）
- Modify: `xtask/src/main.rs`（`wasm-size` 子命令）、`.github/workflows/rust.yml`、`docs/design/perf-baseline.md`（新增"wasm 体积"一节）

**Interfaces:**
- Produces:
```rust
// xtask/src/wasm_size.rs
pub const RWORD_WASM_BUDGET: u64 = 9_687_331;
pub const FULL_WASM: &str = "crates/web-view/sdk/wasm/rmark_web_view_bg.wasm";
pub const VIEW_WASM: &str = "crates/web-view/sdk/wasm-view/rmark_web_view_bg.wasm";
pub const BASELINE_FILE: &str = "xtask/wasm-size-baseline.txt";
pub fn parse_baseline(text: &str) -> Option<Baseline>;          // 行 `full <bytes>` / `view <bytes>`，`#` 注释
pub fn render_baseline(b: &Baseline) -> String;
pub fn check(sizes: &Baseline, limit: &Baseline) -> Report;      // 任一超过 → RATCHET；full > RWORD_WASM_BUDGET → BUDGET
pub fn update_permitted() -> bool;                               // env RMARK_WASM_SIZE_UPDATE 已设 && CI 未设
pub fn command(args: &[String]) -> i32;                          // 无参 = check；--record = 首次落基线（需 update_permitted）；缺失文件 → 失败
```
- `rust.yml`：native sweep 的 `cargo build/test --workspace` 加 `--exclude rmark-web-view --exclude rmark-wasm-digest`；`cross-check` job 的 check 列表改为 `-p rmark-layout -p rmark-renderer -p rmark-component -p rmark-export`（Task 2/3 再追加两个新 crate）。

- [ ] **Step 1: 写失败测试 `wasm_size_tests.rs`**
```rust
#[test] fn parses_and_roundtrips_baseline() { /* "full 100\nview 90\n" → Baseline；render → 同样两行 */ }
#[test] fn over_limit_is_ratchet_and_over_budget_is_budget() { /* sizes {full: 101, view: 90} vs limit {100, 90} → 1 RATCHET；full 9_687_332 → BUDGET */ }
#[test] fn missing_wasm_fails_the_check() { /* 指向不存在的路径 → 非零退出码 */ }
```
- [ ] **Step 2: `cargo test -p xtask`** — Expected: FAIL
- [ ] **Step 3: 实现 `wasm_size.rs` + `main.rs` 子命令 + layers 改动**
- [ ] **Step 4: 记录 rword 基线**：在 `docs/design/perf-baseline.md` 追加"wasm 体积（2026-12-30）"一节：`rword_web_view_bg.wasm` 9,687,331 B，HEAD `49a45839`，本机 `sdk/wasm/` 产物 2026-12-29 21:11，`--profile release-wasm`（opt-level 2 / lto / 1 CGU）；口径 = 原始 `.wasm` 字节，不含字体与 font-runtime。`xtask/wasm-size-baseline.txt` 只写头注释，`full`/`view` 行留待 Task 10 `--record`。
- [ ] **Step 5: `cargo test -p xtask && cargo xtask layers && cargo xtask wasm-size`** — Expected: 前两者 PASS；`wasm-size` 因 wasm 文件缺失而失败并打印路径（预期行为）
- [ ] **Step 6: 改 `rust.yml`**（exclude + cross-check 列表）
- [ ] **Step 7: Commit** — `chore(xtask): wasm-size ratchet, layer entries for the web line; CI excludes`

---

### Task 2: `rmark-wasm-digest` + node 侧黄金摘要对账

**Files:**
- Create: `crates/wasm-digest/Cargo.toml`（`name = "rmark-wasm-digest"`，`[lib] crate-type = ["cdylib"]`，deps: rmark-doc、rmark-parser、rmark-layout、wasm-bindgen；`publish = false`）、`crates/wasm-digest/src/lib.rs`、`tools/digest-check.mjs`
- Modify: `Cargo.toml`（members 加 `crates/wasm-digest`；`[workspace.dependencies]` 加 wasm-bindgen）、`.gitignore`（`crates/wasm-digest/pkg/`）、`.github/workflows/rust.yml`（cross-check 加 `-p rmark-wasm-digest`；新 job `digest-wasm`）

**Interfaces:**
- Produces:
```rust
#[wasm_bindgen]
pub fn digest(markdown: &str, mode: u8, sans: &[u8], cjk: &[u8], width: f32) -> Result<String, JsValue>;
// LayoutEngine::new_wasm(Theme::light()) → register_font_data(sans) && register_font_data(cjk)（任一 false → Err）→ parse_str(text, &ParseOptions::default()) → layout_blocks_full(engine.fonts(), &theme, &doc, width, mode, &LayoutOptions::default(), &empty_images) → layout_digest → format!("{:016x}")
#[wasm_bindgen]
pub fn fnv1a(bytes: &[u8]) -> String;      // rmark_layout::Digest 折叠，16 位 hex（manifest 对账用）
#[wasm_bindgen]
pub fn version() -> String;
```
- `tools/digest-check.mjs`：`node tools/digest-check.mjs`（默认 `--pkg crates/wasm-digest/pkg --golden crates/layout/tests/golden`）；`import()` node 版 wasm 胶水；读 `fonts/NotoSans-golden.ttf`、`fonts/NotoSansCJKsc-golden.otf`；对每个 `fixtures/*.md` × `{Rendered: 0, Source: 1}` 调 `digest(text, mode, sans, cjk, 800.0)`，与 `baseline/<fixture>.txt` 的 `rendered`/`source` 行比对；输出 `PASS/FAIL <fixture> <mode> <got> <want>` 表；任一 FAIL → `process.exit(1)`；缺文件 → 抛错。无 `--update`——摘要在 wasm 上漂移是发现，不是重基线。
- CI job `digest-wasm`（ubuntu）：`rustup target add wasm32-unknown-unknown`；`jetli/wasm-pack-action@v0.4.0`；`cd crates/wasm-digest && wasm-pack build --target nodejs --out-dir pkg --profile release-wasm`；`actions/setup-node@v4`（node 22）；`node tools/digest-check.mjs`。

- [ ] **Step 1: 写 crate + 脚本**
- [ ] **Step 2: `cd crates/wasm-digest && wasm-pack build --target nodejs --out-dir pkg --profile release-wasm`** — Expected: 成功（这是 layout / parser / doc 在 wasm32 上的首次完整编译）
- [ ] **Step 3: `node tools/digest-check.mjs`** — Expected: 全部 `PASS`。**若有 FAIL：停止，不要碰 baseline**——按 rword 规矩这是平台相关浮点路径的发现（先查 `f32::round`/`powf`/libm 调用），把 `got/want` 表写进任务报告
- [ ] **Step 4: `cargo xtask layers`**（新成员在第 7 层）— Expected: ok
- [ ] **Step 5: CI：cross-check 加 digest crate；新增 `digest-wasm` job**
- [ ] **Step 6: Commit** — `feat(wasm-digest): node-side golden digest check; CI job`

### Task 3: `rmark-web-view` —— 工厂、`WasmMarkdown`、回调桥、双 target、WebGPU 重放

**Files:**
- Create: `crates/web-view/Cargo.toml`（`name = "rmark-web-view"`，`[lib] crate-type = ["cdylib", "rlib"]`, `name = "rmark_web_view"`；deps: rmark-doc、rmark-parser、rmark-theme、rmark-layout、rmark-renderer、rmark-component、imaging、imaging_vello、imaging_vello_cpu、vello、peniko、kurbo、web-time、wasm-bindgen、js-sys、web-sys、wgpu、serde_json；`[package.metadata.wasm-pack.profile.release] wasm-opt = ["-O4", "--enable-bulk-memory"]`）
- Create: `crates/web-view/src/{lib.rs, wasm_markdown.rs, wasm_callbacks.rs, options.rs, options_tests.rs, dual_target.rs, dual_target_tests.rs, webgpu_render_target.rs, blit.wgsl}`、`crates/web-view/AGENTS.md`
- Modify: `Cargo.toml`（members 加 `crates/web-view`；workspace deps 加 `vello = "0.8.0"`、`wasm-bindgen`、`js-sys`、`web-sys`、`wgpu`、`imaging_vello`、`imaging_vello_cpu`）、`.gitignore`（`crates/web-view/sdk/wasm/`、`crates/web-view/sdk/wasm-view/`、`crates/web-view/sdk/dist/`、`crates/web-view/sdk/node_modules/`）、`rust.yml` cross-check 加 `-p rmark-web-view`

**Interfaces:**
- Produces（全部 `#[cfg(target_arch = "wasm32")]` 除注明）:
```rust
#[wasm_bindgen] pub async fn create_wasm_markdown(canvas: web_sys::HtmlCanvasElement, mode: u8, theme: Option<String>, scale_factor: f32, progressive_idle: bool, show_frontmatter: bool, show_html_blocks: bool) -> Result<WasmMarkdown, JsValue>;
#[wasm_bindgen] pub async fn create_wasm_markdown_cpu(/* 同上 7 参 */, max_pixels: f64) -> Result<WasmMarkdown, JsValue>;
#[wasm_bindgen] pub struct WasmMarkdown { pub(crate) component: MarkdownComponent, pub(crate) target: ProductionTarget, pub(crate) scale: f32, pub(crate) css_size: (f32, f32), pub(crate) callbacks: JsCallbacks }
pub(crate) type ProductionTarget = RenderTargetKind<WebGpuRenderTarget, CpuCanvasRenderTarget>;
impl WasmMarkdown {
    pub(crate) fn new_internal(width: f32, height: f32, mode: u8, theme: Option<&str>, scale_factor: f32, progressive_idle: bool, show_frontmatter: bool, show_html_blocks: bool, target: ProductionTarget) -> Result<Self, JsValue>;
    pub fn render_frame(&mut self) -> Result<f64, JsValue>;            // 0 | ms | -1，同 rword
    pub fn handle_resize(&mut self, width: f32, height: f32) -> Result<(), JsValue>;  // CSS px：component.set_viewport_size(w,h)；target.resize((w*scale), (h*scale))
    pub fn set_scale_factor(&mut self, scale: f32) -> Result<(), JsValue>;          // 存 scale，target.set_scale，再按 css_size 重 resize
}
// options.rs（native 可测）
pub fn parse_mode(mode: u8) -> rmark_layout::Mode;                       // 0 → Rendered，其余 → Source
pub fn parse_theme(spec: Option<&str>) -> Result<Theme, String>;         // None | "" | "light" → light；"dark" → dark；其余按 JSON 反序列化 Theme，失败 → Err
pub fn parse_progressive(idle: bool) -> Progressive;
// dual_target.rs（native 可测，泛型）
pub trait RenderTargetSurface { fn resize(&mut self, w: u32, h: u32); fn set_scale(&mut self, scale: f32); fn set_base_color(&mut self, color: peniko::Color); }
pub enum RenderTargetKind<G, C> { WebGpu(Box<G>), Cpu(C) }
impl<G: RenderTargetSurface + RenderTarget, C: RenderTargetSurface + RenderTarget> RenderTarget for RenderTargetKind<G, C> { /* draw_scene 分派到活动变体 */ }
impl RenderTargetSurface for RenderTargetKind<G, C> { /* 三方法分派到活动变体 */ }
// webgpu_render_target.rs
pub struct WebGpuRenderTarget { /* device, queue, renderer: vello::Renderer, surface, surface_config, blit_pipeline, width, height, scale, base_color */ }
impl WebGpuRenderTarget {
    pub async fn new(canvas: HtmlCanvasElement, width: u32, height: u32, base_color: peniko::Color) -> Result<Self, String>;  // 1) request_adapter 2) create_surface 3) request_device 4) configure 5) blit pipeline 6) vello::Renderer::new；任一步 Err → String
    pub fn warmup(&mut self);
}
impl RenderTargetSurface for WebGpuRenderTarget { /* resize：0 守卫；set_scale；set_base_color */ }
impl rmark_component::RenderTarget for WebGpuRenderTarget { fn draw_scene(&mut self, scene: &Scene) -> bool; }  // scale != 1 → replay_transformed(scene, &mut VelloSceneSink, Affine::scale(scale))，否则 replay；finish 结果按 rword 丢弃；render_to_texture 到 Rgba8Unorm + blit；vello / surface 错误 → console + false
```
- `blit.wgsl`：原样移植 rword 的 23 行全屏三角形采样着色器。
- `wasm_callbacks.rs`：`JsCallbacks`（7 个 `Rc<RefCell<Option<js_sys::Function>>>`：`on_change`、`on_outline_change`、`on_selection_change`、`on_link_click`、`on_image_state_change`、`on_layout_complete`、`on_pointer_cursor`）；`setup_bridge_callbacks(&mut self)` 把每个内核回调接成 `if let Some(ref f) = *slot.borrow() { let _ = f.call1(&JsValue::null(), &payload); }`；payload 由 native 可测的 JSON 构造器产生再 `js_sys::JSON::parse`（避免 f32 加宽）：`outline_json(&[OutlineItem]) -> String`（`[{level,id,text,offset}]`）、`selection_json(Option<Range<usize>>) -> String`（`[start,end]` 或 `null`）、`link_target_json(&LinkTarget) -> String`（`{kind:"url",url}` / `{kind:"anchor",slug}` / `{kind:"footnote",number}`）、`image_state_json(&str, &ImageState) -> String`、`pointer_cursor_str(&PointerCursor) -> &'static str`（`"default" | "text" | "pointer"`）。setter 全部 `#[wasm_bindgen(js_name = "setOnXxx")] pub fn set_on_xxx(&mut self, cb: Option<js_sys::Function>)`。
- `AGENTS.md`（≤60 行）：本 crate 只做平台胶水；坐标 CSS px / 设备 px 的约定；回调延迟契约；移植来源文件清单；`wasm-pack` 命令。

- [ ] **Step 1: 写失败测试 `options_tests.rs` + `dual_target_tests.rs`**
```rust
#[test] fn parse_mode_theme_progressive() { assert_eq!(parse_mode(0), Mode::Rendered); assert_eq!(parse_mode(1), Mode::Source); assert_eq!(parse_theme(None).unwrap(), Theme::light()); assert_eq!(parse_theme(Some("dark")).unwrap(), Theme::dark()); assert!(parse_theme(Some("{bad")).is_err()); let t = parse_theme(Some("{\"sizes\":{\"base\":18.0,\"heading\":[32.0,24.0,20.0,18.0,16.0,16.0],\"code\":14.0,\"small\":13.0}}")).unwrap(); assert_eq!(t.sizes.base, 18.0); }
#[test] fn json_builders_match_contract() { /* outline_json / selection_json / link_target_json / image_state_json 的精确字符串 */ }
#[test] fn dual_target_dispatches_to_active_variant() { /* 两个 stub（记录调用）：WebGpu 变体 draw_scene 只打 G；Cpu 变体只打 C；resize/set_scale/set_base_color 同理 */ }
```
- [ ] **Step 2: `cargo test -p rmark-web-view`**（native；需 `.gitignore` 与 members 先就位）— Expected: FAIL
- [ ] **Step 3: 移植 `webgpu_render_target.rs` + `blit.wgsl`**（ deltas：label `rmark-device`；`base_color` 由构造传入并可在 `set_base_color` 更新；重放加 scale 分支；`DESK_BG` 相关注释删除）
- [ ] **Step 4: 实现 `lib.rs` / `wasm_markdown.rs` / `wasm_callbacks.rs` / `options.rs` / `dual_target.rs`；`CpuCanvasRenderTarget` 先留一个 `todo!()` 占位桩（Task 4 替换）**
- [ ] **Step 5: `cargo test -p rmark-web-view && cargo xtask layers && cargo check -p rmark-web-view --target wasm32-unknown-unknown`** — Expected: PASS（分层：web-view 在第 7 层，只向下依赖）
- [ ] **Step 6: Commit** — `feat(web-view): factories, WasmMarkdown, callback bridge, dual target, WebGPU replay`

---

### Task 4: CPU 回退 target

**Files:**
- Create: `crates/web-view/src/{cpu_raster.rs, cpu_raster_tests.rs, raster_cap.rs, raster_cap_tests.rs, cpu_canvas_render_target.rs}`

**Interfaces:**
- Produces:
```rust
// cpu_raster.rs（native 可测）
pub fn raster_scaled(scene: &imaging::record::Scene, w: u16, h: u16, scale: f64) -> Result<imaging::RgbaImage, String>;  // VelloCpuRenderer::new(w,h) + replay_transformed(Affine::scale(scale)) + finish
// raster_cap.rs（native 可测，原样移植）
pub fn capped_raster_size(w: u32, h: u32, cap: u64) -> (u32, u32);
// cpu_canvas_render_target.rs（wasm32 门控的 imp 模块；构造/失败计数逻辑同 rword）
pub struct CpuCanvasRenderTarget { /* canvas, ctx: CanvasRenderingContext2d, width, height, scale, max_pixels, base_color, frame_failures */ }
impl CpuCanvasRenderTarget { pub fn new(canvas: HtmlCanvasElement, width: u32, height: u32, max_pixels: u64) -> Result<Self, String>; }
impl RenderTargetSurface for CpuCanvasRenderTarget { /* resize：canvas.set_width/height；set_scale；set_base_color */ }
impl rmark_component::RenderTarget for CpuCanvasRenderTarget { fn draw_scene(&mut self, scene: &Scene) -> bool; }
```
- `draw_scene` 算法：`(w, h)` = 当前设备尺寸（`u16` 饱和）；任一为 0 → `true`；`(cw, ch) = capped_raster_size(w, h, max_pixels)`，`cw == 0` → `true`；`scale = min(cw / w, ch / h)`；`raster_scaled(scene, cw, ch, scale)`；`(cw, ch) == (w, h)` → `put_full_viewport`（`clamped_view` 对 wasm 内存建 `Uint8ClampedArray` 视图 → `ImageData::new_with_js_u8_clamped_array_and_sh` → `ctx.put_image_data(0, 0)`），否则先 `upload` 到 `OffscreenCanvas` 再 `ctx.draw_image_with_offscreen_canvas_and_dw_and_dh(&oc, 0, 0, w, h)` 放大。失败：`note_frame_failure`（连续前 3 次 `console::warn_1`，带 `[rmark]` 前缀），**返回 `true`**（rword 先例：不让组件空转）。`clamped_view` 的 `unsafe` 块与 SAFETY 注释原样移植（D8 探测结论：必须是真的 clamped array）。
- CPU 实例上 `provide_image` 返回 `Ok(false)`（附录 C-3）。

- [ ] **Step 1: 写失败测试**
`raster_cap_tests.rs`（移植 rword 的用例）：
```rust
#[test] fn under_cap_unchanged() { assert_eq!(capped_raster_size(100, 50, 10_000), (100, 50)); }
#[test] fn over_cap_downscales_below_cap() { let (w, h) = capped_raster_size(4000, 3000, 1_000_000); assert!(w as u64 * h as u64 <= 1_000_000); assert!(w >= 1100 && h >= 800); }
#[test] fn zero_inputs_pass_through() { assert_eq!(capped_raster_size(0, 10, 100), (0, 10)); assert_eq!(capped_raster_size(10, 10, 0), (0, 0)); }
```
`cpu_raster_tests.rs`（`VelloCpuRenderer` 在 native 也能跑）：
```rust
#[test] fn filled_rect_rasterizes_to_its_color() { /* Scene：Painter::fill_rect(kurbo::Rect(0,0,10,10), red) → raster_scaled(10,10,1.0) → 10×10，像素 (5,5) == [255,0,0,255] */ }
#[test] fn scale_multiplies_dimensions() { /* 同场景 raster_scaled(20,20,2.0) → 20×20，像素 (15,15) 红 */ }
#[test] fn empty_scene_is_transparent() { /* 像素 alpha == 0 */ }
```
- [ ] **Step 2: `cargo test -p rmark-web-view`** — Expected: FAIL
- [ ] **Step 3: 实现四个文件；删掉 Task 3 的桩**
- [ ] **Step 4: `cargo test -p rmark-web-view && cargo check -p rmark-web-view --target wasm32-unknown-unknown`** — Expected: PASS
- [ ] **Step 5: Commit** — `feat(web-view): vello_cpu canvas fallback with pixel cap`

---

### Task 5: 输入与查询 API（wasm-bindgen 方法面）

**Files:**
- Create: `crates/web-view/src/wasm_markdown_methods.rs`、`crates/web-view/src/wasm_markdown_methods_tests.rs`（native 可测的纯函数）
- Modify: `crates/web-view/src/wasm_markdown.rs`（`impl WasmMarkdown` 挂新模块）、`options.rs`（加 `parse_key`）

**Interfaces:**
- Produces（`#[wasm_bindgen] impl WasmMarkdown`，JS 名 camelCase；坐标全部 CSS px；`ctrl` 参数 = `ctrlKey || metaKey`）:
```rust
loadSource(text: &str) -> Result<(), JsValue>;  revision() -> u32;  layoutPending() -> bool;  isCpuFallback() -> bool;
outline() -> Result<JsValue, JsValue>;           // outline_json → JsValue
scrollToAnchor(slug: &str) -> bool;  scrollToSource(offset: usize);  scrollPosition() -> Vec<f32>;  visibleSourceRange() -> Vec<usize>;
hitTest(x: f32, y: f32) -> Result<JsValue, JsValue>;   // {offset, block, link} | null
rectOf(offset: usize) -> Result<JsValue, JsValue>;     // {x, y, width, height} | null
codeBlockSourceAt(offset: usize) -> Option<String>;
selection() -> Option<Vec<usize>>;  setSelection(start: usize, end: usize) -> Result<(), JsValue>;  selectAll();
selectedText() -> String;  selectedSource() -> Option<String>;
codepoints() -> Vec<u32>;                           // 源码唯一码点，升序
imageUrls() -> Vec<String>;                         // 递归遍历 doc 的 Inline::Image.dest，去重保序
provideImage(url: &str, bytes: &[u8]) -> Result<bool, JsValue>;   // CPU 实例 → Ok(false)
setTheme(spec: &str) -> Result<(), JsValue>;        // parse_theme → component.set_theme；target.set_base_color(theme.colors.bg)
setMode(mode: u8);
handlePointerDown(button: u32, x, y, shift, ctrl, alt, meta, click_count: u32) -> Result<(), JsValue>;  // button 0/1/2 → Left/Middle/Right
handlePointerUp(button: u32, x, y, shift, ctrl, alt, meta) -> Result<(), JsValue>;
handlePointerMove(x, y) -> Result<(), JsValue>;  handleMouseScroll(delta_x, delta_y) -> Result<(), JsValue>;
handleKeyDown(key: &str, shift, ctrl, alt, meta) -> Result<(), JsValue>;   // parse_key
handleFocusGained() -> Result<(), JsValue>;  handleFocusLost() -> Result<(), JsValue>;
registerFont(bytes: &[u8]) -> Result<bool, JsValue>;  registerFontSlice(bytes, family, slice_id, display_name: Option<String>) -> Result<bool, JsValue>;
// options.rs（native 可测）
pub fn parse_key(key: &str, ctrl: bool) -> Option<Key>;   // ctrl 且 key 忽略大小写为 "a" → Key::A；"ArrowUp"/"ArrowDown"/"ArrowLeft"/"ArrowRight"/"PageUp"/"PageDown"/"Home"/"End" → 对应；其它 None
pub fn parse_button(button: u32) -> MouseButton;          // 0 Left, 1 Middle, 其余 Right
pub fn modifiers(shift: bool, ctrl: bool, alt: bool) -> Modifiers;
pub fn hit_json(Option<&Hit>) -> String;  pub fn rect_json(Option<Rect>) -> String;   // {x,y,width,height}
```
- 事件映射：`handle_pointer_*` → `ViewEvent::MouseDown/MouseUp/MouseMove`；`handle_mouse_scroll` → `MouseScroll`（SDK 传 CSS px，Rust 不乘 dpr）；`handle_key_down` → `KeyDown`；focus → `FocusGained/FocusLost`。

- [ ] **Step 1: 写失败测试 `wasm_markdown_methods_tests.rs`**
```rust
#[test] fn parse_key_and_button() { assert_eq!(parse_key("a", true), Some(Key::A)); assert_eq!(parse_key("ArrowDown", false), Some(Key::Down)); assert_eq!(parse_key("PageDown", false), Some(Key::PageDown)); assert_eq!(parse_key("a", false), None); assert_eq!(parse_key("x", true), None); assert_eq!(parse_button(0), MouseButton::Left); assert_eq!(parse_button(2), MouseButton::Right); }
#[test] fn hit_and_rect_json() { /* Hit{offset:5, block:1, link:Some(Url("http://u"))} → `{"offset":5,"block":1,"link":{"kind":"url","url":"http://u"}}`；None → "null"；Rect → `{"x":..,"y":..,"width":..,"height":..}`（f32 以 to_bits 无关的十进制输出即可，测试用整数值） */ }
```
- [ ] **Step 2: `cargo test -p rmark-web-view`** — Expected: FAIL
- [ ] **Step 3: 实现方法面**
- [ ] **Step 4: `cd crates/web-view && wasm-pack build --target web --out-dir sdk/wasm --profile release-wasm`** — Expected: 成功；`grep -c "loadSource\|hitTest\|registerFontSlice\|handlePointerDown" sdk/wasm/rmark_web_view.d.ts` ≥ 4
- [ ] **Step 5: `cargo test -p rmark-web-view && cargo xtask layers`** — Expected: PASS
- [ ] **Step 6: Commit** — `feat(web-view): input, query and selection API surface`

### Task 6: SDK 核心（`src/`）

**Files:**
- Create: `crates/web-view/sdk/src/{wasmTypes.ts, loop.ts, options.ts, fontFlow.ts, imageFlow.ts, outline.ts, core.ts}`、`crates/web-view/sdk/{types.ts, index.ts, index.view.ts, vitest.config.ts, tsconfig.json, package.json}`、`crates/web-view/sdk/__tests__/{loop,options,fontFlow,imageFlow,outline}.test.ts`

**Interfaces:**
- Consumes: Task 5 的 wasm 方法面（`rmark_web_view.d.ts`）；`@office-rs/font-runtime` 的 `new FontRuntime({ manifests, includeDefaultNoto, preloadCommon, maxConcurrency, onFontError })`、`ready()`、`selectInitial(codepoints: number[], families: string[])`（`families` 是**显示名**，内部映射到清单 key；`notosans`/`notosanscjksc` 恒激活）、`ensure(plan): AsyncGenerator<{ family: string; id: string; bytes: Uint8Array }>`。
- Produces:
```ts
// types.ts —— 宿主可见类型
export type Mode = 'rendered' | 'source';
export type ThemeSpec = 'light' | 'dark' | ThemeTokens;           // ThemeTokens = Partial 递归的 theme JSON 对象
export interface OutlineItem { level: number; id: string; text: string; offset: number; }
export type LinkTarget = { kind: 'url'; url: string } | { kind: 'anchor'; slug: string } | { kind: 'footnote'; number: number };
export interface Rect { x: number; y: number; width: number; height: number; }
export interface Hit { offset: number; block: number; link: LinkTarget | null; }
export type ImageState = 'pending' | 'ready' | 'failed';
export interface RmarkOptions {
  mode?: Mode; theme?: ThemeSpec; progressive?: 'off' | 'idle';      // 默认 rendered / light / idle
  showFrontmatter?: boolean; showHtmlBlocks?: boolean;                 // 默认 false
  cpuFallback?: boolean;                                               // 默认 true；false → 无 WebGPU 时 init 抛错
  fontSlices?: { manifests: string[]; includeDefaultNoto?: boolean; preloadCommon?: boolean } | null;  // 默认 { manifests: [], includeDefaultNoto: false, preloadCommon: true }；null = 关闭切片流
  fonts?: Array<{ url: string } | { data: Uint8Array }>;             // 整字体通道，首帧前顺序 registerFont
  imageBase?: string;                                                  // 相对图片 URL 的基址；默认 document.baseURI
  imageLoader?: (url: string) => Promise<Uint8Array | null>;          // 默认 fetch；返回 null = 失败
  onFontError?(err: { family: string; sliceId?: string; message: string }): void;
  onChange?(revision: number): void; onOutlineChange?(items: OutlineItem[]): void;
  onSelectionChange?(sel: [number, number] | null): void; onLinkClick?(target: LinkTarget): void;
  onImageStateChange?(url: string, state: ImageState, error?: string): void;
  onLayoutComplete?(): void; onScrollChange?(y: number): void;        // y 为 CSS px，帧后比对 scrollPosition 得出
}
export declare class Rmark {
  static init(container: HTMLElement, opts?: RmarkOptions): Promise<Rmark>;
  readonly container: HTMLElement; readonly canvas: HTMLCanvasElement;
  loadSource(text: string): Promise<void>;                            // 首帧上屏后 resolve；字体/图片后台续载
  source(): string; revision(): number; isCpuFallback(): boolean; layoutPending(): boolean;
  outline(): OutlineItem[]; scrollToAnchor(slug: string): boolean; scrollToSource(offset: number): void;
  scrollPosition(): { x: number; y: number }; visibleSourceRange(): [number, number];
  hitTest(x: number, y: number): Hit | null; rectOf(offset: number): Rect | null;   // CSS px
  codeBlockSourceAt(offset: number): string | null;
  selection(): [number, number] | null; setSelection(start: number, end: number): void; selectAll(): void;
  selectedText(): string; selectedSource(): string | null;
  copy(): Promise<boolean>;                                           // navigator.clipboard.writeText(selectedText)
  setTheme(theme: ThemeSpec): void; setMode(mode: Mode): void; registerFont(bytes: Uint8Array): Promise<boolean>;
  provideImage(url: string, bytes: Uint8Array): boolean;              // CPU 实例返回 false
  resize(): void; pauseRendering(): void; resumeRendering(): void; destroy(): void;
}
// src/loop.ts
export function withKick<T extends object>(target: T, kick: () => void): T;   // Proxy：除 render_frame 外任何方法调用后 kick()
export function deferCb<A extends unknown[]>(cb: (...a: A) => void): (...a: A) => void;   // queueMicrotask
export function macroDeferCb(cb: () => void): () => void;                          // setTimeout(0)——onLayoutComplete 专用
export interface Scheduler { raf(): void; timer(ms: number): void; stop(): void; warn(msg: string): void; }
export function scheduleNext(next: number, s: Scheduler): void;                    // 0 → raf；>0 → timer(ms)；-1 → stop；其它 → warn 一次 + stop
// src/options.ts
export function normalizeOptions(opts?: RmarkOptions): Required<RmarkOptions>;
export function themeSpec(t: ThemeSpec): string;          // 'light' | 'dark' | JSON.stringify(tokens)
export function modeCode(m: Mode): 0 | 1;
export function codepointsOf(text: string): number[];     // 唯一码点，升序
export function wheelToCssPixels(e: WheelEvent, viewportHeight: number): { dx: number; dy: number };  // DOM_DELTA_PIXEL 原样；LINE ×16；PAGE × 0.875×height
// src/fontFlow.ts
export async function ensureFonts(d: { runtime: FontRuntime; wasm: WasmMarkdown; codepoints: number[]; families: string[]; onError?: (e: unknown) => void; kick: () => void }): Promise<{ registered: number }>;
// selectInitial(codepoints, families) → for await ensure(plan) → wasm.registerFontSlice(bytes, slice.family, slice.id, firstOfFamily ? displayNameOf(slice.family) : undefined)；display 名取 runtime 合并清单的 families[key].displayName（FontRuntime 若未公开 merged 清单，则从 theme 字族名里找 key 对应项；都拿不到就传 undefined）；每注册一片 kick()
// src/imageFlow.ts
export async function ensureImages(d: { wasm: WasmMarkdown; urls: string[]; loader: (url: string) => Promise<Uint8Array | null>; base: string; onState: (url: string, s: ImageState, err?: string) => void; kick: () => void }): Promise<void>;
// src/outline.ts
export function activeHeading(items: OutlineItem[], rectOf: (offset: number) => Rect | null, scrollTop: number): number;  // 最后一个 rectOf(offset).y <= 80 的索引（视口顶部附近），无则 -1
// src/core.ts
export function createRmark(load: () => Promise<WasmModule>): { new (...args: never[]): Rmark } & { init(container: HTMLElement, opts?: RmarkOptions): Promise<Rmark> };
```
- `init` 流程（`core.ts`）：① `opts = normalizeOptions`；② `!('gpu' in navigator) && !cpuFallback` → throw；③ `wasm = await load()`；④ 建 canvas（`tabIndex=0`，`cssText = 'width:100%;height:100%;display:block;outline:none;user-select:none;touch-action:none'`，`cursor: text`），append 到 container；⑤ `dpr = devicePixelRatio || 1`，`rect = container.getBoundingClientRect()`；`try { mw = await wasm.create_wasm_markdown(canvas, modeCode, themeSpec(theme), dpr, progressive==='idle', showFrontmatter, showHtmlBlocks); cpu = false } catch (e) { if (!cpuFallback) throw e; console.info('[rmark] WebGPU unavailable, using CPU fallback'); mw = await wasm.create_wasm_markdown_cpu(..., 8_000_000); cpu = true }`；⑥ `mw.setScaleFactor(dpr)`（先于尺寸，与 rword 同序）→ `mw.handleResize(rect.width, rect.height)`；⑦ 字体：`fontSlices !== null` → `new FontRuntime({ manifests, includeDefaultNoto: !!includeDefaultNoto /* 显式传，运行时默认 true */, preloadCommon, onFontError })`，`await ready()`（失败 → `onFontError({family:'', message})`，继续）；`fonts` 数组顺序 `registerFont`；⑧ 接 7 个回调（`deferCb`；`onLayoutComplete` 用 `macroDeferCb`）；⑨ 绑 DOM 监听（见下）；⑩ `kick()`，返回实例。
- DOM 监听（全部 `{ signal }`）：canvas `pointerdown`（`preventDefault`；`focus({preventScroll:true})`；`setPointerCapture`；`handlePointerDown(e.button, x, y, shift, ctrl||meta, alt, meta, e.detail)`，坐标 = `clientX - rect.left` CSS px）；`pointermove`（`handlePointerMove`）；`pointerup`（`handlePointerUp`，释放捕获）；`wheel`（`{ passive: false }`，`preventDefault`，`ctrlKey` 时只阻止不滚动，否则 `handleMouseScroll(dx, dy)` = `wheelToCssPixels`）；`keydown`（Ctrl/Cmd+A、方向键、PageUp/Down、Home/End → `handleKeyDown` + `preventDefault`，其余放行）；`copy`（有选区时 `clipboardData.setData('text/plain', selectedText())` + `setData('text/markdown', selectedSource())` + `preventDefault`）；`ResizeObserver(container)` → `resize()`；`matchMedia(\`(resolution: ${dpr}dppx)\`)` change → `resize()` 并重新监听；`document.visibilitychange`（hidden → 取消 rAF/定时器；visible → kick）；`window.focus` → kick。
- `resize()`：`rect = container.getBoundingClientRect()`；`dpr` 变化 → `setScaleFactor(dpr)`；`handleResize(rect.width, rect.height)`；kick。canvas 后备存储尺寸由 Rust 侧（wgpu surface / CPU target）拥有，SDK 不设 `canvas.width`。
- 渲染循环：`ensureRaf` → `loop`：`next = mw.render_frame()`；`y = mw.scrollPosition()[1]`，与上次不同 → `onScrollChange(y)`（延迟）；`scheduleNext(next)`。`kick()` = `inLoopTick` 时忽略，否则 `ensureRaf()`。`mw` 用 `withKick(mw, kick)` 包一层。
- `loadSource(text)`：`mw.loadSource(text)`；`kick()`；`void ensureFonts({ runtime, wasm: mw, codepoints: codepointsOf(text), families: theme 字族名, kick })`（`fontSlices` 为 null 时跳过）；非 CPU → `void ensureImages({ urls: mw.imageUrls(), ... })`；返回一个在下一帧 `render_frame` 后 resolve 的 Promise。
- `destroy()`：取消 rAF/定时器、`abort.abort()`、移除 canvas、`destroyed = true`。

- [ ] **Step 1: 写失败测试（vitest + jsdom，`wasm` 用最小 mock 对象）**
`__tests__/loop.test.ts`：
```ts
it('scheduleNext: 0 → raf, >0 → timer(ms), -1 → stop, 其它 → warn 一次 + stop', () => { /* 四个 Scheduler 桩记录调用 */ });
it('withKick kicks every method except render_frame', () => { /* 计数 proxy：loadSource → kick+1；render_frame → 不 kick */ });
it('deferCb runs after the sync call returns; macroDeferCb after a macrotask', async () => { /* 顺序数组 + await Promise.resolve() / setTimeout 0 */ });
```
`__tests__/options.test.ts`：
```ts
it('defaults: rendered/light/idle, cpuFallback true, fontSlices zero-network (includeDefaultNoto false, manifests [])', () => { const o = normalizeOptions(); expect([o.mode, o.theme, o.progressive, o.cpuFallback]).toEqual(['rendered', 'light', 'idle', true]); expect(o.fontSlices).toEqual({ manifests: [], includeDefaultNoto: false, preloadCommon: true }); });
it('themeSpec / modeCode / codepointsOf', () => { expect(themeSpec('dark')).toBe('dark'); expect(JSON.parse(themeSpec({ sizes: { base: 18 } as any })).sizes.base).toBe(18); expect(modeCode('source')).toBe(1); expect(codepointsOf('aä中a')).toEqual([97, 228, 20013]); });
it('wheelToCssPixels: pixel passthrough, line ×16, page × 0.875h', () => { /* 三个 deltaMode */ });
```
`__tests__/fontFlow.test.ts`：
```ts
it('registers each slice with family key and first-of-family display name; kicks per slice', async () => { /* mock runtime: selectInitial → plan；ensure yields 3 片（两片同族）；mock wasm 记录 registerFontSlice 参数；断言 display 只在族首片传入，kick 调用 3 次 */ });
it('a failing slice reports through onError and continues', async () => { /* 第二片 throw → onError 一次，第三片仍注册 */ });
```
`__tests__/imageFlow.test.ts`：
```ts
it('resolves relative urls against base, reports pending → ready/failed, kicks on success', async () => { /* loader 对 'b.png' 返回字节、对 'x' 返回 null；断言 onState 序列与 provideImage 调用 */ });
```
`__tests__/outline.test.ts`：
```ts
it('activeHeading picks the last heading at or above the viewport top (+80px)', () => { /* 三个标题 rectOf y = -500 / -20 / 300 → 索引 1 */ });
```
- [ ] **Step 2: `cd crates/web-view/sdk && npm install && npx vitest run`** — Expected: FAIL（模块不存在）
- [ ] **Step 3: 实现 `src/*.ts`、`types.ts`、`index.ts`（`export const Rmark = createRmark(() => import('./wasm/rmark_web_view.js'))` + `export type * from './types'`）、`index.view.ts`（同上但 `./wasm-view/...`）**
- [ ] **Step 4: `npx vitest run && npx tsc --noEmit`** — Expected: PASS（`index.ts` 的动态 import 在 `wasm/` 尚不存在时 tsc 会报 TS2307——此时先跑 Task 7 的 wasm 构建再回来；或把 `wasmTypes.ts` 作为该模块的声明：在 `src/wasmTypes.ts` 里 `declare module './wasm/rmark_web_view.js'` 的路径相对入口文件不同，故采用前者：先构建 wasm）
- [ ] **Step 5: Commit** — `feat(sdk): Rmark core—init with CPU fallback, render loop, input, fonts, images`

---

### Task 7: SDK 打包与双入口构建

**Files:**
- Create: `crates/web-view/sdk/build.mjs`、`crates/web-view/sdk/{.npmignore,.gitignore,README.md}`、`crates/web-view/sdk/examples/typecheck-consumer.ts`（两入口的消费者类型检查，不入发布）
- Modify: `crates/web-view/sdk/package.json`、`tsconfig.json`

**Interfaces:**
- `package.json`：`name = "@office-rs/rmark"`，`type = "module"`，`main/module/types → ./dist/index.js|.d.ts`，`exports`: `"."` → `{ types: ./dist/index.d.ts, import: ./dist/index.js, default: ./dist/index.js }`、`"./view"` → `./dist/index.view.*`；`files: ["dist/"]`；scripts：`build:wasm` = `wasm-pack build --target web --out-dir sdk/wasm --profile release-wasm ..`，`build:wasm:view` = 同上加 `--no-default-features`、`--out-dir sdk/wasm-view`，`build` = `node build.mjs`，`test` = `vitest run`；`dependencies: { "@office-rs/font-runtime": "^1.0.2" }`；devDeps：`typescript ~5.6.3`、`vitest ^2.1.9`、`jsdom ^25`、`@types/node`。
- `build.mjs`（移植 rword 并扩展）：`--wasm` 强制重建；步骤：① 完整 wasm-pack → `sdk/wasm/`；② `--no-default-features` → `sdk/wasm-view/`；③ 清 `dist/`；④ `npx tsc`；⑤ 复制 `wasm/rmark_web_view*` → `dist/wasm/`、`wasm-view/rmark_web_view*` → `dist/wasm-view/`；⑥ 校验 `REQUIRED_DIST_FILES`（index/index.view 的 js/d.ts、types、src/*、两套 wasm 的 js/d.ts/wasm）。
- `tsconfig.json`：与 rword 同（ES2020 / ESNext / bundler / declaration / `rootDir: "."` / strict），`include: ["index.ts", "index.view.ts", "types.ts", "src/**/*.ts"]`，`exclude: ["__tests__", "examples"]`。
- `README.md`（SDK）：标题、浏览器要求（WebGPU Chrome/Edge 113+；无 WebGPU 自动 CPU 回退）、Quick start（两入口各一段：只渲染 `import { Rmark } from '@office-rs/rmark/view'`、将来可编辑 `'@office-rs/rmark'`）、选项表、回调表、Fonts（默认零网络；三通道：`includeDefaultNoto` opt-in / vite 插件 + npm 资产包 / 自切片清单；`fonts` 整字体通道）、CPU 回退说明（图片占位、8M 像素上限）、License。

- [ ] **Step 1: 写 `package.json` / `tsconfig.json` / `build.mjs` / 忽略文件**
- [ ] **Step 2: `npm run build`** — Expected: `dist/` 含 `index.js`、`index.view.js`、`types.d.ts`、`src/`、`wasm/`（4 文件）、`wasm-view/`（4 文件）；校验通过
- [ ] **Step 3: 消费者类型检查**：`examples/typecheck-consumer.ts` 同时 `import { Rmark } from '@office-rs/rmark'` 与 `'@office-rs/rmark/view'`（`paths` 映射到 `dist/*.d.ts`），`npx tsc --noEmit -p examples/tsconfig.json` — Expected: PASS；`Rmark.init(el, { mode: 'source' })`、`(await Rmark.init(el)).loadSource('# hi')`、`hitTest(1, 2)` 类型正确
- [ ] **Step 4: `npx vitest run`（Task 6 的测试在真 wasm 存在下仍 PASS）**
- [ ] **Step 5: Commit** — `build(sdk): @office-rs/rmark package with full and /view entries`

### Task 8: `rmark-web-app` 参考宿主（Vite + Vue 3）

**Files:**
- Create: `crates/web-app/{package.json, vite.config.ts, vitest.config.ts, tsconfig.json, env.d.ts, index.html, AGENTS.md, README.md}`、`crates/web-app/public/{sample.md, favicon.ico}`、`crates/web-app/src/{main.ts, App.vue}`、`crates/web-app/src/styles/{base.css, theme.css}`、`crates/web-app/src/composables/useRmark.ts`、`crates/web-app/src/components/{MarkdownView.vue, OutlinePane.vue, TopBar.vue, StatusBar.vue, CopyCodeButton.vue, DropOverlay.vue}`、`crates/web-app/src/lib/{loadSource.ts, outlineTree.ts, hostTheme.ts}`、`crates/web-app/src/config/fonts.ts`、`crates/web-app/src/__tests__/{loadSource,outlineTree}.spec.ts`
- Modify: `.gitignore`（`crates/web-app/node_modules/`、`crates/web-app/dist/`、`crates/web-app/test-results/`）

**Interfaces:**
- `package.json`：`name = "rmark-web-app"`，`private`，`"type": "module"`；scripts：`build:sdk` = `node ../web-view/sdk/build.mjs --wasm`、`dev` = `vite`、`build:pages` = `vite build --base=/rmark/`、`type-check` = `vue-tsc --noEmit`、`test` = `vitest run`、`smoke:nogpu` = `node scripts/smoke-nogpu.mjs`；deps：`"@office-rs/rmark": "file:../web-view/sdk"`、`"@office-rs/font-runtime": "^1.0.2"`、`"@office-rs/fonts-notosans": "^1.0.0"`、`"@office-rs/fonts-notosanscjksc": "^1.0.0"`、`vue ^3.5`；devDeps：`@vitejs/plugin-vue`、`vite ^6`、`vitest ^2`、`vue-tsc`、`typescript ~5.6.3`、`happy-dom`、`@types/node`（冒烟脚本的依赖按 Task 9 移植结果补充）。
- `vite.config.ts`：`plugins: [vue(), rwordFonts({ families: ['notosans', 'notosanscjksc'] })]`（`rwordFonts` 来自 `@office-rs/font-runtime/vite`，虚拟模块名沿用 `virtual:rword-fonts`）；`resolve.alias['@office-rs/rmark'] = resolve(__dirname, '../web-view/sdk/index.ts')`（dev 直译 SDK 源码）；`optimizeDeps.exclude: ['@office-rs/rmark', '@office-rs/font-runtime']`；`worker: { format: 'es' }`；`build.target: 'es2022'`；`server: { port: 8090, strictPort: true, fs: { allow: ['../..'] } }`（**8090**，避开 rword 的 8080 僵尸进程坑）。
- `src/config/fonts.ts`：`export const FONT_SLICES = { manifests: [manifestUrl /* virtual:rword-fonts */], includeDefaultNoto: false }`（通道 2：插件把 npm 资产包发射为站点静态资源，Pages 演示不碰 CDN）。
- `src/lib/loadSource.ts`：
```ts
export type LoadRequest = { kind: 'url'; url: string } | { kind: 'text'; name: string; text: string } | { kind: 'sample' };
export function resolveInitialLoad(search: string): LoadRequest;                 // ?url= → url；否则 sample
export function loadRequestToText(req: LoadRequest, fetchImpl = fetch): Promise<{ name: string; text: string }>;   // sample → fetch(`${BASE_URL}sample.md`)；url → fetch（非 ok 抛带状态码的错误）；text 直返
export function droppedMarkdown(files: File[]): File | null;                       // 首个 .md/.markdown，无则 null
```
- `src/lib/outlineTree.ts`：`export interface OutlineNode { item: OutlineItem; children: OutlineNode[] }`、`export function buildOutlineTree(items: OutlineItem[]): OutlineNode[]`（按 level 栈式嵌套，level 跳跃时按最近更小 level 挂载）、`export function activeHeading(items, rectOf, scrollTop): number`（直接 re-export SDK 的 `outline.ts` 同名函数）。
- `src/lib/hostTheme.ts`：`export function applyHostTheme(mode: 'light' | 'dark'): void`（`document.documentElement.dataset.theme = mode`；`theme.css` 按 `[data-theme='dark']` 切换 CSS 变量）。
- `src/composables/useRmark.ts`：`init(root: HTMLElement): Promise<void>`（`Rmark.init(root, { fontSlices: FONT_SLICES, progressive: 'idle', onLinkClick: t => t.kind === 'url' && window.open(t.url, '_blank', 'noopener'), onOutlineChange, onSelectionChange, onScrollChange, onLayoutComplete, onImageStateChange })`）；状态：`instance: ShallowRef<Rmark | null>`、`outline: Ref<OutlineItem[]>`、`active: Ref<number>`、`cpuFallback: Ref<boolean>`、`pending: Ref<boolean>`、`selectionLen: Ref<number>`、`error: Ref<string>`；方法：`load(text)`、`setMode`、`setTheme`、`toggleMode`、`toggleTheme`、`selectOutline(index)`（`scrollToAnchor(items[index].id)`）。
- `src/components/MarkdownView.vue`：根 `<div ref="root" class="view-root">`（`position: relative; flex: 1; min-width: 0; min-height: 0`），挂 `useRmark().init(root)`；宿主自己在 canvas 上监听 `pointermove` 做 `CopyCodeButton` 定位（`hitTest(x, y)` → `codeBlockSourceAt(offset)` 有值 → 按钮显示在 `rectOf(offset).y - 8`、右侧 16 px）；错误态显示 `error`；加载态显示 "Loading…"；DEV 下 `window.__rmark = instance`。
- `src/App.vue`：布局 = `TopBar` + 主体（`OutlinePane` 侧栏 260 px + `MarkdownView`）+ `StatusBar` + `DropOverlay`。启动：`resolveInitialLoad(location.search)` → `loadRequestToText` → `instance.loadSource(text)`；文件名进 `document.title`。`TopBar`：模式切换（`toggleMode`）、主题切换（`toggleTheme` + `applyHostTheme`）、"打开 .md"（隐藏 `<input type=file accept=".md,.markdown">`）、URL 输入 + 加载（失败 toast）。拖放 `.md` → `loadSource`。`StatusBar`：`revision`、选区字符数、`CPU 回退` 徽标（`cpuFallback`）、`排版中…`（`pending`）。

- [ ] **Step 1: 写失败测试**
`src/__tests__/loadSource.spec.ts`：
```ts
it('?url= wins; otherwise sample', () => { expect(resolveInitialLoad('?url=https://x/a.md')).toEqual({ kind: 'url', url: 'https://x/a.md' }); expect(resolveInitialLoad('')).toEqual({ kind: 'sample' }); });
it('url fetch failure carries the status; text passes through', async () => { /* fetchImpl 返回 ok:false,status:404 → reject 含 "404"；{kind:'text'} 原样返回 */ });
it('droppedMarkdown picks the first .md/.markdown or null', () => { /* 三个 File 桩 */ });
```
`src/__tests__/outlineTree.spec.ts`：
```ts
it('nests by level and tolerates level jumps', () => { /* items levels [1,2,3,1,3] → 根 2 个；根[0] 有 1 个子(2)，其下 1 个子(3)；根[1] 下直接挂 level 3 */ });
it('activeHeading follows the viewport top', () => { /* 同 SDK 测试的夹具，经 re-export 调用 */ });
```
- [ ] **Step 2: `cd crates/web-app && npm install && npx vitest run`** — Expected: FAIL
- [ ] **Step 3: 实现全部文件；生成 lockfile 后检查 `grep -c "rsproxy\|npmmirror" package-lock.json`（以及 sdk 的 lockfile）必须为 0——runner 访问不到开发机镜像；不为 0 则用 `npm install --registry=https://registry.npmjs.org` 重生成**
- [ ] **Step 4: `npx vitest run && npm run type-check`** — Expected: PASS
- [ ] **Step 5: 手工验收（Chrome，WebGPU）**：`npm run build:sdk && npm run dev` → 打开 `http://localhost:8090/`：示例文档渲染、TOC 点击滚动且高亮随滚动变化、模式/主题切换、打开本地 .md、拖放 .md、`?url=` 加载、代码块 hover 出现复制按钮且复制内容正确、Ctrl+A / 拖选 / Ctrl+C（粘贴到别处得到文本与 markdown 两种风味）、DevTools 设备模拟 DPR=2 下文字清晰、控制台无错误。任一不过即修，不进入下一步
- [ ] **Step 6: Commit** — `feat(web-app): Vue 3 reference host with outline, mode/theme toggles, open/drop/url loading`

---

### Task 9: 无 GPU 冒烟、Pages 部署、工作流

**Files:**
- Create: `crates/web-app/scripts/smoke-nogpu.mjs`、`.github/workflows/deploy-pages.yml`、`.github/workflows/nogpu-smoke.yml`
- Modify: `crates/web-app/package.json`（冒烟脚本依赖）、`crates/web-app/AGENTS.md`

**Interfaces:**
- `smoke-nogpu.mjs`（移植 `D:/code/rword/crates/web-app/scripts/smoke-nogpu.mjs`，去掉 rword 专有断言）：① `vite preview`（先 `npm run build`，严格端口，用完即关）；② 以 `--disable-gpu --remote-debugging-port=0 --user-data-dir=<tmp> --headless=new` 启动 Chrome（`CHROME_PATH` 环境变量；默认 Windows `C:/Program Files/Google/Chrome/Application/chrome.exe`、Linux `/usr/bin/google-chrome`）；③ CDP 连接，收集 console；④ 导航，等待标记 `[rmark] WebGPU unavailable, using CPU fallback` 且**没有** `Failed to initialize`；⑤ 等 `window.__rmark` 出现并 `loadSource` 完成（preview 是生产构建，`__rmark` 钩子改为 `?dev=1` 时也挂载）；⑥ `Page.captureScreenshot` 取 canvas 区域像素，断言 ≥ 3 种不同颜色；⑦ 失败 → 退出码 1 + 原因。
- `deploy-pages.yml`（手动 dispatch；`permissions: pages: write, id-token: write`；`concurrency: pages`）：`dtolnay/rust-toolchain@stable` + `wasm32-unknown-unknown`；`jetli/wasm-pack-action@v0.4.0`；apt `libfontconfig1-dev libfreetype6-dev`；`actions/setup-node@v4`（node 22）；`npm ci` 于 `crates/web-view/sdk` 与 `crates/web-app`；`cd crates/web-app && npm run build:sdk`（两套 wasm）；`cargo xtask wasm-size`（体积棘轮在 CI 把门）；`npm run build:pages`；`actions/upload-pages-artifact@v3`（`crates/web-app/dist`）；`actions/deploy-pages@v4`。注释写明：lockfile 必须指向公共 registry。
- `nogpu-smoke.yml`（`push.tags: v*` + dispatch；`timeout-minutes: 30`）：同套环境 + `CHROME_PATH=/usr/bin/google-chrome`，`npm run smoke:nogpu`。

- [ ] **Step 1: 移植冒烟脚本；本机 `npm run smoke:nogpu`** — Expected: 退出码 0，输出包含 `colors>=3` 与标记行
- [ ] **Step 2: 写两个 workflow；用 `act` 不可用时至少做 YAML 语法检查（`node -e "require('js-yaml')..."` 或 `python -c "import yaml..."`）并把每个 `run:` 命令在本机按顺序跑一遍**（`npm ci` 两处、`build:sdk`、`cargo xtask wasm-size`、`build:pages`、`smoke:nogpu`）— Expected: 全部退出码 0
- [ ] **Step 3: Commit** — `ci: Pages deploy and no-GPU smoke workflows; smoke script`

---

### Task 10: wasm 体积基线落定

**Files:**
- Modify: `xtask/wasm-size-baseline.txt`、`docs/design/perf-baseline.md`

- [ ] **Step 1: 干净重建两套 wasm**：`cd crates/web-view/sdk && rm -rf wasm wasm-view && npm run build:wasm && npm run build:wasm:view` — Expected: 两个 `rmark_web_view_bg.wasm`
- [ ] **Step 2: `cargo xtask wasm-size --record` → `cargo xtask wasm-size`** — Expected: 基线写入 `full`/`view` 两行；check 为 `wasm-size: ok`
- [ ] **Step 3: 若 `full > 9_687_331`：停下报告，不调预算。** 排查顺序：syntect 是否误开了 `default-syntaxes`/`default-themes`、two-face 语法集是否用了 `extra` 而非精简集、`image` 是否带了未用格式、`wasm-opt` 是否生效（`[package.metadata.wasm-pack.profile.release]`）。缩减后重跑 Step 1–2
- [ ] **Step 4: 在 `perf-baseline.md` 记录两组数字（原始字节 + brotli 后字节，`npx brotli-cli` 或等价工具）与日期、命令、`view` 与 `full` 的差值** — 期望 `view ≤ full`
- [ ] **Step 5: Commit** — `chore(xtask): pin wasm size baseline`

---

### Task 11: 文档审计

**Files:**
- Create: `crates/web-view/README.md`、`crates/wasm-digest/README.md`、`docs/design/02-web-sdk-and-adapters.md`
- Modify: `crates/web-app/README.md`、`crates/web-app/AGENTS.md`、`README.md`（根：Live Demo 段 `https://office-rs.github.io/rmark/`、浏览器要求、Web Quick Start 两入口、状态更新为"Phase 1 内核 + Web 线已落地，native 适配线进行中"）、`AGENTS.md`（Commands：SDK 构建/测试、web-app dev/type-check/smoke；Task Routing 加 `docs/design/02`；Gotchas：8090 端口、lockfile registry、wasm 产物不入库、CPU 实例图片占位）

- `docs/design/02-web-sdk-and-adapters.md`（中文，≤120 行）：SDK 分层（TS 做 IO/事件/字体，Rust 做渲染/组件）、`render_frame` 按需调度契约、WebGPU 探测顺序与 CPU 回退（整视口光栅、像素上限、图片占位）、字体三通道与"默认零网络"、双入口 `.`/`./view`、输入与复制（canvas 焦点、`copy` 事件两风味）、DPR 在重放时施加、node 侧摘要对账、与 rword web 线的差异清单（无 IME 层、无页缓存、无 zoom、ResizeObserver）。

- [ ] **Step 1: 写/改上述文档；`AGENTS.md` ≤ 150 行**
- [ ] **Step 2: 全量验证**：`cargo test -j 2 --workspace --exclude rmark-web-view --exclude rmark-wasm-digest && cargo test -p rmark-web-view && cargo xtask layers && cargo xtask ratchet && cargo xtask wasm-size && node tools/digest-check.mjs && cd crates/web-view/sdk && npx vitest run && cd ../../web-app && npm run type-check && npm test && npm run smoke:nogpu` — Expected: 全绿
- [ ] **Step 3: Commit** — `docs: web line READMEs, design article 02, AGENTS routing`

---

## 自检记录

**Spec 覆盖**：§5.13 web 线 → Task 3–8；§5.14 双入口 → Task 7；§6.1 wasm 侧摘要 → Task 2；§3 wasm 体积门 → Task 1/10；§3 字体交付（web 侧）→ Task 6/8；附录 C-1…C-11 → 依次落在 Task 6/8（C-1）、Task 3（C-2、C-4）、Task 4（C-3）、Task 7（C-5）、Task 6（C-6、C-7）、Task 2（C-8）、Task 1/10（C-9）、Task 11（C-10 记录为已知限制）、Task 1（C-11）。

**类型一致性**：Task 5 的每个 `js_name` 与 Task 6 `wasmTypes.ts` 的方法名一一对应（`loadSource / revision / layoutPending / isCpuFallback / outline / scrollToAnchor / scrollToSource / scrollPosition / visibleSourceRange / hitTest / rectOf / codeBlockSourceAt / selection / setSelection / selectAll / selectedText / selectedSource / codepoints / imageUrls / provideImage / setTheme / setMode / handlePointerDown / handlePointerUp / handlePointerMove / handleMouseScroll / handleKeyDown / handleFocusGained / handleFocusLost / registerFont / registerFontSlice / render_frame / handle_resize / setScaleFactor`）；JSON 形状（`{offset, block, link}`、`{x, y, width, height}`、`{kind: …}`）在 Task 3 构造器与 Task 6 `types.ts` 两处一致；`create_wasm_markdown` 的 7 个扁平参数在 Task 3 与 Task 6 ⑤ 的调用顺序一致。

**Review Focus 落点**：零尺寸容器 → Task 3 `resize` 0 守卫 + Task 6 `resize()` 以 container 为准、RO 首回调修正；DPR 变化 → Task 6 `matchMedia` 重监听 + Step 5 的 DPR=2 清晰度验收（若模糊，退路是附录 C-2 的替代方案：在 component 按 `scale_factor` 缩放主题——需改内核，留作明确记录的回退）；adapter 成功而 surface/device 失败 → Task 3 顺序契约 + Task 6 ⑤ 的 `catch` 回退；大量新码点 → Task 6 `ensureFonts` 流式注册 + kick；回调内同步调用 → Task 6 `deferCb` / `macroDeferCb` + 测试。

**留给实现者的**：`smoke-nogpu.mjs` 移植后所需 CDP 客户端依赖；`FontRuntime` 是否公开合并清单（决定 `display_name` 的来源路径）；brotli 测量工具；`CopyCodeButton` 的精确定位像素；web-app 的 CSS 细节。