// Init option normalization and the small option→wasm codecs (pure).

import type { Mode, RmarkOptions, ThemeSpec } from '../types';

const DEFAULT_FONT_SLICES = {
  manifests: [],
  includeDefaultNoto: false,
  preloadCommon: true,
};

/**
 * The defaults (appendix C-1): rendered/light/idle, CPU fallback on, and
 * a ZERO-NETWORK font config — no manifest, no default Noto, no CDN. A
 * bare `Rmark.init(el)` must not phone home.
 */
export function normalizeOptions(opts?: RmarkOptions): Required<RmarkOptions> {
  const o = opts ?? {};
  const fontSlices =
    o.fontSlices === null
      ? null
      : {
          ...DEFAULT_FONT_SLICES,
          ...(o.fontSlices ?? {}),
        };
  return {
    mode: o.mode ?? 'rendered',
    theme: o.theme ?? 'light',
    progressive: o.progressive ?? 'idle',
    showFrontmatter: o.showFrontmatter ?? false,
    showHtmlBlocks: o.showHtmlBlocks ?? false,
    cpuFallback: o.cpuFallback ?? true,
    fontSlices: fontSlices as Required<RmarkOptions>['fontSlices'],
    fonts: o.fonts ?? [],
    imageBase: o.imageBase ?? document.baseURI,
    imageLoader: o.imageLoader ?? defaultImageLoader,
    onFontError: o.onFontError ?? noCallback,
    onChange: o.onChange ?? noCallback,
    onOutlineChange: o.onOutlineChange ?? noCallback,
    onSelectionChange: o.onSelectionChange ?? noCallback,
    onLinkClick: o.onLinkClick ?? noCallback,
    onImageStateChange: o.onImageStateChange ?? noCallback,
    onLayoutComplete: o.onLayoutComplete ?? noCallback,
    onScrollChange: o.onScrollChange ?? noCallback,
    editable: o.editable ?? false,
    onCaretChange: o.onCaretChange ?? noCallback,
    onFormatChange: o.onFormatChange ?? noCallback,
  };
}

function noCallback(): void {
  /* the host did not name one */
}

async function defaultImageLoader(url: string): Promise<Uint8Array | null> {
  try {
    const res = await fetch(url);
    if (!res.ok) {
      return null;
    }
    return new Uint8Array(await res.arrayBuffer());
  } catch {
    return null;
  }
}

/** The theme spec for the wasm factory: 'light' | 'dark' | theme JSON. */
export function themeSpec(t: ThemeSpec): string {
  if (t === 'light' || t === 'dark') {
    return t;
  }
  return JSON.stringify(t);
}

/**
 * The font families a theme asks for (display names — `selectInitial`
 * maps them onto manifest keys internally). The built-in themes stack
 * Noto Sans first (the family the CDN/npm channels deliver); the mono
 * code family has no channel yet (appendix C-10) and is not requested.
 * A theme object contributes its own `fonts.*` lists.
 */
export function themeFamilies(t: ThemeSpec): string[] {
  if (t === 'light' || t === 'dark') {
    return ['Noto Sans'];
  }
  const names = new Set<string>();
  for (const list of [t.fonts?.body, t.fonts?.heading, t.fonts?.code]) {
    for (const name of list ?? []) {
      names.add(name);
    }
  }
  return [...names];
}

/** Rendered = 0; Source = 1; LivePreview = 2 (the kernel's parse_mode
 * vocabulary). */
export function modeCode(m: Mode): 0 | 1 | 2 {
  return m === 'source' ? 1 : m === 'live-preview' ? 2 : 0;
}

/** Unique char codepoints of `text`, ascending (font slice planning). */
export function codepointsOf(text: string): number[] {
  const cps: number[] = [];
  for (const ch of text) {
    cps.push(ch.codePointAt(0)!);
  }
  return [...new Set(cps)].sort((a, b) => a - b);
}

/**
 * WheelEvent deltas → CSS px for `handleMouseScroll`: DOM_DELTA_PIXEL
 * passes through, DOM_DELTA_LINE ×16 (a line of text ≈ 16px), DOM_DELTA_PAGE
 * × 0.875 × the viewport height (a page-ish scroll, rword's factor).
 */
export function wheelToCssPixels(
  e: Pick<WheelEvent, 'deltaMode' | 'deltaX' | 'deltaY'>,
  viewportHeight: number,
): { dx: number; dy: number } {
  switch (e.deltaMode) {
    case 1: // DOM_DELTA_LINE
      return { dx: e.deltaX * 16, dy: e.deltaY * 16 };
    case 2: // DOM_DELTA_PAGE
      return { dx: e.deltaX * 0.875 * viewportHeight, dy: e.deltaY * 0.875 * viewportHeight };
    default: // DOM_DELTA_PIXEL
      return { dx: e.deltaX, dy: e.deltaY };
  }
}
