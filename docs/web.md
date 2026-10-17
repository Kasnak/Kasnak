# Kasnak Web (lite edition)

Owner: **web team** (`crates/kasnak-wasm`, `packages/engine-wasm`, `apps/web`, this file).
Product scope: PLAN.md §10. Contracts: `docs/contracts.md` (EngineApi, binary stitch buffer).

Kasnak Web is the same React UI (`@kasnak/ui` → `KasnakApp`) running on the Rust engine compiled
to WebAssembly. There is no server: the build is a static site that works offline as a PWA.

## Architecture

```
 main thread                                         module Web Worker
 ┌─────────────────────────────────────┐             ┌──────────────────────────────────────┐
 │ apps/web  (Vite, React 19)          │             │ packages/engine-wasm/src/worker.ts   │
 │   KasnakApp(engine)  | ?bench page  │             │   wasm-bindgen glue (pkg/)           │
 │        │ EngineApi                  │  postMessage│   WasmEngine (crates/kasnak-wasm)    │
 │ @kasnak/engine-wasm  client.ts ─────┼────────────►│     EngineCore → kasnak_engine::Engine│
 │   createWasmEngine() → EngineApi    │◄────────────┼─  results (binary = transferred)     │
 │   createWebHost()   → HostApi       │             └──────────────────────────────────────┘
 │     <input type=file>, download /   │
 │     showSaveFilePicker, localStorage│
 │     IndexedDB autosave, Web Locks   │
 └─────────────────────────────────────┘
```

- **`crates/kasnak-wasm`** (`cdylib`): one `WasmEngine` handle with one method per EngineApi
  engine call (camelCase in JS). Structured data crosses as **JSON strings** (serde JSON of the
  Rust types, mirrored by `packages/engine-api/src/types.ts`), binary data as `Uint8Array`.
  All logic lives in `EngineCore` (plain Rust, unit-tested natively); the wasm-bindgen layer only
  converts errors. Errors are JS `Error`s whose `name` is the kind: `LimitError`, `ParseError`,
  `InvalidInputError`, `UnsupportedError`, `NotImplementedError`, `IoError`, `EngineError`.
- **`packages/engine-wasm`**: `createWasmEngine(options?) → Promise<WasmEngineApi>` (an
  `EngineApi` plus `version`, `dispose()`, `debugCrash()`), the worker, the web `HostApi`
  (`createWebHost()`), `WEB_FEATURES`, the pattern-frame codec and the wasm build script.
- **`apps/web`**: Vite app (port 5173) rendering `KasnakApp`; `?bench` shows the engine test
  bench (every EngineApi call, Canvas 2D stitch preview, hit testing, files, autosave/recovery).
  Dev builds expose the engine as `window.__kasnak` for the console and browser tests.

## Worker protocol (`packages/engine-wasm/src/protocol.ts`)

| direction | message |
|---|---|
| main → worker | `{ type: 'init', limits: { maxStitches, maxObjects } }` (first message) |
| main → worker | `{ id, method, args }` — `method` ∈ `WorkerMethods` (typed args/results) |
| worker → main | `{ type: 'ready', version }` / `{ type: 'init-error', message }` |
| worker → main | `{ id, ok: true, result }` / `{ id, ok: false, error: { name, message, fatal } }` |

- Calls are processed **strictly in order** (a promise queue in the worker; init first).
- JSON is stringified/parsed **in the worker**; the main thread only structured-clones objects.
- **Binary results are transferred** (`ArrayBuffer` of `objectStitches`, `PatternData.buffer`,
  the `Uint8Array`s of `saveKas` / `exportMachine` / `renderPng`). Binary *arguments*
  (`openFile` bytes) are copied, so callers keep their buffers.
- Catalogs (`machines`, `fabrics`, `threadCharts`, `fonts`) are fetched once and cached.
- `autoDigitize` rejects immediately with `UnsupportedError` (not in the web edition).

### Pattern frame

`WasmEngine.pattern()` / `previewPattern()` return one buffer so a pattern is a single copy out of
wasm memory (all little-endian):

```
0  u32 magic "KPAT"   4 u32 version (1)   8 u32 revision lo   12 u32 revision hi
16 u32 command count N   20 u32 threads-JSON length T
24 N×12 bytes stitch buffer (docs/contracts.md)   then T bytes UTF-8 JSON Thread[]
```

The worker decodes it (`decodePatternFrame`) into `PatternData { revision, buffer, threads }`.
`previewPattern` frames carry the *current* revision (the document is unchanged).

