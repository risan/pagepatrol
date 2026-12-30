<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue';
import { useRoute } from 'vue-router';
import { FilesIcon, WaypointsIcon } from '@lucide/vue';
import type { Breakdown, Granularity, SeriesPoint } from '../shared/types';
import { CHANNEL_LABELS } from '../shared/channels';
import { useLocalList, validNote, type Note } from './local-reports';
import { localDate } from '../shared/report-dates';
import ChartNotes from './ChartNotes.vue';
import BucketDetails from './BucketDetails.vue';
import Insights from './Insights.vue';
import Projects from './Projects.vue';
import Stats from './Stats.vue';
import TopList from './TopList.vue';
import CardHelp from '../components/CardHelp.vue';
import ViewDataButton from '../components/ViewDataButton.vue';
import ChartDataDialog from '../components/ChartDataDialog.vue';
import {
  canCompare,
  canShowLikes,
  chartScale,
  metricDelta,
  metricDefinitions,
  metricTones,
  resolveMetric,
  type MetricKey,
  type MetricKind,
} from '../chart-logic';
import {
  capitalize,
  formatDay,
  formatDuration,
  formatMetric,
  formatNumber,
  formatShare,
  formatUtc,
  PERIOD_WORDS,
} from '../format';

const props = defineProps<{
  data: Breakdown;
  loading: boolean;
}>();

const emit = defineEmits<{
  filter: [patch: Record<string, string | null>];
  select: [siteId: string];
}>();

const route = useRoute();
const chartHost = ref<HTMLElement | null>(null);
const chartSvg = ref<SVGSVGElement | null>(null);
const chartWidth = ref(680);
const ongoing = computed(() => props.data.ongoing);
const selectedIndex = ref<number | null>(null);
const activeIndex = ref<number | null>(null);
const showPrevious = ref(true);
const tableOpen = ref(false);

let resizeObserver: ResizeObserver | null = null;

const routeMetric = computed(() => {
  const value = route.query.metric;
  return typeof value === 'string' ? value : null;
});

const likesVisible = computed(() => canShowLikes(route.query));

const metric = computed(() => resolveMetric(props.data, routeMetric.value, likesVisible.value));

const metricDefinition = computed(() => {
  return metricDefinitions.find((definition) => definition.key === metric.value) ?? metricDefinitions[1];
});

const metricHasPrevious = computed(() => canCompare(props.data, metric.value));
const previousVisible = computed(() => metricHasPrevious.value && showPrevious.value);
const currentSeries = computed(() => props.data.series.points);
const previousSeries = computed(() => props.data.series.previous ?? []);
const granularity = computed(() => props.data.series.granularity);
const periodPhrase = computed(() =>
  !ongoing.value && props.data.period !== 'custom' ? 'selected period' : PERIOD_WORDS[props.data.period].now,
);
const { items: notes, error: noteError, save: saveNotes } = useLocalList('notes', props.data.site, validNote);
const lastDay = computed(() =>
  localDate(new Date(Date.parse(props.data.range.to) - (ongoing.value ? 0 : 1)), props.data.tz_offset),
);
const markers = computed(() => {
  const grouped = new Map<number, Note[]>();
  const firstDay = localDate(new Date(props.data.range.from), props.data.tz_offset);
  for (const note of notes.value) {
    if (note.date < firstDay || note.date > lastDay.value) {
      continue;
    }

    const index = currentSeries.value.findIndex(
      ({ bucket }) => bucket.startsWith(note.date) || note.date.startsWith(bucket),
    );
    if (index >= 0) {
      const group = grouped.get(index) ?? [];
      group.push(note);
      grouped.set(index, group);
    }
  }

  return grouped;
});
const currentMetricValue = (point: SeriesPoint): number | null => point[metric.value];

const chartHeight = computed(() => {
  if (chartWidth.value < 500) {
    return 220;
  }

  if (chartWidth.value < 760) {
    return 248;
  }

  return 272;
});

