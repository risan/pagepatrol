import { describe, expect, it } from 'vitest';
import {
  breakdownRequestKey,
  buildBreakdownUrl,
  clearBreakdownFilters,
  createRequestSequence,
  elapsedLabel,
  normalizedDashboardQuery,
  patchQuery,
  siteQuery,
  siteViews,
  stepPeriod,
} from './dashboard-data';

describe('dashboard route data helpers', () => {
  it('keeps report dimensions and steps dates without changing duration or exceeding today', () => {
    const now = new Date('2024-03-01T01:00:00Z');
    const report = { period: 'custom' as const, tz_offset: 0, range: { from: '2024-02-29', to: '2024-03-01' } };
    expect(stepPeriod(report, report.range, -1, now)).toEqual({ from: '2024-02-27', to: '2024-02-28', back: null });
    expect(stepPeriod(report, report.range, 1, now)).toBeNull();
    const weekly = { ...report, period: '7d' as const };
    expect(stepPeriod(weekly, {}, -1, now)).toEqual({ back: '1' });
    expect(stepPeriod(weekly, { back: '1' }, 1, now)).toEqual({ back: null });
    expect(stepPeriod(weekly, {}, 1, now)).toBeNull();
    const query = { period: '7d', back: '2', utm_source: 'newsletter', utm_campaign: 'alpha', utm_medium: 'email' };
    expect(Object.fromEntries(new URLSearchParams(breakdownRequestKey(query)))).toMatchObject(query);
    expect(clearBreakdownFilters(query)).toEqual({ period: '7d', back: '2' });
  });

  it('drops steps back that do not exist without losing dates or filters', () => {
    const query = { period: 'custom', from: '2024-05-22', to: '2024-05-22', utm_medium: 'email' };
    expect(normalizedDashboardQuery({ ...query, back: '1' })).toEqual(query);
    for (const back of ['0', '99999', '-1', null, ['1', '2']]) {
      expect(normalizedDashboardQuery({ period: '7d', back })).toEqual({ period: '7d' });
    }

    expect(normalizedDashboardQuery({ period: 'all', back: '1' })).toEqual({ period: 'all' });
    expect(normalizedDashboardQuery({ period: '7d', back: '2' })).toBeNull();
    expect(normalizedDashboardQuery({ period: '7d' })).toBeNull();
  });

  it('drops only the filters that cannot fit the next choice in the header', () => {
    const query = {
      site: 'a.com',
      period: '30d',
      device: 'mobile',
      page: 'post',
      release: 'v1',
      environment: 'qa',
      start: '50',
      q: 'x',
    };
    for (const site of ['b.com', 'all']) {
      expect(siteQuery(query, site)).toEqual({ site, period: '30d', device: 'mobile', q: 'x' });
    }

    expect(siteQuery(query, 'a.com')).toEqual(query);
  });

  it('clears every report filter while preserving the site, period, and chart metric', () => {
    expect(
      clearBreakdownFilters({
        site: 'site-1',
        period: '30d',
        metric: 'views',
        page: 'posts/intro',
        channel: 'social',
        referrer: 'Hacker News',
        device: 'mobile',
        browser: 'Safari',
        os: 'iOS',
        country: 'ID',
        city: 'ID:Bandung',
        excludePage: 'posts/old',
        excludeChannel: 'search',
        excludeReferrer: 'search:Google',
        excludeDevice: 'tablet',
        excludeBrowser: 'Chrome',
        excludeOs: 'macOS',
        excludeCountry: 'US',
        excludeCity: 'US:Boston',
      }),
    ).toEqual({ site: 'site-1', period: '30d', metric: 'views' });
  });

  it('patches a query while removing cleared filter keys', () => {
    expect(
      patchQuery(
        { site: 'site-1', period: '7d', page: 'posts/intro', channel: 'social', metric: 'views' },
        { page: null, channel: null, metric: 'bounce_rate' },
      ),
    ).toEqual({ site: 'site-1', period: '7d', metric: 'bounce_rate' });
  });

  it('keeps only the latest request current', () => {
    const requests = createRequestSequence();
    const first = requests.begin();
    const second = requests.begin();

    expect(requests.isCurrent(first)).toBe(false);
    expect(requests.isCurrent(second)).toBe(true);

    const invalidated = requests.invalidate();
    expect(requests.isCurrent(second)).toBe(false);
    expect(requests.isCurrent(invalidated)).toBe(true);
  });
});

describe('breakdown requests', () => {
  const custom = { site: 'example.com', period: 'custom', from: '2024-02-29', to: '2024-03-02', page: 'about' };
  const filters = {
    page: 'posts/intro',
    channel: 'social',
    referrer: 'Hacker News',
    device: 'mobile',
    browser: 'Safari',
    os: 'iOS',
    country: 'ID',
    city: 'ID:Bandung',
    excludePage: 'posts/old',
    excludeChannel: 'search',
    excludeReferrer: 'search:Google',
    excludeDevice: 'tablet',
    excludeBrowser: 'Chrome',
    excludeOs: 'macOS',
    excludeCountry: 'US',
    excludeCity: 'US:New York',
  };

  it.each([
    ['every filter, and not the chart metric', { site: 'site-1', period: '30d', ...filters }, { metric: 'views' }],
    ['both dates of a custom range', custom, {}],
    ['no dates of another period', { site: 'site-1', period: '7d' }, { from: '2024-02-29', to: '2024-03-02' }],
  ])('sends %s, and keys the request by what it sends', (_, sent, unsent) => {
    const url = new URL(buildBreakdownUrl({ ...sent, ...unsent }, 420), 'https://stats.example.com');
    expect(url.pathname).toBe('/dashboard/api/breakdown');
    expect(Object.fromEntries(url.searchParams)).toEqual({ ...sent, tz: '420' });

    const key = breakdownRequestKey({ ...sent, ...unsent });
    expect(key).toBe(breakdownRequestKey(sent));

    for (const name of Object.keys(sent)) {
      expect(breakdownRequestKey({ ...sent, [name]: name === 'period' ? '90d' : 'other' })).not.toBe(key);
    }
  });
});

describe('site activity', () => {
  const now = Date.parse('2026-12-23T12:00:00Z');
  const seen = (last_view: string | null, views_24h = 0) => siteViews({ id: 'a', last_view, views_24h }, now);

  it('flags a site only after 48 hours without views', () => {
    expect(seen('2026-12-21 12:00:00')).toMatchObject({ label: '2d ago', silent: false });
    expect(seen('2026-12-21 11:59:59')).toMatchObject({ label: '2d ago', silent: true });
    expect(seen('2026-12-23 11:00:00', 4)).toMatchObject({ label: '1h ago', views24h: 4, silent: false });
  });

  it('tells a site without views from one whose views are not known yet', () => {
    expect(seen(null)).toEqual({ lastView: null, views24h: 0, label: 'No views yet', silent: false });
    expect(siteViews(undefined, now)).toEqual({ lastView: null, views24h: null, label: '—', silent: false });
  });

  it('words the time since the last view', () => {
    const minute = 60_000;
    expect([-5, 0.9, 1, 59, 60, 1439, 1440].map((minutes) => elapsedLabel(minutes * minute))).toEqual([
      'just now',
      'just now',
      '1m ago',
      '59m ago',
      '1h ago',
      '23h ago',
      '1d ago',
    ]);
  });
});
