// What parity.mjs and parity-errors.mjs share.
import { spawn, spawnSync } from 'node:child_process';
import { mkdtempSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { DatabaseSync } from 'node:sqlite';

export const NEW = 'http://127.0.0.1:8899';
const BINARY = process.env.PAGEPATROL_BINARY ?? 'target/debug/pagepatrol';
const TIME = /^\d{4}-\d\d-\d\d[T ][\d:.]+Z?$/;

/** A new database with a copy of the old one in it. */
export function prepare(old, file) {
  if (!/^http:\/\/(127\.0\.0\.1|localhost):\d+$/.test(old)) {
    throw new Error('the old app must run on this machine');
  }

  const data = mkdtempSync(join(tmpdir(), 'pagepatrol-parity-'));
  const env = { PAGEPATROL_DATA_DIR: data, PAGEPATROL_LISTEN: NEW.slice(7) };
  const run = (args, input) => {
    const result = spawnSync(BINARY, args, { env, input, encoding: 'utf8' });

    if (result.status !== 0) {
      throw new Error(result.stderr);
    }

    return result.stdout;
  };
  const copy = join(data, 'old.db');
  const source = new DatabaseSync(file, { readOnly: true });
  source.exec(`VACUUM INTO '${copy}'`);
  source.close();
  console.log(run(['import', copy]).trim());

  const start = async () => {
    const server = spawn(BINARY, ['serve'], { env, stdio: ['ignore', 'ignore', 'inherit'] });

    for (let i = 0; i < 100 && server.exitCode === null; i++) {
      if (await fetch(`${NEW}/api/health`).catch(() => null)) {
        return server;
      }

      await new Promise((resolve) => setTimeout(resolve, 50));
    }

    server.kill();
    throw new Error('the server did not start');
  };

  return { data, run, start };
}

/** The first places where two values differ. Numbers may differ in the last digits of a fraction. */
export function differences(a, b, path = '', found = []) {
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

/** Sends each request to both with `ask`, and prints every difference. */
export async function compare(requests, ask) {
  let wrong = 0;

  for (const [index, request] of requests.entries()) {
    const [before, after] = await ask(request, index);
    const found = differences(before, after);

    if (found.length > 0) {
      wrong += 1;
      console.log(`\n${request.method ?? 'GET'} ${request.path} ${JSON.stringify(request.body ?? '').slice(0, 90)}`);
      found.forEach((line) => console.log(`  ${line}`));
    }
  }

  console.log(`\n${requests.length} requests, ${wrong} with a different answer`);

  if (wrong > 0) {
    process.exitCode = 1;
  }
}
