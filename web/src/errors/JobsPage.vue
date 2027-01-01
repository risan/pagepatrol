<script setup lang="ts">
import { computed, ref } from 'vue';
import { AlarmClockIcon, RefreshCwIcon, Trash2Icon, TriangleAlertIcon } from '@lucide/vue';
import { api } from '../api';
import AnalyticsGrid from '../components/AnalyticsGrid.vue';
import CodeExample from '../components/CodeExample.vue';
import ConfirmDialog from '../components/ConfirmDialog.vue';
import type { GridColumn } from '../components/data-grid';
import Tip from '../components/Tip.vue';
import { elapsedLabel } from '../dashboard-data';
import { formatTime } from '../format';
import { useResource } from '../resource';
import { interval } from './triage';
import type { Job } from './types';

const { data, error, loading, kept, refresh, change } = useResource<{ jobs: Job[] }>(
  () => '/dashboard/api/errors/jobs',
);
const deleting = ref<Job>();

/** In the order of the column: the last one comes first. */
const STATES = ['Not watched', 'On time', 'Late'];

const columns: GridColumn<Job>[] = [
  { id: 'name', label: 'Job', value: (job) => job.name, width: 'minmax(7rem, 1.6fr)' },
  { id: 'project', label: 'Site or app', value: (job) => job.project_name, width: 'minmax(6.5rem, 1.2fr)' },
  {
    id: 'every',
    label: 'Runs',
    value: (job) => job.every,
    format: (minutes) => interval(minutes as number),
    searchValue: (job) => interval(job.every),
    width: 'minmax(5.5rem, 0.9fr)',
  },
  {
    id: 'last',
    label: 'Last good run',
    value: (job) => job.last_at,
    searchValue: () => '',
    width: 'minmax(6.5rem, 0.9fr)',
  },
  {
    id: 'state',
    label: 'State',
    value: (job) => STATES.indexOf(stateOf(job)),
    searchValue: stateOf,
    width: 'minmax(5rem, 0.7fr)',
  },
  { id: 'actions', label: 'Actions', value: () => '', sortable: false, align: 'end', width: '4rem' },
];

function stateOf({ late, watched }: Job) {
  if (late) {
    return 'Late';
  }

  // A server of an older version does not tell it.
  return watched === false ? 'Not watched' : 'On time';
}

const late = computed(() => data.value?.jobs.filter((job) => job.late).length ?? 0);

const example = `import { checkIn } from './vendor/pagepatrol/index.js';

// After each good run, with the number of minutes between two runs.
await checkIn('nightly backup', 24 * 60);`;

async function stopWatching({ project_id, name }: Job): Promise<void> {
  await api(`/dashboard/api/errors/jobs?${new URLSearchParams({ project_id: String(project_id), name })}`, {
    method: 'DELETE',
  });
  // At once: the same name can come back with the next run, and the old row would remove that one.
  change({ jobs: data.value!.jobs.filter((job) => job.project_id !== project_id || job.name !== name) });
  void refresh();
}

function ago(time: number): string {
  return elapsedLabel(Date.now() - time);
}
</script>

<template>
  <div v-if="error && !data" class="error-panel" role="alert">
    <p>{{ error }}</p>
    <div><button class="btn" type="button" @click="refresh">Try again</button></div>
  </div>
  <div v-else-if="!data" class="loading-state" role="status">
    <RefreshCwIcon class="loading-spinner icon-19" aria-hidden="true" />
    <span>Loading jobs…</span>
  </div>
  <section v-else class="panel jobs" aria-labelledby="jobs-title">
    <header>
      <h1 id="jobs-title" class="section-title"><AlarmClockIcon aria-hidden="true" />Scheduled jobs</h1>
      <button class="btn refresh-button" type="button" :disabled="loading" @click="refresh">
        <RefreshCwIcon class="icon-14" :class="{ 'loading-spinner': loading }" aria-hidden="true" />Refresh
      </button>
    </header>
    <p v-if="error" class="jobs-error" role="alert">{{ error }}</p>
    <template v-if="data.jobs.length">
      <p class="muted">
        A job tells PagePatrol after each good run. You get an email when it is late.
        <strong v-if="late" class="count">{{ late }} late now.</strong>
      </p>
      <AnalyticsGrid
        :rows="data.jobs"
        :columns="columns"
        :initial-sort="[{ id: 'state', desc: true }]"
        label="Jobs"
        empty-text="No jobs."
        keep-page
      >
        <template #cell-name="{ row }">
          <strong>{{ row.name }}</strong>
        </template>
        <template #cell-last="{ row }">
          <span :title="formatTime(row.last_at)">{{ ago(row.last_at) }}</span>
        </template>
        <template #cell-state="{ row }">
          <span v-if="row.late" class="late" :title="`Late since ${formatTime(row.due_at)}`">
            <TriangleAlertIcon :size="14" aria-hidden="true" />Late
          </span>
          <span
            v-else
            :class="row.watched === false ? 'muted' : 'on-time'"
            :title="row.watched === false ? 'This environment sends no emails' : undefined"
            >{{ stateOf(row) }}</span
          >
        </template>
        <template #cell-actions="{ row }">
          <Tip text="Stop watching">
            <button
              class="site-icon-button"
              type="button"
              :aria-label="`Stop watching ${row.name}`"
              :disabled="kept"
              @click="deleting = row"
            >
              <Trash2Icon class="size-[17px]" aria-hidden="true" />
            </button>
          </Tip>
        </template>
      </AnalyticsGrid>
    </template>
    <div v-else class="empty">
      <h2 class="message-title">No jobs yet</h2>
      <p class="message-copy">
        PagePatrol can email you when a backup, a cron job or another task does not run. Report each good run with the
        error client, and the job appears here.
      </p>
      <CodeExample :code="example" language="javascript" label="Example of a job that reports its run" />
    </div>
    <ConfirmDialog
      v-if="deleting"
      title="Stop watching this job?"
      :text="`${deleting.name} comes back when the app reports it again.`"
      action="Stop watching"
      :run="() => stopWatching(deleting!)"
      @close="deleting = undefined"
    />
  </section>
</template>

<style scoped>
.jobs {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 0.8rem;
  font-size: 12px;
}
header {
  display: flex;
  align-items: center;
  justify-content: space-between;
}
.late,
.on-time {
  display: flex;
  align-items: center;
  gap: 5px;
  font-weight: 600;
}
.late,
.count,
.jobs-error {
  color: var(--red);
}
.on-time {
  color: var(--green);
}
.empty {
  display: grid;
  grid-template-columns: minmax(0, 36rem);
  justify-content: center;
  gap: 10px;
  padding: 28px 0;
  text-align: center;
}
.empty pre {
  text-align: left;
}
</style>
