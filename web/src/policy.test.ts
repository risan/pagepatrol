import { readdir, readFile } from 'node:fs/promises';
import { fileURLToPath } from 'node:url';
import { expect, it } from 'vitest';

it('shows what apps and visitors send only as text', async () => {
  const root = fileURLToPath(new URL('.', import.meta.url));
  const files = (await readdir(root, { recursive: true })).filter((name) => /(?<!\.test)\.(?:vue|ts)$/.test(name));
  expect(files.length).toBeGreaterThan(50);

  for (const file of files) {
    expect(await readFile(root + file, 'utf8'), file).not.toMatch(
      /v-html|innerHTML|insertAdjacentHTML|outerHTML|document\.write/,
    );
  }
});
