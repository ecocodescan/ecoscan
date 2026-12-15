<script setup lang="ts">
import { computed, ref, watch } from 'vue';
import { useRoute, useRouter } from 'vue-router';
import Challenge from '@/features/Challenge.vue';
import AppShell from '@/components/AppShell.vue';
import BreadcrumbBar from '@/components/BreadcrumbBar.vue';
import QueryState from '@/components/QueryState.vue';
import { useTelemetryStore } from '@/stores/telemetry';
import { useResource, useDebounced } from '@/api/queries';
import type { PaginatedResponse } from '@/api/client';
import type { RepositoryRecord, TeamSummary } from '@/types/telemetry';

type Row = TeamSummary | RepositoryRecord;
const route = useRoute(),
  router = useRouter(),
  store = useTelemetryStore();
const repos = computed(() => route.name === 'repositories');
const ranking = computed(() => route.name === 'leaderboard');
const label = computed(() => (repos.value ? 'Repositories' : ranking.value ? 'Leaderboard' : 'Teams'));
const search = ref(String(route.query.search || ''));
const term = useDebounced(search);
const size = computed(() =>
  [25, 50, 100].includes(Number(route.query.size)) ? Number(route.query.size) : 25
);
const index = computed(() =>
  Math.max(0, Math.min(10000, Math.trunc(Number(route.query.page) || 1) - 1))
);
function change(key: string, value: string) {
  void router.replace({ query: { ...route.query, page: undefined, [key]: value || undefined } });
}
watch(term, (value) => {
  if (value !== (route.query.search || '')) change('search', value);
});
watch(
  () => route.query.search,
  (value) => {
    search.value = String(value || '');
  }
);
const params = computed(() => ({
  search: String(route.query.search || ''),
  gate: String(route.query.gate || ''),
  sort: String(route.query.sort || 'score'),
  limit: size.value,
  offset: index.value * size.value,
  language: repos.value ? String(route.query.language || '') : undefined,
  team_id: repos.value ? Number(route.query.team) || undefined : undefined,
  grade: ranking.value ? String(route.query.grade || '') : undefined
}));
function demoPage() {
  const p = params.value;
  const rows: Row[] = repos.value ? store.repositories : store.teams;
  const filtered = rows.filter(
    (r) =>
      (!p.gate || r.gate === p.gate) &&
      (!ranking.value || (r.gate !== 'PENDING' && (!p.grade || r.grade === p.grade))) &&
      (!p.team_id || ('teamId' in r && r.teamId === p.team_id)) &&
      (!p.language || ('language' in r && r.language.toLowerCase() === p.language.toLowerCase())) &&
      [r.name, ...('lead' in r ? [r.lead] : [r.language, r.teamName])]
        .join(' ')
        .toLowerCase()
        .includes(p.search.toLowerCase())
  );
  filtered.sort((a, b) =>
    p.sort === 'name'
      ? a.name.localeCompare(b.name)
      : p.sort === 'waste'
        ? a.avoidableWasteKwh - b.avoidableWasteKwh
        : p.sort === 'issues'
          ? b.severity.total - a.severity.total
          : b.score - a.score
  );
  return { items: filtered.slice(p.offset, p.offset + p.limit), total: filtered.length };
}
const { data, busy, error, retry } = useResource<PaginatedResponse<Row>>(
  () => (repos.value ? 'listRepositories' : ranking.value ? 'getLeaderboard' : 'listTeams'),
  () => params.value,
  demoPage
);
const language = ref(String(route.query.language || ''));
watch(
  () => route.query.language,
  (value) => {
    language.value = String(value || '');
  }
);
const showWaste = ref(localStorage.getItem('eco.showWaste') !== 'false');
watch(showWaste, (value) => localStorage.setItem('eco.showWaste', String(value)));
</script>
<template>
  <AppShell>
    <BreadcrumbBar :items="[{ label }]" />
    <div class="toolbar">
      <h1>{{ label }}</h1>
      <RouterLink v-if="store.canManageTeams && !ranking" class="action" to="/teams/manage"
        >Manage teams</RouterLink
      >
    </div>
    <Challenge v-if="ranking" />
    <p v-if="ranking">
      Only teams with evaluated gates qualify. Equal values use team ID for stable ordering.
    </p>
    <section class="panel">
      <div class="toolbar filters">
        <label
          >Search {{ label.toLowerCase()
          }}<input
            :data-testid="repos ? 'repos-search' : 'teams-search'"
            v-model="search"
            type="search"
            maxlength="120"
        /></label>
        <label
          >Gate<select
            :value="params.gate"
            @change="change('gate', ($event.target as HTMLSelectElement).value)"
          >
            <option value="">All gates</option>
            <option>PASSED</option>
            <option>FAILED</option>
            <option v-if="!ranking">PENDING</option>
          </select></label
        >
        <label v-if="repos"
          >Language<input
            v-model="language"
            type="search"
            maxlength="64"
            @change="change('language', language.trim())"
        /></label>
        <label v-if="ranking"
          >Grade<select
            :value="params.grade"
            @change="change('grade', ($event.target as HTMLSelectElement).value)"
          >
            <option value="">All grades</option>
            <option v-for="g in ['A+', 'A', 'B', 'C', 'D', 'F']" :key="g">{{ g }}</option>
          </select></label
        >
        <label
          >Sort by<select
            :value="params.sort"
            @change="change('sort', ($event.target as HTMLSelectElement).value)"
          >
            <option value="score">Highest score</option>
            <option value="name">Name</option>
            <option value="waste">Lowest waste</option>
            <option value="issues">Most issues</option>
          </select></label
        >
        <label
          >Rows<select
            :value="size"
            @change="change('size', ($event.target as HTMLSelectElement).value)"
          >
            <option>25</option>
            <option>50</option>
            <option>100</option>
          </select></label
        >
        <label><input v-model="showWaste" type="checkbox" /> Show waste</label>
        <RouterLink :to="{ path: route.path }">Clear filters</RouterLink>
      </div>
      <QueryState :busy="busy" :error="error" :empty="data?.items.length === 0" @retry="retry()" />
      <div v-if="data" class="md:hidden stack">
        <article v-for="row in data.items" :key="row.id" class="panel">
          <RouterLink
            :to="
              'teamId' in row
                ? { name: 'repository-detail', query: { repo: row.name } }
                : { name: 'team-detail', params: { teamName: row.name } }
            "
            >{{ row.name }}</RouterLink
          >
          <div class="toolbar">
            <span class="status" :data-gate="row.gate">{{ row.gate }}</span>{{
              row.grade === 'N/A' ? 'No score' : row.score + ' points'
            }}
          </div>
          <p>
            {{ 'lead' in row ? row.lead : row.teamName }} · {{ row.severity.total }} issues
            <span v-if="showWaste">· {{ row.avoidableWasteKwh }} kWh waste</span>
          </p>
        </article>
      </div>
      <div v-if="data" class="hidden md:block scroll-table">
        <table class="records">
          <thead>
            <tr>
              <th v-if="ranking">Position</th>
              <th>Name</th>
              <th>{{ repos ? 'Team' : 'Lead' }}</th>
              <th>Eco-Score</th>
              <th>Quality gate</th>
              <th>Issues</th>
              <th v-if="showWaste">Waste (kWh)</th>
            </tr>
          </thead>
          <tbody>
            <tr v-for="(row, i) in data.items" :key="row.id">
              <td v-if="ranking">{{ params.offset + i + 1 }}</td>
              <td>
                <RouterLink
                  :to="
                    'teamId' in row
                      ? { name: 'repository-detail', query: { repo: row.name } }
                      : { name: 'team-detail', params: { teamName: row.name } }
                  "
                  >{{ row.name }}</RouterLink
                >
              </td>
              <td>{{ 'lead' in row ? row.lead : row.teamName }}</td>
              <td>{{ row.grade === 'N/A' ? '—' : row.score.toFixed(1) }}</td>
              <td>
                <span class="status" :data-gate="row.gate">{{ row.gate }}</span>
              </td>
              <td>{{ row.severity.total }}</td>
              <td v-if="showWaste">{{ row.avoidableWasteKwh }}</td>
            </tr>
          </tbody>
        </table>
      </div>
      <div class="toolbar" v-if="data">
        <button :disabled="!index" @click="change('page', String(index))">Previous</button>
        <span role="status">Page {{ index + 1 }} · {{ data.total.toLocaleString() }} results</span>
        <button
          :disabled="params.offset + size >= data.total"
          @click="change('page', String(index + 2))"
        >
          Next
        </button>
      </div>
    </section>
  </AppShell>
</template>
