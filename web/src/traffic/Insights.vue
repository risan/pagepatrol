<script setup lang="ts">
import { computed } from 'vue';
import { ArrowUpRightIcon, ClockIcon, InfoIcon, LightbulbIcon, TrendingDownIcon, TrendingUpIcon } from '@lucide/vue';
import type { Breakdown, Insight } from '../shared/types';

const props = defineProps<{
  data: Breakdown;
  /** Such as "last 7 days". */
  period: string;
}>();
const emit = defineEmits<{ filter: [patch: Record<string, string | null>] }>();

const empty = computed(() =>
  props.data.period === 'all'
    ? 'Nothing unusual overall. Notes appear here when a day, a page or a source is different.'
    : `Nothing unusual in the ${props.period}. Notes appear here when a day, a page or a source is different.`,
);

function onInsightPage(insight: Insight): void {
  if (insight.page) {
    emit('filter', { page: insight.page, excludePage: null });
  }
}

function insightIcon({ tone, kind }: Insight) {
  if (kind === 'best_time') {
    return ClockIcon;
  }

  if (tone === 'good') {
    return TrendingUpIcon;
  }

  if (tone === 'bad' || kind === 'channel_shift') {
    return TrendingDownIcon;
  }

  return InfoIcon;
}
</script>

<template>
  <section class="panel insights" aria-labelledby="insights-title">
    <h2 class="section-title" id="insights-title"><LightbulbIcon aria-hidden="true" />What stands out</h2>
    <p v-if="data.insights.length === 0" class="muted">{{ empty }}</p>
    <ol v-else>
      <li v-for="(insight, index) in data.insights" :key="`${insight.kind}-${index}`">
        <span
          class="badge"
          :data-tone="
            insight.tone === 'neutral' && ['channel_shift', 'device_gap', 'channel_gap'].includes(insight.kind)
              ? 'bad'
              : insight.tone
          "
          aria-hidden="true"
        >
          <component :is="insightIcon(insight)" :size="20" />
        </span>
        <strong>{{ insight.lead }}</strong>
        <p>
          {{ insight.text }}
          <button v-if="insight.page && !data.page" type="button" class="insight-link" @click="onInsightPage(insight)">
            Open page
            <ArrowUpRightIcon class="size-3.5" aria-hidden="true" />
          </button>
        </p>
      </li>
    </ol>
  </section>
</template>

<style scoped>
.insights {
  container-type: inline-size;
  display: grid;
  gap: 6px;
}

/* One note below the other, with the details of all notes at the same place. */
ol {
  display: grid;
  grid-template-columns: auto fit-content(45%) minmax(0, 1fr);
}

li {
  display: grid;
  grid-column: 1 / -1;
  grid-template-columns: subgrid;
  gap: 2px 10px;
  padding: 8px 0;
  font-size: 13px;
  line-height: 20px;
  overflow-wrap: anywhere;
}

li + li {
  border-top: 1px solid var(--line);
}

li:last-child {
  padding-bottom: 0;
}

.badge {
  flex: none;
  color: var(--muted);
}

.badge[data-tone='good'] {
  color: var(--green);
}

.badge[data-tone='bad'] {
  color: #b5640a;
}

strong {
  padding-right: 14px;
  color: var(--ink);
  font-weight: 600;
}

p {
  color: var(--muted);
}

.insight-link {
  display: inline-flex;
  align-items: center;
  gap: 3px;
  color: var(--accent-dark);
  font-size: 12px;
  font-weight: 600;
  white-space: nowrap;
  cursor: pointer;
}

.insight-link:hover {
  color: var(--accent);
}

@container (width < 720px) {
  ol {
    grid-template-columns: auto minmax(0, 1fr);
  }

  li > p {
    grid-column: 2;
  }
}
</style>
