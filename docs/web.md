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
| main → worker | `{ id, doc, method, args }` — `doc` = document id, `method` ∈ `WorkerMethods` (typed args/results) |
| worker → main | `{ type: 'ready', version }` / `{ type: 'init-error', message }` |
| worker → main | `{ id, ok: true, result }` / `{ id, ok: false, error: { name, message, fatal } }` |

- Calls are processed **strictly in order** (a promise queue in the worker; init first).
- JSON is stringified/parsed **in the worker**; the main thread only structured-clones objects.
  Exception: the shaping calls (`geometry*`) send paths as **JSON text** both ways (`Json<T>` in
  `protocol.ts`): a string crosses `postMessage` as one copy, while a 2,000-node path object
  costs ~3 ms of structured cloning on each thread; stringify (0.4 ms) + parse (1.2 ms) on the
  main thread are cheaper than the clone they replace.
- **Binary results are transferred** (`ArrayBuffer` of `objectStitches`, `PatternData.buffer`,
  `DensityGrid.layers`, the `Uint8Array`s of `saveKas` / `exportMachine` / `renderPng` / `report` / `exportVector`).
  Binary *arguments* (`openFile` bytes) are copied, so callers keep their buffers.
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

Then `onDocumentChanged` listeners get `{ revision, source: 'engine-restart', label: 'live' |
'autosave' | null }` and `options.onRestart(RestartInfo)` reports `{ restored, source, savedAt,
crashes, error, uiNotified }`. History is gone and the revision restarts at 1.

The UI (`@kasnak/ui` controller) and the `?bench` page subscribe to `onDocumentChanged`: they
re-read the document in place (view and file name kept, marked unsaved) and the UI shows its
own translated restart notice (QA bug B6). `apps/web` only logs `onRestart`.
`engine.debugCrash()` triggers this path on purpose (tested in the browser and in
`client.test.ts`).

## WebMCP: AI agents in the browser (PLAN.md D-32)

Kasnak Web offers the shared agent tool set (`crates/kasnak-tools`, the same tools as the desktop
MCP server and the in-app assistant) to AI agents running in the browser, through **WebMCP**.
It is **off by default**; the user turns it on in Settings (`engine.mcp.setEnabled(true)`, saved
as the host setting `mcp.enabled` and re-applied on the next visit).

- **Engine side** (`crates/kasnak-wasm/src/tools.rs`): `toolDefinitions({ vision })` returns
  `ToolDef[]` with `files: false` (no file-system tools; export tools return base64);
  `callTool(name, args, selection, options)` returns `{ text, image_png_base64?, command?, changes,
  changed, label, revision }`. A **mutating tool is one undo step**: it first runs on a scratch
  copy and the command it reports must pass the web limit check (`LimitError` otherwise, nothing
  applied); then it runs on the live engine, applying that one command (undo/redo tools move
  through history instead). `changed` = the revision moved (so undo/redo count), `label` = the
  command's undo label, else the tool title. Read-only tools run once, on the live engine.
  Unknown tools fail with a message listing the available ones.
- **Adapter** (`packages/engine-wasm/src/mcp.ts`, `engine.mcp: McpApi`): when enabled and a model
  context exists, every tool is registered with `name`, `title`, `description`, `inputSchema` and
  `annotations` (`readOnlyHint`, `destructiveHint`), plus a read-only `kasnak_guide` tool that
  returns the agent guide (`kasnak-tools::instructions`; WebMCP has no server instructions).
  `execute(input)` calls the worker and returns MCP content: a text part (result + change lines)
  and an `image` part (`image/png`, base64) for previews. Errors (bad arguments, limits) come back
  as `isError: true` text so the agent sees the message. After a mutating call the adapter emits
  `onDocumentChanged({ revision, source: 'mcp', label })` whenever the revision moved; the UI
  re-reads the document and offers Undo. Calls
  made by agents are listed in `status().activity` (newest first, max 50). The selection passed
  to tools is empty (agents address objects by id).
