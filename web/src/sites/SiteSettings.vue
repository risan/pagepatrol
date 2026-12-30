<script lang="ts">
// Shared by all dialogs: a dialog can be closed and opened again while its change is still on its way.
let lastChange: Promise<unknown> = Promise.resolve();
</script>

<script setup lang="ts">
import { computed, nextTick, onMounted, ref } from 'vue';
import { api, errorText } from '../api';
import type { Site } from '../shared/types';
import { publicOrigin, reloadWorkspace } from '../workspace';

const props = defineProps<{ site: Site }>();
const emit = defineEmits<{ saved: [] }>();
// What the owner touched here is what gets sent, even when it looks the same as the last known state:
// that state can be old, and another tab may have changed the rest.
const editedName = ref<string>();
const editedPopular = ref<boolean>();
const editedPublicStats = ref<boolean>();
const editedUptime = ref<boolean>();
const editedUptimeAddress = ref<string>();
const name = computed({
  get: () => editedName.value ?? props.site.name,
  set: (value) => {
    editedName.value = value;
  },
});
const popular = computed({
  get: () => editedPopular.value ?? props.site.popular === 1,
  set: (value) => {
    editedPopular.value = value;
  },
});
const publicStats = computed({
  get: () => editedPublicStats.value ?? props.site.public_stats === 1,
  set: (value) => {
    editedPublicStats.value = value;
  },
});
const uptime = computed({
  get: () => editedUptime.value ?? props.site.uptime === 1,
  set: (value) => {
    editedUptime.value = value;
  },
});
const uptimeAddress = computed({
  get: () => editedUptimeAddress.value ?? props.site.uptime_address,
  set: (value) => {
    editedUptimeAddress.value = value;
  },
});
const removing = ref(false);
const typedDomain = ref('');
const busy = ref(false);
const ready = ref(false);
const error = ref('');
const popularUrl = `${publicOrigin()}/api/v1/popular?site=${encodeURIComponent(props.site.id)}`;
const publicPageUrl = `${publicOrigin()}/public/${encodeURIComponent(props.site.id)}`;

/** The tracker on the site reads the parameter and remembers the choice in this browser. */
function ownVisitsUrl(host: string, choice: 'ignore' | 'count'): string {
  return `https://${host}/?pagepatrol=${choice}`;
}

/** Shows only settings that the server just confirmed. */
async function load(): Promise<void> {
  ready.value = false;
  await lastChange;
  await reloadWorkspace();
  // An edit from before this read would hide what the server has.
  editedName.value = undefined;
  editedPopular.value = undefined;
  editedPublicStats.value = undefined;
  editedUptime.value = undefined;
  editedUptimeAddress.value = undefined;
  ready.value = true;
}

async function retry(): Promise<void> {
  error.value = '';
  try {
    await load();
  } catch (cause) {
    error.value = errorText(cause);
  }
}

const nameInput = ref<HTMLInputElement>();

// The dialog cannot focus the field itself, because it is not there when it opens.
onMounted(async () => {
  await retry();
  await nextTick();

  // Not away from the tabs, which also open these settings.
  if (!document.activeElement?.closest('[role="tablist"]')) {
    nameInput.value?.focus();
  }
});

async function send(method: 'PATCH' | 'DELETE', body: object): Promise<void> {
  if (busy.value) {
    return;
  }

  busy.value = true;
  error.value = '';
  const change = api('/dashboard/api/sites', { method, json: { id: props.site.id, ...body } });
  lastChange = change.catch(() => {});
  try {
    await change;
    await load();
    emit('saved');
  } catch (cause) {
    // The change can be saved even though its answer was lost, so read the settings again.
    await retry();
    error.value = errorText(cause);
  } finally {
    busy.value = false;
  }
}

async function save() {
  const edits = [editedName, editedPopular, editedPublicStats, editedUptime, editedUptimeAddress];

  if (edits.every(({ value }) => value === undefined)) {
    emit('saved');
    return;
  }

  await send('PATCH', {
    name: editedName.value,
    popular: editedPopular.value,
    public_stats: editedPublicStats.value,
    uptime: editedUptime.value,
    // Without the checks its field is hidden, so nobody could correct a wrong one. An empty one is right: it can take a secret away.
    uptime_address: uptime.value || !editedUptimeAddress.value ? editedUptimeAddress.value : undefined,
  });
}

async function remove() {
  await send('DELETE', { domain: typedDomain.value });
}
</script>

