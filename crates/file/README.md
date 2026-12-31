# rmark-file

Byte-faithful markdown file IO plus the file-event policies of Plan F
(spec appendix G-1). Layer 7. The contract everywhere: **IO never
normalizes** — the BOM is the only byte `read` touches, and `write`
restores exactly what the caller holds.

- `read(path) -> FileDoc` / `write(&FileDoc, text)` / `write_to` —
  native-only. `read` strips a UTF-8 BOM (remembered in
  `FileDoc.bom`) and keeps every other byte — line endings, whitespace,
  the presence or absence of a final newline — exactly as written;
  non-UTF-8 bytes are `FileError::NotUtf8`. `FileDoc { path, bom, eol,
  text }`'s `eol` is the dominant ending (informational — `write` never
  consults it). On wasm only the types build; the browser SDK's
  `./file` entry owns real IO there.
- `Debouncer` — a re-triggerable window on a caller-supplied
  millisecond timeline; pure logic, no clock of its own.
- `AutoSave` — the autosave policy: a debounce window plus "the
  revision must have moved". `should_save(is_dirty, revision, now)` is
  true only when dirty, the window has elapsed, and the revision was
  not saved yet; the host owns the actual write.
- `Watcher` (native) — notify watches the file's PARENT directory,
  events filter to the file name, every match re-arms the debouncer,
  and a polling thread invokes the host callback on fire.
  `suppress_after_save(now, window)` drops the event storm the host's
  own write triggers (the hosts pass 500 ms; an echo rule on the host
  side — a fresh read identical to `last_written` — swallows any stale
  survivor).
- `decide_reload(is_dirty)` — pure policy: clean → reload silently,
  dirty → hand the decision to the host's dialog.

Design notes: `docs/design/06-file-format-paste.md` §1/§2/§6; the
external-change merge lives in `rmark-editor::merge`, not here.
