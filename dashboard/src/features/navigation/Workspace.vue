<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, watch } from 'vue';
import { useRoute } from 'vue-router';
import BaseModal from '@/components/BaseModal.vue';
import { queries, useResource, useDebounced } from '@/api/queries';
import { useTelemetryStore } from '@/stores/telemetry';
import type { TeamSummary, RepositoryRecord } from '@/types/telemetry';
const store = useTelemetryStore(),
  route = useRoute();
const open = ref(false),
  input = ref(''),
  search = useDebounced(input);
const links = [
  ['Overview', '/'],
  ['Teams', '/teams'],
  ['Repositories', '/repositories'],
  ['Findings', '/findings'],
  ['Scans', '/scans'],
  ['Sustainability', '/sustainability'],
  ['Leaderboard', '/leaderboard'],
  ['Governance', '/governance'],
  ['Administration', '/administration'],
  ['Reports', '/reports']
] as const;
const theme = ref(localStorage.getItem('eco.themePreference') || 'light');
const compact = ref(localStorage.getItem('eco.density') === 'compact');
const minutes = ref(Number(localStorage.getItem('eco.refresh')) || 0);
const scheme = window.matchMedia('(prefers-color-scheme: dark)');
function apply() {
  document.body.classList.toggle(
    'night',
    !store.highContrast && (theme.value === 'dark' || (theme.value === 'system' && scheme.matches))
  );
  document.body.classList.toggle('compact', compact.value);
  localStorage.setItem('eco.themePreference', theme.value);
  localStorage.setItem('eco.density', compact.value ? 'compact' : 'comfortable');
}
watch([theme, compact, () => store.highContrast], apply, { immediate: true });
function shortcut(e: KeyboardEvent) {
  if (!open.value && document.querySelector('[role="dialog"]')) return;
  if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 'k') {
    e.preventDefault();
    open.value = !open.value;
  }
}
const enabled = () => open.value && search.value.length > 1;
const args = () => ({ search: search.value, limit: 5 });
const teams = useResource<{ items: TeamSummary[] }>(
  () => 'listTeams',
  args,
  () => ({
    items: store.teams
      .filter((t) => t.name.toLowerCase().includes(search.value.toLowerCase()))
      .slice(0, 5)
  }),
  enabled
);
const repos = useResource<{ items: RepositoryRecord[] }>(
  () => 'listRepositories',
  args,
  () => ({
    items: store.repositories
      .filter((t) => t.name.toLowerCase().includes(search.value.toLowerCase()))
      .slice(0, 5)
  }),
  enabled
);
const scope = computed(() =>
  [store.dataMode, store.userSession.organization, store.userSession.email].join('/')
);
type Link = { path: string; name: string };
function read(kind: string): Link[] {
  try {
    return JSON.parse(sessionStorage.getItem(scope.value + kind) || '[]');
  } catch {
    return [];
  }
}
const favorites = ref(read('/favorites')),
  recent = ref(read('/recent'));
