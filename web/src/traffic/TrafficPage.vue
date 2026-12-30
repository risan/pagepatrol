<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, shallowRef, watch } from 'vue';
import { RouterLink, useRoute, useRouter } from 'vue-router';
import {
  ChevronLeftIcon,
  ChevronRightIcon,
  RefreshCwIcon,
  PanelsTopLeftIcon,
  CalendarDaysIcon,
  XIcon,
  FunnelXIcon,
  BugIcon,
} from '@lucide/vue';
import { api, errorText } from '../api';
import { dialogIsOpen, refreshWhenStale } from '../resource';
import {
  BREAKDOWN_FILTER_KEYS,
  breakdownRequestKey,
  buildBreakdownUrl,
  buildLiveUrl,
  clearBreakdownFilters,
  createRequestSequence,
  elapsedLabel,
  normalizedPeriod,
  stepPeriod,
  patchQuery,
  queryString,
  siteQuery,
} from '../dashboard-data';
import { capitalize, countOf, countryName, formatNumber, PERIOD_WORDS } from '../format';
import { ALL_SITES } from '../shared/all-sites';
import { CHANNEL_LABELS } from '../shared/channels';
import type { Breakdown, Period } from '../shared/types';
import { entryOfQuery, reloadWorkspace, sites, trafficQuery } from '../workspace';
import Acquisition from './Acquisition.vue';
import CopyReport from './CopyReport.vue';
import CustomDates from './CustomDates.vue';
import Engagement from './Engagement.vue';
import LazyAudience from './LazyAudience.vue';
import MissingPages from './MissingPages.vue';
import Overview from './Overview.vue';
import PageFinder from './PageFinder.vue';
import Projects from './Projects.vue';
import ReaderBehavior from './ReaderBehavior.vue';
import type { Filters } from './saved-filters';
import SavedFilters from './SavedFilters.vue';
import Stats from './Stats.vue';

const route = useRoute();
const router = useRouter();
const periods: { key: Period; label: string }[] = [
  { key: '24h', label: '24h' },
  { key: '7d', label: '7d' },
  { key: '30d', label: '30d' },
  { key: '90d', label: '90d' },
  { key: '12mo', label: '12mo' },
  { key: 'all', label: 'All' },
];
type ReportFilterKey = (typeof BREAKDOWN_FILTER_KEYS)[number];

const filterLabels: Record<ReportFilterKey, string> = {
  page: 'Page',
  utm_source: 'UTM source',
  utm_medium: 'UTM medium',
  utm_campaign: 'UTM campaign',
  channel: 'Channel',
  referrer: 'Source',
  device: 'Device',
  browser: 'Browser',
  os: 'OS',
  country: 'Country',
  city: 'City',
  excludePage: 'Excluded page',
  excludeChannel: 'Excluded channel',
  excludeReferrer: 'Excluded source',
  excludeDevice: 'Excluded device',
  excludeBrowser: 'Excluded browser',
  excludeOs: 'Excluded OS',
  excludeCountry: 'Excluded country',
  excludeCity: 'Excluded city',
};
const requestSequence = createRequestSequence();
let reading = new AbortController();

const data = shallowRef<Breakdown | null>(null);
const loading = ref(false);
const loadError = ref<string | null>(null);
const dataLoadedAt = ref<number | null>(null);
let shownReport = '';
const currentTime = ref(Date.now());
let clockTimer: number | null = null;
const liveCount = ref<{ url: string; live: number | null } | null>(null);
const liveSequence = createRequestSequence();
let liveTimer: number | null = null;

