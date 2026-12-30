// Editing SDK tests: the editable input wiring (every key forwarded with
// preventDefault, clipboard chords intercepted), the cut/paste DOM events,
// and the /view entry refusing editable init.
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { createRmark } from '../src/core';
import type { WasmMarkdown, WasmMarkdownEditing, WasmModule } from '../src/wasmTypes';

// jsdom shims the wiring touches (mirrors wiring.test.ts).
if (!window.matchMedia) {
  Object.defineProperty(window, 'matchMedia', {
    writable: true,
    value: (query: string) => ({
      matches: false,
      media: query,
      onchange: null,
      addListener: vi.fn(),
      removeListener: vi.fn(),
      addEventListener: vi.fn(),
      removeEventListener: vi.fn(),
      dispatchEvent: vi.fn(),
    }),
  });
}
class ROStub {
  observe = vi.fn();
  unobserve = vi.fn();
  disconnect = vi.fn();
}
if (!window.ResizeObserver) {
  (window as unknown as { ResizeObserver: typeof ResizeObserver }).ResizeObserver =
    ROStub as unknown as typeof ResizeObserver;
}
if (!window.Worker) {
  (window as unknown as { Worker: typeof Worker }).Worker = class {
    onmessage: ((ev: unknown) => void) | null = null;
    onerror: ((ev: unknown) => void) | null = null;
    postMessage(): void {}
    terminate(): void {}
    addEventListener(): void {}
    removeEventListener(): void {}
    dispatchEvent(): boolean {
      return false;
    }
  } as unknown as typeof Worker;
}

const clipboard = {
  writeText: vi.fn<(text: string) => Promise<void>>(),
  readText: vi.fn<(text: string) => Promise<string>>(),
};
Object.defineProperty(navigator, 'clipboard', {
  configurable: true,
  get: () => clipboard,
});

function makeInstance() {
  const calls = {
    keyDown: [] as Array<{ key: string; shift: boolean; ctrl: boolean; alt: boolean; meta: boolean }>,
    paste: [] as string[],
    backspace: 0,
    preedit: [] as string[],
    commit: [] as string[],
    caretRect: 0,
    setEditableCalls: [] as boolean[],
    undo: 0,
    redo: 0,
    focusGained: 0,
    focusLost: 0,
  };
  const inst: WasmMarkdown & Partial<WasmMarkdownEditing> = {
    render_frame: () => -1,
    handle_resize: () => {},
    setScaleFactor: () => {},
    isCpuFallback: () => true,
    loadSource: () => {},
    reload: () => {},
    revision: () => 1,
    layoutPending: () => false,
    outline: () => [],
    scrollToAnchor: () => true,
    scrollToSource: () => {},
    scrollPosition: () => [0, 0],
    visibleSourceRange: () => [0, 0],
    hitTest: () => null,
    rectOf: () => null,
    caretRect: () => {
      calls.caretRect += 1;
      return { x: 5, y: 6, width: 2, height: 20 };
    },
    codeBlockSourceAt: () => null,
    selection: () => null,
    setSelection: () => {},
    selectAll: () => {},
    selectedText: () => 'selected',
    selectedSource: () => null,
    source: () => '',
    codepoints: () => [],
    imageUrls: () => [],
    provideImage: () => false,
    setTheme: () => {},
    setMode: () => {},
    setEditable: (on: boolean) => {
      calls.setEditableCalls.push(on);
      return true;
    },
    undo: () => {
      calls.undo += 1;
      return true;
    },
    redo: () => {
      calls.redo += 1;
      return true;
    },
    canUndo: () => true,
    canRedo: () => false,
    cursor: () => 3,
    setCursor: () => {},
    select: () => {},
    isDirty: () => true,
    markSaved: () => {},
    isComposing: () => false,
    handlePointerDown: () => {},
    handlePointerUp: () => {},
    handlePointerMove: () => {},
    handleMouseScroll: () => {},
    handleKeyDown: (key: string, shift: boolean, ctrl: boolean, alt: boolean, meta: boolean) => {
      if (key === 'Backspace') {
        calls.backspace += 1;
      } else {
        calls.keyDown.push({ key, shift, ctrl, alt, meta });
      }
    },
    handleImePreedit: (text: string) => {
      calls.preedit.push(text);
    },
    handleImeCommit: (text: string) => {
      calls.commit.push(text);
    },
    handlePaste: (text: string) => {
      calls.paste.push(text);
    },
    handleFocusGained: () => {
      calls.focusGained += 1;
    },
    handleFocusLost: () => {
      calls.focusLost += 1;
    },
    registerFont: () => true,
    registerFontSlice: () => true,
    setOnChange: () => {},
    setOnOutlineChange: () => {},
    setOnSelectionChange: () => {},
    setOnLinkClick: () => {},
    setOnImageStateChange: () => {},
    setOnLayoutComplete: () => {},
    setOnPointerCursor: () => {},
    setOnCaretChange: () => {},
    setOnFormatChange: () => {},
  };
  return { inst: inst as WasmMarkdown & WasmMarkdownEditing, calls };
}

function mockModule(inst: WasmMarkdown): WasmModule {
  return {
    default: async () => undefined,
    create_wasm_markdown: async () => inst,
    create_wasm_markdown_cpu: async () => inst,
  };
}

async function editableInstance() {
  const { inst, calls } = makeInstance();
  const Rmark = createRmark(async () => mockModule(inst), { editing: true });
  const viewer = await Rmark.init(document.getElementById('host')!, {
    editable: true,
    fontSlices: null,
    progressive: 'off',
  });
  return { viewer, calls };
}

