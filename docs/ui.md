# @kasnak/ui — the shared editor UI

`packages/ui` is the whole Kasnak editor as one React component, used by the desktop app
(Tauri) and Kasnak Web (WASM):

```tsx
import { KasnakApp } from '@kasnak/ui';
import '@kasnak/ui/styles.css';

<KasnakApp engine={engine} />   // engine: EngineApi from @kasnak/engine-api
```

The UI talks to the engine **only** through `EngineApi` (`packages/engine-api`). Everything the
edition can or cannot do comes from `engine.platform` and `engine.features` (web lite hides AI,
auto-digitize, system fonts, realistic rendering and advanced stitches, and enforces
`maxStitches` / `maxObjects`).

Also exported: `createMockEngine()` — an in-memory `EngineApi` for tests and demos.

## 1. Layout (PLAN §9.1)

```
┌ TopBar: logo · File Edit Arrange View Help · doc name · undo/redo ·· machine+hoop · fabric · AI · settings · Export ┐
├ ToolBar ┬ CanvasView (background SVG → WebGL stitches → overlay SVG, rulers, tool hint)  ┬ Properties ┤
│ tools   │   SimulatorBar (when open)                                                    │ (+ AI panel)│
│ swatch  ├ SequencePanel ("color film": color blocks → object cards)                     │            │
├ StatusBar: size · stitches · colors · trims · time · warnings popover ·· zoom ───────────┴────────────┤
```

CSS grid in `styles/index.css` (`.kasnak-app`), responsive down to ~760 px (the right panel moves
under the canvas). The **top bar** adapts by measurement rather than breakpoints (text widths
differ per language): it renders at compact level 0 and, while its content overflows, steps up —
1 desktop link → icon, 2 pickers lose their sub-line, 3 pickers icon-only, 4 menus fold into one
☰ menu (File/Edit/Arrange/View/Help submenus), 5 no logo text / desktop link (moves into ☰),
6 icon-only Export, 7 no fabric picker / settings button, 8 no machine picker (both stay in the
Design panel and ☰ ▸ Help). Any width change resets to level 0. The document name keeps ≥ 64 px
and truncates with an ellipsis. The **status bar** uses container queries: low-priority items
hide first; the warnings button and zoom controls never shrink or overlap.

## 2. Architecture

```
src/
  KasnakApp.tsx        creates store + i18n + controller per instance, theme, title, shortcuts
  app/                 context hooks, action registry (menus/palette/shortcuts), arrange,
                       templates, translated labels, duration text
  store/store.ts       Zustand store (state shape + derived selectors)
  store/controller.ts  every engine interaction: command queue, mirror refresh, previews,
                       files, autosave/recovery, AI flow, prefs
  canvas/              CanvasView, background (fabric/hoop/grid), overlay, rulers, empty state,
                       tool options bar, context menu, renderer factory
  tools/               tool state machines (select, shapes, line/satin, pen, freehand, text,
                       hand, nodes, measure) + handle geometry
  components/          shell (top bar, tool bar, sequence, status, simulator, toasts),
                       panels (design, object, stitch params, text, transform, palette),
                       dialogs, ai, common controls
  lib/                 pure helpers (geometry, bezier, shapes, simplify, color/CIEDE2000, view
                       math, stitch buffer, objects, format) — unit tested
  i18n/                en.ts (source of keys), tr.ts (typed as the same shape)
  testing/             mock engine (+ tiny stroke font), Vitest setup
  styles/index.css     all styles (plain CSS, custom properties, light/dark)
dev/                   dev harness (mock engine) — `vite.config.ts` points Vite here
```

### The engine is the source of truth

The store holds a **mirror**: `design`, `doc` (DocState), `stats`, `warnings`, `bounds`,
`pattern`. After every document change the controller calls `state()` + `design()` (awaited, so
the next queued command sees fresh data) and then refreshes the heavy data — `pattern()`,
`objectBounds()`, `stats()`, `validate()` — and the selection data (`objectOutlines`,
`objectStitches`) asynchronously; newer refreshes win (generation counters).

### Commands

