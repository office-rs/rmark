# Web SDK 与适配器（02）

> Plan B（2026-12-30）落地后的 web 线设计文档。spec 权威：§5.13（adapter 线）、
> §5.14（/view 构建）、§6.1（wasm 侧摘要）、附录 C（web 线决议）。本文是稳定文档，
> 讲"为什么这么接"；实现细节见 `crates/web-view/AGENTS.md`。

## 分层：TS 做 IO/事件/字体，Rust 做渲染/组件

```
浏览器
  ├─ @office-rs/rmark（TS SDK）        ← DOM 监听、字体切片流、图片加载、渲染循环调度
  │    └─ rmark_web_view(_bg).wasm     ← rmark-web-view：事件翻译 + 呈现 target
  │         └─ rmark-component         ← 内核（排版、选区、回调）——native 同一份
  └─ GPU：WebGPU（vello 重放）或 vello_cpu（整视口软光栅）
```

SDK 拥有 DOM（`AbortController` 一次摘除）与网络（字体/图片）；内核永不触碰 DOM。
适配器（rmark-web-view）只做三件事：JS 词表 → 内核事件、Scene → GPU/软光栅、内核回调 →
JS 槽位。

## render_frame 按需调度契约

`WasmMarkdown.render_frame() -> 0 | ms | -1` 是内核 `FrameNeed` 的融合（rword 同款）：
0 = 立即再来一帧，>0 = 毫秒后需要，-1 = 挂起直到外部事件。SDK 侧：

- `withKick` Proxy：除 `render_frame` 外任何方法调用后 kick 一帧——改动无需记得手动唤醒循环；
- `visibilitychange → hidden` 必须把循环归零（取消 rAF 与定时器），恢复可见时 kick 一次；
- 回调一律延迟：普通回调微任务，`onLayoutComplete` **宏任务**——微任务可能在
  wasm→JS→wasm 导出三明治内排空（rword 2026-10-27 事故），重入会撞 RefCell panic。

## WebGPU 探测顺序与 CPU 回退

工厂顺序契约（附录 C-4）：先 `request_adapter`，成功后才 `create_surface`（一张 canvas
终身只能绑一种 context——先绑再探会饿死 CPU 回退），再 `request_device`、configure、
blit pipeline、vello Renderer。**任何一步失败都返回 Err**：`create_surface` 之前的失败
canvas 仍是处女，SDK 在同一张 canvas 上取 2d context 走 CPU 回退；之后的失败
（device/pipeline/renderer）canvas 已被绑定，SDK 的 catch 会移除旧 canvas、在**新元素**
上回退（`create_wasm_markdown_cpu`）。

CPU 回退（附录 C-3）：vello_cpu 整视口光栅；8M 像素上限，超限按 `capped_raster_size`
降采样光栅后 `drawImage` 放大回满画布（轻微模糊胜过消失）；图片在 CPU 实例上不加载
（vello_cpu 不能画 image brush），块保持占位框；失败按 `frame_failures` 限流告警且返回
`true`（不让组件空转重试）。

## 字体：三通道与"默认零网络"

SDK 默认 `fontSlices: { manifests: [], includeDefaultNoto: false }`——裸 `init` **零网络**
（附录 C-1，推翻 spec §3 的"CDN 默认"）。三条通道一族一通道：

1. CDN opt-in：`includeDefaultNoto: true` 才连 jsDelivr；
2. vite 插件 + npm 资产包（参考宿主走这条，Pages 演示自托管）；
3. 自切片清单（`fontSlices.manifests`）。

整字体走独立 `fonts` 通道（`{url}` / `{data}`，首帧前顺序注册）。切片流按文档码点
`selectInitial` 规划、`ensure` 流式到达、每片 `registerFontSlice` + kick 重排——首帧不等
字体，迟到切片后台补齐。`ready()` 返回合并清单，族首片携带 `displayName` 锚定。

已知限制（附录 C-10）：三条通道没有等宽字族，代码块暂用正文字体渲染。

## 双入口 `.` / `./view`

同一份 TS（`src/core.ts` 共享），入口只决定加载哪份 wasm：`wasm/`（完整）与
`wasm-view/`（`--no-default-features`）。一期两者内容一致（`editing` 是二期 feature），
形态从一期落地——浏览器只 fetch 被 import 的那份；体积双线进 `cargo xtask wasm-size`。

## 输入与复制

canvas 自持键盘焦点（`tabIndex=0`，无 IME 透明层——只读）；SDK 只转发内核认识的键
（Ctrl/Cmd+A、方向键、PageUp/Down、Home/End），其余放行给浏览器。复制走 canvas 的
`copy` 事件：`text/plain`（可见文本）+ `text/markdown`（原始源码）两种风味。指针坐标
全部 CSS px（`ctrl` 参数 = `ctrlKey || metaKey`，内核 Modifiers 无 meta 字段）。

## DPR 在重放时施加

内核永远在 CSS px 工作；canvas 后备存储与 GPU surface 是设备 px（CSS × dpr）。
`setScaleFactor(dpr)` 把比例交给适配器，重放时 `replay_transformed(Affine::scale(scale))`
一次施加；`MarkdownConfig.scale_factor` 存而不用（留给二期 zoom）。DPR 变化由
`matchMedia('(resolution: Ndppx)')` 监听触发 `resize()` 重设并重新挂监听。

## node 侧黄金摘要对账

`rmark-wasm-digest`（`--target nodejs`）+ `tools/digest-check.mjs` 把 12 个 golden 夹具
在 wasm32 上重算并与 native 基线对账（CI `digest-wasm` job）。**漂移是平台浮点的发现，
不是重基线**——脚本没有 `--update`。落地记录：12 夹具 × 2 模式全部 PASS（2026-12-30）。

## 与 rword web 线的差异清单

| rword 有 | rmark 没有 | 原因 |
|---|---|---|
| IME 透明层（EditContext） | 无 | 只读一期无编辑 |
| 页位图缓存（PageRasterCache）+ zoom 手势 | 无 | rmark 无"页"概念；DPR 是重放 scale |
| note_state（zoom/font_gen/render_gen 喂入） | 无 | 无缓存键需要 |
| draw_layers 分层呈现 | 只有 draw_scene | 无页位图与 overlay 层 |
| ResizeObserver + window.resize | ResizeObserver + matchMedia(resolution) | 容器被侧栏改变（附录 C-6） |
| size()/SceneLayers 协议面 | 只有 draw_scene | rmark RenderTarget 协议更小 |
| 商业字体切片/系统字体通道 | Noto 三通道 | 家族字体资产现状（附录 C-10） |
