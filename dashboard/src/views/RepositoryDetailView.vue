<script setup lang="ts">
import { computed, onMounted, ref, watch } from 'vue';
import { useRoute } from 'vue-router';
import AppShell from '@/components/AppShell.vue';
import BreadcrumbBar from '@/components/BreadcrumbBar.vue';
import DataPagination from '@/components/DataPagination.vue';
import HeroBanner from '@/components/HeroBanner.vue';
import KpiCard from '@/components/KpiCard.vue';
import MultiMetricTrendsChart from '@/components/MultiMetricTrendsChart.vue';
import RealWorldImpactSection from '@/components/RealWorldImpactSection.vue';
import SeverityBadge from '@/components/SeverityBadge.vue';
import SeverityDonutChart from '@/components/SeverityDonutChart.vue';
import TopOffendingFilesModal from '@/components/TopOffendingFilesModal.vue';
import TopOffendingRulesModal from '@/components/TopOffendingRulesModal.vue';
import { useTelemetryStore } from '@/stores/telemetry';
import type { SeverityLevel } from '@/types/telemetry';

const route = useRoute();
const store = useTelemetryStore();

const tab = computed(() => {
  const key = String(route.query.tab || 'Summary');
  return ['Summary', 'Quality gate', 'Trends', 'Hotspots', 'Settings'].includes(key) ? key : 'Summary';
});
const searchQuery = ref('');
const severityFilter = ref<'ALL' | SeverityLevel>('ALL');
const currentPage = ref(1);
const perPage = 10;

const filesModalOpen = ref(false);
const rulesModalOpen = ref(false);

const repo = computed(() => {
  const queryRepo = (route.query.repo as string | undefined) || '';
  return store.getRepositoryByName(queryRepo);
});

const policyConditions = computed(() => {
  if (!repo.value) return [];
  const qg = repo.value.qualityGatePolicy;
  return [
    {
      label: 'Min Eco-Score',
      display: `${qg.minScore.actual.toFixed(1)} ≥ ${qg.minScore.threshold.toFixed(1)}`,
      passed: qg.minScore.passed
    },
    {
      label: 'Max SCI',
      display: `${qg.maxSci.actual.toFixed(2)} ≤ ${qg.maxSci.threshold.toFixed(2)} g/1k`,
      passed: qg.maxSci.passed
    },
    {
      label: 'Critical Issues',
      display: qg.criticalIssues.actual === 0 ? '0 = 0' : `${qg.criticalIssues.actual} ≠ 0`,
      passed: qg.criticalIssues.passed
    },
    {
      label: 'Max SQALE EDR',
      display: `${qg.maxSqaleEdr.actual.toFixed(1)}% ${qg.maxSqaleEdr.passed ? '≤' : '>'} ${qg.maxSqaleEdr.threshold.toFixed(1)}%`,
      passed: qg.maxSqaleEdr.passed
    }
  ];
});

const filteredFindings = computed(() => {
  if (!repo.value) return [];
  const q = searchQuery.value.trim().toLowerCase();
  return repo.value.findings.filter((f) => {
    const sevMatch = severityFilter.value === 'ALL' || f.severity === severityFilter.value;
    const textMatch =
      !q ||
      f.ruleId.toLowerCase().includes(q) ||
      f.ruleName.toLowerCase().includes(q) ||
      f.location.toLowerCase().includes(q) ||
      f.suggestedFix.toLowerCase().includes(q);
    return sevMatch && textMatch;
  });
});

const pagedFindings = computed(() => {
  const totalPages = Math.max(1, Math.ceil(filteredFindings.value.length / perPage));
  if (currentPage.value > totalPages) currentPage.value = totalPages;
  const start = (currentPage.value - 1) * perPage;
  return filteredFindings.value.slice(start, start + perPage);
});

async function refreshRepositoryDetail() {
  const queryRepo = (route.query.repo as string | undefined) || '';
  if (queryRepo) {
    await store.fetchRepositoryDetailAsync(queryRepo);
  }
}

