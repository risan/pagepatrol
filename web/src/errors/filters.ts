import type { LocationQuery } from 'vue-router';
import { queryString } from '../dashboard-data';
import { ALL_SITES } from '../shared/all-sites';
import type { Entry } from '../workspace';
import type { IssueSort, Level, Status } from './types';

export const ISSUES_PER_PAGE = 25;

interface IssueFilters {
  status: Status | 'all';
  level: Level | null;
  bots: 'all' | 'hide' | 'only';
  environment: string | null;
  release: string | null;
  regressed: boolean;
  search: string;
  sort: IssueSort;
  start: number;
}

/** A filter that is not in the address, with the choice that it has then. */
export const NO_FILTERS = {
  status: null,
  level: null,
  bots: null,
  environment: null,
  release: null,
  regressed: null,
  q: null,
  start: null,
};

function oneOf<T extends string>(value: string | null, choices: readonly T[]): T | null {
  return choices.find((choice) => choice === value) ?? null;
}

export function issueFilters(query: LocationQuery): IssueFilters {
  const start = Number(queryString(query, 'start'));

  return {
    status: oneOf(queryString(query, 'status'), ['open', 'resolved', 'ignored', 'all']) ?? 'open',
    level: oneOf(queryString(query, 'level'), ['error', 'warning', 'info']),
    bots: oneOf(queryString(query, 'bots'), ['hide', 'only']) ?? 'all',
    environment: queryString(query, 'environment'),
    release: queryString(query, 'release'),
    regressed: query.regressed === '1',
    search: queryString(query, 'q') ?? '',
    sort: oneOf(queryString(query, 'sort'), ['count', 'visits']) ?? 'last_seen',
    start: Number.isSafeInteger(start) && start > 0 ? start : 0,
  };
}

export function isFiltered(filters: IssueFilters): boolean {
  const { status, level, bots, environment, release, regressed, search } = filters;

  return status !== 'open' || bots !== 'all' || regressed || [level, environment, release, search].some(Boolean);
}

export const REPORT_DAYS = [7, 30, 90];

/** Without `days`, the period of the traffic report counts, when it is one of these. */
export function reportDays(query: LocationQuery): number {
  return REPORT_DAYS.find((days) => (query.days ? query.days === String(days) : query.period === `${days}d`)) ?? 7;
}

type Scope = Entry | typeof ALL_SITES;

/** Null for a website that has no error project. */
function projectOf(scope: Scope): string | null {
  return scope === ALL_SITES ? ALL_SITES : (scope.project?.id.toString() ?? null);
}

export function issuesUrl(query: LocationQuery, scope: Scope): string | null {
  const project = projectOf(scope);

  if (!project) {
    return null;
  }

  const { status, level, bots, environment, release, regressed, search, sort, start } = issueFilters(query);
  const params = new URLSearchParams({
    project_id: project,
    status: status === 'all' ? '' : status,
    level: level ?? '',
    bots,
    environment: environment ?? '',
    release: release ?? '',
    regressions: regressed ? '1' : '',
    q: search,
    sort,
    limit: String(ISSUES_PER_PAGE),
    offset: String(start),
  });

  return `/dashboard/api/errors/issues?${params}`;
}

export function analyticsUrl(query: LocationQuery, scope: Scope): string | null {
  const project = projectOf(scope);

  if (!project) {
    return null;
  }

  const params = new URLSearchParams({ days: String(reportDays(query)) });

  if (project !== ALL_SITES) {
    params.set('project_id', project);
  }

  return `/dashboard/api/errors/analytics?${params}`;
}