### Crashes

wasm32 aborts on panic. The panic hook stores the message (`lastPanic()`) and logs it. The worker
marks itself dead and answers the failing call with `EngineCrashedError` (`fatal: true`); the
client rejects all pending calls, terminates the worker, starts a new one and restores the
document, escalating when crashes repeat within 60 s (so a document that crashes the engine
cannot cause a restart loop):

1. **live**: the last `Design` the UI read with `design()` (the UI reads it after every change,
   so nothing or almost nothing is lost), loaded with the internal `loadDesign` worker call
   (no history, no limits). The autosave is then refreshed from it (`saveKas` → `host.autosave`).
2. **autosave**: this tab's last autosave (`WebHost.currentAutosave()`).
3. **empty** design.

Then `options.onRestart(RestartInfo)` reports `{ restored, source: 'live' | 'autosave' | null,
savedAt, crashes, error }`. History is gone and the revision restarts at 1.

`apps/web` (QA bug B6) then **remounts `KasnakApp`** (React `key`) so its store reloads the
document, and shows a non-blocking, dismissable notice in the UI language (setting
`ui.language`, else the browser language; EN/TR), e.g. "The engine restarted after an error. Your
work was restored as it was at 11:42:55. Changes since then may be lost. Undo history was
cleared." For the remounted instance the host suppresses, once, the recovery dialog and the
default-machine step of the UI's `init()` (they must not run on a restored document). The UI's
view (zoom, selection, file name) resets and the restored document counts as unsaved-clean;
a UI hook to resync in place is requested from the PM. `engine.debugCrash()` triggers this path
on purpose (tested in the browser and in `client.test.ts`).

## Web HostApi (`packages/engine-wasm/src/host.ts`)

| call | web behaviour |
|---|---|
| `openFile` | hidden `<input type=file accept=…>`; `cancel` event (and a focus fallback) → `null` |
| `saveFile` | `showSaveFilePicker` when available (AbortError → `null`; other errors fall back), else a download via `<a download>`; `path` is ignored |
| `loadSetting` / `saveSetting` | `localStorage` key `kasnak:setting:<key>`, JSON; every access in try/catch; `null` removes |
| `autosave` | IndexedDB `kasnak-web` / store `autosave`, one record per tab session (`{ session, name, savedAt, bytes }`); localStorage (base64) fallback when IndexedDB is unavailable |
| `takeRecovery` | newest autosave of a session that is **no longer open** (open tabs hold a Web Lock `kasnak-session:<id>`); it is adopted as this tab's autosave so it is offered once; orphans older than 30 days are dropped |
| `clearRecovery` | deletes this tab's autosave |
| `openUrl` | `window.open(url, '_blank', 'noopener,noreferrer')`; only http(s)/mailto |

Closing a tab with unsaved changes counts as "not closed cleanly": the next visit offers recovery
unless the UI called `clearRecovery()` after a save.

## Features and limits

`WEB_FEATURES`: `ai`, `autoDigitize`, `systemFonts`, `realisticRender`, `advancedStitches`,
`productionSheet` all `false`; `maxStitches: 30000`, `maxObjects: 50`; `ai: null`. Override with
`createWasmEngine({ features: { maxStitches: null } })` (tests, kiosk builds).

Limits are a product choice, not copy protection (PLAN.md §10). The UI hides what is missing;
the adapter enforces only what the UI cannot know in advance:

- **Files always open** (`openFile` of `.kas`, machine files, SVG): viewing and converting is a
  lite feature, so a 60k-stitch DST opens, renders and exports.
- **`apply` refuses growth beyond a limit** with `LimitError` and leaves the document untouched:
  a command that adds objects so the count exceeds 50, or that changes objects/settings so the
  planned stitch count exceeds 30,000 *and* grows. Designs already over a limit can still be
  edited if the change does not make them bigger (recolor, delete, reorder, meta).
  The stitch check plans a preview of the command (`Engine::preview_pattern`), so it costs one
  extra planning pass per object-changing `apply`.
- `validate()` adds `web_object_limit` / `web_stitch_limit` warnings (severity `warning`) when a
  design is over a limit. `fonts().system` is always empty.

## Build

Prerequisites: Rust with the `wasm32-unknown-unknown` target and the wasm-bindgen CLI matching
`Cargo.lock` exactly (`cargo install wasm-bindgen-cli --version 0.2.129`). binaryen `wasm-opt` is
optional (used when on PATH, `-Os`).

