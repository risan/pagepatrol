import { IDBFactory, IDBKeyRange } from 'fake-indexeddb';
import { describe, expect, it, vi } from 'vitest';
import { forgetMap, forgetRelease, readMap, storeMap } from './map-store';
import { assetPath, checkMapAsset, mappedFrame, parseMap, publishedMaps, renderTrace, stackFrames } from './trace';

const plain = { version: 3, sources: ['a.ts'], names: [] as string[], mappings: 'AAAA' };
const checkout = {
  version: 3,
  file: 'app.min.js',
  sources: ['../src/checkout.ts'],
  sourcesContent: ["throw new Error('example');"],
  names: ['calculateTotal'],
  mappings: 'AAAAA',
};
const map = JSON.stringify(checkout);

describe('stack frames', () => {
  it('maps the frames of each browser, and keeps the other lines', () => {
    const lines = [
      'Error: synthetic',
      '    at minified (https://example.test/assets/app.min.js:1:1)',
      'minified@https://example.test/assets/app.min.js:1:1',
      '    at native',
    ];
    const frames = stackFrames(lines.join('\n'));
    const trace = parseMap(map);
    expect(frames[1].position?.asset).toBe('/assets/app.min.js');
    expect(frames.map((frame) => mappedFrame(frame, trace))).toEqual([
      lines[0],
      '    at minified (../src/checkout.ts:1:1) [calculateTotal]',
      'minified@../src/checkout.ts:1:1 [calculateTotal]',
      lines[3],
    ]);
  });

  it('counts columns from one', () => {
    const trace = parseMap(JSON.stringify({ ...plain, mappings: 'CAAG' }));
    const [first, second] = stackFrames('at /app.js:1:1\nat /app.js:1:2');
    expect(mappedFrame(first, trace)).toBe(first.text);
    expect(mappedFrame(second, trace)).toBe('at a.ts:1:4');
  });

  it('reads async, nested and module labels', () => {
    const trace = parseMap(map);

    for (const label of ['at async ', 'render/onClick@', 'setup/<@', 'module code@', 'get total@']) {
      for (const origin of ['', 'https://shop.test']) {
        const [frame] = stackFrames(`${label}${origin}/app.min.js:1:1`);
        expect(mappedFrame(frame, trace)).toBe(`${label}../src/checkout.ts:1:1 [calculateTotal]`);
      }
    }

    expect(stackFrames('/assets/@/app.js:1:1')[0].position?.asset).toBe('/assets/@/app.js');
    expect(stackFrames('at async load (/test/app.js?v=2:1:1)')[0].position?.asset).toBe('/test/app.js?v=2');
  });

  it('skips locations that are not a file of the website', () => {
    for (const location of [
      'file:///tmp/app.js',
      'chrome-extension://extension-id/app.js',
      'bundle/app.js',
      'https://shop.test/a(dir)/app.js',
      '//remote.test/app.js',
    ]) {
      for (const text of [`at ${location}:1:1`, `at fn (${location}:1:1)`, `fn@${location}:1:1`]) {
        expect(stackFrames(text)).toEqual([{ text }]);
      }
    }

    expect(stackFrames('at https://example.test/app.js:0:1')[0].position).toBeUndefined();
    expect(assetPath('data:text/javascript,test')).toBeNull();
    expect(assetPath('https://example.test/a/app.js?v=2')).toBe('/a/app.js?v=2');
  });
});

