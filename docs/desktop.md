# Kasnak desktop app (Tauri 2)

Owner: **desktop team** — `apps/desktop/**`, this file.

The desktop app is a thin Tauri 2 shell around two things built by other teams: the Rust
engine (`kasnak-engine`, plus `kasnak-ai`) and the shared React UI (`@kasnak/ui`). The desktop
team owns the glue: IPC commands, the TypeScript `EngineApi` adapter, host services (files,
settings, autosave, links), AI wiring and packaging.

```
apps/desktop/
├─ index.html, vite.config.ts, tsconfig.json
├─ src/main.tsx              renders KasnakApp (or a placeholder) with the desktop engine
├─ src/engine/               EngineApi / HostApi / AiApi adapter over Tauri invoke
│  ├─ engine.ts              createDesktopEngine(): EngineApi (platform 'desktop', all features)
│  ├─ host.ts                HostApi: plugin-dialog + file/settings/autosave commands
│  ├─ ai.ts                  AiApi
│  ├─ ipc.ts                 invoke wrapper → DesktopIpcError(command, message)
│  └─ frame.ts (+ test)      binary frame decoding (pure)
└─ src-tauri/                crate `kasnak-desktop` (binary `kasnak-desktop`, product "Kasnak")
   ├─ tauri.conf.json        window, CSP, bundle (NSIS on Windows), .kas file association
   ├─ capabilities/          core + dialog permissions for the main window
   ├─ icons/                 kasnak-icon.svg (source) → kasnak-icon-1024.png → `tauri icon`
   └─ src/
      ├─ lib.rs              builder, plugins, window events, command list
      ├─ session.rs          Mutex<Session{Engine, file name, saved snapshot}>, title, workers
      ├─ engine_cmds.rs      EngineApi commands
      ├─ host.rs             HostApi commands, autosave/recovery sessions
      ├─ ai.rs               AiApi commands
      ├─ window.rs           main window, document-title mirror, close confirmation
      └─ framing.rs          binary frame, percent-decoding, RFC 3339 (unit-tested)
```

## Architecture

### Engine state and threading
- One `Engine` per process inside `Arc<Mutex<Session>>` (managed state `DocHandle`). A
  `Session` adds desktop bookkeeping: the `.kas` file name and the *saved snapshot* used for the
  dirty marker.
- Every command is `async`. Engine work runs in `tauri::async_runtime::spawn_blocking`
  (`session::with_session`), so neither the UI thread nor the async runtime waits on stitch
  generation or planning. Panics inside engine code are caught (`catch_unwind`) and returned
  as `internal error: …`; the mutex is never left poisoned for later calls.
- After every engine call the window title and the dirty flag are refreshed.
- Debug builds log each IPC call with its duration to stderr (`[kasnak ipc] stats ok (0.4 ms)`),
  visible in the `tauri dev` terminal.

### Errors
Commands return `Result<T, String>`; `kasnak_core::Error` is turned into its `Display` text
(`invalid input: no object …`). The TS adapter rethrows rejections as
`DesktopIpcError` (an `Error` with `command` and the readable `message`).

### Command reference
JSON argument names are camelCase on the JS side (Tauri convention).

