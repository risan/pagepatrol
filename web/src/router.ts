import { createRouter, createWebHistory, START_LOCATION } from 'vue-router';
import { onLoggedOut } from './api';
import { normalizedDashboardQuery } from './dashboard-data';
import { forgetAnswers } from './resource';
import { clearWorkspace } from './workspace';

export const router = createRouter({
  history: createWebHistory(),
  routes: [
    {
      path: '/dashboard/:view(pages|engagement|sources|visitors|speed)?',
      name: 'traffic',
      component: () => import('./traffic/TrafficPage.vue'),
      meta: { title: 'Traffic' },
    },
    {
      path: '/dashboard/errors',
      name: 'errors',
      component: () => import('./errors/ErrorsPage.vue'),
      meta: { title: 'Errors' },
    },
    {
      path: '/dashboard/errors/:id(\\d+)',
      name: 'issue',
      props: true,
      component: () => import('./errors/IssuePage.vue'),
      meta: { title: 'Issue' },
    },
    {
      path: '/dashboard/uptime',
      name: 'uptime',
      component: () => import('./uptime/UptimePage.vue'),
      meta: { title: 'Uptime' },
    },
    {
      path: '/dashboard/jobs',
      name: 'jobs',
      component: () => import('./errors/JobsPage.vue'),
      meta: { title: 'Jobs' },
    },
    {
      path: '/dashboard/sites',
      name: 'sites',
      component: () => import('./sites/SitesPage.vue'),
      meta: { title: 'Sites' },
    },
    {
      path: '/dashboard/assistants',
      name: 'assistants',
      component: () => import('./sites/AssistantsPage.vue'),
      meta: { title: 'AI assistants' },
    },
    {
      path: '/dashboard/login',
      name: 'login',
      component: () => import('./LoginPage.vue'),
      meta: { title: 'Log in' },
    },
    { path: '/:pathMatch(.*)*', redirect: '/dashboard' },
  ],
  scrollBehavior: (to, from, saved) => saved ?? (to.path === from.path ? undefined : { top: 0 }),
});

// After an update of the server, an open tab asks for page files that are gone. The new page has the new ones.
const RELOADED = 'pagepatrol:reloaded';
let target: string | null = null;

function loadFully(): void {
  const address = target ?? router.currentRoute.value.fullPath;

  try {
    // Once for each address: a file that stays missing must not load the page again and again.
    if (sessionStorage.getItem(RELOADED) !== address) {
      sessionStorage.setItem(RELOADED, address);
      window.location.assign(address);
    }
  } catch {
    // Without storage it could go on forever, so the reader has to load the page.
  }
}

router.beforeEach((to) => {
  target = to.fullPath;
});
router.onError(() => {
  loadFully();
  target = null;
});
window.addEventListener('vite:preloadError', loadFully);

router.beforeEach((to) => {
  const query = to.name === 'traffic' ? normalizedDashboardQuery(to.query) : null;

  return query ? { path: to.path, query, hash: to.hash, replace: true } : true;
});

router.afterEach((to, from, failure) => {
  target = null;

  if (to.name === 'login') {
    clearWorkspace();
    forgetAnswers();
  }

  try {
    // Not for the load itself: a part of this page can still be missing, and must not load it again.
    if (!failure && from !== START_LOCATION && sessionStorage.getItem(RELOADED) === to.fullPath) {
      sessionStorage.removeItem(RELOADED);
    }
  } catch {
    // Blocked storage has nothing to remove.
  }
});

// Several requests can fail at the same moment, and only the first one knows the page to come back to.
onLoggedOut(() => {
  const { name, fullPath } = router.currentRoute.value;

  if (name !== 'login') {
    void router.push({ name: 'login', query: { next: fullPath } });
  }
});
