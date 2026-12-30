// Node-side golden digest reconciliation (spec §6.1, appendix C-8).
//
// Imports the wasm32 build of `rmark-wasm-digest` (--target nodejs) and
// recomputes every golden fixture's layout digest in both modes, comparing
// against the committed baselines byte-for-byte. A drift is a finding (a
// platform float path diverged), never a re-baseline — there is no
// --update flag on purpose.
//
// Usage:
//   node tools/digest-check.mjs
//     [--pkg crates/wasm-digest/pkg]     wasm-pack output dir
//     [--golden crates/layout/tests/golden]  fixtures/baseline/fonts root
//
// Exit codes: 0 = every digest matches; 1 = at least one mismatch.

import { readFileSync, readdirSync, existsSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';

function parseArgs(argv) {
  const opts = { pkg: 'crates/wasm-digest/pkg', golden: 'crates/layout/tests/golden' };
  for (let i = 0; i < argv.length; i += 2) {
    const key = argv[i];
    const value = argv[i + 1];
    if (key === '--pkg') opts.pkg = value;
    else if (key === '--golden') opts.golden = value;
    else throw new Error(`unknown argument ${key}`);
  }
  return opts;
}

const opts = parseArgs(process.argv.slice(2));
const pkgDir = resolve(opts.pkg);
const goldenDir = resolve(opts.golden);

const glue = join(pkgDir, 'rmark_wasm_digest.js');
const bg = join(pkgDir, 'rmark_wasm_digest_bg.wasm');
for (const file of [glue, bg]) {
  if (!existsSync(file)) throw new Error(`missing wasm pkg file: ${file} (run wasm-pack build --target nodejs)`);
}
const wasm = await import(pathToFileURL(glue).href);

const fontDir = join(goldenDir, 'fonts');
const sans = new Uint8Array(readFileSync(join(fontDir, 'NotoSans-golden.ttf')));
const cjk = new Uint8Array(readFileSync(join(fontDir, 'NotoSansCJKsc-golden.otf')));

const fixtureDir = join(goldenDir, 'fixtures');
const fixtures = readdirSync(fixtureDir)
  .filter((name) => name.endsWith('.md'))
  .map((name) => name.slice(0, -'.md'.length))
  .sort();

function baselineHexes(name) {
  const text = readFileSync(join(goldenDir, 'baseline', `${name}.txt`), 'utf8');
  const lines = Object.fromEntries(
    text
      .split('\n')
      .map((line) => line.trim())
      .filter(Boolean)
      .map((line) => {
        const [key, value] = line.split(' ');
        return [key, value];
      }),
  );
  if (!lines.rendered || !lines.source) throw new Error(`baseline ${name}: missing rendered/source line`);
  return { rendered: lines.rendered, source: lines.source };
}

console.log(`rmark-wasm-digest ${wasm.version()} — ${fixtures.length} fixture(s) × 2 modes, width 800`);
let failures = 0;
for (const name of fixtures) {
  const text = readFileSync(join(fixtureDir, `${name}.md`), 'utf8');
  const want = baselineHexes(name);
  const got = {
    rendered: wasm.digest(text, 0, sans, cjk, 800.0),
    source: wasm.digest(text, 1, sans, cjk, 800.0),
  };
  for (const mode of ['rendered', 'source']) {
    const ok = got[mode] === want[mode];
    if (!ok) failures += 1;
    console.log(`${ok ? 'PASS' : 'FAIL'} ${name} ${mode} got ${got[mode]} want ${want[mode]}`);
  }
}

if (failures > 0) {
  console.log(`digest-check: ${failures} MISMATCH(ES) — platform float finding, do not re-baseline`);
  process.exit(1);
}
console.log('digest-check: all digests match');
