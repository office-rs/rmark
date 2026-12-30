# rmark-gpui-app

rmark 的 gpui 参考宿主（spec §5.13，Plan C）。`MarkdownGpuiView` 实体 +
`GpuiMarkdownHandle` 直接驱动（无命令队列，附录 D-7）。

## 运行

```bash
cargo run -p rmark-gpui-app
```

- 窗口：工具条（gpui-kit Button：打开 / 模式 / **编辑: 开关** /
  **标记已保存** / 主题 / 复制）+ 大纲侧栏（点击标题滚动锚点）+
  markdown 视图 + 状态栏（文件名 / 未保存点 / 修订 / 选区字符数 / 状态）。
- 编辑（Plan D）：“编辑: 开”切到源码模式；普通字符经 gpui
  input-handler 通道、中文经 `EntityInputHandler` IME 桥（附录 E-7）；
  Ctrl+Z/Y 撤销重做，Ctrl+X/C/V 剪贴板。
- 打开文件：`cx.prompt_for_paths`，读取时剥离 UTF-8 BOM；图片相对所打开
  文件所在目录解析（附录 D-6 收件箱）。
- 含 `**粗体**` 的文档在字体无粗体面时仍显示为粗体——adapter 以
  `font_embolden` 双绘合成粗体（附录 D-3）。
- 无 GPU 预检（附录 D-9）：gpui 自身携带失败路径。
- 启动时加载内置示例文档。

## 测试

```bash
cargo test -p rmark-gpui-view   # gpui-app 本体无单元测试（纯 UI 策略）
```

仅在 Windows 构建运行（CI `adapter-lines` job；Linux sweep 排除）。
