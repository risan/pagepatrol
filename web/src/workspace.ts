import { computed, ref, shallowRef } from 'vue';
import type { LocationQuery } from 'vue-router';
import { api, ApiError } from './api';
import { createRequestSequence, queryString } from './dashboard-data';
import type { ListedProject, Project } from './errors/types';
import { ALL_SITES } from './shared/all-sites';
import type { Site } from './shared/types';

/** A website with its error project, or an app that only reports errors. */
export interface Entry {
  /** What `?site=` holds: the ID of the website, or `app:` with the ID of the project. */
  id: string;
  name: string;
  site: Site | null;
  project: ListedProject | null;
}

export const sites = shallowRef<Site[]>([]);
export const projects = shallowRef<ListedProject[]>([]);
export const latestClient = ref('');
/** Empty when the server has no public address. AI assistants cannot connect then. */
export const publicUrl = ref('');

/** The address that other programs reach the server on. The browser can use another one, for example on this machine. */
export function publicOrigin(): string {
  return publicUrl.value || window.location.origin;
}

/** The websites first, then the apps. The project of a removed website is an app of its own. */
export function mergeEntries(siteList: Site[], projectList: ListedProject[]): Entry[] {
  const websites = siteList.map((site) => ({
    id: site.id,
    name: site.name || site.domain,
    site,
    project: projectList.find((project) => project.site_id === site.id) ?? null,
  }));
  const linked = new Set(websites.map(({ project }) => project));
  const apps = projectList
    .filter((project) => !linked.has(project))
    .map((project) => ({ id: `app:${project.id}`, name: project.name, site: null, project }));

  return [
    ...websites.sort((left, right) => left.site.domain.localeCompare(right.site.domain)),
    ...apps.sort((left, right) => left.name.localeCompare(right.name)),
  ];
}

export const entries = computed(() => mergeEntries(sites.value, projects.value));

export function entryOfQuery(query: LocationQuery): Entry | null {
  const value = queryString(query, 'site');

  return entries.value.find((entry) => entry.id === value || entry.site?.domain === value) ?? null;
}

export function entryOfProject(projectId: number): Entry | null {
  return entries.value.find(({ project }) => project?.id === projectId) ?? null;
}

/** The choice for the error pages. Without one that exists, it is everything. */
export function errorScope(query: LocationQuery): Entry | typeof ALL_SITES {
  return entryOfQuery(query) ?? (entries.value.length === 1 ? entries.value[0] : ALL_SITES);
}

/** With one website, a report over all of them is the report of that one. The address keeps the choice for the errors. */
export function trafficQuery(query: LocationQuery): LocationQuery {
  return query.site === ALL_SITES && sites.value.length === 1 ? { ...query, site: sites.value[0].id } : query;
}

/** Shows a change that the server confirmed, without reading the lists again. */
export function patchProject(id: number, fields: Partial<ListedProject>): void {
  projects.value = projects.value.map((project) => (project.id === id ? { ...project, ...fields } : project));
}

export async function trackErrors(siteId: string): Promise<void> {
  try {
    await api('/dashboard/api/errors/projects', { method: 'POST', json: { site_id: siteId } });
  } catch (cause) {
    // The website got its project since the lists were read. Then it only has to be shown.
    if (!(cause instanceof ApiError && cause.status === 409)) {
      throw cause;
    }
  }

  await reloadWorkspace();
}

export function addProject(project: Project): void {
  const unused = { today_items: 0, today_dropped: 0, has_releases: false, client: null, client_outdated: false };
  projects.value = [...projects.value, { ...project, ...unused }];
}

const requests = createRequestSequence();
let latest: Promise<void> = Promise.resolve();

/**
 * Reads the lists again after each change, because the answers of two changes can arrive in any order.
 * Resolves only when the newest lists are shown.
 */
export function reloadWorkspace(): Promise<void> {
  latest = readLists(requests.begin());

  return latest;
}

async function readLists(request: number): Promise<void> {
  const [siteList, projectList] = await Promise.all([
    api<{ sites: Site[] }>('/dashboard/api/sites'),
    api<{ projects: ListedProject[]; latest_client: string }>('/dashboard/api/errors/projects'),
  ]);

  if (!requests.isCurrent(request)) {
    return latest;
  }

  sites.value = siteList.sites;
  projects.value = projectList.projects;
  latestClient.value = projectList.latest_client;
}

const loads = createRequestSequence();

export async function loadWorkspace(): Promise<void> {
  const load = loads.begin();
  const [me] = await Promise.all([api<{ public_url: string }>('/dashboard/api/me'), reloadWorkspace()]);

  if (loads.isCurrent(load)) {
    publicUrl.value = me.public_url;
  }
}

/** For the end of a login. An answer that is still on its way cannot bring anything back. */
export function clearWorkspace(): void {
  requests.invalidate();
  loads.invalidate();
  latest = Promise.resolve();
  sites.value = [];
  projects.value = [];
  latestClient.value = '';
  publicUrl.value = '';
}
