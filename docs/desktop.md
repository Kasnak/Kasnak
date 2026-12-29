# Kasnak desktop app (Tauri 2)

Owner: **desktop team** — `apps/desktop/**`, this file.

The desktop app is a thin Tauri 2 shell around two things built by other teams: the Rust
engine (`kasnak-engine`, plus `kasnak-ai` and `kasnak-mcp`) and the shared React UI
(`@kasnak/ui`). The desktop team owns the glue: IPC commands, the TypeScript `EngineApi`
adapter, host services (files, settings, autosave, links), tabs, AI and MCP wiring, OS
integration (file association, thumbnails) and packaging. The same crate is also the Android and iOS app:
`docs/mobile.md`.

```
apps/desktop/
├─ index.html, vite.config.ts, tsconfig.json
├─ src/main.tsx              awaits createDesktopEngine() and renders KasnakApp
├─ src/engine/               EngineApi / HostApi / AiApi / McpApi adapter over Tauri invoke
│  ├─ engine.ts (+ test)     createDesktopEngine(): one EngineApi per document (tabs)
│  ├─ host.ts (+ test)       HostApi: plugin-dialog + file/settings/autosave/open-files commands
│  ├─ ai.ts                  AiApi
│  ├─ ipc.ts                 invoke wrapper → DesktopIpcError(command, message)
│  └─ frame.ts (+ test)      binary frame decoding (pure)
├─ scripts/build-native.mjs  builds kasnak-mcp + the Windows thumbnail DLL (+ macOS .appex, Linux `kasnak` CLI)
├─ scripts/build-linux.sh    Linux .deb + AppImage in Docker (scripts/linux.Dockerfile)
├─ shell/windows/            crate `kasnak-thumbnail-windows` → kasnak_thumbnail.dll (OS thumbnails)
├─ shell/macos/              Quick Look thumbnail extension (Swift) + build.sh
└─ src-tauri/                crate `kasnak-desktop` (binary `kasnak-desktop`, product "Kasnak")
   ├─ tauri.conf.json        window, CSP, bundle, .kas file association + exported UTI
   ├─ tauri.{windows,macos,linux}.conf.json  per-platform bundle additions
   ├─ tauri.{android,ios}.conf.json, Info.ios.plist, gen/{android,apple}  the phone and tablet apps (docs/mobile.md)
   ├─ windows/installer-hooks.nsh  NSIS hooks: thumbnail provider + kasnak-mcp.exe
   ├─ linux/                 kasnak.thumbnailer + MIME type XML
   ├─ capabilities/          core + dialog permissions for the main window
   ├─ icons/                 every size, built by scripts/icons.mjs from kasnak-icon-1024.png and kasnak-icon-small-1024.png
   └─ src/
      ├─ lib.rs              builder, plugins (single instance first), events, command list
      ├─ session.rs          Documents: one Mutex<Session{Engine, file, saved snapshot}> per tab
      ├─ engine_cmds.rs      EngineApi commands (+ documents, EMB, assets, backdrop)
      ├─ host.rs             HostApi commands, per-document autosave/recovery, open-file queue
      ├─ ai.rs               AiApi commands (active document)
      ├─ mcp.rs              MCP server hosting (active document), McpApi commands
      ├─ window.rs           main window, document-title mirror, close confirmation
      ├─ mobile.rs           phones and tablets: files behind an address, sharing
      └─ framing.rs          binary frame, percent-decoding, RFC 3339 (unit-tested)
```

## Architecture

### Documents (tabs, PLAN.md D-39), state and threading
- `session::Documents` (managed state) holds every open document — a `DocEntry` with a UUID
  `id`, its own `Mutex<Session>` (engine + `.kas` file name + *saved snapshot* for the dirty
  marker) and a dirty mirror — plus the **active** document id. The document list sits behind
  a short-lived `RwLock`; engine work locks **only its document**, so a heavy regeneration in
  one tab never blocks another.
- Every document command takes the document id (`doc` argument, or the `x-kasnak-doc` header
  for raw-body requests). `document_list`, `create_document`, `activate_document` and
  `close_document` (never the last one) manage the set. The AI assistant and MCP act on the
  active document.
- Every command is `async`; engine work runs in `tauri::async_runtime::spawn_blocking`
  (`session::with_doc`). Panics inside engine code are caught (`catch_unwind`) and returned as
  `internal error: …`; no mutex stays poisoned.
- After every engine call the document's dirty mirror (and, for the active document, the
  fallback window title) is refreshed.
- Debug builds log each IPC call with its duration to stderr (`[kasnak ipc] stats ok (0.4 ms)`).

### TypeScript adapter
- `createDesktopEngine()` is **async**: it asks `document_list` and returns the EngineApi of the
  active document. `main.tsx` awaits it (top-level await).
- `listDocuments()` returns an EngineApi for every live document, active first — after a webview
  reload the UI re-attaches all tabs with it.
- `documentId`, `createDocument()` (new document + new EngineApi sharing host, ai and mcp),
  `activate()`, `closeDocument()`. `onDocumentChanged(listener)` listens to
  `kasnak://document-changed` and filters by document.
- `setSelection(ids)` → `mcp_set_selection`: the UI's selection per document; MCP's
  `EngineAccess::selection()` returns the active document's.

### Errors
Commands return `Result<T, String>`; `kasnak_core::Error` is turned into its `Display` text
(`invalid input: no object …`). The TS adapter rethrows rejections as `DesktopIpcError` (an
`Error` with `command` and the readable `message`).

### Waves K1 / K2 (D-46)
- `geometry` (shaping) commands are pure: `geometry_outline` locks its document, the others
  run on a blocking worker without any document lock. Their arguments are one JSON text sent as
  a **raw body** (`jsonBody()` in `frame.ts`; a 2,000-node path is ~136 KB) and parsed straight
  into typed structs (`BooleanArgs`, `OffsetArgs`, …), skipping Tauri's `serde_json::Value`
  step; results are JSON text serialised on the worker thread. Numbers JSON cannot carry
  (`NaN`, `±Infinity` arrive as `null`) are passed to the engine as NaN, so the engine's own
  message ("invalid input: offset distance …") reaches the UI.
- `density_grid` and `preview_colors` return frames: the layer bytes and the PNG never travel
  as JSON number arrays. `preview_colors` needs no document (like `analyze_image`).
- New `AutoDigitizeOptions` fields, commands (`set_groups`, `set_guides`) and object / settings
  fields pass through untouched: the Rust serde types are the source of truth and ignore
  nothing the UI sends that they know (tested in `engine_cmds::tests::k1_k2_*`).
- Measured round trips (D-47): see "Performance" below.

### Wave K3 (D-49…D-53)
- **Engine calls** (`engine_k3.rs`): `report` takes one framed raw body (`encodeReportRequest` in
  `engine.ts`): header `{request, logo, mockup}` with the byte lengths of the two images, payload =
  logo bytes then mock-up bytes; the `logo` / `mockup_png` members never travel as JSON. PDFs,
  SVG / DXF and machine files come back as raw responses. `open_file` takes the IO-07 import
  options in `x-kasnak-options` (`Engine::import_file_with`); `export_machine` takes
  `ExportOptions` (`export_with`, colorway); `render_png` passes `colorway` through;
  `DesignStats.thread_usage` and `set_colorways` pass through unchanged (tested).
- **User thread charts are session-wide.** `set_user_charts` keeps the list in `Documents` and
  gives it to every open document's engine (one lock at a time) and to every document created
  later; the document-free calls — `preview_colors` (now `preview_colors_with_user_charts`),
  `conversion_table`, library conversion — use a document-less engine holding the same charts,
  so they never wait for a document lock. The UI only sends the charts to the current tab.
- **Scratch documents.** The UI creates documents it never activates (import previews, insert
  from the library, error explanations) and closes them at once. A document becomes a *tab* when
  it is activated (the first document always is). `document_list` (re-attaching after a webview
  reload) lists tabs only, the active-document fallback (MCP, AI) picks a tab, and a dirty scratch
  document never triggers the close confirmation.
- **AI region suggestions** (`ai_suggest_regions`, AD-10): the image as raw body, provider id and
  region ids in headers; `kasnak_ai::suggest_regions` on a copy of the active document's design,
  then `suggestions_to_command` → `AiTurn` (reply = one line per suggestion with its reason,
  proposal = one batch, nothing applied). Same consent and keychain rules as chat.

### Waves K4 / K5 (D-54…D-61, `engine_k45.rs`)
- Every K4 / K5 call of the contract is wired (table above). Byte results are frames, never JSON
  number arrays: converted fonts (`{name, notes}` + `.kasfont`), roster and hooping exports (one
  frame listing the files with their lengths, bytes concatenated; the adapter gives each file its own
  `Uint8Array`), hooping patterns (the pattern frame).