- `controller.exec(build)` runs `build(design)` **when its turn in the queue comes**, so quick
  successive edits never overwrite each other. Every user command is wrapped in a labelled
  `batch` → one undo step. The label is stored as a **key** (`cmdLabel('cmd.move')` →
  `k:cmd.move`, with JSON arguments; `$t:<key>` arguments are translated too) and translated when
  shown (`displayLabel`), so "Undo …" follows the current language. The engine's own fixed
  labels ("Auto-sequence", "Import SVG", …) are mapped to keys as well.
- `controller.updateObjects(ids, mutate, label)` is the common case (one batch of
  `update_object`).
- Web limits: `exec` refuses commands that would exceed `features.maxObjects` with a clear toast;
  export is blocked above `features.maxStitches` (status bar shows `n / 30,000`).

### Live preview

While a slider/number/scrub/drag/node edit is in progress the UI calls
`controller.preview(cmd)` → `engine.previewPattern(cmd)` (throttled: one request in flight, the
latest pending one wins) and shows `previewPattern` instead of `pattern`. Releasing commits one
command; any commit ends the preview gesture and the refreshed pattern replaces the preview
without flicker. Esc cancels (`cancelPreview`).

Moves/scales/rotations additionally set `dragTransform`: the overlay transforms the selection
outline/box instantly, and the renderer overlay draws the selected objects' stitches transformed
on the client, so the drag never waits for the engine.

### Rendering

`canvas/renderer.ts` wraps `createStitchRenderer` from `@kasnak/renderer` (WebGL2, Canvas2D
fallback, inert in jsdom). `CanvasView` subscribes to the store outside React and pushes pattern
/ view / options / overlay, then `requestRender()` (rAF-coalesced). Layers: background SVG
(fabric inside the hoop, adaptive grid) → stitch canvas (transparent) → overlay SVG (hoop
outline, outlines, handles, previews, warnings, entry/exit pins, simulator needle) → rulers.
The **selected object** is shown by its SVG outline + box; the renderer overlay
(`setOverlay(objectStitches)`) is used during drags, in the object's own thread colour, so colours
and layering stay true at rest (decision, see the report).

View math (`lib/view.ts`) matches the renderer contract (`zoom` = CSS px per mm, origin = hoop
centre, Y down). Wheel: classic mouse wheel = zoom to cursor; Ctrl/⌘ + wheel or pinch = zoom;
trackpad scroll = pan; Shift + wheel = horizontal pan. Space-drag / middle-drag / Hand tool pan.

## 3. Store (Zustand)

One vanilla store per `<KasnakApp/>` (`createAppStore`), read with `useApp(selector)` (strict
equality) or `useAppShallow(selector)`. **Selectors must return stable references** — use
`EMPTY_THREADS` / `EMPTY_OBJECTS` instead of `?? []` (a new array per read loops React).

| Slice | Fields |
|---|---|
| document mirror | `design`, `doc`, `stats`, `warnings`, `bounds`, `pattern`, `previewPattern`, `savedRevision`, `file` |
| catalogs | `machines`, `fabrics`, `charts`, `fonts` |
| selection | `selection`, `hover`, `outlines`, `overlayBuffer` |
| view | `view`, `viewport`, `renderMode`, `showJumps`, `showGrid`, `showRulers`, `simulator` |
| tool | `tool`, `polygonSides`, `starPoints`, `toolPreview`, `dragTransform`, `dragAngle`, `dragPin`, `activeThread`, `clipboard` |
| ui | `language`, `theme`, `aiOpen`, `aiProvider*`, `aiMessages`, `sequenceOpen`, `dialog`, `toasts`, `busy`, `focusField` |

`isDirty = doc.revision !== savedRevision`. Settings persisted with `host.saveSetting`
(`ui.language`, `ui.theme`, `ui.showGrid`, `ui.showRulers`, `ui.showJumps`, `ui.renderMode`,
`ui.sequenceOpen`, `ui.firstRunDone`, `ui.defaultMachine`, `ai.provider`).

## 4. Tool system

A tool (`tools/types.ts`) is a plain object created per activation with a `ToolContext`
(`controller`, `store`, `t`, `px()` screen→mm, `toScreen()`):

