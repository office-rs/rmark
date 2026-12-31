// @office-rs/rmark/file — the standalone markdown-file entry (Plan F
// task 6). Pure and wasm-free: byte-exact decode/encode of markdown
// files (UTF-8, optional BOM), the dominant line-ending probe, and the
// open/save pickers with their plain-DOM fallbacks. Hosts import it via
// the `./file` subpath; it never touches the SDK core (no editor, no
// wasm), so it bundles on its own.

/** A decoded markdown file: the text plus what a write-back needs. */
export interface MarkdownFile {
  /** The file's text with the BOM (if any) stripped. */
  text: string;
  /** The file began with a UTF-8 BOM (U+FEFF) — re-encode with it. */
  bom: boolean;
  /** The dominant line ending (strict majority; ties are 'lf'). */
  eol: 'lf' | 'crlf';
}

/** What `pickMarkdownFile` resolves to — a `MarkdownFile` plus where it
 * came from. `handle` is null on the `<input type=file>` fallback (no
 * File System Access API): writes then degrade to a download. */
export type PickedMarkdownFile = MarkdownFile & {
  handle: FileSystemFileHandle | null;
  name: string;
};

/** The UTF-8 BOM, byte-level (checked before decoding, so decode →
 * encode roundtrips the original bytes exactly). */
const UTF8_BOM = new Uint8Array([0xef, 0xbb, 0xbf]);

/** The accept list both pickers advertise. */
const MARKDOWN_TYPES = [
  {
    description: 'Markdown',
    accept: { 'text/markdown': ['.md', '.markdown'] },
  },
];

/**
 * The dominant line ending of `text`: CRLF wins only by STRICT majority
 * over lone LF (a `\n` not preceded by `\r`); a tie — and the empty
 * text — is 'lf', so a write-back only converts endings when CRLF
 * clearly dominates. Bare `\r` (classic Mac) counts for neither side.
 */
export function dominantEol(text: string): 'lf' | 'crlf' {
  let crlf = 0;
  let lf = 0;
  for (let i = 0; i < text.length; i += 1) {
    if (text.charCodeAt(i) !== 0x0a /* \n */) {
      continue;
    }
    if (i > 0 && text.charCodeAt(i - 1) === 0x0d /* \r */) {
      crlf += 1;
    } else {
      lf += 1;
    }
  }
  return crlf > lf ? 'crlf' : 'lf';
}

/**
 * Decode markdown bytes: strip the BOM at the BYTE level (remembering
 * it in `bom`), UTF-8-decode the body, and probe the dominant line
 * ending. Decode → encode reproduces the original bytes exactly, BOM or
 * not.
 */
export function decodeMarkdown(bytes: Uint8Array): MarkdownFile {
  const bom =
    bytes.length >= UTF8_BOM.length &&
    bytes[0] === UTF8_BOM[0] &&
    bytes[1] === UTF8_BOM[1] &&
    bytes[2] === UTF8_BOM[2];
  const body = bom ? bytes.subarray(UTF8_BOM.length) : bytes;
  const text = new TextDecoder().decode(body);
  return { text, bom, eol: dominantEol(text) };
}

/**
 * Encode markdown text back to bytes: UTF-8 always, the BOM prepended
 * when `bom` is set. `text` passes through verbatim — line endings are
 * NOT normalized (the caller owns the eol policy).
 */
export function encodeMarkdown(text: string, bom: boolean): Uint8Array {
  const body = new TextEncoder().encode(text);
  if (!bom) {
    return body;
  }
  const out = new Uint8Array(UTF8_BOM.length + body.length);
  out.set(UTF8_BOM, 0);
  out.set(body, UTF8_BOM.length);
  return out;
}

// The File System Access pickers (`showOpenFilePicker` /
// `showSaveFilePicker`) are not in the stable DOM lib yet (TS 5.6):
// minimal ambient declarations — no lib bump, no @types package.
// `FileSystemFileHandle` / `createWritable` / `FileSystemWritableFileStream`
// ARE in the lib and are used as-is.
interface OpenFilePickerOptions {
  multiple?: boolean;
  types?: Array<{ description?: string; accept: Record<string, string[]> }>;
}

