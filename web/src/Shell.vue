<script setup lang="ts">
import { computed, ref } from 'vue';
import { RouterLink, RouterView, useRoute, useRouter } from 'vue-router';
import { LogOutIcon, RefreshCwIcon } from '@lucide/vue';
import { api, errorText } from './api';
import { siteQuery } from './dashboard-data';
import SiteSelect from './SiteSelect.vue';
import { ALL_SITES } from './shared/all-sites';
import { entries, entryOfQuery, errorScope, loadWorkspace, sites, trafficQuery } from './workspace';

const route = useRoute();
const router = useRouter();
const ready = ref(false);
const loadError = ref('');
const logoutError = ref('');
const content = ref<HTMLElement>();

const links = [
  { name: 'traffic', label: 'Traffic', pages: ['traffic'] },
  { name: 'errors', label: 'Errors', pages: ['errors', 'issue'] },
  { name: 'jobs', label: 'Jobs', pages: ['jobs'] },
  { name: 'sites', label: 'Sites', pages: ['sites', 'assistants'] },
];

const onErrorPages = computed(() => route.name === 'errors' || route.name === 'issue');
const hasPicker = computed(
  () => ready.value && entries.value.length > 0 && (route.name === 'traffic' || onErrorPages.value),
);
// Only Traffic needs two websites for a report over all of them.
const allLabel = computed(() => {
  const { length } = onErrorPages.value ? entries.value : sites.value;

  return length > 1 ? `${length} ${onErrorPages.value ? 'sites and apps' : 'sites'}` : null;
});
const picked = computed(() => {
  if (route.name !== 'traffic') {
    const scope = errorScope(route.query);

    return scope === ALL_SITES ? ALL_SITES : scope.id;
  }

  const query = trafficQuery(route.query);

  return query.site === ALL_SITES ? ALL_SITES : (entryOfQuery(query)?.id ?? null);
});

/** An app without a website only has errors. */
function pick(id: string): void {
  const name = onErrorPages.value || id.startsWith('app:') ? 'errors' : 'traffic';
  void router.push({ name, query: siteQuery(route.query, id) });
}

async function load(): Promise<void> {
  loadError.value = '';

  try {
    await loadWorkspace();
    ready.value = true;
  } catch (error) {
    loadError.value = errorText(error);
  }
}

async function logOut(): Promise<void> {
  try {
    await api('/dashboard/api/logout', { method: 'POST' });
    await router.push({ name: 'login' });
  } catch (error) {
    logoutError.value = `You are still logged in. ${errorText(error)}`;
  }
}

void load();
</script>

<template>
  <!-- A change of the address would go through the router, so the click only moves the focus. -->
  <a class="skip-link" href="#content" @click.prevent="content?.focus()">Skip to content</a>
  <header class="topbar">
    <div class="topbar-inner">
      <RouterLink class="brand" :to="{ name: 'traffic', query: route.query }" aria-label="PagePatrol, traffic">
        <img class="brand-mark" src="/patrol.svg" alt="" />
        <span class="brand-label">PagePatrol</span>
      </RouterLink>

      <div v-if="hasPicker" class="site-select-wrap">
        <SiteSelect :entries="entries" :all-label="allLabel" :model-value="picked" @select="pick" />
      </div>

      <!-- The pages put their period and the live count here. -->
      <div id="topbar-period" class="contents" />

      <div class="topbar-actions">
        <div id="topbar-live" class="contents" />
        <nav class="topbar-nav" aria-label="Pages">
          <RouterLink
            v-for="link in links"
            :key="link.name"
            class="nav-link"
            :to="{ name: link.name, query: route.query }"
            :aria-current="link.pages.includes(String(route.name)) ? 'page' : undefined"
          >
            {{ link.label }}
          </RouterLink>
        </nav>
        <button class="sign-out" type="button" aria-label="Log out" title="Log out" @click="logOut">
          <LogOutIcon class="icon-16" aria-hidden="true" /><span>Log out</span>
        </button>
      </div>
    </div>
  </header>

  <main id="content" ref="content" class="app-main" tabindex="-1">
    <div v-if="logoutError" class="error-panel mb-3" role="alert">
      <p>{{ logoutError }}</p>
    </div>
    <div v-if="loadError" class="error-panel" role="alert">
      <p>{{ loadError }}</p>
      <div><button class="btn" type="button" @click="load">Try again</button></div>
    </div>
    <div v-else-if="!ready" class="loading-state" role="status" aria-live="polite">
      <RefreshCwIcon class="loading-spinner icon-19" aria-hidden="true" />
      <span>Loading dashboard…</span>
    </div>
    <!-- Each issue gets its own page, so that nothing of the last one stays. -->
    <RouterView v-else :key="String(route.params.id)" />
  </main>
</template>
