import { fileURLToPath } from 'node:url';
import { defineConfig } from 'vitest/config';

export default defineConfig({
  resolve: {
    alias: {
      // Dev-style TS-source resolution (no dist round-trip), mirroring
      // vite.config.ts — lib/ imports the SDK's standalone file entry.
      '@office-rs/rmark/file': fileURLToPath(
        new URL('../web-view/sdk/file.ts', import.meta.url),
      ),
    },
  },
  test: {
    environment: 'happy-dom',
    globals: false,
  },
});
