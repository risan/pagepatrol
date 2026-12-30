<script setup lang="ts">
import { computed, defineAsyncComponent, ref, shallowRef, watch } from 'vue';
import { RouterLink, useRoute, useRouter } from 'vue-router';
import {
  ActivityIcon,
  BotIcon,
  BugIcon,
  BugOffIcon,
  CircleDotIcon,
  FlameIcon,
  FunnelXIcon,
  RefreshCwIcon,
  RotateCcwIcon,
  SparklesIcon,
  XIcon,
} from '@lucide/vue';
import { api, errorText } from '../api';
import AnalyticsGrid from '../components/AnalyticsGrid.vue';
import CardHelp from '../components/CardHelp.vue';
import type { GridColumn, GridRemote } from '../components/data-grid';
import SelectMenu from '../components/SelectMenu.vue';
import TabList from '../components/TabList.vue';
import { elapsedLabel, patchQuery } from '../dashboard-data';
import { capitalize, countOf, formatNumber, formatShare, formatTime } from '../format';
import { useResource } from '../resource';
import { ALL_SITES } from '../shared/all-sites';
import { DAY_MS } from '../shared/report-dates';
import { entries, errorScope, projects, trackErrors } from '../workspace';
import DailyChart from './DailyChart.vue';
import {
  analyticsUrl,
  isFiltered,
  issueFilters,
  issuesUrl,
  ISSUES_PER_PAGE,
  NO_FILTERS,
  REPORT_DAYS,
  reportDays,
} from './filters';
import IgnoreMenu from './IgnoreMenu.vue';
import LevelTag from './LevelTag.vue';
import { issueTitle, statusText, type StatusChange } from './triage';
import type { ErrorAnalytics, IssueList, ListedIssue } from './types';

const SetupDialog = defineAsyncComponent(() => import('../sites/SetupDialog.vue'));

const route = useRoute();
const router = useRouter();
const scope = computed(() => errorScope(route.query));
const scopeName = computed(() => (scope.value === ALL_SITES ? 'all sites' : scope.value.name));
const untracked = computed(() => (scope.value !== ALL_SITES && !scope.value.project ? scope.value : null));
const days = computed(() => reportDays(route.query));
const filters = computed(() => issueFilters(route.query));
const filtered = computed(() => isFiltered(filters.value));

const {
  data: analytics,
  error: analyticsError,
  loading: analyticsLoading,
  refresh: refreshAnalytics,
} = useResource<ErrorAnalytics>(() => analyticsUrl(route.query, scope.value));
const {
  data: list,
  error: listError,
  loading: listLoading,
  refresh: refreshList,
  kept: listKept,
} = useResource<IssueList>(() => issuesUrl(route.query, scope.value));

const issues = computed(() => list.value?.issues ?? []);
/** Keeps the numbers and the menus in place while the next list of the same project loads. Never for its issues. */
const lastList = shallowRef<IssueList | null>(null);

watch(
  () => (scope.value === ALL_SITES ? ALL_SITES : scope.value.id),
  () => {
    lastList.value = null;
  },
);

const tracking = ref(false);
const trackError = ref('');
/** The website that just got error tracking, to show how to set it up. */
const settingUp = ref<string>();
const setupEntry = computed(() => entries.value.find(({ id }) => id === settingUp.value));

async function track(siteId: string): Promise<void> {
  tracking.value = true;
  trackError.value = '';

  try {
    await trackErrors(siteId);
    settingUp.value = siteId;
  } catch (error) {
    trackError.value = errorText(error);
  } finally {
    tracking.value = false;
  }
}

function refresh(): void {
  void refreshAnalytics();
  void refreshList();
}

const cards = [
  { key: 'events', label: 'Events', icon: ActivityIcon, help: 'How often an error or a message was reported.' },
  { key: 'active_issues', label: 'Active issues', icon: FlameIcon, help: 'Issues with an event in this period.' },
  {
    key: 'open_issues',
    label: 'Still open',
    icon: CircleDotIcon,
    help: 'Active issues that nobody resolved or ignored.',
  },
  {
    key: 'new_issues',
    label: 'New issues',
    icon: SparklesIcon,
    help: 'Issues that were seen for the first time in this period.',
  },
] as const;

const side = ref<'top' | 'levels'>('top');
const sideTabs = [
  { key: 'top' as const, label: 'Top issues' },
  { key: 'levels' as const, label: 'Levels' },
];

