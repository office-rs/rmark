// The app's single Rmark instance (composable): init, state refs, and
// the imperative methods the chrome drives.

import { ref, shallowRef } from 'vue';
import { Rmark, type OutlineItem, type RmarkInstance } from '@office-rs/rmark';
import { activeHeading } from '../lib/outlineTree';
import { FONT_SLICES } from '../config/fonts';

export type ViewMode = 'rendered' | 'source';

export function useRmark() {
  const instance = shallowRef<RmarkInstance | null>(null);
  const outline = ref<OutlineItem[]>([]);
  const active = ref(-1);
  const cpuFallback = ref(false);
  const pending = ref(false);
  const selectionLen = ref(0);
  const revision = ref(0);
  const error = ref('');
  const mode = ref<ViewMode>('rendered');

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

  async function init(root: HTMLElement): Promise<void> {
    try {
      const inst = await Rmark.init(root, {
        fontSlices: FONT_SLICES,
        progressive: 'idle',
        onChange: (rev) => {
          revision.value = rev;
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
        onScrollChange: () => {
          refreshActive();
        },
        onLayoutComplete: () => {
          pending.value = instance.value?.layoutPending() ?? false;
        },
        onImageStateChange: () => {
          /* the canvas renders states; the chrome needs nothing yet */
        },
      });
      instance.value = inst;
      cpuFallback.value = inst.isCpuFallback();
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

  function toggleMode(): void {
    setMode(mode.value === 'source' ? 'rendered' : 'source');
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
    init,
    whenReady,
    load,
    setMode,
    toggleMode,
    setTheme,
    selectOutline,
    refreshActive,
  };
}
