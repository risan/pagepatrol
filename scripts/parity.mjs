// Compares this server with the old PagePulse worker: the same data, the same requests, the same answers.
//
//   node scripts/parity.mjs <address of the old app> <its local SQLite file>
//
// The old app must run locally (`npm run dev` and `npm run db:seed:local` in its repository). Both get made-up
// page views, so never point this at a live app: it refuses any address that is not on this machine.
import { rmSync } from 'node:fs';
import { join } from 'node:path';
import { DatabaseSync } from 'node:sqlite';
import { NEW, compare, prepare } from './parity-common.mjs';

const [OLD, FILE] = process.argv.slice(2);
const PASSWORD = 'parity-parity';
const SITE = 'example.com';
const PUBLIC_HEADERS = [
  'access-control-allow-origin',
  'access-control-allow-methods',
  'access-control-allow-headers',
  'cache-control',
  'content-type',
];

const { data, run, start } = prepare(OLD, FILE);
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
  // The last event before these writes is a view of this visitor, in both databases.
  post('/api/v1/event', { site: SITE, path: '/a/' }),
  ...['engagement', 'clicks', 'outbound'].flatMap((name) => [
    post(`/api/v1/${name}`, { site: SITE, id: 1, engaged_ms: 1000, scroll_depth: 50, url: 'https://a.example/' }),
    post(`/api/v1/${name}`, { site: SITE, id: 'x' }),
    post(`/api/v1/${name}`, { site: 'unknown.example', id: 1 }),
  ]),
  post('/api/v1/views', { site: SITE, path: '/a/' }, { Origin: 'https://evil.example' }),
  post('/api/v1/views', 'x'.repeat(300_000)),
  // The website that does not say its name.
  post('/dashboard/api/sites', { domain: 'risanb.com' }),
  post('/api/views', { slug: 'a' }, { Origin: 'https://risanb.com' }),
  post('/api/likes', { slug: 'a' }, { Origin: 'https://risanb.com' }),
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
  { path: '/api/stats?slug=a' },
  { path: '/api/v1/nothing' },
  { path: '/api/v1/views' },
  // Not OPTIONS: Vite in front of the old app answers those itself.
  { path: '/script.js', method: 'POST' },
  { path: '/public/example.com' },
  { path: '/public/nobody' },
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
  const imported = new DatabaseSync(join(data, 'pagepatrol.db'), { readOnly: true });
  const last = imported.prepare('SELECT MAX(id) AS id FROM events').get().id;
  imported.close();
  run(['set-password'], `${PASSWORD}\n${PASSWORD}\n`);
  server = await start();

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
      headers: inside ? null : PUBLIC_HEADERS.map((name) => `${name}: ${response.headers.get(name)?.split(';')[0]}`),
      answer,
    };
  };

  /** The local Cloudflare simulation gives each new event the place of this computer. Here no header names one. */
  const copyPlaces = () => {
    const from = new DatabaseSync(FILE, { readOnly: true });
    const to = new DatabaseSync(join(data, 'pagepatrol.db'));
    const place = from.prepare("SELECT country, city FROM events WHERE type = 'view' ORDER BY id DESC LIMIT 1").get();
    to.prepare("UPDATE events SET country = ?, city = ? WHERE id > ? AND type != 'missing'").run(place.country, place.city, last);
    from.close();
    to.close();
  };

  await compare([...writes, ...reads], async (request, index) => {
    if (index === writes.length) {
      copyPlaces();
    }

    return Promise.all([ask(OLD, request), ask(NEW, request)]);
  });
} finally {
  server?.kill();
  rmSync(data, { recursive: true, force: true });
}
