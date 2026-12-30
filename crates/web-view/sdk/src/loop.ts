// The on-demand render loop's pure pieces (appendix C-7, rword shape):
// the kick proxy, the deferred callbacks, and the frame-need scheduler.

/**
 * Proxy over the wasm instance: every method call except `render_frame`
 * kicks the loop afterwards — a mutation the kernel answers with a frame
 * need is picked up without each call site remembering to kick.
 */
export function withKick<T extends object>(target: T, kick: () => void): T {
  return new Proxy(target, {
    get(t, prop, receiver) {
      const value = Reflect.get(t, prop, receiver);
      if (typeof value === 'function' && prop !== 'render_frame') {
        return (...args: unknown[]) => {
          const result = (value as (...a: unknown[]) => unknown).apply(t, args);
          kick();
          return result;
        };
      }
      return value;
    },
  });
}

/**
 * Defer a callback to a MICROTASK: a wasm export must never synchronously
 * call JS that calls back into wasm (the export still holds the instance
 * RefCell — re-entry panics). The microtask queue drains after the export
 * returns.
 */
export function deferCb<A extends unknown[]>(
  cb: (...a: A) => void,
): (...a: A) => void {
  return (...a: A) => {
    void Promise.resolve().then(() => cb(...a));
  };
}

/**
 * Defer to a MACROTASK (`setTimeout 0`) — for `onLayoutComplete` only:
 * the microtask queue can drain INSIDE the wasm→JS→wasm export sandwich
 * while the export still holds the RefCell (rword 2026-10-27).
 */
export function macroDeferCb(cb: () => void): () => void {
  return () => {
    setTimeout(cb, 0);
  };
}

/** The loop's host scheduling surface (injectable for tests). */
export interface Scheduler {
  raf(): void;
  timer(ms: number): void;
  stop(): void;
  warn(msg: string): void;
}

/**
 * Route one `render_frame()` result: 0 → raf, >0 → timer(ms), -1 → stop,
 * anything else (NaN etc. — a kernel bug) → warn once and stop.
 */
export function scheduleNext(next: number, s: Scheduler): void {
  if (next === 0) {
    s.raf();
  } else if (next > 0) {
    s.timer(next);
  } else if (next === -1) {
    s.stop();
  } else {
    s.warn(`[rmark] render_frame returned ${String(next)} — stopping the loop`);
    s.stop();
  }
}
