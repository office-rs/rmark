import { describe, expect, it } from 'vitest';
import {
  codepointsOf,
  modeCode,
  normalizeOptions,
  themeSpec,
  wheelToCssPixels,
} from '../src/options';

describe('normalizeOptions', () => {
  it('defaults: rendered/light/idle, cpuFallback true, fontSlices zero-network', () => {
    const o = normalizeOptions();
    expect([o.mode, o.theme, o.progressive, o.cpuFallback]).toEqual([
      'rendered',
      'light',
      'idle',
      true,
    ]);
    expect(o.fontSlices).toEqual({
      manifests: [],
      includeDefaultNoto: false,
      preloadCommon: true,
    });
    expect(o.showFrontmatter).toBe(false);
    expect(o.showHtmlBlocks).toBe(false);
    expect(o.fonts).toEqual([]);
  });

  it('fontSlices: null disables the slice flow; explicit values pass through', () => {
    expect(normalizeOptions({ fontSlices: null }).fontSlices).toBeNull();
    const o = normalizeOptions({
      fontSlices: { manifests: ['m.json'], includeDefaultNoto: true },
    });
    expect(o.fontSlices).toEqual({
      manifests: ['m.json'],
      includeDefaultNoto: true,
      preloadCommon: true,
    });
  });
});

describe('themeSpec / modeCode / codepointsOf', () => {
  it('themeSpec maps light/dark verbatim and objects to JSON', () => {
    expect(themeSpec('dark')).toBe('dark');
    expect(themeSpec('light')).toBe('light');
    const spec = themeSpec({ sizes: { base: 18 } } as never);
    expect(JSON.parse(spec).sizes.base).toBe(18);
  });

  it('modeCode', () => {
    expect(modeCode('rendered')).toBe(0);
    expect(modeCode('source')).toBe(1);
  });

  it('codepointsOf: unique, ascending', () => {
    expect(codepointsOf('aä中a')).toEqual([97, 228, 20013]);
    expect(codepointsOf('')).toEqual([]);
  });
});

describe('wheelToCssPixels', () => {
  const height = 600;

  it('pixel passthrough', () => {
    expect(
      wheelToCssPixels(
        { deltaMode: 0, deltaX: 3, deltaY: -120 } as WheelEvent,
        height,
      ),
    ).toEqual({ dx: 3, dy: -120 });
  });

  it('line ×16', () => {
    expect(
      wheelToCssPixels(
        { deltaMode: 1, deltaX: 1, deltaY: 3 } as WheelEvent,
        height,
      ),
    ).toEqual({ dx: 16, dy: 48 });
  });

  it('page × 0.875×height', () => {
    expect(
      wheelToCssPixels(
        { deltaMode: 2, deltaX: 0, deltaY: 2 } as WheelEvent,
        height,
      ),
    ).toEqual({ dx: 0, dy: 2 * 0.875 * height });
  });
});
