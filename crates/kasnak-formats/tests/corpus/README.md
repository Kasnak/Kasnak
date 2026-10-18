# External corpus (optional, not committed)

The `corpus` test (`tests/corpus.rs`) validates the format readers/writers against **real
third-party machine files** — a public corpus — rather than only Kasnak's own output.

It is **opt-in** and self-skips when empty, so CI without data still passes.

## How to run it

Point an env var at a directory of samples (recommended — keeps data out of the repo):

```bash
KASNAK_CORPUS_DIR=/path/to/samples cargo test -p kasnak-formats --test corpus -- --nocapture
```

…or drop `.dst` / `.exp` / `.vp3` / `.pes` / `.pec` / `.jef` / `.tap` / `.sew` / `.u01` files directly into this folder
(they are git-ignored — see `.gitignore`).

Good public sources (clone locally, then point the env var at their sample dirs):

- **pyembroidery** — `pyembroidery/tests` sample files
- **libembroidery** — its sample/test designs
- Files you export yourself from any embroidery app (`.tap`, `.sew` and Barudan `.u01` / `.u00`…`.u99` files are
  especially welcome: those readers are only verified against files built from public descriptions)

## What it checks

For every recognised file:
1. it **parses** without error or panic;
2. `read → write → read` is **self-consistent** (equivalent under the documented
   normalisation) with the matching machine profile.

## Do not commit third-party files

Keep the corpus local. This harness reads whatever is present at run time; committing
third-party binaries into the repo would conflict with the crate's clean-room rule
(`src/lib.rs`).
