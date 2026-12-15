<script setup lang="ts">
import { computed, ref, watch } from 'vue';
import BaseModal from '@/components/BaseModal.vue';
import DataPagination from '@/components/DataPagination.vue';
import SeverityBadge from '@/components/SeverityBadge.vue';
import type { OffendingFile } from '@/types/telemetry';

const props = defineProps<{
  open: boolean;
  repoName: string;
  files: OffendingFile[];
}>();

const emit = defineEmits<{
  close: [];
}>();

const currentPage = ref(1);
const perPage = 5;

watch(
  () => props.open,
  (isOpen) => {
    if (isOpen) currentPage.value = 1;
  }
);

const pagedFiles = computed(() => {
  const start = (currentPage.value - 1) * perPage;
  return props.files.slice(start, start + perPage);
});
</script>

<template>
  <BaseModal
    :open="open"
    title-id="modal-top-files-title"
    max-width-class="max-w-3xl"
    @close="emit('close')"
  >
    <header class="px-gutter-lg py-gutter-md border-b border-light-outline-variant flex items-center justify-between gap-gutter-md">
      <div class="flex items-center gap-gutter-sm">
        <span class="material-symbols-outlined text-title-md text-light-primary" aria-hidden="true">
          description
        </span>
        <div>
          <h2 id="modal-top-files-title" class="font-headline text-headline-md text-light-on-surface">
            All Top Offending Files
          </h2>
          <p class="font-body text-body-sm text-light-on-surface-variant">
            {{ repoName }} · Files ranked by open sustainability findings and annualized energy waste
          </p>
        </div>
      </div>
      <button
        type="button"
        aria-label="Close dialog"
        class="w-8 h-8 rounded text-light-on-surface-variant hover:bg-light-surface-container flex items-center justify-center"
        @click="emit('close')"
      >
        <span class="material-symbols-outlined text-title-md" aria-hidden="true">close</span>
      </button>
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
      :total-items="files.length"
      :per-page="perPage"
      aria-label="Top offending files pagination"
    />
  </BaseModal>
</template>
