// See measure.sh. Takes well under a minute.
import { spawn, spawnSync } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { DatabaseSync } from 'node:sqlite';

const BINARY = 'target/x86_64-unknown-linux-musl/release/pagepatrol';
const PORT = 8898;
const HOST = `127.0.0.1:${PORT}`;
const BASE = `http://${HOST}`;
const PASSWORD = 'measure-measure';
const SITE = 'example.com';
// AC4 in .works/pagepatrol/brief.md.
const REST_LIMIT = 6;
const REPORT_LIMIT = 16;
const events = Number(process.argv[2]);
const data = mkdtempSync(join(tmpdir(), 'pagepatrol-measure-'));
const env = { PAGEPATROL_DATA_DIR: data, PAGEPATROL_LISTEN: HOST, PAGEPATROL_PUBLIC_URL: 'https://stats.example.com' };
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

function memory(pid) {
  const status = readFileSync(`/proc/${pid}/status`, 'utf8');
  const kb = (name) => Number(new RegExp(`${name}:\\s+(\\d+)`).exec(status)[1]);

  return { own: kb('RssAnon'), all: kb('VmRSS'), peak: kb('VmHWM') };
}

/** `limit` is the most of its own memory, in MB, that the program may have then. */
function show(label, { own, all }, limit = Infinity) {
  console.log(`${label.padEnd(46)} own ${(own / 1024).toFixed(1).padStart(5)} MB   with file pages ${(all / 1024).toFixed(1).padStart(5)} MB`);

  if (own / 1024 > limit) {
    console.log(`  over the limit of ${limit} MB`);
    process.exitCode = 1;
  }
}

/** 400 days of events of about 600 pages, written straight into the database. */
function seed() {
  const db = new DatabaseSync(join(data, 'pagepatrol.db'));
  db.exec(`
    INSERT INTO sites (id, name, domain, created_at) VALUES ('${SITE}', 'Example', '${SITE}', '2025-01-01 00:00:00');
    WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < ${events}),
      r AS (SELECT i, abs(random()) AS a, abs(random()) AS b FROM n)
    INSERT INTO events (site, type, slug, path, referrer, source_group, country, city, browser, os, device, created_at,
      visitor_hash, engaged_ms, scroll_depth, lcp_ms, inp_ms, cls)
    SELECT '${SITE}', CASE WHEN a % 20 = 0 THEN 'like' ELSE 'view' END, 'post-' || (a % 600), '/posts/post-' || (a % 600) || '/',
      CASE b % 4 WHEN 0 THEN NULL WHEN 1 THEN 'google.com' ELSE 'site' || (b % 900) || '.example' END,
      CASE b % 4 WHEN 0 THEN 'direct' WHEN 1 THEN 'search' ELSE 'other' END,
      substr('USDEIDFRNLJPBRIN', 1 + 2 * (a % 8), 2), 'City ' || (b % 90000),
      CASE a % 3 WHEN 0 THEN 'Chrome' WHEN 1 THEN 'Safari' ELSE 'Firefox' END,
      CASE b % 3 WHEN 0 THEN 'Windows' WHEN 1 THEN 'iOS' ELSE 'macOS' END,
      CASE b % 3 WHEN 1 THEN 'mobile' ELSE 'desktop' END,
      datetime('now', '-' || (i * 34560000 / ${events}) || ' seconds'), printf('%016x', a % 90000), b % 300000, b % 101,
      a % 9000, b % 700, (a % 400) / 1000.0
    FROM r;`);
  db.close();
}

function start() {
  return spawn(BINARY, ['serve'], { env, stdio: ['ignore', 'inherit', 'inherit'] });
}

async function ready() {
  for (let i = 0; i < 100 && server.exitCode === null; i++) {
    try {
      await fetch(`${BASE}/healthz`);

      return;
    } catch {
      await sleep(50);
    }
  }

  throw new Error('the server did not start');
}