const chartModel = computed(() => {
  const points = currentSeries.value;
  const count = points.length;
  const height = chartHeight.value;
  const width = chartWidth.value;
  const margin = { top: 14, right: 12, bottom: 30, left: 52 };
  const plotWidth = Math.max(1, width - margin.left - margin.right);
  const plotHeight = Math.max(1, height - margin.top - margin.bottom);
  const lastIndex = count - 1;
  const currentValues = points.map((point) => currentMetricValue(point));
  const previousValues = points.map((_, index) => {
    return previousVisible.value ? (previousSeries.value[index]?.[metric.value] ?? null) : null;
  });
  const maxValue = [...currentValues, ...previousValues].reduce<number>((largest, value) => {
    return value !== null && value > largest ? value : largest;
  }, 0);
  const scale = chartScale(maxValue, metricDefinition.value.kind);
  const stepX = count > 1 ? plotWidth / (count - 1) : 0;
  const x = (index: number): number => (count > 1 ? margin.left + stepX * index : margin.left + plotWidth / 2);
  const y = (value: number): number => margin.top + plotHeight - (value / scale.max) * plotHeight;
  const solidEnd = ongoing.value && count > 1 ? lastIndex - 1 : lastIndex;
  const labelEvery = Math.max(1, Math.ceil(count / Math.max(2, Math.floor(plotWidth / 74))));

  const labels: Array<{ x: number; label: string; anchor: 'start' | 'middle' | 'end' }> = [];
  if (count > 0) {
    const firstLabel = bucketTick(points[0].bucket, granularity.value, count, props.data.period);
    const firstX = x(0);
    const firstRight = firstX + tickLabelWidth(firstLabel);
    labels.push({ x: firstX, label: firstLabel, anchor: 'start' });

    if (lastIndex > 0) {
      const finalLabel = bucketTick(points[lastIndex].bucket, granularity.value, count, props.data.period);
      const finalX = x(lastIndex);
      const finalLeft = finalX - tickLabelWidth(finalLabel);
      let previousRight = firstRight;

      for (let index = labelEvery; index < lastIndex; index += labelEvery) {
        const label = bucketTick(points[index].bucket, granularity.value, count, props.data.period);
        const position = x(index);
        const halfWidth = tickLabelWidth(label) / 2;
        const left = position - halfWidth;
        const right = position + halfWidth;
        if (left >= previousRight + 8 && right <= finalLeft - 8) {
          labels.push({ x: position, label, anchor: 'middle' });
          previousRight = right;
        }
      }

      if (finalLeft >= previousRight + 8) {
        labels.push({ x: finalX, label: finalLabel, anchor: 'end' });
      }
    }
  }

  // A single reading between gaps has no line segment to draw.
  function isolatedPoints(values: Array<number | null>) {
    return values.flatMap((value, index) =>
      value === null || values[index - 1] != null || values[index + 1] != null
        ? []
        : [{ x: x(index), y: y(value), index }],
    );
  }

  const dots = isolatedPoints(currentValues);
  const previousDots = previousVisible.value ? isolatedPoints(previousValues) : [];
  const peakIndex =
    metricDefinition.value.kind === 'count'
      ? currentValues.reduce<number>((best, value, index) => {
          if (value === null) {
            return best;
          }

          const bestValue = currentValues[best];
          return bestValue === null || bestValue === undefined || value > bestValue ? index : best;
        }, -1)
      : -1;
  const peakValue = peakIndex >= 0 ? (currentValues[peakIndex] ?? null) : null;
  const peakPoint = peakIndex >= 0 ? points[peakIndex] : undefined;
  const sourceName = peakPoint?.top_source?.name;
  const cappedSourceName = sourceName && sourceName.length > 18 ? `${sourceName.slice(0, 17)}…` : sourceName;
  const sourceLabel =
    width >= 500 &&
    peakPoint?.top_source &&
    peakPoint.views > 0 &&
    peakPoint.top_source.name !== 'Direct' &&
    peakPoint.top_source.views / peakPoint.views >= 0.3
      ? ` · ${cappedSourceName}`
      : '';
  const peak =
    peakValue !== null && peakValue > 0
      ? {
          x: x(peakIndex),
          y: y(peakValue),
          label: formatMetric(metricDefinition.value.kind, peakValue),
          date: `${bucketTick(peakPoint!.bucket, granularity.value, count, props.data.period)}${sourceLabel}`,
        }
      : null;

  return {
    width,
    height,
    margin,
    plotWidth,
    plotHeight,
    lastIndex,
    x,
    y,
    ticks: scale.ticks.map((value) => ({ value, y: y(value), label: tickText(value, metricDefinition.value.kind) })),
    labels,
    currentPath: pathFor(currentValues, x, y, 0, solidEnd),
    previousPath: previousVisible.value ? pathFor(previousValues, x, y, 0, lastIndex) : '',
    partialPath: ongoing.value && count > 1 ? pathFor(currentValues, x, y, lastIndex - 1, lastIndex) : '',
    areaPath: areaFor(currentValues, x, y, margin.top + plotHeight),
    dots,
    previousDots,
    peak,
    currentValues,
    previousValues,
    hitX: margin.left - (count > 1 ? stepX / 2 : 0),
    hitWidth: plotWidth + (count > 1 ? stepX : 0),
  };
});

