// The mode + structured-transform + format-state instance surface
// (Plan E task 7), mixed onto RmarkImpl's prototype by createRmark.
// These are pure passthroughs over the wasm handle, so they live outside
// core.ts (the factory file keeps to its line budget); hosts see the
// methods through the `Rmark` / `RmarkEditor` types.

import type { FormatState, Mode, RmarkOptions } from '../types';
import type { WasmMarkdown, WasmMarkdownEditing } from './wasmTypes';
import { modeCode } from './options';

/** What the mixed-in methods need from the instance. */
export interface EditorApiHost {
  /** The loop-kick proxy over the wasm handle (every call kicks). */
  mw: WasmMarkdown;
  /** The instance's (live) option record. */
  opts: Required<RmarkOptions>;
  /** The transparent input layer while editable (E-7); null read-only. */
  imeLayerEl: HTMLTextAreaElement | null;
}

/** The instance's editing face of the wasm handle (full build only). */
function emw(host: EditorApiHost): WasmMarkdownEditing {
  return host.mw as unknown as WasmMarkdownEditing;
}

/**
 * The shared transform dispatch: `args` (when present) becomes the JSON
 * object string the kernel's `parse_transform` expects; returns the
 * kernel's boolean (false = refused: not editable / no target).
 */
function transform(
  host: EditorApiHost,
  name: string,
  args?: Record<string, unknown>,
): boolean {
  return emw(host).executeTransform(
    name,
    args === undefined ? null : JSON.stringify(args),
  );
}

/**
 * The method bag Object.assign'ed onto the prototype. Plain methods:
 * `this` is the instance, exactly like class-body methods. The pure wasm
 * passthroughs + `setMode` serve read-only instances harmlessly (the
 * read-only surface keeps its own copies of nothing — the bag IS the
 * implementation); the transform/formatState half only works where the
 * wasm has the editing feature — hosts reach it through `RmarkEditor`,
 * and the /view build refuses editable init before any of it can run.
 * Methods that need core.ts's privates (applySource, the clipboard flow)
 * stay in the class body.
 */
export const editorApi = {
  setEditable(this: EditorApiHost, on: boolean): boolean {
    return emw(this).setEditable(on);
  },
  canUndo(this: EditorApiHost): boolean {
    return emw(this).canUndo();
  },
  canRedo(this: EditorApiHost): boolean {
    return emw(this).canRedo();
  },
  /** The caret (selection head), a source byte offset. */
  cursor(this: EditorApiHost): number {
    return emw(this).cursor();
  },
  setCursor(this: EditorApiHost, pos: number): void {
    emw(this).setCursor(pos);
  },
  select(this: EditorApiHost, anchor: number, head: number): void {
    emw(this).select(anchor, head);
  },
  isDirty(this: EditorApiHost): boolean {
    return emw(this).isDirty();
  },
  markSaved(this: EditorApiHost): void {
    emw(this).markSaved();
  },
  /** Whether an IME composition is live. */
  isComposing(this: EditorApiHost): boolean {
    return emw(this).isComposing();
  },
  /** Focus the transparent input layer. */
  focus(this: EditorApiHost): void {
    if (this.imeLayerEl !== null) {
      this.imeLayerEl.focus({ preventScroll: true });
    }
  },

  /** Switch the display mode (also updates the instance's mode option). */
  setMode(this: EditorApiHost, mode: Mode): void {
    this.mw.setMode(modeCode(mode));
    this.opts.mode = mode;
  },

  /** The formatting under the caret / across the selection. */
  formatState(this: EditorApiHost): FormatState {
    return emw(this).formatState() as FormatState;
  },

  bold(this: EditorApiHost): boolean {
    return transform(this, 'bold');
  },
  italic(this: EditorApiHost): boolean {
    return transform(this, 'italic');
  },
  strike(this: EditorApiHost): boolean {
    return transform(this, 'strike');
  },
  code(this: EditorApiHost): boolean {
    return transform(this, 'code');
  },
  link(this: EditorApiHost, url: string, title?: string): boolean {
    const args: Record<string, unknown> = { url };
    if (title !== undefined) {
      args.title = title;
    }
    return transform(this, 'link', args);
  },
  /** null clears the heading level. */
  heading(this: EditorApiHost, level: number | null): boolean {
    return level === null
      ? transform(this, 'heading')
      : transform(this, 'heading', { level });
  },
  bulletList(this: EditorApiHost): boolean {
    return transform(this, 'bulletList');
  },
  orderedList(this: EditorApiHost): boolean {
    return transform(this, 'orderedList');
  },
  taskList(this: EditorApiHost): boolean {
    return transform(this, 'taskList');
  },
  blockquote(this: EditorApiHost): boolean {
    return transform(this, 'blockquote');
  },
  codeBlock(this: EditorApiHost, lang?: string): boolean {
    return lang === undefined
      ? transform(this, 'codeBlock')
      : transform(this, 'codeBlock', { lang });
  },
  horizontalRule(this: EditorApiHost): boolean {
    return transform(this, 'horizontalRule');
  },
  image(this: EditorApiHost, url: string, alt?: string): boolean {
    const args: Record<string, unknown> = { url };
    if (alt !== undefined) {
      args.alt = alt;
    }
    return transform(this, 'image', args);
  },
  insertTable(this: EditorApiHost, rows: number, cols: number): boolean {
    return transform(this, 'insertTable', { rows, cols });
  },
  insertTableRow(this: EditorApiHost): boolean {
    return transform(this, 'insertTableRow');
  },
  insertTableColumn(this: EditorApiHost): boolean {
    return transform(this, 'insertTableColumn');
  },
  deleteTableRow(this: EditorApiHost): boolean {
    return transform(this, 'deleteTableRow');
  },
  deleteTableColumn(this: EditorApiHost): boolean {
    return transform(this, 'deleteTableColumn');
  },
  indent(this: EditorApiHost): boolean {
    return transform(this, 'indent');
  },
  outdent(this: EditorApiHost): boolean {
    return transform(this, 'outdent');
  },
};