const reportQuery = computed(() => trafficQuery(route.query));
// Only the count for the filters in the address, never the one of the report shown before.
const live = computed(() => (liveCount.value?.url === buildLiveUrl(reportQuery.value) ? liveCount.value.live : null));
const currentPeriod = computed(() => normalizedPeriod(route.query));
/** An app has no traffic, but the choice in the header can be one after a visit to the error pages. */
const appOnly = computed(() => {
  const entry = entryOfQuery(route.query);

  return entry && !entry.site ? entry : null;
});
const activeSite = computed(() => {
  if (queryString(reportQuery.value, 'site') === ALL_SITES && sites.value.length > 1) {
    return { id: ALL_SITES, title: 'All sites' };
  }

  const site = entryOfQuery(reportQuery.value)?.site;
  return site ? { id: site.id, title: site.domain } : null;
});
const reportFilters = computed(() => {
  const filters: { key: ReportFilterKey; label: string }[] = [];

  for (const key of BREAKDOWN_FILTER_KEYS) {
    const value = queryString(route.query, key);

    if (value) {
      filters.push({ key, label: `${filterLabels[key]}: ${displayFilterValue(key, value)}` });
    }
  }

  return filters;
});
/** To the setup code of the site. A report over all sites has no single one. */
const setupLink = computed(() => {
  const id = activeSite.value?.id;

  return { name: 'sites', query: id === ALL_SITES ? route.query : { ...route.query, setup: id } };
});
const noReportData = computed(() =>
  Boolean(
    data.value &&
    data.value.page === null &&
    reportFilters.value.length === 0 &&
    data.value.summary.views === 0 &&
    data.value.previous.views === 0,
  ),
);
const prevStep = computed(() => data.value && stepPeriod(data.value, route.query, -1, new Date(currentTime.value)));
const nextStep = computed(() => data.value && stepPeriod(data.value, route.query, 1, new Date(currentTime.value)));
const reportRange = computed(() => {
  if (!data.value) {
    return '';
  }

  // The API uses a fixed offset even across daylight-saving transitions.
  const shift = data.value.tz_offset * 60_000;
  const from = new Date(Date.parse(data.value.range.from) + shift);
  const end = Date.parse(data.value.range.to) + shift;
  const to = new Date(end - (data.value.ongoing ? 0 : 1));
  const monthDay = new Intl.DateTimeFormat('en-US', { month: 'short', day: 'numeric', timeZone: 'UTC' });
  const year = to.getUTCFullYear();

  if (from.getUTCFullYear() === year && from.getUTCMonth() === to.getUTCMonth()) {
    const tail = from.getUTCDate() === to.getUTCDate() ? '' : '–' + to.getUTCDate();
    return `${monthDay.format(from)}${tail}, ${year}`;
  }

  if (from.getUTCFullYear() === year) {
    return `${monthDay.format(from)} – ${monthDay.format(to)}, ${year}`;
  }

  return `${monthDay.format(from)}, ${from.getUTCFullYear()} – ${monthDay.format(to)}, ${year}`;
});
const updatedAt = computed(() => {
  if (!data.value || dataLoadedAt.value === null) {
    return '';
  }

  return elapsedLabel(currentTime.value - dataLoadedAt.value);
});

function localTimezoneOffset(): number {
  return -new Date().getTimezoneOffset();
}

function channelName(channel: string): string {
  return (CHANNEL_LABELS as Record<string, string>)[channel] ?? channel;
}

function displayFilterValue(key: ReportFilterKey, value: string): string {
  if (key === 'page' || key === 'excludePage') {
    const slug = value.replace(/^slug:/, '');
    // Over all sites, it starts with the name of the site.
    return slug.startsWith('/') || activeSite.value?.id === ALL_SITES ? slug : '/' + slug;
  }

  if (key === 'channel' || key === 'excludeChannel') {
    return channelName(value);
  }

  if (key === 'country' || key === 'excludeCountry') {
    return countryName(value);
  }

  if (key === 'city' || key === 'excludeCity') {
    const separator = value.indexOf(':');
    if (separator >= 0) {
      const city = value.slice(separator + 1);
      if (city) {
        return `${city}, ${countryName(value.slice(0, separator))}`;
      }
    }
  }

  if (key === 'excludeReferrer') {
    const separator = value.indexOf(':');
    if (separator >= 0) {
      return `${value.slice(separator + 1)} (${channelName(value.slice(0, separator))})`;
    }
  }

  return value;
}

function siteQueryIsCanonical(): boolean {
  if (sites.value.length === 0 || appOnly.value) {
    return false;
  }

  const selected = activeSite.value?.id ?? (sites.value.length > 1 ? ALL_SITES : sites.value[0].id);
  const named = queryString(reportQuery.value, 'site');

  if (named === selected) {
    return true;
  }

  // Under its domain, or as the only one, it is still the same site, and the filters stay. A page of an address without
  // a site belongs to one that is not known, so it cannot stay in a report over all of them.
  const same = entryOfQuery(reportQuery.value)?.id === selected || (!named && selected !== ALL_SITES);
  const query = same ? patchQuery(route.query, { site: selected }) : siteQuery(route.query, selected);
  void router.replace({ query });
  return false;
}