const activePoint = computed(() => {
  if (activeIndex.value === null) {
    return null;
  }

  const point = currentSeries.value[activeIndex.value];
  if (!point) {
    return null;
  }

  const previousPoint = previousSeries.value[activeIndex.value];
  return { point, previousPoint, index: activeIndex.value };
});

const tableHeaders = computed(() => [
  capitalize(granularity.value),
  'This period',
  ...(previousVisible.value ? [capitalize(PERIOD_WORDS[props.data.period].before)] : []),
]);

const tableRows = computed(() =>
  currentSeries.value
    .map((point, index) => {
      const row: Array<string | number | null> = [
        bucketLong(point.bucket, granularity.value),
        formatMetric(metricDefinition.value.kind, currentMetricValue(point)),
      ];

      if (previousVisible.value) {
        const previousPoint = previousSeries.value[index];
        row.push(
          previousPoint
            ? `${formatMetric(metricDefinition.value.kind, previousPoint[metric.value])} (${bucketLong(previousPoint.bucket, granularity.value)})`
            : '—',
        );
      }

      return row;
    })
    .reverse(),
);

const topPages = computed(() =>
  props.data.pages
    // A page can have a like in this period, and its views in another one.
    .filter(({ views }) => views > 0)
    .slice(0, 5)
    .map(({ slug, path, views }) => ({ key: slug, label: path, views })),
);
const topSources = computed(() =>
  props.data.channels
    .filter(({ channel }) => channel !== 'internal')
    .slice(0, 5)
    .map(({ channel, views }) => ({ key: channel, label: CHANNEL_LABELS[channel], views })),
);

const chartTitle = computed(() => `${metricDefinition.value.label} over time`);
const chartDialogTitle = computed(() => `${metricDefinition.value.label} per ${granularity.value}`);
const chartFileName = computed(() => `overview-${metric.value}-${props.data.period}`);
const chartAccessibleLabel = computed(() => {
  const comparison = previousVisible.value ? `, compared with the ${PERIOD_WORDS[props.data.period].before}` : '';
  return `${metricDefinition.value.label} per ${granularity.value}, ${periodPhrase.value}${comparison}. Use the arrow keys to read each value. Press Enter for top pages and sources.`;
});

const comparisonNote = computed(() => {
  const { ongoing, previous_range: previous, tz_offset: offset, range } = props.data;
  if (!ongoing || !previous) {
    return '';
  }

  const shifted = (time: string) => new Date(Date.parse(time) + offset * 60_000).toISOString();
  const end = shifted(previous.to);
  if (end.slice(11, 16) !== shifted(range.to).slice(11, 16)) {
    return 'Comparison capped at the end of February.';
  }

  return 'Compared through ' + end.slice(11, 16) + ' local time.';
});
const activeSummary = computed(() => {
  const active = activePoint.value;
  if (!active) {
    return '';
  }

  const date = bucketLong(active.point.bucket, granularity.value);
  const value = formatMetric(metricDefinition.value.kind, currentMetricValue(active.point));
  const notesHere = markers.value
    .get(active.index)
    ?.map((note) => note.text)
    .join('. ');
  const current = `${date}: ${value} ${metricDefinition.value.unit}` + (notesHere ? '. ' + notesHere : '');
  if (!previousVisible.value || !active.previousPoint) {
    return current;
  }

  const before = formatMetric(metricDefinition.value.kind, active.previousPoint[metric.value]);
  return `${current}. Previous period: ${before} on ${bucketLong(active.previousPoint.bucket, granularity.value)}.`;
});

const activeDelta = computed(() => {
  const active = activePoint.value;
  if (!active || !active.previousPoint) {
    return null;
  }

  const change = metricDelta(metric.value, currentMetricValue(active.point), active.previousPoint[metric.value]);
  if (['no data before', 'none before', 'new', 'no change'].includes(change.text)) {
    return null;
  }

  return change.text;
});

