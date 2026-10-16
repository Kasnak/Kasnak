# Kasnak

**Kasnak** (Turkish for *embroidery hoop*) is a free, open-source embroidery design tool.
Create machine-embroidery designs from shapes, text or images, with AI assistance, and export
them to your machine's format.

- **Desktop app** for Windows, macOS and Linux (Tauri + React, Rust engine)
- **Kasnak Web**: a lighter version that runs entirely in your browser
- **Stitch types:** running/bean, satin, tatami fill, contour/spiral fill, applique, manual
- **Automatic underlay, pull compensation, lock stitches, trims and sewing order**
- **Lettering** with the fonts installed on your computer
- **Auto-digitize** images into editable embroidery objects
- **AI assistant** with your own API key (OpenAI, Anthropic, Gemini) or a local model (Ollama, LM Studio)
- **Machine formats:** DST, VP3, PES, JEF, EXP (read and write)
- Open native format: `.kas`

> Status: early development (0.1). See [`PLAN.md`](PLAN.md) for the master plan and roadmap.

## Repository layout

```
crates/      Rust engine (core model, geometry, stitches, planning, formats, files, text, image, AI, CLI)
apps/        desktop (Tauri) and web front ends
packages/    shared TypeScript packages (UI, renderer, engine API)
docs/        architecture, algorithms, formats, team handbook
tests/       samples and end-to-end tests
```

## Building

Prerequisites: Rust (stable), Node.js 20+, pnpm, and the
[Tauri prerequisites](https://tauri.app/start/prerequisites/) for your OS.

```bash
cargo test --workspace          # engine
cargo run -p kasnak-cli -- --help
pnpm install
pnpm desktop:dev                # desktop app in development mode
pnpm web:dev                    # web lite edition
```

## License

GPL-3.0-or-later. See [LICENSE](LICENSE). Kasnak is written from scratch; see
[CONTRIBUTING.md](CONTRIBUTING.md) for the clean-room rules.
