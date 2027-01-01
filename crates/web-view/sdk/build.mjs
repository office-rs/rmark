#!/usr/bin/env node

// Build @office-rs/rmark (spec §5.14, appendix C-5): two wasm-pack
// products (full + /view) + tsc + a dist/ assembly whose required files
// are validated before the build claims success. `--wasm` forces a
// wasm-pack rebuild; without it, existing sdk/wasm* dirs are reused.

import { execSync } from 'node:child_process';
import { cpSync, mkdirSync, rmSync, readdirSync, existsSync } from 'node:fs';
import { join, resolve } from 'node:path';

const sdkDir = resolve(import.meta.dirname);
const crateDir = resolve(sdkDir, '..');
const distDir = join(sdkDir, 'dist');

// The dist/ contract: both entries, the standalone ./file entry, the
// shared src/, the shared types, and BOTH wasm builds (js glue + d.ts +
// the binary). Only the imported entry's wasm reaches the network
// (spec §5.14) — both are on disk.
const REQUIRED_DIST_FILES = [
  'index.js',
  'index.d.ts',
  'index.view.js',
  'index.view.d.ts',
  'file.js',
  'file.d.ts',
  'types.js',
  'types.d.ts',
  'src/wasmTypes.js',
  'src/wasmTypes.d.ts',
  'src/loop.js',
  'src/loop.d.ts',
  'src/options.js',
  'src/options.d.ts',
  'src/fontFlow.js',
  'src/fontFlow.d.ts',
  'src/imageFlow.js',
  'src/imageFlow.d.ts',
  'src/exportFlow.js',
  'src/exportFlow.d.ts',
  'src/outline.js',
  'src/outline.d.ts',
  'src/core.js',
  'src/core.d.ts',
  'src/editorApi.js',
  'src/editorApi.d.ts',
  'wasm/rmark_web_view.js',
  'wasm/rmark_web_view.d.ts',
  'wasm/rmark_web_view_bg.wasm',
  'wasm-view/rmark_web_view.js',
  'wasm-view/rmark_web_view.d.ts',
  'wasm-view/rmark_web_view_bg.wasm',
];

function run(cmd, cwd) {
  console.log(`> ${cmd}`);
  execSync(cmd, { cwd, stdio: 'inherit' });
}

function buildWasm(outDir, extraFlags) {
  const target = `sdk/${outDir}`;
  if (!existsSync(join(sdkDir, outDir)) || process.argv.includes('--wasm')) {
    // --profile release-wasm: the root Cargo.toml size-gate profile —
    // keep in sync with the build:wasm* npm scripts.
    run(
      `wasm-pack build --target web --out-dir ${target} --profile release-wasm ${extraFlags}`,
      crateDir,
    );
  } else {
    console.log(`> skip wasm-pack (sdk/${outDir} exists; pass --wasm to force)`);
  }
}

// 1+2. Both wasm builds. The /view build is --no-default-features (spec
//      §5.14); phase 1 has no editing feature yet, so the two artifacts
//      are content-identical — the dual entry ships from day one so the
//      shape (and the size ratchet's second line) is real.
buildWasm('wasm', '');
buildWasm('wasm-view', '--no-default-features');

// 3. Clean dist/
if (existsSync(distDir)) rmSync(distDir, { recursive: true });

// 4. Compile TypeScript
run('npx tsc', sdkDir);

// 5. Copy wasm artifacts into dist/
for (const dir of ['wasm', 'wasm-view']) {
  mkdirSync(join(distDir, dir), { recursive: true });
  const files = readdirSync(join(sdkDir, dir)).filter((f) =>
    f.startsWith('rmark_web_view'),
  );
  for (const f of files) {
    cpSync(join(sdkDir, dir, f), join(distDir, dir, f));
    console.log(`  copied ${dir}/${f}`);
  }
}

// 6. Validate
const missing = REQUIRED_DIST_FILES.filter((f) => !existsSync(join(distDir, f)));
if (missing.length > 0) {
  console.error('Missing expected files in dist/:');
  missing.forEach((f) => console.error(`  - ${f}`));
  process.exit(1);
}

console.log(`\nBuild complete. ${REQUIRED_DIST_FILES.length} required files verified in dist/.`);