```
pnpm --filter @kasnak/engine-wasm build:wasm      # release wasm → packages/engine-wasm/pkg/
pnpm --filter @kasnak/engine-wasm build:wasm:dev  # dev profile (faster build, bigger, slower)
pnpm --filter @kasnak/web dev                     # rebuilds pkg/ if Rust sources are newer, then Vite on :5173
pnpm --filter @kasnak/web build                   # wasm + typecheck + static site in apps/web/dist
pnpm --filter @kasnak/web preview                 # serve dist on :4173
pnpm --filter @kasnak/engine-wasm test            # vitest (frame codec, host storage/recovery, crash restore chain)
cargo test -p kasnak-wasm                         # native tests of the binding logic
```

`scripts/build-wasm.mjs` runs `cargo build --release --target wasm32-unknown-unknown -p
kasnak-wasm` with `CARGO_TARGET_DIR=target-web`, `CARGO_BUILD_JOBS=4` and size settings passed
as env vars (the shared root `Cargo.toml` is untouched): `CARGO_PROFILE_RELEASE_OPT_LEVEL=s`
(override `KASNAK_WASM_OPT_LEVEL`), `LTO=fat`, `CODEGEN_UNITS=1`, `PANIC=abort`, `DEBUG=false`.
Then `wasm-bindgen --target web` into a scratch dir that is copied over `pkg/` only on success.
`--if-stale` (used by `dev`) skips the build when `pkg/` is newer than every engine-chain source
(`crates/*` except `kasnak-ai`/`kasnak-cli`, `assets/`, `Cargo.*`) and keeps the old `pkg/` if
the build fails (another team mid-edit). Sizes go to `pkg/build-info.json`.

`pkg/` is git-ignored. The worker imports `../pkg/kasnak_wasm.js` behind a `@ts-ignore` and types
it with a hand-written interface, so `tsc` passes even before the first wasm build.

### Size (2026-10-17, fat LTO, no wasm-opt)

| opt-level | raw | gzip | brotli |
|---|---|---|---|
| `s` (default) | 3195 KiB | 844 KiB | 608 KiB |
| `z` | 3513 KiB | 815 KiB | 588 KiB |
| `3` | 2854 KiB | 888 KiB | 649 KiB |

All far below the 3 MB gzip budget (PLAN.md §13.2). `s` is the default: within 4 % of `z` after
compression while keeping more speed. `auto_digitize` is not exported, so the `image` crate is
dropped by the linker. The JS bundle is ~250 KiB raw / ~80 KiB gzip without `KasnakApp`.

## Bundling details (Vite)

- The worker is created with `new Worker(new URL('./worker.ts', import.meta.url), { type:
  'module' })`, so Vite bundles it in dev and build; `worker.format = 'es'` is required.
- The `.wasm` is imported with `?url` (hashed asset, never inlined) and passed to the glue's
  `init({ module_or_path })`; servers must send `application/wasm` for streaming compile (the
  glue falls back to `WebAssembly.instantiate` otherwise).
- `base: './'`: the site works under any path (e.g. `https://kasnak.org/app/`).
- Browser targets: Chrome/Edge 105+, Firefox 115+, Safari 16+ (module workers + wasm).

## PWA / hosting

- `public/manifest.webmanifest` + icons (the desktop team's original hoop icon, resized; maskable
  variant padded to the safe zone).
- `sw.js` is generated at build time (`vite.config.ts` plugin) with the list of every build
  output: install precaches the shell, JS, CSS, worker, `.wasm`, manifest and icons; navigation
  is network-first (new deployments show up immediately online) with the cached shell offline;
  other same-origin GETs are cache-first. Old `kasnak-web-<hash>` caches are deleted on
  activate. Registered only in production builds.
- Hosting: any static host (GitHub Pages, Netlify, nginx). Serve `.wasm` as `application/wasm`;
  cache `assets/*` forever (hashed names), `index.html` and `sw.js` with `no-cache`.

## Known gaps / TODO

- No file handling for the installed PWA (`file_handlers` + `launchQueue`) yet.
- The stitch-limit check plans the design twice per object-changing `apply`; fine for lite
  designs, could reuse the engine's object cache once `preview_pattern` does.
- `openFile` on the web reads the whole file into memory (no size cap beyond the engine's own).
- After a crash restart the undo history is lost and KasnakApp is remounted (view, selection and file name reset) until the UI can resync in place.
