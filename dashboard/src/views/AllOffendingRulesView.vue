<script setup lang="ts">
import { computed, onMounted, ref, watch } from 'vue';
import { RouterLink, useRoute } from 'vue-router';
import AppShell from '@/components/AppShell.vue';
import DataPagination from '@/components/DataPagination.vue';
import SeverityBadge from '@/components/SeverityBadge.vue';
import { useTelemetryStore } from '@/stores/telemetry';

const route = useRoute();
const store = useTelemetryStore();

const currentPage = ref(1);
const perPage = 5;

const repo = computed(() => {
  const queryRepo = (route.query.repo as string | undefined) || '';
  return store.getRepositoryByName(queryRepo);
});

const pagedRules = computed(() => {
  if (!repo.value) return [];
  const start = (currentPage.value - 1) * perPage;
  return repo.value.topOffendingRules.slice(start, start + perPage);
});

async function refreshRepo() {
  const queryRepo = (route.query.repo as string | undefined) || '';
  if (queryRepo) await store.fetchRepositoryDetailAsync(queryRepo);
}
onMounted(() => void refreshRepo());
watch(() => route.query.repo, () => void refreshRepo());
</script>

<template>
  <AppShell active-nav="repositories" :dimmed-main="true">
    <div
      v-if="repo"
      role="dialog"
      aria-modal="true"
      aria-labelledby="modal-rules-page-title"
      data-component-id="modal-standard"
      data-component-type="modal"
      data-component-variant="standard"
      class="bg-light-surface-container-lowest text-light-on-surface rounded-lg border border-light-outline-variant shadow-xl w-full max-w-4xl overflow-hidden"
    >
      <header class="px-gutter-lg py-gutter-md border-b border-light-outline-variant flex items-center justify-between gap-gutter-md">
        <div class="flex items-center gap-gutter-sm">
          <span class="w-9 h-9 rounded-full bg-success-container text-on-success-container flex items-center justify-center shrink-0">
            <span class="material-symbols-outlined text-title-md" aria-hidden="true">rule</span>
          </span>
          <div>
            <h1 id="modal-rules-page-title" class="font-headline text-headline-md font-bold text-light-on-surface">
              All Top Offending Rules
            </h1>
            <p class="font-body text-body-sm text-light-on-surface-variant">
              {{ repo.name }} · Sustainability rules ranked by occurrences and energy impact
            </p>
          </div>
        </div>
        <RouterLink
          :to="`/repositories/detail?repo=${encodeURIComponent(repo.name)}`"
          aria-label="Close top offending rules modal"
          class="w-8 h-8 rounded text-light-on-surface-variant hover:bg-light-surface-container flex items-center justify-center"
        >
          <span class="material-symbols-outlined text-title-md" aria-hidden="true">close</span>
        </RouterLink>
      </header>

      <div class="overflow-x-auto">
        <table class="w-full text-left border-collapse">
          <thead class="bg-success-container/35 border-b border-light-outline-variant">
            <tr>
              <th scope="col" class="px-gutter-md py-gutter-sm font-label text-label-sm font-bold uppercase text-light-primary">
                Rule ID
              </th>
              <th scope="col" class="px-gutter-md py-gutter-sm font-label text-label-sm font-bold uppercase text-light-primary">
                Rule Name
              </th>
              <th scope="col" class="px-gutter-md py-gutter-sm font-label text-label-sm font-bold uppercase text-light-primary">
                Count
              </th>
              <th scope="col" class="px-gutter-md py-gutter-sm font-label text-label-sm font-bold uppercase text-light-primary">
                Energy Impact
              </th>
              <th scope="col" class="px-gutter-md py-gutter-sm font-label text-label-sm font-bold uppercase text-light-primary">
                Severity
              </th>
            </tr>
          </thead>
          <tbody class="divide-y divide-light-outline-variant">
            <tr
              v-for="item in pagedRules"
              :key="item.ruleId"
              class="hover:bg-success-container/45 transition-colors duration-state-change"
            >
              <td class="px-gutter-md py-gutter-sm font-mono text-mono-sm font-semibold text-light-on-surface whitespace-nowrap">
                {{ item.ruleId }}
              </td>
              <td class="px-gutter-md py-gutter-sm font-body text-body-sm font-semibold text-light-on-surface">
                {{ item.ruleName }}
              </td>
              <td class="px-gutter-md py-gutter-sm font-mono text-mono-sm font-bold text-light-on-surface tabular-nums">
                {{ item.count }}
              </td>
              <td class="px-gutter-md py-gutter-sm font-mono text-mono-sm text-light-on-surface-variant tabular-nums whitespace-nowrap">
                {{ item.energyImpactKwh }} kWh
              </td>
              <td class="px-gutter-md py-gutter-sm whitespace-nowrap">
                <SeverityBadge :severity="item.severity" />
              </td>
            </tr>
          </tbody>
        </table>
      </div>

      <DataPagination
        v-model:current-page="currentPage"
        :total-items="repo.topOffendingRules.length"
        :per-page="perPage"
        aria-label="Top offending rules pagination"
      />

      <footer class="px-gutter-lg py-gutter-md border-t border-light-outline-variant bg-light-surface-container-lowest flex items-center justify-between gap-gutter-sm">
        <span class="font-body text-body-sm text-light-on-surface-variant">
          Sorted by rule frequency &amp; estimated energy savings
        </span>
        <RouterLink
          :to="`/repositories/detail?repo=${encodeURIComponent(repo.name)}`"
          class="px-gutter-md py-gutter-sm rounded bg-light-primary text-light-on-primary font-label text-label-lg font-bold hover:bg-light-primary-container transition-colors"
        >
          Back to Repository
        </RouterLink>
      </footer>
    </div>
    <div v-else class="bg-light-surface-container-lowest rounded-lg border border-light-outline-variant p-gutter-xl text-center">
      <p class="font-body text-body-md text-light-on-surface-variant">No repository selected.</p>
    </div>
  </AppShell>
</template>
