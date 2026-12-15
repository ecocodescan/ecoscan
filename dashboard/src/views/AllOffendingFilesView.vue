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

const pagedFiles = computed(() => {
  if (!repo.value) return [];
  const start = (currentPage.value - 1) * perPage;
  return repo.value.topOffendingFiles.slice(start, start + perPage);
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
      aria-labelledby="modal-files-page-title"
      data-component-id="modal-standard"
      data-component-type="modal"
      data-component-variant="standard"
      class="bg-light-surface-container-lowest text-light-on-surface rounded-lg border border-light-outline-variant shadow-xl w-full max-w-4xl overflow-hidden"
    >
      <header class="px-gutter-lg py-gutter-md border-b border-light-outline-variant flex items-center justify-between gap-gutter-md">
        <div class="flex items-center gap-gutter-sm">
          <span class="w-9 h-9 rounded-full bg-success-container text-on-success-container flex items-center justify-center shrink-0">
            <span class="material-symbols-outlined text-title-md" aria-hidden="true">description</span>
          </span>
          <div>
            <h1 id="modal-files-page-title" class="font-headline text-headline-md font-bold text-light-on-surface">
              All Top Offending Files
            </h1>
            <p class="font-body text-body-sm text-light-on-surface-variant">
              {{ repo.name }} · Files ranked by open findings and annualized energy waste
            </p>
          </div>
        </div>
        <RouterLink
          :to="`/repositories/detail?repo=${encodeURIComponent(repo.name)}`"
          aria-label="Close top offending files modal"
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
                File Path
              </th>
              <th scope="col" class="px-gutter-md py-gutter-sm font-label text-label-sm font-bold uppercase text-light-primary">
                Issues
              </th>
              <th scope="col" class="px-gutter-md py-gutter-sm font-label text-label-sm font-bold uppercase text-light-primary">
                Energy Waste
              </th>
              <th scope="col" class="px-gutter-md py-gutter-sm font-label text-label-sm font-bold uppercase text-light-primary">
                CO2 Impact
              </th>
              <th scope="col" class="px-gutter-md py-gutter-sm font-label text-label-sm font-bold uppercase text-light-primary">
                Top Severity
              </th>
            </tr>
          </thead>
          <tbody class="divide-y divide-light-outline-variant">
            <tr
              v-for="item in pagedFiles"
              :key="item.filePath"
              class="hover:bg-success-container/45 transition-colors duration-state-change"
            >
              <td class="px-gutter-md py-gutter-sm font-mono text-mono-sm text-light-primary whitespace-nowrap">
                {{ item.filePath }}
              </td>
              <td class="px-gutter-md py-gutter-sm font-mono text-mono-sm font-bold text-light-on-surface tabular-nums">
                {{ item.issues }}
              </td>
              <td class="px-gutter-md py-gutter-sm font-mono text-mono-sm text-light-on-surface-variant tabular-nums whitespace-nowrap">
                {{ item.energyWasteKwh }} kWh
              </td>
              <td class="px-gutter-md py-gutter-sm font-mono text-mono-sm text-light-on-surface-variant tabular-nums whitespace-nowrap">
                {{ item.co2ImpactKg }} kg
              </td>
              <td class="px-gutter-md py-gutter-sm whitespace-nowrap">
                <SeverityBadge :severity="item.topSeverity" />
              </td>
            </tr>
          </tbody>
        </table>
      </div>

      <DataPagination
        v-model:current-page="currentPage"
        :total-items="repo.topOffendingFiles.length"
        :per-page="perPage"
        aria-label="Top offending files pagination"
      />

      <footer class="px-gutter-lg py-gutter-md border-t border-light-outline-variant bg-light-surface-container-lowest flex items-center justify-between gap-gutter-sm">
        <span class="font-body text-body-sm text-light-on-surface-variant">
          Sorted by annualized kWh waste &amp; open findings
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
