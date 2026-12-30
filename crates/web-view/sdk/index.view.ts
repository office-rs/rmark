// @office-rs/rmark/view — the /view entry (spec §5.14): identical
// read-only API, backed by the wasm-pack build made with
// --no-default-features (sdk/wasm-view/). Editing is absent here: the
// factory's editable overload is stripped from the type AND init refuses
// `editable: true` at runtime ("use the full entry").
import { createRmark } from './src/core';
import type { RmarkOptions } from './types';
import type { Rmark as RmarkInstanceType } from './types';
import type { WasmModule } from './src/wasmTypes';

const RmarkView = createRmark(
  async () => (await import('./wasm-view/rmark_web_view.js')) as unknown as WasmModule,
);

/** The /view factory: the read-only init only (no editable overload). */
export const Rmark = RmarkView as unknown as (new (...args: never[]) => RmarkInstanceType) & {
  init(container: HTMLElement, opts?: RmarkOptions): Promise<RmarkInstanceType>;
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
} from './types';
/**
 * The viewer instance type — what `Rmark.init` resolves to (the value
 * export owns the `Rmark` name, so the instance type is nameable here).
 */
export type RmarkInstance = import('./types').Rmark;
