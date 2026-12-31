# rmark-xilem-app

Read-write xilem reference host (Plan F task 8, spec appendix G-1).
Layer 8: file sessions, autosave, watching and the external-change dialog
on top of `rmark-xilem-view` + `rmark-file`.

```
toolbar (open/save/save-as/autosave toggle) ──► host::file_session
                                                  │  pump() at the top of
                                                  │  every app_logic run
    watcher poll thread ──► external_pending flag ──► wake hub
    heartbeat thread    ──► autosave_armed flag    ──► wake hub
                                                  ▼
    MarkdownView::build installed the sender (ViewCtx::proxy → winit
    user event → Wake action → app_logic rerun)
```

## File session (appendix G-1)

- The session is `AppState.file: Option<FileDoc>` (`rmark_file::read` /
  `write_to`); open/save/save-as/autosave all go through
  `host/file_session.rs`. Text IO is byte-faithful: the BOM is stripped
  on read, restored per `doc.bom` on write; nothing is normalized.
- The component is only reachable from the command queue, and closures
  cannot return values — every component read that needs a result rides a
  shared slot: the closure fills it at rebuild, the next `pump` collects
  it, and `WakeHub::wake` guarantees that next rerun.
- One clock for everything `rmark-file`: unix-epoch ms from
  `file_session::epoch_ms` (`AutoSave::notify`/`should_save`,
  `Watcher::suppress_after_save`). `AutoSave` sentinels start at revision
  0 — `notify` is only called from edit-originated Changed reports,
  never at load (`in_load` marks open/reload-originated ones).
- Save suppression: after every write `suppress_after_save(now, 500)`;
  the policy tolerates one stale trigger — a watcher event whose bytes
  equal `last_written` (what this host last wrote) is skipped as echo.
- `pump` ordering (fix round 4): finished writes collect first (the echo
  check compares against `last_written`), external changes merge NEXT,
  and the autosave fires LAST. An autosave racing the merge would
  overwrite the incoming edit and the echo rule would then swallow it as
  our own write (the live 13:59 loss). The toolbar toggle rules the
  autosave write itself (`autosave_should_write`, pure + tested): arming
  the policy on edits/merges never writes with the toggle off — gating
  only the heartbeat's wake is not enough, because every rerun polls the
  policy.
- The watcher callback runs on the watcher's poll thread: flag + wake,
  nothing else. Dialogs NEVER run on the UI thread (fix round 3): 打开 /
  另存为 / the conflict dialog use rfd's async API, whose future is
  awaited on a worker thread (`spawn_dialog` via `pollster::block_on`);
  the result parks in a `DialogSlot` and the wake hub reruns the loop —
  `pump` collects. A modal loop on the dispatching UI thread wedges the
  whole app until user input (live-acceptance finding).
- Merge BASIS (fix round 5): `expected_snapshot` tracks the text the
  host last loaded / wrote / merged-in — what the component's snapshot
  must equal. `start_external_change`'s closure compares them and forces
  a drifted merge to the dialog (`外部修改：快照不一致，需选择`): a
  snapshot that drifted from the disk basis diffs the incoming against
  the wrong base and can wholesale-apply it over local work — the live
  round-5 loss, whose mover stayed unpinned (a snapshot move without a
  host mirror close). The conflict doc stays parked in `external_doc`
  until the choice applies. The host pipeline is headless-testable:
  `file_session_tests.rs` drives the real pump/slots/component.
- External changes: `component.reload_merge(text)` outcome decides —
  `Reloaded` silent reload ("外部修改：已重载"), `Merged` keeps dirty
  ("外部修改：已合并"), `Conflict` shows the three-way dialog
  (`YesNoCancelCustom`: 重新加载 / 保留我的修改 / 另存为…; Cancel keeps
  local). The workspace rfd enables `common-controls-v6` so Windows
  renders the real three custom labels.
- Status strings are machine-checked by the acceptance flow: `• 未保存`,
  `已自动保存 HH:MM` (autosave), `已保存 HH:MM` (manual), `外部修改：已重载
  / 已合并 / 已保留`.

## Wake / heartbeat mechanism (Ruling 5 decision)

Chosen: the pin's proxy route, NOT a widget `needs_frame` heartbeat.
This xilem pin (rev 271a27a) hides winit's `EventLoopProxy` inside
`Xilem::run_in`, but exposes the equivalent publicly: `ViewCtx::proxy()`
returns an `Arc<dyn RawProxy>` and `MessageProxy`-style sends travel
`MasonryUserEvent::AsyncAction` → winit user event → driver → view
`message` → `MessageResult::Action(())` → app logic rerun. So
`MarkdownView::build` installs a sender into the host's `WakeHub`
(`rmark-xilem-view` surface: `Wake` action + `wake_hub` builder), and two
plain threads use it — the watcher's poll thread (on file events) and the
autosave heartbeat (a 500 ms poll on the `autosave_armed` mirror; the
flag keeps the loop idle when clean). The `needs_frame` fallback was
rejected: it only fires while the widget's anim chain is alive (blink /
progressive tail), so read-only idleness would still need a poll, and it
cannot carry the watcher's unscheduled fires.
