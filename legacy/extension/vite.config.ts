import { fileURLToPath } from 'node:url';
import tailwindcss from '@tailwindcss/vite';
import react from '@vitejs/plugin-react';
import { defineConfig } from 'vite';

const fromRoot = (path: string) => fileURLToPath(new URL(path, import.meta.url));

export default defineConfig({
  base: './',
  plugins: [react(), tailwindcss()],
  resolve: {
    alias: { '@': fromRoot('./src') },
  },
  build: {
    target: 'chrome127',
    rollupOptions: {
      input: {
        sidepanel: fromRoot('./sidepanel.html'),
        options: fromRoot('./options.html'),
        background: fromRoot('./src/background.ts'),
      },
      output: {
        entryFileNames: ({ name }) =>
          name === 'background' ? 'background.js' : 'assets/[name]-[hash].js',
      },
    },
  },
});
