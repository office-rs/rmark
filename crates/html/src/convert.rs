//! The tag-subset walker (appendix G-4): html5ever's DOM in, markdown
//! out. Blocks accumulate in a `Vec<String>` and join with a blank line;
//! consecutive inline nodes collect into a pending paragraph that flushes
//! when a block element or the end of the children arrives.

use crate::escape::escape_text;
use html5ever::{parse_document, tendril::TendrilSink, ParseOpts};
use markup5ever_rcdom::{Handle, NodeData, RcDom};

/// Elements whose children flow through unchanged in block context
/// (appendix G-4: "div/span/section/article/… are transparent"). `span`
/// is the inline-context counterpart.
const TRANSPARENT_BLOCK: &[&str] = &["html", "body", "div", "section", "article", "main"];

/// Elements whose children flow through unchanged in inline context.
const TRANSPARENT_INLINE: &[&str] = &["span"];

/// Convert an HTML fragment or document to markdown (appendix G-4). Empty
/// input and input without visible text return `""`. The output uses `\n`
/// line endings; the component normalizes what it actually inserts to the
/// document's dominant style.
pub fn to_markdown(html: &str) -> String {
    if html.trim().is_empty() {
        return String::new();
    }
    let dom = parse_document(RcDom::default(), ParseOpts::default()).one(html);
    let mut blocks = Vec::new();
    let mut pending = String::new();
    block_children(&dom.document, &mut blocks, &mut pending);
    flush_paragraph(&mut blocks, &mut pending);
    blocks.join("\n\n")
}

// ----- DOM walk: block context -----

/// Walk one node in block context. Text and inline elements collect into
/// `pending`; a block element flushes the pending paragraph and appends
/// its own block.
fn block_node(node: &Handle, blocks: &mut Vec<String>, pending: &mut String) {
    let Some(tag) = tag_of(node) else {
        if let NodeData::Text { contents } = &node.data {
            pending.push_str(&escape_text(&contents.borrow()));
        }
        return;
    };
    match tag {
        // Dropped entirely: no visible content survives them (appendix
        // G-4's ruling on the "留给实现者" note).
        "script" | "style" | "head" | "template" => {}
        "p" => {
            let mut paragraph = String::new();
            inline_children(node, &mut paragraph);
            flush_paragraph(blocks, pending);
            push_block(blocks, &paragraph);
        }
        "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
            let mut heading = String::new();
            inline_children(node, &mut heading);
            flush_paragraph(blocks, pending);
            let level: usize = tag[1..].parse().unwrap_or(1);
            push_block(blocks, &format!("{} {}", "#".repeat(level), heading.trim()));
        }
        "ul" | "ol" => {
            flush_paragraph(blocks, pending);
            push_block(blocks, &render_list(node, tag == "ol", ""));
        }
        "blockquote" => {
            flush_paragraph(blocks, pending);
            push_block(blocks, &render_blockquote(node));
        }
        "pre" => {
            flush_paragraph(blocks, pending);
            push_block(blocks, &render_pre(node));
        }
        "hr" => {
            flush_paragraph(blocks, pending);
            push_block(blocks, "---");
        }
        "table" => {
            flush_paragraph(blocks, pending);
            push_block(blocks, &render_table(node));
        }
        tag if TRANSPARENT_BLOCK.contains(&tag) => {
            // A transparent element is not part of the SURROUNDING
            // paragraph: isolate its children's pending — flush before,
            // walk with a fresh pending, flush after — so `x<div>y</div>`
            // is two paragraphs, never the merged `xy` (final review;
            // the `p`/`h*` arms isolate the same way).
            flush_paragraph(blocks, pending);
            let mut inner_pending = String::new();
            block_children(node, blocks, &mut inner_pending);
            flush_paragraph(blocks, &mut inner_pending);
        }
        // Everything else stays inline: known inline marks, `br` hard
        // breaks, unknown elements' text — collected into the pending
        // paragraph (appendix G-4: the rest contribute their text only).
        _ => inline_node(node, pending),
    }
}

fn block_children(node: &Handle, blocks: &mut Vec<String>, pending: &mut String) {
    for child in node.children.borrow().iter() {
        block_node(child, blocks, pending);
    }
}

// ----- DOM walk: inline context -----

