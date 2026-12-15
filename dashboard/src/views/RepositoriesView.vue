<script setup lang="ts">
import DirectoryView from '@/features/directory/DirectoryView.vue';
import { computed, ref } from 'vue';
import { RouterLink } from 'vue-router';
import AppShell from '@/components/AppShell.vue';
import BreadcrumbBar from '@/components/BreadcrumbBar.vue';
import DataPagination from '@/components/DataPagination.vue';
import HeroBanner from '@/components/HeroBanner.vue';
import KpiCard from '@/components/KpiCard.vue';
import { useTelemetryStore } from '@/stores/telemetry';
import { computeEcoGrade, formatEnergyCost, slugifyTeamName } from '@/utils/calculations';

type RepoSortKey = 'score' | 'wasteCostUsd' | 'co2KgYr' | 'openIssues';

const store = useTelemetryStore();

const searchQuery = ref('');
const languageFilter = ref('ALL');
const sortKey = ref<RepoSortKey>('score');
const sortDir = ref<'asc' | 'desc'>('desc');
const currentPage = ref(1);
const perPage = 10;

const totalRepos = computed(() => store.repositories.length);
const passedRepos = computed(() => store.repositories.filter((r) => r.gate === 'PASSED').length);
const passRatePct = computed(() =>
  totalRepos.value ? ((passedRepos.value / totalRepos.value) * 100).toFixed(1) : '0.0'
);
const avgScore = computed(() => {
  const scanned = store.repositories.filter((r) => r.grade !== 'N/A');
  return scanned.length
    ? Number((scanned.reduce((sum, r) => sum + r.score, 0) / scanned.length).toFixed(1))
    : 0;
});
const totalIssues = computed(() => store.repositories.reduce((acc, r) => acc + r.openIssues, 0));
const emptyTrends = [
  { label: 'Month Trend', value: '—', positive: true },
  { label: 'Quarter Trend', value: '—', positive: true }
];

const filteredRepos = computed(() => {
  const q = searchQuery.value.trim().toLowerCase();
  return [...store.repositories]
    .filter((r) => {
      const langMatch = languageFilter.value === 'ALL' || r.language === languageFilter.value;
      const queryMatch =
        !q ||
        r.name.toLowerCase().includes(q) ||
        r.teamName.toLowerCase().includes(q) ||
        r.language.toLowerCase().includes(q);
      return langMatch && queryMatch;
    })
    .sort((a, b) => {
      const av = a[sortKey.value];
      const bv = b[sortKey.value];
      return sortDir.value === 'asc' ? av - bv : bv - av;
    });
});

const pagedRepos = computed(() => {
  const totalPages = Math.max(1, Math.ceil(filteredRepos.value.length / perPage));
  if (currentPage.value > totalPages) currentPage.value = totalPages;
  const start = (currentPage.value - 1) * perPage;
  return filteredRepos.value.slice(start, start + perPage);
});

function toggleSort(key: RepoSortKey) {
  if (sortKey.value === key) {
    sortDir.value = sortDir.value === 'desc' ? 'asc' : 'desc';
  } else {
    sortKey.value = key;
    sortDir.value = 'desc';
  }
  currentPage.value = 1;
}

function sortIcon(key: RepoSortKey): string {
  if (sortKey.value !== key) return 'unfold_more';
  return sortDir.value === 'asc' ? 'arrow_upward' : 'arrow_downward';
}

function ariaSort(key: RepoSortKey): 'ascending' | 'descending' | 'none' {
  if (sortKey.value !== key) return 'none';
  return sortDir.value === 'asc' ? 'ascending' : 'descending';
}
</script>

