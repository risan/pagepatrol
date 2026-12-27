// @vitest-environment happy-dom
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { createApp, type App as VueApp } from 'vue';
import App from './App.vue';
import { router } from './router';
import { entries } from './workspace';

type Answer = object | Promise<object>;

const site = { id: 'site-1', domain: 'example.com', name: '', created_at: '2026-12-01 10:00:00' };
const project = (id: number, name: string, siteId: string | null = null) => ({
  id,
  name,
  site_id: siteId,
  address: null,
  created_at: 0,
  daily_item_cap: 1000,
  today_items: 3,
  today_dropped: 0,
  alert_environments: [],
});
const issue = (id: number) => ({
  id,
  project_id: 1,
  message: `Problem ${id}`,
  status: 'open',
  level: 'error',
  environments: [],
});
const list = (...ids: number[]) => ({
  issues: ids.map((id) => ({ ...issue(id), traffic: 2 })),
  total: ids.length,
  counts: { open: ids.length, resolved: 0, ignored: 0 },
  environments: [],
  releases: [],
});

let answers: Record<string, (url: URL) => Answer>;
let calls: { method: string; url: string; body: unknown }[];
let app: VueApp;

beforeEach(() => {
  calls = [];
  answers = {
    '/me': () => ({ public_url: '' }),
    '/sites': () => ({ sites: [site] }),
    '/errors/projects': () => ({ projects: [project(1, 'example.com', site.id), project(2, 'worker')] }),
    '/errors/issues': () => list(11, 12),
  };
  vi.stubGlobal('fetch', async (path: string, { method = 'GET', body }: { method?: string; body?: string }) => {
    const url = new URL(path, 'http://localhost');
    calls.push({ method, url: path, body: body && JSON.parse(body) });
    const answer = await answers[url.pathname.replace('/dashboard/api', '')]?.(url);

    // Without an answer, the request stays on its way.
    return answer instanceof Response ? answer : answer ? Response.json(answer) : new Promise(() => {});
  });
});

afterEach(() => {
  app.unmount();
  document.body.innerHTML = '';
  vi.unstubAllGlobals();
});

async function open(path: string): Promise<void> {
  document.body.innerHTML = '<div id="app"></div>';
  app = createApp(App).use(router);
  await router.push(path);
  app.mount('#app');
}

const text = () => document.body.textContent;
const picker = () => document.querySelector('.site-select-wrap')?.textContent;
const button = (name: string) =>
  [...document.querySelectorAll('button')].find(
    (item) => (item.getAttribute('aria-label') ?? item.textContent?.trim()) === name,
  )!;

it('drops the issues and the selection of one project as soon as another one is chosen', async () => {
  await open('/dashboard/errors?site=site-1');
  await vi.waitFor(() => expect(text()).toContain('Problem 11'));
  const search = document.querySelector('input[type="search"]');
  document.querySelector<HTMLInputElement>('[aria-label="Select issue 11"]')!.click();
  await vi.waitFor(() => expect(button('Resolve').disabled).toBe(false));

  const next = Promise.withResolvers<object>();
  answers['/errors/issues'] = () => next.promise;
  await router.push('/dashboard/errors?site=app:2&q=disk');
  await vi.waitFor(() => expect(text()).toContain('Loading issues'));
  expect(text()).not.toContain('Problem 11');
  expect(button('Resolve')).toBeUndefined();
  expect(document.querySelector('input[type="search"]')).toBe(search);

  next.resolve(list(21));
  await vi.waitFor(() => expect(text()).toContain('Problem 21'));
});

it('allows no second change until the list after the first one is there', async () => {
  await open('/dashboard/errors?site=site-1');
  await vi.waitFor(() => expect(text()).toContain('Problem 11'));
  document.querySelector<HTMLInputElement>('[aria-label="Select issue 11"]')!.click();
  await vi.waitFor(() => expect(button('Resolve')).toBeDefined());

  const next = Promise.withResolvers<object>();
  let reads = 0;
  answers['/errors/issues'] = () => {
    reads += 1;

    return reads === 1 ? { ok: true } : next.promise;
  };
  button('Resolve').click();
  await vi.waitFor(() => expect(reads).toBe(2));
  await new Promise((resolve) => setTimeout(resolve));
  expect(button('Resolve').disabled).toBe(true);

  next.resolve(list(12));
  await vi.waitFor(() => expect(button('Resolve')).toBeUndefined());
  expect(calls.filter(({ method }) => method === 'PATCH').map(({ body }) => body)).toEqual([
    { ids: [11], status: 'resolved' },
  ]);
});

