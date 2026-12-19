<script setup lang="ts">
import BaseModal from '@/components/BaseModal.vue';
import { useTelemetryStore } from '@/stores/telemetry';

const store = useTelemetryStore();

function close() {
  store.carbonChallengeModalOpen = false;
}
</script>

<template>
  <BaseModal
    :open="store.carbonChallengeModalOpen"
    title-id="modal-challenge-title"
    max-width-class="max-w-xl"
    @close="close"
  >
    <header class="px-gutter-lg py-gutter-md border-b border-light-outline-variant flex items-center justify-between gap-gutter-md">
      <div class="flex items-center gap-gutter-sm">
        <span class="w-9 h-9 rounded-full bg-light-secondary-container text-light-on-secondary-container flex items-center justify-center shrink-0">
          <span class="material-symbols-outlined text-title-md" aria-hidden="true">emoji_events</span>
        </span>
        <div>
          <h2 id="modal-challenge-title" class="font-headline text-headline-md text-light-on-surface">Carbon Challenge Baseline</h2>
          <p class="font-body text-body-sm text-light-on-surface-variant">Organization-wide scoring rules and sustainability benchmarks for all teams</p>
        </div>
      </div>
      <button type="button" @click="close" aria-label="Close dialog" class="w-8 h-8 rounded text-light-on-surface-variant hover:bg-light-surface-container flex items-center justify-center">
        <span class="material-symbols-outlined text-title-md" aria-hidden="true">close</span>
      </button>
    </header>
    <div class="p-gutter-lg flex flex-col gap-gutter-md text-body-sm text-light-on-surface-variant">
      <div class="flex items-start gap-gutter-sm">
        <span class="material-symbols-outlined text-title-md text-light-primary mt-0.5 shrink-0" aria-hidden="true">balance</span>
        <p><strong class="text-light-on-surface">Rolling 90-Day Organization Baseline:</strong> Every team is benchmarked against <code class="font-mono text-mono-sm text-light-primary">Eco-Score ≥ 80.0</code>, <code class="font-mono text-mono-sm text-light-primary">SCI ≤ 1.50 g/1k req</code>, and <code class="font-mono text-mono-sm text-light-primary">SQALE EDR ≤ 5.0%</code>, normalized by repo count and language energy multiplier.</p>
      </div>
      <div class="flex items-start gap-gutter-sm">
        <span class="material-symbols-outlined text-title-md text-light-primary mt-0.5 shrink-0" aria-hidden="true">workspace_premium</span>
        <p><strong class="text-light-on-surface">Podium Tiers:</strong> #1 Gold Leaf (Eco-Score ≥ 90 + top CO2 reduction), #2 Silver Canopy (Eco-Score ≥ 85), and #3 Bronze Sprout (Eco-Score ≥ 80 with 100% Quality Gate pass rate).</p>
      </div>
      <div class="flex items-start gap-gutter-sm">
        <span class="material-symbols-outlined text-title-md text-light-primary mt-0.5 shrink-0" aria-hidden="true">verified_user</span>
        <p><strong class="text-light-on-surface">Quality Gate &amp; Energy Waste Governance:</strong> Teams must maintain <code class="font-mono text-mono-sm text-light-primary">0 Critical</code> findings across default branches and reduce avoidable kWh/$ waste sprint-over-sprint.</p>
      </div>
    </div>
    <footer class="px-gutter-lg py-gutter-md border-t border-light-outline-variant bg-light-surface-container-low flex justify-end">
      <button type="button" @click="close" class="px-gutter-md py-gutter-sm rounded bg-light-primary text-light-on-primary font-label text-label-lg">Got it</button>
    </footer>
  </BaseModal>
</template>
