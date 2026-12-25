<script setup lang="ts">
import EnergyMethodologyContent from '@/components/EnergyMethodologyContent.vue';
import BaseModal from '@/components/BaseModal.vue';
import { useTelemetryStore } from '@/stores/telemetry';

const store = useTelemetryStore();

function close() {
  store.methodologyModalOpen = false;
}
</script>

<template>
  <BaseModal :open="store.methodologyModalOpen" title-id="modal-calc-title" @close="close">
    <header class="px-gutter-lg py-gutter-md border-b border-light-outline-variant flex items-center justify-between">
      <div class="flex items-center gap-gutter-sm">
        <span class="material-symbols-outlined text-title-md text-light-primary" aria-hidden="true">calculate</span>
        <h2 id="modal-calc-title" class="font-headline text-headline-md text-light-on-surface">Energy Calculation Methodology</h2>
      </div>
      <button type="button" @click="close" aria-label="Close dialog" class="w-8 h-8 rounded text-light-on-surface-variant hover:bg-light-surface-container flex items-center justify-center">
        <span class="material-symbols-outlined text-title-md" aria-hidden="true">close</span>
      </button>
    </header>
    <EnergyMethodologyContent />
    <footer class="px-gutter-lg py-gutter-md border-t border-light-outline-variant bg-light-surface-container-low flex justify-end">
      <button type="button" @click="close" class="px-gutter-md py-gutter-sm rounded bg-light-primary text-light-on-primary font-label text-label-lg">Got it</button>
    </footer>
  </BaseModal>
</template>
