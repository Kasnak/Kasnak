# Kasnak

**Kasnak** (Turkish for *embroidery hoop*) is a free, open-source embroidery design tool.
Create machine-embroidery designs from shapes, text or images, with AI assistance, and export
them to your machine's format.

- **Desktop app** for Windows (macOS and Linux builds are prepared) — Tauri + React, Rust engine
- **Kasnak Web**: a lighter edition that runs entirely in your browser (WASM, works offline)
- **Stitch types:** running/bean, satin (turning or fixed angle; columns, satin lines, border
  loops), tatami fill, contour/spiral fill, applique, manual stitches
- **Automatic underlay, pull compensation, lock stitches, trims and sewing order**
- **Lettering:** built-in Kasnak fonts (Turkish included) and the fonts on your computer, on
  lines, arcs, circles and paths
- **Image to embroidery** with satin line art, layering and click-to-digitize on a tracing image
- **Tabs**, tracing images, product preview on garments, realistic thread view, simulator
- **AI assistant** with your own key (OpenAI, Anthropic, Gemini) or a local model (Ollama,
  LM Studio), and **MCP** so AI apps (Claude Desktop/Code, Cursor…) and browser agents (WebMCP)
  can work on your design — every change can be undone
- **Machine formats:** DST, VP3, PES, JEF, EXP (read and write); EMB files show their preview
- Open native format `.kas` with thumbnails in Windows Explorer

> Status: early development (0.1). See [`PLAN.md`](PLAN.md) for the master plan, decisions and
> roadmap, and [`docs/`](docs/) for architecture, formats, algorithms and the team handbook.

## Repository layout

```
crates/      Rust engine (core, geometry, stitches, planning, formats, files, text, image,
             render, AI, tools, MCP, CLI, wasm)
apps/        desktop (Tauri) and web front ends
packages/    shared TypeScript packages (UI, renderer, engine API, wasm adapter, garments)
docs/        architecture, algorithms, formats, QA/UX reports, team handbook
tests/       samples, end-to-end and QA checks
```

## Building

Prerequisites: Rust (stable, 1.88+), Node.js 20+, pnpm, and the
[Tauri prerequisites](https://tauri.app/start/prerequisites/) for your OS.

```bash
cargo test --workspace                     # engine
cargo run -p kasnak-cli -- --help          # command-line tool
pnpm install
pnpm desktop:dev                           # desktop app in development mode
pnpm web:dev                               # web edition
```

## License

AGPL-3.0-or-later. See [LICENSE](LICENSE). Kasnak is written from scratch; see
[CONTRIBUTING.md](CONTRIBUTING.md) for the clean-room rules.
