import { defineConfig } from 'vite';
import vue from '@vitejs/plugin-vue';
import rmarkFonts from '@office-rs/font-runtime/vite';
import { fileURLToPath } from 'node:url';
import { dirname, resolve } from 'node:path';

const __dirname = dirname(fileURLToPath(import.meta.url));

// Dev transpiles the SDK's TS sources directly (incl. its ./wasm/*.js
// dynamic import) — no dist round-trip, same as rword's host.
const sdkEntry = resolve(__dirname, '../web-view/sdk/index.ts');
const sdkOutlineEntry = resolve(__dirname, '../web-view/sdk/src/outline.ts');
const sdkFileEntry = resolve(__dirname, '../web-view/sdk/file.ts');

export default defineConfig({
  // Sliced Noto delivery (appendix C-1, channel 2): build emits the npm
  // asset packages' slices under rword-fonts/, dev serves via middleware.
  plugins: [vue(), rmarkFonts({ families: ['notosans', 'notosanscjksc'] })],
  resolve: {
    alias: {
      // Longer aliases FIRST: '@office-rs/rmark' is a string-prefix match
      // and would otherwise swallow '/outline' and '/file'.
      '@office-rs/rmark/outline': sdkOutlineEntry,
      '@office-rs/rmark/file': sdkFileEntry,
      '@office-rs/rmark': sdkEntry,
    },
  },
  optimizeDeps: {
    // rmark: dev transpiles its TS sources (see aliases). font-runtime:
    // its FontWorker is created from `new URL('./worker.js',
    // import.meta.url)` — inside the dep optimizer that URL points into
    // .vite/deps where the worker file does not exist, so every worker
    // construction fails and slice batches silently ride the 15s
    // main-thread fallback (rword's empirical lesson).
    exclude: ['@office-rs/rmark', '@office-rs/font-runtime'],
  },
  // font-runtime's worker lazily dynamic-imports the woff2 decoder —
  // vite's default 'iife' worker format cannot code-split; workers
  // bundle as ES modules (rword's empirical lesson).
  worker: { format: 'es' },
  build: {
    // Slice-mode loading uses top-level await; es2022 is the minimum
    // target that guarantees it.
    target: 'es2022',
  },
  server: {
    // 8090: rword's host sits on 8080 (and its zombie processes own it).
    port: 8090,
    strictPort: true,
    fs: {
      // '../..' covers this repo (the SDK transpile alias).
      allow: ['../..'],
    },
  },
});
