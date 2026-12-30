<script setup lang="ts">
import Tip from '../components/Tip.vue';
import { computed, type Component } from 'vue';
import { useRoute } from 'vue-router';
import { InfoIcon, UsersRoundIcon, EyeIcon, LayersIcon, CornerUpLeftIcon, TimerIcon, HeartIcon } from '@lucide/vue';
import type { Breakdown, Totals } from '../shared/types';
import {
  canCompare as canCompareBreakdown,
  canShowLikes,
  metricDelta,
  metricDefinitions,
  metricTones,
  resolveMetric,
  visitorCoveragePercent,
  type MetricDefinition,
  type MetricDelta,
  type MetricKey,
} from '../chart-logic';
import { formatMetric, formatNumber } from '../format';

const props = defineProps<{
  data: Breakdown;
}>();

const emit = defineEmits<{
  filter: [patch: Record<string, string | null>];
}>();

const metricIcons = {
  visitors: UsersRoundIcon,
  views: EyeIcon,
  views_per_visitor: LayersIcon,
  bounce_rate: CornerUpLeftIcon,
  avg_engaged_seconds: TimerIcon,
  likes: HeartIcon,
} satisfies Record<MetricKey, Component>;

const route = useRoute();

const likesVisible = computed(() => canShowLikes(route.query));

const visibleMetrics = computed(() =>
  likesVisible.value ? metricDefinitions : metricDefinitions.filter((metric) => metric.key !== 'likes'),
);

const selectedMetric = computed(() => resolveMetric(props.data, route.query.metric, likesVisible.value));

const coverageDetails = computed<Partial<Record<MetricKey, string>>>(() => {
  const views = props.data.summary.views;
  if (views <= 0) {
    return {};
  }

  const details: Partial<Record<MetricKey, string>> = {};
  const visitorCoverage = visitorCoveragePercent(props.data.summary);
  const measuredTimeViews = props.data.engagement?.total ?? 0;
  const timeCoverage = Math.max(0, Math.min(100, Math.round((measuredTimeViews / props.data.summary.views) * 100)));

  if (visitorCoverage < 100) {
    details.visitors = `Daily visitor counts cover ${formatNumber(props.data.visitor_views)} of ${formatNumber(views)} views (${visitorCoverage}%).`;
  }

  if (timeCoverage < 100) {
    details.avg_engaged_seconds = `Time on page is available for ${formatNumber(measuredTimeViews)} of ${formatNumber(views)} page views (${timeCoverage}%).`;
  }

  return details;
});

function valueFor(totals: Totals, metric: MetricKey): number | null {
  const value = totals[metric];
  return typeof value === 'number' && Number.isFinite(value) ? value : null;
}

const cards = computed(() =>
  visibleMetrics.value.map((metric) => {
    const delta = comparison(metric);
    const previous = delta ? `Previously ${delta.previous}.` : '';
    const hint = [coverageDetails.value[metric.key], previous].filter(Boolean).join(' ');

    return { ...metric, delta, hint };
  }),
);

function comparison(metric: MetricDefinition): (MetricDelta & { previous: string }) | null {
  if (!canCompareBreakdown(props.data, metric.key)) {
    return null;
  }

  const current = valueFor(props.data.summary, metric.key);
  const previous = valueFor(props.data.previous, metric.key);
  if (current === null || previous === null) {
    return null;
  }

  return {
    ...metricDelta(metric.key, current, previous),
    previous: formatMetric(metric.kind, previous),
  };
}

function selectMetric(metric: MetricKey) {
  emit('filter', { metric });
}
</script>

<template>
  <div class="metrics" role="group" aria-label="Choose the number of the chart">
    <Tip v-for="metric in cards" :key="metric.key" :text="metric.hint">
      <button
        class="metric"
        :class="metricTones[metric.key]"
        type="button"
        :aria-pressed="selectedMetric === metric.key"
        :aria-label="`${metric.label}: ${formatMetric(metric.kind, data.summary[metric.key])}`"
        :aria-describedby="metric.hint ? `metric-hint-${metric.key}` : undefined"
        @click="selectMetric(metric.key)"
      >
        <span>
          <span class="stat-label-group">
            <component :is="metricIcons[metric.key]" class="metric-icon" aria-hidden="true" />
            <span>{{ metric.label }}</span>
            <InfoIcon v-if="coverageDetails[metric.key]" class="h-3.5 w-3.5" aria-hidden="true" />
          </span>
        </span>
        <span class="stat-summary">
          <span class="stat-value">{{ formatMetric(metric.kind, data.summary[metric.key]) }}</span>
          <span v-if="metric.delta" class="stat-change" :data-tone="metric.delta.tone">
            {{ metric.delta.direction === 1 ? '↗' : metric.delta.direction === -1 ? '↘' : ''
            }}{{ metric.delta.text.replace(/^[+-]/, '') }}
          </span></span
        >
        <span v-if="metric.hint" :id="`metric-hint-${metric.key}`" class="sr-only">
          {{ metric.hint }}
        </span>
      </button>
    </Tip>
  </div>
</template>

<style scoped>
.metrics {
  display: grid;
  grid-auto-columns: minmax(0, 1fr);
  grid-auto-flow: column;
  gap: 6px;
  padding-bottom: 12px;
  border-bottom: 1px solid var(--line);
}
.metric {
  position: relative;
  min-width: 0;
  padding: 10px 12px 8px;
  border-radius: 8px;
  text-align: left;
  cursor: pointer;
}
.metric:hover {
  background: var(--canvas);
}
.metric[aria-pressed='true'] {
  background: var(--chart-wash);
}
.metric[aria-pressed='true'] .metric-icon {
  color: var(--chart-line);
}
.stat-summary {
  margin: 4px 0 0;
}
.stat-change {
  font-size: 12px;
  font-weight: 500;
  color: var(--muted);
}
.stat-change[data-tone='good'] {
  color: var(--green);
}
.stat-change[data-tone='bad'] {
  color: var(--red);
}
@media (max-width: 1179px) {
  .metrics {
    grid-auto-flow: row;
    grid-template-columns: repeat(3, minmax(0, 1fr));
  }
}
@media (max-width: 580px) {
  .metrics {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
}
</style>
