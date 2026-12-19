import { createRouter, createWebHistory, type RouteRecordRaw } from 'vue-router';
import { useTelemetryStore } from '@/stores/telemetry';

const routes: RouteRecordRaw[] = [
  {
    path: '/reports',
    name: 'reports',
    component: () => import('@/views/ReportsView.vue'),
    meta: { workspace: true, title: 'EcoScan — Reports', nav: 'reports' }
  },
  {
    path: '/administration',
    name: 'administration',
    component: () => import('@/views/AdministrationView.vue'),
    meta: { workspace: true, title: 'EcoScan — Administration', nav: 'administration' }
  },
  {
    path: '/governance',
    name: 'governance',
    component: () => import('@/views/GovernanceView.vue'),
    meta: { workspace: true, title: 'EcoScan — Governance', nav: 'governance' }
  },
  {
    path: '/sustainability',
    name: 'sustainability',
    component: () => import('@/views/SustainabilityView.vue'),
    meta: { workspace: true, title: 'EcoScan — Sustainability', nav: 'sustainability' }
  },
  {
    path: '/scans',
    name: 'scans',
    component: () => import('@/views/ScansView.vue'),
    meta: { workspace: true, title: 'EcoScan — Scans', nav: 'scans' }
  },
  {
    path: '/findings',
    name: 'findings',
    component: () => import('@/views/FindingsView.vue'),
    meta: { workspace: true, title: 'EcoScan — Findings', nav: 'findings' }
  },
  {
    path: '/',
    name: 'overview',
    component: () => import('@/views/OverviewView.vue'),
    meta: { title: 'EcoScan — Home Overview', nav: 'overview' }
  },
  {
    path: '/overview',
    redirect: '/'
  },
  {
    path: '/leaderboard',
    name: 'leaderboard',
    component: () => import('@/views/LeaderboardView.vue'),
    meta: { title: 'EcoScan — Leaderboard', nav: 'leaderboard' }
  },
  {
    path: '/teams',
    name: 'teams',
    component: () => import('@/views/TeamsView.vue'),
    meta: { title: 'EcoScan — Teams', nav: 'teams' }
  },
  {
    path: '/teams/manage',
    name: 'team-form',
    component: () => import('@/views/TeamFormView.vue'),
    meta: { title: 'EcoScan — Register / Update Team', nav: 'teams' }
  },
  {
    path: '/teams/:teamName',
    name: 'team-detail',
    component: () => import('@/views/TeamDetailView.vue'),
    meta: { title: 'EcoScan — Team Detail', nav: 'teams' }
  },
  {
    path: '/repositories',
    name: 'repositories',
    component: () => import('@/views/RepositoriesView.vue'),
    meta: { title: 'EcoScan — Repositories', nav: 'repositories' }
  },
  {
    path: '/repositories/detail',
    name: 'repository-detail',
    component: () => import('@/views/RepositoryDetailView.vue'),
    meta: { title: 'EcoScan — Repository Detail', nav: 'repositories' }
  },
  {
    path: '/repositories/offending-files',
    name: 'offending-files',
    component: () => import('@/views/AllOffendingFilesView.vue'),
    meta: { title: 'EcoScan — All Top Offending Files', nav: 'repositories' }
  },
  {
    path: '/repositories/offending-rules',
    name: 'offending-rules',
    component: () => import('@/views/AllOffendingRulesView.vue'),
    meta: { title: 'EcoScan — All Top Offending Rules', nav: 'repositories' }
  },
  {
    path: '/carbon-challenge',
    name: 'carbon-challenge',
    component: () => import('@/views/CarbonChallengeView.vue'),
    meta: { title: 'EcoScan — Carbon Challenge Baseline', nav: 'leaderboard' }
  },
  {
    path: '/methodology',
    name: 'methodology',
    component: () => import('@/views/MethodologyView.vue'),
    meta: { title: 'EcoScan — Energy Calculation Methodology', nav: 'overview' }
  },
  {
    path: '/login',
    name: 'login',
    component: () => import('@/views/SignInView.vue'),
    meta: { title: 'EcoScan — Sign In', layout: 'auth' }
  },
  {
    path: '/register',
    name: 'register',
    component: () => import('@/views/RegisterView.vue'),
    meta: { title: 'EcoScan — Register', layout: 'auth' }
  },
  {
    path: '/:pathMatch(.*)*',
    redirect: '/'
  }
];

export const router = createRouter({
  history: createWebHistory(import.meta.env.BASE_URL),
  routes,
  scrollBehavior() {
    return { top: 0 };
  }
});

router.beforeEach(async (to) => {
  const store = useTelemetryStore();
  store.lastError = null;

  const isAuthPage = to.meta.layout === 'auth';
  if (!store.userSession.authenticated && !isAuthPage) {
    const restored = store.dataMode === 'api' && await store.refreshSessionTokens();
    if (!restored && !store.userSession.authenticated) {
      return { name: 'login', query: to.fullPath !== '/' ? { redirect: to.fullPath } : undefined };
    }
  }

  if (to.name === 'team-form' && !store.canManageTeams) {
    return { name: 'teams', replace: true };
  }

  if (store.userSession.authenticated && isAuthPage) {
    return { name: 'overview' };
  }

  return true;
});

router.afterEach((to) => {
  if (typeof document !== 'undefined' && typeof to.meta.title === 'string') {
    document.title = to.meta.title;
  }
});

export default router;