function patchFilters(patch: Record<string, string | null>): void {
  void router.push({ query: patchQuery(route.query, { start: null, ...patch }) });
}

const status = computed({
  get: () => filters.value.status,
  set: (value) => patchFilters({ status: value === 'open' ? null : value }),
});
const statusTabs = computed(() => {
  const counts = lastList.value?.counts;
  const label = (name: string, count: number | undefined) =>
    count === undefined ? name : `${name} ${formatNumber(count)}`;

  return [
    { key: 'open' as const, label: label('Open', counts?.open) },
    { key: 'resolved' as const, label: label('Resolved', counts?.resolved) },
    { key: 'ignored' as const, label: label('Ignored', counts?.ignored) },
    { key: 'all' as const, label: label('All', counts && counts.open + counts.resolved + counts.ignored) },
  ];
});

const ANY = 'any';
const levelOptions = [
  { value: ANY, label: 'All levels' },
  { value: 'error', label: 'Error' },
  { value: 'warning', label: 'Warning' },
  { value: 'info', label: 'Info' },
];
const botOptions = [
  { value: 'all', label: 'All traffic' },
  { value: 'hide', label: 'Hide bots' },
  { value: 'only', label: 'Bots only' },
];

/** Names come from the apps, so a prefix keeps a release that is called "any" apart from the first choice. */
function nameOptions(all: string, names: string[] = [], selected: string | null) {
  const values = new Set(selected ? [...names, selected] : names);

  return [{ value: ANY, label: all }, ...[...values].map((name) => ({ value: `is:${name}`, label: name }))];
}

const nameFilters = computed(() =>
  [
    { key: 'environment' as const, all: 'All environments', names: lastList.value?.environments },
    { key: 'release' as const, all: 'All releases', names: lastList.value?.releases },
  ].map(({ key, all, names }) => ({ key, options: nameOptions(all, names, filters.value[key]) })),
);

const remote = computed<GridRemote>(() => ({
  total: lastList.value?.total ?? 0,
  pageIndex: Math.floor(filters.value.start / ISSUES_PER_PAGE),
  search: filters.value.search,
  sort: { id: filters.value.sort, desc: true },
}));

function changeGrid({ pageIndex = 0, search, sort }: Partial<GridRemote>): void {
  const query = patchQuery(route.query, {
    start: pageIndex ? String(pageIndex * ISSUES_PER_PAGE) : null,
    ...(search !== undefined && { q: search }),
    ...(sort && { sort: sort.id === 'last_seen' ? null : sort.id }),
  });

  // One entry in the history for each letter would make the back button useless.
  void (search === undefined ? router.push({ query }) : router.replace({ query }));
}

const columns = computed<GridColumn<ListedIssue>[]>(() => [
  { id: 'issue', label: 'Issue', value: (issue) => issue.message, sortable: false, width: 'minmax(0, 1fr)' },
  { id: 'count', label: 'Events', value: (issue) => issue.count, align: 'end', width: '5.5rem' },
  { id: 'visits', label: 'Page visits', value: (issue) => issue.visits, align: 'end', width: '6.5rem' },
  { id: 'last_seen', label: 'Last seen', value: (issue) => issue.last_seen, align: 'end', width: '6.5rem' },
]);

const selected = ref(new Set<number>());
const busy = ref(false);
const changeError = ref('');
const locked = computed(() => busy.value || listLoading.value || !!listError.value);
const selectedIssues = computed(() => issues.value.filter(({ id }) => selected.value.has(id)));
const allSelected = computed(() => selected.value.size === issues.value.length);
/** Waiting for the next release needs a project that sends its releases. */
const canWait = computed(() =>
  selectedIssues.value.every(({ project_id: id }) => projects.value.find((project) => project.id === id)?.has_releases),
);

function select(id: number, on: boolean): void {
  if (on) {
    selected.value.add(id);
  } else {
    selected.value.delete(id);
  }
}

function selectAll(on: boolean): void {
  selected.value = new Set(on ? issues.value.map(({ id }) => id) : []);
}

watch(
  () => issuesUrl(route.query, scope.value),
  () => {
    selectAll(false);
    changeError.value = '';
  },
);