- `putAsset` also takes fonts (D-55): `KASFONT` / TrueType / OpenType / collection magic or a
  `.kasfont` / `.ttf` / `.otf` / `.ttc` name → `Engine::put_font_asset`; the returned name is used as
  `{ source: 'embedded', asset }`. Tested with a bundled `.kasfont` and Noto Sans (converted and as TTF).
- Lace warnings (`lace_island`, `lace_one_direction`) come out of `validate()` unchanged.

### Design library and other host services (`library.rs`, D-52, MC-05, OU-14)
- **Watched folders** are chosen only in the native folder dialog shown by Rust
  (`library_add_folder`, `tauri-plugin-dialog`), kept in `settings.json` under
  `host.libraryFolders`; removing one only forgets it.
- **Only inside watched folders**: `library_scan`, `library_thumbnail`, `library_open`,
  `library_convert` (sources) and `library_contact_sheet` read files that canonicalise to a path
  inside a watched folder; anything else is an error ("… is not in a library folder"). Nothing in a
  watched folder is changed.
- **Scan**: recursive, skips hidden folders (`.x`, `$x`) and symbolic links, depth ≤ 32, ≤ 200,000
  files, ≤ 64 MB per file; lists `.kas` and every machine format Kasnak reads (incl. `.u00`–`.u99`).
  `.kas` numbers come from the stored metadata (the design is not parsed); machine files are read
  with `kasnak_formats::read_any` (needle-drop size, stitches, colour blocks, threads). Unreadable
  files are entries with `error`. Up to 4 threads read in parallel.
- **Progress**: `scan` / `convert` with an `onProgress` callback get a task id; Rust emits
  `kasnak://progress` `{task, done, total}` (≤ every 100 ms + the final count); the adapter
  listens only for its own task and unsubscribes afterwards.
- **Thumbnails**: the `.kas` `thumbnail.jpg`, else its `preview.png`, else a render of the stitches
  (machine files imported into a document-less engine, transparent PNG of `sizePx`, 32–1024); empty
  response = none.
- **Batch conversion**: `kasnak_engine::convert_file_with` (session user charts, IO-07 options);
  machine = built-in by id, else the active document's own machine when it has that id (user
  machines), none = the active document's machine. Output next to the original or into `outDir`
  (created when missing); **an existing file is never overwritten** — `rose.dst` exists →
  `rose (2).dst`. Per-file errors are results, not failures.
- **Contact sheet**: `kasnak_report::contact_sheet` with the library numbers and a 256 px
  thumbnail per file; Letter paper prints sizes in inches unless `units` is given.
- **USB sticks** (`removable_drives`): Windows `GetDriveTypeW == DRIVE_REMOVABLE` with media (no
  "insert a disk" dialogs: `SEM_FAILCRITICALERRORS`), label "STICK (E:)"; macOS `/Volumes/*` except
  the start-up disk; Linux `/media/<user>/*`, `/run/media/<user>/*`, `/media/*`.
- `write_file` (also `HostApi.writeFile`) creates missing parent folders (a folder on a stick);
  `reveal_path` uses `tauri-plugin-opener`'s `reveal_item_in_dir`; `pick_folder` is the native
  folder dialog.

### Command reference
JSON argument names are camelCase on the JS side (Tauri convention). Every document command
also takes `doc` (or the `x-kasnak-doc` header).

