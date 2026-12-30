// The Rmark class factory (spec §5.14, appendix C): init flow, the
// on-demand render loop, input wiring, fonts, images. The entry modules
// (index.ts / index.view.ts) only differ in which wasm build `load()`
// resolves.

import { FontRuntime } from '@office-rs/font-runtime';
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
import type {
  Hit,
  ImageState,
  LinkTarget,
  OutlineItem,
  Rmark,
  RmarkOptions,
  Rect,
  ThemeSpec,
} from '../types';
import type { WasmMarkdown, WasmModule } from './wasmTypes';

/** Whole-viewport raster pixel cap for CPU-fallback instances (C-3). */
const CPU_MAX_PIXELS = 8_000_000;

export function createRmark(
  load: () => Promise<WasmModule>,
): (new (...args: never[]) => Rmark) & {
  init(container: HTMLElement, opts?: RmarkOptions): Promise<Rmark>;
} {
  class RmarkImpl {
    static async init(container: HTMLElement, opts?: RmarkOptions): Promise<Rmark> {
      const o = normalizeOptions(opts);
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
          canvas.focus({ preventScroll: true });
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
      this.sourceText = text;
      this.mw.loadSource(text);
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
    setMode(mode: RmarkOptions['mode']): void {
      this.mw.setMode(modeCode(mode ?? 'rendered'));
    }
    async registerFont(bytes: Uint8Array): Promise<boolean> {
      return this.mw.registerFont(bytes);
    }
    provideImage(url: string, bytes: Uint8Array): boolean {
      return this.mw.provideImage(url, bytes);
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
      this.canvas.remove();
    }
  };

  // The static `init` is the only constructor hosts touch.
  return RmarkImpl as unknown as (new (...args: never[]) => Rmark) & {
    init(container: HTMLElement, opts?: RmarkOptions): Promise<Rmark>;
  };
}
