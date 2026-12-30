<script setup lang="ts">
import { computed, ref, watch } from 'vue';
import { BookOpenCheckIcon } from '@lucide/vue';
import { formatNumber, formatRate } from '../format';
import type { Breakdown } from '../shared/types';
import { belowAveragePages, busiestPageCount, minimumMeasuredViews } from './reading';
import ReaderCard from './ReaderCard.vue';
import Tip from '../components/Tip.vue';
import type { GridColumn } from '../components/data-grid';

const props = defineProps<{ data: Breakdown }>();
const emit = defineEmits<{ filter: [patch: Record<string, string | null>] }>();
const belowOnly = ref(false);
watch(
  () => props.data.page,
  () => {
    belowOnly.value = false;
  },
);
const pages = computed(() => props.data.pages.filter((page) => page.views > 0));
const totals = computed(() => props.data.reader_totals);
const belowAverage = computed(() => belowAveragePages(pages.value, totals.value));
const performanceNote = `Top ${busiestPageCount} pages by views · At least ${minimumMeasuredViews} measured views · Below the report average`;

function rate(count: number, total: number) {
  return formatRate(total ? count / total : null);
}

const readingColumns: GridColumn<Breakdown['pages'][number]>[] = [
  { id: 'path', label: 'Page', value: (row) => row.path },
  { id: 'views', label: 'Views', value: (row) => row.views, align: 'end', width: '5rem' },
  { id: 'measured', label: 'Measured', value: (row) => row.reading_views, align: 'end', width: '7rem' },
  { id: 'completed', label: 'Completed', value: (row) => row.completed_reads, align: 'end', width: '7rem' },
  {
    id: 'rate',
    format: formatRate,
    label: 'Completion',
    align: 'end',
    width: '7rem',
    value: (row) => (row.reading_views ? row.completed_reads / row.reading_views : null),
  },
];
</script>

<template>
  <ReaderCard
    id="reading-completion"
    class="tone-coral"
    title="Reading completion"
    :icon="BookOpenCheckIcon"
    :headline="rate(totals.completed_reads, totals.reading_views)"
    :caption="
      totals.reading_views
        ? `${formatNumber(totals.completed_reads)} of ${formatNumber(totals.reading_views)} measured views`
        : 'No views with both measurements yet'
    "
    :help="
      belowOnly
        ? performanceNote
        : 'Estimated completion means at least 90% depth and 10 seconds visible. Only views with both measurements count. Pages are ranked by views.'
    "
    :rows="belowOnly ? belowAverage : pages"
    :detail-title="belowOnly ? 'Below-average completion' : undefined"
    :columns="readingColumns"
    sort="views"
    :period="data.period"
    :empty="belowOnly ? 'No busy pages meet these criteria.' : 'No page views in this period.'"
  >
    <template #controls v-if="!data.page">
      <div class="reading-controls">
        <div class="tabs" role="group" aria-label="Content performance">
          <button type="button" class="tab" :aria-pressed="!belowOnly" @click="belowOnly = false">Top pages</button>
          <button type="button" class="tab" :aria-pressed="belowOnly" @click="belowOnly = true">
            Below average ({{ belowAverage.length }})
          </button>
        </div>
        <p v-if="belowOnly">{{ performanceNote }}</p>
      </div>
    </template>
    <template #head>
      <div class="line reading headings">
        <span>Page</span><span>Views</span><span>Completed</span><span>Rate</span>
      </div>
    </template>
    <template #default="{ row }">
      <div class="line reading">
        <Tip :text="'Filter to ' + row.path"
          ><button
            type="button"
            class="path"
            :aria-label="'Filter to ' + row.path"
            @click="emit('filter', { page: row.slug, excludePage: null })"
          >
            {{ row.path }}
          </button></Tip
        >
        <span>{{ formatNumber(row.views) }}</span>
        <span class="sample">{{
          row.reading_views ? formatNumber(row.completed_reads) + ' / ' + formatNumber(row.reading_views) : '—'
        }}</span>
        <strong>{{ rate(row.completed_reads, row.reading_views) }}</strong>
        <div v-if="row.reading_views" class="track">
          <div :style="{ width: `${(row.completed_reads / row.reading_views) * 100}%` }" />
        </div>
      </div>
    </template>
  </ReaderCard>
</template>

<style scoped src="./reader-lines.css"></style>
