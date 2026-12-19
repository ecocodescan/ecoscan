<script setup lang="ts">
import { computed, onMounted } from 'vue';
import { RouterLink } from 'vue-router';
import AppShell from '@/components/AppShell.vue';
import BreadcrumbBar from '@/components/BreadcrumbBar.vue';
import HeroBanner from '@/components/HeroBanner.vue';
import KpiCard from '@/components/KpiCard.vue';
import MultiMetricTrendsChart from '@/components/MultiMetricTrendsChart.vue';
import RealWorldImpactSection from '@/components/RealWorldImpactSection.vue';
import SeverityDonutChart from '@/components/SeverityDonutChart.vue';
import { useTelemetryStore } from '@/stores/telemetry';
import { formatEnergyCost, slugifyTeamName } from '@/utils/calculations';

import { useResource } from '@/api/queries';
import type { TeamSummary } from '@/types/telemetry';
const store = useTelemetryStore();
onMounted(() => void store.hydrateFromApiIfConfigured());
const ov = computed(() => store.overview);
const hasTelemetry = computed(() => ov.value.reposCount > 0 || ov.value.teamsCount > 0);
const leaders = useResource<{ items: TeamSummary[] }>(
  () => 'getLeaderboard',
  () => ({ limit: 3 }),
  () => ({ items: store.topTeamsByScore }),
  () => hasTelemetry.value
);
const lowestWaste = useResource<{ items: TeamSummary[] }>(
  () => 'getLeaderboard',
  () => ({ sort: 'waste', limit: 3 }),
  () => ({ items: store.topTeamsByLowestWaste }),
  () => hasTelemetry.value
);
const blankTrend = [
  { label: '10D Trend', value: '—', positive: true },
  { label: 'Month Trend', value: '—', positive: true },
  { label: 'Quarter Trend', value: '—', positive: true }
];
</script>

