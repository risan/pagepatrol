<script setup lang="ts">
import { computed, nextTick, ref, watch } from 'vue';
import { RouterLink, useRoute, useRouter } from 'vue-router';
import { ArrowLeftIcon, ChevronLeftIcon, ChevronRightIcon, ListIcon, RefreshCwIcon, Trash2Icon } from '@lucide/vue';
import { api, errorText } from '../api';
import ConfirmDialog from '../components/ConfirmDialog.vue';
import CopyButton from '../components/CopyButton.vue';
import { elapsedLabel, patchQuery } from '../dashboard-data';
import { formatNumber, formatTime } from '../format';
import { useResource } from '../resource';
import { entryOfProject, publicUrl } from '../workspace';
import DailyChart from './DailyChart.vue';
import EventSample from './EventSample.vue';
import { NO_FILTERS } from './filters';
import IgnoreMenu from './IgnoreMenu.vue';
import LevelTag from './LevelTag.vue';
import { fixLabel, fixRef, fixUrl, issuePrompt, issueTitle, statusText, type StatusChange } from './triage';
import type { IssueDetails } from './types';

const props = defineProps<{ id: string }>();
const route = useRoute();
const router = useRouter();
const path = `/dashboard/api/errors/issues/${props.id}`;
const { data, error, kept, refresh, change: showChange, forget } = useResource<IssueDetails>(() => path);
const issue = computed(() => data.value?.issue);
const sampleIndex = ref(0);
const sample = computed(() => data.value?.samples[sampleIndex.value]);

// A newer event moves the others, and the one on the screen must stay.
watch(data, (next, old) => {
  const shown = old?.samples[sampleIndex.value];
  const index = next?.samples.findIndex(({ slot, ts }) => slot === shown?.slot && ts === shown?.ts) ?? -1;

  sampleIndex.value = Math.max(index, 0);
});

const list = computed(() => ({ name: 'errors', query: route.query }));

watch(
  issue,
  (shown) => {
    // Without the issue yet, the title must not stay the one of the issue before.
    document.title = `${shown ? `${issueTitle(shown)}: ${shown.message}` : `Issue ${props.id}`} · PagePatrol`;
  },
  { immediate: true },
);

const busy = ref(false);
const locked = computed(() => busy.value || kept.value);
const changeError = ref('');
const deleting = ref(false);

function patchIssue(changes: Partial<IssueDetails['issue']>): void {
  showChange({ ...data.value!, issue: { ...issue.value!, ...changes } });
}

async function changeStatus(change: StatusChange): Promise<void> {
  busy.value = true;
  changeError.value = '';

  try {
    const { ok: _, ...updated } = await api<{ ok: true } & Partial<IssueDetails['issue']>>(path, {
      method: 'PATCH',
      json: change,
    });
    patchIssue(updated);
  } catch (cause) {
    changeError.value = errorText(cause);
  } finally {
    busy.value = false;
  }
}

async function deleteIssue(): Promise<void> {
  await api(path, { method: 'DELETE' });
  forget();
  await router.replace(list.value);
}

const editingFix = ref(false);
const fix = ref('');
const fixError = ref('');
const fixInput = ref<HTMLInputElement>();

function editFix(): void {
  fix.value = issue.value?.fix_ref ?? '';
  fixError.value = '';
  editingFix.value = true;
  void nextTick(() => fixInput.value?.focus());
}

async function saveFix(): Promise<void> {
  busy.value = true;
  fixError.value = '';

  try {
    const reference = fixRef(fix.value);
    await api(path, { method: 'PATCH', json: { fix_ref: reference } });
    patchIssue({ fix_ref: reference });
    editingFix.value = false;
  } catch (cause) {
    fixError.value = errorText(cause);
  } finally {
    busy.value = false;
  }
}

/** All issues of a release, which belongs to one project. */
function releaseLink(release: string) {
  const site = entryOfProject(issue.value!.project_id)?.id ?? null;

  return { name: 'errors', query: patchQuery(route.query, { ...NO_FILTERS, site, status: 'all', release }) };
}

