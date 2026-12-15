<script setup lang="ts">
import type { Coverage } from '@/api/client';
defineProps<{ coverage: Coverage }>();
</script>

<template>
  <section aria-label="Default branch scan coverage" class="flex flex-wrap items-center gap-gutter-md rounded-md border border-light-outline-variant bg-light-surface-container-lowest px-gutter-lg py-4">
    <h2 class="font-semibold">Default branch coverage</h2>
    <template v-if="coverage.total && coverage.coveragePercentage !== null">
      <progress class="min-w-32 flex-1 accent-emerald-700" aria-label="Repositories scanned" :max="coverage.total" :value="coverage.scanned" />
      <strong>{{ coverage.coveragePercentage.toFixed(1) }}%</strong>
      <span>{{ coverage.scanned.toLocaleString() }} of {{ coverage.total.toLocaleString() }} repositories scanned</span>
      <span v-if="coverage.unscanned">{{ coverage.unscanned.toLocaleString() }} awaiting a scan</span>
    </template>
    <span v-else>No tracked repositories yet</span>
  </section>
</template>
