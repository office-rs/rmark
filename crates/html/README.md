# rmark-html

HTML to markdown for pasted rich text (spec appendix G-4). Layer 2,
peer of `rmark-parser`: zero workspace dependencies, and no markdown
parser (a `FORBIDDEN_DEPS` pair pins that — html5ever builds the DOM,
this crate walks it).

- `to_markdown(html) -> String` — a self-written tag-subset converter
  over the html5ever / markup5ever_rcdom DOM (both compile to
  wasm32). Output: CommonMark + GFM tables, `\n` line endings; blocks
  join with a blank line. Subset: `p` / `h1–h6` / `ul,ol,li` /
  `blockquote` / `pre>code` (lang from `language-x`) / `code` /
  `strong,b` / `em,i` / `del,s` / `a[href]` / `img[src,alt]` / `br` /
  `hr` / table series / transparent containers (`div`, `span`, …);
  `script` / `style` / `head` / `template` are dropped entirely; any
  other tag contributes its text. Empty (or text-less) input → `""`.
- `escape_text(plain) -> String` — backslash escapes only, so the
  source stays readable: `` \ ` * _ [ ] `` everywhere; block markers
  (`#` `-` `+` `>`, `digits.`) only at line start; `<` only when it
  opens raw HTML; `~` stays raw (GFM strikethrough needs a pair — the
  appendix's accepted deviation).

Consumed by `rmark-component` behind its `html-paste` feature (default
on): a paste carrying `text/html` converts when the markdown is
non-empty and differs from the plain text. Design notes:
`docs/design/06-file-format-paste.md` §4.
