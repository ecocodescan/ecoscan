<script setup lang="ts">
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
    <div class="p-gutter-lg flex flex-col gap-gutter-md text-body-sm text-light-on-surface-variant">
      <div class="flex items-start gap-gutter-sm">
        <span class="material-symbols-outlined text-title-md text-light-primary mt-0.5" aria-hidden="true">electric_bolt</span>
        <p><strong class="text-light-on-surface">Compute &amp; Facility Energy (kWh/yr):</strong> Modeled via CMOS DVFS power curves <code class="font-mono text-mono-sm">P_it = P_cpu(u,f) + 0.392 * RAM_GB</code> multiplied by region PUE (1.09–1.52) over 8,760 hrs/yr.</p>
      </div>
      <div class="flex items-start gap-gutter-sm">
        <span class="material-symbols-outlined text-title-md text-light-primary mt-0.5" aria-hidden="true">co2</span>
        <p><strong class="text-light-on-surface">Carbon &amp; Embodied M (SCI):</strong> Combines operational grid intensity (<code class="font-mono text-mono-sm">E * I</code>) plus Boavizta/CCF amortized server embodied emissions (<code class="font-mono text-mono-sm">1000 kg / 4 yr</code>) and SWDM v4 network egress (<code class="font-mono text-mono-sm">0.300 kWh/GB</code>).</p>
      </div>
      <div class="flex items-start gap-gutter-sm">
        <span class="material-symbols-outlined text-title-md text-light-primary mt-0.5" aria-hidden="true">park</span>
        <p><strong class="text-light-on-surface">Equivalency Factors:</strong> EPA Greenhouse Gas Equivalencies (404 gCO2/mile passenger vehicle, 21.8 kgCO2/yr mature tree absorption, 1,095 kWh/yr residential baseline).</p>
      </div>
    </div>
    <footer class="px-gutter-lg py-gutter-md border-t border-light-outline-variant bg-light-surface-container-low flex justify-end">
      <button type="button" @click="close" class="px-gutter-md py-gutter-sm rounded bg-light-primary text-light-on-primary font-label text-label-lg">Got it</button>
    </footer>
  </BaseModal>
</template>
