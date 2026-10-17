// Dev harness only (`pnpm --filter @kasnak/ui exec vite dev --port 5182`): renders <KasnakApp/>
// with the in-memory mock engine from dev/. The package itself is consumed as source.
import { defineConfig } from 'vite';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('./dev', import.meta.url));

export default defineConfig({
  root,
  esbuild: { jsx: 'automatic' },
  server: { fs: { allow: [fileURLToPath(new URL('../..', import.meta.url))] } },
});
