<script setup lang="ts">
import { computed, ref } from 'vue';
import { api, ApiError, errorText } from '../api';
import ConfirmDialog from '../components/ConfirmDialog.vue';
import CopyButton from '../components/CopyButton.vue';
import CopyExample from '../components/CopyExample.vue';
import ReportDialog from '../components/ReportDialog.vue';
import TabList from '../components/TabList.vue';
import type { ChangedProject } from '../errors/types';
import { latestClient, patchProject, reloadWorkspace, type Entry } from '../workspace';
import { buildCode, errorClientCode, exportClientCode, pageViewsCode, trackingTag, uploadMapsCode } from './setup-code';

const props = defineProps<{ entry: Entry }>();
const emit = defineEmits<{ close: [] }>();

type Tab = 'views' | 'errors' | 'maps';
const tab = ref<Tab>(props.entry.site ? 'views' : 'errors');
const tabs = computed(() => [
  ...(props.entry.site ? [{ key: 'views' as Tab, label: 'Page views' }] : []),
  { key: 'errors' as Tab, label: 'Errors' },
  ...(props.entry.project ? [{ key: 'maps' as Tab, label: 'Source maps' }] : []),
]);
const project = computed(() => props.entry.project);
const keyVisible = ref(false);
const busy = ref(false);
const error = ref('');
/** Only in the answer that made it, so the dialog must not close by accident now. */
const newToken = ref('');
const confirming = ref<'key' | 'rotate-token' | 'revoke-token'>();

const confirmations = {
  key: {
    title: 'Replace the key?',
    text: 'Apps with the old key stop reporting errors within a minute. Then put the new key in them.',
    action: 'Replace key',
    run: replaceKey,
  },
  'rotate-token': {
    title: 'Replace the upload token?',
    text: 'Builds with the old token can no longer upload source maps.',
    action: 'Replace token',
    run: () => makeToken('rotate_upload_token'),
  },
  'revoke-token': {
    title: 'Remove the upload token?',
    text: 'Builds can then no longer upload source maps.',
    action: 'Remove token',
    run: removeToken,
  },
};

async function change(json: object): Promise<ChangedProject> {
  const answer = await api<ChangedProject>(`/dashboard/api/errors/projects/${project.value!.id}`, {
    method: 'PATCH',
    json,
  });
  const { upload_token: _, ...fields } = answer;
  patchProject(answer.id, fields);

  return answer;
}

async function replaceKey(): Promise<void> {
  await change({ rotate_key: true });
}

async function makeToken(action: 'create_upload_token' | 'rotate_upload_token'): Promise<void> {
  newToken.value = (await change({ [action]: true })).upload_token ?? '';
}

async function removeToken(): Promise<void> {
  if ((await change({ revoke_upload_token: true })).has_upload_token !== false) {
    throw new Error('The upload token still works. Try again.');
  }

  newToken.value = '';
}

async function run(action: () => Promise<void>): Promise<void> {
  busy.value = true;
  error.value = '';

  try {
    await action();
  } catch (cause) {
    error.value = errorText(cause);
  } finally {
    busy.value = false;
  }
}

function createToken(): Promise<void> {
  return run(async () => {
    try {
      await makeToken('create_upload_token');
    } catch (cause) {
      // Another tab made a token since this list was read.
      if (cause instanceof ApiError && cause.status === 409) {
        patchProject(project.value!.id, { has_upload_token: true });
      }

      throw cause;
    }
  });
}

function trackErrors(): Promise<void> {
  return run(async () => {
    try {
      await api('/dashboard/api/errors/projects', { method: 'POST', json: { site_id: props.entry.site!.id } });
    } catch (cause) {
      // The website got its project since this list was read. Then it only has to be shown.
      if (!(cause instanceof ApiError && cause.status === 409)) {
        throw cause;
      }
    }

    await reloadWorkspace();
  });
}
</script>

