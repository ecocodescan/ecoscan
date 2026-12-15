<script setup lang="ts">
import { computed, onMounted, ref, watch } from 'vue';
import { RouterLink, useRoute } from 'vue-router';
import AppShell from '@/components/AppShell.vue';
import BreadcrumbBar from '@/components/BreadcrumbBar.vue';
import DataPagination from '@/components/DataPagination.vue';
import HeroBanner from '@/components/HeroBanner.vue';
import KpiCard from '@/components/KpiCard.vue';
import MultiMetricTrendsChart from '@/components/MultiMetricTrendsChart.vue';
import RealWorldImpactSection from '@/components/RealWorldImpactSection.vue';
import SeverityDonutChart from '@/components/SeverityDonutChart.vue';
import { useTelemetryStore } from '@/stores/telemetry';
import { formatEnergyCost } from '@/utils/calculations';

const route = useRoute();
const store = useTelemetryStore();

const searchQuery = ref('');
const currentPage = ref(1);
const perPage = 10;

const team = computed(() => {
  const param =
    (route.params.teamName as string | undefined) ?? (route.query.team as string | undefined) ?? '';
  return store.getTeamByNameOrId(param);
});

const teamRank = computed(() => {
  if (!team.value) return 1;
  const sorted = [...store.teams].sort((a, b) => b.score - a.score);
  return Math.max(1, sorted.findIndex((t) => t.id === team.value!.id) + 1);
});

const teamRepos = computed(() => (team.value ? store.getRepositoriesForTeam(team.value.id) : []));

const cleanestRepos = computed(() => [...teamRepos.value].sort((a, b) => b.score - a.score).slice(0, 3));

const passedRepoCount = computed(() => teamRepos.value.filter((r) => r.gate === 'PASSED').length);

const gatePassRatePct = computed(() =>
  teamRepos.value.length ? Math.round((passedRepoCount.value / teamRepos.value.length) * 100) : 100
);

const filteredRepos = computed(() => {
  const q = searchQuery.value.trim().toLowerCase();
  return teamRepos.value.filter(
    (r) => !q || r.name.toLowerCase().includes(q) || r.language.toLowerCase().includes(q)
  );
});

const pagedRepos = computed(() => {
  const totalPages = Math.max(1, Math.ceil(filteredRepos.value.length / perPage));
  if (currentPage.value > totalPages) currentPage.value = totalPages;
  const start = (currentPage.value - 1) * perPage;
  return filteredRepos.value.slice(start, start + perPage);
});

async function refreshTeamDetail() {
  const param =
    (route.params.teamName as string | undefined) ?? (route.query.team as string | undefined) ?? '';
  if (param) {
    await store.fetchTeamDetailAsync(param);
  }
}

onMounted(() => void refreshTeamDetail());
watch(
  () => route.params.teamName,
  () => void refreshTeamDetail()
);
</script>