/** `total` requests, `width` at a time. Fails on an unexpected status. */
async function load(total, width, request) {
  let next = 0;
  const worker = async () => {
    while (next < total) {
      const response = await request(next++);

      if (!response.ok) {
        throw new Error(`${response.url} answered ${response.status}: ${await response.text()}`);
      }

      await response.arrayBuffer();
    }
  };

  await Promise.all(Array.from({ length: width }, worker));
}

const timed = async (work) => {
  const begin = performance.now();
  await work();

  return Math.round(performance.now() - begin);
};

let server;

try {
  const password = spawnSync(BINARY, ['set-password'], { env, input: `${PASSWORD}\n${PASSWORD}\n`, encoding: 'utf8' });

  if (password.status !== 0) {
    throw new Error(password.stderr);
  }

  server = start();
  await ready();
  await sleep(500);
  show('just started', memory(server.pid));
  server.kill();
  await new Promise((resolve) => server.once('exit', resolve));

  seed();
  server = start();
  await ready();

  const headers = { Origin: BASE, 'Content-Type': 'application/json' };
  const login = await fetch(`${BASE}/dashboard/api/login`, { method: 'POST', headers, body: JSON.stringify({ password: PASSWORD }) });
  headers.Cookie = login.headers.get('set-cookie').split(';')[0];

  const view = (i) =>
    fetch(`${BASE}/api/v1/views`, {
      method: 'POST',
      headers: {
        'Content-Type': 'text/plain',
        Origin: `https://${SITE}`,
        'CF-Connecting-IP': `10.0.${(i % 3000) >> 8}.${(i % 3000) & 255}`,
        'User-Agent': 'Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36',
      },
      body: JSON.stringify({ site: SITE, slug: `post-${i % 600}`, path: `/posts/post-${i % 600}/`, referrer: 'https://google.com/' }),
    });
  const ms = await timed(() => load(5000, 32, view));
  show(`after 5000 page views (${Math.round(5e6 / ms)} a second)`, memory(server.pid));

  for (const report of ['7d', '30d', '12mo', 'all', 'all&speed=1']) {
    let top = 0;
    const watch = setInterval(() => (top = Math.max(top, memory(server.pid).own)), 5);
    const took = await timed(() => load(1, 1, () => fetch(`${BASE}/dashboard/api/breakdown?site=${SITE}&period=${report}&tz=0`, { headers })));
    clearInterval(watch);
    show(`during the ${report} report (${took} ms)`, { ...memory(server.pid), own: Math.max(top, memory(server.pid).own) }, REPORT_LIMIT);
  }

  await load(24, 8, () => fetch(`${BASE}/dashboard/api/breakdown?site=${SITE}&period=30d&tz=0`, { headers }));
  show('right after 24 reports, 8 at a time', memory(server.pid), REPORT_LIMIT);
  // The work of a request that is gone goes on, and must not run next to the next one.
  let top = 0;
  const watch = setInterval(() => (top = Math.max(top, memory(server.pid).own)), 5);
  await Promise.all(
    Array.from({ length: 8 }, () =>
      fetch(`${BASE}/dashboard/api/breakdown?site=${SITE}&period=30d&tz=0`, { headers, signal: AbortSignal.timeout(300) }).catch(() => null),
    ),
  );
  await load(1, 1, () => fetch(`${BASE}/dashboard/api/breakdown?site=${SITE}&period=30d&tz=0`, { headers }));
  clearInterval(watch);
  show('during a report after 8 that were given up', { ...memory(server.pid), own: top }, REPORT_LIMIT);
  await sleep(12_000);
  show('at rest, 12 seconds later', memory(server.pid), REST_LIMIT);
  console.log(`highest ever, with file pages: ${(memory(server.pid).peak / 1024).toFixed(1)} MB`);
} finally {
  server?.kill();
  rmSync(data, { recursive: true, force: true });
}
