#!/usr/bin/env node
// Build crates/kasnak-wasm for the browser and generate the JS glue into packages/engine-wasm/pkg/.
//
//   node scripts/build-wasm.mjs             release build, size-optimised (opt-level "s", fat LTO)
//   node scripts/build-wasm.mjs --dev       dev profile (faster to build, bigger and slower)
//   node scripts/build-wasm.mjs --if-stale  build only if pkg/ is missing or older than the Rust
//                                           sources; if the build fails but an older pkg/ exists,
//                                           warn and keep it (another team may be mid-edit)
//
// Environment (all optional):
//   KASNAK_WASM_TARGET_DIR   cargo target dir (default <repo>/target-web)
//   KASNAK_WASM_OPT_LEVEL    release opt-level override (default "s")
//   CARGO_BUILD_JOBS         parallel jobs (default 4)
//   WASM_BINDGEN             path of the wasm-bindgen CLI (default: on PATH or ~/.cargo/bin)
//   WASM_OPT                 path of binaryen wasm-opt; used when found (optional)
//
// Size settings are passed as CARGO_PROFILE_RELEASE_* env vars so the root Cargo.toml (shared by
// every team) is not touched.

import { spawnSync } from 'node:child_process';
import { copyFileSync, existsSync, mkdirSync, readdirSync, readFileSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { homedir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { brotliCompressSync, constants as zlibConstants, gzipSync } from 'node:zlib';

const here = dirname(fileURLToPath(import.meta.url));
const pkgRoot = resolve(here, '..');
const repo = resolve(pkgRoot, '..', '..');
const outDir = join(pkgRoot, 'pkg');
const dev = process.argv.includes('--dev');
const ifStale = process.argv.includes('--if-stale');
const targetDir = process.env.KASNAK_WASM_TARGET_DIR ?? join(repo, 'target-web');
const exe = process.platform === 'win32' ? '.exe' : '';
const wasmOut = join(outDir, 'kasnak_wasm_bg.wasm');
const glueOut = join(outDir, 'kasnak_wasm.js');

/** Crates that are not part of the wasm build (changes there never make pkg/ stale). */
const NOT_IN_WASM = new Set(['kasnak-ai', 'kasnak-cli']);

function newestMtime(path) {
  let st;
  try {
    st = statSync(path);
  } catch {
    return 0;
  }
  if (!st.isDirectory()) return st.mtimeMs;
  let newest = st.mtimeMs;
  for (const name of readdirSync(path)) {
    if (name === 'target' || name.startsWith('target-') || name === 'node_modules' || name.startsWith('.')) continue;
    newest = Math.max(newest, newestMtime(join(path, name)));
  }
  return newest;
}

function sourcesMtime() {
  let newest = Math.max(newestMtime(join(repo, 'Cargo.lock')), newestMtime(join(repo, 'Cargo.toml')));
  newest = Math.max(newest, newestMtime(join(repo, 'assets')));
  const crates = join(repo, 'crates');
  for (const name of readdirSync(crates)) {
    if (!NOT_IN_WASM.has(name)) newest = Math.max(newest, newestMtime(join(crates, name)));
  }
  return newest;
}

const havePkg = existsSync(wasmOut) && existsSync(glueOut);
if (ifStale && havePkg) {
  const built = Math.min(statSync(wasmOut).mtimeMs, statSync(glueOut).mtimeMs);
  if (built >= sourcesMtime()) {
    console.log('kasnak-wasm: pkg/ is up to date');
    process.exit(0);
  }
  console.log('kasnak-wasm: Rust sources changed since the last build; rebuilding');
}

function run(cmd, args, env = {}) {
  console.log(`> ${cmd} ${args.join(' ')}`);
  const r = spawnSync(cmd, args, { cwd: repo, stdio: 'inherit', env: { ...process.env, ...env } });
  if (r.error) throw r.error;
  if (r.status !== 0) {
    if (ifStale && havePkg) {
      console.warn(`\nWARNING: ${cmd} failed (exit ${r.status}); keeping the previous pkg/ build.`);
      process.exit(0);
    }
    console.error(`\n${cmd} failed with exit code ${r.status}`);
    process.exit(r.status ?? 1);
  }
}

function findTool(envVar, name) {
  const fromEnv = process.env[envVar];
  if (fromEnv) return fromEnv;
  const probe = spawnSync(name, ['--version'], { encoding: 'utf8' });
  if (!probe.error && probe.status === 0) return name;
  const cargoBin = join(process.env.CARGO_HOME ?? join(homedir(), '.cargo'), 'bin', name + exe);
  return existsSync(cargoBin) ? cargoBin : null;
}

/** wasm-bindgen version locked in Cargo.lock (the CLI must match it exactly). */
function lockedBindgenVersion() {
  const lock = readFileSync(join(repo, 'Cargo.lock'), 'utf8');
  const m = lock.match(/name = "wasm-bindgen"\r?\nversion = "([^"]+)"/);
  return m ? m[1] : null;
}

// ----- 1. cargo build -------------------------------------------------------------------------

const cargoEnv = {
  CARGO_TARGET_DIR: targetDir,
  CARGO_BUILD_JOBS: process.env.CARGO_BUILD_JOBS ?? '4',
};
if (!dev) {
  Object.assign(cargoEnv, {
    CARGO_PROFILE_RELEASE_OPT_LEVEL: process.env.KASNAK_WASM_OPT_LEVEL ?? 's',
    CARGO_PROFILE_RELEASE_LTO: 'fat',
    CARGO_PROFILE_RELEASE_CODEGEN_UNITS: '1',
    CARGO_PROFILE_RELEASE_PANIC: 'abort',
    CARGO_PROFILE_RELEASE_DEBUG: 'false',
    CARGO_PROFILE_RELEASE_INCREMENTAL: 'false',
  });
}
const cargoArgs = ['build', '--target', 'wasm32-unknown-unknown', '-p', 'kasnak-wasm'];
if (!dev) cargoArgs.push('--release');
run('cargo', cargoArgs, cargoEnv);

const wasmIn = join(targetDir, 'wasm32-unknown-unknown', dev ? 'debug' : 'release', 'kasnak_wasm.wasm');
if (!existsSync(wasmIn)) {
  console.error(`expected ${wasmIn} after cargo build`);
  process.exit(1);
}

// ----- 2. wasm-bindgen ------------------------------------------------------------------------

const locked = lockedBindgenVersion();
const bindgen = findTool('WASM_BINDGEN', 'wasm-bindgen');
if (!bindgen) {
  console.error(
    `wasm-bindgen CLI not found. Install it with:\n  cargo install wasm-bindgen-cli --version ${locked ?? '<see Cargo.lock>'}`,
  );
  process.exit(1);
}
const v = spawnSync(bindgen, ['--version'], { encoding: 'utf8' }).stdout?.trim() ?? '';
if (locked && !v.includes(locked)) {
  console.error(
    `wasm-bindgen CLI "${v}" does not match the crate version ${locked} in Cargo.lock.\n` +
      `  cargo install wasm-bindgen-cli --version ${locked} --force`,
  );
  process.exit(1);
}
// Generate into a scratch dir and copy over pkg/ only when everything succeeded, so a failed
// build never leaves a running dev server without an engine.
const tmpDir = join(pkgRoot, 'pkg.tmp');
rmSync(tmpDir, { recursive: true, force: true });
mkdirSync(tmpDir, { recursive: true });
run(bindgen, ['--target', 'web', '--out-dir', tmpDir, '--out-name', 'kasnak_wasm', wasmIn]);

// ----- 3. optional wasm-opt -------------------------------------------------------------------

const tmpWasm = join(tmpDir, 'kasnak_wasm_bg.wasm');
const wasmOpt = dev ? null : findTool('WASM_OPT', 'wasm-opt');
if (wasmOpt) {
  run(wasmOpt, ['-Os', '--enable-bulk-memory', '--enable-nontrapping-float-to-int', '--enable-sign-ext',
    '--enable-reference-types', '--enable-multivalue', '--enable-mutable-globals', tmpWasm, '-o', tmpWasm]);
} else if (!dev) {
  console.log('(wasm-opt not found: skipping binaryen optimisation; optional)');
}

mkdirSync(outDir, { recursive: true });
const fresh = new Set(readdirSync(tmpDir));
for (const name of readdirSync(outDir)) {
  if (!fresh.has(name) && name !== 'build-info.json') rmSync(join(outDir, name), { recursive: true, force: true });
}
// The glue last: its mtime marks a complete build for --if-stale.
for (const name of [...fresh].sort((a, b) => (a === 'kasnak_wasm.js') - (b === 'kasnak_wasm.js'))) {
  copyFileSync(join(tmpDir, name), join(outDir, name));
}
rmSync(tmpDir, { recursive: true, force: true });

// ----- 4. sizes -------------------------------------------------------------------------------

const bytes = readFileSync(wasmOut);
const gz = gzipSync(bytes, { level: 9 }).length;
const br = brotliCompressSync(bytes, { params: { [zlibConstants.BROTLI_PARAM_QUALITY]: 11 } }).length;
const kb = (n) => `${(n / 1024).toFixed(1)} KiB`;
const info = {
  profile: dev ? 'dev' : 'release',
  optLevel: dev ? null : cargoEnv.CARGO_PROFILE_RELEASE_OPT_LEVEL,
  wasmOpt: Boolean(wasmOpt),
  rawBytes: statSync(wasmOut).size,
  gzipBytes: gz,
  brotliBytes: br,
  builtAt: new Date().toISOString(),
};
writeFileSync(join(outDir, 'build-info.json'), JSON.stringify(info, null, 2) + '\n');
console.log(`\nkasnak_wasm_bg.wasm: ${kb(info.rawBytes)} raw, ${kb(gz)} gzip, ${kb(br)} brotli (${info.profile})`);
if (gz > 3 * 1024 * 1024) console.warn('WARNING: over the 3 MB gzip budget of PLAN.md §13.2');
