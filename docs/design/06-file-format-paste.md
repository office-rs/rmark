# 文件、格式化与富文本粘贴（Plan F）

> Plan F（2026-12-31）落地后的稳定文档。设计权威：spec §4.4 / §5.11 +
> 附录 G-1…G-7。Phase 2 在本计划收口（**格式化 + 文件 + 富文本粘贴**）。

## 落点总览

| 关注点 | crate / 模块 | 层 |
|---|---|---|
| 字节保真 IO、防抖、自动保存、监听 | `rmark-file`（web 无监听，SDK `./file` 承担 IO） | 7 |
| 格式化 + 三方合并 | `rmark-editor::{format, merge}` | 5 |
| HTML → markdown（粘贴） | `rmark-html`；CFHTML 在 `rmark-component::{cfhtml, clipboard_html}` | 2 / 6 |

## 1. 字节级保真的 IO 边界（G-1）

`rmark_file::read` 剥 **UTF-8 BOM**（记进 `FileDoc.bom`），其余字节
**原样**保留——行尾、空白、tab、**末尾有没有换行**都和用户写的一致，
非 UTF-8 字节报 `FileError::NotUtf8`。`FileDoc { path, bom, eol, text }`
的 `eol` 是主导行尾（CRLF 须严格多于孤立 LF 才算，平局归 LF），**只作
信息**——`write` 从不读它。`write` 按 `doc.bom` 还原 BOM、正文逐字节写
出：不转换行尾、不补末尾换行（插入策略归编辑器管）。IO 面只在原生编译
（wasm 只剩类型与纯策略模块），浏览器侧由 SDK 的 `./file` 入口承担真实
IO（见 §7）。

## 2. 外部修改：三方按行合并（G-2）

组件在 `load_source` / `reload` / `mark_saved` / 合并成功后维护
`saved_text` 快照（见 §2.1）。`reload_merge(new_text)` 用 `similar` 按
行做**两次差分**——`saved → current`（本地）与 `saved → incoming`
（外部），都在 saved 坐标系里比对，不依赖 History 的追踪范围。
`TextDiff::from_lines` 把行终止符留在行内，所以 CRLF 全链路不做归一化，
替换载荷是外部行原文拼接。不脏 → 直接 `reload`，返回 `Reloaded`
（静默）；脏 → 合并：

- 比对在 saved 行坐标系：本地记 replace/delete 消费的行区间，外部同。
- **本地区间先加 1 行边距**（`context_lines = 1`，两端各扩 1 行、钳到
  文档行数）再求交：重叠或**只隔 1 行**都算 `Conflict`——文本一个字节
  不动；隔 2 行及以外合并。
- 不相交的外部改动按"上方本地改动的累计字节位移"映射进 current 坐标，
  作为 `GroupKind::Other` 一个 undo 组施加（一次 undo 回到合并前），插
  入符/选区偏移原样保留并钳到新文本；快照移到 `new_text`，返回
  `Merged`——**仍是脏的**，自动保存照常落盘。

**语义裁定（Task 3）：本地纯插入不参与冲突判定，只产生位移**——纯插
入不消费 saved 行，不可能碰撞；映射步骤按"插入点在块上方则计入位移"
消化它。冲突只可能来自两边的 replace/delete。

### 2.1 `saved_text` 快照时机与宿主 drift guard

快照在四个时机落定：`load_source`、`reload`（走前者）、`mark_saved`
（记为当前文本）、合并成功（记为外部文本）。宿主（Task 8 第 5 轮修复）
在 `expected_snapshot` 里追踪**合并基底**——宿主最后 load / write /
merge-in 的文本；触发合并前先比对它与 `component.saved_text()`，**一旦
漂移**（快照在宿主不知情时移动过）不再整体施加，强制走对话框（状态栏
"外部修改：快照不一致，需选择"）——基底错了的合并可能把外部文本整个
盖掉本地工作，按构造上杜绝（三方合并不丢用户数据是硬约束）。

## 3. 显式格式化（G-3）

`FormatOptions { tables, lists, emphasis }` 默认全开，各自只读自己的开
关；作用域 `format_block(at)`（插入符所在顶层块）/ `format_document()`，
组件以 `GroupKind::Format` 一个 undo 组施加。

1. **表格**：每行统一为 `| a | b |` 形态，单元格按列最大显示宽度补空
   格对齐（宽度按 East Asian Width W/F 计 CJK 为 2，区间表自写）；分隔
   行按对齐补足 `---` / `:--` / `--:` / `:-:` 同宽。不规则行（单元格多
   少不一）保留多余单元格、缺的补空；转义的 `\|` 不是分隔符。
2. **列表**：同一列表的 marker 统一为首项字符；有序列表按顺序重新编号。
3. **强调**：`__` → `**`、`_` → `*`（跟随块的多数拼写与最小写入约定：
   只写语义要求的字节）。