- **API detection** (the standard is still moving): `document.modelContext.registerTool(tool,
  { signal })` (current draft; unregister = abort), `navigator.modelContext.registerTool(tool)`
  (Chrome preview; an `{ unregister() }` result is used when returned), and the older
  `provideContext({ tools })` / `clearContext()` (MCP-B style polyfills). `status().available`
  says whether one was found; `enabled` means "tools are registered" (false while unavailable,
  but the saved choice applies when it becomes available). `regenerateToken()` is a no-op.

**Trying it:** use a browser with WebMCP, e.g. Chrome Canary 146+ with the "WebMCP for testing"
flag (`chrome://flags`, then relaunch), or a WebMCP polyfill/extension (MCP-B). Open Kasnak Web
over https or `localhost`, turn on "AI apps (MCP)" in Settings, then ask the browser's agent to
"use the Kasnak tools to add a satin circle" — or, in dev builds, inspect from the console:
`await __kasnak.mcp.setEnabled(true)`, `await __kasnak.mcp.status()`.

## Web HostApi (`packages/engine-wasm/src/host.ts`)

| call | web behaviour |
|---|---|
| `openFile` | hidden `<input type=file accept=…>`; `cancel` event (and a focus fallback) → `null` |
| `saveFile` | `showSaveFilePicker` when available (AbortError → `null`; other errors fall back), else a download via `<a download>`; `path` is ignored |
| `loadSetting` / `saveSetting` | `localStorage` key `kasnak:setting:<key>`, JSON; every access in try/catch; `null` removes |
| `autosave(name, kas, docKey?)` | IndexedDB `kasnak-web` / store `autosave`, one record per (page session, document): key `<session>|<docKey>`, or `<session>` for the single legacy autosave without `docKey` (`{ session: key, owner, docKey, name, savedAt, bytes }`); localStorage (base64) fallback when IndexedDB is unavailable |
| `takeRecoveries()` | every autosave of sessions that are **no longer open** (open pages hold a Web Lock `kasnak-session:<id>`), newest first, each with its `docKey` (legacy records get `recovered-<session>`); they are adopted by this page so each is offered once; orphans older than 30 days are dropped |
| `takeRecovery()` | the newest of those, adopted as this page's legacy autosave |
| `clearRecovery(docKey?)` | deletes this page's autosave of `docKey` (or the legacy one) |
| `onOpenFiles` | only when the browser has the PWA File Handling API: files the OS opens with the installed app (`file_handlers` in the manifest, `launch_handler: focus-existing`) via `window.launchQueue`; files that arrive before a listener subscribes are kept for it |
| `openUrl` | `window.open(url, '_blank', 'noopener,noreferrer')`; only http(s)/mailto |

Closing a page with unsaved changes counts as "not closed cleanly": the next visit offers recovery
unless the UI called `clearRecovery(docKey)` after a save.

## Documents / tabs (D-39)

`createWasmEngine()` returns the EngineApi of the first document; `createDocument()` adds one.
All documents share one worker, the host, WebMCP and the catalogs; each has its own engine in
the worker (`createDoc` / `closeDoc` protocol calls; every request carries `doc`), its own undo
history, its own web limits (50 objects / 30,000 stitches **per document**), its own
`onDocumentChanged` listeners and its own crash-restore cache. `documentId` (a UUID) is the
autosave `docKey`. `activate()` marks the active tab: WebMCP tool calls and their
`{ source: 'mcp' }` events go to it (before any `activate()`, the first open document).
`closeDocument()` frees the engine; the last open document cannot be closed. `dispose()` tears
down the whole session (all documents, WebMCP registrations, worker).

`listDocuments()` returns the documents open in **this page's worker session**, active first,
then in opening order. A page reload starts a new worker with one empty document, so tabs of the
previous page come back through `host.takeRecoveries()` (per-document autosaves), not through
`listDocuments()`. `setSelection(ids)` stores the UI selection per document; WebMCP tool calls
pass the active document's selection to kasnak-tools as `selection` ("this object").

