<script setup lang="ts">
import { computed, defineAsyncComponent, onBeforeUnmount, onMounted, ref, shallowRef } from 'vue';
import { RouterLink, useRoute, useRouter } from 'vue-router';
import {
  BugIcon,
  ChartColumnIcon,
  CodeXmlIcon,
  ExternalLinkIcon,
  PanelsTopLeftIcon,
  PlusIcon,
  SettingsIcon,
  SparklesIcon,
  TriangleAlertIcon,
} from '@lucide/vue';
import { api, errorText } from '../api';
import AnalyticsGrid from '../components/AnalyticsGrid.vue';
import type { GridColumn } from '../components/data-grid';
import Tip from '../components/Tip.vue';
import { createRequestSequence, patchQuery, siteQuery, siteViews } from '../dashboard-data';
import type { Usage } from '../errors/types';
import { formatBytes, formatDate, formatNumber } from '../format';
import type { SiteActivity } from '../shared/types';
import { entries, latestClient, reloadWorkspace, type Entry } from '../workspace';
import { REPORT_HINT } from './project-form';

const AddDialog = defineAsyncComponent(() => import('./AddDialog.vue'));
const SettingsDialog = defineAsyncComponent(() => import('./SettingsDialog.vue'));
const SetupDialog = defineAsyncComponent(() => import('./SetupDialog.vue'));

const route = useRoute();
const activity = shallowRef(new Map<string, SiteActivity>());
const usage = shallowRef<Usage>();
const loadError = ref('');
const loadedAt = ref(Date.now());
const requests = createRequestSequence();
const router = useRouter();
// Other pages link here with `?add=1` or `?setup=<id>`, to open a dialog.
const adding = ref(route.query.add === '1');
/** By ID: the entry itself changes when the lists are read again, and goes away when the site is removed. */
const opened = ref<{ dialog: 'setup' | 'settings'; id: string } | undefined>(
  typeof route.query.setup === 'string' ? { dialog: 'setup', id: route.query.setup } : undefined,
);
const openedEntry = computed(() => entries.value.find(({ id }) => id === opened.value?.id));

type Row = Entry & Partial<ReturnType<typeof siteViews>>;
const rows = computed<Row[]>(() =>
  entries.value.map((entry) => ({
    ...entry,
    ...(entry.site && siteViews(activity.value.get(entry.id), loadedAt.value)),
  })),
);

async function load(): Promise<void> {
  if (document.visibilityState !== 'visible') {
    return;
  }

  const request = requests.begin();

  try {
    const [sites, size] = await Promise.all([
      api<{ activity: SiteActivity[] }>('/dashboard/api/sites/activity'),
      api<Usage>('/dashboard/api/errors/usage'),
      reloadWorkspace(),
    ]);

    if (requests.isCurrent(request)) {
      activity.value = new Map(sites.activity.map((site) => [site.id, site]));
      usage.value = size;
      loadedAt.value = Date.now();
      loadError.value = '';
    }
  } catch (error) {
    if (requests.isCurrent(request)) {
      loadError.value = errorText(error);
    }
  }
}

const REFRESH_MS = 5 * 60 * 1000;
let refreshTimer: number | undefined;

onMounted(() => {
  void load();
  document.addEventListener('visibilitychange', load);
  refreshTimer = window.setInterval(load, REFRESH_MS);
});
onBeforeUnmount(() => {
  document.removeEventListener('visibilitychange', load);
  window.clearInterval(refreshTimer);
});

/** Also from the address, so that a reload does not open the dialog again. */
function closeDialog(): void {
  adding.value = false;
  opened.value = undefined;

  if (route.query.add || route.query.setup) {
    void router.replace({ query: patchQuery(route.query, { add: null, setup: null }) });
  }
}

function openAdded(id: string): void {
  closeDialog();
  opened.value = { dialog: 'setup', id };
  void load();
}

function reportsToday({ project }: Entry): number | null {
  return project && project.today_items + project.today_dropped;
}

/** In the format of the websites, so that the column sorts them together. */
function databaseTime(time: number): string {
  return new Date(time).toISOString().slice(0, 19).replace('T', ' ');
}

