<script setup lang="ts">
import { computed, ref } from 'vue';
import { api, errorText } from '../api';
import CopyExample from '../components/CopyExample.vue';
import ReportDialog from '../components/ReportDialog.vue';
import TabList from '../components/TabList.vue';
import type { Project } from '../errors/types';
import type { Site } from '../shared/types';
import { addProject, sites } from '../workspace';
import { normalizeDomain } from './domain';
import { trackingTag } from './setup-code';

const emit = defineEmits<{ close: []; added: [id: string] }>();
const kind = ref<'website' | 'app'>('website');
const kinds = [
  { key: 'website' as const, label: 'Website' },
  { key: 'app' as const, label: 'App' },
];
const domain = ref('');
const siteName = ref('');
const appName = ref('');
const address = ref('');
const busy = ref(false);
const error = ref('');
const trackedDomain = computed(() => normalizeDomain(domain.value));

async function addSite(): Promise<string> {
  const { site } = await api<{ site: Site }>('/dashboard/api/sites', {
    method: 'POST',
    json: { domain: domain.value, name: siteName.value },
  });
  sites.value = [...sites.value.filter(({ id }) => id !== site.id), site];

  return site.id;
}

async function addApp(): Promise<string> {
  const project = await api<Project>('/dashboard/api/errors/projects', {
    method: 'POST',
    json: { name: appName.value, address: address.value },
  });
  addProject(project);

  return `app:${project.id}`;
}

async function add(): Promise<void> {
  busy.value = true;
  error.value = '';

  try {
    emit('added', await (kind.value === 'website' ? addSite() : addApp()));
  } catch (cause) {
    error.value = errorText(cause);
  } finally {
    busy.value = false;
  }
}
</script>

<template>
  <ReportDialog title="Add a site or an app" wide :locked="busy" @close="emit('close')">
    <TabList id="add" v-model="kind" panel="add-panel" label="What to add" :tabs="kinds" />
    <form id="add-panel" role="tabpanel" :aria-labelledby="`add-${kind}`" @submit.prevent="add">
      <template v-if="kind === 'website'">
        <p class="muted">PagePatrol counts its page views and catches its errors.</p>
        <label>
          Domain
          <input
            v-model.trim="domain"
            name="domain"
            autocomplete="off"
            autocapitalize="off"
            spellcheck="false"
            placeholder="example.com"
            required
          />
        </label>
        <label>
          Name (optional)
          <input v-model.trim="siteName" name="name" maxlength="64" autocomplete="off" placeholder="My blog" />
        </label>
        <p class="muted">Page views are accepted only from this domain, with or without www.</p>
      </template>
      <template v-else>
        <p class="muted">
          For a server, a script or another program without a website. It only reports errors and jobs.
        </p>
        <label>
          Name
          <input
            v-model.trim="appName"
            name="name"
            maxlength="100"
            autocomplete="off"
            placeholder="Backup script"
            required
          />
        </label>
        <label>
          Address (optional)
          <input
            v-model.trim="address"
            name="address"
            autocomplete="off"
            autocapitalize="off"
            spellcheck="false"
            placeholder="api.example.com"
          />
        </label>
      </template>
      <p v-if="error" role="alert">{{ error }}</p>
      <button class="btn btn-primary" type="submit" :disabled="busy">
        {{ busy ? 'Adding…' : kind === 'website' ? 'Add website' : 'Add app' }}
      </button>
    </form>
    <CopyExample
      v-if="kind === 'website'"
      class="mt-4"
      title="Tracking script preview"
      language="xml"
      :code="trackingTag(trackedDomain ?? 'example.com')"
      :disabled="!trackedDomain"
    />
  </ReportDialog>
</template>

<style scoped>
form {
  display: grid;
  gap: 12px;
  margin-top: 12px;
}
.muted {
  font-size: 12px;
}
form .btn {
  justify-self: end;
}
</style>
