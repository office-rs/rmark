// Outline tree building for the side pane + the SDK's activeHeading
// re-export (one source of truth for "which heading is active").

import { activeHeading as sdkActiveHeading } from '@office-rs/rmark/outline';
import type { OutlineItem, Rect } from '@office-rs/rmark';

export interface OutlineNode {
  item: OutlineItem;
  children: OutlineNode[];
}

/**
 * Nest a flat heading list by level. A level jump mounts on the nearest
 * smaller level (never loses an entry).
 */
export function buildOutlineTree(items: OutlineItem[]): OutlineNode[] {
  const roots: OutlineNode[] = [];
  const stack: OutlineNode[] = [];
  for (const item of items) {
    const node: OutlineNode = { item, children: [] };
    while (stack.length > 0 && stack[stack.length - 1]!.item.level >= item.level) {
      stack.pop();
    }
    if (stack.length === 0) {
      roots.push(node);
    } else {
      stack[stack.length - 1]!.children.push(node);
    }
    stack.push(node);
  }
  return roots;
}

export const activeHeading = sdkActiveHeading;
export type { Rect };
