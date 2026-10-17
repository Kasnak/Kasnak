# UX review 1: Kasnak (web edition + shared UI)

Owner: UX team (D-38). Date: 2026-10-17. Reviewer: UX reviewer (agent). Findings go to the ui team; this
document changes no code.

## 1. Method

- **Personas.** (a) A first-time home hobbyist with a Brother or Pfaff machine who wants a name patch.
  (b) An experienced digitizer who knows satin columns, angles, underlay and sewing order.
- **Approach.** I went through every journey in PLAN §9.2 plus the T1 features (tabs, tracing image,
  satin column, product preview, EMB, MCP settings). For each step I wrote down what I expected, what
  happened, and how many actions it took. I then checked the UI against Nielsen's ten heuristics and
  PLAN §9.3, and checked WCAG 2.2 AA for contrast, keyboard use and names.
- **Input.** I used real pointer and keyboard events (Chrome DevTools Protocol `Input.*` and the in-app
  browser) for drawing, handles, sliders, menus, shortcuts and dialogs.
  - `window.__kasnak` was used only to **read** state (`design()`, `validate()`, `hitTest()`).
  - Native pickers were stubbed in the page. `showSaveFilePicker` captured the bytes and nothing was
    written to disk. `<input type=file>` was fed files from `tests/samples/` or a synthetic `.emb`.
- **Viewports.**
  - 1920×1080, 1440×900, 1366×768 and 1024×700.
  - 390×844 as a phone: mobile emulation with touch.
  - English and Turkish; dark (system) and light themes.
- **Measurements.**
  - Contrast was computed from the CSS tokens in `packages/ui/src/styles/index.css` (WCAG formula).
  - Focus order was logged by pressing Tab 45 times.
  - The accessibility tree was read with the in-app browser's `read_page`.
  - Frame times were measured with a `requestAnimationFrame` probe while a slider was dragged.
  - Latencies were measured with a `MutationObserver` on the status bar.
- **Desktop-only features** were judged from the code and from the UI dev harness on the mock engine
  (`packages/ui` Vite dev server, `?demo`):
  - image to embroidery, the AI panel, click-to-digitize a region, and the realistic view.

## 2. Environment

| | |
|---|---|
| Build | `main` at `6225ba2` (`packages/ui` unchanged since `44f44c8`, "tool wave T1, tabs, tracing backdrop, product preview"). WASM rebuilt with `build-wasm.mjs --if-stale` (up to date). |
| Web edition | `pnpm --filter @kasnak/web exec vite --port 5195 --strictPort` |
| Mock harness | `pnpm --filter @kasnak/ui exec vite dev --port 5196` (desktop feature set on the mock engine) |
| Browsers | Chrome 155 headless (full-resolution screenshots, scripted input) and the in-app Chromium pane (own tab, accessibility tree, console) |
| Not tested | Real desktop build (Tauri), OS file dialogs, real MCP clients, GPU-accelerated rendering. Headless Chrome uses SwiftShader, so render-heavy timings (mock-up PNG) are pessimistic. |

## 3. What I tested

| Area | Done |
|---|---|
| First 5 minutes | First launch (EN/TR), welcome steps, templates, empty state, outside-click on the welcome, Help ▸ Welcome & templates, name patch made and exported as VP3 from scratch |
| Journey 2: text | Template "Name on an arc", typing a Turkish name (ş, ı), letter height, arc direction, export |
| Journey 3: draw | Rectangle → fill → angle handle drag → Add satin border → Ctrl+E → DST |
| Journey 4: convert | Open DST (File ▸ Open) → Janome chart → Match all → export |
| Tabs | 6 tabs, copy in one and paste in another (thread merge), switching latency, close with unsaved changes, autosave of two tabs, recovery prompt, reload during recovery |
| Tracing image | Add (File menu), opacity slider (live), lock state, trace a smile with the satin column tool (live rails preview) |
| Product preview | T-shirt, front, fabric colours, placements, fit status, export mock-up PNG |
| EMB | Synthetic `.emb` through Ctrl+O → explanation dialog |
| MCP | Settings ▸ AI apps (MCP) on the web (WebMCP unavailable) |
| Stitch angle | Fill (dial, slider, quick angles, canvas handle), satin border (Automatic/Fixed), text (Automatic/Fixed), multi-selection |
| Heuristics | Undo labels, guards, command palette, shortcuts dialog, context menu, simulator, warnings, toasts, web limits |
| Visual / responsive | 5 viewport sizes, EN/TR, light/dark, contrast of all text tokens |
| Accessibility | Tab order and focus visibility, accessible names (tree), keyboard-only creation |
| Performance | Template duplicated to 12 objects / 24.5k stitches; duplicate latency; refusal at 30k; slider drag frame times; tab switch latency |

