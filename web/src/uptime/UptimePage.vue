<script setup lang="ts">
import { computed, defineAsyncComponent, onScopeDispose, ref, watch } from 'vue';
import { RouterLink, useRoute } from 'vue-router';
import {
  ActivityIcon,
  CircleCheckIcon,
  CirclePauseIcon,
  ClockAlertIcon,
  ExternalLinkIcon,
  HistoryIcon,
  PlusIcon,
  RefreshCwIcon,
  SettingsIcon,
  TriangleAlertIcon,
} from '@lucide/vue';
import { api, errorText } from '../api';
import AnalyticsGrid from '../components/AnalyticsGrid.vue';
import type { GridColumn } from '../components/data-grid';
import Tip from '../components/Tip.vue';
import { elapsedLabel } from '../dashboard-data';
import { countOf, formatTime } from '../format';
import { dialogIsOpen, useResource } from '../resource';
import { entries, reloadWorkspace } from '../workspace';
import DayStrip from './DayStrip.vue';
import type { CheckedSite, Outage, Uptime } from './types';
import { formatLength, formatMs, formatUptime, PERIODS, type Period } from './uptime';

const SettingsDialog = defineAsyncComponent(() => import('../sites/SettingsDialog.vue'));

const route = useRoute();
const { data, error, loading, kept, refresh } = useResource<Uptime>(() => '/dashboard/api/uptime');
const opened = ref<string>();
const openedEntry = computed(() => entries.value.find(({ id }) => id === opened.value));
const period = ref<Period>('90d');
/** The table keeps the values of a row, so a row holds the one of the chosen period. */
const checked = computed(() =>
  (data.value?.sites ?? [])
    .filter(({ status }) => status !== 'off')
    .map((site) => ({ ...site, long: period.value === '90d' ? site.uptime_90d : site.uptime_12mo })),
);
const others = computed(() => data.value?.sites.filter(({ status }) => status === 'off') ?? []);
const adding = ref('');
const addError = ref('');
const down = computed(() => data.value?.sites.filter(({ status }) => status === 'down').length ?? 0);

const STATES = {
  down: { label: 'Down', icon: TriangleAlertIcon, order: 3 },
  waiting: { label: 'No answer yet', icon: ClockAlertIcon, order: 2 },
  up: { label: 'Up', icon: CircleCheckIcon, order: 1 },
  off: { label: 'Not checked', icon: CirclePauseIcon, order: 0 },
};

const columns = computed<GridColumn<CheckedSite & { long: number | null }>[]>(() => [
  {
    id: 'name',
    label: 'Website',
    value: (site) => site.name,
    searchValue: (site) => `${site.name} ${site.domain}`,
    width: 'minmax(8rem, 1.2fr)',
  },
  {
    id: 'status',
    label: 'Status',
    value: (site) => STATES[site.status].order,
    searchValue: (site) => STATES[site.status].label,
    width: 'minmax(8rem, 1fr)',
  },
  {
    id: 'days',
    label: `Last ${PERIODS[period.value].name}`,
    value: () => '',
    sortable: false,
    width: 'minmax(5.6rem, 2fr)',
  },
  {
    id: 'week',
    label: 'Up, 7 days',
    value: (site) => site.uptime_7d,
    format: formatUptime,
    align: 'end',
    width: '5.5rem',
  },
  {
    id: 'long',
    label: `Up, ${PERIODS[period.value].name}`,
    value: (site) => site.long,
    format: formatUptime,
    align: 'end',
    width: '6.8rem',
  },
  { id: 'ms', label: 'Answer time', value: (site) => site.ms_7d, align: 'end', width: '6.5rem' },
  { id: 'actions', label: 'Actions', value: () => '', sortable: false, align: 'end', width: '4rem' },
]);

