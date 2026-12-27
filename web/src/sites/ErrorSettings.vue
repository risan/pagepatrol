<script setup lang="ts">
import { computed, reactive, ref } from 'vue';
import { api, errorText } from '../api';
import ConfirmDialog from '../components/ConfirmDialog.vue';
import type { IssueList, ListedProject, Project } from '../errors/types';
import { patchProject, reloadWorkspace } from '../workspace';
import { environmentNames, projectChanges, projectForm } from './project-form';

const props = defineProps<{ project: ListedProject; isApp: boolean }>();
const emit = defineEmits<{ saved: [] }>();

// What the form showed first. Another tab can change the project meanwhile, and only the edits here may be sent.
const saved = { ...props.project };
const form = reactive(projectForm(saved));
const caps = [
  { key: 'daily_item_cap', label: 'Events per day' },
  { key: 'daily_new_issue_cap', label: 'New issues per day' },
  { key: 'max_issues', label: 'Stored issues' },
] as const;
const busy = ref(false);
const error = ref('');
const deleting = ref(false);
const knownEnvironments = ref<string[]>([]);
// A misspelled name would stop the emails without a sign.
const unknown = computed(() =>
  knownEnvironments.value.length
    ? environmentNames(form.environments).filter((name) => !knownEnvironments.value.includes(name))
    : [],
);

async function loadEnvironments(): Promise<void> {
  const params = new URLSearchParams({ project_id: String(saved.id), limit: '1' });

  try {
    knownEnvironments.value = (await api<IssueList>(`/dashboard/api/errors/issues?${params}`)).environments;
  } catch {
    // The names are only a hint. The settings work without them.
  }
}

async function save(): Promise<void> {
  const changes = projectChanges(form, saved);
  busy.value = true;
  error.value = '';

  try {
    if (Object.keys(changes).length) {
      const project = await api<Project>(`/dashboard/api/errors/projects/${saved.id}`, {
        method: 'PATCH',
        json: changes,
      });
      patchProject(saved.id, project);
    }

    emit('saved');
  } catch (cause) {
    error.value = errorText(cause);
  } finally {
    busy.value = false;
  }
}

/** The server deletes a part in each request, so that a large project does not stop the others. */
async function deleteProject(): Promise<void> {
  for (let done = false; !done;) {
    ({ done } = await api<{ done: boolean }>(`/dashboard/api/errors/projects/${saved.id}`, { method: 'DELETE' }));
  }

  emit('saved');
  await reloadWorkspace();
}

void loadEnvironments();
</script>

<template>
  <form @submit.prevent="save">
    <label>
      {{ isApp ? 'Name' : 'Name in error emails' }}
      <input v-model.trim="form.name" maxlength="100" autocomplete="off" required />
    </label>
    <label v-if="isApp">
      Address (optional)
      <input
        v-model.trim="form.address"
        autocomplete="off"
        autocapitalize="off"
        spellcheck="false"
        placeholder="api.example.com"
      />
    </label>
    <div>
      <label>
        Send emails for these environments
        <input v-model="form.environments" maxlength="2100" autocomplete="off" placeholder="All environments" />
      </label>
      <p class="hint">
        Separate the names with commas.
        <template v-if="knownEnvironments.length">Seen so far: {{ knownEnvironments.join(', ') }}.</template>
      </p>
      <p v-if="unknown.length" class="hint warning" role="status">
        Not seen so far: {{ unknown.join(', ') }}. Check the spelling.
      </p>
    </div>
    <fieldset>
      <legend>Limits</legend>
      <label v-for="{ key, label } in caps" :key="key">
        {{ label }}
        <input v-model.number="form[key]" type="number" min="1" max="1000000" required />
      </label>
    </fieldset>
    <p v-if="error" role="alert">{{ error }}</p>
    <button class="btn btn-primary" type="submit" :disabled="busy">Save</button>
  </form>
  <div class="danger">
    <button class="btn btn-danger" type="button" :disabled="busy" @click="deleting = true">
      {{ isApp ? 'Delete app…' : 'Delete all errors…' }}
    </button>
  </div>
  <ConfirmDialog
    v-if="deleting"
    :title="isApp ? `Delete ${saved.name}?` : `Stop tracking errors on ${saved.name}?`"
    text="All its issues, jobs and source maps are deleted, and its key stops working. This cannot be undone."
    action="Delete"
    :run="deleteProject"
    @close="deleting = false"
  />
</template>

<style scoped>
form {
  display: grid;
  gap: 12px;
}
form > .btn {
  justify-self: end;
}
fieldset {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  align-items: end;
  gap: 10px;
}
legend {
  margin-bottom: 6px;
  color: var(--muted);
  font-size: 12px;
}
.hint {
  margin-top: 5px;
  color: var(--muted);
  font-size: 12px;
}
.warning {
  color: #865006;
}
.danger {
  margin-top: 16px;
  padding-top: 14px;
  border-top: 1px solid var(--line);
}
</style>
