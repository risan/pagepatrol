<script setup lang="ts">
import { computed, type Component } from 'vue';
import {
  ArrowUpRightIcon,
  BookOpenIcon,
  CalendarIcon,
  ClockIcon,
  FilesIcon,
  GlobeIcon,
  LogOutIcon,
  MouseIcon,
  SmartphoneIcon,
  SparkleIcon,
  TimerIcon,
  TrendingDownIcon,
  TrendingUpIcon,
  WaypointsIcon,
} from '@lucide/vue';
import type { Breakdown, Insight } from '../shared/types';

const props = defineProps<{
  data: Breakdown;
  /** Such as "last 7 days". */
  period: string;
}>();
const emit = defineEmits<{ filter: [patch: Record<string, string | null>] }>();

/** The icon of each note, and the color of its subject. */
const LOOKS: Record<Insight['kind'], [icon: Component, color: string]> = {
  peak: [CalendarIcon, 'tone-blue'],
  new_source: [GlobeIcon, 'tone-yellow'],
  rising_page: [TrendingUpIcon, 'tone-coral'],
  ai_assistants: [SparkleIcon, 'tone-yellow'],
  deep_read: [BookOpenIcon, 'tone-blue'],
  read_to_end: [MouseIcon, 'tone-coral'],
  channel_shift: [WaypointsIcon, 'tone-yellow'],
  fading_page: [TrendingDownIcon, 'tone-coral'],
  device_gap: [SmartphoneIcon, 'tone-blue'],
  channel_gap: [TimerIcon, 'tone-blue'],
  top_page_share: [FilesIcon, 'tone-coral'],
  quick_exits: [LogOutIcon, 'tone-blue'],
  early_dropoff: [MouseIcon, 'tone-coral'],
  best_time: [ClockIcon, 'tone-blue'],
};

const empty = computed(() =>
  props.data.period === 'all'
    ? 'Nothing unusual overall. Notes appear here when a day, a page or a source is different.'
    : `Nothing unusual in the ${props.period}. Notes appear here when a day, a page or a source is different.`,
);

/** The page that a click on the note opens. In the report of one page, it is open already. */
function pageOf(insight: Insight): string | undefined {
  return props.data.page ? undefined : insight.page;
}

function open(insight: Insight): void {
  const page = pageOf(insight);

  if (page) {
    emit('filter', { page, excludePage: null });
  }
}
</script>

<template>
  <section class="insights" aria-labelledby="insights-title">
    <h2 class="section-title" id="insights-title">What stands out</h2>
    <p v-if="data.insights.length === 0" class="muted empty">{{ empty }}</p>
    <ol v-else>
      <li v-for="insight in data.insights" :key="insight.kind" :class="LOOKS[insight.kind][1]">
        <component
          :is="pageOf(insight) ? 'button' : 'div'"
          class="note"
          :type="pageOf(insight) ? 'button' : undefined"
          :title="pageOf(insight) ? `Open ${insight.name}` : undefined"
          @click="open(insight)"
        >
          <span class="note-icon" aria-hidden="true"><component :is="LOOKS[insight.kind][0]" :size="17" /></span>
          <span class="note-text">
            <span class="note-label">{{ insight.label }}</span>
            <strong>{{ insight.name }}</strong>
            <span class="note-detail"> <b>{{ insight.figure }}</b> · {{ insight.detail }} </span>
          </span>
          <ArrowUpRightIcon v-if="pageOf(insight)" class="note-arrow" :size="15" aria-hidden="true" />
        </component>
      </li>
    </ol>
  </section>
</template>

<style scoped>
.insights {
  min-width: 0;
}

/* One column next to the chart, and more of them below it on a tablet. */
ol {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(min(100%, 260px), 1fr));
  gap: 4px 28px;
  margin-top: 8px;
}

.empty {
  margin-top: 8px;
  font-size: 13px;
}

.note {
  position: relative;
  display: flex;
  width: calc(100% + 16px);
  gap: 11px;
  margin-inline: -8px;
  padding: 9px 8px;
  border-radius: 8px;
  color: var(--muted);
  text-align: left;
}

button.note {
  cursor: pointer;
  transition: background-color 0.15s;
}

button.note:hover {
  background: var(--canvas);
}

button.note:focus-visible {
  outline: 2px solid var(--accent);
  outline-offset: -2px;
}

.note-icon {
  display: grid;
  flex: none;
  width: 32px;
  height: 32px;
  place-items: center;
  border-radius: 8px;
  background: var(--chart-wash);
  color: var(--chart-line);
}

.note-text {
  display: grid;
  flex: 1;
  min-width: 0;
  font-size: 12px;
  line-height: 18px;
}

.note-label {
  line-height: 16px;
}

strong {
  overflow: hidden;
  color: var(--ink);
  font-size: 14px;
  font-weight: 600;
  line-height: 21px;
  text-overflow: ellipsis;
  white-space: nowrap;
}

b {
  color: var(--ink);
  font-weight: 600;
}

/* Next to the short label, so the name and the detail keep the whole width. */
.note-arrow {
  position: absolute;
  top: 9px;
  right: 8px;
  color: var(--subtle);
}

button.note:hover .note-arrow {
  color: var(--ink);
}
</style>