/** A quiet load changes nothing on the page until a new report is there. */
async function loadBreakdown(quiet = false): Promise<void> {
  if (!siteQueryIsCanonical()) {
    requestSequence.invalidate();
    reading.abort();
    loading.value = false;
    data.value = null;
    loadError.value = null;
    return;
  }

  if (data.value && data.value.site !== activeSite.value?.id) {
    data.value = null;
    dataLoadedAt.value = null;
  }

  // The tab reads this count itself when it is shown again, which is also when a quiet load happens.
  if (!quiet) {
    void loadLive();
  }

  const request = requestSequence.begin();
  // The server makes one report at a time, so it must stop with one that nobody waits for.
  reading.abort();
  reading = new AbortController();
  const requested = breakdownRequestKey(reportQuery.value);

  if (!quiet) {
    loading.value = true;
    loadError.value = null;
  }

  try {
    const breakdown = await api<Breakdown>(buildBreakdownUrl(reportQuery.value, localTimezoneOffset()), {
      signal: reading.signal,
    });

    if (!requestSequence.isCurrent(request) || (quiet && dialogIsOpen())) {
      return;
    }

    data.value = breakdown;
    loadError.value = null;
    shownReport = requested;
    const generated = Date.parse(breakdown.generated_at);
    dataLoadedAt.value = Number.isFinite(generated) ? generated : Date.now();
    loading.value = false;
  } catch (error) {
    if (!requestSequence.isCurrent(request) || quiet) {
      return;
    }

    // The numbers of other filters would be wrong here, but a failed refresh can keep the ones it has.
    if (shownReport !== requested) {
      data.value = null;
      dataLoadedAt.value = null;
    }

    loading.value = false;
    loadError.value = errorText(error);
  }
}

async function loadLive(): Promise<void> {
  if (!activeSite.value) {
    return;
  }

  const request = liveSequence.begin();
  const url = buildLiveUrl(reportQuery.value);
  let count: number | null = null;
  try {
    count = (await api<{ live: number }>(url)).live;
  } catch {
    // The report shows its own error; here an unknown count is only hidden.
  }

  if (liveSequence.isCurrent(request)) {
    liveCount.value = { url, live: count };
  }
}

function refreshLiveWhenVisible() {
  if (document.visibilityState === 'visible') {
    void loadLive();
  }
}

/** The report shown while another one loads is not the one of the address. The focus can stay in it, but not act. */
function holdWhileLoading(event: Event): void {
  // A dialog that is open already can still be closed.
  const inDialog = (event.target as Element).closest('dialog');

  if (loading.value && !inDialog && (!(event instanceof KeyboardEvent) || ['Enter', ' '].includes(event.key))) {
    event.preventDefault();
    event.stopPropagation();
  }
}

function updateFilter(patch: Record<string, string | null>) {
  // Page selections carry stored slugs. A leading or trailing slash would otherwise be parsed as a pasted path.
  // Over all sites, every name looks like a path.
  if (patch.page && (activeSite.value?.id === ALL_SITES || patch.page.startsWith('/') || patch.page.endsWith('/'))) {
    patch = { ...patch, page: 'slug:' + patch.page };
  }

  const query = patchQuery(route.query, patch);
  const metricOnly = Object.keys(patch).length === 1 && Object.hasOwn(patch, 'metric');
  const navigation = { query };

  if (metricOnly) {
    void router.replace(navigation);
    return;
  }

  void router.push(navigation);
}

function clearFilter(filter: { key: ReportFilterKey }) {
  const patch: Record<string, string | null> = { [filter.key]: null };
  if (filter.key === 'channel') {
    patch.referrer = null;
  }

  updateFilter(patch);
}

function describeFilters(filters: Filters): string {
  return BREAKDOWN_FILTER_KEYS.flatMap((key) => {
    const value = filters[key];
    return value ? [`${filterLabels[key]}: ${displayFilterValue(key, value)}`] : [];
  }).join(' · ');
}

function applyFilters(filters: Filters) {
  void router.push({ query: { ...clearBreakdownFilters(route.query), ...filters } });
}

function clearAllFilters() {
  void router.push({ query: clearBreakdownFilters(route.query) });
}

