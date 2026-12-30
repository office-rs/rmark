// IME adapter tests: composition flow, the degraded CJK commit, the
// last-resort input net, and layer positioning. jsdom + a minimal mw mock
// recording calls (the adapter depends on a narrow wasm subset).
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { createImeLayer, createTransparentLayerAdapter } from '../src/ime';
import type { WasmMarkdownEditing } from '../src/wasmTypes';

function makeMw() {
  const calls = {
    preedit: [] as Array<{ text: string; start: number | null; end: number | null }>,
    commit: [] as string[],
  };
  const mw: WasmMarkdownEditing = {
    handleImePreedit: (text: string, start: number | null, end: number | null) => {
      calls.preedit.push({ text, start, end });
    },
    handleImeCommit: (text: string) => {
      calls.commit.push(text);
    },
    handlePaste: () => {},
    caretRect: () => ({ x: 10, y: 20, width: 2, height: 20 }),
    isComposing: () => false,
  } as unknown as WasmMarkdownEditing;
  return { mw: mw as WasmMarkdownEditing, calls };
}

function compositionEvent(type: string, data: string | null): Event {
  // jsdom has no CompositionEvent in some versions: any Event carrying
  // `data` satisfies the adapter.
  const e = new Event(type, { bubbles: true });
  (e as unknown as { data: string | null }).data = data;
  (e as unknown as { isComposing: boolean }).isComposing = type === 'compositionupdate';
  return e;
}

function inputEvent(inputType: string, data: string | null): InputEvent {
  const e = new Event('beforeinput', { bubbles: true, cancelable: true }) as InputEvent;
  Object.defineProperty(e, 'inputType', { value: inputType });
  Object.defineProperty(e, 'data', { value: data });
  return e;
}

describe('transparent IME layer adapter', () => {
  beforeEach(() => {
    document.body.innerHTML = '';
  });

  it('composition: update → preedit, end → exactly one commit, then layer cleared', () => {
    const { mw, calls } = makeMw();
    const layer = createImeLayer(document);
    document.body.appendChild(layer);
    createTransparentLayerAdapter(layer, mw, new AbortController().signal, () => null);

    layer.dispatchEvent(compositionEvent('compositionstart', ''));
    layer.dispatchEvent(compositionEvent('compositionupdate', 'n'));
    layer.dispatchEvent(compositionEvent('compositionupdate', 'ni'));
    expect(calls.preedit.map((p) => p.text)).toEqual(['n', 'ni']);
    expect(calls.commit).toEqual([]);

    layer.value = 'ni'; // the engine leaves the composed text in the layer
    layer.dispatchEvent(compositionEvent('compositionend', '你'));
    expect(calls.commit).toEqual(['你']);
    expect(layer.value).toBe('');
    // the end's commit is not duplicated by the input net
    expect(calls.commit).toHaveLength(1);
  });

  it('composition end with empty data cancels the preedit', () => {
    const { mw, calls } = makeMw();
    const layer = createImeLayer(document);
    document.body.appendChild(layer);
    createTransparentLayerAdapter(layer, mw, new AbortController().signal, () => null);
    layer.dispatchEvent(compositionEvent('compositionstart', ''));
    layer.dispatchEvent(compositionEvent('compositionupdate', 'n'));
    layer.dispatchEvent(compositionEvent('compositionend', null));
    expect(calls.commit).toEqual([]);
    expect(calls.preedit.at(-1)).toEqual({ text: '', start: null, end: null });
  });

  it('beforeinput insertText with CJK outside composition commits once and is cancelled', () => {
    const { mw, calls } = makeMw();
    const layer = createImeLayer(document);
    document.body.appendChild(layer);
    createTransparentLayerAdapter(layer, mw, new AbortController().signal, () => null);
    const e = inputEvent('insertText', '你');
    layer.dispatchEvent(e);
    expect(e.defaultPrevented).toBe(true);
    expect(calls.commit).toEqual(['你']);
    // immediate repeats land too (天天/谢谢) — no dedupe
    layer.dispatchEvent(inputEvent('insertText', '你'));
    expect(calls.commit).toEqual(['你', '你']);
  });

  it('every other beforeinput is cancelled and never reaches wasm', () => {
    const { mw, calls } = makeMw();
    const layer = createImeLayer(document);
    document.body.appendChild(layer);
    createTransparentLayerAdapter(layer, mw, new AbortController().signal, () => null);
    for (const [type, data] of [
      ['insertText', 'a'],
      ['insertLineBreak', null],
      ['insertFromPaste', 'x'],
      ['deleteContentBackward', null],
    ] as Array<[string, string | null]>) {
      const e = inputEvent(type, data);
      layer.dispatchEvent(e);
      expect(e.defaultPrevented, type).toBe(true);
    }
    expect(calls.commit).toEqual([]);
    expect(calls.preedit).toEqual([]);
  });

  it('non-composition input events commit the layer content as a last resort', () => {
    const { mw, calls } = makeMw();
    const layer = createImeLayer(document);
    document.body.appendChild(layer);
    createTransparentLayerAdapter(layer, mw, new AbortController().signal, () => null);
    layer.value = 'stuck';
    layer.dispatchEvent(new Event('input', { bubbles: true }));
    expect(calls.commit).toEqual(['stuck']);
    expect(layer.value).toBe('');
  });

  it('reposition places the layer at the caret viewport coordinates', () => {
    const { mw } = makeMw();
    const layer = createImeLayer(document);
    document.body.appendChild(layer);
    const adapter = createTransparentLayerAdapter(
      layer,
      mw,
      new AbortController().signal,
      () => ({ x: 10, y: 20, width: 2, height: 20 }),
    );
    adapter.reposition();
    // rmark's caretRect is viewport CSS px (appendix C-2) — no canvas
    // offset, no dpr division.
    expect(layer.style.left).toBe('10px');
    expect(layer.style.top).toBe('20px');
  });
});
