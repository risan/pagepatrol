<script setup lang="ts">
import { ArrowRightIcon, RouteIcon } from '@lucide/vue';
import { formatNumber } from '../format';
import type { Breakdown } from '../shared/types';
import ReaderCard from './ReaderCard.vue';
import Tip from '../components/Tip.vue';
import type { GridColumn } from '../components/data-grid';

defineProps<{ data: Breakdown }>();

const journeyColumns: GridColumn<Breakdown['journeys'][number]>[] = [
  { id: 'path', label: 'From page', labelOnPhone: true, value: (row) => row.path, width: '1fr' },
  { id: 'next', label: 'Next page', value: (row) => row.next_path, width: '1fr' },
  { id: 'transitions', label: 'Transitions', value: (row) => row.transitions, align: 'end', width: '7rem' },
];
</script>

<template>
  <ReaderCard
    id="page-transitions"
    class="tone-coral"
    title="Page transitions"
    :icon="RouteIcon"
    :headline="formatNumber(data.reader_totals.transitions)"
    :caption="data.reader_totals.transitions === 1 ? 'move to another page' : 'moves to another page'"
    :help="`Consecutive views of different pages within 30 minutes. Filters apply to the starting view. Daily visitor counts cover ${formatNumber(data.visitor_views)} of ${formatNumber(data.summary.views)} views.`"
    :rows="data.journeys"
    :columns="journeyColumns"
    sort="transitions"
    :period="data.period"
    empty="No moves between different pages in this period."
  >
    <template #head>
      <div class="line pair headings">
        <span>From page<span class="small-only"> → Next page</span></span
        ><span></span><span>Next page</span><span>Moves</span>
      </div>
    </template>
    <template #default="{ row }">
      <div class="line pair">
        <Tip :text="row.path"><span class="path">{{ row.path }}</span></Tip>
        <ArrowRightIcon :size="14" aria-hidden="true" />
        <Tip :text="row.next_path"><span class="path">{{ row.next_path }}</span></Tip>
        <strong>{{ formatNumber(row.transitions) }}</strong>
        <div class="track">
          <div :style="{ width: `${(row.transitions / data.journeys[0].transitions) * 100}%` }" />
        </div>
      </div>
    </template>
  </ReaderCard>
</template>

<style scoped src="./reader-lines.css"></style>
