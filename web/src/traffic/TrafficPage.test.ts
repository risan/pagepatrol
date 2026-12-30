// @vitest-environment happy-dom
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { nextTick } from 'vue';
import { router } from '../router';
import { closeApp, openApp } from '../testing/app';
import type { Insight } from '../shared/types';
import { breakdown, site } from '../testing/data';
import { button, fakeApi, link, text, type, until, type Answer, type Call } from '../testing/dom';

const shop = site('site-1', 'example.com');
const blog = site('site-2', 'example.org');

let answers: Record<string, (url: URL) => Answer>;
let calls: Call[];

beforeEach(() => {
  localStorage.clear();
  answers = {
    '/me': () => ({ public_url: '' }),
    '/sites': () => ({ sites: [shop, blog] }),
    '/errors/projects': () => ({ projects: [] }),
    '/live': () => ({ live: 1 }),
    '/breakdown': (url) => breakdown(url.searchParams.get('site')!),
  };
  calls = fakeApi(answers);
});

afterEach(() => {
  closeApp();
  vi.useRealTimers();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

const page = {
  visitors: 1,
  views: 1,
  timed_views: 0,
  scroll_views: 0,
  previous_views: 0,
  likes: 0,
  avg_engaged_seconds: null,
  avg_scroll_depth: null,
  reading_views: 0,
  completed_reads: 0,
};
const views = () => document.querySelector('.dashboard-stack')?.textContent ?? '';
const reports = () => calls.filter(({ url }) => url.includes('/breakdown?'));
const query = () => router.currentRoute.value.query;

it.each([
  ['/dashboard', { site: 'all' }],
  ['/dashboard?device=Mobile&page=/a', { site: 'all', device: 'Mobile' }],
  ['/dashboard?site=example.org&page=/a', { site: 'site-2', page: '/a' }],
  ['/dashboard?site=gone&page=/a&device=Mobile', { site: 'all', device: 'Mobile' }],
])('goes from %s to a valid site', async (path, expected) => {
  await openApp(path);
  await until(() => expect(query()).toMatchObject(expected));
  expect(Object.keys(query())).not.toContain(Object.keys(expected).includes('page') ? 'gone' : 'page');
});

it('shows the numbers of the newest question only, and keeps them when a refresh fails', async () => {
  const slow = Promise.withResolvers<object>();
  answers['/breakdown'] = (url) =>
    url.searchParams.get('period') === '30d' ? slow.promise : breakdown('site-1', 1234);
  await openApp('/dashboard?site=site-1&period=30d');
  await until(() => expect(reports()).toHaveLength(1));
  await router.push('/dashboard?site=site-1&period=7d');
  await until(() => expect(views()).toContain('1,234'));
  slow.resolve(breakdown('site-1', 5678));
  await new Promise((resolve) => setTimeout(resolve));
  expect(views()).not.toContain('5,678');

  answers['/breakdown'] = () => Response.json({ error: 'Try later' }, { status: 500 });
  document.querySelector<HTMLButtonElement>('.refresh-button')!.click();
  await until(() => expect(text()).toContain('Try later'));
  expect(views()).toContain('1,234');
});

it('reads old numbers again when the tab is shown, without a sign of loading', async () => {
  vi.useFakeTimers({ toFake: ['Date'] });
  let count = 1234;
  answers['/breakdown'] = () => breakdown('site-1', count);
  await openApp('/dashboard?site=site-1');
  await until(() => expect(views()).toContain('1,234'));
  document.dispatchEvent(new Event('visibilitychange'));
  expect(reports()).toHaveLength(1);

  vi.setSystemTime(Date.now() + 6 * 60_000);
  count = 5678;
  document.dispatchEvent(new Event('visibilitychange'));
  expect(document.querySelector('[aria-busy="true"]')).toBeNull();
  await until(() => expect(views()).toContain('5,678'));
  expect(reports()).toHaveLength(2);
  // One for the page, and one for the tab.
  expect(calls.filter(({ url }) => url.includes('/live?'))).toHaveLength(3);
});

it('keeps the focus on a filter while its numbers load, but no action of the old report', async () => {
  await openApp('/dashboard?site=site-1');
  await until(() => expect(views()).toContain('Visitors'));
  answers['/breakdown'] = () => new Promise(() => {});
  await router.push('/dashboard?site=site-1&device=Mobile');
  await until(() => expect(document.querySelector('.dashboard-stack[aria-busy="true"]')).not.toBeNull());
  expect(document.querySelector('[inert]')).toBeNull();

  const data = document.querySelector<HTMLElement>('.dashboard-stack [aria-label="View data"]')!;
  data.focus();
  data.click();
  await new Promise((resolve) => setTimeout(resolve));
  expect(document.activeElement).toBe(data);
  expect(document.querySelector('dialog')).toBeNull();

  answers['/breakdown'] = () => breakdown('site-1');
  await router.push('/dashboard?site=site-1');
  await until(() => expect(document.querySelector('.dashboard-stack[aria-busy="true"]')).toBeNull());
  document.querySelector<HTMLElement>('.dashboard-stack [aria-label="View data"]')!.click();
  await until(() => expect(document.querySelector('dialog')).not.toBeNull());
  answers['/breakdown'] = () => new Promise(() => {});
  await router.push('/dashboard?site=site-1&device=Mobile');
  await until(() => expect(document.querySelector('.dashboard-stack[aria-busy="true"]')).not.toBeNull());
  button('Close data table').click();
  await until(() => expect(document.querySelector('dialog')).toBeNull());
});

it('holds the actions of an empty report too, while another one loads', async () => {
  answers['/breakdown'] = () =>
    breakdown('all', 0, { missing: [{ path: '/old', source: null, hits: 1 }], missing_hits: 1 });
  await openApp('/dashboard/pages?site=all');
  await until(() => expect(text()).toContain('No page views in this period'));
  const data = () => document.querySelector<HTMLElement>('.dashboard-stack [aria-label="View data"]')!;
  answers['/breakdown'] = () => new Promise(() => {});
  await router.push('/dashboard/pages?site=all&period=30d');
  await until(() => expect(document.querySelector('.dashboard-stack[aria-busy="true"]')).not.toBeNull());
  data().click();
  await new Promise((resolve) => setTimeout(resolve));
  expect(document.querySelector('dialog')).toBeNull();
});

it.each(['', '/pages', '/engagement', '/sources', '/visitors'])(
  'writes one of a thing in the singular on "%s"',
  async (view) => {
    await openApp(`/dashboard${view}?site=site-1`);
    await until(() =>
      expect(document.querySelector('.online-status')?.textContent).toContain('1 visitor online in the last five'),
    );
    await until(() => expect(document.querySelector('.dashboard-stack .panel')).not.toBeNull());
    // "0 of 1 page views" is right.
    expect(text()).not.toMatch(/(?<!of )\b1 (page )?views\b/);
  },
);

it('names each city for a screen reader', async () => {
  answers['/breakdown'] = () =>
    breakdown('site-1', 1, {
      countries: [{ code: 'GB', views: 1 }],
      cities: [{ city: 'London', country: 'GB', views: 1 }],
    });
  await openApp('/dashboard/visitors?site=site-1');
  await until(() => expect(text()).toContain('London'));
  await until(() => expect(text()).toContain('1 page view'));
  const labels = [...document.querySelectorAll('.panel button')].map((item) => item.getAttribute('aria-label'));
  expect(labels.filter((label) => label?.includes('London'))).not.toHaveLength(0);
  expect(labels.join(' ')).not.toContain('GB:London');
});

it('opens the page of a note, and leaves the other notes as text', async () => {
  const insights: Insight[] = [
    { kind: 'peak', tone: 'good', label: 'Busiest day', name: 'Wed, Dec 30', figure: '90 visitors', detail: '9.0×' },
    {
      kind: 'rising_page',
      tone: 'good',
      label: 'Rising page',
      name: '/about/',
      figure: '30 views',
      detail: 'up from 4',
      page: 'about',
    },
  ];

  answers['/breakdown'] = (url) => breakdown('site-1', 1, { page: url.searchParams.get('page'), insights });
  await openApp('/dashboard?site=site-1');
  await until(() => expect(text()).toContain('30 views · up from 4'));

  const notes = () => [...document.querySelectorAll<HTMLElement>('.insights button')];

  expect(notes().map((note) => note.title)).toEqual(['Open /about/']);
  notes()[0].click();
  await until(() => expect(query()).toEqual({ site: 'site-1', page: 'about' }));
  await until(() => expect(notes()).toHaveLength(0));
  expect(text()).toContain('Rising page');
});

it('shows all pages of the report from one answer, and keeps the period and the filters', async () => {
  await openApp('/dashboard?site=site-1&period=30d&device=Mobile');
  await until(() => expect(text()).toContain('What stands out'));

  for (const [name, card] of [
    ['Pages', 'Page transitions'],
    ['Engagement', 'Reading completion'],
    ['Sources', 'Campaigns'],
    ['Visitors', 'Top countries'],
    ['Overview', 'Top sources'],
  ]) {
    link(name).click();
    await until(() => expect(views()).toContain(card));
    expect(query()).toEqual({ site: 'site-1', period: '30d', device: 'Mobile' });
    expect(document.querySelector('.side-nav [aria-current="page"]')!.textContent!.trim()).toBe(name);
    expect(document.title).toBe(`${name} · example.com · PagePatrol`);
  }

  expect(router.currentRoute.value.path).toBe('/dashboard');
  expect(reports()).toHaveLength(1);
});

it('rates the speed, and asks again only with a new report', async () => {
  const none = { value: null, previous: null, views: 0, good: 0, poor: 0 };
  const values = { lcp: 4100, inp: null, cls: 0.05, measured: 8 };
  answers['/breakdown'] = (url) =>
    url.searchParams.has('speed')
      ? {
          lcp: { value: 2600, previous: 1900, views: 1200, good: 600, poor: 300 },
          inp: none,
          cls: { ...none, previous: 0.05, views: 4, good: 4 },
          devices: [{ ...values, name: 'mobile' }],
          pages: [{ ...values, slug: 'slow', path: '/slow/' }],
        }
      : breakdown('site-1', 1, { generated_at: '2026-12-26T10:00:00.000Z' });
  await openApp('/dashboard/speed?site=site-1&period=30d');
  await until(() => expect(views()).toContain('Slowest pages'));

  const cards = [...document.querySelectorAll('.speed .card')].map((card) => card.textContent!);
  expect(cards[0]).toContain('2.6 sFairwas 1.9 s');
  expect(cards[0]).toMatch(/Good 50%Fair 25%Poor 25%Measured on 1,200 views/);
  expect(cards[1]).toContain('Not measured in this period');
  // Too few for a number now, but not in the period before.
  expect(cards[2]).toMatch(/—was 0\.05 ?Measured on 4 views, and 5 are needed/);
  expect(document.querySelector('.speed .pages [title="Poor"]')!.textContent).toBe('4.1 s');
  // The numbers are those of the report on the page.
  expect(reports()).toHaveLength(2);
  expect(reports()[1].url).toContain('asOf=2026-12-26T10%3A00%3A00.000Z');

  // A refresh of the report keeps the list and what is typed there.
  const search = document.querySelector<HTMLInputElement>('.speed input[type="search"]')!;
  const answer = answers['/breakdown'];
  answers['/breakdown'] = (url) =>
    url.searchParams.has('speed') ? answer(url) : breakdown('site-1', 1, { generated_at: '2026-12-26T10:06:00.000Z' });
  document.querySelector<HTMLButtonElement>('[aria-label^="Refresh"]')!.click();
  await until(() => expect(reports()).toHaveLength(4));
  expect(document.querySelector('.speed input[type="search"]')).toBe(search);

  button('Filter by device Phones').click();
  await until(() => expect(query()).toEqual({ site: 'site-1', period: '30d', device: 'mobile' }));
  await until(() => expect(reports()).toHaveLength(6));
  expect(reports()[5].url).toMatch(/device=mobile.*speed=1/);
});

it('has the same pages in the tabs of a phone, and the sections in its bar', async () => {
  await openApp('/dashboard/Sources?site=site-1&period=30d');
  await until(() => expect(views()).toContain('Campaigns'));
  expect([...document.querySelectorAll('.list-card h2')].map((item) => item.textContent)).toEqual([
    'Channels',
    'Websites & apps',
    'Campaigns',
  ]);
  const places = (nav: string) =>
    [...document.querySelectorAll(`${nav} a`)].map((item) => item.getAttribute('href')!.split('?')[0]);
  const current = (nav: string) => document.querySelector(`${nav} [aria-current="page"]`)!.textContent!.trim();

  expect(places('.view-tabs')).toEqual(
    ['', '/pages', '/engagement', '/sources', '/visitors', '/speed'].map((view) => '/dashboard' + view),
  );
  expect(places('.phone-nav')).toEqual(
    ['', '/errors', '/uptime', '/jobs', '/sites'].map((view) => '/dashboard' + view),
  );
  expect([current('.side-nav'), current('.view-tabs'), current('.phone-nav')]).toEqual([
    'Sources',
    'Sources',
    'Traffic',
  ]);
  document.querySelector<HTMLElement>('.view-tabs a[href*="/pages"]')!.click();
  await until(() => expect(views()).toContain('Page transitions'));
  expect(query()).toEqual({ site: 'site-1', period: '30d' });
});

it('keeps the total of the exits, which can be more than the listed pages have', async () => {
  answers['/breakdown'] = () => {
    const report = breakdown('site-1', 60, { exits: [{ path: '/a', exits: 1, eligible_views: 2 }] });

    return { ...report, reader_totals: { ...report.reader_totals, exits: 51 } };
  };
  await openApp('/dashboard/pages?site=site-1');
  await until(() => expect(document.querySelector('#page-tab-exit')).not.toBeNull());
  document
    .querySelector('#page-tab-exit')!
    .dispatchEvent(new MouseEvent('mousedown', { bubbles: true, cancelable: true }));
  document.querySelector<HTMLElement>('#page-tab-exit')!.click();
  await until(() => expect(document.querySelector('.exit-total')?.textContent).toBe('51 estimated exits'));
});

it('ranks only pages with views on the overview', async () => {
  answers['/breakdown'] = () =>
    breakdown('site-1', 1, {
      pages: [
        { ...page, slug: 'seen', path: '/seen' },
        { ...page, slug: 'liked', path: '/liked', views: 0, visitors: 0, likes: 1 },
      ],
    });
  await openApp('/dashboard?site=site-1');
  await until(() => expect(document.querySelectorAll('.top-list li')).toHaveLength(1));
  expect(document.querySelector('.top-list li')!.textContent).toContain('/seen');
});

it('never names another period than the one of the numbers', async () => {
  const shown = () => document.querySelector('.period-text')!.textContent!.trim();
  await openApp('/dashboard?site=site-1&period=7d');
  await until(() => expect(shown()).toBe('Last 7 daysDec 24–25, 2026'));

  const slow = Promise.withResolvers<object>();
  answers['/breakdown'] = () => slow.promise;
  await router.push('/dashboard?site=site-1&period=7d&back=1');
  await until(() => expect(shown()).toBe('Earlier dates'));
  document.querySelector<HTMLElement>('.period-button')!.click();
  await until(() => expect(link('Last 7 days')).toBeDefined());
  expect(link('Last 7 days').getAttribute('aria-current')).toBeNull();
  slow.resolve(breakdown('site-1'));
  await until(() => expect(shown()).toBe('Dec 24–25, 2026'));
});

it('does not open the calendar in a menu that was closed and opened again', async () => {
  await openApp('/dashboard?site=site-1');
  await until(() => expect(document.querySelector('.period-button')).not.toBeNull());
  const period = () => document.querySelector<HTMLElement>('.period-button')!;
  period().click();
  await until(() => expect(button('Custom dates')).toBeDefined());
  const choice = button('Custom dates');
  choice.click();
  period().click();
  await nextTick();
  period().click();
  await until(() => expect(button('Custom dates')).toBeDefined());
  await new Promise((resolve) => setTimeout(resolve, 50));
  expect(button('Apply dates')).toBeUndefined();
  expect(button('Custom dates')).toBeDefined();
});

it('stays on the page of the report when a filter changes', async () => {
  answers['/breakdown'] = () => breakdown('site-1', 1, { pages: [{ ...page, slug: 'about', path: '/about' }] });
  await openApp('/dashboard/engagement?site=site-1');
  await until(() => expect(button('Filter to /about')).toBeDefined());
  button('Filter to /about').click();
  await until(() => expect(query().page).toBe('about'));
  expect(router.currentRoute.value.path).toBe('/dashboard/engagement');
});

it('leads from the short lists of the overview to a filter', async () => {
  const channel = { visitors: 1, views: 1, timed_views: 0, avg_engaged_seconds: null, previous_views: 0 };
  answers['/breakdown'] = () =>
    breakdown('site-1', 1, {
      channels: [
        { ...channel, channel: 'internal' },
        { ...channel, channel: 'search' },
      ],
    });
  await openApp('/dashboard?site=site-1');
  await until(() => expect(button('Search')).toBeDefined());
  expect(document.querySelectorAll('.top-list li')).toHaveLength(1);
  button('Search').click();
  await until(() => expect(query().channel).toBe('search'));
});

it('hides the point of the chart when the mouse leaves after a click, and keeps the one that was tapped', async () => {
  await openApp('/dashboard?site=site-1');
  await until(() => expect(document.querySelector('.chart-canvas')).not.toBeNull());
  const chart = document.querySelector<SVGElement>('.chart-canvas')!;
  const tooltip = () => document.querySelector('.chart-tooltip');
  const leave = (pointerType: string) => chart.dispatchEvent(new PointerEvent('pointerleave', { pointerType }));

  chart.dispatchEvent(new PointerEvent('pointermove', { pointerType: 'mouse' }));
  chart.focus();
  await until(() => expect(tooltip()).not.toBeNull());
  leave('touch');
  await new Promise((resolve) => setTimeout(resolve));
  expect(tooltip()).not.toBeNull();
  leave('mouse');
  await until(() => expect(tooltip()).toBeNull());
});

it('shows one tooltip for all cells of the heatmap', async () => {
  await openApp('/dashboard/visitors?site=site-1');
  await until(() => expect(document.querySelector('[data-heat-cell="0-9"]')).not.toBeNull());
  const tooltip = () => document.querySelector('.heatmap-tooltip')?.textContent?.trim();
  document.querySelector('[data-heat-cell="0-9"]')!.dispatchEvent(new PointerEvent('pointerenter'));
  await until(() => expect(tooltip()).toBe('Monday, 09:00–10:00 · 1 view'));
  document.querySelector<HTMLElement>('[data-heat-cell="1-0"]')!.focus();
  await until(() => expect(tooltip()).toBe('Tuesday, 00:00–01:00 · 0 views'));
  expect(document.querySelectorAll('.heatmap-tooltip')).toHaveLength(1);
});

it('loads the calendar when it opens, with the dates of the report, and applies them', async () => {
  await openApp('/dashboard?site=site-1');
  await until(() => expect(text()).toContain('Dec 24–25, 2026'));
  document.querySelector<HTMLElement>('.period-button')!.click();
  await until(() => expect(button('Custom dates')).toBeDefined());
  button('Custom dates').click();
  await until(() => expect(button('Apply dates')).toBeDefined());
  expect(document.querySelector('.selection')!.textContent).toContain('Dec 24, 2026');
  button('Apply dates').click();
  await until(() => expect(query()).toMatchObject({ period: 'custom', from: '2026-12-24', to: '2026-12-25' }));
  await until(() => expect(button('Apply dates')).toBeUndefined());
});

it.each([
  ['a finger', true],
  ['a mouse', false],
])('keeps the keyboard away after a page is chosen with %s', async (_, coarse) => {
  vi.spyOn(window, 'matchMedia').mockReturnValue({ matches: coarse } as MediaQueryList);
  answers['/pages'] = () => ({ pages: [{ slug: 'about', path: '/about' }], has_more: false });
  await openApp('/dashboard?site=site-1');
  await until(() => expect(document.querySelector('input[role="combobox"]')).not.toBeNull());
  const input = document.querySelector<HTMLInputElement>('input[role="combobox"]')!;
  input.focus();
  // Past the pause that the finder waits for before it searches.
  vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
  type(input, 'abo');
  await vi.advanceTimersByTimeAsync(1000);
  vi.useRealTimers();
  await until(() => expect(document.querySelector('[role="option"]')).not.toBeNull());
  document.querySelector<HTMLElement>('[role="option"]')!.click();
  await until(() => expect(query().page).toBe('about'));
  expect(document.activeElement === input).toBe(!coarse);
});

it('leads to the Errors page of a site with the same period', async () => {
  await openApp('/dashboard?site=site-1&period=90d');
  await until(() => expect(link('Errors')).toBeDefined());
  expect(link('Errors').getAttribute('href')).toContain('period=90d');
});