async function selectSite(siteId: string) {
  // The report can list a site that was added in another tab, after this page read the sites.
  if (!sites.value.some((site) => site.id === siteId)) {
    await reloadWorkspace().catch(() => {});
    if (!sites.value.some((site) => site.id === siteId)) {
      void loadBreakdown();
      return;
    }
  }

  void router.push({ query: siteQuery(route.query, siteId) });
}

watch(
  () => breakdownRequestKey(reportQuery.value),
  () => loadBreakdown(),
  { flush: 'post', immediate: true },
);
refreshWhenStale(
  () => (loading.value ? null : dataLoadedAt.value),
  () => void loadBreakdown(true),
);

onMounted(() => {
  clockTimer = window.setInterval(() => {
    currentTime.value = Date.now();
  }, 15_000);
  liveTimer = window.setInterval(refreshLiveWhenVisible, 60_000);
  document.addEventListener('visibilitychange', refreshLiveWhenVisible);
});

onBeforeUnmount(() => {
  requestSequence.invalidate();
  reading.abort();

  if (clockTimer !== null) {
    window.clearInterval(clockTimer);
  }

  if (liveTimer !== null) {
    window.clearInterval(liveTimer);
  }

  document.removeEventListener('visibilitychange', refreshLiveWhenVisible);
});
</script>