watch(
  list,
  (result) => {
    // Only what is on the page can be changed.
    const shown = new Set(result?.issues.map(({ id }) => id));
    selected.value = new Set([...selected.value].filter((id) => shown.has(id)));

    if (!result) {
      return;
    }

    lastList.value = result;

    // The last page can lose all its issues, for example after they are resolved.
    if (!listKept.value && filters.value.start && filters.value.start >= result.total) {
      const last = Math.max(0, Math.ceil(result.total / ISSUES_PER_PAGE) - 1);
      void router.replace({ query: patchQuery(route.query, { start: last ? String(last * ISSUES_PER_PAGE) : null }) });
    }
  },
  { immediate: true },
);

async function changeSelected(change: StatusChange): Promise<void> {
  busy.value = true;
  changeError.value = '';

  try {
    await api('/dashboard/api/errors/issues', { method: 'PATCH', json: { ids: [...selected.value], ...change } });
    void refreshAnalytics();
    await refreshList();
    selectAll(false);
  } catch (error) {
    changeError.value = errorText(error);
  } finally {
    busy.value = false;
  }
}

function isChecked(event: Event): boolean {
  return (event.target as HTMLInputElement).checked;
}

function ago(time: number): string {
  return elapsedLabel(Date.now() - time);
}

function issueLink(id: number) {
  return { name: 'issue', params: { id }, query: route.query };
}
</script>

