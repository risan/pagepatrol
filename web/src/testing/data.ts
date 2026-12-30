import type { Breakdown, Totals } from '../shared/types';

export const site = (id: string, domain: string) => ({
  id,
  domain,
  name: '',
  created_at: '2026-12-01 10:00:00',
  popular: 0,
  public_stats: 0,
  uptime: 0,
  uptime_address: '',
});

export const project = (id: number, name: string, siteId: string | null = null) => ({
  id,
  name,
  site_id: siteId,
  address: '',
  public_key: 'public-key',
  created_at: 0,
  daily_item_cap: 1000,
  daily_new_issue_cap: 100,
  max_issues: 1000,
  today_items: 3,
  today_dropped: 0,
  alert_environments: [],
  has_upload_token: false,
});

export const issue = (id: number) => ({
  id,
  project_id: 1,
  level: 'error',
  type: 'TypeError',
  message: `Problem ${id}`,
  status: 'open',
  environments: [],
});

export const issueList = (...ids: number[]) => ({
  issues: ids.map((id) => ({ ...issue(id), traffic: 2 })),
  total: ids.length,
  counts: { open: ids.length, resolved: 0, ignored: 0 },
  environments: [],
  releases: [],
});

/** A report with one page view, of the site with this ID. */
export function breakdown(siteId: string, views = 1, overrides: Partial<Breakdown> = {}): Breakdown {
  const totals: Totals = {
    visitors: views,
    views,
    likes: 0,
    bounce_rate: 0,
    avg_engaged_seconds: null,
    avg_scroll_depth: null,
    views_per_visitor: 1,
    external_views: views,
  };
  const point = {
    visitors: views,
    views,
    likes: 0,
    bounce_rate: 0,
    avg_engaged_seconds: null,
    views_per_visitor: 1,
    top_source: null,
    top_page: null,
  };

  return {
    site: siteId,
    period: '7d',
    page: null,
    range: { from: '2026-12-24T00:00:00Z', to: '2026-12-26T00:00:00Z' },
    back: 0,
    previous_range: null,
    generated_at: new Date().toISOString(),
    ongoing: false,
    tz_offset: 0,
    summary: { ...totals, pages: 1 },
    previous: totals,
    series: {
      granularity: 'day',
      points: [
        { ...point, bucket: '2026-12-24' },
        { ...point, bucket: '2026-12-25' },
      ],
      previous: [],
    },
    visitor_views: views,
    reader_totals: {
      reading_views: 0,
      completed_reads: 0,
      transitions: 0,
      exits: 0,
      clicks: 0,
      button_clicks: 0,
    },
    pages: [],
    journeys: [],
    exits: [],
    outbound: [],
    buttons: [],
    missing: [],
    missing_hits: 0,
    projects: null,
    entry_pages: [],
    channels: [],
    referrers: [],
    hours: [{ day: 0, hour: 9, views }],
    engagement: { bins: [], total: 0 },
    scroll: { bins: [], total: 0 },
    campaigns: [],
    countries: [],
    cities: [],
    browsers: [],
    operating_systems: [],
    devices: [],
    insights: [],
    ...overrides,
  };
}
