// Initial-load resolution and file-drop filtering (pure; vitest-covered).

import { decodeMarkdown } from '@office-rs/rmark/file';

export type LoadRequest =
  | { kind: 'url'; url: string }
  | { kind: 'text'; name: string; text: string }
  | { kind: 'sample' };

/** What a load produced: the document name, its text, and whether the
 * source bytes began with a UTF-8 BOM (re-encoded on write — Plan F). */
export interface LoadedText {
  name: string;
  text: string;
  bom: boolean;
}

/** `?url=` wins (a pasted absolute .md url); everything else → the sample. */
export function resolveInitialLoad(search: string): LoadRequest {
  const url = new URLSearchParams(search).get('url');
  if (url) {
    return { kind: 'url', url };
  }
  return { kind: 'sample' };
}

/** Fetch one request to `{name, text, bom}`; a non-ok response names the
 * status. Fetched bytes go through `decodeMarkdown` so the BOM is
 * stripped byte-level and remembered for the write-back; the inline
 * `text` kind is already decoded (bom: false by definition). */
export async function loadRequestToText(
  req: LoadRequest,
  fetchImpl: typeof fetch = fetch,
): Promise<LoadedText> {
  if (req.kind === 'text') {
    return { name: req.name, text: req.text, bom: false };
  }
  const url = req.kind === 'url' ? req.url : `${import.meta.env.BASE_URL}sample.md`;
  const res = await fetchImpl(url);
  if (!res.ok) {
    throw new Error(`failed to load ${url}: HTTP ${res.status}`);
  }
  const bytes = new Uint8Array(await res.arrayBuffer());
  const { text, bom } = decodeMarkdown(bytes);
  return { name: req.kind === 'url' ? url.split('/').pop() || url : 'sample.md', text, bom };
}

/** The first dropped .md/.markdown file, or null. */
export function droppedMarkdown(files: File[]): File | null {
  for (const file of files) {
    const name = file.name.toLowerCase();
    if (name.endsWith('.md') || name.endsWith('.markdown')) {
      return file;
    }
  }
  return null;
}

/** A dropped File → bytes → `decodeMarkdown`: the BOM recorded for the
 * write-back, the text BOM-stripped (Plan F task 7 drop path). */
export async function readDroppedMarkdown(file: File): Promise<LoadedText> {
  const bytes = new Uint8Array(await file.arrayBuffer());
  const { text, bom } = decodeMarkdown(bytes);
  return { name: file.name, text, bom };
}
