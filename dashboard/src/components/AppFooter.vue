<script setup lang="ts">
import { useTelemetryStore } from '@/stores/telemetry';

const store = useTelemetryStore();

function openMethodology() {
  store.methodologyModalOpen = true;
}
</script>

<template>
  <footer class="mt-auto border-t border-light-outline-variant bg-light-surface-container-lowest">
    <div
      class="max-w-7xl mx-auto px-page-margin py-gutter-md flex flex-wrap items-center justify-between gap-gutter-sm text-body-sm text-light-on-surface-variant"
    >
      <span>© 2026 Ecoscan</span>
      <div class="flex flex-wrap items-center gap-gutter-md font-label text-label-sm">
        <RouterLink v-if="$route.name === 'methodology'" to="/" class="text-light-primary hover:underline font-semibold">
          Back to Overview
        </RouterLink>
        <button v-else
          type="button"
          class="text-light-primary hover:underline font-semibold"
          @click="openMethodology"
        >
          Energy Methodology
        </button>
        <a
          href="https://www.iso.org/standard/86612.html"
          target="_blank"
          rel="noopener noreferrer"
          class="hover:text-light-primary hover:underline"
        >
          ISO/IEC 21031 (SCI)
        </a>
        <a
          href="https://greensoftware.foundation/"
          target="_blank"
          rel="noopener noreferrer"
          class="hover:text-light-primary hover:underline"
        >
          GSF
        </a>
        <a
          href="https://github.com/green-code-initiative/creedengo"
          target="_blank"
          rel="noopener noreferrer"
          class="hover:text-light-primary hover:underline"
        >
          Creedengo Rules
        </a>
      </div>
    </div>
  </footer>
</template>
