// Compares the public addresses of this server with the old Ooops! worker: the same requests, the same answers, and
// then the same rows.
//
//   node scripts/parity-errors.mjs <address of the old app> <its local SQLite file>
//
// The old app must run locally with its tables made, best from a copy of its repository: this adds a project with
// made-up errors to its database.
import { createHash, randomBytes } from 'node:crypto';
import { rmSync } from 'node:fs';
import { join } from 'node:path';
import { DatabaseSync } from 'node:sqlite';
import { NEW, compare, differences, prepare } from './parity-common.mjs';

const [OLD, FILE] = process.argv.slice(2);
const KEY = randomBytes(16).toString('hex');
const TOKEN = `ooops_${randomBytes(32).toString('hex')}`;
const HEADERS = [
  'access-control-allow-origin',
  'access-control-allow-methods',
  'access-control-allow-headers',
  'access-control-expose-headers',
  'access-control-max-age',
  'cache-control',
  'allow',
];

const old = new DatabaseSync(FILE);
const { lastInsertRowid: project } = old
  .prepare('INSERT INTO projects (name, public_key, upload_token_hash, daily_item_cap, created_at) VALUES (?, ?, ?, 60, ?)')
  .run(`parity ${KEY}`, KEY, createHash('sha256').update(TOKEN).digest('hex'), Date.now());
const { data, start } = prepare(OLD, FILE);

const now = Date.now();
const item = (fields) => ({ fp: '0123456789abcdef', level: 'error', type: 'TypeError', message: 'x is undefined', count: 1, ...fields });
const ingest = (body, query = `?key=${KEY}`, method = 'POST') => ({ path: `/api/ingest${query}`, method, body });
const batch = (items, fields) => ingest({ release: '1.0.0', environment: 'production', sdk: 'ooops-js/0.7.0', items, ...fields });
const map = { version: 3, sources: ['src/app.ts'], names: [], mappings: 'AAAA', file: 'app.js' };
const upload = (fields, token = TOKEN, method = 'PUT') => ({
  path: '/api/source-maps',
  method,
  body: typeof fields === 'string' ? fields : { release: 'abc', asset: '/js/app.js', map, ...fields },
  headers: token && { Authorization: `Bearer ${token}` },
});
const escaped = '\\u0061'.repeat(1400);
const requests = [
  { path: '/api/health' },
  { path: '/api/health', method: 'POST' },
  ingest(undefined, '', 'OPTIONS'),
  ingest(undefined, '', 'GET'),
  ingest({ items: [item()] }, ''),
  ingest({ items: [item()] }, '?key=wrong'),
  ingest({ items: [item()] }, `?key=${'0'.repeat(32)}`),
  ...['', 'x', '[1', '[]', '3', 'null', '{}'].map((body) => ingest(body)),
  ingest('x'.repeat(70_000)),
  ingest('x'.repeat(300_000)),
  ingest('x'.repeat(300_000), '?key=wrong'),
  ...[[], 'x', Array(51).fill(item()), [3], [null]].map((items) => ingest({ items })),
  ...[
    { fp: 'x' }, { fp: 'ABCDEF0123' }, { level: 'fatal' }, { count: 0 }, { count: 1.5 }, { count: '1' }, { count: 1e9 },
    { message: 3 }, { type: 3 }, { visits: -1 }, { visits: 2 },
  ].map((fields) => batch([item(fields)])),
  batch([item({ first_ts: now, last_ts: now, sample: { stack: 'at a (/js/app.js:1:1)', user_agent: 'Googlebot/2.1' } })]),
  batch([item({ first_ts: now - 5000, last_ts: now, count: 3, visits: 2 }), item({ first_ts: now, last_ts: now })]),
  batch([item({ fp: 'aaaaaaaa', type: null, level: 'info', first_ts: now - 9e9, last_ts: now, message: 'é😀'.repeat(600) })]),
  batch([item({ fp: 'bbbbbbbb', first_ts: now, last_ts: now, sample: { text: 'x'.repeat(9000) } })]),
  batch([item({ fp: 'cccccccc', first_ts: now, last_ts: now, count: 3.0 })], { release: 'r'.repeat(201), environment: 'staging' }),
  ingest(`\ufeff{"items":[{"fp":"dddddddd","level":"warning","message":"m","count":1,"first_ts":${now},"last_ts":${now},"sample":{"stack":"${escaped}"}}]}`),
  ingest({ job: { name: 'nightly', every: 60 } }),
  ingest({ job: { name: 'nightly', every: 60 }, items: [] }),
  ...[{ name: '' }, { name: 'x', every: 0 }, { name: 'x' }, 3, { name: 'x'.repeat(300), every: 5 }].map((job) => ingest({ job })),
  upload({}, null),
  upload({}, 'wrong'),
  { ...upload({}, TOKEN, 'GET'), body: undefined },
  upload({}, TOKEN, 'POST'),
  upload({}),
  upload({}),
  upload({ map: { ...map, mappings: 'CAAA' } }),
  upload({ asset: '/a/b.js', map: { ...map, file: 'b.js', sourceRoot: '/x', sourcesContent: ['secret'], extra: 1 } }),
  upload({ asset: '/c.js', map: { ...map, file: undefined, names: ['n'], mappings: 'AAAAA,CAAC;AACA' } }),
  ...['', 'x', '[]', 'x'.repeat(1_600_000), 'x'.repeat(3_000_000)].map((body) => upload(body)),
  ...[{ release: '' }, { asset: 'x' }, { asset: '//x' }, { asset: '/x y' }, { map: 3 }, { map: { ...map, version: 2 } }].map((fields) => upload(fields)),
  ...[{ sections: [] }, { mappings: '!' }, { mappings: 'AA' }, { file: 'other.js' }, { sources: [3] }].map((fields) => upload({ map: { ...map, ...fields } })),
  // Up to the 60 items of a day.
  ...Array.from({ length: 6 }, (_, i) => batch(Array.from({ length: 10 }, (_, j) => item({ fp: `eeeeeee${i}${j}`, first_ts: now, last_ts: now })))),
];

