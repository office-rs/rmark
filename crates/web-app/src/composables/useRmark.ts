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
import { activeHeading } from '../lib/outlineTree';
import { applyTransform } from '../lib/toolbarActions';
import { FONT_SLICES } from '../config/fonts';

/** The display modes (Plan E three-state: rendered / live / source). */
export type ViewMode = Mode;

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
  /** dirty = revision moved past the last markSaved (Ctrl+S). */
  const dirty = ref(false);
  /** Caret line/column (1-based character counts) for the status bar. */
  const caret = ref({ line: 1, col: 1 });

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

  async function init(root: HTMLElement): Promise<void> {
    try {
      const inst = await initEditor(root, {
        fontSlices: FONT_SLICES,
        progressive: 'idle',
        onChange: (rev) => {
          revision.value = rev;
          dirty.value = true;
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
      // Debug surface for manual acceptance (Plan E Task 10 ⑤): the
      // console can diff the source before/after host actions.
      Object.assign(window, {
        __rmark: {
          source: () => inst.source(),
          cursor: () => inst.cursor(),
          formatState: () => inst.formatState(),
        },
      });
      whenReadyResolve?.();
    } catch (e) {
      error.value = e instanceof Error ? e.message : String(e);
      throw e;
    }
  }

  async function load(text: string): Promise<void> {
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

  /** Ctrl+S: record the save point (Plan F owns real persistence). */
  function markSaved(): void {
    instance.value?.markSaved();
    dirty.value = false;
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
    init,
    whenReady,
    load,
    setMode,
    transform,
    setTheme,
    selectOutline,
    refreshActive,
    toggleEditable,
    markSaved,
  };
}