<template>
  <AppShell active-nav="overview">
    <BreadcrumbBar :items="[{ label: 'Overview' }]" />

    <HeroBanner
      spacious
      banner-label="Overview Banner"
      title="Organization Sustainability & Carbon Command Center"
      :subtitle="`Executive telemetry across ${ov.teamsCount} engineering teams and ${ov.reposCount} repositories tracking Eco-Score, Energy & Cost, CO2, and SCI.`"
    />

    <section
      v-if="!hasTelemetry && !store.isLoading"
      aria-label="Empty Telemetry State"
      class="bg-light-surface-container-lowest border border-light-outline-variant rounded-md p-gutter-lg shadow-sm flex flex-wrap items-center justify-between gap-gutter-md"
    >
      <div>
        <h2 class="font-headline text-headline-md text-light-on-surface">
          No telemetry ingested yet for {{ ov.organizationName }}
        </h2>
        <p class="font-body text-body-sm text-light-on-surface-variant">
          No repositories have published results yet. Register an engineering team or run
          <code class="font-mono text-mono-sm text-light-primary">ecoscan scan --api-url</code>
          to populate live sustainability metrics.
        </p>
      </div>
      <RouterLink
        v-if="store.canManageTeams"
        to="/teams/manage?mode=register"
        class="inline-flex items-center gap-gutter-xs px-gutter-md py-gutter-sm rounded bg-light-primary text-light-on-primary font-label text-label-lg font-bold hover:bg-light-primary-container transition-colors"
      >
        <span class="material-symbols-outlined text-title-md" aria-hidden="true">group_add</span>
        <span>Register Team</span>
      </RouterLink>
    </section>

    <p v-if="store.isLoading" role="status">Loading organization telemetry…</p>
    <template v-else-if="hasTelemetry">
      <!-- 6 KPI Cards -->
      <section
        aria-label="Organization KPIs"
        class="metric-grid grid grid-cols-1 md:grid-cols-3 lg:grid-cols-6 gap-gutter-md items-stretch"
      >
        <KpiCard
          title="Eco-Score"
          :history="ov.trends" metric="score"
          :value="ov.grade === 'N/A' ? '—' : ov.ecoScore.toFixed(1)"
          :badge="`Grade ${ov.grade}`"
          badge-tone="success"
          icon-bg-tone="success"
          value-tone="primary"
          :trends="
            hasTelemetry
              ? [
                  { label: '10D Trend', value: '▲ +1.2%', positive: true },
                  { label: 'Month Trend', value: '▲ +2.4%', positive: true },
                  { label: 'Quarter Trend', value: '▲ +6.8%', positive: true }
                ]
              : blankTrend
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
              <path
                d="M11 20A7 7 0 0 1 9.8 6.1C15.5 5 17 4.48 19 2c1 2 2 4.18 2 8 0 5.5-4.78 10-10 10Z"
              />
              <path d="M2 21c0-3 1.85-5.36 5.08-6C9.5 14.52 12 13 13 12" />
            </svg>
          </template>
        </KpiCard>

        <KpiCard class="compact-value"
          title="Energy & Cost"
          :history="ov.trends" metric="energy"
          :value="ov.avoidableWasteKwh.toLocaleString('en-US')"
          unit="kWh"
          :badge="`$${ov.wasteCostUsd.toLocaleString('en-US')}`"
          badge-tone="success"
          icon-bg-tone="error"
          :trends="
            hasTelemetry
              ? [
                  { label: '10D Trend', value: '▼ -2.1%', positive: false },
                  { label: 'Month Trend', value: '▲ +5.4%', positive: true },
                  { label: 'Quarter Trend', value: '▲ +14.0%', positive: true }
                ]
              : blankTrend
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
              <polygon points="13 2 3 14 12 14 11 22 21 10 12 10 13 2" />
            </svg>
          </template>
        </KpiCard>

        <KpiCard
          title="CO2 Emissions"
          :history="ov.trends" metric="co2"
          :value="ov.co2EmissionsKgYr.toLocaleString('en-US')"
          unit="kg/yr"
          icon-bg-tone="success"
          :trends="
            hasTelemetry
              ? [
                  { label: '10D Trend', value: '▲ +1.8%', positive: true },
                  { label: 'Month Trend', value: '▲ +4.6%', positive: true },
                  { label: 'Quarter Trend', value: '▲ +11.0%', positive: true }
                ]
              : blankTrend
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
          title="SCI"
          :history="ov.trends" metric="sci"
          :value="
            (store.coverage?.modeled ?? 0) > 0 || store.dataMode === 'mock'
              ? ov.sciGPer1kReq.toFixed(2)
              : 'Unavailable'
          "
          unit="g/1k req"
          icon-bg-tone="warning"
          :trends="
            hasTelemetry
              ? [
                  { label: '10D Trend', value: '▲ +0.04', positive: true },
                  { label: 'Month Trend', value: '▼ -0.08', positive: false },
                  { label: 'Quarter Trend', value: '▲ +0.21', positive: true }
                ]
              : blankTrend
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
              <path d="M22 12h-4l-3 9L9 3l-3 9H2" />
            </svg>
          </template>
        </KpiCard>

        <KpiCard
          title="Teams & Repos"
          :value="String(ov.teamsCount)"
          unit="teams"
          :badge="`${ov.reposCount} repos`"
          badge-tone="info"
          icon-bg-tone="info"
          :trends="
            hasTelemetry
              ? [
                  { label: '10D Trend', value: '▲ +2', positive: true },
                  { label: 'Month Trend', value: '▲ +4', positive: true },
                  { label: 'Quarter Trend', value: '▲ +9', positive: true }
                ]
              : blankTrend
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

        <KpiCard class="compact-value"
          title="Quality Gates"
          :value="`${ov.qualityGatePassRate.toFixed(1)}%`"
          :badge="`${ov.passedGatesCount}/${store.coverage?.scanned ?? ov.reposCount} passed`"
          badge-tone="success"
          icon-bg-tone="success"
          :trends="
            hasTelemetry
              ? [
                  { label: '10D Trend', value: '▼ -1.4%', positive: false },
                  { label: 'Month Trend', value: '▲ +3.1%', positive: true },
                  { label: 'Quarter Trend', value: '▲ +8.5%', positive: true }
                ]
              : blankTrend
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

      <RealWorldImpactSection :impact="ov.realWorldImpact" />

      <MultiMetricTrendsChart :trends="ov.trends" />

      <!-- Bottom Row: Severity Breakdown + Top Performing Teams -->
      <section class="grid grid-cols-1 lg:grid-cols-12 gap-gutter-md items-stretch">
        <div class="lg:col-span-5">
          <SeverityDonutChart
            :severity="ov.severity"
            :subtitle="`${ov.severity.total.toLocaleString('en-US')} open findings across ${ov.reposCount} repositories`"
          />
        </div>

        <article
          class="lg:col-span-7 h-full bg-light-surface-container-lowest border border-light-outline-variant rounded-md p-gutter-lg shadow-sm flex flex-col justify-between gap-gutter-md"
        >
          <header class="flex items-center justify-between">
            <div>
              <h2
                class="font-headline text-headline-md text-light-on-surface"
                data-design-text-token="headline-md"
              >
                Top Performing Teams
              </h2>
              <p
                class="font-body text-body-sm text-light-on-surface-variant"
                data-design-text-token="body-sm"
              >
                Standout engineering teams by Eco-Score and lowest energy cost waste
              </p>
            </div>
            <RouterLink
              to="/leaderboard"
              class="font-label text-label-sm font-bold text-light-primary hover:underline"
            >
              Full Leaderboard →
            </RouterLink>
          </header>

          <div class="grid grid-cols-1 md:grid-cols-2 gap-gutter-md items-stretch">
            <div class="overflow-hidden rounded border border-light-outline-variant flex flex-col">
              <table
                data-component-id="table-standard"
                data-component-type="table"
                data-component-variant="standard"
                class="w-full flex-1 text-left border-collapse"
              >
                <thead class="bg-success-container/35 border-b border-light-outline-variant">
                  <tr>
                    <th
                      scope="col"
                      class="px-2.5 py-gutter-xs font-label text-label-sm font-bold uppercase text-light-primary"
                    >
                      Team
                    </th>
                    <th
                      scope="col"
                      class="px-2.5 py-gutter-xs font-label text-label-sm font-bold uppercase text-light-primary text-right"
                    >
                      Score
                    </th>
                  </tr>
                </thead>
                <tbody class="divide-y divide-light-outline-variant">
                  <tr
                    v-for="(team, idx) in leaders.data.value?.items"
                    :key="`top-score-${team.id}`"
                    class="hover:bg-success-container/45 transition-colors duration-state-change"
                  >
                    <td
                      class="px-2.5 py-gutter-sm font-body text-body-sm font-semibold whitespace-nowrap"
                    >
                      <RouterLink
                        :to="`/teams/${slugifyTeamName(team.name)}`"
                        class="text-light-primary hover:underline"
                      >
                        #{{ idx + 1 }} {{ team.name }}
                      </RouterLink>
                    </td>
                    <td class="px-2.5 py-gutter-sm text-right whitespace-nowrap">
                      <span
                        class="inline-flex items-center gap-1 font-mono text-mono-sm font-bold text-success tabular-nums"
                      >
                        {{ team.score.toFixed(1) }}
                        <span
                          class="px-1.5 rounded bg-success-container text-on-success-container font-label text-label-sm"
                        >
                          {{ team.grade }}
                        </span>
                      </span>
                    </td>
                  </tr>
                </tbody>
              </table>
            </div>

            <div
              class="overflow-hidden rounded border border-light-outline-variant flex flex-col"
            >
              <table
                data-component-id="table-standard"
                data-component-type="table"
                data-component-variant="standard"
                class="w-full flex-1 text-left border-collapse"
              >
                <thead class="bg-success-container/35 border-b border-light-outline-variant">
                  <tr>
                    <th
                      scope="col"
                      class="px-2.5 py-gutter-xs font-label text-label-sm font-bold uppercase text-light-primary"
                    >
                      Team
                    </th>
                    <th
                      scope="col"
                      class="px-2.5 py-gutter-xs font-label text-label-sm font-bold uppercase text-light-primary text-right"
                    >
                      Cost
                    </th>
                  </tr>
                </thead>
                <tbody class="divide-y divide-light-outline-variant">
                  <tr
                    v-for="(team, idx) in lowestWaste.data.value?.items"
                    :key="`low-waste-${team.id}`"
                    class="hover:bg-success-container/45 transition-colors duration-state-change"
                  >
                    <td
                      class="px-2.5 py-gutter-sm font-body text-body-sm font-semibold whitespace-nowrap"
                    >
                      <RouterLink
                        :to="`/teams/${slugifyTeamName(team.name)}`"
                        class="text-light-primary hover:underline"
                      >
                        #{{ idx + 1 }} {{ team.name }}
                      </RouterLink>
                    </td>
                    <td
                      class="px-2.5 py-gutter-sm font-mono text-mono-sm font-bold text-success text-right tabular-nums whitespace-nowrap"
                    >
                      {{ formatEnergyCost(team.avoidableWasteKwh, team.wasteCostUsd) }}
                    </td>
                  </tr>
                </tbody>
              </table>
            </div>
          </div>
        </article>
      </section>
    </template>
  </AppShell>
</template>
