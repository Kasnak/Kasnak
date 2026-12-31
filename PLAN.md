# Kasnak: Master Plan

> **Kasnak** (Turkish: *embroidery hoop*) is a free, open-source, modern embroidery design tool with AI assistance.
> It is built so anyone can create machine-embroidery designs without the paywalls common in this field.

| | |
|---|---|
| Document status | Living document. **Update it whenever a decision changes or we hit an issue.** |
| Plan version | 0.17 |
| Last updated | 2026-12-12 |
| Project folder | `D:\KasnakDev` |

---

## 0. How to use this document

- This file is the single source of truth for **what** we build, **how**, and **in what order**.
- Every decision has an ID (`D-xx`) in [§2 Decision log](#2-decision-log). Changing a decision means editing its row (keep the old value in the *History* column) and adding a line to [§19 Change log](#19-change-log).
- Problems found during development go to [§17 Open questions](#17-open-questions) or [§16 Risks](#16-risks-and-mitigations), and the affected sections are updated.
- Default parameter values in this plan are **starting values**, not truths. They get tuned with real sew-outs in Phase 9.
- When a section grows too big, it moves to `docs/` (for example `docs/formats/kas.md`) and this plan links to it.

---

## 1. Vision and principles

### 1.1 Vision
A free embroidery design tool that is:
- **Easy to use:** a beginner can go from an idea, image or text to a file their machine sews well, in minutes.
- **Modern:** fast, clean UI, live preview, undo everything, autosave, cross-platform.
- **AI-assisted:** turn images into embroidery, ask for changes in plain language, get suggestions and warnings. Works with cloud AI (the user's API key) or local AI (Ollama, LM Studio and similar).
- **Easy stitch creation:** good stitches out of the box through sensible defaults, fabric profiles and automatic underlay and compensation.
- **Open:** AGPL-3.0 (D-02), open file format, no accounts, no telemetry by default.

### 1.2 Target users
1. **Primary: home hobbyists** with single-needle home machines (Pfaff, Brother, Baby Lock, Janome, Husqvarna Viking, Bernina, Singer).
2. **Secondary: small shops** with multi-needle commercial machines (Tajima-compatible), reached mainly through the DST format.

### 1.3 Principles
1. **Clean room, written from scratch.** We study other tools *as users* and we may read Ink/Stitch and open format libraries to understand concepts, but **no code or data is copied** from any other project or product. See [§15.4](#154-clean-room-rules).
2. **Object-based design.** A design stores shapes plus stitch settings. Stitches are always *generated*, never the source of truth. Exporting to a machine file flattens objects into stitches.
3. **Offline-first and private.** Everything works without internet. AI and network features are opt-in.
4. **Fast feedback.** Every edit regenerates the affected stitches in well under a second and is shown immediately.
5. **Undo everything,** including actions taken by the AI assistant.
6. **Sensible defaults over many knobs.** Advanced settings exist but are tucked away.
7. **Testable engine.** The stitch engine is a pure Rust library usable from a CLI, the desktop app and the web.

### 1.4 Non-goals for 1.0
- Industrial Schiffli, sequins and bling/rhinestones, chenille, cutwork and borer tools, bead
  devices and cording / coiling attachments (all need special machine hardware, D-42).
- Combined print + embroidery production (D-42).
- Multi-head production management and live machine monitoring. (Sending designs to Brother /
  Baby Lock machines is open to contributors, D-75.)
- Real-time collaboration on one design. (Optional accounts with sync and share links are
  planned, D-74.)

---

## 2. Decision log

| ID | Topic | Decision | Notes / History |
|---|---|---|---|
| D-01 | Name | **Kasnak** | crates.io, npm and the GitHub org name were free on 2026-10-17. `kasnak.com` is taken; `.org/.app/.dev/.io` appeared free. |
| D-02 | License | **AGPL-3.0-or-later** | Keeps every fork open, including versions run as a service on a server (the Kasnak accounts and cloud, D-74, are server software), so nobody can turn Kasnak into a paywalled or closed product. | GPL-3.0-or-later from 2026-10-17 (Q-01) to 2026-12-12; owner, 2026-12-12: "We are changing the licencing, its open source fully now. We will continue with AGL" (AGPL). The owner holds the copyright of all of Kasnak's own code; dependencies stay AGPL-compatible (deny.toml); fonts and third-party assets keep their own licences. |
| D-03 | Engine language | **Rust** | Speed, safety, parallelism, compiles to WebAssembly. |
| D-04 | Desktop shell | **Tauri 2** | Real installable desktop app (Windows, macOS, Linux) with a web-technology UI. |
| D-05 | Frontend | **TypeScript + React + Vite** | Confirmed 2026-10-17 (Q-02, D-24). |
| D-06 | Web version | **"Kasnak Web" lite editor**, 100% in the browser (WASM), no server, no accounts | Deliberately limited feature set ([§10](#10-kasnak-web-lite-edition)). |
| D-07 | Native design file | **`.kas`**: zip container with JSON + assets | `.ksn` rejected because it is too close to Pfaff's `.ksm`. `.kas` was used only by a long-dead karaoke tool. |
| D-08 | AI providers | Cloud with the user's API key **and** local (Ollama, LM Studio, any OpenAI-compatible URL) | Keys stored in the OS keychain ([§11](#11-ai-subsystem)). |
| D-09 | Platforms | Windows, macOS, Linux (desktop); modern browsers (web lite) | |
| D-10 | UI language | English first, Turkish second; i18n built in from day one | |
| D-11 | Internal units | Millimetres as `f64`, Y axis pointing **down** (screen convention) | Formats convert at the boundary (e.g., DST uses 0.1 mm and Y up). |
| D-12 | Code origin | **Clean room / from scratch.** Ink/Stitch is studied for concepts only. | See [§15.4](#154-clean-room-rules). |
| D-13 | Audience priority | Home hobbyists first, small shops second | |
| D-14 | Development test machine | **Pfaff Creative 1.5** (VP3 format) | Maintainer's machine. Sew-out tuning is planned for the end (Phase 9). |
| D-15 | Team model | PM + 11 parallel developer teams (formats, stitch, engine, io, text, image, ai, renderer, ui, desktop, web), path ownership per `docs/TEAM.md`, per-team cargo target dirs | 2026-10-17, PM. Wave 2 = QA + integration fixes. |
| D-16 | UI styling | **Plain CSS with custom properties** (light/dark tokens) + Radix primitives + lucide icons | Was "Radix + Tailwind" (§5.8 candidates). Changed: one shared UI package consumed by two apps needs zero build config. |
| D-17 | Default lettering font | Original built-in single-line font **"kasnak-sans"** (`FontRef::Builtin`), satin along centre lines; system TTF/OTF on desktop | Works on every platform incl. web, no font licensing issues. Replaces "starter .kasfont set" for now. |
| D-18 | Thread charts shipped | Original generic charts (`kasnak-basic`, `kasnak-extended`) + format palettes needed for interoperability (Brother PEC, Janome JEF) | Brand charts (Madeira, Isacord…) only from public color cards / community data later (clean room). |
| D-19 | Thread change encoding | Planner always emits `ColorChange` for a thread change; `Stop` is only a pause without thread change (applique); writers map both per format + machine profile | Clarifies §6.10 wording. |
| D-20 | Design origin | `(0,0)` = hoop centre | Machine formats store designs centred on the origin. |
| D-21 | Satin on open paths | Open path + satin = "satin line" (centre line, `SatinParams::width`) | Used by the satin-line tool, SVG strokes and stroke fonts. |
| D-22 | AI edit flow | Assistant runs tools on a scratch copy and returns **one proposed batch command** → preview → apply = one undo step | Implements §11.2 "preview diff, one undo step". |
| D-23 | Web lite limits | 30,000 stitches / 50 objects; no AI, auto-digitize, system fonts, realistic render, advanced stitches | Closes Q-08. |
| D-24 | Frontend versions | React 19, Vite 7, TypeScript 5.9, Vitest 3, Tauri 2.12 | Newer majors (TS 7, Vite 8, Tauri 3 alpha) exist; chosen for stability. |
| D-25 | Engine error policy | One object that fails to generate never fails the whole design; it is skipped and reported by validation | Robustness for imported/odd shapes. |
| D-26 | Satin spacing semantics | `SatinParams::spacing` = distance between **consecutive** stitches along the centre line (zig to zag), so same-side needle points are 2 × spacing apart; same meaning as fill row spacing | 2026-10-17, asked by the stitch team. Tuned in Phase 9 sew-outs; switching to peak-to-peak is a one-line change. |
| D-27 | Desktop bundle identifier | `org.kasnak.desktop` | Was `org.kasnak.app`; Tauri warns that a `.app` suffix conflicts with macOS bundles. Changed before any release. |
| D-28 | Stitch angle for every area stitch | Fill: `FillParams::angle_deg` (existing). Satin: `SatinParams::angle_deg` (`None` = automatic, stitches turn with the shape; `Some(a)` = fixed, all stitches parallel) for closed shapes, satin lines, border loops and columns. Lettering: `TextSpec::angle_deg` in each glyph's frame. One on-canvas angle handle for all. Contour has no angle (follows the outline). | 2026-10-17, owner request "angle control for all fill operations, even satin". |
| D-29 | Reverse-engineering material (`docs/wilcom/`) | Reviewed **only** by one isolated clean-room analyst who passes on high-level functional observations; developers never see it; no code/data/layouts/values cross over; the PM turns anything useful into original requirements. The folder stays git-ignored; on the owner's instruction it was moved out of the repo to `D:\wilcom-re-notes`. | 2026-10-17, owner asked whether anything in it is useful. Keeps D-12 intact. |
| D-30 | Proprietary design formats | Kasnak does **not** read or write proprietary native design formats of commercial digitizing suites (e.g. EMB and its template/asset/roster companions). Users export DST/EXP/PES from their own software. | 2026-10-17. Their content is undocumented; no clean-room path. |
| D-31 | Design files remember how they were made | `.kas` manifest gets a metadata section (title, machine, hoop, fabric, size, counts, threads) and a `defaults_version`, so later tuning of defaults (Phase 9) never silently changes how existing designs sew, and file browsers can read designs without regenerating them. | 2026-10-17, before `.kas` v1 is frozen. |
| D-32 | MCP for external AI apps | **Desktop:** opt-in local MCP server (Streamable HTTP on 127.0.0.1, bearer token, Origin check) on the live document, every tool call one undo step, UI refreshes live; plus a `kasnak-mcp` program (stdio): headless with file tools, or `--app` to bridge into the running app. **Web:** the same tools registered via WebMCP (`navigator.modelContext`) when the browser offers it. One shared tool set (`kasnak-tools`) for MCP, WebMCP and the in-app assistant. Off by default (privacy, §11.4). | 2026-10-17, owner request "MCP for AI's ease of use; both options need it". |
| D-33 | Stitch density convention (supersedes D-26) | `FillParams::spacing` and `SatinParams::spacing` are measured the industry way: between rows / needle points going in the **same direction** (every other row for fills, same rail for satin). Defaults stay 0.40 mm, so adjacent rows and consecutive satin stitches are 0.20 mm apart. Tatami stitch length default 4.0 mm. Density warning threshold raised for layered designs. | 2026-10-17. Evidence: the owner's reference design from a professional digitizer measures 0.20–0.22 mm between adjacent fill rows, about 2× Kasnak's output, and satin about 2× denser; QA flagged sparse satin too. |
| D-34 | EMB files (supersedes D-30 for EMB) | Kasnak opens EMB **read-only as preview + metadata**: title/author from the standard OLE property set and the embedded preview picture (standard OLE2 container, zlib, JPEG — learned only by inspecting the owner's own file, not from any reverse-engineering notes). The design data inside EMB is encrypted by its vendor; Kasnak does **not** decrypt it. The app explains how to get the stitches (export DST/VP3/PES from the original software or the vendor's free viewer) and offers "digitize from preview". | 2026-10-17, owner asked to open EMB. |
| D-35 | OS thumbnails for `.kas` | Every `.kas` stores `thumbnail.jpg` (512×512, realistic render on a light fabric background, stored uncompressed) next to the transparent `preview.png`. Kasnak installs a thumbnail provider so Windows Explorer and macOS Finder/Quick Look show it (Windows: shell extension DLL registered by the installer; macOS: Quick Look thumbnail extension in the app bundle; Linux: freedesktop thumbnailer). | 2026-10-17, owner request "a JPEG baked into .kas files so Windows and macOS can preview them". |
| D-36 | Tracing backdrop | A design may have one backdrop image (`Design::backdrop`: asset name, centre, size, rotation, opacity, visible, locked); placement changes are undoable (`Command::SetBackdrop`); image bytes are content-addressed `.kas` assets kept by the engine. Desktop adds click-to-digitize of a backdrop region. Web edition supports backdrops too. | 2026-10-17, owner request "add an image to the background so it can be traced". |
| D-37 | Product preview (mock-ups) | Preview the design on garments and items (T-shirt, polo, hoodie, dress, cap, tote bag, towel, baby bodysuit, jacket back, apron, cushion…): original Kasnak vector artwork in a new `@kasnak/garments` package, recolourable, with real-size placements (left chest, centre front, back, sleeve, cap front) and the realistic stitch render on top; also "use my own photo" as a mock-up. | 2026-10-17, owner request. Artwork is our own, never copied from other products. |
| D-38 | UX team | A dedicated UX reviewer tests the whole app (journeys, heuristics, accessibility, responsiveness, EN/TR) after each UI wave; findings go back to the ui team. | 2026-10-17, owner request. |
| D-39 | Tabs: several designs open at once | Each tab is an independent document (own engine, undo history, file, dirty state, view, selection). `EngineApi.createDocument/activate/closeDocument`; per-document autosave and recovery; MCP acts on the active tab; files opened while Kasnak runs (second launch, file association) open as new tabs in the running app. Copy/paste between tabs (and between Kasnak windows via the system clipboard) carries objects plus their threads, merged into the target palette, one undo step. | 2026-10-17, owner request. |
| D-40 | Hidden travel and order within colour blocks | Same-colour hops are sewn as hidden travel runs when a path exists under areas sewn later (any colour) or over areas already sewn in the current colour block (0.5 mm inset, bounded detour); otherwise jump + trim. Inside a colour block the planner may reorder non-overlapping objects to shorten travel (never on caps; overlaps keep their order). | 2026-10-18. Anime test 207 → 111 trims, 53 → 42 min; goat 49 → 20 trims. |
| D-41 | Sewing simulation | The simulator plays the planned stitch stream like the machine: machine-timed playback using the engine's time model (total = `stats.estimated_seconds`), speed multipliers, needle marker with sub-stitch motion, jump threads visible until trimmed, colour-change / stop / trim events with thread names, navigation by stitch / object / colour, thread-coloured scrubber, optional needle sound, MP4 and GIF export of the sew-out (frame by frame, so slow phones lose nothing; WebM until 0.9.1). | 2026-10-18, owner request "sewing simulation". |
| D-42 | Full tool catalogue | Kasnak aims to offer almost every tool of a professional digitizing suite, modernised (live preview on canvas, smart defaults with an Advanced disclosure, command palette + shortcut + MCP tool for every action, one undo step per action, touch/pen-friendly). The inventory, status and plan live in `docs/tools-catalogue.md` (293 entries, waves K1–K6), which replaces `docs/tools-parity.md`. Beads, cording/coiling and print + embroidery join the §1.4 non-goals (they need special hardware or another trade). | 2026-10-18, owner request "add almost every one … just modernize them". Source: the vendor's public user documentation, read as a user (D-12). |
| D-43 | Groups | Groups are a design-level list (`Design::groups`) of named groups holding object ids, nested through `parent`; an object is in at most one group. Groups never change sewing order (the object list stays the only order); hiding/locking a group is applied to its members. `SetGroups` replaces the list; the engine prunes stale members after every change (`Design::prune_groups`). Guides are a design-level list too (`SetGuides`). | 2026-10-18, wave K1. Keeps the planner, formats and undo model untouched. |
| D-44 | User hoops and fabrics | User-defined hoops and fabric profiles are kept by the app (outside designs). When one is chosen, a **copy** is stored in the design (`settings.custom_hoop` / `custom_fabric`) and referenced by id, so a design opens with the same hoop and fabric on any computer. Hoops gain a shape (rectangle or oval). | 2026-10-18, waves K1/K2 (HO-03, EF-18). |
| D-45 | New stitch parameters keep old designs stable | Wave K2 adds run styles (back, stem, blanket, alternating, hand-made) and passes, satin auto-spacing / per-side pull / push compensation / corner styles / layers / along / keep-long, fill random offset, rough edges and gradient density, appliqué cover choice and cut line, three new area stitch kinds (stipple, cross, open fill incl. knockdown), angle lines, overlap removal and a connector override per object, and design start/end points and travel length. Rule: a field missing in an older file loads with the **old** behaviour; `Default` gives the recommended value for new objects (new satins: automatic spacing and push compensation). `DEFAULTS_VERSION` becomes 2. Random effects are seeded from the object id so output is reproducible. | 2026-10-18, extends D-31. |
| D-46 | Geometry and image calls on EngineApi | Shaping commands (weld, subtract, intersect, divide, knife, offset, simplify, break apart) use pure `EngineApi.geometry` calls and apply results as ordinary commands (one undo step). The image dialog gets crop, brightness/contrast/sharpen, thread-chart matching and a live colour-reduction preview (`previewColors`); click-to-digitize gets a mode (fill, satin, centre-line run, outline run). The density map uses `densityGrid`. All optional methods, desktop and web. | 2026-10-18, waves K1/K2. |
| D-47 | Quality bar: equal or better than the reference suite | No tool ships unless it is at least as good as the owner's professional digitizing suite on sew-out quality, production efficiency (trims, jumps, stitches, time), responsiveness and workflow — measured as in §13.2b against stitch metrics of reference designs the owner made with that suite (files stay private; only derived numbers are recorded). | 2026-10-18, owner request "make sure all of them are working equal or better than Embroidery Studio's performance". |
| D-48 | Defaults v2 tuned to a professional reference | Generation defaults follow the stitch metrics measured from the owner's reference designs (`docs/quality/reference-metrics.md`): satin auto-spacing curve (wide columns denser, narrow more open: 0.45 → 0.31 mm same rail), split satin always in `ceil(len / 7)` pieces with staggered split points (37–48 %), short stitches only on tight inner curves at 78 % depth, satin zig-zag underlay 1.2–1.3 mm per stitch, fill underlay = edge run (2.0 mm, 0.5 mm in) + rows 1.5 mm / 5.5 mm, no automatic tatami underlay under light fills, fill travel 2.5 mm, runs 2.0 mm, locks = run-back tie-in (2 × 1.0 mm) and a 0.5 mm tie-off (`LockStyle::RunBack`, separate tie-off settings), auto-digitize fill-to-border overlap 0.9 mm. Generator changes apply to designs with `defaults_version` ≥ 2 (all new designs); older designs keep the v1 behaviour until the user chooses "Update to current defaults" (D-31). The fill-underlay angle stays +90° and the trim before a colour change stays until a sew-out on the owner's machine says otherwise (§13.3). | 2026-10-18, from the D-47 measurement. |
| D-49 | Colorways | The palette is the main colorway; `Design::colorways` holds alternatives that override palette slots sparsely (missing = same thread), each with an optional fabric colour; the design also stores its main fabric colour. Objects keep palette indices, so geometry and stitches never change per colorway. Render, export and reports take a colorway index; commands that remove or reorder palette slots update the colorways in the same batch. | 2026-10-18, wave K3 (CO-08). |
| D-50 | Printable reports in Rust | Worksheets, approval sheets and true-size placement prints are PDFs built by a new `kasnak-report` crate (pure Rust, permissive PDF writer, an embedded OFL font so Turkish text prints correctly), the same on desktop and web. The approval sheet uses the product mock-up rendered by the UI (D-37). Placement prints are exactly 1:1 with a centre cross, tiled over several pages when needed. | 2026-10-18, wave K3 (OU-04…OU-07). |
| D-51 | Thread charts stay user-supplied | Reaffirms D-18: no brand charts are bundled. Users import their own charts (CSV or `.kasthreads`) and keep a "my stash" chart; any two charts can be compared in a conversion table. The engine receives the user's charts per session (`setUserCharts`) so every call that takes a chart id finds them. | 2026-10-18, wave K3 (CO-04…CO-06). |
| D-52 | Design library is a desktop feature | Watched folders with thumbnails and metadata (D-31, machine files), search and filters such as "fits my hoop", batch conversion, contact sheets, CSV lists, user templates and a backup of the user's own assets (hoops, fabrics, charts, shortcuts, templates) run in the desktop host (`HostApi.library`). Kasnak Web keeps its file-based workflow. | 2026-10-18, wave K3 (LB-01…LB-11). |
| D-53 | "Update to current defaults" upgrades untouched values | Updating an older design (D-31) sets `defaults_version` to the current version AND moves values the user never changed to the new defaults: satins still at the old fixed 0.40 mm density get automatic spacing and push compensation, and lock stitches still at the old 0.7 mm × 3 get the new tie-in / tie-off. Edited values are kept. One batch, one undo step (`Design::defaults_upgrade_commands`). | 2026-10-19, from the D-47 benchmark: the version-only update reproduced only part of the v2 quality. |
| D-54 | Lettering stays editable | Per-letter moves / rotations / sizes / colours, borders, shadows, alternating colours, vertical text and letter order are properties of the text object (`TextSpec`), so the text stays editable; "convert to objects" is an explicit command. Envelopes (arch, bridge, pennant, perspective, free) are two cubic B�zier curves on any object (`Object::envelope`), applied before the transform. Guide objects (`Object::guide`) are shown and printed but never stitched. | 2026-10-19, wave K4. |
| D-55 | More embroidery fonts from open fonts | Kasnak ships about 20 built-in embroidery fonts converted from SIL OFL (or equally free) fonts and tuned for sewing, each with its licence file; the original stroke fonts stay. Users can convert their own TrueType / OpenType fonts into `.kasfont` embroidery fonts (embedded in the design as an asset when used); the licence of a user font is the user's responsibility. | 2026-10-19, wave K4 (LT-02, LT-04). |
| D-56 | Personalisation by placeholders and a roster | A text object can be a placeholder (a roster column); the design holds the roster (rows of values). Export makes one machine file per row or one combined file with a stop between rows; worksheets list the names. Kasnak Web offers a simple "personalise this template" mode. | 2026-10-19, wave K4 (LT-22, LT-23). |
| D-57 | Element library of original artwork | Reusable elements (ornaments, frames, monogram parts, motifs) are small `.kas` designs. The built-in set is original Kasnak artwork made by the visual team, never copied clip-art; users save their own elements from any selection and can put elements on keys. Monograms are templates built from these elements and lettering. | 2026-10-19, wave K4 (LT-20, LT-21, LB-07, LB-08, AR-17). |
| D-58 | Multi-hooping in the engine | A design larger than the hoop keeps a list of hoopings (hoop copy, position, rotation). The engine splits objects between hoopings with an overlap, preferring colour edges and gaps, adds registration marks and basting, and writes one machine file per hooping in sewing order. Basting is also available for single-hoop designs. | 2026-10-19, wave K5 (HO-07…HO-11). |
| D-59 | Linked copies | Symmetry, wreaths / kaleidoscopes and arrays are links between a source object and copy objects. Copies are ordinary objects with their own sewing order; the engine rewrites them from the source after every change, so edits mirror instantly; unlinking keeps them as independent objects. | 2026-10-19, wave K5 (AR-18…AR-20). |
| D-60 | Motifs, patterned fills and lace | Motif runs and motif fills, radial, guided (curved), patterned (textured) and stamped fills, split lines, a lattice for free-standing lace and an appliqué-fabric preview are stitch parameters with "no effect" defaults. The built-in motif and pattern library is original Kasnak work; users make motifs from any run object, embedded in the design. | 2026-10-19, wave K5 (OS-09, OS-11, FS-05…FS-11, FS-18, SP-02, AP-07). |
| D-61 | Branching, function pins and styles | Objects can be grouped into routed units (branching; redwork = a route that ends where it started) while staying editable; trims, stops and tie-offs can be pinned to points of an object's stitching and survive regeneration; named stitch styles live in the user's library and can be shared inside a design. | 2026-10-19, wave K5 (SQ-09, SQ-10, SM-03, SM-04, CU-07). |
| D-62 | Defaults version 3 | New designs use generation defaults version 3: TrueType / OpenType lettering sews as satin columns split along each letter's skeleton (LT-24) instead of fills. Designs made earlier keep their lettering until "Update to current defaults" (D-53). Wave K4/K5 phase A (lettering, fonts, envelopes, guides, team names, multi-hooping, links, branching, pins, motifs and patterned fills) is complete in the engine and the UI; connecting it to the desktop and web adapters and the AI tools, the decorative UI (phase B) and a benchmark are deferred at the owner's request. | 2026-10-19. |
| D-63 | Web download budget | The < 3 MB budget counts the gzipped WASM. Kasnak Web keeps it with room for later waves: the built-in fonts are separate, cached files the worker loads while the WASM compiles (native builds keep them compiled in), and the WASM is size-optimised with wasm-opt `-Os` (speed within 5 %). After K4/K5: WASM 2.53 MB, fonts 0.22 MB, first load with JS 3.40 MB. | 2026-10-25, after the K4/K5 adapters reached 2.95 MB. |
| D-64 | Defaults version 4: lettering to the reference | The K4/K5 benchmark (`docs/quality/reference-metrics.md` §13) found lettering below the D-47 bar. New designs use defaults version 4: running-stitch lettering retraces each letter and crosses to the next along the baseline (cut only over 10 mm), and outline fonts sew each letter as one piece. A new lettering stitch, *Outline* (`GlyphStitch::Outline`), sews hollow letters as both stroke edges, twice in the same holes, for every font. Glyph and font-info caches keep lettering edits under 50 ms; script joints were fixed in the converter. Older designs sew as before until "Update to current defaults" (D-53). | 2026-10-25, benchmark of waves K4 / K5. |
| D-65 | Versions and the owner-approved layout | Every build handed to anyone gets a new product version (minor = new features, patch = fixes), the same number in the installer name, Windows' Settings ▸ Apps, Help ▸ About and Settings; About also shows the build date and git commit ("+" = uncommitted changes). `CHANGELOG.md` lists each version. 0.2.0 brings the owner-approved workspace layout: stitch settings in fold-away groups in the right panel; settings of design functions in a function panel that opens over the canvas, attached to the right panel, never moving the design area and never blocking clicks outside it (collapsible, reopenable); decorating from a bar above the selection and a Decorate menu; position and size under the canvas; trims, stops, entry / exit and pins in the sewing-order strip. The Windows installer installs per machine in Program Files. | 2026-10-26/27, owner feedback on 0.1.0. |
| D-66 | Wave Z: lessons from Zigzag | A new open-source competitor, Zigzag (Apache-2.0, Rust/egui, Mac/Windows/Linux/iPad), is ahead on reach and on some editing conveniences; Kasnak is ahead on professional digitizing (multi-hooping, monograms, envelopes, linked copies, lace, blends, colourways, PDF reports, mock-ups). Owner rule: learn from its features, **never use its code** (developers do not read its source; only behaviour specs written by the PM). Its released CLI is used as a black box for benchmarks only. Wave Z, ordered by a head-to-head benchmark (docs/quality/reference-metrics.md §14, published "as found" before any tuning) and an advisor review: issues with one-click fixes, stepping through issues with the faulty stitches lit, hidden issues kept in the design, per-machine check limits (`MachineProfile.check_limits`, travels in `.kasmachine`; no new file format), `kasnak check`; stitch measurement (`kasnak measure`, `kasnak census` for lettering quality); Connect slider (`travel_threshold`) with live trim counts; Simplify design; test swatches; satin lean, even / straight zig-zag and S-stitch / open zig-zag tops (all default to the old behaviour, no `DEFAULTS_VERSION` change); smart guides and pen point tools; about 18 built-in fonts gated on the census; MCP strict arguments, terse answers, atomic batch, review / measure / cuts tools. The UI's one-click fixes stay in TypeScript. Not done: Wi-Fi / Bluetooth machine protocols and Brother USB detection (no documentation without reverse engineering, no test machine, the owner's machine is a Pfaff), cloud accounts and sharing, Embrilliance BX and Coloreel CSE (D-30), tartan and multicolour satin (deferred; done in D-78), Illustrator-style brushes and distort effects (deferred). Owner decisions: a code-signing certificate and an update notice (they matter more to real users than new stitch types); the web edition is Kasnak's answer on Mac, Linux and iPad. The web edition's WASM grows to 2.66 MB gzip (measure, simplify, swatches): the D-63 budget rises from 2.5 to 2.75 MB. | 2026-12-12, owner: "learn from them and create our own version". |
| D-67 | Generation defaults v5: no thread left lying, travel out of sight, imported lettering | Driven by the head-to-head benchmark (reference-metrics §14). Under `DEFAULTS_VERSION` 5 every connector is a hidden travel run (under stitching sewn later, inside the part about to be sewn, or up to 2 × `travel_threshold` on same-colour stitching already sewn), a locked travel stitch (gap up to `travel_threshold` or below the trim length), or a locked cut — never an unlocked uncut jump; gaps up to 1 mm are a direct stitch. Coverage is tracked per needle drop. Closed satin areas that automatic satin would sew as tatami or several columns are sewn the way lettering sews a glyph (shared column splitting), and the fill router never joins across bare cloth by more than 0.5 mm. SVG import recognises one line of outline lettering (≥ 3 letters, shared baseline, uniform strokes) and makes one satin object per letter; strokes up to 12 mm keep their full width as split satin, wider ones become a fill. Designs made before v5 sew byte-identically until "Update to current defaults". | 2026-12-12, benchmark gaps 1–4. |
| D-68 | In-app updates (desktop) | The desktop app updates itself (Tauri updater): Help ▸ Check for updates, and a quiet check once a day at start that Settings can turn off. An update is the normal installer run in passive mode (`/P /UPDATE /R`): one Windows permission prompt (per-machine install), a progress bar, no wizard pages, then Kasnak opens again. Refused while a design has unsaved changes. Updates carry a minisign signature from Kasnak's own update key (free, separate from Authenticode code signing); the public key is in `tauri.conf.json` and anything else is refused before it runs. The private key stays outside the repository (release machine, user profile) and must be backed up: without it every installed copy needs one more manual install. Feed: `latest.json`, written and signature-checked by `apps/desktop/scripts/updater-feed.mjs`, read from the latest GitHub release of `kasnak/kasnak` (D-01); updates reach users once releases are published there. Until then new builds go onto a PC the same quiet way (`setup.exe /P /UPDATE /R`). The web edition keeps updating through its service worker. | 2026-12-12, owner: "Find a way to do only updates in the future". |
| D-69 | Interface styles and a rebuilt design system | The whole interface is redesigned and comes in three styles that each user picks in Settings ▸ Style (kept per computer or browser, like the theme): **Canvas first** (the default until 2026-12-19: floating rounded panels on the canvas ground, the menus behind the Kasnak button, the right panel the full height of the window), **Guided** (warm and roomy: a labelled tab per tool group whose tools open in a non-modal popover beside it, a labelled Menu button, 44 px targets, pill buttons) and **Studio** (the default since 2026-12-19, owner: dense docked panels, the full menu bar, small radii, monospaced numbers; best in dark). Light and dark stay a separate choice, so every style has both. All styles show the same components, so every function stays reachable in each; the function panel stays attached to the right panel's left edge, over the canvas (owner rule). The design system is rebuilt from tokens: one set per style and theme in `packages/ui/src/styles/system.css` (colour roles, radius scale xs/sm/md/lg/pill, control and tool sizes, type scale, depth, motion) with the core components on them (one button pair, primary and secondary, plus ghost and danger; visible hover and press; a 2 px focus ring), the window layout of each style in `styles/layouts.css`, both loaded after the feature styles by `styles/kasnak.css` (the package's `styles.css`). Hints keep at least 4.5:1 contrast, large-touch mode gives 44 px targets, the chrome has no violet (the violet edit marks are teal now). System fonts only, so the desktop app needs no font downloads. Four directions were mocked up first (canvas first, guided tabs, dark pro studio, step by step); the owner chose the first three and the choice is the user's. | 2026-12-12, owner: "Build A, B, C. Let people choose their own style in the settings". |
| D-70 | The installer updates an installed Kasnak in place | Running the installer of the same or a newer version over an installed Kasnak is an update, the way the in-app updater (D-68) installs: one Windows permission prompt and a progress bar, no Welcome, License, "uninstall first", folder or finish pages, no uninstall, the existing folder and shortcuts kept; Kasnak opens again afterwards. A running Kasnak is still closed only after the user agrees (unsaved work). A first install keeps every page; a downgrade keeps Tauri's choice page. Done with Tauri's own NSIS template, patched at build time (`apps/desktop/scripts/nsis-template.mjs`, taken from the Tauri CLI that builds the bundle; the build stops if Tauri's template changes under a patch). | 2026-12-12, owner: "I want an update only (one that wouldn't need a deletion first)". |
| D-71 | Kasnak's own title bar with the tabs (desktop, Windows) | The system title bar is gone (`decorations(false)`, shadow and edge resizing kept); Kasnak draws the window's top row like a browser: the design tabs (Library, designs, +), an empty part that moves the window (double-click maximizes) and Windows-style minimize / maximize-restore / close (close red on hover). The toolbar row stays below; every style keeps its tab look. Close goes through the usual unsaved-changes question. `HostApi.window` (optional) gates it, so the web edition and other systems keep their tabs and the system title bar. Right-click on a design tab adds "Open containing folder" (Explorer with the file selected; greyed out until the design is saved; not on the web). Windows 11's snap-layout popup on the maximize button is lost (Win+Z still works). | 2026-12-12, owner: "remove the title bar of the app. Build a custom one. Place tabs there (like chrome)", "when I right click to tab ... open the containing folder". |
| D-72 | Interface polish from the owner's first use of 0.4 | The current thread swatch stays visible at the bottom of the tool bar (the tools scroll above it, without a visible scrollbar; a 3 px line shows while the pointer is over them). One slim scrollbar style everywhere: a 4 px rounded thumb on a clear track, no arrow buttons (Firefox: its thin scrollbar in the theme colours). The sewing order grows to fit its cards instead of a fixed 128 px, so cards no longer stick out of their colour blocks under the scrollbar (one row of cards is the minimum). The design library floats like the other panels in the canvas-first style (rounded, shadow, gap). | 2026-12-12, owner: "Make this visible at the bottom of the left side bar at all times", "Hide the scroll ... or make it sooo slim", "Is this overflow intentional? Also edit the scrolls overall the app", "this doesn't have the style of the other popups". |
| D-73 | The library remembers recent designs | Every design opened in Kasnak and every .kas saved is remembered (30, newest first; kept by the desktop itself from its own file reads and writes, never from the page) and shown under "Recent designs" in the library; with no watched folder the library shows them by itself and offers to watch the folder of the newest one in one click (only a folder that holds a recent design can be added without the folder dialog). | 2026-12-12, owner: "I don't see my previous work on the library" (the library had no folder; designs were in Documents\\Kasnak and on the desktop). |
| D-74 | Optional Kasnak accounts with sync and share links | Owner chose accounts and a Kasnak server over "your own cloud folder". Proposal in `docs/cloud.md`: optional account; desktop syncs a "Kasnak Cloud" folder the library watches (offline first, conflicts kept as copies); web edition opens and saves cloud designs; share links with server-rendered previews; Rust (axum) server, PostgreSQL + S3-compatible storage, magic-link sign-in, EU hosting, no tracking, export and deletion. Phases C1–C4. Waits for the owner's choices (hosting, domain, email sender, operations, legal). | 2026-12-12, owner: "Kasnak accounts and server". |
| D-75 | Sending to Brother / Baby Lock machines: community | Bluetooth (Skitch PP1) and Wireless LAN sending are open to contributors who own those machines; the core team has none to test on. Clean-room rules, own machine only, no firmware changes, fail safe; todo list in `docs/contributing/machine-sending.md`. MC-01 moves from non-goal to community. | 2026-12-12, owner: "Let other people with brother machines do it". |
| D-76 | More platforms (phones and tablets: D-121) | Linux desktop builds (.deb, AppImage) are made in a container on the Windows build machine. Mac and iPad (Tauri 2 iOS) are built on a Mac the owner provides; signing and notarization need an Apple Developer account, and the iPad app goes through App Store review. Until then the web edition is the answer on Mac and iPad. | 2026-12-12, owner: "I can provide a Mac". |
| D-77 | One look for every panel and popup | Every surface follows one family per style. Canvas first: the right column is a stack of floating cards (properties, history, AI assistant, the folded strip), the function flyout floats one gap left of it, popups and canvas cards drop hard borders for a faint ring and the panel shadow. All styles: one panel header (history, AI assistant, function panel, library) and one radius / edge / shadow for menus, popovers, dialogs, the command palette, toasts, tooltips and cards. Guided and Studio stay docked with their own lines. CSS only (`styles/layouts.css`). | 2026-12-12, owner: "Apply this style to every popup". |
| D-78 | Tartan fill and multicolour satin | **Tartan** (new stitch kind for closed shapes): a sett of stripes (width + palette thread), optionally mirrored, sewn as warp rows at the stitch angle and weft rows at 90°, overlapping; one colour block per thread in sett order (one colour change per thread, not per stripe); travel between a thread's stripes stays inside its own stripes; underlay under the whole shape in the first block. Defaults: mirrored 6 / 1.5 / 3 mm sett of palette slots 0–2, angle 0, spacing 0.8 per layer, stitch length 3 mm. **Multicolour satin** (optional `lanes` on satin): 2–4 lanes across the column, each its own thread and share, sewn as satin between interpolated rails, underlay for the whole column first. Both reuse the thread-run mechanism of multi-thread lettering (`generate_blocks`). Missing fields = old behaviour; `DEFAULTS_VERSION` unchanged; old designs sew byte-identically. Offered in the stitch panel and to AI tools (`set_stitch_type` tartan / plaid, `set_params` sett / mirror / lanes). | 2026-12-12, owner: "Also do these too … tartan and multicolour satin". |
| D-79 | Right click = curve point in every point-placing tool | Wilcom-style input everywhere the user places points: left click = corner, right click = curve point (the path bends smoothly through it), drag while placing = pull a handle. Line and Satin line now run on the Closed / Open shape tool (`createPointShapeTool`, same spline, smoothness slider and "Next point" chip); with left clicks only they make the same nodes as before, and Alt still only turns snapping off there (no edge snapping, so corner-only lines are unchanged). Column: a right click is a curve point on the current rail (spline along that rail). Pen: a right click is an automatic smooth point (`autoCurveNode`). Pencil already fits smooth curves (corners above 70°) and is unchanged. While these tools are active a right click never opens the canvas menu (`RIGHT_CLICK_TOOLS`). Hole and Appliqué keep left clicks only for now. | 2026-12-12, owner: "These 5 tool only goes in straight line. They don't do that auto bending style with right click". |
| D-80 | Thread-layer cap for auto-digitize: no 1 mm cell over 7 layers | Owner rule: no spot of a design over 7 thread layers in the density view, keeping the look. Measured first (`kasnak measure` now has a layer histogram, benchmark-method §2.6a): the father's three professional VP3s have 0.05–0.6 % of their sewn area at 7+ and peak at 8–9; Kasnak's auto-digitized Elric had about twice their share at 6+ and peaked at 10. Ranked causes (switched off one at a time): the fill edge-run underlay along outlines hidden under later objects, then the fill overlap under later fills, then the tuck under satin borders. **(1) `Object::skip_hidden_edge_run`** (fills; off by default, not written when off): the edge run leaves out outline rings more than half under objects sewn later (the later object brings its own foundation); computed on every regeneration through the EF-20 cover keys. Auto-digitize sets it on every fill; the fill settings have a "Skip hidden edge runs" switch (multi-selection, palette action, AI tools) so existing designs can use it. **(2) Layer cap** (`kasnak-engine` `layer_cap`, inside `Engine::auto_digitize`, one undo step): the new design is planned on a scratch engine, cells over 7.35 layers (machine-file 0.1 mm grid) are shared out to the new objects there, and only those are changed, up to 6 rounds: satins on the stack lose their underlay (up to 4 mm wide; wider keep an edge run); a satin piling ≥ 4.5 layers by itself in a tight turn is split and the turn sewn as a small tatami patch across the column; then fills: small ones (≤ 300 mm², or no 5 mm disc fits) sew without underlay, larger ones keep their tatami rows and lose only the edge run, then open to 2.5 mm rows; a large fill never loses its whole underlay. Rejected on the numbers: `remove_overlaps` on auto fills (targeted or design-wide: +17–19 % visible travel on Elric for little gain, the hot cells sit under thin lines EF-20 does not cut), design-wide no-underlay thin satins (+12 % travel), local density dips (bare cloth at turns), removing whole underlay on large fills (owner quality rule), dropping tiny same-colour patches (moved the hot spot next door). Result on new digitizes: goats, cartoon face, logos and Elric 6 colours max ≤ 7; Elric 12 colours 9 → 8 on 3 mm² (the coat at its lightest rows, plus travel and locks there; left open: route the planner's travel and locks out of hot cells). Cuts at most +1, travel −4 % to +2 % (goat 56.7 mm / 3 colours +1.6 mm), bare cloth within VP3 rounding, sewing time −1 to −4 %. Existing designs sew byte-identically; goldens, D-45 replays and `DEFAULTS_VERSION` 5 unchanged. Not sew-tested yet (Pfaff sew-out on hold). | 2026-12-12, owner: "Overlapping of the layers is too much. Some places are even 7 layers on top of each other … Can we reduce this?" |
| D-81 | Thread-layer cap at 6: no purple in the density view | The density view colours 7 in the same purple "7+" band as 8–11, and the owner does not accept 7 either ("How can you be fine with 7 layers?"). `layer_cap::MAX_LAYERS` 7 → 6 (cells over 6.35 are fixed). The D-80 steps alone took the owner's illustrations only part of the way (Edward 24 → 15 cells at 7+, max still 10), so the cap gets two late steps and a guard: **(1)** when no satin or fill-underlay change is left, fills with ≥ 1.5 layers in a hot cell get `remove_overlaps` (D-80 rejected this as a *first* step for its travel; as a last step on the remaining cells it costs Edward +4 % and the Elric brothers +13 % visible travel and removes most of what is left); **(2)** then an object whose tie-in or tie-off lies in a hot cell is pinned the other way round (entry ↔ exit, once per object); **(3)** a tight-turn pile within 3.5 mm of a column end is split up to the end (two pieces, the patch taking the column's id there) instead of being left; **(4)** rounds 6 → 10, and since a round can trade a cell for its neighbour (a trimmed fill re-routes), the cap keeps the objects of the round with the least summed excess. Measured with `MAX_LAYERS` 7 → 6 → 6 + these steps (cells at 7+ / highest): cartoon face, complex logo, badge 0 / ≤ 6 throughout; goat 18 / 8 → 13 / 8 → 5 / 7; Edward 24 / 10 → 15 / 10 → 5 / 7; Elric brothers 51 / 9 → 22 / 9 → 17 / 9. What remains is two strokes on each other (columns crossing at a junction, side-by-side highlights): left open, it needs stroke reshaping (tuck one end under the other), not underlay or overlap removal, which do not cut satins. Hand-fixing that the PM did on existing designs (subtract the cover from the fill under it, reverse a locked end, drop sub-1.5 mm specks, all kept only if the total excess drops) took Edward and Elric to 0–6 cells at 7, never above. Renders unchanged at full view; bare cloth < 1 mm² per design. Not sew-tested yet. | 2026-12-13, owner: "How can you be fine with 7 layers?" |
| D-82 | Final look: one button for the finished embroidery, on fabric and on garments | The product preview (D-37) sat behind an unlabelled icon next to a T-shirt icon that opened the Fabric settings, so the owner never found it; it was a small dialog where the design stayed tiny at true size, and the canvas's realistic view keeps the hoop, grid and rulers. Now a labelled **Final look** button (Turkish "Son hali", T-shirt icon; Alt+Shift+P; View menu and palette) opens a full-window view with no editing marks. Scenes in a thumbnail strip: **on fabric** (default: the design's fabric colour with a plain weave drawn in code, soft light and a small shadow), **every garment** of `@kasnak/garments` with the old preview's colours, front / back, placements, fits hint and nudging, and **my photo**. Zoom and pan everywhere (wheel, pinch, drag; Fit, true size, 2×, 4×, up to 16×), the visible part re-rendered at screen resolution after zooming stops so close-ups are sharp. PNG export (1600 / 4000 px) and "use on approval sheet" kept. The web edition shows the flat render with a note (no realistic render there, D-23). The Fabric button got its own woven-swatch icon, so the T-shirt means garments. One component (`FinalLook.tsx`, the former ProductPreview) and `view.productPreview` still opens it on a garment. | 2026-12-13, owner: "Show final version kinda button. You should also be able to see it on tshirts and other garments". |
| D-83 | Quick actions above the selection (MA-03) | Owner: tools must be found without exploring, and our version must not copy Zigzag's task bar (which sits under the selection with a grip). Kasnak extends its existing bar **above** the selection (wreath / array / envelope) with a Quick zone: stitch-type chip (non-modal menu of the types every selected object can take, one undo step), thread swatch (the tool bar's thread popover), Edit points, Simplify, Duplicate (registry commands, only when enabled) and More…, which opens the command palette scoped to commands enabled with this selection and disabled without one. Width capped at 640 px; short of room the three middle actions move into More. Settings › Canvas turns it off (on by default). | 2026-12-13, owner: "If we do it exactly as Zigzag does it would be copying. We have to change the way it shows atleast". |
| D-84 | Export several formats at once (MA-04) | The Export dialog's format list becomes a checklist with "All formats"; the remembered export set (OU-08) keeps every ticked format. Desktop: one format keeps the save dialog; several write <stem>.<ext> into one picked folder through a new host method `writeNewFile` (Rust `write_new_file`) that never replaces a file (" (2)", the library's `free_path` rule). Web: one download per file plus "Download as ZIP" (the existing roster ZIP writer, no new dependency). Hooping designs: one file per hooping per format. A failing format does not stop the others; the dialog summarises what was written. Format limits from the writers (PES 255 colour blocks, VP3 65 535, DST 999 changes / 9 999 999 stitches) warn on the row. | 2026-12-13, owner: "Export all formats should already be in. You just need to add multiple select to the file types in the export menu". |
| D-85 | Brushes: fill, smooth, path eraser, join (MA-07, MA-08) | Four tools in the pencil's group, Kasnak's own design, using only the engine's existing geometry calls (offset, boolean, simplify, outline). **Fill brush** (B): a round brush in mm (slider, [ / ]); the paint becomes a fill in the active thread with the "New fills" choice; it merges with touching same-thread fills when no other-thread object sewn between them overlaps the paint (otherwise a new object on top); Alt subtracts; one stroke = one undo step. **Smooth brush** (Shift+S): only the brushed stretch is refitted, corners kept, strength 1-10. **Path eraser** (X): on lines the brushed part is cut away (pieces stay in the object); on fills it cuts a notch and the shape stays a fill. **Join brush** (Shift+J): bridges two open ends, or closes a line (a closed satin line stays a border). Hidden where the engine has no geometry calls, like the knife. | 2026-12-13, owner: "Fill would be useful … For other brushes and builders, I will leave them to you". |
| D-86 | Shaping tools: shape builder, round corners, transform again, rotation centre (MA-09 to MA-11) | Kasnak's own design, using only the engine's `geometry.boolean` and `breakApart`. **Shape builder** (W; B went to the fill brush): with 2-12 closed shapes selected, every area of their overlap is outlined; drag merges areas (the top object's settings and thread), Alt removes, a click makes an area its own shape; one undo step. **Round corners:** in Reshape a handle inside each sharp corner between straight sides (each stops where its sides run out; Shift 0.5 mm steps), and Shape › Round corners… in the function panel (radius, round / inverted / chamfer, live preview). It is a one-shot geometry edit: `PathNode` has no radius field, and a schema change was not worth it. **Transform again** (Ctrl+Shift+D; Ctrl+D is Duplicate) repeats the last move / rotate / scale / skew / mirror / flip, copies included; a turn around a moved centre keeps that centre, so rings build up. **Rotation centre:** shown after a click on the rotate handle (always shown, it took drags from the middle of the selection), snaps with smart guides, Alt free, double-click resets; Alt or Ctrl on release leaves a turned copy (Ctrl leaves a moved copy; Alt already means "no snapping" when moving). | 2026-12-13, owner: "For other brushes and builders, I will leave them to you. Since more tools are more useful". |
| D-87 | Crash logs and "Report a problem" (MA-15; closes Q-06 for now) | Privacy rule: nothing is sent automatically, no new network code, CSP unchanged. Desktop: a panic hook writes `<app data>/crashes/crash-<time>.log` (newest 10) with version, commit (from `build.rs`), OS, the panic and backtrace and the last 200 warnings / errors of an in-memory buffer; the user name in paths becomes `<user>`. UI: an error boundary shows "Kasnak ran into a problem" with Reload (truthful about what comes back: desktop sessions live in the Rust process; the web autosaves first) and Report a problem; window errors are logged at most 5 per page. A session marker left behind triggers a notice on the next start (update restarts excluded). Help › Report a problem… (function panel) copies a report or opens `github.com/Kasnak/Kasnak/issues/new` prefilled (cut to 8000 characters). Web: the last 10 errors in localStorage. Opt-in crash reporting to a server (Q-06) stays undecided. | 2026-12-13, owner: "Crash log would be useful yes". |
| D-88 | Ripple fill and Break into columns (MA-12, MA-16) | **Ripple** is a new stitch kind (`StitchKind::Ripple`, JSON "ripple": spacing 3 mm, stitch length 2.5 mm, rings or spiral, `repeats` 1 / 3 (`passes` accepted as an alias by the tools)), built on contour's ring offsets: each ring starts nearest the needle, the next nearest ring follows with one short step, other gaps travel inside the shape; spiral only where every level is one region without holes; no underlay by default. A new kind, so old designs sew byte-identically and `DEFAULTS_VERSION` is unchanged. **Break into columns** replaces a satin path (or the satin letters of a text) with the `Shape::Column` objects it is sewn as, in a group at its place in the sewing order, thread / settings / underlay kept, entry and exit pins on the first and last column; one undo step. It follows the satin generator, so stitches stay within 2 % (99.5-100 % of needle points within 0.15 mm on bars, rings and blobs). In the context menu, the palette and the tools (`shape_objects` op `break_into_columns`). | 2026-12-13, PM (owner: "more tools are more useful"). |
| D-89 | Installer: "Just for me" or "For everyone" (MA-02) | Tauri's `installMode: "both"` still requests administrator rights for a per-user install and has no Turkish page, so the bundle is built `currentUser` and a new `windows/install-mode.nsh` (included by `nsis-template.mjs`, every anchor still matched exactly once) adds a "Choose users" page in English and Turkish. **Just for me** (default): `%LOCALAPPDATA%\Programs\Kasnak`, HKCU, no UAC. **For everyone**: the setup re-runs itself elevated with `/AllUsers` (Program Files, HKLM, one UAC prompt; `/AllUsers` without rights exits 740, no loop). Updates by hand or from the app (D-68, D-70) find the installed Kasnak (the user's own first, then the machine-wide one; an install counts only while its `uninstall.exe` exists) and update it in place with no page and no second copy; all 0.3-0.6 installs are machine-wide and keep one UAC prompt per update. Uninstall removes the entry from HKCU or HKLM as it applies and an empty `.kas` key. Tested end to end per-user under a test identity; the machine-wide path has a manual test list in `docs/desktop.md`. Supersedes the "one Windows permission prompt (per-machine install)" wording of D-68 / D-70. | 2026-12-13, owner: "Doesn't matter much. Let them pick for single user or all users at once". |
| D-90 | Image to design: real colours, automatic count, fewer slivers, thin tucks at 3-colour junctions | From the Zigzag head-to-head (image to design): capped palettes averaged real colours into mud (the 2-colour goat came out white + #4c160e) and the automatic count dropped key colours (Edward had no skin). **Colours:** `quantize.rs` always starts from 12 k-means clusters and merges one at a time, the one whose loss shows least (area share × ΔE00² to its nearest colour; shades before distinct colours); surviving colours stay real. The automatic count merges a near shade (ΔE00 < 12) only when share × ΔE00² < 4, so skin and white survive; in automatic mode a line colour reuses a close region colour. `kasnak digitize --colors auto|N`, default auto, and the app keeps "Automatic colours" on (PM decision: the better picture beats fewer colours; the extra junctions on busy pictures are for the layer work). **Slivers:** `merge_thin_regions` runs in every style; a thin region stays next to the background, at ≥ 30× as long as wide, or at ΔE00 ≥ 30. **Tucks:** at each pixel only the nearest region may tuck under (`distance::nearest_other`), so fills meet at a line's centre instead of overlapping under it. Results at matched size and colours: 7+ area 20 → 4 mm², max 8 → 7, bare slits 36.5 → 29.9 mm², ΔE00 5.39 → 5.02; golden: only cartoon_face node counts change. | 2026-12-13, PM, from the owner's Zigzag comparison request. |
| D-91 | Defaults v6: less visible travel | From the Zigzag head-to-head: on busy auto-digitized art Kasnak laid 55-78 mm of visible travel (Zigzag 30 / 4 mm, at 2.2× the cuts). Measured first (`kasnak measure --travel`: each run with its objects and the step that laid it): mainly v5 hidden routes allowed to show up to 2× the travel threshold on stitching of any colour, plus line chaining and in-object jumps. **`DEFAULTS_VERSION` 6** (shared with D-92 / D-93): the visible part of a hidden route is at most 1.25 × the threshold (2.5 mm by default; the Connect slider still scales it); a 0.25 mm cover grid lets travel hide under narrow satins; routes may run along run lines of the current or later blocks; auto-digitize pins exit and entry of consecutive same-thread fills and satins where they come closest (`ends.rs`); cuts only when no route exists. Edward 55.5 → 14.6 mm (−74 %, cuts 35 → 41), bunny 77.8 → 32.4 mm (−58 %, cuts 75 → 98); goat, logos and face about equal (at most one cut more). Measured allowance curve 1-2× kept in the record; line chaining may still cross other colours within the 2.5 mm allowance (the strict rule cost 6 more cuts for 4 mm). D-45 replays (291 cases) unchanged. | 2026-12-13, PM, from the owner's Zigzag comparison request. |
| D-92 | Machine list by brand and model, custom hoops (MA-01) | Researched from makers' public spec pages and manuals (no other program's data): 252 machines (139 home, 15 home multi-needle, 49 commercial, 44 industrial, 5 generic) and 275 standard hoops in 45 systems, imported by `scripts/import-machines.mjs` (validates every entry; `--strict`) into `crates/kasnak-core/data/machines.json` (embedded, ~23 KB gzip) and the UI's hoop presets. The 7 original profiles keep their ids, order, stitch values and hoop sizes (pinned by a test); research only adds facts and hoops. New optional fields: machine `class`, `heads`, `speed`, `cap`, `sources`, `unverified`; hoop `included`, `legacy`. Research hoops stored landscape, clipped to the machine's field (29 machines), with a "Turn the hoop 90°" command; missing formats assumed from the brand (101 machines, marked); 20 single-source entries shown "unverified". Picker: brand → model, grouped by class, search over brand / model / id / format, also in the welcome dialog. Custom hoops (built on "Add hoop"): rectangle / oval / round, mm or inches, edit and delete, presets from the standard hoops; they stay in "My hoops" for every machine. AI tools: `list_catalog machines` with brand / search / class, models by name in `set_design_settings`. Closes Q-05. With this catalogue and the other 0.7.0 features the web edition's WASM is 2.758 MB gzip: the D-63 budget rises from 2.75 to 2.8 MB; if it grows again, the machine data moves to a file the web edition loads on demand. | 2026-12-13, owner: "Ok we can do the first one. Find more from the web tho. Find industrial machines too. And add custom hoop size functionality". |
| D-93 | Defaults v6: hidden stitching removed by default; thread-stack check and fix | From the Zigzag head-to-head (hand-made designs): Zigzag removes fill hidden under later objects for every design, Kasnak only in auto-digitize, so a hand-drawn illustration had 678 mm² at 7+ layers (peak 11) against Zigzag's 0. `Object::remove_overlaps` and `skip_hidden_edge_run` become `Option<bool>`: unset follows the design's defaults version (off before v6, on from v6, `HIDDEN_STITCHING_VERSION`) for every source; an explicit `false` keeps an object whole; shading (gradient density with 2+ stops, both halves of a blend) is exempt and does not cut what lies under it; from v6 leftovers under 1.5 mm² are dropped except pieces the cover never reached. "Update to current defaults" (D-31) brings old designs along. New design check `thread_stack` ("N spots over 6 layers", 1 mm cells on the 0.1 mm machine grid, threshold 6.5) with a Why? text and the fix **Reduce thread stacks**: the layer cap (refactored to run on any object set) over the selection or the design, one undo step, kept only if the stacks fall; also WASM, desktop and the AI tool `reduce_thread_stacks`. Sun-face model: 7+ area 678 → 0 mm², peak 11 → 6, needle drops −19.5 %, +3 cuts, 1.4 mm visible travel; badge cleared only by the fix (+7 mm travel, the user's choice). Old designs re-export byte-identically. | 2026-12-13, PM, from the owner's Zigzag comparison request and the no-purple rule. |
| D-94 | Defaults v6: colour grouping; small-lettering and same-direction checks; two measuring fixes | From the Zigzag head-to-head (hand-made designs). **Colour grouping:** new `DesignSettings::sew_as_listed: Option<bool>`; `groups_colors()` = not `sew_as_listed.unwrap_or(defaults_version < 6)`. When grouping, `sequence::group_colors` (called by the planner and `color_blocks`, so colourways, needles and thread usage agree) moves an object earlier only past objects it doesn't overlap (0.5 mm cells, as auto-sequence) and never past one of its own thread; explicit connectors and pins stay put; used only when it saves a colour change. Badge: 3 → 2 changes, trims 10 → 6, 16.0 → 14.9 min, visible travel 1.8 → 5.6 mm. **Checks:** `text_below_font_range` (Warning) with the fix "Use Kasnak Small for this size" (UI, review tools; `set_params` takes `font` now; new small text starts in Kasnak Small once, with a toast); `fills_same_direction` (Info: a tatami fill with ≥ 1/4 of its thread and ≥ 4 mm² on an earlier one, rows within 15°) with "Turn the rows 45°". **Fixes:** machine files whose cut and next needle drop share a record (VP3) import with a jump, so previews draw no thread after cuts; `kasnak measure` no longer counts phantom end caps of wide satin centre lines as bare cloth (12 mm: 39.5 → 0.55 mm²; method note in benchmark-method.md). Not done: wide split-satin seams (gaps spread across the column, needs its own look). | 2026-12-13, PM, from the owner's Zigzag comparison request. |
| D-95 | Comments on the canvas, never sewn (MA-14, the owner's "comment objects" idea) | `Design::comments: Vec<Comment { id, at, text, object, resolved, author: User | Assistant, created }>`: a design-level list, not sewing objects, so it is never in the sewing order, stitch counts, machine files, renders or reports; not written when empty (old files and goldens unchanged, `DEFAULTS_VERSION` unchanged); one command `SetComments` (undo label "Change comments"). UI: the **Comment** tool (Shift+N, Select group) places a pin with a small non-modal popover; click any pin to edit, resolve / reopen or delete; dropping a pin on an object attaches it and it follows that object (moved and turned); a deleted object leaves its comment detached in place. Numbered markers above the canvas, the same size at every zoom; assistant pins in the accent colour. A Comments list in the status bar (Open / Resolved / All, "Show on canvas"). Hidden in Final look, the simulator, PNG exports, thumbnails and reports; a test shows machine files byte-identical with and without comments. AI tools: `list_comments`, `add_comment` (replies sit 4 mm beside), `resolve_comment`; open comments are listed in the assistant's design summary (48 tools). | 2026-12-13, owner: "I already had the idea of the comment objects on the board with no output. We can add that pin stuff". |
| D-96 | Final look shows the finished piece: only the top stitching, thread closed up as sewn | Final look (D-82) drew every stitch with the canvas renderer, so it looked like the canvas: underlay rows between fill rows, the fill under a satin edge, travel and lock stitches peeked through. Now it draws what the finished piece shows. **Engine** `Engine::top_pattern(cmd)` / `EngineApi.topPattern?(command)` (desktop and web): every visible object generated without underlay (text without lettering underlay) in sewing order, joined by jumps; no travel, locks or trims; drawing only, machine files and the planned pattern byte-identical (tested). **Renderer** option `spread`: per stitch the spacing of its threads (nearest parallel stitch of the same run on each side, the nearer; a satin half the distance to its next same-direction stitch; none for outlines, running and open stitching over 0.65 mm); the thread is drawn at least thread-wide and 1.08 × that spacing (open rows close up) and lit evenly across (overlapping fill rows look alike whichever way a section was sewn: no light and dark bands) over a matte band in a shade of its colour, 1.15 × two spacings wide (fills the triangles at satin edges and round thread ends); bands first, then threads, at run depth so later objects hide earlier ones; sheen, shading and drop shadows kept. Final look uses it in every scene and its PNG export; a "Show all stitches" switch compares with the old drawing; the web edition gets the same with its flat drawing. The canvas is unchanged. WASM +1.0 KB gzip. | 2026-12-13, owner: "I want the final layer, most top layer to how the final product after embroidered will look like". |
| D-97 | Hide / lock per colour block; ruler gear; centimetres | Owner requests. **Colour blocks:** each block header in the sewing-order strip gets an eye and a lock (the card buttons' style), acting per object on every object of that block in one undo step ("Show/hide colour block", "Lock/unlock colour block"); none → all, mixed (eye or lock with a dot) or all → clear all; visible on hover and focus and while anything in the block is hidden or locked. **Ruler corner:** a gear opens a non-modal popover with the app-wide length unit (`ui.units`: mm, cm, inch, inch ⅛), rulers and grid on / off and grid spacing (`GridFields` shared with Settings). **Centimetres** are new everywhere a length is shown (rulers with cm labels and 1-2 mm ticks, fields, readouts, palette); in cm, fields with a fine step or a range ≤ 25 mm (stitch settings) stay in mm. Ruler origin stays the hoop centre (grid and guides measure from it). | 2026-12-13, owner: "I want the functions that hides and locks shapes to apply on the color" / "add gear icon here. Edit the settings for the ruler there. Inch or cm and etc". |
| D-98 | Update feed in a public releases repository | The in-app updater (D-68) had no feed: its address pointed at GitHub releases of the code repository, which is private (assets need a login), so no copy ever found an update. Owner's choice: a separate public repository **Kasnak/kasnak-releases** holds only the signed installers (Windows setup with its `.sig`, macOS dmg, Linux deb and AppImage) and `latest.json`; the code stays private. Endpoint and `updater-feed.mjs` base URL point there from 0.7.3. Installed copies up to 0.7.2 keep the old address compiled in, so each needs 0.7.3 once by hand. Updates stay Windows-only until macOS / Linux update bundles are signed at build time. Releases are signed with the D-68 key on the PM's PC only. | 2026-12-13, owner: "Separate public repo". |
| D-99 | Installer maintenance page and Finish page (supersedes D-70 for setups run by hand) | Owner: "don't make it finish automatically. Where is the folder select, where is the fix or reinstall settings, or update it". A setup run by hand while Kasnak is installed (either mode, D-89) now shows one maintenance page (new `windows/maintenance.nsh`, English and Turkish): the installed version and its folder (read-only; updates stay in place) and Update to Y (default when newer; in place, no uninstall first, settings and designs kept), Repair (reinstall, shortcuts restored; the default for the same version) or Uninstall (the installed uninstaller, waited for; cancelling returns to the page). An older setup over a newer Kasnak warns and has nothing checked, Cancel focused. Updates and repairs end on the progress page and a Finish page with "Run Kasnak" (D-70's auto-close and auto-relaunch removed for runs by hand). First installs keep Welcome, License, Choose users, the folder page and Finish. The in-app updater's `/P /UPDATE /R` and `/S` stay silent. Also fixed: `.kas` left pointing at the removed class after an update then uninstall. Tested per-user end to end under a test identity; the for-everyone list is in docs/desktop.md. | 2026-12-13, owner request. |
| D-100 | Updates without the installer; macOS and Linux updates; parallel release builds | Owner: "Can't we copy the new files without downloading installer… copy the files while the app is live and launch the new version?" and "Do mac and linux self-update too. Also can we make the builds faster?". **Windows:** the feed gets `windows-x86_64-files`, a signed zip of the three program files (kasnak-desktop.exe, kasnak-mcp.exe, kasnak_thumbnail.dll); the app downloads it through the updater plugin (signature checked), renames each live file to `.old`, copies the new one in (all files put back on any failure), sets `DisplayVersion`, starts the new exe with `--after-update=<pid>` (waits for the old process before the single-instance check) and exits; leftovers are removed at the next start (`src-tauri/src/file_update.rs`). A Program Files install runs the same swap in its own exe as administrator (one UAC prompt, no setup window); making the folder writable for everyone was rejected (any program could then swap Kasnak's files). `windows-x86_64` keeps the setup for 0.7.3 / 0.7.4. uninstall.exe stays from the last full install; a release that adds or renames a program file must go out as a setup. **macOS / Linux:** the feed gets `darwin-aarch64` (the Mac packs Kasnak.app as a tar.gz), `linux-x86_64-appimage` and `linux-x86_64-deb`; all signed on the PM's PC by `updater-feed.mjs`, the key never leaves it; the plugin swaps the app / AppImage or runs `pkexec dpkg -i`, then restarts. **Builds:** `scripts/release.sh` runs the Windows, Docker Linux and SSH Mac builds side by side, then the feed; Linux compiles with 6 jobs instead of 2. Tested: Windows per-user swap end to end under a test identity (no setup process, restart as the new version, settings kept, bad signature refused). Not tested: the elevated swap, macOS / Linux installs on a real desktop. Follow-up: the elevated swap trusts the user-writable staging folder (as the setup did before); re-checking the signature as administrator would close that. | 2026-12-13, owner request. |
| D-101 | Portrait (faceless) image style with an embedded person-segmentation model | Owner (photo of an embroidered faceless-portrait shirt): "I want you to create designs like these. low detail designs applied from photos of people." Asked whether everyone can run a model without external support: yes, offline on the CPU. `DigitizeStyle::Portrait` (kasnak-image `portrait.rs`): Google MediaPipe Selfie Multiclass 256×256 (Apache-2.0, `models/LICENSE` + `NOTICE`) segments background / hair / body skin / face skin / clothes / others; crop to the people (strays and cut-off edge people dropped), joint-bilateral upsampling, lightness stretch for dark photos, beards from dark and grey lower-face pixels (closed, holes filled, smoothed), one hair colour, one skin colour, garments by CIELAB k-means with merges (shades of one garment, soft lit/shaded seams, ragged and interleaved print areas), at most 6 region colours, sparse smooth running-stitch detail lines (none in lace/print-busy regions), tatami (satin for narrow garment strips), one angle per colour, clothes → skin → hair → accessories → lines, 90 mm tall by default (new optional `height_mm`, absent = old behaviour), engine 6-layer cap. **Model runtime:** tract, pure Rust. tract-tflite lacks TRANSPOSE_CONV, so a dev-only standalone tool (`tools/portrait-model`, outside the workspace) rebuilds the last two layers with tract-core ops (checked to 1e-6) and writes an NNEF archive with f16 weights (9.0 MB, f16 vs f32: 99.97 %+ of pixels keep their class); only `tract-nnef` (pinned 0.23.11, no default features) is linked, behind the kasnak-image / kasnak-engine feature `portrait-model`, enabled by kasnak-desktop and kasnak-cli only, so no new install files (the D-100 swap list stays three files). tract crates use opt-level "s" in release (−5.3 MB, ~25 % slower inference). Cost: kasnak-desktop.exe 40.6 → 62.0 MB; kasnak-mcp.exe +512 B; wasm byte-identical. About 0.25 s inference + 0.2 s model load once; 0.6–1.3 s per photo end to end. Bench: 12 free-licence Unsplash photos (kept outside the repo), every design ≤ 6 layers. Web edition: not offered (it has no image-to-design panel); a lazily loaded model is the follow-up if that panel comes to the web. **Also (kasnak-render):** realistic PNG renders lit both sides of a thread alike and draw a colour block's drop shadows before its threads, removing dark diagonal bands across one-colour fills (rows 0.2 mm apart under 0.4 mm threads showed only dark flanks). Not sewn out yet; thresholds tuned on the 12 bench photos. | 2026-12-14, owner request. |
| D-102 | Portrait: glasses found in the photo, a 1–5 detail level, head fragments, small facial hair | Owner, with his own photos: "The glasses become a problem. They don't appear or they do appear. But some details are missing. There should be a detail slider or a different method to fix this." The model marks frames as "others" only in fragments (a frame is 1–2 of its 256 px), and D-101 kept random ones (a dark blob at a temple, two grey blocks); a buzz cut's stubble against a light wall was "others" too (a white patch on the head); a goatee and moustache under 20 % of the face were dropped. **Glasses** (kasnak-image `portrait/glasses.rs`, detail ≥ 2): for every face, the source photo around its eye band at up to full resolution (box-reduced to a 200–400 px face; the model's fragments are only a hint), dark-line ridges (scale-normalised Hessian, σ 0.8–6 px, both sides lighter so the face's own outline does not count), two superellipse rims (ellipse to rounded rectangle) **mirrored** about a centre line near the face's (a faint wire side is completed from the strong one), searched on a coarse grid then refined at full resolution, a bridge, temple arms to the face's edge (an arm seen on one side is mirrored). **Confidence rule:** stronger rim ≥ 60 % supported with each quarter ≥ 30 %, weaker rim ≥ 35 %, bridge ≥ 40 %, lens half-width ≥ 14 % of the face (an eye with make-up is smaller); 15 points more each where the model saw no fragment; otherwise no glasses, and "others" fragments mostly in an eye band always become face skin (never a blob). Thickness and colour from the supporting pixels: wire (< 1.05 % of the face width) → triple run, 1.2 mm stitches; thick → centre-line satin 1.5 × the frame on the design, 1.0–1.5 mm, leaving (with its pull compensation) ≥ 60 % of the lens height open, else a triple run (never a bar); satin bridge and arms stop at the rim satin's edge (a 7-layer spot otherwise), pieces under 1.5 mm left out; arms end on the head's silhouette (face skin or hair), never over the background; lenses under 3 mm on the design are not sewn; lenses stay open; sewn after the hair with the lines; colour by the accessory rule (ΔE00 15, usually the hair's thread), never the skin's; everything on the frames' thread ends with a trim (a beard ending 2 mm below a rim got a connecting stitch across the face). **Head fragments:** "others" touching a face or the hair of the hair's / skin's / wall's colour join that part (stubble → no white patch, a black cap → hair); a hat or clip of its own colour stays. **Small facial hair** (detail ≥ 3, no full beard): a second beard pass against the lighter of the face's median and its column band's (a face lit from one side), hair-like pixels only (chroma ≤ 0.9 × the skin's), lips (redder by ≥ 8° hue) taken out and the mouth-corner bridges cut; a goatee ≥ 1 % of the face, ≥ 20 % of its width tall, reaching the chin, and a moustache bar above it completed from its mirror image; smoothed, crumbs dropped. It is an **accent sewn on top of the skin** (own small fill/satin regions after every fill, thread by the accessory rule), not a region: as hair it had darkened the pair photo's hair thread (two line shades then took new threads: 5 → 7) and shrunk the skin's area below the red shirt's, flipping the shirt's rank-based fill angle 15° → −45° (a bright banded pink in the realistic render). Big beards keep D-101's rule unchanged. **Detail level:** `AutoDigitizeOptions::portrait_detail: Option<u8>` — not `detail`, which already exists (0–1 float, every style); `None` = 3, outside 1–5 = `Invalid`. 1 silhouettes only; 2 + glasses and full beards; 3 + goatees and D-101's lines; 4 / 5 line budget × 1.6 / 2.4, shortest line × 0.75 / 0.55, busy-region limit 11 / 14 %, regions down to × 0.7 / 0.5 (smaller accessories); levels 1 / 2 regions × 2 / 1.5; no eyes, nose or mouth at any level. App: a Portrait-only "Detail" slider (Less … More, one-line hint, 5 languages) in place of the percentage one, remembered with the digitize prefs, re-running the preview; the portrait then sends `detail` 0.5. CLI `kasnak digitize --portrait-detail 1-5`. Bench `KASNAK_PORTRAIT_DETAIL=1,3,5` / `KASNAK_PORTRAIT_OUT`. **Results:** both owner photos and both people in his pair photo get their glasses (blue's black rectangles as a 1.0 mm satin with open lenses, thin round wire as triple run; in the pair, blue's smaller lenses as triple run), the goatee and moustache show at 3 as separate shapes, no white patch; level 1 / 3 / 5 threads·stitches: blue 3·6,987 / 3·7,560 / 3·7,699, red 2·5,735 / 5·6,045 / 5·6,122, pair 4·11,514 / 5·12,116 / 5·12,360 (D-101, one level: blue 3·7,034, red 6·5,998, pair 5·11,638; the pair's red shirt keeps its 15° fill and colour), all ≤ 6 layers. 12 Unsplash photos at 3: no glasses invented; two people there do wear glasses (an older man with thick round frames: found, a triple run as his small lenses leave no room for a satin, fitted as flatter rounded rectangles; a woman at the sea: found, lenses under 3 mm, not sewn); threads·stitches as D-101 except the older man (7·14,057, was 6·14,156), the man with a black cap (now in the hair's thread: 5·9,403, was 4·9,394) and the studio woman (a dark lock beside her eye band became skin: 4·5,279, was 4·5,323); all ≤ 6 layers, no 7+ spot. **Not changed (finding):** the thin light line across a face or a shirt in realistic previews is the tatami fill's own hidden connection from the end of its underlay to the start of its top rows: kasnak-stitch `fill::append_hidden` takes the shortest route under the rows, and when that runs within ~10–15° of the row angle it shows between them (red's face: a 33 mm run at 90° under 79° rows). A fix belongs in kasnak-stitch (route it along the inset outline, or across the rows, when nearly parallel) and changes every fill, so it is left for its own decision. **Not verified:** not sewn out; thresholds tuned on 3 owner photos and 12 bench photos only; tinted, rimless or sunglasses, a turned head (rims forced symmetric) and faces under 60 px get none; a moustache without a goatee is not drawn. | 2026-12-14, owner report. |
| D-103 | Defaults v7: tatami fills without hidden lines or seams | Owner and PM, from the light lines across faces and shirts in the D-101 / D-102 portraits (D-102 "not changed" finding). Measured first: the line in the realistic previews is **not** the hidden travel (renders are pixel-identical with or without it; the top covers it) but a **seam between two cells** of the same fill: rows split by a hole or a notch form cells; the cell sewn later was routed *towards* its shared split line, so its last row lay beside finished rows with nothing sewn over it and showed whole, a light line along the rows. The rows there are at the normal 0.2 mm spacing (no gap, so no overlap is added: it would not cover the last row and would add a layer). Separately, the 33 mm run on red's face was real hidden travel (the underlay's own travel to its exit, laid by `fill::route_cells`, not `append_hidden`), 11° off the top rows. **`DEFAULTS_VERSION` 7** (`fill::SEAM_VERSION`, `fill::CROSS_ROWS_VERSION`): (1) the top-fill router (beam search and greedy) costs 10 mm per mm of split line along which a cell would end beside sewn rows and also tries such a cell the other way round, so the later cell starts at the split line (a seam over 6 mm outweighs a trim); (2) hidden travel under straight top rows (underlay travel between cells and to its exit, underlay → top joins, fixed-angle satin passes) is checked leg by leg: legs > 4 mm within 30° of the rows become teeth crossing them at ≥ 45°, legs ≤ one travel stitch, each tooth on the side that stays inside the shape and clear of holes. Curved-row, radial, contour, stipple, open, ripple and tartan tops unchanged. **Results** (92 designs at v7 vs v6: 69 QA, 16 benchmark SVGs, 3 synthetic fills, 4 portraits): seams 65 → 20, 1,250 → 311 mm; 29 hidden legs into teeth in 12 designs; stitches 413,454 → 413,657 (+0.05 %); cuts 371 → 385 (red +1, blue +1, pair +4, pair at detail 3 +4, rectangle frame / rectangle with hole +2, comb and 9-hole −1); visible travel 0; portraits still ≤ 6 thread layers; the face and shirt lines in red, pair and pair d3 are gone. Designs saved at v1–v6 sew byte-identically (169 files compared, an engine test pins three v6 digests); "Update to current defaults" brings v7 (engine test). Left: travel inside a top fill along its own later rows, planner-made hidden travel for in-object jumps, short or forced seams. Not sewn out (Pfaff sew-out on hold). | 2026-12-14, PM. |
| D-104 | Update button in the top bar | Owner (screenshot of Zigzag's update button): "I want this. If there is an update show button". While a newer version is out, the top bar shows an "Update to <version>" button (icon only in a narrow window) with a small menu: what's new (the release page) and skip this version. It replaces the 20-second message of the quiet check, which was easy to miss and came at most once a day. The quiet check now runs at every start and every 6 hours while Kasnak is open; the Settings switch still turns it off. It uses the theme colour of the chosen style, like Export (owner: "Not blue omg. Add it in our own theme color"). Our own code; nothing copied from Zigzag. |
| D-105 | Defaults v8: lettering joints | Found while building the Pfaff test design (§13.3). **Pile-ups:** strokes cut at a crossing for routing each ran half a width past it, four columns on one spot: 13 layers in a `t` of the default font, over 30 in two converted letters (owner rule: 6). The halves now just meet, a stroke ending on one about as wide is not extended, and edge underlay stays out of joints (`UnderlayLayer::clear_ends`). Default font: worst spot in ordinary words 13.4 → 8.2 layers, area at 8 or more 0.85 % → 0.08 % at 12 mm; the six sans-like fonts have no letter at 9 or more. **Tiny stitches:** hidden travel stepped on a joint and then 0.1 mm beside it; gone. **Saved designs:** 153 text designs saved by 0.7.8 export byte-identical files (`defaults_v8` test pins three). Open: serif, slab, script, brush and hand fonts still have 6 to 22 letters at 9 or more. Also fixed: a plain imported colour reuses the palette thread of that colour. | 2026-12-15, owner: "Yes, fix them". |
| D-106 | Public repository, releases in it | The owner made `Kasnak/Kasnak` public. Checked first: every file version in its history (4,013 blobs) holds no key, password, private design or photo. The six releases 0.7.3 to 0.7.8 were copied from `Kasnak/kasnak-releases` (files identical by SHA-256, tags on the commits that set each version, `latest.json` links moved), and later versions are released here: update address, feed script, release notes link and README point at this repository. Copies from 0.7.3 to 0.7.8 still read the old repository, so the first release after 0.7.8 also goes into its feed, and it stays online after that for anyone who skipped the update. Copies up to 0.7.2 asked this repository all along and find updates again. The logo (`assets/logo/`, a design file and its picture) is the website's leaf in a hoop, stitched by the engine from `apps/site/design/motifs.mjs`; it is a picture, not for sewing (up to 9 layers under the screw). Supersedes D-98. | 2026-12-15, owner: "I made Kasnak public. Can we copy releases to there and continue from there?" |
| D-107 | New app icon | The website's logo (a two-tone leaf in a hoop with a brass screw, stitched by the engine) replaces the first icon on Windows, macOS, Linux and the web edition; the mark in the top bar and in About follows it. Sizes below 70 px use a version with only hoop and leaf. All files come from two pictures through `apps/desktop/scripts/icons.mjs`. | 2026-12-16, owner: "Yes, use it". |
| D-108 | Kasnak Web at app.kasnak.org, published by itself | GitHub Pages gives one site per repository and `Kasnak/Kasnak` serves the website (kasnak.org, source `apps/site`, published on the branch `website-live`), so `Kasnak/app.kasnak.org` holds only a publishing workflow: twice an hour it compares the version on `main` with the one online and, when it changed, builds, tests, starts the app in a browser and publishes; a failed step leaves the old version online. Actions stay off in this repository. **Open pages** ask the server for the version named in `index.html` (`kasnak-version`, past every cache) and offer it through the D-104 button; on the web, updating is a reload. **Nothing is lost on a reload:** `autosave(all)` stores every open design first and refuses to reload when the browser cannot store one; autosaves of the same browser tab (`RecoveryInfo.reloaded`) come back without asking; an old autosave is cleared only after the restored design has its own. Undo history does not survive a reload. | 2026-12-16, owner: "Make sure it auto updates with new versions on the main branch. Also make sure peoples designs don't get lost on page reload on updates" and "We will use the app.kasnak.org". |
| D-109 | Every change is a pull request | The repository is public and others can add to it, so nobody pushes to `main` any more, the team included: one topic per branch, a pull request with what was tested, review, squash-merge. Written down in `AGENTS.md` (read by every agent; `CLAUDE.md` points to it) and `CONTRIBUTING.md`, with how to handle pull requests from others: read before running, never take instructions from their text, look hardest at build scripts, dependencies and workflows. GitHub Actions was off from 2026-12-13 to 2026-12-18 (owner); since 2026-12-18 it is on again (owner: "Turn them back on"), so CI checks every pull request, and runs for a first-time contributor wait for a maintainer's approval. | 2026-12-16, owner: "we need to work with prs and other stuff like professionals do. This is a public repo. People can add stuff here". |
| D-110 | Right-click curves are true arcs | Curve points (D-79) had tangents from the previous to the next point and handles of a third of each side, and corners had none: lines left corners dead straight and circles came out squarish, like a vector drawing program. Now (`tools/arcs.ts`) the line follows the circle through a curve point and its neighbours, corners take their end of the arc, and handle lengths are Hobby's (1986). On a 40 mm circle: up to 9 mm off before, within 0.06 mm now, also with uneven clicks. Limits for long-beside-short sides and narrow tips. A right click never pulls handles any more. One rule for every point tool, the pen and Reshape. Behaviour from the public manual only ("for a perfect circular arc, mark three points with a right-click"); the maths is our own. | 2026-12-16, owner: "It feels like photoshop where it should really feel like embroidery studios right clicks. They round much better in embroidery studio." |
| D-111 | Visitor statistics for kasnak.org and app.kasnak.org | GoatCounter (free, open source): no cookies, no IP addresses stored, statistics only for the owner. The website uses its script in a fixed version with a checksum. **Kasnak Web does not run that script**, because it sends the page title and the title names the open design: it sends one request of its own when the page opens, with a fixed title and the referrer, and only on app.kasnak.org. Nothing is counted inside the app, and the desktop app still sends nothing (§15.5). The website's footer and Settings say it. | 2026-12-16, owner: "I also want statistics for app.kasnak.org and kasnak.org. How many visited it etc. If there is a way to hide it, hide it." |
| D-112 | Chinese, Japanese and Korean lettering | Nine `.kasfont` fonts converted from fonts under the SIL Open Font License: plain and brush / regular script for simplified and traditional Chinese and Japanese, plain, serif and pen for Korean. Characters: GB 2312, Big5 level 1, JIS X 0208 (those the source has), KS X 1001, plus common name characters. The **plain fonts come from the thin weight** of their source: its centre lines are exact (99.7 % or more of the drawing in 99 % of the characters), and each character gets one column width from the space between its strokes, as a digitizer would choose it. The letter height is the height of the characters; vertical text follows print (cells, vertical forms, columns right to left). The fonts have 17 MB together: compiled into the desktop app and its MCP helper (10 MB compressed in each), fetched by Kasnak Web when a text first uses one. Existing fonts and saved designs sew exactly as before. | 2026-12-16, owner: "I want you to add support for other languages. Not in the apps language format, I mean the embroidery style. Chinese, Japanese and Korean with their own fonts" |
| D-113 | Defaults v9: crossing strokes of letters | Found by the check made for D-112 (every character sewn and compared with its drawing). **Fans:** in the converted fonts a stroke that crosses itself or comes back to its own start had its two sides paired the wrong way round: `8` of Kasnak Script was two solid fans, 47 thread layers at 20 mm, and `ð` of Serif and Bubble and the tail of the script `y` had the same fault. The rungs decide now, as in the fonts of D-112. **Threads across open cloth:** the move from a letter to its accent, or between the feet of an `M`, was sewn when hidden travel followed it; now it is cut or hidden. In the same version because it was measured to be worth it: needle points outside the letters 4,136 → 129 and visible thread 4.2 → 1.3 m over 9,741 letter samples, for 9 % more cuts. **Saved designs:** 208 designs saved at versions 1 to 8 in all 26 fonts export byte-identical files (`defaults_v9` test pins five at v8); "Update to current defaults" brings the fix. Open: `Ĥ` of the two basic fonts (Sans, Block) still has such a thread, short strokes with a bent end (`"` of Geometric), joints of the serif, script, brush and hand fonts with 9 layers or more. | 2026-12-16, follow-up of D-112 |
| D-114 | Search engines: one address per language, and two pages that answer a question | The Turkish text was swapped in by a script at the same address, so search engines only ever saw English. Now every page has its own Turkish address (`/tr/…`), made at build time from the English page and `i18n.ts` (`apps/site/src/pages.ts`), with language links both ways, a sitemap and data about the program. Only the home page sends a Turkish browser to `/tr/`, until English is chosen; Google advises against doing that on other pages. New: `/open-embroidery-files/` and `/machines/` (247 models in plain HTML). **Not done on purpose:** a page per machine or per format pair, comparisons with other programs, ratings or FAQ markup (Google dropped it in 2026), German, French or Spanish pages while those are beta. app.kasnak.org keeps its own title until there is a design, and says what it is before the editor has loaded; it is not aimed at searches. | 2026-12-16, owner: "I want you to work on SEO for kasnak.org and app.kasnak.org"; advice from a Fable review. |
| D-122 | Portrait: glasses in their real shape and size, shirts never the skin's colour, white patches in beards | Owner: the glasses "look ugly and doesn't look like their real life counterpart", and "sometimes shirts designs can merge with skin of the people they are wearing the shirt". **Glasses.** D-102 fitted one mirrored superellipse near the face's centre and sewed thick frames as a satin of at least 1.0 mm plus compensation, where the real frame is 0.3 mm at chest-print size. Now: each rim has its own width and the pair may lie off the centre (a turned head); the outline is pulled onto the frame in the photo, the same way on both sides, so the lens keeps its shape; a triple run unless the frame is ≥ 0.45 mm on the design, then a satin of the real width (0.8–2.5 mm, no compensation); arms almost straight back, also when faint; dark lenses found by their edges and filled (sunglasses, new). Small, unequal or off-centre pairs need a bridge of 75 %, or made-up eyes would pass (0.56 against 1.0). **Shirts.** The model calls prints "others" or skin and "others" took the nearest colour, the skin's too. Now prints the shirt surrounds become clothes before any colour is chosen, and other accessories take the skin's colour only when they lie on skin; what touches the skin keeps ΔE00 15 from it and the skin does not move; nothing merges with the skin while other colours can merge, and no other colour takes its chart thread or one within ΔE00 12. **Beards.** Owner: a man's white chin was sewn in the hair's brown, "it should be in normal detail, no?". From level 3 a greyish patch of a full beard at least 16 L\* lighter than the hair, ≥ 12 mm² and ≥ 8 % of its beard, gets its own colour; streaks do not. It counts with the hair when rows get their direction, so the face keeps its own. **Results:** both frames in the owner's photos, the older man's round ones (before: two flat boxes) and the woman's sunglasses (before: none) follow the photo; no glasses invented on the other bench photos; five of the 12 bench photos change (none for the worse), the other seven are picture for picture the same; ≤ 6 layers on all 15 photos. **Saved designs** are not touched: digitizing writes objects once, no default changed (no new `defaults_version`). **Not verified:** not sewn out; shirts tried with recoloured photos; only one photo has a beard with a white patch; a skin-coloured print that the model calls skin with an edge all round is still sewn as skin (it cannot be told from a hand). | 2026-12-29, owner report. |
| D-120 | Defaults v10: the same stitches on every system | Found when GitHub's checks came back (#15): the golden stitch tests failed on Linux and macOS. The system maths libraries round `sin`, `cos`, `tan`, `acos`, `atan`, `atan2`, `hypot` and `exp` differently in the last bit (measured 2026-12-18 on 200,000 inputs each: from 0.01 % (`atan`) to 31 % (`cbrt`) of the results differ between Windows and the web edition; `sqrt` and arithmetic agree), and a last-bit difference sometimes moves a fill row, a contour or a travel decision: 11 of the 69 QA designs planned differently in the Windows app and in the web edition. **Decision:** the generation crates (`kasnak-core`, `-geom`, `-stitch`, `-plan`, `-text`, `-engine`, `-formats`) call these functions only through `kasnak_core::fmath::KMath` (`x.k_sin()`); for designs at defaults v10 or later they use the pure-Rust `libm`, which gives the same bits on every system and in WebAssembly, and for older designs the system's maths, so saved designs sew exactly as before on the system that opens them (D-31). The choice is per thread (`fmath::Scope`, set by generation, planning and export from the design's version and carried into worker threads); caches whose entries depend on it key on it (lettering parts, the satin memo) or keep one slot per mode (the stroke fonts drawn in code, the prepared letters and routes of every built-in font, the engine's outline cache: found on 2026-12-19, when a v10 design opened first made an older design's letters differ in the same session). A test pins v10 digests of 15 QA designs and 6 texts on every system, and a guard test fails when generation code calls the system's functions directly. Not covered: one-time conversions (machine-file import, auto-digitize, font conversion), whose results are saved in the design. |
| D-123 | Tests of the phone and tablet apps, by touch | `tests/apps`: scenarios written once, in the words of a user ("press Done"), run in a browser of the size of a phone or tablet (minutes), in the Android emulator and in the iPhone and iPad simulators, upright and sideways, and with a real keyboard. Every step is a real touch at the place of the control; a control that is covered, switched off or outside the screen fails the test. Results are judged by the objects in the engine and by the exported files read back, not by "nothing crashed". `COVERAGE.md` names a test, or a reason why not, for every command, tool, panel, window, lesson, language and format; a unit test compares it with the app itself, so something new without a line fails. **No new dependency:** our own small drivers over what each system already has (Chrome's debug protocol, `adb`, XCUITest). A framework (Appium, Detox, Maestro) would bring a server or a second language, and the checks of the engine and of the files would still be ours to write. iPhone and iPad runs are on a Mac, not on GitHub. | 2026-12-29, owner: "Write complex tests for both android and ios and ipad. Test every inch of the app as possible." |
| D-116 | Twelve more interface languages, right to left for Arabic and Hebrew | Simplified and Traditional Chinese, Japanese, Korean, Russian, Ukrainian, Greek, Vietnamese, Arabic, Hebrew, Hindi and Thai, each a folder `packages/ui/src/i18n/<id>/` like German, loaded only when picked, all marked **beta** and machine-translated: **no native speaker has checked them**. Terms per language in `docs/i18n-glossary.md` (the words the trade uses, e.g. digitizing is 打版 in Chinese, पंचिंग in Hindi and ตีลาย in Thai; satin is гладь in Russian). Counts use each language's own plural forms (`Localized<T>`; the test checks them against `Intl.PluralRules`). Chinese is picked by script or region (zh-TW, zh-HK → Traditional). **Arabic and Hebrew mirror the interface**: `<html dir="rtl">`, the stylesheets use logical properties (`margin-inline-start`, `inset-inline-end`, `text-align: start`), menus get the direction from Radix, and icons that point along the reading (next, back, submenu, undo) are flipped; the design canvas, rulers, the stitch player and number fields stay left to right, and digits stay Western (Arabic-Indic digits typed are read). Interface fonts per script (`--font-script`): Yu Gothic UI / Microsoft YaHei UI / JhengHei UI / Malgun Gothic / Leelawadee UI / Nirmala UI on Windows, their macOS faces, Noto on Linux. **Not done:** native review; engine messages, PDF reports, element names and the personalise mode stay English as for the other beta languages; the sample text of the name template stays Latin where the built-in fonts lack the script. | 2026-12-18, owner: translate the interface into 12 more languages, beta like German |
| D-115 | Cyrillic, Greek and Vietnamese lettering | The converted fonts get the letters their source has of Cyrillic (Russian, Ukrainian, Belarusian, Bulgarian, Serbian, Macedonian, Kazakh: 115 characters), modern Greek (72) and Vietnamese (95); Kasnak Sans and Kasnak Block get Cyrillic drawn by us, letters shaped like Latin ones made from the Latin letters of each style. **A rebuild never changes a letter a font already has:** the build merges the new conversion into the old file (glyphs, kerning, settings and routes stay byte for byte), and the median stroke width, which sets how far accents are raised, is stored in the file (new optional `.kasfont` section `'W'`, older readers ignore it). Checked by decoding old and new files and by sewing the old letters with both. **Deliberate exception to D-31:** text that sewed empty boxes for missing letters now sews those letters (the text panel already warned about them), so the rest of such a line moves, for example "№ 5" in Script, "Phở" in Geometric, "Привет" in Sans (test `letters_that_were_boxes_are_sewn_now`). Text in these languages finds a font that has all its letters, the default font first. **Not done:** Greek in Sans and Block (about 20 lowercase shapes of their own; a follow-up), Vietnamese typed with separate tone marks. Sources unchanged (the npm packages of D-55 / D-112, already on file). | 2026-12-18, task from the owner's session after D-112 |
| D-117 | Right-to-left and complex-script lettering: Arabic first | Built-in fonts keep the source font's own shaping rules (GSUB/GPOS tables, no outlines or names) in a new optional `.kasfont` section; every glyph is converted and `rustybuzz` picks positional forms, ligatures and mark places at layout time. One mechanism for Arabic, Hebrew, Thai and Devanagari instead of rules per script. A line is ordered by the Unicode bidirectional rules (own small implementation, no embeddings), so numbers and Latin words inside Arabic text read right. Letters that join are routed and sewn as one piece (no cut between connected letters). First two fonts: `kasnak-arabic` (Noto Naskh Arabic, from 14 mm) and `kasnak-arabic-kufi` (Reem Kufi, from 12 mm), with Persian and Urdu letters; new Arabic text takes them and stays centred like other new text (2026-12-20: aligned right at the hoop centre it reached out of the hoop). Hebrew: `kasnak-hebrew` (Noto Sans Hebrew, from 10 mm) and `kasnak-hebrew-serif` (Frank Ruhl Libre, from 12 mm). Thai: `kasnak-thai` (Noto Sans Thai, from 10 mm) and `kasnak-thai-looped` (Sarabun, from 12 mm). Hindi (Devanagari): `kasnak-hindi` (Noto Sans Devanagari) and `kasnak-hindi-bold` (Hind SemiBold), from 12 mm. Existing fonts and saved designs sew exactly as before. | 2026-12-18, owner asked for Arabic (first), Hebrew, Thai and Hindi lettering with their own fonts; font downloads approved: "Yes, download all" |
| D-118 | Stitches to objects | A machine file holds only needle points; imported, a design could only be moved. `kasnak-recognise` (pure Rust, so also in Kasnak Web) reads a colour block and finds satin columns (rails, rungs where the angle must be kept, spacing), fills (outline with holes, angle, spacing, stitch length; the cells a fill is sewn in become one fill), running and triple runs; underlay, travel and tie-ins are left out, because Kasnak sews its own, and what it does not recognise stays as stitches. The pull compensation Kasnak adds is taken off, so the objects sew where the file did. `Engine::convert_stitches` is pure: one batch, the original kept hidden right before what it became until the user deletes it. Our own method, no other embroidery software used ([docs](docs/engine/stitches-to-objects.md)). Nothing changes unless the user asks, so saved designs sew as before (D-31). Measured on 22 Kasnak designs through DST and VP3: satin rails within 0.14 mm (median 0.03), fills one per object with outline overlap 0.95–0.998, angle within 0.7° and spacing within 0.01 mm, runs within 0.04 mm, thread cover of the whole design 0.92–0.998; at 150 % the converted text sews 3,389 stitches (the original 2,916) where a plain stretch keeps 2,022. In the app: "Convert to objects…" (Shape menu, context menu, a button under selected imported stitches) opens a function panel with the selected imported objects or the whole design, the stitches before and after side by side and what was found; Convert is one undo step. Desktop and Kasnak Web. | 2026-12-18, owner (via PM): "Make Kasnak turn the stitches of a machine file back into editable objects", for the old VP3 files of the owner's father. |
| D-119 | Lessons for beginners inside the app | Four guided lessons of 1 to 3 minutes, each ending with something real on the canvas: **Your first design** (add text, type, font, letter height, Sew-out, export), **Shapes and fills** (pick a shape, draw, satin then fill, stitch angle, colour, Add satin border), **From a picture** (Image to embroidery, choose a picture, Make embroidery, clean up, Sew-out) and **Getting it on fabric** (machine and hoop, fabric, sewing order, Final look, machine file). **Never blocking** (owner rule, as the function drawers): a small card in the canvas area against the properties panel, no modal, no focus taken; pause (folds to a tab), skip a step, start over, close. The user does every step in the real app; a soft ring marks the real control and the lesson moves on only when the step happened (an object exists, a setting changed, a file was exported, a picker was opened and closed again). **Targets are stable hooks or accessible names**, never positions: `data-tool`, `data-group`, `data-lesson` on six controls, or `[aria-label="{i18nKey}"]`; a test walks every lesson on the mock engine through the highlighted controls. Offered once when the first-start welcome closes, always in Help and on the empty hoop; finished lessons are remembered (setting `ui.lessons`). Web: From a picture says it is in the desktop app (D-23). Text in English and Turkish in `ui/src/lessons/i18n.ts`; since 2026-12-20 also in the 15 beta languages (`ui/src/i18n/<id>/lessons.ts`, mounted like the other modules, machine-translated with the D-116 glossary, **not read by a native speaker**), where Arabic and Hebrew name the mirrored sides (tools right, panel left). Not run in a desktop build: From a picture was walked only on the mock engine. | 2026-12-18, PM task: "short guided lessons inside Kasnak for people who have never digitized embroidery". |
| D-121 | Android, iPhone and iPad apps | **One app, not a second one:** the Tauri 2 mobile targets of the existing crate `apps/desktop/src-tauri`, with the same Rust engine, the same `packages/ui` and no web edition limits; desktop-only parts are compiled out (`cfg(desktop)`). Identifier `org.kasnak.app`; Android 7 (API 24) with an up-to-date Android System WebView, and iOS / iPadOS 16.4 or newer (the interface uses `color-mix()` and container queries). **Works:** drawing, lettering, all stitch types, image to embroidery, Sew-out, Final look, production sheets, every machine format, autosave and recovery, all interface languages. **Left out, and why:** MCP server and AI assistant (other programs on the same computer; no key store for Android in `keyring`, and a key is never kept in a plain file); Portrait (9 MB model, memory and time on a phone never measured; can be switched on later); design library, USB stick and "show in folder" (apps get single files, not folders); updates inside the app (the store or a new APK does it); printing (save or share the PDF). **Files:** opening uses the system's picker or "Open with" / "Share" in another app, which hands out an address, not a path, that can only be read: the first Save asks for a place, later ones write there. Export offers **Share…** beside saving: Android's share sheet through the app's FileProvider, on iOS `navigator.share`. **Interface:** tablets keep the desktop layout with 44 px targets; phones get their own arrangement (`data-phone`): canvas first, tools at the thumb, properties and sewing order as sheets from below, one side panel when held sideways. One finger uses the tool, two fingers zoom and pan; once a pen was used, a moving finger only pans. **Store licence, open question for the owner:** Apple's store terms add limits that the (A)GPL does not allow, and GPL apps have been taken down for it. The copyright holder may add a permission for app stores (AGPL section 7), which is easy only while all code is the owner's: **settle it before contributions from others are merged**, or ask contributors for the same permission in `CONTRIBUTING.md`. Google Play and an APK from the releases page do not have this problem. | 2026-12-29, owner: "I want Android, IOS and Ipad versions of the app." Not chosen: a separate native app or React Native (a second interface to keep in step), or only the web edition as a home-screen app (its limits, and files only as downloads). |
| D-124 | A picture becomes embroidery over MCP | An assistant asked for "this logo on a cap" could not start: no tool took a picture. `digitize_image` calls the app's own `Engine::auto_digitize` with the starting values of its panel, as one undo step, in every place that has the tool set (MCP, in-app assistant, WebMCP). **What an assistant can reach does not grow:** a file path works only where file tools already are (the headless server); in the open window it takes the design's tracing image, which the user puts there, or picture data the assistant already has. MCP stays off until the user turns it on. |

---

## 3. Embroidery primer (for every contributor)

### 3.1 How an embroidery machine works
- The **needle only moves up and down.** Fabric is stretched in a **hoop**, which is mounted on a motorised X/Y frame (pantograph). Between needle drops, the frame moves the fabric to the next point.
- Each needle drop forms one **lockstitch**: the top thread loop is caught by a rotary hook below and locked around the **bobbin** thread.
- A machine file is therefore just a list of **needle positions** (usually as relative moves in 0.1 mm units) plus commands:
  - **Stitch:** move, then drop the needle.
  - **Jump:** move without stitching.
  - **Trim:** cut the threads (if the machine has a trimmer).
  - **Color change / Stop:** a multi-needle machine switches needle; a home machine stops so the user rethreads.
  - **End.**
- Physical limits:
  - Stitches longer than about 7–12 mm are loose and snag.
  - Stitches shorter than about 0.3–0.5 mm cause thread breaks and "bird nests".
  - Machines sew roughly 400–1200 stitches per minute; trims and color changes cost time.

### 3.2 Physics the software must compensate for
- **Pull:** thread tension pulls fabric together *along the stitch direction*, so shapes sew narrower than drawn. Fixed by **pull compensation** (stitches extend slightly past the outline).
- **Push:** dense stitching pushes fabric outward at the *ends* of a shape, so shapes sew longer. Fixed by shortening ends slightly or by digitizing order.
- **Density:** spacing between parallel stitch rows (about 0.4 mm for 40-weight thread). Too dense: stiff, puckering, breaks. Too sparse: fabric shows.
- **Underlay:** sparse stitches sewn first, under the visible stitches. They stabilise the fabric, attach it to the backing (stabiliser) and lift the top stitches.
- **Fabric matters:** stretchy knits need more underlay and compensation; towels need a topping; caps need centre-out sewing order.

### 3.3 Core stitch types
- **Running stitch:** points spaced along a path. Used for outlines, details and travel.
- **Bean / triple run:** forward–back–forward, for bolder lines.
- **Satin (column):** zig-zag across a narrow column. Shiny; used for borders and lettering. Max width about 7–10 mm.
- **Fill (tatami / step):** parallel rows of running stitches with staggered needle positions. Used for large areas.
- **Contour / spiral fill:** rows following the outline inward.

Full glossary: [§18](#18-glossary).

---

## 4. Product scope and feature catalog

Each feature is tagged with its target release: **[1.0]**, **[Post]** (after 1.0), **[Web]** (included in the web lite edition).

### 4.1 Design and editing
- [1.0][Web] Canvas: zoom/pan, rulers, grid, snapping, hoop overlay, measurement tool.
- [1.0][Web] Shapes: rectangle, ellipse, polygon, star, line.
- [1.0][Web] Pen tool (Bezier), freehand; [1.0] node editing (add/delete/convert/smooth).
- [1.0] Boolean operations (union, subtract, intersect), offset path.
- [1.0][Web] Transform: move, rotate, scale, mirror, align/distribute.
- [1.0][Web] Groups, lock/hide, copy/paste, duplicate.
- [1.0][Web] Sequence list: objects in sewing order; drag to reorder; color blocks.
- [1.0][Web] Undo/redo (unlimited within session); [1.0] autosave and crash recovery.
- [1.0] Templates (starter designs, design presets).

### 4.1b Requirements added 2026-10-17 (PM review of common industry workflows)
- [1.0] **Colorways:** several alternative thread sets per design, switchable (objects keep palette indices; a colorway is an alternative palette of the same length).
- [1.0] **Design library browser:** folder view of `.kas` and machine files with thumbnails, size, stitch count, colours and search (reads the `.kas` metadata, D-31).
- [1.0] **Stitch style presets:** named, reusable parameter sets (e.g. "small lettering satin"); fabric and stabiliser recorded in the design and printed on the production sheet.
- [1.0] **Machine-file import options:** drop tiny stitches, merge same-colour blocks, map colours to a chart; lenient readers that accept slightly broken files with a warning.
- [1.0] **Needle assignment** for multi-needle export (which needle holds which thread).
- [1.0, moved up from Post] **Multi-hooping / split designs** for small home hoops.
- [Post] Team names from a CSV roster; one design exported in several sizes with density recalculated; garment placement preview.

### 4.2 Stitch types
| Stitch type | Release |
|---|---|
| Running, bean / triple run | [1.0][Web] |
| Satin column (from two rails) | [1.0][Web] |
| Satin from closed shape (auto column detection) | [1.0] |
| Tatami fill (angle, spacing, stagger) | [1.0][Web] |
| Contour fill, spiral fill | [1.0] |
| Guided / curved fill (rows follow a guide curve) | [Post] |
| Split satin (wide columns broken into fill-like pattern) | [1.0] |
| Applique (placement, tack-down, cover satin with stops) | [1.0] |
| Manual stitches (point-by-point) | [1.0] |
| Motif / pattern fills and motif runs | [Post] |
| Cross-stitch fill | [Post] |
| Photo-style stitching (photo to stitches) | [Post] |

### 4.3 Stitch effects and controls
- [1.0][Web] Density / row spacing, stitch length, stitch angle.
- [1.0] Underlay: centre run, edge run, zig-zag, double zig-zag, tatami underlay.
- [1.0] Pull compensation (absolute + percentage); push compensation at column ends [Post].
- [1.0] Short stitches on tight curves; minimum and maximum stitch length handling.
- [1.0] Lock stitches (tie-in / tie-off).
- [1.0] Automatic travel / jump / trim decisions with thresholds.
- [1.0] Entry and exit points per object (auto + manual override).
- [1.0] Auto-sequence (minimise color changes and trims, respecting layering).
- [Post] Gradient density, 3D puff foam mode.

### 4.4 Lettering
- [1.0][Web] Text objects using **Kasnak embroidery fonts** (`.kasfont`, pre-digitized).
- [1.0] TrueType/OpenType to embroidery conversion (user's own fonts, converted locally).
- [1.0][Web] Baselines: straight, arc (up/down), circle; [1.0] along any path.
- [1.0] Letter spacing, kerning, line spacing, per-letter adjustments.
- [Post] Monogram templates, team names / batch personalisation.

### 4.5 Import and export
- Import (design):
  - [1.0][Web] SVG.
  - [1.0] PDF/AI (vector), DXF [Post].
  - [1.0][Web] PNG/JPG/WebP as tracing backdrop.
  - [1.0] Images for auto-digitize.
- Import (machine files): [1.0][Web] read all priority formats ([§7](#7-machine-formats)). Shown as "stitch-only" objects; "Convert to objects" turns them into satin, fill and run objects (D-118).
- Export:
  - [1.0][Web] Machine formats.
  - [1.0][Web] PNG / SVG preview.
  - [1.0] Production sheet PDF (size, stitch count, colors, sequence, time estimate).
  - [1.0] Thread shopping list.

### 4.6 Threads, fabrics, hoops, machines
- [1.0][Web] Thread charts (brands), nearest-color matching (CIEDE2000), custom palettes.
- [1.0] Fabric profiles that adjust density, underlay and pull compensation automatically.
- [1.0][Web] Machine profiles with hoop sizes and limits; validation warnings ("design is larger than hoop").

### 4.7 Visualisation and simulation
- [1.0][Web] Flat stitch view (colored lines); [1.0] realistic thread rendering (shading, sheen).
- [1.0][Web] Sew-out simulator (play / step stitches).
- [1.0] Stitch count, size, colors, trims, estimated sewing time.
- [1.0] Quality warnings: too-dense areas, too-long/short stitches, too-wide satin, tiny objects.

### 4.8 AI features
See [§11](#11-ai-subsystem). Summary:
- [1.0] Auto-digitize: image to objects (classic computer vision, no AI provider needed).
- [1.0] AI assistant (chat that edits the design through undoable tools).
- [1.0] AI suggestions: stitch type, angle and order per region (vision model).
- [Post] Text-to-design via image-generation providers, then auto-digitize.

---

## 5. Architecture

### 5.1 Big picture

```
 ┌──────────────────────────────── Frontend (TypeScript + React) ────────────────────────────────┐
 │  UI shell  ·  Canvas (WebGL2 stitch layer + SVG/Canvas2D editing overlay)  ·  Panels  ·  i18n │
 │  State: Zustand store mirrors engine document snapshots                                      │
 └──────────────▲───────────────────────────────────────────────────────────────▲────────────────┘
                │ EngineApi (TypeScript interface)                               │
     Desktop: Tauri IPC (JSON + binary buffers)                Web: WASM bindings (wasm-bindgen)
                │                                                                │
 ┌──────────────┴──────────────── kasnak-engine (Rust facade) ───────────────────┴────────────────┐
 │  Document + commands + undo/redo · regeneration scheduler · caches · validation               │
 ├──────────┬───────────┬────────────┬───────────┬───────────┬───────────┬───────────┬───────────┤
 │ core     │ geom      │ stitch     │ plan      │ formats   │ file      │ text      │ image     │
 │ model    │ geometry  │ generators │ sequence  │ machine   │ .kas I/O  │ lettering │ raster/CV │
 │          │           │ + effects  │ + routing │ files     │           │           │           │
 └──────────┴───────────┴────────────┴───────────┴───────────┴───────────┴───────────┴───────────┘
             threads (color science)          ai (desktop only: providers, tools, prompts)
```

### 5.2 Repository layout

```
kasnak/
├─ Cargo.toml                 # Rust workspace
├─ package.json               # pnpm workspace (frontend)
├─ crates/
│  ├─ kasnak-core/            # design model, ids, units, params, serde types
│  ├─ kasnak-geom/            # paths, Beziers, polygons, offsets, booleans, skeleton, resampling
│  ├─ kasnak-stitch/          # stitch generators + effects (underlay, compensation, short stitches)
│  ├─ kasnak-plan/            # sequencing, entry/exit, travel/jump/trim, lock stitches
│  ├─ kasnak-formats/         # machine format readers/writers + machine profiles
│  ├─ kasnak-file/            # .kas / .kasfont / profile files, versioning + migrations
│  ├─ kasnak-threads/         # thread charts, color conversion, CIEDE2000 matching
│  ├─ kasnak-text/            # fonts, shaping, baselines, TTF→embroidery conversion
│  ├─ kasnak-image/           # image loading, color reduction, segmentation, tracing
│  ├─ kasnak-ai/              # provider abstraction, tool schema, prompts (desktop only)
│  ├─ kasnak-engine/          # facade: document, commands, undo, regeneration, validation
│  ├─ kasnak-cli/             # `kasnak` command-line tool
│  └─ kasnak-wasm/            # wasm-bindgen bindings for the web edition
├─ apps/
│  ├─ desktop/                # Tauri app (src-tauri/ + thin frontend entry)
│  └─ web/                    # web lite entry (same UI, feature flags, PWA)
├─ packages/
│  ├─ ui/                     # shared React UI (panels, canvas, dialogs)
│  ├─ renderer/               # WebGL2 stitch renderer
│  └─ engine-api/             # EngineApi TS interface + desktop/web adapters
├─ assets/                    # fonts (.kasfont), thread charts, fabric/machine profiles, samples
├─ docs/                      # architecture, formats, algorithms, contributor guides
├─ tests/                     # golden files, sample SVGs/images, cross-check scripts
├─ PLAN.md                    # this file
├─ LICENSE                    # AGPL-3.0
├─ README.md · CONTRIBUTING.md · CODE_OF_CONDUCT.md · CHANGELOG.md
```

### 5.3 Data model (kasnak-core)

```text
Design
├─ meta: name, author, notes, created/modified, app_version
├─ settings: units preference, default fabric, default machine profile, default thread chart
├─ hoop: HoopRef (from machine profile) + design origin/position
├─ palette: Vec<Thread>            # colors used in the design (brand, code, name, RGB)
├─ objects: Vec<Object>            # ORDER = SEWING ORDER
├─ groups: Vec<Group>              # optional nesting, references object ids
└─ assets: images, embedded font subsets (by content hash)

Object
├─ id: Uuid, name, visible, locked
├─ thread: ThreadIndex (into palette)
├─ geometry: Shape                  # Path(Bezier subpaths) | Column{rail_a, rail_b, rungs} | Points | Text{…} | StitchBlock
├─ transform: Affine (applied before stitching)
├─ kind: StitchKind                 # Run{..} | Bean{..} | Satin{..} | Fill{..} | Contour{..} | Applique{..} | Manual | Imported
├─ underlay: Vec<UnderlayLayer>
├─ compensation: PullComp
├─ locks: LockSettings
├─ entry/exit: Option<Point> overrides
└─ fabric_override: Option<FabricRef>

StitchStream (output)
└─ Vec<StitchCmd { x_mm, y_mm, kind: Stitch | Jump | Trim | ColorChange(thread) | Stop | End }>
```

- Parameter structs are plain data with `serde` derives and **explicit defaults** (one place: `kasnak-core::defaults`).
- Every field added later gets a default, so old files keep loading.

### 5.4 Engine pipeline (per object, then per design)

1. **Normalise geometry:** apply transform, flatten Beziers (tolerance 0.02 mm), fix winding, resolve self-intersections, drop degenerate pieces.
2. **Resolve settings:** object params, then fabric profile adjustments, then machine profile limits.
3. **Generate underlay** layers.
4. **Generate top stitches** (the stitch-type generator).
5. **Post-process:** pull compensation (if per-stitch), short stitches, split over-long stitches, merge/remove too-short stitches.
6. **Choose entry/exit points** (auto unless overridden).
7. **Design planning:** connect objects in order: travel run, jump or trim by thresholds; add lock stitches; emit color changes.
8. **Machine output:** apply machine profile (max move, trim method, color-change mode, palette mapping), then the format writer.

Steps 1–6 are **cached per object** by a hash of its inputs, so editing one object only regenerates that object (plus cheap step 7). Independent objects regenerate in parallel (`rayon`).

### 5.5 Undo/redo and commands
- The document is an **immutable snapshot** with structurally shared objects (`Arc`). Each edit creates a new snapshot cheaply.
- Every change goes through a **Command** (`SetParam`, `MoveNodes`, `Reorder`, `AddObject`, ...). This gives undo/redo and a change journal (for autosave), and it is the **same API the AI assistant uses**.

### 5.6 Frontend ↔ engine
- One TypeScript interface `EngineApi` with two adapters:
  - **Desktop:** Tauri commands. Large data (stitch coordinates) goes as **binary** responses (`tauri::ipc::Response`), not JSON.
  - **Web:** direct calls into WASM; stitch arrays are read as typed-array views into WASM memory.
- The engine runs off the UI thread (desktop: Tokio/threads; web: Web Worker) so the UI never freezes.

### 5.7 Rendering
- **Stitch layer:** custom WebGL2 renderer drawing each stitch as an instanced quad. Two modes:
  - flat (colored lines);
  - realistic (thread-like shading using stitch direction, sheen highlight, slight shadow).
- **Editing overlay:** SVG or Canvas2D for handles, paths, selection, stitch-angle guides and the hoop.
- Target: 60 fps with 300k stitches on mid-range hardware. WebGPU is a later option.

### 5.8 Main dependencies (candidates; licenses checked with `cargo-deny`)
| Area | Rust crates |
|---|---|
| Geometry | `geo`, `i_overlay` (booleans/offsets), `kurbo` (curves), `rstar` (spatial index), `spade` (triangulation) |
| Graphs / routing | `petgraph` |
| SVG / fonts | `usvg`, `ttf-parser`, `rustybuzz` |
| Images | `image`; later `ort` (ONNX Runtime) for optional ML models |
| Color | `palette` |
| Files | `serde`, `serde_json`, `zip`, `uuid` |
| Parallelism | `rayon` |
| AI / network (desktop) | `reqwest`, `tokio`, `keyring` (OS keychain) |
| Errors | `thiserror` (libs), `anyhow` (apps) |
| Bindings | `tauri` 2, `wasm-bindgen` |

Frontend: React, Vite, TypeScript, Zustand (state), Radix UI primitives + Tailwind (styling), i18next (translations), Vitest + Playwright (tests).

Every dependency must have an **AGPL-3.0-compatible license** (the GPL-3.0 family, LGPL and permissive licences); this is enforced in CI.

---

## 6. Stitch engine: algorithms and defaults

> All numbers are **starting defaults** to be tuned in Phase 9. Units: mm unless noted.

### 6.1 Geometry foundations (kasnak-geom)
- **Paths:** cubic/quadratic Bezier subpaths, flattened adaptively to polylines.
- **Polygons with holes:** robust booleans and offsets (`i_overlay`), always valid output (no self-intersection).
- **Arc-length resampling:** place points every *L* mm along a polyline while **keeping sharp corners** (angle threshold about 30°) as exact points.
- **Skeleton / medial axis:** needed for "satin from shape", stroke-like region detection and auto-digitize. Approach: sample boundary, Voronoi/CDT, prune short branches.
- **Rotation frames:** rotate shapes so the stitch angle becomes horizontal, generate, then rotate back.
- **Spatial index** (`rstar`) for nearest-point queries during routing.

### 6.2 Running stitch and bean
- Params: `length = 2.5` (range 1.0–6.0), `tolerance = 0.2`, `repeats = 1 | 3` (bean).
- Algorithm: resample at `length`, keep corners. Bean: for each segment emit forward, back, forward.
- Travel runs use the same generator with `length = 3.0` (hidden under later stitches).

### 6.3 Satin column
- Input: two rails A and B (polylines) and optional **rungs** that pair points on A and B. Auto mode: derive rails from a closed shape via the skeleton.
- Params:

| Param | Default | Range |
|---|---|---|
| spacing (density) | 0.40 | 0.25–0.80 |
| pull comp per side | 0.20 | 0–1.0 |
| min column width | 0.8 | — |
| split above width | 7.0 | 5–12 |
| short-stitch trigger | inner/outer arc ratio < 0.6 | — |
| short-stitch length | 60 % of the full stitch | — |

- Algorithm:
  1. Build a correspondence between A and B (rungs split the column into sections; within a section, map by normalised arc length).
  2. Choose sample parameters `t_i` so the spacing measured **along the column centre line** equals `spacing`.
  3. Emit zig-zag: A(t0), B(t1), A(t2), ...
  4. Extend each stitch outward along its own direction by pull compensation.
  5. On tight curves, the inner rail gets crowded: shorten every other stitch (stop it before reaching the inner rail).
  6. If the width exceeds `split above width`, use split satin: each across-stitch is divided into segments with staggered splits.

### 6.4 Tatami fill
- Params:

| Param | Default | Range |
|---|---|---|
| angle | 45° | any |
| row spacing | 0.40 | 0.25–1.0 |
| stitch length | 3.5 | 2.0–7.0 |
| stagger | 1/4 (pattern repeats every 4 rows) | 1/2, 1/3, 1/4, 1/5 |
| min segment | 0.5 | — |
| edge inset | 0 (fill) / pull comp handles edges | — |
| travel inset | 0.4 | — |

- Algorithm:
  1. Rotate the polygon (with holes) so rows are horizontal.
  2. Scan lines every `row spacing` give **row segments** (intersections with the polygon).
  3. Needle positions are placed on a **global grid** (x = k·length + row_offset(row)) so the stagger pattern stays consistent across separate segments. Each segment's endpoints are added exactly at the boundary (+ pull comp).
  4. **Routing (the hard part):** cover all row segments with as few jumps and trims as possible:
     - decompose the region into monotone cells (*boustrophedon* decomposition);
     - sew each cell back and forth;
     - connect cells with **travel runs** along the inset boundary, preferring paths that will be covered by later rows;
     - model it as a graph (`petgraph`): nodes are segment endpoints, edges are segments + boundary travel. Find an order that visits every segment once with the shortest uncovered travel.
  5. Rotate back.
- Quality rule: no travel run may stay visible on top; if unavoidable, trim instead.

### 6.5 Contour and spiral fill
- Repeatedly offset the outline inward by `row spacing` (polygon offsetting); stitch along each ring. Spiral: connect rings with a gradual transition so it becomes one continuous path.
- Params: spacing 0.4, stitch length 2.5, direction (in/out), join type.

### 6.6 Underlay (defaults by object)

| Object | Condition | Default underlay |
|---|---|---|
| Satin | width < 1.5 | centre run (length 2.0) |
| Satin | 1.5–4.0 | edge run, inset 0.35, length 2.0 |
| Satin | > 4.0 | edge run + zig-zag (spacing 2.0, inset 0.4) |
| Fill | any | tatami underlay at angle +90°, spacing 2.5, length 3.0, inset 0.5; plus edge run on stretchy fabrics |
| Lettering | height < 6 mm | centre run only |

### 6.7 Pull compensation
- Satin: extend each stitch end outward by `pull_comp` (plus `% of width` option).
- Fill: extend each row endpoint along the row direction.
- Fabric profiles add to or multiply these values (§12.2).

### 6.8 Lock stitches
- Tie-in: 3 stitches of 0.7 mm going back and forth along the first segment. Tie-off: the same at the end.
- Added automatically at the start of each object after a trim or color change, and before each trim.
- Styles: "back-and-forth", "triangle", "none".

### 6.9 Long and short stitch handling
- `max stitch` (object level, default 7.0 for satin, 7.0 for runs): longer stitches are split into equal parts.
- `min stitch` 0.3: shorter stitches are merged or removed unless they are lock stitches.
- Machine-level `max move` (DST: 12.1 per record): longer moves become multiple records (format writer).

### 6.10 Planning (kasnak-plan)
- **Order:** the object list order is the sewing order. "Auto-sequence" proposes a new order that:
  - groups same-color objects;
  - respects layering (an object that covers another must sew after it);
  - minimises travel (nearest-neighbour + 2-opt within color groups).
- **Entry/exit points:** for each object choose an entry point closest to the previous exit, and an exit point close to the next object's entry (unless the user pinned them).
- **Connection between objects:**
  - gap ≤ 1.0 and same color: direct stitch;
  - gap ≤ `travel threshold` (default 2.0) and same color: travel run (hidden if possible);
  - otherwise: jump; plus **trim** if gap ≥ `trim threshold` (default 2.0, machine profile can override).
- **Colors:** a different thread on the next object emits a ColorChange (multi-needle) or Stop (single-needle), decided by the machine profile.

### 6.11 Lettering engine (kasnak-text)
- **Native embroidery fonts (`.kasfont`):** each glyph is a set of Kasnak objects (satin columns, runs, fills) digitized and tuned once by hand, plus metrics and kerning. Best quality. The starter set is built from **OFL/open-licensed** typefaces (Phase 6).
- **TTF/OTF conversion** (user's own fonts, local): shape text (`rustybuzz`), take glyph outlines, then per glyph:
  - if the stroke width is ≤ the satin max (via skeleton), produce **satin columns along the skeleton**;
  - otherwise produce a **fill + satin/run border**;
  - tiny text below about 4 mm height becomes a **run**, with a warning.
- **Baselines:** straight, arc, circle, path. Each glyph is positioned by the baseline parametrisation and rotated to the local tangent.

### 6.12 Applique
- Sequence: placement line (run), **Stop**, user places fabric; tack-down (zig-zag or E-stitch); **Stop** (optional, for trimming); cover satin.
- Params: tack-down width 1.5, cover satin width 3.0, offsets.

### 6.13 Auto-digitize pipeline (kasnak-image + kasnak-stitch)
1. **Prepare:** load, auto-crop, remove background (alpha or flood fill), denoise (edge-preserving blur).
2. **Color reduction:** k-means in Lab color space to N colors (auto-pick N by elbow / user slider); merge near-identical colors.
3. **Segmentation:** connected regions per color; remove specks below a minimum area (about 2 mm² at target size).
4. **Vectorize:** contour tracing (marching squares) and simplification (Douglas–Peucker + Bezier fitting).
5. **Classify regions:**
   - long and thin (skeleton width ≤ 7 mm, elongation high): **satin**;
   - large: **fill** (angle = region's principal axis + 45° or from the AI suggestion);
   - very thin lines: **run / bean**.
6. **Layering and order:** background regions first, details last; outlines after fills.
7. **Assign threads:** nearest thread in the chosen chart (CIEDE2000).
8. Output is **normal editable objects**: auto-digitize is a starting point, not a black box.
- Optional ML improvements (desktop, downloadable): segmentation model via `ort` (model license must be AGPL-compatible), and a vision LLM for per-region suggestions (§11).

### 6.14 Validation rules (warnings shown in UI)
- Design larger than the selected hoop.
- Satin wider than the split threshold (with "split" quick fix).
- Stitch density too high (local density heat-map).
- Stitches shorter than the minimum or longer than the maximum.
- Objects smaller than about 1 mm, which can't sew cleanly.
- Too many trims or color changes (suggest auto-sequence).

---

## 7. Machine formats

### 7.1 Priority list

| Priority | Format | Ecosystem | Read | Write | Notes |
|---|---|---|---|---|---|
| P0 | **VP3** | Pfaff / Husqvarna Viking | ✔ | ✔ | Dev machine (Pfaff Creative 1.5). Thread info embedded. |
| P0 | **DST** | Tajima / commercial universal | ✔ | ✔ | 512-byte header + 3-byte records, max 12.1 mm per record, no colors stored. |
| P0 | **PES / PEC** | Brother / Baby Lock | ✔ | ✔ | PEC block holds stitches, palette indices (fixed 64-color Brother palette), thumbnails. |
| P1 | **JEF** | Janome | ✔ | ✔ | Hoop code + Janome palette indices. |
| P1 | **EXP** | Melco / Bernina | ✔ | ✔ | 2-byte signed moves with an escape byte for commands. |
| P2 | **HUS / VIP** | Husqvarna Viking (older) | ✔ | later | Compressed stitch data. |
| P2 | **XXX** | Singer | ✔ | ✔ | |
| P2 | **PCS** | Pfaff (older) | ✔ | later | |
| P3 | SEW, SHV, KSM, DSB, DSZ, TAP, U01, 10O, CSD | various | read when requested | — | Driven by user demand. |

### 7.2 Format layer design
- `trait FormatReader { fn read(bytes) -> Result<StitchPattern> }`, `trait FormatWriter { fn write(&StitchPattern, &MachineProfile) -> Result<Vec<u8>> }`.
- `StitchPattern` = absolute stitch commands + thread list + metadata. It is the bridge between the engine and formats.
- Writers never assume: the **machine profile** decides trim encoding, color-change vs stop, maximum move, Y-axis flip, palette mapping (nearest color for fixed palettes) and hoop/centering.
- **Readers are fuzzed** (`cargo-fuzz`): files from the internet are untrusted input.

### 7.3 Machine profiles (`.kasmachine`, JSON)
```json
{
  "id": "pfaff-creative-1.5",
  "brand": "Pfaff",
  "model": "Creative 1.5",
  "formats": ["vp3"],
  "needles": 1,
  "trimmer": true,
  "color_change": "stop",
  "max_stitch_mm": 12.0,
  "min_stitch_mm": 0.3,
  "trim_threshold_mm": 2.0,
  "hoops": [ { "name": "TBD", "width_mm": 0, "height_mm": 0 } ]
}
```
- Starter profiles: generic DST (multi-needle), generic PES (Brother 4×4 / 5×7 / 6×10), generic JEF, generic EXP, generic VP3, **Pfaff Creative 1.5** (Master Hoop 240 × 150 included; 150 × 150 and 80 × 80 optional; 120 × 115 kept as a legacy size; Q-05 closed by D-92).
- **Built-in list (MA-01):** the built-in profiles are data, `crates/kasnak-core/data/machines.json` (the serde JSON of `MachineProfile`, embedded with `include_str!`), written by `node scripts/import-machines.mjs <research machines.json>` from the researched list of makers' public specifications (brand, model, class, formats, needles, heads, trimmer, stitch limits, speed, sewing field, hoops, cap, sources). The importer keeps the original profiles first and value for value (D-45, `kasnak-core/tests/machines.rs`) and validates every entry: a known class, formats Kasnak writes, numbers in range, hoops inside the field, unique ids. Optional profile fields `class` (home, home-multi, commercial, industrial), `heads`, `speed` (stitches per minute), `cap`, `sources` default to empty, so older `.kasmachine` files and designs load unchanged. The actual field names are those of `docs/formats/kas.schema.json` (`MachineProfile`); the example above predates them.

### 7.4 How we learn and verify formats (clean room)
- Learn from public documentation and open-source format libraries (pyembroidery, libembroidery), **reading for understanding only**. Our implementation is written from scratch (D-12).
- **Cross-check oracle in CI:** a dev-only script reads our output files with pyembroidery and compares stitches, colors and commands to what we wrote. It is not shipped and not linked into Kasnak.
- **Golden tests:** a corpus of sample files with expected parse results; write → read round-trips must be lossless (within 0.1 mm).
- **Machine acceptance:** at least one real-machine check per P0 format before 1.0 (community testers; Pfaff Creative 1.5 for VP3).

---

## 8. Native file formats

### 8.1 `.kas`: Kasnak design file
- **Container:** zip (deflate).
  ```
  design.kas
  ├─ manifest.json        # { "format": "kasnak-design", "version": 1, "app": "kasnak 0.x", "created": ... }
  ├─ design.json          # the Design model (§5.3)
  ├─ preview.png          # thumbnail for file browsers / OS previews
  ├─ assets/              # images (by content hash), embedded font subsets
  └─ cache/stitches.bin   # OPTIONAL: cached stitch stream (ignored if stale)
  ```
- **Versioning:** `manifest.version` is an integer. Loaders run migrations `v1 → v2 → ...`. Unknown fields are preserved on save (forward compatibility).
- **Schema:** published as JSON Schema in `docs/formats/kas.schema.json`; documented in `docs/formats/kas.md`.
- **Never stored in .kas:** API keys, personal settings, absolute file paths.

### 8.2 Other Kasnak files
| Extension | Content | Format |
|---|---|---|
| `.kasfont` | Embroidery font: glyph objects + metrics + kerning + recommended size range | zip + JSON |
| `.kasthreads` | Thread chart: brand, code, name, RGB, (optional) Lab, weight | JSON |
| `.kasfabric` | Fabric profile (§12.2) | JSON |
| `.kasmachine` | Machine profile (§7.3) | JSON |

---

## 9. Desktop application (UX)

### 9.1 Layout
```
┌──────────────────────────────────────────────────────────────────────────┐
│ Menu / top bar: file · undo/redo · machine & hoop · fabric · AI · export │
├──────┬────────────────────────────────────────────────────┬──────────────┤
│Tools │                                                    │ Properties   │
│ ↖ ✎  │                Canvas with hoop                    │ (selected    │
│ ▭ ◯  │        (design view / stitch view / realistic)     │  object's    │
│ T 🖼 │                                                    │  stitch type,│
│ ✨AI │                                                    │  settings,   │
│      │                                                    │  live)       │
├──────┴────────────────────────────────────────────────────┤──────────────┤
│ Sequence / color film (objects in sewing order)           │ AI assistant │
├───────────────────────────────────────────────────────────┴──────────────┤
│ Status: size · stitches · colors · trims · est. time · warnings          │
└──────────────────────────────────────────────────────────────────────────┘
```

### 9.2 Core user journeys (acceptance tests for the UX)
1. **Image to embroidery:** open logo PNG → "Make embroidery" → pick size, fabric, machine → auto-digitize → tweak a region's stitch type → export VP3.
2. **Text:** add text → choose font → arc baseline → set height → export PES.
3. **Draw:** draw shape → choose fill → change angle with a handle on canvas → add satin border → export DST.
4. **Convert:** open a DST from the internet → view → recolor threads → export JEF.
5. **Ask AI:** "make the leaves satin and make the text bolder" → preview diff → apply (one undo step).

### 9.3 UX rules
- First launch: pick machine (or "I don't know"), pick language, show three starter templates; then the beginner lessons are offered once, in a card that never blocks the work (D-119).
- Every stitch setting shows the live result on canvas while dragging.
- Advanced settings live behind an "Advanced" disclosure.
- Keyboard shortcuts for everything; command palette (Ctrl/Cmd+K).
- Dark/light theme; UI scaling; colorblind-safe warnings (icons, not only colors).
- Stitch-only (imported machine) designs: move/rotate/recolor freely. Scaling beyond ±10 % warns that quality may drop.

### 9.4 Desktop-specific
- OS file associations for `.kas` (and optional for machine formats); OS thumbnails via `preview.png` [Post].
- Autosave every 60 s plus crash recovery.
- Installers: Windows (MSI/NSIS), macOS (DMG, notarised), Linux (AppImage, .deb; Flatpak later).
- Auto-update via Tauri updater (signed releases): done on Windows (D-68).

---

## 10. Kasnak Web (lite edition)

- **Same UI code** (`packages/ui`) with a **feature-flag file** (`features.web.ts`).
- Engine compiled to **WASM**, running in a Web Worker. **No server**: hosted as static files (e.g., kasnak.org/app), works offline as a PWA.
- **Included:**
  - open, view and convert all readable machine formats;
  - basic shapes and pen tool;
  - run, satin (rails) and tatami fill;
  - text with bundled `.kasfont` fonts on straight/arc baselines;
  - flat stitch view and simulator;
  - export of P0/P1 formats;
  - save/open `.kas` (download/upload).
- **Not included (desktop only):**
  - AI features and auto-digitize;
  - TTF conversion;
  - advanced stitch types (contour/spiral, split satin, applique);
  - realistic rendering;
  - production sheet PDF;
  - fabric profiles editing.
- **Limits** (tunable): design ≤ 30,000 stitches, ≤ 50 objects.
- A clear **"Get the desktop app (free)"** call to action.
- Honest note: because the code is AGPL, anyone could build a web version without the limits. The limits are a product choice to keep the web edition light and point people to the desktop app. They are not copy protection.

---

## 11. AI subsystem

### 11.1 Providers
- One Rust trait with capabilities:
  ```rust
  trait AiProvider {
      fn id(&self) -> &str;
      fn capabilities(&self) -> Caps;            // chat, vision, tool_calling, image_gen
      async fn chat(&self, req: ChatRequest) -> Result<ChatResponse>;  // supports tools + images
      async fn list_models(&self) -> Result<Vec<ModelInfo>>;
  }
  ```
- Implementations:
  1. **OpenAI-compatible:** covers OpenAI, **Ollama**, **LM Studio**, llama.cpp server, vLLM, OpenRouter. The user enters a base URL, optional key and model.
  2. **Anthropic** (Claude).
  3. **Google** (Gemini).
- Settings UI: add provider → test connection → pick default model per capability (chat, vision).
- **API keys stored in the OS keychain** (`keyring`), never in `.kas` files or plain config.

### 11.2 Features
| Feature | Needs | How |
|---|---|---|
| Auto-digitize | nothing (local CV) | §6.13 pipeline |
| Smart suggestions per region | vision model (optional) | send the region crop + our classification; the model returns stitch type, angle, order hints as JSON |
| Assistant chat | chat model with tool calling | model calls **Kasnak tools** (below); changes shown as a preview diff; the user applies; one undo step |
| Thread matching from a photo | nothing (color science) | CIEDE2000 against thread charts |
| Explain warnings / teach | chat model | context = selected object + warnings |
| Text-to-design | image-generation provider | [Post]: generate image, then auto-digitize |

### 11.3 Assistant tools (typed, same as the Command layer)
`list_objects`, `get_object`, `select`, `set_stitch_type`, `set_params`, `set_thread`, `reorder`, `add_text`, `add_shape`, `transform`, `auto_sequence`, `run_validation`, `render_preview` (returns an image for vision models).
- Tools are JSON-schema described. The engine validates every call. Invalid calls are returned to the model as errors.

### 11.4 Privacy and safety
- Local providers are clearly marked "on this computer".
- Before sending any image or design to a **cloud** provider, show a one-time consent per provider.
- Show token or cost information when the provider returns it.
- No AI call ever happens without a user action.

---

## 12. Threads, fabrics, hoops

### 12.1 Thread charts
- Ship popular brands as `.kasthreads` (Madeira, Isacord, Robison-Anton, Sulky, Gunold, Floriani, Brother, Janome, Pfaff/Husqvarna, Marathon, ...).
- **Sources: manufacturers' public color cards and community contributions only.** Never copy thread data files from other software installations (clean room, §15.4).
- Matching: convert to CIELAB and use CIEDE2000 distance.

### 12.2 Fabric profiles (`.kasfabric`)
Each profile modifies defaults:

| Fabric | Density | Pull comp | Underlay | Notes |
|---|---|---|---|---|
| Woven cotton | ×1.0 | +0.0 | standard | baseline |
| Denim / canvas / twill | ×1.0 | +0.0 | standard | |
| Piqué (polo) | ×0.95 | +0.1 | + edge run | |
| Jersey / T-shirt knit | ×0.9 | +0.2 | strong (edge + zig-zag / tatami) | cut-away stabiliser |
| Fleece | ×0.9 | +0.2 | strong | |
| Towel / terry | ×0.9 | +0.2 | tatami underlay | water-soluble topping |
| Felt | ×1.0 | +0.05 | light | |
| Leather / vinyl | ×0.8 | +0.0 | light | longer stitches, fewer perforations |
| Cap (structured) | ×1.0 | +0.15 | standard | centre-out sequencing |

(Values are placeholders until Phase 9.)

### 12.3 Hoops
- Defined in machine profiles. The canvas shows the hoop and its sewable area.
- Multi-hooping / split designs: [Post].

---

## 13. Quality, testing and performance

### 13.1 Automated testing
- **Unit tests** per crate; **property tests** (`proptest`) for geometry (offsets stay valid, resampling keeps corners, booleans are closed).
- **Golden tests:** formats (§7.4) and stitch generators. Generated stitch streams are hashed and rendered to PNG; changes need explicit approval (snapshot review).
- **Fuzzing** of all format readers and `.kas` loading.
- **Benchmarks** (`criterion`) for generators and planning.
- **Frontend:** Vitest (logic), Playwright (UI journeys from §9.2).
- **CI (GitHub Actions):** Windows, macOS and Linux builds; `rustfmt`, `clippy -D warnings`, `cargo-deny` (licenses + advisories), tests, WASM build, frontend lint/tests.

### 13.2 Performance targets
| Scenario | Target |
|---|---|
| Regenerate one object (≤ 20k stitches) | < 50 ms |
| Regenerate full design (100k stitches) | < 500 ms (parallel) |
| Canvas | 60 fps at 300k stitches |
| Open `.kas` (typical) | < 300 ms |
| App cold start | < 2 s |
| Web lite first load | < 3 MB WASM (gzipped); fonts load alongside as cached files (D-63) |

### 13.2b Quality bar: equal to or better than the reference suite (D-47)
Every tool in `docs/tools-catalogue.md` ships only when it is **at least as good as the professional
reference suite** (the owner's daily tool) on four axes, checked by the PM before commit and by a
benchmark pass before each release:

| Axis | How it is measured | Pass |
|---|---|---|
| Sew-out quality | Stitch metrics of reference designs the owner made with the suite (private files, never committed; only derived numbers go to `docs/quality/reference-metrics.md`): density per D-33, stitch lengths, satin spacing vs column width, underlay, lock stitches, short stitches, corners, travel runs | Kasnak's defaults within the reference range, or a documented reason why ours is better |
| Production efficiency | Trims, jumps, colour changes, total stitches and estimated sewing time for the same artwork | ≤ the reference (fewer trims and stitches for equal coverage) |
| Responsiveness | Budgets of §13.2 plus: live preview of an edited object < 100 ms; tool drags at 60 fps with no main-thread task > 50 ms on a 50k-stitch design; image dialog colour preview < 150 ms | Measured in release builds (desktop) and the web build |
| Workflow | Steps for the task, live preview instead of dialogs, one undo step, palette + shortcut + MCP tool, EN/TR | Fewer or equal steps than the reference for the same result; every documented option of the reference has an equivalent |

### 13.3 Sew-out tuning (Phase 9, at the end)
- **Test design** for the Pfaff Creative 1.5 (`tests/sewout/`, built by `build.mjs`, one hooping of 240 × 150 mm): steps of satin and fill density, satin width, pull compensation and underlay direction (D-48), a fill with a hole (D-103), a radial fill, lettering at 5, 8 and 14 mm, run and outline lettering (D-64), and a small second file without cut commands (does the machine cut by itself at long moves and colour changes?). `checklist.pdf` says what to look at. Not covered: aligning two hoopings.
- Sew on the main fabrics (§12.2), photograph, score, adjust defaults and fabric profiles.
- Testers: maintainer (Pfaff Creative 1.5, optional) + community volunteers with other machines.
- **Optional early smoke test** (Phase 1): load one simple VP3 on the Pfaff to confirm the machine accepts our file. It is not tuning, just format acceptance.

---

## 14. Roadmap

Each phase ends when its **exit criteria** are met. Phases can overlap slightly, but exit criteria are not skipped.

| Phase | Name | Main deliverables | Exit criteria |
|---|---|---|---|
| **0** | Foundations | Repo + workspace skeleton, LICENSE, README, CONTRIBUTING, CI on 3 OSes, coding standards, `cargo-deny`, issue templates | CI green on an empty workspace; contributors can build in one command |
| **1** | Stitch model + formats | `StitchPattern`, machine profiles, **DST/VP3/PES** read+write, `kasnak convert` CLI, pyembroidery cross-check, fuzzing | Round-trip tests pass; files open in third-party viewers; (optional) VP3 accepted by the Pfaff |
| **2** | Geometry + generators | `kasnak-geom`; run, bean, satin (rails), tatami fill with routing, contour fill; `kasnak stitch in.svg -o out.vp3`; PNG preview | Sample SVG set produces clean, sewable files; golden tests in place |
| **3** | Effects + planning | Underlay, pull comp, short stitches, long/short handling, lock stitches, entry/exit, travel/jump/trim, auto-sequence, validation rules | Validation passes on the sample set; trims/jumps within targets |
| **4** | Desktop app shell | Tauri + React app, EngineApi (binary IPC), WebGL2 stitch renderer, open/save `.kas`, SVG/image import, properties panel with live regeneration, undo/redo, export dialog | Journeys 3 and 4 (§9.2) work end to end |
| **5** | Editing tools | Pen + node editing, shapes, booleans, transforms, groups, sequence list, thread charts, palettes, machine and hoop picker, applique, JEF/EXP formats | Users can digitize a multi-object design by hand |
| **6** | Lettering | `kasnak-text`, `.kasfont` format + editor workflow, 5–10 starter fonts (OFL sources), TTF conversion, baselines | Journey 2 works; text at 6 mm+ looks clean in preview |
| **7** | Auto-digitize + AI | Image pipeline (§6.13), AI providers (OpenAI-compatible incl. Ollama/LM Studio, Anthropic, Gemini), keychain, assistant with tools, vision suggestions | Journeys 1 and 5 work with a cloud and a local provider |
| **8** | Realism + output | Realistic renderer, simulator, time estimate, production sheet PDF, quality heat-map | Visual QA sign-off |
| **9** | Tuning + fabrics | Swatch designs, sew-outs, default and fabric-profile tuning, machine profile verification (P0 formats on real machines) | Defaults updated from test results; P0 formats verified on real machines |
| **10** | Kasnak Web | WASM build, worker engine, feature flags, PWA, static hosting | Web lite passes its journeys; bundle within target |
| **11** | Release 1.0 | Installers, signing, auto-update, docs site, Turkish translation, website, sample library | Public 1.0 release |

---

## 15. Project management and community

### 15.1 Repository and workflow
- GitHub organisation **`kasnak`**, main repo `kasnak/kasnak`.
- Trunk-based development: short-lived branches, PR review, squash merge.
- Conventional Commits; Semantic Versioning; `CHANGELOG.md` generated from commits.
- **DCO sign-off** (`Signed-off-by`) on commits: the usual lightweight way for GPL-family projects to confirm contributors have the right to submit code.
- GitHub Projects board per phase; issue labels: `engine`, `formats`, `ui`, `ai`, `web`, `good first issue`, `needs-sewout`.

### 15.2 Documentation
- `docs/architecture.md`, `docs/algorithms/*.md` (one per generator), `docs/formats/*.md`, `docs/contributing/*.md`.
- User docs site (later): getting started, digitizing basics, machine guides.

### 15.3 Releases
- Pre-1.0: `0.x` releases at the end of Phases 4, 6, 7 and 8 for early testers.
- Signing: Windows (e.g., SignPath for open source, or a certificate) and macOS notarisation (Apple Developer ID). See Q-04.

### 15.4 Clean-room rules
1. Do **not** copy code, data, assets or file contents from proprietary embroidery software or its installation folders (including thread charts, fonts, templates, help files, samples).
2. Ink/Stitch (GPL) and format libraries (pyembroidery, libembroidery) may be **read to understand concepts**. Write our own implementation without copying code (project decision D-12).
3. Brand and format names are used only descriptively ("exports to Brother PES").
4. Fonts: only fonts whose license allows conversion and redistribution (e.g., SIL OFL). User-supplied fonts are converted locally and never redistributed.
5. Every PR template includes a checkbox confirming these rules.

### 15.5 Privacy
- No telemetry. app.kasnak.org and kasnak.org count visits, without cookies (D-111). Optional, opt-in crash reports may come later (Q-06).

---

## 16. Risks and mitigations

| Risk | Impact | Mitigation |
|---|---|---|
| Stitch quality below commercial tools | Users leave | Strong defaults, fabric profiles, validation warnings, community sew-out program (Phase 9) |
| Format variants rejected by some machines | Broken exports | Conservative writers, machine profiles, cross-check oracle, community machine-test reports |
| Fill routing complexity (visible travel, too many trims) | Ugly results | Dedicated algorithm docs, golden visual tests, fallback to trims when travel would show |
| Performance on big designs | Laggy UI | Per-object caching, parallel regeneration, binary IPC, worker threads, benchmarks in CI |
| Scope creep | Never ship | Non-goals (§1.4), phase exit criteria, [Post] tags |
| Font licensing | Legal issues | OFL-only bundled fonts, local conversion of user fonts |
| Clean-room contamination | Legal and ethical issues | §15.4 rules, PR checklist, review |
| AI provider changes / costs | Broken features | Provider abstraction, OpenAI-compatible baseline, local-first option |
| Maintainer bandwidth | Slow progress | Good docs, `good first issue` labels, modular crates |
| Web lite limits easily removed (AGPL) | None really | Accepted by design; limits are a product choice, not protection |

---

## 17. Open questions

| ID | Question | Needed by |
|---|---|---|
| Q-01 | ~~License text~~ **Closed 2026-10-17: GPL-3.0-or-later**; changed 2026-12-12 to **AGPL-3.0-or-later** (D-02; Cargo.toml, package.json, README). | Phase 0 |
| Q-02 | ~~Confirm React~~ **Closed 2026-10-17: React** (D-24). | Phase 4 |
| Q-03 | Register `kasnak.org` (and/or `.app`) and create the GitHub org `kasnak` | Soon (names can be taken) |
| Q-04 | Code signing for Windows/macOS: which route and budget? | Phase 11 |
| Q-05 | ~~Pfaff Creative 1.5 hoops~~ **Closed 2026-12-13** by D-92 (Master Hoop 240 × 150 included; All Fabric Hoop II 150 × 150 and Petite Square 80 × 80 optional; VP3). | Phase 1 |
| Q-06 | Opt-in crash reporting: yes/no, and which service (self-hosted?) | Phase 11 |
| Q-07 | Which open ML segmentation model (license must be AGPL-compatible), and how it is downloaded | Phase 7 |
| Q-08 | ~~Web lite limits~~ **Closed 2026-10-17** (D-23). | Phase 10 |
| Q-09 | Logo and visual identity | Phase 4 |
| Q-10 | Optional trademark check for "Kasnak" (TÜRKPATENT / EUIPO) | Before 1.0 |

---

## 18. Glossary

| Term | Meaning |
|---|---|
| **Applique** | Fabric piece sewn onto the base fabric: placement line, tack-down, cover stitch. |
| **Bean stitch** | Run sewn forward–back–forward for a bold line. |
| **Bobbin** | Lower thread spool; locks each stitch from below. |
| **Color change / Stop** | Command to switch thread (needle select on multi-needle, pause on home machines). |
| **Column** | Area between two rails filled with satin stitches. |
| **Density / spacing** | Distance between parallel rows of stitches. |
| **Digitizing** | Turning artwork into embroidery objects and stitches. |
| **Entry / exit point** | Where an object's stitching starts and ends. |
| **Fill / tatami** | Area filled with rows of running stitches, staggered to look uniform. |
| **Hoop (kasnak)** | Frame that holds fabric taut on the machine. |
| **Jump** | Move without stitching. |
| **Lock stitch (tie-in/off)** | Tiny stitches securing thread at start/end. |
| **Pull / push compensation** | Geometric correction for fabric distortion. |
| **Rail / rung** | Side curves of a satin column / lines pairing points across the rails. |
| **Run (running stitch)** | Line of stitches along a path. |
| **Satin** | Zig-zag stitches across a narrow column. |
| **Short stitches** | Shortened stitches on the inside of tight curves. |
| **Stabiliser (backing) / topping** | Material under / over the fabric to support stitching. |
| **Stagger** | Row-to-row offset of needle positions in fills. |
| **Travel run** | Hidden running stitches used to move between areas without trimming. |
| **Trim** | Thread cut command. |
| **Underlay** | Foundation stitches sewn before the visible stitches. |

---

## 19. Change log

| Date | Version | Change |
|---|---|---|
| 2026-10-17 | 0.1 | Initial master plan: decisions D-01…D-14, architecture, algorithms, formats, AI, roadmap. |
| 2026-10-17 | 0.2 | PM kickoff of the full build: D-15…D-25 added; Q-01, Q-02, Q-08 closed; contracts extended (EngineApi TS, AI API, built-in font, satin line). |
| 2026-10-17 | 0.3 | First working build. Owner requests added during the build: angle control for all area stitches (D-28), reverse-engineering material handled clean-room (D-29, D-34), MCP (D-32), density convention from a professional reference (D-33), OS thumbnails (D-35), tracing image (D-36), product preview (D-37), UX team (D-38), tabs (D-39); requirements from the industry-workflow review (§4.1b); tool-parity plan (docs/tools-parity.md). |
| 2026-10-18 | 0.4 | Hidden travel (D-40), sewing simulation (D-41). Full tool catalogue adopted (D-42, `docs/tools-catalogue.md`) with the K1/K2 contracts: groups and guides (D-43), user hoops and fabrics (D-44), new stitch parameters and kinds with stable old designs (D-45), geometry / image / density calls (D-46). Non-goals extended (beads, cording, print + embroidery). |
| 2026-10-19 | 0.5 | Waves K1, K2 and K3 of the tool catalogue shipped (210 of 293 tools available). Quality bar (D-47) with measured reference metrics; defaults v2 tuned to them (D-48) and verified by a benchmark (`docs/quality/reference-metrics.md` §11–12: new designs equal or better than the reference on production and sew-out measures); colorways (D-49), Rust PDF reports (D-50), user thread charts (D-51), desktop design library (D-52), full "update to current defaults" (D-53). |
| 2026-10-19 | 0.6 | Waves K4/K5 phase A: lettering effects, 10 built-in fonts and a font converter, envelopes, guides, team names, multi-hooping with basting and registration marks, linked copies, branching / redwork, pins, motifs and patterned fills, lace lattice (D-54…D-62). Adapters, AI tools and phase B deferred. |
| 2026-10-25 | 0.7 | Waves K4/K5 complete: desktop and web adapters, AI / MCP tools (35), decorative UI (phase B), original element library with frames and monogram designer, web personalisation mode, appliqué fabric in every render, hooping order sheet. Benchmark against the reference (§13 of the metrics) and fixes: defaults version 4 and Outline lettering (D-64). Web WASM back under budget (D-63). 257 of 293 catalogue tools available. |
| 2026-10-27 | 0.8 | Owner feedback on the first installed build: product versions and build stamp (D-65, Kasnak 0.2.0), new workspace layout with the function panel, per-machine Windows installer. |
| 2026-12-12 | 0.9 | Comparison with the new open-source app Zigzag; wave Z (D-66): issues with fixes, check limits, measurement and census, Connect, Simplify, swatches, satin options, smart guides, more fonts; head-to-head benchmark. |
| 2026-12-12 | 0.10 | In-app updates for the desktop app (D-68), Kasnak 0.3.1. |
| 2026-12-12 | 0.11 | Interface redesign: a rebuilt design system and three interface styles the user picks in Settings (D-69), Kasnak 0.4.0. |
| 2026-12-12 | 0.12 | The installer updates an installed Kasnak in place (D-70), Kasnak 0.4.1. |
| 2026-12-12 | 0.13 | Kasnak's own title bar with the tabs, "Open containing folder" on a tab (D-71), Kasnak 0.4.2. |
| 2026-12-12 | 0.14 | Interface polish: thread swatch always visible, slim scrollbars, sewing order fits its cards, floating library (D-72), Kasnak 0.4.3. |
| 2026-12-12 | 0.15 | AGPL-3.0-or-later (D-02); recent designs in the library (D-73); accounts / sync proposal (D-74); Brother machine sending opened to contributors (D-75); Linux builds, Mac and iPad plan (D-76); one look for every panel and popup (D-77); tartan and multicolour satin (D-78). Kasnak 0.5.0. |
| 2026-12-12 | 0.16 | Right click = curve point in every point-placing tool (D-79); thread-layer cap for auto-digitize and "Skip hidden edge runs" (D-80). Kasnak 0.6.0. |
| 2026-12-13 | 0.17 | Thread-layer cap at 6, no purple in the density view: trims hidden fill, moves locks out of hot cells, splits end turns, keeps the best round (D-81). Final look view on fabric and garments (D-82). Quick actions above the selection (D-83). Export several formats at once (D-84). Brushes (D-85). Shaping tools (D-86). Crash logs (D-87). Ripple fill and Break into columns (D-88). Installer choice (D-89). Image-to-design colours (D-90). Less visible travel, defaults v6 (D-91). Machine list and custom hoops (D-92). Hidden stitching off by default, thread-stack fix (D-93). Colour grouping and lettering / fill checks (D-94). Comments on the canvas (D-95). Kasnak 0.7.0. Final look shows the finished piece (D-96), Kasnak 0.7.1. Colour-block hide / lock, ruler gear and centimetres (D-97), Kasnak 0.7.2. Public update feed (D-98), Kasnak 0.7.3. Installer maintenance and Finish pages (D-99), Kasnak 0.7.4. Updates without the installer, Mac / Linux updates, parallel release builds (D-100), Kasnak 0.7.5. |