const outageColumns: GridColumn<Outage>[] = [
  { id: 'domain', label: 'Website', value: (outage) => outage.domain, width: 'minmax(8rem, 1.2fr)' },
  {
    id: 'started',
    label: 'Went down',
    value: (outage) => outage.started_at,
    format: (time) => formatTime(time as number),
    searchValue: () => '',
    width: 'minmax(9rem, 1.2fr)',
  },
  {
    id: 'length',
    label: 'Down for',
    value: (outage) => (outage.ended_at ?? Date.now()) - outage.started_at,
    searchValue: () => '',
    width: 'minmax(6rem, 0.8fr)',
  },
  { id: 'reason', label: 'Reason', value: (outage) => outage.reason, width: 'minmax(9rem, 1.8fr)' },
];

function ago(time: number): string {
  return elapsedLabel(Date.now() - time);
}

async function add(id: string): Promise<void> {
  adding.value = id;
  addError.value = '';

  try {
    await api('/dashboard/api/sites', { method: 'PATCH', json: { id, uptime: true } });
    await Promise.all([refresh(), reloadWorkspace()]);
  } catch (cause) {
    addError.value = errorText(cause);
  } finally {
    adding.value = '';
  }
}

async function openSettings(id: string): Promise<void> {
  opened.value = id;

  // Added in another tab, or by an assistant.
  if (!openedEntry.value) {
    await Promise.all([reloadWorkspace(), refresh()]).catch(() => {});

    if (!openedEntry.value) {
      opened.value = undefined;
      error.value ||= 'The settings could not be opened. Try again.';
    }
  }
}

function closeSettings(): void {
  opened.value = undefined;
  void refresh();
}

// A website that is removed takes its dialog away, before the dialog can say that it is done.
watch(openedEntry, (entry, before) => {
  if (before && !entry && opened.value) {
    closeSettings();
  }
});

// There is a new check every minute.
const timer = setInterval(() => {
  if (document.visibilityState === 'visible' && !loading.value && !dialogIsOpen()) {
    void refresh();
  }
}, 60_000);

onScopeDispose(() => clearInterval(timer));
</script>

