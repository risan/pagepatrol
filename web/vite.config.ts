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
  // Every test cleans up after itself, so the files can share the workers, which is twice as fast.
  test: { maxWorkers: 2, testTimeout: 20_000, isolate: false },
});
