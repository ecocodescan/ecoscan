<script setup lang="ts">
import { computed, ref } from 'vue';
import { RouterLink } from 'vue-router';
import DirectoryView from '@/features/directory/DirectoryView.vue';
import Challenge from '@/features/Challenge.vue';
import AppShell from '@/components/AppShell.vue';
import BreadcrumbBar from '@/components/BreadcrumbBar.vue';
import CarbonChallengeModal from '@/components/CarbonChallengeModal.vue';
import DataPagination from '@/components/DataPagination.vue';
import HeroBanner from '@/components/HeroBanner.vue';
import KpiCard from '@/components/KpiCard.vue';
import { useTelemetryStore } from '@/stores/telemetry';
import { computeEcoGrade, slugifyTeamName } from '@/utils/calculations';

type SortKey = 'reposCount' | 'score' | 'avoidableWasteKwh' | 'wasteCostUsd' | 'co2SavedKgYr';

const store = useTelemetryStore();

const searchQuery = ref('');
const gateFilter = ref<'ALL' | 'PASSED' | 'FAILED'>('ALL');
const gradeFilter = ref<'ALL' | 'A' | 'B' | 'CD'>('ALL');
const sortKey = ref<SortKey>('score');
const sortDir = ref<'asc' | 'desc'>('desc');
const currentPage = ref(1);
const perPage = 10;

const avgScore = computed(() => {
  if (!store.teams.length) return 0;
  return Number((store.teams.reduce((acc, t) => acc + t.score, 0) / store.teams.length).toFixed(1));
});

const totalWasteKwh = computed(() => store.teams.reduce((acc, t) => acc + t.avoidableWasteKwh, 0));
const totalWasteCost = computed(() => store.teams.reduce((acc, t) => acc + t.wasteCostUsd, 0));
const totalCo2Saved = computed(() => store.teams.reduce((acc, t) => acc + t.co2SavedKgYr, 0));
const passedTeamsCount = computed(() => store.teams.filter((t) => t.gate === 'PASSED').length);
const passRatePct = computed(() =>
  store.teams.length ? ((passedTeamsCount.value / store.teams.length) * 100).toFixed(1) : '0.0'
);
const emptyTrends = [
  { label: 'Month Trend', value: '—', positive: true },
  { label: 'Quarter Trend', value: '—', positive: true }
];

const podiumTeams = computed(() =>
  store.teams
    .filter((t) => t.gate !== 'PENDING')
    .sort((a, b) => b.score - a.score)
    .slice(0, 3)
);

