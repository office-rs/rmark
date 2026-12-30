// Transform / format-state / three-mode SDK tests (Plan E task 7): the
// editor methods' exact (name, argsJson) wire contract, the mode string →
// 0/1/2 mapping, and the onFormatChange payload being the parsed JSON,
// deferred to a microtask.
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { createRmark } from '../src/core';
import type { RmarkEditor } from '../types';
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

function makeInstance() {
  // The wasm handle owns the text: `state` models the kernel's side of
  // the contract (edits mutate the text and fire the captured onChange)
  // so the SDK's source() cache behavior is observable.
  const state = { text: '', revision: 1 };
  const calls = {
    transforms: [] as Array<{ name: string; args: string | null }>,
    results: true as boolean,
    setMode: [] as number[],
    formatChangeCb: null as ((payload: unknown) => void) | null,
    onChangeCb: null as ((revision: number) => void) | null,
  };
  const inst: WasmMarkdown & Partial<WasmMarkdownEditing> = {
    render_frame: () => -1,
    handle_resize: () => {},
    setScaleFactor: () => {},
    isCpuFallback: () => true,
    loadSource: (text: string) => {
      state.text = text;
    },
    source: () => state.text,
    revision: () => state.revision,
    layoutPending: () => false,
    outline: () => [],
    scrollToAnchor: () => true,
    scrollToSource: () => {},
    scrollPosition: () => [0, 0],
    visibleSourceRange: () => [0, 0],
    hitTest: () => null,
    rectOf: () => null,
    codeBlockSourceAt: () => null,
    selection: () => null,
    setSelection: () => {},
    selectAll: () => {},
    selectedText: () => '',
    selectedSource: () => null,
    codepoints: () => [],
    imageUrls: () => [],
    provideImage: () => false,
    setTheme: () => {},
    setMode: (mode: number) => {
      calls.setMode.push(mode);
    },
    setEditable: () => true,
    undo: () => true,
    redo: () => true,
    canUndo: () => true,
    canRedo: () => true,
    cursor: () => 0,
    setCursor: () => {},
    select: () => {},
    reload: () => {},
    isDirty: () => false,
    markSaved: () => {},
    caretRect: () => null,
    isComposing: () => false,
    handleImePreedit: () => {},
    handleImeCommit: () => {},
    handlePaste: () => {},
    handlePointerDown: () => {},
    handlePointerUp: () => {},
    handlePointerMove: () => {},
    handleMouseScroll: () => {},
    handleKeyDown: () => {},
    handleFocusGained: () => {},
    handleFocusLost: () => {},
    registerFont: () => true,
    registerFontSlice: () => true,
    setOnChange: (cb: (revision: number) => void) => {
      calls.onChangeCb = cb;
    },
    setOnOutlineChange: () => {},
    setOnSelectionChange: () => {},
    setOnLinkClick: () => {},
    setOnImageStateChange: () => {},
    setOnLayoutComplete: () => {},
    setOnPointerCursor: () => {},
    setOnCaretChange: () => {},
    executeTransform: (name: string, args: string | null) => {
      calls.transforms.push({ name, args });
      return calls.results;
    },
    formatState: () => ({
      bold: true,
      italic: false,
      strike: false,
      code: false,
      link: null,
      heading: null,
      list: 'bullet',
      task: null,
      quote: false,
      codeBlock: false,
      inTable: false,
    }),
    setOnFormatChange: (cb: ((payload: unknown) => void) | null) => {
      calls.formatChangeCb = cb;
    },
  };
  return { inst: inst as WasmMarkdown & WasmMarkdownEditing, calls, state };
}

function mockModule(inst: WasmMarkdown): WasmModule {
  return {
    default: async () => undefined,
    create_wasm_markdown: async () => inst,
    create_wasm_markdown_cpu: async () => inst,
  };
}

async function editableInstance(
  opts: { onFormatChange?: (state: unknown) => void } = {},
) {
  const { inst, calls, state } = makeInstance();
  const Rmark = createRmark(async () => mockModule(inst), { editing: true });
  const viewer = (await Rmark.init(document.getElementById('host')!, {
    editable: true,
    fontSlices: null,
    progressive: 'off',
    ...opts,
  })) as unknown as RmarkEditor;
  return { viewer, calls, state };
}