watch(
  [routeMetric, likesVisible],
  ([requested, visible]) => {
    if (requested === 'likes' && !visible) {
      emit('filter', { metric: null });
    }
  },
  { immediate: true },
);

watch([metric, () => props.data, () => props.loading, previousVisible], () => {
  selectedIndex.value = null;
  activeIndex.value = null;
});

function resizeChart(): void {
  if (chartHost.value) {
    chartWidth.value = Math.max(280, Math.floor(chartHost.value.clientWidth));
  }
}

onMounted(() => {
  resizeChart();
  if (chartHost.value && typeof ResizeObserver !== 'undefined') {
    resizeObserver = new ResizeObserver(resizeChart);
    resizeObserver.observe(chartHost.value);
  }
});

onBeforeUnmount(() => {
  resizeObserver?.disconnect();
});

function selectFromPointer(event: MouseEvent): void {
  if (props.loading) {
    return;
  }

  onPointerMove(event);
  selectedIndex.value = activeIndex.value;
}

const detail = computed(() => {
  if (selectedIndex.value === null || props.loading) {
    return null;
  }

  const point = currentSeries.value[selectedIndex.value];
  const previous = previousSeries.value[selectedIndex.value];
  return point
    ? {
        bucket: point.bucket,
        title: bucketLong(point.bucket, granularity.value),
        previous: previous
          ? { label: bucketLong(previous.bucket, granularity.value), views: previous.views }
          : undefined,
      }
    : null;
});

function onPointerMove(event: MouseEvent): void {
  const element = chartSvg.value;
  if (!element || currentSeries.value.length === 0) {
    return;
  }

  const bounds = element.getBoundingClientRect();
  const scale = chartWidth.value / Math.max(1, bounds.width);
  const x = (event.clientX - bounds.left) * scale;
  const model = chartModel.value;
  const plotX = x - model.margin.left;
  const stepX = currentSeries.value.length > 1 ? model.plotWidth / (currentSeries.value.length - 1) : 0;
  const index = stepX === 0 ? 0 : Math.round(plotX / stepX);
  activeIndex.value = Math.max(0, Math.min(currentSeries.value.length - 1, index));
}

function onChartKeydown(event: KeyboardEvent): void {
  if (currentSeries.value.length === 0) {
    return;
  }

  if (event.key === 'Enter' && !props.loading) {
    event.preventDefault();
    selectedIndex.value = activeIndex.value ?? 0;
    return;
  }

  if (event.key === 'ArrowRight' || event.key === 'ArrowLeft') {
    event.preventDefault();
    const delta = event.key === 'ArrowRight' ? 1 : -1;
    const start = activeIndex.value ?? 0;
    activeIndex.value = Math.max(0, Math.min(currentSeries.value.length - 1, start + delta));
  }
}

/** A finger leaves as soon as it is lifted, and the tapped point must stay. */
function onPointerLeave(event: PointerEvent): void {
  if (event.pointerType !== 'touch') {
    activeIndex.value = null;
  }
}

/** Not after a click, or when a closed dialog gives the focus back: the pointer can be anywhere then. */
function onFocus(): void {
  if (chartSvg.value?.matches(':focus-visible')) {
    activeIndex.value ??= 0;
  }
}

function pathFor(
  values: Array<number | null>,
  x: (index: number) => number,
  y: (value: number) => number,
  from: number,
  to: number,
): string {
  let path = '';
  let penDown = false;
  for (let index = from; index <= to; index += 1) {
    const value = values[index];
    if (value === null || value === undefined) {
      penDown = false;
      continue;
    }

    path += `${penDown ? 'L' : 'M'}${x(index).toFixed(1)} ${y(value).toFixed(1)}`;
    penDown = true;
  }

  return path;
}

function areaFor(
  values: Array<number | null>,
  x: (index: number) => number,
  y: (value: number) => number,
  base: number,
): string {
  let path = '';
  let run: number[] = [];
  const flush = (): void => {
    if (run.length > 1) {
      path += `M${x(run[0]).toFixed(1)} ${base.toFixed(1)}`;
      for (const index of run) {
        path += `L${x(index).toFixed(1)} ${y(values[index]!).toFixed(1)}`;
      }
      path += `L${x(run[run.length - 1]).toFixed(1)} ${base.toFixed(1)}Z`;
    }

    run = [];
  };

  values.forEach((value, index) => {
    if (value === null || value === undefined) {
      flush();
    } else {
      run.push(index);
    }
  });
  flush();
  return path;
}

