// @vitest-environment happy-dom
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { nextTick } from 'vue';
import { router } from './router';
import { closeApp, openApp } from './testing/app';
import { breakdown, issue, issueList, project, site } from './testing/data';
import { button, fakeApi, link, text, until, type Answer, type Call } from './testing/dom';
import { entries, reloadWorkspace } from './workspace';

const shop = site('site-1', 'example.com');

let answers: Record<string, (url: URL) => Answer>;
let calls: Call[];

beforeEach(() => {
  answers = {
    '/me': () => ({ public_url: '' }),
    '/sites': () => ({ sites: [shop] }),
    '/errors/projects': () => ({ projects: [project(1, 'example.com', shop.id), project(2, 'worker')] }),
    '/errors/issues': () => issueList(11, 12),
    '/errors/issues/11': () => ({ issue: issue(11), samples: [], daily: [], today: 20_800 }),
    '/breakdown': () => breakdown(shop.id),
  };
  calls = fakeApi(answers);
});

afterEach(() => {
  closeApp();
  vi.useRealTimers();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

const picker = () => document.querySelector('.site-select-wrap')?.textContent;
const dialog = () => document.querySelector('dialog');
const query = () => router.currentRoute.value.query;

it('drops the issues and the selection of one project as soon as another one is chosen', async () => {
  await openApp('/dashboard/errors?site=site-1');
  await until(() => expect(text()).toContain('Problem 11'));
  const search = document.querySelector('input[type="search"]');
  document.querySelector<HTMLInputElement>('[aria-label="Select issue 11"]')!.click();
  await until(() => expect(button('Resolve').disabled).toBe(false));

  const next = Promise.withResolvers<object>();
  answers['/errors/issues'] = () => next.promise;
  await router.push('/dashboard/errors?site=app:2&q=disk');
  await until(() => expect(text()).toContain('Loading issues'));
  expect(text()).not.toContain('Problem 11');
  expect(button('Resolve')).toBeUndefined();
  expect(document.querySelector('input[type="search"]')).toBe(search);

  next.resolve(issueList(21));
  await until(() => expect(text()).toContain('Problem 21'));
});

it('allows no second change until the list after the first one is there', async () => {
  await openApp('/dashboard/errors?site=site-1');
  await until(() => expect(text()).toContain('Problem 11'));
  document.querySelector<HTMLInputElement>('[aria-label="Select issue 11"]')!.click();
  await until(() => expect(button('Resolve')).toBeDefined());

  const next = Promise.withResolvers<object>();
  let reads = 0;
  answers['/errors/issues'] = () => {
    reads += 1;

    return reads === 1 ? { ok: true } : next.promise;
  };
  button('Resolve').click();
  await until(() => expect(reads).toBe(2));
  expect(button('Resolve').disabled).toBe(true);
  expect([...document.querySelectorAll<HTMLInputElement>('.check')].map(({ disabled }) => disabled)).toEqual([
    true,
    true,
    true,
  ]);

  next.resolve(issueList(12));
  await until(() => expect(button('Resolve')).toBeUndefined());
  expect(calls.filter(({ method }) => method === 'PATCH').map(({ body }) => body)).toEqual([
    { ids: [11], status: 'resolved' },
  ]);
});

it('shows and changes only the issue in the address, and names it in the title', async () => {
  await openApp('/dashboard/errors/11');
  await until(() => expect(text()).toContain('#11'));
  expect(document.title).toBe('TypeError: Problem 11 · PagePatrol');
  await router.replace('/dashboard/errors/11?period=7d');
  await nextTick();
  expect(document.title).toBe('TypeError: Problem 11 · PagePatrol');

  await router.push('/dashboard/errors/12');
  await until(() => expect(calls.at(-1)!.url).toBe('/dashboard/api/errors/issues/12'));
  expect(text()).not.toContain('#11');
  expect(document.title).toBe('Issue 12 · PagePatrol');
});

it('shows the list at once on the way back from an issue, so that the place in it can be found', async () => {
  answers['/errors/issues'] = () => issueList(31, 32);
  await openApp('/dashboard/errors?site=site-1&level=error');
  await until(() => expect(text()).toContain('Problem 31'));
  await router.push('/dashboard/errors/11?site=site-1&level=error');
  await until(() => expect(text()).toContain('#11'));

  const next = Promise.withResolvers<object>();
  answers['/errors/issues'] = () => next.promise;
  await router.push('/dashboard/errors?site=site-1&level=error');
  expect(text()).toContain('Problem 31');
  expect(text()).toContain('Problem 32');
  expect(document.querySelector<HTMLInputElement>('[aria-label="Select issue 31"]')!.disabled).toBe(true);

  next.resolve(issueList(32));
  await until(() => expect(text()).not.toContain('Problem 31'));
});

it('keeps the choice of all sites on Traffic, and shows the only website there', async () => {
  await openApp('/dashboard?site=all&period=7d');
  await until(() => expect(calls.some(({ url }) => url.includes('/breakdown?site=site-1&'))).toBe(true));
  expect(query().site).toBe('all');
  expect(picker()).toContain('example.com');

  await router.push({ name: 'errors', query: query() });
  await until(() => expect(picker()).toContain('All sites'));
});

it('moves away from an empty last page, but not because of a kept answer', async () => {
  let total = 25;
  answers['/errors/issues'] = (url) => ({ ...issueList(Number(url.searchParams.get('offset')) ? 31 : 41), total });
  const last = '/dashboard/errors?site=site-1&start=25';
  await openApp(last);
  await until(() => expect(text()).toContain('Problem 41'));
  expect(query().start).toBeUndefined();

  total = 26;
  await router.push(last);
  await new Promise((resolve) => setTimeout(resolve, 20));
  expect(text()).toContain('Problem 31');
  expect(query().start).toBe('25');
});

it('lets nobody stop watching a job before the server confirmed the list', async () => {
  const job = {
    project_id: 1,
    project_name: 'worker',
    name: 'backup',
    every: 60,
    last_at: 0,
    due_at: 0,
    late: false,
    watched: true,
  };
  answers['/errors/jobs'] = () => ({ jobs: [job] });
  await openApp('/dashboard/jobs');
  await until(() => expect(button('Stop watching backup')?.disabled).toBe(false));
  await router.push('/dashboard/sites');
  const next = Promise.withResolvers<object>();
  answers['/errors/jobs'] = () => next.promise;
  await router.push('/dashboard/jobs');
  await until(() => expect(button('Stop watching backup')?.disabled).toBe(true));
  next.resolve({ jobs: [job] });
  await until(() => expect(button('Stop watching backup')?.disabled).toBe(false));

  // After it is gone, the old row must not wait for the next list.
  answers['/errors/jobs'] = () => (calls.at(-1)!.method === 'DELETE' ? { ok: true } : new Promise(() => {}));
  button('Stop watching backup').click();
  await until(() => expect(dialog()).not.toBeNull());
  button('Stop watching', dialog()!).click();
  await until(() => expect(dialog()).toBeNull());
  expect(button('Stop watching backup')).toBeUndefined();
});

it('does not call a job on time that nobody watches', async () => {
  const job = { project_id: 1, project_name: 'worker', every: 60, last_at: 0, due_at: 0 };
  answers['/errors/jobs'] = () => ({
    jobs: [
      { ...job, name: 'live', late: true, watched: true },
      { ...job, name: 'next', late: false, watched: true },
      { ...job, name: 'staging', late: false, watched: false },
    ],
  });
  await openApp('/dashboard/jobs');
  await until(() => expect(text()).toContain('staging'));
  expect(document.querySelector('.late')!.textContent!.trim()).toBe('Late');
  expect(document.querySelectorAll('.on-time')).toHaveLength(1);
  expect(text()).toContain('Not watched');
});

it('keeps the event on the screen when a newer one arrives', async () => {
  const sample = (slot: number, ts: number) => ({
    slot,
    ts,
    release: null,
    environment: null,
    data: { stack: `at ${ts}` },
  });
  const answer = (...samples: object[]) => ({ issue: issue(11), samples, daily: [], today: 20_800 });
  answers['/errors/issues/11'] = () => answer(sample(1, 200), sample(0, 100));
  await openApp('/dashboard/errors/11');
  await until(() => expect(text()).toContain('1 of 2'));
  button('Older event').click();
  await until(() => expect(text()).toContain('2 of 2'));

  answers['/errors/issues/11'] = () => answer(sample(2, 300), sample(1, 200), sample(0, 100));
  // Old numbers are read again when the tab is shown.
  vi.useFakeTimers({ toFake: ['Date'] });
  vi.setSystemTime(Date.now() + 6 * 60_000);
  document.dispatchEvent(new Event('visibilitychange'));
  await until(() => expect(text()).toContain('3 of 3'));
  expect(text()).toContain('at 100');
});

it('shows which website is down and why, and one that never answered without an alarm', async () => {
  const checked = {
    id: 'site-1',
    name: 'Shop',
    domain: 'example.com',
    address: 'https://example.com/',
    status: 'down',
    checked_at: Date.now(),
    down_since: Date.now() - 6 * 60_000,
    reason: 'Answered with error 503',
    ms: 80,
    ms_7d: 90,
    uptime_7d: 0.9995,
    uptime_30d: 1,
    uptime_90d: 1,
    uptime_12mo: 0.5,
    days: [{ day: 20_800, up: 1434, down: 6, up_ms: 1434 * 90 }],
    weeks: [],
  };
  const waiting = {
    ...checked,
    id: 'site-2',
    name: 'New',
    status: 'waiting',
    down_since: null,
    reason: null,
    days: [],
  };
  const all = answers['/sites'];
  answers['/uptime'] = () => ({ today: 20_800, sites: [checked, waiting], outages: [] });
  answers['/sites'] = () => ({ sites: [] });
  await openApp('/dashboard/uptime');
  await until(() => expect(text()).toContain('1 website is down now.'));
  expect(text()).toContain('for 6m. Answered with error 503');
  expect(text()).toContain('99.95%');
  expect(text()).toContain('No answer yet');
  expect(document.querySelector('svg.strip')!.getAttribute('aria-label')).toBe('Last 90 days: 1 day with downtime');

  // It was added in another tab, so this page does not know its settings yet.
  button('Settings for Shop').click();
  await until(() => expect(text()).toContain('The settings could not be opened.'));
  answers['/sites'] = all;
  button('Settings for Shop').click();
  await until(() => expect(dialog()?.textContent).toContain('Check that this site is up'));

  // It is removed there, so its row goes away too.
  answers['/sites'] = () => ({ sites: [] });
  answers['/uptime'] = () => ({ today: 20_800, sites: [waiting], outages: [] });
  await reloadWorkspace();
  await until(() => expect(text()).not.toContain('is down now'));
  expect(dialog()).toBeNull();
});

it('checks only the websites that the owner chose', async () => {
  const other = { id: 'site-1', name: 'Shop', domain: 'example.com', status: 'off', days: [], weeks: [] };
  answers['/uptime'] = () => ({ today: 20_800, sites: [other], outages: [] });
  await openApp('/dashboard/uptime');
  await until(() => expect(text()).toContain('No website is checked now.'));
  expect(document.querySelector('svg.strip')).toBeNull();

  answers['/uptime'] = () => ({
    today: 20_800,
    sites: [{ ...other, status: 'waiting', uptime_90d: 0.9, uptime_12mo: 0.8 }],
    outages: [],
  });
  button('Shop').click();
  await until(() => expect(text()).toContain('No answer yet'));
  expect(calls.find(({ method }) => method === 'PATCH')!.body).toEqual({ id: 'site-1', uptime: true });
  expect(text()).toContain('90.00%');
  button('12 months').click();
  await until(() => expect(text()).toContain('80.00%'));
  expect(document.querySelector('svg.strip')!.getAttribute('aria-label')).toContain('Last 12 months');
});

it('lets nobody change an issue before the server confirmed what is shown', async () => {
  answers['/errors/issues/31'] = () => ({ issue: issue(31), samples: [], daily: [], today: 0 });
  await openApp('/dashboard/errors/31');
  await until(() => expect(button('Resolve')?.disabled).toBe(false));
  await router.push('/dashboard/errors/jobs');
  const next = Promise.withResolvers<object>();
  answers['/errors/issues/31'] = () => next.promise;
  await router.push('/dashboard/errors/31');
  await until(() => expect(button('Resolve')?.disabled).toBe(true));
  next.resolve({ issue: { ...issue(31), status: 'resolved' }, samples: [], daily: [], today: 0 });
  await until(() => expect(button('Reopen')?.disabled).toBe(false));
});

it('keeps the period between Traffic and Errors', async () => {
  const period = () => document.querySelector<HTMLElement>('.period-button')!;
  await openApp('/dashboard?site=site-1&period=30d');
  await until(() => expect(period().textContent).toContain('Last 30 days'));
  link('Errors').click();
  await until(() => expect(text()).toContain('last 30 days'));
  expect(calls.some(({ url }) => url === '/dashboard/api/errors/analytics?days=30&project_id=1')).toBe(true);

  period().click();
  await until(() => expect(link('Last 90 days')).toBeDefined());
  // The errors have no other periods, and no calendar.
  expect(link('All time')).toBeUndefined();
  expect(button('Custom dates')).toBeUndefined();
  link('Last 90 days').click();
  await until(() => expect(text()).toContain('last 90 days'));
  expect(link('Last 90 days')).toBeUndefined();
  link('Overview').click();
  await until(() => expect(period().textContent).toContain('Last 90 days'));
});

it('shows no names of the last login after a log out or an expired one', async () => {
  answers['/logout'] = () => ({ ok: true });
  await openApp('/dashboard/errors?site=site-1&level=info');
  await until(() => expect(text()).toContain('Problem 11'));
  button('Log out').click();
  await until(() => expect(router.currentRoute.value.name).toBe('login'));
  expect(entries.value).toEqual([]);

  // Nothing that was read before shows again.
  answers['/errors/issues'] = () => new Promise(() => {});
  await router.push('/dashboard/errors?site=site-1&level=info');
  await until(() => expect(text()).toContain('Loading issues'));
  expect(text()).not.toContain('Problem 11');
  await router.push('/dashboard/login');

  const lists = Promise.withResolvers<object>();
  const expired = answers['/sites'];
  answers['/sites'] = () => lists.promise;
  await router.push('/dashboard/errors');
  await until(() => expect(text()).toContain('Loading dashboard'));
  expect(picker()).toBeUndefined();

  answers['/sites'] = expired;
  lists.resolve(Response.json({}, { status: 401 }));
  await until(() => expect(router.currentRoute.value.name).toBe('login'));
  expect(entries.value).toEqual([]);
  await router.push('/dashboard/errors');
  await until(() => expect(picker()).toContain('All sites'));

  answers['/errors/issues'] = () => Response.json({}, { status: 401 });
  await router.push('/dashboard/errors?status=all');
  await until(() => expect(router.currentRoute.value.name).toBe('login'));
  expect(entries.value).toEqual([]);
  answers['/me'] = () => Response.json({ error: 'Try later' }, { status: 500 });
  await router.push('/dashboard/errors');
  await until(() => expect(text()).toContain('Try later'));
  expect(picker()).toBeUndefined();
});

it.each([
  ['makes the project', () => ({ id: 1 })],
  ['has it already', () => Response.json({ error: 'this site has a project already' }, { status: 409 })],
])('tracks errors right on the Errors page, when the server %s', async (_, answer) => {
  let linked = false;
  answers['/errors/projects'] = () => {
    if (calls.at(-1)!.method === 'POST') {
      linked = true;

      return answer();
    }

    return { projects: linked ? [project(1, 'example.com 2', shop.id)] : [] };
  };
  await openApp('/dashboard/errors?site=site-1');
  await until(() => expect(button('Track errors')).toBeDefined());
  button('Track errors').click();
  await until(() => expect(dialog()?.textContent).toContain('Start the error client'));
  expect(calls.find(({ method }) => method === 'POST')).toEqual({
    method: 'POST',
    url: '/dashboard/api/errors/projects',
    body: { site_id: 'site-1' },
  });
});

it('leads to the dialog that the reader needs, and drops it from the address when it closes', async () => {
  answers['/breakdown'] = () => breakdown(shop.id, 0);
  await openApp('/dashboard?site=site-1');
  await until(() => expect(link('Review site setup')).toBeDefined());
  link('Review site setup').click();
  await until(() => expect(dialog()?.textContent).toContain('Paste this tag'));
  button('Close', dialog()!).click();
  await until(() => expect(query()).toEqual({ site: 'site-1' }));
  expect(dialog()).toBeNull();

  answers['/sites'] = () => ({ sites: [] });
  answers['/errors/projects'] = () => ({ projects: [] });
  await openApp('/dashboard/login');
  await router.push('/dashboard');
  await until(() => expect(link('Manage sites')).toBeDefined());
  link('Manage sites').click();
  await until(() => expect(dialog()?.textContent).toContain('Add a site or an app'));
  // The form starts in its first field.
  expect(document.activeElement?.getAttribute('name')).toBe('domain');
  button('Close', dialog()!).click();
  await until(() => expect(query()).toEqual({}));
});

it('does not let the dialog of a new upload token close by accident', async () => {
  answers['/errors/projects/1'] = () => ({ ...project(1, 'example.com', shop.id), upload_token: 'secret-token' });
  await openApp('/dashboard/sites?setup=site-1');
  await until(() => expect(button('Source maps')).toBeDefined());
  button('Source maps').click();
  await until(() => expect(button('Create token')).toBeDefined());
  button('Create token').click();
  await until(() => expect(text()).toContain('Copy the token now'));

  const close = () => button('Close', dialog()!);
  expect(close().disabled).toBe(true);
  expect(dialog()!.dispatchEvent(new Event('cancel', { cancelable: true }))).toBe(false);

  button('I saved the token').click();
  await until(() => expect(close().disabled).toBe(false));
  expect(document.querySelector('input[value="secret-token"]')).toBeNull();
});

it('loads the whole page once for each address when a part of it is gone', async () => {
  const assign = vi.spyOn(window.location, 'assign').mockImplementation(() => {});
  router.addRoute({ path: '/dashboard/gone', component: () => Promise.reject(new TypeError('Failed to fetch')) });
  await openApp('/dashboard/jobs');

  for (let click = 0; click < 2; click += 1) {
    await expect(router.push('/dashboard/gone?tab=1')).rejects.toThrow('Failed to fetch');
  }

  expect(assign.mock.calls).toEqual([['/dashboard/gone?tab=1']]);

  // What Vite sends when a part that no page change asked for cannot load.
  window.dispatchEvent(new Event('vite:preloadError'));
  window.dispatchEvent(new Event('vite:preloadError'));
  expect(assign.mock.calls).toEqual([['/dashboard/gone?tab=1'], ['/dashboard/jobs']]);
});

it('moves past the header with the skip link, without a change of the address', async () => {
  await openApp('/dashboard/jobs?site=site-1');
  await until(() => expect(link('Skip to content')).toBeDefined());
  link('Skip to content').click();
  expect(document.activeElement).toBe(document.querySelector('main'));
  expect(router.currentRoute.value.fullPath).toBe('/dashboard/jobs?site=site-1');
});
