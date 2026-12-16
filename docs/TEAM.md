# Kasnak team handbook

> Since the repository is public (2026-12-16), every change comes in as a pull request: see
> [`AGENTS.md`](../AGENTS.md). Where this handbook says "the PM commits", read "the PM opens the pull request".

Read this **and** `PLAN.md` before writing code. `PLAN.md` says *what* we build; this file says
*how the team works* and *who owns what*.

## 1. Roles

| Team (agent) | Owns (only these paths) | Mission |
|---|---|---|
| **PM** | `crates/kasnak-core`, `packages/engine-api`, `Cargo.toml`, `package.json`, `pnpm-workspace.yaml`, `tsconfig.base.json` (root), `PLAN.md`, `docs/TEAM.md`, `docs/contracts.md`, `README.md`, `CONTRIBUTING.md`, git | Contracts, integration, decisions, merges |
| **formats** | `crates/kasnak-formats`, `crates/kasnak-threads`, `docs/formats/` (except `kas.md`), `tests/samples/machine/` | Machine file formats + color science |
| **stitch** | `crates/kasnak-geom`, `crates/kasnak-stitch`, `docs/engine/geometry.md`, `docs/engine/stitches.md` | Geometry toolkit + all stitch generators |
| **engine** | `crates/kasnak-plan`, `crates/kasnak-engine`, `crates/kasnak-cli`, `docs/engine/planning.md`, `docs/engine/engine.md`, `docs/cli.md`, `tests/e2e/` | Planning, engine facade, CLI, end-to-end tests |
| **io** | `crates/kasnak-file`, `crates/kasnak-svg`, `crates/kasnak-render`, `docs/formats/kas.md`, `docs/formats/kas.schema.json`, `tests/samples/svg/` | `.kas` files, SVG import, PNG rendering |
| **text** | `crates/kasnak-text`, `docs/engine/lettering.md` | Lettering / fonts |
| **image** | `crates/kasnak-image`, `docs/engine/auto-digitize.md`, `tests/samples/images/` | Auto-digitizing |
| **ai** | `crates/kasnak-ai`, `crates/kasnak-tools`, `docs/ai.md` | AI providers, keychain, assistant tools |
| **renderer** | `packages/renderer`, `docs/renderer.md` | WebGL2 stitch renderer (flat + realistic) |
| **ui** | `packages/ui`, `docs/ui.md` | Shared React UI used by desktop and web |
| **desktop** | `apps/desktop/**` (incl. `src-tauri`), `docs/desktop.md` | Tauri desktop app: IPC adapter, host services, AI wiring, packaging |
| **web** | `crates/kasnak-wasm`, `packages/engine-wasm`, `apps/web/**`, `apps/site/**`, `docs/web.md` | WASM bindings, worker adapter, web lite app, website |
| **mcp** | `crates/kasnak-mcp`, `docs/mcp.md` | MCP server library + `kasnak-mcp` binary (stdio, local HTTP, app bridge) |
| **visual** | `packages/garments`, `docs/garments.md` | Original garment/product artwork and placement data for the product preview |
| **ux** | `docs/ux/**` | UX review of the whole app; reports findings, does not change code |
| **qa** (wave 2) | `tests/**` not owned above, `docs/qa.md` | Cross-team testing and bug reports |

**Never edit files outside your paths.** If you need something from another team's crate or a
change to `kasnak-core`, do not edit it: work around it locally and list the request under
"Requests to PM" in your final report. The PM resolves cross-team needs.

Exception: the **desktop** team may add `"apps/desktop/src-tauri"` to `members` in the root
`Cargo.toml` (that single line only), **after** the crate exists and compiles.

## 2. Shared checkout rules (important — we all work in `D:\KasnakDev` at the same time)

1. **Keep your crate compiling at all times.** Other teams compile your crate as a dependency.
   Make changes in small steps and run `cargo check -p <your-crate>` after each step. Never leave
   a half-written module overnight; stub it instead.
2. **Never change a frozen public signature** (marked "Frozen public API" in crate docs and listed
   in `docs/contracts.md`). Adding new public items is fine.
3. If a crate you depend on fails to compile, it is probably mid-edit by its owner: wait a minute
   and retry. Do **not** fix it yourself.
