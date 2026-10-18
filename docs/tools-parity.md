# Tool parity plan

> **Superseded (2026-10-18)** by [tools-catalogue.md](tools-catalogue.md) (PLAN.md D-42), which lists
> every tool with its status and delivery wave (K1–K6). Kept for history.

Owner request (2026-10-17): Kasnak should offer the tools a professional digitizer expects from
a full commercial suite (reference: the owner's screenshots of a commercial digitizing
program's menus, toolbars and object properties). Kasnak implements **the same functions with
its own design** — feature ideas are industry knowledge; no code, icons, layouts, names or data
are copied (PLAN.md D-12, §15.4). Nothing here comes from reverse-engineering material (D-29).

Status: ✅ in Kasnak · 🟡 partial · ❌ missing. Wave = planned delivery.

## 1. Digitizing input tools

| Function | Kasnak | Wave |
|---|---|---|
| Select, marquee, move/scale/rotate handles | ✅ | — |
| Node editing (reshape), add/delete/convert nodes | 🟡 paths + rails | — |
| Shapes: rectangle, ellipse/circle, polygon, star, line | ✅ | — |
| Pen (Bézier) and freehand | ✅ | — |
| Satin line along a centre line (fixed width) | ✅ | — |
| **Satin column from two rails** (click left/right points, turning satin) | 🟡 engine only | T1 |
| **Closed-shape / open-shape digitizing** (left click = corner, right click = curve point; uses the current "new fills" / "new lines" stitch type) | ❌ | T1 (owner request 2026-10-18) |
| **Reshape** for every object type (points, segments, holes, column rungs, text baselines, individual stitches of imported files; live stitches; snap) | 🟡 | T1 (owner request 2026-10-18) |
| **Complex fill with holes** (outline, then add holes) | 🟡 via SVG/booleans | T1 |
| **Manual stitches** (place needle points one by one) | 🟡 engine only | T1 |
| Applique (placement, tack-down, cover, stops) | ✅ stitch type | T1 (own tool button) |
| **Tracing backdrop image** (place, fade, lock) | ❌ | T1 |
| **Click-to-digitize** a region of the backdrop | ❌ | T1 |
| Auto-digitize whole image | ✅ | improving now |
| Lettering on line/arc/circle/path, built-in + system fonts | ✅ | — |
| Monogram templates (letters + ornaments/borders) | ❌ | T4 |
| Measure, rulers, grid | ✅ | — |

## 2. Outline (line) stitch styles

| Function | Kasnak | Wave |
|---|---|---|
| Run, triple/bean run | ✅ | — |
| Satin outline / border loop | ✅ | — |
| **Backstitch, stem stitch** | ❌ | T2 |
| **Blanket / E-stitch** (applique edges) | ❌ | T2 |
| **Zig-zag run** | ❌ | T2 |
| **Motif run** (repeating small pattern along a line) | ❌ | T2 |

## 3. Fill styles

| Function | Kasnak | Wave |
|---|---|---|
| Satin fill (turning / fixed angle) | ✅ | — |
| Tatami fill with angle, density, stagger, underlay | ✅ | — |
| Contour and spiral fill | ✅ | — |
| **Radial fill** (rows from a centre point) | ❌ | T2 |
| **Pattern (program-split) tatami** — needle points form embossed patterns | ❌ | T2 |
| **Gradient density fill** | ❌ | T2 |
| **Stipple / meander fill** | ❌ | T2 |
| **Cross-stitch fill** | ❌ | T2 |
| **Motif fill** (tiled small motifs) | ❌ | T3 |
| Curved / guided fill (rows follow a curve) | ❌ | T3 |
| 3D puff (raised satin over foam) | ❌ | T4 |

## 4. Object properties and effects

| Function | Kasnak | Wave |
|---|---|---|
| Density, stitch length, angle (all area stitches) | ✅ | — |
| Pull compensation, underlay (auto + manual layers), lock stitches | ✅ | — |
| Auto split for wide satin, minimum stitch length | ✅ | — |
| **Satin auto-spacing** (narrow columns get denser) | ❌ | T2 |
| Short stitches on curves | ✅ | — |
| Entry/exit points | ✅ | — |
| **Connectors per object** (trim / tie-off / travel overrides) | 🟡 design-level only | T3 |
| **Remove overlaps** (drop hidden stitching under upper objects) | ❌ | T2 |

## 5. Arrange and edit

| Function | Kasnak | Wave |
|---|---|---|
| Align / distribute, mirror, rotate, numeric position and size | ✅ | — |
| Undo/redo, copy/paste, duplicate | ✅ | — |
| **Groups** (group/ungroup, select group) | ❌ | T3 |
| **Break apart / combine** | ❌ | T3 |
| **Skew** | ❌ | T3 |
| Boolean union/subtract/intersect | 🟡 engine only | T3 |
| **Offset outline around a selection** | 🟡 single shape ("Add satin border") | T3 |
| **Branching** (merge same-colour objects into one run with hidden travel) | ❌ | T3 |
| Sequence list, auto-sequence, colour blocks | ✅ | — |

## 6. Design, threads and output

| Function | Kasnak | Wave |
|---|---|---|
| Machine, hoop, fabric profiles, validation | ✅ | — |
| Thread charts, colour matching | ✅ | — |
| **Colorways** (alternative thread sets) | ❌ | T3 |
| Stitch player / simulator, realistic view | ✅ | — |
| **Production worksheet** (print/PDF: size, stitches, colours, sequence, time) | ❌ | T3 |
| **EMB files: preview + metadata, guidance to export stitches** (D-34) | ❌ | T1 |
| Multi-hooping, team names, product visualizer | ❌ | T4 / Post |

## Waves

- **T1** — input tools + EMB preview + tracing backdrop + click-to-digitize (UI, image, io, desktop, web).
- **T2** — new stitch styles, satin auto-spacing, remove overlaps (core contract by PM, stitch generators
  in a new `kasnak-patterns` crate so the stitch team keeps its own crate).
- **T3** — groups, break apart/combine, skew, booleans in the UI, branching, colorways, worksheet.
- **T4** — monograms, 3D puff, multi-hooping.