| EngineApi / HostApi / AiApi | Command | Args → result |
|---|---|---|
| `state()` | `state` | → `DocState` (camelCase JSON) |
| `design()` | `design` | → `Design` JSON (serialised on the worker thread) |
| `newDesign()` / `undo()` / `redo()` / `autoSequence()` | `new_design` / `undo` / `redo` / `auto_sequence` | → `DocState` |
| `apply(command)` | `apply` | `{command}` → `DocState` |
| `pattern()` | `pattern` | → **frame** `{revision, threads, commands}` + 12-byte records |
| `previewPattern(command)` | `preview_pattern` | `{command}` → **frame** (as `pattern`) |
| `objectStitches(id)` | `object_stitches` | `{id}` → raw 12-byte records |
| `objectOutlines(id)` | `object_outlines` | `{id}` → `Polyline[]` |
| `objectBounds()` | `object_bounds` | → `{ [id]: Rect }` |
| `hitTest(point, tolerance)` | `hit_test` | → `ObjectId \| null` |
| `objectsInRect(rect)` | `objects_in_rect` | → `ObjectId[]` |
| `stats()` / `validate()` | `stats` / `validate` | → `DesignStats` / `Warning[]` |
| `machines()` / `fabrics()` / `threadCharts()` / `fonts()` | same names | catalogs; fonts are enumerated once per run (warmed at startup) |
| `openFile(name, bytes)` | `open_file` | **raw body** + header `x-kasnak-name` → `ObjectId[]` |
| `saveKas()` | `save_kas` | → **frame** `{revision}` + `.kas` bytes |
| `exportMachine(format)` | `export_machine` | `{format}` → raw bytes |
| `renderPng(options)` | `render_png` | `{options}` (partial) → raw PNG |
| `importSvg(svg, options)` | `import_svg` | `{svg, options}` → `ObjectId[]` |
| `autoDigitize(image, options)` | `auto_digitize` | **raw body** + header `x-kasnak-options` (JSON) → `ObjectId[]` |
| `analyzeImage(image)` | `analyze_image` | **raw body** → `ImageInfo` (no engine lock) |
| (internal) | `mark_saved` | `{revision, name}` → `DocState`; called by `host.saveFile` after a `.kas` write |
| (internal) | `close_probe_reply` | `{request, dirty}`; answer of the injected close probe |
| `host.openFile` | dialog `open` + `read_file` | `{path}` → raw bytes (≤ 512 MB) |
| `host.saveFile` | dialog `save` + `write_file` | **raw body** + header `x-kasnak-name` = path |
| `host.loadSetting` / `saveSetting` | `load_setting` / `save_setting` | `{key}` / `{key, value}` |
| `host.autosave(name, kas)` | `autosave` | **raw body** + header `x-kasnak-name` |
| `host.takeRecovery()` | `take_recovery` | → **frame** `{savedAt, name}` + `.kas`, or empty body = none |
| `host.clearRecovery()` | `clear_recovery` | |
| `host.openUrl(url)` | `open_url` | `http(s)`/`mailto` only, via `tauri-plugin-opener` |
| `host.startupFile()` | `startup_file` | → **frame** `{name, path}` + file bytes once; then empty body = none |
| `ai.presets()` / `providers()` | `ai_presets` / `ai_providers` | |
| `ai.saveProvider(config, apiKey)` | `ai_save_provider` | `apiKey`: string = store, `''` = delete, `null` = keep |
| `ai.removeProvider(id)` / `testProvider` / `listModels` | `ai_remove_provider` / `ai_test_provider` / `ai_list_models` | `{id}` |
| `ai.chat(providerId, messages, selection)` | `ai_chat` | → `AiTurn` |

## IPC framing (binary)

Large data never goes through JSON. Commands return `tauri::ipc::Response` (an `ArrayBuffer`
in JS); requests with bytes send a raw body (`invoke(cmd, uint8Array, { headers })`) with
parameters in headers.

**Frame** — used when bytes need metadata (`pattern`, `preview_pattern`, `save_kas`,
`take_recovery`, `startup_file`):

```
offset 0    4 bytes  magic "KSF1"
offset 4    u32 LE   N = JSON header length, always a multiple of 4
offset 8    N bytes  UTF-8 JSON header, right-padded with spaces
offset 8+N  …        payload
```

Padding keeps the payload 4-byte aligned. For patterns the payload is the contract stitch
buffer (12 bytes per command, `[f32 x_mm, f32 y_mm, u32 flags]`, `flags = kind | block << 8`,
see `docs/contracts.md`); the header is `{ "revision", "threads", "commands" }` and the adapter
checks `payload length = 12 × commands`. `PatternData.buffer` is a standalone copy of the
records (`ArrayBuffer.slice`), ready for `StitchRenderer.setPattern`.

