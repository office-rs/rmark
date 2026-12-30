# rmark 参考文档

欢迎使用 **rmark** —— Rust + GPU 的 markdown 查看器。这份样例文档覆盖
常用语法，用于验收排版、交互与主题。

## 文本格式

普通段落带有 **粗体**、*斜体*、~~删除线~~ 和 `inline code`。
软换行会合并为一个空格，段落之间空一行。

## 列表

1. 有序列表第一项
2. 有序列表第二项
   - 嵌套无序项
   - 另一个嵌套项
3. 回到外层

- [x] 已完成任务
- [ ] 未完成任务

## 引用

> 这是一段引用文字。
> 可以多行。

## 代码块

```rust
fn main() {
    let greeting = "你好，rmark!";
    println!("{greeting}");
}
```

## 表格

| 特性 | native | web |
|---|---|---|
| 排版一致性 | ✓ | ✓（黄金摘要对账） |
| 渲染 | Vello | WebGPU / vello_cpu |
| 字体 | 系统发现 | 切片流 / 整字体 |

## 链接与图片

[office-rs 仓库](https://github.com/office-rs) 与文档内锚点：
跳转到 [代码块](#代码块)。

![占位图片](does-not-exist.png)

## 脚注

这是一个脚注引用[^1]。

[^1]: 脚注定义放在源码出现的位置，点击引用可跳转到这里。

## 中文与混排

中文排版遵循 UAX #14 断行；English words stay unbroken within CJK text。
主题切换、模式切换、拖放 .md、`?url=` 加载都可以在顶部工具栏尝试。