function bucketDate(bucket: string): Date {
  if (bucket.length === 7) {
    return new Date(`${bucket}-01T00:00:00Z`);
  }

  if (bucket.length === 10) {
    return new Date(`${bucket}T00:00:00Z`);
  }

  return new Date(`${bucket.replace(' ', 'T')}:00Z`);
}

function bucketTick(bucket: string, unit: Granularity, count: number, period: Breakdown['period']): string {
  const date = bucketDate(bucket);
  if (unit === 'hour') {
    return bucket.slice(11, 16);
  }

  if (unit === 'month') {
    if (period === 'all') {
      return formatUtc(date, { month: 'short', year: '2-digit' });
    }

    const month = formatUtc(date, { month: 'short' });
    return date.getUTCMonth() === 0 ? `${month} ${date.getUTCFullYear()}` : month;
  }

  if (count <= 8) {
    return `${formatUtc(date, { weekday: 'short' })} ${date.getUTCDate()}`;
  }

  return formatUtc(date, { month: 'short', day: 'numeric' });
}

function bucketLong(bucket: string, unit: Granularity): string {
  const date = bucketDate(bucket);
  if (unit === 'hour') {
    return `${formatUtc(date, { weekday: 'short', month: 'short', day: 'numeric' })}, ${bucket.slice(11, 16)}`;
  }

  if (unit === 'month') {
    return formatUtc(date, { month: 'long', year: 'numeric' });
  }

  return formatUtc(date, { weekday: 'short', month: 'short', day: 'numeric' });
}

function tickLabelWidth(label: string): number {
  return Math.max(28, label.length * 6.2);
}

function tickText(value: number, kind: MetricKind): string {
  return kind === 'decimal' && Number.isInteger(value) ? String(value) : formatMetric(kind, value);
}
</script>

