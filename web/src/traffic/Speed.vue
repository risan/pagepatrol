<script setup lang="ts">
import { computed, ref, shallowRef, watch } from 'vue';
import { useRoute } from 'vue-router';
import {
  CircleCheckIcon,
  CircleMinusIcon,
  FileClockIcon,
  GaugeIcon,
  ImageIcon,
  MonitorSmartphoneIcon,
  MousePointerClickIcon,
  MoveVerticalIcon,
  RefreshCwIcon,
  TriangleAlertIcon,
} from '@lucide/vue';
import AnalyticsGrid from '../components/AnalyticsGrid.vue';
import CardHelp from '../components/CardHelp.vue';
import type { GridColumn, GridSort } from '../components/data-grid';
import GridDataDialog from '../components/GridDataDialog.vue';
import ViewDataButton from '../components/ViewDataButton.vue';
import { buildBreakdownUrl } from '../dashboard-data';
import { countOf, formatNumber, formatShare } from '../format';
import { useResource } from '../resource';
import type { Breakdown, SpeedReport } from '../shared/types';
import { trafficQuery } from '../workspace';
import RowActions from './RowActions.vue';
import { pickFilters } from './saved-filters';
import { rate, speedKeys, speedMetrics, type Rating } from './speed';

type PageSpeed = SpeedReport['pages'][number];

const props = defineProps<{ data: Breakdown }>();
const emit = defineEmits<{ filter: [patch: Record<string, string | null>] }>();

const route = useRoute();
const address = shallowRef<string | null>(null);
const speed = shallowRef<SpeedReport | null>(null);
let selection = '';
// With the report and not with the address of the page, which changes before the new report is there.
watch(
  () => props.data,
  ({ tz_offset, generated_at }) => {
    const query = trafficQuery(route.query);
    address.value = buildBreakdownUrl(query, tz_offset, generated_at) + '&speed=1';

    if (selection !== (selection = JSON.stringify(query))) {
      speed.value = null;
    }
  },
  { immediate: true },
);
const { data: answer, error, refresh } = useResource<SpeedReport>(() => address.value);
// A refresh keeps the numbers until the new ones are there, and with them the search and the order of the list.
watch(
  answer,
  (value) => {
    if (value) {
      speed.value = value;
    }
  },
  { immediate: true },
);

const icons = { lcp: ImageIcon, inp: MousePointerClickIcon, cls: MoveVerticalIcon };
const ratings: Record<Rating, { label: string; icon: typeof CircleCheckIcon }> = {
  good: { label: 'Good', icon: CircleCheckIcon },
  fair: { label: 'Fair', icon: CircleMinusIcon },
  poor: { label: 'Poor', icon: TriangleAlertIcon },
};
const deviceNames: Record<string, string> = { mobile: 'Phones', desktop: 'Computers', tablet: 'Tablets' };
const expanded = ref<{ search: string; sort: GridSort } | null>(null);
const filters = computed(() => ({ ...pickFilters(route.query), page: props.data.page }));
const measured = computed(() =>
  speedKeys.some((key) => speed.value?.[key].views || typeof speed.value?.[key].previous === 'number'),
);

const cards = computed(() =>
  speedKeys.map((key) => {
    const { value, previous, views, good, poor } = speed.value![key];
    const { label, help, format } = speedMetrics[key];

    return {
      key,
      label,
      help,
      value: format(value),
      rating: rate(key, value),
      previous: previous === null ? null : format(previous),
      views,
      parts: [
        { rating: 'good' as const, views: good },
        { rating: 'fair' as const, views: views - good - poor },
        { rating: 'poor' as const, views: poor },
      ],
    };
  }),
);

