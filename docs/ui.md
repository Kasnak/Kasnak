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
┌ TopBar: logo · File Edit Arrange Shape View Help · undo/redo · quick strip ·· machine+hoop · fabric · AI · settings · Export ┐
├ ToolBar ┬ CanvasView (garment → background SVG → WebGL stitches → overlay SVG, rulers)    ┬ Properties  ┤
│ tools   │   + shell layers (outlines, density map + legend), F1 help card, sim event card │ (+ History) │
│ swatch  ├ SimulatorPanel (docked, when open)                                            │ (+ AI panel)│
│         ├ SequencePanel ("color film": color blocks → object cards)                     │             │
├ StatusBar: hint · size · stitches · colors · trims · time · warnings (+ fixes) · Show ·· zoom ───────┴─────────────┤
```

CSS grid in `styles/layouts.css` (`.kasnak-app`), responsive down to ~760 px; narrower windows and phones
have their own arrangement ("Phones and tablets" below). **Interface styles (D-69)**, picked in Settings ▸ Style (`ui.style`, store `uiStyle`,
`html[data-ui-style]`): `studio` is the default (owner, 2026-12-19; `canvas` was before), `canvas` floats the top bar, tool bar and full-height right panel as
rounded cards on the canvas ground and keeps the menus behind the Kasnak button; `guided` shows one
labelled tab per tool group (`ToolBar` › `GroupTab`, its tools in a non-modal popover) and a labelled
Menu button; `studio` keeps the menu bar and docks everything densely. The diagram above is the
studio arrangement; the others move the same components. The function panel is attached to the right
panel's left edge in every style. Since the owner report of 2026-10-26 the properties panel keeps only stitch settings in
fold-away groups; design functions start from a bar above the selection and open in the function panel
over the canvas; position and size sit in the canvas options bar; sewing details in the sewing-order strip
(§22). The **top bar** adapts by measurement rather than breakpoints (text widths
differ per language): it renders at compact level 0 and, while its content overflows, steps up —
1 desktop link → icon, 2 pickers lose their sub-line, 3 pickers icon-only, 4 menus fold into one
☰ menu (File/Edit/Arrange/View/Help submenus), 5 no logo text / desktop link (moves into ☰),
6 icon-only Export, 7 no fabric picker / settings button, 8 no machine picker (both stay in the
Design panel and ☰ ▸ Help). Any width change resets to level 0. The document name keeps ≥ 64 px
and truncates with an ellipsis. The bar is `white-space: nowrap`: Chinese, Japanese, Korean and Thai text
may break between any two letters, so without it the left group could shrink under its own buttons, which
then lay over the right group while no overflow was measured (pictures: `docs/ux/top-bar-japanese.png`). The **status bar** uses container queries: low-priority items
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
  styles/kasnak.css    the stylesheet (`@kasnak/ui/styles.css`): index.css (feature styles), then
                       system.css (tokens per style × theme, core components), then layouts.css
                       (the window layout of each interface style, D-69)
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
outline, outlines, handles, previews, warnings, entry/exit pins, simulator trim flash) → rulers.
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
| tool | `tool`, `polygonSides`, `starPoints`, `toolPreview`, `dragTransform`, `dragAngle`, `dragPin`, `handleMode` (scale/skew), `activeThread`, `clipboard` (`ClipboardData`, shared by all tabs) |
| tabs | `tabs` (`TabInfo`: id, title, path, dirty), `activeTab` |
| tracing image | `backdropImage` (blob URL + pixel size of `design.backdrop.asset`), `backdropDrag` (live placement while dragging / scrubbing opacity), `regionTolerance` |
| ui | `language`, `theme`, `aiOpen`, `aiProvider*`, `aiMessages`, `sequenceOpen`, `dialog`, `toasts`, `busy`, `focusField` |
| shell (§15) | `shortcutOverrides`, `quickStrip`, `uiScale`, `touchMode`, `gridPrefs`, `display` (per tab), `garment` (per tab), `densityGrid`, `historyOpen`, `history` (per tab), `helpTopic`, `showOpen` |

`isDirty = doc.revision !== savedRevision`. Settings persisted with `host.saveSetting`
(`ui.language`, `ui.theme`, `ui.showGrid`, `ui.showRulers`, `ui.showJumps`, `ui.renderMode`,
`ui.sequenceOpen`, `ui.firstRunDone`, `ui.defaultMachine`, `ai.provider`; shell: `ui.shortcuts`,
`ui.quickStrip`, `ui.scale`, `ui.touch`, `ui.grid`, `ui.display`, `ui.garment`, `ui.historyOpen`).

### Tabs (D-39)

One controller and one store serve every open document. Each tab is a `DocSession` in the
controller: its own `EngineApi` (`root.createDocument()`; the first tab is the engine passed to
`<KasnakApp/>`), autosave revision, heavy-data revision and a `snap` of its document slices
while inactive. `DOC_KEYS` lists those slices — design, doc state, stats, warnings, bounds,
pattern, savedRevision, file, selection, outlines, highlight buffer, view, simulator, active
thread, AI chat. Switching (inside the command queue) cancels the tool gesture and live preview,
stores the outgoing slices, puts the target's back (instant, nothing re-fetched), calls
`engine.activate()` (MCP and the AI act on that document) and only re-reads the document when it
changed while in the background (`onDocumentChanged` → `stale`) or its heavy data was still
loading. Late answers for another tab are dropped (generation counters + session check).
`controller.engine` is the active tab's engine; `controller.root` holds host / AI / MCP / features.

- **New / Ctrl+N / Ctrl+T** → new tab with the user's defaults. **Open** reuses the current tab only
  when it is an untouched empty "Untitled", else opens a new tab; a file whose path is already open
  just shows its tab. **Import** adds to the current tab. `host.onOpenFiles` → one tab per file.
- **Close** (×, middle click, Ctrl+W, context menu): unsaved → the tab is shown and Save / Don't save
  / Cancel asked (`unsaved.descriptionNamed`). The last tab is never closed — it becomes an empty
  Untitled. `closeDocument()` frees the engine; its autosave is cleared. The window close guard
  (`beforeunload`, also the desktop close probe) checks all tabs (`anyDirty`).
- Tab bar (`TabBar.tsx`): name, unsaved dot, ×, path tooltip, "+", drag to reorder (live), arrow
  keys move between tabs, Delete closes; when the tabs don't fit the strip scrolls (wheel) and a
  ⌄ menu lists all. Ctrl+Tab / Ctrl+Shift+Tab cycle, Ctrl+1…8 select, Ctrl+9 = last. Context menu:
  Close, Close other tabs, Duplicate tab (exact `.kas` copy named "X copy", unsaved, no undo
  history), Copy whole design to new tab (all objects + threads pasted into a fresh document).
- **Autosave / recovery** per tab: `host.autosave(name, kas, documentId)`; on start
  `host.takeRecoveries()` (else the legacy `takeRecovery`) offers to restore every autosave, each
  in its own tab ("Restore all"); restored / declined keys are cleared.
- **Clipboard:** copy stores the objects plus only the threads they use (`object.thread` indexes
  `threads`), their bounds, the source tab and machine (`lib/clipboard.ts`). Paste merges the threads
  into the target palette (identical colour + name + brand + code reused, others appended) and adds
  the objects with remapped indices — one undo step "Paste". **Ctrl+V** places next to the copy (+2 mm
  per paste) in the same tab, and **centred in the view** in another tab or window; **Ctrl+Shift+V**
  pastes in place. The text form `kasnak-objects/v1:{json}` goes to the system clipboard: keyboard
  copy/cut writes it in the browser's `copy`/`cut` event, keyboard paste reads the `paste` event
  (no permission prompt; if no event follows within 60 ms the app clipboard is pasted); the menu
  items use `navigator.clipboard` best-effort. Objects from another window (different stamp) win.
- Without `createDocument` (older adapters) there is no tab bar and New/Open replace the document
  after the unsaved-changes guard, as before.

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
  hint(): string;                                // i18n key of the hint (shown in the status bar)
}
```

Tools never render: they publish feedback via `toolPreview` / `dragTransform` / `dragAngle` /
`dragPin` and commit through the controller. New shapes use `newObject` (via
`makePathObject`) with the active thread; closed → fill, open → run; then the select tool is
re-activated.

| Tool | Key | Notes |
|---|---|---|
| Select | V | click = `hitTest`; Shift toggles; drag inside the selection box or on an object = move; empty drag = marquee (`objectsInRect`); 8 scale handles (corners keep proportions, Shift frees; Alt from centre) + rotate handle (Shift = 15°); **Resize / Skew** toggle in the tool options bar: in Skew mode the side handles become diamonds — top/bottom slant horizontally, left/right vertically, around the opposite edge (Alt: centre), one undo step "Skew"; stitch-angle knob for fill, satin and text (dragging an Automatic satin/text handle makes the angle Fixed; one undo step, live preview); pinned entry/exit markers; arrows nudge 0.5 mm (Shift 5 mm) |
| Reshape | N | edit the points of any object — see **Reshape** below; double-click an object with Select (or "Reshape" in its context menu) enters it, Esc / Enter leaves |
| Rectangle / Ellipse / Polygon / Star | R / E / – / – | drag (Shift = square, Alt = centre); click = 30 mm shape; sides/points in the tool bar |
| Line | L | click points, Enter/double-click finishes (run), click the first point closes (fill) |
| Pen | P | click = corner, drag = smooth handles, click the first node closes |
| Freehand | F | RDP simplify + Catmull-Rom smoothing; ending near the start closes |
| Satin line | S | open centre line with `SatinParams.width`; closing on the first point makes a closed path with `centre_line: true` (a border loop of `width`) |
| Satin column | C | two rails: clicks alternate first side / other side (hint says which), drag = curve handles, Backspace removes the last point, Enter / double-click finishes. → `Shape::Column { rail_a, rail_b, rungs }` with satin; every left/right pair is also a rung (stitch direction). Live preview of rails (two colours), rungs and the resulting stitches (`controller.preview`). Node editing edits both rails; rungs follow their nodes |
| Closed shape (points) | K | point-by-point tracing: click = corner, right click / Alt+click (or the "Next point: Curve" chip) = curve point, press-and-drag = pull an explicit curve handle; clean tracing line + rubber band, edge snapping, close magnet — see **Tracing** below. Click the first point or Enter closes; after closing H draws a hole into the new shape, Enter finishes, a click starts the next shape. Right click opens no context menu (`Controller.RIGHT_CLICK_TOOLS`). Keyboard: arrows move a point cursor (Shift 10 mm), Enter drops a point (Alt+Enter a curve), Enter again without moving finishes. Uses "New fills" |
| Open shape (points) | J | the same for open paths; Enter or double-click finishes; uses "New lines" |
| Fill with holes | O | with a closed fill/satin/contour/appliqué selected: each closed path drawn becomes an extra subpath (hole, even-odd) of that object — mapped through the inverse object transform, one undo step "Add hole"; a hole outside the shape is refused with a toast. With nothing suitable selected the first closed path becomes a new fill (the outline, selected) and the following ones its holes. **Add hole** (Edit menu, context menu, object panel) selects this tool for the selected object |
| Manual stitches | U | click each needle point; Shift = 45° steps; the overlay shows every stitch with its length, red when longer than the machine's `max_stitch`, amber when shorter than `min_stitch`; Backspace / Enter / double-click → `Shape::Points` + `StitchKind::Manual` |
| Appliqué | A | draw a closed shape (click/drag/close like the pen) → appliqué object with defaults; with a closed shape selected the options bar offers "Make the selected shape an appliqué". The sewing-order card shows it as one object with three stage pips (placement · tack-down · cover) and a tooltip about the machine stops. Advanced-stitches feature only |
| Text | T | click places a text object (default text) and focuses the text field |
| Hand | H | pan |
| Measure | M | distance and angle |

**New objects** ("New fills": fill / satin columns / contour / appliqué — the last two with advanced
stitches; "New lines": running / triple run / satin line + width) decide the stitch of every newly drawn
shape — rectangle, ellipse, polygon, star, line, pen, freehand and the point tools (closed → fills, open →
lines). They are in the tool options chip and the Design panel, saved per user (`ui.newFill`,
`ui.newLine`, `ui.newLineWidth`; `controller.newStitch(closed)`). There is no design-wide stitch angle
in the contract yet, so new fills use the engine's default angle.

The tool bar is grouped (`role="group"`, `toolGroups.*`): select & edit (select, nodes, hand, measure) · shapes · lines & satin (line, pen, freehand, satin line, satin column, open shape) · fills (closed shape, holes, digitize region, image → embroidery) · lettering · special (manual, appliqué). Tooltips show the tool name and shortcut. Under 820 px / 640 px window height the buttons shrink and the bar scrolls instead of clipping.
The digitizing tools live in `tools/digitizeTools.ts` (`NodePlacer` = pen-style click/drag node placement, `columnFromClicks`, `manualSegments`, `holeTarget`).

### Tracing: closed shape (K) and open shape (J)

`tools/pointShapeTools.ts` (tool), `spline.ts` (curve rule), `edgeSnap.ts`, `traceOverlay.tsx`, `TraceOptions.tsx`,
`tracePrefs.ts`, `autoScroll.ts`. Overlay data: `toolPreview` kind `trace` (`traceModel.ts`).

- **Clean tracing line:** while placing points only the outline is drawn (halo + line, square = corner,
  round = curve, dot inside = explicit handle), a dashed rubber band to the pending point, a faint
  line back to the first point (closed tool) and a readout next to the pointer: length (mm) and angle
  (° counter-clockwise from +x) of the pending segment, "Click to close" on the close magnet.
- **Arc rule (`tools/arcs.ts`, D-110):** shared by these tools, Line, Satin line, the satin column's rails, the
  pen's right clicks and Reshape's corner ↔ curve. At a curve point the line runs along the circle through it and
  its two neighbours, and from a corner to a curve point it is that arc too, so three clicks make a true arc and
  right clicks around a circle give the circle, however unevenly they are placed (40 mm circle: within
  0.06 mm; before: up to 9 mm off). Handle lengths are Hobby's (1986), exact for arcs. Corner to corner stays
  straight. Two limits keep it calm: a side more than twice as long as the other leans along the long side, and a
  turn back of more than 140° keeps less of the circle, so a narrow tip does not become a balloon.
  A corner may therefore carry one handle: its end of the arc. Before and after: [`ux/right-click-arcs.png`](ux/right-click-arcs.png).
- **Frozen directions:** when the next point is clicked the previous curve point's direction is **frozen**; only the
  last point's stays live (it follows the pointer = the pending point). Adding points never changes earlier
  segments, and the rubber band, drawn with the pointer as the pending point, is exactly what the click commits.
  Exception: the first point of a closed shape settles when the shape closes (the close preview shows it
  before the click). Moving a placed point re-freezes it and its neighbours.
  Tests: `arcs.test.ts`, `spline.test.ts`, `pointShapeTools.test.ts`.
- **Explicit handles:** press and drag with the **left** button while placing pulls that point's handle (symmetric
  node, overrides the arc); Shift snaps the handle angle to 15°. A right click is always a plain curve point, also
  when the mouse slips while the button is down.
- **Snap to image edges** (when a tracing image is shown; switch in the options chip, on by default):
  the image is decoded once per asset (`getAsset` → ImageBitmap → canvas, ≤ 2048 px) into an edge map
  (luminance → 3×3 blur → Sobel → non-maximum suppression → adaptive threshold), computed in row
  chunks that yield to the browser. The pending point snaps to the strongest edge pixel within 10 px
  (nearer pixels favoured, sub-pixel centred); a diamond marks the target, a short line the pull.
  Alt or Ctrl places freely (Alt+click still makes a curve point). Priority: close magnet (10 px around
  the first point) > Shift 45° constraint > edge > pointer. Keyboard placement never snaps.
- **Edit while drawing:** drag a placed point to move it (it snaps too); Backspace removes the last
  point; Ctrl+Z / Ctrl+Y (Ctrl+Shift+Z) undo / redo point edits inside the tool (the document undo
  once nothing is being drawn); Esc cancels. Wheel zoom, space-drag and middle-drag pan keep the shape
  and re-map the rubber band to the pointer. Near the canvas edge the view auto-scrolls (after a short
  rest unless a button is held; not over the options chip).
- **Options** (chip; saved as `ui.trace`): Smoothness 0–100 (50 = true arcs, less is flatter, more bulges), Snap to image
  edges, and behind the sliders button "Stitch preview while drawing": Off (outline only until the
  shape is finished), **After closing** (default: the closed shape's stitches appear while the pointer
  is on the close magnet — one engine call), Always (debounced 120 ms). No engine calls happen on
  pointer moves otherwise. One undo step per finished shape; node kinds: corner / smooth / symmetric.

### Reshape (N)

`tools/reshapeTool.ts` (tool), `reshapeGeometry.ts` (insert / bend / auto handles / nearest point),
`reshapeOverlay.tsx`, `ReshapeOptions.tsx`; overlay data `toolPreview` kind `reshape` (`reshapeModel.ts`).
Enter: double-click an object with Select (plain text on a line or arc still opens its text field),
"Reshape" in the object context menu, or N with one object selected. Esc / Enter / Done leaves; a
click on empty canvas first clears the point selection, then leaves; a click on another object
switches to it.

- **Every object type:** paths (all subpaths — outline and holes; a whole hole can be deleted, the last
  outline cannot), open paths, satin columns (both rails + rungs), text on a path (its baseline, in the
  object's transform; other text shows a note), and stitch-only objects (imported machine files,
  manual stitches): needle points can be selected, moved, deleted, and a click on a stitch line inserts
  a stitch there (drag right away to place it).
- **Points:** click the outline to add a point — the split keeps the curve exactly (de Casteljau);
  Alt+click adds a curve point. Drag points or handles (smooth / symmetric handles stay opposite, Alt
  breaks them). Drag a segment to bend it: the grabbed point follows the pointer exactly (the two
  inner control points move, weighted towards the nearer end). Box selection and Shift+click select
  several points (and needle points / rung ends); they move together. Arrows nudge 0.1 mm (Shift 1 mm;
  a burst of nudges is one undo step). Delete removes, C or the context menu toggles corner / curve
  (curve = automatic handles with the tracing smoothness; the chip's Smoothness slider re-shapes the
  selected curve points). Double-click a point toggles it too. Ctrl+A selects all points.
- **Snapping** while dragging points: magnet to the object's other points (8 px), else tracing-image
  edges (same edge map and switch as tracing); Alt = free. Entry / exit flags snap onto the outline.
- **Satin rungs (stitch direction):** dashed lines with end dots. Drag an end: it slides along its rail
  (Alt = free); with the rung selected, dragging one end turns it. Click a rung to select it, Ctrl+click
  a rail (or the context menu) to add a rung there (kept in order along rail A), Delete removes
  selected rungs. Rung ends on a moved rail point move with it.
- **Sewing start / end:** a green dot with an arrow shows where and in which direction the object's
  stitches start (first stitch of `overlayBuffer`), a red square where they end; their flags (offset so
  points stay clickable) drag the entry / exit point (pins). The stitch-angle knob works as with Select.
- **Live and one step:** drags preview through `controller.preview` (throttled, latest wins; no other
  engine calls per pointer move) and commit on release as one `update_object` labelled "Reshape"
  (adding / deleting points: "Add node" / "Delete node"; corner/curve: "Corner/smooth node").
- **Discoverability:** tooltip "Reshape · or double-click an object" with N, status-bar hints per
  object type, the context menu (corner / curve point, delete points, add a point / rung here, select
  all, done — tools may add entries via `Tool.menu()`), and a chip with the selected-point count,
  Smoothness, Snap to image edges and Done.
- **Angle lines** (IN-09) of the object show in Reshape as violet dashed lines with end dots: drag an
  end (or several with box / Shift selection), Delete removes the selected lines.

### Canvas tools, wave K1 (ui-canvas)

Files: `tools/snap.ts`, `guides.ts`, `lasso.ts`, `roundedRect.ts`, `ringTool.ts`, `knifeTool.ts`,
`mirrorTool.ts`, `eyedropperTool.ts`, `angleLines.ts`, `angleLinesTool.ts`, `continuePath.ts`,
`marks.ts` + `marksOverlay.tsx` (generic tool marks `toolPreview` kind `marks`, and the always-on
`K1Layer`), `K1Options.tsx` (chip parts); `canvas/viewHistory.ts`, `Minimap.tsx`, `trueSize.ts`,
`K1Widgets.tsx` (guide field, stacked-objects chooser, true-size panel), `Rulers.tsx`. Store fields
(marked "ui-canvas (K1)"): `snapPrefs`, `snapHint`, `guideDrag`, `guideEdit`, `stackChooser`,
`rectRadius`, `manualTriple`, `knifeOverlap`, `trueSizeOpen`. Tests: `tools/k1.test.ts`.

- **Magnetic snapping (CV-06)** for moving (the selection box: left / centre / right, top / middle /
  bottom), scaling (the dragged handle, per axis), drawing (box tools, line, pen, measure, manual,
  ring, knife, mirror, closed / open shape) and Reshape. Targets: other objects' points (path nodes,
  rails, needle points; spatial hash, 8 mm cells), their centres and box edges, the hoop centre and
  edges, guides, and the grid (minor step from ui-shell `gridSnapStep`). A point snaps to the nearest
  point target, otherwise each axis to the nearest line; the grid only when nothing else is near.
  Radius **6 screen px** (×1.6 in touch mode) — small enough that 2 mm moves at 4 px/mm are not
  pulled. Hints: dashed magenta lines across the canvas and a marker (square = point, cross =
  centre). **Alt** places freely; where Alt already means "from the centre" (box tools, scaling)
  **Ctrl** does. Closed / open shape: points of other objects and guides win over tracing-image
  edges, which win over the grid. Toggles in the chip ("Snap" popover: points, centres and edges,
  guides, grid; master switch also on Ctrl+;), saved as `ui.snap`. Grid snapping is off by default.
- **Guides (CV-05):** drag out of the top ruler (horizontal) or left ruler (vertical); drag one on empty
  canvas with Select to move it (objects under the pointer win, so object edges on a guide stay
  grabbable); drop it back on its ruler to delete it; double-click it to type its position (user unit,
  bin button deletes). Guides snap while dragged (Shift = whole mm, Alt = free), are marked on the
  rulers, and are saved in the design (`set_guides`, one undo step: Add / Move / Delete guide).
  View menu actions: "Add centre guides" (through the hoop centre), "Remove all guides".
- **View (CV-01, CV-02, CV-12):** "Previous view" (Alt+← desktop, Alt+Shift+← web, where Alt+←
  switches tabs) walks back through views the user rested on (350 ms); "Zoom to hoop" (Shift+H).
  The mini-map (top right) appears while the view moves and the design is not entirely visible,
  hides 1.6 s later unless hovered; click or drag on it to pan. "Calibrate true size…" opens a bank
  card (85.60 × 53.98 mm) to match on screen; saved per device (localStorage
  `kasnak.screenPxPerMm`), it becomes `lib/view` `PX_PER_MM` so 100 % zoom (and its percentage)
  is real millimetres.
- **Selection (SE-02, SE-04):** Alt-drag on empty canvas = lasso (objects whose outline lies entirely
  inside), Ctrl+Alt-drag = crossing line (objects the line crosses); Shift adds. Alt-click walks down
  the objects under the pointer (top first, from the current selection; exact objects, no group
  widening) and shows a chooser listing them; Esc or a click elsewhere closes it.