**不变量（"摘要相等"）**：格式化只动空白与定界符，渲染必须逐字节不
变。但钉死的黄金 `layout_digest` 折叠**源码字节偏移**，空白对齐会移动
偏移——渲染相同时黄金摘要也会变；组件因此对比
`rmark_layout::layout_digest_visible`（Task 2 裁定）：把 flat→source
映射与脚注回引偏移中性化后折同一条摘要，只留真实渲染差异（该函数只是
不变量仪器，从不进基线）。已知负债：caret/anchor 字节偏移跨格式化原
样保留（同一视觉位置的偏移漂移），见 perf-baseline 负债清单。

## 4. HTML → markdown 粘贴（G-4）

`rmark-html`（第 2 层，与 parser 平级，零工作区依赖；html5ever +
markup5ever_rcdom，可编译 wasm32）的 `to_markdown(html)` 输出
CommonMark + GFM 表格子集，行尾 `\n`。标签子集：`p` / `h1–h6` /
`ul,ol,li` / `blockquote` / `pre>code`（lang 取 `language-x`）/ `code`
/ `strong,b` / `em,i` / `del,s` / `a[href]` / `img[src,alt]` / `br` /
`hr` / `table` 系列 / `div,span` 等透明容器；`script/style/head/
template` 整个丢弃；其余标签取文本。

**转义策略**（`escape_text`，只用反斜杠转义、保持源码可读）：`` \` `*
`_` `[` `]` `` 全文转义；块标记 `#` `-` `+` `>` 与 `数字.` 只在行首转义
（`1.` 只转点）；`<` 只在开原始 HTML 时转义；`~` 不转（GFM 删除线需成
对，单个 `~` 不会误渲染——附录允许的偏差）。

组件粘贴策略（`ViewEvent::Paste { text, html }`）：`html` 存在且转换
结果非空且 ≠ 纯文本 → 用 markdown，否则用纯文本；选定串按文档主导行尾
归一后作为 `GroupKind::Paste` 一组插入。feature `html-paste` 默认开，
web-view 的 `editing` feature 映射它。

## 5. 剪贴板 HTML（CFHTML）在三线的位置（G-5）

Windows 下 `rmark-component::clipboard_html`（clipboard-win 5，
`cfg(windows)`）读 `HTML Format`，`strip_cfhtml` 剥包络：**只认声明的
`StartFragment`/`EndFragment` 偏移**；无可用信封头时退化——有
`<!--StartFragment-->` 标记按标记，否则整个缓冲去 `<head>`（与 rword
的分歧，Plan F 裁定）。`wrap_cfhtml`（固定 105 字节头）只为往返测试；
复制时写 HTML Format 不在本期范围。三线接线：

- **xilem / gpui**：`ClipboardPaste` 动词 / 粘贴路径转发前经此端口补
  `html`（非 Windows 纯文本）。
- **web**：`paste` 事件读 `text/html`；`paste()` 经 `navigator.clipboard.read()` 同名条目。

## 6. 文件监听与自动保存（G-1 / G-6）

`Watcher`（原生）：notify 监听**父目录**、按文件名过滤，每个事件重置
`Debouncer` 窗口，到期由轮询线程回调宿主。**抑制窗口**：宿主保存后调
`suppress_after_save(now, 500 ms)` 吞掉自己写文件的事件风暴；窗口外可
能残留一个陈旧触发——**echo 规则**兜底：重读文件与 `last_written` 逐
字节相同即是自己保存的回声，吞掉。`AutoSave`：防抖（参考宿主 800 ms）
+ "修订号动过才存"，`should_save` 以 `is_dirty()` 为准。外部修改分流：
`decide_reload(is_dirty)`——干净 → 静默重载；脏 → 交宿主（三选一对
话框：重新加载 / 保留我的修改 / 另存为；Esc 与关闭对话框都是保留本地
——不丢数据的那一边）。合并后自动保存把合并结果落盘；开关归宿主。

## 7. web 线（G-1 / G-5 / G-6）

SDK 的 `@office-rs/rmark/file` 子路径：纯 TS、不碰 wasm 核心——
`decodeMarkdown` / `encodeMarkdown`（字节级 BOM 剥离/还原，decode →
encode 逐字节复原）、`dominantEol`、`pickMarkdownFile`（File System
Access API，降级 `<input type=file>`）与打开/保存/另存（无句柄时降级为
下载副本）。**浏览器无文件监听**：web-app 只做手动保存 + 自动保存到已
打开句柄 + `beforeunload` 守卫；外部修改在 web 线不存在。粘贴同 §5：
`paste` 事件的 `text/html` 进 `handlePaste(text, html)`。

## 8. 验收与基线

测试钉住：BOM+CRLF 往返、相邻/重叠改动冲突、不规则表格、转义竖线、保
存抑制窗口、粘贴特殊字符。合并基线 `cargo bench -p rmark-editor --bench
merge`（1 MB、本地/外部各 50 处）实测见 `docs/design/perf-baseline.md`
（目标 ≤ 50 ms，已达标）。
