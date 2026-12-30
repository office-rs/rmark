import { describe, expect, it } from 'vitest';
import { activeHeading } from '../src/outline';
import type { OutlineItem, Rect } from '../types';

const items: OutlineItem[] = [
  { level: 1, id: 'a', text: 'A', offset: 0 },
  { level: 2, id: 'b', text: 'B', offset: 10 },
  { level: 2, id: 'c', text: 'C', offset: 20 },
];

function rectAt(y: number): Rect {
  return { x: 0, y, width: 100, height: 20 };
}

describe('activeHeading', () => {
  it('picks the last heading at or above the viewport top (+80px)', () => {
    const rectOf = (offset: number): Rect | null => {
      const ys = [-500, -20, 300];
      return rectAt(ys[offset / 10]!);
    };
    expect(activeHeading(items, rectOf, 0)).toBe(1);
  });

  it('returns -1 when no heading is at or above the top', () => {
    const rectOf = (offset: number): Rect | null => rectAt(300 + offset);
    expect(activeHeading(items, rectOf, 0)).toBe(-1);
  });

  it('a heading with no rect does not crash and is skipped', () => {
    // offsets 0 and 20 sit above the top; offset 10 has no rect and is
    // skipped without crashing.
    const rectOf = (offset: number): Rect | null => (offset === 10 ? null : rectAt(-100));
    expect(activeHeading(items, rectOf, 0)).toBe(2);
  });
});