| EngineApi / HostApi / AiApi / McpApi | Command | Args → result |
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
| `machines()` / `fabrics()` / `threadCharts()` / `fonts()` | same names | catalogs (no document); fonts enumerated once per run |
| `openFile(name, bytes, options?)` | `open_file` | **raw body** + `x-kasnak-name`, `x-kasnak-doc`, optional `x-kasnak-options` (`MachineImportOptions`, IO-07) → `ObjectId[]` (`Engine::import_file_with`) |
| `saveKas()` | `save_kas` | → **frame** `{revision}` + `.kas` bytes |
| `exportMachine(format, options?)` | `export_machine` | `{format, options}` (`ExportOptions` `{colorway}`, null = main) → raw bytes (`export_with`) |
| `renderPng(options)` | `render_png` | `{options}` (partial, `colorway` included) → raw PNG |
| `report(request)` | `report` | **raw body** = frame `{request, logo, mockup}` (byte lengths) + logo bytes + mock-up bytes, `x-kasnak-doc` → raw PDF |
| `exportVector(options)` | `export_vector` | `{doc, options}` → raw SVG / DXF |
| `importVector(name, bytes, options)` | `import_vector` | **raw body** + `x-kasnak-name`, `x-kasnak-options` (`SvgImportOptions`), `x-kasnak-doc` → `ObjectId[]` |
| `setUserCharts(charts)` | `set_user_charts` | `{charts}`: session-wide (every document, also later ones, and the document-free calls) |
| `parseThreadChart(name, bytes)` | `parse_thread_chart` | **raw body** + `x-kasnak-name` → `ImportedChart` (no document) |
| `conversionTable(fromId, toId)` | `conversion_table` | `{fromId, toId}` → `ConversionRow[]` (no document; user charts included) |
| `lastImportReport()` | `last_import_report` | `{doc}` → `ImportReport` or `null` |
| `fontInfo(font)` | `font_info` | `{doc, font}` → `FontInfo` (embedded fonts of the document included) |
| `convertFont(name, bytes)` | `convert_font` | **raw body** + `x-kasnak-name` → **frame** `{name, notes}` + `.kasfont` bytes (no document) |
| `textToObjects(id)` / `splitObjectAt(id, point)` / `batchApplique(ids)` | `text_to_objects` / `split_object_at` / `batch_applique` | → `DocState`, one undo step each |
| `glyphLayout(id)` | `glyph_layout` | → `GlyphPlacement[]` (`box`) |
| `exportRoster(format, {combined, colorway})` / `exportHoopings(format, options?)` | `export_roster` / `export_hoopings` | → **files frame** `{files: [{name, length}]}` + the files' bytes one after the other |
| `hoopingPlan(preview?)` | `hooping_plan` | `{doc, preview: {hoopings?, settings?} or null}` → `HoopingPlan` (`hooping_plan_with`) |
| `hoopingPattern(index)` | `hooping_pattern` | → **frame** like `pattern` (hoop coordinates) |
| `builtinMotifs()` / `motifFromObject(id)` | `builtin_motifs` / `motif_from_object` | `MotifInfo[]` (computed once per run, asked once per page) / `Motif` (not applied) |
| `upgradeDefaults()` | `upgrade_defaults` | `{doc}` → `DocState` (one undo step; none when current) |
| `importSvg(svg, options)` | `import_svg` | `{svg, options}` → `ObjectId[]` |
| `autoDigitize(image, options)` | `auto_digitize` | **raw body** + `x-kasnak-options` (JSON), `x-kasnak-doc` → `ObjectId[]` |
| `analyzeImage(image)` | `analyze_image` | **raw body** → `ImageInfo` (no document) |
| `readEmb(bytes)` | `read_emb` | **raw body** → **frame** `{title, author, subject, comments, created, modified, hasPreview}` + preview JPEG |
| `putAsset(bytes, fileName)` | `put_asset` | **raw body** + `x-kasnak-name`, `x-kasnak-doc` → asset name; fonts (`.kasfont`, TrueType, OpenType, by magic bytes or extension) go to `put_font_asset` (`font-<16 hex>.<ext>`), images to `put_asset` |
| `getAsset(name)` | `get_asset` | `{name}` → raw bytes |
| `digitizeBackdropRegion(point, options)` | `digitize_backdrop_region` | `{point, options}` (`options.tolerance`: ΔE76, default `kasnak_image::DEFAULT_REGION_TOLERANCE` = 12; `region_mode`, `thread_chart`, … pass through) → `ObjectId[]`, one undo step |
| `previewColors(image, options)` | `preview_colors` | **raw body** + `x-kasnak-options` (partial `AutoDigitizeOptions`: crop, brightness, contrast, sharpen, thread_chart, …) → **frame** `{width_px, height_px, palette, thread_names}` + PNG bytes (no document) |
| `geometry.outline(ids)` | `geometry_outline` | `{doc, ids}` → `Path` |
| `geometry.boolean(op, a, b)` | `geometry_boolean` | **raw JSON body** `{op, a, b}` → `Path` (no document) |
| `geometry.offset(path, distance, join?)` | `geometry_offset` | **raw JSON body** `{path, distance, join}` (`join` null = round) → `Path` |
| `geometry.simplify(path, tolerance)` | `geometry_simplify` | **raw JSON body** `{path, tolerance}` → `Path` |
| `geometry.breakApart(path)` | `geometry_break_apart` | **raw JSON body** `{path}` → `Path[]` |
| `geometry.divide(paths, overlap)` | `geometry_divide` | **raw JSON body** `{paths, overlap}` → `Path[]` (one per input) |
| `geometry.knife(path, line, overlap)` | `geometry_knife` | **raw JSON body** `{path, line, overlap}` → `Path[]` |
| `densityGrid(cell)` | `density_grid` | `{doc, cell}` → **frame** `{origin, cell, cols, rows}` + `cols × rows` layer bytes |
| `documentId` / `createDocument()` | `document_list` / `create_document` | → `{documents, active}` / new id |
| `activate()` / `closeDocument()` | `activate_document` / `close_document` | `{doc}` |
| `onDocumentChanged(listener)` | event `kasnak://document-changed` | `{doc, revision, source, label}` |
| (internal) | `mark_saved` | `{doc, revision, name}` → `DocState`; called by `host.saveFile` after a `.kas` write |
| (internal) | `close_probe_reply` | `{request, dirty}`; answer of the injected close probe |
| `host.openFile` | dialog `open` + `read_file` | `{path}` → raw bytes (≤ 512 MB) |
| `host.saveFile` | dialog `save` + `write_file` | **raw body** + header `x-kasnak-name` = path |
| `host.loadSetting` / `saveSetting` | `load_setting` / `save_setting` | `{key}` / `{key, value}` |
| `host.autosave(name, kas, docKey?)` | `autosave` | **raw body** + `x-kasnak-name`, `x-kasnak-doc` = docKey |
| `host.takeRecovery()` | `take_recovery` | → **frame** `{savedAt, name, docKey}` + `.kas`, or empty body = none |
| `host.takeRecoveries()` | `take_recoveries` | → **frame** `{items: [{savedAt, name, docKey, offset, length}]}` + concatenated `.kas` files |
| `host.clearRecovery(docKey?)` | `clear_recovery` | `{docKey}` (null = everything) |
| `host.onOpenFiles(listener)` | event `kasnak://open-files` + `take_open_files` | → paths, read with `read_file` |
| `host.openUrl(url)` | `open_url` | `http(s)`/`mailto` only, via `tauri-plugin-opener` |
| `host.startupFile()` | `startup_file` | → **frame** `{name, path}` + file bytes once; then empty body = none |
| `host.crashes.write(text)` / `status()` | `crash_report_write` / `crash_status` | `{text}` (UI error, cut to 64 KB) / → `{os, folder, latest: {name, path, text} \| null, uncleanExit}` (see Crash logs) |
| `ai.presets()` / `providers()` | `ai_presets` / `ai_providers` | |
| `ai.saveProvider(config, apiKey)` | `ai_save_provider` | `apiKey`: string = store, `''` = delete, `null` = keep |
| `ai.removeProvider(id)` / `testProvider` / `listModels` | `ai_remove_provider` / `ai_test_provider` / `ai_list_models` | `{id}` |
| `ai.chat(providerId, messages, selection)` | `ai_chat` | → `AiTurn` (active document) |
| `ai.suggestRegions(providerId, image, regions)` | `ai_suggest_regions` | **raw body** = image, `x-kasnak-name` = provider id, `x-kasnak-options` = region ids → `AiTurn` (active document; same consent / key rules as chat) |
| `host.library.*` | `library_folders` / `library_add_folder` / `library_remove_folder` / `library_scan` / `library_thumbnail` / `library_open` / `library_convert` / `library_contact_sheet` / `reveal_path` | see "Design library" |
| `host.removableDrives()` / `writeFile(path, data)` / `revealPath(path)` / `pickFolder()` | `removable_drives` / `write_file` / `reveal_path` / `pick_folder` | drives with media; write creates missing folders; reveal via `tauri-plugin-opener`; native folder dialog |
| `mcp.status()` / `setEnabled(on)` / `regenerateToken()` | `mcp_status` / `mcp_set_enabled` / `mcp_regenerate_token` | → `McpStatus` |
| `listDocuments()` | `document_list` | → one EngineApi per tab (never the UI's scratch documents), active first |
| `setSelection(ids)` | `mcp_set_selection` | `{doc, ids}` |

## IPC framing (binary)

Large data never goes through JSON. Commands return `tauri::ipc::Response` (an `ArrayBuffer`
in JS); requests with bytes send a raw body (`invoke(cmd, uint8Array, { headers })`) with
parameters in headers.

**Frame** — used when bytes need metadata (`pattern`, `preview_pattern`, `save_kas`,
`take_recovery`, `take_recoveries`, `startup_file`, `read_emb`, `density_grid`,
`preview_colors`, `library_open`; and the `report` request body, built by `encodeFrame`):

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

**Headers** — `x-kasnak-name` (file name or absolute path), `x-kasnak-doc` (document id /
docKey) and `x-kasnak-options` (JSON) are percent-encoded (`encodeURIComponent`) because header
values must be ASCII; Rust decodes them with `framing::percent_decode` (UTF-8 checked).

## Host services

- **Files:** dialogs come from `@tauri-apps/plugin-dialog` in the webview; Rust only reads and
  writes the chosen absolute paths. Writes are atomic (temporary sibling + rename). When the
  save dialog returns a name without an extension, the first filter's extension is appended.
- **Settings:** one JSON object in `<app config>/settings.json` (`%APPDATA%\org.kasnak.desktop` on
  Windows; bundle identifier `org.kasnak.desktop`, decision D-27); keys 1–128 chars; `null` removes a key.
- **Autosave / crash recovery (per document):** each running instance owns
  `<app data>/sessions/<sid>.lock` (held with an exclusive OS file lock for the life of the
  process) and a folder `<sid>/` with one autosave per document, `<docKey>.kas` + `<docKey>.json`
  (`{savedAt, name, docKey}`; docKey = document id, `default` when the UI passes none). A clean
  exit deletes the marker and the folder; closing a tab deletes its autosave. At startup every
  marker that *can* be locked belongs to a dead instance: its autosaves move to
  `<app data>/recovery/<sid>--<docKey>.kas`. `take_recoveries` lists them all (newest first),
  `take_recovery` the newest; they stay until `clear_recovery(docKey)` (or `clear_recovery()` =
  all). Older single-autosave files (`<sid>.kas`) are recovered as docKey `default`.
- **Files opened while running:** `tauri-plugin-single-instance` (registered first) makes a
  second launch forward its arguments to the running app and exit; file arguments (relative to
  the caller's working directory) are queued, `kasnak://open-files` is emitted and the window is
  raised. macOS `RunEvent::Opened` (Finder double-click / Open With) takes the same path. The
  adapter's `onOpenFiles` drains the queue with `take_open_files` on every event and once when
  it subscribes. `KASNAK_MULTI_INSTANCE=1` turns forwarding off (independent processes for QA).
- **Links:** `open_url` accepts `http://`, `https://` and `mailto:` only.

## AI wiring

- Provider configs (`kasnak_ai::ProviderConfig`, never keys) live in
  `<app config>/ai-providers.json`. Keys go through `kasnak_ai::{store,load,delete}_api_key`
  (OS keychain, service `kasnak`, account = provider id). `providers()` adds `has_key`; the UI's
  `consented` flag is persisted as part of the config.
- `ai_chat` clones the **active document's** design `Arc` under its lock and releases it before
  any network I/O. Cloud providers (`local == false`) must have `consented == true` — the backend
  refuses otherwise (PLAN.md §11.4). Errors are passed through as `e.to_string()`.
- `kasnak-ai` futures run with `block_on` on a blocking worker thread, so the desktop crate does
  not require them to be `Send`.

## MCP: "Let AI apps use Kasnak (MCP)" (PLAN.md D-32, docs/mcp.md)

- `mcp.rs` hosts `kasnak_mcp::start_http` (Streamable HTTP on 127.0.0.1, bearer token, Origin
  and Host checks — see docs/mcp.md) with `HttpOptions { port, token, files: false }`. **Off by
  default**; `mcp_set_enabled(true)` starts it, `false` stops it. `mcp.enabled`, `mcp.token`
  (generated with `generate_token`) and `mcp.port` (last port, reused; falls back to any free
  port) are persisted in `settings.json`, and an enabled server is restarted at launch.
- `EngineAccess` is implemented on the **active document**: `with_engine` locks that document's
  session (and refreshes its dirty mirror afterwards); `selection()` returns what the page last
  reported for it (`mcp_set_selection`); `changed(revision, label, tool)` emits
  `kasnak://document-changed` `{doc, revision, source: "mcp", label}` for the document the tool
  worked on, so that tab refreshes (`onDocumentChanged`).
- While the server runs, `write_connection_file` stores `{url, token, pid}` for the stdio bridge
  (`kasnak-mcp --app`); stopping the server or exiting the app removes it (only if it carries
  this process id). `mcp_regenerate_token` sets a new token (`HttpServer::set_token`; old
  sessions end) and rewrites the file.
- `McpStatus.snippets` come from `client_snippets(url, token, Some(<app dir>/kasnak-mcp))`;
  `activity` from `HttpServer::activity()`.
- **Shipping `kasnak-mcp`:** `scripts/build-native.mjs` builds it in release and copies it to
  `src-tauri/sidecar/`; the bundles install it **next to the app executable**: NSIS hook
  (`$INSTDIR\kasnak-mcp.exe`), macOS `bundle.macOS.files` (`Contents/MacOS/kasnak-mcp`),
  deb/rpm/AppImage `files` (`/usr/bin/kasnak-mcp`). Not a Tauri `externalBin`: tauri-build
  insists that external binaries exist at *every* `cargo build` of the app crate (it copies
  them into the target dir), which would break `cargo build/clippy/test -p kasnak-desktop`
  without a prior release build of the sidecar.
- Verified (Windows, dev build): enable → `mcp.json` written (URL, token, our pid);
  `kasnak-mcp --app` initialize + `tools/list` (23 tools) + `add_shape` + `get_stats` on the live
  document; the page refreshed by itself (toast "an AI app changed…", new object in the sequence
  panel); `activity` listed both calls; disable → connection file removed and the bridge reports
  "Kasnak is not running, or … (MCP) is off".

## Window and OS integration

- Window "Kasnak" 1440×900, minimum 1024×680; size, position and maximised state are
  remembered (`tauri-plugin-window-state`, `<app config>/.window-state.json`).
- Title: the shared UI owns it. The main window is created in `setup` (config entry has
  `"create": false`) with a document-title handler that mirrors `document.title`
  (`• name — Kasnak`, localized) to the native title bar. Until the page sets a title, the Rust
  side shows the active document's `name — Kasnak` / `*name — Kasnak`: name = `.kas` file stem,
  else design name, else "Untitled"; "saved" = the snapshot whose `.kas` bytes were written
  (revision tracked through `save_kas` → `host.saveFile` → `mark_saved`; undoing back to it is
  clean again).
- Closing: the close request is held and the page is asked for unsaved changes by dispatching
  a cancelable `beforeunload` event (the UI's guard covers all tabs) — the answer comes back
  through `close_probe_reply`. With unsaved changes a native "Discard and close / Cancel"
  dialog appears. If the page does not answer within 2 s (hung webview), the Rust-side dirty
  flags of **all** documents decide, so the window can always be closed.
- `.kas` file association (installer). The OS passes the document path as the first argument
  (Windows, Linux). The first argument that names an existing file is handed to the UI once
  through `HostApi.startupFile()`; the UI opens it through its normal open path, so file name and
  path are kept for Save. Later launches are forwarded (see Host services).
- `dragDropEnabled: false`: OS file drops reach the webview as normal HTML5 drop events, so
  the shared UI handles drag & drop identically on desktop and web.
- Release builds suppress the WebView's own context menu outside text fields.
- CSP: `default-src 'self'`, IPC endpoints, inline styles allowed (React/Radix style
  attributes; `dangerousDisableAssetCspModification: ["style-src"]` keeps them working), no
  remote content. Dev mode has no CSP (Vite HMR).

## Performance (D-47, measured 2026-10-18)

`cargo test -p kasnak-desktop --release --lib -- --ignored --nocapture timing` measures the Rust
half of each call exactly as the command runs it (request body text → typed arguments → engine →
result JSON text / frame), on the shared dev machine (12 threads, other builds running, ~45 % CPU
load). 2,000-node closed paths; B is a 0.75× copy shifted 25 mm:

| call | smooth circle | 8-petal flower | saw-tooth (sharp corner at every node) |
|---|---|---|---|
| parse + serialise one path (136 KB JSON) | 1.2 ms | 1.8 ms | 1.2 ms |
| boolean union / subtract | 4.0 / 4.1 ms | 4.7 / 3.9 ms | 8.2 / 7.6 ms |
| offset +1 mm round / −1 mm miter | 1.6 / 1.7 ms | 2.0 / 2.2 ms | 38 / 36 ms |
| simplify 0.1 mm | 4.6 ms | 5.4 ms | 10.5 ms |
| break apart | 2.6 ms | 2.1 ms | 3.6 ms |
| divide 0.3 mm | 5.7 ms | 6.0 ms | 27 ms |
| knife 0.3 mm | 7.1 ms | 9.0 ms | 19.5 ms |

The webview adds `JSON.stringify` + UTF-8 encoding of the arguments (≈ 0.5 ms per 2,000-node
path), the IPC transfer and `JSON.parse` of the result (≈ 1.2 ms per path, measured in Chromium,
the engine of WebView2): typical shapes stay around 5–15 ms per round trip, well under the 50 ms
budget; only the saw-tooth worst case gets near it (engine time). An earlier version passed the
paths as ordinary Tauri JSON arguments: Tauri first builds a `serde_json::Value` tree, which alone
cost 7–9 ms per call for these paths, hence the raw JSON bodies.

`density_grid` on a 50,536-stitch design (71 fills): 8.5 ms at 1 mm (the UI's cell size), 14 ms at
0.5 mm, including the frame; the layer bytes are copied once into the response.

Library (K3, `cargo test -p kasnak-desktop --release --lib -- --ignored --nocapture library_timing`):
scan of 302 files (150 `.kas` + 152 DST, 4 threads) 94 ms (≈ 0.3 ms per file, so ~1 s per 3,000
designs); `.kas` thumbnail (stored JPEG) 0.01 ms; rendered 256 px machine-file thumbnail 5.4 ms;
contact sheet of 24 designs 13 ms (44 KB). Reports are the io team's numbers (`docs/reports.md`:
worksheet of 50k stitches 240–265 ms); the adapter only splits the request frame.

## Building

All cargo invocations use the team target dir:

```bash
# type checking / tests (frontend)
pnpm --filter @kasnak/desktop typecheck
pnpm --filter @kasnak/desktop test

# Rust
CARGO_TARGET_DIR=D:/KasnakDev/target-desktop CARGO_BUILD_JOBS=4 cargo build  -p kasnak-desktop
CARGO_TARGET_DIR=D:/KasnakDev/target-desktop CARGO_BUILD_JOBS=4 cargo test   -p kasnak-desktop -p kasnak-thumbnail-windows
CARGO_TARGET_DIR=D:/KasnakDev/target-desktop CARGO_BUILD_JOBS=4 cargo clippy -p kasnak-desktop -p kasnak-thumbnail-windows --no-deps --all-targets -- -D warnings

# run (Vite on :1420 + the app; IPC and close-flow trace in this terminal)
CARGO_TARGET_DIR=D:/KasnakDev/target-desktop CARGO_BUILD_JOBS=4 pnpm --filter @kasnak/desktop tauri dev --no-watch
```

- `--no-deps` keeps clippy on these crates (without it cargo also lints the engine crates).
- `--no-watch`: plain `tauri dev` watches every path dependency and restarts the app whenever
  another team edits an engine crate. (A killed instance shows up as crash recovery on the next
  start, which is also a quick way to test recovery.)
- Single instance: while a Kasnak with the same identifier runs, launching another one only
  forwards its arguments. Set `KASNAK_MULTI_INSTANCE=1` for independent dev/QA instances.
- Debug builds log every IPC call (`[kasnak ipc] stats ok (0.1 ms)`) and every close request
  (`[kasnak window] close request 1: unsaved changes = true (answered by page)`).

### Driving the dev app (QA)
WebView2 exposes the Chrome DevTools Protocol when the app is started with
`WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=9333`. Any CDP client can then
evaluate JS in the real webview (`window.__TAURI_INTERNALS__.invoke(...)` reaches the Rust
commands), dispatch input and capture screenshots (`Page.captureScreenshot`). Native dialogs
are not part of the page; on Windows they can be found with `EnumWindows` and dismissed with
`WM_CLOSE` (= Cancel). Only ever close or kill Kasnak processes you started yourself (track
their PIDs).

## Packaging

```bash
CARGO_TARGET_DIR=D:/KasnakDev/target-desktop CARGO_BUILD_JOBS=4 pnpm --filter @kasnak/desktop tauri build
```

- `beforeBuildCommand` (platform configs) runs `pnpm build && node scripts/build-native.mjs`:
  release builds of `kasnak-mcp` (all platforms), `kasnak-thumbnail-windows` (Windows) and
  `kasnak-cli` (Linux: the `kasnak` binary behind the thumbnailer), copied to `src-tauri/sidecar/`
  and `src-tauri/windows/`; on macOS it also runs `shell/macos/build.sh`.
  `TAURI_ENV_TARGET_TRIPLE` (set by the Tauri CLI) selects the target when cross-building.
- Windows: NSIS installer (`tauri.windows.conf.json` → `targets: ["nsis"]`), English + Turkish
  installer languages, `.kas` association, Start menu and desktop shortcuts, thumbnail provider
  and `kasnak-mcp.exe` via `windows/installer-hooks.nsh`.
- Install modes (MA-02, `windows/install-mode.nsh`). A first install asks on a "Choose Users"
  page (English and Turkish) after Welcome and License, then shows the folder page prefilled for
  the mode, the progress page and the Finish page ("Run Kasnak", checked):
  - **Just for me** (default): `%LOCALAPPDATA%\Programs\Kasnak`, uninstall entry, `.kas`
    association and thumbnail provider under HKCU, the user's own Start menu and desktop; no
    administrator rights, no UAC prompt.
  - **For everyone on this PC**: `C:\Program Files\Kasnak`, HKLM, the all-users Start menu and
    public desktop. The setup runs itself again as administrator with `/AllUsers` (one UAC prompt;
    that copy skips Welcome and License); a declined prompt stays on the page.
  - Silent (`/S`) and passive (`/P`) first installs are just for me. `/AllUsers` and
    `/CurrentUser` choose on the command line; `/AllUsers` without administrator rights stops
    (exit code 740) instead of asking again.
  - An installed Kasnak keeps its mode, so an update (by hand or from the app) shows no mode page
    and never makes a second copy: the user's own install first, then one for everyone. An install
    counts only while its uninstaller exists (an old folder left in `Software\Kasnak contributors`
    does not). A just-for-me install updates without UAC; one for everyone (every 0.3–0.6
    install) asks once, as before.
  - The uninstaller of an install for everyone runs itself again as administrator. Uninstalling
    removes the `.kas` key when Tauri leaves it with an empty class or with Kasnak's own deleted
    class "Kasnak design" (what Tauri writes back after any install over an installed Kasnak; an
    empty HKCU `.kas` would hide the association of a later install for everyone).
  - Built with `installMode: "currentUser"` (no administrator manifest). Tauri's own `"both"` mode
    was not used: it needs administrator rights even for a per-user install, and its page has no
    Turkish text. When the installer offers a new language, add the strings in
    `install-mode.nsh`.
  - Verified (2026-12-13, Windows 11, Turkish UI, test identity `KasnakSetupTest` 1.0.0 → 1.0.1,
    `.kastest`, its own thumbnail CLSID): the just-for-me path end to end without UAC: silent and
    page-by-page first installs (Turkish "Kullanıcı seçimi" page, "Yalnızca benim için" checked),
    update by hand (then: only the progress page; the "running, close it?" question; reopened) and
    `/P /UPDATE /R` (progress only, reopened), same folder and no second copy, uninstall; a
    leftover install-folder key pointing at Program Files (x86) is ignored; `/S /AllUsers`
    without rights exits 740 and changes nothing. The setup's manifest is `asInvoker`. The
    for-everyone path (UAC) was checked by reading the generated script only.
- Maintenance (`windows/maintenance.nsh`). A setup run by hand while Kasnak is installed (any
  version, either mode) skips Welcome, License, users and folder and opens on one page:
  "Kasnak <installed version> is installed in the folder below. What would you like to do?",
  with the folder read-only underneath (updates and repairs stay where Kasnak is; to move it,
  uninstall first). English and Turkish.
  - **Update to <this version>**: the default when this setup is newer. In place, no uninstall
    first (D-70); settings, designs and shortcuts stay as they are (Tauri's update mode).
  - **Repair**: the default for the same version, also offered when this setup is newer. This
    setup's files again, in place, and the Start menu shortcut written again (the Finish page's
    "Create desktop shortcut" box, checked, puts the desktop one back).
  - **Uninstall**: runs the installed uninstaller (its own pages, "delete app data" box), then the
    setup closes. Cancelling the uninstaller comes back to the page.
  - Installed version newer than this setup: the page says so and offers "Install this older
    version anyway" (in place) or Uninstall; nothing is chosen, Next waits and Enter presses
    Cancel.
  - Update and repair show the progress page (it stays, with its details) and then the Finish page
    with "Run Kasnak" checked; after an update the desktop-shortcut box is hidden (update mode
    writes no shortcuts). A running Kasnak is closed only after the user agrees.
  - Passive and silent runs are unchanged: `/P /UPDATE /R` (the in-app updater of 0.7.3 / 0.7.4)
    shows only the progress bar and opens Kasnak again; `/S` shows nothing. They never see the page.
  - Verified (2026-12-13, Windows 11, Turkish UI, test identity `KasnakSetupTest` 1.0.0 / 1.0.1
    built by `tauri build` / `tauri bundle`, just for me, setups run on a separate hidden desktop
    and driven by window messages): first install shows Welcome, License, "Kullanıcı seçimi",
    the folder page with `%LOCALAPPDATA%\Programs\KasnakSetupTest`, progress, Finish ("Run"
    and "Create desktop shortcut" checked; Run started the app). 1.0.1 over 1.0.0: the page with
    "1.0.1 sürümüne güncelle" checked, Repair, Uninstall and the folder; the "running, close it?"
    question; the progress page waits for Next; Finish with Run checked and no shortcut box;
    version 1.0.1, same folder, a file in the app's data folder kept. Same version: Repair checked
    and Uninstall; deleted Start menu and desktop shortcuts came back. 1.0.0 over 1.0.1: "newer
    than this setup", nothing checked, Next and Back disabled, focus on Cancel; Cancel changed
    nothing; "install this older version anyway" installed 1.0.0 in place. Repair chosen with 1.0.1
    over 1.0.0 installed 1.0.1 and restored the Start menu shortcut. Uninstall from the page:
    cancelling the uninstaller returned to the page; uninstalling (delete app data) closed the
    setup and left nothing (files, keys, `.kastest`, shortcuts, app data). `/P /UPDATE /R`:
    progress only, closed by itself, Kasnak reopened. `/S`: no window.
  - Manual test, for everyone (needs a UAC click; not run by an agent). Use the test identity
    above (`--config` with productName `KasnakSetupTest`) on a PC or VM, never over a real
    Kasnak:
    1. First install, choose "For everyone": one UAC prompt; the elevated copy skips Welcome and
       License and shows the folder page with `C:\Program Files\KasnakSetupTest`; Finish with
       "Run" checked; the entry is under HKLM, shortcuts in the all-users Start menu and public
       desktop.
    2. Newer setup by hand: one UAC prompt at start, then the maintenance page with the Program
       Files folder and "Update" checked; progress page; Finish ("Run" starts the app as the
       signed-in user, not as administrator); still one copy, under HKLM.
    3. Same setup again: Repair checked; delete the all-users Start menu shortcut first and check
       it comes back.
    4. Older setup over the newer one: "newer than this setup", nothing checked, Cancel focused;
       Cancel changes nothing.
    5. Declining the UAC prompt at start: the setup closes, nothing changes.
    6. Uninstall from the page: no second UAC prompt (the setup is already elevated); the HKLM
       entry, Program Files folder, shortcuts and `.kastest` key are gone; the setup closes.
    7. `setup.exe /P /UPDATE /R` over a for-everyone install: one UAC prompt, progress only,
       the app reopens.
- Install modes and maintenance come from `windows/installer.nsi`, Tauri's own template patched by
  `scripts/nsis-template.mjs` during `beforeBuildCommand` (not committed; the build stops if a
  Tauri upgrade changes the template under a patch). Output:
  `<target dir>/release/bundle/nsis/Kasnak_<version>_x64-setup.exe`. Add `--bundles msi` for
  an MSI (needs WiX and equivalent hooks — not done).
- A running `target-desktop/release/kasnak-desktop.exe` is locked by Windows, so the release
  link step fails while someone uses that build. Build into another directory instead (for
  example `CARGO_TARGET_DIR=D:/KasnakDev/target-desktop-release`); never close someone else's
  instance to free the file.
- macOS: `targets: "all"` (DMG/app) — not built or tested yet.
  `universal-apple-darwin` would need a universal `kasnak-mcp` (lipo); the script builds for the
  host or the given target only.
- Linux: `.deb` and AppImage, built in Docker (next section). The rpm is configured but not built.
- WebView2 is bootstrapped by the installer when missing (Tauri default `downloadBootstrapper`).
- Icons (D-107): the stitched logo (`assets/logo/kasnak-logo.kas`). `kasnak-icon-1024.png` is used from
  70 px up; below that `kasnak-icon-small-1024.png`, only hoop and leaf, because the details turn to mush.
  After changing one, run `pnpm --filter @kasnak/desktop exec node scripts/icons.mjs`: it writes every PNG,
  the .ico, the .icns and the web edition's PNGs. `kasnak-icon.svg` is the same mark as a vector: copy it to
  `apps/web/public/icons/icon.svg`; the app's top bar and About draw it in `packages/ui/.../shell/Logo.tsx`.

### Linux: .deb and AppImage (Docker)

```bash
sh apps/desktop/scripts/build-linux.sh              # → target-desktop-final/release/bundle/linux/
sh apps/desktop/scripts/build-linux.sh D:/some/dir  # another output folder (Windows: a D:/… path)
```

- Needs Docker with BuildKit (Docker Desktop is fine; on Windows run it from Git Bash). The script
  sends the tracked and new files (`git ls-files`: no `node_modules`, `target*` or build output)
  as the build context to `scripts/linux.Dockerfile` and writes `Kasnak_<version>_amd64.deb` and
  `Kasnak_<version>_amd64.AppImage` to the output folder.
- `linux.Dockerfile`: Ubuntu 22.04 (glibc 2.35, so the bundles run on Ubuntu 22.04+ and
  Debian 12+), Tauri's Linux prerequisites plus `libdbus-1-dev` and `pkg-config` (keyring), Rust
  stable (rustup), Node 22 (from `node:22-bookworm-slim`), pnpm through corepack,
  `CARGO_BUILD_JOBS=2`. It runs `pnpm install --frozen-lockfile` and
  `tauri build --bundles deb,appimage --config '{"bundle":{"createUpdaterArtifacts":false}}'`
  (no update key in the container). BuildKit cache mounts keep the cargo registry, target dir,
  pnpm store and Tauri's tool cache: the first build took 43 min, a rebuild 10 min.
- Downloads: Docker images, apt packages, rustup, crates and npm packages; on the first AppImage
  build Tauri's bundler also fetches `linuxdeploy`, its AppImage plugin and `AppRun` from GitHub.
- Help ▸ About shows the commit as `dev` (the build context has no `.git`).
- deb (`Depends: libwebkit2gtk-4.1-0, libgtk-3-0`): `/usr/bin/kasnak-desktop`, `kasnak-mcp` and
  `kasnak` (CLI), `Kasnak.desktop` with `MimeType=application/x-kasnak-design` (its `Exec` has no
  `%f`; GLib and KDE then append the file), hicolor icons, the MIME XML and the thumbnailer.
- AppImage: the app plus `usr/bin/kasnak-mcp`, no MIME or thumbnailer integration. It bundles
  WebKitGTK and GTK but uses the system's `libwayland-client` and Mesa (`libgbm1`, `libEGL`,
  `libGL`, `libGLESv2`), which desktops have; without `libGLESv2` it exits with code 127.
- Linux keeps the system title bar (D-71 is `#[cfg(windows)]` and the UI checks the user agent).

**Verified (2026-12-12, 0.4.3, headless containers).** The deb installed with
`apt-get install --no-install-recommends ./Kasnak_0.4.3_amd64.deb` in fresh `ubuntu:22.04` and
`debian:12` (the declared dependencies are enough); the AppImage with `--appimage-extract-and-run`
on `debian:12` plus `libgtk-3-0 libgbm1 libegl1 libgl1 libgles2` (a stand-in for a desktop).
Each ran offline (`--network none`) under Xvfb with a session bus:

```sh
dbus-run-session -- xvfb-run -a -s "-screen 0 1440x900x24" sh -c \
  'kasnak-desktop sample.kas & sleep 20; kill -0 $! && import -window root shot.png; kill $!'
```

All three stayed up for 20 s with their WebKit web and network processes, opened the `.kas` given
on the command line (canvas, stitches, sewing order and design panel rendered) and quit on
SIGTERM. The only stderr line is the container's missing accessibility bus (`AT-SPI: Error
retrieving accessibility bus address`). The installed deb also starts without a session bus. From the
installed deb: `kasnak-mcp --help` and `--version`, an MCP stdio `initialize` + `tools/list`,
`kasnak thumbnail sample.kas out.png 256` (the thumbnailer's `Exec` line) gave a 256 px PNG, and
`update-mime-database` registered `application/x-kasnak-design`. Screenshots and stderr are kept
next to the bundles (`smoke-*.png`, `smoke-stderr.txt`).

**Re-checked (2026-12-13, 0.7.0).** The deb in a fresh `ubuntu:22.04` container (the same Xvfb run): it stayed up for 20 s, opened the sample design, and `kasnak-mcp --version` and `kasnak thumbnail` worked; stderr only shows the missing accessibility bus.

Not verified: a real desktop session (window manager and title bar, HiDPI, Wayland, dialogs,
double-clicking a `.kas` and thumbnails in a file manager), the keyring (Secret Service) and the
rpm.

## OS thumbnails (PLAN.md D-35)

Every `.kas` stores `thumbnail.jpg` (512×512 JPEG, stored uncompressed, right after
`manifest.json`; io team) and older files `preview.png` (256×256 PNG with alpha). The three
platform integrations read the zip directly — they never parse `design.json` or run the engine.
Common rules: prefer `thumbnail.jpg`, fall back to `preview.png`; detect JPEG/PNG by signature;
stored or deflated entries; refuse zip64, multi-disk and encrypted entries; cap the central
directory at 4 MB and the image at 32 MB; scale to the requested size keeping the aspect
ratio.

### Windows: thumbnail provider (verified)
- Crate `apps/desktop/shell/windows` (`kasnak-thumbnail-windows`, workspace member) →
  `kasnak_thumbnail.dll`, an in-process COM server implementing `IInitializeWithStream` +
  `IThumbnailProvider`. CLSID `{69776793-D121-46A7-9166-D55BDB438262}`.
- `kaszip.rs` reads the zip through `IStream` (`Stat`/`Seek`/`Read`, only the directory and
  one entry); WIC decodes, `IWICBitmapScaler` (Fant) scales down (never up), the result is copied
  into a 32-bpp top-down DIB: `WTSAT_RGB` for JPEG, `WTSAT_ARGB` for PNG.
- No panic crosses the FFI boundary (`catch_unwind` in every export and COM method → `E_UNEXPECTED`);
  `DllCanUnloadNow` counts objects and server locks.
- Registration (per user, `HKCU\Software\Classes`): `CLSID\{…}` with `InprocServer32` (path,
  `ThreadingModel=Apartment`) and **`DisableProcessIsolation=1`**, `.kas\ShellEx\{e357fccd-a995-4576-b01f-234630154e96}`
  = CLSID, and the CLSID under `…\Shell Extensions\Approved`; then
  `SHChangeNotify(SHCNE_ASSOCCHANGED)`.
  - Why `DisableProcessIsolation`: Windows runs thumbnail providers in an isolated host
    (`dllhost /Processid:{AB8902B4-…}`, "Thumbnail Cache Out of Proc Server"), and that host does
    not see per-user COM classes — on this machine activation failed with `REGDB_E_CLASSNOTREG`
    while the same registration worked in-process. A per-user provider therefore runs inside
    Explorer; it is defensive Rust with bounded memory for that reason. A future per-machine
    (HKLM) install could keep isolation and drop the flag.
- Installer: `windows/installer-hooks.nsh` (`NSIS_HOOK_POSTINSTALL` / `NSIS_HOOK_PREUNINSTALL`)
  installs the DLL into `$INSTDIR`, writes/removes the keys above under `SHCTX` and notifies the
  shell. Explorer may hold the DLL loaded, so upgrade/uninstall rename it to a temporary name
  before deleting it.
- Development registration: `regsvr32 kasnak_thumbnail.dll` (calls `DllRegisterServer`, HKCU
  only, same keys) and `regsvr32 /u kasnak_thumbnail.dll`. Register a *copy* of the DLL, not the
  one in the target dir, or Explorer will lock your build output.
- Test harness `cargo run -p kasnak-thumbnail-windows --example thumbtest -- …`:
  `mkkas out.kas` (test file with a 512×512 JPEG), `dll <dll> <file> <cx> <out.png>` (direct
  `DllGetClassObject`, no registry), `com <file> <cx> <out.png>` (`CoCreateInstance` through the
  registration), `shell <file> <cx> <out.png>` (`IShellItemImageFactory::GetImage`, the same path
  Explorer uses), `register <dll>` / `unregister`.
- Verified on Windows 11 (2026-10-17): JPEG 512→256/200/64 (`WTSAT_RGB`), PNG preview 256→96
  (`WTSAT_ARGB`), garbage file → `E_FAIL`, shell extraction through the HKCU registration, then
  unregistration leaves no keys. Explorer itself was not opened (owner's session); the installer
  hooks were compiled by makensis but the installer was not run.

### macOS: Quick Look thumbnail extension (unverified)
- `shell/macos/Sources/ThumbnailProvider.swift` (`QLThumbnailProvider`, principal class
  `KasnakThumbnailProvider`) + `KasZip.swift` (same zip rules; raw DEFLATE via the Compression
  framework; the file is memory-mapped). `Info.plist`: extension point
  `com.apple.quicklook.thumbnail`, `QLSupportedContentTypes = [org.kasnak.kas]`, bundle id
  `org.kasnak.desktop.thumbnail`, macOS 10.15+. Sandboxed (`KasnakThumbnail.entitlements`).
- `shell/macos/build.sh` compiles a universal (arm64 + x86_64) `build/KasnakThumbnail.appex`
  with `swiftc` (`-e _NSExtensionMain`, no Xcode project) and signs it (ad hoc, or
  `APPLE_SIGNING_IDENTITY` with hardened runtime). `tauri.macos.conf.json` copies the `.appex`
  to `Kasnak.app/Contents/PlugIns/`.
- UTI: `tauri.conf.json` `fileAssociations[0].exportedType` declares `org.kasnak.kas`
  (conforms to `public.data`, `public.zip-archive`) — Tauri writes `UTExportedTypeDeclarations`
  and `LSItemContentTypes`; `rank: Owner`.
- **Not built or run yet** (no Mac here). CI job outline (`macos-14`, Xcode 15+):
  1. checkout; install Rust (both Apple targets), Node 24, pnpm; `pnpm install`.
  2. `sh apps/desktop/shell/macos/build.sh --selftest tests/samples/*.kas` (compiles the
     extension and runs the KasZip self test on sample files).
  3. `pnpm --filter @kasnak/desktop tauri build` (host arch; universal needs a universal
     `kasnak-mcp`).
  4. `codesign --verify --deep --strict Kasnak.app`; copy the app to `/Applications`, launch it
     once, then `pluginkit -m -v -p com.apple.quicklook.thumbnail | grep org.kasnak` and
     `qlmanage -t -s 256 -o out/ sample.kas` → `out/sample.kas.png` must exist.
  5. For releases: `APPLE_SIGNING_IDENTITY`, notarization (the app and its PlugIns).
- **Signed and notarized releases (2026-12-18).** The Mac build signs with the owner's Developer ID
  and Apple notarizes it: Tauri reads `APPLE_SIGNING_IDENTITY` and `APPLE_API_KEY` /
  `APPLE_API_ISSUER` / `APPLE_API_KEY_PATH` (an App Store Connect team key; individual keys are
  refused). `build.sh` signs the `.appex`, `build-native.mjs` signs `kasnak-mcp` (Tauri signs the
  app and its main program, not this helper; Apple refuses an unsigned one), both with hardened
  runtime and a secure timestamp. The certificate, its password and the key stay on the build Mac,
  outside the repository; over SSH the login keychain is locked, so the build script puts the
  certificate in a temporary keychain first in the search list and deletes it afterwards. Checked
  with `spctl -a -vvv -t exec Kasnak.app` → "accepted, source=Notarized Developer ID". A new Apple
  team's first notarizations can take hours; when Tauri's wait times out, `xcrun notarytool wait`
  with the submission id, then `xcrun stapler staple`.

### Linux: freedesktop thumbnailer (CLI owned by the engine team)
- `src-tauri/linux/kasnak.thumbnailer` → `/usr/share/thumbnailers/kasnak.thumbnailer`
  (`Exec=kasnak thumbnail %i %o %s`, `TryExec=kasnak`), and `src-tauri/linux/kasnak-mime.xml` →
  `/usr/share/mime/packages/kasnak.xml` (`application/x-kasnak-design`, `*.kas`, sub-class of
  `application/zip`, magic `manifest.json` as the first entry). Both are added to the deb and rpm
  packages in `tauri.linux.conf.json`; dpkg/rpm triggers run `update-mime-database`.
- The `kasnak thumbnail <in> <out.png> <size>` command comes from the engine team's CLI;
  `build-native.mjs` builds `kasnak-cli` on Linux and the deb/rpm install it as `/usr/bin/kasnak`
  (like `kasnak-mcp`). Verified from the installed deb (Ubuntu 22.04, Debian 12): the command
  writes the 256 px PNG and the MIME type is registered. Not yet seen in a file manager.

## Title bar (D-71)

On Windows the main window has no system title bar (`window::create_main_window`:
`decorations(false)`, `shadow(true)`; Tauri keeps edge resizing). The UI draws it
(`packages/ui/src/components/shell/TitleBar.tsx`): the tabs, a drag area (mousedown →
`startDragging`, double-click → maximize) and the window buttons, through `HostApi.window`
(`desktopWindow()` in `src/engine/host.ts`, permissions in `capabilities/default.json`). Close
is a normal close request, so the unsaved-changes question still comes. The window title is
still set for the taskbar and Alt+Tab. Other systems keep the system title bar.

QA note: a dev instance started while the installed Kasnak runs needs its own WebView2 folder
(`WEBVIEW2_USER_DATA_FOLDER=<temp dir>`), or WebView2 refuses the different browser arguments
(HRESULT 0x8007139F).

## Updates (D-68)

The app updates itself through `tauri-plugin-updater` (`src-tauri/src/updates.rs`,
`src-tauri/src/file_update.rs`, host `updates` in `src/engine/host.ts`, UI in
`packages/ui/src/app/updates.ts`): Help ▸ Check for updates, and a quiet check 8 s after every start
and every 6 hours while Kasnak is open (Settings ▸ "Check for updates" turns it off, setting
`updates.auto`). A found update shows a button in the top bar, "Update to <version>" (D-104); its
menu opens the release page or skips that version (setting `updates.skip`; Help ▸ Check for updates
still finds it). Installing is refused while a document has unsaved changes. A download whose signature does not
match `plugins.updater.pubkey` in `tauri.conf.json` is refused before anything changes.

**Windows: only the program files, no setup window.** The app reads the feed key
`windows-x86_64-files`: `Kasnak_<version>_x64-files.zip` with exactly `kasnak-desktop.exe`,
`kasnak-mcp.exe` and `kasnak_thumbnail.dll` (everything the setup puts in Kasnak's folder except
`uninstall.exe`, which stays from the last full install). After the download (progress in the UI):
1. The zip is unpacked into `<local app data>\update\` (`%LOCALAPPDATA%\org.kasnak.desktop\update`);
   a zip with any other content is refused.
2. The swap, in the folder of the running exe: per file, the live file is renamed to `<file>.old`
   (Windows allows renaming a running exe or a DLL Explorer has loaded; while an older `.old` can't
   be deleted, `<file>.1.old`, …) and the new one is copied in. Any failure puts every file back, so
   the install is never half-updated. Then `DisplayVersion` of
   `Software\Microsoft\Windows\CurrentVersion\Uninstall\<productName>` is set (Settings ▸ Apps and the
   setup's maintenance page read it), in HKCU (just for me) or HKLM (for everyone; the 32-bit view,
   where the 32-bit setup wrote it): whichever entry's `InstallLocation` is this folder.
3. A folder the user can't write (Program Files, an install for everyone): the app runs its own exe
   as administrator (`ShellExecuteExW` "runas": one UAC prompt) with the hidden arguments
   `--apply-update <staging> <productName> <version>` and waits. That process only does step 2 and
   exits: no window, never starts Kasnak; an error goes to `update\apply-error.txt` for the app to
   show. Declining the prompt: "... the Windows prompt was declined: nothing was changed".
4. Restart: the app starts the new `kasnak-desktop.exe --after-update=<pid>` (path taken before the
   swap) and exits cleanly (`crashes/expected-exit` is written as well, in case it is killed first).
   The new process waits up to 10 s for that pid before the single-instance check, which would
   otherwise hand the start to the exiting process.
5. Every start deletes leftover `.old` files of those three files and the `update` folder,
   ignoring failures: a file still in use goes next time; a per-machine `.old` a normal user can't
   delete goes with the next elevated swap, or with the uninstaller (`installer-hooks.nsh`).

The feed key `windows-x86_64` (the setup) stays: Kasnak 0.7.3 / 0.7.4 read it and update once more
through `setup.exe /P /UPDATE /R`. macOS and Linux: the plugin installs the bundle, then the app
restarts. The three file names are a contract with every installed copy (`FILES` in
`file_update.rs`, the zip in `updater-feed.mjs`): a release that adds, removes or renames a program
file can't be a files update for older copies (they refuse the zip); it needs a new feed key and the
setup for those copies.

- Verified, just for me (2026-12-13, Windows 11; test identity `KasnakSetupTest` 1.0.0 / 1.0.1 with
  a throwaway key, feed written by `updater-feed.mjs --config <test config> --base-url
  http://127.0.0.1:<port>` and served locally, app driven through WebView2 remote debugging on a
  hidden desktop, single-instance on): a zip with one changed byte was refused ("The signature
  verification failed"), nothing changed (hashes, file IDs, `DisplayVersion`, no `update` folder).
  The good zip: no setup or uninstaller process at any point; the old process exited and
  `kasnak-desktop.exe --after-update=<old pid>` came up as 1.0.1 by itself (`plugin:app|version`);
  all three files new (new NTFS file IDs, the exe's hash that of the zip), `uninstall.exe`
  untouched, HKCU `DisplayVersion` 1.0.1, a setting saved under 1.0.0 still there, no `.old` files
  and no `update` folder after that start. A second start while Kasnak runs exits at once (handed
  over); one with `--after-update=<pid of the running app>` exited after 10.05 s (the wait comes
  first). `kasnak-desktop.exe --apply-update <staging> KasnakSetupTest <version>`, run directly
  while the app ran: a staging folder missing `kasnak-mcp.exe` gave exit code 1, the error in
  `apply-error.txt` and nothing changed; a complete one swapped the files (`.old` files left beside
  them), set `DisplayVersion`, started nothing; the next start removed the `.old` files.
- Manual test, for everyone (needs a UAC click; not run by an agent). Same test identity, feed and
  key, on a PC or VM, never over a real Kasnak:
  1. Install test 1.0.0 "For everyone" (`C:\Program Files\KasnakSetupTest`, HKLM). Serve the 1.0.1
     zip and feed, start the app as a normal user, Help ▸ Check for updates ▸ Update now.
  2. One UAC prompt, for the app's own `kasnak-desktop.exe`. Allow it: no other window; the app
     closes and opens again as 1.0.1, not elevated (Task Manager ▸ Details ▸ Elevated: No); the
     three files in Program Files are the zip's (hashes); `reg query
     "HKLM\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\KasnakSetupTest" /v
     DisplayVersion` says 1.0.1; Settings ▸ Apps shows 1.0.1.
  3. The `.old` files stay in Program Files (a normal user can't delete them). Serve 1.0.2 and
     update again: they are gone afterwards, the new `.old` files take their place.
  4. Serve 1.0.3 and decline the UAC prompt: the error says the prompt was declined and nothing was
     changed; files, `DisplayVersion` and the running app unchanged.
  5. Uninstall from Settings ▸ Apps: the folder goes, `.old` files included, and the HKLM entry.

**Signing key.** `C:\Users\<release user>\.kasnak-release\kasnak-updater.key` (no password; never
in the repository; keep a backup offline). `bundle.createUpdaterArtifacts` is on, so
`tauri build` needs the key and writes `Kasnak_<version>_x64-setup.exe.sig` next to the
installer. A local test build without the key:
`--config {bundle:{createUpdaterArtifacts:false}}`.

**Release** (D-100: all three systems side by side, about 10 minutes instead of 17).
```bash
export TAURI_SIGNING_PRIVATE_KEY=C:/Users/<release user>/.kasnak-release/kasnak-updater.key TAURI_SIGNING_PRIVATE_KEY_PASSWORD=
export KASNAK_MAC=<user>@<mac host>   # a Mac with ~/kasnak-build/build-mac.sh (SSH key login)
sh apps/desktop/scripts/release.sh   # → target-desktop-final/release/bundle/{nsis,linux,macos}/ + latest.json; logs in target-desktop-final/release-logs/
```
`release.sh` runs the Windows build here (`KASNAK_WINDOWS_JOBS`, default 6), the Linux build in
Docker (`build-linux.sh`, `KASNAK_LINUX_JOBS`, default 6; it used 2) and the macOS build on the Mac
(the commit goes over as a git bundle; the Mac packs `Kasnak.app` as
`Kasnak_<version>_aarch64.app.tar.gz` and both that and the dmg come back here) at the same time,
then runs `updater-feed.mjs`. Only this PC holds the key: the Mac and Docker builds are unsigned and
the feed script signs their update files here.
The feed script zips the three program files from where the setup took them
(`<target dir>/release/kasnak-desktop.exe`, `src-tauri/sidecar/kasnak-mcp.exe`,
`src-tauri/windows/kasnak_thumbnail.dll`) with Windows' own `tar.exe`, signs the zip with
`tauri signer sign --app-version <version>` (the key from the same environment: text or a path)
and writes `Kasnak_<version>_x64-files.zip` + `.sig` and `latest.json` next to the setup in
`release/bundle/nsis/`. It also signs the macOS app archive (`darwin-aarch64`), the AppImage
(`linux-x86_64-appimage`) and the .deb (`linux-x86_64-deb`) when they are there (the updater looks
for `<os>-<arch>-<bundle type>` first): on macOS the updater swaps `Kasnak.app` and restarts, an
AppImage replaces itself, and a .deb install runs `dpkg -i` through `pkexec` (one password prompt). Then create the release `v<version>` in this
repository (`Kasnak/Kasnak`, public since D-106) with the setup, the files zip,
both `.sig` files, the dmg, the Mac app archive, the .deb, the AppImage and `latest.json` as assets (`latest.json` last): the app reads
`https://github.com/Kasnak/Kasnak/releases/latest/download/latest.json`.

**Last step of every release: put the web edition online.** Once the version is on `main`:
```bash
gh workflow run publish.yml --repo Kasnak/app.kasnak.org   # about 7 minutes; then https://app.kasnak.org has the new version
```
Do not wait for the half-hourly check there: GitHub had not started it once in its first ten hours.

Kasnak 0.7.3 to 0.7.8 read `Kasnak/kasnak-releases` (D-98) instead: the first release after 0.7.8 must
also put its `latest.json` (the same file, its links point here) on a release there, or those copies
never hear of it. Keep that repository online (archived is fine): a copy that skipped that update
still asks there. `--base-url` points the
feed at another host. Without a published feed, install a new build on a PC with
`Kasnak_<version>_x64-setup.exe /P /UPDATE /R` (no wizard pages).

## Crash logs (MA-15)

Nothing is ever sent by Kasnak itself: logs stay in `<app data>/crashes/` (`%APPDATA%\org.kasnak.desktop\crashes`
on Windows) until the user copies one into a report (`src-tauri/src/crash.rs`, UI in `packages/ui/src/crash/`).

- **Rust panic:** a panic hook (installed first in `setup`) writes `crash-<UTC time>-<ns>.log` and
  keeps the newest 10: kind, time, version and commit (`KASNAK_COMMIT` from `build.rs`, "dev"
  outside git), OS and version, the panic message and place, thread, backtrace, and the last 200
  recent warnings / errors of the run (failed IPC calls, MCP start errors, UI errors; the app has
  no other log). Panics caught inside a command are logged the same way. The user's account and
  home folder names in paths become `<user>`.
- **UI crash:** an error boundary around the editor shows a full-window message ("Kasnak ran into
  a problem": Reload, Report a problem) and writes the error and component stack through
  `crash_report_write`; `window.onerror` and unhandled rejections are logged too (each message
  once, at most 5 per page). Reload keeps the work: desktop documents live in the Rust process
  and re-attach; the web edition autosaves first and offers the recovery after the reload.
- **Next start:** a session marker left behind (see Autosave / crash recovery) means the last run
  closed unexpectedly; `crash_status` says so once and the UI shows a toast with Report a problem /
  Show logs / dismiss. An update's exit is announced (`crashes/expected-exit`) and does
  not count.
- **Help ▸ Report a problem…** (also in the command palette) opens the function panel: version,
  system, the newest crash log (an "include" box, the text can be read first), "What happened?",
  Copy report, Show logs folder (`revealPath`), Open issue page (GitHub `issues/new` with title and
  body in the link, cut to 8000 characters; the panel says the page is public and
  offers to send the copied report by email or message instead).
- **Web edition:** the last 10 errors in `localStorage` (`kasnak:crashes`), the same panel without
  the folder.

## Known gaps

- macOS bundle (sidecar, Quick Look) is written but not built or tested.
- Linux deb and AppImage are built and smoke-tested in headless containers only, not on a real
  desktop; the rpm is not built (see Linux: .deb and AppImage).
- In-app updates on macOS and Linux (D-100) use the updater plugin's own install and are not yet
  tested on a real Mac or Linux desktop.