**Headers** — `x-kasnak-name` (file name or absolute path) and `x-kasnak-options` (JSON) are
percent-encoded (`encodeURIComponent`) because header values must be ASCII; Rust decodes them
with `framing::percent_decode` (UTF-8 checked).

## Host services

- **Files:** dialogs come from `@tauri-apps/plugin-dialog` in the webview; Rust only reads and
  writes the chosen absolute paths. Writes are atomic (temporary sibling + rename). When the
  save dialog returns a name without an extension, the first filter's extension is appended.
- **Settings:** one JSON object in `<app config>/settings.json` (`%APPDATA%\org.kasnak.desktop` on
  Windows; bundle identifier `org.kasnak.desktop`, decision D-27); keys 1–128 chars; `null` removes a key.
- **Autosave / crash recovery:** each running instance owns `<app data>/sessions/<id>.lock`
  (held with an exclusive OS file lock for the life of the process) and its autosave
  `<id>.kas` + `<id>.json` (`{savedAt, name}`). Clean exit deletes all three. At startup, every
  marker that *can* be locked belongs to a dead instance: its autosave moves to
  `<app data>/recovery/`. `take_recovery` returns the newest recovery snapshot (until
  `clear_recovery`), so several Kasnak windows never steal each other's autosaves.
- **Links:** `open_url` accepts `http://`, `https://` and `mailto:` only.

## AI wiring

- Provider configs (`kasnak_ai::ProviderConfig`, never keys) live in
  `<app config>/ai-providers.json`. Keys go through `kasnak_ai::{store,load,delete}_api_key`
  (OS keychain, account = provider id). `providers()` adds `has_key`.
- `ai_chat` clones the design `Arc` under the engine lock and releases it before any network
  I/O. Cloud providers (`local == false`) must have `consented == true` — the backend refuses
  otherwise (PLAN.md §11.4), whatever the UI does.
- `kasnak-ai` futures run with `block_on` on a blocking worker thread, so the desktop crate does
  not require them to be `Send`.

## Window and OS integration

- Window "Kasnak" 1440×900, minimum 1024×680; size, position and maximised state are
  remembered (`tauri-plugin-window-state`, `<app config>/.window-state.json`).
- Title: the shared UI owns it. The main window is created in `setup` (config entry has
  `"create": false`) with a document-title handler that mirrors `document.title`
  (`• name — Kasnak`, localized) to the native title bar. Until the page sets a title, the Rust
  side shows `name — Kasnak` / `*name — Kasnak` from its own bookkeeping: name = `.kas` file
  stem, else design name, else "Untitled"; "saved" = the snapshot whose `.kas` bytes were
  written (revision tracked through `save_kas` → `host.saveFile` → `mark_saved`; undoing back
  to it is clean again).
