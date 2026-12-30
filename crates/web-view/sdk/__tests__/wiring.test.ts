// Wiring tests: the DOM handlers must reach the wasm surface THROUGH the
// kick proxy (a wheel after the loop settles must still produce a frame —
// review C1), and the CPU fallback must run on a FRESH canvas when the
// WebGPU factory rejects (review I1 — a canvas whose webgpu context was
// already established may be unusable for a 2d context).
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { createRmark } from '../src/core';
import type { WasmMarkdown, WasmModule } from '../src/wasmTypes';

// jsdom lacks the APIs the wiring touches: matchMedia, ResizeObserver,
// and the font-runtime's eager fetch Worker.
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

function makeInstance(cpu: boolean) {
  const calls = {
    mouseScroll: 0,
    renderFrame: 0,
    gpus: [] as HTMLCanvasElement[],
    cpus: [] as HTMLCanvasElement[],
  };
  const inst: WasmMarkdown = {
    render_frame: () => {
      calls.renderFrame += 1;
      return -1;
    },
    handle_resize: () => {},
    setScaleFactor: () => {},
    isCpuFallback: () => cpu,
    loadSource: () => {},
    revision: () => 1,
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
    source: () => '',
    codepoints: () => [],
    imageUrls: () => [],
    provideImage: () => false,
    setTheme: () => {},
    setMode: () => {},
    handlePointerDown: () => {},
    handlePointerUp: () => {},
    handlePointerMove: () => {},
    handleMouseScroll: () => {
      calls.mouseScroll += 1;
    },
    handleKeyDown: () => {},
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
  };
  return { inst, calls };
}

function mockModule(
  gpu: (canvas: HTMLCanvasElement) => Promise<WasmMarkdown>,
  cpu: (canvas: HTMLCanvasElement) => Promise<WasmMarkdown>,
): WasmModule {
  return {
    default: async () => undefined,
    create_wasm_markdown: gpu,
    create_wasm_markdown_cpu: cpu,
  };
}

describe('SDK wiring', () => {
  beforeEach(() => {
    document.body.innerHTML = '<div id="host"></div>';
  });

  it('a wheel event after the loop settles still produces a frame (C1)', async () => {
    const { inst, calls } = makeInstance(true);
    const Rmark = createRmark(
      async () =>
        mockModule(
          async () => {
            throw new Error('no webgpu');
          },
          async (canvas) => {
            calls.cpus.push(canvas);
            return inst;
          },
        ),
    );
    const viewer = await Rmark.init(document.getElementById('host')!, {
      progressive: 'off',
    });
    const canvas = document.querySelector('canvas')!;
    expect(canvas).toBeTruthy();
    // Let the init kick's frame actually RUN and the loop settle at -1.
    await vi.waitFor(() => {
      expect(calls.renderFrame).toBeGreaterThanOrEqual(1);
    });
    const framesBefore = calls.renderFrame;
    // jsdom's rAF is timer-based; a wheel THROUGH the wiring must kick the
    // loop and produce a NEW render_frame call.
    canvas.dispatchEvent(
      new WheelEvent('wheel', { deltaY: 120, cancelable: true, bubbles: true }),
    );
    await vi.waitFor(() => {
      expect(calls.renderFrame).toBeGreaterThan(framesBefore);
    });
    expect(calls.mouseScroll).toBeGreaterThanOrEqual(1);
    viewer.destroy();
  });

  it('a WebGPU factory rejection falls back on a FRESH canvas (I1)', async () => {
    const { inst, calls } = makeInstance(true);
    const gpuCanvases: HTMLCanvasElement[] = [];
    const Rmark = createRmark(
      async () =>
        mockModule(
          async (canvas) => {
            gpuCanvases.push(canvas);
            throw new Error('device lost');
          },
          async (canvas) => {
            calls.cpus.push(canvas);
            return inst;
          },
        ),
    );
    const viewer = await Rmark.init(document.getElementById('host')!);
    expect(viewer.isCpuFallback()).toBe(true);
    // The failed attempt's canvas must be gone; the CPU factory must have
    // received a DIFFERENT element.
    expect(gpuCanvases).toHaveLength(1);
    expect(calls.cpus).toHaveLength(1);
    expect(calls.cpus[0]).not.toBe(gpuCanvases[0]);
    expect(document.querySelectorAll('canvas')).toHaveLength(1);
    viewer.destroy();
  });
});