- **Rounded rectangles (IN-02):** a selected rectangle (recognised from its path — any start node)
  shows radius handles at the arc centres; drag one = all corners, Alt-drag = that corner, Shift =
  0.5 mm steps; one undo step "Corner radius". The rectangle tool's chip has "Corner radius" for new
  rectangles.
- **Ring (IN-03):** drag the outer size (Shift = circle, Alt = from the centre, a click = 30 mm), then
  move inwards for the band width (readout) and click / Enter → a satin column with the outer and
  inner ellipse as closed rails and 8 radial rungs.
- **Manual stitches (IN-12):** chip Single / Triple; triple sews a→b→a→b for every stitch.
- **Continue a line (IN-13):** with one open path selected, the line, satin line, pen and open-shape
  tools mark its ends; press on one to continue that object (from the start: the new points go before
  it, the sewing direction is kept). Finishing updates the object: one undo step "Continue line".
- **Mirror across a line (AR-06, Arrange menu):** drag the axis (Shift = 15°), the selection is
  previewed mirrored; release applies, Alt on release adds mirrored copies instead.
- **Knife (AR-15):** only when the engine has `geometry`. Drag a straight cut (Shift = 15°) or click
  points + Enter; cuts the selected path objects, or every path object the line crosses. Pieces keep
  the object's settings and its place in the sewing order (overlap in the chip); one undo step.
- **Eyedropper (CO-03, I):** hover shows the colour; click an object = its thread becomes the active
  thread; click the tracing image = the nearest palette thread (ΔE00 ≤ 8), else the nearest thread of
  the design's chart (added), else a new thread of that colour. Shift+click also gives it to the
  selection.
- **Angle lines (IN-09):** tool for closed fills / satins / contours and satin columns: drag across the
  shape (Shift = 15°), live stitch preview, one undo step per line; drag an end to move a line, click
  a line + Delete to remove it. Stored in `Object.angle_lines` in shape coordinates. Also edited in
  Reshape (above). The object panel offers "Draw angle lines" (`setTool('angleLines')`).
- **Design start / end pick (SQ-11):** `lib/pointPick.ts` (ui-panels) sets the store field
  `pointPick`; while it is set the canvas shows a crosshair and `t(pointPick.hint)`, a click calls
  `finishPointPick(controller, point)` (snapped, Alt = free), Esc or a tool change calls
  `cancelPointPick`. Start / end anchors (point or centre) are drawn as S / E markers.
- **Measured (D-47):** a 56,911-stitch design in the dev harness (headless Chrome, 1366×768): during
  move (with snapping), Reshape node drags, lasso and guide drags no pointer-move event took longer
  than 16 ms and no main-thread task over 50 ms ran, once the engine's preview is computed off the
  main thread as in the desktop and web engines (the mock engine computes it in JS on the main
  thread, which alone costs up to ~146 ms per preview). The commit after release took 70–120 ms on
  the main thread with the mock engine (pattern regeneration in JS); to be re-measured with the real
  engines.

**Add a tool:** add the id to `ToolId` (store.ts), write `createXTool(ctx)` in `tools/`, register
it in `tools/index.ts` (`createTool`, `TOOL_KEYS`), add an icon in `app/actions.ts`
(`TOOL_ICONS` + a `tool(...)` action), put it in a `ToolBar` group, add `tools.x` and
`hints.x` strings to `en.ts` and `tr.ts`.

## 5. Actions, menus, shortcuts

`app/actions.ts` is the single registry: id, group, i18n label, icon, key combos, `enabled(s)`,
`available` (feature flags), optional `dynamicLabel` (Undo X). Menus, the command palette
(Ctrl/⌘+K), the context menu and the keyboard handler (in `KasnakApp`) all read it. Key combos are
normalised by `eventCombo` (`mod+shift+z`, `delete`, `+`, `shift+1` — Shift+digit keeps Shift and
the digit from `e.code`). While typing in a field only the file shortcuts, Ctrl+K and F1 work. The
active tool sees keys first (Enter/Backspace/arrows). **Every shortcut is user-defined on top of
these defaults** (CU-03, §15): `useActions()` applies `shortcutOverrides`, so menus, palette, "?"
list, tooltips (`useShortcut(id)`) and the keyboard handler (`effectiveKeys(c, id)`) always agree.

