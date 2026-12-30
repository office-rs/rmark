// Host-visible types of @office-rs/rmark (spec §5.14). The instance
// surface mirrors rmark_component's Rust API in camelCase; editing
// methods arrive in phase 2 as RmarkEditor.

export type Mode = 'rendered' | 'source';

/** Recursively-partial theme JSON (rmark-theme's token shape). */
export type ThemeTokens = {
  [K in keyof ThemeTokensDeep]?: ThemeTokensDeep[K] extends object
    ? Partial<ThemeTokensDeep[K]>
    : ThemeTokensDeep[K];
};

interface ThemeTokensDeep {
  fonts: { body: string[]; heading: string[]; code: string[] };
  sizes: { base: number; heading: number[]; code: number; small: number };
  line_heights: { body: number; heading: number; code: number };
  spacing: Record<string, number | number[]>;
  layout: { max_content_width: number; viewport_padding: number };
  colors: Record<string, { r: number; g: number; b: number; a: number }>;
  code: Record<string, { r: number; g: number; b: number; a: number }>;
}

export type ThemeSpec = 'light' | 'dark' | ThemeTokens;

export interface OutlineItem {
  level: number;
  id: string;
  text: string;
  offset: number;
}

export type LinkTarget =
  | { kind: 'url'; url: string }
  | { kind: 'anchor'; slug: string }
  | { kind: 'footnote'; number: number };

export interface Rect {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface Hit {
  offset: number;
  block: number;
  link: LinkTarget | null;
}

export type ImageState = 'pending' | 'ready' | 'failed';

export interface FontSlicesOptions {
  /** Manifest URLs (self-sliced families). */
  manifests: string[];
  /** Explicit opt-in to the CDN Noto manifest (appendix C-1: default OFF). */
  includeDefaultNoto?: boolean;
  preloadCommon?: boolean;
}

/** A whole font delivered before the first frame. */
export type FontSource = { url: string } | { data: Uint8Array };

export interface RmarkOptions {
  mode?: Mode;
  theme?: ThemeSpec;
  progressive?: 'off' | 'idle';
  showFrontmatter?: boolean;
  showHtmlBlocks?: boolean;
  /** false → no WebGPU means init throws instead of falling back. */
  cpuFallback?: boolean;
  /**
   * Slice-mode fonts. Default: zero network (empty manifests, no CDN
   * Noto). `null` = the slice flow is off entirely (whole fonts only).
   */
  fontSlices?: FontSlicesOptions | null;
  /** Whole fonts, registered in order before the first frame. */
  fonts?: FontSource[];
  /** Base for relative image urls; defaults to document.baseURI. */
  imageBase?: string;
  /** Default fetch; return null = failure. */
  imageLoader?: (url: string) => Promise<Uint8Array | null>;
  onFontError?(err: { family: string; sliceId?: string; message: string }): void;
  onChange?(revision: number): void;
  onOutlineChange?(items: OutlineItem[]): void;
  onSelectionChange?(sel: [number, number] | null): void;
  onLinkClick?(target: LinkTarget): void;
  onImageStateChange?(url: string, state: ImageState, error?: string): void;
  onLayoutComplete?(): void;
  /** CSS-px scroll y, compared frame-to-frame by the SDK. */
  onScrollChange?(y: number): void;
}

/** The read-only markdown viewer instance (spec §5.6 surface). */
export declare class Rmark {
  static init(container: HTMLElement, opts?: RmarkOptions): Promise<Rmark>;
  readonly container: HTMLElement;
  readonly canvas: HTMLCanvasElement;
  /** First-frame-resolved source load; fonts/images continue in background. */
  loadSource(text: string): Promise<void>;
  source(): string;
  revision(): number;
  isCpuFallback(): boolean;
  layoutPending(): boolean;
  outline(): OutlineItem[];
  scrollToAnchor(slug: string): boolean;
  scrollToSource(offset: number): void;
  scrollPosition(): { x: number; y: number };
  visibleSourceRange(): [number, number];
  hitTest(x: number, y: number): Hit | null;
  rectOf(offset: number): Rect | null;
  codeBlockSourceAt(offset: number): string | null;
  selection(): [number, number] | null;
  setSelection(start: number, end: number): void;
  selectAll(): void;
  selectedText(): string;
  selectedSource(): string | null;
  /** navigator.clipboard.writeText(selectedText()); false without a selection. */
  copy(): Promise<boolean>;
  setTheme(theme: ThemeSpec): void;
  setMode(mode: Mode): void;
  registerFont(bytes: Uint8Array): Promise<boolean>;
  /** false on CPU instances (no image brushes) and kernel rejections. */
  provideImage(url: string, bytes: Uint8Array): boolean;
  /** Re-read the container rect (ResizeObserver drives this). */
  resize(): void;
  pauseRendering(): void;
  resumeRendering(): void;
  destroy(): void;
}
