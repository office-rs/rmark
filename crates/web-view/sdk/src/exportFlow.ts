// PDF export flow (Plan G task 5): the host-facing exportPdf call —
// marshal the options to the wasm's exact JSON vocabulary, prefetch the
// document's images through the SAME ensureImages path the interactive
// view uses (the export engine's image map is whatever was
// provideImage'd), then call the wasm's exportPdf exactly once and
// return its bytes.

import type { PdfOptions } from '../types';
import { ensureImages } from './imageFlow';
import type { WasmMarkdown, WasmMarkdownExport } from './wasmTypes';

/** What the export needs from the instance (core.ts provides it). */
export interface ExportPdfHost {
  /** The loop-kick proxy over the wasm handle (every call kicks). */
  mw: WasmMarkdown;
  /** CPU instances cannot hold image brushes (C-3): prefetch is skipped
   * (provideImage would report false for every delivery). */
  cpu: boolean;
  /** The instance's image loader (the same channel the view uses). */
  imageLoader: (url: string) => Promise<Uint8Array | null>;
  /** Base for relative image urls (the instance's imageBase option). */
  imageBase: string;
  /** Kick the render loop (newly delivered images re-lay the view). */
  kick: () => void;
}

/**
 * PdfOptions → the exact JSON object string the wasm's
 * `parse_pdf_options` pins. Undefined fields are omitted entirely (never
 * nulled) so the wasm side applies its defaults; `embedImages` is
 * SDK-side only and never marshals.
 */
export function marshalPdfOptions(opts?: PdfOptions): string {
  const out: Record<string, unknown> = {};
  if (opts?.pageSize !== undefined) {
    out.pageSize =
      typeof opts.pageSize === 'string'
        ? opts.pageSize
        : { width: opts.pageSize.width, height: opts.pageSize.height };
  }
  const m = opts?.margins;
  if (m !== undefined) {
    const margins: Record<string, number> = {};
    if (m.top !== undefined) {
      margins.top = m.top;
    }
    if (m.right !== undefined) {
      margins.right = m.right;
    }
    if (m.bottom !== undefined) {
      margins.bottom = m.bottom;
    }
    if (m.left !== undefined) {
      margins.left = m.left;
    }
    if (Object.keys(margins).length > 0) {
      out.margins = margins;
    }
  }
  if (opts?.theme !== undefined) {
    out.theme = opts.theme;
  }
  if (opts?.pageNumbers !== undefined) {
    out.pageNumbers = opts.pageNumbers;
  }
  if (opts?.title !== undefined) {
    out.title = opts.title;
  }
  return JSON.stringify(out);
}

/**
 * The export call: image pre-fetch (unless declined with
 * `embedImages: false`, or on a CPU instance) through the same
 * ensureImages path as the interactive view, then exactly ONE
 * synchronous wasm `exportPdf`. Resolves with the PDF bytes; the wasm's
 * Err (broken options, no fonts registered) throws. Per-image state
 * reports stay off this surface — the export path is silent (the
 * interactive view already reports its own image states).
 */
export async function runPdfExport(host: ExportPdfHost, opts?: PdfOptions): Promise<Uint8Array> {
  const json = marshalPdfOptions(opts);
  if (opts?.embedImages !== false && !host.cpu) {
    await ensureImages({
      wasm: host.mw,
      urls: host.mw.imageUrls(),
      loader: host.imageLoader,
      base: host.imageBase,
      onState: () => {},
      kick: host.kick,
    });
  }
  const emw = host.mw as unknown as WasmMarkdownExport;
  return emw.exportPdf(json);
}
