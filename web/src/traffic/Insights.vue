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
        <div class="copy">
          <strong>{{ insight.lead }}</strong> {{ insight.text }}
          <button v-if="insight.page && !data.page" type="button" class="insight-link" @click="onInsightPage(insight)">
            Open page
            <ArrowUpRightIcon class="size-3.5" aria-hidden="true" />
          </button>
        </div>
      </li>
    </ol>
  </section>
</template>

<style scoped>
.insights {
  display: grid;
  gap: 10px;
}

ol {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(min(100%, 210px), 1fr));
  gap: 14px 22px;
}

li {
  display: flex;
  align-items: flex-start;
  gap: 9px;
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

.copy {
  min-width: 0;
  color: var(--muted);
  font-size: 13px;
  line-height: 1.45;
  overflow-wrap: anywhere;
}

.copy strong {
  color: var(--ink);
  font-weight: 600;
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
</style>