<template>
  <p v-if="!ready && !error" role="status">Reading the current settings…</p>
  <fieldset v-if="ready" class="contents" :disabled="busy">
    <form class="form" @submit.prevent="save">
      <label
        >Name <input ref="nameInput" v-model.trim="name" type="text" maxlength="64" autocomplete="off" required
      /></label>
      <label class="switch">
        <input v-model="uptime" type="checkbox" />
        <span>
          Check that this site is up
          <small>Once a minute. You get an email when it is down, and one when it is up again.</small>
        </span>
      </label>
      <label v-if="uptime">
        Address to check
        <input
          v-model.trim="uptimeAddress"
          type="text"
          maxlength="500"
          autocomplete="off"
          autocapitalize="off"
          spellcheck="false"
          placeholder="The home page, or a path such as /health"
        />
      </label>
      <label class="switch">
        <input v-model="publicStats" type="checkbox" />
        <span>
          Public statistics page
          <small>
            Anyone with the address can then see this site’s views, visitors, likes, top pages, traffic sources,
            countries, and devices. Cities, campaigns, and clicks stay private.
          </small>
        </span>
      </label>
      <a
        v-if="site.public_stats && publicStats"
        class="address"
        :href="publicPageUrl"
        target="_blank"
        rel="noopener noreferrer"
        >{{ publicPageUrl }}</a
      >
      <label class="switch">
        <input v-model="popular" type="checkbox" />
        <span>
          Public list of popular pages
          <small>
            Anyone can then read this site’s page IDs with their views and likes, for example to show popular posts.
          </small>
        </span>
      </label>
      <a v-if="site.popular && popular" class="address" :href="popularUrl" target="_blank" rel="noopener noreferrer">{{
        popularUrl
      }}</a>
      <button class="btn btn-primary" type="submit">Save</button>
    </form>

    <div class="own-visits">
      <p>Your own visits in this browser. Use the address that your site opens on:</p>
      <p v-for="host in ['', 'www.'].map((prefix) => prefix + site.domain.replace(/^www\./i, ''))" :key="host">
        {{ host }}:
        <a
          :href="ownVisitsUrl(host, 'ignore')"
          target="_blank"
          rel="noopener noreferrer"
          :aria-label="`Ignore my visits on ${host}`"
          >ignore</a
        >
        or
        <a
          :href="ownVisitsUrl(host, 'count')"
          target="_blank"
          rel="noopener noreferrer"
          :aria-label="`Count my visits on ${host}`"
          >count</a
        >
      </p>
    </div>

    <div v-if="!removing" class="danger">
      <button class="btn btn-danger" type="button" @click="removing = true">Remove site…</button>
    </div>
    <form v-else class="form danger" @submit.prevent="remove">
      <p>
        PagePatrol stops counting <strong>{{ site.domain }}</strong> and hides its reports. The data stays: adding the
        domain again brings everything back. Its errors stay in the list as an app.
      </p>
      <label>
        Type {{ site.domain }} to confirm
        <input v-model.trim="typedDomain" type="text" autocomplete="off" autocapitalize="off" spellcheck="false" />
      </label>
      <button
        class="btn btn-danger"
        type="submit"
        :disabled="!typedDomain || typedDomain.toLowerCase() !== site.domain.toLowerCase()"
      >
        Remove site
      </button>
    </form>
  </fieldset>
  <p v-if="error" role="alert">{{ error }}</p>
  <button v-if="error && !ready" class="btn" type="button" @click="retry">Try again</button>
</template>

<style scoped>
.form {
  display: grid;
  gap: 12px;
}
.form .btn {
  justify-self: end;
}
.form .switch {
  grid-template-columns: auto minmax(0, 1fr);
  gap: 8px;
}
.switch input {
  width: 15px;
  min-height: 0;
  height: 15px;
  margin-top: 2px;
  accent-color: var(--accent);
}
.switch small {
  display: block;
  margin-top: 2px;
  color: var(--muted);
  font-size: 12px;
  font-weight: 400;
}
.address {
  overflow-wrap: anywhere;
  color: var(--accent);
  font-size: 12px;
}
.own-visits {
  margin-top: 14px;
  color: var(--muted);
  font-size: 12px;
}
.own-visits a {
  color: var(--accent);
  text-decoration: underline;
}
.danger {
  margin-top: 16px;
  padding-top: 14px;
  border-top: 1px solid var(--line);
  font-size: 12px;
}
</style>
