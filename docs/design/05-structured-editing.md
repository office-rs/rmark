# 结构化编辑：变换、三模式、格式状态（Plan E，2026-12-31）

加粗 / 列表 / 表格这类结构化操作、LivePreview 实时预览、渲染模式（所见即
所得）编辑。设计权威：spec §5.12（结构化操作 = 源码变换）+ §4.4（最小写
入）+ §5.4（模式是一排版策略）+ 附录 F。本文记录落地形态与取舍。

## 变换库的形状（F-1）

变换是**纯函数**，全部住在 `rmark-editor::transforms`（第 5 层，为此新增
对 `rmark-doc` 的依赖——第 5 依赖第 1，合规）：

```
(doc: &Document, text: &str, target, args…) -> TransformResult
Struct TransformResult { edits: Vec<TextEdit>, caret: usize, anchor: Option<usize> }
```

- 针对当前文本计算，不持有状态、不做 IO；`edits` 可按任意顺序给出（必须
  两两不重叠）。`caret` / `anchor` 是**变换后文本**上的选区，`anchor ==
  None` 即折叠插入符。
- 组件侧唯一入口 `MarkdownComponent::execute(Transform)`：派发 → 空结果
  拒绝（返回 false，什么都不碰；纯包裹类变换打在无行内内容的插入符上也拒
  绝，不撒定界符）→ `apply_group`。
- 20 个变换与组件 `Transform` 枚举、SDK 20 个方法（`parse_transform` 的
  名字表）、xilem `Transform` 命令、gpui 20 个动词一一对应。

## `apply_edits` 降序施加 + 单 undo 组（F-1）

`rmark_editor::apply_edits(&mut String, &[TextEdit])`：

1. **先全量校验**：越界 / 非字符边界 / 重叠任一出现 → 整体失败，文本一个
   字节不动（all-or-nothing）。
2. 按 `range.start` **降序**施加（同起点时更宽的先施加，保证空插入保持有
   效）——后面的编辑不影响前面编辑的偏移，全部用原始坐标。
3. 返回的反向编辑**从左到右施加即整组倒带**（升序、各自针对施加后状态），
   作为**一个** undo 组记录（`GroupKind::Transform`，永不与键入合并）；
   变换因此要么整个可撤销、要么不可撤销，没有中间态。
4. 空编辑列表不记录（曾有过 `record_group(vec![])` 永久卡死 undo 的缺陷，
   已修复——空组被忽略）。

## 最小写入规则（F-2 / F-3，每个变换的精确语义）

| 变换族 | 最小写入 |
|---|---|
| 加粗 / 斜体 / 删除线 | 选区包 `**` / `*` / `~~`；定界符跟随所在块的既有主流拼写（`__` vs `**`，平手取先见）；选区整个落在同 Kind 节点内 = 拆掉两个定界串（不三层套娃）；跨顶层块的选区逐块各自包裹 |
| 行内代码 | 围栏长 = 选区内最长反引号串 + 1（首尾贴反引号时内侧补空格）；空选区插入 `` `` ``；选区起点在 Code 节点上 = 拆除 |
| 链接 | `[选区](url "title")`；空选区 → `[](url)`，光标停在 `[` 后 |
| 标题 | 只重写块首行的 `#` 串；setext 转 ATX 并删下划线行（"编辑了的块可重写"）；`None` = 去标题 |
| 列表 | 前缀 `- ` / `1. ` / `- [ ] `；紧邻同类列表沿用其 marker 与起始编号；异类项重写首行 marker 并按宽度差平移续行缩进；同 Kind 再按 = 退出列表（保留项前后补空行使退出项成独立段落） |
| 引用 | 目标块每行缩进后加 `> `；取消 = 从每行剥掉最外层 `> ` |
| 代码块 | 围栏长 = 块内最长反引号串 + 1（≥3）+ 语言标注；取消 = 剥围栏行（空体的开合围栏并成一个删除，EOF 未闭合只剥开头） |
| 分隔线 / 图片 | 块边界 / 光标处插入（`---` 前后空行，使其独成块） |
| 表格 | 新建 `\| a \| b \|` 骨架；加行 = 追加一行空单元；加列 = 每行（含分隔行）各追加一单元；删行 / 删列删对应单元——**从不重排对齐** |
| 缩进 / 反缩进 | 列表项内 Tab = 缩进 marker 宽度；深度 0 反缩进 = 去掉 marker 变段落 |

每个变换都有表驱动测试钉死精确结果文本，并断言**目标块之外的每个字节不
变**（spec §4.4：没碰的字节不动——这是反目标"保存后用户没碰的字节变了"
的机器防线）。改变换必须带上这些断言跑。

块级编辑语义（Enter / Backspace / Delete / Tab 在块边界，F-3）：Enter 在
列表项 = 新建同 marker 项（有序编号 +1）、引用 = `> ` 续行、代码块 = 裸
换行、段落 = 新段落；空列表项上 Enter = 退出列表；块首 Backspace / 块尾
Delete = 与前 / 后块合并（删分隔空行与对方前缀）。

