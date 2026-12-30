import { describe, expect, it, vi } from 'vitest';
import { ensureFonts } from '../src/fontFlow';
import type { WasmMarkdown } from '../src/wasmTypes';

interface Slice {
  family: string;
  id: string;
  bytes: Uint8Array;
}

/** Minimal FontRuntime stand-in with the surface ensureFonts consumes. */
function fakeRuntime(slices: Slice[], failId?: string) {
  const manifest = {
    version: 1 as const,
    generated: '',
    families: {
      notosans: { displayName: 'Noto Sans' },
      notosanscjksc: { displayName: 'Noto Sans CJK SC' },
    },
  };
  let readyCalls = 0;
  return {
    readyCalls: () => readyCalls,
    ready: async () => {
      readyCalls += 1;
      return manifest;
    },
    selectInitial: (_cps: number[], _families: string[]) => ({ families: [] }),
    // Hand-rolled async iterator (not `async function*`): a failed slice
    // throws from next() and the iterator KEEPS GOING — pinning the
    // ensureFonts contract (report + continue) exactly. A plain async
    // generator completes forever on its first throw, which no real
    // FontRuntime does (its ensure never throws per-slice).
    ensure: (_plan: unknown) => ({
      [Symbol.asyncIterator]() {
        let i = 0;
        return {
          next: async (): Promise<IteratorResult<Slice>> => {
            if (i >= slices.length) {
              return { done: true, value: undefined };
            }
            const s = slices[i]!;
            i += 1;
            if (s.id === failId) {
              throw new Error(`slice ${s.id} fetch failed`);
            }
            return { done: false, value: s };
          },
        };
      },
    }),
  };
}

function fakeWasm() {
  const registered: Array<{
    bytes: Uint8Array;
    family: string;
    id: string;
    display?: string;
  }> = [];
  const wasm = {
    registerFontSlice: (
      bytes: Uint8Array,
      family: string,
      id: string,
      display?: string,
    ) => {
      registered.push({ bytes, family, id, display });
      return true;
    },
  } as unknown as WasmMarkdown;
  return { wasm, registered };
}

describe('ensureFonts', () => {
  it('registers each slice with family key and first-of-family display name; kicks per slice', async () => {
    const slices: Slice[] = [
      { family: 'notosans', id: 's1', bytes: new Uint8Array([1]) },
      { family: 'notosans', id: 's2', bytes: new Uint8Array([2]) },
      { family: 'notosanscjksc', id: 'c1', bytes: new Uint8Array([3]) },
    ];
    const runtime = fakeRuntime(slices);
    const { wasm, registered } = fakeWasm();
    const kick = vi.fn();
    const result = await ensureFonts({
      runtime: runtime as never,
      wasm,
      codepoints: [97],
      families: ['Noto Sans'],
      kick,
    });
    expect(result.registered).toBe(3);
    expect(kick).toHaveBeenCalledTimes(3);
    expect(registered.map((r) => [r.family, r.id])).toEqual([
      ['notosans', 's1'],
      ['notosans', 's2'],
      ['notosanscjksc', 'c1'],
    ]);
    expect(registered[0].display).toBe('Noto Sans');
    expect(registered[1].display).toBeUndefined();
    expect(registered[2].display).toBe('Noto Sans CJK SC');
  });

  it('a failing slice reports through onError and continues', async () => {
    const slices: Slice[] = [
      { family: 'notosans', id: 's1', bytes: new Uint8Array([1]) },
      { family: 'notosans', id: 'bad', bytes: new Uint8Array([2]) },
      { family: 'notosans', id: 's3', bytes: new Uint8Array([3]) },
    ];
    const runtime = fakeRuntime(slices, 'bad');
    const { wasm, registered } = fakeWasm();
    const onError = vi.fn();
    const kick = vi.fn();
    const result = await ensureFonts({
      runtime: runtime as never,
      wasm,
      codepoints: [],
      families: [],
      onError,
      kick,
    });
    expect(onError).toHaveBeenCalledTimes(1);
    expect(registered.map((r) => r.id)).toEqual(['s1', 's3']);
    expect(result.registered).toBe(2);
  });
});
