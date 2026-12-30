<script setup lang="ts">
import { computed, ref } from 'vue';
import { useRoute } from 'vue-router';
import type { Breakdown, PageBreakdown } from '../shared/types';
import { canShowLikes as likesAvailable } from '../chart-logic';
import { countOf, formatDuration, formatNumber, formatPercent, formatRate } from '../format';
import { pickFilters } from './saved-filters';
import GridDataDialog from '../components/GridDataDialog.vue';
import ViewDataButton from '../components/ViewDataButton.vue';
import CardHelp from '../components/CardHelp.vue';
import AnalyticsGrid from '../components/AnalyticsGrid.vue';
import MissingPages from './MissingPages.vue';
import PageTransitions from './PageTransitions.vue';
import RowActions from './RowActions.vue';
import TabList from '../components/TabList.vue';
import type { GridColumn, GridSort } from '../components/data-grid';
import { viewsChangeColumn } from './views-change';

type PageMode = 'all' | 'entry' | 'exit';
type ExitRow = Breakdown['exits'][number];

const props = defineProps<{ data: Breakdown }>();
const emit = defineEmits<{ filter: [patch: Record<string, string | null>] }>();

const route = useRoute();
const expanded = ref<{ search: string; sort: GridSort } | null>(null);
const pageMode = ref<PageMode>('all');

const pageTabs: { key: PageMode; label: string }[] = [
  { key: 'all', label: 'All pages' },
  { key: 'entry', label: 'Entry pages' },
  { key: 'exit', label: 'Exit pages' },
];

const filterState = computed(() => ({ ...pickFilters(route.query), page: props.data.page }));
const pageRows = computed(() => (pageMode.value === 'all' ? props.data.pages : props.data.entry_pages));
const canShowLikes = computed(() => likesAvailable(route.query));
const pageEmpty = computed(() =>
  pageMode.value === 'entry' ? 'No visits began on a page in this period.' : 'No page views in this period.',
);
const exitEmpty = 'No estimated exits yet. Recent visits need 30 minutes of follow-up.';
const exitScope = computed(
  () =>
    `An exit means no further view for 30 minutes. The rate divides exits by views with a full 30-minute observation window within one UTC day. Daily visitor counts cover ${formatNumber(props.data.visitor_views)} of ${formatNumber(props.data.summary.views)} views.`,
);

const pageScope = computed(() => {
  if (pageMode.value === 'entry') {
    return props.data.entry_pages.length >= 50
      ? 'Top 50 by visits from direct and external traffic.'
      : 'Pages where a direct or external visit began.';
  }

  if (props.data.page) {
    return 'Only the selected page is included.';
  }

  return props.data.pages.length >= 50 ? 'Top 50 pages by views.' : 'All pages with recorded views.';
});

const changeColumn = viewsChangeColumn(() => props.data);

const pageColumns = computed<GridColumn<PageBreakdown>[]>(() => {
  const columns: GridColumn<PageBreakdown>[] = [
    {
      id: 'path',
      label: 'Page',
      value: (row) => row.path,
      searchValue: (row) => `${row.path} ${row.slug}`,
      width: 'minmax(10rem, 1fr)',
    },
    {
      id: 'visitors',
      label: 'Visitors',
      value: (row) => row.visitors,
      align: 'end',
      width: '4.5rem',
    },
    {
      id: 'views',
      label: 'Views',
      value: (row) => row.views,
      align: 'end',
      width: '4.5rem',
    },
  ];

  columns.push(changeColumn);

  columns.push(
    {
      id: 'time',
      format: formatDuration,
      label: 'Time',
      value: (row) => row.avg_engaged_seconds,
      align: 'end',
      width: '4.6rem',
    },
    {
      id: 'scroll',
      format: formatPercent,
      label: 'Scroll',
      value: (row) => row.avg_scroll_depth,
      align: 'end',
      width: '4.6rem',
    },
  );

  if (pageMode.value === 'all' && canShowLikes.value) {
    columns.push({
      id: 'likes',
      label: 'Likes',
      value: (row) => row.likes,
      align: 'end',
      width: '3.3rem',
    });
  }

  return columns;
});

