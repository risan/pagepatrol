<script setup lang="ts">
import { computed, ref } from 'vue';
import { useRoute } from 'vue-router';
import { ClockIcon, MouseIcon, Grid3x3Icon } from '@lucide/vue';
import type { Breakdown } from '../shared/types';
import CardHelp from '../components/CardHelp.vue';
import ViewDataButton from '../components/ViewDataButton.vue';
import ChartDataDialog from '../components/ChartDataDialog.vue';
import { BREAKDOWN_FILTER_KEYS, queryString } from '../dashboard-data';
import { buildHeatmapGrid } from '../chart-logic';
import { formatNumber, formatPercent, formatShare, PERIOD_WORDS } from '../format';
import ActivityHeatmap from './ActivityHeatmap.vue';

const props = defineProps<{
  data: Breakdown;
}>();

const route = useRoute();
const heatTableOpen = ref(false);
const timeTableOpen = ref(false);
const scrollTableOpen = ref(false);

const days = ['Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday', 'Saturday', 'Sunday'];
const heatmap = computed(() => buildHeatmapGrid(props.data.hours ?? []));
const routeScope = computed(() => {
  const labels = BREAKDOWN_FILTER_KEYS.filter((key) => queryString(route.query, key)).map((key) => {
    const excluded = key.startsWith('exclude');
    const name = key
      .replace(/^exclude/, '')
      .replace('utm_', 'UTM ')
      .toLowerCase();
    return name + (excluded ? ' excluded' : ' filtered');
  });

  return labels.length > 0 ? labels.join(' · ') : '';
});

const heatHeaders = ['Time', ...days];
const heatRows = computed(() =>
  Array.from({ length: 24 }, (_, hour) => [
    `${String(hour).padStart(2, '0')}:00`,
    ...heatmap.value.rows.map((row) => row[hour]),
  ]),
);
const timeBins = computed(() => props.data.engagement.bins ?? []);
const timeTotal = computed(() => props.data.engagement.total ?? 0);
const timeMaximum = computed(() => timeBins.value.reduce((maximum, bin) => Math.max(maximum, bin.views), 0));
const quickViews = computed(() => timeBins.value[0]?.views ?? 0);
const longReadViews = computed(() =>
  timeBins.value.filter((bin) => bin.min_seconds >= 60).reduce((total, bin) => total + bin.views, 0),
);

const scrollBins = computed(() => props.data.scroll.bins ?? []);
const scrollTotal = computed(() => props.data.scroll.total ?? 0);
const scrollMaximum = computed(() => scrollBins.value.reduce((maximum, bin) => Math.max(maximum, bin.views), 0));
const deepScrollViews = computed(() =>
  scrollBins.value.filter((bin) => bin.min_depth >= 75).reduce((total, bin) => total + bin.views, 0),
);

const timeRows = computed(() =>
  timeBins.value.map((bin) => [bin.label, formatNumber(bin.views), formatShare(bin.views, timeTotal.value)]),
);
const scrollRows = computed(() =>
  scrollBins.value.map((bin) => [bin.label, formatNumber(bin.views), formatShare(bin.views, scrollTotal.value)]),
);

const emptyTimeText = computed(() =>
  props.data.period === 'all'
    ? 'No time on page overall. It is measured when a reader leaves or hides the page.'
    : `No time on page yet in the ${props.data.ongoing ? PERIOD_WORDS[props.data.period].now : 'selected range'}. It is measured when a reader leaves or hides the page.`,
);
const emptyScrollText = computed(() =>
  props.data.period === 'all'
    ? 'No scroll depth overall. It is reported when readers hide or leave the page.'
    : `No scroll depth yet in the ${props.data.ongoing ? PERIOD_WORDS[props.data.period].now : 'selected range'}. It is reported when readers hide or leave the page.`,
);

function barWidth(value: number, maximum: number): string {
  if (maximum <= 0) {
    return '0%';
  }

  return `${Math.max(0, Math.min(100, (value / maximum) * 100)).toFixed(1)}%`;
}
</script>