4. **Every team uses its own target directory** so builds never block each other:
   `CARGO_TARGET_DIR=D:/KasnakDev/target-<team>` and `CARGO_BUILD_JOBS=4` on every cargo command
   (shell state does not persist between tool calls, so set them in each command).
   **Creating a crate:** write `src/lib.rs` first, then `Cargo.toml`, so `crates/*` never contains
   a directory without a valid manifest (that breaks the workspace for everyone).
   **Frontend:** dependencies are pre-installed by the PM. To add one: `pnpm --filter <pkg> add <dep>`
   (retry if pnpm reports a lock). Never delete `node_modules` or run `pnpm install --force`.
   Never `cd` into another team's directory to run builds there.
5. Do **not** run: `cargo clean`, `cargo update` (workspace-wide), `cargo fmt --all`, `git commit`,
   `git checkout`, `git stash`, `git reset`, or anything that deletes files outside your paths.
   `git status` / `git diff` are fine. Format only your crates: `cargo fmt -p <crate>`.
6. Build/test only your crates: `cargo test -p <crate>`, `cargo clippy -p <crate> --all-targets --no-deps -- -D warnings`
   (`--no-deps` so other teams' mid-edit crates don't fail your lint run; the PM runs the full
   workspace clippy at integration).
7. Adding dependencies: use `cargo add -p <your-crate> <dep>`. Allowed licenses: MIT, Apache-2.0,
   BSD, Zlib, ISC, MPL-2.0, Unicode, CC0, AGPL-3.0-compatible (the GPL-3.0 family and LGPL included). No AGPL-incompatible or proprietary
   dependencies. Prefer few, well-maintained crates.
8. **WebAssembly compatibility:** everything in the engine chain (`kasnak-core`, `geom`, `stitch`,
   `plan`, `formats`, `threads`, `file`, `svg`, `render`, `text`, `image`, `engine`) must compile
   for `wasm32-unknown-unknown`. No `tokio`, no network, no threads required, no filesystem access
   in those crates except behind `#[cfg(not(target_arch = "wasm32"))]`. `rayon` is allowed only
   behind such a cfg.

## 3. Clean-room rules (non-negotiable)

1. Write everything from scratch. Do **not** copy code from Ink/Stitch, pyembroidery,
   libembroidery, Embroidermodder or any other project — not even "small" snippets.
2. You may read public format descriptions and documentation to understand *concepts*.
3. **Never read or use anything from `C:\Program Files\Wilcom` or any other installed embroidery
   software** (binaries, thread charts, fonts, samples, help files).
4. Fixed palettes required by formats (e.g. Brother/Janome thread palettes) are interoperability
   facts; source them from public documentation and note the source in a comment.
5. Fonts: never bundle fonts unless their license allows redistribution (SIL OFL etc.).

## 4. Engineering standards

- Rust edition 2024, `rustfmt.toml` at repo root, `clippy -D warnings` clean for your crates.
- Public items documented. Each crate has a module-level doc explaining design and limits.
- Tests: unit tests for every algorithm; golden/round-trip tests where applicable. Property
  tests welcome (`proptest` as dev-dependency).
- No panics on bad input in library code: return `kasnak_core::Error`. Readers of external files
  must be robust to corrupted/hostile data (bounds checks, size limits).
- Units: millimetres (`f64`), Y down (D-11). Convert only at boundaries.
- Performance: avoid quadratic algorithms on stitch counts; a 100k-stitch design must plan in
  well under a second in release mode.
- Frontend: TypeScript strict mode, React function components, no `any` unless justified.

## 5. Definition of done (per team)

1. Your crate(s) implement the frozen API fully, with tests passing:
   `cargo test -p <crate>` and `cargo clippy -p <crate> -- -D warnings`.
2. Your docs file(s) describe design, algorithms, parameters, limits and known gaps.
3. Final report (your last message) in this format:

```
## <team> report
### Done
- ...
### Public API (additions beyond the frozen contract)
- ...
### Tests
- command + result summary
### Known gaps / TODO
- ...
### Requests to PM
- ...
### Decisions I made
- ...
```

## 6. Contracts

See `docs/contracts.md` for the frozen APIs and the JSON shapes used by the front ends.
