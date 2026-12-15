import { beforeMount } from '@playwright/experimental-ct-vue/hooks';
import { createPinia, setActivePinia } from 'pinia';
import { createMemoryHistory, createRouter } from 'vue-router';
import '../src/styles/main.css';
import '../src/styles/workspace.css';
import { VueQueryPlugin, QueryClient } from '@tanstack/vue-query';

beforeMount(async ({ app }) => {
  const pinia = createPinia();
  setActivePinia(pinia);
  app.use(pinia);
  app.use(VueQueryPlugin,{queryClient:new QueryClient()});

  const router = createRouter({
    history: createMemoryHistory(),
    routes: [
      { path: '/', name: 'overview', component: { template: '<div />' } },
      { path: '/overview', redirect: '/' },
      { path: '/leaderboard', name: 'leaderboard', component: { template: '<div />' } },
      { path: '/teams', name: 'teams', component: { template: '<div />' } },
      { path: '/teams/manage', name: 'team-form', component: { template: '<div />' } },
      { path: '/teams/:teamName', name: 'team-detail', component: { template: '<div />' } },
      { path: '/repositories', name: 'repositories', component: { template: '<div />' } },
      { path: '/repositories/detail', name: 'repository-detail', component: { template: '<div />' } },
      { path: '/methodology', name: 'methodology', component: { template: '<div />' } },
      { path: '/carbon-challenge', name: 'carbon-challenge', component: { template: '<div />' } },
      { path: '/login', name: 'login', component: { template: '<div />' } },
      { path: '/register', name: 'register', component: { template: '<div />' } }
    ]
  });
  app.use(router);
  await router.isReady();
});
