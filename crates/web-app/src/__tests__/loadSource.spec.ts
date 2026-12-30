import { describe, expect, it, vi } from 'vitest';
import {
  droppedMarkdown,
  loadRequestToText,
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
    expect(result).toEqual({ name: 'note.md', text: '# t' });
    expect(fetchImpl).toHaveBeenCalledTimes(1);
  });

  it('sample fetches BASE_URL + sample.md', async () => {
    const fetchImpl = vi.fn(async () => new Response('# Sample', { status: 200 }));
    const result = await loadRequestToText({ kind: 'sample' }, fetchImpl);
    expect(result).toEqual({ name: 'sample.md', text: '# Sample' });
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
