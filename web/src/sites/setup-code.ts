import { publicOrigin } from '../workspace';

export function trackingTag(siteId: string): string {
  return `<script defer src="${publicOrigin()}/script.js" data-site="${siteId}"></script>`;
}

export const pageViewsCode = `document.addEventListener("cf-analytics:pageview", (event) => {
  if (event.detail) {
    console.log(event.detail.views, event.detail.likes);
  }
});

function onLike() {
  return cfAnalytics.like(1);
}`;

export function exportClientCode(): string {
  return `cd client && npm ci
npm run export -- ${publicOrigin()} /path/to/app/src/vendor/pagepulse`;
}

export function errorClientCode(publicKey: string): string {
  return `import { init } from './vendor/pagepulse/index.js';

init({
  endpoint: '${publicOrigin()}/api/ingest',
  key: '${publicKey}',
  // Vite fills this in, see Source maps.
  release: import.meta.env?.VITE_RELEASE,
  environment: globalThis.location?.hostname === 'localhost' ? 'development' : 'production',
});`;
}

export const buildCode = `export VITE_RELEASE=$(git rev-parse --short=7 HEAD)
npm run build && node upload-maps.mjs
find dist -name '*.map' -delete -o -name '*.map.*' -delete`;

export const uploadMapsCode = `import { uploadMaps } from './src/vendor/pagepulse/upload-maps.mjs';

await uploadMaps(process.env.PAGEPULSE_UPLOAD_TOKEN, process.env.VITE_RELEASE, 'dist');`;
