# QA report: Kasnak Web app (shared UI on the WASM engine)

Owner: QA (app side). Date: 2026-10-17. Build under test: working tree at `8c4af41` plus uncommitted
changes, `@kasnak/web` dev server (`pnpm --filter @kasnak/web dev:vite --port 5190 --strictPort`),
prebuilt `packages/engine-wasm/pkg` (engine 0.1.0). Browser: the in-app Chromium pane, own tab.

## 1. Method

- Real pointer and keyboard input for the journeys (drawing, handles, menus, shortcuts, dialogs).
  `window.__kasnak` (dev engine handle) was used only to **read** state (`design()`, `state()`,
  `stats()`, `validate()`), to time engine calls, and for `debugCrash()`.
- Native dialogs cannot be driven, so in-page test stubs replaced them:
  - `window.showSaveFilePicker` captured the bytes (Save, Save As, Export, PNG). Nothing was downloaded.
  - `HTMLInputElement.prototype.click` for `type=file` injected a `File` fetched from
    `tests/samples/machine/` (File ▸ Open, Ctrl+O). Drag and drop used a synthetic `DragEvent`.
  - `window.open` was captured for the "Get the desktop app" button.
- Viewports: 1920×1080, 1366×768, 1180, 1120, 1080, 1024×700, 921, 900, 820, 800, 768×1024, 760,
  700, 640, 600, 580, 560, 520, 470, 375×812, in English and Turkish. Overlaps were measured with
  `getBoundingClientRect` (top bar and status bar), and text clipping with `scrollWidth > clientWidth`.
- Light, dark and system themes; EN and TR. Console checked after every session.
- Environment caveat: the browser pane was hidden, so CSS animations and `requestAnimationFrame`
  are throttled. Radix menus and dialogs sometimes stayed mounted with `data-state="closed"` after
  closing, and simulator playback only advanced while a screenshot was being taken. I could not
  reproduce either in a visible window, so neither is reported as a bug. Later sessions injected
  `*{animation:none}` to avoid the problem.
- I did not open or read `docs/wilcom/` (clean-room rule).

## 2. Results by area