<template>
  <section class="engagement-section" aria-label="Engagement">
    <div class="report-grid">
      <section class="panel engagement-card tone-coral" aria-labelledby="arrival-title">
        <header class="chart-heading">
          <div class="card-heading">
            <h2 class="section-title" id="arrival-title">
              <Grid3x3Icon aria-hidden="true" />
              Activity by hour
            </h2>
            <CardHelp
              title="Activity by hour"
              text="Page views by weekday and hour in your local time. Darker cells indicate more views."
            />
          </div>
          <ViewDataButton @click="heatTableOpen = true" />
        </header>

        <p v-if="heatmap.total === 0" class="empty-note">
          {{
            data.period === 'all'
              ? 'No page views overall.'
              : `No page views in the ${data.ongoing ? PERIOD_WORDS[data.period].now : 'selected range'}.`
          }}
        </p>
        <ActivityHeatmap
          v-else
          :heatmap="heatmap"
          :label="`Page views by weekday and hour in your local time. Use arrow keys to inspect cells. ${routeScope}`"
        />
      </section>

      <section class="panel engagement-card" aria-labelledby="time-title">
        <header class="chart-heading">
          <div class="card-heading">
            <h2 class="section-title" id="time-title">
              <ClockIcon aria-hidden="true" />
              Time on page
            </h2>
            <CardHelp
              title="Time on page"
              text="Time the page was visible, up to 30 minutes per view. Only views reporting a positive duration are included."
            />
          </div>
          <ViewDataButton @click="timeTableOpen = true" />
        </header>

        <p v-if="data.summary.views" class="engagement-caption">
          Measured on <strong>{{ formatNumber(timeTotal) }} of {{ formatNumber(data.summary.views) }} views</strong> ({{
            formatShare(timeTotal, data.summary.views)
          }}
          coverage)
        </p>
        <p v-if="timeTotal === 0" class="empty-note">{{ emptyTimeText }}</p>
        <template v-else>
          <p class="engagement-note">
            <strong
              >{{ formatNumber(longReadViews) }} of {{ formatNumber(timeTotal) }} measured views ({{
                formatShare(longReadViews, timeTotal)
              }})</strong
            >
            lasted at least a minute.
            <span>{{ formatShare(quickViews, timeTotal) }} lasted under 10 seconds.</span>
          </p>
          <ol class="distribution-list">
            <li v-for="bin in timeBins" :key="bin.label" class="distribution-row">
              <span class="distribution-label">{{ bin.label }}</span>
              <span class="distribution-track" aria-hidden="true">
                <span
                  class="distribution-fill"
                  :class="bin.min_seconds >= 60 ? 'distribution-fill-accent' : 'distribution-fill-neutral'"
                  :style="{ width: barWidth(bin.views, timeMaximum) }"
                />
              </span>
              <span class="distribution-count">{{ formatNumber(bin.views) }}</span>
              <span class="distribution-share">{{ formatShare(bin.views, timeTotal) }}</span>
            </li>
          </ol>
        </template>
      </section>

      <section class="panel engagement-card tone-coral" aria-labelledby="scroll-title">
        <header class="chart-heading">
          <div class="card-heading">
            <h2 class="section-title" id="scroll-title">
              <MouseIcon aria-hidden="true" />
              Scroll depth
            </h2>
            <CardHelp
              title="Scroll depth"
              text="The farthest point visible on the page. A short page can reach 100% without scrolling. Only measured views are included."
            />
          </div>
          <ViewDataButton @click="scrollTableOpen = true" />
        </header>

        <p v-if="data.summary.views" class="engagement-caption">
          Measured on
          <strong>{{ formatNumber(scrollTotal) }} of {{ formatNumber(data.summary.views) }} views</strong> ({{
            formatShare(scrollTotal, data.summary.views)
          }}
          coverage)
        </p>
        <p v-if="scrollTotal === 0" class="empty-note">{{ emptyScrollText }}</p>
        <template v-else>
          <p class="engagement-note">
            <strong
              >{{ formatNumber(deepScrollViews) }} of {{ formatNumber(scrollTotal) }} measured views ({{
                formatShare(deepScrollViews, scrollTotal)
              }})</strong
            >
            reached 75% depth.
            <span v-if="data.summary.avg_scroll_depth !== null">
              Average depth: {{ formatPercent(data.summary.avg_scroll_depth) }}.
            </span>
          </p>
          <ol class="distribution-list">
            <li v-for="bin in scrollBins" :key="bin.label" class="distribution-row">
              <span class="distribution-label">{{ bin.label }}</span>
              <span class="distribution-track" aria-hidden="true">
                <span
                  class="distribution-fill"
                  :class="bin.min_depth >= 75 ? 'distribution-fill-accent' : 'distribution-fill-neutral'"
                  :style="{ width: barWidth(bin.views, scrollMaximum) }"
                />
              </span>
              <span class="distribution-count">{{ formatNumber(bin.views) }}</span>
              <span class="distribution-share">{{ formatShare(bin.views, scrollTotal) }}</span>
            </li>
          </ol>
        </template>
      </section>
    </div>

    <ChartDataDialog
      v-if="heatTableOpen"
      title="Activity by hour"
      :file-name="`arrival-heatmap-${data.period}`"
      :headers="heatHeaders"
      :rows="heatRows"
      @close="heatTableOpen = false"
    />
    <ChartDataDialog
      v-if="timeTableOpen"
      title="Time on page"
      :file-name="`time-on-page-${data.period}`"
      :headers="['Time on page', 'Measured views', 'Share of measured views']"
      :rows="timeRows"
      @close="timeTableOpen = false"
    />
    <ChartDataDialog
      v-if="scrollTableOpen"
      title="Scroll depth"
      :file-name="`scroll-depth-${data.period}`"
      :headers="['Scroll depth', 'Measured views', 'Share of measured views']"
      :rows="scrollRows"
      @close="scrollTableOpen = false"
    />
  </section>
