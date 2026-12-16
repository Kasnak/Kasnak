import { defineConfig } from 'vite';
import { pages } from './src/pages';

// The Kasnak website. `pnpm --filter @kasnak/site build` → apps/site/dist.
export default defineConfig({
  base: '/', // the pages in folders share the files
  plugins: [pages()],
  server: { port: 5180, strictPort: true, host: 'localhost' },
  preview: { port: 4180, strictPort: true, host: 'localhost' },
  worker: { format: 'es' },
  build: {
    target: ['es2022', 'chrome105', 'firefox115', 'safari16'],
    // machine files and the engine are fetched when needed, never inlined
    assetsInlineLimit: (file) => (/\.(wasm|exp)$/.test(file) ? false : undefined),
  },
});
