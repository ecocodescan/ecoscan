<script setup lang="ts">
import { useTelemetryStore } from '@/stores/telemetry';
import type { RealWorldImpact } from '@/types/telemetry';

withDefaults(
  defineProps<{
    impact: RealWorldImpact;
    subtitle?: string;
    vcpuLabel?: string;
  }>(),
  {
    vcpuLabel: 'Cloud vCPU-Hours Saved',
    subtitle: 'Annualized organization savings and emissions translated into tangible real-world equivalents'
  }
);

const store = useTelemetryStore();

function openMethodology() {
  store.methodologyModalOpen = true;
}
</script>

<template>
  <section
    aria-label="Real-World Sustainability Impact"
    class="bg-light-surface-container-lowest border border-light-outline-variant rounded-md p-gutter-lg shadow-sm flex flex-col gap-gutter-md"
  >
    <header class="flex flex-wrap items-center justify-between gap-gutter-md">
      <div>
        <h2 class="font-headline text-headline-md text-light-on-surface" data-design-text-token="headline-md">
          Real-World Sustainability Impact
        </h2>
        <p class="font-body text-body-sm text-light-on-surface-variant" data-design-text-token="body-sm">
          {{ subtitle }}
        </p>
      </div>
      <button
        type="button"
        aria-label="Calculation Method: view real-world usage calculation methods"
        class="inline-flex items-center gap-gutter-xs px-gutter-md py-gutter-xs rounded-full border border-light-outline-variant bg-light-surface-container-low text-light-primary hover:bg-light-surface-variant font-label text-label-sm transition-colors duration-state-change"
        @click="openMethodology"
      >
        <span class="material-symbols-outlined text-title-md" aria-hidden="true">info</span>
        <span>Calculation Method</span>
      </button>
    </header>

    <div class="grid grid-cols-1 md:grid-cols-4 gap-gutter-md items-stretch">
      <button
        type="button"
        class="h-full p-gutter-md rounded-md bg-light-surface-container-low border border-light-outline-variant flex items-center gap-gutter-md text-left cursor-pointer transition-all duration-state-change hover:scale-[1.02] hover:border-light-primary hover:shadow-sm"
        @click="openMethodology"
      >
        <span class="w-11 h-11 rounded-full bg-success-container text-on-success-container flex items-center justify-center shrink-0">
          <span class="material-symbols-outlined text-headline-md" aria-hidden="true">home</span>
        </span>
        <div>
          <span class="font-label text-label-sm text-light-on-surface-variant block">
            Homes Powered / Yr
          </span>
          <span class="font-headline text-headline-md text-light-on-surface tabular-nums">
            {{ store.dataMode === 'mock' || impact.co2SavedKgYr != null ? impact.homesPoweredYr.toLocaleString('en-US') : '—' }} Homes
          </span>
          <span class="font-body text-body-sm text-success block">
            {{ store.dataMode === 'mock' || impact.co2SavedKgYr != null ? impact.energySavedKwh.toLocaleString('en-US') : '—' }} kWh saved
          </span>
        </div>
      </button>

      <button
        type="button"
        class="h-full p-gutter-md rounded-md bg-light-surface-container-low border border-light-outline-variant flex items-center gap-gutter-md text-left cursor-pointer transition-all duration-state-change hover:scale-[1.02] hover:border-light-primary hover:shadow-sm"
        @click="openMethodology"
      >
        <span class="w-11 h-11 rounded-full bg-info-container text-on-info-container flex items-center justify-center shrink-0">
          <span class="material-symbols-outlined text-headline-md" aria-hidden="true">directions_car</span>
        </span>
        <div>
          <span class="font-label text-label-sm text-light-on-surface-variant block">
            Passenger Miles Offset
          </span>
          <span class="font-headline text-headline-md text-light-on-surface tabular-nums">
            {{ store.dataMode === 'mock' || impact.co2SavedKgYr != null ? impact.passengerMilesOffset.toLocaleString('en-US') : '—' }} mi
          </span>
          <span class="font-body text-body-sm text-light-on-surface-variant block">
            EPA 404 gCO2/mile
          </span>
        </div>
      </button>

      <button
        type="button"
        class="h-full p-gutter-md rounded-md bg-light-surface-container-low border border-light-outline-variant flex items-center gap-gutter-md text-left cursor-pointer transition-all duration-state-change hover:scale-[1.02] hover:border-light-primary hover:shadow-sm"
        @click="openMethodology"
      >
        <span class="w-11 h-11 rounded-full bg-success-container text-on-success-container flex items-center justify-center shrink-0">
          <span class="material-symbols-outlined text-headline-md" aria-hidden="true">park</span>
        </span>
        <div>
          <span class="font-label text-label-sm text-light-on-surface-variant block">
            Mature Trees Needed
          </span>
          <span class="font-headline text-headline-md text-light-on-surface tabular-nums">
            {{ store.dataMode === 'mock' || impact.hasEmissions ? impact.matureTreesNeeded.toLocaleString('en-US') : '—' }} Trees
          </span>
          <span class="font-body text-body-sm text-light-on-surface-variant block">
            21.8 kgCO2/tree/yr
          </span>
        </div>
      </button>

      <button
        type="button"
        class="h-full p-gutter-md rounded-md bg-light-surface-container-low border border-light-outline-variant flex items-center gap-gutter-md text-left cursor-pointer transition-all duration-state-change hover:scale-[1.02] hover:border-light-primary hover:shadow-sm"
        @click="openMethodology"
      >
        <span class="w-11 h-11 rounded-full bg-warning-container text-on-warning-container flex items-center justify-center shrink-0">
          <span class="material-symbols-outlined text-headline-md" aria-hidden="true">cloud_done</span>
        </span>
        <div>
          <span class="font-label text-label-sm text-light-on-surface-variant block">
            {{ vcpuLabel }}
          </span>
          <span class="font-headline text-headline-md text-light-on-surface tabular-nums">
            {{ store.dataMode === 'mock' || impact.vcpuHoursSaved > 0 ? impact.vcpuHoursSaved.toLocaleString('en-US') : '—' }} hrs
          </span>
          <span class="font-body text-body-sm text-light-on-surface-variant block">
            {{ impact.cloudRegionNote }}
          </span>
        </div>
      </button>
    </div>
  </section>
</template>