const columns: GridColumn<PageSpeed>[] = [
  {
    id: 'path',
    label: 'Page',
    value: (row) => row.path,
    searchValue: (row) => `${row.path} ${row.slug}`,
    width: 'minmax(9rem, 1fr)',
  },
  ...speedKeys.map((key): GridColumn<PageSpeed> => ({
    id: key,
    label: speedMetrics[key].label,
    value: (row) => row[key],
    format: speedMetrics[key].format,
    align: 'end',
    width: '7.5rem',
  })),
  { id: 'measured', label: 'Measured', value: (row) => row.measured, align: 'end', width: '5.5rem' },
];
const slowest: GridSort = { id: 'lcp', desc: true };
const scope =
  'Three of four views were this fast or faster. Only pages and numbers with at least 5 measured views, and of many pages only the 50 slowest by each number.';
const empty = 'No page has 5 measured views yet.';
</script>

<template>
  <div v-if="error" class="error-panel" role="alert">
    <p>{{ error }}</p>
    <div><button class="btn" type="button" @click="refresh">Try again</button></div>
  </div>
  <div v-else-if="!speed" class="loading-state" role="status">
    <RefreshCwIcon class="loading-spinner icon-19" aria-hidden="true" />
    <span>Loading the speed…</span>
  </div>
  <div v-else-if="!measured" class="message-panel" role="status">
    <GaugeIcon class="section-title-icon icon-21" aria-hidden="true" />
    <h2 class="message-title">No speed numbers in this period</h2>
    <p class="message-copy">
      The browser of a visitor measures the speed, and sends it when the visitor leaves the page. There is nothing to
      set up.
    </p>
  </div>
  <div v-else class="speed">
    <section v-for="card in cards" :key="card.key" class="panel card" :aria-labelledby="`speed-${card.key}`">
      <header class="card-heading">
        <h2 :id="`speed-${card.key}`" class="section-title">
          <component :is="icons[card.key]" aria-hidden="true" />{{ card.label }}
        </h2>
        <CardHelp :title="card.label" :text="card.help" />
      </header>
      <p class="number">
        <strong>{{ card.value }}</strong>
        <span v-if="card.rating" class="rating" :class="card.rating">
          <component :is="ratings[card.rating].icon" :size="15" aria-hidden="true" />{{ ratings[card.rating].label }}
        </span>
        <span v-if="card.previous" class="muted">was {{ card.previous }}</span>
      </p>
      <template v-if="card.rating">
        <div class="bar" aria-hidden="true">
          <span
            v-for="part in card.parts.filter(({ views }) => views)"
            :key="part.rating"
            :class="part.rating"
            :style="{ flexGrow: part.views }"
          />
        </div>
        <ul>
          <li v-for="part in card.parts" :key="part.rating">
            <span class="dot" :class="part.rating" aria-hidden="true" />{{ ratings[part.rating].label }}
            <b>{{ formatShare(part.views, card.views) }}</b>
          </li>
        </ul>
      </template>
      <p class="muted">
        {{ card.views ? `Measured on ${countOf(card.views, 'view')}` : 'Not measured in this period'
        }}{{ card.views && !card.rating ? ', and 5 are needed' : '' }}
      </p>
    </section>

    <section class="panel list-card pages" aria-labelledby="slow-pages">
      <AnalyticsGrid
        :rows="speed.pages"
        :columns="columns"
        :initial-sort="[slowest]"
        label="slow pages"
        :empty-text="empty"
      >
        <template #leading>
          <div class="card-heading pages-heading">
            <h2 id="slow-pages" class="section-title"><FileClockIcon aria-hidden="true" />Slowest pages</h2>
            <CardHelp title="Slowest pages" :text="scope" />
          </div>
        </template>
        <template #actions="{ search, sort }">
          <ViewDataButton @click="expanded = { search, sort }" />
        </template>
        <template #cell-path="{ row }">
          <span class="list-value">{{ row.path }}</span>
          <RowActions
            kind="page"
            :value="row.slug"
            :label="row.path"
            :filters="filters"
            @filter="emit('filter', $event)"
          />
        </template>
        <template v-for="key in speedKeys" :key="key" #[`cell-${key}`]="{ row }">
          <span :class="rate(key, row[key])" :title="ratings[rate(key, row[key])!]?.label">{{
            speedMetrics[key].format(row[key])
          }}</span>
        </template>
      </AnalyticsGrid>
    </section>

    <section class="panel list-card devices" aria-labelledby="speed-devices">
      <h2 id="speed-devices" class="section-title"><MonitorSmartphoneIcon aria-hidden="true" />Devices</h2>
      <dl v-for="row in speed.devices" :key="row.name">
        <div class="device">
          <dt>{{ deviceNames[row.name] ?? row.name }}</dt>
          <dd class="muted">{{ formatNumber(row.measured) }} measured</dd>
          <RowActions
            kind="device"
            :value="row.name"
            :label="deviceNames[row.name]"
            :filters="filters"
            @filter="emit('filter', $event)"
          />
        </div>
        <div v-for="key in speedKeys" :key="key">
          <dt class="muted">{{ speedMetrics[key].label }}</dt>
          <dd :class="rate(key, row[key])">{{ speedMetrics[key].format(row[key]) }}</dd>
        </div>
      </dl>
    </section>

    <GridDataDialog
      v-if="expanded"
      title="Slowest pages"
      :file-name="`slowest-pages-${data.period}`"
      :rows="speed.pages"
      :columns="columns"
      :scope="scope"
      :empty="empty"
      :sort="expanded.sort"
      :search="expanded.search"
      @close="expanded = null"
    />
  </div>