function imeLayer(): HTMLTextAreaElement {
  const layer = document.querySelector('textarea.rmark-ime-layer');
  expect(layer, 'the transparent IME layer exists').toBeTruthy();
  return layer as HTMLTextAreaElement;
}

function keydown(layer: HTMLElement, init: KeyboardEventInit): KeyboardEvent {
  const e = new KeyboardEvent('keydown', { bubbles: true, cancelable: true, ...init });
  layer.dispatchEvent(e);
  return e;
}

describe('editable SDK wiring', () => {
  beforeEach(() => {
    document.body.innerHTML = '<div id="host"></div>';
    clipboard.writeText.mockReset().mockResolvedValue(undefined);
    clipboard.readText.mockReset().mockResolvedValue('');
  });

  it('editable init routes every key to wasm with preventDefault; read-only forwards only the Plan B subset', async () => {
    const { viewer, calls } = await editableInstance();
    const layer = imeLayer();
    for (const key of ['a', 'x', 'Enter', 'Backspace', 'ArrowLeft']) {
      const e = keydown(layer, { key });
      expect(e.defaultPrevented, key).toBe(true);
    }
    // the mock routes Backspace to its own counter
    expect(calls.keyDown.map((k) => k.key)).toEqual(['a', 'x', 'Enter', 'ArrowLeft']);
    expect(calls.backspace).toBe(1);
    viewer.destroy();

    // read-only: the canvas forwards only the Plan B subset ('a' is not in it)
    const { inst, calls: ro } = makeInstance();
    const Rmark = createRmark(async () => mockModule(inst), { editing: true });
    const readonly = await Rmark.init(document.getElementById('host')!, { fontSlices: null });
    const canvas = document.querySelector('canvas')!;
    keydown(canvas, { key: 'a' });
    expect(ro.keyDown).toEqual([]);
    keydown(canvas, { key: 'ArrowDown' });
    expect(ro.keyDown.map((k) => k.key)).toEqual(['ArrowDown']);
    readonly.destroy();
  });

  it('ctrl+c/x/v are intercepted and never forwarded as KeyDown', async () => {
    const { viewer, calls } = await editableInstance();
    const layer = imeLayer();
    keydown(layer, { key: 'c', ctrlKey: true });
    keydown(layer, { key: 'x', ctrlKey: true });
    keydown(layer, { key: 'v', ctrlKey: true });
    expect(calls.keyDown, 'no character keys reach wasm').toEqual([]);
    expect(clipboard.writeText).toHaveBeenCalledTimes(2); // c copies; x copies+backspace
    await vi.waitFor(() => {
      expect(calls.backspace).toBe(1); // x cuts
    });
    viewer.destroy();
  });

  it('cut event = copy + Backspace; paste event forwards text/plain', async () => {
    const { viewer, calls } = await editableInstance();
    const layer = imeLayer();
    layer.dispatchEvent(new Event('cut', { bubbles: true, cancelable: true }));
    expect(clipboard.writeText).toHaveBeenCalledWith('selected');
    await vi.waitFor(() => {
      expect(calls.backspace).toBe(1); // cut() = copy + Backspace
    });

    const paste = new Event('paste', { bubbles: true, cancelable: true });
    (paste as unknown as { clipboardData: unknown }).clipboardData = {
      getData: (type: string) => (type === 'text/plain' ? 'pasted text' : ''),
    };
    layer.dispatchEvent(paste);
    expect(paste.defaultPrevented).toBe(true);
    expect(calls.paste).toEqual(['pasted text']);
    viewer.destroy();
  });

  it('view entry throws on editable: true', async () => {
    const { Rmark } = await import('../index.view');
    await expect(
      Rmark.init(document.getElementById('host')!, { editable: true, fontSlices: null }),
    ).rejects.toThrow(/no editing/);
  });
});

describe('editable SDK wiring — review fixes', () => {
  beforeEach(() => {
    document.body.innerHTML = '<div id="host"></div>';
    clipboard.writeText.mockReset().mockResolvedValue(undefined);
    clipboard.readText.mockReset().mockResolvedValue('');
  });

  it('editable init turns kernel editing ON (setEditable(true) at init)', async () => {
    const { viewer, calls } = await editableInstance();
    expect(calls.setEditableCalls).toEqual([true]);
    viewer.destroy();
  });

  it('layer focus/blur forward to wasm (the caret renders and blink runs)', async () => {
    const { viewer, calls } = await editableInstance();
    const layer = imeLayer();
    layer.dispatchEvent(new Event('focus', { bubbles: true }));
    expect(calls.focusGained).toBe(1);
    layer.dispatchEvent(new Event('blur', { bubbles: true }));
    expect(calls.focusLost).toBe(1);
    viewer.destroy();
  });

  it('ctrl+z / ctrl+y reach undo/redo, never KeyDown', async () => {
    const { viewer, calls } = await editableInstance();
    const layer = imeLayer();
    keydown(layer, { key: 'z', ctrlKey: true });
    keydown(layer, { key: 'y', ctrlKey: true });
    keydown(layer, { key: 'z', ctrlKey: true, shiftKey: true });
    expect(calls.undo).toBe(1);
    expect(calls.redo).toBe(2);
    expect(calls.keyDown, 'chords never reach handleKeyDown').toEqual([]);
    viewer.destroy();
  });
});
