<script setup lang="ts">
import { computed, ref, watch } from 'vue';
import { useRoute } from 'vue-router';
import { GlobeIcon, MegaphoneIcon, WaypointsIcon } from '@lucide/vue';
import type { Breakdown, QualityGroup } from '../shared/types';
import { CHANNEL_LABELS } from '../shared/channels';
import { formatDuration, formatPercent } from '../format';
import { pickFilters } from './saved-filters';
import SourceQuality from './SourceQuality.vue';
import SourceTools from './SourceTools.vue';
import GridDataDialog from '../components/GridDataDialog.vue';
import ViewDataButton from '../components/ViewDataButton.vue';
import CardHelp from '../components/CardHelp.vue';
import AnalyticsGrid from '../components/AnalyticsGrid.vue';
import RowActions from './RowActions.vue';
import type { GridColumn, GridSort } from '../components/data-grid';
import { viewsChangeColumn } from './views-change';

type ChannelRow = Breakdown['channels'][number];
type ReferrerRow = Breakdown['referrers'][number];
type CampaignRow = Breakdown['campaigns'][number];

const props = defineProps<{ data: Breakdown }>();
const emit = defineEmits<{ filter: [patch: Record<string, string | null>] }>();

const route = useRoute();
const expanded = ref<{ report: QualityGroup; search: string; sort: GridSort } | null>(null);
const quality = ref<QualityGroup | null>(null);
watch(
  () => route.fullPath,
  () => {
    quality.value = null;
  },
);
const tags = ['source', 'medium', 'campaign'] as const;

const filterState = computed(() => ({ ...pickFilters(route.query), page: props.data.page }));
const channelRows = computed(() => props.data.channels.filter((row) => row.channel !== 'internal'));
const channelEmpty = 'No external visits in this period.';
const referrerEmpty = 'No other website or app sent visitors in this period.';
const campaignEmpty = 'No tagged campaign visits in this period.';
const channelScope = 'Excludes internal navigation. Share is the percentage of direct and external page views.';
const referrerScope = computed(() =>
  props.data.referrers.length >= 20
    ? 'Top 20 referring websites and apps by views.'
    : 'Websites and apps that referred visitors to the site.',
);
const campaignScope = computed(() =>
  props.data.campaigns.length >= 10
    ? 'Top 10 campaigns by views from tagged links.'
    : 'Visits from links with campaign tracking tags.',
);

const changeColumn = viewsChangeColumn(() => props.data);

const channelColumns: GridColumn<ChannelRow>[] = [
  {
    id: 'channel',
    label: 'Channel',
    value: (row) => CHANNEL_LABELS[row.channel],
    searchValue: (row) => `${CHANNEL_LABELS[row.channel]} ${row.channel}`,
    width: 'minmax(10rem, 1fr)',
  },
  {
    id: 'views',
    label: 'Views',
    value: (row) => row.views,
    align: 'end',
    width: '4.5rem',
  },
  changeColumn,
  {
    id: 'share',
    format: formatPercent,
    label: 'Share',
    value: (row) => shareValue(row.views, props.data.summary.external_views),
    align: 'end',
    width: '4.5rem',
  },
  {
    id: 'visitors',
    label: 'Visitors',
    value: (row) => row.visitors,
    align: 'end',
    width: '4.5rem',
  },
  {
    id: 'time',
    format: formatDuration,
    label: 'Time',
    value: (row) => row.avg_engaged_seconds,
    align: 'end',
    width: '4.6rem',
  },
];

const referrerColumns: GridColumn<ReferrerRow>[] = [
  {
    id: 'name',
    label: 'Website or app',
    value: (row) => row.name,
    searchValue: (row) => `${row.name} ${CHANNEL_LABELS[row.channel]} ${row.channel}`,
    width: 'minmax(8.5rem, 1.5fr)',
  },
  {
    id: 'channel',
    label: 'Channel',
    value: (row) => CHANNEL_LABELS[row.channel],
    width: 'minmax(5rem, 0.9fr)',
  },
  {
    id: 'views',
    label: 'Views',
    value: (row) => row.views,
    align: 'end',
    width: 'minmax(3.5rem, 0.6fr)',
  },
  changeColumn,
];

