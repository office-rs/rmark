// @office-rs/rmark — full entry. Same API as the /view entry plus the
// editing and PDF-export surfaces (the /view build is the small-volume
// delivery for hosts that never edit or export — spec §5.14).
import { createRmark } from './src/core';
import type { RmarkEditor, RmarkExporter, RmarkOptions } from './types';
import type { WasmModule } from './src/wasmTypes';

const full = createRmark(
  async () => (await import('./wasm/rmark_web_view.js')) as unknown as WasmModule,
  { editing: true },
);

/** The full-entry factory: init resolves to `RmarkExporter` (the PDF
 * export surface rides every full-build instance); `editable: true`
 * resolves to an `RmarkEditor`. The cast narrows createRmark's shared
 * face to THIS entry's — exactly what the /view entry does in reverse. */
export const Rmark = full as unknown as (new (...args: never[]) => RmarkExporter) & {
  init(container: HTMLElement, opts: RmarkOptions & { editable: true }): Promise<RmarkEditor>;
  init(container: HTMLElement, opts?: RmarkOptions): Promise<RmarkExporter>;
};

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
  PdfOptions,
  RmarkEditorApi,
  RmarkEditor,
  RmarkExportApi,
  RmarkExporter,
} from './types';
/**
 * The viewer instance type — what `Rmark.init` resolves to (the value
 * export owns the `Rmark` name, so the instance type is nameable here).
 */
export type RmarkInstance = import('./types').RmarkExporter;

/** The editable init (appendix E-7): identical options plus
 * `editable: true`; resolves to an `RmarkEditor`. */
export function initEditor(
  container: HTMLElement,
  opts?: Omit<RmarkOptions, 'editable'>,
): Promise<RmarkEditor> {
  return Rmark.init(container, { ...opts, editable: true });
}
