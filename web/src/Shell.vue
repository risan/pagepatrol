<script setup lang="ts">
import { computed, ref } from 'vue';
import { RouterLink, RouterView, useRoute, useRouter } from 'vue-router';
import {
  ActivityIcon,
  AlarmClockIcon,
  BugIcon,
  ChartSplineIcon,
  LogOutIcon,
  PanelsTopLeftIcon,
  RefreshCwIcon,
} from '@lucide/vue';
import { api, errorText } from './api';
import { siteQuery } from './dashboard-data';
import SiteSelect from './SiteSelect.vue';
import { ALL_SITES } from './shared/all-sites';
import { trafficViews, viewOf, viewParams } from './traffic/views';
import { entries, entryOfQuery, errorScope, loadWorkspace, sites, trafficQuery } from './workspace';

const route = useRoute();
const router = useRouter();
const ready = ref(false);
const loadError = ref('');
const logoutError = ref('');
const content = ref<HTMLElement>();

const errorsLink = { name: 'errors', label: 'Errors', icon: BugIcon, pages: ['errors', 'issue'] };
/** These are about all sites and apps, whatever the picker says. */
const generalLinks = [
  { name: 'uptime', label: 'Uptime', icon: ActivityIcon, pages: ['uptime'] },
  { name: 'jobs', label: 'Jobs', icon: AlarmClockIcon, pages: ['jobs'] },
  { name: 'sites', label: 'Sites', icon: PanelsTopLeftIcon, pages: ['sites', 'assistants'] },
];
const phoneLinks = [
  { name: 'traffic', label: 'Traffic', icon: ChartSplineIcon, pages: ['traffic'] },
  errorsLink,
  ...generalLinks,
];

const onTraffic = computed(() => route.name === 'traffic');
const onErrorPages = computed(() => route.name === 'errors' || route.name === 'issue');
const view = computed(() => (onTraffic.value ? viewOf(route.params).key : null));
// Only Traffic needs two websites for a report over all of them.
const allLabel = computed(() => {
  const { length } = onTraffic.value ? sites.value : entries.value;

  return length > 1 ? `${length} ${onTraffic.value ? 'sites' : 'sites and apps'}` : null;
});
const picked = computed(() => {
  if (!onTraffic.value) {
    const scope = errorScope(route.query);

    return scope === ALL_SITES ? ALL_SITES : scope.id;
  }

  const query = trafficQuery(route.query);

  return query.site === ALL_SITES ? ALL_SITES : (entryOfQuery(query)?.id ?? null);
});

/** An app without a website only has errors. */
function pick(id: string): void {
  const name = onErrorPages.value || id.startsWith('app:') ? 'errors' : 'traffic';
  const params = name === 'traffic' ? viewParams(view.value ?? 'overview') : {};
  void router.push({ name, params, query: siteQuery(route.query, id) });
}

function isCurrent(link: { pages: string[] }): 'page' | undefined {
  return link.pages.includes(String(route.name)) ? 'page' : undefined;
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
  <div class="shell">
    <header class="sidebar">
      <RouterLink class="brand" :to="{ name: 'traffic', query: route.query }" aria-label="PagePatrol, traffic">
        <img class="brand-mark" src="/patrol.svg" alt="" />
        <span class="brand-label">PagePatrol</span>
      </RouterLink>

      <div v-if="ready && entries.length" class="site-select-wrap">
        <SiteSelect :entries="entries" :all-label="allLabel" :model-value="picked" @select="pick" />
      </div>

      <nav class="side-nav" aria-label="Pages">
        <p id="traffic-pages" class="side-heading">Traffic</p>
        <ul aria-labelledby="traffic-pages">
          <li v-for="item in trafficViews" :key="item.key">
            <RouterLink
              class="nav-link"
              :to="{ name: 'traffic', params: viewParams(item.key), query: route.query }"
              :aria-current="view === item.key ? 'page' : undefined"
            >
              <component :is="item.icon" aria-hidden="true" />{{ item.label }}
            </RouterLink>
          </li>
        </ul>
        <ul v-for="(links, group) in [[errorsLink], generalLinks]" :key="group">
          <li v-for="link in links" :key="link.name">
            <RouterLink class="nav-link" :to="{ name: link.name, query: route.query }" :aria-current="isCurrent(link)">
              <component :is="link.icon" aria-hidden="true" />{{ link.label }}
            </RouterLink>
          </li>
        </ul>
      </nav>

      <div class="watch">
        <img src="/patch-head.webp" alt="" width="332" height="216" />
        <!-- The traffic report puts its live count here. -->
        <div id="live-count"><span v-if="!onTraffic" class="on-patrol">On patrol</span></div>
      </div>
      <button class="sign-out" type="button" aria-label="Log out" title="Log out" @click="logOut">
        <LogOutIcon class="icon-16" aria-hidden="true" /><span>Log out</span>
      </button>
    </header>

    <main id="content" ref="content" class="app-main" tabindex="-1">
      <nav v-if="view" class="view-tabs" aria-label="Traffic pages">
        <RouterLink
          v-for="item in trafficViews"
          :key="item.key"
          :to="{ name: 'traffic', params: viewParams(item.key), query: route.query }"
          :aria-current="view === item.key ? 'page' : undefined"
          >{{ item.label }}</RouterLink
        >
      </nav>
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

    <nav class="phone-nav" aria-label="Sections">
      <RouterLink
        v-for="link in phoneLinks"
        :key="link.name"
        :to="{ name: link.name, query: route.query }"
        :aria-current="isCurrent(link)"
      >
        <component :is="link.icon" aria-hidden="true" />{{ link.label }}
      </RouterLink>
    </nav>
  </div>
</template>
