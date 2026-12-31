# rmark-export

无头门面：to_html / render_to_scene；PDF 导出（Plan G）在 `pdf` 模块
（feature `pdf-export`，默认开；关掉则整个 crate 不含 krilla）。
无头宿主唯一入口——宿主不越过它进 layout / renderer。

## 面

- `to_html(text, &ParseOptions)`：HTML 片段直通（无页面模板、无 CSS、
  无高亮）。
- `render_to_scene(...)`：parse → 全量排版 → 带 chrome 的
  `imaging::record::Scene`（无图，图片画占位框）。
- `to_pdf(text, &PdfOptions, &mut ExportEngine)` /
  `to_pdf_with_warnings(...)`：parse → 页内容宽度全量排版 →
  `rmark_layout::paginate` → 每页 `render_page` Scene → krilla 编码。
- `ExportEngine`：导出世界（字体 + 解码图片），独立于任何交互世界。
  `new()` 在任何目标**都不做系统字体发现**（wasm 语义）——未注册字体
  导出报 `ExportError::NoFonts`。`register_font(Vec<u8>)` 按首次注册
  顺序入栈、FNV-1a 指纹去重（重复注册幂等）；`register_font_file`
  **仅 native**（wasm 无文件系统，裁定 P10）；`provide_image(url, bytes)`
  解码 RGBA8 并登记内在尺寸。
- `PdfOptions`：`spec`（`PageSpec`：A4/Letter/Custom + `Margins`，默认
  96/72/96/72）、`theme`、`parse`、`page_numbers`（"n / total" 页脚）、
  `title`、`images`（`ImagePolicy::Embedded` 嵌图 / `Placeholders` 全占
  位不告警）。
- 警告（非致命）：`ExportWarning::BlockTallerThanPage`（高于整页的单块
  连续切）、`ImageMissing`（Embedded 且文档引用的 url 没有解码图）。

## 确定性契约

同一输入、同一注册序列 → **字节相同**的 PDF：无系统字体发现、注册顺序
固定、元数据只有 title（**任何日期都不写**）。krilla 的字节确定性由
Task 1 spike 探针钉住；分页与页渲染是纯几何/纯函数。

设计与裁定（P12–P19）见 [docs/design/07-pdf-export.md](../../docs/design/07-pdf-export.md)。

状态：Phase 1 无头内核已落地；Phase 3 Plan G（PDF 导出）已落地。
