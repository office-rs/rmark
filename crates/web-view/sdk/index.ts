// @office-rs/rmark — full entry. Same API as the /view entry plus the
// editing surface (the /view build is the small-volume delivery for hosts
// that never edit — spec §5.14).
import { createRmark } from './src/core';
import type { RmarkEditor, RmarkOptions } from './types';
import type { WasmModule } from './src/wasmTypes';

export const Rmark = createRmark(
  async () => (await import('./wasm/rmark_web_view.js')) as unknown as WasmModule,
  { editing: true },
);
export type {
  Mode,
  FormatState,
  ThemeSpec,
  ThemeTokens,
  OutlineItem,
  LinkTarget,
  Rect,
  Hit,
  ImageState,
  RmarkOptions,
  FontSlicesOptions,
  FontSource,
  RmarkEditorApi,
  RmarkEditor,
} from './types';
/**
 * The viewer instance type — what `Rmark.init` resolves to (the value
 * export owns the `Rmark` name, so the instance type is nameable here).
 */
export type RmarkInstance = import('./types').Rmark;

/** The editable init (appendix E-7): identical options plus
 * `editable: true`; resolves to an `RmarkEditor`. */
export function initEditor(
  container: HTMLElement,
  opts?: Omit<RmarkOptions, 'editable'>,
): Promise<RmarkEditor> {
  return Rmark.init(container, { ...opts, editable: true });
}