```ts
interface Tool {
  id: ToolId; cursor: string;
  down?(e); move?(e); up?(e); doubleClick?(e);   // e: CanvasPointer { world, screen, shift, alt, mod, … }
  key?(e: KeyboardEvent): boolean;               // gets keys before global shortcuts
  cancel(): void;                                // Esc / switch
  dispose?(): void;                              // switched away
  hint(): string;                                // i18n key for the hint bar
}
```

Tools never render: they publish feedback via `toolPreview` / `dragTransform` / `dragAngle` /
`dragPin` and commit through the controller. New shapes use `newObject` (via
`makePathObject`) with the active thread; closed → fill, open → run; then the select tool is
re-activated.

| Tool | Key | Notes |
|---|---|---|
| Select | V | click = `hitTest`; Shift toggles; drag inside the selection box or on an object = move; empty drag = marquee (`objectsInRect`); 8 scale handles (corners keep proportions, Shift frees; Alt from centre) + rotate handle (Shift = 15°); stitch-angle knob for fill, satin and text (dragging an Automatic satin/text handle makes the angle Fixed; one undo step, live preview); pinned entry/exit markers; arrows nudge 0.5 mm (Shift 5 mm) |
| Edit nodes | N | drag nodes/handles (smooth/symmetric mirror, Alt breaks), click a segment to add a node, Delete removes, C toggles corner/smooth; double-click a path with Select also enters it |
| Rectangle / Ellipse / Polygon / Star | R / E / – / – | drag (Shift = square, Alt = centre); click = 30 mm shape; sides/points in the tool bar |
| Line | L | click points, Enter/double-click finishes (run), click the first point closes (fill) |
| Pen | P | click = corner, drag = smooth handles, click the first node closes |
| Freehand | F | RDP simplify + Catmull-Rom smoothing; ending near the start closes |
| Satin line | S | open centre line with `SatinParams.width`; closing on the first point makes a closed path with `centre_line: true` (a border loop of `width`) |
| Text | T | click places a text object (default text) and focuses the text field |
| Hand | H | pan |
| Measure | M | distance and angle |

**Add a tool:** add the id to `ToolId` (store.ts), write `createXTool(ctx)` in `tools/`, register
it in `tools/index.ts` (`createTool`, `TOOL_KEYS`), add an icon in `app/actions.ts`
(`TOOL_ICONS` + a `tool(...)` action), put it in a `ToolBar` group, add `tools.x` and
`hints.x` strings to `en.ts` and `tr.ts`.

## 5. Actions, menus, shortcuts

`app/actions.ts` is the single registry: id, group, i18n label, icon, key combos, `enabled(s)`,
`available` (feature flags), optional `dynamicLabel` (Undo X). Menus, the command palette
(Ctrl/⌘+K), the context menu and the keyboard handler (in `KasnakApp`) all read it. Key combos are
normalised by `eventCombo` (`mod+shift+z`, `delete`, `+`). While typing in a field only the file
shortcuts and Ctrl+K work. The active tool sees keys first (Enter/Backspace/arrows).

Shortcuts: Ctrl+Z / Ctrl+Y / Ctrl+Shift+Z, Ctrl+N/O/I/S/Shift+S/E/Shift+E, Del/Backspace,
Ctrl+D/C/X/V/A, Esc (cancel gesture → leave tool → deselect), V R E P L T S F H N M, + / − / 0
(fit) / 1 (100 %), Shift+2 (selection), Ctrl+' grid, Ctrl+Shift+J jumps, Ctrl+Shift+R simulator,
Ctrl+Shift+T realistic, Ctrl+Shift+A AI, Ctrl+, settings, ? shortcuts.

## 6. Panels and dialogs

