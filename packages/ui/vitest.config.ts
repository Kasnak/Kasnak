import { defineConfig } from 'vitest/config';

export default defineConfig({
  esbuild: { jsx: 'automatic' },
  test: {
    environment: 'jsdom',
    setupFiles: ['./src/testing/setup.ts'],
    include: ['src/**/*.test.{ts,tsx}'],
    css: false,
    // Full-app integration tests (tabs, paste, recovery) render the whole editor; give them
    // headroom on busy or slow CI machines instead of the 5 s default.
    testTimeout: 40000,
  },
});
