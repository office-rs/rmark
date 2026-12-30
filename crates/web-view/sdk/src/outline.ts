// Outline helpers shared by the SDK and the reference host.

import type { OutlineItem, Rect } from '../types';

/**
 * The active heading while scrolling: the LAST item whose rect top sits
 * at or above the viewport top band (+80px allowance). `rectOf` answers
 * in viewport space (the kernel's rect_of already subtracts scroll), so
 * `scrollTop` is accepted for call-site clarity but not applied again.
 * -1 when nothing qualifies yet.
 */
export function activeHeading(
  items: OutlineItem[],
  rectOf: (offset: number) => Rect | null,
  scrollTop: number,
): number {
  void scrollTop;
  let active = -1;
  for (let i = 0; i < items.length; i += 1) {
    const rect = rectOf(items[i]!.offset);
    if (rect && rect.y <= 80) {
      active = i;
    }
  }
  return active;
}
