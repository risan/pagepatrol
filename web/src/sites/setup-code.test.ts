import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { publicUrl } from '../workspace';
import { buildCode, errorClientCode, exportClientCode, trackingTag, uploadMapsCode } from './setup-code';

beforeEach(() => vi.stubGlobal('window', { location: { origin: 'http://127.0.0.1:4880' } }));
afterEach(() => vi.unstubAllGlobals());

it('gives other programs the public address, and the one in the browser only without it', () => {
  const snippets = () => [trackingTag('a.com'), exportClientCode(), errorClientCode('key')].join('\n');
  publicUrl.value = 'https://stats.example.com';
  expect(snippets().match(/https?:\/\/[\w.:]+/g)).toEqual(Array(3).fill('https://stats.example.com'));
  publicUrl.value = '';
  expect(snippets().match(/https?:\/\/[\w.:]+/g)).toEqual(Array(3).fill('http://127.0.0.1:4880'));
});

it('uses the release of the build in the app and for its source maps, and then deletes the maps', () => {
  expect(errorClientCode('key')).toContain('release: import.meta.env?.VITE_RELEASE,');
  expect(buildCode).toMatch(/^export VITE_RELEASE=.*\nnpm run build && node upload-maps\.mjs$/);
  expect(uploadMapsCode).toMatch(
    /uploadMaps\(.*, process\.env\.VITE_RELEASE, 'dist'\);\n} finally {\n  await deleteMaps\('dist'\);\n}$/,
  );
});
