# Changelog

All notable changes to Kasnak are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses
[Semantic Versioning](https://semver.org/).

Every build handed out gets a new version (PLAN.md D-65): the minor number goes up with new
features, the last number with fixes. The version is shown in Help ▸ About, in Settings, in
Windows' Settings ▸ Apps and in the installer's file name. A "+" after the commit in About means
the build was made from uncommitted changes.

## [0.2.0] — 2026-10-27

New workspace layout, from the owner's first test of 0.1.0.

### Changed
- Right panel: only the stitch settings stay there, in named groups that fold open and shut and
  are remembered. Style menu and guide toggle in the panel header; the panel can be hidden
  (Shift+P).
- Function panel: the settings of design functions open over the canvas, attached to the right
  panel; the design area never moves and stays clickable. Collapse to a tab and reopen (Shift+Y).
  In it: linked copies (mirror / wreath / array), motif from a line, envelope, styles, element
  library, add frame, monogram designer, save element, outline / divide / simplify / fill holes /
  step and repeat, image to embroidery, hooping, name list, font converter.
- Decorating from a bar above the selected object; position and size in the bar under the canvas;
  trims, stops, entry / exit and pins in the sewing-order strip.
- Windows installer installs for all users in `C:\Program Files\Kasnak` (one permission prompt).

### Added
- Help ▸ About with the version, build date and commit.

### Fixed
- Making mirror / wreath copies shows their settings at once and keeps the original selected.
- The side panel no longer jumps to the top after an action; buttons keep their layout.
- Undo labels of styles and "convert text to objects" in Turkish.

## [0.1.0] — 2026-10-17 … 2026-10-25

### Added
- Waves K1–K5 of the tools catalogue (257 of 293 tools): everyday editing and arranging, stitch
  quality and stitch types, production and reports, lettering with 10 fonts and the Outline stitch,
  team names, multi-hooping, linked copies, motifs and patterned fills, lace, original ornaments,
  frames and monograms, AI assistant and MCP tools.
- First working build (2026-10-17):
  - Rust engine: geometry, all stitch generators (run/bean, satin with automatic or fixed
    angle, tatami, contour/spiral, applique, manual), underlay, pull compensation, planning with
    lock stitches, travel/jump/trim and auto-sequence, validation and statistics.
  - Machine formats DST, VP3 (with thread cuts), PES/PEC, JEF, EXP; CIEDE2000 thread matching;
    EMB preview and metadata (design data is never read).
  - `.kas` design files with metadata, 512 px thumbnail, tracing-image assets and migrations.
  - SVG import, image to embroidery (satin line art, layering, click-to-digitize), built-in
    lettering fonts and system fonts.
  - Desktop app (Tauri 2): tabs, tracing image, product preview, AI assistant, MCP server,
    Explorer thumbnails, autosave and crash recovery, NSIS installer.
  - Kasnak Web (WASM): the same editor in the browser, tabs, WebMCP, offline PWA.
  - `kasnak` command-line tool and `kasnak-mcp` server.

### Changed
- Stitch density is measured the industry way (D-33): about twice the thread per area of
  the first prototype, matching a professional reference design.
