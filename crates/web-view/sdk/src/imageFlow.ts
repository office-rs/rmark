// Image flow (spec §5.8): every image url the kernel reports is fetched
// through the host loader, decoded bytes handed to the kernel via
// `provideImage`, and the loop kicked so the block re-lays. States report
// through `onImageStateChange` (pending → ready | failed).

import type { ImageState } from '../types';
import type { WasmMarkdown } from './wasmTypes';

/** Resolve `url` against `base` (kernel urls may be relative). */
export function resolveImageUrl(base: string, url: string): string {
  try {
    return new URL(url, base).href;
  } catch {
    return url;
  }
}

/**
 * Fetch + deliver every url, in order. CPU instances reject the bytes
 * (`provideImage` returns false — vello_cpu cannot draw image brushes,
 * appendix C-3): reported as failed with the CPU message. Never throws.
 */
export async function ensureImages(d: {
  wasm: WasmMarkdown;
  urls: string[];
  loader: (url: string) => Promise<Uint8Array | null>;
  base: string;
  onState: (url: string, s: ImageState, err?: string) => void;
  kick: () => void;
}): Promise<void> {
  for (const raw of d.urls) {
    const url = resolveImageUrl(d.base, raw);
    d.onState(raw, 'pending');
    let bytes: Uint8Array | null = null;
    let error: string | undefined;
    try {
      bytes = await d.loader(url);
      if (bytes === null) {
        error = 'loader returned no bytes';
      }
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    }
    if (bytes === null) {
      d.onState(raw, 'failed', error);
      continue;
    }
    const delivered = d.wasm.provideImage(raw, bytes);
    if (delivered) {
      d.onState(raw, 'ready');
      d.kick();
    } else {
      // CPU fallback: the kernel cannot hold image brushes.
      d.onState(raw, 'failed', 'images are not available on the CPU fallback');
    }
  }
}
