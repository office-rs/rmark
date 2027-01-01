// Structural types of the wasm-bindgen surface (crates/web-view/src,
// Task 5's method face). Kept structural — not imported from the
// generated glue — so vitest tests can stub the instance, and the two
// entry points (full / view) share one shape.

/** The loaded wasm module (what a `load()` callback resolves to). */
export interface WasmModule {
  /** The glue's `__wbg_init` — MUST be awaited before any factory call
   * (`--target web` glue fetches the .wasm lazily; until it runs the
   * export table is empty). */
  default(module_or_path?: string | URL): Promise<unknown>;
  create_wasm_markdown(
    canvas: HTMLCanvasElement,
    mode: number,
    theme: string | null,
    scaleFactor: number,
    progressiveIdle: boolean,
    showFrontmatter: boolean,
    showHtmlBlocks: boolean,
  ): Promise<WasmMarkdown>;
  create_wasm_markdown_cpu(
    canvas: HTMLCanvasElement,
    mode: number,
    theme: string | null,
    scaleFactor: number,
    progressiveIdle: boolean,
    showFrontmatter: boolean,
    showHtmlBlocks: boolean,
    maxPixels: number,
  ): Promise<WasmMarkdown>;
}

/**
 * One viewer instance. Names mirror the wasm-bindgen exports verbatim
 * (`render_frame`/`handle_resize` keep their Rust snake_case — they are
 * the loop's internals; everything else is camelCase). Values the Rust
 * side returns as JsValue arrive as plain JS objects; Vec<u32> arrives
 * as number[].
 */
export interface WasmMarkdown {
  render_frame(): number;
  handle_resize(width: number, height: number): void;
  setScaleFactor(scale: number): void;
  isCpuFallback(): boolean;

  loadSource(text: string): void;
  revision(): number;
  layoutPending(): boolean;
  outline(): Array<{ level: number; id: string; text: string; offset: number }>;
  scrollToAnchor(slug: string): boolean;
  scrollToSource(offset: number): void;
  scrollPosition(): number[];
  visibleSourceRange(): number[];
  hitTest(x: number, y: number): { offset: number; block: number; link: unknown } | null;
  rectOf(offset: number): { x: number; y: number; width: number; height: number } | null;
  codeBlockSourceAt(offset: number): string | null;
  selection(): number[] | null;
  setSelection(start: number, end: number): void;
  selectAll(): void;
  selectedText(): string;
  selectedSource(): string | null;
  /** The whole source text — the kernel's truth (re-read on onChange). */
  source(): string;
  codepoints(): number[];
  imageUrls(): string[];
  provideImage(url: string, bytes: Uint8Array): boolean;
  setTheme(spec: string): void;
  setMode(mode: number): void;

  handlePointerDown(
    button: number,
    x: number,
    y: number,
    shift: boolean,
    ctrl: boolean,
    alt: boolean,
    meta: boolean,
    clickCount: number,
  ): void;
  handlePointerUp(
    button: number,
    x: number,
    y: number,
    shift: boolean,
    ctrl: boolean,
    alt: boolean,
    meta: boolean,
  ): void;
  handlePointerMove(x: number, y: number): void;
  handleMouseScroll(dx: number, dy: number): void;
  handleKeyDown(
    key: string,
    shift: boolean,
    ctrl: boolean,
    alt: boolean,
    meta: boolean,
  ): void;
  handleFocusGained(): void;
  handleFocusLost(): void;

  registerFont(bytes: Uint8Array): boolean;
  registerFontSlice(
    bytes: Uint8Array,
    family: string,
    sliceId: string,
    displayName?: string | null,
  ): boolean;

  setOnChange(cb: ((revision: number) => void) | null): void;
  setOnOutlineChange(cb: ((items: unknown) => void) | null): void;
  setOnSelectionChange(cb: ((sel: unknown) => void) | null): void;
  setOnLinkClick(cb: ((target: unknown) => void) | null): void;
  setOnImageStateChange(cb: ((payload: unknown) => void) | null): void;
  setOnLayoutComplete(cb: (() => void) | null): void;
  setOnPointerCursor(cb: ((cursor: string) => void) | null): void;
  /** Optional in this shared shape: both builds have it at runtime, but
   * read-only test stubs predate it. */
  setOnCaretChange?(cb: ((rect: unknown) => void) | null): void;
}

/**
 * The editing methods — present ONLY in the full wasm build; the /view
 * build (—no-default-features) drops them and the SDK refuses `editable`
 * init there (spec §5.14). Read-only code never names this type.
 */
export interface WasmMarkdownEditing extends WasmMarkdown {
  setEditable(editable: boolean): boolean;
  undo(): boolean;
  redo(): boolean;
  canUndo(): boolean;
  canRedo(): boolean;
  cursor(): number;
  setCursor(pos: number): void;
  select(anchor: number, head: number): void;
  reload(text: string): void;
  isDirty(): boolean;
  markSaved(): void;
  caretRect(): { x: number; y: number; width: number; height: number } | null;
  isComposing(): boolean;
  handleImePreedit(
    text: string,
    cursorStart: number | null,
    cursorEnd: number | null,
  ): void;
  handleImeCommit(text: string): void;
  /** Paste (appendix G-4): `html` is the clipboard's text/html flavor or
   * null; the wasm side converts it to markdown when that is richer. */
  handlePaste(text: string, html: string | null): void;
  /** Structured transform (Plan E): `name` is the camelCase vocabulary
   * the SDK's editor methods emit; `args` the JSON object string or
   * null. False = refused (not editable / no target); Err (bad name or
   * args) throws. */
  executeTransform(name: string, args: string | null): boolean;
  /** The format-state JSON (same shape as the onFormatChange payload),
   * already parsed by the wasm glue. */
  formatState(): unknown;
  /** Format-state reports; the JS side defers the payload (C-7). */
  setOnFormatChange(cb: ((payload: unknown) => void) | null): void;
}

/**
 * The PDF export method — present ONLY in the full wasm build; the /view
 * build (--no-default-features) drops it. Read-only code never names
 * this type.
 */
export interface WasmMarkdownExport extends WasmMarkdown {
  /** The PDF bytes (Plan G). Synchronous on the wasm side; Err throws.
   * `optsJson` is the marshalled options object string ('{}' = all
   * defaults). */
  exportPdf(optsJson: string): Uint8Array;
}
