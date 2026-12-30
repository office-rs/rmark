import { describe, expect, it } from 'vitest';
import type { FormatState, RmarkEditor } from '@office-rs/rmark';
import {
  TABLE_ACTIONS,
  TOOLBAR_ACTIONS,
  TOOLBAR_GROUPS,
  applyTransform,
  isActionActive,
} from '../lib/toolbarActions';

/** A RmarkEditor stub that records the dispatched (method, args) pairs. */
function recorder() {
  const calls: Array<[string, unknown[]]> = [];
  const record =
    (name: string) =>
    (...args: unknown[]) => {
      calls.push([name, args]);
      return true;
    };
  return {
    calls,
    bold: record('bold'),
    italic: record('italic'),
    strike: record('strike'),
    code: record('code'),
    link: record('link'),
    heading: record('heading'),
    bulletList: record('bulletList'),
    orderedList: record('orderedList'),
    taskList: record('taskList'),
    blockquote: record('blockquote'),
    codeBlock: record('codeBlock'),
    horizontalRule: record('horizontalRule'),
    image: record('image'),
    insertTable: record('insertTable'),
    insertTableRow: record('insertTableRow'),
    insertTableColumn: record('insertTableColumn'),
    deleteTableRow: record('deleteTableRow'),
    deleteTableColumn: record('deleteTableColumn'),
    indent: record('indent'),
    outdent: record('outdent'),
  } as unknown as RmarkEditor & { calls: Array<[string, unknown[]]> };
}

const base: FormatState = {
  bold: false,
  italic: false,
  strike: false,
  code: false,
  link: null,
  heading: null,
  list: null,
  task: null,
  quote: false,
  codeBlock: false,
  inTable: false,
};

describe('applyTransform', () => {
  it('dispatches each toolbar action to its editor method with its args', () => {
    for (const action of [...TOOLBAR_ACTIONS, ...TABLE_ACTIONS]) {
      const inst = recorder();
      // link/image need a url in args (the toolbar prompts for it).
      const args =
        action.id === 'link'
          ? { url: 'https://x/' }
          : action.id === 'image'
            ? { url: 'img.png' }
            : action.args;
      expect(applyTransform(inst, action.method, args)).toBe(true);
      if (action.id === 'link') {
        expect(inst.calls[0]).toEqual(['link', ['https://x/']]);
      } else if (action.id === 'image') {
        expect(inst.calls[0]).toEqual(['image', ['img.png', undefined]]);
      } else if (action.id === 'heading') {
        expect(inst.calls[0]?.[1]).toEqual([action.args?.['level']]);
      } else if (action.id === 'table') {
        expect(inst.calls[0]).toEqual(['insertTable', [2, 2]]);
      } else {
        expect(inst.calls[0]?.[0]).toBe(action.method);
      }
    }
  });

  it('unknown names are a false no-op; null heading level clears', () => {
    const inst = recorder();
    expect(applyTransform(inst, 'nope')).toBe(false);
    expect(inst.calls).toHaveLength(0);
    expect(applyTransform(inst, 'heading', { level: null })).toBe(true);
    expect(inst.calls[0]).toEqual(['heading', [null]]);
  });
});

describe('isActionActive', () => {
  it('maps the inline booleans', () => {
    expect(isActionActive({ ...base, bold: true }, 'bold')).toBe(true);
    expect(isActionActive({ ...base, italic: true }, 'italic')).toBe(true);
    expect(isActionActive({ ...base, strike: true }, 'strike')).toBe(true);
    expect(isActionActive({ ...base, code: true }, 'code')).toBe(true);
    expect(isActionActive({ ...base, quote: true }, 'quote')).toBe(true);
    expect(isActionActive({ ...base, codeBlock: true }, 'codeBlock')).toBe(true);
  });

  it('link is active only with a destination; headings match by level', () => {
    expect(isActionActive({ ...base, link: null }, 'link')).toBe(false);
    expect(isActionActive({ ...base, link: 'https://x/' }, 'link')).toBe(true);
    expect(isActionActive({ ...base, heading: 2 }, 'h2')).toBe(true);
    expect(isActionActive({ ...base, heading: 2 }, 'h1')).toBe(false);
    expect(isActionActive({ ...base, heading: null }, 'h3')).toBe(false);
  });

  it('lists match by kind; insert-only actions never activate', () => {
    expect(isActionActive({ ...base, list: 'bullet' }, 'bulletList')).toBe(true);
    expect(isActionActive({ ...base, list: 'ordered' }, 'orderedList')).toBe(true);
    expect(isActionActive({ ...base, list: 'task' }, 'taskList')).toBe(true);
    expect(isActionActive({ ...base, list: 'task' }, 'bulletList')).toBe(false);
    for (const id of ['hr', 'image', 'table', 'insertTableRow', 'unknown']) {
      expect(isActionActive({ ...base, bold: true }, id)).toBe(false);
    }
  });
});

describe('TOOLBAR_GROUPS', () => {
  it('partition TOOLBAR_ACTIONS without loss; table ops sit outside', () => {
    const flattened = TOOLBAR_GROUPS.flat().map((a) => a.id);
    expect(flattened).toEqual(TOOLBAR_ACTIONS.map((a) => a.id));
    for (const id of ['insertTableRow', 'insertTableColumn', 'deleteTableRow', 'deleteTableColumn']) {
      expect(flattened).not.toContain(id);
    }
  });
});
