import { describe, expect, it } from 'vitest';
import type { Entry } from '../workspace';
import { analyticsUrl, isFiltered, issueFilters, issuesUrl } from './filters';

const tracked = { id: 'a.com', project: { id: 3 } } as Entry;
const untracked = { id: 'b.com', project: null } as Entry;

function params(url: string | null): Record<string, string> {
  return Object.fromEntries(new URL(url!, 'https://stats.example.com').searchParams);
}

describe('the filters in the address', () => {
  it('start with the open issues, newest first', () => {
    expect(isFiltered(issueFilters({ site: 'a.com', sort: 'count', start: '25' }))).toBe(false);
    expect(params(issuesUrl({}, 'all'))).toEqual({
      project_id: 'all',
      status: 'open',
      level: '',
      bots: 'all',
      environment: '',
      release: '',
      regressions: '',
      q: '',
      sort: 'last_seen',
      limit: '25',
      offset: '0',
    });
  });

  it('go to the API with the names that it knows', () => {
    const query = { status: 'all', level: 'info', bots: 'hide', release: 'v1', regressed: '1', q: 'x', start: '100' };
    expect(isFiltered(issueFilters(query))).toBe(true);
    expect(params(issuesUrl(query, tracked))).toMatchObject({
      project_id: '3',
      status: '',
      level: 'info',
      bots: 'hide',
      release: 'v1',
      regressions: '1',
      q: 'x',
      offset: '100',
    });
  });

  it('fall back to the default when somebody changed the address by hand', () => {
    const query = { status: 'x', level: 'fatal', bots: '1', sort: 'id', start: '-5', days: '9' };
    expect(issueFilters(query)).toMatchObject({
      status: 'open',
      level: null,
      bots: 'all',
      sort: 'last_seen',
      start: 0,
    });
    expect(params(analyticsUrl(query, tracked))).toEqual({ days: '7', project_id: '3' });
  });
});

it('asks for nothing when the website has no error project', () => {
  expect(issuesUrl({}, untracked)).toBeNull();
  expect(analyticsUrl({}, untracked)).toBeNull();

  for (const days of ['7', '30', '90']) {
    expect(params(analyticsUrl({ days }, 'all'))).toEqual({ days });
  }
});
