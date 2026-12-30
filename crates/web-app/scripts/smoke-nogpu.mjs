// No-GPU smoke (appendix C-3, plan Task 9): build the app, serve the
// production bundle with vite preview, and prove the CPU fallback
// actually renders in headless Chrome (--disable-gpu):
//   1. the fallback console marker appears,
//   2. init succeeded (window.__rmark live via the ?dev=1 hook,
//      isCpuFallback === true, sample loaded, no 'Failed to initialize',
//      no uncaught exception, no wasm panic),
//   3. the canvas holds >= 3 distinct colors (theme bg / white-ish
//      content areas / dark text) after the sample document lays out.
// (3) is the rofd/rword pit lesson: marker-only assertions stayed green
// while presentation silently failed and the canvas showed nothing.
//
// Exit contract: 0 = PASS, 1 = FAIL (missing Chrome, build/preview
// failure, CDP/timeout errors — infrastructure failures are FAILs, never
// silent passes).
//
// Chrome location: CHROME_PATH env, else the default Windows install
// dirs (CI sets CHROME_PATH=/usr/bin/google-chrome).
import { build, preview } from 'vite';
import { spawn } from 'node:child_process';
import { existsSync, mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

const PORT = 5199;
const CDP_PORT = 5200;
const READY_TIMEOUT_MS = 120_000; // build already done; wasm boot + fonts
const PIXEL_BUDGET_MS = 30_000; // retry window for the first CPU raster
const HARD_TIMEOUT_MS = 300_000; // CI minutes guard

// Byte-exact with the SDK's one-shot notice (src/core.ts).
const MARKER = '[rmark] WebGPU unavailable, using CPU fallback';
// MarkdownView's error watcher logs this on ANY init failure.
const FAIL_MARKER = 'Failed to initialize';

const CHROME_CANDIDATES = [
  process.env.CHROME_PATH,
  'C:/Program Files (x86)/Google/Chrome/Application/chrome.exe',
  'C:/Program Files/Google/Chrome/Application/chrome.exe',
].filter(Boolean);

function findChrome() {
  return CHROME_CANDIDATES.find((p) => existsSync(p));
}

// The script lives in crates/web-app/scripts/ -> vite project root is one
// level up. fileURLToPath is the only correct Windows-safe conversion.
const root = fileURLToPath(new URL('..', import.meta.url));

function sleep(ms) {
  return new Promise((r) => {
    setTimeout(r, ms);
  });
}

/** Kill Chrome AND its child processes (proc.kill leaves the tree on
 * win32; a leftover child keeps the debug port open and trips the
 * stale-instance guard on the next run). */
function killTree(proc) {
  proc.kill();
  if (process.platform === 'win32' && proc.pid) {
    spawn('taskkill', ['/pid', String(proc.pid), '/T', '/F'], {
      stdio: 'ignore',
    });
  }
}

/** Minimal CDP client over the Node-native WebSocket (Node >= 22). */
class Cdp {
  constructor(ws) {
    this.ws = ws;
    this.seq = 0;
    this.pending = new Map();
    this.consoleText = [];
    this.consoleErrors = [];
    this.exceptions = [];
    // After the handshake a once-listener no longer covers 'error'; a dead
    // socket must reject pending sends (clean FAIL) instead of hanging them.
    const failAll = (why) => {
      for (const p of this.pending.values()) {
        p.reject(new Error(`CDP connection lost (${why})`));
      }
      this.pending.clear();
    };
    ws.addEventListener('error', () => failAll('websocket error'));
    ws.addEventListener('close', () => failAll('websocket closed'));
    ws.addEventListener('message', (ev) => this.onMessage(String(ev.data)));
  }

  onMessage(raw) {
    const msg = JSON.parse(raw);
    if (msg.id !== undefined && this.pending.has(msg.id)) {
      const { resolve, reject } = this.pending.get(msg.id);
      this.pending.delete(msg.id);
      if (msg.error) {
        reject(new Error(JSON.stringify(msg.error)));
      } else {
        resolve(msg.result);
      }
      return;
    }
    if (msg.method === 'Runtime.consoleAPICalled') {
      const text = (msg.params.args ?? [])
        .map((a) => a.value ?? a.description ?? '')
        .join(' ');
      this.consoleText.push(text);
      if (msg.params.type === 'error') {
        this.consoleErrors.push(text);
      }
    } else if (msg.method === 'Runtime.exceptionThrown') {
      const d = msg.params.exceptionDetails;
      this.exceptions.push(
        d?.exception?.description ?? d?.text ?? '(exception without text)',
      );
    }
  }

  send(method, params = {}) {
    return new Promise((resolve, reject) => {
      const id = ++this.seq;
      this.pending.set(id, { resolve, reject });
      this.ws.send(JSON.stringify({ id, method, params }));
    });
  }

  /** Evaluate an expression in the page, returning the by-value result. */
  async evaluate(expression) {
    const r = await this.send('Runtime.evaluate', {
      expression,
      returnByValue: true,
    });
    if (r.exceptionDetails) {
      throw new Error(
        `evaluate failed: ${r.exceptionDetails.exception?.description ??
          r.exceptionDetails.text}`,
      );
    }
    return r.result?.value;
  }

  close() {
    this.ws.close();
  }
}

async function connectCdp() {
  // Fresh-instance guard: a leftover Chrome from an earlier run still
  // listening on the debug port would answer /json/list and serve STALE
  // results (marker already fired, pixels already painted) — a silent
  // false pass on rerun. Refuse to start unless the port is quiet.
  try {
    const stale = await fetch(`http://localhost:${CDP_PORT}/json/list`);
    if (stale.ok) {
      throw new Error(
        `port ${CDP_PORT} already answers /json/list — kill the leftover ` +
          'Chrome (or change CDP_PORT) and retry; running against a stale ' +
          'instance would fake the verdict',
      );
    }
  } catch (e) {
    if (e instanceof TypeError) {
      // Network-level refusal: the port is quiet — exactly what we want.
    } else {
      throw e;
    }
  }
  // Poll /json/list until the debug endpoint answers (Chrome boot).
  let wsUrl;
  for (let i = 0; i < 40 && !wsUrl; i++) {
    try {
      const pages = await (
        await fetch(`http://localhost:${CDP_PORT}/json/list`)
      ).json();
      wsUrl = pages.find((p) => p.type === 'page')?.webSocketDebuggerUrl;
    } catch {
      // CDP endpoint not up yet.
    }
    if (!wsUrl) {
      await sleep(500);
    }
  }
  if (!wsUrl) {
    throw new Error('CDP endpoint never came up on port ' + CDP_PORT);
  }
  const ws = new WebSocket(wsUrl);
  await new Promise((resolve, reject) => {
    ws.addEventListener('open', resolve, { once: true });
    ws.addEventListener('error', reject, { once: true });
  });
  return new Cdp(ws);
}

// Downscale the (largest) canvas to 96x96 and count distinct opaque
// colors, with per-color pixel counts for diagnostics. Expected floor:
// theme bg + light content areas + dark text => >= 3 colors.
const PIXEL_SAMPLER = `(() => {
  const canvases = [...document.querySelectorAll('canvas')];
  if (!canvases.length) { return JSON.stringify({ distinct: 0, samples: 'no canvas' }); }
  const c = canvases.sort((a, b) => b.width * b.height - a.width * a.height)[0];
  const s = document.createElement('canvas');
  s.width = 96; s.height = 96;
  const sx = s.getContext('2d');
  sx.drawImage(c, 0, 0, 96, 96);
  const d = sx.getImageData(0, 0, 96, 96).data;
  const colors = new Map();
  for (let i = 0; i < d.length; i += 4) {
    if (d[i + 3] > 0) {
      const k = d[i] + ',' + d[i + 1] + ',' + d[i + 2];
      colors.set(k, (colors.get(k) ?? 0) + 1);
    }
  }
  const top = [...colors.entries()].sort((a, b) => b[1] - a[1]).slice(0, 5)
    .map(([k, n]) => k + '#' + n).join(' | ');
  return JSON.stringify({ distinct: colors.size, samples: top });
})()`;

async function main() {
  const chrome = findChrome();
  if (!chrome) {
    console.error(
      `Chrome not found (tried: ${CHROME_CANDIDATES.join(', ')}). ` +
        'Set CHROME_PATH to the chrome executable and retry.',
    );
    process.exitCode = 1;
    return;
  }

  // Production bundle (vite.config.ts supplies the font plugin + wasm
  // wiring); then a strict-port preview, closed when the smoke ends.
  await build({ root, logLevel: 'warn' });
  const server = await preview({
    root,
    preview: { port: PORT, strictPort: true },
  });
  const previewUrl = server.resolvedUrls?.local?.[0] ?? `http://localhost:${PORT}/`;
  // ?dev=1 mounts the window.__rmark hook in the production bundle
  // (MarkdownView mounts it under DEV or the query param).

  const profile = mkdtempSync(join(tmpdir(), 'rmark-smoke-'));
  const args = [
    '--headless=new',
    '--disable-gpu',
    '--no-first-run',
    `--remote-debugging-port=${CDP_PORT}`,
    `--user-data-dir=${profile}`,
    '--window-size=1280,900',
    '--disable-dev-shm-usage',
    // Navigate AFTER the CDP session attaches (below) so no console line
    // can be missed.
    'about:blank',
  ];
  const proc = spawn(chrome, args, { stdio: 'ignore' });

  let cdp;
  try {
    cdp = await connectCdp();
    await cdp.send('Runtime.enable');
    await cdp.send('Page.enable');
    await cdp.send('Page.navigate', { url: `${previewUrl}?dev=1` });

    // --- Assertion 1: the fallback marker, and no init failure. ---------
    const markerDeadline = Date.now() + READY_TIMEOUT_MS;
    let sawMarker = false;
    let initFailed = false;
    while (Date.now() < markerDeadline) {
      sawMarker = sawMarker || cdp.consoleText.some((t) => t.includes(MARKER));
      initFailed =
        initFailed || cdp.consoleText.some((t) => t.includes(FAIL_MARKER));
      if (sawMarker || initFailed) {
        break;
      }
      await sleep(500);
    }
    if (!sawMarker) {
      console.error('smoke:nogpu FAIL: fallback marker never appeared.');
      console.error(cdp.consoleText.join('\n') || '(no console output)');
      process.exitCode = 1;
      return;
    }
    if (initFailed || cdp.exceptions.length > 0) {
      console.error('smoke:nogpu FAIL: init failed on the CPU path.');
      console.error(cdp.consoleErrors.join('\n'));
      console.error(cdp.exceptions.join('\n'));
      process.exitCode = 1;
      return;
    }
    console.log(`fallback marker: OK (${MARKER})`);

    // --- Assertion 2: init resolved AND reported the CPU mode. ----------
    const readyDeadline = Date.now() + READY_TIMEOUT_MS;
    let state = null;
    while (Date.now() < readyDeadline) {
      if (
        cdp.consoleText.some((t) => t.includes(FAIL_MARKER)) ||
        cdp.exceptions.length > 0
      ) {
        break;
      }
      state = await cdp.evaluate(
        `window.__rmark ? { cpu: window.__rmark.isCpuFallback(), rev: window.__rmark.revision() } : null`,
      );
      if (state !== null) {
        break;
      }
      await sleep(500);
    }
    if (state === null || state.cpu !== true || state.rev < 1) {
      console.error(
        `smoke:nogpu FAIL: __rmark state ${JSON.stringify(state)} ` +
          '(expected cpu=true, rev>=1; null = init never finished).',
      );
      console.error(cdp.consoleErrors.join('\n'));
      process.exitCode = 1;
      return;
    }
    console.log(`__rmark ready, isCpuFallback: true, revision: ${state.rev}`);

    // --- Assertion 3: >= 3 distinct colors on the canvas. ---------------
    const pixelDeadline = Date.now() + PIXEL_BUDGET_MS;
    let pixels = { distinct: 0, samples: 'not sampled yet' };
    while (Date.now() < pixelDeadline) {
      await sleep(1500);
      pixels = JSON.parse(await cdp.evaluate(PIXEL_SAMPLER));
      if (pixels.distinct >= 3) {
        break;
      }
    }
    console.log(
      `pixels: distinctColors=${pixels.distinct} ${pixels.samples}`,
    );
    if (pixels.distinct < 3) {
      console.error(
        'smoke:nogpu FAIL: CPU fallback triggered but the canvas has no ' +
          'content (expected >= 3 colors: theme bg / content / text).',
      );
      process.exitCode = 1;
      return;
    }

    // Late failure check: layout may surface delayed wasm panics.
    if (
      cdp.consoleText.some((t) => t.includes('panicked at')) ||
      cdp.exceptions.length > 0
    ) {
      console.error('smoke:nogpu FAIL: wasm panic / exception after layout.');
      console.error(cdp.exceptions.join('\n'));
      process.exitCode = 1;
      return;
    }
    console.log('smoke:nogpu PASS');
  } finally {
    cdp?.close();
    killTree(proc);
    await new Promise((r) => server.httpServer.close(r));
    try {
      rmSync(profile, { recursive: true, force: true });
    } catch {
      // Cleanup failure does not affect the verdict.
    }
  }
}

const hardTimer = setTimeout(() => {
  console.error(`smoke:nogpu FAIL: hard timeout ${HARD_TIMEOUT_MS}ms.`);
  process.exit(1);
}, HARD_TIMEOUT_MS);
hardTimer.unref();

try {
  await main();
  // Give stdout a moment to flush before exiting (piped output is async).
  await sleep(100);
  process.exit(process.exitCode ?? 0);
} catch (e) {
  console.error(`smoke:nogpu FAIL: ${e instanceof Error ? e.message : String(e)}`);
  process.exit(1);
}