const exitColumns: GridColumn<ExitRow>[] = [
  { id: 'path', label: 'Last page', value: (row) => row.path },
  { id: 'eligible', label: 'Eligible views', value: (row) => row.eligible_views, align: 'end', width: '9rem' },
  { id: 'exits', label: 'Estimated exits', value: (row) => row.exits, align: 'end', width: '10rem' },
  {
    id: 'rate',
    format: formatRate,
    label: 'Exit rate',
    value: (row) => row.exits / row.eligible_views,
    align: 'end',
    width: '7rem',
  },
];

const viewsSort: GridSort[] = [{ id: 'views', desc: true }];
const exitsSort: GridSort[] = [{ id: 'exits', desc: true }];
</script>

<template>
  <div class="view-grid">
    <section class="panel list-card tone-coral wide" aria-label="Page lists">
      <TabList id="page-tab" v-model="pageMode" panel="page-tabpanel" label="Page list" :tabs="pageTabs" />

      <div id="page-tabpanel" role="tabpanel" :aria-labelledby="`page-tab-${pageMode}`">
        <p v-if="pageMode === 'exit'" class="exit-total">{{ countOf(data.reader_totals.exits, 'estimated exit') }}</p>
        <AnalyticsGrid
          v-if="pageMode === 'exit'"
          :rows="data.exits"
          :columns="exitColumns"
          :initial-sort="exitsSort"
          :row-fill="(row) => row.exits"
          label="exit pages"
          :empty-text="exitEmpty"
        >
          <template #actions="{ search, sort }">
            <CardHelp title="Exit pages" :text="exitScope" />
            <ViewDataButton @click="expanded = { search, sort }" />
          </template>
        </AnalyticsGrid>
        <AnalyticsGrid
          v-else
          :scope="
            pageMode === 'entry' ? 'Direct and external visits' : pageRows.length >= 50 ? 'Top 50 by views' : undefined
          "
          :key="pageMode"
          :rows="pageRows"
          :columns="pageColumns"
          :initial-sort="viewsSort"
          :row-fill="(row) => row.views"
          label="pages"
          :empty-text="pageEmpty"
        >
          <template #actions="{ search, sort }">
            <CardHelp title="Pages" :text="pageScope" />
            <ViewDataButton @click="expanded = { search, sort }" />
          </template>
          <template #cell-path="{ row }">
            <span class="list-value">{{ row.path }}</span>
            <RowActions
              kind="page"
              :value="row.slug"
              :label="row.path"
              :filters="filterState"
              @filter="emit('filter', $event)"
            />
          </template>
        </AnalyticsGrid>
      </div>
    </section>

    <PageTransitions :data="data" />
    <MissingPages :data="data" />

    <GridDataDialog
      v-if="expanded && pageMode === 'exit'"
      title="Exit pages"
      :file-name="'exit-pages-' + data.period"
      :rows="data.exits"
      :columns="exitColumns"
      :scope="exitScope"
      :empty="exitEmpty"
      :sort="expanded.sort"
      :search="expanded.search"
      @close="expanded = null"
    />
    <GridDataDialog
      v-else-if="expanded"
      :title="pageMode === 'entry' ? 'Entry pages' : 'All pages'"
      :file-name="pageMode + '-pages-' + data.period"
      :rows="pageRows"
      :columns="pageColumns"
      :scope="pageScope"
      :empty="pageEmpty"
      :sort="expanded.sort"
      :search="expanded.search"
      @close="expanded = null"
    />
  </div>
</template>

<style scoped>
.exit-total {
  margin-bottom: 8px;
  font-size: 13px;
  font-weight: 600;
}
</style>
