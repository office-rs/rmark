# 原生适配线（xilem / gpui）

> Plan C（2026-12-30）落地后的稳定文档。设计权威：spec §5.13 + 附录 D。
> 移植参照：rword 同名两线（只读参照仓库）；差异见文末清单。

## 两条线，一个契约

两条原生线是对同一个 `rmark-component` 门面的两种平台绑定，共享的契约：

```
rmark-component (MarkdownComponent)
        ▲                        ▲
rmark-xilem-view          rmark-gpui-view
MarkdownWidget+markdown()   MarkdownGpuiView+GpuiMarkdownHandle
        ▲                        ▲
rmark-xilem-app           rmark-gpui-app（参考宿主，仅 UI 策略）
```

- 坐标一律**逻辑 px**；内核 `scale_factor` 恒 1.0（D-4）——窗口显示缩放
  由平台在绘制期施加，滚轮 `PixelDelta` 除以 `ctx.scale_factor()`。
- 帧循环**按需**（D-1）：触碰点（事件 / 焦点 / 命令）结束时 `request_paint_only`
  / `cx.notify`；`render()` 之后 `needs_frame() != None` 才请求下一帧。
  没有光标闪烁（只读），空闲时两线都不耗帧。
- 只读面（D-5）：`accepts_text_input = false`（masonry）/ 无 IME 注册
  （gpui）；无粘贴、无 zoom（ctrl+滚轮直接吞掉）；Ctrl/Cmd+C 由 adapter
  拦截写**纯文本**。
- 链接：`Url` 交宿主打开（`on_link_click` / `LinkClick` 事件），
  `Anchor`/脚注由组件内部滚动，永不出 adapter。

## xilem 线：命令队列 + 零胶水重放

`rmark-xilem-view`（crates/xilem-view）：

- `MarkdownWidget`（masonry Widget，`Action = MarkdownWidgetAction`）。
  渲染零胶水（D-2）：`component.render(&mut PainterTarget)` 一步完成布局
  + 建 Scene + `Painter::replay`——masonry 自带 imaging 重放器，adapter
  不碰 vello。
- 宿主→widget：`MarkdownCommand` 队列（`Component(闭包)` / `Copy`），
  视图 `rebuild` 时排水进 `MarkdownWidget::with_component`。
- widget→宿主：七个组件回调进 `pending` 列表，每个触碰点 `flush_actions!`
  排空成 masonry actions；`PointerCursorChanged` 在 widget 内消费
  （驱动指针图标），不出给宿主。
- 拖选越界：`ctx.capture_pointer()` 让 Move/Up 在松开前持续送达。
- 零尺寸守卫：父容器给 <1px 时不更新内核视口（保留上次尺寸）。

## WakeHub：后台线程到事件循环的唤醒（Plan F，G-1/G-6）

xilem 线的适配 pin 藏掉了 winit 的 `EventLoopProxy`——宿主拿不到代理，
而 `needs_frame` 只能在触碰点内表达"很快要一帧"，带不了**不定时的**
外部触发：watcher 的回调在轮询线程上随时到来。Plan F 给
`rmark-xilem-view` 加了 `WakeHub` / `wake_hub` 面：宿主 `WakeHub::new()`
后经 `markdown(…).wake_hub(hub)` 交给视图，视图 `build` 时把
`Arc<dyn RawProxy>` 加自己的 id path 装进 hub；此后任何线程调
`hub.wake()` 都沿代理向该视图发 `MarkdownWidgetAction::Wake` → 下一轮
app_logic rerun。事件循环退出后 hub 变惰性（`wake` 返回 false）。两个
消费方（都在 xilem 宿主）：watcher 轮询线程（外部修改流）与自动保存
心跳线程（`spawn_heartbeat`：armed 时每 500 ms wake 一次）。gpui 线不
需要它——宿主拿得到 `cx`，心跳经 `cx.spawn` + `timer` 自行唤醒。

## gpui 线：两半 PaintSink + 直接 Entity

`rmark-gpui-view`（crates/gpui-view）：

- `GpuiSink` 两半（D-3）：录制半把 imaging draws 翻译成可回放的
  `PaintCmd`（clip 栈按命令相交、仿射烘进几何、无窗口可单测）；重放半
  `paint_quad/path/glyph/image` 上屏，字体经 `FontCache`
  （blob Arc 身份键 + ttf-parser 读 name 表取 family/weight/italic）。
