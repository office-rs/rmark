// Host-visible types of @office-rs/rmark (spec §5.14). The instance
// surface mirrors rmark_component's Rust API in camelCase; editing
// methods arrive in phase 2 as RmarkEditor.

export type Mode = 'rendered' | 'source' | 'live-preview';

/**
 * The formatting under the caret / across the selection (editing). The
 * field order mirrors the wasm payload byte-for-byte (`formatState()`
 * and `onFormatChange`); inline booleans aggregate "all" over the
 * selection, block fields read the caret / selection-start block.
 */
export interface FormatState {
  bold: boolean;
  italic: boolean;
  strike: boolean;
  code: boolean;
  /** The innermost link's destination; null outside / mixed. */
  link: string | null;
  heading: number | null;
  list: 'bullet' | 'ordered' | 'task' | null;
  /** The caret item's task box state; null when there is none. */
  task: boolean | null;
  quote: boolean;
  codeBlock: boolean;
  inTable: boolean;
}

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
  /** Editable source mode (appendix E-2). Full entry only — the /view
   * build refuses `editable: true` at init. Default false. */
  editable?: boolean;
  /** Caret rectangle reports (viewport CSS px; null while hidden). Blink
   * never fires it; scrolling is reported per frame via repositioning. */
  onCaretChange?(rect: Rect | null): void;
  /** Format-state reports under the caret / selection. Editing only —
   * the /view build never fires it (it has no editing at all). */
  onFormatChange?(state: FormatState): void;
}

/** The editing surface (spec §5.14, appendix E) — the full entry only. */
export interface RmarkEditorApi {
  setEditable(on: boolean): boolean;
  undo(): boolean;
  redo(): boolean;
  canUndo(): boolean;
  canRedo(): boolean;
  /** The caret (selection head), a source byte offset. */
  cursor(): number;
  setCursor(pos: number): void;
  select(anchor: number, head: number): void;
  /** Replace the source wholesale: history cleared, marked clean, caret 0. */
  reload(text: string): Promise<void>;
  isDirty(): boolean;
  markSaved(): void;
  /** Whether an IME composition is live. */
  isComposing(): boolean;
  /** navigator.clipboard.writeText(selectedText()); false without one. */
  copy(): Promise<boolean>;
  /** copy() then delete the selection; false when nothing was selected. */
  cut(): Promise<boolean>;
  /** navigator.clipboard.read() flavors (plain + html) → handlePaste;
   * readText() (plain only) when read() is missing or refused. */
  paste(): Promise<void>;
  /** Focus the transparent input layer. */
  focus(): void;
  /** Switch the display mode (also updates the instance's mode option). */
  setMode(mode: Mode): void;
  /** The formatting under the caret / across the selection. */
  formatState(): FormatState;
  // The structured transforms (Plan E): each runs against the current
  // selection / caret as one undo group; false = refused (not editable,
  // no target — e.g. a wrap transform aimed at a bare caret).
  bold(): boolean;
  italic(): boolean;
  strike(): boolean;
  code(): boolean;
  link(url: string, title?: string): boolean;
  /** null clears the heading level. */
  heading(level: number | null): boolean;
  bulletList(): boolean;
  orderedList(): boolean;
  taskList(): boolean;
  blockquote(): boolean;
  codeBlock(lang?: string): boolean;
  horizontalRule(): boolean;
  image(url: string, alt?: string): boolean;
  insertTable(rows: number, cols: number): boolean;
  insertTableRow(): boolean;
  insertTableColumn(): boolean;
  deleteTableRow(): boolean;
  deleteTableColumn(): boolean;
  indent(): boolean;
  outdent(): boolean;
}

/**
 * Options for one PDF export (Plan G). Every field optional — the wasm
 * side applies its defaults (A4, 96/72/96/72 margins, the light theme,
 * page numbers on, no title). `embedImages` is SDK-side only and never
 * reaches the wasm surface.
 */
export interface PdfOptions {
  /** `'a4' | 'letter'` or an explicit size in px at 96 dpi. */
  pageSize?: 'a4' | 'letter' | { width: number; height: number };
  /** Per-field overlay over the kernel defaults (96 top/bottom, 72 sides). */
  margins?: Partial<{ top: number; right: number; bottom: number; left: number }>;
  /** The theme the pages lay and render with. Default 'light'. */
  theme?: 'light' | 'dark';
  /** The `n / total` footer on every page. Default true. */
  pageNumbers?: boolean;
  /** The PDF `/Title` metadata (never any date field). */
  title?: string;
  /** Fetch + deliver the document's images before exporting so they
   * embed (default true). `false` skips the prefetch and exports with
   * whatever the instance already holds (a CPU instance holds nothing). */
  embedImages?: boolean;
}

/**
 * The PDF export surface (Plan G) — the full entry only; the /view
 * entry's types never name it (its wasm build has no exportPdf).
 */
export interface RmarkExportApi {
  /**
   * Export the instance's current source as PDF bytes. Resolves with the
   * raw file (saving/downloading it is the host's business). Throws
   * without registered fonts — set them up first (the `fonts` /
   * `fontSlices` init options, or `registerFont`).
   */
  exportPdf(opts?: PdfOptions): Promise<Uint8Array>;
}

/**
 * The full-entry instance type — `Rmark` plus the export surface. What
 * `Rmark.init` resolves to in the full entry (the /view entry resolves
 * to plain `Rmark`).
 */
export declare class RmarkExporter extends Rmark implements RmarkExportApi {
  exportPdf(opts?: PdfOptions): Promise<Uint8Array>;
}

/**
 * The editable instance type — what an `editable: true` init resolves to.
 * The members mirror `RmarkEditorApi` (a declare class carries no
 * implementation; the SDK's instance provides them). Full entry only.
 */
export declare class RmarkEditor extends RmarkExporter implements RmarkEditorApi {
  setEditable(on: boolean): boolean;
  undo(): boolean;
  redo(): boolean;
  canUndo(): boolean;
  canRedo(): boolean;
  cursor(): number;
  setCursor(pos: number): void;
  select(anchor: number, head: number): void;
  reload(text: string): Promise<void>;
  isDirty(): boolean;
  markSaved(): void;
  isComposing(): boolean;
  copy(): Promise<boolean>;
  cut(): Promise<boolean>;
  paste(): Promise<void>;
  focus(): void;
  setMode(mode: Mode): void;
  formatState(): FormatState;
  bold(): boolean;
  italic(): boolean;
  strike(): boolean;
  code(): boolean;
  link(url: string, title?: string): boolean;
  heading(level: number | null): boolean;
  bulletList(): boolean;
  orderedList(): boolean;
  taskList(): boolean;
  blockquote(): boolean;
  codeBlock(lang?: string): boolean;
  horizontalRule(): boolean;
  image(url: string, alt?: string): boolean;
  insertTable(rows: number, cols: number): boolean;
  insertTableRow(): boolean;
  insertTableColumn(): boolean;
  deleteTableRow(): boolean;
  deleteTableColumn(): boolean;
  indent(): boolean;
  outdent(): boolean;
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
