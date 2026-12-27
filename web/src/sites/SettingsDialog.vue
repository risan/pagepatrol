<script setup lang="ts">
import { ref } from 'vue';
import ReportDialog from '../components/ReportDialog.vue';
import TabList from '../components/TabList.vue';
import type { Entry } from '../workspace';
import ErrorSettings from './ErrorSettings.vue';
import SiteSettings from './SiteSettings.vue';

const props = defineProps<{ entry: Entry }>();
const emit = defineEmits<{ close: [] }>();
const tab = ref<'website' | 'errors'>(props.entry.site ? 'website' : 'errors');
const tabs = [
  { key: 'website' as const, label: 'Website' },
  { key: 'errors' as const, label: 'Errors' },
];
</script>

<template>
  <ReportDialog title="Settings" :description="entry.site?.domain ?? entry.name" @close="emit('close')">
    <TabList
      v-if="entry.site && entry.project"
      id="settings"
      v-model="tab"
      class="mb-4"
      panel="settings-panel"
      label="Settings"
      :tabs="tabs"
    />
    <div id="settings-panel">
      <SiteSettings v-if="tab === 'website' && entry.site" :site="entry.site" @saved="emit('close')" />
      <ErrorSettings v-else-if="entry.project" :project="entry.project" :is-app="!entry.site" @saved="emit('close')" />
    </div>
  </ReportDialog>
</template>
