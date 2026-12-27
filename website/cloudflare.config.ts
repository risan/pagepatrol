import { defineConfig } from 'cf/config';

export default defineConfig({
  worker: {
    name: 'pagepatrol-website',
    compatibilityDate: '2026-12-20',
    workersDev: false,
    domains: ['pagepatrol.risanb.com'],
    assets: { htmlHandling: 'force-trailing-slash', notFoundHandling: '404-page' },
  },
});
