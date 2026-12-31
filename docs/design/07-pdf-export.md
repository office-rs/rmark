# PDF 导出（Plan G）

> Plan G（2027-01-01）落地后的稳定文档。设计权威：Phase 3 spec
>（docs/superpowers/specs/2026-12-31-rmark-phase3-design.md）§5.1 + Plan G
> 计划；裁定 P12–P19 均在文中标注。

## 落点总览

| 关注点 | crate / 模块 | 层 |
|---|---|---|
| `paginate` / `render_page` / `scene_fold`；`to_pdf` / `ExportEngine` / `PdfPageSink` | `rmark-layout` / `rmark-renderer`；`rmark-export::pdf`（默认开） | 3 / 5 |
| wasm `exportPdf` + SDK 预取；三宿主 | web-view + SDK；xilem / gpui / web-app | 7/8 |

## 1. 管线与页几何

`to_pdf_with_warnings` 一条线：parse → `layout_blocks_full`（P12 宽度配方
= `spec.content_width() + 2×theme.layout.viewport_padding`）→ `paginate` →
每页一个 `render_page` Scene（页脚在分页后整形——`n / total` 的 total 分页
后才知道）→ `PdfPageSink` 逐页喂 krilla 编码。**页几何 = 屏幕几何 + 平移**
（P15）：排版参数一个不动，doc→page 只是 viewport 平移（`scroll_x =
content_x − margins.left`、`scroll_y = pages[k].top − margins.top`），绘制
代码零改动；下游坐标全部从 `PaginatedLayout` 派生（margins 随分页结果存
储，P17），`render_page` 不再收 `PageSpec`。

## 2. 分页规则（`paginate`，纯几何，无重排）

文档在内容宽度上排一次，按页带 `[top, top+content_height)` 顺序切顶层块：

| 块类型 | 切点 | 切后条目 |
|---|---|---|
| 段落 / 标题 | 行边界 | 每页一个 `Block`（该页行组的 y 跨度） |
| 代码块 | 行 | `CodeLine`（头尾 padding 带有视觉裁剪） |
| 表格 | 行 | `TableRow` |
| 列表 | 项（高项递归到项内容片） | `ListItem`（含标记带） |
| 引用 | 子块（同上递归） | `QuoteChild`（含边条） |
| 图片 / rule / 脚注 / html / source / hidden | **不可切**，整块挪下页 | `Block` |

- **keep-with-next**：整块标题落在本页末且后面还有内容 → 回退到下一页
  开头（下一页 top = 标题 y），孤儿标题不存在。放得下的整块一页一个
  `SliceItem::Block`，绘制与屏幕路径逐字节同构。
- **高于整页的单块**：连续切——每页填到带底的自然边界，警告
  `BlockTallerThanPage` 每块记一次；溢出由渲染端裁剪。
- **页间距处理**（P13）：不在切点合成任何间距——`pages[k].top` 恰等于
  上一页流的停止点，`items[0].y.start == pages[k].top`；文档自身的顶部
  padding 留在第 0 页带内。空文档或非正内容高度恰好一页白页。

## 3. 页 Scene 的构成（`render_page`）

顺序固定：**页底色 fill → 内容区 clip → 本页条目逐组绘制 → 页脚**。同一
顶层块的连续条目合并成一次 `draw_block`，合并 y 跨度作 skip clip——绘制
层按行丢弃带外字形（glyph 级 line skipping），每页 Scene 只携带自己的
glyph。整块组不加任何 clip（与屏幕字节同构）；切段额外加视觉 clip（P18）：
块在本页开头的扩到块自身上缘（保住代码 padding 带、引用边条头部）、在本
页收尾的扩到块自身下缘，跨页 fill 在页缘被视觉切断。页脚在内容 clip pop
之后画：右缘对齐内容区、底边距带剩余空间上下均分，muted 色，正文族整形。

## 4. `scene_fold` 对账（test-support）

`fold` 把录制 Scene 折成无 clip 的终坐标 `FoldedCmd` 流：每个 draw 按自身
transform 折叠再加 `dy`；笔刷塌成颜色（实色 → rgba8，渐变 → 首色，图 →
全零占位），`font_hash` 是 FontData 字节的 FNV-1a 64。对账谓词：参考侧
`build_scene` 造全文档 Scene（`scroll_x =
content_x − margins.left` 与页路径同轴），页侧 `fold(dy = pages[k].top −
margins.top)` 折回文档坐标；两侧各丢弃**第一个 fill**（纸底——bbox 两侧
本就不同，底色由 page_tests 钉住），`filter_y` 取参考流在该页内容带
`[top, 末条目 end)` 的部分，**按带**严格序比较（glyph / stroke / fill 各
自独立、顺序敏感）。Fill 规则（P19(b) 化简）：fill 永远记录整块矩形（clip
是独立命令，fold 剥掉），跨切点 fill 两侧 bbox 天然相同，无需拆分；访问
跨页块的每页都重画自己的块级 fill，参考侧 fill 与每个访问带都相交而被
`filter_y` 保留，逐带对上。**必须逐带**而非全局串接：
参考路径把列表全部标记先于全部条目画，页路径只画本带标记，带内顺序才
忠实。