<template>
  <Teleport to="#topbar-period">
    <nav v-if="activeSite" class="period-tabs" aria-label="Report period">
      <RouterLink
        v-for="period in periods"
        :key="period.key"
        class="period-tab"
        :to="{
          query: patchQuery(route.query, { period: period.key, days: null, from: null, to: null, back: null }),
        }"
        :aria-current="currentPeriod === period.key ? 'page' : undefined"
        :title="capitalize(PERIOD_WORDS[period.key].now)"
      >
        {{ period.label }}
      </RouterLink>
      <CustomDates :data="data" :selected="currentPeriod === 'custom'" @apply="updateFilter" />
    </nav>
  </Teleport>
  <Teleport to="#topbar-live">
    <span
      v-if="live !== null"
      class="online-status topbar-live-status"
      :data-zero="live === 0"
      :aria-label="`${countOf(live, 'visitor')} online in the last five minutes`"
      title="Visitors in the last five minutes"
      aria-live="polite"
    >
      <span class="online-dot" aria-hidden="true" />
      <span class="tabular-nums">{{ formatNumber(live) }}</span>
      <span>live</span>
    </span>
  </Teleport>

  <div v-if="loadError" class="error-panel mb-3" role="alert">
    <p>{{ loadError }}</p>
    <div class="flex flex-wrap gap-2">
      <button class="btn" type="button" @click="loadBreakdown()">Try again</button>
      <button v-if="reportFilters.length" class="btn" type="button" @click="clearAllFilters">Clear filters</button>
      <button
        v-if="currentPeriod === 'custom' || route.query.back"
        class="btn"
        type="button"
        @click="updateFilter({ period: '7d', from: null, to: null, back: null })"
      >
        Last 7 days
      </button>
    </div>
  </div>

  <template v-if="!data && loading">
    <div class="loading-state" role="status" aria-live="polite">
      <RefreshCwIcon class="loading-spinner icon-19" aria-hidden="true" />
      <span>Loading the numbers…</span>
    </div>
  </template>

  <div v-else-if="appOnly" class="message-panel">
    <BugIcon class="section-title-icon icon-22" aria-hidden="true" />
    <h1 class="message-title">{{ appOnly.name }} has no website</h1>
    <p class="message-copy">Page views come from a website. This app only reports errors.</p>
    <div><RouterLink class="btn" :to="{ name: 'errors', query: route.query }">See its errors</RouterLink></div>
  </div>

  <div v-else-if="sites.length === 0" class="message-panel">
    <PanelsTopLeftIcon class="section-title-icon icon-22" aria-hidden="true" />
    <h1 class="message-title">Add your first site to start tracking</h1>
    <p class="message-copy">Register a domain, then add the analytics script to your site.</p>
    <div>
      <RouterLink class="btn btn-primary" :to="{ name: 'sites', query: { ...route.query, add: '1' } }">
        Manage sites
      </RouterLink>
    </div>
  </div>

  <template v-else-if="data">
    <h1 class="sr-only">{{ activeSite?.title }} statistics</h1>
    <div class="report-meta" aria-label="Report details">
      <div class="date-tools">
        <div class="date-steps" :class="{ single: data.period === 'all' }">
          <button
            type="button"
            v-if="data.period !== 'all'"
            aria-label="Previous period"
            title="Previous period"
            class="tool-button"
            :disabled="loading || !prevStep"
            @click="prevStep && updateFilter(prevStep)"
          >
            <ChevronLeftIcon :size="16" />
          </button>
          <CustomDates :data="data" :label="reportRange" :selected="currentPeriod === 'custom'" @apply="updateFilter" />
          <button
            type="button"
            v-if="data.period !== 'all'"
            aria-label="Next period"
            title="Next period"
            class="tool-button"
            :disabled="loading || !nextStep"
            @click="nextStep && updateFilter(nextStep)"
          >
            <ChevronRightIcon :size="16" />
          </button>
        </div>
        <CopyReport />
      </div>
      <div class="report-actions">
        <PageFinder :key="'pages:' + data.site" :data="data" @filter="updateFilter" />
        <SavedFilters :key="data.site" :site="data.site" :describe="describeFilters" @apply="applyFilters" />
      </div>
      <div class="report-meta-status">
        <span
          v-if="live !== null"
          class="online-status report-live-status"
          :data-zero="live === 0"
          :aria-label="`${countOf(live, 'visitor')} online in the last five minutes`"
          title="Visitors in the last five minutes"
          aria-live="polite"
        >
          <span class="online-dot" aria-hidden="true" />
          <span class="tabular-nums">{{ formatNumber(live) }}</span>
          <span>live</span>
        </span>
        <button
          class="btn refresh-button"
          :aria-label="updatedAt ? `Refresh. Updated ${updatedAt}` : 'Refresh'"
          type="button"
          title="Load the newest numbers"
          @click="loadBreakdown()"
        >
          <RefreshCwIcon class="icon-14" aria-hidden="true" />
          <span><span v-if="updatedAt" class="age-label">Updated </span>{{ updatedAt || 'Refresh' }}</span>
        </button>
      </div>
    </div>

    <div v-if="reportFilters.length > 0" class="filter-chips" aria-label="Active filters">
      <span v-for="filter in reportFilters" :key="filter.key" class="filter-chip">
        <span class="filter-chip-label">{{ filter.label }}</span>
        <button
          class="filter-chip-clear"
          type="button"
          :aria-label="`Clear ${filterLabels[filter.key].toLowerCase()} filter`"
          :title="`Clear ${filterLabels[filter.key].toLowerCase()} filter`"
          @click="clearFilter(filter)"
        >
          <XIcon class="icon-13" aria-hidden="true" />
        </button>
      </span>
      <button class="filter-reset" type="button" @click="clearAllFilters">
        <FunnelXIcon :size="14" aria-hidden="true" />Clear all
      </button>
    </div>

    <div v-if="loading" class="loading-inline" role="status" aria-live="polite">
      <RefreshCwIcon class="loading-spinner icon-14" aria-hidden="true" />
      <span>Updating report…</span>
    </div>

    <template v-if="noReportData">
      <div class="message-panel" role="status">
        <CalendarDaysIcon class="section-title-icon icon-21" aria-hidden="true" />
        <h2 class="message-title">No page views in this period</h2>
        <p class="message-copy">Choose another period or check that the analytics script is installed on your site.</p>
        <div><RouterLink class="btn" :to="setupLink">Review site setup</RouterLink></div>
      </div>
      <div
        v-if="data"
        class="dashboard-stack mt-3"
        :data-loading="loading"
        :aria-busy="loading"
        @click.capture="holdWhileLoading"
        @keydown.capture="holdWhileLoading"
      >
        <Projects v-if="data.projects" :data="data" :rows="data.projects" @select="selectSite" />
        <MissingPages :data="data" />
      </div>
    </template>

    <div
      v-else
      :key="data.site"
      class="dashboard-stack"
      :data-loading="loading"
      :aria-busy="loading"
      @click.capture="holdWhileLoading"
      @keydown.capture="holdWhileLoading"
    >
      <Stats :data="data" @filter="updateFilter" />
      <Overview :data="data" :loading="loading" @filter="updateFilter" />
      <Projects v-if="data.projects" :data="data" :rows="data.projects" @select="selectSite" />
      <Acquisition :data="data" @filter="updateFilter" />
      <Engagement :data="data" @filter="updateFilter" />
      <ReaderBehavior :data="data" @filter="updateFilter" />
      <LazyAudience :data="data" @filter="updateFilter" />
    </div>
  </template>
</template>
