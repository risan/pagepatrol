// Compares this server with the old PagePulse worker: the same data, the same requests, the same answers.
//
//   node scripts/parity.mjs <address of the old app> <its local SQLite file>
//
// The old app must run locally (`npm run dev` and `npm run db:seed:local` in its repository). Both get made-up
// page views, so never point this at a live app: it refuses any address that is not on this machine.
import { spawn, spawnSync } from 'node:child_process';
import { mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { DatabaseSync } from 'node:sqlite';

const [OLD, FILE] = process.argv.slice(2);
const NEW = 'http://127.0.0.1:8899';
const BINARY = process.env.PAGEPULSE_BINARY ?? 'target/debug/pagepulse';
const PASSWORD = 'parity-parity';
const SITE = 'example.com';
const TIME = /^\d{4}-\d\d-\d\dT[\d:.]+Z$/;

if (!/^http:\/\/(127\.0\.0\.1|localhost):\d+$/.test(OLD)) {
  throw new Error('the old app must run on this machine');
}

const data = mkdtempSync(join(tmpdir(), 'pagepulse-parity-'));
const env = { PAGEPULSE_DATA_DIR: data, PAGEPULSE_LISTEN: NEW.slice(7) };

function run(args, input) {
  const result = spawnSync(BINARY, args, { env, input, encoding: 'utf8' });

  if (result.status !== 0) {
    throw new Error(result.stderr);
  }

  return result.stdout;
}

/** The first places where two values differ. Numbers may differ in the last digits of a fraction. */
function differences(a, b, path = '', found = []) {
  if (found.length > 5) {
    return found;
  }

  if (typeof a === 'number' && typeof b === 'number') {
    if (Math.abs(a - b) > 1e-9 * Math.max(1, Math.abs(a))) {
      found.push(`${path}: ${a} became ${b}`);
    }
  } else if (TIME.test(a) && TIME.test(b)) {
    // Both answer at almost the same moment.
    if (Math.abs(Date.parse(a) - Date.parse(b)) > 5000) {
      found.push(`${path}: ${a} became ${b}`);
    }
  } else if (a && b && typeof a === 'object' && typeof b === 'object' && Array.isArray(a) === Array.isArray(b)) {
    for (const key of new Set([...Object.keys(a), ...Object.keys(b)])) {
      differences(a[key], b[key], `${path}.${key}`, found);
    }
  } else if (a !== b) {
    found.push(`${path}: ${JSON.stringify(a)?.slice(0, 120)} became ${JSON.stringify(b)?.slice(0, 120)}`);
  }

  return found;
}

const day = (back) => new Date(Date.now() - back * 86_400_000).toISOString().slice(0, 10);
/** Another time zone in each run, because the old app keeps its answers for up to ten minutes. */
const ZONE = Math.floor(Math.random() * 1400) - 700;
const report = (query) => ({ path: `/dashboard/api/breakdown?${query}&tz=${ZONE}` });
const post = (path, body, headers = {}) => ({ path, method: 'POST', body, headers });
const CHROME = 'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36';
const PHONE =
  'Mozilla/5.0 (iPhone; CPU iPhone OS 18_5 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.5 Mobile/15E148 Safari/604.1';
const BOT = 'Mozilla/5.0 (compatible; Googlebot/2.1; +http://www.google.com/bot.html)';

const writes = [
  post('/api/v1/views', { site: SITE, path: '/posts/how-dns-works/', referrer: 'https://www.google.com/search?q=x' }),
  post('/api/v1/views', { site: SITE, path: '/New Page/?utm_source=x', utm_source: 'News Letter', utm_medium: 'email' }, { 'User-Agent': PHONE }),
  post('/api/v1/views', { site: SITE, path: '/a/', referrer: 'https://news.ycombinator.com/item?id=1' }),
  post('/api/v1/views', { site: SITE, path: '/a/', referrer: 'android-app://com.google.android.gm/' }),
  post('/api/v1/views', { site: SITE, path: '/a/', referrer: `https://${SITE}/posts/` }),
  post('/api/v1/views', { site: SITE, path: '/a/' }, { 'User-Agent': BOT }),
  post('/api/v1/views', { site: 'unknown.example', path: '/' }),
  post('/api/v1/views', { site: SITE }),
  post('/api/v1/views', 'not json'),
  post('/api/v1/views', '[]'),
  post('/api/v1/views', { site: SITE, path: '/'.padEnd(9000, 'x') }),
  post('/api/v1/likes', { site: SITE, slug: 'how-dns-works', count: 3 }),
  post('/api/v1/likes', { site: SITE, slug: 'how-dns-works', count: 99 }),
  post('/api/v1/likes', { site: SITE, path: '/a/' }),
  post('/api/v1/missing', { site: SITE, path: '/gone/', referrer: 'https://github.com/x' }),
  post('/api/views', { site: SITE, slug: 'how-dns-works' }),
  post('/api/likes', { site: SITE, slug: 'how-dns-works' }),
  post('/dashboard/api/sites', { domain: 'https://www.New.example/path', name: 'New one' }),
  post('/dashboard/api/sites', { domain: 'not a domain' }),
  post('/dashboard/api/sites', { domain: SITE }),
];
const reads = [
  { path: '/api/v1/stats?site=example.com&slug=how-dns-works' },
  { path: '/api/v1/stats/batch?site=example.com&slugs=how-dns-works,home,nothing' },
  { path: '/api/v1/stats?site=nobody&slug=x' },
  { path: '/api/v1/popular?site=example.com' },
  { path: '/api/stats?site=example.com&slug=home' },
  { path: '/api/v1/nothing' },
  { path: '/dashboard/api/sites' },
  { path: '/dashboard/api/sites/activity' },
  { path: '/dashboard/api/live?site=example.com' },
  { path: '/dashboard/api/pages?site=example.com&q=post' },
  { path: '/dashboard/api/pages?site=all&q=dns&offset=0' },
  { path: '/dashboard/api/pages?site=example.com&q=' },
  { path: '/dashboard/api/unknown' },
  ...['24h', '7d', '30d', '90d', '12mo', 'all'].flatMap((period) => [
    report(`site=example.com&period=${period}`),
    report(`site=all&period=${period}`),
  ]),
  report('site=example.com&period=7d&back=2'),
  report(`site=example.com&period=custom&from=${day(40)}&to=${day(12)}`),
  report(`site=example.com&period=custom&from=${day(3)}&to=${day(3)}`),
  report('site=example.com&period=30d&page=how-dns-works'),
  report('site=example.com&period=30d&page=/posts/how-dns-works/'),
  report('site=example.com&period=90d&channel=search'),
  report('site=example.com&period=90d&referrer=Google&device=mobile'),
  report('site=example.com&period=90d&country=DE&excludeBrowser=Chrome'),
  report('site=example.com&period=90d&city=DE:Berlin'),
  report('site=example.com&period=90d&utm_source=newsletter&utm_medium=email'),
  report('site=example.com&period=90d&excludeChannel=direct&excludeReferrer=search:Google'),
  report('site=example.com&period=90d&excludePage=how-dns-works&os=iOS'),
  report('site=example.com&period=30d&quality=channels'),
  report('site=example.com&period=30d&quality=referrers'),
  report('site=example.com&period=90d&quality=campaigns'),
  report('site=example.com&period=nope'),
  report('site=nobody&period=7d'),
  report('site=example.com&period=custom&from=2026-02-31&to=2026-03-01'),
];

let server;

try {
  const copy = join(data, 'old.db');
  const source = new DatabaseSync(FILE, { readOnly: true });
  source.exec(`VACUUM INTO '${copy}'`);
  source.close();
  console.log(run(['import', copy]).trim());
  run(['set-password'], `${PASSWORD}\n${PASSWORD}\n`);
  server = spawn(BINARY, ['serve'], { env, stdio: ['ignore', 'ignore', 'inherit'] });

  const ready = async () => {
    for (let i = 0; i < 100; i++) {
      const up = await fetch(`${NEW}/api/health`).catch(() => null);

      if (up) {
        return;
      }

      await new Promise((resolve) => setTimeout(resolve, 50));
    }

    throw new Error('the server did not start');
  };
  await ready();

  const login = await fetch(`${NEW}/dashboard/api/login`, {
    method: 'POST',
    headers: { Origin: NEW },
    body: JSON.stringify({ password: PASSWORD }),
  });
  const cookie = login.headers.get('set-cookie').split(';')[0];

  const ask = async (base, { path, method = 'GET', body, headers }) => {
    const inside = path.startsWith('/dashboard');
    const response = await fetch(base + path, {
      method,
      headers: {
        'User-Agent': CHROME,
        'Content-Type': 'application/json',
        Origin: inside ? base : `https://${SITE}`,
        ...(inside && { Cookie: cookie }),
        ...headers,
      },
      body: typeof body === 'object' ? JSON.stringify(body) : body,
    });
    const text = await response.text();
    let answer = text;

    try {
      answer = JSON.parse(text);
    } catch {
      // Compared as text.
    }

    return {
      status: response.status,
      cors: inside ? null : response.headers.get('access-control-allow-origin'),
      cache: inside ? null : response.headers.get('cache-control'),
      answer,
    };
  };

  /** The local Cloudflare simulation gives each new event the place of this computer. Here no header names one. */
  const copyPlaces = () => {
    const from = new DatabaseSync(FILE, { readOnly: true });
    const to = new DatabaseSync(join(data, 'pagepulse.db'));
    const place = from.prepare("SELECT country, city FROM events WHERE type = 'view' ORDER BY id DESC LIMIT 1").get();
    to.prepare("UPDATE events SET country = ?, city = ? WHERE country IS NULL AND type != 'missing'").run(place.country, place.city);
    from.close();
    to.close();
  };
  let wrong = 0;

  for (const [index, request] of [...writes, ...reads].entries()) {
    if (index === writes.length) {
      copyPlaces();
    }

    const [before, after] = await Promise.all([ask(OLD, request), ask(NEW, request)]);
    const found = differences(before, after);

    if (found.length > 0) {
      wrong += 1;
      console.log(`\n${request.method ?? 'GET'} ${request.path} ${JSON.stringify(request.body ?? '').slice(0, 90)}`);
      found.forEach((line) => console.log(`  ${line}`));
    }
  }

  console.log(`\n${writes.length + reads.length} requests, ${wrong} with a different answer`);
  process.exitCode = wrong > 0 ? 1 : 0;
} finally {
  server?.kill();
  rmSync(data, { recursive: true, force: true });
}
