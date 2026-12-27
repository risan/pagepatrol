import { publicOrigin } from '../workspace';

export function trackingTag(siteId: string): string {
  return `<script defer src="${publicOrigin()}/script.js" data-site="${siteId}"></script>`;
}

export const pageViewsCode = `document.addEventListener("pagepatrol:pageview", (event) => {
  if (event.detail) {
    console.log(event.detail.views, event.detail.likes);
  }
});

function onLike() {
  return pagePatrol.like(1);
}`;

export function exportClientCode(): string {
  return `cd client && npm ci
npm run export -- ${publicOrigin()} /path/to/app/src/vendor/pagepatrol`;
}

export function errorClientCode(publicKey: string): string {
  return `import { init } from './vendor/pagepatrol/index.js';

init({
  endpoint: '${publicOrigin()}/api/ingest',
  key: '${publicKey}',
  // Vite fills this in, see Source maps.
  release: import.meta.env?.VITE_RELEASE,
  environment: globalThis.location?.hostname === 'localhost' ? 'development' : 'production',
});`;
}

export const buildCode = `export VITE_RELEASE=$(git rev-parse --short=7 HEAD)
npm run build && node upload-maps.mjs`;

export const uploadMapsCode = `import { deleteMaps, uploadMaps } from './src/vendor/pagepatrol/upload-maps.mjs';

try {
  await uploadMaps(process.env.PAGEPATROL_UPLOAD_TOKEN, process.env.VITE_RELEASE, 'dist');
} finally {
  await deleteMaps('dist');
}`;