describe('a source map', () => {
  it('is refused when it is broken, indexed or too large', () => {
    for (const text of ['broken', 'null', '{}', JSON.stringify({ ...plain, sections: [] })]) {
      expect(() => parseMap(text), text).toThrow();
    }

    expect(() => parseMap(' '.repeat(10 * 1024 * 1024 + 1))).toThrow(/10 MB/);
    expect(() => parseMap(JSON.stringify({ ...plain, mappings: ';'.repeat(500_001) }))).toThrow(/too many/);
  });

  it('is refused when a number in it points nowhere', () => {
    const parse = (mappings: string) => () => parseMap(JSON.stringify({ ...checkout, mappings }));
    const bad = [',A', 'A,,A', 'A,', 'A,;', 'AA', 'AAA', 'AAAAAA', 'B', 'D', 'g', '!', 'ggggggE', 'ggggggggA', 'AAAD'];

    for (const mappings of [...bad, 'AACA;AAFA', 'ACAA', 'AAAAC', 'C,F', 'Ȁ']) {
      expect(parse(mappings), mappings).toThrow();
    }

    for (const mappings of ['', ';;', 'C,D', 'CAAA,DAAA', 'A,CAAA;;AAAAA', 'gBAAA,CAAC;AAAD', 'AACA;AADA']) {
      expect(parse(mappings), mappings).not.toThrow();
    }
  });

  it('must belong to the file', () => {
    const asset = '/_astro/Page.Cq123.js';
    expect(() => checkMapAsset({ file: 'Page.Cq123.js' }, asset)).not.toThrow();
    expect(() => checkMapAsset({}, asset)).not.toThrow();
    expect(() => checkMapAsset({ file: 'Page.other.js' }, asset)).toThrow(/another file/);
    expect(() => checkMapAsset({ file: 'x.js' }, '/bad%.js')).toThrow();

    for (const file of ['cart v1.js', 'a+b.js', 'résumé.js']) {
      expect(() => checkMapAsset({ file }, `/${encodeURIComponent(file)}`)).not.toThrow();
    }
  });

  it('writes its names into the trace as they are', () => {
    const trace = parseMap(JSON.stringify({ ...plain, sources: ['src/$&.ts'] }));
    expect(mappedFrame(stackFrames('at https://example.test/app.js:1:1')[0], trace)).toBe('at src/$&.ts:1:1');
  });
});

describe('published maps', () => {
  it('asks for a few files once each, and keeps the frames without a map', async () => {
    const chunks = Array.from({ length: 9 }, (_, index) => `at /chunk${index}.js:1:1`);
    const frames = stackFrames(['at https://site.test/app.min.js:1:1', 'at /app.min.js:1:1', ...chunks].join('\n'));
    const lookup = vi.fn(async (asset: string) => {
      if (asset !== '/app.min.js') {
        throw new Error('Unavailable');
      }

      return map;
    });
    const { maps, failed } = await publishedMaps(frames, lookup);
    expect(lookup.mock.calls.map(([asset]) => asset)).toEqual([
      '/app.min.js',
      ...[0, 1, 2, 3, 4].map((index) => `/chunk${index}.js`),
    ]);
    expect(failed).toBe(true);
    expect(renderTrace(frames, maps)).toMatch(/calculateTotal.*\nat .*calculateTotal.*\nat \/chunk0.js:1:1/);
  });

  it('cannot make a huge trace', async () => {
    const frames = stackFrames('at /app.min.js:1:1\n'.repeat(20).trim());
    const long = JSON.stringify({ ...checkout, names: ['x'.repeat(5000)] });
    const { maps } = await publishedMaps(frames, async () => long);
    expect(renderTrace(frames, maps)).toBeNull();
    expect(renderTrace(frames, maps, Infinity)).toHaveLength(100_000 + 20 * 'at ../src/checkout.ts:1:1 []'.length + 19);

    const wide = JSON.stringify({ ...checkout, sourceRoot: 'x'.repeat(300_000) });
    expect(await publishedMaps(frames, async () => wide)).toMatchObject({ failed: true });
  });
});

it('keeps the stored files of each project, release and path apart', async () => {
  vi.stubGlobal('IDBKeyRange', IDBKeyRange);
  const factory = new IDBFactory();
  const a = { projectId: 1, release: 'a' };
  const b = { projectId: 1, release: 'b' };
  const other = { projectId: 2, release: 'a' };

  for (const scope of [a, b, other]) {
    await storeMap(scope, '/app.js', map, factory);
    await storeMap(scope, '/extra.js', map, factory);
  }

  await forgetMap(a, '/app.js', factory);
  expect(await readMap(a, '/app.js', factory)).toBeNull();
  expect(await readMap(a, '/extra.js', factory)).toBe(map);

  await forgetRelease(a, factory);
  expect(await readMap(a, '/extra.js', factory)).toBeNull();
  expect(await readMap(b, '/app.js', factory)).toBe(map);
  expect(await readMap(other, '/extra.js', factory)).toBe(map);
  vi.unstubAllGlobals();
});