const current = computed(() => String(route.query.repo || route.params.teamName || ''));
const starred = computed(() => favorites.value.some((f) => f.path === route.fullPath));
function bookmark() {
  favorites.value = starred.value
    ? favorites.value.filter((f) => f.path !== route.fullPath)
    : [{ name: current.value, path: route.fullPath }, ...favorites.value].slice(0, 20);
  sessionStorage.setItem(scope.value + '/favorites', JSON.stringify(favorites.value));
}
watch(
  () => route.fullPath,
  (path) => {
    open.value = false;
    if (!current.value) return;
    recent.value = [{ name: current.value, path }, ...recent.value.filter((r) => r.path !== path)].slice(
      0,
      5
    );
    sessionStorage.setItem(scope.value + '/recent', JSON.stringify(recent.value));
  },
  { immediate: true }
);
function refresh() {
  if (document.hidden || store.dataMode === 'mock') return;
  void queries.invalidateQueries({ refetchType: 'active' });
  if (route.name === 'overview') void store.hydrateFromApiIfConfigured();
  if (route.name === 'repository-detail')
    void store.fetchRepositoryDetailAsync(String(route.query.repo || ''));
  if (route.name === 'team-detail') void store.fetchTeamDetailAsync(String(route.params.teamName || ''));
}
watch(
  minutes,
  (n, _, cleanup) => {
    localStorage.setItem('eco.refresh', String(n));
    if (![1, 5, 15].includes(n)) return;
    const id = setInterval(refresh, n * 60000);
    cleanup(() => clearInterval(id));
  },
  { immediate: true }
);
onMounted(() => {
  window.addEventListener('keydown', shortcut);
  scheme.addEventListener('change', apply);
});
onUnmounted(() => {
  document.body.classList.remove('night', 'compact');
  window.removeEventListener('keydown', shortcut);
  scheme.removeEventListener('change', apply);
});
</script>
<template>
  <div class="workspace toolbar">
    <span class="md:hidden" v-if="store.dataMode === 'mock'">Demo</span>
    <button class="action" aria-haspopup="dialog" @click="open = true">
      Menu &amp; search <kbd>⌘ / Ctrl K</kbd>
    </button>
    <RouterLink
      v-for="[label, path] in links.slice(3, 6)"
      :key="path"
      class="hidden md:inline"
      :to="path"
      >{{ label }}</RouterLink
    >
    <button v-if="current" :aria-pressed="starred" @click="bookmark">
      {{ starred ? '★ Saved' : '☆ Save' }}
    </button>
    <button v-if="store.dataMode === 'api'" @click="refresh">Refresh</button>
    <small v-if="route.name === 'overview' && store.refreshedAt"
      >Updated {{ new Date(store.refreshedAt).toLocaleTimeString() }}</small
    >
  </div>
  <BaseModal :open="open" title-id="workspace-title" max-width-class="max-w-2xl" @close="open = false">
    <section class="panel drawer">
      <div class="toolbar">
        <h2 id="workspace-title">Workspace</h2>
        <button @click="open = false">Close</button>
      </div>
      <input
        v-model="input"
        type="search"
        placeholder="Find a team or repository"
        aria-label="Find a team or repository"
        maxlength="120"
      />
      <p v-if="teams.error.value || repos.error.value" role="alert">
        Search unavailable. Try again later.
      </p>
      <div v-if="enabled()" class="stack">
        <RouterLink
          v-for="t in teams.data.value?.items"
          :key="t.id"
          :to="{ name: 'team-detail', params: { teamName: t.name } }"
          >{{ t.name }}</RouterLink
        >
        <RouterLink
          v-for="r in repos.data.value?.items"
          :key="r.id"
          :to="{ name: 'repository-detail', query: { repo: r.name } }"
          >{{ r.name }}</RouterLink
        >
      </div>
      <nav class="tiles" aria-label="Workspace">
        <RouterLink v-for="[label, path] in links" :key="path" :to="path" @click="open = false">{{
          label
        }}</RouterLink>
      </nav>
      <details v-for="(items, title) in { Saved: favorites, Recent: recent }" :key="title">
        <summary>{{ title }} ({{ items.length }})</summary>
        <div class="stack">
          <RouterLink v-for="r in items" :key="r.path" :to="r.path">{{ r.name }}</RouterLink>
        </div>
      </details>
      <div class="toolbar">
        <label
          >Theme<select v-model="theme">
            <option>system</option>
            <option>light</option>
            <option>dark</option>
          </select></label
        >
        <label
          >Refresh<select v-model.number="minutes">
            <option value="0">Manual</option>
            <option v-for="n in [1, 5, 15]" :key="n" :value="n">{{ n }} min</option>
          </select></label
        >
        <label><input v-model="compact" type="checkbox" /> Compact</label>
        <label
          ><input type="checkbox" :checked="store.highContrast" @change="store.toggleHighContrast" />
          High contrast</label
        >
      </div>
    </section>
  </BaseModal>
</template>