<template>
  <ReportDialog :title="`Set up ${entry.name}`" wide :locked="busy || !!newToken" @close="emit('close')">
    <TabList v-if="tabs.length > 1" id="setup" v-model="tab" panel="setup-panel" label="What to set up" :tabs="tabs" />
    <div id="setup-panel" class="setup" :role="tabs.length > 1 ? 'tabpanel' : undefined" :aria-label="entry.name">
      <template v-if="tab === 'views' && entry.site">
        <p class="muted">Paste this tag into the &lt;head&gt; of your website.</p>
        <CopyExample title="Tracking script" language="xml" :code="trackingTag(entry.site.id)" />
        <CopyExample title="Page views and likes (optional)" language="javascript" :code="pageViewsCode" />
      </template>

      <template v-else-if="tab === 'errors' && !project">
        <p class="muted">Errors are not tracked on this website yet.</p>
        <div>
          <button class="btn btn-primary" type="button" :disabled="busy" @click="trackErrors">Track errors</button>
        </div>
      </template>

      <template v-else-if="tab === 'errors' && project">
        <p v-if="project.client_outdated" class="notice">
          This app uses version {{ project.client }} of the error client. Version {{ latestClient }} is out.
        </p>
        <p class="muted">
          Write the error client into your app from the source folder of PagePatrol. Then start it with the code below,
          before your own code.
        </p>
        <CopyExample title="Add the error client" :code="exportClientCode()" />
        <CopyExample title="Start the error client" language="javascript" :code="errorClientCode(project.public_key)" />
        <div class="key">
          <label>
            Key
            <input readonly :type="keyVisible ? 'text' : 'password'" autocomplete="off" :value="project.public_key" />
          </label>
          <button class="btn" type="button" @click="keyVisible = !keyVisible">
            {{ keyVisible ? 'Hide' : 'Show' }}
          </button>
          <CopyButton :text="project.public_key" what="key" />
          <button class="btn" type="button" @click="confirming = 'key'">Replace…</button>
        </div>
        <p class="muted">
          The key reads nothing, so it can be in the code of a website. Whoever has it can send errors and job reports.
        </p>
      </template>

      <template v-else-if="project">
        <p class="muted">
          With source maps, a stack trace shows your own files and lines, not the built ones. Your production build
          uploads them and then deletes them, so they never become public.
        </p>
        <div v-if="newToken" class="new-token">
          <p role="status"><strong>Copy the token now.</strong> PagePatrol cannot show it again.</p>
          <div class="key">
            <label>
              Upload token
              <input readonly :value="newToken" @focus="($event.target as HTMLInputElement).select()" />
            </label>
            <CopyButton :text="newToken" what="upload token" />
          </div>
          <p class="muted">
            Save it as the secret <code>PAGEPATROL_UPLOAD_TOKEN</code> of your production build only. Keep it out of the
            repository.
          </p>
          <div class="actions">
            <button class="btn btn-primary" type="button" @click="newToken = ''">I saved the token</button>
          </div>
        </div>
        <div v-else class="token">
          <p>
            <strong>Upload token</strong>
            <span class="muted">{{
              project.has_upload_token
                ? 'Active. It can only add source maps for this app.'
                : 'Your build needs one to upload source maps.'
            }}</span>
          </p>
          <template v-if="project.has_upload_token">
            <button class="btn" type="button" :disabled="busy" @click="confirming = 'rotate-token'">Replace…</button>
            <button class="btn btn-danger" type="button" :disabled="busy" @click="confirming = 'revoke-token'">
              Remove…
            </button>
          </template>
          <button v-else class="btn btn-primary" type="button" :disabled="busy" @click="createToken">
            Create token
          </button>
        </div>
        <CopyExample title="Production build" :code="buildCode" />
        <CopyExample title="upload-maps.mjs" language="javascript" :code="uploadMapsCode" />
        <p class="muted">
          In Cloudflare Workers Builds, call <code>await publishMaps('dist')</code> in upload-maps.mjs instead. It
          uploads only in a build of <code>main</code>, and deletes the maps in every build.
        </p>
      </template>
      <p v-if="error" role="alert">{{ error }}</p>
    </div>
    <ConfirmDialog v-if="confirming" v-bind="confirmations[confirming]" @close="confirming = undefined" />
  </ReportDialog>
</template>

<style scoped>
.setup {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 14px;
}
[role='tablist'] + .setup {
  margin-top: 14px;
}
.muted {
  font-size: 12px;
}
.key,
.token {
  display: flex;
  align-items: flex-end;
  flex-wrap: wrap;
  gap: 7px;
}
.key label {
  flex: 1 1 14rem;
}
.key input {
  font-family: var(--mono);
  font-weight: 400;
}
.key :deep(.btn) {
  min-height: 36px;
}
.token {
  align-items: center;
}
.token p {
  display: grid;
  flex: 1 1 14rem;
  font-size: 12px;
}
.new-token {
  display: grid;
  gap: 10px;
  padding: 12px;
  border: 1px solid var(--accent);
  border-radius: 8px;
  background: var(--accent-wash);
}
.actions {
  display: flex;
  justify-content: flex-end;
}
.notice {
  padding: 9px 12px;
  border: 1px solid #ecd9ae;
  border-radius: 6px;
  background: #fdf8ec;
  color: #704605;
  font-size: 12px;
}
</style>