## 4. Scored summary (1 = poor, 5 = excellent)

| Area | Score | One-line verdict |
|---|---|---|
| First 5 minutes | **4** | A beginner can make and export a name patch in about 1–2 minutes (8 actions) using the "Name on an arc" template. The friction is selecting the text, the zoom level and the default names. |
| Journeys (§9.2 + T1) | **4** | Everything works end to end, and tabs, cross-tab paste, tracing and product preview are solid. "Add satin border" is buried, and hoop validation contradicts the canvas. |
| Heuristics | **3** | Live preview and undo are excellent. State visibility and consistency need work: which hoop applies, tab names, shortcuts that conflict with the browser, and terminology. |
| Visual design | **3.5** | Modern, calm and consistent. But the object panel's action row overflows, the floating hint bar covers handles, hint text is 11 px with low contrast, and lettering looks jagged in the flat view. |
| Accessibility | **2.5** | Focus rings are visible everywhere, icon buttons are labelled, and warnings use icons. But objects can't be created with the keyboard, contrast fails AA in several places, and repeated controls have identical names. |
| Responsive | **3** | The top bar compacts by measuring itself (B3 is fixed, including Turkish). The canvas doesn't refit on resize, and the phone layout leaves the canvas about 260 px tall. |
| Performance feel | **4.5** | Duplicating 12k stitches takes 160–315 ms to show. Tab switches take 60–70 ms. No frame went over 50 ms while dragging a slider at 24k stitches. The mock-up PNG export is slow and gives no feedback. |
| EN / TR copy | **3.5** | The English copy is friendly and clear (with mixed colour/color spelling). Turkish is mostly natural but has some wrong or confusing terms ("Kopya görseli", "Geçiş içeriği", G/Y next to Y). |

## 5. Top 10 changes with the biggest UX impact

1. **Validate against the hoop that is shown (F1).**
   - New documents store `settings.hoop = null`. The UI then shows the machine's first hoop (100 × 100), but
     the engine only warns when the design is larger than *every* hoop (260 × 200).
   - Result: a 101.3 mm name in the "100 × 100" hoop shows "No problems", and Export says "All checks
     passed. Ready to sew."
   - Fix: store the displayed hoop in new documents and after a machine change, or validate against it.
     Tint the stitches outside the hoop red on the canvas.
2. **Fix and promote the object actions (F2).**
   - `.k-panel-actions` doesn't wrap. At every width (1920 too) "Duplicate" is cut and "Delete" is
     hidden behind a horizontal scrollbar on the properties panel.
   - "Add satin border", a journey-3 step, sits at the very bottom of a ~1,270 px panel.
   - Fix: add `flex-wrap: wrap`, and move the actions into a compact icon+label row directly under the
     object header (sticky).
3. **Make text easy to select and edit (F3).**
   - Hit-testing uses only the stitched strokes (5 px). Clicking between letters, or inside an "o",
     misses the text, so the first click a beginner makes on "Your Name" usually selects nothing.
   - Fix: hit-test text by its bounding box. Double-click on text should focus the Text field with
     everything selected.
4. **Fit the view to what the user needs (F4).**
   - Opening a template zooms to 400 % and the hoop disappears.
   - Resizing the window keeps the zoom, so the design is cut off at 1366 px and below.
   - Zoom to fit ignores the hoop.
   - Fix: "Fit" shows the hoop plus the design with an 8 % margin. Refit on viewport changes until the
     user zooms manually.
5. **Stop the tool options/hint bar covering the work (F5).**
   - At 1366 × 768 and below, the floating bar sits over the selection's rotate handle and top edge.
   - Its hint is cut off ("drag to m…").
   - On a phone it covers a third of the canvas.
   - Fix: move hints to the status bar (or a slim strip above the canvas), and keep options such as
     Resize/Skew and Sides as a compact chip that never overlaps the selection box.
6. **Let people create objects with the keyboard (F6).**
   - Shapes and text can only be placed with a click on the canvas, so keyboard and screen-reader users
     can't make anything.
   - The empty state's "Add text" also takes a second click.
   - Fix: Enter on the focused canvas with a shape or text tool places a default object at the view
     centre. "Add text" (empty state, palette) places it immediately and focuses the Text field.
