<script setup lang="ts">
import { RouterLink } from 'vue-router';
import AppShell from '@/components/AppShell.vue';
</script>

<template>
  <AppShell active-nav="leaderboard" :dimmed-main="true">
      <div role="dialog" aria-modal="true" aria-labelledby="modal-challenge-page-title" data-component-id="modal-standard" data-component-type="modal" data-component-variant="standard" class="bg-light-surface-container-lowest text-light-on-surface rounded-lg border border-light-outline-variant shadow-xl w-full max-w-xl overflow-hidden">
        <header class="px-gutter-lg py-gutter-md border-b border-light-outline-variant flex items-center justify-between gap-gutter-md">
          <div class="flex items-center gap-gutter-sm">
            <span class="w-9 h-9 rounded-full bg-light-secondary-container text-light-on-secondary-container flex items-center justify-center shrink-0">
              <span class="material-symbols-outlined text-title-md" aria-hidden="true">emoji_events</span>
            </span>
            <div>
              <h1 id="modal-challenge-page-title" class="font-headline text-headline-md font-bold text-light-on-surface" data-design-text-token="headline-md">Carbon Challenge Baseline</h1>
              <p class="font-body text-body-sm text-light-on-surface-variant">Organization-wide scoring rules and benchmarks for all teams</p>
            </div>
          </div>
          <RouterLink to="/leaderboard" aria-label="Close Carbon Challenge modal" class="w-8 h-8 rounded text-light-on-surface-variant hover:bg-light-surface-container flex items-center justify-center">
            <span class="material-symbols-outlined text-title-md" aria-hidden="true">close</span>
          </RouterLink>
        </header>

        <div class="p-gutter-lg flex flex-col gap-gutter-md text-body-sm text-light-on-surface-variant">
          <div class="flex items-start gap-gutter-sm">
            <span class="material-symbols-outlined text-title-md text-light-primary mt-0.5 shrink-0" aria-hidden="true">balance</span>
            <div>
              <p class="font-semibold text-light-on-surface">Rolling 90-Day Organization Baseline</p>
              <p>Every team is benchmarked against the same baseline: <code class="font-mono text-mono-sm text-light-primary">Eco-Score ≥ 80.0</code>, <code class="font-mono text-mono-sm text-light-primary">SCI ≤ 1.50 g/1k req</code>, and <code class="font-mono text-mono-sm text-light-primary">SQALE EDR ≤ 5.0%</code>, normalized by repo count and language energy multiplier.</p>
            </div>
          </div>

          <div class="flex items-start gap-gutter-sm">
            <span class="material-symbols-outlined text-title-md text-light-primary mt-0.5 shrink-0" aria-hidden="true">workspace_premium</span>
            <div>
              <p class="font-semibold text-light-on-surface">Podium Tiers &amp; Recognition</p>
              <p><strong class="text-light-on-surface">#1 Gold Leaf</strong> (Eco-Score ≥ 90 + top CO2 reduction), <strong class="text-light-on-surface">#2 Silver Canopy</strong> (Eco-Score ≥ 85), and <strong class="text-light-on-surface">#3 Bronze Sprout</strong> (Eco-Score ≥ 80 with 100% Quality Gate pass rate).</p>
            </div>
          </div>

          <div class="flex items-start gap-gutter-sm">
            <span class="material-symbols-outlined text-title-md text-light-primary mt-0.5 shrink-0" aria-hidden="true">verified_user</span>
            <div>
              <p class="font-semibold text-light-on-surface">Quality Gate &amp; Energy Waste Governance</p>
              <p>Teams must maintain <code class="font-mono text-mono-sm text-light-primary">0 Critical</code> findings across default branches and demonstrate measurable reduction in avoidable kWh and cloud cost waste sprint-over-sprint.</p>
            </div>
          </div>

          <div class="grid grid-cols-3 gap-gutter-sm pt-gutter-xs">
            <div class="p-gutter-sm rounded bg-light-surface-container-low border border-light-outline-variant/60 text-center">
              <span class="font-label text-label-sm text-light-on-surface-variant block">Baseline Score</span>
              <span class="font-headline text-headline-md font-bold text-light-primary tabular-nums">≥ 80.0</span>
            </div>
            <div class="p-gutter-sm rounded bg-light-surface-container-low border border-light-outline-variant/60 text-center">
              <span class="font-label text-label-sm text-light-on-surface-variant block">Target SCI</span>
              <span class="font-headline text-headline-md font-bold text-light-primary tabular-nums">≤ 1.50</span>
            </div>
            <div class="p-gutter-sm rounded bg-light-surface-container-low border border-light-outline-variant/60 text-center">
              <span class="font-label text-label-sm text-light-on-surface-variant block">Critical Cap</span>
              <span class="font-headline text-headline-md font-bold text-light-primary tabular-nums">0 Issues</span>
            </div>
          </div>
        </div>

        <footer class="px-gutter-lg py-gutter-md border-t border-light-outline-variant bg-light-surface-container-low flex items-center justify-between gap-gutter-sm">
          <span class="font-body text-body-sm text-light-on-surface-variant">Applies to all 32 engineering teams</span>
          <RouterLink to="/leaderboard" class="px-gutter-md py-gutter-sm rounded bg-light-primary text-light-on-primary font-label text-label-lg font-bold hover:bg-light-primary-container transition-colors">Back to Leaderboard</RouterLink>
        </footer>
      </div>
  </AppShell>
</template>
