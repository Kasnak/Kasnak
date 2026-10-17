# Changelog

All notable changes to Kasnak are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses
[Semantic Versioning](https://semver.org/).

## [Unreleased] — first working build (2026-10-17)

### Added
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