| Area | Result |
|---|---|
| First launch | Language toggle switches live; machine cards work; "I don't know" is present; Next leads to 3 templates + blank. Detects `tr` from the browser. |
| Templates | "Name on an arc" (Turkish placeholder text "Adınız" on an arc + star), "Heart with border", "Star badge" all load. Templates are offered only for an empty design, and the dialog says so. |
| Journey: draw → fill → angle → satin border → DST | Works. The rectangle becomes a fill; dragging the angle knob changes 45°→74° ("Fill angle"). Duplicate → Satin → **Border along the outline** (`centre_line: true`) → red thread → DST (12,269 B, header `LA:Untitled ST: 3918`). See B12 for the friction. |
| Journey: text on an arc → PES | Works. The Text tool focuses the field; "Çiçek Bahçesi" renders Ç/ç; Arc baseline (radius / up-down), height 12 mm; PES `#PES0001`, 3,505 B. |
| Journey: open DST → recolor → JEF | Works. The sample flower opens as 4 stitch objects; recolor; Janome chart + "Match all"; JEF exported with 4 colours. PES/JEF/EXP/VP3 samples also open (370 stitches each). Dropping a file onto the canvas imports it, and the import is one undo step. See B4 and B7. |
| Tools | Select, Edit nodes (move/add/C toggle/Delete, each labelled), Hand, Rectangle, Ellipse, Polygon, Star, Line (Enter → run), Pen (corner + smooth, close → fill), Freehand, Satin line (open, and a closed loop → `centre_line`), Text, Measure (91.81 mm · 0°). Select is re-activated after each shape. |
| Properties | Fill, satin (border/fill modes, width ≤12 mm), running (single/triple), text section, imported-stitches panel, Advanced disclosures, locks (toggle + style/length/count), transform X/Y/W/H/rotation. The underlay offers only Auto/None: the custom-layer editor is gated by `advancedStitches`, so it cannot be reached on the web. |
| Sewing order | Dragging a card reorders it ("Change order"). Auto-sequence cut colour changes from 3 to 1. |
| Simulator | The top-bar Sew-out button opens it playing; Ctrl+Shift+R opens it paused; plays (needle marker, stitch counter, speeds), closes. |
| Undo/redo | The labels in the button and tooltip match the engine ("Undo Change thread", "Redo Resize"). |
| Shortcuts / palette / menus | Ctrl+N/O/S/E/Shift+E/K/A/C/V/D, Del, ?, Ctrl+, , = / - / 0 / 1, arrows (0.5 mm), Ctrl+' grid, Ctrl+Shift+J jumps (persisted) all work. The palette search works. The context menu works. |
| Warnings | The popover lists checks (satin too wide, density) with a canvas icon. The **hoop-size check is missing** (B2). |
| Palette | Chart select, "Match all" (CIEDE2000), "used by N objects". |
| Files | `.kas` save → reopen round-trips text/arc/machine. The unsaved-changes guard (Cancel / Don't save / Save) works. PNG export gives 1600×1600 (1.77 MB). |
| Autosave / recovery | IndexedDB record written within 60 s. A reload offers "Restore your work?"; Restore brings it back with the "Save it to keep it" toast; Discard empties the document. |
| Web limits | Duplicating to 44,206 stitches is refused with a clear toast. Going from 32 to 64 objects is refused ("up to 50 objects"). The status bar shows `n / 30,000` and `n / 50`. |
| Desktop link | Opens `https://kasnak.org/` (`_blank`, `noopener,noreferrer`). It is hidden at ≤760 px, where Help ▸ "Kasnak website" remains. |
| Settings | EN/TR and system/light/dark switch live and persist (`kasnak:setting:*`). |
| Focus | Tab order is logical (menus → top bar → tools → canvas → sequence) with visible 2 px outlines. |
| Console | No errors or warnings in any session, apart from the expected panic logs after `debugCrash()`. |
| Performance | 3 fills / 24,690 stitches: `pattern()` 1 ms, `validate()` 22 ms, `saveKas()` 59 ms. There were no main-thread long tasks (>50 ms) while dragging the angle knob or moving all objects. |

## 3. Bugs (reproduced)

Most severe first.

**B1 — major — ui — A quick edit after New is marked as saved, so the work can be lost.**
- **Repro:**
  1. Press Ctrl+N (choose "Don't save" if asked).
  2. Within about 1 s, press T and click the canvas.
- **Expected:** the title is "• Untitled — Kasnak" and Undo reads "Add Text 1".
- **Actual:** the title is clean and Undo reads "Design settings". Pressing Ctrl+N again throws the text away with no prompt, and it is never autosaved.
- **Cause:** `controller.newDocument()` awaits `applyDefaultMachine()` and then sets `savedRevision = doc.revision` unconditionally (controller.ts ~697–717).
- **Related:** every New also leaves an undoable "Design settings" step.

**B2 — major — engine — No "design larger than hoop" check (PLAN §6.14).**
- **Repro:** use the 100×100 hoop, select an ellipse and set W = 150 mm. Or move an object fully outside the hoop (X = 70).
- **Expected:** a hoop warning.
- **Actual:** `validate()` returns `[]`. The status bar says "Size 195.9 × 139.7 mm … No problems", and Export says "All checks passed. Ready to sew."

**B3 — major — ui — The top bar overlaps itself.**
- **Repro (Turkish):** at any width from 761 to 1180 px, "Masaüstü uygulamasını edinin (ücretsiz)" covers Yerleşim/Görünüm/Yardım, the document name, and undo/redo. At 1024 the screenshot shows the menu text garbled under the link.
  - At 1366×768 (Turkish, VP3 machine) the document name shrinks to 0–12 px.
  - At ≤620 px the machine/fabric pickers cover the menus and Export covers undo/redo. 470 px and 375 px are confirmed.
- **Repro (English):** the same happens at 921–~1125 px and at ≤~590 px.
- **Status bar:** at 761–~800 px (Turkish, with warnings) the warnings button overlaps "Zoom out" by 25 px.
- **Cause:** the breakpoints at 1180/920/760 only hide the desktop link at ≤760, and the left group does not shrink.

**B4 — minor — ui — Opened files are named "Untitled".**
- **Repro:** File ▸ Open `kasnak-sample.dst` (or `cicek.kas`).
- **Expected:** title, document name and default Save/Export names come from the file.
- **Actual:** they show "Untitled" (Untitled.jef, Untitled.kas), because `meta.name` "Untitled" wins over `file.name`.
- **Related:** opened machine files get the engine-default VP3 machine instead of the user's default (PES).

**B5 — minor — ui — The default machine is lost on a recovery start and then overwritten.**
- **Repro:**
  1. Set the default machine to Janome via the welcome dialog.
  2. Make an edit and wait 60 s, then reload and click "At" (Discard).
  3. The document is VP3, not JEF.
  4. Open "Bir şablonla başla". The VP3 card is preselected (it follows the design, not the saved setting), and clicking Next saves VP3 as the default.

**B6 — minor — ui/web — An engine crash restart is not shown to the user.**
- **Repro:** run `__kasnak.debugCrash()`.
- **What happens:** the engine reloads the last autosave (revision 8→2, history lost). There is no toast, and Undo still says "Geri al: Kaydır" until the next command. Edits since the last autosave are rolled back silently.
- **Cause:** `apps/web/src/main.tsx` `onRestart` only calls `console.error`.

**B7 — minor — ui — Scaling stitch-only objects beyond ±10 % does not warn (PLAN §9.3).**
- **Repro:** open `kasnak-sample.dst`, select #1 and change W from 10.8 to 20 mm (+85 %).
- **Actual:** no toast or check ("No problems"), and the stitches are visibly stretched.

**B8 — minor — ui (a11y) — Segmented controls are announced by their hint.**
- The `aria-label` is set to the hint text, so a screen reader announces "Rows of stitches that cover large areas (tatami)." instead of "Fill".
- The same applies to Satin/Running and Border/Fill-the-shape.

**B9 — minor — ui — Black thread is almost invisible in dark mode.**
- The dark-theme hoop fabric is rgb(59,63,71), and the default thread is Black #1B1B1B (contrast about 1.6:1).
- New shapes are nearly invisible.

**B10 — polish — ui (i18n)**
- In Turkish, the default design name and title stay "Untitled", and the default thread names stay English.
- Undo labels keep the language that was active when the command ran: "Undo Başlangıç şablonu" still shows after switching to English.
- The export summary has no plural form ("1 colors", en.ts:506).

**B11 — polish — engine (thread data) — Swapped colours in the Janome JEF chart.**
- "73 Ocean Blue #ffe505" and "76 Yellow Ocher #386cae" have their names and colours swapped. This affects "Match all".

**B12 — polish — ui — Friction in journey 3 and the welcome dialog.**
- There is no "add satin border" command. Duplicate offsets the copy by +3/+3 mm, keeps the same name ("Rectangle 1"), and you have to retype X/Y.
- The undo label reads "Change Satin on this shape".
- "Start from a template" reopens step 1 (language/machine) instead of the templates.

**B13 — polish — ui — i18next prints its Locize promo message to the console on every load.**
- Setting `showSupportNotice: false` would stop it.

## 4. Not tested / limits

AI, auto-digitize and realistic view are desktop-only. The custom underlay editor is not reachable on
the web. SVG import was out of scope. Native file pickers were stubbed, so OS dialog behaviour was not
checked. The `beforeunload` prompt was not checked because the navigate tool bypasses it. PWA/offline
mode needs a production build. Live preview during a slider drag was not checked; only commits were.
Simulator playback timing could not be checked in the hidden pane.