<template>
  <div class="overview">
    <section class="panel activity-panel" :class="metricTones[metric]" aria-label="Main numbers">
      <Stats :data="data" @filter="emit('filter', $event)" />
      <div class="chart-and-notes">
        <div class="chart-column">
          <header class="chart-heading">
            <div class="card-heading">
              <h2 class="section-title">{{ chartTitle }}</h2>
              <CardHelp :title="chartTitle" :text="metricDefinition.help" />
            </div>
            <div class="flex gap-1">
              <ChartNotes :items="notes" :error="noteError" :save="saveNotes" :day="lastDay" />
              <ViewDataButton @click="tableOpen = true" />
            </div>
          </header>

          <div class="chart-legend">
            <span class="legend-current">
              <span class="legend-current-line" aria-hidden="true" />
              {{ capitalize(periodPhrase) }}
            </span>
            <button
              v-if="metricHasPrevious"
              type="button"
              class="previous-toggle"
              :aria-pressed="previousVisible"
              :aria-label="`${previousVisible ? 'Hide' : 'Show'} ${PERIOD_WORDS[data.period].before}`"
              @click="showPrevious = !showPrevious"
            >
              <span class="legend-previous-line" aria-hidden="true" />
              {{ capitalize(PERIOD_WORDS[data.period].before) }}
            </button>
          </div>

          <div ref="chartHost" class="chart-host">
            <svg
              v-if="currentSeries.length > 0"
              ref="chartSvg"
              class="chart-canvas"
              :viewBox="`0 0 ${chartModel.width} ${chartModel.height}`"
              role="group"
              tabindex="0"
              :aria-label="chartAccessibleLabel"
              @pointermove="onPointerMove"
              @click="selectFromPointer"
              aria-haspopup="dialog"
              @pointerleave="onPointerLeave"
              @focus="onFocus"
              @keydown="onChartKeydown"
              @blur="activeIndex = null"
            >
              <g v-for="tick in chartModel.ticks" :key="tick.value">
                <line
                  :x1="chartModel.margin.left"
                  :x2="chartModel.width - chartModel.margin.right"
                  :y1="tick.y"
                  :y2="tick.y"
                  :stroke="tick.value === 0 ? 'var(--line-strong)' : 'var(--line)'"
                  stroke-width="1"
                />
                <text
                  :x="chartModel.margin.left - 10"
                  :y="tick.y + 4"
                  text-anchor="end"
                  fill="var(--muted)"
                  font-size="11"
                >
                  {{ tick.label }}
                </text>
              </g>
              <path :d="chartModel.areaPath" fill="var(--chart-wash)" />
              <path
                v-if="previousVisible && chartModel.previousPath"
                :d="chartModel.previousPath"
                fill="none"
                stroke="var(--line-strong)"
                stroke-dasharray="4 4"
                stroke-width="1.5"
                stroke-linecap="round"
                stroke-linejoin="round"
              />
              <path
                v-if="chartModel.currentPath"
                :d="chartModel.currentPath"
                fill="none"
                stroke="var(--chart-line)"
                stroke-width="2"
                stroke-linecap="round"
                stroke-linejoin="round"
              />
              <path
                v-if="chartModel.partialPath && currentSeries.length > 1"
                :d="chartModel.partialPath"
                fill="none"
                stroke="var(--chart-line)"
                stroke-width="2"
                stroke-dasharray="5 4"
                stroke-linecap="round"
              />
              <circle
                v-for="dot in chartModel.previousDots"
                :key="`previous-${dot.index}`"
                :cx="dot.x"
                :cy="dot.y"
                r="2.5"
                fill="var(--panel)"
                stroke="var(--line-strong)"
                stroke-width="1.5"
              />
              <circle
                v-for="dot in chartModel.dots"
                :key="`current-${dot.index}`"
                :cx="dot.x"
                :cy="dot.y"
                r="2.4"
                fill="var(--panel)"
                stroke="var(--chart-line)"
                stroke-width="1.5"
              />
              <g v-if="chartModel.peak" aria-hidden="true">
                <circle
                  :cx="chartModel.peak.x"
                  :cy="chartModel.peak.y"
                  r="4"
                  fill="var(--chart-line)"
                  stroke="var(--panel)"
                  stroke-width="2"
                />
                <text
                  :x="chartModel.peak.x > chartModel.width / 2 ? chartModel.peak.x - 8 : chartModel.peak.x + 8"
                  :y="Math.max(chartModel.margin.top + 10, chartModel.peak.y - 10)"
                  :text-anchor="chartModel.peak.x > chartModel.width / 2 ? 'end' : 'start'"
                  fill="var(--ink)"
                  stroke="var(--panel)"
                  stroke-width="4"
                  stroke-linejoin="round"
                  paint-order="stroke"
                  font-size="11"
                  font-weight="600"
                >
                  {{ chartModel.peak.label }} · {{ chartModel.peak.date }}
                </text>
              </g>
              <g v-if="activePoint">
                <line
                  :x1="chartModel.x(activePoint.index)"
                  :x2="chartModel.x(activePoint.index)"
                  :y1="chartModel.margin.top"
                  :y2="chartModel.margin.top + chartModel.plotHeight"
                  stroke="var(--line-strong)"
                  stroke-width="1"
                  stroke-dasharray="3 3"
                />
                <circle
                  v-if="chartModel.currentValues[activePoint.index] !== null"
                  :cx="chartModel.x(activePoint.index)"
                  :cy="chartModel.y(chartModel.currentValues[activePoint.index] ?? 0)"
                  r="4.5"
                  fill="var(--chart-line)"
                  stroke="var(--panel)"
                  stroke-width="2"
                />
                <circle
                  v-if="previousVisible && chartModel.previousValues[activePoint.index] !== null"
                  :cx="chartModel.x(activePoint.index)"
                  :cy="chartModel.y(chartModel.previousValues[activePoint.index] ?? 0)"
                  r="4"
                  fill="var(--subtle)"
                  stroke="var(--panel)"
                  stroke-width="2"
                />
              </g>
              <text
                v-for="(label, index) in chartModel.labels"
                :key="`${label.label}-${index}`"
                :x="label.x"
                :y="chartModel.height - 8"
                :text-anchor="label.anchor"
                fill="var(--muted)"
                font-size="11"
              >
                {{ label.label }}
              </text>
              <g
                v-for="[index] in markers"
                :key="'note-' + index"
                :transform="'translate(' + chartModel.x(index) + ',0)'"
                pointer-events="none"
                aria-hidden="true"
              >
                <line
                  :y1="chartModel.margin.top"
                  :y2="chartModel.height - chartModel.margin.bottom"
                  stroke="var(--accent)"
                  stroke-opacity=".48"
                  stroke-dasharray="3 3"
                />
                <circle :cy="chartModel.margin.top - 8" r="4" fill="var(--accent)" stroke="var(--panel)" />
              </g>
            </svg>
            <p v-else class="chart-empty">No time series is available for this period.</p>

            <div
              v-if="activePoint"
              class="chart-tooltip pointer-events-none absolute top-3 z-10 w-56 rounded-lg p-3 text-xs shadow-lg backdrop-blur"
              :style="{
                left: `${Math.max(4, Math.min(chartModel.x(activePoint.index) + 14, chartModel.width - 240))}px`,
              }"
              role="tooltip"
            >
              <p class="chart-tooltip-date">
                {{ bucketLong(activePoint.point.bucket, granularity)
                }}{{ ongoing && activePoint.index === currentSeries.length - 1 ? ' · so far' : '' }}
              </p>
              <p v-for="(note, i) in markers.get(activePoint.index)?.slice(0, 2)" :key="i" class="chart-note">
                {{ formatDay(note.date) }} · {{ note.text }}
              </p>
              <div class="mt-2 flex items-center justify-between gap-3">
                <span>{{ metricDefinition.label }}</span>
                <strong class="font-semibold tabular-nums">{{
                  formatMetric(metricDefinition.kind, currentMetricValue(activePoint.point))
                }}</strong>
              </div>
              <div
                v-if="previousVisible && activePoint.previousPoint"
                class="mt-1.5 flex items-center justify-between gap-3 border-t pt-1.5"
              >
                <span class="chart-tooltip-muted">{{ capitalize(PERIOD_WORDS[data.period].before) }}</span>
                <span class="font-medium tabular-nums">
                  {{ formatMetric(metricDefinition.kind, activePoint.previousPoint[metric]) }}
                  <span v-if="activeDelta" class="chart-tooltip-muted ml-1">({{ activeDelta }})</span>
                </span>
              </div>
              <div v-if="metric !== 'visitors'" class="mt-1.5 flex items-center justify-between gap-3">
                <span class="chart-tooltip-muted">Visitors</span>
                <span class="font-medium tabular-nums">{{ formatNumber(activePoint.point.visitors) }}</span>
              </div>
              <div
                v-if="metric !== 'avg_engaged_seconds' && activePoint.point.avg_engaged_seconds !== null"
                class="mt-1.5 flex items-center justify-between gap-3"
              >
                <span class="chart-tooltip-muted">Avg. time</span>
                <span class="font-medium tabular-nums">{{
                  formatDuration(activePoint.point.avg_engaged_seconds)
                }}</span>
              </div>
              <div v-if="likesVisible && metric !== 'likes'" class="mt-1.5 flex items-center justify-between gap-3">
                <span class="chart-tooltip-muted">Likes</span>
                <span class="font-medium tabular-nums">{{ formatNumber(activePoint.point.likes) }}</span>
              </div>
              <p
                v-if="metricDefinition.kind === 'count' && activePoint.point.top_source && activePoint.point.views > 0"
                class="chart-tooltip-source mt-2 border-t pt-2"
              >
                Top source: {{ activePoint.point.top_source.name }} ·
                {{ formatShare(activePoint.point.top_source.views, activePoint.point.views) }} of views
              </p>
            </div>
            <span class="sr-only" aria-live="polite">{{ activeSummary }}</span>
          </div>

          <details v-if="markers.size" class="note-list">
            <summary>Notes in this period ({{ Array.from(markers.values()).flat().length }})</summary>
            <p v-for="(note, i) in Array.from(markers.values()).flat()" :key="i">
              {{ formatDay(note.date) }} · {{ note.text }}
            </p>
          </details>
          <p class="chart-caption">
            <span v-if="chartModel.partialPath">The dashed end is the current {{ granularity }} in progress. </span>
            <span v-if="comparisonNote">{{ comparisonNote }} </span>
            Select a point or use the arrow keys and Enter to see top pages and sources.
          </p>
        </div>
        <Insights :data="data" :period="periodPhrase" @filter="emit('filter', $event)" />
      </div>
      <BucketDetails
        v-if="detail"
        v-bind="detail"
        :as-of="data.generated_at"
        :offset="data.tz_offset"
        @close="selectedIndex = null"
        @page="
          selectedIndex = null;
          emit('filter', { page: $event, excludePage: null });
        "
      />
    </section>

    <div class="lists" :class="{ 'with-sites': data.projects }">
      <Projects v-if="data.projects" :data="data" :rows="data.projects" @select="emit('select', $event)" />
      <TopList
        class="tone-coral"
        title="Top pages"
        :icon="FilesIcon"
        :rows="topPages"
        view="pages"
        more="All pages"
        empty="No page views in this period."
        @select="emit('filter', { page: $event, excludePage: null })"
      />
      <TopList
        class="tone-yellow"
        title="Top sources"
        :icon="WaypointsIcon"
        :rows="topSources"
        view="sources"
        more="All sources"
        empty="No external visits in this period."
        @select="emit('filter', { channel: $event, excludeChannel: null })"
      />
    </div>

    <ChartDataDialog
      v-if="tableOpen"
      :title="chartDialogTitle"
      :file-name="chartFileName"
      :headers="tableHeaders"
      :rows="tableRows"
      @close="tableOpen = false"
    />
  </div>
