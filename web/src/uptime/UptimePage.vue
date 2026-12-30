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
  RefreshCwIcon,
  SettingsIcon,
  TriangleAlertIcon,
} from '@lucide/vue';
import AnalyticsGrid from '../components/AnalyticsGrid.vue';
import type { GridColumn } from '../components/data-grid';
import Tip from '../components/Tip.vue';
import { elapsedLabel } from '../dashboard-data';
import { countOf, formatTime } from '../format';
import { dialogIsOpen, useResource } from '../resource';
import { entries, reloadWorkspace } from '../workspace';
import DayStrip from './DayStrip.vue';
import type { CheckedSite, Outage, Uptime } from './types';
import { formatLength, formatMs, formatUptime } from './uptime';

const SettingsDialog = defineAsyncComponent(() => import('../sites/SettingsDialog.vue'));

const route = useRoute();
const { data, error, loading, refresh } = useResource<Uptime>(() => '/dashboard/api/uptime');
const opened = ref<string>();
const openedEntry = computed(() => entries.value.find(({ id }) => id === opened.value));
const down = computed(() => data.value?.sites.filter(({ status }) => status === 'down').length ?? 0);

const STATES = {
  down: { label: 'Down', icon: TriangleAlertIcon, order: 3 },
  waiting: { label: 'No answer yet', icon: ClockAlertIcon, order: 2 },
  up: { label: 'Up', icon: CircleCheckIcon, order: 1 },
  off: { label: 'Not checked', icon: CirclePauseIcon, order: 0 },
};

const columns: GridColumn<CheckedSite>[] = [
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
  { id: 'days', label: 'Last 90 days', value: () => '', sortable: false, width: 'minmax(5rem, 2fr)' },
  {
    id: 'week',
    label: 'Up, 7 days',
    value: (site) => site.uptime_7d,
    format: formatUptime,
    align: 'end',
    width: '5.5rem',
  },
  {
    id: 'quarter',
    label: 'Up, 90 days',
    value: (site) => site.uptime_90d,
    format: formatUptime,
    align: 'end',
    width: '6rem',
  },
  { id: 'ms', label: 'Answer time', value: (site) => site.ms_7d, align: 'end', width: '6.5rem' },
  { id: 'actions', label: 'Actions', value: () => '', sortable: false, align: 'end', width: '4rem' },
];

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

async function openSettings(id: string): Promise<void> {
  opened.value = id;

  // Added in another tab, or by an assistant.
  if (!openedEntry.value) {
    await reloadWorkspace().catch(() => {});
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
        <button class="btn refresh-button" type="button" :disabled="loading" @click="refresh">
          <RefreshCwIcon class="icon-14" :class="{ 'loading-spinner': loading }" aria-hidden="true" />Refresh
        </button>
      </header>
      <p v-if="error" class="problem" role="alert">{{ error }}</p>
      <template v-if="data.sites.length">
        <p class="muted">
          PagePatrol checks each website once a minute. After three failed checks in a row it is down, and you get an
          email.
          <strong v-if="down" class="problem">{{ countOf(down, 'website is', 'websites are') }} down now.</strong>
        </p>
        <AnalyticsGrid
          :rows="data.sites"
          :columns="columns"
          :initial-sort="[{ id: 'status', desc: true }]"
          label="Websites"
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
            <DayStrip :days="row.days" :today="data.today" />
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
      <p v-else class="muted">
        No websites yet. Add one under
        <RouterLink class="link" :to="{ name: 'sites', query: { ...route.query, add: '1' } }">Sites</RouterLink>, and
        PagePatrol checks it once a minute.
      </p>
    </section>

    <section v-if="data.sites.length" class="panel part" aria-labelledby="outages-title">
      <h2 id="outages-title" class="section-title"><HistoryIcon aria-hidden="true" />Downtime</h2>
      <AnalyticsGrid
        v-if="data.outages.length"
        :rows="data.outages"
        :columns="outageColumns"
        :initial-sort="[{ id: 'started', desc: true }]"
        label="Downtime"
        empty-text="No downtime."
      >
        <template #cell-length="{ row }">
          <strong v-if="row.ended_at === null" class="problem"
            >{{ formatLength(Date.now() - row.started_at) }}, still down</strong
          >
          <template v-else>{{ formatLength(row.ended_at - row.started_at) }}</template>
        </template>
      </AnalyticsGrid>
      <p v-else class="muted">No downtime in the last 90 days.</p>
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