const filteredTeams = computed(() => {
  const q = searchQuery.value.trim().toLowerCase();
  return [...store.teams]
    .filter((t) => {
      const matchesQuery = !q || t.name.toLowerCase().includes(q) || t.lead.toLowerCase().includes(q);
      const matchesGate = gateFilter.value === 'ALL' || t.gate === gateFilter.value;
      const matchesGrade =
        gradeFilter.value === 'ALL' ||
        (gradeFilter.value === 'A' && t.score >= 85) ||
        (gradeFilter.value === 'B' && t.score >= 75 && t.score < 85) ||
        (gradeFilter.value === 'CD' && t.score < 75);
      return t.gate !== 'PENDING' && matchesQuery && matchesGate && matchesGrade;
    })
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

function toggleSort(key: SortKey) {
  if (sortKey.value === key) {
    sortDir.value = sortDir.value === 'asc' ? 'desc' : 'asc';
  } else {
    sortKey.value = key;
    sortDir.value = key === 'avoidableWasteKwh' || key === 'wasteCostUsd' ? 'asc' : 'desc';
  }
  currentPage.value = 1;
}

function sortIcon(key: SortKey): string {
  if (sortKey.value !== key) return 'unfold_more';
  return sortDir.value === 'asc' ? 'arrow_upward' : 'arrow_downward';
}

function ariaSort(key: SortKey): 'ascending' | 'descending' | 'none' {
  if (sortKey.value !== key) return 'none';
  return sortDir.value === 'asc' ? 'ascending' : 'descending';
}

function gradeBadgeClass(grade: string): string {
  if (grade === 'A') return 'bg-success-container text-on-success-container';
  if (grade === 'B') return 'bg-info-container text-on-info-container';
  return 'bg-warning-container text-on-warning-container';
}
</script>

<template>
  <DirectoryView
    v-if="
      store.dataMode === 'api' || store.repositories.length > 500 || Object.keys($route.query).length > 0
    "
  />
  <AppShell v-else active-nav="leaderboard">
    <BreadcrumbBar :items="[{ label: 'Overview', to: '/' }, { label: 'Leaderboard' }]" />

    <HeroBanner
      banner-label="Leaderboard Banner"
      title="Green Engineering Leaderboard"
      subtitle="Organization sustainability rankings, energy cost efficiency, and annual CO2 savings across engineering teams."
      :compact="true"
    >
      <template #actions>
        <button
          type="button"
          data-testid="carbon-challenge-btn"
          aria-label="View Carbon Challenge baseline rules"
          class="inline-flex items-center gap-gutter-xs px-gutter-md py-gutter-xs rounded-full bg-light-secondary-container text-light-on-secondary-container hover:brightness-95 font-label text-label-lg font-bold whitespace-nowrap transition-all duration-state-change cursor-pointer"
          @click="store.carbonChallengeModalOpen = true"
        >
          <span class="material-symbols-outlined text-title-md" aria-hidden="true">emoji_events</span>
          <span>Carbon Challenge</span>
        </button>
      </template>
    </HeroBanner>

    <!-- 4 Summary KPI Cards -->
    <section
      aria-label="Leaderboard Summary KPIs"
      class="metric-grid grid grid-cols-1 md:grid-cols-2 lg:grid-cols-4 gap-gutter-md items-stretch"
    >
      <KpiCard
        title="Avg Eco-Score"
        :value="avgScore.toFixed(1)"
        :badge="`Grade ${computeEcoGrade(avgScore)}`"
        badge-tone="info"
        icon-bg-tone="success"
        value-tone="primary"
        :trends="
          store.teams.length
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
        title="Energy & Cost"
        :value="totalWasteKwh.toLocaleString('en-US')"
        unit="kWh"
        :badge="`$${totalWasteCost.toLocaleString('en-US')}`"
        badge-tone="warning"
        icon-bg-tone="warning"
        :trends="
          store.teams.length
            ? [
                { label: 'Month Trend', value: '▼ -8.4%', positive: true },
                { label: 'Quarter Trend', value: '▼ -16.2%', positive: true }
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
            <path d="M13 2 3 14h9l-1 8 10-12h-9l1-8z" />
          </svg>
        </template>
      </KpiCard>

      <KpiCard
        title="Annual CO2 Saved"
        :value="totalCo2Saved.toLocaleString('en-US')"
        unit="kg"
        badge="Demo estimate"
        badge-tone="success"
        icon-bg-tone="success"
        value-tone="primary"
        :trends="
          store.teams.length
            ? [
                { label: 'Month Trend', value: '▲ +11.2%', positive: true },
                { label: 'Quarter Trend', value: '▲ +24.5%', positive: true }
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
            <path d="M17.5 19H9a7 7 0 1 1 6.71-9h1.79a4.5 4.5 0 1 1 0 9Z" />
          </svg>
        </template>
      </KpiCard>

      <KpiCard
        title="Quality Gate Pass"
        :value="`${passRatePct}%`"
        :badge="`${passedTeamsCount}/${store.teams.length} passed`"
        badge-tone="success"
        icon-bg-tone="info"
        value-tone="primary"
        :trends="
          store.teams.length
            ? [
                { label: 'Month Trend', value: '▲ +3.2%', positive: true },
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
    </section>

    <!-- Top 3 Podium Cards -->
    <section
      aria-label="Top 3 Teams Podium"
      class="grid grid-cols-1 md:grid-cols-3 gap-gutter-md items-stretch"
    >
      <article
        v-for="(team, idx) in podiumTeams"
        :key="`podium-${team.id}`"
        class="h-full bg-light-surface-container-lowest rounded-md p-gutter-lg shadow-sm flex flex-col justify-between gap-gutter-md transition-transform duration-state-change ease-state-change hover:scale-[1.02] hover:shadow-md"
        :class="
          idx === 0
            ? 'border-2 border-light-primary'
            : 'border border-light-outline-variant hover:border-light-primary'
        "
      >
        <header class="flex items-center justify-between">
          <span
            class="px-gutter-sm py-0.5 rounded-full font-label text-label-sm font-bold"
            :class="
              idx === 0
                ? 'bg-success-container text-on-success-container'
                : idx === 1
                  ? 'bg-info-container text-on-info-container'
                  : 'bg-warning-container text-on-warning-container'
            "
          >
            {{ idx === 0 ? '#1 · Gold Leaf' : idx === 1 ? '#2 · Silver Canopy' : '#3 · Bronze Sprout' }}
          </span>
          <span
            class="w-9 h-9 rounded-full flex items-center justify-center shrink-0"
            :class="
              idx === 0
                ? 'bg-success-container text-on-success-container'
                : idx === 1
                  ? 'bg-info-container text-on-info-container'
                  : 'bg-warning-container text-on-warning-container'
            "
            aria-hidden="true"
          >
            <span class="material-symbols-outlined text-title-md">
              {{ idx === 0 ? 'emoji_events' : idx === 1 ? 'workspace_premium' : 'star' }}
            </span>
          </span>
        </header>

        <div>
          <h2 class="font-headline text-headline-lg font-bold text-light-on-surface">
            <RouterLink
              :to="`/teams/${slugifyTeamName(team.name)}`"
              class="hover:text-light-primary hover:underline"
            >
              {{ team.name }}
            </RouterLink>
          </h2>
          <p class="font-body text-body-sm text-light-on-surface-variant">
            Lead: {{ team.lead }} · {{ team.reposCount }} Repos · {{ team.avoidableWasteKwh }} kWh (${{
              team.wasteCostUsd
            }})
          </p>
        </div>

        <footer
          class="pt-gutter-sm border-t border-light-outline-variant flex items-center justify-between"
        >
          <span class="font-headline text-headline-md font-bold text-light-primary tabular-nums">
            {{ team.score.toFixed(1) }} Eco-Score
          </span>
          <span class="font-mono text-mono-sm font-bold text-success tabular-nums">
            {{ team.co2SavedKgYr.toLocaleString('en-US') }} kg CO2 saved
          </span>
        </footer>
      </article>
    </section>

    <!-- Paginated Full Team Rankings Table -->
    <section aria-label="Organization Team Rankings">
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
              Ordered by the selected metric. Savings are demo estimates.
            </p>
          </div>
          <div class="flex flex-wrap items-center gap-gutter-sm">
            <div class="relative w-60">
              <span
                class="material-symbols-outlined text-light-on-surface-variant absolute left-3 top-1/2 -translate-y-1/2 text-title-md"
                aria-hidden="true"
              >
                search
              </span>
              <input
                v-model="searchQuery"
                type="text"
                aria-label="Search team or lead"
                placeholder="Search team or lead..."
                class="w-full pl-9 pr-3 py-gutter-xs rounded border border-light-outline-variant bg-light-surface-container-low text-body-sm text-light-on-surface placeholder:text-light-on-surface-variant focus:border-light-primary focus:ring-1 focus:ring-light-primary"
                @input="currentPage = 1"
              />
            </div>
            <select
              v-model="gateFilter"
              aria-label="Filter by Quality Gate"
              class="px-3 py-gutter-xs rounded border border-light-outline-variant bg-light-surface-container-low text-body-sm text-light-on-surface focus:border-light-primary focus:ring-1 focus:ring-light-primary"
              @change="currentPage = 1"
            >
              <option value="ALL">All Gates</option>
              <option value="PASSED">Gate: Passed</option>
              <option value="FAILED">Gate: Failed</option>
            </select>
            <select
              v-model="gradeFilter"
              aria-label="Filter by Eco-Score Grade"
              class="px-3 py-gutter-xs rounded border border-light-outline-variant bg-light-surface-container-low text-body-sm text-light-on-surface focus:border-light-primary focus:ring-1 focus:ring-light-primary"
              @change="currentPage = 1"
            >
              <option value="ALL">All Grades</option>
              <option value="A">Grade A (85+)</option>
              <option value="B">Grade B (75–84)</option>
              <option value="CD">Grade C/D (&lt;75)</option>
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
                  :aria-sort="ariaSort('avoidableWasteKwh')"
                  class="px-gutter-md py-gutter-sm font-label text-label-sm font-bold uppercase text-light-primary text-right"
                >
                  <button
                    type="button"
                    class="inline-flex items-center justify-end gap-1 uppercase hover:text-light-primary transition-colors"
                    @click="toggleSort('avoidableWasteKwh')"
                  >
                    <span>Energy</span>
                    <span class="material-symbols-outlined text-body-sm" aria-hidden="true">
                      {{ sortIcon('avoidableWasteKwh') }}
                    </span>
                  </button>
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
                  :aria-sort="ariaSort('co2SavedKgYr')"
                  class="px-gutter-md py-gutter-sm font-label text-label-sm font-bold uppercase text-light-primary text-right"
                >
                  <button
                    type="button"
                    class="inline-flex items-center justify-end gap-1 uppercase hover:text-light-primary transition-colors"
                    @click="toggleSort('co2SavedKgYr')"
                  >
                    <span>CO2 Saved</span>
                    <span class="material-symbols-outlined text-body-sm" aria-hidden="true">
                      {{ sortIcon('co2SavedKgYr') }}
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
                v-for="(team, idx) in pagedTeams"
                :key="team.id"
                class="hover:bg-success-container/45 transition-colors duration-state-change"
              >
                <td
                  class="px-gutter-md py-gutter-sm font-headline text-body-md font-bold text-light-primary tabular-nums"
                >
                  #{{ (currentPage - 1) * perPage + idx + 1 }}
                </td>
                <td class="px-gutter-md py-gutter-sm font-body text-body-sm font-semibold">
                  <RouterLink
                    :to="`/teams/${slugifyTeamName(team.name)}`"
                    class="text-light-primary hover:underline"
                  >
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
                  {{ team.reposCount }}
                </td>
                <td
                  class="px-gutter-md py-gutter-sm font-mono text-mono-sm font-semibold text-light-on-surface tabular-nums"
                >
                  <span>{{ team.score.toFixed(1) }}</span>
                  <span
                    class="ml-1 inline-flex items-center px-1.5 py-0.5 rounded-full font-label text-label-sm font-bold"
                    :class="gradeBadgeClass(team.grade)"
                  >
                    {{ team.grade }}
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
                  class="px-gutter-md py-gutter-sm font-mono text-mono-sm text-light-on-surface text-right tabular-nums whitespace-nowrap"
                >
                  {{ team.avoidableWasteKwh.toLocaleString('en-US') }} kWh
                </td>
                <td
                  class="px-gutter-md py-gutter-sm font-mono text-mono-sm text-light-on-surface text-right tabular-nums whitespace-nowrap"
                >
                  ${{ team.wasteCostUsd.toLocaleString('en-US') }}
                </td>
                <td
                  class="px-gutter-md py-gutter-sm font-mono text-mono-sm font-semibold text-success text-right tabular-nums whitespace-nowrap"
                >
                  {{ team.co2SavedKgYr.toLocaleString('en-US') }} kg/yr
                </td>
                <td class="px-gutter-md py-gutter-sm text-right">
                  <RouterLink
                    :to="`/teams/${slugifyTeamName(team.name)}`"
                    class="inline-flex items-center gap-1 px-gutter-sm py-1 rounded bg-light-primary text-light-on-primary font-label text-label-sm font-bold hover:bg-light-primary-container transition-colors"
                  >
                    <span>View Team</span>
                  </RouterLink>
                </td>
              </tr>

              <tr v-if="pagedTeams.length === 0">
                <td
                  colspan="10"
                  class="px-gutter-md py-8 text-center font-body text-body-sm text-light-on-surface-variant"
                >
                  No teams match the current search or filters.
                </td>
              </tr>
            </tbody>
          </table>
        </div>

        <DataPagination
          v-model:current-page="currentPage"
          :total-items="filteredTeams.length"
          :per-page="perPage"
          aria-label="Leaderboard pagination"
          empty-label="No matching teams"
        />
      </div>
    </section>

    <Challenge />
    <CarbonChallengeModal />
  </AppShell>
</template>
