<script setup lang="ts">
import { RouterLink } from 'vue-router';
import AppShell from '@/components/AppShell.vue';
</script>

<template>
  <AppShell active-nav="overview" :dimmed-main="true">
    <div
      role="dialog"
      aria-modal="true"
      aria-labelledby="modal-calc-page-title"
      data-component-id="modal-standard"
      data-component-type="modal"
      data-component-variant="standard"
      class="bg-light-surface-container-lowest text-light-on-surface rounded-lg border border-light-outline-variant shadow-xl w-full max-w-lg overflow-hidden"
    >
      <header class="px-gutter-lg py-gutter-md border-b border-light-outline-variant flex items-center justify-between">
        <div class="flex items-center gap-gutter-sm">
          <span class="w-8 h-8 rounded-full bg-success-container text-on-success-container flex items-center justify-center shrink-0">
            <span class="material-symbols-outlined text-title-md" aria-hidden="true">calculate</span>
          </span>
          <h1 id="modal-calc-page-title" class="font-headline text-headline-md font-bold text-light-on-surface">
            Energy Calculation Methodology
          </h1>
        </div>
        <RouterLink
          to="/"
          aria-label="Close methodology view"
          class="w-8 h-8 rounded text-light-on-surface-variant hover:bg-light-surface-container flex items-center justify-center"
        >
          <span class="material-symbols-outlined text-title-md" aria-hidden="true">close</span>
        </RouterLink>
      </header>

      <div class="p-gutter-lg flex flex-col gap-gutter-md text-body-sm text-light-on-surface-variant">
        <div class="flex items-start gap-gutter-sm">
          <span class="material-symbols-outlined text-title-md text-light-primary mt-0.5 shrink-0" aria-hidden="true">
            electric_bolt
          </span>
          <div>
            <p class="font-semibold text-light-on-surface">Compute &amp; Facility Energy (kWh/yr)</p>
            <p>
              Modeled via CMOS DVFS power curves
              <code class="font-mono text-mono-sm text-light-primary">P_it = P_cpu(u,f) + 0.392 * RAM_GB</code>
              multiplied by region PUE (1.09–1.52) over 8,760 hrs/yr.
            </p>
          </div>
        </div>

        <div class="flex items-start gap-gutter-sm">
          <span class="material-symbols-outlined text-title-md text-light-primary mt-0.5 shrink-0" aria-hidden="true">
            co2
          </span>
          <div>
            <p class="font-semibold text-light-on-surface">Carbon &amp; Embodied M (ISO/IEC 21031 SCI)</p>
            <p>
              SCI = (E × I + M) ÷ R in grams of CO₂e per 1,000 requests.
          E is annual operational electricity in kWh, including facility overhead and modeled network use.
          I is the grid intensity in gCO₂e/kWh. M allocates embodied emissions by time and resource share.
          R is annual requests divided by 1,000. Estimates depend on workload assumptions and are not meter readings.
        </p>
          </div>
        </div>

        <div class="flex items-start gap-gutter-sm">
          <span class="material-symbols-outlined text-title-md text-light-primary mt-0.5 shrink-0" aria-hidden="true">
            park
          </span>
          <div>
            <p class="font-semibold text-light-on-surface">Real-World Equivalency Factors</p>
            <p>
              EPA Greenhouse Gas Equivalencies:
              <code class="font-mono text-mono-sm text-light-primary">1,095 kWh/yr</code> per home,
              <code class="font-mono text-mono-sm text-light-primary">404 gCO2/mi</code> passenger vehicle,
              <code class="font-mono text-mono-sm text-light-primary">21.8 kgCO2/yr</code> per mature tree, and CCF PUE 1.14 + Graviton vCPU-hours.
            </p>
          </div>
        </div>
      </div>

      <footer class="px-gutter-lg py-gutter-md border-t border-light-outline-variant bg-light-surface-container-low flex items-center justify-between gap-gutter-sm">
        <div class="flex items-center gap-gutter-sm font-label text-label-sm text-light-on-surface-variant">
          <a href="https://www.iso.org/standard/86612.html" target="_blank" rel="noopener noreferrer" class="hover:text-light-primary hover:underline">
            ISO/IEC 21031
          </a>
          <span>·</span>
          <a href="https://greensoftware.foundation/" target="_blank" rel="noopener noreferrer" class="hover:text-light-primary hover:underline">
            GSF
          </a>
        </div>
        <RouterLink
          to="/"
          class="px-gutter-md py-gutter-sm rounded bg-light-primary text-light-on-primary font-label text-label-lg font-bold hover:bg-light-primary-container transition-colors"
        >
          Got it
        </RouterLink>
      </footer>
    </div>
  </AppShell>
</template>