it('shows and changes only the issue in the address', async () => {
  answers['/errors/issues/11'] = () => ({ issue: issue(11), samples: [], daily: [] });
  await open('/dashboard/errors/11');
  await vi.waitFor(() => expect(text()).toContain('#11'));
  await router.push('/dashboard/errors/12');
  await vi.waitFor(() => expect(calls.at(-1)!.url).toBe('/dashboard/api/errors/issues/12'));
  expect(text()).not.toContain('#11');
});

it('keeps the choice of all projects on Traffic, and shows the only website there', async () => {
  await open('/dashboard?site=all&period=7d');
  await vi.waitFor(() => expect(calls.some(({ url }) => url.includes('/breakdown?site=site-1&'))).toBe(true));
  expect(router.currentRoute.value.query.site).toBe('all');
  expect(picker()).toContain('example.com');

  await router.push({ name: 'errors', query: router.currentRoute.value.query });
  await vi.waitFor(() => expect(picker()).toContain('All projects'));
});

it('shows no names of the last login after a log out or an expired one', async () => {
  answers['/logout'] = () => ({ ok: true });
  await open('/dashboard/jobs');
  await vi.waitFor(() => expect(text()).not.toContain('Loading dashboard'));
  button('Log out').click();
  await vi.waitFor(() => expect(router.currentRoute.value.name).toBe('login'));
  expect(entries.value).toEqual([]);

  const lists = Promise.withResolvers<object>();
  const expired = answers['/sites'];
  answers['/sites'] = () => lists.promise;
  await router.push('/dashboard/errors');
  await vi.waitFor(() => expect(text()).toContain('Loading dashboard'));
  expect(picker()).toBeUndefined();

  answers['/sites'] = expired;
  lists.resolve(Response.json({}, { status: 401 }));
  await vi.waitFor(() => expect(router.currentRoute.value.name).toBe('login'));
  expect(entries.value).toEqual([]);
  await router.push('/dashboard/errors');
  await vi.waitFor(() => expect(picker()).toContain('All projects'));

  answers['/errors/issues'] = () => Response.json({}, { status: 401 });
  await router.push('/dashboard/errors?status=all');
  await vi.waitFor(() => expect(router.currentRoute.value.name).toBe('login'));
  expect(entries.value).toEqual([]);
  answers['/me'] = () => Response.json({ error: 'Try later' }, { status: 500 });
  await router.push('/dashboard/errors');
  await vi.waitFor(() => expect(text()).toContain('Try later'));
  expect(picker()).toBeUndefined();
});

it.each([
  ['makes the project', () => ({ id: 1 })],
  ['has it already', () => Response.json({ error: 'this site has a project already' }, { status: 409 })],
])('adds errors to a website with only its ID, when the server %s', async (_, answer) => {
  let linked = false;
  answers['/errors/projects'] = () => {
    if (calls.at(-1)!.method === 'POST') {
      linked = true;

      return answer();
    }

    return { projects: linked ? [project(1, 'example.com 2', site.id)] : [] };
  };
  await open('/dashboard/sites');
  await vi.waitFor(() => expect(text()).toContain('Reports today'));
  button('Setup code for example.com').click();
  await vi.waitFor(() => expect(button('Errors')).toBeDefined());
  button('Errors').click();
  await vi.waitFor(() => expect(button('Track errors')).toBeDefined());
  button('Track errors').click();
  await vi.waitFor(() => expect(text()).toContain('Start the error client'));
  expect(calls.find(({ method }) => method === 'POST')).toEqual({
    method: 'POST',
    url: '/dashboard/api/errors/projects',
    body: { site_id: 'site-1' },
  });
});