/// Render one node inline into `out` (inside a paragraph, heading, list
/// item or table cell). Known inline marks emit their delimiters; the
/// transparent element lets its children through; anything else
/// contributes its text only.
fn inline_node(node: &Handle, out: &mut String) {
    let Some(tag) = tag_of(node) else {
        if let NodeData::Text { contents } = &node.data {
            out.push_str(&escape_text(&contents.borrow()));
        }
        return;
    };
    match tag {
        // Dropped wherever they appear, inline depth included.
        "script" | "style" | "head" | "template" => {}
        "br" => out.push_str("\\\n"),
        "img" => {
            if let Some(src) = attribute_of(node, "src") {
                let alt = attribute_of(node, "alt").unwrap_or_default();
                out.push_str(&format!("![{}]({})", escape_text(&alt), src));
            }
        }
        "a" => {
            if let Some(href) = attribute_of(node, "href") {
                let mut text = String::new();
                inline_children(node, &mut text);
                let title = attribute_of(node, "title")
                    .map(|title| format!(" \"{}\"", title.replace('"', "\\\"")));
                out.push_str(&format!(
                    "[{}]({}{})",
                    text.trim(),
                    href,
                    title.unwrap_or_default()
                ));
            } else {
                inline_children(node, out);
            }
        }
        "code" => {
            let mut content = String::new();
            collect_text(node, &mut content);
            out.push_str(&code_span(&content));
        }
        "strong" | "b" => wrap_inline(node, out, "**"),
        "em" | "i" => wrap_inline(node, out, "*"),
        "del" | "s" => wrap_inline(node, out, "~~"),
        tag if TRANSPARENT_INLINE.contains(&tag) => inline_children(node, out),
        _ => {
            let mut text = String::new();
            collect_text(node, &mut text);
            out.push_str(&escape_text(&text));
        }
    }
}

fn inline_children(node: &Handle, out: &mut String) {
    for child in node.children.borrow().iter() {
        inline_node(child, out);
    }
}

/// Wrap the inline content of `node` in `delimiter`, recursing so nested
/// marks compose (`<strong><em>x</em></strong>` -> `***x***`). Boundary
/// whitespace moves OUTSIDE the delimiter pair: `<strong>a </strong>b`
/// must not become `**a**b` — CommonMark eats the space inside the run,
/// renders "ab", and a visible character of the pasted text is lost. A
/// mark with no visible content (e.g. `<b></b>`) contributes only its
/// whitespace, if any.
fn wrap_inline(node: &Handle, out: &mut String, delimiter: &str) {
    let mut inner = String::new();
    inline_children(node, &mut inner);
    let trimmed = inner.trim();
    if trimmed.is_empty() {
        out.push_str(&inner);
        return;
    }
    let lead = inner.len() - inner.trim_start().len();
    let trail = inner.len() - inner.trim_end().len();
    out.push_str(&inner[..lead]);
    out.push_str(delimiter);
    out.push_str(trimmed);
    out.push_str(delimiter);
    out.push_str(&inner[inner.len() - trail..]);
}

// ----- list / quote / code / table renderers -----

/// Render a `ul`/`ol` as a markdown list: one line per item, nested
/// content indented to the item's marker width (`- ` = 2 spaces, the
/// usual `n. ` = 3), with `ol[start]` numbering honored.
fn render_list(node: &Handle, ordered: bool, indent: &str) -> String {
    let mut number = if ordered {
        attribute_of(node, "start")
            .and_then(|start| start.trim().parse::<u32>().ok())
            .unwrap_or(1)
    } else {
        1
    };
    let mut lines: Vec<String> = Vec::new();
    for child in node.children.borrow().iter() {
        if tag_of(child) != Some("li") {
            continue;
        }
        let marker = if ordered {
            format!("{number}. ")
        } else {
            "- ".to_owned()
        };
        number += 1;
        let content = render_li_content(child);
        let first = content.lines().next().unwrap_or_default().trim();
        let mut item = format!("{indent}{marker}{first}");
        let continuation = format!("{indent}{}", " ".repeat(marker.len()));
        for line in content.lines().skip(1) {
            item.push('\n');
            item.push_str(&continuation);
            item.push_str(line);
        }
        lines.push(item.trim_end().to_owned());
    }
    lines.join("\n")
}

/// An `li`'s content: inline runs and nested blocks in source order,
/// joined tightly (a nested list sits directly under its parent item —
/// the CommonMark tight-list form).
fn render_li_content(li: &Handle) -> String {
    let mut blocks = Vec::new();
    let mut pending = String::new();
    block_children(li, &mut blocks, &mut pending);
    flush_paragraph(&mut blocks, &mut pending);
    blocks.join("\n")
}