## 三种模式：排版策略与编辑语义（F-4 / F-5 / F-6）

模式是**一排版策略**（spec §5.4），同一个排版引擎，policy 不同；
`set_editable(true)` 不再强制源码模式，三模式都可编辑。

| 模式 | 排版策略 |
|---|---|
| Rendered | 按树排；可编辑时即所见即所得 |
| Source | 按源码行排（Plan D 形态，语义不变） |
| LivePreview | 按树排，但**焦点块**（插入符 / 选区起点的顶层块）按源码行排；焦点经 `LayoutOptions.focus: Option<Range<usize>>` 传入，焦点跨块移动只重排两个块 |

| 编辑动作 | Source | Rendered / LivePreview |
|---|---|---|
| 插入符可停位置 | 任意源码字节（字符边界钳制） | 仅**可见偏移**（`visible_boundaries`；`**`、`- `、`> ` 等标记字节不可停，`hit_test` 本就只返回可见 cell） |
| ← / → | 原始字符 / 词步进 | 一次一个可见边界，块边则跨入相邻块最近可见边；Ctrl+词 = 源码词步进吸附到可见边界 |
| Home / End | 所在源码行的行首 / 行尾（原始字节） | 所在**视觉行**的首 / 末可见字符（End 扫描该行已排字节的 rect；源码形态与渲染形态同一规则） |
| Enter | 插入一个主导行尾（Plan D 语义，不变） | `split_block`：按块种类续 marker / `> ` / 新段落（Shift+Enter = 软换行）；空列表项 = 退出列表 |
| Backspace / Delete | 删前 / 后一个字符（原始字节） | 删前 / 后一个**可见簇**——绝不吞标记字节；块边界上 = 与前 / 后块合并（Transform 组） |
| Tab | 插入行首缩进（tab 或 4 空格，跟随行风格）；Shift 剥缩进 | 列表项内 = `indent_item`（marker 宽度，Transform 组）；非列表 = 同 Source；两条原生线各自保证 Tab 不被框架抢走（xilem：widget 内 `set_handled` 防 masonry 焦点遍历；gpui：可编辑时 `stop_propagation`，注意宿主 keymap 绑定先于 listener 派发） |
| 打字 / IME / 粘贴 | 直接落原始偏移 | 不可见插入符先吸附到最近可见边界再编辑 |

可见偏移的代价：End 的 `row_end_visible` 对块内边界集逐个回查已排字节，
最坏 O(B²)（仅键盘路径；见 perf-baseline.md 的负债清单）。

## `FormatState` 的"全部"语义（F-7）

`FormatState { bold, italic, strike, code, link, heading, list, task,
quote, code_block, in_table }`，每次光标 / 选区变化经 `on_format_change`
上报（编辑施加后紧随 caret 报告触发）。行内布尔是 **AND 聚合**："选区内
每个覆盖的可见文本叶都带该属性"才为 true（rword 的"全部"口径）——混选
即 false；叶子覆盖是半开区间 + 选区头字节（选区恰好停在叶首 = 持有它的
插入符）。`link` 混选 / 缺失坍缩为 `None`（内层链接覆盖外层）。折叠插入
符读插入符自己的行内路径；块属性（标题 / 列表 / 引用 / 代码块 / 表格）
读插入符 / 选区起点所在块。

## 与 rword Format/Step 模型的差异

| | rword | rmark |
|---|---|---|
| 模型 | 树模型：`Step` / `Transaction` 走段落 / run 路径，整快照 `chain_snapshots` | **源码字节模型**：一切归一为 `TextEdit` 作用于 `Source` 字节 |
| 格式化 | `FormatState` 驱动 toolbar + 格式化命令，树上改属性 | 无树可改属性：格式化 = 变换函数算出字节编辑；显式重排（表格对齐 / marker 统一）留给 Plan F |
| 选区 / FormatState | 按节点路径表达 | 行内布尔 AND 聚合在**可见文本叶**上；块属性读所在顶层块 |
| undo | 快照链合并 | 反向 `TextEdit` 组；变换一组、键入 500 ms 合并、其余独立成组 |
| 代价 | 树路径精确但要把每个操作表达成 Step | 变换要手写字节算术（表驱动测试 + 块外字节不变断言补安全性）；全量重解析 / 重排的击键成本（perf-baseline） |

## 基准与现状

- `cargo bench -p rmark-component --bench transform`（`transform_bold_1mb`）：
  1 MB 文档中部一个词上 `execute(Bold)` 的中位——变换派发本身是微秒级，
  成本在施加后的全量重解析 + 全量重排 + 场景重建。实测中位 **1.686 s**
  （优化构建，n=100；与击键基线同量级，同一管线），对 16 ms 目标 ~105×
  未达标——行块缓存落地前不可及，详见 docs/design/perf-baseline.md（含
  负债清单：渲染模式 caret_rect 回退探测、巨型段落排版截断）。
- 黄金摘要新增 `live-preview` 行（焦点 = 每个夹具首段偏移 0），native 与
  wasm 双侧对账（F-9）。
