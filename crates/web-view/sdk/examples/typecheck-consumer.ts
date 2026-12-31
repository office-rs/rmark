// Consumer-side type check for ALL entry points (not compiled into the
// package). Run: npx tsc --noEmit -p examples/tsconfig.json
import {
  Rmark,
  type RmarkInstance,
  type RmarkOptions,
} from '@office-rs/rmark';
import type { RmarkInstance as RmarkViewInstance } from '@office-rs/rmark/view';
import {
  decodeMarkdown,
  dominantEol,
  encodeMarkdown,
  pickMarkdownFile,
  pickSaveTarget,
  writeMarkdown,
  type MarkdownFile,
} from '@office-rs/rmark/file';

declare const el: HTMLElement;

export async function fullEntry(): Promise<RmarkInstance> {
  const viewer = await Rmark.init(el, {
    mode: 'source',
    theme: 'dark',
    progressive: 'idle',
    fontSlices: { manifests: [], includeDefaultNoto: false, preloadCommon: true },
    onChange: (revision) => {
      void revision;
    },
    onOutlineChange: (items) => items[0]?.id,
    onSelectionChange: (sel) => sel?.[0],
    onLinkClick: (t) => {
      if (t.kind === 'url') {
        void t.url;
      }
    },
    onImageStateChange: (url, state, error) => {
      void url;
      void state;
      void error;
    },
    onLayoutComplete: () => {},
    onScrollChange: (y) => {
      void y;
    },
  } satisfies RmarkOptions);
  await viewer.loadSource('# hi');
  const hit = viewer.hitTest(1, 2);
  if (hit) {
    void hit.offset;
    void (hit.link?.kind === 'url');
  }
  const rect = viewer.rectOf(0);
  void rect?.width;
  viewer.setSelection(0, 5);
  await viewer.copy();
  viewer.setTheme('dark');
  viewer.setMode('rendered');
  await viewer.registerFont(new Uint8Array(8));
  viewer.destroy();
  return viewer;
}

export async function viewEntry(): Promise<RmarkViewInstance> {
  const { Rmark } = await import('@office-rs/rmark/view');
  const viewer = await Rmark.init(el);
  await viewer.loadSource('hello');
  viewer.scrollToAnchor('intro');
  return viewer;
}

// The wasm-free file entry: pick → decode → (host edits) → save or
// download, roundtripping the file's BOM and dominant line ending.
export async function fileEntry(): Promise<void> {
  const picked = await pickMarkdownFile();
  if (picked !== null) {
    const file: MarkdownFile = { text: picked.text, bom: picked.bom, eol: picked.eol };
    void dominantEol(file.text);
    const target = await pickSaveTarget(picked.name);
    const result = await writeMarkdown(target, picked.name, file.text, file.bom);
    if (result === 'written') {
      void picked.handle;
    }
  }
  const bytes: Uint8Array = encodeMarkdown('# hi\n', false);
  void decodeMarkdown(bytes);
}