describe('editor transform methods', () => {
  beforeEach(() => {
    document.body.innerHTML = '<div id="host"></div>';
  });

  it('editor methods map to transform names and args', async () => {
    const { viewer, calls } = await editableInstance();

    // No-arg transforms pass a null args JSON.
    expect(viewer.bold()).toBe(true);
    expect(viewer.italic()).toBe(true);
    expect(viewer.strike()).toBe(true);
    expect(viewer.code()).toBe(true);
    expect(viewer.bulletList()).toBe(true);
    expect(viewer.orderedList()).toBe(true);
    expect(viewer.taskList()).toBe(true);
    expect(viewer.blockquote()).toBe(true);
    expect(viewer.horizontalRule()).toBe(true);
    expect(viewer.insertTableRow()).toBe(true);
    expect(viewer.insertTableColumn()).toBe(true);
    expect(viewer.deleteTableRow()).toBe(true);
    expect(viewer.deleteTableColumn()).toBe(true);
    expect(viewer.indent()).toBe(true);
    expect(viewer.outdent()).toBe(true);
    expect(calls.transforms).toEqual([
      { name: 'bold', args: null },
      { name: 'italic', args: null },
      { name: 'strike', args: null },
      { name: 'code', args: null },
      { name: 'bulletList', args: null },
      { name: 'orderedList', args: null },
      { name: 'taskList', args: null },
      { name: 'blockquote', args: null },
      { name: 'horizontalRule', args: null },
      { name: 'insertTableRow', args: null },
      { name: 'insertTableColumn', args: null },
      { name: 'deleteTableRow', args: null },
      { name: 'deleteTableColumn', args: null },
      { name: 'indent', args: null },
      { name: 'outdent', args: null },
    ]);

    // link: title only when provided; url always.
    expect(viewer.link('https://x', 'T')).toBe(true);
    expect(viewer.link('https://x')).toBe(true);
    expect(calls.transforms.slice(-2)).toEqual([
      { name: 'link', args: '{"url":"https://x","title":"T"}' },
      { name: 'link', args: '{"url":"https://x"}' },
    ]);

    // heading: null = clear (no args), a number = level.
    expect(viewer.heading(null)).toBe(true);
    expect(viewer.heading(2)).toBe(true);
    expect(calls.transforms.slice(-2)).toEqual([
      { name: 'heading', args: null },
      { name: 'heading', args: '{"level":2}' },
    ]);

    // codeBlock: lang only when provided.
    expect(viewer.codeBlock()).toBe(true);
    expect(viewer.codeBlock('rust')).toBe(true);
    expect(calls.transforms.slice(-2)).toEqual([
      { name: 'codeBlock', args: null },
      { name: 'codeBlock', args: '{"lang":"rust"}' },
    ]);

    // image: alt only when provided.
    expect(viewer.image('/i.png', 'a')).toBe(true);
    expect(viewer.image('/i.png')).toBe(true);
    expect(calls.transforms.slice(-2)).toEqual([
      { name: 'image', args: '{"url":"/i.png","alt":"a"}' },
      { name: 'image', args: '{"url":"/i.png"}' },
    ]);

    // insertTable: rows and cols.
    expect(viewer.insertTable(2, 3)).toBe(true);
    expect(calls.transforms.slice(-1)).toEqual([
      { name: 'insertTable', args: '{"rows":2,"cols":3}' },
    ]);

    // The kernel's false (refused transform) passes through.
    calls.results = false;
    expect(viewer.bold()).toBe(false);
    viewer.destroy();
  });

  it('formatState() resolves the parsed kernel JSON', async () => {
    const { viewer } = await editableInstance();
    expect(viewer.formatState()).toEqual({
      bold: true,
      italic: false,
      strike: false,
      code: false,
      link: null,
      heading: null,
      list: 'bullet',
      task: null,
      quote: false,
      codeBlock: false,
      inTable: false,
    });
    viewer.destroy();
  });
});

describe('three modes', () => {
  beforeEach(() => {
    document.body.innerHTML = '<div id="host"></div>';
  });

  it('mode strings map to 0/1/2', async () => {
    const { viewer, calls } = await editableInstance();
    viewer.setMode('source');
    viewer.setMode('live-preview');
    viewer.setMode('rendered');
    expect(calls.setMode).toEqual([1, 2, 0]);
    viewer.destroy();
  });
});

describe('onFormatChange', () => {
  beforeEach(() => {
    document.body.innerHTML = '<div id="host"></div>';
  });

  it('onFormatChange payload is the parsed JSON and deferred', async () => {
    const onFormatChange = vi.fn();
    const { viewer, calls } = await editableInstance({ onFormatChange });
    expect(calls.formatChangeCb, 'the wasm slot is wired at init').toBeTruthy();

    // The kernel (via js_sys::JSON::parse) hands over an OBJECT; the host
    // callback must not run synchronously inside the wasm export.
    const payload = {
      bold: true,
      italic: false,
      strike: false,
      code: false,
      link: 'https://x',
      heading: 2,
      list: 'ordered',
      task: null,
      quote: false,
      codeBlock: false,
      inTable: false,
    };
    calls.formatChangeCb!(payload);
    expect(onFormatChange).not.toHaveBeenCalled();
    await vi.waitFor(() => {
      expect(onFormatChange).toHaveBeenCalledTimes(1);
    });
    expect(onFormatChange).toHaveBeenCalledWith(payload);
    viewer.destroy();
  });

  it('onFormatChange is not wired without editing (read-only init)', async () => {
    const onFormatChange = vi.fn();
    const { inst, calls } = makeInstance();
    const Rmark = createRmark(async () => mockModule(inst as WasmMarkdown), {
      editing: true,
    });
    await Rmark.init(document.getElementById('host')!, {
      fontSlices: null,
      onFormatChange: onFormatChange,
    });
    // The slot setter exists only in the full build; a read-only instance
    // (editable never passed) must not touch it.
    expect(calls.formatChangeCb).toBeNull();
    expect(onFormatChange).not.toHaveBeenCalled();
  });
});

describe('source() freshness', () => {
  beforeEach(() => {
    document.body.innerHTML = '<div id="host"></div>';
  });

  it('source() reflects kernel edits once the kernel fires onChange', async () => {
    const { viewer, calls, state } = await editableInstance();
    await viewer.loadSource('# hello');
    expect(viewer.source()).toBe('# hello');

    // A kernel edit (typing / executeTransform / undo — the mock plays
    // the kernel's part): the wasm text changes and onChange fires from
    // inside the export. source() must follow the wasm text, not stick
    // to the load-time cache.
    state.text = '# hello edited';
    state.revision = 2;
    calls.onChangeCb!(2);
    await vi.waitFor(() => {
      expect(viewer.source()).toBe('# hello edited');
    });
    // revision() was already live (reads the wasm handle directly).
    expect(viewer.revision()).toBe(2);
    viewer.destroy();
  });
});
