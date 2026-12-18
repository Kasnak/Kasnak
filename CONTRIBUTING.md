# Contributing to Kasnak

Kasnak is free embroidery software for everyone who can't or won't pay hundreds of dollars for a digitizer. A fix you
make reaches every user: installed copies are offered each new version, and [app.kasnak.org](https://app.kasnak.org)
moves to it with the same release.

You don't need to write code to help. The most useful contributions, in order:

1. [A sew-out report](#report-a-sew-out) from your machine.
2. [A bug report](#report-a-bug-or-ask-for-a-feature) with the file that shows the problem.
3. [A corrected translation](#fix-a-translation).
4. [A machine or hoop](#add-a-machine-or-hoop) Kasnak doesn't know yet.
5. [Code](#work-on-the-code).

## Report a sew-out

Kasnak's previews are simulations. Only a real machine shows whether a design sews well, and we can't own every
machine, so this helps the most.

1. Open or make a design. No design at hand? Open one of the `.kas` files in [`tests/sewout`](tests/sewout).
2. Export it in your machine's format.
3. Sew it on scrap fabric with the stabiliser you would normally use.
4. Open a [sew-out report](https://github.com/Kasnak/Kasnak/issues/new?template=machine_test.md): machine and format,
   fabric and stabiliser, photos of the front and the back, and the `.kas` and machine file.

A sew-out that went well is worth reporting too: it tells us which machines are confirmed.

## Report a bug or ask for a feature

- [Bug report](https://github.com/Kasnak/Kasnak/issues/new?template=bug_report.md): what you did, what you expected,
  what happened, Kasnak's version (Help ▸ About), and the design file if it is yours to share.
- [Feature request](https://github.com/Kasnak/Kasnak/issues/new?template=feature_request.md): what you want to make
  and why. If another program does it well, describe it in your own words; don't attach that program's files.
- Share only designs, photos and artwork you have the right to share.

## Fix a translation

German, French and Spanish were machine-translated and are marked beta in Settings ▸ Language. To correct a term:

1. Find it in [`docs/i18n-glossary.md`](docs/i18n-glossary.md), the list of terms every translation uses.
2. Change the glossary and the strings in `packages/ui/src/i18n/<language>/` in the same pull request. English
   (`packages/ui/src/i18n/en.ts`) is the source.
3. Run `pnpm --filter @kasnak/ui test`. It checks that every language has exactly the English keys and the same
   `{{placeholders}}`.

Not a programmer? Open an issue with a screenshot, the text and what it should say. For a new language, open an issue
first.

## Add a machine or hoop

[Kasnak's machine list](https://kasnak.org/machines/) comes from the makers' own public specifications. To add a
machine or a hoop, open an issue with:

- brand and model, and the file formats it reads;
- the sewing field, and each hoop's name and size, and whether it comes with the machine or is sold separately;
- a link to the maker's specification page or manual for each fact.

A maintainer adds it with `scripts/import-machines.mjs --strict`, which checks every entry: a known class, formats
Kasnak writes, numbers in range, hoops inside the sewing field, unique ids. Facts copied from another program's
machine list are not accepted. Machines already in the list keep their ids and values (`kasnak-core/tests/machines.rs`
pins them), so saved designs open with the same machine and hoop.

## Fonts and thread charts

- **Fonts.** A built-in font must have a licence that allows redistribution, such as the SIL Open Font License. Name
  the source and the licence. Open an issue first: every built-in font is converted and tuned for embroidery, and each
  one makes the download bigger. The desktop app can already sew any font on your computer.
- **Thread charts.** Kasnak ships no brand charts (Madeira, Isacord, …; PLAN.md D-18, D-51). Users import their own,
  as CSV or `.kasthreads`. Pull requests that add a brand chart are declined.

## What we can't accept

Kasnak is written from scratch. A change is declined when:

1. it contains code, data or assets from proprietary embroidery software or its installation folders (thread charts,
   fonts, templates, help files, sample designs), or what was learned by taking such software apart;
2. it copies code from other embroidery projects (Ink/Stitch, pyembroidery, libembroidery, Embroidermodder, Zigzag, …).
   Reading their documentation to understand a concept is fine; the code you write is your own;
3. it adds fonts, pictures or designs without a licence that allows redistribution, or other people's designs or
   photos without their permission;
4. it uses brand or format names other than to describe ("exports to Brother PES");
5. it changes how designs already saved sew (see [below](#designs-already-saved-must-sew-the-same));
6. it contains keys, tokens, passwords, e-mail or street addresses.

## Work on the code

### Build

You need Rust (stable, 1.88 or newer), Node.js 20 or newer, pnpm, and the
[Tauri prerequisites](https://tauri.app/start/prerequisites/) for your system.

```bash
pnpm install
pnpm desktop:dev                           # the desktop app
pnpm web:dev                               # the browser edition
cargo run -p kasnak-cli -- --help          # the command-line tool
cargo test --workspace                     # the engine's tests
```

### Where things are

| Folder | What it does |
|---|---|
| `crates/kasnak-core` | The shared model: designs, objects, stitch settings, machines, commands. Its JSON is what the Rust engine and the TypeScript front ends exchange. |
| `crates/kasnak-geom`, `kasnak-stitch` | Geometry, and every stitch type |
| `crates/kasnak-plan`, `kasnak-engine` | Sewing order, connectors, trims and locks; the engine with undo that the apps talk to |
| `crates/kasnak-formats`, `kasnak-threads` | Machine files (DST, PES, JEF, VP3, EXP) and thread colours |
| `crates/kasnak-file`, `kasnak-svg` | `.kas` design files; SVG, PDF and DXF import and vector export |
| `crates/kasnak-text`, `kasnak-image` | Lettering and fonts; pictures to stitches |
| `crates/kasnak-render`, `kasnak-report`, `kasnak-measure` | PNG previews, PDF worksheets, stitch measurements |
| `crates/kasnak-ai`, `kasnak-tools`, `kasnak-mcp` | The optional AI assistant (desktop only), the tools it shares with AI apps, the MCP server |
| `crates/kasnak-cli`, `kasnak-wasm` | The command-line tool; the engine as WebAssembly for the browser |
| `packages/ui` | The React interface, shared by the desktop app and the browser edition |
| `packages/renderer` | The WebGL stitch view |
| `packages/engine-api`, `engine-wasm` | The engine's TypeScript interface, and its adapter for the browser |
| `packages/elements`, `garments` | Ornaments, frames and monogram layouts; the garment pictures of the product preview |
| `apps/desktop`, `apps/web`, `apps/site` | The Tauri desktop app, Kasnak Web, and kasnak.org |
| `docs/` | How every part works. Start with [`PLAN.md`](PLAN.md): its numbered decisions (D-…) say why things are as they are. |

### Checks

CI runs these on every pull request, and all of them must pass:

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings    # on Windows, macOS and Linux
cargo test --workspace                                   # on Windows, macOS and Linux
cargo check -p kasnak-engine -p kasnak-wasm --target wasm32-unknown-unknown
pnpm typecheck && pnpm test
```

It also checks the licences and security advisories of every Rust dependency with `cargo deny`. While you work,
`cargo test -p <crate>` for the crates you touched is enough.

### Rules

- Units are millimetres, Y axis down. Library code never panics on bad input; it returns errors.
- One user action is one undo step.
- `kasnak-engine` and the crates it uses must keep building for WebAssembly, where there are no threads, files or
  network (the CI check above). Desktop-only work belongs in `kasnak-ai` and `apps/desktop`.
- Keep it small. A new dependency needs a reason in the pull request, and Kasnak Web's download has a budget
  (gzipped WASM under 3 MB, PLAN.md D-63).
- The interface is shared by desktop and web. Settings for a function open in a panel beside the right-hand panel,
  never in a dialog that blocks the design. Every new text goes into every language file; the test above checks it.
- AI stays optional. Kasnak works fully without it, and nothing calls an AI provider without a user action.

### Designs already saved must sew the same

Someone may have a design that sews well today. A change must not make it sew differently without them asking for it
(PLAN.md D-31, D-45):

- A field missing in an older `.kas` file loads with the old behaviour.
- A change to how stitches are made applies to designs with a new `DEFAULTS_VERSION` (`kasnak-core/src/defaults.rs`).
  Older designs keep the old stitches until the user chooses *Update to current defaults*.
- In the pull request, show numbers before and after (stitch count, thread length, the measurements of
  `kasnak-measure`) and that a design saved before your change still sews the same.

### Files and interfaces others rely on

- **`.kas` files** ([`docs/formats/kas.md`](docs/formats/kas.md), `kas.schema.json`): Kasnak opens every older file.
  Add fields; never rename or remove one.
- **The engine's interface** ([`docs/contracts.md`](docs/contracts.md)): its signatures are frozen. Additions are fine.

## Pull requests

1. For anything bigger than a small fix, open an issue first, so nobody works on something that doesn't fit.
2. Fork the repository (maintainers: a branch here) and start from the newest `main`: `feat/…`, `fix/…`, `docs/…`.
3. Keep it to one topic. Fill in the template: what changed, why, how you tested it. Interface changes need a picture
   before and after. A draft is fine for early feedback.
4. Write the title as a [Conventional Commit](https://www.conventionalcommits.org) (`feat: …`, `fix(text): …`,
   `docs: …`). It becomes the commit on `main`.
5. Sign off your commits (`git commit -s`, the Developer Certificate of Origin).
6. A maintainer reviews it and says what must change before it can be merged and what is only a matter of taste. Push
   more commits to the same branch to answer; no need to rebase or squash.
7. It is merged with *Squash and merge*. Nobody pushes to `main` directly, maintainers included.

AI tools are welcome. You are responsible for what they write: read it, test it, and follow [`AGENTS.md`](AGENTS.md).

## Releases

Maintainers make the releases; don't change the version number in your pull request. If your change is something users
will notice, add a line in plain words under `[Unreleased]` in [`CHANGELOG.md`](CHANGELOG.md).

A release raises the version everywhere it is written (`Cargo.toml`, the `package.json` files, `tauri.conf.json`) in one
`chore(release)` pull request, and builds the Windows, macOS and Linux installers. Every installed copy is offered the
new version; updates are signed and checked before they install. Kasnak Web moves to the same version.

## Licence

All contributions are licensed under AGPL-3.0-or-later. Signing off your commits confirms you may contribute them.