<template>
  <div v-if="error && !data" class="error-panel" role="alert">
    <p>{{ error }}</p>
    <div><button class="btn" type="button" @click="refresh">Try again</button></div>
  </div>
  <div v-else-if="!data" class="loading-state" role="status">
    <RefreshCwIcon class="loading-spinner icon-19" aria-hidden="true" />
    <span>Loading uptime…</span>
  </div>
  <div v-else class="uptime">
    <section class="panel part" aria-labelledby="uptime-title">
      <header>
        <h1 id="uptime-title" class="section-title"><ActivityIcon aria-hidden="true" />Uptime</h1>
        <div v-if="checked.length" class="tools">
          <div class="tabs" role="group" aria-label="Period">
            <button
              v-for="(choice, key) in PERIODS"
              :key="key"
              type="button"
              class="tab"
              :aria-pressed="period === key"
              @click="period = key"
            >
              {{ choice.name }}
            </button>
          </div>
          <button class="btn refresh-button" type="button" :disabled="loading" @click="refresh">
            <RefreshCwIcon class="icon-14" :class="{ 'loading-spinner': loading }" aria-hidden="true" />Refresh
          </button>
        </div>
      </header>
      <p v-if="error" class="problem" role="alert">{{ error }}</p>
      <template v-if="checked.length">
        <p class="muted">
          PagePatrol checks these websites once a minute. After three failed checks in a row a website is down, and you
          get an email.
          <strong v-if="down" class="problem">{{ countOf(down, 'website is', 'websites are') }} down now.</strong>
        </p>
        <AnalyticsGrid
          :rows="checked"
          :columns="columns"
          :initial-sort="[{ id: 'status', desc: true }]"
          label="Websites"
          keep-page
          empty-text="No websites."
        >
          <template #cell-name="{ row }">
            <span class="name">
              {{ row.name }}
              <a :href="row.address" target="_blank" rel="noopener noreferrer"
                >{{ row.domain }}<ExternalLinkIcon class="size-[12px] shrink-0" aria-hidden="true"
              /></a>
            </span>
          </template>
          <template #cell-status="{ row }">
            <div>
              <span class="state" :class="row.status">
                <component :is="STATES[row.status].icon" :size="15" aria-hidden="true" />{{ STATES[row.status].label }}
              </span>
              <small v-if="row.down_since" :title="formatTime(row.down_since)"
                >for {{ formatLength(Date.now() - row.down_since) }}. {{ row.reason }}</small
              >
              <small v-else-if="row.status === 'waiting'">{{ row.reason ?? 'The first check is on its way' }}</small>
              <small v-else-if="row.status === 'up'" :title="formatTime(row.checked_at!)"
                >checked {{ ago(row.checked_at!) }}</small
              >
            </div>
          </template>
          <template #cell-days="{ row }">
            <DayStrip :days="period === '90d' ? row.days : row.weeks" :today="data.today" :period="period" />
          </template>
          <template #cell-ms="{ row }">
            <span :title="`The last answer took ${formatMs(row.ms)}. The number is the average of 7 days.`">{{
              formatMs(row.ms_7d)
            }}</span>
          </template>
          <template #cell-actions="{ row }">
            <Tip text="Settings">
              <button
                class="site-icon-button"
                type="button"
                :aria-label="`Settings for ${row.name}`"
                @click="openSettings(row.id)"
              >
                <SettingsIcon class="size-[17px]" aria-hidden="true" />
              </button>
            </Tip>
          </template>
        </AnalyticsGrid>
      </template>
      <p v-if="!data.sites.length" class="muted">
        No websites yet. Add one under
        <RouterLink class="link" :to="{ name: 'sites', query: { ...route.query, add: '1' } }">Sites</RouterLink>, and
        PagePatrol can check that it is up.
      </p>
      <div v-if="others.length" class="others">
        <p v-if="checked.length" class="muted">Check another website:</p>
        <p v-else class="muted">
          No website is checked now. Choose one, and PagePatrol opens it once a minute, and sends you an email when it
          is down.
        </p>
        <ul>
          <li v-for="site in others" :key="site.id">
            <button
              class="btn"
              type="button"
              :disabled="kept || adding !== ''"
              :title="site.domain"
              @click="add(site.id)"
            >
              <PlusIcon class="icon-14" aria-hidden="true" />{{ site.name }}
            </button>
          </li>
        </ul>
        <p v-if="addError" class="problem" role="alert">{{ addError }}</p>
      </div>
    </section>

    <section v-if="checked.length || data.outages.length" class="panel part" aria-labelledby="outages-title">
      <h2 id="outages-title" class="section-title"><HistoryIcon aria-hidden="true" />Downtime</h2>
      <AnalyticsGrid
        v-if="data.outages.length"
        :rows="data.outages"
        :columns="outageColumns"
        :initial-sort="[{ id: 'started', desc: true }]"
        label="Downtime"
        keep-page
        empty-text="No downtime."
      >
        <template #cell-length="{ row }">
          <strong v-if="row.ended_at === null" class="problem"
            >{{ formatLength(Date.now() - row.started_at) }}, still down</strong
          >
          <template v-else>{{ formatLength(row.ended_at - row.started_at) }}</template>
        </template>
      </AnalyticsGrid>
      <p v-else class="muted">No downtime in the last 12 months.</p>
    </section>

    <SettingsDialog v-if="openedEntry" :entry="openedEntry" @close="closeSettings" />
  </div>
</template>

<style scoped>
.uptime,
.part {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 0.8rem;
}
.part {
  font-size: 12px;
}
header {
  display: flex;
  align-items: center;
  justify-content: space-between;
}
.tools,
.others ul {
  display: flex;
  flex-wrap: wrap;
  gap: 0.5rem;
}
.others {
  display: grid;
  gap: 0.5rem;
}
.name {
  display: grid;
  font-weight: 600;
}
.name a {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  color: var(--accent);
  font-size: 12px;
  font-weight: 500;
}
.name a:hover,
.link {
  text-decoration: underline;
}
.link {
  color: var(--accent);
}
.state {
  display: flex;
  align-items: center;
  gap: 5px;
  color: var(--muted);
  font-weight: 600;
}
.state.up {
  color: var(--green);
}
.state.waiting {
  color: #865006;
}
.state.down,
.problem {
  color: var(--red);
}
small {
  display: block;
  color: var(--muted);
  font-size: 11.5px;
}
</style>