const campaignColumns: GridColumn<CampaignRow>[] = [
  {
    id: 'source',
    label: 'Source',
    labelOnPhone: true,
    value: (row) => row.source,
    searchValue: campaignSearchValue,
    width: 'minmax(6rem, 1fr)',
  },
  {
    id: 'medium',
    label: 'Medium',
    value: (row) => row.medium,
    searchValue: campaignSearchValue,
    width: 'minmax(6rem, 1fr)',
  },
  {
    id: 'campaign',
    label: 'Campaign',
    value: (row) => row.campaign,
    searchValue: campaignSearchValue,
    width: 'minmax(8rem, 1.3fr)',
  },
  {
    id: 'views',
    label: 'Views',
    value: (row) => row.views,
    align: 'end',
    width: 'minmax(3.5rem, 0.6fr)',
  },
  changeColumn,
];

const viewsSort: GridSort[] = [{ id: 'views', desc: true }];

function shareValue(part: number, whole: number): number {
  return whole > 0 ? (part / whole) * 100 : 0;
}

function campaignSearchValue(row: CampaignRow): string {
  return [row.source, row.medium, row.campaign].filter(Boolean).join(' ');
}
</script>

<template>
  <div class="view-grid">
    <section class="panel list-card tone-yellow" aria-labelledby="channels-heading">
      <h2 id="channels-heading" class="section-title"><WaypointsIcon aria-hidden="true" />Channels</h2>
      <AnalyticsGrid
        :rows="channelRows"
        :columns="channelColumns"
        :initial-sort="viewsSort"
        :row-fill="(row) => row.views"
        label="channels"
        :empty-text="channelEmpty"
      >
        <template #leading><SourceTools @filter="emit('filter', $event)" @quality="quality = 'channels'" /></template>
        <template #actions="{ search, sort }">
          <CardHelp title="Channels" :text="channelScope" />
          <ViewDataButton @click="expanded = { report: 'channels', search, sort }" />
        </template>
        <template #cell-channel="{ row }">
          <span class="list-value">{{ CHANNEL_LABELS[row.channel] }}</span>
          <RowActions
            kind="channel"
            :value="row.channel"
            :label="CHANNEL_LABELS[row.channel]"
            :filters="filterState"
            @filter="emit('filter', $event)"
          />
        </template>
      </AnalyticsGrid>
    </section>

    <section class="panel list-card tone-yellow" aria-labelledby="referrers-heading">
      <h2 id="referrers-heading" class="section-title"><GlobeIcon aria-hidden="true" />Websites &amp; apps</h2>
      <AnalyticsGrid
        :rows="data.referrers"
        :columns="referrerColumns"
        :initial-sort="viewsSort"
        :row-fill="(row) => row.views"
        label="referrers"
        :empty-text="referrerEmpty"
      >
        <template #leading><SourceTools @filter="emit('filter', $event)" @quality="quality = 'referrers'" /></template>
        <template #actions="{ search, sort }">
          <CardHelp title="Websites and apps" :text="referrerScope" />
          <ViewDataButton @click="expanded = { report: 'referrers', search, sort }" />
        </template>
        <template #cell-name="{ row }">
          <span class="list-value">{{ row.name }}</span>
          <RowActions
            kind="referrer"
            :value="row.name"
            :channel="row.channel"
            :label="row.name"
            :filters="filterState"
            @filter="emit('filter', $event)"
          />
        </template>
        <template #cell-channel="{ row }">{{ CHANNEL_LABELS[row.channel] }}</template>
      </AnalyticsGrid>
    </section>

    <section class="panel list-card tone-yellow wide" aria-labelledby="campaigns-heading">
      <h2 id="campaigns-heading" class="section-title"><MegaphoneIcon aria-hidden="true" />Campaigns</h2>
      <AnalyticsGrid
        :rows="data.campaigns"
        :columns="campaignColumns"
        :initial-sort="viewsSort"
        :row-fill="(row) => row.views"
        label="campaigns"
        :empty-text="campaignEmpty"
      >
        <template v-for="tag in tags" :key="tag" #[`cell-${tag}`]="{ row }">
          <button
            class="tag"
            v-if="row[tag]"
            type="button"
            :aria-label="'Filter UTM ' + tag + ' by ' + row[tag]"
            @click="emit('filter', { ['utm_' + tag]: row[tag] })"
          >
            {{ row[tag] }}
          </button>
          <span v-else>—</span>
        </template>
        <template #empty>
          <p class="campaign-empty">
            Add tracking tags to links you share, for example
            <code>?utm_source=newsletter&amp;utm_medium=email&amp;utm_campaign=weekly-update</code>. Visits from those
            links will appear here.
          </p>
        </template>
        <template #leading
          ><SourceTools campaigns @filter="emit('filter', $event)" @quality="quality = 'campaigns'"
        /></template>
        <template #actions="{ search, sort }">
          <CardHelp title="Campaigns" :text="campaignScope" />
          <ViewDataButton @click="expanded = { report: 'campaigns', search, sort }" />
        </template>
      </AnalyticsGrid>
    </section>

    <SourceQuality
      v-if="quality"
      :as-of="data.generated_at"
      :group="quality"
      :offset="data.tz_offset"
      @close="quality = null"
    />
    <GridDataDialog
      v-if="expanded?.report === 'channels'"
      title="Channels"
      :file-name="'channels-' + data.period"
      :rows="channelRows"
      :columns="channelColumns"
      :scope="channelScope"
      :empty="channelEmpty"
      :sort="expanded.sort"
      :search="expanded.search"
      @close="expanded = null"
    />
    <GridDataDialog
      v-else-if="expanded?.report === 'referrers'"
      title="Websites &amp; apps"
      :file-name="'referrers-' + data.period"
      :rows="data.referrers"
      :columns="referrerColumns"
      :scope="referrerScope"
      :empty="referrerEmpty"
      :sort="expanded.sort"
      :search="expanded.search"
      @close="expanded = null"
    />
    <GridDataDialog
      v-else-if="expanded?.report === 'campaigns'"
      title="Campaigns"
      :file-name="'campaigns-' + data.period"
      :rows="data.campaigns"
      :columns="campaignColumns"
      :scope="campaignScope"
      :empty="campaignEmpty"
      :sort="expanded.sort"
      :search="expanded.search"
      @close="expanded = null"
    />
  </div>
</template>

<style scoped>
.view-grid :deep(.analytics-grid-tools) {
  justify-content: flex-start;
}
.view-grid :deep(.analytics-grid-search) {
  flex: 1 0 8rem;
  max-width: 14rem;
}
.view-grid :deep(.quality-tools) {
  margin-right: auto;
}
.tag {
  text-align: left;
  color: var(--accent);
  cursor: pointer;
  overflow-wrap: anywhere;
}
.tag:hover {
  text-decoration: underline;
}
.campaign-empty {
  margin: 0;
  padding: 0.75rem;
  border: 1px dashed var(--line-strong);
  border-radius: 5px;
  background: color-mix(in srgb, var(--canvas) 70%, var(--panel));
  color: var(--muted);
  font-size: 0.79rem;
  line-height: 1.5;
}

.campaign-empty code {
  padding: 0.08rem 0.2rem;
  border-radius: 3px;
  background: var(--accent-wash);
  color: var(--ink);
  font-family: var(--mono);
  font-size: 0.7rem;
  overflow-wrap: anywhere;
}
</style>
