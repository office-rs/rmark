// The Rmark class factory (spec §5.14, appendix C): init flow, the
// on-demand render loop, input wiring, fonts, images. The entry modules
// (index.ts / index.view.ts) differ in which wasm build `load()` resolves
// and in whether editing is supported at all (the /view build refuses
// `editable` init — spec §5.14).

import { FontRuntime } from '@office-rs/font-runtime';
import { editorApi } from './editorApi';
import { runPdfExport } from './exportFlow';
import { deferCb, macroDeferCb, scheduleNext, withKick } from './loop';
import {
  codepointsOf,
  modeCode,
  normalizeOptions,
  themeFamilies,
  themeSpec,
  wheelToCssPixels,
} from './options';
import { ensureFonts, toFontFlowError } from './fontFlow';
import { ensureImages } from './imageFlow';
import { createImeLayer, createTransparentLayerAdapter, type ImeAdapter } from './ime';
import type {
  FormatState,
  Hit,
  ImageState,
  LinkTarget,
  OutlineItem,
  PdfOptions,
  Rmark,
  RmarkEditor,
  RmarkOptions,
  Rect,
  ThemeSpec,
} from '../types';
import type { WasmMarkdown, WasmMarkdownEditing, WasmMarkdownExport, WasmModule } from './wasmTypes';

/** Whole-viewport raster pixel cap for CPU-fallback instances (C-3). */
const CPU_MAX_PIXELS = 8_000_000;

/**
 * The clipboard's text flavors (appendix G-5): `navigator.clipboard.read()`
 * carries BOTH text/plain and text/html, so an HTML paste keeps its rich
 * source (the wasm side converts it to markdown when that is richer).
 * `readText()` is the degraded path — read() missing (older browsers),
 * refused (the clipboard-read permission), or no text item on the board —
 * and pastes plain text only.
 */
async function readClipboardFlavors(): Promise<{ text: string; html: string | null }> {
  const clipboard = navigator.clipboard;
  if (typeof clipboard.read !== 'function') {
    return { text: await clipboard.readText(), html: null };
  }
  try {
    for (const item of await clipboard.read()) {
      if (!item.types.includes('text/plain')) {
        continue; // an image-only item; nothing textual to paste from it
      }
      const text = await (await item.getType('text/plain')).text();
      let html: string | null = null;
      if (item.types.includes('text/html')) {
        html = await (await item.getType('text/html')).text();
      }
      return { text, html };
    }
  } catch {
    // read() rejected (permission denied) — fall through to readText().
  }
  return { text: await clipboard.readText(), html: null };
}

