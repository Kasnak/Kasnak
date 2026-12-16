# Tools catalogue: professional digitizing suite → Kasnak

Owner request (2026-10-18): Kasnak should offer almost every tool that a professional commercial
digitizing suite offers, **modernised and in Kasnak's own design**. This catalogue lists the
user-facing functions such a suite has, what Kasnak has today, and how Kasnak would do each one
better. It extends (and can replace) the shorter [tools-parity.md](tools-parity.md) (whose T1 items —
tracing image, click-to-digitize, closed/open shape tools, manual stitch and appliqué tools, holes,
skew, EMB preview — have shipped since it was written).

**Clean room (PLAN.md D-12, D-29, §15.4).** The inventory comes from the vendor's **public** user
documentation and product pages (see [§4 Sources](#4-sources)), read as a user would. Everything
here is written in our own words; function names are generic descriptions, not product or tool
trademarks. The "Also known as" column only uses common industry terms. No reverse-engineering
material was used.

Status updated 2026-10-25 after waves K1–K5 (commits up to `61a3670`).

**Legend**

| Column | Values |
|---|---|
| Kasnak today | ✅ available · 🟡 partial · ❌ missing · ⛔ non-goal (PLAN §1.4, D-30) · "WIP" = being built now (sewing simulator D-41, better closed/open shape tracing, full Reshape tool) — not counted as missing and not put in a wave |
| Effort (remaining work) | **S** one team, about a week, no shared-model change · **M** one to three weeks, or two teams, or a small additive contract change · **L** several teams or weeks, a new model concept, or research/tuning · — nothing left to do |
| Value | for home hobbyists and small shops: **H** high · **M** medium · **L** low |
| Team | `stitch`, `engine` (engine + plan), `image`, `text`, `formats` (incl. threads), `io` (files, SVG, reports), `ui`, `desktop`, `web`, `renderer`, `ai` (per docs/TEAM.md) |

Modernisation principles used in the proposals: live preview on canvas instead of dialogs, smart
defaults with an *Advanced* disclosure, every action in the command palette and as a shortcut,
every change one undo step, every command also an MCP / assistant tool (D-32), touch- and
pen-friendly handles, the same feature in Kasnak Web where the lite limits allow (D-23).

---

## 1. Inventory

### 1.1 Canvas & view

| ID | Function | Also known as | What it does for the user | Kasnak today | Modern Kasnak proposal | Effort | Value | Team |
|---|---|---|---|---|---|---|---|---|
| CV-01 | Zoom & pan (fit, selection, 100 %, previous view) | — | Moves around the design and checks detail at real size. | ✅ wave K1 | Add "previous view" (Alt+←) and zoom-to-hoop; pinch-rotate on touch | S | M | ui |
| CV-02 | Overview / navigator | mini-map | Small thumbnail of the whole design for quick panning while zoomed in. | ✅ wave K1 | Auto-hiding mini-map in a canvas corner, drag the frame to pan | S | L | ui |
| CV-03 | Rulers | — | Shows positions and sizes along the canvas edges. | ✅ View ▸ Rulers | Drag guides out of the rulers (CV-05) | S | M | ui |
| CV-04 | Grid with major / minor spacing | — | Helps place and size objects precisely. | ✅ wave K1 | User spacing (mm or inch) with major/minor lines; grid origin at hoop centre | S | M | ui |
| CV-05 | Guides | — | Straight helper lines to align objects to. | ✅ wave K1 | Drag from rulers, double-click to type a position, centre guides by default; saved in the design | S | M | ui |
| CV-06 | Snapping (grid, guides, objects, nodes) | — | Makes points land exactly on grid, guides or other objects. | ✅ wave K1 | Magnetic snap with visual hints (node, centre, edge, guide), toggles in the options chip, hold Alt to bypass | M | H | ui |
| CV-07 | Measurement units mm / inch | — | Works in the units the user thinks in. | ✅ wave K1 | Unit preference (mm, inch decimals or fractions) in every field; engine stays mm (D-11) | S | H | ui |
| CV-08 | Measure distance and angle | — | Measures between two points on screen. | ✅ Measure tool (M) | Hover readout of stitch length / column width under the cursor | S | M | ui |
| CV-09 | Stitch view and realistic thread view | 3D view | Shows the design as plain stitches or as it will look sewn. | ✅ wave K2 | Thread-width-aware flat view (UX F16); slight tilt for raised effects later | M | H | renderer |
| CV-10 | Display filters (stitches, outlines only, needle points, connectors, function markers) | — | Shows or hides parts of the display to inspect a design. | ✅ wave K1 | One "Show" popover: stitches · outlines · needle points · connectors · trim/stop markers, per tab | S | M | ui, renderer |
| CV-11 | View one colour / hide the others | — | Isolates a colour to check or resequence it. | ✅ wave K1 | Click a colour block in the sewing-order film to solo it (others dimmed), Alt-click hides | S | H | ui |
| CV-12 | True-size display (screen calibration) | — | Makes 100 % zoom match real millimetres on the monitor. | ✅ wave K1 | One-time calibration with a bank card held to the screen | S | M | ui |
| CV-13 | Fabric / background colour | — | Previews thread contrast on the real fabric colour. | ✅ View ▸ Fabric colour | Tie the fabric colour to colorways (CO-08) | S | M | ui |
| CV-14 | Tracing image display (dim, show, lock) | backdrop | Shows the artwork under the design while digitizing. | ✅ Tracing image (D-36) | Several tracing images; "fade while drawing" shortcut | S | M | ui |
| CV-15 | Hoop and sewing field display | — | Shows where the machine can sew. | ✅ hoop frame, dashed field, out-of-field stitches red | — | — | H | — |
| CV-16 | Product / garment backdrop in the design window | mock-up underlay | Digitizes directly on a picture of the garment. | ✅ wave K1 | Optional garment underlay in the canvas using the same artwork | M | M | ui |
| CV-17 | Split view / two views of one design | — | Shows detail and overview, or flat and realistic, at once. | ❌ (tabs exist, D-39; not built in K5) | Optional second viewport or side-by-side tabs | M | L | ui |
| CV-18 | Several designs open at once | tabs | Works on more than one design and copies between them. | ✅ Tabs (D-39) | — | — | M | — |
| CV-19 | Sew-out simulation | sew-out simulator | Plays the stitching on screen like the machine. | ✅ (D-41 simulator / tracing / Reshape) | (in progress) | — | H | ui, renderer |
| CV-20 | Travel through the sequence by stitch / object / colour / trim / stop | — | Steps through the stitch order to find problems. | ✅ (D-41 simulator / tracing / Reshape) | (in progress); include "by trim / by stop" and "centre on needle" | — | M | ui |
| CV-21 | Design information (size, stitches, colours, trims, time) | — | Summarises the design for pricing and planning. | ✅ wave K3 | Add thread length per colour (CO-13) | S | H | ui |
| CV-22 | Quality checks / design integrity | — | Warns about problems before sewing. | ✅ wave K1 | A one-click fix on every warning (split, auto-sequence, remove tiny, fit hoop) | S | H | ui, engine |
| CV-23 | Density map | — | Shows where stitching piles up too thick. | ✅ wave K2 | Heat-map overlay from the engine's coverage grid; hover shows layer count | M | H | engine, renderer |

### 1.2 Selection & editing

| ID | Function | Also known as | What it does for the user | Kasnak today | Modern Kasnak proposal | Effort | Value | Team |
|---|---|---|---|---|---|---|---|---|
| SE-01 | Click, Shift-click, marquee, select all / none | — | Picks the objects to work on. | ✅ Select tool (V), Ctrl+A, Esc | Long-press on touch adds to the selection | S | H | ui |
| SE-02 | Lasso and line-crossing selection | — | Selects irregular groups or everything a line crosses. | ✅ wave K1 | Alt-drag = freehand lasso, Ctrl+Alt-drag = crossing line; works with pen and touch | S | M | ui |
| SE-03 | Select same colour / same stitch type | — | Selects all similar objects in one step. | ✅ wave K1 | "Select same → colour / stitch type / size" in context menu, palette and MCP | S | H | ui |
| SE-04 | Select the object underneath | — | Reaches objects hidden below others. | ✅ wave K1 | Alt-click cycles through stacked objects with a small chooser | S | M | ui |
| SE-05 | Select next / previous in sewing order | — | Walks the design object by object. | ✅ wave K1 | Tab / Shift+Tab walk the order; with Shift held they extend the selection | S | M | ui |
| SE-06 | Cut, copy, paste, paste in place, between designs | — | Moves and reuses objects with their threads. | ✅ clipboard with thread merge (D-39) | — | — | H | — |
| SE-07 | Paste options (after the selected object, at the needle position) | — | Controls where pasted objects go in the sewing order. | ✅ wave K1 | Paste right after the selected object by default; "paste at simulator needle" | S | M | ui |
| SE-08 | Duplicate, duplicate with offset | step and repeat | Makes copies quickly. | ✅ wave K1 | Remember the last offset and repeat it (step-and-repeat) | S | M | ui |
| SE-09 | Undo / redo | — | Reverts any change, including AI changes. | ✅ wave K1 | History panel with jump-to-step and preview | S | M | ui |
| SE-10 | Lock / hide objects; unlock all, show all | — | Protects finished parts and declutters. | ✅ wave K1 | Bulk "unlock all", "show all", "hide unselected" | S | M | ui |
| SE-11 | Nudge with arrow keys | — | Moves objects by small exact steps. | ✅ 0.5 / 5 mm | — | — | M | — |
| SE-12 | Object properties with live preview | — | Changes stitch settings and sees the result at once. | ✅ Properties panel, Advanced disclosure | — | — | H | — |
| SE-13 | Copy stitch settings to other objects | — | Makes many objects sew the same way. | ✅ wave K1 | "Copy / paste stitch settings" (Ctrl+Alt+C / V) and a settings eyedropper | S | H | ui |
| SE-14 | Edit many objects at once | — | Changes a setting on a whole selection. | ✅ wave K1 | Every common parameter with a "mixed" indicator | S | M | ui |

### 1.3 Digitizing input tools

| ID | Function | Also known as | What it does for the user | Kasnak today | Modern Kasnak proposal | Effort | Value | Team |
|---|---|---|---|---|---|---|---|---|
| IN-01 | Preset shapes (rectangle, ellipse, polygon, star) | — | Draws common shapes instantly. | ✅ R / E / polygon / star | — | — | H | — |
| IN-02 | Rounded rectangle with per-corner radius | — | Makes badge and patch shapes. | ✅ wave K1 | Corner-radius handles (drag one = all, Alt = one corner); radius baked into the path | S | M | ui |
| IN-03 | Ring (circle or oval band) | — | Makes circular borders in one step. | ✅ wave K1 | Ring tool: drag the outer size, drag again for the band width → satin ring column | S | M | ui |
| IN-04 | Pen (Bézier), freehand, line | — | Draws free shapes and lines. | ✅ P / F / L | — | — | H | — |
| IN-05 | Point-by-point shapes (click = corner, right click = curve) | — | Traces artwork quickly with corners and curves. | ✅ (D-41 simulator / tracing / Reshape) | (in progress) | — | H | ui |
| IN-06 | Turning satin column from two rails | column digitizing | Draws columns of varying width whose stitches turn with the shape. | ✅ Satin column (C) | Rung editing is part of the Reshape tool (WIP) | — | H | — |
| IN-07 | Fixed-width column along a centre line | — | Draws even borders and strokes. | ✅ Satin line (S) | — | — | H | — |
| IN-08 | Filled shape with holes, one stitch angle | — | Fills an area with cut-outs. | ✅ Fill with holes (O) | — | — | H | — |
| IN-09 | Filled shape with turning stitches and several angle lines | — | Fills a curved area whose stitch direction changes along it. | ✅ wave K2 | Draw angle lines across any closed fill/satin; the engine blends between them; live | M | H | stitch, ui |
| IN-10 | Run / triple run digitizing | — | Places detail and outline lines. | ✅ line tools + New lines = running / triple run | — | — | H | — |
| IN-11 | Repeat an outline (back or forward) | — | Sews a line again (reversed or same way) for a bolder line or to return to the start. | ✅ wave K2 | "Passes" and "direction" on run objects; return path hidden under the first pass | S | M | stitch |
| IN-12 | Manual stitches (single and triple) | — | Places needle points one by one. | ✅ wave K1 | Triple mode; edit points afterwards (Reshape, WIP) | S | L | ui |
| IN-13 | Continue digitizing from an object's end | — | Extends an existing line instead of starting a new object. | ✅ wave K1 | Drag from the end node of a selected open path with any line tool | S | M | ui |
| IN-14 | Close an open shape | — | Turns an open outline into a fillable shape. | ✅ wave K1 | Context menu "Close path" (straight or smooth); offers fill for the result | S | M | ui |
| IN-15 | Smooth / simplify curves | — | Removes jitter and extra nodes from traced or imported paths. | ✅ wave K1 | "Simplify" slider on any path with live node count | S | M | ui |
| IN-16 | Remove holes, fill holes | — | Deletes cut-outs or turns them into new objects. | ✅ wave K1 | "Remove holes" and "Fill hole as new object (exact or with overlap)" | S | M | ui, engine |
| IN-17 | Reshape nodes, rails, rungs, baselines and stitches | — | Edits any object's geometry after drawing. | ✅ (D-41 simulator / tracing / Reshape) | (in progress) | — | H | ui |
| IN-18 | Tracing image | backdrop | Places artwork under the design to trace. | ✅ Tracing image (D-36) | — | — | H | — |
| IN-19 | Click-to-digitize a colour area | — | Turns one clicked area of the artwork into a fill with holes. | ✅ Digitize region (desktop) | — | — | H | — |
| IN-20 | Click-to-digitize as satin, centre-line run or outline run | — | Turns a clicked stroke or edge into the right stitch type. | ✅ wave K1 | Mode chip: fill · satin · centre-line run · outline run, with hover preview (UX F32) | M | H | image, ui |
| IN-21 | Keyboard digitizing | — | Places points with the arrow keys (accessibility, precision). | ✅ point tools (Kasnak extra) | — | — | M | — |

### 1.4 Outline stitch types

| ID | Function | Also known as | What it does for the user | Kasnak today | Modern Kasnak proposal | Effort | Value | Team |
|---|---|---|---|---|---|---|---|---|
| OS-01 | Running stitch | run | Thin lines and details. | ✅ Run | — | — | H | — |
| OS-02 | Triple run | bean stitch | Bolder lines that read from a distance. | ✅ Run, repeats 3 | — | — | H | — |
| OS-03 | Satin border | — | Glossy even borders. | ✅ Satin line / border loop | — | — | H | — |
| OS-04 | Backstitch | — | Hand-embroidery look for delicate outlines. | ✅ wave K2 | New run style; live in properties and the New lines picker | S | H | stitch |
| OS-05 | Stem stitch | — | Rope-like line for stems and vines. | ✅ wave K2 | New run style with slant and width | S | H | stitch |
| OS-06 | Blanket stitch | E-stitch | Comb-like edge, classic for appliqué. | ✅ wave K2 | Run style with tooth length, spacing and side flip; offered as appliqué cover (AP-03) | S | H | stitch |
| OS-07 | Open zigzag | — | Light sawtooth border. | ✅ wave K2 | Satin "open" preset (wide spacing) in New lines | S | M | stitch |
| OS-08 | Alternating single / triple run | — | Hand-sewn, sculpted line. | ✅ wave K2 | Run style variant | S | L | stitch |
| OS-09 | Motif run | — | Repeats a small pattern (hearts, leaves) along a line. | ✅ wave K5 | Motif from a library (FS-10), scale, spacing and flip with live preview | — | H | stitch |
| OS-10 | Raised (layered) satin | — | Padded satin for a raised surface. | ✅ wave K2 | "Layers" parameter stacking satin passes | S | M | stitch |
| OS-11 | Decorative open borders (square, coil, string) | — | Light decorative borders. | ✅ wave K5 (as motif runs: coil, square, string) | Built on the open-fill engine (FS-14) | — | L | stitch |
| OS-12 | Column filled along its length | contour column | Rows that follow the rails instead of crossing them. | ✅ wave K2 | "Along" mode for columns and satin lines | M | M | stitch |
| OS-13 | Non-stitching guide lines and shapes | vector-only object | Keeps layout lines and notes in the design without sewing them. | ✅ wave K4 | "Guide" objects (never stitched, shown on worksheets); also the output of AD-06 | — | M | ui, engine |
| OS-14 | Switch between outline types | — | Changes a line's stitch type keeping its geometry. | ✅ stitch type switch | — | — | H | — |
| OS-15 | Multicolour satin | multi-colour column | Splits one satin column across its width into colour lanes. | ✅ (D-66 follow-up) | "Multicolour" in the satin effects: 2–4 lanes with thread and width share; one colour block per thread, underlay under the whole column | — | M | stitch, ui |

### 1.5 Fill stitch types

| ID | Function | Also known as | What it does for the user | Kasnak today | Modern Kasnak proposal | Effort | Value | Team |
|---|---|---|---|---|---|---|---|---|
| FS-01 | Tatami fill (angle, density, length, offsets) | step fill | Solid fill for large areas. | ✅ Fill | — | — | H | — |
| FS-02 | Random needle offsets in tatami | — | Hides visible needle-point lines in big fills. | ✅ wave K2 | "Randomise" amount, seeded so output is reproducible | S | M | stitch |
| FS-03 | Satin fill (turning or fixed angle) | — | Glossy fill for narrow areas. | ✅ Satin (D-28) | — | — | H | — |
| FS-04 | Contour, offset and spiral fill | — | Rows that follow the outline. | ✅ Contour (spiral option) | — | — | M | — |
| FS-05 | Radial fill | — | Stitches radiate from a centre point (flowers, suns). | ✅ wave K5 | Centre handle on canvas, satin or tatami look, live | — | M | stitch |
| FS-06 | Curved / guided fill (one or two guide curves) | curved fill | Rows bend along drawn curves for movement and perspective. | ✅ wave K5 | Draw 1–2 guide curves on the object; live regeneration | — | M | stitch, ui |
| FS-07 | Patterned (textured) fill | textured fill | Needle points form a repeating pattern for an embossed look. | ✅ wave K5 (fills; not on satin borders) | Pattern library + user patterns; scale and angle live; also for satin borders | — | M | stitch |
| FS-08 | Embossed stamp | emboss | Presses a shape's outline into a fill as a texture. | ✅ wave K5 | Drag any shape onto a fill as a stamp | — | L | stitch |
| FS-09 | User-drawn split lines | — | Lines along which needle points align to add detail. | ✅ wave K5 | Draw split lines on a fill or satin | — | L | stitch |
| FS-10 | Motif fill | pattern fill | Tiles small motifs to fill an area (lace-like or decorative). | ✅ wave K5 | Motif library (shared with OS-09), spacing / offset / rotation, user motifs from any run object | — | M | stitch |
| FS-11 | Motif column | — | Motifs that scale with a column's width. | ✅ wave K5 | Column variant of FS-10 | — | L | stitch |
| FS-12 | Stipple / meander fill | meander | Random wandering line, popular for quilting and backgrounds. | ✅ wave K2 | Density and stitch length; run / back / stem variants | M | H | stitch |
| FS-13 | Cross-stitch fill | — | Fills with X stitches on a grid. | ✅ wave K2 | Grid size, design-wide grid alignment; later image → cross-stitch | M | M | stitch |
| FS-14 | Open fills (zigzag, comb, parallel lines, grid, coil, concentric coil, string) | — | Light, quick-sewing decorative fills. | ✅ wave K2 | One "open fill" family with a live pattern chooser | M | M | stitch |
| FS-15 | Maze fill | — | One winding path filling a shape. | ❌ | Later, on the contour engine | M | L | stitch |
| FS-16 | Base layer for high-pile fabric | knockdown stitch | Flattens towel / fleece pile so details stay visible, without topping. | ✅ wave K2 | "Knockdown under selection" (outline + offset, open fill); suggested by towel and fleece fabric profiles | S | H | stitch, ui |
| FS-17 | Gradient density | gradient fill | Density changes across the fill for shading and fades. | ✅ wave K2 | Density curve with 2–4 handles along the stitch direction; live | M | M | stitch |
| FS-18 | Two-colour blending | — | Blends two threads smoothly. | ✅ wave K5 | One command creates a pair of complementary gradient fills | — | M | stitch, ui |
| FS-19 | Multi-layer blend | — | Shading built from several layers of colours and stitch types. | ❌ | Presets on top of FS-17 / FS-18 | L | L | stitch |
| FS-20 | Tartan fill | plaid | Woven-looking stripes of several threads, repeated as warp and weft. | ✅ (D-66 follow-up) | Stripe editor (widths, threads, mirrored sett) with a colour preview; warp at the stitch angle, weft across it; one colour block per thread | — | M | stitch, ui |

### 1.6 Stitch effects & properties

| ID | Function | Also known as | What it does for the user | Kasnak today | Modern Kasnak proposal | Effort | Value | Team |
|---|---|---|---|---|---|---|---|---|
| EF-01 | Density / spacing | — | Controls coverage and stiffness. | ✅ (D-33 convention) | — | — | H | — |
| EF-02 | Stitch length | — | Controls texture and stitch count. | ✅ | — | — | H | — |
| EF-03 | Stitch angle for every area stitch | — | Sets stitch direction for light play and stability. | ✅ one angle control + on-canvas knob (D-28) | — | — | H | — |
| EF-04 | Automatic underlay | — | Stabilises fabric and lifts top stitches without thinking about it. | ✅ by object, width and fabric | — | — | H | — |
| EF-05 | Manual underlay layers | — | Fine control of foundation stitching. | ✅ centre, edge, zigzag, double zigzag, tatami | — | — | M | — |
| EF-06 | Pull compensation | — | Stops shapes sewing narrower than drawn. | ✅ absolute + % of width | — | — | H | — |
| EF-07 | Independent pull compensation per side | — | Different correction where a column sits on a fill vs. on fabric. | ✅ wave K2 | "Linked" toggle; when unlinked two values with an on-canvas preview | S | M | stitch |
| EF-08 | Push compensation | — | Shortens column ends that sew too long. | ✅ wave K2 | Automatic by width and fabric, override in Advanced | S | M | stitch |
| EF-09 | Satin auto-spacing | automatic density | Spacing follows column width: wide columns sew denser, narrow ones more open so they stay soft (measured, D-48). | ✅ wave K2 | "Automatic" density for satin (width → spacing curve from the reference metrics), default on for new objects | S | H | stitch |
| EF-10 | Even density on curves | — | Keeps inner and outer edges of curves equally covered. | 🟡 progress-based placement + short stitches | Expose as an option once tuned in Phase 9 | S | L | stitch |
| EF-11 | Short stitches on tight curves | — | Avoids bunching on the inside of curves. | ✅ | — | — | H | — |
| EF-12 | Automatic split of wide satin | split satin | Breaks long satin stitches into a fill-like pattern. | ✅ split satin | — | — | H | — |
| EF-13 | Long satin handling | — | Keeps long satin stitches intact (machine splits them) or splits them evenly. | ✅ wave K2 | Option "let the machine split long satin" for special cases | S | L | stitch |
| EF-14 | Corner styles for satin borders | mitre / cap corners | Sharp, capped or overlapping corners instead of a fan. | ✅ wave K2 | Corner style parameter + per-corner override in Reshape | M | M | stitch |
| EF-15 | Minimum / maximum stitch handling | small stitch removal | Removes tiny stitches and splits long ones. | ✅ automatic | — | — | H | — |
| EF-16 | Lock stitches (tie-in / tie-off) | — | Secures thread ends. | ✅ styles, per object | — | — | H | — |
| EF-17 | Fabric profiles | — | Adapts density, underlay and compensation to the fabric. | ✅ built-in profiles | — | — | H | — |
| EF-18 | Custom fabric profiles | — | Saves tuned settings for a fabric the user sews often. | ✅ wave K2 | "Save as my fabric" from the Design panel; import / share `.kasfabric` | S | M | ui, engine |
| EF-19 | Backing and topping recommendation | — | Tells the user which stabiliser to use. | ✅ wave K3 | Show on the worksheet (OU-04) and before export | S | M | ui |
| EF-20 | Remove overlaps | overlap removal | Cuts away stitching hidden under objects above, so the design is softer and faster. | ✅ wave K2 | Non-destructive per-object switch "cut away under objects above"; density map (CV-23) shows the saving | M | H | stitch, engine |

### 1.7 Sequencing, connectors & trims

| ID | Function | Also known as | What it does for the user | Kasnak today | Modern Kasnak proposal | Effort | Value | Team |
|---|---|---|---|---|---|---|---|---|
| SQ-01 | Sewing-order list with colour blocks | colour film | Shows and changes the order in which things sew. | ✅ Sequence panel, drag to reorder | — | — | H | — |
| SQ-02 | Move to start / end, back / forward one object or colour | — | Reorders precisely without dragging. | ✅ wave K1 | Ctrl+[ / ] one step, Ctrl+Shift+[ / ] to start / end, Alt for colour blocks; palette + MCP | S | H | ui |
| SQ-03 | Sequence in the order clicked | — | Sets the sewing order by clicking objects. | ✅ wave K1 | "Sew in click order" mode with numbered badges on canvas | S | M | ui |
| SQ-04 | Auto-sequence by colour, respecting layers | — | Minimises colour changes and travel. | ✅ Auto-sequence | — | — | H | — |
| SQ-05 | Automatic connectors (travel, jump, trim) | — | Decides how to get from one object to the next. | ✅ thresholds + hidden travel (D-40) | — | — | H | — |
| SQ-06 | Per-object connector override | — | Forces a trim, travel or stop after one object. | ✅ wave K2 | "After this object" chip: Auto · Trim · Travel · Stop | M | M | engine |
| SQ-07 | Travel run stitch length | — | Controls how visible travel runs are. | ✅ wave K2 | Expose in the design settings' Advanced section | S | L | engine |
| SQ-08 | Start each object where the previous ended | — | Fewer jumps and trims. | ✅ generator entry choice + block reordering (D-40) | — | — | H | — |
| SQ-09 | Branching | branching | Fuses same-colour objects into one sewing unit with hidden travel. | ✅ wave K5 | "Branch" command keeps the objects editable but sews them as one routed unit | — | M | engine |
| SQ-10 | Redwork route | redwork | Sews line art as one continuous path that ends where it started, no trims. | ✅ wave K5 | "Redwork" command on selected runs: one route, doubled segments hidden, start = end | — | H | engine, stitch |
| SQ-11 | Design start and end point | — | Starts and ends at the hoop centre or a chosen point. | ✅ wave K2 | Design setting: start/end at centre or a pinned point | S | M | engine |
| SQ-12 | Entry / exit points per object | — | Controls where each object starts and ends. | ✅ pinned entry/exit | — | — | M | — |
| SQ-13 | Reverse direction / swap sides | — | Changes sewing direction to control push and travel. | ✅ wave K3 (K1/K2 leftover) | "Reverse direction" command for runs, columns and fills | S | L | stitch, ui |

### 1.8 Decorative effects

| ID | Function | Also known as | What it does for the user | Kasnak today | Modern Kasnak proposal | Effort | Value | Team |
|---|---|---|---|---|---|---|---|---|
| DE-01 | Rough / fluffy edges | — | Imitates fur, grass and soft shading at object edges. | ✅ wave K2 | "Rough edge" amount and randomness on fill / satin, one or both sides, live | S | H | stitch |
| DE-02 | Hand-stitched look | — | Randomises length, angle and passes so lines look hand-sewn. | ✅ wave K2 | "Hand-made" effect on runs, seeded | S | M | stitch |
| DE-03 | Trapunto routing | trapunto | Pushes travel to the edges of open fills so nothing shows through. | ✅ wave K2 | Option on open fills (FS-14) | S | L | stitch |
| DE-04 | 3D warp of motif fills | — | Bends a motif fill to look like a sphere or wave. | ❌ | Warp presets on motif fills | M | L | stitch |

### 1.9 Lettering, monograms & team names

| ID | Function | Also known as | What it does for the user | Kasnak today | Modern Kasnak proposal | Effort | Value | Team |
|---|---|---|---|---|---|---|---|---|
| LT-01 | Text tool with live preview | — | Types lettering straight onto the design. | ✅ Text (T) | — | — | H | — |
| LT-02 | Library of ready embroidery fonts | — | Good-looking lettering at small and large sizes. | ✅ wave K4 + Z (D-66): 17 built-in fonts — 10 of wave K4 plus 7 OFL fonts gated on `kasnak census` (handwriting, rounded and geometric display, and 4 single-line fonts for running stitch), then 9 Chinese, Japanese and Korean fonts (D-112); picker previews the user's text | Grow to ~20 OFL-based fonts (script, serif, block, a 4–6 mm small font); picker previews the user's text | S | H | text |
| LT-03 | Lettering from TrueType / OpenType fonts | — | Uses the fonts on the computer. | ✅ system fonts (desktop) | — | — | H | — |
| LT-04 | Convert a font into a tuned, reusable embroidery font | — | Saves a converted font with fixes so it sews well every time. | ✅ wave K4 (web: embed only, converter on desktop) | "Make embroidery font" wizard: convert, review each glyph, fix, save `.kasfont` | — | M | text, ui |
| LT-05 | Create / edit custom fonts from digitized letters | — | Builds a house font or logo alphabet. | ❌ | Font-editor mode: each glyph is a small design; metrics and kerning sliders | L | L | text, ui |
| LT-06 | Baselines: straight, arc, circle, any path | — | Puts text on curves and shapes. | ✅ | — | — | H | — |
| LT-07 | Reshape the baseline on canvas | — | Bends the text path by dragging. | ✅ (D-41 simulator / tracing / Reshape) | (in progress) | — | H | ui |
| LT-08 | Letter and line spacing, alignment, multi-line | — | Lays out text. | ✅ | — | — | H | — |
| LT-09 | Automatic kerning | — | Even gaps between letter pairs. | ✅ built-in pair kerning + font shaping | — | — | M | — |
| LT-10 | Per-letter adjustments (move, rotate, scale, colour) | — | Fine-tunes single letters without breaking the text. | ✅ wave K4 | On-canvas handle per letter; stored as overrides, text stays editable | — | H | text, ui |
| LT-11 | Envelopes (arch, bridge, pennant, perspective, diamond, free) | text warp | Fits text into a shape for sports and badge lettering. | ✅ wave K4 | Envelope presets with on-canvas control points; live | — | H | text, ui |
| LT-12 | Lettering stitch type and angle | — | Satin, fill or run letters; stitch direction. | ✅ glyph stitch auto / satin / fill / run; angle | — | — | H | — |
| LT-13 | Lettering underlay and small-text handling | — | Keeps small letters legible. | ✅ automatic | — | — | H | — |
| LT-14 | Letter order and joins | — | Avoids trims inside and between letters. | ✅ wave K4 (automatic routing; left to right and centre out added) | Option: left-to-right vs. centre-out (caps) | — | M | text |
| LT-15 | Recommended size range per font | — | Warns before lettering is too small or too large for the font. | ✅ wave K4 | Show the font's sweet-spot range beside the height field; warn on canvas | — | H | text, ui |
| LT-16 | Special characters / symbol picker | — | Inserts accented letters and symbols easily. | ✅ wave K4 | Character grid for the current font (coverage already known) | — | M | ui |
| LT-17 | Text effects: border, shadow, multi-colour letters | — | Outlined, shadowed or alternating-colour lettering. | ✅ wave K4 | Border (run / satin, colour, offset), drop shadow, alternate colours | — | H | text |
| LT-18 | Convert text to objects | — | Edits letters as normal shapes. | ✅ wave K4 | "Convert to objects" (also via break apart, AR-14) | — | M | text, ui |
| LT-19 | Vertical text | — | Stacks letters for sleeves and banners. | ✅ wave K4 | Vertical layout option | — | L | text |
| LT-20 | Monogram designer | monogram | Builds initials layouts with ornaments and frames. | ✅ wave K4 | Pick a layout, type the initials, choose ornaments and frame; live; saved as an editable template | — | H | text, ui |
| LT-21 | Ornament and frame library | — | Ready decorations for monograms and badges. | ✅ wave K4 | Original Kasnak artwork as `.kas` elements (shared with LB-07) | — | H | text, ui |
| LT-22 | Team names / personalisation from a list | name drops | Makes one design per name (or one sew-out with stops) from a list. | ✅ wave K4 | Mark text as a placeholder, paste or import CSV, preview each, export one file per name or a combined file | — | H | text, ui, io |
| LT-23 | Simple personalisation screen for counter sales | — | Lets staff or customers type a name on a fixed layout. | ✅ wave K4 | Kasnak Web "personalise" mode for a template | — | L | web |
| LT-24 | Satin columns for outline fonts | — | Sews branched letters of system fonts in satin instead of fill. | ✅ wave K4 | Split the skeleton into per-branch columns | — | M | stitch, text |

### 1.10 Auto-digitizing & photo stitch

| ID | Function | Also known as | What it does for the user | Kasnak today | Modern Kasnak proposal | Effort | Value | Team |
|---|---|---|---|---|---|---|---|---|
| AD-01 | Whole image to embroidery in one step | auto-digitize | Gets a full design from a logo or drawing. | ✅ Image → embroidery | — | — | H | — |
| AD-02 | Guided options (style, colours, line art, outline) | — | Steers the result for logos, illustrations or photos. | ✅ style / line art / contour options | — | — | H | — |
| AD-03 | Crop the image | — | Removes unwanted parts before digitizing. | ✅ wave K1 | Crop handles in the dialog and on the tracing image | S | H | ui |
| AD-04 | Adjust the image (brightness, contrast, colour reduction preview) | — | Prepares artwork so colour areas come out clean. | ✅ wave K1 | Live colour-reduction preview (UX F31) + brightness / contrast / sharpen sliders | M | H | image, ui |
| AD-05 | Match colours to a thread chart while digitizing | — | Gets real thread colours straight away. | ✅ wave K1 | Chart picker in the dialog | S | H | image, ui |
| AD-06 | Trace artwork to vector outlines only | auto-trace | Gets editable shapes without stitches. | ✅ wave K4 | "Outlines only" option producing guide objects (OS-13) | — | M | image |
| AD-07 | Vector artwork to embroidery | — | Turns SVG artwork into stitch objects with sensible types. | ✅ SVG import with classification | — | — | H | — |
| AD-08 | Colour photo stitch | — | Turns photos into shaded multi-colour stitching. | ❌ (photo style gives flat fills) | Dedicated photo mode: rows with tone-driven density and length, 2–6 threads | L | M | image, stitch |
| AD-09 | Single-colour line photo | — | Engraving-style photo in one thread. | ❌ | Brightness drives line density; fast and striking | M | M | image, stitch |
| AD-10 | AI suggestions per region (stitch type, angle, order) | — | Improves an auto-digitized design with a vision model. | ✅ wave K3 (K1/K2 leftover) | "Ask AI to improve" after digitizing → preview → apply (one undo step) | S | M | ai, ui |
| AD-11 | Text-to-design | — | Generates artwork from a prompt, then digitizes it. | ❌ [Post] | Image-generation provider → auto-digitize, with consent (§11.4) | M | M | ai |
| AD-12 | Capture from scanner or phone camera | — | Brings paper sketches in. | ❌ | Phone-photo import with perspective correction rather than scanner drivers | M | L | desktop, image |

### 1.11 Appliqué

| ID | Function | Also known as | What it does for the user | Kasnak today | Modern Kasnak proposal | Effort | Value | Team |
|---|---|---|---|---|---|---|---|---|
| AP-01 | Appliqué object (placement, tack-down, cover, stops) | — | Sews fabric pieces onto the design. | ✅ Appliqué tool (A) | — | — | H | — |
| AP-02 | Turn a shape into appliqué | — | Converts existing artwork. | ✅ "Make the selected shape an appliqué" | — | — | H | — |
| AP-03 | Choice of tack-down and cover stitch | — | Satin, blanket, bean or raw-edge finishes. | ✅ wave K2 | Cover: satin · blanket (OS-06) · triple run · none | S | H | stitch |
| AP-04 | Cutting line stage | — | Sews a line to cut the fabric in the hoop. | ✅ wave K2 | Optional cut-line stage with its own stop | S | M | stitch |
| AP-05 | Cut files for cutting machines | — | Exports the fabric pieces for a die / blade cutter. | ✅ wave K3 | SVG / DXF export of piece outlines (mirror option) and a true-size PDF | S | H | io |
| AP-06 | Overlapping / partial appliqué | — | Covers only visible edges and groups stops for several pieces. | ✅ wave K5 | Command that resolves overlaps and batches stages (all placements → one stop → all tack-downs) | — | M | stitch, engine |
| AP-07 | Show the appliqué fabric | — | Previews the fabric piece's colour or print under the cover. | ✅ wave K5 | Fabric colour or photo per appliqué in realistic view and product preview | — | M | renderer, ui |

### 1.12 Special effects & specialty decoration

| ID | Function | Also known as | What it does for the user | Kasnak today | Modern Kasnak proposal | Effort | Value | Team |
|---|---|---|---|---|---|---|---|---|
| SP-01 | Raised satin over foam | 3D puff | Raised lettering and logos, popular on caps. | ❌ [Post] | "Puff" switch on satin: no underlay, higher density, capped ends, stop for the foam | M | M | stitch |
| SP-02 | Free-standing lace helper | FSL | Lace that holds together after the stabiliser is washed away. | ✅ wave K5 | "Lace mode": lattice base + satin edges, validation for unsupported islands | — | M | stitch |
| SP-03 | Buttonholes | — | Sews buttonholes in garment production. | ❌ | Buttonhole object with size and stitch settings | M | L | stitch |
| SP-04 | Chenille (chain / loop stitch) | — | Terry-like raised stitching on special machines. | ⛔ §1.4 | — | — | L | — |
| SP-05 | Sequins | — | Sequin drops on sequin devices. | ⛔ §1.4 | — | — | L | — |
| SP-06 | Beads | — | Bead drops on beading devices. | ⛔ §1.4 (D-42) | — | — | L | — |
| SP-07 | Rhinestones / bling | — | Rhinestone templates and placement. | ⛔ §1.4 | — | — | L | — |
| SP-08 | Schiffli machine functions | — | Industrial lace-machine control. | ⛔ §1.4 | — | — | L | — |
| SP-09 | Cutwork and boring | — | Cuts or punches holes with machine tools. | ⛔ §1.4 | — | — | L | — |
| SP-10 | Cording / coiling attachments | — | Lays cord with a special attachment. | ⛔ §1.4 (D-42) | — | — | L | — |
| SP-11 | Mixed decoration (print + embroidery) | — | Combines printing with stitching. | ⛔ §1.4 (D-42) | — | — | L | — |

### 1.13 Arrange, transform & shaping

| ID | Function | Also known as | What it does for the user | Kasnak today | Modern Kasnak proposal | Effort | Value | Team |
|---|---|---|---|---|---|---|---|---|
| AR-01 | Align, distribute, align to hoop | — | Lines objects up neatly. | ✅ Arrange menu (one object → hoop) | — | — | H | — |
| AR-02 | Make same width / height / size | — | Matches sizes to a reference object. | ✅ wave K1 | Arrange menu; the last-selected object is the reference | S | M | ui |
| AR-03 | Numeric position, size, rotation | — | Exact placement. | ✅ Transform section | — | — | H | — |
| AR-04 | Rotate (free, 15° steps) | — | Turns objects. | ✅ rotate handle | — | — | H | — |
| AR-05 | Mirror horizontally / vertically | — | Flips objects. | ✅ Flip | — | — | H | — |
| AR-06 | Mirror across a drawn line; transform by reference points | — | Mirrors or rotates around any axis. | ✅ wave K1 | "Mirror across line": draw the axis on canvas | S | L | ui |
| AR-07 | Skew | — | Slants objects. | ✅ Skew handles and field | — | — | M | — |
| AR-08 | Groups (group, ungroup, enter group) | — | Keeps parts together while moving and editing. | ✅ wave K1 | Collapsible group rows in the sequence panel, double-click to enter; groups never force sewing order | M | H | ui |
| AR-09 | Union / weld | weld | Merges overlapping shapes into one outline. | ✅ wave K1 | Shaping buttons in the options chip with live preview; result keeps the top object's settings | S | H | ui, engine |
| AR-10 | Subtract (front minus back, back minus front) | trim | Cuts one shape out of another. | ✅ wave K1 | Same as AR-09 | S | H | ui, engine |
| AR-11 | Intersect | — | Keeps only the overlap. | ✅ wave K1 | Same as AR-09 | S | M | ui, engine |
| AR-12 | Divide / flatten overlaps | — | Splits overlapping shapes into adjoining pieces (with optional overlap). | ✅ wave K1 | Overlap slider so pieces still interlock after pull | M | M | engine, ui |
| AR-13 | Combine into one object | — | Joins shapes into one multi-part object. | ✅ wave K1 | Merge selected closed shapes (holes kept) | S | M | ui |
| AR-14 | Break apart | — | Splits multi-part objects, text or appliqués into separate objects. | ✅ wave K1 | "Break apart" on any multi-part, text or appliqué object | S | H | ui, text |
| AR-15 | Knife | — | Cuts objects along a drawn line keeping their settings. | ✅ wave K1 | Knife tool with optional overlap | M | M | engine, ui |
| AR-16 | Outlines and offsets around a selection | — | Adds a border or offset outline around one or many objects. | ✅ wave K1 | Drag the offset on canvas; union outline of many objects; run / bean / satin / ring fill | S | H | engine, ui |
| AR-17 | Add a frame around the design | — | Puts a ready border around a design or selection. | ✅ wave K4 | Frames from the element library (LT-21) fitted to the selection | — | M | ui |
| AR-18 | Mirror copy with optional merge | symmetry | Builds symmetric designs. | ✅ wave K5 | Live symmetry mode (H, V, both): edits mirror instantly | — | H | ui |
| AR-19 | Wreath and kaleidoscope | circular array | Copies around a centre for wreaths and mandalas. | ✅ wave K5 | Count / radius handles on canvas, live | — | M | ui |
| AR-20 | Array (rows × columns) | — | Lays out several copies (e.g. patches) in one hooping. | ✅ wave K5 | Grid array; auto-sequence sews all copies colour by colour | — | H | ui, engine |
| AR-21 | Envelope / warp on any object | — | Distorts shapes into arcs or perspective. | ✅ wave K4 | Reuse the lettering envelopes (LT-11) | — | L | ui, engine |

### 1.14 Stitch & machine-function editing

| ID | Function | Also known as | What it does for the user | Kasnak today | Modern Kasnak proposal | Effort | Value | Team |
|---|---|---|---|---|---|---|---|---|
| SM-01 | Select and edit individual stitches | — | Fixes single stitches, mostly in bought machine files. | ✅ (D-41 simulator / tracing / Reshape) | (in progress) | — | M | ui |
| SM-02 | Stitch list | — | Table of every stitch and machine command. | ❌ | Searchable list synced with the simulator needle | M | L | ui |
| SM-03 | Insert trim, stop, colour change or tie-off at a stitch | — | Adds machine commands exactly where needed. | ✅ wave K5 (trim, stop, tie-off; colour change via Split here) | From the simulator needle: "insert trim here"; stored as pins that survive regeneration | — | M | engine, ui |
| SM-04 | Split an object at the needle position | — | Cuts an object in two at a stitch. | ✅ wave K5 | "Split here" from the simulator | — | M | stitch, ui |
| SM-05 | Machine speed commands | — | Slows the machine for delicate parts. | ❌ | Per-object speed hint, written only where a format supports it | S | L | formats |
| SM-06 | Resize machine files with density recalculation | — | Scales bought designs without stiff or sparse results. | ❌ | "Smart resize" using object recognition (SM-07) | L | H | stitch |
| SM-07 | Recognise objects in machine files | — | Turns stitch-only files back into editable objects. | ❌ | Segment imported stitches into fills / satins / runs; partial results are fine | L | H | stitch, engine |
| SM-08 | Regenerate stitches | — | Rebuilds stitches after edits. | ✅ always live | — | — | H | — |

### 1.15 Colour, threads & colorways

| ID | Function | Also known as | What it does for the user | Kasnak today | Modern Kasnak proposal | Effort | Value | Team |
|---|---|---|---|---|---|---|---|---|
| CO-01 | Design palette (add, edit, delete threads) | — | Chooses the threads of the design. | ✅ palette editor | — | — | H | — |
| CO-02 | Apply a thread to objects | — | Recolours objects. | ✅ thread picker / active thread | — | — | H | — |
| CO-03 | Eyedropper | — | Picks a thread from an object or a colour from the tracing image. | ✅ wave K1 | I-key eyedropper; image colours snap to the nearest thread | S | M | ui |
| CO-04 | Brand thread charts | — | Real thread numbers to buy. | ✅ wave K3 | Charts from public colour cards and community data; favourite chart per user | M | H | formats |
| CO-05 | User thread charts ("my stash") | — | Matches colours to the threads the user owns. | ✅ wave K3 | Import CSV / `.kasthreads`; "my stash" chart used for matching | S | H | ui, formats |
| CO-06 | Nearest threads across charts | — | Converts a design from one brand to another. | ✅ wave K3 | Conversion table between two charts | S | M | ui |
| CO-07 | Match all colours to a chart | — | Recolours a whole design to one brand. | ✅ "match all" | — | — | H | — |
| CO-08 | Colorways | colorway | Several colour versions of one design for customers. | ✅ wave K3 | Colorway strip under the palette; fabric colour per colorway; export and worksheet per colorway | M | H | ui, engine |
| CO-09 | Remove / hide unused threads | — | Keeps the palette tidy. | ✅ wave K1 | Palette menu actions | S | M | ui |
| CO-10 | Split a palette slot | — | Gives objects that share a colour different colours in another colorway. | ✅ wave K3 | Palette slot menu | S | L | ui |
| CO-11 | Try colour combinations | — | Explores colour ideas quickly. | ✅ wave K3 | "Shuffle colours" (undoable) and an AI palette suggestion | S | M | ui, ai |
| CO-12 | Colour harmony helper | — | Suggests matching colours. | ✅ wave K3 | Harmonies limited to threads of the chosen chart | S | L | ui |
| CO-13 | Thread usage per colour | thread shopping list | Estimates thread length (top + bobbin) per colour for buying and pricing. | ✅ wave K3 | Per-thread metres and cones in the Design panel; export as list | S | H | engine, ui |
| CO-14 | Needle assignment | — | Maps threads to the needles of a multi-needle machine. | ✅ wave K3 | Needle map editor; remembers what is loaded on the machine to avoid rethreading | M | M | engine, ui, formats |

### 1.16 Hoops & multi-hooping

| ID | Function | Also known as | What it does for the user | Kasnak today | Modern Kasnak proposal | Effort | Value | Team |
|---|---|---|---|---|---|---|---|---|
| HO-01 | Machine and hoop picker | — | Shows the right sewing field. | ✅ | — | — | H | — |
| HO-02 | Pick the smallest hoop that fits | — | Saves fabric and improves stability. | ✅ (UX F1) | — | — | H | — |
| HO-03 | Custom hoops and a "my hoops" list | — | Adds hoops the user owns (magnetic, clamp frames). | ✅ wave K1 | Add hoop by size and shape; favourites-only list | S | H | ui, engine |
| HO-04 | Rotate to fit | hoop rotation | Fits a design that only fits turned 90°. | ✅ wave K1 | Suggestion "rotate to fit" when the design fits only rotated | S | H | ui |
| HO-05 | Centre the design in the hoop | — | Places the design at the machine's centre. | ✅ origin = hoop centre (D-20), align to hoop | — | — | H | — |
| HO-06 | Hoop template grid | — | Matches the plastic alignment template of a hoop. | ✅ wave K5 (on-screen grid added; print since K3) | Template grid overlay for the chosen hoop; true-size print (OU-07) | — | M | ui |
| HO-07 | Multi-hooping layout | split design | Sews designs larger than the hoop in several hoopings. | ✅ wave K5 | Hooping mode: drag hoop outlines over the design, auto layout, preview and export per hooping | — | H | engine, ui, formats |
| HO-08 | Split lines with overlap | — | Divides objects between hoopings so they join cleanly. | ✅ wave K5 | Splits prefer colour edges; overlap slider | — | H | engine |
| HO-09 | Registration marks | — | Helps line up the next hooping. | ✅ wave K5 | Automatic crosshair marks sewn first | — | H | engine |
| HO-10 | Basting box | — | Tacks fabric to stabiliser before sewing. | ✅ wave K5 | One switch: basting run around the design, first or before a stop | — | H | engine |
| HO-11 | Repeats for continuous designs | — | Builds borders and all-over patterns. | ✅ wave K5 | Repeat preview and tile export with match marks | — | L | ui, engine |

### 1.17 Design library & asset management

| ID | Function | Also known as | What it does for the user | Kasnak today | Modern Kasnak proposal | Effort | Value | Team |
|---|---|---|---|---|---|---|---|---|
| LB-01 | Design library browser | — | Finds designs in folders with thumbnails and details. | ✅ wave K3 | Library tab over watched folders; thumbnails from `.kas` metadata (D-31) and machine files | M | H | desktop, ui, engine |
| LB-02 | Search and filter designs | — | Finds a design by name, size, stitch count, colours, format. | ✅ wave K3 | Filters such as "fits my 5×7 hoop" | S | H | ui |
| LB-03 | Batch conversion | — | Converts a folder of designs to the machine's format. | ✅ wave K3 | "Convert folder" in the library with progress; also an MCP tool | S | H | desktop, formats |
| LB-04 | Print a catalogue / contact sheet | — | Prints thumbnails of many designs. | ✅ wave K3 | PDF contact sheet of the selected designs | S | M | io |
| LB-05 | Export a design list (CSV) | — | Lists designs with their data for spreadsheets. | ✅ wave K3 | CSV from the library | S | L | desktop |
| LB-06 | OS thumbnails | — | Shows designs in the file manager. | ✅ (D-35) | — | — | H | — |
| LB-07 | Reusable design elements | clipart | Drops saved elements (frames, leaves, logos) into designs. | ✅ wave K4 | Side panel; "save selection as element"; drag in | — | M | ui |
| LB-08 | Elements on keyboard keys | — | Types to insert assigned elements (monogram letters, symbols). | ✅ wave K4 | Key assignment for elements | — | L | ui |
| LB-09 | Back up / move user assets | — | Keeps styles, fonts, motifs and charts when changing computers. | ✅ wave K3 | "Export my Kasnak library" zip | S | M | desktop |
| LB-10 | Design info and notes (title, author, customer, comments) | — | Records job details for the worksheet. | ✅ wave K3 | Info section; notes print on worksheets | S | M | ui |
| LB-11 | Templates (new from, save as) | — | Starts from layouts used again and again. | ✅ wave K3 | "Save as template" and a user template gallery | S | M | ui, desktop |
| LB-12 | Quotes, orders, approvals management | — | Business administration. | ⛔ production management (§1.4) | — | — | L | — |

### 1.18 Output & reports

| ID | Function | Also known as | What it does for the user | Kasnak today | Modern Kasnak proposal | Effort | Value | Team |
|---|---|---|---|---|---|---|---|---|
| OU-01 | Export machine files | — | Sews the design on the user's machine. | ✅ DST, VP3, PES, JEF, EXP | — | — | H | — |
| OU-02 | More machine formats | — | Supports older and other brands' machines. | 🟡 wave K3: TAP read + write, SEW and U01 read; HUS / VIP / PCS / XXX recognised with a reason, not read | Demand-driven; read first, write when verified on a machine | M | M | formats |
| OU-03 | Machine format settings | — | Adjusts trims, colour changes and jumps for one machine. | ✅ wave K3 | Advanced machine-profile editor; import / export `.kasmachine` | S | M | ui, engine |
| OU-04 | Production worksheet | run sheet | Tells the operator sizes, colours, order, stops and time. | ✅ wave K3 | One-click PDF: picture, size, stitches, time, colour sequence with codes and needles, stops, fabric and backing, hoop, notes | M | H | io, ui |
| OU-05 | Customer approval sheet | approval sheet | Shows a customer the design on the product with colours and size. | ✅ wave K3 | Worksheet variant with the product mock-up (D-37), colorways, logo | S | H | io, ui |
| OU-06 | Customise reports | — | Adds company name, logo and chosen fields. | ✅ wave K3 | Report settings saved per user | S | M | ui |
| OU-07 | True-size placement print | placement template | Prints the design at 1:1 with centre cross to position it on a garment. | ✅ wave K3 | PDF page(s) with hoop outline and crosshair | S | H | io |
| OU-08 | Export set in one step | — | Writes machine file, worksheet and preview together. | ✅ wave K3 | Remembered export set per machine | S | M | ui, desktop |
| OU-09 | Export a picture | — | Shares a realistic image. | ✅ Export PNG (realistic, transparent) | — | — | H | — |
| OU-10 | Product mock-ups | mock-up | Shows the design on garments or the user's photo. | ✅ Preview on product (D-37) | — | — | H | — |
| OU-11 | Export vector outlines | — | Hands outlines to print or cutting software. | ✅ wave K3 | SVG export of outlines (and stitches as lines) | S | M | io |
| OU-12 | Share / e-mail a design | — | Sends a design and preview quickly. | ✅ wave K3 | OS share sheet (desktop), Web Share (web) | S | L | desktop, web |
| OU-13 | Sewing time estimate | — | Plans production and prices jobs. | ✅ time model from the machine profile | — | — | H | — |
| OU-14 | Export history | — | Shows what was exported where. | ✅ wave K3 | Recent exports list with "show in folder" | S | L | ui |

### 1.19 Artwork import & export

| ID | Function | Also known as | What it does for the user | Kasnak today | Modern Kasnak proposal | Effort | Value | Team |
|---|---|---|---|---|---|---|---|---|
| IO-01 | SVG import (size, centre, stitch-type guess) | — | Brings vector artwork in. | ✅ | — | — | H | — |
| IO-02 | PDF / AI vector import | — | Opens artwork from designers and print shops. | ✅ wave K3 | Pure-Rust PDF path import with the same options as SVG | M | M | io |
| IO-03 | DXF import | — | Opens CAD artwork. | ✅ wave K3 (shipped early) | Same pipeline as SVG | M | L | io |
| IO-04 | EMF / WMF import | — | Opens older Windows clip-art. | ❌ | Low priority; proprietary drawing formats stay excluded | M | L | io |
| IO-05 | Raster images for tracing and auto-digitize | — | Uses PNG, JPEG, WebP, BMP, GIF artwork. | ✅ | — | — | H | — |
| IO-06 | Insert another design | merge designs | Combines designs; palettes merge. | ✅ Import adds to the current tab | — | — | H | — |
| IO-07 | Machine-file import options | — | Cleans bought files: drops tiny stitches, merges colour blocks, maps colours to a chart. | ✅ wave K3 | Options shown once on open, remembered | S | H | formats, ui |
| IO-08 | Preview files of commercial suites | — | Sees what an EMB file contains. | ✅ EMB preview + metadata (D-34) | — | — | M | — |
| IO-09 | Proprietary native / outline formats | — | Opens other vendors' editable files. | ⛔ D-30 / D-34 | — | — | M | — |
| IO-10 | Paste an image from the clipboard | — | Grabs artwork from a browser or screenshot. | ✅ wave K1 | Ctrl+V of an image → "Use as tracing image / Image to embroidery" | S | M | ui |
| IO-11 | Edit the tracing image in another program | — | Touches up artwork and reloads it. | ❌ | "Open in…" with automatic reload | S | L | desktop |

### 1.20 Machine connection

| ID | Function | Also known as | What it does for the user | Kasnak today | Modern Kasnak proposal | Effort | Value | Team |
|---|---|---|---|---|---|---|---|---|
| MC-01 | Send to machine over Wi-Fi / network | — | Sends designs without a USB stick. | 🤝 community (D-75): Brother Skitch over Bluetooth, Brother / Baby Lock over Wireless LAN | `docs/contributing/machine-sending.md` | — | M | desktop |
| MC-02 | Machine connection manager and job queue | — | Manages designs queued on machines. | ⛔ §1.4 | — | — | L | — |
| MC-03 | Legacy disks and serial links | — | Supports very old machines. | ⛔ §1.4 | — | — | L | — |
| MC-04 | Multi-head production monitoring | — | Watches production machines. | ⛔ §1.4 | — | — | L | — |
| MC-05 | Quick save to a USB stick | — | Puts the file on the stick in the machine's folder layout. | ✅ wave K3 | Removable-drive target remembered per machine profile | S | M | desktop |

### 1.21 Customisation & productivity

| ID | Function | Also known as | What it does for the user | Kasnak today | Modern Kasnak proposal | Effort | Value | Team |
|---|---|---|---|---|---|---|---|---|
| CU-01 | Settings | options | Sets preferences. | ✅ Settings dialog | — | — | M | — |
| CU-02 | Keyboard shortcuts and their list | — | Works fast without menus. | ✅ shortcuts for everything, "?" list | — | — | H | — |
| CU-03 | Custom shortcuts | — | Rebinds keys to personal habits. | ✅ wave K1 | Rebind any action of the registry; export / import | S | M | ui |
| CU-04 | Command palette | — | Finds any action by typing. | ✅ Ctrl+K (Kasnak extra) | — | — | H | — |
| CU-05 | Toolbar customisation | — | Keeps favourite tools at hand. | ✅ wave K1 | Pinned "quick" strip instead of a full toolbar editor | S | L | ui |
| CU-06 | Panel layout | — | Shows the panels a user needs. | 🟡 sequence / AI / properties toggles (not built in K5: no saved layout, no floating panels) | Remember the layout; floating panels on desktop | M | L | ui |
| CU-07 | Stitch styles (named presets, favourites) | styles | Reuses tuned settings ("small lettering satin", "towel fill"). | ✅ wave K5 | Save an object's settings as a style, apply with one click, starter styles shipped | — | H | ui, engine |
| CU-08 | Defaults for new objects | — | New shapes come out with the user's preferred settings. | ✅ wave K3 (K1/K2 leftover) | Full parameter sets per stitch type (via styles) | S | M | ui |
| CU-09 | UI scaling / large touch mode | — | Comfortable on high-DPI screens and tablets. | ✅ wave K1 | Scale setting and a touch layout | S | M | ui |
| CU-10 | Language and theme | — | Works in the user's language, light or dark. | ✅ EN / TR, DE / ES / FR beta (machine-translated, wave Z), light / dark | — | — | M | — |

### 1.22 Help, learning & AI

| ID | Function | Also known as | What it does for the user | Kasnak today | Modern Kasnak proposal | Effort | Value | Team |
|---|---|---|---|---|---|---|---|---|
| HL-01 | In-app assistant | — | Answers how-to questions; Kasnak's can also edit the design. | ✅ AI assistant (cloud or local, D-22) | — | — | H | — |
| HL-02 | Explain warnings / teach | — | Explains why something will sew badly and how to fix it. | ✅ wave K3 | "Why?" on each warning → plain explanation + fix button (+ *Ask the assistant*) | — | H | ai, ui |
| HL-03 | AI apps and agents | MCP | Lets external AI apps work on the design. | ✅ MCP / WebMCP (D-32, Kasnak extra) | — | — | M | — |
| HL-04 | Guided tutorials and sample designs | — | Learns digitizing step by step. | ❌ | Short interactive tours on real sample designs | M | M | ui |
| HL-05 | Context help | — | Opens help for the current tool. | ✅ wave K1 | F1 opens the docs page of the active tool or panel | S | M | ui |

### 1.23 Might-add list: from Zigzag's README (2026-12-13)

Owner request (2026-12-13): read the README of Zigzag (an open-source embroidery editor,
Apache-2.0; main branch, after 0.1.21) and list what Kasnak might add. Kept here, outside the
counts of §2, until the owner picks items for a wave. Only functions Kasnak lacks are listed;
Zigzag's features that Kasnak already has (stitch editing, personalised names from a list,
match-all, USB stick save, cap order and fabrics, field arithmetic and units, triangle locks,
test swatches, simplify design, connect bar, tartan and multicolour satin) are left out. Already
in the catalogue and also shipped by Zigzag: single-colour line photo (AD-09), sending to Brother
machines (MC-01, D-75), panel layout (CU-06). Kasnak's versions are written by us (owner rule:
read, never copy).

