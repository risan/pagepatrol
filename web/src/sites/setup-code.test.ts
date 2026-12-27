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
  expect(uploadMapsCode).toContain("process.env.VITE_RELEASE, 'dist'");
  const steps = ['export VITE_RELEASE=', 'npm run build', 'node upload-maps.mjs', '-delete'];
  expect(steps.map((step) => buildCode.indexOf(step))).toEqual(
    steps.map((step) => buildCode.indexOf(step)).toSorted((left, right) => left - right),
  );
  expect(steps.every((step) => buildCode.includes(step))).toBe(true);
});
