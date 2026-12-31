// Paste SDK tests (Plan F task 6): the paste event must forward BOTH
// clipboard flavors (text/plain + text/html — appendix G-4), and the
// programmatic paste() must prefer navigator.clipboard.read() — the only
// API that carries text/html — degrading to readText() (plain only,
// html null) when read() is missing or refuses (clipboard-read
// permission).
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

// `read` stays re-assignable: the paste() fallback test toggles it
// between present / missing / rejecting.
const clipboard: {
  writeText: (text: string) => Promise<void>;
  readText: () => Promise<string>;
  read:
    | (() => Promise<
        Array<{ types: string[]; getType(type: string): Promise<{ text(): Promise<string> }> }>
      >)
    | undefined;
} = {
  writeText: vi.fn(),
  readText: vi.fn(),
  read: vi.fn(),
};
Object.defineProperty(navigator, 'clipboard', {
  configurable: true,
  get: () => clipboard,
});

function makeInstance() {
  const calls = {
    paste: [] as Array<{ text: string; html: string | null }>,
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
    caretRect: () => null,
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
    setEditable: () => true,
    undo: () => true,
    redo: () => true,
    canUndo: () => true,
    canRedo: () => false,
    cursor: () => 0,
    setCursor: () => {},
    select: () => {},
    isDirty: () => false,
    markSaved: () => {},
    isComposing: () => false,
    handlePointerDown: () => {},
    handlePointerUp: () => {},
    handlePointerMove: () => {},
    handleMouseScroll: () => {},
    handleKeyDown: () => {},
    handleImePreedit: () => {},
    handleImeCommit: () => {},
    handlePaste: (text: string, html: string | null) => {
      calls.paste.push({ text, html });
    },
    handleFocusGained: () => {},
    handleFocusLost: () => {},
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

/** A paste event with a hand-set clipboardData (jsdom has no
 * ClipboardEvent constructor payload). */
function pasteEvent(flavors: Record<string, string>): Event {
  const e = new Event('paste', { bubbles: true, cancelable: true });
  (e as unknown as { clipboardData: unknown }).clipboardData = {
    getData: (type: string) => flavors[type] ?? '',
  };
  return e;
}

describe('SDK paste', () => {
  beforeEach(() => {
    document.body.innerHTML = '<div id="host"></div>';
    clipboard.writeText.mockReset().mockResolvedValue(undefined);
    clipboard.readText.mockReset().mockResolvedValue('');
    clipboard.read = vi.fn().mockResolvedValue([]);
  });

  it('paste event forwards text and text/html', async () => {
    const { viewer, calls } = await editableInstance();
    const layer = imeLayer();
    const rich = pasteEvent({ 'text/plain': 'pasted text', 'text/html': '<b>rich</b>' });
    layer.dispatchEvent(rich);
    expect(rich.defaultPrevented).toBe(true);
    expect(calls.paste).toEqual([{ text: 'pasted text', html: '<b>rich</b>' }]);

    // An absent (or empty-string) html flavor must arrive as null, not ''.
    const plain = pasteEvent({ 'text/plain': 'plain only' });
    layer.dispatchEvent(plain);
    expect(plain.defaultPrevented).toBe(true);
    expect(calls.paste[1]).toEqual({ text: 'plain only', html: null });
    viewer.destroy();
  });

  it('paste() prefers clipboard.read() flavors and falls back to readText()', async () => {
    const { viewer, calls } = await editableInstance();

    // (a) read() available: both flavors ride through, html included.
    clipboard.read = vi.fn().mockResolvedValue([
      {
        types: ['text/html', 'text/plain'],
        getType: async (type: string) => ({
          text: async () => (type === 'text/html' ? '<b>rich</b>' : 'pasted text'),
        }),
      },
    ]);
    await viewer.paste();
    expect(calls.paste).toEqual([{ text: 'pasted text', html: '<b>rich</b>' }]);

    // (b) read() missing (older browsers): readText() pastes, html null.
    calls.paste.length = 0;
    clipboard.read = undefined;
    clipboard.readText.mockResolvedValue('plain via readText');
    await viewer.paste();
    expect(calls.paste).toEqual([{ text: 'plain via readText', html: null }]);

    // (c) read() present but refused (clipboard-read permission denied):
    //     the same readText() degradation, no throw.
    calls.paste.length = 0;
    clipboard.read = vi.fn().mockRejectedValue(new Error('Permission denied'));
    await viewer.paste();
    expect(calls.paste).toEqual([{ text: 'plain via readText', html: null }]);
    viewer.destroy();
  });
});