7. **Raise contrast and the minimum text size (F7).**

   | Text | Now | Proposed |
   |---|---|---|
   | Light-theme primary buttons (white on `#0d9488`) | 3.74:1 | `--accent: #0f766e` (5.5:1) |
   | Hints, 11 px `--text-3`, light theme | 3.06:1 | `#6b7385` (4.8:1) |
   | Hints, 11 px `--text-3`, dark theme | 4.12:1 | `#8a93a3` (5.7:1) |
   | Light `--warning` | 4.45:1 | `#b45309` (5.0:1) |

   Hints also go up to 12 px.
8. **Give every document a distinguishable name (F8).**
   - Every new tab is "Untitled design". Six identical tabs, the "Save changes?" dialog and the recovery
     list can't be told apart.
   - Export defaults to "Untitled design.vp3", even for a "Your Name" template.
   - Fix: number untitled documents (Untitled 2, 3…) and name them from the template ("Name patch").
     Default the export file name to the text of a lettering-only design. Rename with a double-click on
     the tab, and drop the duplicated name button from the top bar.
9. **Don't advertise shortcuts the browser takes (F9).**
   - On the web, Ctrl+W (closes Kasnak), Ctrl+T, Ctrl+Tab and Ctrl+1…9 still appear in the tab
     tooltip, the File menu and the shortcuts dialog.
   - Fix: on the web show Alt-based alternatives (Alt+W / Alt+T / Alt+1…9 / Alt+←→), or hide them.
     Keep Ctrl on the desktop.
10. **Fix the Turkish terminology (F10).**

    | Now | Problem | Use instead |
    |---|---|---|
    | "Kopya görseli" (tracing image) | Reads as "copy/cheat image" | "Referans görsel" (or "Altlık görsel"), used the same way everywhere |
    | `travel_inset` "Geçiş içeriği" | Means "its content" | "Geçiş iç payı" |
    | Position/size "X Y / G Y" | Y appears for both position and height | "Gen." / "Yük." |
    | MCP "Anahtar" | Clashes with "API anahtarı" | "Erişim belirteci" |
    | `menu.arrange` "Yerleşim", also used for product placement | Same word for two things | "Düzenle/Hizala" for the menu |
    | `common.cancel` and `ai.discard` both "Vazgeç" | Same word for two different actions | Separate the two |

## 6. All findings

Severity: critical / major / minor / polish. "Steps" assume the web edition at 1920 × 1080 unless noted.