**Owner's choices (2026-12-13).**
- **Do:**
  - MA-01: brand → model, researched from makers' pages, industrial machines included, plus custom hoop sizes;
  - MA-02: the installer offers "just me" or "everyone";
  - MA-03: Kasnak's own look, not a copy of Zigzag's bar;
  - MA-04: Export already writes every format one at a time, so the Export dialog gets a multi-select of file types;
  - MA-07: the fill brush;
  - MA-15: the crash log;
  - pinned comments as canvas objects that never sew (MA-14, the owner's own idea of "comment" objects).
- **Skip for now:** MA-05 (thread box), MA-06 (the pencil already covers it).
- **Left to the PM:** MA-08 to MA-13 and MA-16. "More tools are more useful", so all of them except MA-13 (distort, low value) go in.
- **To think over:** MA-17. The web edition already opens designs in the browser; the planned cloud stores settings, not shared designs.

| ID | Function | Also known as | What it does for the user | Kasnak today | Modern Kasnak proposal | Effort | Value | Team |
|---|---|---|---|---|---|---|---|---|
| MA-01 | Machine list by brand and model | — | Pick your own machine and get its hoops, file format, shortest stitch and locks without guessing. | ✅ 252 machines by brand and model, custom hoops (D-92) | Brand → model menus (Brother, Baby Lock, Bernina, Janome, Husqvarna Viking, Pfaff, Singer, Melco, Tajima / ZSK…) with each model's hoops, from public manuals | M | H | formats, ui |
| MA-02 | Install without administrator rights | per-user install | Installs and updates without a Windows permission prompt. | ✅ "Just for me" (no prompt) or "For everyone" (D-89) | Per-user NSIS install with the D-70 in-place update kept; move existing installs once | S | H | desktop |
| MA-03 | Contextual task bar | — | Shows the next likely actions under the selection, so tools are found without exploring menus. | ❌ (right panel, context menu, palette) | A small floating bar under the selection: stitch type, thread, edit points, simplify, unite, duplicate; can be moved or hidden | M | H | ui |
| MA-04 | Export all formats at once | — | Writes every machine format plus a README (which machine reads which file, thread order), the worksheet and a preview into a folder or zip; what design sellers attach to a listing. | ❌ one format per export | "Export all…" in the Export dialog and the CLI (`--all`) | S | M | io, ui |
| MA-05 | My thread box | thread kit | Keeps designs to the spools you own (a brand's 12 / 40 / 61-spool kits or your own list). | 🟡 user charts (D-51) and match all (CO-07) | Tick owned spools per chart; match all and image-to-design use only those | S | M | formats, ui |
| MA-06 | Satin brush | — | Paint a freehand line that comes out smooth and sewn as a satin at a set width (the cursor shows the width). | ❌ (pencil makes a path, then set the stitch) | Pencil variant with width, smoothness and sharp-turn keeping | S | M | ui |
| MA-07 | Blob brush | — | Paint a filled shape; where it overlaps fills in the same thread they merge into one. | ✅ fill brush (D-85) | Brush that unions into same-thread fills, one undo step | M | M | ui, engine |
| MA-08 | Path clean-up brushes | smooth tool, path eraser | Drag along a path to smooth it, across it to erase part of it, between two ends to join them. | ✅ smooth brush, path eraser, join brush (D-85) | Three brushes in the node-editing group | M | M | ui |
| MA-09 | Shape builder | — | With overlapping shapes selected, drag across parts to merge them (or remove parts). | ✅ shape builder tool (D-86) | Drag-to-merge on the canvas, using the existing booleans | M | M | ui |
| MA-10 | Live round corners | — | Drag a corner widget to round corners (round, inverted, chamfer), kept editable. | ✅ corner handles and Round corners… (D-86; one-shot, not kept live) | Corner widget on any path in node editing, plus a dialog with a radius | M | M | ui, engine |
| MA-11 | Transform again, rotate about a point | Ctrl+D | Repeats the last move or turn (with a copy), e.g. copies around a ring; the turn's centre can be put anywhere. | ✅ Ctrl+Shift+D and a movable rotation centre (D-86) | Ctrl+D repeat and a draggable rotation centre that snaps to anchors | S | M | ui |
| MA-12 | Ripple fill | — | Open running-stitch rows following the outline, or one spiral: a light, decorative fill. | ✅ stitch type `ripple`: rings 3 mm apart or one spiral, single / triple run, no underlay | Contour generator with open rows and a run stitch | S | L | stitch |
| MA-13 | Live distort effects | — | Pucker-bloat, roughen, twist and zig-zag on shapes, kept editable. | ❌ (envelopes, AR-21; deferred in D-66) | Effects stack on the shape like envelopes | M | L | engine, ui |
| MA-14 | Assistant: notes, choices, variants | — | Pin notes on the canvas for the assistant; it answers with clickable choices, offers versions side by side, explains how to do a step by hand, and marks the objects it is changing. | 🟡 canvas comments the assistant reads and answers (D-95); choice cards and variants not yet | Canvas notes, choice cards, a variants view and "show me how" answers | M | M | ai, ui |
| MA-15 | Crash log and "Report a problem" | — | Keeps a short private log when Kasnak fails and offers a pre-filled report (version, system; personal names removed); nothing is sent unless the user posts it. | ✅ crash logs and Report a problem (D-87) | Desktop crash handler + Help › Report a problem | S | M | desktop |
| MA-16 | Break a satin shape into columns | — | Turns a satin shape into the two-rail columns it is sewn as, each editable. | ✅ Shape › Break into columns (context menu, palette, tool `shape_objects break_into_columns`); also a text's satin letters | Command on satin shapes, using the engine's own column split | M | M | stitch, ui |
| MA-17 | Share a design as a web page | — | A page with the design's picture, a stitch player and its machine files, with a licence and who may see it. | ❌ (accounts and sync proposal, D-74, waits on the owner) | Part of the D-74 server, when the owner decides | L | M | web, io |

---

## 2. Summary counts

| Status | Count |
|---|---|
| ✅ available | 260 |
| 🟡 partial | 3 |
| 🟡 WIP (being built now, not missing) | 0 |
| ❌ missing | 18 |
| 🤝 open to contributors (D-75) | 1 |
| ⛔ non-goal | 13 |
| **Total entries** | **295** |

Missing or partial by value: see the per-wave lists in §3. Of the 21 gaps still open, only two
are value H (lowest effort first):
resizing machine files with density recalculation (SM-06) and recognising objects in machine
files (SM-07). Six are value M: more machine formats (OU-02), guided tutorials (HL-04),
text-to-design (AD-11), single-colour line photo (AD-09), colour photo stitch (AD-08) and
raised satin (SP-01). The other 13 are value L.

---

## 3. Recommended waves

**Progress (2026-10-18):** waves K1 and K2 have shipped (see the ✅ wave K1 / K2 marks). Leftovers: SQ-13 (reverse direction), CU-08 (full defaults for new objects) and AD-10 (AI suggestions in the UI) move to K3; EF-10 (even density on curves) waits for the Phase 9 sew-outs; SP-02 (free-standing lace) moves to K5.

**Progress (2026-10-19):** wave K3 has shipped, including the K1/K2 leftovers SQ-13, CU-08 and AD-10, and DXF import (IO-03) ahead of plan. OU-02 (more formats) and HO-06 (on-screen template grid) are partial. Next: K4 (lettering and personalisation) and K5 (large layouts, repeats and decorative patterns).

**Progress (2026-10-25):** waves K4 and K5 have shipped (see the ✅ wave K4 / K5 marks), including SP-02 (free-standing lace, moved here from K2) and HO-06, whose on-screen template grid came with the hooping tools. Leftovers: LT-02 is partial (10 built-in fonts, ~20 planned) and stays in K4 for a follow-up that only adds fonts; CU-06 (saved panel layout, floating panels) and CV-17 (split view) were not built and move to K6. Smaller limits inside ✅ entries: the font converter (LT-04) is desktop-only, as Kasnak Web embeds TrueType / OpenType fonts but does not convert them; OS-11 is covered by motif runs; patterned fills (FS-07) work on fills, not satin borders. HL-02 (Why? on warnings) had shipped with K3 and is now marked; OU-02 stays partial.

All 🟡 (except WIP) and ❌ entries are assigned below, each to exactly one wave. Improvements to
✅ entries are marked (+). Waves are ordered by value for effort; each can run its teams in
parallel (path ownership per docs/TEAM.md). Contract needs are described functionally — the PM
writes the actual `kasnak-core` / `EngineApi` changes before a wave starts.

### Wave K1 — Everyday editing and arranging (mostly ui; small contracts) + better image input

Entries: CV-01 (+), CV-02, CV-04, CV-05, CV-06, CV-07, CV-10, CV-11, CV-12, CV-16, CV-22 (+),
SE-02, SE-03, SE-04, SE-05, SE-07, SE-08 (+), SE-09 (+), SE-10, SE-13, SE-14 (+), IN-02, IN-03,
IN-12, IN-13, IN-14, IN-15, IN-16, AR-02, AR-06, AR-08, AR-09, AR-10, AR-11, AR-12, AR-13,
AR-14, AR-15, AR-16, SQ-02, SQ-03, SQ-13, CO-03, CO-09, HO-03, HO-04, IO-10, CU-03, CU-05, CU-08,
CU-09, HL-05.
Image-team track in parallel: IN-20, AD-03, AD-04, AD-05, AD-10.

- Why first: highest everyday value (groups, booleans, snapping, inch units, select-same,
  break apart, offsets) at mostly S effort; the engine already has booleans and offsets. The
  image track fixes the most visible gaps of image → embroidery (crop, adjust, live colour
  preview, real thread colours, click modes) without touching other teams.
- Dependencies: Reshape (WIP) should land first for IN-15/IN-16 node work; AR-14 on text needs
  the text team's "convert to objects" (LT-18, wave K4) — ship break apart for paths first.
- Contract needs:
  - **Groups**: a design-level list of named groups holding object ids (optionally nested), with
    their own visible/locked flags; sewing order stays the object list; group edits are ordinary
    undoable commands; `.kas` migration adds an empty list.
  - **Guides**: a design-level list of guide lines (orientation + position), undoable.
  - **Geometry queries on `EngineApi`**: union / subtract / intersect / divide / knife / offset /
    close / simplify returning new paths (no model change; results applied as normal commands).
  - **User hoops and machine profiles**: a way for the host to add user-defined hoops / machines to
    the catalogue (stored outside designs); a design may reference a user hoop id.
  - Units, snapping, shortcuts and UI scale are UI preferences only (no contract).
  - **Image track**: image-adjustment and crop options on the auto-digitize options, a
    colour-reduction preview call (returns a small preview image + palette), a thread-chart id for
    colour matching, and a mode for click-to-digitize (fill / satin / centre-line run / outline
    run); the existing vision-suggestion engine call exposed on `EngineApi.ai`.

### Wave K2 — Stitch quality and the everyday stitch types (stitch team; was T2)

Entries: CV-09 (+), CV-23, IN-09, IN-11, OS-04, OS-05, OS-06, OS-07, OS-08, OS-10, OS-12, FS-02, FS-12,
FS-13, FS-14, FS-16, FS-17, EF-07, EF-08, EF-09, EF-10, EF-13, EF-14, EF-18, EF-20, SQ-06, SQ-07,
SQ-11, DE-01, DE-02, DE-03, AP-03, AP-04, SP-02.

- Why: every sew-out benefits (auto-spacing, overlap removal, knockdown for towels, corner
  styles) and hobbyists ask for hand-look outlines, stipple and blanket-stitch appliqué.
- Dependencies: the density grid built for D-40 feeds the density map (CV-23) and overlap removal
  (EF-20); new generators go to a separate stitch crate (as planned for T2) so `kasnak-stitch`
  stays stable; Phase 9 sew-outs tune the new defaults.
- Contract needs:
  - **Run styles**: running-stitch parameters gain a style (plain, back, stem, blanket, alternating,
    hand-made) with its own small parameter set, plus passes and direction for repeated outlines.
  - **Open satin / layered satin / along-the-column mode** on satin parameters.
  - **Fill patterns**: tatami gains a random-offset amount; new area stitch kinds (stipple,
    cross-stitch, open fills, knockdown) each with defaults in `defaults.rs`; a density profile
    (gradient) usable by fill and satin.
  - **Satin**: automatic spacing (width → spacing), independent pull compensation per side, push
    compensation, corner style, long-satin policy.
  - **Angle lines** on closed fill/satin shapes (a list of user stitch-direction lines).
  - **Per-object**: "cut away under later objects" flag, connector override after the object
    (auto / trim / travel / stop), rough-edge effect parameters.
  - **Design settings**: start/end point policy, travel stitch length; user fabric profiles in the
    catalogue (like user hoops in K1).
  - **Appliqué**: cover style choice and an optional cut-line stage.
  - **Engine query**: density / coverage grid for the renderer.

### Wave K3 — Production, threads and output (io, formats, ui, desktop)

Entries: CV-21 (+), EF-19, CO-04, CO-05, CO-06, CO-08, CO-10, CO-11, CO-12, CO-13,
CO-14, OU-02, OU-03, OU-04, OU-05, OU-06, OU-07, OU-08, OU-11, OU-12, OU-14, IO-02, IO-07, LB-01,
LB-02, LB-03, LB-04, LB-05, LB-09, LB-10, LB-11, AP-05, MC-05, HO-06, HL-02.

- Why: small shops need worksheets, approval sheets, colorways and needle maps; hobbyists need
  brand charts, "my stash", a design library, batch conversion, cut files for appliqué and
  true-size placement prints.
- Dependencies: worksheets reuse the product preview (D-37) and the renderer's PNG output; the
  library reads `.kas` metadata (D-31); colorways must exist before per-colorway worksheets.
- Contract needs:
  - **Colorways**: a design-level list of named alternative palettes (same length as the palette;
    objects keep palette indices), the active colorway, and a fabric colour per colorway;
    export and render take a colorway.
  - **Needle assignment**: a mapping from palette slot to needle number, stored per design (and
    remembered per machine by the app); writers use it where formats support needle data.
  - **Thread usage**: statistics gain thread length per thread (top and estimated bobbin).
  - **Machine-file import options**: an options record for opening machine files (minimum stitch,
    merge identical consecutive colours, map to chart, lenient read).
  - **Reports**: a report request (kind: worksheet / approval / placement / contact sheet,
    sections, logo asset, colorway) answered by a PDF byte stream (desktop) — new io API.
  - **Vector export**: outlines (and optionally stitches) as SVG; appliqué piece outlines.
  - User thread charts in the catalogue (import `.kasthreads` / CSV), like user hoops.

### Wave K4 — Lettering and personalisation (text, ui, io)

Entries: LT-02, LT-04, LT-10, LT-11, LT-14 (+), LT-15, LT-16, LT-17, LT-18, LT-19, LT-20,
LT-21, LT-22, LT-23, LT-24, AR-17, AR-21, LB-07, LB-08, AD-06, OS-13.

- Why: monograms, envelopes, per-letter tweaks and team names are among the most requested
  hobby and shop tools; more fonts lift every lettering job.
- Dependencies: envelopes and per-letter handles reuse the Reshape handle framework (WIP);
  monograms and frames use the element library (LB-07); team names batch-export uses K3's export
  set; guide objects (OS-13) are needed for "outlines only" tracing (AD-06) and template layouts.
- Contract needs:
  - **Per-glyph overrides** on text: offset, rotation, scale, thread per glyph index.
  - **Envelope** on text (kind + control amounts; free-form = control points), also usable by
    other objects (AR-21).
  - **Text effects**: border (stitch type, width, offset, thread), shadow (offset, thread),
    alternating threads; recommended size range exposed per font; vertical layout flag; option for
    letter order (left-to-right / centre-out).
  - **Guide objects**: an object flag "guide / never stitched".
  - **Placeholders and rosters**: a text object can be marked as a placeholder; the design holds a
    roster (list of values per placeholder); a batch export API produces one pattern per roster
    row or one combined pattern with stops.
  - **Elements and fonts as assets**: a library format for reusable elements (a `.kas` subset)
    and `FontRef::Embedded` / user `.kasfont` fonts through the asset API.

### Wave K5 — Large layouts, repeats and decorative patterns (engine, stitch, ui, formats)

Entries: HO-07, HO-08, HO-09, HO-10, HO-11, AR-18, AR-19, AR-20, OS-09, OS-11, FS-05, FS-06,
FS-07, FS-08, FS-09, FS-10, FS-11, FS-18, SQ-09, SQ-10, AP-06, AP-07, CU-06, CU-07, CV-17,
SM-03, SM-04.

- Why: multi-hooping is the top home-hoop request (PLAN §4.1b moved it to 1.0); symmetry,
  arrays and motifs give hobbyists decorative power; branching / redwork reduce trims further.
- Dependencies: knife / divide (K1) for split lines; groups (K1) for arrays and symmetry; styles
  (CU-07) and the motif library share the element library (K4); simulator (D-41) hosts the
  "insert trim here" / "split here" actions.
- Contract needs:
  - **Hoopings**: a design-level list of hoop placements (hoop id, position, rotation), split
    guide lines with overlap, registration-mark and basting options; planning and export per
    hooping (one pattern per hooping).
  - **Motifs**: a motif definition (small run path or stitch pattern with an anchor) stored as a
    design asset and in a user library; run and fill parameters reference a motif.
  - **Pattern fills and guides**: fill parameters reference a pattern (library or user) and may
    carry one or two guide curves, a radial centre, split lines, a stamp outline.
  - **Branch units**: a way to declare that several objects sew as one routed unit (keeping them
    editable); redwork is a routed unit with start = end.
  - **Function pins**: per-object pins "trim / stop / colour change after stitch near point P"
    that survive regeneration; a split-object command.
  - **Styles**: named parameter presets stored per user (and optionally embedded in a design).

### Wave K6 — Later / research (Post-1.0 candidates)

Entries: FS-15, FS-19, DE-04, SP-01, SP-03, SM-02, SM-05, SM-06, SM-07, AD-08, AD-09, AD-11,
AD-12, LT-05, IO-03, IO-04, IO-11, CV-14 (+), HL-04, CU-06, CV-17.

- SM-06 / SM-07 (recognising objects in machine files, smart resize) are high value but research
  heavy; start with a spike on the anime / goat test files.
- Photo stitch (AD-08 / AD-09) and puff (SP-01) are attractive but need sew-out tuning
  (Phase 9) before they are worth shipping.
- Contract needs: new stitch kinds for puff and buttonhole; photo-stitch options; a
  recognition command that turns `Stitches` objects into normal objects; a speed hint per
  object.

### Mapping to the older T-waves (tools-parity.md)

T1 is done except the full Reshape (WIP); T2 ≈ K2; T3 is split between K1 (groups, break apart,
booleans, offsets), K3 (colorways, worksheet) and K5 (branching); T4 ≈ K4 (monograms) + K5
(multi-hooping) + K6 (puff).

---

## 4. Sources

Public vendor user documentation and product pages, read as a user (PLAN §1.3), summarised in
our own words; no text, screenshots, names of trademarked tools, icons or layouts were copied:

- EmbroideryStudio e4 online help, main contents —
  https://docs.wilcom.com/embroiderystudio/e4/en/MainHelp/PART_Help/PART_Help.htm
- … Embroidery digitizing — https://docs.wilcom.com/embroiderystudio/e4/en/MainHelp/Digitizing/PART_Digitizing/PART_Digitizing.htm
- … Stitch types — https://docs.wilcom.com/embroiderystudio/e4/en/MainHelp/Digitizing/stitches/Stitch_Types.htm,
  Satin_stitching.htm, Tatami_stitching.htm, Simple_outlines.htm, Decorative_embroidery.htm (same folder)
- … Stitch quality — https://docs.wilcom.com/embroiderystudio/e4/en/MainHelp/Quality/PART_Quality/PART_Quality.htm,
  …/Quality/quality/Optimizing_Stitch_Quality.htm, …/Quality/connectors/Embroidery_Connectors.htm,
  …/Quality/underlays/Underlay_Pull_Compensation.htm
- … Modifying designs — https://docs.wilcom.com/embroiderystudio/e4/en/MainHelp/Modifying/PART_Modifying/PART_Modifying.htm
- … Decorative embroidery — https://docs.wilcom.com/embroiderystudio/e4/en/MainHelp/Decorative/PART_Decorative/PART_Decorative.htm
- … Embroidery lettering — https://docs.wilcom.com/embroiderystudio/e4/en/MainHelp/Lettering/PART_Lettering/PART_Lettering.htm
- … Digitizing with artwork — https://docs.wilcom.com/embroiderystudio/e4/en/MainHelp/Automatic/PART_Automatic/PART_Automatic.htm
- … Applied decoration — https://docs.wilcom.com/embroiderystudio/e4/en/MainHelp/Applied/PART_Applied/PART_Applied.htm
- … Embroidery production — https://docs.wilcom.com/embroiderystudio/e4/en/MainHelp/Production/PART_Production/PART_Production.htm,
  …/Production/hoops/Design_Hooping.htm, …/Production/reports/Design_Reports.htm
- … File management — https://docs.wilcom.com/embroiderystudio/e4/en/MainHelp/Management/PART_Management/PART_Management.htm
- Quick Reference (public PDF, menus, toolbars and shortcuts; used as the tool inventory) —
  https://docs.wilcom.com/embroiderystudio/28/en/downloads/QuickReference.pdf
- Release feature overviews —
  https://wilcom.com/resources/blog/top-10-new-features-of-wilcom-embroiderystudio-2025 and
  https://wilcom.com/resources/blog/10-reasons-to-love-embroiderystudio-2026

**Reverse-engineering notes (`D:\wilcom-re-notes`, D-29): not used.** Only the folder's file
listing was seen; no file in it was opened, because the public documentation above already
names every user-facing tool. Nothing in this catalogue comes from that folder.

Kasnak's current state was taken from PLAN.md, docs/tools-parity.md, docs/ui.md,
docs/engine/*.md, docs/formats/README.md, README.md and the code (`kasnak-core` model, UI action
registry, `EngineApi`).
