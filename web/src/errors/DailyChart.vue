<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from 'vue';
import { ChartColumnIcon } from '@lucide/vue';
import { chartScale } from '../chart-logic';
import CardHelp from '../components/CardHelp.vue';
import ChartDataDialog from '../components/ChartDataDialog.vue';
import ViewDataButton from '../components/ViewDataButton.vue';
import { countOf, formatNumber, formatUtcDay } from '../format';
import type { DayCount } from './types';

const props = defineProps<{
  title: string;
  help: string;
  daily: DayCount[];
  /** The last day of the chart. */
  today: number;
  days: number;
}>();

const HEIGHT = 220;
const TOP = 12;
const BOTTOM = 28;
const LEFT = 44;
const host = ref<HTMLElement>();
const width = ref(600);
const active = ref<number | null>(null);
const tableOpen = ref(false);
let observer: ResizeObserver | undefined;

onMounted(() => {
  observer = new ResizeObserver(([entry]) => {
    width.value = Math.max(220, Math.floor(entry.contentRect.width));
  });
  observer.observe(host.value!);
});
onBeforeUnmount(() => observer?.disconnect());

const points = computed(() => {
  const counts = new Map(props.daily.map(({ day, count }) => [day, count]));

  return Array.from({ length: props.days }, (_, index) => {
    const day = props.today - props.days + 1 + index;

    return { day, count: counts.get(day) ?? 0 };
  });
});

const chart = computed(() => {
  const scale = chartScale(Math.max(...points.value.map(({ count }) => count)), 'count');
  const plotHeight = HEIGHT - TOP - BOTTOM;
  const step = (width.value - LEFT) / props.days;
  const barWidth = Math.min(44, step * 0.68);
  const labelEvery = Math.ceil(52 / step);

  return {
    step,
    barWidth,
    ticks: scale.ticks.map((value) => ({ value, y: TOP + plotHeight * (1 - value / scale.max) })),
    bars: points.value.map(({ day, count }, index) => {
      const height = count && Math.max(2, (count / scale.max) * plotHeight);

      return {
        x: LEFT + step * index,
        y: TOP + plotHeight - height,
        height,
        // Counted from today, so that the last day always has its label.
        label: (props.days - 1 - index) % labelEvery === 0 ? formatUtcDay(day) : '',
      };
    }),
  };
});

const activeText = computed(() => {
  const point = active.value === null ? undefined : points.value[active.value];

  return (
    point && {
      day: `${formatUtcDay(point.day, { weekday: 'short', month: 'short', day: 'numeric' })}${point.day === props.today ? ' · so far' : ''}`,
      count: countOf(point.count, 'event'),
    }
  );
});

/** A finger leaves as soon as it is lifted, and the tapped bar must stay. */
function onPointerLeave(event: PointerEvent): void {
  if (event.pointerType !== 'touch') {
    active.value = null;
  }
}

function onKeydown(event: KeyboardEvent): void {
  const step = { ArrowLeft: -1, ArrowRight: 1 }[event.key];

  if (step) {
    event.preventDefault();
    active.value = Math.max(0, Math.min(props.days - 1, (active.value ?? 0) + step));
  }
}
</script>

<template>
  <section class="panel tone-coral">
    <header class="chart-heading">
      <div class="card-heading">
        <h2 class="section-title"><ChartColumnIcon aria-hidden="true" />{{ title }}</h2>
        <CardHelp :title="title" :text="help" />
      </div>
      <ViewDataButton @click="tableOpen = true" />
    </header>
    <div ref="host" class="host">
      <svg
        :viewBox="`0 0 ${width} ${HEIGHT}`"
        role="group"
        tabindex="0"
        :aria-label="`${title}. Use the arrow keys to read each day.`"
        @focus="active ??= days - 1"
        @blur="active = null"
        @keydown="onKeydown"
        @pointerleave="onPointerLeave"
      >
        <g v-for="tick in chart.ticks" :key="tick.value">
          <line
            :x1="LEFT"
            :x2="width"
            :y1="tick.y"
            :y2="tick.y"
            :stroke="tick.value === 0 ? 'var(--line-strong)' : 'var(--line)'"
          />
          <text :x="LEFT - 9" :y="tick.y + 4" text-anchor="end">{{ formatNumber(tick.value) }}</text>
        </g>
        <g v-for="(bar, index) in chart.bars" :key="index" @pointerenter="active = index">
          <rect :x="bar.x" :y="0" :width="chart.step" :height="HEIGHT" fill="transparent" />
          <rect
            class="bar"
            :class="{ active: active === index }"
            :x="bar.x + (chart.step - chart.barWidth) / 2"
            :y="bar.y"
            :width="chart.barWidth"
            :height="bar.height"
            :rx="Math.min(3, bar.height / 2)"
          />
          <text v-if="bar.label" :x="Math.min(bar.x + chart.step / 2, width - 20)" :y="HEIGHT - 8" text-anchor="middle">
            {{ bar.label }}
          </text>
        </g>
      </svg>
      <div
        v-if="active !== null && activeText"
        class="tooltip"
        :style="{ left: `${Math.max(0, Math.min(chart.bars[active].x + chart.step + 6, width - 160))}px` }"
        role="tooltip"
      >
        <span class="muted">{{ activeText.day }}</span>
        <strong>{{ activeText.count }}</strong>
      </div>
      <span class="sr-only" aria-live="polite">{{ activeText && `${activeText.day}: ${activeText.count}` }}</span>
    </div>
    <ChartDataDialog
      v-if="tableOpen"
      :title="title"
      :file-name="title"
      :headers="['Day (UTC)', 'Events']"
      :rows="points.map(({ day, count }) => [formatUtcDay(day, { dateStyle: 'medium' }), count]).reverse()"
      @close="tableOpen = false"
    />
  </section>
</template>

<style scoped>
.host {
  position: relative;
  min-width: 0;
  margin-top: 10px;
}
.host svg {
  display: block;
  width: 100%;
  height: auto;
  border-radius: 4px;
}
text {
  fill: var(--muted);
  font-size: 11px;
}
.bar {
  fill: var(--chart);
}
.bar.active {
  fill: var(--red);
}
.tooltip {
  position: absolute;
  z-index: 10;
  top: 6px;
  display: grid;
  gap: 3px;
  width: 154px;
  padding: 8px 10px;
  border: 1px solid var(--line);
  border-radius: 8px;
  background: var(--panel);
  box-shadow: 0 6px 18px rgb(19 34 56 / 12%);
  font-size: 12px;
  pointer-events: none;
}
</style>