<template>
  <Teleport to="#topbar-period">
    <nav v-if="!untracked && entries.length" class="period-tabs is-short" aria-label="Report period">
      <RouterLink
        v-for="count in REPORT_DAYS"
        :key="count"
        class="period-tab"
        :to="{ query: patchQuery(route.query, { period: `${count}d`, days: null, from: null, to: null, back: null }) }"
        :aria-current="days === count ? 'page' : undefined"
        :title="`The last ${count} days`"
        >{{ count }}d</RouterLink
      >
    </nav>
  </Teleport>

  <div v-if="!entries.length" class="message-panel">
    <BugIcon class="section-title-icon icon-22" aria-hidden="true" />
    <h1 class="message-title">Add a site or an app to catch its errors</h1>
    <p class="message-copy">Each one gets its own key for the error client.</p>
    <div>
      <RouterLink class="btn btn-primary" :to="{ name: 'sites', query: { ...route.query, add: '1' } }">
        Manage sites
      </RouterLink>
    </div>
  </div>

  <div v-else-if="untracked" class="message-panel">
    <BugIcon class="section-title-icon icon-22" aria-hidden="true" />
    <h1 class="message-title">Errors are not tracked on {{ untracked.name }}</h1>
    <p class="message-copy">Add error tracking to this website to see its errors here.</p>
    <p v-if="trackError" class="message-copy" role="alert">{{ trackError }}</p>
    <div>
      <button class="btn btn-primary" type="button" :disabled="tracking" @click="track(untracked.id)">
        Track errors
      </button>
    </div>
  </div>

  <template v-else>
    <div class="report-meta">
      <h1 class="report-heading">Errors in {{ scopeName }}, last {{ days }} days</h1>
      <div class="report-meta-status">
        <button
          class="btn refresh-button"
          type="button"
          aria-label="Refresh"
          :disabled="listLoading || analyticsLoading"
          @click="refresh"
        >
          <RefreshCwIcon
            class="icon-14"
            :class="{ 'loading-spinner': listLoading || analyticsLoading }"
            aria-hidden="true"
          />
          <span class="age-label">Refresh</span>
        </button>
      </div>
    </div>

    <div class="dashboard-stack">
      <div v-if="analyticsError" class="error-panel" role="alert">
        <p>{{ analyticsError }}</p>
        <div><button class="btn" type="button" @click="refreshAnalytics">Try again</button></div>
      </div>
      <div v-if="!analytics && analyticsLoading" class="loading-state" role="status">
        <RefreshCwIcon class="loading-spinner icon-19" aria-hidden="true" />
        <span>Loading the numbers…</span>
      </div>
      <div v-else-if="analytics" class="dashboard-stack" :data-loading="analyticsLoading">
        <div class="stats-grid">
          <section v-for="card in cards" :key="card.key" class="stat-card total-card">
            <h2 class="stat-label-group">
              <component :is="card.icon" class="metric-icon" aria-hidden="true" />{{ card.label }}
              <CardHelp :title="card.label" :text="card.help" />
            </h2>
            <p class="stat-summary">
              <span class="stat-value tabular-nums">{{ formatNumber(analytics.totals[card.key]) }}</span>
            </p>
          </section>
        </div>

        <div class="summary-grid">
          <DailyChart
            title="Events per day"
            help="Every report of an error or a message, by day in UTC. Deleted issues are not included."
            :daily="analytics.daily"
            :today="analytics.today"
            :days="days"
          />
          <section class="panel side-panel" aria-label="Where the events come from">
            <TabList id="errors-side" v-model="side" panel="errors-side-panel" label="Events by" :tabs="sideTabs" />
            <div id="errors-side-panel" role="tabpanel" :aria-labelledby="`errors-side-${side}`">
              <ol v-if="side === 'top' && analytics.top_issues.length" class="top-issues">
                <li v-for="issue in analytics.top_issues.slice(0, 5)" :key="issue.id">
                  <RouterLink :to="issueLink(issue.id)">
                    <strong>{{ issue.type || issue.message }}</strong>
                    <span class="muted">{{ issue.type ? issue.message : issue.project_name }}</span>
                  </RouterLink>
                  <span class="tabular-nums">{{ formatNumber(issue.events) }}</span>
                </li>
              </ol>
              <p v-else-if="side === 'top'" class="side-empty">No events in this period.</p>
              <dl v-else class="levels">
                <div v-for="(count, level) in analytics.levels" :key="level">
                  <dt>{{ capitalize(level) }}</dt>
                  <dd class="tabular-nums">
                    {{ formatNumber(count) }}
                    <span class="muted">{{ formatShare(count, analytics.totals.events) }}</span>
                  </dd>
                  <span
                    class="level-bar"
                    :data-level="level"
                    :style="{ '--share': `${(count / (analytics.totals.events || 1)) * 100}%` }"
                    aria-hidden="true"
                  />
                </div>
              </dl>
            </div>
          </section>
        </div>
      </div>

      <section class="panel issues-panel" aria-labelledby="issues-title" :aria-busy="listLoading || busy">
        <header class="issues-header">
          <h2 id="issues-title" class="section-title"><BugIcon aria-hidden="true" />Issues</h2>
          <TabList id="issues-status" v-model="status" panel="issues-list" label="Issue status" :tabs="statusTabs" />
        </header>

        <div id="issues-list" role="tabpanel" :aria-labelledby="`issues-status-${status}`" :class="{ busy }">
          <div v-if="listError" class="error-panel" role="alert">
            <p>{{ listError }}</p>
            <div class="flex flex-wrap gap-2">
              <button class="btn" type="button" @click="refreshList">Try again</button>
              <button v-if="filtered" class="btn" type="button" @click="patchFilters(NO_FILTERS)">Clear filters</button>
            </div>
          </div>
          <AnalyticsGrid
            v-else
            :rows="issues"
            :columns="columns"
            :remote="remote"
            :page-size="ISSUES_PER_PAGE"
            :class="{ 'is-loading': list && listLoading }"
            label="Issues"
            empty-text=""
            @change="changeGrid"
          >
            <template #leading>
              <div class="issue-filters">
                <SelectMenu
                  label="Level"
                  :model-value="filters.level ?? ANY"
                  :options="levelOptions"
                  @update:model-value="patchFilters({ level: $event === ANY ? null : $event })"
                />
                <SelectMenu
                  label="Traffic"
                  :model-value="filters.bots"
                  :options="botOptions"
                  @update:model-value="patchFilters({ bots: $event === 'all' ? null : $event })"
                />
                <template v-for="{ key, options } in nameFilters" :key="key">
                  <SelectMenu
                    v-if="options.length > 1"
                    :label="capitalize(key)"
                    :model-value="filters[key] ? `is:${filters[key]}` : ANY"
                    :options="options"
                    @update:model-value="patchFilters({ [key]: $event === ANY ? null : $event.slice(3) })"
                  />
                </template>
                <button
                  class="btn toggle"
                  type="button"
                  title="Only issues that came back after they were resolved"
                  :aria-pressed="filters.regressed"
                  @click="patchFilters({ regressed: filters.regressed ? null : '1' })"
                >
                  <RotateCcwIcon :size="13" aria-hidden="true" />Came back
                </button>
                <button v-if="filtered" class="filter-reset" type="button" @click="patchFilters(NO_FILTERS)">
                  <FunnelXIcon :size="14" aria-hidden="true" />Clear filters
                </button>
              </div>
            </template>
            <template #head-issue>
              <input
                type="checkbox"
                class="check"
                aria-label="Select all issues on this page"
                :checked="allSelected && selected.size > 0"
                :indeterminate="selected.size > 0 && !allSelected"
                :disabled="!issues.length || locked"
                @change="selectAll(isChecked($event))"
              />
            </template>
            <template #cell-issue="{ row }">
              <label class="check-label">
                <input
                  type="checkbox"
                  class="check"
                  :aria-label="`Select issue ${row.id}`"
                  :checked="selected.has(row.id)"
                  :disabled="locked"
                  @change="select(row.id, isChecked($event))"
                />
              </label>
              <div class="issue">
                <RouterLink class="issue-link" :to="issueLink(row.id)">
                  <span class="issue-type"><strong>{{ issueTitle(row) }}</strong> <LevelTag :level="row.level" /></span>
                  <span class="issue-message">{{ row.message }}</span>
                </RouterLink>
                <p class="issue-meta">
                  <span v-if="scope === ALL_SITES">{{ row.project_name }}</span>
                  <span v-if="row.status !== 'open'">{{ statusText(row) }}</span>
                  <span v-if="row.status === 'open' && row.regressed_at" class="hot">Came back</span>
                  <span
                    v-if="row.status === 'open' && row.grown_at && row.grown_at > Date.now() - DAY_MS"
                    class="hot"
                    :title="`Many more events than usual since ${formatTime(row.grown_at)}`"
                    >Growing</span
                  >
                  <span v-if="row.traffic !== 2" class="bot" title="Judged by the name that the browser sends">
                    <BotIcon :size="13" aria-hidden="true" />{{ row.traffic === 1 ? 'Likely bot' : 'Bots too' }}
                  </span>
                  <span v-if="list && list.environments.length > 1 && row.environments.length">{{
                    row.environments.join(', ')
                  }}</span>
                  <span :title="formatTime(row.first_seen)">First seen {{ ago(row.first_seen) }}</span>
                  <code v-if="row.last_release">{{ row.last_release }}</code>
                </p>
              </div>
            </template>
            <template #cell-visits="{ row }">
              <span
                v-if="row.visits"
                :title="
                  row.visits_since && row.visits_since > row.first_seen
                    ? `Counted since ${formatTime(row.visits_since)}`
                    : undefined
                "
                >{{ formatNumber(row.visits) }}</span
              >
              <template v-else>—</template>
            </template>
            <template #cell-last_seen="{ row }">
              <span :title="formatTime(row.last_seen)">{{ ago(row.last_seen) }}</span>
            </template>
            <template #empty>
              <div v-if="!list" class="loading-state" role="status">
                <RefreshCwIcon class="loading-spinner icon-19" aria-hidden="true" />
                <span>Loading issues…</span>
              </div>
              <div v-else class="issues-empty">
                <BugOffIcon :size="22" aria-hidden="true" />
                {{ filtered ? 'No issues match these filters.' : 'No open issues.' }}
              </div>
            </template>
          </AnalyticsGrid>
        </div>

        <div v-if="selected.size" class="bulk" role="group" aria-label="Change the selected issues">
          <span class="bulk-count" role="status">{{ countOf(selected.size, 'issue') }} selected</span>
          <button v-if="!allSelected" class="btn" type="button" :disabled="locked" @click="selectAll(true)">
            Select all {{ issues.length }}
          </button>
          <template v-if="filters.status !== 'resolved'">
            <button
              class="btn btn-primary"
              type="button"
              :disabled="locked"
              @click="changeSelected({ status: 'resolved' })"
            >
              Resolve
            </button>
            <button
              v-if="canWait"
              class="btn"
              type="button"
              title="For a fix that is not live yet: events from the releases known now do not reopen the issues"
              :disabled="locked"
              @click="changeSelected({ status: 'resolved', next_release: true })"
            >
              Resolve in next release
            </button>
          </template>
          <IgnoreMenu v-if="filters.status !== 'ignored'" :disabled="locked" @change="changeSelected" />
          <button
            v-if="filters.status !== 'open'"
            class="btn"
            type="button"
            :disabled="locked"
            @click="changeSelected({ status: 'open' })"
          >
            Reopen
          </button>
          <button class="tool-button" type="button" aria-label="Clear the selection" @click="selectAll(false)">
            <XIcon :size="16" aria-hidden="true" />
          </button>
          <p v-if="changeError" class="bulk-error" role="alert">{{ changeError }}</p>
        </div>
      </section>
    </div>
  </template>

  <SetupDialog v-if="setupEntry" :entry="setupEntry" first-tab="errors" @close="settingUp = undefined" />