</template>

<style scoped>
.overview,
.lists {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 12px;
}

.activity-panel,
.chart-column {
  display: grid;
  gap: 12px;
}

.chart-column {
  min-width: 0;
  align-content: start;
}

.chart-and-notes {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 20px;
}

@media (min-width: 1100px) {
  .chart-and-notes {
    grid-template-columns: minmax(0, 1fr) 316px;
    gap: 28px;
  }

  .chart-and-notes > .insights {
    padding-left: 24px;
    border-left: 1px solid var(--line);
  }
}

.chart-caption {
  margin: 0;
  color: var(--muted);
  font-size: 12px;
}

.chart-legend {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px 16px;
  color: var(--muted);
  font-size: 12px;
}

.legend-current,
.previous-toggle {
  display: inline-flex;
  min-height: 28px;
  align-items: center;
  gap: 7px;
}

.legend-current-line {
  width: 16px;
  height: 3px;
  border-radius: 999px;
  background: var(--chart-line);
}

.previous-toggle {
  padding: 0 6px;
  border-radius: 4px;
  color: var(--muted);
  font-size: 12px;
  cursor: pointer;
}

.previous-toggle:hover {
  background: var(--accent-wash);
  color: var(--ink);
}

.previous-toggle:focus-visible,
.chart-canvas:focus-visible {
  outline: 2px solid var(--accent);
  outline-offset: 2px;
}

