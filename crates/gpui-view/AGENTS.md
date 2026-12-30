# rmark-gpui-view

Read-only gpui adapter line (Plan C, spec §5.13; appendix D-1/D-3/D-4/D-5/D-6).
Layer 7: depends on the kernel upward, never imported by the workspace.

```
host (gpui-app) ──► MarkdownGpuiView (Entity + Render)
                       │  div listeners ──► events.rs ──► ViewEvent ──► component
                       │  MarkdownElement::paint
                       │    ① events.drain() → cx.emit   (events_surface.rs)
                       │    ② element_origin  ③ focus transitions
                       │    ④ component.render(&RecordTarget) → GpuiSink (record half)
                       │    ⑤ inbox drain → provide_image
                       │    ⑥ gpui_sink::replay(cmds, &mut FontCache, origin)
                       │    ⑦ needs_frame() != None → request_animation_frame
                       └── events_surface.rs: 7 callbacks → EventQueue → emit
GpuiMarkdownHandle: entity verbs (load/theme/mode/anchor/copy/editing,
Transform verbs), no command queue
```

## Read-only adapter face

- No IME registration (no `ElementInputHandler`), no paste, no zoom: ctrl/
  platform+wheel resolves to `ScrollOutcome::None` (appendix D-5).
- Ctrl/Cmd+C is adapter-owned: plain text via `ClipboardItem::new_string`.
- Coordinates are element-local logical px (`to_viewport` subtracts
  `element_origin`); the kernel's `scale_factor` stays 1.0 — the window
  scale applies at present time (D-4; `scale_factor_change_keeps_kernel_at_one`).
- Frame loop is on demand (D-1): listeners end in `cx.notify`; `paint` ⑦
  chains animation frames only while `needs_frame()` reports work. An idle
  view never requests frames.
- Faux bold (D-3): the kernel expresses synthetic bold as
  `font_embolden`; gpui's `paint_glyph` has no embolden parameter, so the
  sink replays it as a second offset glyph draw. Images arrive as decoded
  RGBA8 pixels (component decodes in `provide_image`) — the sink converts
  to BGRA `RenderImage`s keyed on blob Arc identity. Dashed strokes,
  groups and blurred rects degrade once (`GpuiSink::degraded()`).

## Conventions

- `GpuiSink` splits in two halves: the recording half is headless-tested
  (`tests/gpui_sink.rs` drives `imaging::Painter` with no window); the
  replay half needs a window (`#[gpui::test]` covers it).
- Host→view traffic: direct entity updates via `GpuiMarkdownHandle`
  (appendix D-7). View→host: `cx.subscribe` on `MarkdownGpuiEvent`.
- The shared `ImageInbox`/`InboxImageLoader` live in `rmark-component`
  (both native lines re-export them).
- Ported from rword `crates/gpui-view/src/{gpui_sink.rs, font_cache.rs,
  events.rs, events_surface.rs, view.rs}`; deltas per appendix D-3/D-5
  (no IME bridge, no clipboard port, no zoom, no caret blink, on-demand
  frames instead of focus-driven rAF).
- Tab stays in the editor (Plan E task 9): gpui has no built-in focus
  traversal (`focus_next`/`focus_prev` are host-bound actions), so while
  editable the div's `on_key_down` forwards `Key::Tab` with full
  modifiers and stops propagation — a surviving tab/enter keystroke
  falls through to the input-handler channel with its `key_char`
  ("\t"/"\n") and would double-insert. Keymap bindings dispatch BEFORE
  key listeners, so a host that binds "tab" to an action still steals it.
- Tests use the committed golden font subsets; the headless text system
  is a stub, so font tests prove the cache contract, not glyph rendering.
