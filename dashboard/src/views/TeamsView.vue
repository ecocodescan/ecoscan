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
import { formatEnergyCost, slugifyTeamName } from '@/utils/calculations';

type TeamSortKey = 'membersCount' | 'reposCount' | 'score' | 'wasteCostUsd' | 'co2EmissionsKgYr';

const store = useTelemetryStore();

const searchQuery = ref('');
const sortKey = ref<TeamSortKey>('score');
const sortDir = ref<'asc' | 'desc'>('desc');
const currentPage = ref(1);
const perPage = 10;

const totalTeams = computed(() => store.teams.length);
const totalMembers = computed(() => store.teams.reduce((acc, t) => acc + t.membersCount, 0));
const totalRepos = computed(() => store.teams.reduce((acc, t) => acc + t.reposCount, 0));
const passedTeams = computed(() => store.teams.filter((t) => t.gate === 'PASSED').length);
const passRate = computed(() =>
  totalTeams.value ? ((passedTeams.value / totalTeams.value) * 100).toFixed(1) : '0.0'
);
const emptyTrends = [
  { label: 'Month Trend', value: '—', positive: true },
  { label: 'Quarter Trend', value: '—', positive: true }
];

const filteredTeams = computed(() => {
  const q = searchQuery.value.trim().toLowerCase();
  return [...store.teams]
    .filter((t) => !q || t.name.toLowerCase().includes(q) || t.lead.toLowerCase().includes(q))
    .sort((a, b) => {
      const av = a[sortKey.value];
      const bv = b[sortKey.value];
      return sortDir.value === 'asc' ? av - bv : bv - av;
    });
});

const pagedTeams = computed(() => {
  const totalPages = Math.max(1, Math.ceil(filteredTeams.value.length / perPage));
  if (currentPage.value > totalPages) currentPage.value = totalPages;
  const start = (currentPage.value - 1) * perPage;
  return filteredTeams.value.slice(start, start + perPage);
});

function toggleSort(key: TeamSortKey) {
  if (sortKey.value === key) {
    sortDir.value = sortDir.value === 'desc' ? 'asc' : 'desc';
  } else {
    sortKey.value = key;
    sortDir.value = 'desc';
  }
  currentPage.value = 1;
}

function sortIcon(key: TeamSortKey): string {
  if (sortKey.value !== key) return 'unfold_more';
  return sortDir.value === 'asc' ? 'arrow_upward' : 'arrow_downward';
}

