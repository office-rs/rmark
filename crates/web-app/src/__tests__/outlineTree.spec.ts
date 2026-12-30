import { describe, expect, it } from 'vitest';
import { activeHeading, buildOutlineTree } from '../lib/outlineTree';
import type { OutlineItem, Rect } from '@office-rs/rmark';

const items: OutlineItem[] = [
  { level: 1, id: 'a', text: 'A', offset: 0 },
  { level: 2, id: 'b', text: 'B', offset: 10 },
  { level: 3, id: 'c', text: 'C', offset: 20 },
  { level: 1, id: 'd', text: 'D', offset: 30 },
  { level: 3, id: 'e', text: 'E', offset: 40 },
];

describe('buildOutlineTree', () => {
  it('nests by level and tolerates level jumps', () => {
    const tree = buildOutlineTree(items);
    expect(tree).toHaveLength(2);
    expect(tree[0]!.item.id).toBe('a');
    expect(tree[0]!.children).toHaveLength(1);
    expect(tree[0]!.children[0]!.item.id).toBe('b');
    expect(tree[0]!.children[0]!.children[0]!.item.id).toBe('c');
    expect(tree[1]!.item.id).toBe('d');
    // A level jump (1 → 3) mounts on the nearest smaller level.
    expect(tree[1]!.children[0]!.item.id).toBe('e');
  });
});

describe('activeHeading (re-export of the SDK helper)', () => {
  const rectOf = (offset: number): Rect | null => ({
    x: 0,
    y: [-500, -20, 300, -10, 400][offset / 10]!,
    width: 100,
    height: 20,
  });

  it('follows the viewport top', () => {
    expect(activeHeading(items, rectOf, 0)).toBe(3);
  });
});
