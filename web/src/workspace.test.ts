import { afterEach, expect, it, vi } from 'vitest';
import type { ListedProject } from './errors/types';
import type { Site } from './shared/types';
import {
  clearWorkspace,
  entries,
  errorScope,
  loadWorkspace,
  mergeEntries,
  publicUrl,
  reloadWorkspace,
  sites,
} from './workspace';

const site = (id: string, name = '') => ({ id, domain: id, name }) as Site;
const project = (id: number, name: string, siteId: string | null) => ({ id, name, site_id: siteId }) as ListedProject;

afterEach(() => vi.unstubAllGlobals());

it('shows each website with its project, then the apps', () => {
  const merged = mergeEntries(
    [site('b.com'), site('a.com', 'My blog')],
    [project(1, 'worker', null), project(2, 'b.com', 'b.com'), project(3, 'Old site', 'removed.com')],
  );
  expect(merged.map(({ id, name, project: linked }) => [id, name, linked?.id])).toEqual([
    ['a.com', 'My blog', undefined],
    ['b.com', 'b.com', 2],
    ['app:3', 'Old site', 3],
    ['app:1', 'worker', 1],
  ]);
});

it('shows the newest lists when an older answer arrives last', async () => {
  const older = Promise.withResolvers<void>();
  let reads = 0;
  vi.stubGlobal('fetch', async (url: string) => {
    if (url.endsWith('/projects')) {
      return Response.json({ projects: [], latest_client: '1.0.0' });
    }

    reads += 1;

    if (reads === 1) {
      await older.promise;
      return Response.json({ sites: [site('old.com')] });
    }

    return Response.json({ sites: [site('new.com')] });
  });

  const first = reloadWorkspace();
  await reloadWorkspace();
  older.resolve();
  await first;
  expect(sites.value.map(({ id }) => id)).toEqual(['new.com']);
  expect(errorScope({})).toBe(entries.value[0]);
  expect(errorScope({ site: 'gone.com' })).toBe(entries.value[0]);
  sites.value = [site('a.com'), site('b.com')];
  expect(errorScope({})).toBe('all');
  expect(errorScope({ site: 'b.com' })).toMatchObject({ id: 'b.com' });
});

it('stays empty after the end of a login, also when an answer arrives later', async () => {
  const slow = Promise.withResolvers<void>();
  vi.stubGlobal('fetch', async () => {
    await slow.promise;

    return Response.json({
      public_url: 'https://stats.example.com',
      sites: [site('a.com')],
      projects: [project(1, 'worker', null)],
      latest_client: '1.0.0',
    });
  });

  sites.value = [site('a.com')];
  const pending = loadWorkspace();
  clearWorkspace();
  expect(entries.value).toEqual([]);
  slow.resolve();
  await pending;
  expect([entries.value, publicUrl.value]).toEqual([[], '']);

  await loadWorkspace();
  expect([entries.value.length, publicUrl.value]).toEqual([2, 'https://stats.example.com']);
});
