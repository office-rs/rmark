import { describe, expect, it, vi } from 'vitest';
import {
  deferCb,
  macroDeferCb,
  scheduleNext,
  withKick,
  type Scheduler,
} from '../src/loop';

describe('scheduleNext', () => {
  function stub() {
    const calls: string[] = [];
    const s: Scheduler = {
      raf: () => calls.push('raf'),
      timer: (ms: number) => calls.push(`timer:${ms}`),
      stop: () => calls.push('stop'),
      warn: (msg: string) => calls.push(`warn:${msg}`),
    };
    return { s, calls };
  }

  it('0 → raf, >0 → timer(ms), -1 → stop, 其它 → warn 一次 + stop', () => {
    let r = stub();
    scheduleNext(0, r.s);
    expect(r.calls).toEqual(['raf']);

    r = stub();
    scheduleNext(16, r.s);
    expect(r.calls).toEqual(['timer:16']);

    r = stub();
    scheduleNext(-1, r.s);
    expect(r.calls).toEqual(['stop']);

    r = stub();
    scheduleNext(Number.NaN, r.s);
    expect(r.calls.length).toBe(2);
    expect(r.calls[0]).toMatch(/^warn:/);
    expect(r.calls[1]).toBe('stop');
  });
});

describe('withKick', () => {
  it('kicks every method except render_frame', () => {
    let kicks = 0;
    const target = {
      loadSource: (t: string) => `loaded:${t}`,
      handleResize: () => undefined,
      render_frame: () => 0,
    };
    const wrapped = withKick(target, () => {
      kicks += 1;
    });
    expect(wrapped.loadSource('x')).toBe('loaded:x');
    expect(wrapped.handleResize()).toBeUndefined();
    expect(wrapped.render_frame()).toBe(0);
    expect(kicks).toBe(2, 'render_frame must not kick');
  });
});

describe('deferCb / macroDeferCb', () => {
  it('deferCb runs after the sync call returns (microtask)', async () => {
    const order: string[] = [];
    const cb = deferCb((x: string) => order.push(`cb:${x}`));
    cb('a');
    order.push('sync-end');
    await Promise.resolve();
    expect(order).toEqual(['sync-end', 'cb:a']);
  });

  it('macroDeferCb runs after a macrotask', async () => {
    const order: string[] = [];
    const cb = macroDeferCb(() => order.push('macro'));
    cb();
    order.push('sync-end');
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(order).toEqual(['sync-end', 'macro']);
  });
});
