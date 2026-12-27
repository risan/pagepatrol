import tailwindcss from '@tailwindcss/vite';
import vue from '@vitejs/plugin-vue';
import { defineConfig } from 'vitest/config';

export default defineConfig({
  base: '/dashboard/',
  plugins: [vue(), tailwindcss()],
  build: {
    outDir: 'dist/dashboard',
    // The server keeps the files of this folder in the browser's cache for good, because their names have a hash.
    assetsDir: 'build',
    emptyOutDir: true,
  },
  test: { maxWorkers: 2 },
});
