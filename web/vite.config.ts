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
    // Keeps `max-width` in media queries. The default writes `width <=`, which Chrome before 104 does not know.
    cssTarget: 'chrome100',
  },
  test: { maxWorkers: 2 },
});
