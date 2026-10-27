/// <reference types="vitest/config" />
import { defineConfig } from 'vite';
import react from '@vitejs/plugin-react';
// @ts-expect-error plain .mjs helper without types
import { buildInfo } from '../../scripts/build-info.mjs';

// Tauri desktop front end. The dev server port must match `build.devUrl` in
// src-tauri/tauri.conf.json.
export default defineConfig({
  plugins: [react()],
  // D-65: version, commit and build time, shown in Help ▸ About.
  define: { __KASNAK_BUILD__: JSON.stringify(buildInfo(new URL('./package.json', import.meta.url))) },
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    host: 'localhost',
    watch: { ignored: ['**/src-tauri/**'] },
  },
  envPrefix: ['VITE_', 'TAURI_ENV_'],
  build: {
    outDir: 'dist',
    emptyOutDir: true,
    // WebView2 (Windows), WKWebView (macOS 11+), WebKitGTK 2.40+ (Linux).
    target: ['es2022', 'chrome105', 'safari15'],
    sourcemap: false,
    chunkSizeWarningLimit: 2048,
  },
  test: {
    environment: 'node',
    include: ['src/**/*.test.ts'],
  },
});
