// PDF export flow tests (Plan G task 5): options marshalling, and the
// export call's image pre-fetch ordering (provideImage BEFORE wasm
// exportPdf, exactly one wasm call).
import { describe, expect, it, vi } from 'vitest';
import { marshalPdfOptions, runPdfExport, type ExportPdfHost } from '../src/exportFlow';
import type { WasmMarkdownExport } from '../src/wasmTypes';

function fakeWasm(overrides: Partial<WasmMarkdownExport> = {}) {
  const order: string[] = [];
  const wasm = {
    imageUrls: () => ['a.png', 'b.png'],
    provideImage: (url: string, bytes: Uint8Array) => {
      order.push(`provide:${url}`);
      void bytes;
      return true;
    },
    exportPdf: (json: string) => {
      order.push(`export:${json}`);
      return new Uint8Array([1, 2, 3, 4]);
    },
    ...overrides,
  } as unknown as WasmMarkdownExport;
  return { wasm, order };
}

function hostFor(wasm: WasmMarkdownExport, loader: ExportPdfHost['imageLoader']): ExportPdfHost {
  return { mw: wasm, cpu: false, imageLoader: loader, imageBase: 'https://x/site/', kick: () => {} };
}

describe('runPdfExport', () => {
  it('exportPdf fetches images first then calls wasm once', async () => {
    const { wasm, order } = fakeWasm();
    const loader = vi.fn(async () => new Uint8Array([9, 9]));
    const bytes = await runPdfExport(hostFor(wasm, loader), undefined);
    // Every url was fetched and delivered through provideImage.
    expect(loader).toHaveBeenCalledTimes(2);
    expect(order.slice(0, 2)).toEqual(['provide:a.png', 'provide:b.png']);
    // The export came last, exactly once, with the marshalled options.
    expect(order).toHaveLength(3);
    expect(order[2]).toBe('export:{}');
    expect(bytes).toEqual(new Uint8Array([1, 2, 3, 4]));
  });

  it('embedImages: false skips the fetch and calls wasm directly', async () => {
    const { wasm, order } = fakeWasm();
    const loader = vi.fn(async () => new Uint8Array([9]));
    const bytes = await runPdfExport(hostFor(wasm, loader), { embedImages: false });
    expect(loader).not.toHaveBeenCalled();
    expect(order).toEqual(['export:{}']);
    expect(bytes).toEqual(new Uint8Array([1, 2, 3, 4]));
  });

  it('cpu instances skip the prefetch (provideImage reports false there)', async () => {
    const { wasm } = fakeWasm();
    const loader = vi.fn(async () => new Uint8Array([9]));
    const h = hostFor(wasm, loader);
    h.cpu = true;
    await runPdfExport(h, undefined);
    expect(loader).not.toHaveBeenCalled();
  });
});

describe('marshalPdfOptions', () => {
  it('pdf options marshalling', () => {
    // Nothing set → the empty object; the wasm side applies its defaults.
    expect(marshalPdfOptions(undefined)).toBe('{}');
    expect(marshalPdfOptions({})).toBe('{}');
    // Named page size.
    expect(marshalPdfOptions({ pageSize: 'letter' })).toBe('{"pageSize":"letter"}');
    // Custom page size rides as the object.
    expect(marshalPdfOptions({ pageSize: { width: 500, height: 700 } })).toBe(
      '{"pageSize":{"width":500,"height":700}}',
    );
    // Partial margins keep only the given fields (the wasm side overlays
    // per-field over its defaults).
    expect(marshalPdfOptions({ margins: { left: 40 } })).toBe('{"margins":{"left":40}}');
    // Scalars.
    expect(marshalPdfOptions({ theme: 'dark', pageNumbers: false, title: 'My Doc' })).toBe(
      '{"theme":"dark","pageNumbers":false,"title":"My Doc"}',
    );
    // embedImages is SDK-side only — it never reaches the wasm surface.
    expect(marshalPdfOptions({ embedImages: false })).toBe('{}');
    // Undefined fields are omitted entirely, not nulled.
    expect(marshalPdfOptions({ title: undefined })).toBe('{}');
  });
});
