<script setup lang="ts">
import { computed, ref } from 'vue';
import { useRoute } from 'vue-router';
import { Grid3x3Icon } from '@lucide/vue';
import type { Breakdown } from '../shared/types';
import CardHelp from '../components/CardHelp.vue';
import ViewDataButton from '../components/ViewDataButton.vue';
import ChartDataDialog from '../components/ChartDataDialog.vue';
import { BREAKDOWN_FILTER_KEYS, queryString } from '../dashboard-data';
import { buildHeatmapGrid } from '../chart-logic';
import { PERIOD_WORDS } from '../format';
import ActivityHeatmap from './ActivityHeatmap.vue';

const props = defineProps<{ data: Breakdown }>();
const route = useRoute();
const heatTableOpen = ref(false);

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
</script>

<template>
  <section class="panel activity-card tone-coral" aria-labelledby="arrival-title">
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

    <ChartDataDialog
      v-if="heatTableOpen"
      title="Activity by hour"
      :file-name="`arrival-heatmap-${data.period}`"
      :headers="heatHeaders"
      :rows="heatRows"
      @close="heatTableOpen = false"
    />
  </section>
</template>

<style scoped>
.activity-card {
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
</style>