const times = computed(() =>
  issue.value
    ? [
        { label: 'First seen', time: issue.value.first_seen },
        { label: 'Last seen', time: issue.value.last_seen },
        { label: 'Came back', time: issue.value.regressed_at },
        { label: 'Ignore ended', time: issue.value.ignore_ended_at },
        { label: 'Growing', time: issue.value.grown_at },
      ].flatMap(({ label, time }) => (time ? [{ label, time }] : []))
    : [],
);
const releases = computed(() => {
  const { first_release: first, last_release: last } = issue.value ?? {};

  return [
    { label: 'Latest release', release: last },
    { label: 'First release', release: first === last ? null : first },
  ].flatMap(({ label, release }) => (release ? [{ label, release }] : []));
});
</script>

<template>
  <div class="issue-top">
    <nav aria-label="Breadcrumb" class="crumbs">
      <RouterLink :to="list"><ArrowLeftIcon :size="15" aria-hidden="true" />Errors</RouterLink>
      <template v-if="issue">
        <span aria-hidden="true">/</span>
        <span class="crumb-project">{{ issue.project_name }}</span>
        <span aria-hidden="true">/</span>
        <span class="crumb-id">#{{ issue.id }}</span>
      </template>
    </nav>
    <CopyButton
      v-if="issue && publicUrl"
      label="Copy for AI"
      what="a prompt that asks your assistant to look into this issue"
      :text="issuePrompt(issue.id, sampleIndex, sample?.ts)"
    />
  </div>

  <div v-if="error" class="error-panel" role="alert">
    <p>{{ error }}</p>
    <div><button class="btn" type="button" @click="refresh">Try again</button></div>
  </div>
  <div v-else-if="!data || !issue" class="loading-state" role="status">
    <RefreshCwIcon class="loading-spinner icon-19" aria-hidden="true" />
    <span>Loading the issue…</span>
  </div>
  <div v-else class="dashboard-stack">
    <header class="panel">
      <div class="issue-heading">
        <h1>{{ issueTitle(issue) }}</h1>
        <LevelTag :level="issue.level" />
        <span class="status" :data-status="issue.status">{{ statusText(issue) }}</span>
        <div class="issue-actions">
          <template v-if="issue.status !== 'resolved'">
            <button
              class="btn btn-primary"
              type="button"
              :disabled="locked"
              @click="changeStatus({ status: 'resolved' })"
            >
              Resolve
            </button>
            <button
              v-if="issue.has_releases"
              class="btn"
              type="button"
              title="For a fix that is not live yet: events from the releases known now do not reopen the issue"
              :disabled="locked"
              @click="changeStatus({ status: 'resolved', next_release: true })"
            >
              Resolve in next release
            </button>
          </template>
          <button
            v-if="issue.status !== 'open'"
            class="btn"
            type="button"
            :disabled="locked"
            @click="changeStatus({ status: 'open' })"
          >
            Reopen
          </button>
          <IgnoreMenu v-if="issue.status !== 'ignored'" :disabled="locked" @change="changeStatus" />
          <button
            class="btn btn-danger"
            type="button"
            aria-label="Delete issue"
            title="Delete issue"
            :disabled="locked"
            @click="deleting = true"
          >
            <Trash2Icon :size="15" aria-hidden="true" />
          </button>
        </div>
      </div>
      <p class="message">{{ issue.message }}</p>
      <p v-if="changeError" class="change-error" role="alert">{{ changeError }}</p>
    </header>

    <div class="issue-grid">
      <div class="dashboard-stack">
        <div class="sample-head">
          <h2 class="section-title">Event</h2>
          <div v-if="data.samples.length > 1" class="sample-steps">
            <span class="muted" role="status">{{ sampleIndex + 1 }} of {{ data.samples.length }}, newest first</span>
            <button
              class="tool-button"
              type="button"
              aria-label="Newer event"
              :disabled="sampleIndex === 0"
              @click="sampleIndex--"
            >
              <ChevronLeftIcon :size="16" aria-hidden="true" />
            </button>
            <button
              class="tool-button"
              type="button"
              aria-label="Older event"
              :disabled="sampleIndex === data.samples.length - 1"
              @click="sampleIndex++"
            >
              <ChevronRightIcon :size="16" aria-hidden="true" />
            </button>
          </div>
        </div>
        <EventSample
          v-if="sample"
          :key="`${sample.slot}:${sample.ts}`"
          :sample="sample"
          :project-id="issue.project_id"
        />
        <div v-else class="message-panel">
          <p class="message-copy">The events were counted, but the details of none of them are stored.</p>
        </div>
      </div>

      <aside class="dashboard-stack">
        <section class="panel" aria-labelledby="overview-title">
          <h2 id="overview-title" class="section-title"><ListIcon aria-hidden="true" />Overview</h2>
          <dl class="overview">
            <div>
              <dt>Events</dt>
              <dd>{{ formatNumber(issue.count) }}</dd>
            </div>
            <div v-if="issue.visits">
              <dt title="How many times a page was opened in which this happened">Page visits</dt>
              <dd>
                {{ formatNumber(issue.visits) }}
                <small v-if="issue.visits_since && issue.visits_since > issue.first_seen"
                  >since {{ formatTime(issue.visits_since) }}</small
                >
              </dd>
            </div>
            <div v-for="{ label, time } in times" :key="label">
              <dt>{{ label }}</dt>
              <dd>
                {{ elapsedLabel(Date.now() - time) }}
                <small>{{ formatTime(time) }}</small>
              </dd>
            </div>
            <div v-if="issue.environments.length">
              <dt>Seen in</dt>
              <dd>{{ issue.environments.join(', ') }}</dd>
            </div>
            <div v-for="{ label, release } in releases" :key="label">
              <dt>{{ label }}</dt>
              <dd>
                <RouterLink class="mono-link" title="All issues of this release" :to="releaseLink(release)">{{
                  release
                }}</RouterLink>
              </dd>
            </div>
            <div v-if="!editingFix">
              <dt>Fix</dt>
              <dd class="fix">
                <template v-if="issue.fix_ref">
                  <a
                    v-if="fixUrl(issue.fix_ref)"
                    class="mono-link"
                    :href="fixUrl(issue.fix_ref)!"
                    target="_blank"
                    rel="noopener noreferrer"
                    >{{ fixLabel(issue.fix_ref) }}</a
                  >
                  <code v-else>{{ fixLabel(issue.fix_ref) }}</code>
                </template>
                <button
                  class="text-button"
                  type="button"
                  :aria-label="issue.fix_ref ? 'Edit the linked fix' : 'Link a fix'"
                  :disabled="kept"
                  @click="editFix"
                >
                  {{ issue.fix_ref ? 'Edit' : 'Link a fix' }}
                </button>
              </dd>
            </div>
          </dl>
          <form v-if="editingFix" class="fix-form" @submit.prevent="saveFix" @keydown.esc="editingFix = false">
            <label>
              Pull request or commit
              <input ref="fixInput" v-model="fix" maxlength="300" placeholder="GitHub address or owner/repo#123" />
            </label>
            <p v-if="fixError" class="change-error" role="alert">{{ fixError }}</p>
            <div class="flex justify-end gap-2">
              <button class="btn" type="button" :disabled="busy" @click="editingFix = false">Cancel</button>
              <button class="btn btn-primary" type="submit" :disabled="busy">Save</button>
            </div>
          </form>
          <details class="fingerprint">
            <summary>Fingerprint</summary>
            <code>{{ issue.fingerprint }}</code>
          </details>
        </section>
        <DailyChart
          title="Last 30 days"
          help="Events of this issue, by day in UTC."
          :daily="data.daily"
          :today="data.today"
          :days="30"
        />
      </aside>
    </div>

    <ConfirmDialog
      v-if="deleting"
      title="Delete this issue?"
      text="Its events are deleted too. When the error happens again, it comes back as a new issue."
      action="Delete issue"
      :run="deleteIssue"
      @close="deleting = false"
    />
  </div>