.legend-previous-line {
  width: 16px;
  border-top: 1px dashed var(--muted);
}

.chart-host {
  position: relative;
  min-width: 0;
}

.note-list,
.chart-note {
  color: var(--accent);
  font-size: 12px;
  overflow-wrap: anywhere;
  margin-top: 5px;
}
.note-list summary {
  cursor: pointer;
}
.note-list p {
  margin-top: 5px;
  color: var(--muted);
}
.chart-canvas {
  cursor: pointer;
  display: block;
  width: 100%;
  height: auto;
  overflow: visible;
  outline: none;
}

.chart-tooltip {
  border: 1px solid var(--line);
  background: var(--panel);
  color: var(--ink);
}

.chart-tooltip .border-t {
  border-color: var(--line);
}

.chart-tooltip-date,
.chart-tooltip-muted {
  color: var(--muted);
}

.chart-tooltip-date {
  margin: 0;
  font-weight: 550;
}

.chart-tooltip-source {
  border-color: var(--line);
  color: var(--muted);
}

.chart-empty {
  padding: 48px 16px;
  border: 1px dashed var(--line-strong);
  border-radius: 6px;
  color: var(--muted);
  font-size: 13px;
  text-align: center;
}

@media (max-width: 899px) {
  /* The numbers come first on a phone. */
  .activity-panel {
    order: -1;
  }
}

@media (min-width: 760px) {
  .lists {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }

  .with-sites > :first-child {
    grid-column: span 2;
  }
}

@media (min-width: 1180px) {
  .lists.with-sites {
    grid-template-columns: minmax(0, 1.7fr) minmax(0, 1fr);
  }

  .with-sites > :first-child {
    grid-column: auto;
    grid-row: span 2;
  }
}
</style>