const columns: GridColumn<Row>[] = [
  {
    id: 'name',
    label: 'Name',
    value: (row) => row.name,
    width: 'minmax(8rem, 1.2fr)',
  },
  {
    id: 'domain',
    label: 'Domain',
    value: (row) => row.site?.domain ?? row.project?.address,
    width: 'minmax(9rem, 1.4fr)',
  },
  {
    id: 'lastView',
    label: 'Last view',
    value: (row) => row.lastView,
    searchValue: () => '',
    width: 'minmax(6rem, 0.8fr)',
  },
  {
    id: 'views24h',
    label: 'Views, 24h',
    value: (row) => row.views24h,
    searchValue: () => '',
    width: 'minmax(5rem, 0.6fr)',
  },
  { id: 'errors', label: 'Reports today', value: reportsToday, searchValue: () => '', width: 'minmax(6.5rem, 0.8fr)' },
  {
    id: 'added',
    label: 'Added',
    value: (row) => row.site?.created_at ?? databaseTime(row.project!.created_at),
    format: formatDate,
    searchValue: () => '',
    width: 'minmax(6rem, 0.7fr)',
  },
  {
    id: 'actions',
    label: 'Actions',
    value: () => '',
    width: 'minmax(var(--actions-width, 9.5rem), 0.4fr)',
    align: 'end',
    sortable: false,
  },
];
</script>

<template>
  <section class="panel sites-panel" aria-labelledby="sites-title">
    <header>
      <h1 id="sites-title" class="section-title"><PanelsTopLeftIcon aria-hidden="true" />Sites</h1>
      <div class="flex flex-wrap justify-end gap-2">
        <RouterLink class="btn" :to="{ name: 'assistants', query: route.query }"
          ><SparklesIcon :size="15" aria-hidden="true" />AI assistants</RouterLink
        >
        <button class="btn btn-primary" type="button" @click="adding = true">
          <PlusIcon :size="16" aria-hidden="true" />Add site
        </button>
      </div>
    </header>

    <AnalyticsGrid
      :rows="rows"
      :columns="columns"
      :initial-sort="[{ id: 'name', desc: false }]"
      label="sites"
      empty-text="No sites yet. Choose Add site to add your first website or app."
      keep-page
    >
      <template #cell-name="{ row }">
        <span class="name">
          {{ row.name }}
          <button
            v-if="row.project?.client_outdated"
            class="old-client text-button"
            type="button"
            :title="`Version ${latestClient} is out. This goes away with the first report from it.`"
            @click="opened = { dialog: 'setup', id: row.id }"
          >
            Last error came from client {{ row.project.client }}
          </button>
        </span>
      </template>
      <template #cell-domain="{ row }">
        <a
          v-if="row.site"
          class="site-domain-link"
          :href="`https://${row.site.domain}`"
          target="_blank"
          rel="noopener noreferrer"
        >
          {{ row.site.domain }}
          <ExternalLinkIcon class="size-[13px] shrink-0" aria-hidden="true" />
        </a>
        <span v-else class="muted">{{ row.project?.address || 'App without a website' }}</span>
      </template>
      <template #cell-lastView="{ row }">
        <Tip v-if="row.silent" text="No page views for more than 48 hours. Check that the script is still on the site.">
          <span class="warning"
            ><TriangleAlertIcon class="size-[14px] shrink-0" aria-hidden="true" />{{ row.label }}
            <span class="sr-only">, no page views for more than 48 hours</span></span
          >
        </Tip>
        <template v-else>{{ row.label ?? '—' }}</template>
      </template>
      <template #cell-errors="{ row }">
        <template v-if="row.project">
          <span :title="`${REPORT_HINT} Up to ${formatNumber(row.project.daily_item_cap)} a day are stored.`"
            >{{ formatNumber(reportsToday(row)!) }}
            <span class="muted">/ {{ formatNumber(row.project.daily_item_cap) }}</span></span
          >
          <span v-if="row.project.today_dropped" class="dropped"
            >{{ formatNumber(row.project.today_dropped) }} not stored</span
          >
        </template>
        <span v-else class="muted">Not tracked</span>
      </template>
      <template #cell-actions="{ row }">
        <div class="row-buttons">
          <Tip v-if="row.site" text="Traffic">
            <RouterLink
              class="site-icon-button"
              :to="{ name: 'traffic', query: siteQuery(route.query, row.id) }"
              :aria-label="`Traffic of ${row.name}`"
            >
              <ChartColumnIcon class="size-[17px]" aria-hidden="true" />
            </RouterLink>
          </Tip>
          <Tip v-if="row.project" text="Errors">
            <RouterLink
              class="site-icon-button"
              :to="{ name: 'errors', query: siteQuery(route.query, row.id) }"
              :aria-label="`Errors of ${row.name}`"
            >
              <BugIcon class="size-[17px]" aria-hidden="true" />
            </RouterLink>
          </Tip>
          <Tip text="Setup code">
            <button
              class="site-icon-button"
              type="button"
              :aria-label="`Setup code for ${row.name}`"
              @click="opened = { dialog: 'setup', id: row.id }"
            >
              <CodeXmlIcon class="size-[17px]" aria-hidden="true" />
            </button>
          </Tip>
          <Tip text="Settings">
            <button
              class="site-icon-button"
              type="button"
              :aria-label="`Settings for ${row.name}`"
              @click="opened = { dialog: 'settings', id: row.id }"
            >
              <SettingsIcon class="size-[17px]" aria-hidden="true" />
            </button>
          </Tip>
        </div>
      </template>
    </AnalyticsGrid>
    <p v-if="loadError" class="load-error" role="status">{{ loadError }}</p>
    <p v-if="usage" class="database">
      Database: {{ formatBytes(usage.db_bytes) }} of {{ formatBytes(usage.max_db_bytes) }}
    </p>

    <AddDialog v-if="adding" @close="closeDialog" @added="openAdded" />
    <template v-if="opened && openedEntry">
      <SetupDialog v-if="opened.dialog === 'setup'" :entry="openedEntry" @close="closeDialog" />
      <SettingsDialog v-else :entry="openedEntry" @close="closeDialog" />
    </template>
  </section>
