import { fileURLToPath } from 'node:url';
import { defineConfig } from 'vite';

export default defineConfig({
  publicDir: false,
  resolve: {
    alias: { '@': fileURLToPath(new URL('./src', import.meta.url)) },
  },
  build: {
    target: 'chrome127',
    emptyOutDir: false,
    lib: {
      entry: fileURLToPath(new URL('./src/content/owa-bridge.ts', import.meta.url)),
      name: 'OwaBridge',
      formats: ['iife'],
      fileName: () => 'content/owa-bridge.js',
    },
  },
});