<template>
  <AppShell active-nav="teams">
    <template v-if="team">
      <BreadcrumbBar
        :items="[{ label: 'Overview', to: '/' }, { label: 'Teams', to: '/teams' }, { label: team.name }]"
      />

      <HeroBanner
        banner-label="Team Banner"
        :title="team.name"
        subtitle="Engineering team sustainability telemetry, real-world impact equivalents, and repository-level Eco-Score rankings."
      >
        <template #meta>
          <span
            class="inline-flex items-center px-gutter-sm py-0.5 rounded-full bg-light-on-primary/15 text-light-on-primary font-body text-body-sm font-medium"
          >
            <template v-if="store.dataMode === 'mock'">Rank #{{ teamRank }} · </template>Led by
            {{ team.lead }} · {{ team.membersCount }} Engineers · {{ teamRepos.length }} Repositories
          </span>
        </template>
        <template #actions>
          <RouterLink
            v-if="store.canManageTeams"
            :to="`/teams/manage?mode=update&id=${team.id}`"
            class="inline-flex items-center gap-gutter-sm px-gutter-md py-gutter-sm rounded bg-success-container text-on-success-container font-label text-label-lg font-bold shadow-sm hover:bg-light-secondary-container transition-colors duration-state-change"
          >
            <span class="material-symbols-outlined text-title-md" aria-hidden="true">edit</span>
            <span>Update Team</span>
          </RouterLink>
        </template>
      </HeroBanner>
      <div class="toolbar">
        <RouterLink :to="{ path: '/scans', query: { team: team.id } }">Scan history</RouterLink>
        <RouterLink :to="{ path: '/repositories', query: { team: team.id } }"
          >Repository directory</RouterLink
        >
        <RouterLink :to="{ path: '/reports', query: { team: team.id } }">Team report</RouterLink>
      </div>

      <section
        aria-label="Team KPIs"
        class="metric-grid grid grid-cols-1 md:grid-cols-3 lg:grid-cols-6 gap-gutter-md items-stretch"
      >
        <KpiCard
          title="Eco-Score"
          :value="team.score.toFixed(1)"
          :badge="`Grade ${team.grade}`"
          badge-tone="success"
          icon-bg-tone="success"
          value-tone="primary"
          :trends="[
            { label: 'Month Trend', value: '▲ +2.8%', positive: true },
            { label: 'Quarter Trend', value: '▲ +7.4%', positive: true }
          ]"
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
              <path
                d="M11 20A7 7 0 0 1 9.8 6.1C15.5 5 17 4.48 19 2c1 2 2 4.18 2 8 0 5.5-4.78 10-10 10Z"
              />
              <path d="M2 21c0-3 1.85-5.36 5.08-6C9.5 14.52 12 13 13 12" />
            </svg>
          </template>
        </KpiCard>

        <KpiCard
          title="Energy & Cost"
          :value="team.avoidableWasteKwh.toLocaleString('en-US')"
          unit="kWh"
          :badge="`$${team.wasteCostUsd.toLocaleString('en-US')}`"
          badge-tone="success"
          icon-bg-tone="error"
          :trends="[
            { label: 'Month Trend', value: '▲ +6.1%', positive: true },
            { label: 'Quarter Trend', value: '▲ +15.2%', positive: true }
          ]"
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
              <polygon points="13 2 3 14 12 14 11 22 21 10 12 10 13 2" />
            </svg>
          </template>
        </KpiCard>

        <KpiCard
          title="CO2 Emissions"
          :value="team.co2EmissionsKgYr.toFixed(1)"
          unit="kg/yr"
          icon-bg-tone="success"
          :trends="[
            { label: 'Month Trend', value: '▲ +5.2%', positive: true },
            { label: 'Quarter Trend', value: '▲ +12.8%', positive: true }
          ]"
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
          title="SCI"
          :value="team.gate === 'PENDING' ? 'Unavailable' : team.sciGPer1kReq.toFixed(2)"
          unit="g/1k req"
          icon-bg-tone="warning"
          :trends="[
            { label: 'Month Trend', value: '▲ +0.11', positive: true },
            { label: 'Quarter Trend', value: '▲ +0.29', positive: true }
          ]"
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
              <path d="M22 12h-4l-3 9L9 3l-3 9H2" />
            </svg>
          </template>
        </KpiCard>

        <KpiCard
          title="Team & Repos"
          :value="String(team.membersCount)"
          unit="devs"
          :badge="`${teamRepos.length} repos`"
          badge-tone="info"
          icon-bg-tone="info"
          :trends="[
            { label: 'Month Trend', value: '▲ +1', positive: true },
            { label: 'Quarter Trend', value: '▲ +3', positive: true }
          ]"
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
          title="Quality Gates"
          :value="`${gatePassRatePct}%`"
          :badge="`${passedRepoCount}/${teamRepos.length} passed`"
          :badge-tone="
            team.gate === 'PENDING' ? 'warning' : team.gate === 'PASSED' ? 'success' : 'error'
          "
          icon-bg-tone="success"
          :trends="[
            { label: 'Month Trend', value: '▲ +4.0%', positive: true },
            { label: 'Quarter Trend', value: '▲ +9.5%', positive: true }
          ]"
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

      <RealWorldImpactSection
        :impact="team.realWorldImpact"
        subtitle="Annualized team savings and emissions translated into tangible real-world equivalents"
      />

      <MultiMetricTrendsChart
        :trends="team.trends"
        title="Team Sustainability & Carbon Trends"
        aria-label="Team Sustainability Market Trends"
      />

      <section class="grid grid-cols-1 lg:grid-cols-12 gap-gutter-md items-stretch">
        <div class="lg:col-span-5">
          <SeverityDonutChart
            :severity="team.severity"
            :subtitle="`${team.severity.total} open findings across ${teamRepos.length} team repositories`"
          />
        </div>

        <article
          class="lg:col-span-7 h-full bg-light-surface-container-lowest border border-light-outline-variant rounded-md p-gutter-lg shadow-sm flex flex-col justify-between gap-gutter-md"
        >
          <header class="flex flex-wrap items-center justify-between gap-gutter-sm">
            <div>
              <h2
                class="font-headline text-headline-md text-light-on-surface"
                data-design-text-token="headline-md"
              >
                Team Profile &amp; Top 3 Cleanest Repos
              </h2>
              <p
                class="font-body text-body-sm text-light-on-surface-variant"
                data-design-text-token="body-sm"
              >
                Lead: {{ team.lead }} · Languages: {{ team.languages.join(', ') }}
              </p>
            </div>
            <a
              v-if="team.confluenceUrl"
              :href="team.confluenceUrl"
              target="_blank"
              rel="noopener noreferrer"
              class="font-label text-label-sm font-bold text-light-primary hover:underline"
            >
              Team Wiki →
            </a>
          </header>

          <div class="overflow-hidden rounded border border-light-outline-variant">
            <table
              data-component-id="table-standard"
              data-component-type="table"
              data-component-variant="standard"
              class="w-full text-left border-collapse"
            >
              <thead class="bg-light-surface-container-low border-b border-light-outline-variant">
                <tr>
                  <th
                    scope="col"
                    class="px-gutter-sm py-gutter-xs font-label text-label-sm uppercase text-light-on-surface-variant"
                  >
                    Repository
                  </th>
                  <th
                    scope="col"
                    class="px-gutter-sm py-gutter-xs font-label text-label-sm uppercase text-light-on-surface-variant"
                  >
                    Eco-Score
                  </th>
                  <th
                    scope="col"
                    class="px-gutter-sm py-gutter-xs font-label text-label-sm uppercase text-light-on-surface-variant text-right"
                  >
                    Energy &amp; Cost
                  </th>
                  <th
                    scope="col"
                    class="px-gutter-sm py-gutter-xs font-label text-label-sm uppercase text-light-on-surface-variant text-right"
                  >
                    CO2 / yr
                  </th>
                </tr>
              </thead>
              <tbody class="divide-y divide-light-outline-variant">
                <tr
                  v-for="(repo, idx) in cleanestRepos"
                  :key="repo.name"
                  class="hover:bg-success-container/45 transition-colors duration-state-change"
                >
                  <td
                    class="px-gutter-sm py-gutter-sm font-mono text-mono-sm font-semibold text-light-primary whitespace-nowrap"
                  >
                    <RouterLink
                      :to="`/repositories/detail?repo=${encodeURIComponent(repo.name)}`"
                      class="hover:underline"
                    >
                      #{{ idx + 1 }} {{ repo.name }}
                    </RouterLink>
                  </td>
                  <td class="px-gutter-sm py-gutter-sm whitespace-nowrap">
                    <span
                      class="inline-flex items-center gap-1 font-mono text-mono-sm font-bold text-success tabular-nums"
                    >
                      {{ repo.score.toFixed(1) }}
                      <span
                        class="px-1.5 rounded bg-success-container text-on-success-container font-label text-label-sm"
                      >
                        {{ repo.grade }}
                      </span>
                    </span>
                  </td>
                  <td
                    class="px-gutter-sm py-gutter-sm font-mono text-mono-sm text-light-on-surface text-right tabular-nums whitespace-nowrap"
                  >
                    {{ formatEnergyCost(repo.avoidableWasteKwh, repo.wasteCostUsd) }}
                  </td>
                  <td
                    class="px-gutter-sm py-gutter-sm font-mono text-mono-sm text-light-on-surface text-right tabular-nums whitespace-nowrap"
                  >
                    {{ repo.co2KgYr.toFixed(1) }} kg
                  </td>
                </tr>
              </tbody>
            </table>
          </div>
        </article>
      </section>

      <!-- Full-Width Team Repositories Table -->
      <section aria-label="Team Repositories Table">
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
                Team Repositories
              </h2>
              <p
                class="font-body text-body-sm text-light-on-surface-variant"
                data-design-text-token="body-sm"
              >
                All repositories owned by {{ team.name }} with Eco-Score, cost waste, CO2, and direct
                repository links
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
                type="text"
                aria-label="Search repository"
                placeholder="Search repository..."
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
                    Repository
                  </th>
                  <th
                    scope="col"
                    class="px-gutter-md py-gutter-sm font-label text-label-sm font-bold uppercase text-light-primary"
                  >
                    Language
                  </th>
                  <th
                    scope="col"
                    class="px-gutter-md py-gutter-sm font-label text-label-sm font-bold uppercase text-light-primary"
                  >
                    Eco-Score
                  </th>
                  <th
                    scope="col"
                    class="px-gutter-md py-gutter-sm font-label text-label-sm font-bold uppercase text-light-primary"
                  >
                    Quality Gate
                  </th>
                  <th
                    scope="col"
                    class="px-gutter-md py-gutter-sm font-label text-label-sm font-bold uppercase text-light-primary text-right"
                  >
                    Cost Waste
                  </th>
                  <th
                    scope="col"
                    class="px-gutter-md py-gutter-sm font-label text-label-sm font-bold uppercase text-light-primary text-right"
                  >
                    CO2 / yr
                  </th>
                  <th
                    scope="col"
                    class="px-gutter-md py-gutter-sm font-label text-label-sm font-bold uppercase text-light-primary text-right"
                  >
                    Open Issues
                  </th>
                  <th
                    scope="col"
                    class="px-gutter-md py-gutter-sm font-label text-label-sm font-bold uppercase text-light-primary text-right"
                  >
                    Repo Link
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
                        repo.gate === 'PENDING'
                          ? 'bg-amber-100 text-amber-900'
                          : repo.gate === 'PASSED'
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
              </tbody>
            </table>
          </div>

          <DataPagination
            v-model:current-page="currentPage"
            :total-items="filteredRepos.length"
            :per-page="perPage"
            aria-label="Team repositories pagination"
            empty-label="No matching repositories"
          />
        </div>
      </section>
    </template>
    <section
      v-else
      class="bg-light-surface-container-lowest border border-light-outline-variant rounded-lg p-gutter-xl text-center flex flex-col items-center gap-gutter-md"
    >
      <h1 class="font-headline text-headline-lg text-light-on-surface">No team telemetry found</h1>
      <p class="font-body text-body-md text-light-on-surface-variant max-w-lg">
        No engineering teams are registered in this workspace yet. Register your first team or run the
        EcoScan CLI scanner to ingest real repository telemetry.
      </p>
      <div class="flex items-center gap-gutter-sm">
        <RouterLink
          v-if="store.canManageTeams"
          to="/teams/manage?mode=register"
          class="px-gutter-md py-gutter-sm rounded bg-light-primary text-light-on-primary font-label text-label-lg"
        >
          Register Team
        </RouterLink>
        <RouterLink
          to="/teams"
          class="px-gutter-md py-gutter-sm rounded border border-light-outline-variant text-light-on-surface font-label text-label-lg"
        >
          Back to Teams
        </RouterLink>
      </div>
    </section>
  </AppShell>
</template>
