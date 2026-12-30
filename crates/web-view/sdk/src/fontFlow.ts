// Slice-mode font flow (appendix C-1): initial slices planned from the
// document's codepoints, registered as they arrive, loop kicked per
// slice so late slices re-lay the document without a white flash.
// Pure orchestration over injected seams — no DOM, no fetch.

import type { FontRuntime } from '@office-rs/font-runtime';
import type { WasmMarkdown } from './wasmTypes';

/** Payload surfaced through RmarkOptions.onFontError. */
export interface FontFlowError {
  family: string;
  sliceId?: string;
  message: string;
}

/** One merged manifest's family entry (the display-name source). */
interface ManifestLike {
  families: Record<string, { displayName?: string }>;
}

/** Any thrown value → the onFontError payload. */
export function toFontFlowError(e: unknown): FontFlowError {
  if (e != null && typeof e === 'object' && 'family' in e && 'message' in e) {
    const fe = e as { family: unknown; sliceId?: unknown; message: unknown };
    return {
      family: typeof fe.family === 'string' ? fe.family : '',
      sliceId: typeof fe.sliceId === 'string' ? fe.sliceId : undefined,
      message: typeof fe.message === 'string' ? fe.message : String(e),
    };
  }
  return { family: '', message: e instanceof Error ? e.message : String(e) };
}

/**
 * Load the initial slice set for one document:
 * `ready()` → merged manifest (its family entries carry the display
 * names) → `selectInitial(codepoints, families)` → `ensure(plan)` →
 * `registerFontSlice(bytes, family, id, displayName?)` per slice.
 *
 * Display anchoring: the FIRST slice registered per family carries the
 * manifest display name; later slices of the same family register
 * display-name-less. Every registration kicks the loop (the kernel bumps
 * font epoch and re-lays).
 *
 * Never throws: manifest failures and per-slice failures surface through
 * `onError` and the remaining slices continue.
 */
export async function ensureFonts(d: {
  runtime: FontRuntime;
  wasm: WasmMarkdown;
  codepoints: number[];
  families: string[];
  onError?: (e: FontFlowError) => void;
  kick: () => void;
}): Promise<{ registered: number }> {
  const displayByFamily = new Map<string, string | undefined>();
  const anchored = new Set<string>();
  let registered = 0;
  try {
    const manifest = (await d.runtime.ready()) as ManifestLike;
    for (const [key, family] of Object.entries(manifest.families ?? {})) {
      displayByFamily.set(key, family?.displayName);
    }
    const plan = d.runtime.selectInitial(d.codepoints, d.families);
    // Manual iteration (not for-await): a slice whose fetch throws must
    // surface through onError and let the REMAINING slices register —
    // for-await would abandon the generator on the first throw.
    const iter = d.runtime.ensure(plan)[Symbol.asyncIterator]();
    for (;;) {
      let step: IteratorResult<Awaited<ReturnType<typeof iter.next>>['value'], unknown>;
      try {
        step = await iter.next();
      } catch (e) {
        d.onError?.(toFontFlowError(e));
        continue;
      }
      if (step.done) {
        break;
      }
      const slice = step.value;
      const firstOfFamily = !anchored.has(slice.family);
      anchored.add(slice.family);
      const ok = d.wasm.registerFontSlice(
        slice.bytes,
        slice.family,
        slice.id,
        firstOfFamily ? displayByFamily.get(slice.family) : undefined,
      );
      if (!ok) {
        d.onError?.({
          family: slice.family,
          sliceId: slice.id,
          message: 'slice bytes failed to register',
        });
      }
      d.kick();
      registered += 1;
    }
  } catch (e) {
    d.onError?.(toFontFlowError(e));
  }
  return { registered };
}
