// The app's single Rmark instance (composable): init, state refs, and
// the imperative methods the chrome drives. The reference host initializes
// editable (Plan D) — the toolbar's 编辑/只读 toggle flips it at runtime.

import { ref, shallowRef } from 'vue';
import {
  initEditor,
  type FormatState,
  type Mode,
  type OutlineItem,
  type RmarkEditor,
} from '@office-rs/rmark';
import { pickMarkdownFile, pickSaveTarget, writeMarkdown } from '@office-rs/rmark/file';
import { decideAutosaveFinish } from '../lib/autosave';
import { downloadPdfBytes, pdfStem } from '../lib/pdfExport';
import { activeHeading } from '../lib/outlineTree';
import { applyTransform } from '../lib/toolbarActions';
import { FONT_SLICES } from '../config/fonts';

/** The display modes (Plan E three-state: rendered / live / source). */
export type ViewMode = Mode;

/** The open file's host-side session record (Plan F task 7): the
 * write-back handle (null = drop / url / no File System Access API), the
 * file name, and whether a UTF-8 BOM must be re-encoded on write. */
export interface HostFile {
  handle: FileSystemFileHandle | null;
  name: string;
  bom: boolean;
}

/** What a 保存/另存为 flow did: `written` = in-place via an adopted
 * handle; `downloaded` = no File System Access API, a Blob copy was
 * downloaded instead (the UI toasts this — nothing was saved in place,
 * so the document stays dirty). Null = cancelled / nothing written. */
export type SaveAsResult = { how: 'written' | 'downloaded'; name: string };

/** The autosave debounce (Plan F task 7). */
const AUTOSAVE_DELAY_MS = 800;

