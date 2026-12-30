# 编辑内核与源码模式可编辑（Plan D，2026-12-30）

三条适配线（web / xilem / gpui）的**源码模式打字**：`rmark-editor`（第 5 层，
只依赖 std）、组件编辑管线、三线输入/IME/剪贴板接线、SDK `RmarkEditor`。
设计权威：spec §5.12 + §5.14 + 附录 E；本文记录落地形态与取舍。

## 源码即真相下的击键管线

编辑器不持有文本——文本在 `rmark_doc::Source`。每次击键（附录 E-11）：

```
TextEdit → String::replace_range → Source::with_revision（行索引重建）
        → 全量重解析（rmark-parser）→ 源码模式按行重排（Progressive::Off 现已
          正确路由 Mode::Source，见下）→ 场景脏 → 重画
```

`apply()` 是唯一编辑入口（公开、可失败）：非字符边界 / 越界返回 `false`
丢弃编辑——bool 契约就是守卫，内部调用点的偏移都经 `clamp_boundary`
构造，天然落在边界上。

已知代价：全量重解析是毫秒级但非线性（见 perf-baseline 的击键 bench）；
1 MB 文档的实测与 §6.2 的 16 ms 目标对照见该文件"如实说明"。

## `TextEdit` 与 undo 合并（`rmark-editor`）

- `TextEdit { range, text }` 是唯一编辑单元；`apply_edit` 返回反向编辑。
- `History` 存**组**：`Group.inverse`（撤销要施加的反向编辑，新记录在前，
  从左到右施加即倒带每个中间状态）、`Group.redo`（重做编辑，旧记录在前）。
  正确性不依赖合并规则——新记录在前 + 逐状态倒带，任何合并集都成立；
  合并只是 UX 策略。
- 合并（附录 E-6）：`Typing` 且新编辑起点 == 组游标且距上次记录 < 500 ms
  → 并入；`Deleting` 且删除区间触及游标（退格终点 / 前删起点）→ 并入；
  **替换选区 / 粘贴 / IME 提交 / 其它** 永远开新组（组件在选区替换、删除
  时传 `Replace`——`record()` 只有反向编辑，无法区分选区删除与前删）。
  撤销后的任何新编辑清空 redo 栈。
- `reload(text)`：换源、清历史、标记干净、光标归零。`load_source` 在可编辑
  时同样清（undo 反向引用旧字节，跨加载必然失效）。

## 插入符 / 预编辑 / 闪烁（附录 E-4/E-5）

- 插入符几何 = `rect_of(cursor)`（视口坐标 CSS px）。光标落在布局未渲染的
  偏移上（结尾换行的虚拟行、终止符字节）时从最近的已渲染字节推算——虚拟
  行取该行内容左缘、下一行高；源码模式不渲染结尾空行（golden 摘要钉死），
  `scroll_to_caret` 因此允许滚过已排版内容一行。
- 闪烁：`tick_blink()` 500 ms 翻转；`needs_frame()` 在可编辑且聚焦时返回
  `At(下次翻转)`——web 线的帧循环天然消费 `At`，原生两线在动画帧链上翻转
  （gpui 在 paint 内翻转，本帧即画）。
- 预编辑（IME 组合）**不重排**：`LayoutEngine::shape_preedit` 单行排出一
  条 `PlacedLine`（body 样式、原点、4096 px 宽不换行），渲染端平移到插入
  符处画字形 + baseline+2 的 1 px 组合下划线。组合期间插入符隐藏。
- 滚动跟随（E-10）：编辑/光标移动后钳 `scroll_y` 使插入符落在上下 40 px
  边距内（有意绕过内容末端钳制，见上）。

## 三线 IME 策略对照（附录 E-7，全部移植自 rword）

| 线 | 通道 | 组合 | 降级 / 备注 |
|---|---|---|---|
| web | 透明 `<textarea>` 层持有焦点 | compositionstart/update/end 镜像为 preedit/commit | 搜狗式无组合事件的宿主：一条原子 CJK `beforeinput` 提交；每帧按 `caretRect` 重定位（CSS px，无 dpr 换算） |
| xilem | `accepts_text_input`（编译期常量）启动会话；`TextEvent::Ime` 镜像 | `Ime::Preedit/Commit` 直通；`Disabled` → FocusLost 强提交后恢复焦点 | 剪贴板/撤销/重做快捷键在 widget 拦截；IME 区域每次 touch point 钳到插入符 |
| gpui | `EntityInputHandler`（PULL）+ `ImeBridge`（推） | 桥以"仅组合文本"影子店应答拉查询；变更返回 ViewEvent 推入内核 | **普通字符只走 input-handler 通道**（rword review C1：双通道会双插）；paint 时 `window.handle_input` 注册 |

共性：组合期间按键通道的字符键一律忽略（防双插）；失焦强提交组合文本。

## 剪贴板（附录 E-8）

复制既有；`cut` = 复制 + 删除选区；`paste` 一期只收纯文本，行尾先归一到
文档主导行尾（CRLF 文档粘贴 LF 文本变 CRLF），Enter 同样跟随主导行尾。

## `editing` feature 贯通（附录 E-9 / §5.14）

`rmark-component/editing = ["dep:rmark-editor"]`（默认开），三条适配线各自
转发（默认开）。关闭时：编辑方法在类型上不存在，`set_editable` 保留并返回
false（Plan A 契约）；`Key`/`ViewEvent` 的编辑变体**不受门控**（适配线翻译
表同形）。SDK `/view` 构建（`--no-default-features`）天然无编辑：
`editable: true` 在 init 抛错，类型面上也没有 `RmarkEditor`。

## 与 rword 编辑内核的差异

rword 的编辑器是树模型（`Step`/`Transaction`，段落/run 路径 + 整快照步，
`chain_snapshots` 合并）；rmark 是**源码字节模型**——`TextEdit` 作用于
`Source` 字节，undo 存反向 `TextEdit` 组，无树无路径。IME 三线策略同源
（透明层 / masonry 会话 / ImeBridge），gpui 线逐字对齐 rword 的
review C1/I3 结论（单通道、候选窗原点平移）。

## 已知边界（留给 Plan E/F）

- 结构化变换（加粗/列表/表格）、渲染模式编辑、LivePreview、WYSIWYG =
  Plan E。
- 文件保存策略（落盘、BOM、外部修改、防抖自动保存）= Plan F；本计划只到
  `is_dirty` / `mark_saved` / `reload`。
- 组合序列的 Backspace（.grapheme 簇删除）按 `char` 处理，组合字符簇留给
  二期。
