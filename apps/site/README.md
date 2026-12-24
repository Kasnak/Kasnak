# @kasnak/site: the Kasnak website

Static pages in English and Turkish that explain Kasnak (https://kasnak.org). No framework and no server.
Kasnak Web, the app itself, is `apps/web` and has its own address, https://app.kasnak.org. It is published from `main` by `Kasnak/app.kasnak.org` (docs/web.md).

```bash
pnpm --filter @kasnak/site dev        # http://localhost:5180
pnpm --filter @kasnak/site build      # dist/
pnpm --filter @kasnak/site preview    # http://localhost:4180, the built site
pnpm --filter @kasnak/site test
```

The "Type a name" section needs the engine (`pnpm --filter @kasnak/engine-wasm build:wasm`).

## Publishing

```bash
node apps/site/publish.mjs --push
```

Run it on `main`, once the pull request with your change is merged. This builds the site and replaces the branch `website-live`, which GitHub Pages serves at https://kasnak.org. A Kasnak release
needs no publish: the version and the downloads are read from GitHub.

DNS: `kasnak.org` has the A records 185.199.108.153, 185.199.109.153, 185.199.110.153 and 185.199.111.153; `www` is a CNAME
to `kasnak.github.io`.

## Where things are

- **Pages:** the list is `PAGES` in `src/pages.ts`, with the address in each language. The English pages are
  `index.html`, `open-embroidery-files/`, `machines/` and `privacy/`; the build makes the Turkish ones from them, and adds
  the language links, the sitemap and the data for search engines (PLAN.md D-114).
- **Text:** English is in those pages, Turkish in `src/i18n.ts`. A test fails when one is missing.
- **Sewing:** `src/sew.ts` plays Melco EXP machine files (`src/sew/*.exp`) stitch by stitch. `src/engine.ts`
  runs the real engine for "Type a name"; it loads on first use (about 3 MB).
- **Downloads:** versions, sizes and links come from GitHub when the page opens (`src/releases.ts`). Nothing to change for a
  release; if GitHub does not answer, the page shows no version and links to the release page.
- **Visitors:** counted by GoatCounter (https://kasnak.goatcounter.com, private), without cookies. `localhost` is not counted.
- **Pictures:** `public/img/{edit,sew,final}-{en,tr}.webp` are screenshots of Kasnak Web.
- **Artwork:** `design/` draws the motifs and has Kasnak stitch them. Set `KASNAK_MCP` to a `kasnak-mcp` build and
  run `motifs.mjs`, `leaves.mjs` and `word.mjs` in an empty folder; copy the `.exp` files to `src/sew/`, then run
  `data.mjs` there. `picture.html` is the drawing behind the picture example.