export function createRmark(
  load: () => Promise<WasmModule>,
  support: { editing?: boolean } = {},
): (new (...args: never[]) => Rmark) & {
  /** `editable: true` resolves to `RmarkEditor` — the full entry only;
   * the /view build throws. */
  init(container: HTMLElement, opts: RmarkOptions & { editable: true }): Promise<RmarkEditor>;
  init(container: HTMLElement, opts?: RmarkOptions): Promise<Rmark>;
} {
  const editingSupported = support.editing ?? false;
  class RmarkImpl {
    static async init(container: HTMLElement, opts?: RmarkOptions): Promise<Rmark> {
      const o = normalizeOptions(opts);
      // ① The /view build cannot edit (spec §5.14): refuse before any
      //    wasm runs so hosts learn the real reason.
      if (o.editable && !editingSupported) {
        throw new Error('this @office-rs/rmark/view build has no editing; use the full entry');
      }
      // ② WebGPU probe: without gpu and without fallback, refuse loudly.
      if (!('gpu' in navigator) && !o.cpuFallback) {
        throw new Error(
          '[rmark] WebGPU is unavailable in this browser and cpuFallback is disabled',
        );
      }
      // ③ wasm module (the entry decides full vs /view), then its
      //    `__wbg_init` — the --target web glue fetches the .wasm lazily
      //    and the export table is empty until init resolves.
      const wasm = await load();
      await wasm.default();
      // ④ canvas (the host owns layout; the canvas fills the container).
      const makeCanvas = (): HTMLCanvasElement => {
        const canvas = document.createElement('canvas');
        canvas.tabIndex = 0;
        canvas.style.cssText =
          'width:100%;height:100%;display:block;outline:none;user-select:none;touch-action:none;cursor:text';
        container.appendChild(canvas);
        return canvas;
      };
      let canvas = makeCanvas();
      // ⑤ factories: WebGPU first, CPU on rejection (the canvas context is
      //    still virgin for failures BEFORE create_surface — adapter-probe-
      //    first, appendix C-4). A failure AFTER create_surface leaves the
      //    canvas permanently bound to a webgpu context, so the fallback
      //    runs on a FRESH element (remove + recreate; a canvas accepts one
      //    context type for its lifetime).
      const dpr = window.devicePixelRatio || 1;
      const rect = container.getBoundingClientRect();
      let raw: WasmMarkdown;
      let cpu = false;
      try {
        raw = await wasm.create_wasm_markdown(
          canvas,
          modeCode(o.mode),
          themeSpec(o.theme),
          dpr,
          o.progressive === 'idle',
          o.showFrontmatter,
          o.showHtmlBlocks,
        );
      } catch (e) {
        if (!o.cpuFallback) {
          throw e;
        }
        console.info('[rmark] WebGPU unavailable, using CPU fallback');
        cpu = true;
        canvas.remove();
        canvas = makeCanvas();
        raw = await wasm.create_wasm_markdown_cpu(
          canvas,
          modeCode(o.mode),
          themeSpec(o.theme),
          dpr,
          o.progressive === 'idle',
          o.showFrontmatter,
          o.showHtmlBlocks,
          CPU_MAX_PIXELS,
        );
      }
      const inst = new RmarkImpl(container, canvas, raw, o, cpu, dpr);
      // ⑤b editable: the transparent input layer owns focus and IME
      //    (appendix E-7); the canvas keeps pointer/wheel only. The
      //    KERNEL must hear about editing too — set_editable creates the
      //    edit state (E-2); without it typing/IME/paste are refused.
      if (o.editable) {
        const layer = createImeLayer(document);
        container.appendChild(layer);
        const emw = raw as unknown as WasmMarkdownEditing;
        emw.setEditable(true);
        inst.imeLayerEl = layer;
        inst.imeAdapter = createTransparentLayerAdapter(
          layer,
          emw,
          inst.abort.signal,
          () => emw.caretRect(),
        );
      }
      // ⑥ scale BEFORE size (rword order): dpr first, then the CSS rect.
      inst.raw.setScaleFactor(dpr);
      inst.raw.handle_resize(rect.width, rect.height);
      // ⑦ fonts: the slice runtime (zero network by default, C-1) then the
      //    whole-font channel, in order.
      if (o.fontSlices !== null) {
        inst.fontRuntime = new FontRuntime({
          manifests: o.fontSlices.manifests,
          // Explicit: the runtime package's own default is true — the SDK's
          // is OFF unless the host opted in.
          includeDefaultNoto: !!o.fontSlices.includeDefaultNoto,
          preloadCommon: o.fontSlices.preloadCommon,
          onFontError: (e) =>
            o.onFontError({
              family: e.family,
              sliceId: e.sliceId,
              message: e.message,
            }),
        });
        try {
          await inst.fontRuntime.ready();
        } catch (e) {
          o.onFontError(toFontFlowError(e));
        }
      }
      for (const font of o.fonts) {
        if ('data' in font) {
          raw.registerFont(font.data);
        } else {
          try {
            const res = await fetch(font.url);
            if (res.ok) {
              raw.registerFont(new Uint8Array(await res.arrayBuffer()));
            } else {
              o.onFontError({
                family: '',
                message: `font url ${font.url}: HTTP ${res.status}`,
              });
            }
          } catch (e) {
            o.onFontError({
              family: '',
              message: e instanceof Error ? e.message : String(e),
            });
          }
        }
      }
      // ⑧ callbacks: Rust fires immediately, JS defers (microtask;
      //    onLayoutComplete macrotask — appendix C-7).
      raw.setOnChange(
        deferCb((revision: number) => {
          // The kernel's text is the truth: edits (typing, transforms,
          // undo) bump the revision with no SDK load in sight — refresh
          // the mirror cache so source() never drifts from the wasm
          // document. Raw read (no loop kick: the edit itself already
          // kicked through the proxy), deferred so it never re-enters
          // an export (appendix C-7).
          inst.sourceText = inst.raw.source();
          o.onChange(revision);
        }),
      );
      raw.setOnOutlineChange(
        deferCb((payload: unknown) => {
          o.onOutlineChange(payload as OutlineItem[]);
        }),
      );
      raw.setOnSelectionChange(
        deferCb((payload: unknown) => {
          o.onSelectionChange(payload as [number, number] | null);
        }),
      );
      raw.setOnLinkClick(
        deferCb((payload: unknown) => {
          o.onLinkClick(payload as LinkTarget);
        }),
      );
      raw.setOnImageStateChange(
        deferCb((payload: unknown) => {
          const p = payload as { url: string; state: ImageState; error?: string };
          o.onImageStateChange(p.url, p.state, p.error);
        }),
      );
      raw.setOnLayoutComplete(macroDeferCb(() => o.onLayoutComplete()));
      raw.setOnPointerCursor(
        deferCb((cursor: string) => {
          canvas.style.cursor = cursor;
        }),
      );
      raw.setOnCaretChange?.(
        deferCb((payload: unknown) => {
          o.onCaretChange(payload as Rect | null);
        }),
      );
      // Format-state reports exist only in the full build (the /view wasm
      // has no setOnFormatChange); editable init already proved the full
      // entry (step ①). Payload = the parsed format-state JSON (appendix
      // C-7); deferred to a microtask like every other callback.
      if (o.editable) {
        (raw as unknown as WasmMarkdownEditing).setOnFormatChange(
          deferCb((payload: unknown) => {
            o.onFormatChange(payload as FormatState);
          }),
        );
      }
      inst.wireDom();
      // ⑩ wrap + first kick.
      inst.mw = withKick(inst.raw, () => inst.kick());
      inst.kick();
      return inst as unknown as Rmark;
    }

    // -- instance state -------------------------------------------------
    opts: Required<RmarkOptions>;
    container: HTMLElement;
    canvas: HTMLCanvasElement;
    cpu: boolean;
    raw: WasmMarkdown;
    /** Proxy over `raw` — every method call kicks the loop (C-7). */
    mw: WasmMarkdown;
    fontRuntime: FontRuntime | null = null;
    destroyed = false;
    abort = new AbortController();
    dpr: number;
    mq: MediaQueryList | null = null;
    mqHandler: (() => void) | null = null;
    rafId: number | null = null;
    timerId: number | null = null;
    inLoopTick = false;
    warnedSchedule = false;
    lastScrollY: number | null = null;
    firstFrameResolvers: Array<() => void> = [];
    sourceText = '';
    ro: ResizeObserver | null = null;
    /** The transparent input layer + adapter while editable (E-7). */
    imeAdapter: ImeAdapter | null = null;
    imeLayerEl: HTMLTextAreaElement | null = null;

    constructor(
      container: HTMLElement,
      canvas: HTMLCanvasElement,
      raw: WasmMarkdown,
      opts: Required<RmarkOptions>,
      cpu: boolean,
      dpr: number,
    ) {
      this.container = container;
      this.canvas = canvas;
      this.raw = raw;
      this.mw = raw; // replaced by the withKick proxy after wiring
      this.opts = opts;
      this.cpu = cpu;
      this.dpr = dpr;
    }

    // -- the render loop -------------------------------------------------
    private scheduler = {
      raf: () => {
        this.ensureRaf();
      },
      timer: (ms: number) => {
        this.timerId = window.setTimeout(() => {
          this.timerId = null;
          this.tick();
        }, ms);
      },
      stop: () => {
        /* idle until the next kick */
      },
      warn: (msg: string) => {
        if (!this.warnedSchedule) {
          this.warnedSchedule = true;
          console.warn(msg);
        }
      },
    };

    private ensureRaf(): void {
      if (this.destroyed || this.rafId !== null) {
        return;
      }
      this.rafId = requestAnimationFrame(() => {
        this.rafId = null;
        this.tick();
      });
    }

    private tick(): void {
      if (this.destroyed) {
        return;
      }
      this.inLoopTick = true;
      let next: number;
      try {
        next = this.mw.render_frame();
        // The IME candidate window follows the caret every frame (E-7).
        this.imeAdapter?.reposition();
        const y = this.mw.scrollPosition()[1] ?? 0;
        if (y !== this.lastScrollY) {
          this.lastScrollY = y;
          this.deferredScroll(y);
        }
      } finally {
        this.inLoopTick = false;
      }
      const resolvers = this.firstFrameResolvers;
      if (resolvers.length > 0) {
        this.firstFrameResolvers = [];
        for (const r of resolvers) {
          r();
        }
      }
      scheduleNext(next, this.scheduler);
    }

    private deferredScroll = deferCb((y: number) => {
      this.opts.onScrollChange(y);
    });

    private kick(): void {
      if (this.destroyed || this.inLoopTick) {
        return;
      }
      this.ensureRaf();
    }

    private cancelLoop(): void {
      if (this.rafId !== null) {
        cancelAnimationFrame(this.rafId);
        this.rafId = null;
      }
      if (this.timerId !== null) {
        clearTimeout(this.timerId);
        this.timerId = null;
      }
    }

    // -- DOM wiring (all listeners carry the abort signal; destroy()
    //    removes everything at once — Global Constraint) ------------------
    private wireDom(): void {
      const signal = this.abort.signal;
      const canvas = this.canvas;

      canvas.addEventListener(
        'pointerdown',
        (e) => {
          e.preventDefault();
          // Editable: the transparent layer owns focus (the IME session
          // lives there); the canvas keeps the pointer event itself.
          const focusTarget = this.imeLayerEl ?? canvas;
          focusTarget.focus({ preventScroll: true });
          try {
            canvas.setPointerCapture(e.pointerId);
          } catch {
            /* detached canvas — the coordinates below still work */
          }
          const rect = canvas.getBoundingClientRect();
          this.mw.handlePointerDown(
            e.button,
            e.clientX - rect.left,
            e.clientY - rect.top,
            e.shiftKey,
            e.ctrlKey || e.metaKey,
            e.altKey,
            e.metaKey,
            e.detail,
          );
        },
        { signal },
      );
      canvas.addEventListener(
        'pointermove',
        (e) => {
          const rect = canvas.getBoundingClientRect();
          this.mw.handlePointerMove(e.clientX - rect.left, e.clientY - rect.top);
        },
        { signal },
      );
      canvas.addEventListener(
        'pointerup',
        (e) => {
          const rect = canvas.getBoundingClientRect();
          this.mw.handlePointerUp(
            e.button,
            e.clientX - rect.left,
            e.clientY - rect.top,
            e.shiftKey,
            e.ctrlKey || e.metaKey,
            e.altKey,
            e.metaKey,
          );
          try {
            canvas.releasePointerCapture(e.pointerId);
          } catch {
            /* already released */
          }
        },
        { signal },
      );
      canvas.addEventListener(
        'wheel',
        (e) => {
          e.preventDefault();
          if (e.ctrlKey) {
            return; // pinch-zoom gestures: block only, never scroll
          }
          const rect = canvas.getBoundingClientRect();
          const { dx, dy } = wheelToCssPixels(e, rect.height);
          this.mw.handleMouseScroll(dx, dy);
        },
        { signal, passive: false },
      );
      if (this.imeLayerEl !== null) {
        // Editable wiring (appendix E-7): the layer owns the keyboard.
        // Every key is forwarded with preventDefault (the kernel parses
        // the vocabulary); the clipboard chords are intercepted here.
        const layer = this.imeLayerEl;
        layer.addEventListener(
          'keydown',
          (e) => {
            if (e.isComposing || (this.imeAdapter?.composing ?? false)) {
              return; // the composition owns the keyboard
            }
            const ctrl = e.ctrlKey || e.metaKey;
            const lower = e.key.toLowerCase();
            // Undo/redo are adapter-owned chords too (the kernel ignores
            // modified char keys; the xilem/gpui lines own z/y the same
            // way).
            if (ctrl && (lower === 'z' || lower === 'y')) {
              e.preventDefault();
              if (lower === 'z' && !e.shiftKey) {
                void this.undo();
              } else {
                void this.redo();
              }
              return;
            }
            if (ctrl && (lower === 'c' || lower === 'x' || lower === 'v')) {
              e.preventDefault();
              if (lower === 'c') {
                void this.copy();
              } else if (lower === 'x') {
                void this.cut();
              } else {
                void this.paste();
              }
              return;
            }
            e.preventDefault();
            this.mw.handleKeyDown(e.key, e.shiftKey, ctrl, e.altKey, e.metaKey);
          },
          { signal },
        );
        // Focus events reach the kernel: the caret chrome and the blink
        // loop are focus-gated (appendix E-4), and blur force-commits an
        // active composition.
        layer.addEventListener(
          'focus',
          () => {
            this.mw.handleFocusGained();
          },
          { signal },
        );
        layer.addEventListener(
          'blur',
          () => {
            this.mw.handleFocusLost();
          },
          { signal },
        );
        layer.addEventListener(
          'cut',
          (e) => {
            e.preventDefault();
            void this.cut();
          },
          { signal },
        );
        layer.addEventListener(
          'paste',
          (e) => {
            e.preventDefault();
            const data = (e as ClipboardEvent).clipboardData;
            const text = data?.getData('text/plain') ?? '';
            // The text/html flavor rides along (appendix G-4): the wasm
            // side converts it to markdown when that is richer.
            const html = data?.getData('text/html') || null;
            (this.mw as unknown as WasmMarkdownEditing).handlePaste(text, html);
          },
          { signal },
        );
      } else {
        // Read-only wiring (Plan B subset): only the keys the viewer
        // reacts to; the browser keeps the rest, including copy.
        canvas.addEventListener(
          'keydown',
          (e) => {
            const key = e.key;
            const forwarded =
              (key === 'a' && (e.ctrlKey || e.metaKey)) ||
              key === 'ArrowUp' ||
              key === 'ArrowDown' ||
              key === 'ArrowLeft' ||
              key === 'ArrowRight' ||
              key === 'PageUp' ||
              key === 'PageDown' ||
              key === 'Home' ||
              key === 'End';
            if (!forwarded) {
              return; // the browser keeps the rest
            }
            e.preventDefault();
            this.mw.handleKeyDown(
              key,
              e.shiftKey,
              e.ctrlKey || e.metaKey,
              e.altKey,
              e.metaKey,
            );
          },
          { signal },
        );
        canvas.addEventListener(
          'copy',
          (e) => {
            const source = this.mw.selectedSource();
            const text = this.mw.selectedText();
            if (source === null) {
              return; // no selection — the browser default proceeds
            }
            e.preventDefault();
            e.clipboardData?.setData('text/plain', text);
            e.clipboardData?.setData('text/markdown', source);
          },
          { signal },
        );
      }
      this.ro = new ResizeObserver(() => this.resize());
      this.ro.observe(this.container, { signal } as ResizeObserverOptions);
      document.addEventListener(
        'visibilitychange',
        () => {
          // hidden: the loop must zero out (cancel rAF + timers, Global
          // Constraint); visible: one kick resumes.
          if (document.hidden) {
            this.cancelLoop();
          } else {
            this.kick();
          }
        },
        { signal },
      );
      window.addEventListener('focus', () => this.kick(), { signal });
      this.watchDpr();
    }

    private watchDpr(): void {
      if (this.mq && this.mqHandler) {
        this.mq.removeEventListener('change', this.mqHandler);
      }
      this.mq = window.matchMedia(`(resolution: ${this.dpr}dppx)`);
      this.mqHandler = () => this.resize();
      this.mq.addEventListener('change', this.mqHandler, { signal: this.abort.signal });
    }

    // -- host surface ----------------------------------------------------
    resize(): void {
      if (this.destroyed) {
        return;
      }
      const rect = this.container.getBoundingClientRect();
      const dpr = window.devicePixelRatio || 1;
      if (dpr !== this.dpr) {
        this.dpr = dpr;
        this.raw.setScaleFactor(dpr);
        this.watchDpr();
      }
      this.mw.handle_resize(rect.width, rect.height);
      this.kick();
    }

    async loadSource(text: string): Promise<void> {
      return this.applySource(text, false);
    }

    /** The shared source path: the editor's `reload` swaps the wasm entry
     * so history clears and the caret lands at zero (appendix E-6). */
    private async applySource(text: string, editing: boolean): Promise<void> {
      this.sourceText = text;
      if (editing) {
        (this.mw as unknown as WasmMarkdownEditing).reload(text);
      } else {
        this.mw.loadSource(text);
      }
      this.kick();
      if (this.fontRuntime !== null) {
        void ensureFonts({
          runtime: this.fontRuntime,
          wasm: this.mw,
          codepoints: codepointsOf(text),
          families: themeFamilies(this.opts.theme),
          onError: this.opts.onFontError,
          kick: () => this.kick(),
        });
      }
      if (!this.cpu) {
        void ensureImages({
          wasm: this.mw,
          urls: this.mw.imageUrls(),
          loader: this.opts.imageLoader,
          base: this.opts.imageBase,
          onState: (url, s, err) => this.opts.onImageStateChange(url, s, err),
          kick: () => this.kick(),
        });
      }
      return new Promise<void>((resolve) => {
        this.firstFrameResolvers.push(resolve);
      });
    }

    // ----- editing surface (RmarkEditor — spec §5.14, appendix E) -----
    //
    // The methods exist on every instance of the full entry; the /view
    // build never reaches one because init refuses editable. Read-only
    // hosts never see the type (Rmark vs RmarkEditor).

    private get emw(): WasmMarkdownEditing {
      return this.mw as unknown as WasmMarkdownEditing;
    }

    undo(): boolean {
      return this.emw.undo();
    }
    redo(): boolean {
      return this.emw.redo();
    }
    reload(text: string): Promise<void> {
      return this.applySource(text, true);
    }
    /** copy() + delete the selection (appendix E-8). */
    async cut(): Promise<boolean> {
      const copied = await this.copy();
      if (!copied) {
        return false;
      }
      this.mw.handleKeyDown('Backspace', false, false, false, false);
      return true;
    }
    async paste(): Promise<void> {
      const flavors = await readClipboardFlavors();
      this.emw.handlePaste(flavors.text, flavors.html);
    }

    source(): string {
      return this.sourceText;
    }
    revision(): number {
      return this.mw.revision();
    }
    isCpuFallback(): boolean {
      return this.mw.isCpuFallback();
    }
    layoutPending(): boolean {
      return this.mw.layoutPending();
    }
    outline(): OutlineItem[] {
      return this.mw.outline() as OutlineItem[];
    }
    scrollToAnchor(slug: string): boolean {
      return this.mw.scrollToAnchor(slug);
    }
    scrollToSource(offset: number): void {
      this.mw.scrollToSource(offset);
    }
    scrollPosition(): { x: number; y: number } {
      const [x, y] = this.mw.scrollPosition();
      return { x: x ?? 0, y: y ?? 0 };
    }
    visibleSourceRange(): [number, number] {
      const [s, e] = this.mw.visibleSourceRange();
      return [s ?? 0, e ?? 0];
    }
    hitTest(x: number, y: number): Hit | null {
      return (this.mw.hitTest(x, y) as Hit | null) ?? null;
    }
    rectOf(offset: number): Rect | null {
      return (this.mw.rectOf(offset) as Rect | null) ?? null;
    }
    codeBlockSourceAt(offset: number): string | null {
      return this.mw.codeBlockSourceAt(offset);
    }
    selection(): [number, number] | null {
      const sel = this.mw.selection();
      return sel === null ? null : [sel[0]!, sel[1]!];
    }
    setSelection(start: number, end: number): void {
      this.mw.setSelection(start, end);
    }
    selectAll(): void {
      this.mw.selectAll();
    }
    selectedText(): string {
      return this.mw.selectedText();
    }
    selectedSource(): string | null {
      return this.mw.selectedSource();
    }
    async copy(): Promise<boolean> {
      const text = this.selectedText();
      if (text.length === 0 && this.selection() === null) {
        return false;
      }
      await navigator.clipboard.writeText(text);
      return true;
    }
    setTheme(theme: ThemeSpec): void {
      this.mw.setTheme(themeSpec(theme));
    }
    async registerFont(bytes: Uint8Array): Promise<boolean> {
      return this.mw.registerFont(bytes);
    }
    provideImage(url: string, bytes: Uint8Array): boolean {
      return this.mw.provideImage(url, bytes);
    }
    /**
     * PDF export (Plan G) — full entry only at the TYPE level
     * (`RmarkExporter` / `RmarkEditor`); the /view wasm build has no
     * exportPdf, so a call there throws with the real reason (the same
     * contract as editable init). Runs the image pre-fetch then the
     * synchronous wasm export (exportFlow.ts).
     */
    async exportPdf(opts?: PdfOptions): Promise<Uint8Array> {
      const emw = this.mw as unknown as WasmMarkdownExport;
      if (typeof emw.exportPdf !== 'function') {
        throw new Error('this @office-rs/rmark/view build has no exportPdf; use the full entry');
      }
      return runPdfExport(
        {
          mw: this.mw,
          cpu: this.cpu,
          imageLoader: this.opts.imageLoader,
          imageBase: this.opts.imageBase,
          kick: () => this.kick(),
        },
        opts,
      );
    }
    pauseRendering(): void {
      this.cancelLoop();
    }
    resumeRendering(): void {
      this.kick();
    }
    destroy(): void {
      if (this.destroyed) {
        return;
      }
      this.destroyed = true;
      this.cancelLoop();
      this.abort.abort();
      this.ro?.disconnect();
      this.ro = null;
      this.imeAdapter?.destroy();
      this.imeAdapter = null;
      this.imeLayerEl = null;
      this.canvas.remove();
    }
  };

  // The mode + transform/formatState surface (Plan E) rides the
  // prototype (editorApi.ts — core.ts's line budget): `setMode` serves
  // read-only instances too; the transform half only runs where the
  // wasm has it (hosts reach it through RmarkEditor; the /view build
  // refuses editable init first).
  Object.assign(RmarkImpl.prototype, editorApi);

  // The static `init` is the only constructor hosts touch.
  return RmarkImpl as unknown as (new (...args: never[]) => Rmark) & {
    init(container: HTMLElement, opts: RmarkOptions & { editable: true }): Promise<RmarkEditor>;
    init(container: HTMLElement, opts?: RmarkOptions): Promise<Rmark>;
  };
}
