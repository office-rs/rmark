import { encodeMarkdown } from '@office-rs/rmark/file';
import { describe, expect, it, vi } from 'vitest';
import {
  droppedMarkdown,
  loadRequestToText,
  readDroppedMarkdown,
  resolveInitialLoad,
} from '../lib/loadSource';

describe('resolveInitialLoad', () => {
  it('?url= wins; otherwise sample', () => {
    expect(resolveInitialLoad('?url=https://x/a.md')).toEqual({
      kind: 'url',
      url: 'https://x/a.md',
    });
    expect(resolveInitialLoad('')).toEqual({ kind: 'sample' });
    expect(resolveInitialLoad('?other=1')).toEqual({ kind: 'sample' });
  });
});

describe('loadRequestToText', () => {
  it('url fetch failure carries the status; text passes through', async () => {
    const fetchImpl = vi.fn(async () => new Response('gone', { status: 404 }));
    await expect(
      loadRequestToText({ kind: 'url', url: 'https://x/404.md' }, fetchImpl),
    ).rejects.toThrow('404');
    expect(fetchImpl).toHaveBeenCalledWith('https://x/404.md');

    const result = await loadRequestToText(
      { kind: 'text', name: 'note.md', text: '# t' },
      fetchImpl,
    );
    expect(result).toEqual({ name: 'note.md', text: '# t', bom: false });
    expect(fetchImpl).toHaveBeenCalledTimes(1);
  });

  it('sample fetches BASE_URL + sample.md', async () => {
    const fetchImpl = vi.fn(async () => new Response('# Sample', { status: 200 }));
    const result = await loadRequestToText({ kind: 'sample' }, fetchImpl);
    expect(result).toEqual({ name: 'sample.md', text: '# Sample', bom: false });
  });

  it('records the BOM of a fetched file (?url= path, Plan F task 7)', async () => {
    // A notepad-style CRLF+BOM file: the BOM must be stripped and
    // remembered, the CRLF body preserved verbatim.
    const body = '# 标题\r\n\r\n正文行\r\n';
    const bytes = withBom(body);
    const fetchImpl = vi.fn(async () => new Response(bytes, { status: 200 }));
    const result = await loadRequestToText({ kind: 'url', url: 'https://x/bom.md' }, fetchImpl);
    expect(result).toEqual({ name: 'bom.md', text: body, bom: true });
  });

  it('a fetched file without a BOM records bom: false', async () => {
    const fetchImpl = vi.fn(async () => new Response('# plain\n', { status: 200 }));
    const result = await loadRequestToText({ kind: 'url', url: 'https://x/plain.md' }, fetchImpl);
    expect(result).toEqual({ name: 'plain.md', text: '# plain\n', bom: false });
  });
});

describe('readDroppedMarkdown', () => {
  it('converts the dropped File to bytes and records the BOM', async () => {
    const body = '# dropped\r\ntext\r\n';
    const bomFile = new File([withBom(body)], 'dropped.md');
    expect(await readDroppedMarkdown(bomFile)).toEqual({
      name: 'dropped.md',
      text: body,
      bom: true,
    });

    const plainFile = new File([new TextEncoder().encode('# plain\n')], 'plain.md');
    expect(await readDroppedMarkdown(plainFile)).toEqual({
      name: 'plain.md',
      text: '# plain\n',
      bom: false,
    });
  });

  it('decode → encode roundtrips the dropped bytes exactly (byte-level BOM)', async () => {
    const bytes = withBom('# round\r\ntrip\r\n');
    const { text, bom } = await readDroppedMarkdown(new File([bytes], 'r.md'));
    const back = encodeMarkdown(text, bom);
    expect([...back]).toEqual([...bytes]);
  });
});

describe('droppedMarkdown', () => {
  const file = (name: string): File => ({ name } as File);

  it('picks the first .md/.markdown or null', () => {
    expect(droppedMarkdown([file('b.md'), file('a.txt'), file('c.markdown')])?.name).toBe('b.md');
    expect(droppedMarkdown([file('a.txt'), file('c.markdown')])?.name).toBe('c.markdown');
    expect(droppedMarkdown([file('a.txt'), file('b.png')])).toBeNull();
    expect(droppedMarkdown([])).toBeNull();
  });
});

/** UTF-8 BOM + the UTF-8 body (what a notepad CRLF+BOM save produces). */
function withBom(body: string): Uint8Array {
  const encoded = new TextEncoder().encode(body);
  const out = new Uint8Array(3 + encoded.length);
  out.set([0xef, 0xbb, 0xbf], 0);
  out.set(encoded, 3);
  return out;
}