- **Properties** (`components/panels`): nothing selected → `DesignPanel` (name, stats, machine,
  hoop, fabric + stabiliser notes, travel/trim thresholds, palette: add/edit/delete thread, color
  picker with live preview, thread chart + "match all" and per-thread nearest matches by
  CIEDE2000). One object → `ObjectPanel` (name, visible/locked, thread, text section, stitch type,
  parameters from `paramDefs.ts` with common ones first and an **Advanced** disclosure, underlay
  auto/none/custom layers, lock stitches, position/size/rotation/flip, entry/exit pins).
  **Stitch angle** (`AngleControl`, identical for fill, satin and text): fill has a fixed angle;
  satin and text have Automatic (`angle_deg: null`, stitches turn with the shape / each glyph) or
  Fixed. Fixed shows a draggable dial, the number with a slider and quick buttons 0/45/90/135
  (0° = horizontal, clockwise positive, stored in [0, 180)). Contour shows a hint that it has no
  angle. In a multi-selection the angle applies to every fill / satin / text object as one batch
  (`withAngle`; fills ignore Automatic).
  Satin on a closed path shows "Border along the outline" (`centre_line: true`, `width` applies) /
  "Fill the shape" (auto columns); `width` is shown only for centre lines (`isCentreLine`).
  Several → `MultiPanel` (common thread/stitch type as one batch, transform of the group).
  **Add satin border** (panel button, Edit menu, context menu) copies a closed shape as a satin
  `centre_line` border, inserted right after it in the next palette colour that stands out from
  the shape and the fabric (CIEDE2000), one undo step, selected
  afterwards. Stitch-only (imported) objects resized beyond ±10 % show a warning banner, a toast
  when the limit is crossed, and an `imported_scaled` check in the status bar (PLAN §9.3).
- **Add a parameter:** add a `ParamDef` in `paramDefs.ts` (unit, range, step, slider, advanced,
  `pro` = advanced-stitches only, `centreLineOnly`), and `params.<key>` (+ optional `paramHints.<key>`)
  strings. `NumberField` previews while scrubbing (drag the label), sliding or arrow-keying and
  commits once.
- **Add a panel section:** a component receiving `{ obj, preview, commit, cancel }` from
  `useObjectEdit(ids)`; use `preview(mutator)` while dragging and `commit(mutator, label)` on
  release.