A crash kills every engine (one wasm instance): the restart recreates **every open document**
under its id, restores each (live → its autosave → empty; the first document also accepts the
legacy autosave) and reports per document (`onRestart` with `documentId`, `engine-restart`
event to that document's listeners).

## Backdrop assets and EMB preview (D-36, D-34)

- `putAsset(bytes, fileName)` stores a tracing image (PNG/JPEG/WebP/BMP/GIF, ≤ 25 MB, checked in
  the adapter before the bytes are copied into wasm memory) and returns its content-addressed
  name; `getAsset(name)` returns the bytes. The adapter keeps a ≤ 25 MB main-thread copy of
  recently used assets so a crash restore of the live document can put the backdrop back.
- `readEmb(bytes)` returns `{ title, author, subject, comments, previewJpeg }` (vendor design
  data is never read). The worker frames it as `u32` JSON length + JSON + JPEG.
- `digitizeBackdropRegion` is not offered on the web (no image pipeline in the `.wasm`).

## Geometry and density map (waves K1 / K2, D-46)

- `engine.geometry` (`GeometryApi`: `outline`, `boolean`, `offset`, `simplify`, `breakApart`,
  `divide`, `knife`) → worker methods `geometryOutline`, `geometryBoolean`, `geometryOffset`,
  `geometrySimplify`, `geometryBreakApart`, `geometryDivide`, `geometryKnife` →
  `WasmEngine.geometry*` (`crates/kasnak-wasm/src/shaping.rs` → `kasnak_engine::shaping` /
  `Engine::outline_of`). Pure: only `outline` reads the document; nothing changes (the UI applies
  results with `apply`, which keeps the web limits). Paths travel as JSON text from the client to
  the wasm and back (the worker does not touch them); `op` / `join` as plain names (`join`
  empty = round). Numbers are passed as JS numbers, so `NaN` reaches the
  engine and comes back as its own `InvalidInputError` message; unknown `op` / `join` names and
  malformed paths are `ParseError`s.
- `engine.densityGrid(cell)` → worker `densityGrid` → `WasmEngine.densityGrid` returns a frame
  `u32 LE header length | JSON {origin, cell, cols, rows} | cols × rows layer bytes`; the worker
  decodes it (`decodeDensityFrame`) and **transfers** `layers` (a standalone `Uint8Array`).
- `previewColors` is **not** offered (no image dialog in the lite edition, D-23; it would pull the
  image pipeline into the `.wasm`). The UI hides it by presence.
- Tested natively (`cargo test -p kasnak-wasm`: `k1_k2::*`, incl. a pass-through test of every
  K1/K2 command and field through `apply` → `design()` → `loadDesign` → `.kas`) and in
  `client.test.ts` / `frame.test.ts`.

### Performance (D-47, measured 2026-10-18)

Full round trips `UI thread → client → worker → wasm → worker → UI thread`, measured in the dev
page (`window.__kasnak`, release `.wasm`, Chromium, shared dev machine under build load);
2,000-node closed paths, B a 0.75× copy shifted 25 mm:

| call | smooth circle | 8-petal flower | saw-tooth (sharp corner at every node) |
|---|---|---|---|
| boolean union / subtract | 8.5 / 8.9 ms | 10.0 / 10.6 ms | 15.9 / 15.4 ms |
| offset +1 mm round / −1 mm miter | 5.5 / 5.2 ms | 6.2 / 6.2 ms | 57 / 52 ms |
| simplify 0.1 mm | 23 ms | 26 ms | 28 ms |
| break apart | 6.9 ms | 6.0 ms | 8.3 ms |
| divide 0.3 mm | 13.7 ms | 15.0 ms | 48 ms |
| knife 0.3 mm | 14.4 ms | 15.7 ms | 29 ms |
| outline of 72 squares | 1.1 ms | | |

Typical shapes are well under the 50 ms budget; the saw-tooth worst case is engine time
(offset joins at 2,000 sharp corners). Sending paths as JSON text instead of objects halved the
adapter overhead (break apart of a 2,000-node circle: 14.5 → 6.9 ms; the same call straight on a
main-thread `WasmEngine` takes 6.0 ms).

`densityGrid` on a 51,228-stitch design (72 imported fills): 14.7 ms at 1 mm (the UI's cell),
22 ms at 0.5 mm; the first call after planning 22 ms (planning itself, via `stats()`, 79 ms).

## Wave K3: reports, vector files, thread charts, import options (D-49…D-53)

| EngineApi | worker method | `WasmEngine` |
|---|---|---|
| `openFile(name, bytes, options?)` | `openFile` (+ `MachineImportOptions`) | `openFile(name, bytes, optionsJson)` → `import_file_with` |
| `exportMachine(format, options?)` | `exportMachine` (+ `ExportOptions`) | `exportMachine(format, optionsJson)` → `export_with` (colorway) |
| `renderPng({colorway})` | `renderPng` | unchanged (`RenderOptions.colorway`) |
| `report(request)` | `report(requestJson, logo, mockup)` | `report(request, logo, mockup)` → `Engine::report` |
| `exportVector(options)` | `exportVector` | SVG / DXF bytes |
| `importVector(name, bytes, options)` | `importVector` | PDF / AI / DXF / SVG → `ObjectId[]` |
| `setUserCharts(charts)` | `setUserCharts` | session-wide in the worker (see below) |
| `lastImportReport()` / `parseThreadChart(name, bytes)` / `conversionTable(from, to)` | same | JSON |
| `upgradeDefaults()` | `upgradeDefaults` | one undo step; `LimitError` when it would grow the design over the stitch limit |

- The report's `logo` / `mockup_png` are taken out of the request on the main thread and sent as
  `Uint8Array`s next to the request JSON; PDFs and vector files come back as transferred bytes.
- **User charts are session-wide**: the worker keeps the last `setUserCharts` list, gives it to
  every engine (also documents created later) and the client re-sends it to a restarted worker.
  The UI only sends the charts to the current tab.
- Vector imports and opened files are not limited (viewing and converting stay lite features);
  `apply` keeps refusing growth beyond the limits.
- **Scratch documents**: a document becomes a tab when activated (the first one always is);
  `listDocuments()` lists tabs only and the WebMCP target falls back to a tab, never to an import
  preview the UI has not closed yet.
- Not on the web: `HostApi.library`, `removableDrives`, `writeFile`, `revealPath`, `pickFolder`,
  `ai.suggestRegions` (desktop host services, D-52), `previewColors` (D-23).
- **Measured** in the dev page (release `.wasm`, Chromium, round trips through the worker): a
  51,313-stitch design (72 fills) — worksheet PDF 130 ms, approval sheet 142 ms, placement print
  84 ms, SVG of the stitch lines 76 ms; a 17k-stitch design — worksheet with a logo 101 ms
  (116 KB), SVG outlines 0.5 ms, DXF stitch lines 35 ms.
- **Size**: the K3 engine alone (machine-file options, TAP / SEW / U01, PDF / DXF readers through
  `openFile`, colorways) took the `.wasm` from 1,606 to 1,736 KiB gzip; the K3 exports add
  218 KiB, of which `report` (kasnak-report: PDF writer, font subsetting, PNG decoding, two
  ~25 KB fonts) is about 169 KiB. Total **1,955 KiB gzip** (65 % of the 3 MB budget), so every K3
  call stays on the web.

## Waves K4 / K5 (D-54…D-61)

- Worker methods `fontInfo`, `textToObjects`, `glyphLayout`, `exportRoster`, `exportHoopings`,
  `hoopingPlan`, `hoopingPattern`, `splitObjectAt`, `batchApplique`, `builtinMotifs` (asked once per
  session), `motifFromObject` → `WasmEngine` methods of the same names (`crates/kasnak-wasm/src/k45.rs`).
  File lists come back as one frame (`u32 header length | {files: [{name, length}]} | bytes`) that the
  worker splits into `NamedFile`s with their own transferred buffers; `hoopingPattern` uses the
  pattern frame.
- `putAsset` takes fonts too (D-55): `.kasfont`, TrueType, OpenType (magic bytes or extension) →
  `Engine::put_font_asset`, so TrueType / OpenType files can be embedded on the web.
- `convertFont` (LT-04): converted in the worker (a 24 KB TrueType file in ~2.3 s); the result is a
  frame `{name, notes}` + `.kasfont` bytes, transferred. (Left out for a day for size; back since the
  D-63 cut, see "Size".)
- Changes that add objects or stitches (`textToObjects`, `splitObjectAt`, `batchApplique`) keep the web
  lite limits: when the result grows the design over a limit it is undone, `LimitError` is returned and
  `redo` refuses to bring it back (`EngineCore::guarded`).
- Lace warnings (`lace_island`, `lace_one_direction`) pass through `validate()` unchanged (tested).
- Measured in the dev page (release `.wasm`, Chromium, through the worker): roster export of 3 names
  21 ms (one file each) / 19 ms (combined), `glyphLayout` 5 ms, `hoopingPlan` with a preview hooping
  3 ms; a TrueType font and a `.kasfont` embedded through `putAsset` and used by `fontInfo`.

## Personalisation mode (LT-23, `?personalise`)

A simple screen for a shop counter or an end user, in `apps/web/src/personalise/` (reuses the engine,
`@kasnak/renderer` and the `@kasnak/ui` stylesheet; nothing in `packages/ui` changed). Open
`./?personalise` (also a PWA shortcut, "Personalise names").

1. **Open a design** (`.kas`, button or drop), one of **My templates** — the designs saved with
   "Save as template…" in the editor (host setting `ui.templates`, read only) — or come from the
   editor: File ▸ *Personalise names…* calls `HostApi.openPersonalise(kas, name)`, which opens
   `?personalise&design=<id>` in a **new tab** (the editor keeps its document) with the design waiting
   under that one-time random id: in localStorage when it fits (≤ 3 M base64 characters, written
   synchronously *before* the tab opens), else in IndexedDB (`kasnak-web-handover`, written right
   after). The page takes it once (waits up to 5 s for it, then deletes it), opens it at once and
   drops the id from the URL; a reload shows the start screen. Leftovers are cleared after a day. A
   blocked pop-up is reported ("Allow pop-ups for Kasnak…"). Code: `packages/engine-wasm/src/handover.ts`.
2. **Name fields** are the text objects with a `placeholder` (column name). A design without fields
   offers *Use its texts as name fields* (one undo step: `Name`, `Name 2`, …).
3. **Names**: a grid with one column per field (plus the roster's own columns). Type (Enter moves down
   and adds a row at the end), paste a list (one name per line; tab / `;` / `,` separated columns;
   a first line naming fields maps the columns; quotes and a byte-order mark are handled) or import a
   CSV / TXT file. The list is stored in the design (`set_roster`) 400 ms after the last edit; empty rows
   are not stored.
4. **Live preview** of the selected name (flat stitches on the fabric colour) with its **stitch count
   and sewing time**; every name's numbers fill the grid in the background, with totals. Numbers come
   from a scratch document (`createDocument`, never a tab): apply the name, `stats()` + `pattern()`,
   undo — about 17 ms per name. A name over the web limits shows "Too large for Kasnak Web".
5. **Export**: the machine's formats first (writable ones only), *One file per name* or *One file, stop
   between names* → `exportRoster`; one file goes through the save dialog / download, several as one ZIP
   (stored entries, CRC-32, UTF-8 names; repeated names get " (2)").

English and Turkish (follows the editor's `ui.language`, else the browser; a button switches), light /
dark (the editor's `ui.theme`, else the system). Tests: `apps/web/src/personalise/personalise.test.ts`
(`pnpm --filter @kasnak/web test`: model, ZIP, session against a fake engine). Checked in a browser
(own dev server on port 5199): template → paste three names → preview, grid numbers and totals →
`exportRoster`.

## Features and limits

`WEB_FEATURES`: `ai`, `autoDigitize`, `systemFonts`, `realisticRender`, `advancedStitches`,
`productionSheet` all `false`; `maxStitches: 30000`, `maxObjects: 50`; `ai: null`. Override with
`createWasmEngine({ features: { maxStitches: null } })` (tests, kiosk builds). Optional EngineApi
members are offered by presence: `geometry` and `densityGrid` yes; `previewColors`,
`digitizeBackdropRegion` no.

Limits are a product choice, not copy protection (PLAN.md §10). The UI hides what is missing;
the adapter enforces only what the UI cannot know in advance:

- **Files always open** (`openFile` of `.kas`, machine files, SVG), so a 60k-stitch DST opens and renders. The
  export dialog refuses a design over 30,000 stitches and offers the desktop app.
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
`Cargo.lock` exactly (`cargo install wasm-bindgen-cli --version 0.2.129`). binaryen `wasm-opt` comes
from the npm package `binaryen` (devDependency; a `wasm-opt` on PATH or in `WASM_OPT` wins); the
build runs it with `-Os` (`KASNAK_WASM_OPT=-Oz|off|…`) and copies the built-in fonts to `pkg/fonts/`
(D-63).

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

Since then (`s`, no wasm-opt): 1,257 KiB gzip (2026-10-18 morning, pre-K1 engine); 1,606 KiB after
waves K1/K2 (the shaping engine was already linked through the kasnak-tools shaping tools, so the
`geometry*` / `densityGrid` exports add only glue); 1,955 KiB after wave K3; **2,945 KiB gzip
(3.02 MB) after waves K4 / K5** (2026-10-25) — over the budget read as decimal megabytes.

### D-63: the size cut (2026-10-25)

PLAN §13.2 asks for under 3 MB (decimal) gzip on first load; D-63 aims at ~2.6 MB for the `.wasm`
so later waves have room. Two cuts:

1. **Built-in fonts out of the `.wasm`.** kasnak-text has a feature `external-fonts`: without it
   (default: desktop, CLI, native tests) the eight converted `.kasfont` fonts are compiled in as before;
   with it they are registered at run time (`register_builtin_font`, `builtin_font_files`,
   `missing_builtin_fonts`). A *negative* feature on purpose: kasnak-text is reached through
   kasnak-engine and kasnak-tools with default features, so a default-on `bundled-fonts` could not
   be turned off for one build without editing those crates; and kasnak-wasm enables
   `external-fonts` only as a `wasm32` target dependency, so a workspace-wide native build keeps
   the fonts. `build-wasm.mjs` copies `crates/kasnak-text/assets/fonts/*.kasfont` to `pkg/fonts/`;
   the worker finds them with `import.meta.glob('../pkg/fonts/*.kasfont', { query: '?url' })` (hashed,
   separately cached assets, precached by the service worker like the rest), fetches them **in
   parallel with compiling the module**, registers them and only then reports ready
   (`src/fonts.ts`). A font that cannot be loaded or is broken fails the start with a readable
   error, so text never meets a missing built-in font.
   The **Chinese, Japanese and Korean fonts** (D-112, 0.5–3.9 MB each) are left out of that and of the service
   worker's precache. The engine notes a font a text asks for (`takeWantedFonts`); after the call the worker fetches and
   registers it, lays all text out again (`fontsLoaded`) and answers the call again, unless the call changes the document
   (`LargeFonts` in `src/fonts.ts`, `runWithFonts` in `src/worker.ts`). The service worker keeps the file for offline use.
   A failed fetch is tried again after 15 seconds; until then the text reports that its font is not loaded.
2. **binaryen `wasm-opt`** from the npm package `binaryen` (devDependency of engine-wasm; no
   system install). `-Os` and `-Oz` give the same size (2,414 / 2,417 KiB on the same input) and the
   same speed; `-Os` is kept (`KASNAK_WASM_OPT` overrides, `off` skips). It takes ~3 minutes.

| | `.wasm` gzip | fonts gzip |
|---|---|---|
| before (fonts compiled in, no wasm-opt) | 2,945 KiB | – |
| fonts out | 2,729 KiB | 219 KiB (8 files, 310 KiB raw) |
| fonts out + `wasm-opt -Os` | 2,414 KiB | 219 KiB |
| **final, with `convertFont` back** (2026-10-25) | **2,473 KiB = 2.53 MB** (6,467 KiB raw, 1,774 KiB brotli) | 219 KiB |

`convertFont` is back on the web (~55–75 KiB; the last rows also include other teams' engine changes made in between). First load of the editor (gzip, `apps/web` build):
`.wasm` 2.53 MB + fonts 0.22 MB + JS 0.63 MB + CSS 0.03 MB = **3.40 MB**; the personalisation
page adds a 16 KiB lazy chunk.

**Speed** (Node 24, release builds, median ms of 7–15 runs, generation + planning of one object;
the machine was shared with other builds, so ±3–5 % is noise): large fill 150 × 150 mm with two
holes (28k stitches), radial fill Ø 100 mm with holes (13k), script lettering line 20 mm (6.5k),
sans line (5.5k). Fonts out: unchanged (273 / 171 / 266 / 23 vs 275 / 173 / 266 / 23). `wasm-opt
-Os` vs no wasm-opt on the same build, two quiet runs: +2–4 % on the fills and the script line,
±0 on the sans line (`-Oz` the same). Later, noisier runs ranged from −5 % to +6 %. `-O2` / `-O3`
(+15–22 KiB) were not measurably faster.

## Bundling details (Vite)

- The worker is created with `new Worker(new URL('./worker.ts', import.meta.url), { type:
  'module' })`, so Vite bundles it in dev and build; `worker.format = 'es'` is required.
- The `.wasm` is imported with `?url` (hashed asset, never inlined) and passed to the glue's
  `init({ module_or_path })`; servers must send `application/wasm` for streaming compile (the
  glue falls back to `WebAssembly.instantiate` otherwise).
- `base: './'`: the site works under any path; it is published at `https://app.kasnak.org/`.
- Browser targets: Chrome/Edge 105+, Firefox 115+, Safari 16+ (module workers + wasm).

## PWA / hosting

- `public/manifest.webmanifest` + icons (the app icon, written by the desktop app's `scripts/icons.mjs`; the
  maskable variant has it at 72 % on its cloth colour).
- `sw.js` is generated at build time (`vite.config.ts` plugin) with the list of every build
  output: install precaches the shell, JS, CSS, worker, `.wasm`, manifest and icons; navigation
  is network-first (new deployments show up immediately online) with the cached shell offline;
  other same-origin GETs are cache-first. Old `kasnak-web-<hash>` caches are deleted on
  activate. Registered only in production builds.
- **Updates (D-108):** `Kasnak/app.kasnak.org` publishes `main` when its version changes: the
  last step of a release starts it (docs/desktop.md, Release), and a half-hourly check is the backup. `vite.config.ts` writes
  the version into `index.html`; `apps/web/src/updates.ts` reads it from the server (`cache: 'no-store'`, which
  `sw.js` lets through) and offers it with the D-104 button. Installing = `autosave(true)`, then a reload.
- **Autosave:** within 2 s of a change and when the page is hidden. `takeRecoveries()` marks the autosaves of the
  same browser tab (`sessionStorage`) as `reloaded`: the UI restores those without asking.
- **Visits (D-111):** on `app.kasnak.org` only, `apps/web/src/visits.ts` sends one request to GoatCounter when the page
  opens (path, the fixed title "Kasnak Web", referrer). Never use their script here: it sends the page title, which
  names the open design.
- Hosting: any static host works (GitHub Pages is used). Serve `.wasm` as `application/wasm`;
  cache `assets/*` forever (hashed names), `index.html` and `sw.js` with `no-cache`.

## Known gaps / TODO

- No file handling for the installed PWA (`file_handlers` + `launchQueue`) yet.
- The stitch-limit check plans the design twice per object-changing `apply`; fine for lite
  designs, could reuse the engine's object cache once `preview_pattern` does.
- `openFile` on the web reads the whole file into memory (no size cap beyond the engine's own).
- After a crash restart the undo history is lost (the document itself is restored).
- WebMCP tools always get an empty selection; no per-origin `exposedTo` restriction is set.