</template>

<style scoped>
.report-heading {
  margin: 0;
  color: var(--ink);
  font-size: 13px;
  font-weight: 600;
  overflow-wrap: anywhere;
}
.report-meta-status {
  margin-left: auto;
}
.total-card {
  padding-bottom: 7px;
}
.stat-label-group {
  margin: 0;
  flex-wrap: nowrap;
}
.summary-grid {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 12px;
}
.side-panel {
  container-type: inline-size;
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  align-content: start;
  gap: 10px;
}
.side-empty {
  padding: 40px 0;
  color: var(--muted);
  text-align: center;
}
.top-issues li {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  padding: 5px 0;
  border-bottom: 1px solid var(--line);
  font-size: 12px;
}
.top-issues li:last-child {
  border-bottom: 0;
}
.top-issues a {
  display: grid;
  min-width: 0;
  text-decoration: none;
}
.top-issues a > * {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.top-issues a:hover strong {
  color: var(--accent);
}
.levels {
  display: grid;
  gap: 14px;
  padding-top: 4px;
}
.levels > div {
  display: grid;
  grid-template-columns: 1fr auto;
  gap: 5px;
}
.level-bar {
  grid-column: 1 / -1;
  height: 6px;
  border-radius: 3px;
  background: linear-gradient(to right, var(--level) var(--share), var(--track) var(--share));
  --level: #d46a6a;
}
.level-bar[data-level='warning'] {
  --level: #d9a441;
}
.level-bar[data-level='info'] {
  --level: #7f93ad;
}
.issues-panel {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 10px;
}
.issues-header {
  container-type: inline-size;
  display: flex;
  align-items: center;
  justify-content: space-between;
  flex-wrap: wrap;
  gap: 8px;
}
.is-loading {
  opacity: 0.55;
}
.busy,
.is-loading :deep(.analytics-grid-body) {
  pointer-events: none;
}
.issue-filters {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 6px;
}
.toggle {
  min-height: 1.9rem;
  padding: 4px 9px;
  border-color: var(--line);
  gap: 5px;
}
.toggle[aria-pressed='true'] {
  border-color: var(--accent);
  background: var(--accent-wash);
  color: var(--accent-dark);
}
.check {
  display: block;
  flex: none;
  width: 15px;
  height: 15px;
  margin: 0;
  accent-color: var(--accent);
}
.check-label {
  flex: none;
  align-self: flex-start;
  margin: -6px -4px -6px -10px;
  padding: 9px 6px 9px 10px;
  cursor: pointer;
}
.issue {
  min-width: 0;
  flex: 1;
}
.issue-link {
  display: block;
  text-decoration: none;
}
.issue-type {
  display: flex;
  align-items: center;
  gap: 8px;
}
.issue-type strong {
  overflow: hidden;
  font-weight: 650;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.issue-link:hover strong {
  color: var(--accent);
}
.issue-message {
  display: -webkit-box;
  overflow: hidden;
  -webkit-box-orient: vertical;
  -webkit-line-clamp: 2;
  color: var(--muted);
  font-family: var(--mono);
  font-size: 12px;
}
.issue-meta {
  display: flex;
  flex-wrap: wrap;
  gap: 2px 12px;
  margin-top: 3px;
  color: var(--subtle);
  font-size: 11.5px;
}
.issue-meta .hot {
  color: var(--red);
  font-weight: 600;
}
.issue-meta code {
  overflow: hidden;
  max-width: 12rem;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.bot {
  display: inline-flex;
  align-items: center;
  gap: 3px;
}
.issues-empty {
  display: grid;
  justify-items: center;
  gap: 8px;
  padding: 26px 0;
}
.bulk {
  position: sticky;
  z-index: 15;
  bottom: 12px;
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 7px;
  padding: 9px 10px;
  border: 1px solid var(--line-strong);
  border-radius: 8px;
  background: var(--panel);
  box-shadow: 0 6px 20px rgb(16 24 40 / 16%);
}
.bulk-count {
  margin-right: auto;
  font-size: 12px;
  font-weight: 600;
}
.bulk-error {
  flex-basis: 100%;
  color: var(--red);
  font-size: 12px;
}
@media (min-width: 960px) {
  .summary-grid {
    grid-template-columns: minmax(0, 2fr) minmax(0, 1fr);
  }
}
@media (max-width: 680px) {
  .bulk-count {
    order: -2;
    flex: 1 1 calc(100% - 60px);
  }
  .bulk .tool-button {
    order: -1;
  }
}
</style>