export function useRmark() {
  const instance = shallowRef<RmarkEditor | null>(null);
  const outline = ref<OutlineItem[]>([]);
  const active = ref(-1);
  const cpuFallback = ref(false);
  const pending = ref(false);
  const selectionLen = ref(0);
  const revision = ref(0);
  const error = ref('');
  const mode = ref<ViewMode>('rendered');
  /** Formatting under the caret / selection (Toolbar button states). */
  const format = ref<FormatState | null>(null);
  /** Editing is on (the toolbar's 编辑/只读 toggle mirrors it). */
  const editable = ref(false);
  /** dirty = revision moved past the last save point (write-back). */
  const dirty = ref(false);
  /** Caret line/column (1-based character counts) for the status bar. */
  const caret = ref({ line: 1, col: 1 });
  /** The open file session (null = no file behind the document yet). */
  const file = ref<HostFile | null>(null);
  /** Debounced autosave on edit; only ever writes with a handle. */
  const autoSave = ref(true);
  /** The last (auto)save time for the status bar; null = no save yet. */
  const savedAt = ref<Date | null>(null);
  /** True while a PDF export runs (the toolbar button disables on it). */
  const exporting = ref(false);
  let autosaveTimer: number | undefined;

  // Resolved once init() has stored the instance — the gate the App's
  // initial load waits on (child components mount their hooks before the
  // parent's, so App.onMounted alone would race the viewer's creation).
  let whenReadyResolve: (() => void) | null = null;
  const whenReady = new Promise<void>((resolve) => {
    whenReadyResolve = resolve;
  });

  function refreshActive(): void {
    const inst = instance.value;
    if (!inst || outline.value.length === 0) {
      active.value = -1;
      return;
    }
    active.value = activeHeading(
      outline.value,
      (offset) => inst.rectOf(offset),
      inst.scrollPosition().y,
    );
  }

  /** 1-based line/column of a byte offset over `text` (character counts). */
  function lineColOf(text: string, cursor: number): { line: number; col: number } {
    const before = text.slice(0, Math.min(cursor, text.length));
    const lines = before.split('\n');
    return { line: lines.length, col: [...lines[lines.length - 1]!].length + 1 };
  }

  // ----- file session (Plan F task 7) -----

  function cancelAutosave(): void {
    if (autosaveTimer !== undefined) {
      clearTimeout(autosaveTimer);
      autosaveTimer = undefined;
    }
  }

  /** Record the session for the freshly loaded document: a pending
   * autosave dies with it (the old doc's debounce must never hit the new
   * doc's handle) and the saved-time display resets (no save yet). */
  function recordLoaded(handle: FileSystemFileHandle | null, name: string, bom: boolean): void {
    cancelAutosave();
    file.value = { handle, name, bom };
    savedAt.value = null;
  }

  /** Arm (or re-arm) the debounced autosave. Called from onChange only
   * after its isDirty() guard, so programmatic loads never arm it. */
  function armAutosave(): void {
    if (!autoSave.value) {
      return;
    }
    cancelAutosave();
    autosaveTimer = window.setTimeout(() => {
      autosaveTimer = undefined;
      void autosaveWrite();
    }, AUTOSAVE_DELAY_MS);
  }

  /** The debounced write: still dirty AND a handle at expiry, else a
   * no-op (a markSaved race or a no-handle document must not write). */
  async function autosaveWrite(): Promise<void> {
    const inst = instance.value;
    const cur = file.value;
    if (!inst || !autoSave.value || !cur?.handle || !inst.isDirty()) {
      return;
    }
    const text = inst.source();
    await writeMarkdown(cur.handle, cur.name, text, cur.bom);
    // Post-write bookkeeping decided by CONTENT DRIFT (never the dirty
    // flag — it is the write's precondition and only markSaved clears
    // it, so it is true on every clean write): a concurrent edit leaves
    // stale bytes on disk and re-arms; a clean write closes the save
    // point; a session switch skips (the new document owns the state).
    const outcome = decideAutosaveFinish(file.value !== cur, inst.source() !== text);
    if (outcome === 'rearm') {
      armAutosave();
      return;
    }
    if (outcome === 'finish') {
      finishSave();
    }
  }

  /** Close a save point: kernel snapshot + status mirror + saved clock. */
  function finishSave(): void {
    instance.value?.markSaved();
    dirty.value = false;
    savedAt.value = new Date();
  }

  /** 打开: pick a markdown file (null = cancelled → no-op), load it, and
   * record the session from the SDK's decode (handle + name + bom). */
  async function openFromPicker(): Promise<string | null> {
    const picked = await pickMarkdownFile();
    if (!picked) {
      return null;
    }
    await load(picked.text);
    recordLoaded(picked.handle, picked.name, picked.bom);
    return picked.name;
  }

  /** 保存 / Ctrl+S: with a handle — write in place (BOM preserved) and
   * close the save point; without — route to the 另存为 flow (which on
   * browsers without the File System Access API downloads a copy).
   * Returns what happened, null when nothing was written. */
  async function saveFile(): Promise<SaveAsResult | null> {
    const inst = instance.value;
    if (!inst) {
      return null;
    }
    const cur = file.value;
    if (!cur?.handle) {
      return saveFileAs();
    }
    const text = inst.source();
    await writeMarkdown(cur.handle, cur.name, text, cur.bom);
    if (file.value === cur) {
      finishSave();
    }
    return { how: 'written', name: cur.name };
  }

  /** 另存为: with the File System Access API — pick a target (null =
   * cancelled → no-op, the pinned SDK contract), write with the current
   * BOM, and adopt the returned handle as the session. Without the API
   * (Firefox/Safari) pickSaveTarget is pinned to resolve null there
   * (= "cancelled"), so it is bypassed entirely: write a Blob download
   * of a copy instead of silently no-oping (file.ts's own "the host
   * then falls back" path; G-6 full-capability showcase). Returns what
   * happened, or null when nothing was written. */
  async function saveFileAs(): Promise<SaveAsResult | null> {
    const inst = instance.value;
    if (!inst) {
      return null;
    }
    const name = file.value?.name ?? 'untitled.md';
    const bom = file.value?.bom ?? false;
    // The availability test mirrors the SDK's file.ts exactly
    // (typeof === 'function'), so the two can never disagree.
    if (typeof window.showSaveFilePicker !== 'function') {
      await writeMarkdown(null, name, inst.source(), bom);
      return { how: 'downloaded', name };
    }
    const target = await pickSaveTarget(name);
    if (!target) {
      return null;
    }
    const finalName = target.name || name;
    await writeMarkdown(target, finalName, inst.source(), bom);
    file.value = { handle: target, name: finalName, bom };
    finishSave();
    return { how: 'written', name: finalName };
  }

  /** The toolbar's 自动保存 toggle: off clears a pending debounce. */
  function setAutoSave(on: boolean): void {
    autoSave.value = on;
    if (!on) {
      cancelAutosave();
    }
  }

  /** 导出 PDF (Plan G task 6): the full-entry wasm export (A4 + kernel
   * defaults, page numbers on, images prefetched by the SDK) downloaded
   * as `<stem>.pdf`; title = the file stem or "document". The /view
   * build has no exportPdf — its throw surfaces to the caller's toast.
   * One export at a time; resolves with the downloaded name, null when
   * a re-click arrived mid-export. */
  async function exportPdf(): Promise<string | null> {
    const inst = instance.value;
    if (!inst || exporting.value) {
      return null;
    }
    exporting.value = true;
    try {
      const stem = pdfStem(file.value?.name);
      const bytes = await inst.exportPdf({ title: stem, embedImages: true });
      downloadPdfBytes(bytes, stem);
      return `${stem}.pdf`;
    } finally {
      exporting.value = false;
    }
  }

  async function init(root: HTMLElement): Promise<void> {
    try {
      const inst = await initEditor(root, {
        fontSlices: FONT_SLICES,
        progressive: 'idle',
        onChange: (rev) => {
          revision.value = rev;
          // Edit-originated changes only (Plan F task 7): a programmatic
          // load_source also fires onChange but arrives clean (isDirty
          // false) — arming on it would autosave a fresh file unasked.
          dirty.value = instance.value?.isDirty() ?? false;
          if (dirty.value) {
            armAutosave();
          }
        },
        onLinkClick: (t) => {
          if (t.kind === 'url') {
            window.open(t.url, '_blank', 'noopener');
          }
        },
        onOutlineChange: (items) => {
          outline.value = items;
        },
        onSelectionChange: (sel) => {
          selectionLen.value = sel ? Math.max(0, sel[1] - sel[0]) : 0;
        },
        onCaretChange: (rect) => {
          if (rect === null) {
            return;
          }
          const instNow = instance.value;
          if (instNow) {
            caret.value = lineColOf(instNow.source(), instNow.cursor());
          }
        },
        onScrollChange: () => {
          refreshActive();
        },
        onLayoutComplete: () => {
          pending.value = instance.value?.layoutPending() ?? false;
        },
        onFormatChange: (state) => {
          format.value = state;
        },
        onImageStateChange: () => {
          /* the canvas renders states; the chrome needs nothing yet */
        },
      });
      instance.value = inst;
      cpuFallback.value = inst.isCpuFallback();
      editable.value = true;
      format.value = inst.formatState();
      // Debug-only host-file hook (Plan E precedent, d307353): CDP-driven
      // acceptance cannot click the native file-picker dialog, so it
      // injects an OPFS FileSystemFileHandle to machine-verify the
      // autosave chain. It goes ON the instance, not window.__rmark:
      // MarkdownView's dev/?dev=1 hook (Plan B, ca2afa4) re-assigns
      // window.__rmark to the raw instance right after init() returns —
      // the smoke script's readiness contract (scripts/smoke-nogpu.mjs)
      // reads isCpuFallback()/revision() off it — so anything not on the
      // instance is clobbered. source/cursor/formatState already exist on
      // the instance and must not be shadowed.
      Object.assign(inst, {
        hostFile: {
          inject: (handle: FileSystemFileHandle, name: string, bom: boolean): void => {
            recordLoaded(handle, name, bom);
          },
          state: () => ({
            file: file.value ? { ...file.value } : null,
            dirty: dirty.value,
            autoSave: autoSave.value,
            savedAt: savedAt.value,
          }),
            saveNow: async (): Promise<void> => {
              await saveFile();
            },
        },
      });
      whenReadyResolve?.();
    } catch (e) {
      error.value = e instanceof Error ? e.message : String(e);
      throw e;
    }
  }

  async function load(text: string): Promise<void> {
    // Programmatic load: no autosave may survive it (the caller records
    // the new session via recordLoaded; see the onChange isDirty guard).
    cancelAutosave();
    await instance.value?.loadSource(text);
    pending.value = instance.value?.layoutPending() ?? false;
    refreshActive();
  }

  function setMode(next: ViewMode): void {
    mode.value = next;
    instance.value?.setMode(next);
  }

  /** The Toolbar's transform proxy: name → RmarkEditor method, then
   * refresh the format mirror (the callback fires too, but a refused
   * transform fires nothing and the mirror must stay truthful). */
  function transform(name: string, args?: Record<string, unknown>): boolean {
    const inst = instance.value;
    if (!inst) {
      return false;
    }
    const ok = applyTransform(inst, name, args);
    format.value = inst.formatState();
    return ok;
  }

  /** The toolbar's 编辑/只读 toggle: set_editable(true) switches the
   * kernel to source mode; off keeps the mode but rejects text — except
   * live preview, which is an editing face and falls back to rendered. */
  function toggleEditable(): void {
    const inst = instance.value;
    if (!inst) {
      return;
    }
    const next = !editable.value;
    inst.setEditable(next);
    editable.value = next;
    if (next) {
      mode.value = 'source';
    } else if (mode.value === 'live-preview') {
      setMode('rendered');
    }
  }

  function setTheme(theme: 'light' | 'dark'): void {
    instance.value?.setTheme(theme);
  }

  function selectOutline(index: number): void {
    const item = outline.value[index];
    if (item) {
      instance.value?.scrollToAnchor(item.id);
    }
  }

  return {
    instance,
    outline,
    active,
    cpuFallback,
    pending,
    selectionLen,
    revision,
    error,
    mode,
    editable,
    dirty,
    caret,
    format,
    file,
    autoSave,
    savedAt,
    exporting,
    exportPdf,
    init,
    whenReady,
    load,
    setMode,
    transform,
    setTheme,
    selectOutline,
    refreshActive,
    toggleEditable,
    recordLoaded,
    openFromPicker,
    saveFile,
    saveFileAs,
    setAutoSave,
  };
}
