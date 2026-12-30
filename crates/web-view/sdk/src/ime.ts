// IME input surface — transparent textarea layer (ported from rword's
// sdk/ime.ts, appendix E-7).
//
// A real DOM textarea (invisible, pointer-transparent, positioned at the
// caret) owns keyboard focus and receives IME input; the canvas only
// renders:
//
// - Normal engines compose INTO the layer: compositionstart/update/end
//   mirror into the kernel's preedit/commit. `compositionupdate.data` is
//   the full composition string (no fragment ambiguity, no UTF-16 index
//   conversion — DOM composition events carry no selection offsets).
// - Degraded hosts (Sogou's process-name host list: WebView2/CEF apps)
//   never fire composition events — the final text arrives as ONE atomic
//   `beforeinput(insertText)` whose `data` is exactly the committed text.
//   Detected by positive signals only: non-composing bracket + the
//   engine's own inputType + CJK text.
//
// Layer invariants (rword's, kept):
// - pointer-events:none — the canvas keeps every pointer/wheel/touch event.
// - Non-IME inserts are ALWAYS preventDefault-ed: the layer never
//   accumulates content (regular keys flow through the SDK keydown
//   handler, clipboard through its own port).
// - Composition-time inserts are LEFT ALONE; the invisible text is
//   cleared on commit/cancel.

import type { Rect } from '../types';
import type { WasmMarkdownEditing } from './wasmTypes';

/**
 * Create the transparent input layer element. The caller owns its DOM
 * placement (appended inside the editor container).
 *
 * `position: fixed`: reposition() uses viewport coordinates, correct
 * regardless of the container's positioning context.
 */
export function createImeLayer(doc: Document): HTMLTextAreaElement {
  const layer = doc.createElement('textarea');
  layer.className = 'rmark-ime-layer';
  layer.setAttribute('aria-label', 'Document editing input surface');
  layer.setAttribute('autocomplete', 'off');
  layer.setAttribute('autocorrect', 'off');
  layer.setAttribute('autocapitalize', 'off');
  layer.spellcheck = false;
  layer.tabIndex = -1; // programmatic focus only — outside the tab order
  Object.assign(layer.style, {
    position: 'fixed',
    width: '1px',
    height: '1px',
    opacity: '0',
    pointerEvents: 'none',
    userSelect: 'none',
    caretColor: 'transparent',
    background: 'transparent',
    outline: 'none',
    border: 'none',
    resize: 'none',
    overflow: 'hidden',
    padding: '0',
    margin: '0',
  } as Partial<CSSStyleDeclaration>);
  return layer;
}

export interface ImeAdapter {
  /** Place the layer at the caret (the candidate-window anchor). */
  reposition(): void;
  /** Remove the layer; listeners die with the caller's AbortSignal. */
  destroy(): void;
  /** Inside compositionstart..compositionend. */
  readonly composing: boolean;
}

/**
 * CJK ideographs + extensions + fullwidth punctuation — the text space of
 * degraded atomic commits. Stateless on purpose: NO /g flag (a /g regex
 * carries lastIndex state and must not be shared).
 */
const CJK = /[㐀-䶿一-鿿豈-﫿　-〿＀-￯]/;

/**
 * Wire the layer's composition/beforeinput/input events to the editing
 * wasm surface. Listeners die with `signal`.
 *
 * `caretRect()` returns the caret in VIEWPORT CSS px (rmark's kernel keeps
 * CSS px and subtracts scroll — appendix C-2), so reposition() assigns it
 * directly: no canvas offset, no dpr division (rword divided because its
 * caretRect was canvas-local device px).
 */
export function createTransparentLayerAdapter(
  layer: HTMLTextAreaElement,
  mw: WasmMarkdownEditing,
  signal: AbortSignal,
  caretRect: () => Rect | null,
): ImeAdapter {
  /** Inside compositionstart..compositionend. */
  let composing = false;
  let commitSent = false;

  const clearLayer = () => {
    if (layer.value !== '') {
      layer.value = '';
    }
  };

  layer.addEventListener(
    'compositionstart',
    () => {
      composing = true;
      commitSent = false;
    },
    { signal },
  );

  layer.addEventListener(
    'compositionupdate',
    (e) => {
      // e.data is the full composition string; DOM composition events
      // carry no selection offsets — the kernel defaults the caret to the
      // end.
      const data = (e as CompositionEvent).data;
      if (data) {
        mw.handleImePreedit(data, null, null);
      }
    },
    { signal },
  );

  layer.addEventListener(
    'compositionend',
    (e) => {
      composing = false;
      if (commitSent) {
        return;
      }
      commitSent = true;
      const data = (e as CompositionEvent).data;
      if (data) {
        mw.handleImeCommit(data);
      } else {
        // Empty data = cancel: discard the preedit, insert nothing.
        mw.handleImePreedit('', null, null);
      }
      clearLayer();
    },
    { signal },
  );

  layer.addEventListener(
    'beforeinput',
    (e) => {
      const input = e as InputEvent;
      if (composing || input.isComposing) {
        return; // composition-time inserts belong to the engine
      }
      if (input.inputType === 'insertText' && input.data && CJK.test(input.data)) {
        // Degraded atomic commit (Sogou off-list hosts) and instant-commit
        // IMEs (symbol palettes) share this path. beforeinput carries one
        // reliable insertion per commit — every occurrence lands,
        // including immediate repeats of the same character (天天/谢谢).
        e.preventDefault();
        mw.handleImeCommit(input.data);
        clearLayer();
        return;
      }
      // Everything else (English keys, digits, paste, edits): the layer
      // must never accumulate content — regular input flows through the
      // SDK's keydown handler and the clipboard port.
      e.preventDefault();
    },
    { signal },
  );

  layer.addEventListener(
    'input',
    (e) => {
      if (composing || (e as InputEvent).isComposing) {
        return;
      }
      // Last-resort net: engines without beforeinput support still
      // produce input events carrying the inserted value.
      const value = layer.value;
      if (value === '') {
        return;
      }
      mw.handleImeCommit(value);
      clearLayer();
    },
    { signal },
  );

  layer.addEventListener(
    'blur',
    () => {
      // Focus left the layer: any composition context of THIS editor is
      // over (kernel-side blur force-commits; the flag must not stay
      // stuck open).
      composing = false;
    },
    { signal },
  );

  return {
    reposition(): void {
      const caret = caretRect();
      if (caret === null) {
        return;
      }
      layer.style.left = `${caret.x}px`;
      layer.style.top = `${caret.y}px`;
    },
    destroy(): void {
      layer.remove();
    },
    get composing(): boolean {
      return composing;
    },
  };
}
