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
    <header
      class="px-gutter-lg py-gutter-md border-b border-light-outline-variant flex items-center justify-between gap-gutter-md"
    >
      <div class="flex items-center gap-gutter-sm">
        <span
          class="w-9 h-9 rounded-full bg-light-secondary-container text-light-on-secondary-container flex items-center justify-center shrink-0"
        >
          <span class="material-symbols-outlined text-title-md" aria-hidden="true">emoji_events</span>
        </span>
        <div>
          <h2 id="modal-challenge-title" class="font-headline text-headline-md text-light-on-surface">
            Carbon Challenge Baseline
          </h2>
          <p class="font-body text-body-sm text-light-on-surface-variant">
            Organization-wide scoring rules and sustainability benchmarks for all teams
          </p>
        </div>
      </div>
      <button
        type="button"
        aria-label="Close dialog"
        class="w-8 h-8 rounded text-light-on-surface-variant hover:bg-light-surface-container flex items-center justify-center"
        @click="close"
      >
        <span class="material-symbols-outlined text-title-md" aria-hidden="true">close</span>
      </button>
    </header>

    <div class="p-gutter-lg flex flex-col gap-gutter-md">
      <p>
        Teams with pending gates are excluded. The default podium orders eligible teams by Eco-Score.
      </p>
      <p>
        Choose a challenge category for efficiency, coverage or remediation. Equal results share a rank.
        The 30, 90 and 365 day options compare available observations.
      </p>
      <p>
        SCI uses grams of CO₂e per 1,000 requests. Compare services with similar measurement boundaries.
      </p>
    </div>
    <footer
      class="px-gutter-lg py-gutter-md border-t border-light-outline-variant bg-light-surface-container-low flex items-center justify-between"
    >
      <span class="font-body text-body-sm text-light-on-surface-variant">
        Organization-wide ranking methodology
      </span>
      <button
        type="button"
        class="px-gutter-md py-gutter-sm rounded bg-light-primary text-light-on-primary font-label text-label-lg"
        @click="close"
      >
        Got it
      </button>
    </footer>
  </BaseModal>
</template>