onMounted(() => void refreshRepositoryDetail());
watch(
  () => route.query.repo,
  () => void refreshRepositoryDetail()
);
</script>

<template>
  <AppShell active-nav="repositories">
    <template v-if="repo">
      <BreadcrumbBar
        :items="[
          { label: 'Overview', to: '/' },
          { label: 'Repositories', to: '/repositories' },
          { label: repo.name }
        ]"
      />

      <HeroBanner
        banner-label="Repository Banner"
        :title="repo.name"
        subtitle="Static sustainability telemetry, carbon footprint trends, and rule-level remediation findings for this repository."
      >
        <template #meta>
          <span
            class="inline-flex items-center px-gutter-sm py-0.5 rounded-full bg-light-on-primary/15 text-light-on-primary font-body text-body-sm font-medium"
          >
            Team: {{ repo.teamName }} · {{ repo.repoType }} · {{ repo.language }} +
            {{ repo.secondaryLanguage }} · Branch: {{ repo.defaultBranch }}
          </span>
        </template>
        <template #actions>
          <span
            data-testid="repo-gate-badge"
            class="inline-flex items-center gap-1 px-gutter-sm py-0.5 rounded-full font-label text-label-sm font-bold"
            :class="
              repo.gate === 'PENDING'
                ? 'bg-amber-100 text-amber-900'
                : repo.gate === 'PASSED'
                  ? 'bg-success-container text-on-success-container'
                  : 'bg-light-error-container text-light-on-error-container'
            "
          >
            <span
              class="w-1.5 h-1.5 rounded-full"
              :class="
                repo.gate === 'PENDING'
                  ? 'bg-amber-600'
                  : repo.gate === 'PASSED'
                    ? 'bg-success'
                    : 'bg-light-error'
              "
              aria-hidden="true"
            />
            Quality Gate: {{ repo.gate }}
          </span>
        </template>
      </HeroBanner>

      <nav aria-label="Repository sections" class="toolbar">
        <RouterLink
          v-for="name in ['Summary', 'Quality gate', 'Trends', 'Hotspots', 'Settings']"
          :key="name"
          :class="{ action: tab === name }"
          :aria-current="tab === name ? 'page' : undefined"
          :to="{ query: { repo: repo.name, tab: name } }"
          >{{ name }}</RouterLink
        >
        <RouterLink :to="{ path: '/findings', query: { repo: repo.name } }">Findings</RouterLink>
        <RouterLink :to="{ path: '/scans', query: { repo: repo.name } }">Scans</RouterLink>
        <RouterLink :to="{ path: '/scans', query: { repo: repo.name, view: 'branches' } }"
          >Branches</RouterLink
        >
        <RouterLink :to="{ path: '/sustainability', query: { repo: repo.name } }"
          >Sustainability</RouterLink
        >
      </nav>
      <section v-if="tab === 'Settings'" class="panel">
        <h2>{{ repo.teamName }} · {{ repo.defaultBranch }}</h2>
        <RouterLink
          v-if="store.canManageTeams"
          :to="{ path: '/teams/manage', query: { mode: 'update', id: repo.teamId } }"
          >Manage ownership</RouterLink
        >
        <RouterLink :to="{ path: '/governance', query: { repo: repo.name } }"
          >Effective policy</RouterLink
        >
        <RouterLink :to="{ path: '/reports', query: { repo: repo.name } }">Repository report</RouterLink>
        <p>Scan from the root of this checkout</p>
        <code>ecoscan scan .</code>
      </section>
      <!-- 6 Repo KPI Cards -->
      <section
        v-if="tab === 'Summary'"
        aria-label="Repository KPIs"
        class="metric-grid grid grid-cols-1 md:grid-cols-3 lg:grid-cols-6 gap-gutter-md items-stretch"
      >
        <KpiCard
          title="Eco-Score"
          :value="repo.score.toFixed(1)"
          :badge="`Grade ${repo.grade}`"
          badge-tone="success"
          icon-bg-tone="success"
          value-tone="primary"
          :trends="[
            { label: 'Month Trend', value: '▲ +3.2%', positive: true },
            { label: 'Quarter Trend', value: '▲ +8.1%', positive: true }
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
          title="Total Energy"
          :value="repo.totalEnergyKwh.toLocaleString('en-US')"
          unit="kWh/yr"
          icon-bg-tone="error"
          :trends="[
            { label: 'Month Trend', value: '▲ +4.8%', positive: true },
            { label: 'Quarter Trend', value: '▲ +12.4%', positive: true }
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
          title="Cost Waste"
          :value="`${repo.avoidableWasteKwh} kWh`"
          :badge="`$${repo.wasteCostUsd}`"
          badge-tone="success"
          icon-bg-tone="warning"
          value-tone="warning"
          :trends="[
            { label: 'Month Trend', value: '▼ -14.5%', positive: true },
            { label: 'Quarter Trend', value: '▼ -29.0%', positive: true }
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
              <path d="m21.73 18-8-14a2 2 0 0 0-3.48 0l-8 14A2 2 0 0 0 4 21h16a2 2 0 0 0 1.73-3Z" />
              <path d="M12 9v4" />
              <path d="M12 17h.01" />
            </svg>
          </template>
        </KpiCard>

        <KpiCard
          title="CO2 Emissions"
          :value="repo.co2KgYr.toFixed(1)"
          unit="kg/yr"
          icon-bg-tone="success"
          :trends="[
            { label: 'Month Trend', value: '▲ +5.4%', positive: true },
            { label: 'Quarter Trend', value: '▲ +14.0%', positive: true }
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
          :value="repo.gate === 'PENDING' ? 'Unavailable' : repo.sciGPer1kReq.toFixed(2)"
          unit="g/1k req"
          icon-bg-tone="info"
          value-tone="primary"
          :trends="[
            { label: 'Month Trend', value: '▲ +0.12', positive: true },
            { label: 'Quarter Trend', value: '▲ +0.31', positive: true }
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
          title="Quality Gate"
          :value="repo.gate"
          :badge="`${repo.openIssues} issues`"
          :badge-tone="repo.gate === 'PENDING' ? 'warning' : repo.gate === 'PASSED' ? 'info' : 'error'"
          icon-bg-tone="success"
          value-tone="primary"
          :trends="[
            { label: 'Month Trend', value: '▼ -4', positive: true },
            { label: 'Quarter Trend', value: '▼ -11', positive: true }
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

      <template v-if="tab === 'Summary' || tab === 'Quality gate'">
        <p
          v-if="repo.gate === 'PENDING'"
          role="status"
          class="p-gutter-md bg-light-surface-container-low rounded"
        >
          The quality gate is pending. Publish a scan with a carbon model to evaluate SCI.
        </p>
        <section
          v-else
          aria-label="Quality Gate Policy"
          class="bg-light-surface-container-lowest border border-light-outline-variant rounded-md px-gutter-lg py-gutter-md shadow-sm flex flex-col gap-gutter-sm"
        >
          <div class="flex flex-wrap items-center justify-between gap-gutter-sm">
            <div class="flex items-center gap-gutter-sm">
              <span
                class="material-symbols-outlined text-title-md text-light-primary"
                aria-hidden="true"
              >
                verified_user
              </span>
              <h2 class="font-headline text-title-md font-bold text-light-on-surface">
                Quality Gate Policy
              </h2>
              <span class="font-body text-body-sm text-light-on-surface-variant">
                Dashboard thresholds for
                <span class="font-mono text-mono-sm text-light-primary font-semibold">
                  {{ repo.defaultBranch }}
                </span>
              </span>
            </div>
            <span
              class="inline-flex items-center gap-1.5 px-gutter-sm py-0.5 rounded-full font-label text-label-sm font-bold"
              :class="
                repo.qualityGatePolicy.passed
                  ? 'bg-success-container text-on-success-container'
                  : 'bg-light-error-container text-light-on-error-container'
              "
            >
              <span
                class="w-1.5 h-1.5 rounded-full"
                :class="repo.qualityGatePolicy.passed ? 'bg-success' : 'bg-light-error'"
                aria-hidden="true"
              />
              {{ repo.gate }} ({{ repo.qualityGatePolicy.passedConditions }}/{{
                repo.qualityGatePolicy.totalConditions
              }}
              Conditions)
            </span>
          </div>

          <div class="grid grid-cols-2 lg:grid-cols-4 gap-gutter-sm">
            <div
              v-for="cond in policyConditions"
              :key="cond.label"
              class="px-gutter-sm py-gutter-xs rounded bg-light-surface-container-low border border-light-outline-variant/60 flex items-center justify-between gap-gutter-xs"
            >
              <div>
                <span class="font-label text-label-sm text-light-on-surface-variant block">
                  {{ cond.label }}
                </span>
                <span class="font-mono text-mono-sm font-bold text-light-on-surface tabular-nums">
                  {{ cond.display }}
                </span>
              </div>
              <span
                class="material-symbols-outlined text-title-md"
                :class="cond.passed ? 'text-success' : 'text-light-error'"
                aria-hidden="true"
              >
                {{ cond.passed ? 'check_circle' : 'cancel' }}
              </span>
            </div>
          </div>
        </section>
      </template>
      <RealWorldImpactSection
        v-if="tab === 'Summary'"
        :impact="repo.realWorldImpact"
        subtitle="Annualized repository savings and emissions translated into tangible real-world equivalents"
      />

      <MultiMetricTrendsChart
        v-if="tab === 'Trends'"
        :trends="repo.trends"
        title="Repository Sustainability & Carbon Trends"
        aria-label="Repository Sustainability Trends"
      />

      <template v-if="tab === 'Hotspots' || (store.dataMode === 'mock' && tab === 'Summary')">
        <!-- Top Offending Files & Rules (Max 5 Each + View Modal Buttons) -->
        <section
          aria-label="Top Offending Files and Rules"
          class="grid grid-cols-1 lg:grid-cols-12 gap-gutter-md items-stretch"
        >
          <article
            class="lg:col-span-6 h-full bg-light-surface-container-lowest border border-light-outline-variant rounded-md shadow-sm overflow-hidden flex flex-col justify-between"
          >
            <div>
              <header
                class="p-gutter-md border-b border-light-outline-variant flex items-center justify-between gap-gutter-sm"
              >
                <div>
                  <h2
                    class="font-headline text-headline-md text-light-on-surface"
                    data-design-text-token="headline-md"
                  >
                    Top Offending Files
                  </h2>
                  <p
                    class="font-body text-body-sm text-light-on-surface-variant"
                    data-design-text-token="body-sm"
                  >
                    Top 5 files by issue count and annualized energy waste
                  </p>
                </div>
                <div class="flex items-center gap-gutter-xs">
                  <button
                    type="button"
                    data-testid="view-top-files-btn"
                    class="inline-flex items-center gap-gutter-xs px-gutter-md py-gutter-xs rounded-full border border-light-outline-variant bg-light-surface-container-low text-light-primary hover:bg-light-surface-variant font-label text-label-sm font-semibold transition-colors duration-state-change shrink-0"
                    @click="filesModalOpen = true"
                  >
                    <span class="material-symbols-outlined text-title-md" aria-hidden="true"
                      >visibility</span
                    >
                    <span>View</span>
                  </button>
                </div>
              </header>
              <div class="overflow-x-auto">
                <table class="w-full text-left border-collapse">
                  <thead class="bg-success-container/35 border-b border-light-outline-variant">
                    <tr>
                      <th
                        scope="col"
                        class="px-gutter-md py-gutter-sm font-label text-label-sm font-bold uppercase text-light-primary"
                      >
                        File
                      </th>
                      <th
                        scope="col"
                        class="px-gutter-md py-gutter-sm font-label text-label-sm font-bold uppercase text-light-primary"
                      >
                        Issues
                      </th>
                      <th
                        scope="col"
                        class="px-gutter-md py-gutter-sm font-label text-label-sm font-bold uppercase text-light-primary"
                      >
                        Energy
                      </th>
                      <th
                        scope="col"
                        class="px-gutter-md py-gutter-sm font-label text-label-sm font-bold uppercase text-light-primary"
                      >
                        Severity
                      </th>
                    </tr>
                  </thead>
                  <tbody class="divide-y divide-light-outline-variant">
                    <tr
                      v-for="item in repo.topOffendingFiles.slice(0, 5)"
                      :key="item.filePath"
                      class="hover:bg-success-container/45 transition-colors duration-state-change"
                    >
                      <td
                        class="px-gutter-md py-gutter-sm font-mono text-mono-sm text-light-primary whitespace-nowrap"
                      >
                        {{ item.filePath }}
                      </td>
                      <td
                        class="px-gutter-md py-gutter-sm font-mono text-mono-sm font-bold text-light-on-surface tabular-nums"
                      >
                        {{ item.issues }}
                      </td>
                      <td
                        class="px-gutter-md py-gutter-sm font-mono text-mono-sm text-light-on-surface-variant tabular-nums whitespace-nowrap"
                      >
                        {{ item.energyWasteKwh }} kWh
                      </td>
                      <td class="px-gutter-md py-gutter-sm whitespace-nowrap">
                        <SeverityBadge :severity="item.topSeverity" />
                      </td>
                    </tr>
                  </tbody>
                </table>
              </div>
            </div>
          </article>

          <article
            class="lg:col-span-6 h-full bg-light-surface-container-lowest border border-light-outline-variant rounded-md shadow-sm overflow-hidden flex flex-col justify-between"
          >
            <div>
              <header
                class="p-gutter-md border-b border-light-outline-variant flex items-center justify-between gap-gutter-sm"
              >
                <div>
                  <h2
                    class="font-headline text-headline-md text-light-on-surface"
                    data-design-text-token="headline-md"
                  >
                    Top Offending Rules
                  </h2>
                  <p
                    class="font-body text-body-sm text-light-on-surface-variant"
                    data-design-text-token="body-sm"
                  >
                    Top 5 most frequently triggered sustainability rules
                  </p>
                </div>
                <div class="flex items-center gap-gutter-xs">
                  <button
                    type="button"
                    data-testid="view-top-rules-btn"
                    class="inline-flex items-center gap-gutter-xs px-gutter-md py-gutter-xs rounded-full border border-light-outline-variant bg-light-surface-container-low text-light-primary hover:bg-light-surface-variant font-label text-label-sm font-semibold transition-colors duration-state-change shrink-0"
                    @click="rulesModalOpen = true"
                  >
                    <span class="material-symbols-outlined text-title-md" aria-hidden="true"
                      >visibility</span
                    >
                    <span>View</span>
                  </button>
                </div>
              </header>
              <div class="overflow-x-auto">
                <table class="w-full text-left border-collapse">
                  <thead class="bg-success-container/35 border-b border-light-outline-variant">
                    <tr>
                      <th
                        scope="col"
                        class="px-gutter-md py-gutter-sm font-label text-label-sm font-bold uppercase text-light-primary"
                      >
                        Rule ID
                      </th>
                      <th
                        scope="col"
                        class="px-gutter-md py-gutter-sm font-label text-label-sm font-bold uppercase text-light-primary"
                      >
                        Rule Name
                      </th>
                      <th
                        scope="col"
                        class="px-gutter-md py-gutter-sm font-label text-label-sm font-bold uppercase text-light-primary"
                      >
                        Count
                      </th>
                      <th
                        scope="col"
                        class="px-gutter-md py-gutter-sm font-label text-label-sm font-bold uppercase text-light-primary"
                      >
                        Severity
                      </th>
                    </tr>
                  </thead>
                  <tbody class="divide-y divide-light-outline-variant">
                    <tr
                      v-for="item in repo.topOffendingRules.slice(0, 5)"
                      :key="item.ruleId"
                      class="hover:bg-success-container/45 transition-colors duration-state-change"
                    >
                      <td
                        class="px-gutter-md py-gutter-sm font-mono text-mono-sm font-semibold text-light-on-surface whitespace-nowrap"
                      >
                        {{ item.ruleId }}
                      </td>
                      <td
                        class="px-gutter-md py-gutter-sm font-body text-body-sm font-semibold text-light-on-surface"
                      >
                        {{ item.ruleName }}
                      </td>
                      <td
                        class="px-gutter-md py-gutter-sm font-mono text-mono-sm font-bold text-light-on-surface tabular-nums"
                      >
                        {{ item.count }}
                      </td>
                      <td class="px-gutter-md py-gutter-sm whitespace-nowrap">
                        <SeverityBadge :severity="item.severity" />
                      </td>
                    </tr>
                  </tbody>
                </table>
              </div>
            </div>
          </article>
        </section>
      </template>
      <template v-if="tab === 'Summary'">
        <!-- Severity Breakdown + Comparison vs Previous Scan -->
        <section class="grid grid-cols-1 lg:grid-cols-12 gap-gutter-md items-stretch">
          <div class="lg:col-span-5">
            <SeverityDonutChart
              :severity="repo.severity"
              :subtitle="`${repo.openIssues} open findings in this repository`"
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
                  Comparison vs Previous Scan
                </h2>
                <p
                  class="font-body text-body-sm text-light-on-surface-variant"
                  data-design-text-token="body-sm"
                >
                  Immediate delta across issues, energy, CO2 footprint, and changed files
                </p>
              </div>
              <span
                class="px-gutter-sm py-0.5 rounded-full bg-success-container text-on-success-container font-label text-label-sm font-bold"
              >
                <template v-if="store.dataMode === 'mock'"
                  >SHA-256 Cache Hit: {{ repo.scanComparison.cacheHitPct }}%</template
                >
                <template v-else>Latest scan</template>
              </span>
            </header>

            <div class="grid grid-cols-2 md:grid-cols-4 gap-gutter-sm">
              <div
                class="p-gutter-sm rounded bg-light-surface-container-low border border-light-outline-variant/60"
              >
                <span class="font-label text-label-sm text-light-on-surface-variant block"
                  >Total Issues</span
                >
                <span class="font-headline text-headline-md text-light-on-surface tabular-nums">
                  {{ repo.scanComparison.totalIssues }} open
                </span>
                <span class="font-mono text-mono-sm text-success font-bold block">
                  {{
                    repo.scanComparison.issuesDelta > 0
                      ? `+${repo.scanComparison.issuesDelta}`
                      : repo.scanComparison.issuesDelta
                  }}
                  vs prev
                </span>
              </div>
              <div
                class="p-gutter-sm rounded bg-light-surface-container-low border border-light-outline-variant/60"
              >
                <span class="font-label text-label-sm text-light-on-surface-variant block"
                  >Resolved Issues</span
                >
                <span class="font-headline text-headline-md text-success tabular-nums">
                  {{ repo.scanComparison.resolvedIssues }} fixed
                </span>
                <span class="font-body text-body-sm text-light-on-surface-variant block"
                  >Since last scan</span
                >
              </div>
              <div
                class="p-gutter-sm rounded bg-light-surface-container-low border border-light-outline-variant/60"
              >
                <span class="font-label text-label-sm text-light-on-surface-variant block"
                  >Newly Added</span
                >
                <span class="font-headline text-headline-md text-warning tabular-nums">
                  {{ repo.scanComparison.newlyAdded }} new
                </span>
                <span class="font-body text-body-sm text-light-on-surface-variant block"
                  >In latest commit</span
                >
              </div>
              <div
                class="p-gutter-sm rounded bg-light-surface-container-low border border-light-outline-variant/60"
              >
                <span class="font-label text-label-sm text-light-on-surface-variant block">{{
                  store.dataMode === 'mock' ? 'Files Changed' : 'Files scanned'
                }}</span>
                <span class="font-headline text-headline-md text-light-on-surface tabular-nums">
                  {{
                    store.dataMode === 'mock'
                      ? repo.scanComparison.filesChanged
                      : repo.scanComparison.filesReanalyzed
                  }}
                  files
                </span>
                <span class="font-body text-body-sm text-light-on-surface-variant block">
                  <template v-if="store.dataMode === 'mock'"
                    >{{ repo.scanComparison.filesReanalyzed }} re-analyzed</template
                  >
                </span>
              </div>
              <div
                class="p-gutter-sm rounded bg-light-surface-container-low border border-light-outline-variant/60"
              >
                <span class="font-label text-label-sm text-light-on-surface-variant block"
                  >Energy Impact</span
                >
                <span class="font-headline text-headline-md text-success tabular-nums">
                  {{ repo.scanComparison.energyImpactKwh }} kWh
                </span>
                <span class="font-body text-body-sm text-light-on-surface-variant block"
                  >Annualized</span
                >
              </div>
              <div
                class="p-gutter-sm rounded bg-light-surface-container-low border border-light-outline-variant/60"
              >
                <span class="font-label text-label-sm text-light-on-surface-variant block"
                  >CO2 Impact</span
                >
                <span class="font-headline text-headline-md text-success tabular-nums">
                  {{ repo.scanComparison.co2ImpactKg }} kg
                </span>
                <span class="font-body text-body-sm text-light-on-surface-variant block"
                  >CO2eq / yr</span
                >
              </div>
              <div
                class="p-gutter-sm rounded bg-light-surface-container-low border border-light-outline-variant/60"
              >
                <span class="font-label text-label-sm text-light-on-surface-variant block"
                  >Eco-Score Delta</span
                >
                <span class="font-headline text-headline-md text-light-primary tabular-nums">
                  {{ (repo.scanComparison.currScore - repo.scanComparison.prevScore).toFixed(1) }} pts
                </span>
                <span class="font-body text-body-sm text-light-on-surface-variant block">
                  {{ repo.scanComparison.prevScore.toFixed(1) }} →
                  {{ repo.scanComparison.currScore.toFixed(1) }}
                </span>
              </div>
              <div
                class="p-gutter-sm rounded bg-light-surface-container-low border border-light-outline-variant/60"
              >
                <span class="font-label text-label-sm text-light-on-surface-variant block"
                  >SQALE EDR%</span
                >
                <span class="font-headline text-headline-md text-light-primary tabular-nums">
                  {{ repo.scanComparison.sqaleEdrPct.toFixed(1) }}% ({{
                    repo.scanComparison.sqaleGrade
                  }})
                </span>
                <span class="font-body text-body-sm text-light-on-surface-variant block"
                  >Debt ratio</span
                >
              </div>
            </div>
          </article>
        </section>
      </template>
      <RouterLink
        v-if="tab === 'Summary'"
        class="action"
        :to="{ path: '/findings', query: { repo: repo.name } }"
        >Review all repository findings</RouterLink
      >
      <p v-if="store.dataMode === 'api' && repo.openIssues > repo.findings.length && tab === 'Summary'">
        Preview of {{ repo.findings.length }} findings. Open Findings to search the full repository.
      </p>
      <!-- Paginated Static Sustainability Findings Table -->
      <section v-if="tab === 'Summary'" aria-label="Repository Findings">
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
                Static Sustainability Findings
              </h2>
              <p
                class="font-body text-body-sm text-light-on-surface-variant"
                data-design-text-token="body-sm"
              >
                Rule-level sustainability findings, file locations, and remediation guidance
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
                  aria-label="Search rule name or file"
                  placeholder="Search rule name or file..."
                  class="w-full pl-9 pr-3 py-gutter-xs rounded border border-light-outline-variant bg-light-surface-container-low text-body-sm text-light-on-surface placeholder:text-light-on-surface-variant focus:border-light-primary focus:ring-1 focus:ring-light-primary"
                  @input="currentPage = 1"
                />
              </div>
              <select
                v-model="severityFilter"
                aria-label="Filter by severity"
                class="px-gutter-sm py-gutter-xs rounded border border-light-outline-variant bg-light-surface-container-low text-body-sm text-light-on-surface"
                @change="currentPage = 1"
              >
                <option value="ALL">All Severities</option>
                <option value="CRITICAL">CRITICAL</option>
                <option value="HIGH">HIGH</option>
                <option value="MEDIUM">MEDIUM</option>
                <option value="LOW">LOW</option>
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
                    Severity
                  </th>
                  <th
                    scope="col"
                    class="px-gutter-md py-gutter-sm font-label text-label-sm font-bold uppercase text-light-primary"
                  >
                    Rule ID
                  </th>
                  <th
                    scope="col"
                    class="px-gutter-md py-gutter-sm font-label text-label-sm font-bold uppercase text-light-primary"
                  >
                    Rule Name
                  </th>
                  <th
                    scope="col"
                    class="px-gutter-md py-gutter-sm font-label text-label-sm font-bold uppercase text-light-primary"
                  >
                    File : Row : Col
                  </th>
                  <th
                    scope="col"
                    class="px-gutter-md py-gutter-sm font-label text-label-sm font-bold uppercase text-light-primary"
                  >
                    Suggested Fix
                  </th>
                </tr>
              </thead>
              <tbody class="divide-y divide-light-outline-variant">
                <tr
                  v-for="f in pagedFindings"
                  :key="f.id"
                  class="hover:bg-success-container/45 hover:shadow-sm transition-colors duration-state-change"
                >
                  <td class="px-gutter-md py-gutter-sm whitespace-nowrap">
                    <SeverityBadge :severity="f.severity" />
                  </td>
                  <td
                    class="px-gutter-md py-gutter-sm font-mono text-mono-sm font-semibold text-light-on-surface whitespace-nowrap"
                  >
                    {{ f.ruleId }}
                  </td>
                  <td
                    class="px-gutter-md py-gutter-sm font-body text-body-sm font-semibold text-light-on-surface"
                  >
                    {{ f.ruleName }}
                  </td>
                  <td
                    class="px-gutter-md py-gutter-sm font-mono text-mono-sm text-light-primary whitespace-nowrap"
                  >
                    {{ f.location }}
                  </td>
                  <td
                    class="px-gutter-md py-gutter-sm font-body text-body-sm text-light-on-surface-variant"
                  >
                    {{ f.suggestedFix }}
                  </td>
                </tr>
                <tr v-if="pagedFindings.length === 0">
                  <td
                    colspan="5"
                    class="px-gutter-md py-8 text-center font-body text-body-sm text-light-on-surface-variant"
                  >
                    No matching findings.
                  </td>
                </tr>
              </tbody>
            </table>
          </div>

          <DataPagination
            v-model:current-page="currentPage"
            :total-items="filteredFindings.length"
            :per-page="perPage"
            aria-label="Findings pagination"
            empty-label="No matching findings"
          />
        </div>
      </section>

      <TopOffendingFilesModal
        :open="filesModalOpen"
        :repo-name="repo.name"
        :files="repo.topOffendingFiles"
        @close="filesModalOpen = false"
      />
      <TopOffendingRulesModal
        :open="rulesModalOpen"
        :repo-name="repo.name"
        :rules="repo.topOffendingRules"
        @close="rulesModalOpen = false"
      />
    </template>
    <section
      v-else
      class="bg-light-surface-container-lowest border border-light-outline-variant rounded-lg p-gutter-xl text-center flex flex-col items-center gap-gutter-md"
    >
      <h1 class="font-headline text-headline-lg text-light-on-surface">No repository telemetry found</h1>
      <p class="font-body text-body-md text-light-on-surface-variant max-w-lg">
        No repository scan data is available yet. Run `ecoscan scan` with `--api-url` or register a team
        repository to populate real metrics.
      </p>
    </section>
  </AppShell>
</template>
