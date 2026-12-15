<script setup lang="ts">
import { RouterLink } from 'vue-router';
import AppShell from '@/components/AppShell.vue';
</script>

<template>
  <AppShell active-nav="leaderboard" :dimmed-main="true">
    <div
      role="dialog"
      aria-modal="true"
      aria-labelledby="modal-challenge-page-title"
      data-component-id="modal-standard"
      data-component-type="modal"
      data-component-variant="standard"
      class="bg-light-surface-container-lowest text-light-on-surface rounded-lg border border-light-outline-variant shadow-xl w-full max-w-xl overflow-hidden"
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
            <h1
              id="modal-challenge-page-title"
              class="font-headline text-headline-md font-bold text-light-on-surface"
            >
              Carbon Challenge Baseline
            </h1>
            <p class="font-body text-body-sm text-light-on-surface-variant">
              Organization-wide scoring rules and benchmarks for all teams
            </p>
          </div>
        </div>
        <RouterLink
          to="/leaderboard"
          aria-label="Close Carbon Challenge modal"
          class="w-8 h-8 rounded text-light-on-surface-variant hover:bg-light-surface-container flex items-center justify-center"
        >
          <span class="material-symbols-outlined text-title-md" aria-hidden="true">close</span>
        </RouterLink>
      </header>

      <div class="p-gutter-lg flex flex-col gap-gutter-md">
        <p>
          Teams with pending gates are excluded. The default podium orders eligible teams by Eco-Score.
        </p>
        <p>
          Choose a challenge category for efficiency, coverage or remediation. Equal results share a
          rank. The 30, 90 and 365 day options compare available observations.
        </p>
        <p>
          SCI uses grams of CO₂e per 1,000 requests. Compare services with similar measurement
          boundaries.
        </p>
      </div>
      <footer
        class="px-gutter-lg py-gutter-md border-t border-light-outline-variant bg-light-surface-container-low flex items-center justify-between gap-gutter-sm"
      >
        <span class="font-body text-body-sm text-light-on-surface-variant">
          Organization-wide ranking methodology
        </span>
        <RouterLink
          to="/leaderboard"
          class="px-gutter-md py-gutter-sm rounded bg-light-primary text-light-on-primary font-label text-label-lg font-bold hover:bg-light-primary-container transition-colors"
        >
          Back to Leaderboard
        </RouterLink>
      </footer>
    </div>
  </AppShell>
</template>
