import { createRouter, createWebHistory } from 'vue-router';
import { onLoggedOut } from './api';
import { normalizedDashboardQuery } from './dashboard-data';
import { clearWorkspace } from './workspace';

export const router = createRouter({
  history: createWebHistory(),
  routes: [
    {
      path: '/dashboard',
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

router.beforeEach((to) => {
  const query = to.name === 'traffic' ? normalizedDashboardQuery(to.query) : null;

  return query ? { path: to.path, query, hash: to.hash, replace: true } : true;
});

router.afterEach((to) => {
  if (to.name === 'login') {
    clearWorkspace();
  }
});

// Several requests can fail at the same moment, and only the first one knows the page to come back to.
onLoggedOut(() => {
  const { name, fullPath } = router.currentRoute.value;

  if (name !== 'login') {
    void router.push({ name: 'login', query: { next: fullPath } });
  }
});