/// A `blockquote`: children rendered as blocks, then every line prefixed
/// `> ` (blank lines between blocks become a bare `>`).
fn render_blockquote(node: &Handle) -> String {
    let mut blocks = Vec::new();
    let mut pending = String::new();
    block_children(node, &mut blocks, &mut pending);
    flush_paragraph(&mut blocks, &mut pending);
    blocks
        .join("\n\n")
        .lines()
        .map(|line| {
            if line.is_empty() {
                ">".to_owned()
            } else {
                format!("> {line}")
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// A `pre` as fenced code from its `code` child (or its raw text when the
/// code element is missing). The `language-x` class annotates the fence;
/// the fence is one longer than the content's longest backtick run
/// (Plan E's rule, minimum three). Code content stays raw — escaping
/// would corrupt it, the fence protects it instead.
fn render_pre(node: &Handle) -> String {
    let mut content = String::new();
    // The borrowed children vec drops with the statement; the `Rc` clone
    // outlives it.
    let code = node
        .children
        .borrow()
        .iter()
        .find(|child| tag_of(child) == Some("code"))
        .cloned();
    let language = match code {
        Some(code) => {
            collect_text(&code, &mut content);
            attribute_of(&code, "class").and_then(|class| {
                class
                    .split_whitespace()
                    .find_map(|name| name.strip_prefix("language-"))
                    .map(str::to_owned)
            })
        }
        None => {
            collect_text(node, &mut content);
            None
        }
    };
    let content = content.trim();
    if content.is_empty() {
        return String::new();
    }
    let fence = "`".repeat((longest_backtick_run(content) + 1).max(3));
    let mut out = fence.clone();
    if let Some(language) = language {
        out.push_str(&language);
    }
    out.push('\n');
    out.push_str(content);
    out.push('\n');
    out.push_str(&fence);
    out
}

/// A `table` as GFM: the first collected row (from `thead` when present,
/// otherwise the first body row) is the header, the rest the body. Cells
/// render inline; raw pipes and hard breaks inside a cell are flattened
/// so the column structure survives.
fn render_table(node: &Handle) -> String {
    let mut rows: Vec<Vec<String>> = Vec::new();
    collect_rows(node, &mut rows);
    let width = rows.iter().map(Vec::len).max().unwrap_or(0);
    if width == 0 {
        return String::new();
    }
    let mut lines: Vec<String> = Vec::new();
    for (index, row) in rows.iter().enumerate() {
        let mut line = String::from("|");
        for column in 0..width {
            let cell = row.get(column).map(String::as_str).unwrap_or_default();
            line.push(' ');
            line.push_str(cell);
            line.push_str(" |");
        }
        lines.push(line);
        if index == 0 {
            lines.push(format!("|{}", " --- |".repeat(width)));
        }
    }
    lines.join("\n")
}

/// Collect `tr` rows under `node` in document order. The section wrappers
/// (`thead`/`tbody`/`tfoot`) are transparent; any other element between
/// the rows is skipped.
fn collect_rows(node: &Handle, rows: &mut Vec<Vec<String>>) {
    for child in node.children.borrow().iter() {
        match tag_of(child) {
            Some("tr") => {
                let mut cells: Vec<String> = Vec::new();
                for cell in child.children.borrow().iter() {
                    if matches!(tag_of(cell), Some("td") | Some("th")) {
                        let mut rendered = String::new();
                        inline_children(cell, &mut rendered);
                        cells.push(
                            rendered
                                .trim()
                                .replace("\\\n", " ")
                                .replace('\n', " ")
                                .replace('|', "\\|"),
                        );
                    }
                }
                rows.push(cells);
            }
            Some("thead") | Some("tbody") | Some("tfoot") => collect_rows(child, rows),
            _ => {}
        }
    }
}

// ----- helpers -----

/// A code span with the Plan E rule: the backtick run is one longer than
/// the content's longest run, padded with a space on the inner sides when
/// the content itself touches a backtick. Content stays raw.
fn code_span(content: &str) -> String {
    let fence = "`".repeat(longest_backtick_run(content) + 1);
    let padded = content.starts_with('`') || content.ends_with('`');
    let left = if padded {
        format!("{fence} ")
    } else {
        fence.clone()
    };
    let right = if padded { format!(" {fence}") } else { fence };
    format!("{left}{content}{right}")
}

/// The longest run of consecutive backticks in `text` (0 when none) — the
/// same measure the Plan E transforms use.
fn longest_backtick_run(text: &str) -> usize {
    let mut longest = 0;
    let mut run = 0;
    for ch in text.chars() {
        run = if ch == '`' { run + 1 } else { 0 };
        longest = longest.max(run);
    }
    longest
}

/// Trim and append the pending inline run as a paragraph block; a
/// whitespace-only run (layout newlines between blocks) contributes
/// nothing.
fn flush_paragraph(blocks: &mut Vec<String>, pending: &mut String) {
    let trimmed = pending.trim().to_owned();
    pending.clear();
    if !trimmed.is_empty() {
        blocks.push(trimmed);
    }
}

/// Trim and append a rendered block; empty output contributes nothing
/// (`<p></p>`, a `blockquote` with only dropped content, an empty
/// `pre`).
fn push_block(blocks: &mut Vec<String>, content: &str) {
    let trimmed = content.trim();
    if !trimmed.is_empty() {
        blocks.push(trimmed.to_owned());
    }
}

/// The element's local name (`p`, `strong`, ...), or `None` for
/// non-element nodes (text, comments, the doctype).
fn tag_of(node: &Handle) -> Option<&str> {
    match &node.data {
        NodeData::Element { name, .. } => Some(&name.local),
        _ => None,
    }
}

/// The value of the named attribute, or `None`.
fn attribute_of(node: &Handle, key: &str) -> Option<String> {
    match &node.data {
        NodeData::Element { attrs, .. } => attrs
            .borrow()
            .iter()
            .find(|attr| &*attr.name.local == key)
            .map(|attr| attr.value.to_string()),
        _ => None,
    }
}

/// All text under `node`, in document order, raw: the callers decide the
/// escaping (code content must stay raw; unknown elements escape the lot).
fn collect_text(node: &Handle, out: &mut String) {
    match &node.data {
        NodeData::Text { contents } => out.push_str(&contents.borrow()),
        _ => {
            for child in node.children.borrow().iter() {
                collect_text(child, out);
            }
        }
    }
}