Shortcuts: Ctrl+Z / Ctrl+Y / Ctrl+Shift+Z, Ctrl+N/O/I/S/Shift+S/E/Shift+E, Del/Backspace,
Ctrl+D/C/X/V/A, Ctrl+Shift+V (paste in place), Ctrl+T / Ctrl+W / Ctrl+Tab / Ctrl+Shift+Tab /
Ctrl+1…9 (tabs; on the web Alt+T / Alt+W / Alt+← → / Alt+1…9 because browsers keep the Ctrl ones —
`tabCombos(web)`), Enter on the focused canvas (shape / text tools: place the default object at the
view centre), Esc (cancel gesture → leave tool → deselect), V R E P L T S F H N M, + / − / 0
(fit) / 1 (100 %), C O U A (column, holes, manual, appliqué), Shift+2 (selection), Ctrl+' grid, Ctrl+Shift+J jumps, Ctrl+Shift+R simulator,
Ctrl+Shift+T realistic, Ctrl+Shift+A AI, Ctrl+, settings, ? shortcuts, F1 context help,
Ctrl+Shift+H history panel, Alt+Shift+P Final look.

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
  **Skew** (position-and-size section, −60…60°): one object → its absolute horizontal skew in its
  own frame (`decomposeAffine` → rotation · skew · scale, recomposed about the box centre); several
  → a world skew about the selection centre. Live preview while scrubbing, one undo step.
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
- **Image → embroidery options:** Style (Auto / Logo / Illustration / Painting-photo, one-line hint), "Outlines from the drawing" (line art Auto / On / Off), and "Add contour" with — only while on — contour colour (Auto = darkest line colour or black; palette threads, the design's thread chart, any colour) and stitch (running / triple / satin + width). Remembered per user (`ui.digitize`, `DigitizePrefs`); "Digitize region" uses the same contour choices (switch, colour, stitch in its options chip). Crop, brightness / contrast / sharpen, the live colour preview, the thread chart and the click modes of "Digitize region": §15 *Image track*.
- **Dialogs** are a union in `store.dialog` rendered by `DialogHost`: export (formats with the
  machine's preferred first, file name, checks summary), export PNG, image → embroidery (uses the
  optional `analyzeImage`: "Automatic colours" on by default (as `kasnak digitize`), the suggested colour count prefilled for when it is turned off — max 32 —,
  main colours, design proportions, and the detected background colour shown next to "Remove
  background" because removal is colour-based and also drops same-coloured details), SVG import options, settings, unsaved-changes guard,
  crash recovery, first launch (language, machine / "I don't know", three templates), EMB,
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
(images go to image → embroidery).
**EMB (D-34)** is listed in the Open filters ("EMB (preview only)") but is never passed to
`openFile` — open, import and drop all route `.emb` to `controller.showEmb`: if the engine has
`readEmb`, the dialog shows the embedded preview JPEG, title/author/subject/comments, the
explanation (vendor-encrypted; export VP3/DST/PES from the original software) and — with
`features.autoDigitize` and a preview — "Digitize this preview", which opens image → embroidery
with the JPEG and a note that the preview is small (~256 px). Without `readEmb` (web) only the
explanation is shown. The current document is never touched. Save writes to the known path on desktop, otherwise Save As
(`saveKas` → `host.saveFile`). With tabs, New/Open use a new tab (see §3 Tabs); without, they
ask to save unsaved work first. `beforeunload` guards the window (all tabs). Autosave every 60 s for
each unsaved tab (`host.autosave`, keyed by `documentId`); on start `host.takeRecoveries()` /
`host.takeRecovery()` offer to restore. Clean save / close → `host.clearRecovery(docKey)`. The window
title is `• name — Kasnak` of the active tab.

## 6b. UX review 1 (docs/ux/review-1.md)

- **Hoop (F1, F38):** a document always stores a concrete hoop: new documents get the machine's
  default, a machine change picks the smallest hoop the design fits (`pickHoop`, else the largest),
  for the panel, top bar and image to embroidery alike (`controller.setMachine`). The canvas draws
  the rectangular sewing field (dashed) inside a rounded hoop frame, and stitches outside the field
  in red (`outOfFieldPath`).
- **Object actions (F2)** sit in a wrapping row under the sticky object header.
- **Text (F3):** `controller.hitTest` counts text anywhere inside its bounding box unless an object above
  it was hit; double-click focuses the Text field with all text selected.
- **Fit (F4):** hoop ∪ design + 8 %; the view refits on canvas size changes until the user zooms or
  pans (`DocSession.autoFit`); templates and re-attached tabs open fitted.
- **Hints / options (F5):** the tool hint is in the status bar (`store.toolHint`, hidden on very narrow
  bars); the options (Resize/Skew, sides, points, tolerance, use selected) are a small chip in a bottom
  corner of the canvas, switching corners when the selection is there.
- **Keyboard creation (F6):** Enter on the focused canvas with a shape/text tool → `placeAtCenter()`;
  "Add text" (empty state, Edit menu, palette) and "Add shape at centre" add directly.
- **Contrast (F7):** light accent #0f766e, `--text-3` #6b7385 (dark #8a93a3), warning #b45309; hints 12 px.
- **Names (F8, F36):** new untitled tabs are "Untitled design 2, 3…" (`untitledN`, smallest free
  number); templates name the document; Save/Export of an untitled lettering-only design default to
  its text (`suggestedStem`); double-click or F2 on a tab renames (`set_meta`); with tabs the top bar
  has no separate name button.
- **Copy (F10, F20, F21):** Turkish glossary (Referans görsel, Geçiş iç payı, Gen./Yük., Erişim belirteci,
  Hizala menu, Yoksay for AI proposals); satin "Density (stitch spacing)" (`params.<type>.<key>`
  overrides), "Running stitch"; English is en-GB (a test rejects "color"/"center" in strings).
- **Smaller fixes:** export mock-up busy state + 1600/4000 px (F11); welcome without preselection,
  "I don't know" = PES, Skip, no outside-click dismiss (F12–F13); Help ▸ Welcome opens the templates
  (F14); web empty state "Trace an image" + desktop teaser (F15); opened files start unselected
  (F17); angle label only on hover/drag, snapping to 0/45/90/135 within ±3° (F18–F19); EMB "preview
  only" title, free-viewer line, "Use the preview as a tracing image" without image to embroidery
  (F22); web MCP privacy line (F23); "Threads n · m colour changes" from `distinct_threads` (F24);
  simulator ghost of unsewn stitches (F25); recovery: neutral wording, one checkbox per design (F26);
  phone: sewing order folded, properties as a foldable bottom sheet, empty state scrolls (F27);
  proportions link between W and H (F28); thread rows named per thread, rulers hidden from screen
  readers, roving tabindex in the tool bar (F29); swatch ring + selection halo (F30); digitize dialog
  "Automatic colours" switch, machine/fabric applied on Make (F31); flat/realistic switch in the canvas
  corner (F33); tracing toast "Unlock" + labelled Locked switch (F34); palette synonyms
  (`keywords.<action_id>`) (F35); full-width segmented rows (F37); limit refusals lead with the limit
  and offer the desktop app (F39).
- **Contract:** `setSelection(ids)` on every selection change (MCP "this object"); `listDocuments()` at
  start re-attaches every document the host kept alive as tabs (active first; others get design and
  state at once, the rest when shown).

## 7a. Tracing image (D-36)

`design.backdrop` places one image under the design (asset name, centre, size, rotation, opacity,
visible, locked); every change is a `set_backdrop` command (one undo step). Offered when the
engine has `putAsset` / `getAsset` (`controller.backdropSupported`).

- **Add:** File → "Add tracing image…", the Design panel's Tracing image section, or drop an image on
  the canvas → "Use as tracing image" / "Image to embroidery" (desktop). The bytes go to `putAsset`
  (saved inside the .kas); real proportions from the file header (`lib/image.ts`), fitted inside the
  hoop, centred, 50 % opacity, **locked**.
- **Drawing order:** fabric → tracing image → grid → stitches → overlay (`CanvasBackground`). The image
  URL comes from `getAsset` (blob URL cached per asset, follows the active tab). The empty-state card
  hides while an image is visible.
- **Panel:** thumbnail, size, opacity (live preview via `backdropDrag`, one commit), show/hide, lock,
  Fit to hoop, Replace…, Remove, and (desktop) Digitize region.
- **Unlocked** (select tool): dashed frame with corner handles (resize around the opposite corner,
  proportional; Shift = free) and a round knob (rotate; Shift = 15°); an empty-area drag inside the
  image moves it (Shift = axis). Objects above it are still clicked and moved normally; the marquee is
  not available inside an unlocked image. One undo step per drag ("Move tracing image").
- **Digitize region** (`region` tool; desktop: `features.autoDigitize` + `digitizeBackdropRegion`):
  crosshair; a click inside the image digitizes the colour area under it (`tolerance` = ΔE76, slider
  2–60, default 12, in the tool options bar); the new objects are selected; one undo step. The tool
  button appears in the Fills group while the design has a tracing image.
- All drawing tools work on top of the image for manual tracing.

## 7b. Final look ("Son hali"), with the product preview (D-37) as its garment scene

**Final look** shows the finished embroidery with no editing marks (no hoop, grid, rulers, centre
cross, selection, issue marks or jumps) in a view that covers the window (`Modal size="full"`,
`components/preview/FinalLook.tsx`). It opens from the labelled top-bar button before Export (icon +
text in every interface style; only the text folds away at compact level 6, like Export's), View →
Final look, the palette and **Alt+Shift+P** (`view.finalLook`); disabled while the design has
nothing to sew. View → "Preview on product" (`view.productPreview`) opens the same view on the
garment scene. Esc or ✕ returns to editing and focus goes back to the button. The fabric picker in
the top bar has a woven-swatch icon of its own; the T-shirt icon means garments / Final look.

- **Scenes** (a strip of labelled thumbnails, one tab stop, arrow keys / Home / End move the
  choice): *On fabric* (default: the design's `fabricColor` with a plain-weave texture drawn in code,
  fixed to the design so it zooms with the stitches and fades out below ~2 px per thread, a soft
  light, a small shadow under the stitches), every product of `@kasnak/garments` (thumbnail = its
  own SVG) and *My photo*.
- **Zoom and pan in every scene:** wheel / Ctrl+wheel / touchpad pinch zoom at the pointer,
  two-finger scroll pans, two-finger touch pinch, drag the background (or the middle button) to
  look around; on garments and the photo a drag that starts on the design moves the design.
  Buttons: Fit, True size (1:1 on screen with the true-size calibration, else 96 dpi), 2× and 4×
  close-ups (centred on the design) and a readout (100 % = real size); +, − and 0 on the picture.
  Zoom stops at 16 × real size.
- **Stitches** (`components/preview/raster.ts`): one offscreen `@kasnak/renderer` draws the design
  into cached rasters (realistic on the desktop, with appliqué fabric; flat with thread shading on
  the web): the whole design once (≤ 16 px/mm, ≤ 2048 px, a spinner until it exists; it is made
  30 ms after opening so the view appears at once), then, when the view is closer than that, the
  visible part (+15 % around) at screen resolution 150 ms after zooming / panning stops. Nothing is
  rendered while the wheel turns: the last rasters are drawn scaled.
- **Web edition:** no realistic render there; a one-line note says the realistic thread view is in
  the desktop app.

The garment scene is the former product preview:

- **On a product:** item (picked in the scene strip; product name = view name without "(front)"), view
  (front / back when the product has both), fabric colour (the item's default colours, the 18
  generic fabric colours, or a custom colour), placement presets with their maximum size (the
  first placement the design fits is preselected; sizes the design exceeds are shown in red), and a
  status line: "Fits: …" or "Too large for this placement … At N % it would fit"
  (`placementTransform().fits / fitScale`). Drag the design or use the arrow keys (Shift = 10 mm)
  to fine-tune its position; "Back to the placement centre" resets it.
- **Drawing** (2D canvas, re-drawn on every change): the garment SVG (`svg(colour)`, blob URL image)
  fitted into the stage (× the zoom / pan) → the stitch layer (rasters above) drawn with
  `fit × placement matrix (+ drag offset)` at true size, then `shadingMask(colour)` composited `source-atop` at 85 % so folds show on the stitches
  only → the placement outline (green / red, screen only).
- **On my photo:** choose a photo; "Set scale": draw a line over something of known length and enter
  it (mm) → photo px per mm (until then the photo is assumed ~40 cm wide); "Move design": drag to
  position; rotation field.
- **Export mock-up PNG** (every scene, 1600 or 4000 px): the whole scene (not the zoomed view)
  without the outline into an offscreen canvas — the fabric scene, the item (white background) or
  the photo at its own resolution — saved with `host.saveFile` as `<design>-<fabric | item | photo>.png`;
  "Use on the approval sheet" sends the same picture at 1600 px.

## 7c. AI apps (MCP, D-32)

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

## 7d. Sewing simulation (D-41)

The top bar's **Sew-out** button (next to Final look) opens it already playing; View → Simulator (Ctrl+Shift+R) opens it paused. It is a **docked panel** between the canvas and the sewing order
(`components/shell/SimulatorPanel.tsx`); it never floats over the work. Escape closes it.

- **Machine time** (`lib/sim.ts`): `timeModelFor(machine)` mirrors the engine's `TimeModel` —
  home 650 spm / multi-needle 900 spm; jump 0.2 s + distance at 80 mm/s from the last needle
  position; trim 6 s / 2 s; colour change 45 s / 5 s; stop 30 s. `buildTimeline` gives every
  command's start time, so the simulated total equals `stats().estimated_seconds` (tested within
  1 %). Progress is fractional (`n + f`, the renderer's convention); `timeAt` / `progressAt` map
  between progress and machine time. Speeds ×1 (real machine time), ×2, ×5, ×10, ×50 and Max
  (×50, or faster so that a long design plays in about 30 s). The status row shows elapsed /
  −remaining time, "Stitch n of total", the current command kind, thread and object.
- **Events:** playback (`controller.simAdvance(dt)`) stops at a colour change with a card "Change
  thread" and the next thread (name, brand, code, swatch), and at a stop with "Machine stop" —
  for appliqué objects the first stop says to place the fabric, the second to trim it. Continue
  (button, Space) resumes; the auto-continue switch runs through. Trims show a short scissors flash
  (hidden under reduced motion).
- **Renderer:** `CanvasView` passes `simulation: { untrimmedJumps, needle, recent }` to
  `@kasnak/renderer`, which draws loose jump threads until the cut, the needle with its presser
  foot and the recent-stitch highlight (switchable). The needle position, events and colour
  blocks use the renderer's `needleState`, `eventsBetween` and `blockRanges`. While the
  simulator is open the stitches are drawn realistic on the desktop (switchable), flat on the web.
- **Navigation:** Space play / pause; ← / → ±1 stitch (Shift ±10, Ctrl/⌘ ±100); ↑ / ↓ previous
  / next object (Shift: colour); Home / End. The scrubber (`role="slider"`) is coloured by thread
  blocks with ticks at stops; click or drag to seek. The sewing-order card of the object being
  sewn is highlighted (`aria-current="step"`) and clicking a card jumps to its first stitch
  (object starts: `objectRanges` matches each object's first stitch in the planned stream).
- **Follow needle** pans smoothly when the needle leaves the middle half of the view (a jump cut
  under reduced motion).
- **Sound** (`lib/simSound.ts`, only where WebAudio exists): a synthesised needle click (noise
  through a high-pass + a short low thump), off by default, volume slider, at most 24 ticks per
  second whatever the speed.
- **Export video…** (`lib/simVideo.ts`): an offscreen renderer plays the sew-out at ×10 … ×100 or Max
  into a canvas (fabric, hoop, stitches, needle, optional 2 s title card with the design name and sewing
  time), with a progress bar and Cancel; saved with `host.saveFile` as `<design>-sew-out.mp4` or `.gif`.
  Picture by picture, not in real time: a slow phone takes longer but loses no picture. **MP4**
  (`lib/mp4.ts`): H.264 from the browser's WebCodecs encoder, 30 pictures a second, 720p / 1080p; a device
  that cannot make one is offered only the GIF. **GIF** (`lib/gif.ts`): 10 pictures a second, 480p / 720p,
  each stores only what has changed.
- The panel rows wrap rather than scroll at 1366 × 768 and below; under 760 px the object name is
  hidden.

## 7e. Beginner lessons (D-119)

Four short lessons for people who have never digitized (`src/lessons/`): **Your first design** (text, font, size,
sew-out, export), **Shapes and fills** (draw, satin and fill, stitch angle, colour, satin border), **From a picture**
(desktop only: image to embroidery, then clean up) and **Getting it on fabric** (machine and hoop, fabric, sewing
order, final look, machine file). Pictures of every card: `docs/ux/lessons/`.

- **On touch screens** a step uses its `body_touch` text where it has one (i18next context `touch`): nothing a finger
  cannot do, no sides that differ between phone and tablet. Phones open the panel a step is about themselves (`lost`), once.
- **Never blocking:** `LessonCard` is a small card in the canvas area against the properties panel (and against the
  function drawer when one is open, `--k-fn-inset`), above the canvas options bar. No modal, no focus taken. It can be
  paused (folds to a tab), a step skipped, a lesson started over, closed at any time.
- **The user does each step in the real app.** A check every 300 ms (`state.ts`) finds the step's target, marks it with
  `data-lesson-target` (a soft ring, still under reduced motion) and moves on once the step really happened: an object
  exists, a setting changed against the app as it was when the step began, a file was exported (the export history), a
  picker was opened and closed again. A step already true when it begins is passed by itself (lesson 4 with a design
  in the hoop skips "start with a design").
- **Targets are stable hooks, never positions:** `data-tool`, `data-group` (guided style's group tabs as fallback),
  `data-lesson="…"` on the few controls without one (empty-hoop cards, Add satin border, the export window's button,
  the image panel's pick and make buttons), or accessible names written as `{i18nKey}` in the selector, so
  `[aria-label="{sim.button}"]` finds Sew-out in every language. The first visible match wins and is scrolled into
  view once. `Lessons.test.tsx` walks every lesson on the mock engine, clicking the highlighted control each time.
- **Offered once:** when the first-start welcome closes (not when the welcome opens at the templates; setting
  `ui.lessons` = `{ done, offered }`). Always in Help ▸ Lessons for beginners (on macOS the menu bar's Help menu, built from
  `HELP_IDS`), the command palette and the empty hoop's "New to embroidery?" link. Finished lessons get a check mark.
  No step points at a menu item, so the lessons work the same with the menus in the macOS menu bar.
- **Web:** "From a picture" shows "In the desktop app" with a link to kasnak.org (D-23), and "Next lesson" skips it.
- **Text:** English and Turkish in `lessons/i18n.ts`, every other language in `i18n/<id>/lessons.ts`, mounted as
  `lessons.*` like the other modules (so a beta language's lessons load with its chunk, and `i18n.test.ts` checks keys
  and placeholders). Button names in the text come from the app's own labels (`names`), so a renamed button renames
  the lesson text too; `Lessons.test.tsx` checks in every language that the same names are bold. The beta languages'
  lessons are machine-translated and unread by native speakers (`docs/i18n-glossary.md`).
- **Right to left:** the card has no direction of its own, it follows the interface. The English text says "the panel
  on the right" and "the tools on the left"; Arabic and Hebrew name the mirrored sides (panel left, tools right), and
  the test fails if one of them does not.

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
Language: saved setting, else the system language when it is one of ours (`tr*` → Turkish), else English. Built-in
fabric names/notes and generic machine names are translated by id with the engine's text as
fallback; engine warnings show the engine's detailed English message in English and a
translated summary per `code` in other languages. The test `i18n.test.ts` checks key parity,
interpolation variables and that every literal key used in the source exists. Counts use i18next
plurals (`counts.colors`, …). New documents in Turkish get Turkish names for the engine's default
threads (`defaultThreads.*`).

Beta languages (German, Spanish, French: D-66; Simplified and Traditional Chinese, Japanese,
Korean, Russian, Ukrainian, Greek, Vietnamese, Arabic, Hebrew, Hindi, Thai: D-116) are folders
`i18n/<id>/` (`index.ts` + one file per feature module), each its own chunk loaded when picked
(`LAZY` in `i18n/index.ts`; `load: 'currentOnly'`, so `zh-Hant` does not also ask for `zh`). The newer
ones are typed `Localized<…>` (`i18n/en.ts`): the English keys, but counts in the language's own
plural forms (`_one`/`_few`/`_many` in Russian, all six in Arabic, only `_other` in Chinese…, plus
`_zero` wherever English has one); `i18n.test.ts` checks every language against
`Intl.PluralRules`. Terms: `docs/i18n-glossary.md`. `matchLanguage` maps system tags (`zh-TW`,
`zh-Hant`, `zh-HK` → `zh-Hant`, other `zh*` → `zh-Hans`, `iw` → `he`).

**Right to left (D-116):** `LANGUAGES` entries with `rtl` (Arabic, Hebrew) set
`<html dir="rtl">` (`KasnakApp.tsx`, with Radix's `Direction.Provider` for menus and submenus). Write
CSS with logical properties — `margin-inline-start`, `padding-inline`, `inset-inline-end`,
`border-inline-start`, `border-start-end-radius`, `text-align: start` — never `left`/`right`, except
for things that must not mirror: the canvas and its layers, rulers, the stitch player's timeline and
buttons, number fields (all listed in the D-116 block at the end of `styles/index.css`) and positions
computed in screen coordinates. A centred `left: 50%` + `translateX(-50%)` stays. Icons that point
along the reading (chevrons, arrows, undo / redo, the panel toggle) flip by their lucide class in
that block; media icons of the player do not. Interface fonts per script: `--font-script` in
`styles/system.css`, chosen by `:root:lang(…)`.

**Add a language:** a folder `i18n/<id>/` like `de/` (or `xx.ts` typed as `Translation` for a bundled
one), an entry in `LANGUAGES` (own name, `beta`, `rtl`) and `LAZY`, its section in the glossary, and
`OTHERS` in `i18n.test.ts`.

## 10. Styling and accessibility

Plain CSS with custom properties: `styles/system.css` holds one token set per interface style and
theme (`:root`, `[data-theme='dark']`, `[data-ui-style='guided'|'studio']` and their dark variants):
colour roles, the radius scale (`--radius-xs/-sm/--radius/-lg/-pill`), control and tool sizes, type
scale, depth and motion; the core components (buttons, fields, menus, popovers, tooltips, dialogs,
toasts) are built on them there. Feature styles use the tokens, never fixed colours or radii (the
edit marks use `--k-mark`). The theme follows the system unless chosen in Settings. The hoop fabric is the design's fabric colour (View ▸ Fabric colour sets
`settings.fabric_color` or the colourway's, §16; the old app preference `ui.fabricColor` is the default for designs without one) with a light natural default in both themes, so the default black thread is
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
  test hooks (`nextOpenFile`, `saved`, `getDesign()`, `documents()` / `active()` / `openFiles()` for tabs,
  `clearedRecoveries`…). Options: `tabs: false` (single-document adapter), `recoveries`, `emb`, `embInfo`.
- The mock engine (`testing/mockEngine.ts`) implements the full contract with simplified stitch
  generation (run, satin zig-zag, scan-line fill, rings, a tiny stroke font for text) — it is
  for UI work only, not a stitch reference.

## 12. Known gaps

- The starter templates build satin borders as rings (closed path with an outer ring and a
  hole, sewn as one satin column), which works on every engine build; switching them to
  `centre_line` borders (editable width) is an option once that engine feature has shipped.
- UI scale, custom shortcuts, history, display filters: see §15 (and its known gaps). Boolean ops
  and groups: see §14.
- Node editing covers path objects and satin columns (both rails); not text or imported stitches.
- Deferred from UX review 1: F31 live colour-reduction preview and F32 hover preview of the region a
  click would take (both need an engine preview API). F16 is done: flat "thread look" (§15).
- Product preview: the shading mask needs the garment's mask artwork; a design is not cut to the
  item outline (it can hang over a seam), and the own-photo mode has no perspective correction.
- Production sheet PDF and thread shopping list: done in wave K3 (§16).
- Simulator video export stays on the page: a hidden browser tab goes on very slowly.

## 13. Properties and design panel controls — waves K1 / K2 (ui-panels)

Spec: `docs/tools-catalogue.md` (D-42), contracts D-43…D-46, quality bar D-47. Files:
`components/panels/{K2Params, DensityProfileEditor, HoopSection, FabricSection, DesignPointsSection, UnitsPicker}.tsx`,
`components/panels/{icons.tsx, legacy.ts, editProps.ts, actions.ts}`,
`lib/{units, userHoops, userFabrics, stabiliser, pointPick}.ts`, `components/common/useLengthUnit.ts`.
Tests: `lib/units.test.ts`, `components/panels/k2.test.ts`, `components/panels/K2Panels.test.tsx`.

### Layout rules
- **Smart defaults first.** Each stitch section shows the few settings people change (density,
  stitch length, width, line look, cover, pattern) and two disclosures: **Advanced** (technical:
  compensation, stagger, split / long satin, corners, random offset, travel inset …) and
  **Effects** (creative, fill and satin: raised layers, rows along the column, rough edge,
  gradient density). Every field has a plain-language hint about its effect on the sew-out.
- **Visual choosers** (`TileChoice` in `common/controls.tsx`: a radio group of icon tiles; arrow keys
  move the choice, roving tab stop, `value ''` = mixed): stitch type (now incl. stipple,
  cross-stitch, open fill), run style, open-fill pattern, satin corners, appliqué cover. The icons
  are original line drawings in `panels/icons.tsx`.
- **Live preview:** every number field, slider, label scrub and density-curve drag previews through
  `useObjectEdit().preview` → `controller.previewBuild` (one engine request in flight, the latest
  pending one wins — no debounce delay) and commits one labelled undo step on release / Enter /
  700 ms after arrow keys. Measured UI path (field change → `previewPattern` in the store, mock
  engine, jsdom): median about 14–28 ms (`K2Panels.test.tsx`, "live preview latency"). Typing is
  never blocked (the input keeps its own text while previews run).

### Old designs (D-45)
`panels/legacy.ts`: a K2 field missing in an older design is **shown** with its old behaviour
(`LEGACY_DEFAULTS`: satin auto-spacing off, push compensation 0, fan corners, 1 layer …; fill random
offset 0; appliqué cover satin; run style plain, 1 pass; connector auto; travel length 2.5 mm), while
new objects get the recommended values from `defaultStitch`. Mutators only write the field the user
changed (`withStitchField`, a no-op when the value is unchanged), so editing an old design never adds
untouched fields. An old satin says it was "made before push compensation … stays off".

### Object panel
| Control | Field(s) | Notes |
|---|---|---|
| Line look tiles (Plain · Back · Stem · Blanket · Alternating · Hand-made) + style parameters | `RunParams.style` | stem band width; blanket tooth length / spacing / teeth on the other side; triple every n; hand-made irregularity %. Single / triple only for plain lines |
| Passes | `RunParams.passes` | IN-11 |
| Automatic density | `SatinParams.auto_spacing` | EF-09; typed density up to 5 mm = open zigzag (OS-07) |
| Pull compensation + "Per side" toggle → Side A / Side B | `pull_comp` / `pull_comp_sides` | EF-07; linking again stores the average |
| Push compensation Automatic / Set + amount | `push_comp` (null = automatic) | EF-08 |
| Corners (tiles, centre lines only) | `corner` | EF-14 |
| Let the machine split long stitches | `keep_long` | EF-13 (advanced stitches) |
| Raised layers, Rows along the column (Effects) | `layers`, `along` | OS-10, OS-12 |
| Random needle points % (fill, Advanced) | `random_offset` | FS-02 |
| Rough edge switch → depth, randomness %, edges (satin: both / side A / side B; fill: both / row starts / row ends) | `rough_edge` | DE-01; switching on stores `defaultRoughEdge()` |
| Gradient density switch → `DensityProfileEditor` | `density_profile` | FS-17: 2–4 draggable stops (the filled area shows how dense), presets Fade out / Fade in / Light middle, add / remove point, arrow keys on a focused stop (←/→ position, ↑ denser, ↓ lighter, Shift = fine, Delete removes; one commit 600 ms after the last key), Position % / Spacing × fields for the selected stop; factors 0.5–4 |
| Cover stitch tiles (Satin · Blanket · Triple run · Raw edge), Cutting line first | `AppliqueParams.cover`, `cut_line` | AP-03 / AP-04; cover width only for satin / blanket, cover density only for satin |
| Stipple: line spacing, stitch length, single / triple · Cross-stitch: cross size, each arm single / double, minimum coverage %, align to the design grid · Open fill: pattern tiles (7), angle, row spacing, stitch length, hide travel along the edge | new kinds | FS-12 / 13 / 14; advanced-stitches feature (like contour / appliqué); also in "New fills". `lib/objects` gives open fills a fixed angle (`angleKind` 'fill'), so the canvas angle knob works too |
| Angle lines: count, Draw angle lines (`setTool('angleLines')`, ui-canvas), Clear angle lines | `Object.angle_lines` | IN-09; closed fills / satins / contours and satin columns; clearing removes the field |
| Remove hidden stitching | `Object.remove_overlaps` | EF-20; area stitches and text; a missing value follows the design: on from defaults v6 (D-81), off for shading (a fill / satin with a 2+ stop density profile) and in older designs. Turning it off stores `false` (`removeOverlapsOf(o, defaults_version)`, same rule for `skip_hidden_edge_run` on fills) |
| After this object: Auto · Trim · Travel · Stop | `Object.connector` | SQ-06; its own section |

**New lines** gain backstitch, stem stitch, blanket stitch, hand-made look and open zigzag (a satin
line with 2 mm fixed spacing); **New fills** gain stipple, cross-stitch and open fill
(`lib/newStitch.ts`). Palette actions: `edit.connector.auto|trim|travel|stop`,
`edit.removeHiddenStitching`, `edit.clearAngleLines`, `view.units.mm|in|inFrac`
(`panels/actions.ts`, registered in `app/actions.ts`).

### Multi-selection (SE-14)
With one stitch type in the selection, `MultiPanel` shows the full `StitchParams` for all objects
(plus underlay, lock stitches and after this object); with mixed types: the stitch type tiles,
remove hidden stitching, and underlay / locks where every object has them. A value that differs
shows **Mixed**: number fields are empty with a "Mixed" placeholder (`NumberInput mixed`), switches
show a "Mixed" badge (a click turns all on), selects / segmented controls / tiles show no choice. Any
change applies to every selected object as **one** undo step.

### Design panel
- **Info and notes** (LB-10): author and notes (`set_meta`, one step "Design info"); the title is the
  design name field.
- **Hoop** (HO-03, D-44; `HoopSection`, `lib/userHoops.ts`): one select with the machine's hoops,
  "My hoops" and "From this design" (a custom hoop opened on another computer); a star marks
  favourites; "Show favourite hoops only" (the current hoop always stays listed); **Add hoop**, also
  **Custom hoop…** at the end of the hoop select and in the top bar's machine popover (`HoopForm`:
  name, sewing width / height in the user's units, rectangle / oval / round — round is an oval with
  one diameter; 20–1500 mm; **Start from** offers the researched standard hoops by system,
  `machines/hoopPresets.json`) adds it to My hoops and uses it. My hoops: use, **edit** (same id and
  place; the open design's copy follows in one undo step, MA-01), remove. MA-01: machine hoops are
  grouped "Comes with the machine", unknown, "Sold separately" and "Older size (unverified)"
  (`Hoop.included` / `legacy`); the hint under the select gives the chosen hoop's sewing field (built-in
  hoops are clipped to the machine's field and stored landscape); **Turn the hoop 90°** (not for
  square / round hoops) stores a turned copy in the design (`custom_hoop`, id + `-turned`), and turning
  again goes back to the original hoop. Choosing a user hoop writes `settings.hoop = id` plus a copy in `settings.custom_hoop`
  (one undo step); `currentHoop(s)` returns that copy. Stored in the host setting `ui.hoops`
  (`{ mine, favourites, favouritesOnly }`, sanitised on load). `hoopChoices` / `chooseHoop` are
  reusable by other pickers (top bar).
- **Fabric** (EF-18 / EF-19; `FabricSection`, `lib/userFabrics.ts`, `lib/stabiliser.ts`): the select
  lists built-in fabrics, "My fabrics" and the design's own copy; a **Recommended stabiliser** card
  (backing, topping, tip — built-in table, else the fabric it was made from, else keywords in its
  notes, EN / TR); **Save as my fabric** (name, density factor 0.7–1.6, extra pull compensation
  0–0.6 mm, underlay light / standard / strong, notes) saves to My fabrics (`ui.fabrics`) and uses it
  (`settings.fabric` + a copy in `settings.custom_fabric`); editing a user fabric keeps its id ("Save
  changes"). My fabrics: use, export (`.kasfabric` = `{ "format": "kasnak-fabric", "version": 1,
  "fabric": {…} }` JSON via `host.saveFile`), remove; **Import fabric…** (`host.openFile`, ≤ 64 KB,
  validated and clamped, ids forced into `user-…`).
- **Machine** (OU-03, D-44, MA-01; `MachineSection`, `machines/MachineBrowser.tsx`,
  `lib/userMachines.ts`): a button with the machine's name opens the machine picker in a popover
  (the top bar's machine popover and the welcome dialog's "Find my machine by brand and model" use the
  same `MachineBrowser`): a search field (every word must match brand, model, id or format; case and
  accents ignored), the generic profiles first, then My machines and the design's own copy, then
  brand → model grouped by class (home, home multi-needle, commercial, industrial; brands A–Z, the
  chosen machine's brand open). Each model shows needles, heads, formats and its largest hoop in the
  user's units; picking it sets the machine and a hoop the design fits in. Plain selects (image to
  embroidery, batch conversion) group the models by brand (`machineOptions`). **Save as my machine** / **Edit my machine**
  opens an editor: brand, model or name, file formats (chips; preferred format first), needles, and
  under Advanced: thread trimmer, colour change (stop / needle change), how trims are written (trim
  code / n jumps / none), longest stitch, shortest stitch (≤ longest / 4), longest frame move, trim
  threshold — all lengths in the user's units — hoops (the machine's own plus my hoops) and notes.
  Values are clamped to the engine's safe ranges (`sanitize_machine`: max stitch 1–50 mm, trim
  threshold 0.1–1000, max jump 1–1000, needles ≥ 1). Saving stores the machine in My machines
  (`ui.machines`) and uses it: `settings.machine = id`, a copy in `settings.custom_machine` and a hoop
  the design fits in — one undo step "Change machine"; `currentMachine(s)` returns the copy. My
  machines: use, export (`.kasmachine` = `{ "format": "kasnak-machine", "version": 1, "machine": {…} }`),
  remove; **Import machine…** (≤ 256 KB, validated, ids forced into `user-…`). The library backup
  (`library/backup.ts`) carries `ui.machines`.
- **Jumps and trims ▸ Advanced:** travel stitch length 1–5 mm (`settings.travel_length`, SQ-07;
  missing = 2.5 mm).
- **Start and end point** (SQ-11; `DesignPointsSection`): per anchor Automatic · Hoop centre · Point.
  "Point" starts the canvas pick at once (`lib/pointPick.ts`: store field `pointPick: { target, hint }`;
  the canvas shows a crosshair and calls `finishPointPick(c, p)` on click, `cancelPointPick` on Esc /
  tool switch) — one click here plus one on the canvas = one undo step; "Type X / Y" sets (0, 0)
  instead. A point shows X / Y fields and "Pick on canvas".
- **Units** (bottom of the panel; ui-shell also shows `UnitsPicker` in Settings ▸ Interface).
- The thread list honours ui-arrange's `arrangeUi.hideUnusedThreads` and offers Hide / Show unused
  threads and Remove unused threads when the design has objects and unused threads.

### Units preference (CV-07)
Store field `lengthUnit: 'mm' | 'in' | 'in-frac'` (host setting `ui.units`, loaded when the
properties panel mounts; `setLengthUnit(c, unit)`). The engine always works in millimetres (D-11).
- **`lib/units.ts`** (pure; shared with rulers, grid, status bar and readouts): `formatLength(mm,
  unit, { locale, decimals, withUnit, denominator, fractionTolerance, fixed })`, `parseLength(text,
  unit)` (numbers, `1 3/16`, `1-3/16`, `,` or `.`; an explicit unit wins: `5mm`, `0.5 cm`, `1/2 in`,
  `2"`, `2 inç`), `toUnit` / `fromUnit`, `unitSymbol`, `inchDecimals` (mm decimals + 2, 2–4),
  `lengthStep` / `stepLength` (arrow steps in the display unit, snapped to the inch grid),
  `roundLength` (inch modes keep two more mm decimals, so 1/8 in stays 3.175 mm), `niceLengthStep`
  (ruler / grid spacing: mm 1-2-5; inches 1/64 … 1/2, then 1, 2, 5 …). React: `useLengthUnit()`
  (`components/common/useLengthUnit.ts`; 'mm' outside `<KasnakApp/>`).
- **Every length field converts automatically:** `NumberInput` treats a field whose unit is
  millimetres (`unit="mm"` / `t('units.mm')`, or the `length` prop) as a length — props and callbacks
  stay in mm, the text shows the user's unit, typing parses with `parseLength`, arrow keys step on
  the unit's grid. Inch fractions use denominators up to 1/64 when the value is a clean fraction
  (within half the field's mm precision), else decimal inches; fine fields (mm step < 0.1: density,
  compensation) always show decimal inches.

### Lock stitches and defaults v2 (D-48)
- Lock style choices include **Run back** (`run_back`, the v2 tie-in: stitches back along the path).
  **Tie-off differs** (shown while tie-off is on): the "Own tie-off settings" switch writes the
  recommended small tie-off (back and forth, 0.5 mm, 2) into `tie_off_style / _length / _count`, the
  three fields then edit them (effective value shown), and switching off removes them (missing = same
  as the tie-in). Multi-selection aware; only touched fields are written.
- **Update to current defaults:** when `settings.defaults_version < DEFAULTS_VERSION`, the Design
  panel shows a quiet notice ("Made with older stitch defaults") explaining that updating changes
  how the design sews; **Update** calls `engine.upgradeDefaults()` when present (D-53: settings the user never
  changed — old fixed satin density / push compensation, old lock stitches — move to the new defaults, plus the
  version; one undo step, run through `controller.applyEngineChange`), else sets `defaults_version = DEFAULTS_VERSION`
  (one `set_settings` step), `DefaultsNotice.tsx`; palette action `edit.updateDefaults`.

### Store additions (ui-panels)
`lengthUnit`, `hoopPrefs`, `userFabrics`, `pointPick`; `currentHoop` / `currentFabric` return the
design's `custom_hoop` / `custom_fabric` when it is the selected id.

### Known gaps (ui-panels)
- The real generators for the new parameters and kinds are being written by the stitch team; the
  mock engine draws new kinds and effects with its generic fallback (the panel and the saved data are
  complete). Preview latency was measured on the mock engine only.
- Stipple variants (run / back / stem, FS-12) and a run "direction" (IN-11) need contract fields that
  do not exist yet; per-corner overrides (EF-14) belong to Reshape.
- `fabric.adjust` ("pull compensation +x mm") and engine-provided names (machine hoop names) stay in mm.

## 14. Arrange, groups, shaping and selection — wave K1 (ui-arrange)

Code: `src/arrange/` (`groups.ts`, `shaping.ts`, `selection.ts`, `order.ts`, `threads.ts`, `hoop.ts`,
`clipboardImage.ts`, `actions.ts`, `ArrangeHost.tsx`, `ArrangePanels.tsx`, `state.ts`), the sewing-order
film (`components/shell/SequencePanel.tsx`) and thin wiring in `app/actions.ts` (`createArrangeActions`,
action group `'shape'`), `store/controller.ts` (`select(ids, { exact })`, `toggleSelect`, `enterGroupAt`,
`disarmPaste`, groups in copy / paste / duplicate, paste after the selection), `store/store.ts`
(`arrangeDoc` per tab in `DOC_KEYS`, `arrangeUi` shared, `ClipboardData.groups`), the canvas context menu,
`i18n` (`arr.*`, `menu.shape`, palette keywords) and a `ui-arrange (K1)` block in `styles/index.css`.
Every command is a registry action (menus, command palette, shortcuts, context menu) and one labelled
undo step (`arr.cmd.*`).

### Groups (AR-08, D-43)

- **Ctrl+G** groups the selection (one `set_groups`), **Ctrl+Shift+G** ungroups one level (members go to
  the parent group, child groups move up). Groups never change the sewing order; an object is in at most
  one group; groups nest through `parent`.
- **Selection rule** (`arrangeSelect`, called by `Controller.select`): a click, marquee, lasso or
  Shift+click on a grouped object selects / toggles the whole top-level group. **Double-click** enters the
  group (`enterGroupAt`, called by the select tool): its children are then clicked one by one (a child group
  still as a whole); a second double-click goes on to Reshape. Selecting anything outside, Esc or the
  canvas chip "Editing inside …" leaves it. `select(ids, { exact: true })` skips the widening (sewing-order
  film, select same, Tab walk, Alt-click cycling).
- **Film** (sequence panel): consecutive members of a group are framed with a header line — collapse
  chevron (saved in the design, `group.collapsed`), the name (click selects the group, double-click
  renames), eye and lock (applied to all members as one batch). A collapsed run is one compact card
  ("3 objects") that can be dragged like a card. Nested groups nest frames; the film grows one header line
  per nesting level (max 3). Card click = that object only (inside its group); **Shift+click** = range,
  **Ctrl/⌘+click** = toggle.
- **Clipboard / tabs (D-39):** copy stores the groups of the copied objects (`clipboardGroups`), paste and
  Ctrl+D rebuild them with new group and object ids (`copyGroupsCommand`), also in another tab and in
  "Copy whole design to new tab". The system-clipboard text form (`kasnak-objects/v1`) carries them too,
  so groups survive a paste into another Kasnak window: `groups` is written only when there are any
  (older builds ignore it; their text, without it, still pastes), and on reading malformed groups are
  dropped, members limited to the copied objects and parents to groups that came along — the objects
  always paste (`lib/clipboard.test.ts`).
- **Performance:** one group index per design object (`WeakMap`, built in < 2 ms for 500 objects /
  50 groups); widening a click costs < 0.1 ms, 500 ids < 0.5 ms (`arrange.test.ts`, perf tests).

### Shaping (AR-09 … AR-16, IN-14 … IN-16, FS-16) — menu "Shape" (`'shape'` group)

Geometry comes from the optional, pure `engine.geometry` (D-46). Without it the geometry commands are not
offered (hidden from menus and palette); combine, close path, remove holes and an exact hole fill are pure
path data and always available. Results are mapped back into the top object's own frame (its transform,
stitch angle and angle lines stay valid). A command whose design changed while the engine computed is
refused with a toast rather than overwriting newer edits; when the engine takes longer than 250 ms the busy
card shows ("Shaping…").

| Command | Shortcut | Result |
|---|---|---|
| Weld (join shapes) | Ctrl+Alt+U | one outline, kept on the **top** object (last in sewing order: id, place, group, stitch settings); the others are removed |
| Cut the top shape out of the others | Ctrl+Alt+− | the lower shapes lose the top shape's area (a shape cut away completely is removed); the top stays |
| Cut the others out of the top shape | — | the top shape loses the area of the lower ones |
| Keep only the overlap | Ctrl+Alt+I | intersection on the top object |
| Divide overlaps… | Ctrl+Alt+D | panel: overlap (mm, default 0.3) so pieces tuck under the shape in front; front on top; live preview |
| Combine into one object | Ctrl+Alt+J | all closed outlines and holes in the top object (even-odd), pure path data |
| Break apart | Ctrl+Alt+K | every island (with its own holes) / line becomes an object right after the original, same settings, same group (text: wave K4) |
| Outline / offset… | Ctrl+Alt+O | panel around the joined outline of the selection: distance (−10…20 mm), running / triple / satin line (width) / filled ring (width); live preview; sewn after the selection in a contrasting thread |
| Close path (straight / smooth) | — | open lines closed (smooth = automatic handles at the joint); a satin line keeps its border look; the toast offers "Make it a fill" |
| Simplify… | — | panel: tolerance with live "Points: 120 → 34" |
| Remove holes | — | outer outlines only |
| Fill holes as new objects… | — | panel: exact or with overlap (mm); new objects in the active thread right after the shape, in its group |
| Convert to objects… (D-118) | — | stitches from a machine file become satin, fill and running objects: function panel (`convert/ConvertPanel.tsx`) with the selected imported objects or the whole design, the stitches before and after side by side, what was found (satin columns, fills, running and triple runs, kept as stitches, stitches left out), **Convert** = one undo step; the originals stay hidden in the object list. Also a button under the hint of selected imported stitches and in the context menu |
| Add knockdown under the selection | — | outline of the selection (or the whole design) + 2 mm as an `open_fill` with `knockdownParams()`, sewn first, in the thread closest to the fabric colour; suggested (toast) when the fabric becomes towel / fleece |

Panels (`ArrangePanels.tsx`) are small non-modal cards at the top left of the canvas: every change
previews on the canvas (`controller.preview`, only the newest request runs), **Apply** commits one undo
step, **Cancel / Esc** drops the preview. The last values are remembered for the session.

### Selection, order and clipboard

| Command | Shortcut | Notes |
|---|---|---|
| Select same thread / stitch type / similar size (SE-03) | context menu ▸ Select same, palette | visible, unlocked objects; size = width and height within 15 % |
| Select next / previous in sewing order (SE-05) | **Tab / Shift+Tab on the canvas** | skips hidden objects; "Add next / previous … to the selection" in the palette. Tab is handled only while the canvas has focus, so keyboard focus navigation elsewhere is untouched |
| Show all / Unlock all / Hide unselected (SE-10) | palette, context menu | one batch each |
| Copy / paste stitch settings (SE-13) | Ctrl+Alt+C / Ctrl+Alt+V | stitch type + parameters, underlay, lock stitches, overlap removal, connector; objects whose shape can't take the stitch type are skipped (toast) |
| Paste (SE-07) | Ctrl+V | lands right after the selected object in the sewing order |
| Duplicate (SE-08) | Ctrl+D | +3 mm the first time; when the copy is still selected, the next Ctrl+D repeats the offset it was moved by ("transform again"); groups copied |
| Step and repeat… (SE-08) | Ctrl+Alt+R | panel: copies, X / Y offset (prefilled with the remembered offset), live preview |
| Sew one step later / earlier (SQ-02) | Ctrl+] / Ctrl+[ | each selected object passes one neighbour |
| Sew last / first | Ctrl+Shift+] / Ctrl+Shift+[ | |
| Colour block one step later / earlier, last / first | Ctrl+Alt+] / [ (+Shift) | moves the colour blocks holding the selection |
| Sew in click order… (SQ-03) | sequence header "Click order", palette | click objects in sewing order (a group counts as a whole); numbered badges on the canvas and the cards; Enter applies one reorder (the clicked objects start where the earliest of them was), Backspace takes the last click back, Esc cancels |
| Make same width / height / size (AR-02) | Arrange menu, context menu ▸ Arrange | scaled about each unit's centre to the box of the **last selected** unit (a group counts as one) |
| Rotate the design to fit the hoop (HO-04) | toast "Rotate to fit", Arrange menu | offered when the design fits the hoop only turned 90°; turns everything 90° and centres it |
| Remove unused threads (CO-09) | palette, threads panel | objects remapped in the same step; "Hide unused threads" filters the palette list (`arrangeUi.hideUnusedThreads`, honoured by PaletteEditor) |
| View one colour (CV-11) | click a colour-block head in the film | others dimmed (Alt+click: hidden); again / "Show all" ends it. A view mode only: the canvas draws `previewPattern` = the solo'd pattern (`soloPattern`: dimmed thread colours, or zero-length jumps; the command count is kept, so simulator indices stay valid); also "Show only this thread" for the selection |
| Paste image (IO-10) | Ctrl+V with an image on the clipboard | the same choice as dropping an image file: tracing image or image to embroidery; Kasnak objects on the clipboard always win. "Paste image…" in the palette uses the async clipboard API where the browser allows it |

### Store (ui-arrange)

`arrangeDoc` (per tab): `enteredGroup`, `clickOrder` (ids clicked so far, null = off), `colorSolo`
(`{ thread, hide }`), `lastDuplicate` (`{ sourceIds, ids, offset }`). `arrangeUi` (all tabs):
`stitchClipboard`, `hideUnusedThreads`, `panel` (open shaping panel). `installArrange(controller)`
(mounted by the film's `ArrangeHost`, callable from tests) installs the colour-solo sync, the rotate and
knockdown suggestions, the image-paste listener (window capture phase) and the canvas keys.

### Testing

`src/arrange/arrange.test.ts` (every command against the mock engine, one undo step and its label each,
plus performance budgets), `src/arrange/ArrangeUi.test.tsx` (film group rows, solo, click order,
shortcuts, panels, palette), `src/testing/mockGeometry.test.ts`. The mock engine (`testing/mockEngine.ts`)
offers `geometry` (even-odd polygon booleans by edge classification, mitred offsets and strokes, RDP
simplify, islands, divide, knife — `testing/mockGeometry.ts`), `previewColors` (fake palette, thread-chart
names) and `densityGrid` (ui-shell's `densityGridFromBuffer`); `createMockEngine({ geometry: false,
previewColors: false, densityGrid: false })` gives an adapter without them.

Measured (jsdom, dev machine): group index for 500 objects / 50 nested groups 0.7–1.2 ms, widening one
click < 0.1 ms, widening 500 ids 0.1–0.3 ms, units of 500 ≈ 1 ms; colour solo of a 50k-stitch pattern:
dim 0.15 ms, hide 9–12 ms. Geometry runs in the engine (IPC / worker), never on the UI thread.

### Known gaps (ui-arrange)

- Break apart / weld of **text** waits for "convert text to objects" (LT-18, wave K4); text is not offered.
- Booleans on satin columns use the engine's column outline; the result is a closed path (rungs are lost).
- Divide maps the engine's pieces 1:1 to the selected objects (the contract returns one path per input).
- No dedicated MCP tools for these commands yet (D-42 asks for one per action; the AI / MCP teams own the
  tool set).

## 15. Shell, preferences and view — waves K1 / K2 (ui-shell)

Spec: `docs/tools-catalogue.md` rows CU-03, CU-05, CU-09, HL-05, SE-09, CV-22, CV-10, CV-09, CV-23,
CV-04, HO-03 (oval), CV-16; quality bar D-47. Code: `src/shell/*` (pure logic + runtime glue,
unit tested in `shell/shell.test.ts`), components `components/shell/{QuickStrip, ShowPopover,
CanvasLayers, HistoryPanel, HelpCard}.tsx`, `components/dialogs/ShortcutsDialog.tsx`,
`canvas/CanvasBackground.tsx`, `shell/OvalHoop.tsx`; app tests `Shell.test.tsx`.
`installShell(controller)` (called by `KasnakApp` next to `controller.init()`) loads the
preferences, keeps the per-tab view state and the undo history, mirrors Jumps and fetches the
density map. Strings: `shell.*` in `shell/i18n.ts` (EN + TR, mounted in `i18n/en.ts` / `tr.ts`).

### Custom shortcuts (CU-03)

- Every action of the registry can be rebound: "?" opens the list, **Customise** (also Settings ▸
  Keyboard shortcuts, Help ▸ Customise shortcuts, palette) turns it into the editor. Click a key chip,
  press the new combination (Esc cancels); `+` adds a second key, `×` removes all keys, ↺ resets one
  action, **Reset all** resets everything; the pin toggles the quick strip.
- **No dead keys:** a key already used elsewhere shows "Ctrl+K is already used by “Command palette”"
  with **Use it here instead** (it is removed from the other action, `assignShortcut`); keys the canvas,
  focus or tab switching handle before the registry (Esc, Enter, Space, Tab, arrows, Ctrl/Alt+1…9) are
  refused with the reason (`reservedReason`); a banner counts remaining duplicates; on the web, keys
  browsers keep (Ctrl+W/T/N…) are marked with a warning. A unit test checks that the registry's
  defaults have no duplicates and no reserved keys.
- Storage: only changed actions (`normalizeOverrides`), host setting `ui.shortcuts`. Export / import
  JSON (`{ kind: 'kasnak-shortcuts', version: 1, bindings }`, unknown ids skipped and counted).
- Everywhere: `useActions()` (menus, palette, "?" list, context menus), `useShortcut(id)` for
  tooltips, `effectiveKeys(c, id)` for non-React code (copy / paste / palette / typing-mode keys in
  `KasnakApp`).

### Quick strip (CU-05)

User-pinned commands as icon buttons after undo / redo in the top bar (hidden from compact level 3,
the measure key includes the count). Pin with the strip's `+` picker (search), the pin button or
**Alt+Enter** in the command palette, a right click on any menu command, or the pin in the shortcut
editor; right-click a strip button to move it left / right or remove it. At most 12; host setting
`ui.quickStrip`. Buttons follow the action's enabled state and dynamic label.

### Phones and tablets (D-121)

`app/device.ts` decides: a touch screen whose short side is under 600 px is a phone (`portrait` / `landscape`,
store `phone`, `data-phone` on the app and on `html`), and so is any window up to 760 px wide. It reads the
screen and not the window on touch devices, because the on-screen keyboard makes the window short without
turning the phone. `styles/phone.css` holds the whole arrangement; phones always use the guided style's labelled
tool groups. Upright: canvas, then the open panel, then `PhoneSheetBar` (**Properties** | **Sewing order**, one
open at a time) and the tools at the bottom. Sideways: tools left, the panel right. The status line floats on
the canvas as pills (stitches, issues, Show, fit); the tool options are one row that scrolls sideways. Selecting
something leaves the canvas free; the properties open by themselves only when one of their fields asks for the
focus (new text). Tablets keep the normal layout and start in the Guided style, whose tool bar fits with large targets. Without a saved choice, touch screens start with large touch
targets; tooltips need a pointer that can hover. The insets of a notch or home bar are `env(safe-area-inset-*)`
(`viewport-fit=cover` in the apps' `index.html`). Pictures: `docs/ux/phone-layout.jpg` (grey frame = before),
`docs/ux/phone-sideways-tablet.jpg`, `docs/ux/tablet-toolbar.jpg` (iPad). Checks: `PhoneLayout.test.tsx`.

### Interface size and touch (CU-09)

Settings ▸ Interface: size 90 / 100 / 110 / 125 / 140 / 150 % and **Large touch targets** (also palette
actions "Larger / Smaller interface", "Large touch targets"). The chrome (top bar, tool bar, panels,
status bar, tab bar, sequence, simulator, menus, popovers, tooltips, dialogs, toasts) is zoomed with
CSS `zoom: var(--k-ui-scale)`; the grid tracks are scaled with it. **The canvas is never scaled**, so
stitches stay pixel-sharp and pointer maths unchanged. Zoomed fixed boxes are capped to the window.
Touch mode (`.kasnak-app[data-touch]`, `html[data-k-touch]`) gives 40 px buttons / menu rows, bigger
switches and chips, and draws canvas handles 1.6× (hit tolerances are the tools' business; ui-canvas
reads `touchMode`). Host settings `ui.scale`, `ui.touch`.

**Fingers and pens on the canvas (D-121)**, `CanvasView`: two fingers zoom and pan (`pinchBy`), one finger is the
tool's. The first finger waits until it moves 8 px or lifts, because a second one may follow; so a pinch never
places a point or moves an object. A press longer than 600 ms opens the context menu and is not a tap. After a pen
was used, a moving finger pans, a tap still selects, and touches while the pen is down (a resting palm) are ignored.
Tools compare distances with `reach(…)` (`lib/fingers.ts`): twice as far while a finger is in use, unchanged for mouse
and pen; a new tool should do the same. Tools that end with Enter show **Done** and **Cancel** in the options bar in touch
mode. Checks: `Touch.test.tsx`.

### Context help (HL-05)

F1 (rebindable, works while typing) opens a card over the canvas for the focused panel (history,
simulator, sewing order, AI, properties → "design" or "object") or the hovered panel, else the
active tool: *What it does*, *How to use it* (steps), *Shortcuts* (current keys, custom ones
included), "All shortcuts" and the F1 hint. It follows tool changes while open; Esc / F1 / × close it.
Texts: `shell.help.topics.<id>.{what, how}` for 20 tools and 8 panels in EN and TR; a tool without its
own text (added later) shows its status-bar hint as steps, so F1 never comes back empty.

### History panel (SE-09)

View ▸ Show ▸ History, Ctrl+Shift+H, or the action "History panel": docked in the right column.
Lists the undo steps of the active document with their translated labels (`displayLabel`), newest at
the bottom, the current one highlighted, redo steps struck through until a new change. Click a step
to go there (repeated `undo` / `redo` through the command queue, `jumpHistory`), **Start** goes before
every step. Labels are tracked on the client (`shell/history.ts`): each DocState change is classified
as undo (top undo label moved to the redo stack), redo, or a new step; anything that does not fit
re-synchronises from the engine and marks unknown older / later steps. Per document (keyed by the
tab's engine), at most 300 steps kept.

### One-click fixes (CV-22)

`fixesFor(controller, warning, all)` maps warning codes to existing commands, each one undo step:
`hoop_too_small` → *Use a hoop that fits* (smallest machine hoop holding the design) / *Shrink to fit
the hoop*; `outside_hoop` → *Centre in the hoop* (or shrink); `unknown_hoop` → pick a hoop;
`unknown_machine` / `unknown_fabric` → *Open the design settings*; `backdrop_missing` → *Remove the
tracing image*; `tiny_object` → *Remove all tiny objects*; `empty_object` → *Remove empty objects*;
`too_many_trims` / `too_many_color_changes` → *Auto-sequence*; `satin_too_wide` → *Change to fill*;
`imported_scaled` → *Back to 100 %*; `thread_out_of_range` → first thread; `thread_stack` (D-81) → *Reduce thread stacks* (`engine.reduceThreadStacks` over the selected unlocked objects, or the whole design when nothing is selected; kept whenever the document changed, since the engine keeps the change only when it lowers the stacks); every object warning also
*Select*. Shown in the status-bar warnings popover and in the export dialog's checks. Fit to hoop
honours oval hoops (the box corners on the ellipse, `fitScaleFor`).

### Show popover: display filters, thread look, density, garment (CV-10, CV-09, CV-23, CV-16)

**Show** in the status bar (badge = filters on; also View ▸ Show and palette actions) — per tab, new
tabs start with the last choice (density off), host setting `ui.display`:

| Switch | Implementation |
|---|---|
| Stitches | renderer `showStitches` |
| Outlines | every visible object's outline (`engine.objectOutlines`, cached per object JSON) drawn by an **own renderer instance** (`setOutlines`: instanced lines + contrasting halo) in `CanvasLayers` |
| Needle points | renderer `needlePoints` (dots fade in from ~50 % zoom) |
| Jumps and travel | renderer `showJumps`; the same setting as View ▸ Jumps (mirrored both ways) |
| Trims, stops and thread changes | renderer `functionMarkers` (× trim, pause stop, next-thread disc) |
| Thread look (CV-09) | renderer `flatShading` 0.55: flat threads keep their real width × zoom and get a round-thread shading once ≥ 2.5–6 px wide |
| Grid | the existing `showGrid` |
| Density map (CV-23) | needs `engine.densityGrid` (feature-detected; the switch is disabled with "Not available with this engine yet"). Asked for as soon as the document revision changes (in parallel with the pattern refresh), cell 1 mm; drawn as one canvas pixel per cell, CSS-transformed (no redraw on pan / zoom), stitches dimmed; legend card (1 … 7+ layers, "normal → too thick", share of the stitched area with ≥ 4 layers, ×) and a "3 layers" readout under the pointer |
| Garment underlay (CV-16) | item, placement, fabric colour, opacity; the `@kasnak/garments` artwork rasterised once (≤ 8 px/mm, ≤ 4096 px) into a canvas under everything, CSS-transformed so the **placement centre sits on the hoop centre** and the placement is upright, at true size; the placement area is dashed; the hoop fabric becomes a light veil. Host setting `ui.garment` |

`displayRenderOptions(s)` (shell/display.ts) is spread into CanvasView's `setOptions` (a two-line,
commented edit in CanvasView, PM-approved).

### Grid (CV-04)

Settings ▸ Grid: **Automatic spacing** (as before: minor ≥ 12 px apart; inch units use inch
fractions via `niceLengthStep`) or a fixed spacing (mm field shown in the user's unit) with a major
line every n lines; lines closer than 6 px are hidden and majors thinned, so the grid never turns
grey. Origin = hoop centre. Store `gridPrefs: { auto, spacing, majorEvery }` (host setting `ui.grid`);
**snapping uses `gridSnapStep(s)`** (shell/grid.ts, the minor spacing in mm).

### Oval hoops (HO-03)

`currentHoop(s).shape === 'oval'`: elliptical fabric (CanvasBackground), oval frame, dashed oval
field and the red tint of stitches outside the ellipse (`shell/OvalHoop.tsx`, mounted by a minimal,
commented edit in CanvasOverlay). The top-bar hoop chips list machine hoops, my hoops and the
design's own hoop (`hoopChoices` / `chooseHoop` from ui-panels).

### Measured (D-47)

Production build of the dev harness, own headless Chrome (ANGLE / D3D11, RTX 3080), 1440 × 900,
mock engine, 50,930 stitches / 54 objects, wheel-driven pan and zoom, 120 frames each:

| Scenario | avg frame | p95 | longest task |
|---|---|---|---|
| pan, filters off | 9.7 ms | 12.3 ms | < 50 ms (none) |
| zoom, filters off | 11.2 ms | 18.0 ms | none |
| pan, everything on (outlines, points, markers, jumps, thread look, density, garment) | 11.0 ms | 18.1 ms | none |
| zoom, everything on | 10.9 ms | 18.0 ms | none |
| pan at 12 px/mm, everything on | 9.8 ms | 12.2 ms | none |

(p95 18 ms = one missed vsync in the headless compositor, identical with everything off.) Density map
after an edit: 95–152 ms until the new map is shown (pattern refresh alone 84–96 ms) — under the
200 ms budget. Before the outlines moved to the renderer and the garment to a raster, the same pan cost
61 ms (SVG outlines) and 25–46 ms (SVG garment); both are now at the baseline.

### Image track: crop, adjustments, live preview, thread chart, click modes (AD-03…05, IN-20; ui-shell)

Code: `components/panels/AutoDigitizePanel.tsx` (the function panel; ui-fn (arrange/digitize) — it
was a modal dialog), `components/dialogs/ImageCropView.tsx`, `shell/imageTrack.ts`,
`shell/RegionModeChip.tsx`; tests `ImageTrack.test.tsx`. Engine side: `docs/engine/auto-digitize.md`.

- **Live colour preview (AD-04).** When the engine has `previewColors` (feature-detected), the
  dialog shows *Preview* (the reduced picture from the engine, after crop / adjustments / background
  removal / chart) or *Original · Crop*. The first call starts as soon as a picture is there (it warms
  the engine's cache — the slow call); afterwards every option change goes through a latest-wins
  scheduler (`PreviewScheduler`): one call in flight, at most one start per 60 ms, the newest options
  always win, nothing is lost at the end of a drag; sliders update their own state at once and never
  wait. "Updating the preview…" shows while a call runs. Below: the reduced palette ("5 colours") with
  the thread names when a chart is chosen.
- **Adjustments (AD-04):** Brightness and Contrast (−100…100 %), Sharpen (0…100 %) — live while
  dragging, remembered on release; *Reset* returns to 0.
- **Thread chart (AD-05):** "Picture colours" or any chart from `engine.threadCharts()` →
  `options.thread_chart`; a stale saved id falls back to the picture colours.
- **Crop (AD-03):** in *Original · Crop*, a frame with eight handles over the picture (drag the frame
  to move it; arrow keys move a focused handle 1 px, Shift 10 px; at least 8 px; fractional pixels
  are kept); "Crop 640 × 410 px" and *Whole picture*. The crop belongs to the picture (a new picture
  starts uncropped); a crop covering the whole picture is sent as `null`.
- **Click-to-digitize modes (IN-20):** the region tool's options chip has *A click makes: Fill ·
  Satin · Centre run · Outline run* → `region_mode` (with the remembered chart). Engine refusals that
  name a remedy become a warning toast in the user's language with that action — "This area is about
  41.7 mm wide: too wide for satin (up to 8 mm). **Use fill**", "This shape has no centre line for a
  run… **Use outline run**" — which switches the mode and digitizes the same spot again.
- **Remembered per user:** `imagePrefs` (brightness, contrast, sharpen, thread_chart, region_mode),
  host setting `ui.imagePrefs`.
- **Measured (mock engine, production build, own headless Chrome):** slider step → new preview on
  screen: median 28.7 ms, p95 43.9 ms (engine call 2 ms + scheduler + PNG decode + render); a
  continuous drag (one step per frame for 60 frames) keeps 7.3 ms average frames (max 21 ms), makes 7
  engine calls instead of 60 and shows the final value 6 ms after the last step. With the real engine
  add its 30–100 ms per call (first call up to ~300 ms, hidden behind the warm-up).

### Known gaps (ui-shell)

- The density map uses the engine's grid; the mock engine computes it from the stitch buffer in JS
  (`densityGridFromBuffer`) — fine for the UI, not a stitch reference. The real adapters are wired by
  the bindings developer.
- Garment underlay: raster up to 8 px/mm, slightly soft beyond ~12 px/mm on hi-dpi screens (the
  product preview remains the place for detailed mock-ups); no shading mask on the stitches here.
- History cannot preview a step without going there (the engine has no "state at step n" call), and
  labels of steps made before the panel tracked the document are unknown ("Start · Earlier steps").
- Touch mode enlarges canvas handles visually; the tools' hit tolerances are ui-canvas's
  (`touchMode` in the store).
- Help texts cover the 20 drawing / editing tools and 8 panels; newer tools fall back to their hint.

## 16. Production, threads and output — wave K3 (ui-production)

Spec: `docs/tools-catalogue.md` wave K3 rows CO-05, CO-06, CO-08, CO-10…CO-14, CV-21, OU-04…OU-08,
OU-11, OU-14, AP-05, HO-06, HL-02 and the K1/K2 leftovers SQ-13, CU-08, AD-10; decisions D-49…D-51,
quality bar D-47. Code: `src/production/**` (logic modules unit tested, components, dialogs, strings
`prod.*` in `production/i18n.ts`, EN + TR), `components/panels/PaletteEditor.tsx`,
`components/dialogs/ExportDialog.tsx`, `testing/mockEngine.ts`. Thin, commented wiring
("ui-production (K3)") in `store/store.ts`, `store/controller.ts`, `app/actions.ts`, `KasnakApp.tsx`
(`installProduction`), `DialogHost.tsx`, `DesignPanel.tsx`, `StatusBar.tsx` (Why?), `FinalLook.tsx`
("Use on the approval sheet"), `CanvasContextMenu.tsx`, `TopBar.tsx` (File menu ids),
`SequencePanel.tsx` / `ThreadPicker.tsx` / `arrange/threads.ts` (viewed colourway), i18n, styles.
Tests: `production/production.test.ts` (logic + controller against the mock engine),
`production/ProductionUi.test.tsx` (components).

### Colourways (CO-08, D-49)

- **Strip under the palette** (`ColorwayStrip.tsx`): "Main" plus one chip per colourway (its used
  threads on its fabric colour). Click = view it; arrow keys move between chips, F2 / double-click
  renames, Delete removes. "+ Add" adds one (same threads as the palette), "+ Duplicate" copies the
  colourway shown. Chip menu: rename, duplicate, make these the main colours (the palette and the
  colourway swap; the other colourways keep their look), move left / right, delete. Every change is
  one undo step (`set_colorways`, labels `prod.cmd.*`).
- **Viewing is non-destructive.** `productionDoc.colorway` (per tab, in `DOC_KEYS`) selects the
  colourway; the design is never changed. The controller asks the engine for the pattern planned
  with the colourway's threads (`previewPattern(set_palette(colourway palette))`, so colour blocks,
  trims and colour changes are exactly those of that version), and wraps every live preview the
  same way (`withColorwayView`). The film, the thread picker, the colour solo (CV-11), thread usage,
  simulator, product preview and mock-ups follow (`viewPalette(s)`, a memoised selector). Switching
  costs one engine call, like a live preview. An index that undo removed falls back to Main.
- **Editing a colourway** uses the normal palette editor: while one is shown the list displays its
  threads (accent bar on the left, a ring and "changed in this colourway" on overridden slots) and
  the colour picker (live preview), name field, chart matching, "match all", shuffle and the
  conversion table edit the colourway — the palette stays. "Back to the main thread" removes an
  override. Adding / deleting threads changes the palette structure for all versions.
- **Fabric colour:** the design's main fabric colour is `settings.fabric_color` (undoable, saved in
  the file); a colourway may have its own (`fabric_color`, null = like the main one). View ▸ Fabric
  colour now sets the fabric of the version shown (`controller.setFabricColor` → `setFabricColour`),
  and the strip has the same swatches plus any colour. The store's `fabricColor` is derived
  (colourway → design → `fabricDefault`); `fabricDefault` is the old app preference `ui.fabricColor`
  (read only), so existing users keep their fabric on designs that have none.
- **Outputs take the colourway shown** (selectable in each dialog): machine export
  (`ExportOptions.colorway`), PNG export (`RenderOptions.colorway`), reports, vector stitch lines,
  thread usage, shopping list, approval mock-ups. Without a colourway the old calls are made
  unchanged (older adapters).
- **Palette structure follows (D-49):** `controller.exec` passes every command through
  `withPaletteFollowers`: when a command sets the palette with a different structure (delete thread,
  remove unused threads, split, AI proposals…) and the design has colourways or a needle map, the
  matching `set_colorways` / needle map is added to the same batch. Slots are matched by value in
  order (ties broken by the objects the command moves); a same-length palette with no object moves
  is a recolour (shuffle, match all) and keeps its indices.

### Threads (CO-05, CO-06, CO-10, CO-11, CO-12)

- **Thread menu (⋯ on each row):** *Matching colours* — opposite, neighbours, triad, split opposite,
  square, lighter / darker, each matched to the nearest thread of the design's chart (else "My
  stash"); a click adds the thread (`harmony.ts`, HSL rotation + CIEDE2000). *Split this thread* —
  tick the objects that get their own copy of the thread (preselected: the selected ones, else the
  later colour blocks); the copy goes right after the slot, colourways and needles are copied with it;
  one undo step (`palette.ts`, also the action "Give the selection its own thread"). *Add to my
  stash*. *Back to the main thread* (colourways).
- **Palette tools:** *Shuffle* — the used threads move to other used slots (a cyclic permutation, so
  every colour changes), in the colourway shown, one undo step per press; *Suggest* — asks the
  assistant for a palette (desktop with AI); *My charts*; *Convert…*.
- **My charts (CO-05, D-51):** import CSV / TXT / `.kasthreads` (`host.openFile`); the engine reads it
  when it has `parseThreadChart` (many encodings, separators and header languages), else the
  TypeScript reader (`parseCsvDetailed`: `,` `;` tab `|`, quotes, English / Turkish headers, hex or
  R, G, B, or guessed columns). Rows that could not be read are listed after the import. Charts get
  `user-…` ids, are kept in `ui.userCharts`, merged into the store's `charts` (every chart picker:
  palette, image dialog, import options) and sent to every open document's engine with
  `setUserCharts`. Rename, export as `.kasthreads` (`{ format: 'kasnak-threads', version: 1, chart }`)
  or CSV, delete, use for the design. **My stash** (`user-stash`): add the design's threads, browse
  any chart and add threads, remove.
- **Conversion table (CO-06):** from the design's threads (or any chart) to any chart (user charts
  included): nearest thread, ΔE00 and a quality word (same / very close / close / different), filter,
  copy, save CSV. Chart → chart uses the engine's `conversionTable` when present; the design's own
  threads use the local matcher (ΔE76 pre-selection, CIEDE2000). For the design: *Make a <chart>
  colourway* (a new colourway with the converted threads, shown at once) or *Replace the threads*
  (palette and design chart, or the colourway shown) — one undo step each.

### Thread usage and shopping list (CO-13, CV-21)

Design panel ▸ *Thread usage*: top and bobbin metres and the share of a cone (500 / 1000 / 2500 /
5000 m) per thread of the version shown, totals, *Copy* and *Shopping list…*. Numbers come from
`DesignStats.thread_usage`; an engine without it gets a marked estimate from the planned stitches
(path + 1 mm per needle point, bobbin 40 % of the path). The shopping list multiplies by the pieces
to sew and a waste allowance, groups slots with the same thread (a split slot buys the same cone) and
rounds cones up; CSV with translated headers or plain text; any colourway. Choices: `ui.threadUsage`.

### Needle map (CO-14)

For machines with more than one needle (the design's machine, a user machine wins): Design panel
summary ("Needles: 3 of 4 threads · 1 to thread", *Needle map…*) and the dialog: a strip of the
machine's needles (what is threaded now, what this design needs there, red = rethreading), a needle
select per used thread, *Suggest (least rethreading)* — threads already on the machine stay (same
brand + code, else ΔE00 < 2 and name), new ones go to empty needles, then to needles whose thread the
design does not need; slots with the same thread share a needle; more threads than needles is
reported. *Apply* writes `settings.needles` (one undo step) and, when ticked, remembers the machine's
threading (`ui.needleLoads[machineId]`).

### Print / PDF (OU-04 … OU-07, HO-06)

File ▸ Print / PDF… (Ctrl+P): *Worksheet*, *Approval sheet*, *Placement print* (1:1 with centre
cross and the hoop outline + template grid), colourway, customer (approval), notes (the design's
notes prefilled), sections (defaults per kind, "Use these choices by default"), A4 / Letter, mm / in,
company name and logo (PNG / JPEG ≤ 2 MB, data URL) saved per user (`ui.reportSettings`, OU-06). A
**live preview** of the engine's PDF (iframe, refreshed 400 ms after a change, latest wins) sits next
to the choices; *Save PDF…* uses the host save dialog, *Open to print* (web) opens the PDF. The
approval sheet's mock-up is the product preview's (*Use on the approval sheet* there), or an automatic
one (`mockup.ts`: same drawing as the preview — garment SVG, stitches through the placement matrix at
true size, shading mask — first placement the design fits, fabric of the colourway), or none. Without
`engine.report` the dialog explains it and saving is off.

### Exports (OU-08, OU-11, AP-05, OU-14)

- **Export dialog:** colourway, and *Also save* — worksheet PDF and picture PNG — remembered per
  machine with the format (`ui.exportSets`). Desktop writes the extra files next to the machine file
  (`host.writeFile`, no more dialogs); the web downloads each. Only writable `FORMATS` are offered.
  *Export set* (palette / File menu) repeats the remembered set without the dialog. Checks have
  *Why?*.
- **Export outlines (SVG / DXF):** outlines, stitch lines (colourway) or appliqué cut pieces (offered
  when the design has appliqué; *Appliqué cut files…* opens it preset), mirror for cutting from the
  back, a live SVG preview of exactly what is written (`engine.exportVector`; hidden without it).
- **Recent exports:** every machine file, picture, report, CSV and vector export
  (`ui.exportHistory`, newest first, 50), with *Show in folder* where the host has `revealPath`; also a
  "Show in folder" action on the save toast.

### Why? (HL-02)

Every warning in the status-bar popover and the export dialog has *Why?*: what it means at the
machine and what usually causes it (`prod.why.<code>.why / .cause` for all 19 known codes, a generic
text for new ones), the one-click fixes (CV-22) and — with the assistant configured — *Ask the
assistant* (selects the object, opens the panel, sends the warning).

### Objects (SQ-13, CU-08, AD-10)

- **Reverse sewing direction** (Shift+R, context menu): lines and satin lines run the other way
  (handles swapped, a closed path keeps its first node), satin columns reverse both rails and the
  rungs, areas swap entry / exit — pins when set, else the points where their stitches start and end
  now (read with `objectStitches`) become the pins the other way round. One undo step.
- **Use as default for new objects of this stitch type** (context menu, palette): stores the object's
  stitch parameters, underlay and lock stitches per stitch type (`ui.newDefaults`). New shapes of that
  type start with them (`controller.newStitch` + `addObjects` for "Add …" commands); the New fills /
  New lines pickers still decide the type, line look and repeats, satin line width / border mode and
  open-zigzag spacing. The toast offers *Back to the standard*.
- **Ask AI to improve** (desktop): after a successful image → embroidery a toast offers it when a
  provider with `ai.suggestRegions` is set up; the picture and the new region ids go to the vision
  model (cloud consent as usual), the answer lands in the assistant panel with its proposal already
  previewed on the canvas — *Apply* = one undo step, *Discard* drops it. Also in the palette while
  the regions still exist.

### Commands

Palette / menus (`production/actions.ts`): file.report (Ctrl+P), file.exportSet, file.exportVector,
file.cutFiles, file.exportHistory, file.shoppingList, view.colorway.next (Shift+C) / prev / main,
edit.addColorway, edit.shuffleColours, edit.suggestPalette, edit.splitThread, edit.needleMap,
edit.threadCharts, edit.convertCharts, edit.addToStash, edit.reverseDirection (Shift+R),
edit.useAsDefault, edit.aiImprove. All can be rebound and pinned (CU-03, CU-05).

### Store and settings (ui-production)

`productionDoc` (per tab: viewed colourway), `production` (`userCharts`, `report`, `exportSets`,
`needleLoads`, `newDefaults`, `history`, `usagePrefs`, `mockup`, `lastDigitize`), `fabricDefault`;
dialog `{ kind: 'production', view }`. Host settings (sanitised on load, reloaded after a library
restore): `ui.userCharts`, `ui.reportSettings`, `ui.exportSets`, `ui.needleLoads`, `ui.newDefaults`,
`ui.threadUsage`, `ui.exportHistory` (not in the library backup).

### Mock engine (K3 fakes)

`report` (a small valid one-page PDF listing the request), `exportVector` (SVG / DXF from the mock
geometry, mirror), `importVector`, `setUserCharts` (user charts also accepted by `previewColors` and
`conversionTable`), `parseThreadChart`, `conversionTable`, `lastImportReport`, `upgradeDefaults` (D-53, the Rust upgrade rules), thread usage in
`stats()`, colourways in `exportMachine` / `renderPng` / `report`, `ai.suggestRegions`, host
`writeFile` / `revealPath` on the desktop. Recorders: `mock.reports`, `vectorExports`, `renders`,
`exports`, `openOptions`, `userCharts()`, `written`, `revealed`. Switches: `report`, `exportVector`,
`importVector`, `userCharts`, `threadUsage`, `chartHelpers`, `importReport`, `upgradeDefaults`, `hostFiles`.

Styling note: `.k-link-btn` keeps its link colour inside the app, dialogs, menus and popovers (a rule after the
global button reset `.kasnak-app button, .k-modal button … { color: inherit }`).

### Known gaps (ui-production)

- Reports, vector export, chart reading / conversion and thread usage are faked by the mock engine;
  the real PDF layout, DXF and usage numbers come from the Rust owners (io, formats, engine). The
  automatic approval mock-up needs a canvas (none in jsdom: the sheet is then made without one).
- The conversion table from the design's own threads uses the UI matcher (the engine call takes chart
  ids only).
- Per-colourway stitch data (e.g. thread usage that changes with block merging in a colourway) uses
  the engine's per-slot usage; trims / colour-change counts in the status bar stay those of the main
  palette.
- The canvas template-grid overlay of HO-06 is the print only; an on-screen hoop template grid is not
  part of this wave.
- Visual check (own dev server on port 5196, own headless Chrome profile, 1440 × 900, EN and TR):
  colourway strip and colourway view, thread usage, export, Print / PDF with live preview, vector
  export, conversion table, my charts, needle map, harmonies, product preview → approval sheet.

## 17. Design library, import options, USB, templates, backup — wave K3 (ui-library)

Spec: `docs/tools-catalogue.md` rows LB-01, LB-02, LB-03, LB-04, LB-05, LB-09, LB-11, IO-02 (+ IO-03
DXF), IO-07, MC-05, OU-12 and the readable formats of OU-02; decisions D-39, D-47, D-52; contract
"Wave K3" (`HostApi.library`, `removableDrives`, `writeFile`, `revealPath`, `openFile(…, options)`,
`importVector`, `lastImportReport`). Code: `src/library/**` — `model.ts` (pure: search, filters, fit,
sort, virtual grid, CSV, paths), `state.ts` (own store), `ops.ts` (host library calls),
`thumbs.ts`, `importOptions.ts`, `templates.ts`, `backup.ts`, `usb.ts`, `actions.ts`, `install.ts`,
`LibraryView.tsx`, `LibraryDialogs.tsx`, `TabBarItems.tsx`, `TemplateGallery.tsx`, `i18n.ts`
(`library.*`, EN + TR), `fakeLibrary.ts` (fake host services for tests / harness). Thin wiring,
marked `ui-library (K3)`: `KasnakApp.tsx` (install, `<LibraryPane/>` in `.k-main`,
`<LibraryDialogHost/>`), `app/actions.ts`, `store/store.ts` (`DialogState` kind `'library'`),
`store/controller.ts` (`libraryHooks`, machine-format list, import options, vector routing,
`importSvg(…, vector?)`), `components/shell/TabBar.tsx`, `components/dialogs/WelcomeDialog.tsx`,
`i18n/en.ts` + `tr.ts`, a block in `styles/index.css`. Tests: `library/library.test.ts` (pure),
`library/LibraryUi.test.tsx` (the app on the mock engine + `createFakeLibrary`).

### Design library (LB-01, LB-02; desktop, D-52)

Shown only when the host has `library` (the web hides the button, the action and the view).
Open it with the **Library** button at the left of the tab bar, View / palette "Design library" or
**Ctrl+Shift+L**; Esc (outside the grid) closes it, the button toggles.

- **Two modes.** *Side*: a resizable column (260–640 px, drag the right edge or arrow keys on it)
  left of the canvas — the canvas, simulator and sewing order move one column right, so drag and drop
  onto the canvas works. *Full*: the whole editor area under the tab bar, for browsing and batch
  work; the canvas keeps its size underneath (no re-layout, no re-fit). The library reopens in the
  last mode. `.k-main` becomes a CSS grid only while the library is shown (`:has()`); its other
  children get `isolation: isolate` so their floating chips stay under the library.
- **Watched folders** (`library.folders / addFolder / removeFolder`): folder menu in the header —
  filter to one folder, add, stop watching (files stay). First open with no folder: a welcome with
  **Add a folder…**. Scanning (`scan(folder?, onProgress)`) shows "Reading designs… 120 of 3,400";
  adding a folder scans only that folder; ↻ rescans all; newer scans win.
- **Grid / list.** Tiles: thumbnail on the light fabric colour (readable in both themes), format
  badge, ⚠ for unreadable files (error in the tooltip), name, "120 × 85 mm · 12,345 st", colour dots
  (+n). List (full mode): small picture, name, format, size, stitches, colours, date, folder; click a
  header to sort. Full mode offers S / M / L pictures; the side view always uses small tiles.
- **Virtualised.** Only rows on screen (+2 overscan) are in the DOM (`gridWindow`); tiles are memoised
  with numeric boxes, so scrolling renders only the new ones.
- **Lazy thumbnails** (`ThumbnailCache`): tiles on screen ask for 256 px thumbnails; at most 4 host
  calls at once; requests made in one render pass form a batch and the newest batch goes first (after
  a fast scroll, what is on screen now); requests for tiles that left the screen are dropped; ≤ 600
  blob URLs kept, the oldest unused revoked. Keyed by path + modified + size, so a changed file gets a
  new picture.
- **Search** over name, format, folder, machine, hoop and thread names / codes; every word must match;
  accents and the Turkish dotless i are folded ("cicek" finds "Çiçek bahçesi"). Deferred rendering
  keeps typing smooth.
- **Filters** (popover, active ones as removable chips): *Fits the hoop* — any size / this design's
  hoop / the machine's hoops / my hoops, *also when turned 90°* (default on), oval hoops by their
  ellipse; *format* chips with counts; *colours* 1 · ≤ 3 · ≤ 6 · 7+; *stitches* up to 5k / 10k / 20k /
  50k / more; *folder*. Unknown sizes or counts never pass an active filter. **Sort** by name (numeric
  collation), date, stitches, size (area), colours, format; unknown values last. Filters, sort,
  layout, tile size and width are remembered (`ui.library`).
- **Selection:** click, Ctrl+click, Shift+click (range), arrows / Home / End / PageUp / PageDown
  (Shift extends), Ctrl+A, Space toggles, Esc clears (again: closes). Keys typed in the library stay
  there (single-key editor shortcuts don't fire); Ctrl combinations it doesn't use (save, open,
  palette, tabs) and F-keys still work.
- **Open:** double-click or Enter → each design in its own tab (D-39; an untouched empty tab is reused,
  a file already open shows its tab; at most 12 per command). From the full view the editor is shown.
- **Insert into this design:** drag tiles onto the canvas (the full view turns see-through while
  dragging) — each design is read in a scratch document (`createDocument`, closed afterwards), its
  objects and groups pasted **at the drop point** with threads merged into the palette, one undo step
  "Insert <name>", selected. The context menu / selection bar inserts at the view centre.
- **Selection bar / context menu:** Open, Insert, Convert…, Contact sheet (PDF), Design list (CSV),
  Show in folder. Without a selection the "…" menu acts on all designs shown.

### Batch conversion, contact sheet, CSV (LB-03 … LB-05)

- **Convert…** (dialog): machine profile (default: the design's machine; its limits apply; choosing
  one picks its preferred format), format (only writable `FORMATS`, the machine's first), save to
  *next to each original* / a library folder / a USB stick (+ folder on it) / a typed path, and
  *Clean up machine files while reading* (the IO-07 options, on when they change anything). Progress
  bar from `onProgress`; results: "11 converted · 1 failed", errors with the host's message, "Show in
  folder" per file and for the batch. Folders that received files are rescanned.
- **Contact sheet:** `library.contactSheet(paths, { page, language })` — Letter in the US / Canada,
  A4 elsewhere; saved with `host.saveFile`, toast with "Show in folder".
- **CSV:** built in the UI (`libraryCsv`): UTF-8 with BOM, CRLF, `,` in English and `;` with decimal
  commas in Turkish (what spreadsheets in that language expect); columns name, format, width,
  height, stitches, colours, threads (name + brand code), machine, hoop, bytes, modified, folder,
  path, problem; text a spreadsheet would run as a formula is prefixed with `'`.

### Machine-file import options (IO-07)

- **Asked once.** The first machine file opened (Open, drop, library, startup file, Import) shows
  "Opening machine files": drop stitches shorter than x mm (0–3), merge colour blocks of the same
  colour, map colours to a thread chart, read damaged files as far as possible — with a **live
  preview of that very file** (a scratch document reads it with the options: picture plus "Stitches
  12,480 → 12,105 · Colour changes 9 → 6 · Size"; one read in flight, newest options win). **Open**
  remembers the choice (`ui.importOptions`), **Keep files as they are** resets, Cancel / Esc cancel the
  open and the question comes again next time. Afterwards files open silently with the options; while
  another dialog is open the remembered options are used without asking.
- **Shown again only on request:** the tab of a file opened from a machine file shows a chip
  "DST · Import options" at the right of the tab bar (also in the tab's context menu); it opens
  "Import options of this file" with the preview and **Open again** — the file is read again with the
  new options in a tab that takes the old one's place (the old tab closes when it had no changes of
  its own). The palette action "Machine-file import options…" edits the remembered options.
- **What changed** (`lastImportReport`, when the engine offers it): after a machine file is read with
  options, a short toast "flower.dst: Removed 312 tiny stitches · merged 2 colour blocks · 1 warning"
  with **Details** (all changes, ΔE of chart matches, the warnings in a disclosure); nothing is shown
  when nothing changed. Warnings of a lenient read also mark the tab's chip with ⚠, and the tab's
  import options repeat the report ("When this tab was opened").
- Options go to `engine.openFile(name, bytes, options)` only when they change something (`undefined`
  otherwise); a chart that no longer exists is left out.

### Formats (OU-02) and vector artwork (IO-02, IO-03)

- Open / Import filters, drops and the library read every `READABLE_MACHINE_EXTENSIONS` (new formats
  appear automatically). A known embroidery format the engine does not read (HUS, VIP, PCS, PEC, XXX
  …) is read in a scratch document so the **engine's own explanation is shown as is**.
- PDF, AI, EPS and DXF open, import and drop like SVG (same width / centre options) through
  `engine.importVector` — only when the engine has it; PostScript-only files return the engine's hint
  ("re-save with Create PDF Compatible File"), shown as is.

### USB stick (MC-05) and share (OU-12)

- **Save to USB stick** (Ctrl+Alt+S, desktop: `removableDrives` + `writeFile`): with a remembered
  target for the design's machine and that stick plugged in, one keypress writes
  `<stick>\<folder>\<design>.<format>`; otherwise a dialog: stick (refresh), folder on the stick,
  format (machine's first), file name, full path preview, *Remember for <machine>* (`ui.usbTargets`,
  per machine profile). Toast with "Show in folder". "Save to USB stick…" always shows the dialog.
- **Share:** web — the Web Share API with the machine file (machine's format) and an 800 px PNG, only
  where the browser can share files; desktop — "Show in folder" of the saved `.kas`
  (`host.revealPath`); not saved yet → a toast with **Save**.

### Templates (LB-11)

"Save as template…" (palette, welcome) stores the design as `.kas` bytes + a 200 px picture in host
settings (`ui.templates`, ≤ 60, ≤ 6 MB each; same name = replace, shown in the dialog) — desktop and
web alike, and part of the backup. The welcome's template step lists **My templates** next to the
three starters (× removes, Undo in the toast; "Save this design as a template…" when the design has
objects); a template opens as a new, unsaved design in a tab. With tabs, a starter template or an
empty design chosen on top of existing work now opens in a new tab instead of being greyed out.

### Library backup (LB-09)

"Export my Kasnak library…" writes one JSON file (`Kasnak library <date>.kasbackup`, format
`kasnak-library` v1) with the user's own assets that exist: `ui.hoops`, `ui.fabrics`,
`ui.userCharts`, `ui.templates`, `ui.shortcuts`, `ui.quickStrip`, `ui.reportSettings`,
`ui.exportSets`, `ui.needleLoads`, `ui.newDefaults`, `ui.importOptions` (not per-computer paths such as
`ui.exportHistory` or `ui.usbTargets`). "Restore…" validates the file (format, version, size, each
asset through its sanitiser; unknown keys ignored) and shows per asset "3 new · 1 updated / Already
the same"; **Merge** adds and updates, never deletes (lists by id, keyed settings by key, quick strip
as a union, report settings without wiping your logo / company), saves the settings and updates the
running app (hoops, fabrics, shortcuts, quick strip, templates, import options);
`onLibraryRestored(c, keys => …)` lets other modules reload theirs (ui-production does).

### Store, settings, actions

Library state lives in its own vanilla store (`libraryStore(c)`, `useLibrary`): pane, folders,
entries, scan progress, query, prefs, selection / anchor / focus, dragging, import prefs, templates —
so browsing never re-renders the editor. Host settings: `ui.library`, `ui.importOptions`,
`ui.templates`, `ui.usbTargets`. Actions: `view.library` (Ctrl+Shift+L), `file.saveAsTemplate`,
`file.newFromTemplate`, `file.importOptions`, `file.saveToUsb` (Ctrl+Alt+S), `file.saveToUsbAs`,
`file.share` (desktop label "Show in folder"), `file.backupLibrary`, `file.restoreLibrary`.

### Measured (D-47)

Production build of the dev harness with the fake library injected (own server, own headless Chrome,
1440 × 900), 10,003 designs, full view, M tiles: scroll 120 frames of 180 px — 10.4 ms average,
p95 14.7 ms, max 25 ms, 54 tiles in the DOM; search "design 0999" over 10k designs → results on
screen 43 ms; closing the library 3 ms; nothing of the library renders while it is closed. Filter +
sort of 10,000 entries in jsdom: about 130 ms on a loaded machine (unit test bound 250 ms). (Dev build
with StrictMode: scroll 18.6 ms average.) Real thumbnails and scans are host work (IPC) and not included.

### Known gaps (ui-library)

- The host side (`HostApi.library`, drives, `writeFile`, `revealPath`) is implemented by the bindings
  developer; tested here against `createFakeLibrary` only. The scan returns its list at the end
  (the contract has no streaming), so a first scan of a huge folder shows only progress until done.
- A folder for batch output / USB is typed (no folder picker in `HostApi`); the stick list comes from
  the host. No "eject" after saving.
- Insert by drag works on the desktop (scratch documents); single-document adapters fall back to
  File ▸ Import at the view centre.
- Desktop "share" is "Show in folder" (no OS share sheet in the host API).
- Templates are stored in host settings (fine for dozens; very large designs over 6 MB are refused).
- Library entries of the same file in two watched folders (nested folders) appear twice.

## 18. Multi-hooping (K5)

Spec: `docs/tools-catalogue.md` rows HO-06 (on-screen part), HO-07 … HO-11; decisions D-47, D-58;
contract "Waves K4 / K5" (`Design.hoopings`, `DesignSettings.{basting, basting_margin, hooping}`,
`set_hoopings`, optional `EngineApi.hoopingPlan(preview?)` / `hoopingPattern` / `exportHoopings`). Code: `src/hooping/**` —
`geometry.ts` (hoop frames, rotation, template grid, match marks), `layout.ts` (auto layout, add,
repeat), `coverage.ts` (UI estimate, uncovered stitches, part masks, view filter), `state.ts` (own
vanilla store), `commands.ts`, `plan.ts`, `view.ts`, `install.ts`, `export.ts`, `actions.ts`,
`HoopingOverlay.tsx`, `HoopingPanel.tsx`, `functions.tsx` (ui-fn (hooping/roster/font)), `DesignHoopingSection.tsx`, `HoopingExportChoice.tsx`,
`i18n.ts` (`hooping.*`, EN + TR). Thin wiring marked `ui-hooping (K5)`: `canvas/CanvasOverlay.tsx`
(mounts `<HoopingOverlay/>`, hides the single hoop when the design has hoopings),
`canvas/CanvasBackground.tsx` (fabric under each hooping), `components/panels/DesignPanel.tsx`,
`components/dialogs/ExportDialog.tsx`, `app/actions.ts`, `i18n/en.ts` + `tr.ts`, a block in
`styles/index.css`; mock fakes in `testing/mockHooping.ts` (+ marked lines in `mockEngine.ts`).
Tests: `hooping/hooping.test.ts` (logic + controller), `hooping/preview.test.ts` (live plan, per-hooping
stream, warm-up; ui-k45), `hooping/HoopingUi.test.tsx` (whole app). ui-k45 wiring (marked
`ui-k45 (glyphLayout / hooping preview)`): `store/store.ts` (`simPattern`), `store/controller.ts` (`simData`,
`loadSimObjects`, tab switch), `components/shell/SimulatorPanel.tsx`, `canvas/CanvasBackground.tsx` (the simulator
sews `simPattern ?? pattern`), `components/shell/TopBar.tsx` (View menu).

### Hooping mode (HO-07)
- **Offer:** when the design stops fitting its hoop (not even turned 90°), a toast says "This design
  is larger than the hoop" with **Split over several hoopings** (dismissed once it is split); the
  Design panel's hoop section and the export dialog offer the same. Arrange menu / palette:
  *Hooping mode* (**Ctrl+Alt+H**), *Split over several hoopings*, *Auto layout hoopings*, *Repeat
  hoopings for a border…*; File: *Export one file per hooping…*. All rebindable (CU-03).
- **Canvas:** every hooping is drawn rotated with its frame, dashed field, centre cross and a numbered
  badge (= sewing order) whenever the design has hoopings; the single hoop, its fabric and its
  out-of-field tint are then replaced by the hoopings' (fabric under each, red = stitches outside
  every hooping). In the mode the hoops are interactive: drag the body or the badge (Shift = one
  axis), turn with the knob above the selected hoop (snaps to 5° and to 90° within 3°; Shift = 90°
  steps, Alt = free), arrow keys nudge 1 mm (Shift 10, Alt 0.1; presses within 600 ms are one step),
  Delete removes, Esc deselects / leaves. The hoops' pointer events stop at the layer, so the canvas
  tool never sees them; middle-button and Space drags still pan. One undo step per drop. Also in the
  View menu: *Hooping mode*, *Show / Hide the hoop template grid*.
- **Live preview (ui-k45):** while a hoop moves / turns / is nudged, or the overlap slider moves, the
  engine plans a copy of the design with the in-progress values (`hoopingPlan({ hoopings, settings })`
  — the document and its history stay as they are) and the canvas and the panel show *its* split: each
  hooping's parts in its colour, the uncovered areas in red, its registration marks (`marks_out` sewn
  last: solid crosshairs; `marks_in` sewn first: outlined; in the hooping's colour, screen-size), the
  counts, warnings and "covered" line. At rest the same parts and marks come from the committed plan.
  One request in flight; frames that arrive meanwhile only replace the next request (the newest
  values win); answers of an ended / cancelled gesture or another document are dropped. Until the
  first answer of a gesture (or without `hoopingPlan`) the UI estimate shows: the stitches outside
  every hooping turn red (`coverage.ts`). After the drop the last answer *is* the committed plan when
  it matches the document (no second engine call, no flicker). Opening the panel warms the engine's
  planner once (`warmHoopingPlan`: `hoopingPlan()` in the background, one hoop on the design as a
  preview when it has none; skipped when the plan was already asked; the answer is not used).
- **Panel** (ui-fn (hooping/roster/font): in the **function panel**, `hooping.panel` — it was a
  floating card at the top left of the canvas; `hooping/functions.tsx` keeps it in step with the
  mode of the tab on show: entering the mode opens it, leaving closes it, Done / ✕ / Esc inside or
  another function leave the mode, hiding it behind its tab keeps the mode and the draggable hoops;
  the view is fitted left of it, `panelReserve`): hoop for new
  hoopings (machine hoops, my hoops, the design's; with a selected hooping it changes that one's
  hoop), **Auto layout** (fewest hoopings: grid spread evenly over the design box with field overlap
  = split overlap + 10 mm, empty cells dropped, hoop straight or turned 90°, inscribed rectangles for
  oval hoops), **Add** (next to the last one), **Repeat**; the hoopings in sewing order with stitches /
  colours (engine plan; "≈" estimate without it), *show only* (canvas and simulator), *sew-out
  preview* (shows it alone and opens the simulator; with `hoopingPattern` the hooping's own stream —
  parts, registration marks, basting — exactly as its file sews it), earlier / later, remove; the selected one's
  centre X / Y, angle, *Turn 90°*, name; plan warnings; *Export…*; *Back to one hoop*.
- **Split settings** (HO-08 / HO-09 / HO-10, one `set_settings` step each): overlap 0–10 mm,
  split along colour edges, registration marks, baste each hooping (defaults = Rust
  `HoopingSettings::default`).
- **Repeat for a border (HO-11):** count 2–30, direction → ↓ ← ↑, step (default: neighbouring fields
  overlap by the layout overlap); dashed live preview with the match marks (crosses on the middle of
  each overlap); *Use n hoopings* replaces the hoopings in one step.

### Basting and template grid (HO-10, HO-06)
Design panel ▸ Machine and hoop: **Basting** Off · First · At the first stop (`settings.basting`, any
design) and *Distance outside the design* 1–30 mm (live preview through `controller.preview`, one
step on release); the multi-hooping summary ("Sewn in 3 hoopings · Edit hoopings · Export files…")
or the split offer; **Hoop template grid** (also View action **Shift+G**): 10 mm (½ in with inch
units) grid and centre cross clipped to the hoop field (oval too) — the design's hoop, or the selected
/ every hooping. Remembered in `ui.hooping` (`{ template, hoop, repeat }`, sanitised).

### Export per hooping
The export dialog (Ctrl+E) shows *Hoopings: One file per hooping (n) · Whole design in one file*
when the design has hoopings and the engine has `exportHoopings`; per hooping it calls
`exportHoopings(format, { colorway })` and writes `<stem>-1.<ext>` … (`-<name>` for named hoopings),
in sewing order: desktop with `pickFolder` asks once for a folder, with only `writeFile` the first
file goes through the save dialog and the rest next to it, the web downloads each; a plugged-in USB
stick (MC-05) is offered as destination (folder remembered for the machine). Refused while an area is
uncovered (with "Show"). Every file lands in Recent exports. The worksheet / picture extras apply to
single-file exports only.

### State and engine use
`hoopingStore(c)` (per app): per tab `{ mode, selected, view }`, the live drag, the previewed settings
(`settingsDraft`), the plan entry (`{ tab, revision, engine, local, error }`), the live plan entry
(`preview`: `{ tab, revision, key, plan, error }`), prefs, the repeat preview. `installHooping(c)` (by the
overlay; reference counted) loads prefs, keeps the plan current (one `hoopingPlan` call in flight,
newest revision wins, only when the design has hoopings) and the live plan (`installPreviewPlan`, above;
`shownEnginePlan` picks what to draw), derives the "show only" pattern, keeps indices valid after undo,
offers the split, and handles the keys.
**Show only / sew-out preview** (`view.ts`): with `hoopingPattern(index)` the hooping's stream (hoop
coordinates: origin = hoop centre, hoop axes) is placed on the design by its `center` and `rotation_deg`
(`placeHoopingPattern`: x' = cx + cos·x − sin·y, y' = cy + sin·x + cos·y, clockwise with Y down — the
engine's `Field::design`) and set as both `previewPattern` (canvas) and `simPattern`: the simulator sews
`simPattern ?? pattern`, so its timeline, events, colour blocks, ghost and video follow the hooping's own
stream (marks and basting included, the hidden part no longer takes time). One request at a time per
revision (cached per tab / revision / hooping); an earlier stream of the same hooping stays while the
next one comes. Without the call, during a live edit preview, or when the engine refuses (nothing to
sew), the view is the UI estimate: `previewPattern` with the other stitches as zero-length jumps (same
command count; from the engine's part outlines rasterised, else hoop fields). Excludes the colour solo.
Mock: `hoopingPlan(preview?)` splits stitches by hoop field (hull outlines) of the design or the previewed
copy, `hoopingPattern(index)` gives the hooping's stitches in hoop coordinates with crosshair marks on the
overlap with the earlier hooping (first) and the later ones (last) and a basting box as its own first block,
`exportHoopings` makes one fake file per hooping and refuses uncovered designs; `validate` skips
`hoop_too_small` with hoopings; the plan carries registration marks per hooping (`marks_in` / `marks_out`
from the same overlaps as the stream's crosshairs, none with `registration_marks` off); switches `hooping: false` (no plan / export / stream), `hoopingPattern: false`
(the filter fallback); recorders `mock.hoopingExports`, `mock.hoopingPlanPreviews` (the `preview` argument of
every `hoopingPlan` call, null = the document's).

### Measured (D-47)
jsdom: estimate + red path for 50k stitches × 4 hoopings 34 ms in the test run (bound 250 ms; a drag
re-computes it through `useDeferredValue`); the auto-layout cases run in < 10 ms each (points sampled to ≤ 20k).
ui-k45 live plan (`preview.test.ts`, jsdom): the UI's own work per drag frame (request, keys, throttle)
0.012 ms (bound 1 ms; 500 frames, answers withheld), drawing one answer's parts 0.035 ms (bound 5 ms); the
engine call itself runs off the frame (about 3 ms on the web for a typical design; desktop benchmark 27.6 ms
warm, 52 ms cold → the warm-up when the panel opens). Visual check:
own dev server (5202), own headless Chrome, 1440 × 900, EN / TR, light / dark: mode, auto layout
(9 hoopings for a 229 mm patch in 120 × 115), drag + turn (one step each), show only, repeat preview
with marks, template grid, Design panel, export dialog.

### Known gaps (ui-hooping)
- The engine's split, registration marks and basting are in (engine-k5), with `hoopingPlan(preview)`,
  `hoopingPattern` and `exportHoopings` in both adapters (e99e17b); the hooping order sheet (Print / PDF,
  report kind `hoopings`) and the AI / MCP hooping tools exist (52f2090). This UI's tests still run on the
  mock engine only.
- `hoopingPattern` is the base palette's stream: with a colourway shown, the per-hooping view uses the
  palette's threads (no colourway argument in the contract; request deferred).
- The repeat panel's preview (HO-11) is the UI's (dashed hoops, match marks from `geometry.ts`), not
  planned by the engine. Dragging a hoop back onto its committed place shows the estimate until the drop.

## 19. Lettering (K4) — ui-lettering

Spec: `docs/tools-catalogue.md` rows LT-02, LT-04, LT-10, LT-11, LT-14 … LT-19, LT-22, AR-21, OS-13,
AD-06 (and AR-14 for text); decisions D-54 … D-56, quality bar D-47; contract "Waves K4 / K5"
(`TextSpec` effects, `Object::{guide, envelope}`, `Design.roster`, optional `fontInfo`,
`textToObjects`, `convertFont`, `exportRoster`). Code: `src/lettering/**`, `components/panels/TextSection.tsx`,
`tools/lettersTool.ts`, `tools/envelopeTool.ts`, `testing/mockLettering.ts`. Thin wiring marked
"ui-lettering (K4)": `store/store.ts` (ToolId `letters` / `envelope`, slice `lettering`; the dialog kind
`lettering` is gone — ui-fn (hooping/roster/font)), `tools/index.ts`, `app/actions.ts` (TOOL_ICONS, `createLetteringActions`, `extendBreakApart`),
`canvas/CanvasOverlay.tsx` (`LetteringLayer`), `canvas/ToolOptionsBar.tsx` (chips), `canvas/CanvasContextMenu.tsx`,
`components/panels/ObjectPanel.tsx` (`LetteringObjectExtras`), `components/dialogs/DialogHost.tsx`, `components/panels/AutoDigitizePanel.tsx`,
`KasnakApp.tsx` (`installLettering`), `i18n/en.ts` + `tr.ts` (`lettering.*` from `lettering/i18n.ts`, tool names,
palette keywords), `testing/mockEngine.ts`, a block in `styles/index.css`.
Tests: `lettering/lettering.test.ts` (logic, tools and commands against the mock engine),
`lettering/LetteringUi.test.tsx` (panels, name list, font wizard), `lettering/glyphLayout.test.ts` (ui-k45: handles from
`glyphLayout`, index convention, refresh, fallback). ui-k45 code: `lettering/glyphFeed.ts`, `lettering/placements.ts`; marked
lines in `testing/mockEngine.ts`, `testing/mockLettering.ts`, `i18n/en.ts` + `tr.ts` (Outline, D-64), `styles/index.css`.

### Where the letters are (`glyphLayout`; measured as the fallback)
**With the engine's `glyphLayout(id)`** (ui-k45; `lettering/glyphFeed.ts`, `lettering/placements.ts`): one
placement per letter that sews something, in design mm with the envelope and transform applied —
`centre` (rotation pivot of the override), `base` (scale pivot), `angle_deg` (the letter's x axis incl. its
override rotation) and `box` (ink bounds in the letter frame). **Index convention:** a letter's index counts
the characters (code points) of `text` with `\n` left out, like `GlyphOverride.index` and the probe below;
spaces (and characters the font lacks) sew nothing and get no placement, so indices skip them ("A BC" → 0, 2,
3; a cluster of several characters has its first character's index). Overrides are therefore matched by
`index` directly, and handle drags map back to the same override fields as before (`offset` in the baseline
frame, `rotation_deg`, `scale`). **Refresh:** the letters tool follows the selected text (`createGlyphFeed`):
the first version of an object is asked at once, every later change (committed overrides, text, font,
transform, envelope) after a 40 ms pause; one request at a time, the newest version is asked next, answers
for an object no longer followed (another selection or document) are dropped. **Drags never ask:** the
handles of the shown object (other overrides, another transform) are derived from the newest answer in shape
space (`placementsOnCanvas`: centre moved by the size change about the base and by the shift in the baseline
frame, base turned with the letter about the centre, box scaled) — exact for the answered object and for
transform changes, a close preview under an envelope until the next answer. When the letters themselves
changed (text, font, size, spacing, baseline, envelope) the handles wait for the answer. The envelope tool
takes the text's un-warped box from the placements when the text has no envelope (`textBox`), else measures
it. A version the engine can't lay out (e.g. a missing font) falls back to the probe.

**Without `glyphLayout`** (older adapters; mock `glyphLayout: false`) `lettering/probe.ts` **measures** it in a scratch document
(`lettering/scratch.ts`: `createDocument`, one job at a time, closed after 20 s idle): a probe copy of the
text (straight baseline, no transform / envelope / effects) is laid out twice with very large letter and
line spacing, its outlines are clustered into one ink box per letter (`readProbe`; characters the font
lacks — `fontInfo.chars` — are skipped), and because positions are linear in the spacing the two probes
extrapolate exactly to the object's own spacing (`combineProbes`, independent of the alignment rules).
The straight layout is placed on the baseline like `kasnak-text` (`layout.rs`: glyph baseline centre at
arc length *pen + advance/2*, rotated to the curve; `placeOnBaseline`), then the letter's override, the
envelope and the transform are applied (`lettersOnCanvas`). Cached per document and layout key; overrides
never re-measure. Without scratch documents `estimateLayout` clusters the object's own outlines (straight
baselines only). The probe's model rotates about the ink-box centre; the engine's pivots (what
`glyphLayout` reports) are the middle of the letter's cell at half its cap height (rotation) and on the
baseline (size), so probe handles can sit a little apart from the engine's. Other assumptions of the
fallback: the envelope box of text = the letters' boxes after overrides; vertical text ignores the baseline
shape; alternating colours skip spaces.

### Letters (LT-10) — tool `letters`, Shift+L, "Adjust letters"
A white handle per letter (adjusted letters tinted). Drag = move (letter frame, so arcs work); Shift+drag
or the square = size about the baseline centre (20–500 %); the knob = turn about the centre (Shift 15°);
click = select (Shift+click adds, box selection, Ctrl+A, Tab / Shift+Tab); arrows nudge 0.1 mm (Shift
1 mm, one step per burst); Delete resets; the shadow diamond moves the shadow. Every drag previews live
(`controller.preview`) and commits one step ("Move / Resize / Turn letter", "Move shadow"). The chip shows
the selection with colour swatches ("Same as the text"), turn and size fields, Reset letter, Reset all,
Done. Overrides are stored sparsely (`withOverrides` drops defaults) and **follow the letters when the text
is edited** (`remapOverrides`: unchanged start / end keep their adjustments).

### Envelopes (LT-11, AR-21) — tool `envelope`, Shift+E, any object but stitch-only ones
Object panel ▸ Envelope: 12 preset tiles (arch up / down, bridge, valley, bulge, pinch, pennant ×2,
perspective ×2, diamond, wave — `lettering/envelope.ts`); pointing at a tile previews it on the canvas,
a click applies it (one step) and switches to the point editor. The tool shows the warped frame and the 8
control points (corners square); drag = reshape (preset becomes `custom`), Shift = also its mirror point,
arrows nudge 1 % (Shift 5 %), Delete removes. The un-warped box is the shape's own box (paths, columns) or
the text box (from `glyphLayout` without an envelope, else measured). Chip: presets, Remove envelope, Done.

### Text panel (TextSection, owned)
Text field with **Ω symbols** (LT-16: `fontInfo.chars` in groups, arrow-key grid, inserted at the cursor as
one step "Insert Ş"; a generic set with a note when the engine can't list them) · **Font picker** (LT-02:
search, groups All / ★ Favourites / Script / Serif / Sans / Block / Small / My fonts / On this computer — groups
from the name, Small from `max_height_mm ≤ 12`; every row draws *the user's text* in that font from scratch-
document outlines, the size range, a star (`ui.fontFavourites`); hover / ↑↓ previews live on the canvas,
click / Enter applies, Esc goes back; "Make embroidery font…"; groups Chinese / Japanese / Korean (D-112,
`lettering/scripts.ts`): those fonts show under All only for a text in that language, then first, and otherwise draw a
word of their own. New text typed in one of them takes the plain font by itself, with a note; any text with letters its font
lacks shows them with a button for a font that has them) · height + **size range** (LT-15: "Good size
for this font: 8–80 mm", or a warning with "Use 8 mm"; on the canvas a ⚠ beside text outside its range,
labelled when selected) · alignment, baseline, spacing · **Adjust letters** + Reset all · **letter stitch**
Automatic / Satin / Fill / Running stitch / **Outline** (D-64, ui-k45: hollow letters, both edges of each stroke
sewn twice as a running stitch — a picture of the chosen stitch beside the list and a hint under it; like
"Running stitch" it only sets `glyph_stitch`, the object's stitch kind stays; the engine sews it like Run until
the text team's stitch lands) · angle, weight · **Vertical** (LT-19) and **Letter order** Automatic / Left to right / Centre out (LT-14) ·
**Effects** disclosure (LT-17): border (run / triple / satin, width, distance, thread or "same as the
letters"), shadow (fill / outline, shift X / Y, thread; drag in Adjust letters), alternating colours (2–8
threads) · **Name field** (LT-22) + list column + "Name list…" · **Convert text to objects** (LT-18).

### Convert, break apart, guides, outlines only
- **Convert text to objects** (LT-18, Ctrl+Alt+T, palette, panel) uses `engine.textToObjects` through
  `applyEngineChange` (one step per text) and selects the new objects. **Break apart** (AR-14, ui-arrange's
  action, wrapped by `extendBreakApart`) does the same when the selection is text.
- **Guides** (OS-13, Ctrl+Alt+G "Make guide / Make stitched again", object panel switch, context menu): never
  stitched, drawn as thin blue dashed outlines (`LetteringLayer`, outlines fetched per changed guide) and
  left out of stats by the engine. **Image → embroidery ▸ Outlines only (guides)** sends
  `outlines_only: true` (AD-06).

### Name list (LT-22) — Ctrl+Alt+N, "Name list…"
In the function panel (`lettering.roster`, `RosterPanelBody`; ui-fn (hooping/roster/font) — it was a
floating panel over the canvas; Done / ✕ / Esc close it and end the row preview): one column per name field (placeholder) plus the roster's
own columns (unused ones dimmed); type in the grid (Enter / ↓ / ↑ move, the last line adds a row), paste
straight from a spreadsheet (tab / semicolon / comma, quotes, header row mapped by name), Import CSV,
add / delete rows; every edit is one step ("Edit / Paste / Import names"). The focused row is **previewed on
the canvas** (badge "Name 2 of 12: Ali"; empty cells keep the template text). Export: format (machine's
first), *One file per name* or *One file, stop between names* → `engine.exportRoster`; the files go to a
folder (`host.pickFolder` + `writeFile`), one file through the save dialog, or **one ZIP** (`lettering/zip.ts`,
stored entries, CRC-32) where the host can't write folders; choices remembered (`ui.rosterExport`).

### Make embroidery font (LT-04, D-55)
Palette *Make embroidery font…* (also in the font picker), in the function panel (`lettering.fontWizard`,
`FontWizardBody`; ui-fn (hooping/roster/font) — it was a modal; hidden without `convertFont`, the font
file is still picked in the system's dialog): the licence note and "I may use this font for
embroidery" come first; then `convertFont` → the converter's notes, a name field and the glyph grid (the
converted font drawn in the scratch document) → *Save to My fonts* (`ui.myFonts`, base64, ≤ 6 MB each,
≤ 40) or *Save and use for the text*. A my font is embedded with `putAsset` when used (`FontRef::Embedded`);
fonts of the design are listed by their my-font name.

### Mock engine (K4 fakes, `testing/mockLettering.ts`)
Text laid out with the same model as the UI (overrides, arcs, vertical, envelope), shadow / letters / border
sewn as separate parts with their own threads (per-letter and alternating colours, letter order), envelopes
on paths and columns, guides skipped in patterns and `objectStitches`, `fontInfo` (built-ins with ranges,
system fonts, converted fonts), `textToObjects`, `convertFont` (checks the TTF / OTF signature, returns a
JSON `.kasfont`), `exportRoster`, `autoDigitize({ outlines_only })` → guides, host `pickFolder` (opt-in),
`glyphLayout` (ui-k45: placements from the same model, measured through envelope and transform like the
engine; switch `glyphLayout: false` = the probe fallback), `glyph_stitch: 'outline'` sewn and converted like
Run. Recorders `rosterExports`, `convertedFonts`; switches `fontInfo`, `textToObjects`, `convertFont`,
`exportRoster`, `pickFolder`, `glyphLayout`. Three more built-in names (serif, block, small) so the picker groups have members.

### Store, settings, actions
Slice `lettering` (all tabs): `favourites`, `myFonts`, `letterSel`, `rosterRow`, `rosterExport` (letter selection
and previewed row reset on tab change). Host settings `ui.fontFavourites`, `ui.myFonts`, `ui.rosterExport`.
Actions: `edit.adjustLetters` (Shift+L), `edit.resetLetters`, `edit.envelope` (Shift+E), `edit.chooseFont`
(Ctrl+Shift+F), `edit.insertSymbol`, `file.makeFont`, `edit.textToObjects` (Ctrl+Alt+T), `edit.toggleGuide`
(Ctrl+Alt+G), `file.roster` (Ctrl+Alt+N) — all rebindable and pinnable.

### Measured / checked
With `glyphLayout` a change costs one engine call (after a 40 ms pause); without it, two scratch-document
calls (add + outlines per probe). Drags move the handles without engine calls (overrides applied
analytically) and preview through the throttled `controller.preview`. ui-k45 (`lettering/glyphLayout.test.ts`,
jsdom): handles of a 178-letter text from the placements 0.43 ms per drag frame (the probe model 0.61 ms; bound
4 ms). One visual check in the dev harness (own server, port 5201, Turkish UI): handles on the arc text of
the demo patch, a letter dragged with its frame and knob.

### Known gaps (ui-lettering)
- Real-engine behaviour of overrides, envelopes on text, vertical text, alternating colours and roster
  export is built against the contract and the mock (`glyphLayout` exists and is used, ui-k45; this UI's
  tests run on the mock).
- While a letter is dragged under an envelope the handles follow the UI's model (the envelope's stretch is not
  re-applied per frame); they settle on the engine's answer after the drop. An envelope added outside the
  envelope tool makes the tool measure the text box (or unwarp the placements' box) once; an engine call for
  the un-warped text box would make it exact (request deferred).
- Without `glyphLayout` (older adapters): probes need `createDocument`; single-document adapters get the outline
  estimate (straight baselines) or no handles (a note on the canvas; the chip fields still work). Clusters ≠
  characters (combining marks, ligatures) make the probe fail → estimate.
- Font groups come from names (no category in `FontInfo`); system fonts are previewed only when shown.
- My fonts are not in the library backup yet. (The worksheet's name list and the web personalisation mode,
  LT-23, came with ui-decor: §20.)

## 20. Decorative tools (K5) — ui-decor

Spec: `docs/tools-catalogue.md` rows AR-18 … AR-20, OS-09, FS-05 … FS-11, FS-18, SQ-09, SQ-10, SM-03, SM-04,
AP-06, AP-07, SP-02, CU-07; decisions D-47, D-59 … D-61; contract "Waves K4 / K5" (`Design.{links, branches,
styles, motifs}`, `FillParams.{radial_centre, guide_curves, texture, stamps, split_lines}`, `MotifRun` /
`MotifFill`, `AppliqueParams.fabric`, `Object.pins`, `settings.lace`, `OpenPattern 'lattice'`, optional
`builtinMotifs`, `motifFromObject`, `splitObjectAt`, `batchApplique`; report kind `hoopings`, sections `roster` /
`guides`). Code: `src/decor/**` — pure logic `linkGeometry.ts` (the engine's `links.rs` placements, `copyFrom`,
`syncLinks`), `links.ts`, `motifs.ts`, `fills.ts`, `branches.ts`, `pins.ts`, `applique.ts`, `lace.ts`,
`laceFixes.ts`, `styles.ts`, `colors.ts`; own vanilla store `state.ts` (prefs `ui.decor`, handle drags, chosen
pin, style manager); `install.ts` (prefs, pin keys, controller hooks); `fabric.ts` (appliqué fabric pieces for the
stitch renderer); `personalise.ts`; components `DecorLayer.tsx` (canvas), `LinkSection.tsx`, `DecorObjectExtras.tsx`, `DecorStitchExtras.tsx`,
`MotifParams.tsx`, `MotifPicker.tsx`, `NewMotifChoice.tsx`, `StylesSection.tsx` (panel + manager),
`FilmBadges.tsx`, `SimPinActions.tsx`, `DesignDecorSection.tsx`, `DecorToolChip.tsx`, `icons.tsx`, `actions.ts`,
`i18n.ts` (`decor.*`, EN + TR); tools `tools/decorLinesTool.ts` (`guideCurves`, `splitLines`) and
`tools/stampTool.ts` (`stamp`); mock fakes `testing/mockDecor.ts`.
Thin wiring marked `ui-decor (K5)`: `store/store.ts` (ToolIds), `tools/index.ts`, `app/actions.ts` (TOOL_ICONS,
`createDecorActions`), `app/labels.ts` (engine labels "Split object", "Batch appliqué"), `store/controller.ts`
(`decorFollowers` in `exec`, `decorNewStitch` in `newStitch`), `lib/objects.ts` (motif kinds in
`availableStitchKinds`; pins move with `withWorldTransform`), `lib/newStitch.ts` (`motif_run`, `motif_fill`,
`lattice`), `components/panels/{StitchParams, NewStitchPickers, ObjectPanel, DesignPanel, K2Params, icons}.tsx`,
`components/shell/{SequencePanel, SimulatorPanel, TopBar}.tsx`, `canvas/{CanvasOverlay, CanvasView,
ToolOptionsBar, CanvasContextMenu}.tsx`, `lib/simVideo.ts`, `production/{ReportDialog.tsx, state.ts, warnings.ts, i18n.ts}`,
`shell/fixes.ts`, `library/backup.ts`, `i18n/en.ts` + `tr.ts`, `testing/mockEngine.ts`, a block in
`styles/index.css`. Tests: `decor/decor.test.ts` (logic, controller, tools against the mock),
`decor/DecorUi.test.tsx` (whole app), `decor/fabric.test.ts` (fabric pieces, canvas switch, sew-out video).

### Linked copies (AR-18 … AR-20, D-59)
- **Make:** properties panel ▸ *Linked copies* ▸ Mirror · Wreath · Array, Arrange menu / palette *Mirror symmetry*
  (**Shift+M**), *Wreath / kaleidoscope* (**Shift+W**), *Array (rows × columns)* (**Shift+A**), context menu
  ▸ Decorate. Works on every selected object (each gets its own link with shared values). One undo step: the copy
  objects (inserted right after their source, named "… copy n", placed like the engine would) and the `Link`.
  First values (D-47, fewest steps): mirror left–right across the hoop centre line when the selection is on one
  side of it, else beside the selection; wreath of 6 around the hoop centre (or around a point below a selection
  that covers the centre); array 2 × 2 with the selection size + 5 mm.
- **Edit:** the source's panel shows the kind (switching adds / removes copies in one step), mirror axis
  (left–right / top–bottom / both) and axis X / Y, wreath count, radius (moves the source), kaleidoscope, centre,
  array rows / columns / spacing — numbers preview live while scrubbed / dragged and commit one step; *Copies use
  the source's thread*, *Select all*, *Unlink* (the copies stay as ordinary objects), *Remove copies*.
- **Canvas** (Select tool, one object of a link selected): mirror axis line(s) across the view with a diamond knob
  (drag; snaps to the hoop centre within 6 px and to 0.5 mm, Alt free); wreath: dashed circle, centre knob,
  radius knob on the source, count knob on the first copy (drag round the circle: count = 360° / angle, 2–72);
  array: cell dots, column / row spacing knobs, a "rows × cols" pill that drags the grid larger / smaller. Every
  drag previews live (`controller.preview`, the engine syncs the copies) and is one undo step; Esc cancels. Every
  copy has a small chain badge (all links up to 60 copies, else the selected link's).
- **Copies are edited through the source.** `withLinkFollowers` runs on every command: an edit of the source with
  its copies is left to the engine's sync (copies keep their name, visibility, lock, connector); moving / scaling
  the whole link moves its centre / spacing (checked against the placements; a mirror pair turned by 30° cannot be
  expressed → the copies are unlinked and keep what the user did); editing only a copy unlinks that copy (nil slot,
  toast); recolouring a copy keeps the link and turns *Copies use the source's thread* off. A copy's panel says
  "Linked copy of …" with *Select the source* and *Unlink*. Pins added on a copy unlink it too (pins come from the
  source).

### Motif runs and motif fills (OS-09, FS-10, FS-11, D-60)
- Stitch type tiles *Motif run* (any line, closed outline, column outline) and *Motif fill* (closed shapes; on a
  satin column = motif column), advanced-stitches editions. New lines / New fills pickers offer *Motif run* /
  *Motif fill* (+ *Lace lattice*), with the motif for new objects next to them.
- **Picker:** a button with the drawn motif opens a grid: *In this design*, *My motifs* (× forgets one), *Kasnak
  library* (32 drawings from `engine.builtinMotifs`; names translated by id; an engine without the call gets text
  tiles with the same ids). Pointing / arrow keys preview live on the canvas, click / Enter applies (one step,
  a My-motif is copied into `Design.motifs` in the same step), Esc restores. Parameters: size, gap (run) or spacing
  along / between rows, row offset, angle (fill), flip / alternate (run), single / triple — all live.
- **Make motif from this line / Make fill pattern** (panel, *Make motif from selection* **Ctrl+Alt+M**):
  `engine.motifFromObject` → `set_motifs` (one step) + My motifs (`ui.decor`); a pattern is re-scaled into a 0..1
  tile. Design panel ▸ Decorative lists the design's motifs (unused ones can be removed).

### Patterns and direction of fills (FS-05 … FS-09) and blends (FS-18)
Fill panel ▸ *Patterns and direction* (open when something is set): **Radial** switch (centre = middle of the
shape; a crosshair knob on the canvas, drag = live preview, one step; "put the centre back"), **Fill pattern**
(pattern picker + None, size 1–1000 mm and angle, live), **Guide curves** / **Split lines** (counts, *Draw…* opens
the tool, *Clear*), **Stamps** (count, *Stamp a shape* opens the stamp tool, *Clear*). All values are stored in
shape coordinates (they move with the object). The selected fill's guides (blue), split lines (amber, dashed) and
stamps (violet, dotted) are drawn on the canvas.
- **Guide curves** (`guideCurves`, **Shift+F**) / **split lines** (`splitLines`, **Shift+X**): drag across the fill
  = freehand line (smoothed; Shift = straight), live preview while drawing, one step on release; the lines' points
  can be dragged (this is the lines' reshape), click a line + Delete removes it, Enter / Esc = done, chip with the
  count / Clear / Done. A third guide curve replaces the oldest (toast).
- **Stamp** (`stamp`, **Shift+T**): drag any shape onto a fill — the target fill is outlined and previews with the
  stamp live; dropping presses the shape's outline into the fill and removes the shape (Alt keeps it), one step.
  *Stamp the selection into the fill* does the same for a selected shape + fill without dragging.
- **Blend two colours** (fill / satin panel, **Shift+B**): a second object right after it, same shape, the other
  thread (the active thread, else the next palette slot, else a new lighter / darker thread) and complementary
  `density_profile`s (base fades 100 % → 25 %, top rises 25 % → 100 %, 4 stops; coverage ≈ 1.25 everywhere); no
  underlay on the top layer; one step; the new layer is selected to choose its colour (its undo selects
  the original object again — ui-fn (arrange/digitize), audit).

### Branching and redwork (SQ-09, SQ-10, D-61)
Arrange menu / multi-selection panel / context menu: *Branch selected* (**Ctrl+Alt+B**, ≥ 2 objects), *Redwork
route* (**Ctrl+Alt+W**, needs plain single running lines; other members are branched with it, toast), *Remove
branching* — one `set_branches` step each; an object is in one unit, short units are dropped. The film shows a
numbered, coloured badge per unit (route icon for redwork); the object panel says "Sewn with unit n" with *Select
the unit* and *Leave the unit*.

### Machine functions at the needle (SM-03, SM-04)
The simulator has a row *At the needle in "…"*: **Trim here**, **Stop here**, **Tie off here** (a `FunctionPin` at
the needle on the object being sewn, one step each; the needle stays) and **Split object here**
(`engine.splitObjectAt`, one step; text refused). Palette / shortcuts: **Ctrl+Alt+X / P / E / Q**. Pins are small
markers on the canvas (scissors, stop, tie-off); with Select a click chooses one (Delete removes it — not the
objects; choosing objects or a tool lets it go), dragging moves it (live, one step). The object panel lists its
pins; the film shows a pin badge. Pins move with their object (`withWorldTransform`).

### Appliqués (AP-06, AP-07)
*Batch appliqués* (multi-selection panel, palette **Ctrl+Alt+A**): `engine.batchApplique` (one step) — the engine
cuts hidden parts and sews all placements / tack-downs / covers together. The appliqué panel has **Fabric**:
8 swatches + any colour (live), a photo / print (`putAsset`, ≤ 8 MB) and a name; *No fabric* removes it. The **stitch
renderer** draws the fabric under the stitches (`renderer.setFabrics`, `decor/fabric.ts`): in the realistic view (and
the simulator's realistic thread) the canvas gets one piece per visible, non-guide appliqué with a fabric — rings from
the engine's `objectOutlines` (envelope and transform applied, fetched again when the shape / transform / envelope
changes), the colour, the decoded photo once loaded (`createImageBitmap`, else an `<img>`; the colour until then),
40 mm tiles and `fromCommand` = the appliqué's first stop (its first command without one) from the simulator's object
ranges, so the simulation lays the fabric down at the placement stop; flat view = `setFabrics(null)`. The sew-out video
passes the same pieces (`SewOutVideo.fabrics` → `r.setFabrics` right after `setPattern`). The PNG export, product
preview, thumbnails and PDF reports draw fabric in the engine.

### Free-standing lace (SP-02)
Design panel ▸ Decorative ▸ **Free-standing lace** (`settings.lace`, one step; palette **Ctrl+Alt+F**): new fills
become the lace lattice (the previous choice comes back when it is switched off), the lattice tile appears in the
open-fill patterns, and the engine's checks `lace_island` / `lace_one_direction` show in the warnings list with
Why? texts (EN / TR, HL-02; `WHY_CODES` and `prod.why.lace_*`), Turkish summaries (`warnings.codes.lace_*`; tests go
through the status-bar warnings panel in both languages), and for `lace_one_direction` the fixes *Add a crossing underlay*
(fills: edge run + tatami at 90°, satins: double zig-zag) and *Make it a lace lattice* at the reported point.

### Named styles (CU-07, D-61)
Object panel ▸ *Styles*: chips of the styles that fit the selection (favourites first, ★), a click applies the
style (one step; stitch type + parameters, underlay, lock stitches; the object keeps its stitch angle, satin width
and border mode, radial centre, guides, stamps and split lines; objects that cannot take the type are skipped with
a toast). *Save as style…* (inline name; **Ctrl+Alt+Y**) stores the object's settings in the user library;
*Manage styles…* (**Ctrl+Shift+Y**) lists all styles with search, star, apply, rename, delete (starter styles are
hidden and can be shown again), **In design** switch (`set_styles`: the style travels inside the `.kas`) and *Add to
my styles* for a design's own style. Starter styles: Small lettering satin, Towel fill, Light background fill, Bold
outline, Lace lattice. The library (styles, favourites, my motifs) is part of the library backup (LB-09, merged by
id on restore).

### Print / PDF
The Print / PDF dialog offers **Hooping order sheet** (`kind: 'hoopings'`) when the design has hoopings (also File ▸
*Print hooping order sheet…*); sections **Name list** (`roster`, worksheet; shown when the design has a roster) and
**Guide lines and outlines** (`guides`, every kind; shown when the design has guide objects). Older saved report
settings without the new kind or sections get the defaults for what they lack.

### Personalise names (LT-23)
File ▸ **Personalise names…** (palette keywords names / roster / team) appears only when the host has
`openPersonalise` (the web host): the document is saved to `.kas` bytes like the autosave (`engine.saveKas` in the
command queue) and handed to the host with the document name; the editor keeps its document.

### Store, settings, engine use
Own store `decorStore(c)` (prefs, drag, chosen pin, manager open). Host setting `ui.decor` (`{ styles, favourites,
hiddenStarters, myMotifs, newMotifRun, newMotifFill, lacePrevFill }`, sanitised). Engine calls are feature-detected:
without `builtinMotifs` the pickers show text tiles; without `motifFromObject` / `splitObjectAt` / `batchApplique`
the actions are hidden; reports need `report`.

### Mock engine (K5 fakes, `testing/mockDecor.ts`)
`builtinMotifs` (20 motifs + 12 patterns, simple original mock drawings), `motifFromObject` (outlines normalised),
`splitObjectAt` (lines at the projected point, areas cut across the rows, columns, points / stitches; "Split
object"), `batchApplique` (a branch unit), link syncing after every command and preview (`syncLinks`), pins in the
planned stream (trim / stop records), the lace check, motif runs / fills with a mock look. Switch `decor: false`.

### Measured (D-47)
jsdom, test run: `withLinkFollowers` for a 2,000-object move with 100 links 6 ms; the TS `syncLinks` (mock only)
42 ms. Handle drags call `controller.preview` (throttled, latest wins) and never wait for the engine. One visual
check (own dev server 5203, own headless Chrome profile, 1440 × 900, EN, light): mirror axis + copy badges, wreath
knobs, motif picker over the panel, radial knob, simulator row, pin marker.

### Known gaps (ui-decor)
- Built against the contract and the mock: the real motif drawings, radial / guided / textured / stamped fills,
  link syncing, pins, split and appliqué batching come from the engine (phase A) and are not exercised in this UI's
  tests. The desktop and web adapters bind the optional calls (e99e17b) and the assistant / MCP have tools for
  hoopings, the name list, links, styles, motifs and lettering effects (52f2090); the stitch renderer draws
  appliqué fabric on the canvas, in the simulator and in the sew-out video, and the engine in PNG exports, product
  previews, thumbnails and reports (61a3670, e32418b).
- Guide curves / split lines are edited by their own tool, not by Reshape (N).
- CU-06 (panel layout) and CV-17 (split view) are not part of this work.

## 21. Elements and monograms (K4) — ui-elements

Spec: `docs/tools-catalogue.md` rows LB-07, LB-08, AR-17, LT-20, LT-21; decisions D-47, D-54, D-57.
Artwork, frames and layouts: `@kasnak/elements` (`packages/elements`, docs/elements.md). Code:
`src/elements/**` — `state.ts` (own vanilla store `elementsStore(c)`), `prefs.ts` (sanitisers, host
settings), `insert.ts` (items, `insertCommands`, `insertItem`), `userElements.ts` (my elements, keys),
`frame.ts`, `monogram.ts` (form, letter measuring, commands), `actions.ts`, `functions.tsx` (the four
function-panel functions), `previews.ts`, `install.ts`, components `ElementsPanel.tsx` (library body),
`FramePanel.tsx`, `MonogramPanel.tsx`, `SavePanel.tsx` (bodies, shared layout `FnBody.tsx`),
`ThreadPicker.tsx`, `ToolButtons.tsx`, `ElementsLayer.tsx`, strings `i18n.ts` (`elements.*`, EN + TR).
Thin wiring marked "ui-elements (K4)" / "ui-elements (function panel)": `KasnakApp.tsx`
(`installElements`), `app/actions.ts` (`createElementsActions`),
`library/backup.ts` (three assets) + its asset-list test, `components/shell/ToolBar.tsx` (the two
lettering-group buttons of `elements/ToolButtons.tsx`), `canvas/CanvasOverlay.tsx` (`<ElementsLayer/>`,
the dashed preview box), `i18n/en.ts` + `tr.ts` (mount + palette keywords), a block at the end of
`styles/index.css`. Tests: `elements/elements.test.ts` (logic, controller, keys, frames, monograms,
prefs, backup), `elements/ElementsUi.test.tsx` (library, frame, designer, save in the real function
panel host, tool bar buttons, preview box, embedded fonts, the canvas taking clicks beside the open
panel).

**Function panel (owner rule 2026-10-26).** The element library and its three functions open in the
function panel (`functions/functionPanel.ts`, docs on its host): a drawer over the canvas attached to the
properties panel, never resizing or covering more than its own rectangle — the canvas beside it keeps
selecting, moving, zooming and taking drops. One function at a time (opening another replaces it; the
library closes when Add frame opens from a tile), ✕ / Esc (focus inside, not in a text field) close it,
the collapse button hides it behind its tab with its values and live preview kept. Ids:
`elements.library`, `elements.frame` (closes by itself when the design becomes empty),
`elements.monogram`, `elements.saveElement`. Bodies use `k-fn-section` blocks with their buttons in
`k-inline-actions`. The old dock in the right column and the floating panels are gone (no stored
setting depended on them).

### Element library (LB-07)
- **Open:** the **Elements** button in the tool bar's lettering group (tooltip with its shortcut,
  `aria-keyshortcuts`; pressed while shown), Arrange ▸ *Element library* (also palette, **Alt+Shift+B**) —
  each opens it in the function panel and closes it again; from behind its tab they bring it back.
- **Browse:** category chips All · Ornaments · Nature · Symbols · Frames · Monograms · My elements
  (remembered, `ui.elementsPanel`), search over English and Turkish names and tags (accents and
  dotted / dotless i folded), vector previews on the light fabric colour (drawn from the objects —
  instant on desktop and web, no engine call), the element's key as a badge.
- **Insert:** click = at the view centre; drag a tile onto the canvas beside the panel = at the drop
  point (dashed canvas outline while dragging); "⋯" ▸ *Insert at the centre*. One undo step "Insert <name>": the threads are
  merged into the palette (identical ones reused; element threads get Turkish names in Turkish), the
  objects are added with fresh ids and localised part names, grouped as one group named after the
  element (the saved groups of my elements are rebuilt inside it), and selected. **Use the active
  thread** inserts the whole element in the palette's active thread. Frame tiles with a selection
  open *Add frame* with that shape; monogram tiles open the designer.
- **My elements:** *Save selection as element…* (Arrange menu, palette, the library's button; function
  `elements.saveElement`, closes by itself when nothing is selected) asks for a name and search words
  (after saving the library opens on My elements); the selected objects are kept centred with only the threads they use and their
  groups (host setting `ui.elements`, ≤ 200 elements, ≤ 2 MB each; same name = replace). ⋯ ▸ Rename /
  Delete (with Undo in the toast; its keys come back too).

### Elements on keys (LB-08)
Ten registry actions `elements.key1 … key0` ("Insert element on key 1: Laurel branch"): **Alt+1 …
Alt+0** on the desktop, **Alt+Shift+1 …** on the web (where Alt+digits switch tabs); every key can be
changed in *Customise shortcuts* like any action. ⋯ ▸ *Put on a key* assigns an element; the library's
*Elements on keys* lists the slots with their current keys and clears them (`ui.elementKeys`). A key
inserts at the pointer (else the view centre); pressed again while the last inserted element is
still selected, the next lands right beside it — typing a row of motifs. An empty key explains how to
assign one (toast with *Open the library*); a monogram layout on a key opens the designer.

### Add frame (AR-17)
Arrange ▸ *Add frame…* (**Alt+Shift+F**, frame tiles, ⋯ ▸ *Around the selection…*): the function
`elements.frame` — "Around the selected objects" (else the whole design), the eight frames, gap (0–30 mm, user
units), stitch Satin · Triple run · Running, border width (satin), colour (palette, element colours or
any colour). Every change previews live through the engine (`controller.preview`); round and diagonal
frames hug the content's outlines (selection outlines from the store; for the whole design they are
read once), not just its box; a thin dashed box outlines the frame while it previews (canvas overlay,
`ElementsLayer`). *Add frame* = one undo step "Add frame", the parts grouped and selected, and the
function closes; Cancel / ✕ / Esc drop the preview. Width and stitch stay editable in the
object panel (the border is a `centre_line` satin path).

### Monogram designer (LT-20)
The function `elements.monogram`: the **Monogram designer** button in the tool bar's lettering group
(toggles it; brings it back from its tab), Arrange ▸ *Monogram…* (**Alt+Shift+M**), monogram tiles. Six layouts with pictures and a one-line hint; initials (upper case
in the UI language, at most the layout's count); font and the small letters' font, grouped: *In this
design* (embedded fonts the design's text uses), *My fonts* (embedded into the design when chosen),
*Kasnak fonts* and, on the desktop, *On this computer* (defaults per layout, e.g. Kasnak Serif for
classic, Kasnak Geometric / Block for the circle); letter height; ornament (by its role: around /
above / below / at the sides); frame with gap and stitch; colours (letters, main letter, ornament or
"own colours", frame). The monogram previews live at the view centre with the **real letter sizes**:
new letters are measured once in the lettering scratch document (`scratchOutlines`, one text object
per letter at 10 mm, the box of its outlines; embedded fonts are copied over), cached per font and
letter (estimates without scratch documents); a thin dashed box outlines it on the canvas overlay.
*Add monogram* = one undo step "Add monogram": text objects (still editable lettering, warped by
envelopes in the circle layout) + ornament + frame, in one group "Monogram ABC", selected. *Save as my
style* keeps every choice but the initials (`ui.monogramStyles`, chips at the top; × removes).

### Store, settings, backup
`elementsStore(c)`: `open` (mirrors the library function), `query`, `category`, `mono`, `mine`, `keys`,
`styles`, `panel` (mirrors the open frame / monogram / save function), `previewBox` (box of the frame /
monogram being previewed, drawn by `ElementsLayer`), `lastKey` (typing position; reset on tab change,
which also closes an open frame / monogram / save function). Host settings `ui.elements`, `ui.elementKeys`, `ui.monogramStyles` (all three in
the library backup, LB-09, merged by id / key; reloaded after a restore) and `ui.elementsPanel`.
Actions: `arrange.elements`, `arrange.addFrame`, `arrange.monogram`, `arrange.saveElement`,
`elements.key1 … key0` — all rebindable and pinnable; the four arrange actions appear in the Arrange
menu.

### Measured / checked
- Real engine (`kasnak info`): every built-in element sews without a warning; veined leaves (one
  column out and back) cut the laurel wreath's trims from 10 to 5 and the heart wreath's from 11 to 5
  (docs/elements.md §1).
- Visual checks (own Vite server on 5204, own headless Chrome profile, 1440 × 900, Turkish UI): the
  library in the function panel (two columns of tiles at the default width) beside the canvas; laurel
  wreath inserted, then a click on the empty canvas deselected it while the library stayed open; shield
  frame previewed around the whole design with its dashed box; circle monogram previewed with its
  double ring; Save as element with all 24 objects selected.
- jsdom: library, frame, designer and save end to end in the real function panel host (live preview,
  apply, cancel, ✕ / Esc), keys, backup round trip, canvas clicks while the panel is open.

### Known gaps (ui-elements)
- The preview outline is the box of the new parts, not their exact outlines.
- Letter sizes come from a scratch-document round trip (outlines of each letter); the engine's
  `glyphLayout` could replace it once it reports ink boxes without a document change.
- No MCP / AI tools for inserting elements, frames or monograms (AI-tools developer).
- Very large saved elements (stitch-only imports) are refused above 2 MB; a backup of many large
  elements can exceed the 64 MB backup limit.

## 22. Panel layout: function panel, selection bar, fold-away groups (owner report 2026-10-26)

Owner report: the linked-copies buttons "didn't work properly" — Mirror / Wreath made the copies but
showed no settings, the side panel jumped to the top, and a button row turned into tab-like
buttons. Causes: `createLinks` selected the source **and** its copies, so the panel switched from the
object view to the multi-selection view (a new scroll container, scrolled to the top) whose decor
section offered the make buttons again; on a source the three make buttons were replaced by a
`Segmented` kind control. The owner then chose a layout that moves decorating out of the panel.
Files: `functions/` (new), `decor/{LinkPanel,StylesPanel,functions}.tsx`, `lettering/EnvelopePanel.tsx`,
`canvas/TransformBar.tsx`, `components/panels/{PanelGroup,panelGroups}.tsx|ts`,
`components/shell/SequenceDetails.tsx`; edits elsewhere are marked `ui-fixes (owner report 2026-10-26)`.
Tests: `functions/Layout.test.tsx` (plus updated K2Panels, DecorUi, LetteringUi, Backdrop, …).

```
┌ TopBar ───────────────────────────────────────────────────────────────────────────────────────────────┐
├ ToolBar ┬ Canvas                                                          ┊ function panel ┬ Properties ┤
│         │   [Mirror|Wreath|Array|Motif|Envelope]  ← selection bar          ┊ (over the canvas,│ header:   │
│         │          ▢ selection                                            ┊  attached to the │ name · 👁 · │
│         │                                                                 ┊  panel, ~300 px) │ 🔒 · guide │
│         │  [Scale|Skew] [Snap] X Y W 🔗 H ⟳ ⇋ ⇵  ← canvas options bar      ┊                  │ · Style ▾ │
│         ├ Sewing order: header (folded: chip "↦ trim · ⇥ own start / end")                    │ · hide    │
│         │   row: After this object [Auto|Trim|Travel|Stop] · ● Entry · ● Exit · functions · unit│ groups ▸  │
│         │   colour blocks → object cards                                                      │           │
├ StatusBar ──────────────────────────────────────────────────────────────────────────────────────┴───────────┤
```

### Function panel (`functions/functionPanel.ts`, host `functions/FunctionPanelHost.tsx`)
The settings of **one** design function at a time, in a drawer that opens **over the canvas**,
attached to the left edge of the properties panel (`aside.k-right`, `position: absolute;
right: 100%`, full height of the work area, ~300 px, subtle shadow). The canvas never resizes or
moves; only the drawer's own rectangle takes pointer and wheel events (stopped there), so selecting,
moving, zooming and the canvas handles keep working beside it. App-level dialogs (settings, export,
print, open, welcome, recovery, shortcuts) stay modal.

```ts
openFunctionPanel(c, { id, title, render, icon?, onClose?, appliesTo? })
closeFunctionPanel(c, id?)                 // only when `id` is the open one, if given
isFunctionPanelOpen(c, id?) · setFunctionPanelCollapsed(c, v) · toggleFunctionPanel(c)
useFunctionPanel(selector) · functionPanelStore(c)   // { current, collapsed, width, openSeq }
```
- `title`: a string or `(t) => string` (follows the language); `render`: the body, rendered as its own
  component keyed by `id` (hooks allowed). Opening another id replaces the function (its `onClose`
  runs); opening the same id again keeps its state and shows it. `appliesTo(state)` is checked after
  selection / document / tab changes and closes the function when false.
- Header: icon, name, **collapse** (`ChevronsRight`, hides the drawer; the body stays mounted, so
  typed values survive) and **✕** (closes). Esc closes it when the focus is inside (a text field takes
  its own Esc first). Collapsed, a tab on the properties panel's edge (icon; name in the tooltip)
  brings it back.
- Width 260–520 px: drag the left edge or use ←/→ on it; stored in the host setting
  `ui.functionPanel` (`{ width }`). The collapsed state lives for the session.
- `--k-fn-inset` (set on `.kasnak-app` while the drawer is shown) moves the canvas overlays on the
  right (view switch, minimap, help card, canvas options bar) clear of it; the selection bar is
  clamped beside it. When the selection lies under the drawer a note offers **Move the view** (pans
  just enough; never automatic).
- Actions `view.toggleFunctionPanel` (Shift+Y) and `view.toggleProperties` (Shift+P): View group,
  palette, rebindable.
- **Quick zone** (PLAN.md D-83, `quickbar/QuickZone.tsx`): in front of the decoration buttons, after a
  divider, the selection bar shows the next likely actions:
  - **Stitch type chip:** icon and name, or "Mixed". It opens a non-modal menu of the types every
    selected object can take; one undo step.
  - **Thread swatch:** the tool bar's `ThreadPopover`.
  - **Edit points / Simplify / Duplicate:** registry commands, shown only when enabled.
  - **More…:** opens the command palette scoped "For the selection": commands enabled with this
    selection and disabled without one; the scope chip or Backspace clears it.

  The bar stays within `BAR_MAX` (640 px). Short of room, Edit points / Simplify / Duplicate move into
  More. Settings › Canvas › "Quick actions above the selection" (`ui.selbarQuick`, on) turns the zone
  off. Kasnak's own design: it lives in the existing bar above the selection rather than under it.
- Functions in it: linked copies (`decor.links`), motif from a line (`decor.motifFromLine`), the
  envelope's options (`lettering.envelope`), the style manager (`decor.styles`); the element library,
  add frame, monogram designer and save as element (`elements/**`, their developer); ui-fn
  (arrange/digitize): outline / offset, divide, simplify, fill holes, step and repeat
  (`arrange.outline` … `arrange.stepRepeat`, `arrange/ArrangePanels.tsx`: live preview on the
  canvas, Apply = one undo step, Cancel / ✕ / Esc — also on the canvas — drop the preview; closed
  when their objects disappear) and image → embroidery (`digitize.image`,
  `components/panels/AutoDigitizePanel.tsx`: the picture and its compact colour preview fit the
  drawer, Make embroidery sticks to its bottom edge; `openAutoDigitize(c, image?)` from the menus,
  palette, tool button, empty canvas, a dropped / pasted image and an EMB preview — an image passed
  in replaces the one on show).
- ui-fn (hooping/roster/font): the hooping mode's settings (`hooping.panel`, `hooping/functions.tsx`:
  follows the mode — see "Hooping mode"), the name list (`lettering.roster`) and make embroidery font
  (`lettering.fontWizard`, only with `convertFont`) — `lettering/functions.tsx`.

### Linked copies (`decor/LinkPanel.tsx`, `decor/functions.tsx`)
- Mirror / Wreath / Array (selection bar, Arrange menu, Shift+M / W / A) make the copies in one undo
  step; **only the sources stay selected** and the function opens with the new link's values (axis,
  count, radius, kaleidoscope, centre, rows, columns, spacing; live preview while dragging a value).
  The canvas handles show at once (one source selected).
- The three kind buttons are always the same `k-btn small` buttons in the same place: none pressed on
  an object without copies (a press makes them), the active kind pressed (`aria-pressed`) on a
  source (another press switches the kind, one undo step — `buildSetLinkKind`). No tabs.
- A copy shows "Linked copy of …" with Select the source / Unlink (buttons shown, disabled).
  Several objects: the kind buttons act on all of them, and every link is listed with **Select**
  (selects that source alone → its settings).
- The panel follows the selection; it opens by itself when the source of a link gets selected while
  no other function is open, and closes when nothing is selected.

### Selection bar (`functions/SelectionBar.tsx`)
A small toolbar above the selection's rotate knob (below the selection when there is no room above,
at the top edge as the last resort, never under the drawer): Mirror · Wreath · Array (active kind
pressed; a press on it shows the function), **Linked copy** on a copy, **Motif** (lines, when the engine
offers `motifFromObject`), **Envelope** (starts the envelope tool and shows its options), and for
several objects Branch, Redwork (with running lines), Remove branching (in a unit), Batch appliqués.
Only what applies is shown. Hidden with other tools, while dragging (`dragTransform`, link handles),
during a marquee or a point pick, in the simulator. It follows pan / zoom / edits by writing a CSS
`transform` from a store subscription (no React render or layout per frame; its size is measured once
per content change). In the simulator (ui-fn (arrange/digitize), audit) it shows above the needle
while paused, for the unlocked object being sewn: **Split here** (`splitAtNeedle`, when the engine
offers `splitObjectAt`; not on text) and **Pins** (menu: Trim / Stop / Tie off here, `pinAtNeedle`) —
the same commands as the simulator's "At the needle" row; hidden while it plays.

### Ways out, the Decorate menu, About (ui-fn (arrange/digitize), owner report 2026-10-27, D-65)
- **None** comes first in the kind buttons (selection bar and function panel): pressed on an object
  without copies; on a source it removes the copies and the link (`removeDecoration`, one undo step
  "Remove decoration", toast with Undo; the sources stay selected). A press on the active kind (None
  included) only shows the function. The linked-copies function has **Remove decoration** right under
  the kind buttons (also for several sources); action `arrange.removeDecoration`.
- Other ways out: motif run / fill → **Back to plain running stitch / fill / satin** at the top of the
  motif parameters; **Remove blend layer** replaces "Blend two colours" on either object of a blend
  (recognised by shape, order and the complementary profile; the base's fade goes, its own profile
  stays); **Remove envelope** at the top of the envelope function; **Remove branching** in the selection
  bar for one object of a unit too (the unit is taken apart).
- **Decorate** menu (`components/shell/DecorateMenu.tsx`) between Shape and View: linked copies (with
  Remove decoration, Unlink, Select linked) · motif from a line, envelope, blend, guide curves, split
  lines, stamp · branch, redwork, remove branching, batch appliqués · elements, add frame, monogram,
  save as element · styles, lace. These entries left the Arrange menu; palette and shortcuts unchanged.
  The tool bar's **Decorate** button (right after the select tools) opens the same list as a non-modal
  menu. An item that needs a selection, picked with nothing selected, toasts "Select an object first".
- **Help ▸ About Kasnak** (`components/dialogs/AboutDialog.tsx`, `app/buildInfo.ts`): version, build
  time (local), commit ("+" = built from uncommitted changes), licence, website, **Copy** (plain text
  for bug reports). The Settings footer shows "Kasnak 0.2.0 · commit" and a link to About. Without
  `HostApi.buildInfo` the UI package's version and "dev".
- The function panel ends at the top of the simulator / sewing-order strip (`--k-fn-bottom`, a
  percentage of the properties column measured by the host), so the strip, its header buttons and the
  simulator controls stay usable; its collapsed tab stays within the canvas height.
- Every engine warning code has an EN / TR text (`warnings.codes`, plus `warnings.detail` with the
  hooping names and counts read from the engine message, `app/labels.ts` `WARNING_ARGS`) and a Why?
  text; `app/warningCodes.test.ts` reads the codes from the engine sources and fails on a code
  without Turkish. The roster export refusals are translated too (`lettering/commands.ts`).

### Properties panel
- One scroll container for the design, object and multi-selection views (`PropertiesPanel`); the
  position of each view kind is remembered and restored on a switch, the same object keeps its
  position across commits (Chrome's scroll anchoring keeps the acting control in place).
- Header: icon, name, eye, lock, **guide** toggle (`PencilRuler`, "shown, never stitched"; OS-13),
  **Style** dropdown (styles that fit, favourites first — one click applies; Save as style…; Manage
  styles… — both open the style manager in the function panel), **hide** (`PanelRightClose`).
  Under it the object's actions (border, hole, duplicate, delete).
- Fold-away groups (`PanelGroup`: `<button aria-expanded>` with a chevron; a folded group does not
  render its body; open state per group id in `ui.panelGroups`, shared by the three views):
  object / multi — **Lettering** (text, first), **Thread & stitch** (thread, stitch type tiles, the
  main parameters, angle, angle lines, remove hidden stitching, patterns and direction, blend,
  appliqué fabric, motif parameters; open by default), **Underlay** (folded: shows the mode),
  **Pull & push** (fill / satin; other kinds: **Advanced**), **Effects** (fill / satin),
  **Tie-in & tie-off**. Design panel — General, Machine and hoop (with hooping and needles), Fabric
  (with jumps and trims, start / end point), Tracing image, New objects, Decorative, Threads, Thread
  usage, Units (General, Machine and hoop, Threads open by default). A `Section` inside a group with
  the group's title (or one listed in `flat`) renders without its own header (`SectionGroupContext`);
  other titles become small sub-headings.
- **Hide / show** (header button, Shift+P, View menu): the grid column shrinks to a 36 px strip with
  the show button (`k-props-collapsed`); the function panel stays attached to the strip. On a phone
  the same state folds the bottom sheet (selecting unfolds it there only).

### Canvas options bar: position and size (`canvas/TransformBar.tsx`)
With the select tool and a selection, after Scale / Skew and Snap: X, Y (centre), W, keep-proportions
lock, H, rotation, flip left–right / top–bottom, and the skew angle while the Skew handles are
chosen. Live preview (`previewTransform`), one undo step per commit. The bar wraps to a second line
when narrow. The Transform section of the panel is gone.

### Sewing-order strip (`components/shell/SequenceDetails.tsx`)
In the strip's header line while something is selected (ui-fn (arrange/digitize), audit: it was a
34 px row of its own; the strip is 128 px again and the header shows its hint when nothing is
selected, so the canvas never changes height on selection): **After this object** (Auto · Trim · Travel · Stop, multi-selection aware), entry /
exit (Automatic ↔ Pinned, one object), pinned machine functions with Remove / Remove all, the branch
or redwork unit with Select the unit / Leave the unit. Folded, the header shows a chip of what is set
for the selection ("↦ trim · ⇥ own start / end · ✂ 2 functions · ⑂ unit 1"); a click opens the strip.

### Still modal or floating design functions (candidates for the function panel)
(ui-fn (hooping/roster/font): the font wizard, the name list and the hooping mode panel moved in.)
- Needle map — `production/NeedleMapDialog.tsx`; thread charts — `production/ChartsDialog.tsx`;
  shopping list — `production/ShoppingListDialog.tsx` (modal).
- Final look / product preview — `components/preview/FinalLook.tsx` (covers the window).
- True size calibration — `canvas/K1Widgets.tsx` (TrueSizePanel, floating).
- Non-modal popovers anchored to their control (fine as they are): font picker
  (`lettering/FontPicker.tsx`), motif / fill pattern picker (`decor/MotifPicker.tsx`), symbol picker,
  thread / colourway / Why? popovers.

App-level dialogs stay modal: settings, AI providers / consent, export (machine file, PNG, vector),
print / PDF, export history, open / import (EMB, SVG, image drop, library import options, batch
conversion), templates, welcome, recovery, unsaved changes, shortcuts, command palette.