</template>

<style scoped>
.speed {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 12px;
  align-items: start;
}
.card {
  display: grid;
  align-content: start;
  align-self: stretch;
  gap: 8px;
  font-size: 12px;
}
.number,
.rating,
ul,
li,
dl > div {
  display: flex;
  align-items: center;
}
.number {
  flex-wrap: wrap;
  gap: 4px 10px;
}
.number strong {
  font-size: 26px;
  font-weight: 620;
  letter-spacing: -0.03em;
  line-height: 1.2;
}
.rating {
  gap: 4px;
  font-weight: 600;
}
.good {
  color: var(--green);
}
.fair {
  color: #865006;
}
.poor {
  color: var(--red);
}
.bar {
  display: flex;
  gap: 2px;
  height: 8px;
  overflow: hidden;
  border-radius: 4px;
}
.bar .good,
.dot.good {
  background: #35b07c;
}
.bar .fair,
.dot.fair {
  background: #eeab12;
}
.bar .poor,
.dot.poor {
  background: var(--red);
}
ul {
  flex-wrap: wrap;
  gap: 4px 14px;
}
li {
  gap: 5px;
}
.dot {
  width: 8px;
  height: 8px;
  border-radius: 50%;
}
dl {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 5px;
  font-size: 12px;
}
dl + dl {
  padding-top: 10px;
  border-top: 1px solid var(--line);
}
dl > div {
  justify-content: space-between;
  gap: 8px;
}
.device {
  flex-wrap: wrap;
  min-height: 28px;
}
dl:hover :deep(.row-actions),
dl:focus-within :deep(.row-actions) {
  opacity: 1;
}
.device dt {
  font-size: 13px;
  font-weight: 600;
}
.device dd {
  margin-right: auto;
  white-space: nowrap;
}
dd {
  font-variant-numeric: tabular-nums;
}
dd:not(.muted) {
  font-weight: 600;
}
.pages-heading {
  margin-right: auto;
}

@media (min-width: 760px) {
  .speed {
    grid-template-columns: repeat(3, minmax(0, 1fr));
  }

  .pages,
  .devices {
    grid-column: 1 / -1;
  }
}

@media (min-width: 760px) and (max-width: 1179px) {
  .devices {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 12px 32px;
  }

  .devices h2 {
    grid-column: 1 / -1;
  }

  .devices dl {
    align-content: start;
    padding-top: 0;
    border-top: 0;
  }
}

@media (min-width: 1180px) {
  .pages {
    grid-column: span 2;
  }

  .devices {
    grid-column: auto;
  }
}
</style>