</template>

<style scoped>
.issue-top {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  min-height: 30px;
  margin-bottom: 12px;
}
.crumbs {
  display: flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
  color: var(--muted);
  font-size: 13px;
}
.crumbs a {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  font-weight: 600;
  text-decoration: none;
}
.crumbs a:hover {
  color: var(--accent);
}
.crumb-project {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.crumb-id {
  color: var(--ink);
  font-weight: 600;
}
.issue-heading {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 6px 10px;
}
.issue-heading h1 {
  margin: 0;
  min-width: 0;
  font-size: 18px;
  font-weight: 650;
  letter-spacing: -0.02em;
  overflow-wrap: anywhere;
}
.status {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  color: var(--muted);
  font-size: 12px;
  font-weight: 600;
  overflow-wrap: anywhere;
}
.status::before {
  content: '';
  flex: none;
  width: 8px;
  height: 8px;
  border-radius: 50%;
  background: var(--line-strong);
}
.status[data-status='open']::before {
  background: #d9822b;
}
.status[data-status='resolved']::before {
  background: #22a06b;
}
.issue-actions {
  display: flex;
  flex-wrap: wrap;
  gap: 7px;
  margin-left: auto;
}
.message {
  max-width: 110ch;
  margin-top: 8px;
  color: var(--muted);
  font-family: var(--mono);
  font-size: 13px;
  overflow-wrap: anywhere;
  white-space: pre-wrap;
}
.change-error {
  margin-top: 8px;
  color: var(--red);
  font-size: 12px;
}
.issue-grid {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 12px;
  align-items: start;
}
.dashboard-stack {
  grid-template-columns: minmax(0, 1fr);
}
.sample-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  min-height: 28px;
  margin-bottom: -4px;
}
.sample-steps {
  display: flex;
  align-items: center;
  gap: 6px;
  font-size: 12px;
}
.overview {
  margin-top: 8px;
  font-size: 12px;
}
.overview > div {
  display: flex;
  justify-content: space-between;
  gap: 14px;
  padding: 6px 0;
  border-bottom: 1px solid var(--line);
}
.overview dt {
  flex: none;
  color: var(--muted);
}
.overview dd {
  min-width: 0;
  font-weight: 600;
  text-align: right;
  overflow-wrap: anywhere;
}
.overview small {
  display: block;
  color: var(--muted);
  font-size: 11.5px;
  font-weight: 400;
}
.mono-link {
  color: var(--accent);
  font-family: var(--mono);
  text-decoration: none;
}
.mono-link:hover {
  text-decoration: underline;
}
.fix {
  display: flex;
  flex-wrap: wrap;
  justify-content: flex-end;
  gap: 4px 10px;
}
.text-button {
  color: var(--accent);
  font-weight: 600;
  cursor: pointer;
}
.fix-form {
  display: grid;
  gap: 8px;
  padding: 10px 0;
  border-bottom: 1px solid var(--line);
  font-size: 12px;
}
.fix-form label {
  display: grid;
  gap: 5px;
  font-weight: 600;
}
.fix-form input {
  width: 100%;
  min-height: 34px;
  padding: 6px 9px;
  border: 1px solid var(--line-strong);
  border-radius: 6px;
  font-weight: 400;
}
.fingerprint {
  margin-top: 10px;
  font-size: 12px;
}
.fingerprint summary {
  color: var(--muted);
  cursor: pointer;
}
.fingerprint code {
  display: block;
  margin-top: 6px;
  color: var(--muted);
  overflow-wrap: anywhere;
}
@media (min-width: 1180px) {
  .issue-grid {
    grid-template-columns: minmax(0, 1fr) 21rem;
  }
}
@media (max-width: 680px) {
  .issue-actions {
    flex-basis: 100%;
    margin-left: 0;
  }
}
</style>
