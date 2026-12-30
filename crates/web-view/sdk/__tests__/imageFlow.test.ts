import { describe, expect, it, vi } from 'vitest';
import { ensureImages } from '../src/imageFlow';
import type { WasmMarkdown } from '../src/wasmTypes';

function fakeWasm(provided: string[]) {
  const calls: Array<{ url: string; bytes: Uint8Array | null }> = [];
  const wasm = {
    provideImage: (url: string, bytes: Uint8Array) => {
      calls.push({ url, bytes });
      return true;
    },
  } as unknown as WasmMarkdown;
  void provided;
  return { wasm, calls };
}

describe('ensureImages', () => {
  it('resolves relative urls against base, reports pending → ready/failed, kicks on success', async () => {
    const { wasm, calls } = fakeWasm([]);
    const states: Array<[string, string, string?]> = [];
    const kick = vi.fn();
    const loader = vi.fn(async (url: string) => {
      if (url.endsWith('b.png')) {
        return new Uint8Array([1, 2, 3]);
      }
      return null;
    });
    await ensureImages({
      wasm,
      urls: ['img/a.png', 'b.png'],
      loader,
      base: 'https://x/site/',
      onState: (url, s, err) => states.push(err === undefined ? [url, s] : [url, s, err]),
      kick,
    });
    // Loader saw absolute urls.
    expect(loader).toHaveBeenNthCalledWith(1, 'https://x/site/img/a.png');
    expect(loader).toHaveBeenNthCalledWith(2, 'https://x/site/b.png');
    // State sequence per url.
    expect(states).toEqual([
      ['img/a.png', 'pending'],
      ['img/a.png', 'failed', expect.any(String)],
      ['b.png', 'pending'],
      ['b.png', 'ready'],
    ]);
    // Only the success delivered bytes, and kicked.
    expect(calls.map((c) => c.url)).toEqual(['b.png']);
    expect(calls[0]!.bytes).toEqual(new Uint8Array([1, 2, 3]));
    expect(kick).toHaveBeenCalledTimes(1);
  });
});