- Closing: the close request is held and the page is asked for unsaved changes by dispatching
  a cancelable `beforeunload` event (the UI's existing browser guard) — the answer comes back
  through the `close_probe_reply` command. With unsaved changes a native "Discard and close /
  Cancel" dialog appears. If the page does not answer within 2 s (hung webview), the Rust-side
  dirty flag decides, so the window can always be closed.
- `.kas` file association (installer). The OS passes the document path as the first argument
  (Windows, Linux). The first argument that names an existing file is kept and handed to the
  UI once through `HostApi.startupFile()` (`startup_file`); the UI opens it through its normal
  open path, so file name and path are kept for Save. The engine is not touched at startup.
- `dragDropEnabled: false`: OS file drops reach the webview as normal HTML5 drop events, so
  the shared UI handles drag & drop identically on desktop and web.
- Release builds suppress the WebView's own context menu outside text fields.
- CSP: `default-src 'self'`, IPC endpoints, inline styles allowed (React/Radix style
  attributes; `dangerousDisableAssetCspModification: ["style-src"]` keeps them working), no
  remote content. Dev mode has no CSP (Vite HMR).

## Building

All cargo invocations use the team target dir:

```bash
# type checking / tests (frontend)
pnpm --filter @kasnak/desktop typecheck
pnpm --filter @kasnak/desktop test

# Rust
CARGO_TARGET_DIR=D:/KasnakDev/target-desktop CARGO_BUILD_JOBS=4 cargo build  -p kasnak-desktop
CARGO_TARGET_DIR=D:/KasnakDev/target-desktop CARGO_BUILD_JOBS=4 cargo test   -p kasnak-desktop
CARGO_TARGET_DIR=D:/KasnakDev/target-desktop CARGO_BUILD_JOBS=4 cargo clippy -p kasnak-desktop --no-deps -- -D warnings

# run (Vite on :1420 + the app; IPC and close-flow trace in this terminal)
CARGO_TARGET_DIR=D:/KasnakDev/target-desktop CARGO_BUILD_JOBS=4 pnpm --filter @kasnak/desktop tauri dev --no-watch
```

- `--no-deps` keeps clippy on this crate (without it cargo also lints the engine crates).
- `--no-watch`: plain `tauri dev` watches every path dependency and restarts the app whenever
  another team edits an engine crate. (A killed instance shows up as crash recovery on the next
  start, which is also a quick way to test recovery.)
- Debug builds log every IPC call (`[kasnak ipc] stats ok (0.1 ms)`) and every close request
  (`[kasnak window] close request 1: unsaved changes = true (answered by page)`).

### Driving the dev app (QA)
WebView2 exposes the Chrome DevTools Protocol when the app is started with
`WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=9333`. Any CDP client can then
evaluate JS in the real webview (`window.__TAURI_INTERNALS__.invoke(...)` reaches the Rust
commands), dispatch input and capture screenshots (`Page.captureScreenshot`). Native dialogs
are not part of the page; on Windows they can be found with `EnumWindows` and dismissed with
`WM_CLOSE` (= Cancel).

## Packaging

```bash
CARGO_TARGET_DIR=D:/KasnakDev/target-desktop CARGO_BUILD_JOBS=4 pnpm --filter @kasnak/desktop tauri build
```

- Windows: NSIS installer (`tauri.windows.conf.json` → `targets: ["nsis"]`), per-user install,
  English + Turkish installer languages, `.kas` association. Output:
  `target-desktop/release/bundle/nsis/Kasnak_<version>_x64-setup.exe`. Add `--bundles msi` for
  an MSI (needs WiX, downloaded by the Tauri CLI).
- A running `target-desktop/release/kasnak-desktop.exe` is locked by Windows, so the release
  link step fails while someone uses that build. Build into another directory instead (for
  example `CARGO_TARGET_DIR=D:/KasnakDev/target-desktop-release`); never close someone else's
  instance to free the file.
- macOS / Linux: `targets: "all"` (DMG/app, AppImage/deb/rpm) — not built or tested yet.
- WebView2 is bootstrapped by the installer when missing (Tauri default `downloadBootstrapper`).
- Icons: edit `src-tauri/icons/kasnak-icon.svg`, then
  `pnpm --filter @kasnak/desktop tauri icon src-tauri/icons/kasnak-icon.svg --png 1024 -o <tmp>`,
  copy the PNG to `kasnak-icon-1024.png` and run `tauri icon src-tauri/icons/kasnak-icon-1024.png`
  (delete the generated `android/` and `ios/` folders).

## Known gaps

- macOS "open document" events (`RunEvent::Opened`) are not handled yet: on macOS a `.kas`
  double-click starts the app without opening the file.
- A second launch (double-clicking another `.kas` while Kasnak runs) opens a second window
  (process); there is no single-instance forwarding because the UI has no "document replaced
  externally" hook in `EngineApi`.
- Auto-update (Tauri updater with signed releases, PLAN.md §9.4) is not configured.
- OS thumbnails from `preview.png` are post-1.0.