- **Dialogs** are a union in `store.dialog` rendered by `DialogHost`: export (formats with the
  machine's preferred first, file name, checks summary), export PNG, image → embroidery (uses the
  optional `analyzeImage`: suggested colour count prefilled — 0 = automatic up to 12, max 32 —,
  main colours, design proportions, and the detected background colour shown next to "Remove
  background" because removal is colour-based and also drops same-coloured details), SVG import options, settings, unsaved-changes guard,
  crash recovery, first launch (language, machine / "I don't know", three templates),
  command palette, shortcuts, AI providers, AI consent. **Add a dialog:** add a variant to
  `DialogState`, a component, a `case` in `DialogHost`, open it with `controller.openDialog`.

## 7. Files, autosave, recovery

**New** runs as one queued operation (input that arrives meanwhile is applied afterwards) and
gives the fresh document the user's defaults — saved default machine, thread names in the UI
language — *without* an undo step: the defaults are applied, then the document is reloaded from
`.kas` bytes, which clears the history (`setupFreshDocument`; also used at start and when a
machine file / SVG opens as a new document). Placeholder names ("Untitled") count as no name:
the title and the default Save/Export names come from the opened file.
Open (`.kas` replaces the document; SVG asks for width/centre; machine files open as a new
document named after the file, with the default machine). On start, `host.startupFile()` (when the
host provides it) is opened through the same path, keeping the file name and path for Save, Import (adds SVG/machine files), drag & drop on the canvas
(images go to image → embroidery). Save writes to the known path on desktop, otherwise Save As
(`saveKas` → `host.saveFile`). New/Open ask to save unsaved work; `beforeunload` guards the
window. Autosave every 60 s when dirty (`host.autosave`); on start `host.takeRecovery()` offers
to restore. Clean save / new / open → `host.clearRecovery()`. The window title is
`• name — Kasnak`.

## 7b. AI apps (MCP, D-32)

When `engine.mcp` exists, Settings has an **AI apps (MCP)** section (`McpSection`): an
off-by-default switch with a plain explanation; on the desktop the local endpoint, the bearer
token (masked; show, copy, regenerate) and each client snippet with a copy button; on the web the
WebMCP availability ("your browser doesn't support WebMCP yet" when missing); and the recent
tool calls (refreshed every few seconds while open). The status bar shows an **AI apps on** pill
while MCP is enabled; clicking it opens that section.

The controller subscribes to `engine.onDocumentChanged`: on an event it re-reads design and state
*in place* (view, file name and the selection of objects that still exist are kept, a running
preview is cancelled), marks the document unsaved and shows a toast — "Changed by an AI app:
<label>" with an **Undo** action (`mcp`), the restart notice (`engine-restart`), or a generic
notice (`external`).

## 8. AI assistant (desktop, `engine.ai`)

Provider picker (local/cloud badge), provider settings (presets, base URL, model list,
API key → host keychain, test connection), one-time consent dialog before the first request to a
non-local provider (then `consented: true` is saved), chat; a reply with a proposal lists its
changes and offers **Preview** (`previewPattern(proposal)`), **Apply** (`apply` = one undo step)
and **Discard**; token usage when reported; errors inline (shown as returned). A proposal remembers the
`DocState.revision` it was computed on: after any later edit Apply is disabled with "The design
changed since this suggestion — ask again" (Preview still works), because a proposal carries
whole objects and would overwrite newer edits.

## 9. i18n

i18next instance per app (`createI18n`), resources in `i18n/en.ts` (key source) and `i18n/tr.ts`
(typed `Translation`, so a missing/extra key is a type error). Plurals use `_one`/`_other`.
Language: saved setting, else the system language (`tr*` → Turkish), else English. Built-in
fabric names/notes and generic machine names are translated by id with the engine's text as
fallback; engine warnings show the engine's detailed English message in English and a
translated summary per `code` in other languages. The test `i18n.test.ts` checks key parity,
interpolation variables and that every literal key used in the source exists. Counts use i18next
plurals (`counts.colors`, …). New documents in Turkish get Turkish names for the engine's default
threads (`defaultThreads.*`).

**Add a language:** add `xx.ts` typed as `Translation`, register it in `i18n/index.ts`
(`resources`, `LANGUAGES`) and extend `Language` in the store.

## 10. Styling and accessibility

Plain CSS with custom properties on `:root` (light) and `:root[data-theme='dark']`; the theme
follows the system unless chosen in Settings. The hoop fabric is a view setting (View ▸ Fabric colour, saved as
`ui.fabricColor`) with a light natural default in both themes, so the default black thread is
clearly visible (≈ 15:1); darker fabrics are for light threads. All classes are `k-` prefixed. Radix provides
dialogs, menus, context menu, popovers and tooltips (focus management, Esc, aria). Every icon
button has an `aria-label` + tooltip with its shortcut; switches/segmented controls use proper
roles; segmented options use their short label as the accessible name and the hint as
`aria-describedby`; roles; warnings use icons (triangle / octagon / info) plus text, never colour alone; toasts are
an `aria-live` region; the canvas is focusable (`role="application"`).

## 11. Testing and the dev harness

- `pnpm --filter @kasnak/ui typecheck` — strict TypeScript.
- `pnpm --filter @kasnak/ui test` — Vitest + jsdom: pure helpers (geometry, bezier, shapes,
  freehand, CIEDE2000 against Sharma et al. reference pairs, view math, stitch buffer, objects,
  arrange, shortcuts), translations, controller + tools against the mock engine, and component
  smoke tests of `<KasnakApp/>` (Testing Library).
- `pnpm --filter @kasnak/ui exec vite dev --port 5182` — the editor on the mock engine. Query
  flags: `?demo` (sample patch), `?web` (web lite features/limits), `?fresh` (first launch),
  `?recovery` (crash prompt), `?latency=50` (slow engine). `window.kasnakEngine.mock` exposes
  test hooks (`nextOpenFile`, `saved`, `getDesign()`…).
- The mock engine (`testing/mockEngine.ts`) implements the full contract with simplified stitch
  generation (run, satin zig-zag, scan-line fill, rings, a tiny stroke font for text) — it is
  for UI work only, not a stitch reference.

## 12. Known gaps

- The starter templates build satin borders as rings (closed path with an outer ring and a
  hole, sewn as one satin column), which works on every engine build; switching them to
  `centre_line` borders (editable width) is an option once that engine feature has shipped.
- No UI scaling setting yet (PLAN §9.3); no rulers-to-guides, snapping, boolean ops, groups.
- Node editing covers single path objects (not text, columns or imported stitches).
- Production sheet PDF / thread shopping list (desktop) are not exposed yet.