| # | Sev. | Area | Steps | What's wrong | Recommended change |
|---|---|---|---|---|---|
| F1 | critical | Validation / state | Welcome → "Name on an arc" → type "Ayşe Yılmaz" → Export | Design 101.3 × 43 mm in the hoop shown as 100 × 100: no warning, "Ready to sew". Cause: `settings.hoop` is `null` (also after every machine change: `DesignPanel.tsx:75`, `TopBar.tsx:414`, `controller.ts:1454`), the panel shows `machine.hoops[0]` (`DesignPanel.tsx:83`), and `validate.rs` then checks "any hoop". | Always store a concrete hoop, or validate against the one shown. Highlight the out-of-hoop part on the canvas. |
| F2 | major | Visual / journeys | Draw a rectangle → scroll the properties panel to the end | The action row overflows: horizontal scrollbar, "Delete" hidden (EN and TR, every width). "Add satin border" is the last thing in the panel. | Wrap, and move the actions under the object header (sticky). |
| F3 | major | Direct manipulation | Template → click the middle of the "N" diagonal or between letters | Nothing is selected (stroke-only hit test). | Bounding-box hit test for text. Double-click to edit text. |
| F4 | major | View | Template → (400 %, hoop off screen); resize 1920 → 1366 → 1024 | The hoop is invisible after a template; the view never refits; Fit ignores the hoop. | Fit to hoop ∪ design with a margin; refit on resize until the user zooms. |
| F5 | major | Visual / canvas | 1366 × 768, select text | The tool options bar covers the rotate handle and top handles; the hint text is cut off. | Hints to the status bar; a compact options chip outside the selection. |
| F6 | major | Accessibility | Keyboard only: Tab to the canvas, press R or T, Enter | No way to create a shape or text. | Enter places a default object at the view centre; "Add text" adds directly. |
| F7 | major | Accessibility / visual | Any panel hint; light theme Export button | Contrast below AA (see top 10 #7); 11 px hints. | Adjust tokens; 12 px minimum. |
| F8 | major | State visibility | New tab ×3, close one dirty tab; reload with 2 autosaves | All are "Untitled design" in tabs, dialogs, recovery list and export names. | Numbered untitled names; template-based names; rename a tab with a double-click. |
| F9 | minor | Consistency (web) | Hover the tab ×; File menu; press ? | Browser-reserved Ctrl+W/T/Tab/1…9 are advertised on the web. | Alt alternatives on the web, or hide them. |
| F10 | minor | i18n TR | Turkish UI, tracing image section, fill Advanced, Position and size | See top 10 #10. | Terminology pass with one glossary. |
| F11 | major | Feedback | Product preview → Export mock-up PNG | 3–10 s (SwiftShader) and a 7 MB file at 4000 px, with no busy state; the button stays enabled, so double clicks start duplicate exports. | Spinner and "Creating picture…" on the button, disable it while busy; offer a size choice (1600 / 4000 px). |
| F12 | minor | Onboarding | First launch → click outside the welcome dialog | It closes, `firstRunDone` is saved and VP3 becomes the default machine without a choice. | Disable outside-click; add an explicit "Skip". |
| F13 | minor | Onboarding | Welcome | Pfaff VP3 is preselected; "I don't know" silently picks `machines[0]` (VP3). | No preselection; "I don't know" → the most common home format (PES) plus a line "you can export any format later". |
| F14 | polish | Onboarding | Help ▸ Welcome & templates | Opens step 1 (language/machine) instead of the templates. | Open at the templates (as the empty state does). |
| F15 | minor | Discoverability (web) | Empty state on the web | Only text, shape and open. Tracing and image to embroidery (desktop) are invisible, so web users never learn they exist. | Add a "Trace an image" card; show "Image to embroidery: free desktop app" as a teaser. |
| F16 | minor | Visual | Template at 400 % in the flat view | Satin lettering looks like jagged "caterpillars" (wide zig-zag teeth), which hurts first impressions on the web, where there's no realistic view. | Draw thread width scaled to zoom with soft caps, or a light realistic shading on the web. Check pull compensation on small letters with the stitch team. |
| F17 | minor | Visual | Open `kasnak-sample.dst` | All objects are selected after opening; the teal selection overlay muddies the colours. | Open with nothing selected. |
| F18 | polish | Visual | Select text, satin border or a satin column | The angle handle's "Automatic" label sits over the stitches and letters. | Show the label only on hover or drag; place it outside the bounding box. |
| F19 | polish | Efficiency | Drag the fill angle handle to vertical | Lands on 89°. | Snap to 0/45/90/135 within ±3° (Shift keeps 15° steps). |
| F20 | polish | Copy EN | Satin panel; stitch type control | Satin is labelled "Density (row spacing)"; "Running" vs "Running stitch". | "Density (stitch spacing)" for satin; "Running stitch". |
| F21 | polish | Copy EN | Throughout | Spelling mixes colour/color and centre/center. | Pick one variant (en-US or en-GB) and lint for it. |
| F22 | minor | EMB | Ctrl+O → `Company logo.emb` | The title "…can't be opened" frames a supported preview-only type as an error. D-34 also says to mention the vendor's free viewer, and the web gets no next step. | Title "Company logo.emb: preview only"; mention the free viewer; on the web offer "Use the preview as a tracing image". |
| F23 | polish | MCP (web) | Settings | The privacy text about tokens and "apps on this computer" shows on the web, where there is no token. | Web-specific privacy line. |
| F24 | minor | Status | Star patch ×4 | The status bar's "Colors 12" counts colour stops while the palette has 3 threads; the Design panel uses "Colors" for the same idea. | "12 colour stops · 3 threads" (tooltip explains). |
| F25 | polish | Simulator | Ctrl+Shift+R | Starts at stitch 0 with an empty hoop, which looks as if the design vanished. | Show unsewn stitches as a faint ghost. |
| F26 | minor | Recovery | Leave with unsaved work, reopen | "Kasnak didn't close properly" after a normal close; all-or-nothing restore; identical names. | Neutral wording ("Unsaved work from your last session"), one checkbox per design, names plus time. |
| F27 | minor | Responsive | 390 × 844 | Canvas about 260 px tall; empty-state cards clipped; sequence plus properties take about 70 % of the height. | Phone layout: properties as a collapsible bottom sheet, sequence collapsed by default, refit on rotate. |
| F28 | polish | Visual | Position and size | The keep-proportions link sits on the Rotation row, not between W and H. | Put the link between W and H. |
| F29 | minor | Accessibility | Accessibility tree | Every thread row says "Thread name" / "Remove thread" with no thread named (×10 by default); ruler numbers are exposed to screen readers; 16 tool buttons are 16 Tab stops. | "Thread name, Navy" / "Remove thread Navy"; `aria-hidden` on the rulers; roving tabindex in the toolbar. |
| F30 | minor | Visual (dark) | Dark theme | The black "thread for new objects" swatch is invisible on the toolbar (1.02:1); the selection teal on the fabric is 1.95:1. | Ring around dark swatches; a darker selection colour on light fabric. |
| F31 | minor | Desktop: image to embroidery (code/mock) | Toolbar → Image to embroidery | No preview of the result before "Make embroidery". "Colors 0 = automatic" is slider magic. The machine and fabric selects change the design immediately, even on Cancel. | Live colour-reduction preview; an "Automatic" switch next to the colour count; apply machine/fabric only on Make. |
| F32 | minor | Desktop: digitize region (code) | Region tool | A click commits immediately, with no preview of the area the tolerance will take. | Hover-highlight the flood area; click to confirm. |
| F33 | polish | Desktop: realistic view | View menu | The flat/realistic switch lives only in the menu and a shortcut. | A small segmented view switch in the canvas corner (PLAN §9.1). |
| F34 | polish | Tracing image | Add image → toast "Unlock it to move or resize it" | Unlocking needs a small header icon. | An "Unlock" action in the toast and a labelled lock switch in the section. |
| F35 | polish | Command palette | Ctrl+K, type "lettering", "name" or "hoop" | No synonyms; no "Add text" command. | Keywords per action; "Add text", "Add shape at centre". |
| F36 | polish | Layout | Top bar | The document name duplicates the active tab. | Remove it from the top bar (rename from the tab). |
| F37 | polish | Layout | Text panel, satin on a closed shape | "Straight / Arc / Circle" and "Border / Fill the shape" wrap onto two rows. | A full-width segmented control or a select. |
| F38 | polish | Canvas | Any hoop | The hoop has large rounded corners, but the sewing field (validation) is the full rectangle. | Draw the field rectangle inside the hoop frame. |
| F39 | polish | Copy | Duplicate past 30k stitches | The toast starts "That change didn't work:" and then carries the long engine sentence. | Lead with the limit and the desktop link; drop the prefix for limit refusals. |

## 7. What already works well (keep it)

- **Onboarding:**
  - The welcome asks two questions: language (switches live) and machine, with plain names and "I don't know".
  - The three templates have pictorial previews, and "Name on an arc" is exactly what a beginner wants.
- **Live feedback:**
  - Typing in the Text field previews instantly.
  - Sliders, the angle dial and the canvas angle handle preview live and commit as one undo step.
  - No dropped frames at 24k stitches.
- **Stitch angle:** one consistent control for fill, satin and text: dial, number, slider, quick angles,
  canvas handle and Automatic/Fixed with clear hints. Multi-selection explains that the angle applies to all.
- **Add satin border** is one click, picks a contrasting thread and keeps the order right.
- **Export dialog:**
  - The machine's format is recommended first.
  - The file-name field shows the extension.
  - Stitch, colour and time summary, plus a checks banner.
  - Ctrl+E works.
- **Tabs:**
  - Instant switching.
  - Cross-tab paste merges threads (the "Tangerine" thread arrived as #11) and places the objects centred.
  - The unsaved-changes guard names the design.
  - Per-tab autosave, a "Restore all" recovery that survives reloads, and the last tab never closes.
- **Tracing image:**
  - Fitted to the hoop, 50 % opacity, locked by default.
  - Opacity previews live; Fit / Replace / Remove are there.
  - The satin column tool's two-colour rails preview makes tracing pleasant.
- **Product preview:**
  - Original, attractive garment artwork with 18 fabric colours.
  - Real-size placements with their maximum sizes, and a green or red fit status with the % that would fit.
  - Drag or arrow keys to fine-tune.
- **EMB:** an honest, clear explanation that never touches the open document.
- **Settings ▸ AI apps (MCP):** off by default, explains what it does, and is disabled with a reason on
  browsers without WebMCP.
- **Shell:**
  - The top bar compacts by measuring itself (QA B3 is fixed, also in Turkish at 1024 px).
  - The status bar shows the web limits as "n / 30,000".
  - The limit toasts point to the free desktop app.
- **Accessibility basics:**
  - Visible 2 px focus rings on every control and a logical Tab order.
  - aria-labels on all icon buttons and grouped tools.
  - Warnings with icons, never colour only.
  - Toasts are `aria-live`.
- **Copy:** friendly, concrete English ("Tear-away stabiliser.", "Fits: the design is 38 × 12.1 mm…"), and
  Turkish that is natural in most places.
- **Console** is clean in every session; the i18next promo (QA B13) is gone.