<template>
  <DirectoryView
    v-if="
      store.dataMode === 'api' || store.repositories.length > 500 || Object.keys($route.query).length > 0
    "
  />
  <AppShell v-else active-nav="repositories">
    <BreadcrumbBar :items="[{ label: 'Overview', to: '/' }, { label: 'Repositories' }]" />

    <HeroBanner
      banner-label="Repositories Banner"
      title="Repositories & Sustainability Telemetry"
      subtitle="Organization repository directory tracking Eco-Score, team ownership, language, energy cost waste, and annual CO2 impact."
    >
      <template #actions>
        <RouterLink
          v-if="store.canManageTeams"
          to="/teams/manage?mode=register"
          class="inline-flex items-center gap-gutter-sm px-gutter-md py-gutter-sm rounded bg-light-surface-container-lowest text-light-primary font-label text-label-lg font-bold shadow-sm hover:bg-light-secondary-container transition-colors duration-state-change"
        >
          <span class="material-symbols-outlined text-title-md" aria-hidden="true">add_circle</span>
          <span>Attach Repository</span>
        </RouterLink>
      </template>
    </HeroBanner>

    <section
      aria-label="Repositories Summary KPIs"
      class="metric-grid grid grid-cols-1 md:grid-cols-2 lg:grid-cols-4 gap-gutter-md items-stretch"
    >
      <KpiCard
        title="Total Repositories"
        :value="String(totalRepos)"
        badge="Tracked"
        badge-tone="success"
        icon-bg-tone="success"
        value-tone="primary"
        :trends="
          totalRepos
            ? [
                { label: 'Month Trend', value: '▲ +4', positive: true },
                { label: 'Quarter Trend', value: '▲ +11', positive: true }
              ]
            : emptyTrends
        "
      >
        <template #icon>
          <svg
            class="w-5 h-5"
            viewBox="0 0 24 24"
            fill="none"
            stroke="currentColor"
            stroke-width="2"
            stroke-linecap="round"
            stroke-linejoin="round"
          >
            <line x1="6" y1="3" x2="6" y2="15" />
            <circle cx="18" cy="6" r="3" />
            <circle cx="6" cy="18" r="3" />
            <path d="M18 9a9 9 0 0 1-9 9" />
          </svg>
        </template>
      </KpiCard>

      <KpiCard
        title="Quality Gate Pass"
        :value="`${passRatePct}%`"
        :badge="`${passedRepos}/${totalRepos} passed`"
        badge-tone="success"
        icon-bg-tone="success"
        value-tone="primary"
        :trends="
          totalRepos
            ? [
                { label: 'Month Trend', value: '▲ +3.5%', positive: true },
                { label: 'Quarter Trend', value: '▲ +9.1%', positive: true }
              ]
            : emptyTrends
        "
      >
        <template #icon>
          <svg
            class="w-5 h-5"
            viewBox="0 0 24 24"
            fill="none"
            stroke="currentColor"
            stroke-width="2"
            stroke-linecap="round"
            stroke-linejoin="round"
          >
            <path d="M12 22s8-4 8-10V5l-8-3-8 3v7c0 6 8 10 8 10z" />
            <path d="m9 12 2 2 4-4" />
          </svg>
        </template>
      </KpiCard>

      <KpiCard
        title="Avg Eco-Score"
        :value="avgScore.toFixed(1)"
        :badge="`Grade ${computeEcoGrade(avgScore)}`"
        badge-tone="info"
        icon-bg-tone="info"
        :trends="
          totalRepos
            ? [
                { label: 'Month Trend', value: '▲ +2.4%', positive: true },
                { label: 'Quarter Trend', value: '▲ +6.8%', positive: true }
              ]
            : emptyTrends
        "
      >
        <template #icon>
          <svg
            class="w-5 h-5"
            viewBox="0 0 24 24"
            fill="none"
            stroke="currentColor"
            stroke-width="2"
            stroke-linecap="round"
            stroke-linejoin="round"
          >
            <path d="M11 20A7 7 0 0 1 9.8 6.1C15.5 5 17 4.48 19 2c1 2 2 4.18 2 8 0 5.5-4.78 10-10 10Z" />
            <path d="M2 21c0-3 1.85-5.36 5.08-6C9.5 14.52 12 13 13 12" />
          </svg>
        </template>
      </KpiCard>

      <KpiCard
        title="Open Findings"
        :value="totalIssues.toLocaleString('en-US')"
        :badge="`Across ${totalRepos} repos`"
        badge-tone="warning"
        icon-bg-tone="warning"
        :trends="
          totalRepos
            ? [
                { label: 'Month Trend', value: '▼ -18', positive: true },
                { label: 'Quarter Trend', value: '▼ -54', positive: true }
              ]
            : emptyTrends
        "
      >
        <template #icon>
          <svg
            class="w-5 h-5"
            viewBox="0 0 24 24"
            fill="none"
            stroke="currentColor"
            stroke-width="2"
            stroke-linecap="round"
            stroke-linejoin="round"
          >
            <path d="m21.73 18-8-14a2 2 0 0 0-3.48 0l-8 14A2 2 0 0 0 4 21h16a2 2 0 0 0 1.73-3Z" />
            <path d="M12 9v4" />
            <path d="M12 17h.01" />
          </svg>
        </template>
      </KpiCard>
    </section>

    <section aria-label="All Repositories Ranking Table">
      <div
        data-component-id="table-interactive"
        data-component-type="table"
        data-component-variant="interactive"
        class="bg-light-surface-container-lowest border border-light-outline-variant rounded-md shadow-sm overflow-hidden"
      >
        <div
          class="p-gutter-md border-b border-light-outline-variant flex flex-wrap items-center justify-between gap-gutter-md"
        >
          <div>
            <h2
              class="font-headline text-headline-md text-light-on-surface"
              data-design-text-token="headline-md"
            >
              All Repositories Rankings
            </h2>
            <p
              class="font-body text-body-sm text-light-on-surface-variant"
              data-design-text-token="body-sm"
            >
              Complete sustainability telemetry across every scanned service repository
            </p>
          </div>

          <div class="flex flex-wrap items-center gap-gutter-sm">
            <div class="relative w-64">
              <span
                class="material-symbols-outlined text-light-on-surface-variant absolute left-3 top-1/2 -translate-y-1/2 text-title-md"
                aria-hidden="true"
              >
                search
              </span>
              <input
                v-model="searchQuery"
                data-testid="repos-search"
                type="text"
                aria-label="Search repo, team, or language"
                placeholder="Search repo, team, or language..."
                class="w-full pl-9 pr-3 py-gutter-xs rounded border border-light-outline-variant bg-light-surface-container-low text-body-sm text-light-on-surface placeholder:text-light-on-surface-variant focus:border-light-primary focus:ring-1 focus:ring-light-primary"
                @input="currentPage = 1"
              />
            </div>
            <select
              v-model="languageFilter"
              data-testid="repos-lang-filter"
              aria-label="Filter by language"
              class="px-gutter-sm py-gutter-xs rounded border border-light-outline-variant bg-light-surface-container-low text-body-sm text-light-on-surface"
              @change="currentPage = 1"
            >
              <option value="ALL">All Languages</option>
              <option v-for="lang in store.availableLanguages" :key="lang" :value="lang">
                {{ lang }}
              </option>
            </select>
          </div>
        </div>

        <div class="overflow-x-auto">
          <table class="w-full text-left border-collapse">
            <thead class="bg-success-container/35 border-b border-light-outline-variant">
              <tr>
                <th
                  scope="col"
                  class="px-gutter-md py-gutter-sm font-label text-label-sm font-bold uppercase text-light-primary"
                >
                  Rank
                </th>
                <th
                  scope="col"
                  class="px-gutter-md py-gutter-sm font-label text-label-sm font-bold uppercase text-light-primary"
                >
                  Repository
                </th>
                <th
                  scope="col"
                  class="px-gutter-md py-gutter-sm font-label text-label-sm font-bold uppercase text-light-primary"
                >
                  Team
                </th>
                <th
                  scope="col"
                  class="px-gutter-md py-gutter-sm font-label text-label-sm font-bold uppercase text-light-primary"
                >
                  Language
                </th>
                <th
                  scope="col"
                  :aria-sort="ariaSort('score')"
                  class="px-gutter-md py-gutter-sm font-label text-label-sm font-bold uppercase text-light-primary"
                >
                  <button
                    type="button"
                    class="inline-flex items-center gap-1 uppercase hover:text-light-primary transition-colors"
                    @click="toggleSort('score')"
                  >
                    <span>Eco-Score</span>
                    <span class="material-symbols-outlined text-body-sm" aria-hidden="true">
                      {{ sortIcon('score') }}
                    </span>
                  </button>
                </th>
                <th
                  scope="col"
                  class="px-gutter-md py-gutter-sm font-label text-label-sm font-bold uppercase text-light-primary"
                >
                  Quality Gate
                </th>
                <th
                  scope="col"
                  :aria-sort="ariaSort('wasteCostUsd')"
                  class="px-gutter-md py-gutter-sm font-label text-label-sm font-bold uppercase text-light-primary text-right"
                >
                  <button
                    type="button"
                    class="inline-flex items-center justify-end gap-1 uppercase hover:text-light-primary transition-colors"
                    @click="toggleSort('wasteCostUsd')"
                  >
                    <span>Cost Waste</span>
                    <span class="material-symbols-outlined text-body-sm" aria-hidden="true">
                      {{ sortIcon('wasteCostUsd') }}
                    </span>
                  </button>
                </th>
                <th
                  scope="col"
                  :aria-sort="ariaSort('co2KgYr')"
                  class="px-gutter-md py-gutter-sm font-label text-label-sm font-bold uppercase text-light-primary text-right"
                >
                  <button
                    type="button"
                    class="inline-flex items-center justify-end gap-1 uppercase hover:text-light-primary transition-colors"
                    @click="toggleSort('co2KgYr')"
                  >
                    <span>CO2 / yr</span>
                    <span class="material-symbols-outlined text-body-sm" aria-hidden="true">
                      {{ sortIcon('co2KgYr') }}
                    </span>
                  </button>
                </th>
                <th
                  scope="col"
                  :aria-sort="ariaSort('openIssues')"
                  class="px-gutter-md py-gutter-sm font-label text-label-sm font-bold uppercase text-light-primary text-right"
                >
                  <button
                    type="button"
                    class="inline-flex items-center justify-end gap-1 uppercase hover:text-light-primary transition-colors"
                    @click="toggleSort('openIssues')"
                  >
                    <span>Open Issues</span>
                    <span class="material-symbols-outlined text-body-sm" aria-hidden="true">
                      {{ sortIcon('openIssues') }}
                    </span>
                  </button>
                </th>
                <th
                  scope="col"
                  class="px-gutter-md py-gutter-sm font-label text-label-sm font-bold uppercase text-light-primary text-right"
                >
                  Action
                </th>
              </tr>
            </thead>
            <tbody class="divide-y divide-light-outline-variant">
              <tr
                v-for="(repo, idx) in pagedRepos"
                :key="repo.name"
                class="hover:bg-success-container/45 hover:shadow-sm transition-colors duration-state-change"
              >
                <td
                  class="px-gutter-md py-gutter-sm font-headline text-title-md font-bold text-light-primary tabular-nums"
                >
                  #{{ (currentPage - 1) * perPage + idx + 1 }}
                </td>
                <td
                  class="px-gutter-md py-gutter-sm font-mono text-mono-sm font-semibold text-light-primary"
                >
                  <RouterLink
                    :to="`/repositories/detail?repo=${encodeURIComponent(repo.name)}`"
                    class="hover:underline"
                  >
                    {{ repo.name }}
                  </RouterLink>
                </td>
                <td
                  class="px-gutter-md py-gutter-sm font-body text-body-sm text-light-on-surface-variant"
                >
                  <RouterLink
                    :to="`/teams/${slugifyTeamName(repo.teamName)}`"
                    class="hover:text-light-primary hover:underline"
                  >
                    {{ repo.teamName }}
                  </RouterLink>
                </td>
                <td
                  class="px-gutter-md py-gutter-sm font-body text-body-sm text-light-on-surface-variant"
                >
                  {{ repo.language }}
                </td>
                <td class="px-gutter-md py-gutter-sm">
                  <span
                    class="inline-flex items-center gap-1.5 font-mono text-mono-sm font-bold text-light-on-surface tabular-nums"
                  >
                    {{ repo.score.toFixed(1) }}
                    <span
                      class="px-1.5 py-0.5 rounded-full bg-success-container text-on-success-container font-label text-label-sm font-bold"
                    >
                      {{ repo.grade }}
                    </span>
                  </span>
                </td>
                <td class="px-gutter-md py-gutter-sm">
                  <span
                    class="inline-flex items-center px-gutter-sm py-0.5 rounded-full font-label text-label-sm font-bold"
                    :class="
                      repo.gate === 'PASSED'
                        ? 'bg-success-container text-on-success-container'
                        : 'bg-light-error-container text-light-on-error-container'
                    "
                  >
                    {{ repo.gate }}
                  </span>
                </td>
                <td
                  class="px-gutter-md py-gutter-sm font-mono text-mono-sm font-semibold text-light-on-surface text-right tabular-nums whitespace-nowrap"
                >
                  {{ formatEnergyCost(repo.avoidableWasteKwh, repo.wasteCostUsd) }}
                </td>
                <td
                  class="px-gutter-md py-gutter-sm font-mono text-mono-sm text-light-on-surface text-right tabular-nums whitespace-nowrap"
                >
                  {{ repo.co2KgYr.toFixed(1) }} kg
                </td>
                <td
                  class="px-gutter-md py-gutter-sm font-mono text-mono-sm text-light-on-surface text-right tabular-nums"
                >
                  {{ repo.openIssues }}
                </td>
                <td class="px-gutter-md py-gutter-sm text-right">
                  <RouterLink
                    :to="`/repositories/detail?repo=${encodeURIComponent(repo.name)}`"
                    class="inline-flex items-center gap-1 px-gutter-sm py-1 rounded bg-light-primary text-light-on-primary font-label text-label-sm font-bold shadow-sm hover:bg-light-primary-container transition-colors"
                  >
                    <span>View Repo</span>
                    <span class="material-symbols-outlined text-body-sm" aria-hidden="true"
                      >open_in_new</span
                    >
                  </RouterLink>
                </td>
              </tr>

              <tr v-if="pagedRepos.length === 0">
                <td
                  colspan="10"
                  class="px-gutter-md py-8 text-center font-body text-body-sm text-light-on-surface-variant"
                >
                  No matching repositories found.
                </td>
              </tr>
            </tbody>
          </table>
        </div>

        <DataPagination
          v-model:current-page="currentPage"
          :total-items="filteredRepos.length"
          :per-page="perPage"
          aria-label="Repositories pagination"
          empty-label="No matching repositories"
        />
      </div>
    </section>
  </AppShell>
</template>
