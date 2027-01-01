import { afterEach, describe, expect, it } from 'vitest';
import { downloadPdfBytes, pdfStem } from '../lib/pdfExport';

describe('pdfStem', () => {
  it('uses the open file stem as the title and download name', () => {
    expect(pdfStem('notes.md')).toBe('notes');
    expect(pdfStem('文档.markdown')).toBe('文档');
  });

  it('only strips the last extension', () => {
    expect(pdfStem('a.b.md')).toBe('a.b');
  });

  it('keeps an extensionless name as-is', () => {
    expect(pdfStem('README')).toBe('README');
  });

  it('falls back to "document" (the native hosts\' default title)', () => {
    expect(pdfStem(undefined)).toBe('document');
    expect(pdfStem('.md')).toBe('document');
  });
});

describe('downloadPdfBytes', () => {
  // The window's own createElement/URL fns must survive teardown —
  // restore them even when an assertion throws.
  const realCreate = document.createElement;
  const realCreateObjectURL = URL.createObjectURL;
  const realRevokeObjectURL = URL.revokeObjectURL;

  afterEach(() => {
    document.createElement = realCreate;
    URL.createObjectURL = realCreateObjectURL;
    URL.revokeObjectURL = realRevokeObjectURL;
  });

  it('downloads `<stem>.pdf` as an application/pdf blob', () => {
    const seen: { created: string[]; clicks: number; revoked: string[] } = {
      created: [],
      clicks: 0,
      revoked: [],
    };
    let downloaded = '';
    let type = '';
    const anchor = document.createElement('a');
    anchor.click = () => {
      seen.clicks += 1;
    };
    document.createElement = ((tag: string) => {
      seen.created.push(tag);
      return anchor;
    }) as unknown as typeof document.createElement;
    URL.createObjectURL = ((blob: Blob) => {
      type = blob.type;
      return 'blob:pdf';
    }) as unknown as typeof URL.createObjectURL;
    URL.revokeObjectURL = ((url: string) => {
      seen.revoked.push(url);
    }) as unknown as typeof URL.revokeObjectURL;

    downloadPdfBytes(new Uint8Array([0x25, 0x50, 0x44, 0x46]), 'notes');

    expect(seen.created).toEqual(['a']);
    expect(type).toBe('application/pdf');
    expect(anchor.download).toBe('notes.pdf');
    expect(seen.clicks).toBe(1);
    expect(seen.revoked).toEqual(['blob:pdf']);
  });
});
