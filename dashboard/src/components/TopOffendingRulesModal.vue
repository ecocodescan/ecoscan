<script setup lang="ts">
import { computed, ref, watch } from 'vue';
import BaseModal from '@/components/BaseModal.vue';
import DataPagination from '@/components/DataPagination.vue';
import SeverityBadge from '@/components/SeverityBadge.vue';
import type { OffendingRule } from '@/types/telemetry';

const props = defineProps<{
  open: boolean;
  repoName: string;
  rules: OffendingRule[];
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

const pagedRules = computed(() => {
  const start = (currentPage.value - 1) * perPage;
  return props.rules.slice(start, start + perPage);
});
</script>

<template>
  <BaseModal
    :open="open"
    title-id="modal-top-rules-title"
    max-width-class="max-w-3xl"
    @close="emit('close')"
  >
    <header class="px-gutter-lg py-gutter-md border-b border-light-outline-variant flex items-center justify-between gap-gutter-md">
      <div class="flex items-center gap-gutter-sm">
        <span class="material-symbols-outlined text-title-md text-light-primary" aria-hidden="true">
          rule
        </span>
        <div>
          <h2 id="modal-top-rules-title" class="font-headline text-headline-md text-light-on-surface">
            All Top Offending Rules
          </h2>
          <p class="font-body text-body-sm text-light-on-surface-variant">
            {{ repoName }} · Rules ranked by total occurrences and estimated energy impact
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
      :total-items="rules.length"
      :per-page="perPage"
      aria-label="Top offending rules pagination"
    />
  </BaseModal>
</template>
