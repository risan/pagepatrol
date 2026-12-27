export function trackingTag(siteId: string): string {
  return `<script defer src="${window.location.origin}/script.js" data-site="${siteId}"></script>`;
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
npm run export -- ${window.location.origin} /path/to/app/src/vendor/pagepulse`;
}

export function errorClientCode(publicKey: string): string {
  return `import { init } from './vendor/pagepulse/index.js';

init({
  endpoint: '${window.location.origin}/api/ingest',
  key: '${publicKey}',
  release: '1.0.0',
  environment: globalThis.location?.hostname === 'localhost' ? 'development' : 'production',
});`;
}

export const uploadMapsCode = `import { uploadMaps } from './src/vendor/pagepulse/upload-maps.mjs';

// The same release as in init().
await uploadMaps(process.env.PAGEPULSE_UPLOAD_TOKEN, '1.0.0', 'dist');`;
