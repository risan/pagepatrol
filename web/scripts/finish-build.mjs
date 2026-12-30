// Adds the tracker and the city data to the built dashboard, and checks what the server will embed.
import { readdir, readFile, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { gzipSync } from 'node:zlib';
import cities from 'all-the-cities';
import { build } from 'vite';

const root = fileURLToPath(new URL('..', import.meta.url));
const dist = join(root, 'dist');
const TRACKER_LIMIT = 3000;

function gzipSize(content) {
  return gzipSync(content, { level: 9 }).byteLength;
}

const [{ output }] = await build({
  configFile: false,
  logLevel: 'error',
  build: {
    target: 'es2017',
    write: false,
    lib: { entry: join(root, 'tracker/tracker.js'), formats: ['iife'], name: 'PagePatrol' },
  },
});
const tracker = output[0].code;

// Every visitor of every website loads it.
if (gzipSize(tracker) >= TRACKER_LIMIT) {
  throw new Error(`The tracker has ${gzipSize(tracker)} gzipped bytes, and the limit is ${TRACKER_LIMIT}.`);
}

await writeFile(join(dist, 'script.js'), tracker);

// Reports know a city only by its country and name, so the largest one with that name wins.
const centers = {};

for (const city of cities.sort((a, b) => b.population - a.population)) {
  if (city.population < 15_000 && city.featureCode !== 'PPLC') {
    continue;
  }

  const name = city.name.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase();
  // One decimal is about 10 km, which is a pixel or two on the globe.
  centers[`${city.country}:${name}`] ??= city.loc.coordinates.map((value) => Number(value.toFixed(1)));
}

await writeFile(join(dist, 'dashboard/city-centers.json'), JSON.stringify(centers));

const files = (await readdir(dist, { recursive: true, withFileTypes: true })).filter((entry) => entry.isFile());
let total = 0;

for (const file of files) {
  if (file.name.endsWith('.map')) {
    throw new Error(`${file.name} is a source map, which must not become public.`);
  }

  total += gzipSize(await readFile(join(file.parentPath, file.name)));
}

console.log(`Tracker: ${gzipSize(tracker)} bytes gzipped.`);
console.log(`web/dist: ${files.length} files, ${(total / 1000).toFixed(0)} kB gzipped.`);