function ariaSort(key: TeamSortKey): 'ascending' | 'descending' | 'none' {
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
  <AppShell v-else active-nav="teams">
    <BreadcrumbBar :items="[{ label: 'Overview', to: '/' }, { label: 'Teams' }]" />

    <HeroBanner
      banner-label="Teams Banner"
      title="Engineering Teams & Sustainability Rankings"
      subtitle="Organization directory tracking team Eco-Score, members, repositories, energy cost waste, and annual CO2 impact."
    >
      <template v-if="store.canManageTeams" #actions>
        <RouterLink
          to="/teams/manage?mode=register"
          class="inline-flex items-center gap-gutter-sm px-gutter-md py-gutter-sm rounded bg-light-surface-container-lowest text-light-primary font-label text-label-lg font-bold shadow-sm hover:bg-light-secondary-container transition-colors duration-state-change"
        >
          <span class="material-symbols-outlined text-title-md" aria-hidden="true">group_add</span>
          <span>Register Team</span>
        </RouterLink>
        <RouterLink
          to="/teams/manage?mode=update"
          class="inline-flex items-center gap-gutter-sm px-gutter-md py-gutter-sm rounded bg-success-container text-on-success-container font-label text-label-lg font-bold shadow-sm hover:bg-light-secondary-container transition-colors duration-state-change"
        >
          <span class="material-symbols-outlined text-title-md" aria-hidden="true">edit</span>
          <span>Update Team</span>
        </RouterLink>
      </template>
    </HeroBanner>

    <section
      aria-label="Teams Summary KPIs"
      class="metric-grid grid grid-cols-1 md:grid-cols-2 lg:grid-cols-4 gap-gutter-md items-stretch"
    >
      <KpiCard
        title="Total Teams"
        :value="String(totalTeams)"
        badge="Active"
        badge-tone="success"
        icon-bg-tone="success"
        value-tone="primary"
        :trends="
          totalTeams
            ? [
                { label: 'Month Trend', value: '▲ +2', positive: true },
                { label: 'Quarter Trend', value: '▲ +5', positive: true }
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
            <path d="M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2" />
            <circle cx="9" cy="7" r="4" />
            <path d="M22 21v-2a4 4 0 0 0-3-3.87" />
            <path d="M16 3.13a4 4 0 0 1 0 7.75" />
          </svg>
        </template>
      </KpiCard>

      <KpiCard
        title="Total Members"
        :value="String(totalMembers)"
        badge="Engineers"
        badge-tone="info"
        icon-bg-tone="info"
        :trends="
          totalTeams
            ? [
                { label: 'Month Trend', value: '▲ +6', positive: true },
                { label: 'Quarter Trend', value: '▲ +18', positive: true }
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
            <path d="M19 21v-2a4 4 0 0 0-4-4H9a4 4 0 0 0-4 4v2" />
            <circle cx="12" cy="7" r="4" />
          </svg>
        </template>
      </KpiCard>

      <KpiCard
        title="Repositories"
        :value="String(totalRepos)"
        badge="Tracked"
        badge-tone="warning"
        icon-bg-tone="warning"
        :trends="
          totalTeams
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
        :value="`${passRate}%`"
        :badge="`${passedTeams}/${totalTeams} passed`"
        badge-tone="success"
        icon-bg-tone="success"
        value-tone="primary"
        :trends="
          totalTeams
            ? [
                { label: 'Month Trend', value: '▲ +3.2%', positive: true },
                { label: 'Quarter Trend', value: '▲ +8.4%', positive: true }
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
    </section>

    <section aria-label="All Teams Ranking Table">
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
              All Teams Rankings
            </h2>
            <p
              class="font-body text-body-sm text-light-on-surface-variant"
              data-design-text-token="body-sm"
            >
              Complete sustainability telemetry across every engineering team
            </p>
          </div>

          <div class="relative w-64">
            <span
              class="material-symbols-outlined text-light-on-surface-variant absolute left-3 top-1/2 -translate-y-1/2 text-title-md"
              aria-hidden="true"
            >
              search
            </span>
            <input
              v-model="searchQuery"
              data-testid="teams-search"
              type="text"
              aria-label="Search team or lead"
              placeholder="Search team or lead..."
              class="w-full pl-9 pr-3 py-gutter-xs rounded border border-light-outline-variant bg-light-surface-container-low text-body-sm text-light-on-surface placeholder:text-light-on-surface-variant focus:border-light-primary focus:ring-1 focus:ring-light-primary"
              @input="currentPage = 1"
            />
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
                  Team
                </th>
                <th
                  scope="col"
                  class="px-gutter-md py-gutter-sm font-label text-label-sm font-bold uppercase text-light-primary"
                >
                  Lead
                </th>
                <th
                  scope="col"
                  :aria-sort="ariaSort('membersCount')"
                  class="px-gutter-md py-gutter-sm font-label text-label-sm font-bold uppercase text-light-primary text-right"
                >
                  <button
                    type="button"
                    class="inline-flex items-center justify-end gap-1 uppercase hover:text-light-primary transition-colors"
                    @click="toggleSort('membersCount')"
                  >
                    <span>Members</span>
                    <span class="material-symbols-outlined text-body-sm" aria-hidden="true">
                      {{ sortIcon('membersCount') }}
                    </span>
                  </button>
                </th>
                <th
                  scope="col"
                  :aria-sort="ariaSort('reposCount')"
                  class="px-gutter-md py-gutter-sm font-label text-label-sm font-bold uppercase text-light-primary text-right"
                >
                  <button
                    type="button"
                    class="inline-flex items-center justify-end gap-1 uppercase hover:text-light-primary transition-colors"
                    @click="toggleSort('reposCount')"
                  >
                    <span>Repos</span>
                    <span class="material-symbols-outlined text-body-sm" aria-hidden="true">
                      {{ sortIcon('reposCount') }}
                    </span>
                  </button>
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
                  :aria-sort="ariaSort('co2EmissionsKgYr')"
                  class="px-gutter-md py-gutter-sm font-label text-label-sm font-bold uppercase text-light-primary text-right"
                >
                  <button
                    type="button"
                    class="inline-flex items-center justify-end gap-1 uppercase hover:text-light-primary transition-colors"
                    @click="toggleSort('co2EmissionsKgYr')"
                  >
                    <span>CO2 / yr</span>
                    <span class="material-symbols-outlined text-body-sm" aria-hidden="true">
                      {{ sortIcon('co2EmissionsKgYr') }}
                    </span>
                  </button>
                </th>
                <th
                  v-if="store.canManageTeams"
                  scope="col"
                  class="px-gutter-md py-gutter-sm font-label text-label-sm font-bold uppercase text-light-primary text-right"
                >
                  Action
                </th>
              </tr>
            </thead>
            <tbody class="divide-y divide-light-outline-variant">
              <tr
                v-for="(team, idx) in pagedTeams"
                :key="team.id"
                class="hover:bg-success-container/45 transition-colors duration-state-change"
              >
                <td
                  class="px-gutter-md py-gutter-sm font-headline text-title-md font-bold text-light-primary tabular-nums"
                >
                  #{{ (currentPage - 1) * perPage + idx + 1 }}
                </td>
                <td
                  class="px-gutter-md py-gutter-sm font-body text-body-sm font-semibold text-light-primary"
                >
                  <RouterLink :to="`/teams/${slugifyTeamName(team.name)}`" class="hover:underline">
                    {{ team.name }}
                  </RouterLink>
                </td>
                <td
                  class="px-gutter-md py-gutter-sm font-body text-body-sm text-light-on-surface-variant"
                >
                  {{ team.lead }}
                </td>
                <td
                  class="px-gutter-md py-gutter-sm font-mono text-mono-sm text-light-on-surface text-right tabular-nums"
                >
                  {{ team.membersCount }}
                </td>
                <td
                  class="px-gutter-md py-gutter-sm font-mono text-mono-sm text-light-on-surface text-right tabular-nums"
                >
                  {{ team.reposCount }}
                </td>
                <td class="px-gutter-md py-gutter-sm">
                  <span
                    class="inline-flex items-center gap-1.5 font-mono text-mono-sm font-bold text-light-on-surface tabular-nums"
                  >
                    {{ team.score.toFixed(1) }}
                    <span
                      class="px-1.5 py-0.5 rounded-full bg-success-container text-on-success-container font-label text-label-sm font-bold"
                    >
                      {{ team.grade }}
                    </span>
                  </span>
                </td>
                <td class="px-gutter-md py-gutter-sm">
                  <span
                    class="inline-flex items-center px-gutter-sm py-0.5 rounded-full font-label text-label-sm font-bold"
                    :class="
                      team.gate === 'PASSED'
                        ? 'bg-success-container text-on-success-container'
                        : 'bg-light-error-container text-light-on-error-container'
                    "
                  >
                    {{ team.gate }}
                  </span>
                </td>
                <td
                  class="px-gutter-md py-gutter-sm font-mono text-mono-sm font-semibold text-light-on-surface text-right tabular-nums whitespace-nowrap"
                >
                  {{ formatEnergyCost(team.avoidableWasteKwh, team.wasteCostUsd) }}
                </td>
                <td
                  class="px-gutter-md py-gutter-sm font-mono text-mono-sm text-light-on-surface text-right tabular-nums whitespace-nowrap"
                >
                  {{
                    team.co2EmissionsKgYr.toLocaleString('en-US', {
                      minimumFractionDigits: 1,
                      maximumFractionDigits: 1
                    })
                  }}
                  kg
                </td>
                <td v-if="store.canManageTeams" class="px-gutter-md py-gutter-sm text-right">
                  <RouterLink
                    :to="`/teams/manage?mode=update&id=${team.id}`"
                    class="inline-block px-gutter-sm py-1 rounded bg-light-primary text-light-on-primary font-label text-label-sm font-bold shadow-sm hover:bg-light-primary-container transition-colors duration-state-change"
                  >
                    Update
                  </RouterLink>
                </td>
              </tr>

              <tr v-if="pagedTeams.length === 0">
                <td
                  :colspan="store.canManageTeams ? 10 : 9"
                  class="px-gutter-md py-8 text-center font-body text-body-sm text-light-on-surface-variant"
                >
                  No matching teams found.
                </td>
              </tr>
            </tbody>
          </table>
        </div>

        <DataPagination
          v-model:current-page="currentPage"
          :total-items="filteredTeams.length"
          :per-page="perPage"
          aria-label="Teams pagination"
          empty-label="No matching teams"
        />
      </div>
    </section>
  </AppShell>
</template>
