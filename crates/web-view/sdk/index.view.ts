// @office-rs/rmark/view — the /view entry (spec §5.14): identical API,
// backed by the wasm-pack build made with --no-default-features
// (sdk/wasm-view/). Phase 1: both builds carry the same code — the
// editor methods appear on RmarkEditor in phase 2.
import { createRmark } from './src/core';
import type { WasmModule } from './src/wasmTypes';

export const Rmark = createRmark(
  async () => (await import('./wasm-view/rmark_web_view.js')) as unknown as WasmModule,
);
export type {
  Mode,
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
