# Contributing to Kasnak

Thanks for helping! Please read [`PLAN.md`](PLAN.md) first; it is the project's living master plan.

## Clean-room rules

Kasnak is written from scratch. By contributing you confirm that:

1. You did not copy code, data or assets from proprietary embroidery software or its installation
   folders (thread charts, fonts, templates, help files, sample designs).
2. You did not copy code from other embroidery projects (Ink/Stitch, pyembroidery, libembroidery,
   Embroidermodder, …). Reading their documentation to understand concepts is fine.
3. Fonts you add are licensed for redistribution (e.g. SIL Open Font License).
4. Brand and format names are used only descriptively ("exports to Brother PES").

## Workflow

- Small pull requests, one topic each. Conventional Commits (`feat:`, `fix:`, `docs:` …).
- Sign off your commits (`git commit -s`, Developer Certificate of Origin).
- `cargo fmt`, `cargo clippy -- -D warnings` and `cargo test` must pass; frontend: `pnpm typecheck`
  and `pnpm test`.
- Library code never panics on bad input; it returns errors.
- Units are millimetres, Y axis down.

## Licensing

All contributions are licensed under AGPL-3.0-or-later.