</template>

<style scoped>
.sites-panel {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 0.8rem;
}
header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
}
.name {
  display: grid;
  justify-items: start;
  font-weight: 600;
}
.old-client {
  color: #865006;
  font-size: 11.5px;
  text-align: left;
  cursor: pointer;
}
.old-client:hover {
  text-decoration: underline;
}
.site-domain-link {
  display: inline-flex;
  align-items: center;
  gap: 0.35rem;
  color: var(--accent);
  font-weight: 550;
  text-decoration: none;
}
.site-domain-link:hover {
  color: var(--accent-dark);
  text-decoration: underline;
  text-underline-offset: 0.15em;
}
.warning {
  display: inline-flex;
  align-items: center;
  gap: 0.3rem;
  color: var(--red);
  font-weight: 550;
}
.dropped {
  display: block;
  color: var(--red);
  font-size: 11.5px;
  font-weight: 550;
}
.load-error,
.database {
  font-size: 12px;
}
.load-error {
  color: var(--red);
}
.database {
  color: var(--muted);
}
.row-buttons {
  display: flex;
  justify-content: flex-end;
  gap: 0.4rem;
}
@media (pointer: coarse) {
  .sites-panel {
    --actions-width: 13rem;
  }
}
/* Next to the sidebar, a small window has no room for the date too, and the buttons must stay in sight. */
@media (min-width: 900px) and (max-width: 1100px) {
  .sites-panel :deep(.analytics-grid-row) {
    grid-template-columns:
      minmax(0, 1.2fr) minmax(0, 1.5fr) minmax(0, 0.8fr) minmax(0, 0.7fr) minmax(0, 0.8fr)
      var(--actions-width, 9.5rem);
  }
  .sites-panel :deep(.analytics-grid-row > :nth-child(6)) {
    display: none;
  }
}
@media (max-width: 760px) {
  .sites-panel :deep(.analytics-grid-row .is-numeric[data-label='Actions']) {
    grid-column: 1 / -1;
  }
  .row-buttons {
    justify-content: flex-start;
  }
}
</style>