## 5. `PdfPageSink`：Scene → krilla 的移植差异

`PdfPageSink` 实现 `imaging::PaintSink`，逐页 replay（rword 遗留场景路径
的移植）：

- **字体来自引擎注册表，经 Scene 的 `FontData` blob 到达**——零拷贝共享
  Arc 缓冲（不复制可能 20 MB 的 CJK 字体），`Document::finish` 时子集化；
  ToUnicode 由字体自身 cmap 反查合成（解释不了的 glyph 记 U+FFFD）。rword
  的 ParaTextMap / 文本层**没有移植**——可提取文本只靠 ToUnicode。
- **渐变 → 首站实色**（SVG 渐变降级留给 Plan H），无站丢弃。**clip 真实
  生效**：fill clip 直映射，stroke clip 展开成描边轮廓（krilla clip 是
  fill 基）；空路径 push 记账跳过、配对 pop 不落，栈保持平衡。
- **px→pt = ×0.75**（96 dpi 场景 → 72 dpi 页面），每页 push 一次缩放
  transform，坐标全程留在场景 px；同 y-down 朝向，无翻转。
- 组 → 隔离层 / 不透明度；filter、mask、非默认 blend、模糊圆角矩形按
  rword 同款 warn-and-drop（rmark 渲染器从不发出这些）。图片以 RGBA
  XObject 嵌入（JPEG 灰度/RGB 零拷贝直通 DCTDecode），超 30,000 px 边长
  拒嵌。**合成粗体分歧**：屏幕端无粗体面时的 `font_embolden` 加粗在 PDF
  不复现（sink 的 glyph_run 不携带该信息，rword 遗留路径同样如此）。

## 6. 确定性契约

同一输入、同一注册序列 → **字节相同**的 PDF：`ExportEngine::new` 在任何
目标都**不做系统字体发现**（wasm 语义；未注册字体导出报 `NoFonts`）；字体
按首次注册顺序进布局注册表（FNV-1a 64 指纹去重，重复注册幂等）；PDF 元
数据**只有 title**，**任何日期都不写**。krilla 0.8 的字节确定性由 Task 1
探针测试钉住（同内容两次 `finish()` 字节相等）。

## 7. 导出字体世界 vs 交互字体世界

导出是**独立的第二个世界**：宿主的 `ExportEngine`（字体 + 解码图片）与
组件的交互字体/图片互不触碰；导出用组件的**源文本**在内容宽度上重排一遍，
不复用组件布局。字体注册显式进行：golden 测试与 bench 读提交的字体子集
（永不读系统字体）；xilem/gpui 宿主启动时注册 Windows 默认字体清单（参考
宿主便利，绝不是库默认；全失败留空引擎，导出报 `NoFonts`）。web 侧是
`thread_local` 引擎，由 `registerFont` / `registerFontSlice`（指纹去重，
同字节只进一次）和 `provideImage` 喂——共享注册字节，布局各算各的。

## 8. 图片路径与告警

- **wasm**：`exportPdf()` JS 侧先经 `ensureImages`（与交互视图同一路径）
  预取文档图片再调 wasm；CPU 回退实例跳过预取，块留占位框。
- **原生宿主**：导出任务**按视图装载器的解析规则重读图片**（相对 url 对
  base 解析、绝对原样）——组件的图片 inbox 渲染后即排空，导出从不依赖它；
  读不到的 url 画占位框并记 `ImageMissing`（每 url 一次，文档序）。
- `ImagePolicy::Placeholders` 全占位且不告警；`Embedded`（默认）才查缺；
  单块高于整页映射为 `ExportWarning::BlockTallerThanPage`，宿主列出。

## 9. wasm 交付形态与体积决定

交付形态：`pdf-export` 挂 **full 构建**（默认 feature）；`/view` 构建
（`--no-default-features`）整个导出面 cfg 掉，krilla 不进 /view。Task 1
spike 三问全过：wasm32 可编译、输出字节确定、体积可承受。Task 5 同口径
干净重建实测：full = **8,601,981 B**（rword 绝对预算 9,687,331 的
**88.8%**；krilla + swash + image 共 +2,013,288 B / +30.6%），**不裁**——
krilla 保持默认 pin（与 rword 对齐比投机省体积值钱），未触发 Phase 3 spec
§3 回退阶梯；/view 6,064,053 B 与本任务无关（+402 B 是 stash 实测证实的
既有 codegen 漂移，cfg 掉的导出面贡献恰 0 B）。

## 10. 宿主接线与性能

xilem / gpui：工具栏按钮 → rfd 保存对话框在 worker 线 → 快照源文本 + 文档
图片 url → 任务线程锁宿主引擎、喂图、导出、写盘 → 结果槽位供下一帧泵取，
警告进状态栏。web-app：`exportPdf()`（title = 文件名干、embedImages）→
下载 toast；`/view` 构建无此按钮（SDK 显式抛错指路 full 入口）。基线见
`docs/design/perf-baseline.md`（Plan G 节）：分页远低于 50 ms；1 MB
`to_pdf` 成本主体是全量排版老债与 krilla 编码，判定如实记录。
