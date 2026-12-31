// File-entry tests (Plan F task 6): decodeMarkdown must strip the UTF-8
// BOM (remembering it), decode the body and detect the dominant line
// ending (strict majority — ties stay 'lf'); encodeMarkdown must restore
// the BOM and roundtrip decode→encode byte-exactly, with and without a
// BOM.
import { describe, expect, it } from 'vitest';
import { decodeMarkdown, dominantEol, encodeMarkdown } from '../file';

const BOM_BYTES = [0xef, 0xbb, 0xbf];

describe('file entry', () => {
  it('decodeMarkdown strips BOM, remembers it and detects the dominant eol', () => {
    // BOM + CRLF body: bom flagged, the BOM is gone from the text, crlf.
    const withBom = new Uint8Array([
      ...BOM_BYTES,
      ...new TextEncoder().encode('# Title\r\n\r\nbody\r\n'),
    ]);
    expect(decodeMarkdown(withBom)).toEqual({
      text: '# Title\r\n\r\nbody\r\n',
      bom: true,
      eol: 'crlf',
    });

    // Plain LF, no BOM.
    const noBom = new TextEncoder().encode('a\nb\nc\n');
    expect(decodeMarkdown(noBom)).toEqual({ text: 'a\nb\nc\n', bom: false, eol: 'lf' });

    // Mixed endings go by STRICT majority — either side can win.
    expect(dominantEol('x\r\ny\r\nz\n')).toBe('crlf');
    expect(dominantEol('x\ny\r\nz\n')).toBe('lf');

    // A tie (and the empty text) stays 'lf'.
    expect(dominantEol('a\r\nb\n')).toBe('lf');
    expect(dominantEol('')).toBe('lf');
  });

  it('encodeMarkdown roundtrips bytes', () => {
    const text = '# hi\r\n\r\ntext — ünïcode 🎉\n';
    for (const bom of [false, true]) {
      const bytes = encodeMarkdown(text, bom);
      // The BOM marker sits exactly at the front when asked for…
      if (bom) {
        expect([...bytes.slice(0, 3)]).toEqual(BOM_BYTES);
      } else {
        expect(bytes[0]).not.toBe(BOM_BYTES[0]);
      }
      // …and decode → encode reproduces the ORIGINAL bytes element-wise.
      const file = decodeMarkdown(bytes);
      expect(file.text).toBe(text);
      expect(file.bom).toBe(bom);
      expect(file.eol).toBe('crlf');
      expect([...encodeMarkdown(file.text, file.bom)]).toEqual([...bytes]);
    }
  });
});