</template>

<style scoped>
.engagement-section {
  display: grid;
  gap: 8px;
}

.engagement-caption {
  margin: 0;
  color: var(--muted);
  font-size: 12px;
}

.engagement-card {
  display: grid;
  min-width: 0;
  align-content: start;
  gap: 12px;
}

.empty-note {
  margin: 0;
  padding: 22px 12px;
  border: 1px dashed var(--line-strong);
  border-radius: 6px;
  color: var(--muted);
  font-size: 12px;
  text-align: center;
}

.engagement-note {
  width: 100%;
  margin: 0;
  padding: 9px 10px;
  border-radius: 6px;
  background: var(--accent-wash);
  color: var(--ink);
  font-size: 12px;
  line-height: 1.45;
}

.engagement-note strong {
  color: var(--accent-dark);
  font-weight: 650;
}

.engagement-note span {
  color: var(--muted);
}

.distribution-list {
  display: grid;
  gap: 10px;
  margin: 0;
  padding: 0;
  list-style: none;
}

.distribution-row {
  display: grid;
  grid-template-columns: minmax(3.75rem, 5rem) minmax(1.5rem, 1fr) 2.75rem 2.25rem;
  align-items: center;
  gap: 6px;
  color: var(--muted);
  font-size: 11px;
}

.distribution-label {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.distribution-track {
  height: 7px;
  overflow: hidden;
  border-radius: 999px;
  background: var(--line);
}

.distribution-fill {
  opacity: 0.76;
  display: block;
  height: 100%;
  border-radius: inherit;
}

.distribution-fill-accent {
  background: var(--chart);
}

.distribution-fill-neutral {
  background: color-mix(in srgb, var(--chart) 45%, var(--panel));
}

.distribution-count {
  color: var(--ink);
  font-weight: 550;
  text-align: right;
  font-variant-numeric: tabular-nums;
}

.distribution-share {
  color: var(--muted);
  text-align: right;
  font-variant-numeric: tabular-nums;
}
</style>