- **faux bold**：内核用 `font_embolden` 表达合成粗体；gpui 的
  `paint_glyph` 无加粗参数，sink 把非零 embolden 转成**第二条偏移
  Glyph 命令**（rword 是 IR 双绘，rmark 是单 run + embolden——这是两线
  之间唯一一处每字形行为差异）。
- 图片：组件给的是**已解码 RGBA8 像素**（`provide_image` 解码），sink
  换 BGRA 构造 `RenderImage`（blob Arc 身份做缓存键，不做二次解码）。
  虚线 / 组 / 模糊矩形一次性 degrade 日志后跳过（`GpuiSink::degraded()`）。
- `MarkdownGpuiView`（Entity + Render）：div 监听器 → `events.rs` 纯函数
  翻译 → `component.handle_event`；`on_mouse_up_out` 用最后视口内位置
  合成 MouseUp（拖选越界仍送达）；元素 `prepaint` 以逻辑 px 喂视口
  （零尺寸守卫）；`paint` 七步：排事件队列 → 记 origin → 焦点迁移 →
  录制 → 排收件箱 → 重放 → `needs_frame` 请求下一帧。
- 宿主→view：无命令队列（D-7），`GpuiMarkdownHandle` 直接 `entity.update`；
  view→宿主：七个回调进 `EventQueue`，`paint` 开头 `cx.emit`。

## 图片收件箱（两线共用，D-6）

`rmark_component::{ImageInbox, InboxImageLoader}`（定义在 component，
两线重导出）：宿主 `ImageLoader::request` 在 `render()` 内被同步调用
（拿不到 `&mut component`），把 `(url, Result<字节>)` 推进共享收件箱；
widget / element 在 render 之后排水喂 `provide_image`，下一帧上屏。
xilem 线在触碰点 flush 时排、并在 paint 的 render 之后补一次排（前者
保证 masonry scene 缓存下的重绘调度，后者让真实宿主的 anim 链提前一帧
上屏）；gpui 线在 paint ⑤ 排。**约束**：内核对每个 url 只请求一次，
读取失败即终态（`Failed` 不重试）——宿主必须在 load 文档**之前**设好
base 目录；事后改 base 不能复活已失败的图片（一期没有重置 API）。

## 参考宿主

两个宿主（`rmark-xilem-app`、`rmark-gpui-app`）只做 UI 策略，不碰
`rmark-layout`（xtask `FORBIDDEN_DEPS` 钉死）：工具条（打开 / 模式 /
主题 / 复制）、大纲侧栏（点击 `scroll_to_anchor`）、状态栏（文件 /
修订 / 选区字符数 / 状态）。打开 `.md` 剥 UTF-8 BOM；图片 base 指向
所打开文件的目录。xilem 宿主启动前做 GPU 预检（拒绝 WARP 软件适配器，
D-9）；gpui 宿主依赖 gpui 自身失败路径。构建门禁：CI `adapter-lines`
job（windows-latest）双线 `cargo check` + `cargo test`——任何触及
`ViewEvent` 语义的内核改动必须过这道门。

## 与 rword 的差异清单

| 项 | rword | rmark（本线） |
|---|---|---|
| 帧循环 | 聚焦即 rAF（光标闪烁） | 按需：`needs_frame()` 驱动（D-1） |
| 焦点语义 | caret 相关 | 有效焦点 = widget∧window，只影响焦点迁移事件 |
| 富剪贴板 | 三风味端口（Windows） | 纯文本（D-5，`text/markdown` 留二期） |
| zoom | ctrl+滚轮 0.25–3.0 | 无（D-5） |
| 打印 / docx / IME | 有 | 无（一期只读范围） |
| faux bold | IR 双绘 | `font_embolden` 单 run → sink 偏移双绘 |
| 图片字节 | 编码 PNG/JPEG，sink 解码 | 已解码 RGBA8，sink 只换 BGRA |
| 虚线 | sink 烘 dash 段 | 一次性 degrade 成实线（renderer 不发虚线） |
| 命令队列 | `WordCommand{Copy,Cut,Paste}` | `MarkdownCommand{Component,Copy}` |
| gpui 宿主打开 | ooxml 解码 | 读文本 + BOM 剥离 |