let server;

try {
  server = await start();

  const ask = async (base, { path, method = 'GET', body, headers }) => {
    const response = await fetch(base + path, {
      method,
      headers: { 'Content-Type': 'text/plain', ...headers },
      body: typeof body === 'object' ? JSON.stringify(body) : body,
      redirect: 'manual',
    });
    const text = await response.text();
    let answer = text;

    try {
      answer = JSON.parse(text);
    } catch {
      // Compared as text.
    }

    return { status: response.status, headers: HEADERS.map((name) => `${name}: ${response.headers.get(name)}`), answer };
  };

  await compare(requests, (request) => Promise.all([ask(OLD, request), ask(NEW, request)]));

  // The time of the request itself differs, and the columns that only one side has.
  const issue = 'SELECT id FROM issues WHERE project_id = ?';
  const tables = {
    issues: `SELECT fingerprint, level, type, message, status, count, first_seen / 100000 AS first, last_seen / 100000 AS last,
      first_release, last_release, sample_seq, bot_count, visits, visit_events, environments, quiet, alert IS NULL AS silent
      FROM issues WHERE project_id = ? ORDER BY fingerprint`,
    samples: `SELECT slot, release, environment, data FROM samples WHERE issue_id IN (${issue}) ORDER BY data`,
    issue_daily: `SELECT day, count FROM issue_daily WHERE issue_id IN (${issue}) ORDER BY day, count`,
    usage_daily: 'SELECT day, items, dropped, new_issues, client FROM usage_daily WHERE project_id = ?',
    jobs: 'SELECT name, environment, every, quiet_until FROM jobs WHERE project_id = ?',
    source_maps: 'SELECT release, asset, bytes, payload FROM source_maps WHERE project_id = ? ORDER BY asset',
  };
  const fresh = new DatabaseSync(join(data, 'pagepatrol.db'), { readOnly: true });

  for (const [table, sql] of Object.entries(tables)) {
    const [before, after] = [old, fresh].map((database) => database.prepare(sql).all(project).map((row) => ({ ...row })));
    const found = differences(before, after);

    console.log(`${table}: ${before.length} rows${found.length > 0 ? '' : ', the same'}`);
    found.forEach((line) => console.log(`  ${line}`));

    if (found.length > 0 || before.length === 0) {
      process.exitCode = 1;
    }
  }

  fresh.close();
} finally {
  server?.kill();
  old.close();
  rmSync(data, { recursive: true, force: true });
}