interface SaveFilePickerOptions {
  suggestedName?: string;
  types?: Array<{ description?: string; accept: Record<string, string[]> }>;
}

declare global {
  interface Window {
    showOpenFilePicker?(options?: OpenFilePickerOptions): Promise<FileSystemFileHandle[]>;
    showSaveFilePicker?(options?: SaveFilePickerOptions): Promise<FileSystemFileHandle>;
  }
}

/**
 * Open a markdown file: `showOpenFilePicker` when the browser has it
 * (the handle enables in-place `writeMarkdown`), else a hidden
 * `<input type=file>` (handle null). Resolves null on cancel.
 */
export async function pickMarkdownFile(): Promise<PickedMarkdownFile | null> {
  if (typeof window.showOpenFilePicker === 'function') {
    try {
      const [handle] = await window.showOpenFilePicker({
        multiple: false,
        types: MARKDOWN_TYPES,
      });
      const file = await handle.getFile();
      const bytes = new Uint8Array(await file.arrayBuffer());
      return { handle, name: handle.name, ...decodeMarkdown(bytes) };
    } catch {
      return null; // AbortError — the user closed the picker
    }
  }
  return pickViaInput();
}

/**
 * The `<input type=file>` fallback. Browsers with the input's `cancel`
 * event resolve null from it directly; older ones (no cancel event) are
 * covered by the focus-and-check: when the window regains focus after
 * the dialog and nothing was chosen, the pick gives up.
 */
function pickViaInput(): Promise<PickedMarkdownFile | null> {
  return new Promise((resolve) => {
    const input = document.createElement('input');
    input.type = 'file';
    input.accept = '.md,.markdown,text/markdown,text/plain';
    input.style.display = 'none';
    let settled = false;
    const done = (value: PickedMarkdownFile | null): void => {
      if (settled) {
        return;
      }
      settled = true;
      input.remove();
      resolve(value);
    };
    input.addEventListener('change', () => {
      const file = input.files?.[0];
      if (!file) {
        done(null);
        return;
      }
      void file
        .arrayBuffer()
        .then((buf) =>
          done({ handle: null, name: file.name, ...decodeMarkdown(new Uint8Array(buf)) }),
        )
        .catch(() => done(null));
    });
    input.addEventListener('cancel', () => done(null));
    window.addEventListener(
      'focus',
      () => {
        window.setTimeout(() => {
          if (!settled && (input.files?.length ?? 0) === 0) {
            done(null);
          }
        }, 500);
      },
      { once: true },
    );
    document.body.appendChild(input);
    input.click();
  });
}

/**
 * The save target: `showSaveFilePicker` when the browser has it, else
 * null (the host then falls back to `writeMarkdown(null, …)` — a Blob
 * download). Cancel resolves null too.
 */
export async function pickSaveTarget(name: string): Promise<FileSystemFileHandle | null> {
  if (typeof window.showSaveFilePicker !== 'function') {
    return null;
  }
  try {
    return await window.showSaveFilePicker({
      suggestedName: name,
      types: MARKDOWN_TYPES,
    });
  } catch {
    return null;
  }
}

/**
 * Write `text` (BOM per `bom`) to `target`: with a handle — in place via
 * `createWritable`; with null — a Blob download named `name`. Returns
 * which path ran.
 */
export async function writeMarkdown(
  target: FileSystemFileHandle | null,
  name: string,
  text: string,
  bom: boolean,
): Promise<'written' | 'downloaded'> {
  const bytes = encodeMarkdown(text, bom);
  if (target !== null) {
    const writable = await target.createWritable();
    await writable.write(bytes);
    await writable.close();
    return 'written';
  }
  const url = URL.createObjectURL(new Blob([bytes], { type: 'text/markdown' }));
  const anchor = document.createElement('a');
  anchor.href = url;
  anchor.download = name;
  anchor.click();
  URL.revokeObjectURL(url);
  return 'downloaded';
}
